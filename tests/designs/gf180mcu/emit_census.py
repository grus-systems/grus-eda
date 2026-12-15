#!/usr/bin/env python3
"""Assemble census.json for the gf180mcuD tooling probe.

Runs inside the pinned LibreLane container (paths are container paths).
Everything is measured from the filesystem: the runs/census/* captures
written by probe.sh, the LibreLane run directories, and the Ciel PDK
store under $PDK_ROOT. The output records paths, sizes and SHA-256
digests only — never PDK file contents, with the single exception of
the STD_CELL_LIBRARY config line quoted verbatim as the Q2 answer.

Usage:
    emit_census.py census              write census.json (default)
    emit_census.py a2-gate <a1_exit>   print "yes|no <reason>" for the
                                       documented A2 fallback decision
"""

from __future__ import annotations

import datetime
import fnmatch
import glob
import hashlib
import json
import os
import platform
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
RUNS = os.path.join(HERE, "runs")
CENSUS_DIR = os.path.join(RUNS, "census")
CENSUS_JSON = os.path.join(HERE, "census.json")

PDK_ROOT = os.environ.get("PDK_ROOT", "/pdk")
FAMILY = "gf180mcu"
VARIANT = "gf180mcuD"
PIN = "54435919abffb937387ec956209f9cf5fd2dfbee"
VERSION_DIR = os.path.join(PDK_ROOT, "ciel", FAMILY, "versions", PIN)
VARIANT_DIR = os.path.join(VERSION_DIR, VARIANT)

CONTAINER_IMAGE = "ghcr.io/librelane/librelane:3.0.16"

NOT_RUN = [
    "grus-eda readers or zero-wire STA on the gf180mcu artifacts",
    "OpenSTA comparison beyond what LibreLane's own flow performs",
    "production-source sky130-assumption inventory",
    "production Rust changes or multi-PDK abstraction",
    "committing PDK data or large generated artifacts",
    "gf180mcu / sg13g2 / multi-PDK support claims in README.md or docs/status.md",
]

ARTIFACT_PATTERNS = ("*.nl.v", "*.nl.v.json", "*.def", "*.sdc", "*.rpt", "*.spef")

STEP_DIR_RE = re.compile(r"^(\d+)-(.+)$")
RUNNING_RE = re.compile(r"Running '([^']+)'")

# STD_CELL_LIBRARY assignment forms only; plain mentions (e.g. inside
# $::env(...) path expressions) and lookalike vars (_OPT, _CDL) must not match.
SCL_ASSIGN_RES = (
    re.compile(r"^\s*set\s+::env\(STD_CELL_LIBRARY\)\s+(.+?)\s*$"),
    re.compile(r"^\s*set_env\s+STD_CELL_LIBRARY\s+(.+?)\s*$"),
    re.compile(r"^\s*set\s+STD_CELL_LIBRARY\s+(.+?)\s*$"),
)


def sha256_file(path: str) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def rel(path: str, root: str) -> str:
    return os.path.relpath(path, root)


def tail_lines(path: str, n: int) -> str:
    try:
        with open(path, "rb") as f:
            lines = f.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return ""
    return "\n".join(lines[-n:])


def first_line(path: str):
    try:
        with open(path, "r", errors="replace") as f:
            for line in f:
                line = line.strip()
                if line:
                    return line
    except OSError:
        return None
    return None


def read_text(path: str):
    try:
        with open(path, "r", errors="replace") as f:
            return f.read()
    except OSError:
        return ""


def read_json(path: str):
    try:
        with open(path, "r", errors="replace") as f:
            return json.load(f)
    except (OSError, json.JSONDecodeError):
        return None


def list_step_dirs(run_dir: str):
    out = []
    if not os.path.isdir(run_dir):
        return out
    for name in os.listdir(run_dir):
        m = STEP_DIR_RE.match(name)
        if m and os.path.isdir(os.path.join(run_dir, name)):
            out.append({"ordinal": int(m.group(1)), "name": name, "slug": m.group(2)})
    out.sort(key=lambda d: d["ordinal"])
    return out


def step_completed(step_path: str) -> bool:
    return os.path.isfile(os.path.join(step_path, "state_out.json"))


# Step slugs named by the probe.md failure taxonomy. Only these get a
# dedicated class; checker/ODB/other steps fall through to 'other' or
# mid_pnr_step_failed by position.
SYNTH_STEP_SLUGS = ("yosys-jsonheader", "yosys-synthesis")
SDC_STEP_SLUGS = ("openroad-checksdcfiles", "openroad-staprenr")
FLOORPLAN_STEP_SLUGS = ("openroad-floorplan", "openroad-dumprcvalues")
PLACEMENT_STEP_SLUGS = ("openroad-globalplacement", "openroad-detailedplacement")


def status_for_step(dir_name: str, step_records) -> str:
    """Classify a step dir per the probe.md failure taxonomy.

    mid_pnr_step_failed covers every step strictly between Floorplan
    and DetailedPlacement that is not itself a named class (this
    includes GlobalPlacementSkipIO, STAMidPNR, RepairDesignPostGPL);
    pre-floorplan steps the taxonomy does not name (checkers, macro
    checks, …) and anything after DetailedPlacement are 'other'.
    """
    m = STEP_DIR_RE.match(dir_name)
    if not m:
        return "other"
    ordinal = int(m.group(1))
    slug = m.group(2)
    if slug in SYNTH_STEP_SLUGS:
        return "synth_failed"
    if slug in SDC_STEP_SLUGS:
        return "sdc_rejected"
    if slug in FLOORPLAN_STEP_SLUGS:
        return "floorplan_failed"
    if slug in PLACEMENT_STEP_SLUGS:
        return "placement_failed"
    ordinals = {s["slug"]: s["ordinal"] for s in step_records}
    fp = ordinals.get("openroad-floorplan")
    dp = ordinals.get("openroad-detailedplacement")
    if fp is not None and dp is not None and fp < ordinal < dp:
        return "mid_pnr_step_failed"
    return "other"


def find_pdk_config():
    """Return (source_relpath, abspath) of the LibreLane PDK config."""
    for rel_cfg in ("libs.tech/librelane/config.tcl", "libs.tech/openlane/config.tcl"):
        path = os.path.join(VARIANT_DIR, rel_cfg)
        if os.path.isfile(path):
            return rel_cfg, path
    return None, None


def extract_default_scl(config_text: str):
    """Return (value, verbatim_line) for the STD_CELL_LIBRARY assignment."""
    value = None
    line_out = None
    for line in config_text.splitlines():
        for pat in SCL_ASSIGN_RES:
            m = pat.match(line)
            if m:
                raw = m.group(1).strip().strip('"').strip("'").strip()
                if raw:
                    value = raw
                    line_out = line.strip()
                break
    return value, line_out


def scl_present(scl: str) -> bool:
    lib_dir = os.path.join(VARIANT_DIR, "libs.ref", scl)
    if not os.path.isdir(lib_dir):
        return False
    for sub in ("lib", "liberty", "lef", "techlef"):
        d = os.path.join(lib_dir, sub)
        if os.path.isdir(d) and os.listdir(d):
            return True
    return False


def pdk_stage_status():
    """Classify a failure that happened before/around PDK resolution."""
    if not os.path.isdir(VERSION_DIR):
        return "fetch_failed"
    if not os.path.isdir(VARIANT_DIR):
        return "fetch_failed"
    _, cfg_path = find_pdk_config()
    if cfg_path is None:
        return "pdk_config_missing"
    scl, _ = extract_default_scl(read_text(cfg_path))
    if scl:
        if not scl_present(scl):
            return "scl_missing"
    else:
        libs_ref = os.path.join(VARIANT_DIR, "libs.ref")
        if not os.path.isdir(libs_ref) or not os.listdir(libs_ref):
            return "scl_missing"
    return "other"


def step_log_tail(step_path: str, fallback_log: str, n: int = 60) -> str:
    logs = glob.glob(os.path.join(step_path, "*.log"))
    if logs:
        logs.sort(key=lambda p: (os.path.getmtime(p), os.path.getsize(p)))
        return tail_lines(logs[-1], n)
    return tail_lines(fallback_log, n)


def slugify_step_id(step_id: str) -> str:
    return re.sub(r"[^A-Za-z0-9]+", "-", step_id).strip("-").lower()


def last_running_step(log_path: str):
    last = None
    for line in read_text(log_path).splitlines():
        m = RUNNING_RE.search(line)
        if m:
            last = m.group(1)
    return last


def classify_run(run_dir: str, log_path: str, exit_code: int):
    """Classify one LibreLane run. Returns the flow.* record fields."""
    steps = list_step_dirs(run_dir)
    step_records = []
    for s in steps:
        sp = os.path.join(run_dir, s["name"])
        step_records.append(
            {
                "dir": s["name"],
                "slug": s["slug"],
                "completed": step_completed(sp),
            }
        )
    completed = [s for s in step_records if s["completed"]]
    incomplete = [s for s in step_records if not s["completed"]]
    last_completed = completed[-1]["dir"] if completed else None

    result = {
        "status": None,
        "blocking_step": None,
        "last_completed_step": last_completed,
        "error_excerpt": "",
        "steps": step_records,
    }

    if exit_code == 0:
        if any("detailedplacement" in s["slug"] for s in completed):
            result["status"] = "success"
        else:
            result["status"] = "other"
            result["error_excerpt"] = tail_lines(log_path, 60)
        return result

    if incomplete:
        blocker = incomplete[0]
        result["blocking_step"] = blocker["dir"]
        result["status"] = status_for_step(blocker["dir"], step_records)
        result["error_excerpt"] = step_log_tail(
            os.path.join(run_dir, blocker["dir"]), log_path
        )
        return result

    running = last_running_step(log_path)
    if running is not None:
        # If the last-announced step already completed, the failure was
        # post-step (deferred errors, final views) rather than in a step.
        running_slug = slugify_step_id(running)
        if any(s["slug"] == running_slug for s in completed):
            result["status"] = "other"
            result["blocking_step"] = None
        else:
            # The running step has no dir yet; infer its position as the
            # next ordinal after the last completed step.
            next_ord = completed[-1]["ordinal"] + 1 if completed else 0
            result["blocking_step"] = running
            result["status"] = status_for_step(
                f"{next_ord:02d}-{running_slug}", step_records
            )
        result["error_excerpt"] = tail_lines(log_path, 60)
        return result

    result["status"] = pdk_stage_status()
    result["error_excerpt"] = tail_lines(log_path, 60)
    return result


def resolved_std_cell_library(run_dir: str):
    """STD_CELL_LIBRARY from the earliest step's resolved config.json."""
    steps = list_step_dirs(run_dir)
    for s in steps:
        cfg = read_json(os.path.join(run_dir, s["name"], "config.json"))
        if isinstance(cfg, dict) and cfg.get("STD_CELL_LIBRARY"):
            return cfg["STD_CELL_LIBRARY"], s["name"]
    return None, None


def cell_prefixes(nl_v_paths):
    """Distinct '<lib>__<cell>' owner prefixes seen in synthesized netlists."""
    prefixes = {}
    token_re = re.compile(r"\b([A-Za-z][A-Za-z0-9_]*__[A-Za-z0-9_]+)\b")
    for path in nl_v_paths:
        try:
            with open(path, "r", errors="replace") as f:
                text = f.read()
        except OSError:
            continue
        for m in token_re.finditer(text):
            token = m.group(1)
            prefixes[token.split("__", 1)[0]] = prefixes.get(
                token.split("__", 1)[0], 0
            ) + 1
    return dict(sorted(prefixes.items(), key=lambda kv: -kv[1]))


def gather_artifacts(run_tags):
    artifacts = []
    for run_glob in sorted(glob.glob(os.path.join(RUNS, "probe*"))):
        if not os.path.isdir(run_glob):
            continue
        tag = os.path.basename(run_glob)
        if tag not in run_tags:
            continue
        for dirpath, _dirs, files in os.walk(run_glob):
            for name in files:
                if not any(fnmatch.fnmatch(name, pat) for pat in ARTIFACT_PATTERNS):
                    continue
                path = os.path.join(dirpath, name)
                try:
                    artifacts.append(
                        {
                            "path": rel(path, HERE),
                            "run": tag,
                            "bytes": os.path.getsize(path),
                            "sha256": sha256_file(path),
                        }
                    )
                except OSError:
                    continue
    return artifacts


def gather_pdk_key_files(scl_for_hash):
    """Hash the files a follow-up reader/STA probe consumes."""
    key = {}
    candidates = [
        "libs.tech/librelane/config.tcl",
        "libs.tech/openlane/config.tcl",
    ]
    if scl_for_hash:
        for sub in ("lib", "liberty", "lef", "techlef"):
            d = os.path.join(VARIANT_DIR, "libs.ref", scl_for_hash, sub)
            if os.path.isdir(d):
                for dirpath, _dirs, files in os.walk(d):
                    for name in files:
                        p = os.path.join(dirpath, name)
                        candidates.append(rel(p, VARIANT_DIR))
    for sub in ("lef", "techlef"):
        d = os.path.join(VARIANT_DIR, sub)
        if os.path.isdir(d):
            for dirpath, _dirs, files in os.walk(d):
                for name in files:
                    p = os.path.join(dirpath, name)
                    candidates.append(rel(p, VARIANT_DIR))
    seen = set()
    for rel_path in candidates:
        if rel_path in seen:
            continue
        seen.add(rel_path)
        p = os.path.join(VARIANT_DIR, rel_path)
        if not os.path.isfile(p):
            continue
        key[rel_path] = {"bytes": os.path.getsize(p), "sha256": sha256_file(p)}
    return key


def gather_pdk_inventory(key_paths):
    """{path, bytes} for every other file under libs.ref/ + libs.tech/."""
    inv = []
    for top in ("libs.ref", "libs.tech"):
        base = os.path.join(VARIANT_DIR, top)
        if not os.path.isdir(base):
            continue
        for dirpath, _dirs, files in os.walk(base):
            for name in files:
                p = os.path.join(dirpath, name)
                r = rel(p, VARIANT_DIR)
                if r in key_paths:
                    continue
                inv.append({"path": r, "bytes": os.path.getsize(p)})
    inv.sort(key=lambda e: e["path"])
    return inv


def load_census_capture(name):
    path = os.path.join(CENSUS_DIR, name)
    return read_text(path).strip() if os.path.isfile(path) else None


def load_census_json_capture(name):
    path = os.path.join(CENSUS_DIR, name)
    return read_json(path)


def build_meta():
    env = {}
    meta_env = os.path.join(CENSUS_DIR, "meta.env")
    for line in read_text(meta_env).splitlines():
        if "=" in line:
            k, v = line.split("=", 1)
            env[k.strip()] = v.strip()
    return {
        "date_utc": datetime.datetime.now(datetime.timezone.utc).strftime(
            "%Y-%m-%dT%H:%M:%SZ"
        ),
        "host_uname": env.get("HOST_UNAME"),
        "host_repo_root": env.get("REPO_ROOT_HOST"),
        "docker_route": env.get("DOCKER_ROUTE"),
        "container_uname": env.get("CONTAINER_UNAME")
        or " ".join(platform.uname()),
        "machine": env.get("MACHINE"),
        "image": CONTAINER_IMAGE,
        "worktree_note": "repo mounted at /work; PDK root mounted at /pdk (host ~/.ciel)",
    }


def build_tools():
    tools = {}
    tdir = os.path.join(CENSUS_DIR, "tools")
    tsv = os.path.join(CENSUS_DIR, "tools.tsv")
    rows = {}
    for line in read_text(tsv).splitlines():
        parts = line.split("\t")
        if len(parts) >= 2:
            rows[parts[0]] = {"path": parts[1], "version_raw_file": parts[2] if len(parts) > 2 else None}
    if os.path.isdir(tdir):
        for name in sorted(os.listdir(tdir)):
            if name.endswith(".txt"):
                tool = name[:-4]
                entry = rows.get(tool, {})
                entry["version"] = first_line(os.path.join(tdir, name))
                tools[tool] = entry
    for tool, entry in rows.items():
        if tool not in tools:
            entry["version"] = None
            tools[tool] = entry
    return tools


def ls_remote_block():
    raw = read_text(os.path.join(CENSUS_DIR, "ciel", "ls_remote_gf180mcu.txt"))
    hashes = [ln.strip() for ln in raw.splitlines() if re.fullmatch(r"[0-9a-f]{40}", ln.strip())]
    if not hashes:
        return None
    return {
        "count": len(hashes),
        "pinned_hash": PIN,
        "pinned_hash_present": PIN in hashes,
        "hashes": hashes,
    }


def build_acquisition():
    acq = {
        "pdk_family_requested": VARIANT,
        "pdk_family_resolved": FAMILY,
        "open_pdks_rev_pin": PIN,
        "pdk_hashes_yaml": read_text(
            os.path.join(CENSUS_DIR, "ciel", "pdk_hashes.yaml")
        ).strip(),
        "ls_remote": ls_remote_block(),
        "pre_state": {
            "ciel_ls_pdks": load_census_json_capture("ciel/ls_pdks.json"),
            "ciel_ls_gf180mcu": load_census_json_capture("ciel/ls_gf180mcu_pre.json"),
            "ciel_output_gf180mcu": load_census_capture("ciel/output_gf180mcu_pre.txt"),
        },
        "attempts": [],
        "post_state": {},
    }
    for branch, tag in (("a1", "probe"), ("a2", "probe-a2")):
        cmd = load_census_capture(f"{tag}.command")
        if cmd is None:
            continue
        exit_s = load_census_capture(f"{tag}.exit")
        rt_s = load_census_capture(f"{tag}.runtime_s")
        attempt = {
            "branch": branch.upper(),
            "command": cmd,
            "exit_code": int(exit_s) if exit_s and exit_s.lstrip("-").isdigit() else None,
            "runtime_s": int(rt_s) if rt_s and rt_s.isdigit() else None,
        }
        extra = load_census_json_capture(f"{tag}.extra.json")
        if extra:
            attempt.update(extra)
        acq["attempts"].append(attempt)
    post = {
        "ciel_ls_gf180mcu": load_census_json_capture("ciel/ls_gf180mcu_post.json"),
        "ciel_output_gf180mcu": load_census_capture("ciel/output_gf180mcu_post.txt"),
        "ciel_path": load_census_capture("ciel/path_post.txt"),
        "version_dir": VERSION_DIR if os.path.isdir(VERSION_DIR) else None,
        "variant_dir": VARIANT_DIR if os.path.isdir(VARIANT_DIR) else None,
        "variant_symlink": os.path.join(PDK_ROOT, VARIANT),
        "variant_symlink_exists": os.path.islink(os.path.join(PDK_ROOT, VARIANT)),
        "current_file": load_census_capture("ciel/current_post.txt"),
    }
    acq["post_state"] = post
    return acq


def build_pdk(decisive_run_dir):
    pdk = {"open_pdks_rev": PIN, "variant": VARIANT, "variant_dir": VARIANT_DIR}
    cfg_rel, cfg_path = find_pdk_config()
    pdk["config_tcl"] = cfg_rel
    default_scl = None
    scl_line = None
    if cfg_path:
        default_scl, scl_line = extract_default_scl(read_text(cfg_path))
    pdk["default_scl"] = default_scl
    pdk["default_scl_line"] = scl_line
    libs_ref = os.path.join(VARIANT_DIR, "libs.ref")
    pdk["scls_present"] = (
        sorted(d for d in os.listdir(libs_ref) if os.path.isdir(os.path.join(libs_ref, d)))
        if os.path.isdir(libs_ref)
        else []
    )
    scl_used = None
    scl_used_evidence = None
    if decisive_run_dir:
        scl_used, via = resolved_std_cell_library(decisive_run_dir)
        if scl_used:
            scl_used_evidence = f"resolved config.json in {via}"
    nl_v = sorted(glob.glob(os.path.join(RUNS, "probe*", "**", "*.nl.v"), recursive=True))
    prefixes = cell_prefixes(nl_v)
    pdk["scl_used"] = scl_used
    pdk["scl_used_evidence"] = scl_used_evidence
    pdk["cell_prefixes_in_nl_v"] = prefixes
    pdk["scl_used_matches_default"] = (
        scl_used == default_scl if (scl_used and default_scl) else None
    )
    scl_for_hash = scl_used or default_scl
    pdk["key_files"] = gather_pdk_key_files(scl_for_hash)
    key_paths = set(pdk["key_files"].keys())
    pdk["file_inventory"] = gather_pdk_inventory(key_paths)
    pdk["file_inventory_note"] = (
        "path+bytes for every other file under libs.ref/ + libs.tech/ of the "
        "gf180mcuD variant; open_pdks rev pins provenance"
    )
    return pdk


def build_flow():
    runs = []
    decisive = None
    for tag, log_name in (
        ("probe", "probe.librelane.log"),
        ("probe-a2", "probe-a2.librelane.log"),
    ):
        run_dir = os.path.join(RUNS, tag)
        log_path = os.path.join(RUNS, log_name)
        exit_s = load_census_capture(f"{tag}.exit")
        rt_s = load_census_capture(f"{tag}.runtime_s")
        cmd = load_census_capture(f"{tag}.command")
        if cmd is None:
            # A run dir without its command capture is not a probe.sh
            # product (probe.sh writes the capture before invoking
            # librelane); ignore it so stale dirs cannot leak in.
            continue
        exit_code = int(exit_s) if exit_s and exit_s.lstrip("-").isdigit() else None
        rec = classify_run(run_dir, log_path, exit_code if exit_code is not None else 1)
        entry = {
            "run_tag": tag,
            "command": cmd,
            "exit_code": exit_code,
            "runtime_s": int(rt_s) if rt_s and rt_s.isdigit() else None,
            "status": rec["status"],
            "blocking_step": rec["blocking_step"],
            "last_completed_step": rec["last_completed_step"],
            "error_excerpt": rec["error_excerpt"],
            "steps": rec["steps"],
            "log": rel(log_path, HERE) if os.path.isfile(log_path) else None,
            "run_dir": rel(run_dir, HERE) if os.path.isdir(run_dir) else None,
        }
        runs.append(entry)
        if rec["status"] == "success":
            decisive = entry
    if decisive is None and runs:
        decisive = runs[-1]
    flow = {
        "config": "config.yaml",
        "config_sha256": sha256_file(os.path.join(HERE, "config.yaml")),
        "step_range": "Yosys.JsonHeader..OpenROAD.DetailedPlacement",
        "runs": runs,
        "not_run": NOT_RUN,
    }
    if decisive is not None:
        flow.update(
            {
                "run_tag": decisive["run_tag"],
                "command": decisive["command"],
                "status": decisive["status"],
                "blocking_step": decisive["blocking_step"],
                "error_excerpt": decisive["error_excerpt"],
                "runtime_s": decisive["runtime_s"],
            }
        )
    else:
        flow.update(
            {
                "run_tag": None,
                "command": None,
                "status": "env_unavailable",
                "blocking_step": None,
                "error_excerpt": "no librelane run recorded",
                "runtime_s": None,
            }
        )
    return flow, (os.path.join(RUNS, decisive["run_tag"]) if decisive else None)


def cmd_a2_gate(a1_exit: int):
    a1_exit = int(a1_exit)
    if a1_exit == 0:
        print("no a1 succeeded")
        return 0
    run_dir = os.path.join(RUNS, "probe")
    log_path = os.path.join(RUNS, "probe.librelane.log")
    rec = classify_run(run_dir, log_path, a1_exit)
    status = rec["status"]
    if status in ("fetch_failed", "pdk_config_missing", "scl_missing"):
        print(f"yes {status}")
    else:
        print(f"no {status}")
    return 0


def cmd_census():
    flow, decisive_run_dir = build_flow()
    run_tags = {r["run_tag"] for r in flow["runs"]}
    census = {
        "meta": build_meta(),
        "tools": build_tools(),
        "acquisition": build_acquisition(),
        "pdk": build_pdk(decisive_run_dir),
        "flow": flow,
        "artifacts": gather_artifacts(run_tags),
    }
    tmp = CENSUS_JSON + ".tmp"
    with open(tmp, "w") as f:
        json.dump(census, f, indent=2, sort_keys=False)
        f.write("\n")
    os.replace(tmp, CENSUS_JSON)
    print(f"wrote {CENSUS_JSON} ({os.path.getsize(CENSUS_JSON)} bytes)")
    return 0


def main():
    if len(sys.argv) >= 2 and sys.argv[1] == "a2-gate":
        return cmd_a2_gate(sys.argv[2])
    return cmd_census()


if __name__ == "__main__":
    sys.exit(main())
