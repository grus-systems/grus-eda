#!/usr/bin/env python3
"""jpeg-guide-accuracy-probe — do guide-stage STA estimates predict routed reality?

Measurement only: for each chain of the already-proven flow probes
(jpeg ours/ref from flow_probe_census.json, picorv32 refval/guide_iso
from flow_ablation_probe_census.json), score the guide-stage STA
surface (pre-route legalized DEF + guide parasitics — grus-eda
`sta --parasitics guide --spef-out` -> OpenROAD `read_spef` for the
grus-guide chains, OpenROAD `read_guides` +
`estimate_parasitics -global_routing` for the OpenROAD-guide chains)
against the SAME chain's final routed STA surface (routed DEF +
OpenRCX `extract_parasitics`), all on one identical generated Tcl in
the pinned LibreLane container. Per-endpoint arrival/slack errors are
paired by pin name and distributed (median/p90/worst, signed and
absolute); WNS/TNS deltas and the cross-prediction matrix answer the
spec's pre-registered questions. No production changes, no re-run of
detailed routing: upstream artifacts are consumed hash-verified
against the committed source censuses.

Stdlib only. Helpers are reused by import from the committed gf180mcu
emit_*_probe.py modules (all main()-guarded, import side-effect free) —
only path-independent pure functions; anything bound to a sibling's
directory constants is reimplemented locally. This module never
modifies the gf180 files, the jpeg sibling probes, or any committed
census.

Usage:
    emit_guide_accuracy_probe.py artifacts
    emit_guide_accuracy_probe.py guide-spef
    emit_guide_accuracy_probe.py surfaces-meta
    emit_guide_accuracy_probe.py compare|comparison
    emit_guide_accuracy_probe.py census
"""

from __future__ import annotations

import json
import os
import platform
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
PICO_DIR = REPO_ROOT / "tests" / "designs" / "picorv32"
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"
sys.path.insert(0, str(GF180_DIR))

import emit_cts_probe as cts
import emit_cts_quality_probe as quality
import emit_placement_probe as placement
import emit_reader_probe as reader

RUNS = HERE / "runs"
DP = RUNS / "guide-accuracy-probe"
ART_DIR = DP / "artifacts"
DERIVED_DIR = DP / "derived"
UPSTREAM_DIR = DP / "upstream"
SPEF_DIR = DP / "spef"
GUIDE_SPEF_DIR = DP / "guide-spef"
SURF_DIR = DP / "surfaces"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
GUIDE_SPEF_JSON = GUIDE_SPEF_DIR / "guide_spef.json"
MANIFEST_JSON = SURF_DIR / "manifest.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "guide_accuracy_probe_census.json"
CTS_SDC = DERIVED_DIR / "jpeg.cts.sdc"

IMAGE = "ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
SKY130_DIR = PDK_HOST_ROOT / "sky130A"
SC_DIR = SKY130_DIR / "libs.ref" / "sky130_fd_sc_hd"
LIB = SC_DIR / "lib" / "sky130_fd_sc_hd__tt_025C_1v80.lib"
LEF = SC_DIR / "lef" / "sky130_fd_sc_hd.lef"
TLEF = SC_DIR / "techlef" / "sky130_fd_sc_hd__nom.tlef"
RCX_RULES = (
    SKY130_DIR / "libs.tech" / "openlane"
    / "rules.openrcx.sky130A.nom.calibre"
)

JPEG_SDC = HERE / "jpeg.sdc"
JPEG_REFERENCE_JSON = HERE / "jpeg.reference.json"
JPEG_STA_REFERENCE_JSON = HERE / "jpeg.sta.reference.json"
PICO_SDC = PICO_DIR / "picorv32.cts.sdc"
FLOW_CENSUS = HERE / "flow_probe_census.json"
ABLATION_CENSUS = PICO_DIR / "flow_ablation_probe_census.json"

_ct = os.environ.get("CARGO_TARGET_DIR")
GRUS = Path(os.environ["GRUS_EDA_BIN"]) if os.environ.get("GRUS_EDA_BIN") else (
    (Path(_ct) if _ct else REPO_ROOT / "target") / "release" / "grus-eda"
)

iso_now = reader.iso_now
sha256_file = reader.sha256_file
read_json = reader.read_json
read_text = reader.read_text
logical_path = reader.logical_path
tool_version = reader.tool_version
inum = placement.inum
fnum = placement.fnum
container_path = placement.container_path
parse_scalars = cts.parse_scalars

# The surface Tcl uses SURFACE-BEFORE/SURFACE-TIME markers (named locally —
# the sibling regexes are bound to ANALYZE-BEFORE/ANALYZE-TIME).
RE_SURFACE_BEFORE = re.compile(r"^SURFACE-BEFORE (\S+)\s*$", re.M)
RE_SURFACE_TIME = re.compile(r"^SURFACE-TIME (\S+?)_ms (\d+)\s*$", re.M)
RE_ENDPOINTS_MAX = re.compile(r"^ENDPOINTS_MAX (\d+)\s*$", re.M)
RE_ENDPOINTS_MIN = re.compile(r"^ENDPOINTS_MIN (\d+)\s*$", re.M)
RE_MISSING_MIN = re.compile(r"^MISSING_MIN (\d+)\s*$", re.M)

SURFACE_STAGES = ["read_inputs", "parasitics", "metrics", "endpoints"]
ENDPOINT_METRICS = ["max_arr_ns", "max_slack_ns", "min_arr_ns", "min_slack_ns"]
SCALAR_KEYS = [
    "wcs_setup", "wcs_hold", "lat_min", "lat_max", "sink_pins",
    "wns_setup_ns", "tns_setup_ns", "wns_hold_ns", "tns_hold_ns",
]
SCALAR_FLOAT_KEYS = set(SCALAR_KEYS) - {"sink_pins"}

# Chain tables — names follow the source probes verbatim.
CHAINS = {
    "jpeg": ("ours", "ref"),
    "picorv32": ("refval", "guide_iso"),
}
GUIDE_ENGINE = {
    ("jpeg", "ours"): "grus",
    ("jpeg", "ref"): "openroad",
    ("picorv32", "refval"): "openroad",
    ("picorv32", "guide_iso"): "grus",
}
DESIGN_SDC = {
    "jpeg": CTS_SDC,
    "picorv32": PICO_SDC,
}
# grus-guide chains need a host-side `grus-eda sta --spef-out` product.
GRUS_SPEF_CHAINS = (("jpeg", "ours"), ("picorv32", "guide_iso"))

NOT_RUN = [
    "production_changes (crates/, Cargo.* untouched); changes to any "
    "existing probe harness, census, golden, or committed Tcl",
    "rerun_of_placement_cts_global_route_detailed_placement_"
    "detailed_route (upstream artifacts consumed hash-verified; "
    "regeneration commands recorded as evidence, never executed)",
    "multi_corner",
    "hold_repair",
    "timing_exceptions",
    "min_period_or_drv_surfaces",
    "opensta_binary_runs (OpenROAD's embedded OpenSTA is the "
    "analysis engine throughout)",
    "grus_eda_routed_def_sta",
    "new_committed_tcl (surface Tcls are generated per leg into "
    "runs/)",
    "committed_reference_guides_as_inputs (jpeg.guide, "
    "picorv32.guide are pre-CTS committed_reference guides — not "
    "consumed)",
    "openroad_readback_of_grus_guides (the guide_ours_readback "
    "mode — spec names exactly two guide paths)",
    "other_probes_census_subcommands",
    "other_designs (aes/ibex/gcd/gf180)",
    "pdk_data_or_large_artifact_commits",
    "harness_imposed_timeouts (runtime measured, never bounded)",
]

BLOCKING_ORDER = [
    "artifact_acquisition",
    "guide_spef",
    "def_parse",
    "parasitics",
    "analysis_crash",
    "endpoint_dump",
    "output_parse",
    "none",
]


# ---------------------------------------------------------------------------
# path-bound helpers — local copies bound to THIS design dir.
# ---------------------------------------------------------------------------


def rel_design(path: Path) -> str:
    """Path relative to the jpeg design dir (runs/... style)."""
    try:
        return str(path.resolve().relative_to(HERE))
    except ValueError:
        return str(path)


def cap_exit(dirpath: Path, prefix: str) -> dict:
    """Read <prefix>.{exit,runtime_s,command,log} captures."""
    exit_s = read_text(dirpath / f"{prefix}.exit").strip()
    rt_s = read_text(dirpath / f"{prefix}.runtime_s").strip()
    log = dirpath / f"{prefix}.log"
    out = {
        "exit_present": bool(exit_s),
        "exit_code": inum(exit_s) if exit_s else None,
        "runtime_s": None,
        "command": read_text(dirpath / f"{prefix}.command").strip() or None,
        "log_path": rel_design(log) if log.is_file() else None,
        "log_text": read_text(log),
    }
    try:
        out["runtime_s"] = float(rt_s) if rt_s else None
    except ValueError:
        out["runtime_s"] = None
    return out


def file_stamp(path: Path):
    if not path or not path.is_file():
        return {"path": rel_design(path) if path else None,
                "bytes": None, "sha256": None}
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def dig(data, path: str):
    """Tiny JSON path digger: 'a.b.c' with '[key=x]' list filtering,
    e.g. inputs.files[key=jpeg.sdc].sha256. Dots inside the bracket
    (key values like 'jpeg.sdc') are not separators."""
    segs = []
    buf = ""
    depth = 0
    for ch in path:
        if ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
        if ch == "." and depth == 0:
            segs.append(buf)
            buf = ""
        else:
            buf += ch
    segs.append(buf)
    cur = data
    for seg in segs:
        m = re.fullmatch(r"(\w+)\[key=(.+)\]", seg)
        if m:
            field, key = m.group(1), m.group(2)
            if not isinstance(cur, dict):
                return None
            cur = cur.get(field)
            if not isinstance(cur, list):
                return None
            cur = next(
                (e for e in cur
                 if isinstance(e, dict) and e.get("key") == key),
                None,
            )
        else:
            if not isinstance(cur, dict):
                return None
            cur = cur.get(seg)
    return cur


# ---------------------------------------------------------------------------
# committed inputs + derived SDC (artifacts phase, part 1)
# ---------------------------------------------------------------------------


def committed_input_specs():
    """The pinned committed inputs (upstream.md). Oracle resolution:
    jpeg.sdc sha vs flow census inputs.files[key=jpeg.sdc];
    picorv32.cts.sdc sha vs ablation census inputs.files[key=
    picorv32.cts.sdc]; the two source censuses are presence+parse
    (they ARE the oracles); the two reference JSONs are presence-only;
    the four PDK files are stamped (no committed oracle)."""
    return [
        {"group": "committed_oracle", "key": "jpeg.sdc",
         "path": JPEG_SDC, "logical": logical_path(JPEG_SDC),
         "oracle_census": FLOW_CENSUS,
         "oracle_path": "inputs.files[key=jpeg.sdc].sha256"},
        {"group": "committed_oracle_src", "key": "flow_probe_census.json",
         "path": FLOW_CENSUS, "logical": logical_path(FLOW_CENSUS),
         "oracle_census": None, "oracle_path": None},
        {"group": "committed_oracle_src",
         "key": "flow_ablation_probe_census.json",
         "path": ABLATION_CENSUS, "logical": logical_path(ABLATION_CENSUS),
         "oracle_census": None, "oracle_path": None},
        {"group": "committed_oracle", "key": "picorv32.cts.sdc",
         "path": PICO_SDC, "logical": logical_path(PICO_SDC),
         "oracle_census": ABLATION_CENSUS,
         "oracle_path": "inputs.files[key=picorv32.cts.sdc].sha256"},
        {"group": "committed", "key": "jpeg.reference.json",
         "path": JPEG_REFERENCE_JSON,
         "logical": logical_path(JPEG_REFERENCE_JSON),
         "oracle_census": None, "oracle_path": None},
        {"group": "committed", "key": "jpeg.sta.reference.json",
         "path": JPEG_STA_REFERENCE_JSON,
         "logical": logical_path(JPEG_STA_REFERENCE_JSON),
         "oracle_census": None, "oracle_path": None},
        {"group": "pdk", "key": "sky130_fd_sc_hd__tt_025C_1v80.lib",
         "path": LIB, "logical": logical_path(LIB),
         "oracle_census": None, "oracle_path": None},
        {"group": "pdk", "key": "sky130_fd_sc_hd.lef",
         "path": LEF, "logical": logical_path(LEF),
         "oracle_census": None, "oracle_path": None},
        {"group": "pdk", "key": "sky130_fd_sc_hd__nom.tlef",
         "path": TLEF, "logical": logical_path(TLEF),
         "oracle_census": None, "oracle_path": None},
        {"group": "pdk_stamped", "key": "rules.openrcx.sky130A.nom.calibre",
         "path": RCX_RULES, "logical": logical_path(RCX_RULES),
         "oracle_census": None, "oracle_path": None},
    ]


def _load_oracle_census(path: Path):
    data = read_json(path)
    return data if isinstance(data, dict) else None


def measure_committed_inputs() -> list:
    records = []
    oracle_cache = {}
    for spec in committed_input_specs():
        path = spec["path"]
        present = path.is_file()
        expected = None
        oracle_status = None
        if spec["oracle_census"] is not None:
            if spec["oracle_census"] not in oracle_cache:
                oracle_cache[spec["oracle_census"]] = _load_oracle_census(
                    spec["oracle_census"])
            census = oracle_cache[spec["oracle_census"]]
            if census is None:
                oracle_status = "oracle_census_unparsable"
            else:
                expected = dig(census, spec["oracle_path"])
                oracle_status = (
                    "ok" if expected else "oracle_field_missing")
        parse_ok = None
        if spec["group"] == "committed_oracle_src":
            parse_ok = present and _load_oracle_census(path) is not None
        match = None
        sha = sha256_file(path) if present else None
        if expected is not None:
            match = bool(present and sha == expected)
        elif spec["group"] == "committed_oracle_src":
            match = bool(parse_ok)
        rec = {
            "group": spec["group"],
            "key": spec["key"],
            "logical_path": spec["logical"],
            "host_path": str(path),
            "present": present,
            "bytes": path.stat().st_size if present else None,
            "sha256": sha,
            "expected_sha256": expected,
            "oracle": spec["oracle_path"],
            "oracle_status": oracle_status,
            "parse_ok": parse_ok,
            "match": match,
        }
        records.append(rec)
    return records


def _derive_cts_sdc() -> dict:
    """Local copy of emit_flow_probe._derive_cts_sdc's recipe — that
    function writes to the flow probe's own DP; ours lands under
    runs/guide-accuracy-probe/derived/. jpeg.cts.sdc = committed
    jpeg.sdc + `set_propagated_clock [get_clocks core_clk]` (idempotent)."""
    DERIVED_DIR.mkdir(parents=True, exist_ok=True)
    rec = {"path": rel_design(CTS_SDC), "bytes": None, "sha256": None,
           "derived_from": rel_design(JPEG_SDC),
           "expected_sha256": None, "match": False}
    if not JPEG_SDC.is_file():
        rec["error"] = "jpeg.sdc absent — cannot derive"
        return rec
    src = JPEG_SDC.read_text()
    if "set_propagated_clock" in src:
        text = src if src.endswith("\n") else src + "\n"
    else:
        text = src.rstrip("\n") + "\nset_propagated_clock [get_clocks core_clk]\n"
    tmp = CTS_SDC.with_suffix(".tmp")
    tmp.write_text(text)
    os.replace(tmp, CTS_SDC)
    census = _load_oracle_census(FLOW_CENSUS)
    if census is not None:
        rec["expected_sha256"] = dig(census, "inputs.derived.sha256")
    sha = sha256_file(CTS_SDC)
    rec.update({
        "bytes": CTS_SDC.stat().st_size,
        "sha256": sha,
        "match": (sha == rec["expected_sha256"])
        if rec["expected_sha256"] else None,
    })
    return rec


# ---------------------------------------------------------------------------
# upstream manifest + resolution (artifacts phase, part 2)
# ---------------------------------------------------------------------------

UPSTREAM_MANIFEST = {
    "jpeg": {
        "prefix": "tests/designs/jpeg/runs/flow-probe",
        "census": FLOW_CENSUS,
        "regeneration": ("tests/designs/jpeg/flow_probe.sh "
                         "(chain-ours / chain-ref / route-ours phases)"),
        "files": [
            {"staged": "ours/jpeg.cts.legalized.def",
             "upstream": "chain-ours/dp/jpeg.cts.legalized.def",
             "oracle": "displacement.ours.legalized_def.sha256"},
            {"staged": "ours/jpeg.ours.guide",
             "upstream": "chain-ours/route/jpeg.ours.guide",
             "oracle": "guides.ours.sha256"},
            {"staged": "ours/jpeg.drt.ours.def",
             "upstream": "route-ours/jpeg.drt.ours.def",
             "oracle": "routing.ours.outputs.routed_def.sha256"},
            {"staged": "ref/jpeg.cts.legalized.def",
             "upstream": "chain-ref/jpeg.cts.legalized.def",
             "oracle": "displacement.ref.legalized_def.sha256"},
            {"staged": "ref/jpeg.ref.guide",
             "upstream": "chain-ref/jpeg.ref.guide",
             "oracle": "guides.ref.sha256"},
            {"staged": "ref/jpeg.drt.ref.def",
             "upstream": "chain-ref/jpeg.drt.ref.def",
             "oracle": "routing.ref.outputs.routed_def.sha256"},
        ],
    },
    "picorv32": {
        "prefix": "tests/designs/picorv32/runs/flow-ablation-probe",
        "census": ABLATION_CENSUS,
        "regeneration": ("tests/designs/picorv32/flow_ablation_probe.sh "
                         "(chain-refval / chain-guide-iso / "
                         "route-guide-iso phases)"),
        "files": [
            {"staged": "legalized.def",
             "upstream": "chain-refval/picorv32.legalized.def",
             "oracle": "chains.refval.legalized_def.sha256"},
            {"staged": "refval/picorv32.refval.guide",
             "upstream": "chain-refval/picorv32.refval.guide",
             "oracle": "chains.refval.guide.sha256"},
            {"staged": "refval/picorv32.drt.refval.def",
             "upstream": "chain-refval/picorv32.drt.refval.def",
             "oracle": "routing.refval.outputs.routed_def.sha256"},
            {"staged": "guide_iso/picorv32.guiso.guide",
             "upstream": "chain-guide-iso/guide/picorv32.guiso.guide",
             "oracle": "chains.guide_iso.composition_hashes.guide_out.sha256"},
            {"staged": "guide_iso/picorv32.drt.guiso.def",
             "upstream": "route-guide-iso/picorv32.drt.guiso.def",
             "oracle": "routing.guide_iso.outputs.routed_def.sha256"},
        ],
    },
}


def candidate_roots() -> list:
    """$GUIDE_ACCURACY_UPSTREAM_ROOT first, then every
    `git worktree list --porcelain` path (host-side, no timeout),
    deduplicated, self included."""
    roots = []
    env = os.environ.get("GUIDE_ACCURACY_UPSTREAM_ROOT")
    if env:
        roots.append(Path(env).expanduser())
    try:
        cp = subprocess.run(
            ["git", "-C", str(REPO_ROOT), "worktree", "list", "--porcelain"],
            capture_output=True,
        )
        if cp.returncode == 0:
            for line in cp.stdout.decode("utf-8", "replace").splitlines():
                if line.startswith("worktree "):
                    roots.append(Path(line[len("worktree "):]))
    except OSError:
        pass
    seen = set()
    out = []
    for r in roots:
        try:
            key = str(r.resolve())
        except OSError:
            key = str(r)
        if key in seen or not r.is_dir():
            continue
        seen.add(key)
        out.append(r)
    return out


def _score_root(design: str, root: Path, census) -> dict:
    """Score one candidate root for one design: per manifest file
    present/sha256_match/sha256_mismatch. Hashing happens only when
    the complete set is present; the first mismatch short-circuits."""
    spec = UPSTREAM_MANIFEST[design]
    base = root / spec["prefix"]
    files = []
    all_present = True
    for f in spec["files"]:
        src = base / f["upstream"]
        expected = dig(census, f["oracle"]) if census else None
        rec = {
            "staged": f["staged"],
            "upstream": f["upstream"],
            "source_path": str(src),
            "present": src.is_file(),
            "bytes": src.stat().st_size if src.is_file() else None,
            "sha256_expected": expected,
            "sha256_source": None,
            "match": None,
        }
        files.append(rec)
        if not rec["present"]:
            all_present = False
    if not all_present:
        return {"root": str(root), "eligible": False,
                "reason": "incomplete upstream set", "files": files}
    eligible = True
    for rec, f in zip(files, spec["files"]):
        src = base / f["upstream"]
        sha = sha256_file(src)
        rec["sha256_source"] = sha
        if rec["sha256_expected"] is None:
            rec["match"] = None
            rec["oracle_missing"] = True
            eligible = False
        else:
            rec["match"] = sha == rec["sha256_expected"]
            if not rec["match"]:
                eligible = False
                return {"root": str(root), "eligible": False,
                        "reason": "sha256 mismatch", "files": files}
    return {"root": str(root), "eligible": eligible,
            "reason": "all files sha256-verified" if eligible
            else "oracle field missing", "files": files}


def resolve_upstream() -> dict:
    """Per design: score every candidate root, copy the first eligible
    root's files into runs/guide-accuracy-probe/upstream/<design>/…,
    re-hash the staged copies. Never writes outside UPSTREAM_DIR."""
    roots = candidate_roots()
    out = {}
    for design, spec in UPSTREAM_MANIFEST.items():
        census = _load_oracle_census(spec["census"])
        scored = [_score_root(design, r, census) for r in roots]
        winner = next((s for s in scored if s["eligible"]), None)
        rejected = [s for s in scored if s is not winner]
        rec = {
            "source_root": None,
            "source_worktree": None,
            "census_oracle": rel_design(spec["census"]),
            "regeneration": spec["regeneration"],
            "files": [],
            "rejected_roots": [
                {"root": s["root"], "reason": s["reason"],
                 "files": [
                     {"staged": f["staged"], "upstream": f["upstream"],
                      "present": f["present"],
                      "sha256_expected": f["sha256_expected"],
                      "sha256_source": f["sha256_source"],
                      "match": f["match"]}
                     for f in s["files"]]}
                for s in rejected
            ],
            "status": "missing",
        }
        if winner is not None:
            root = Path(winner["root"])
            base = root / spec["prefix"]
            staged_files = []
            copy_ok = True
            for f in spec["files"]:
                src = base / f["upstream"]
                dst = UPSTREAM_DIR / design / f["staged"]
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, dst)
                src_sha = sha256_file(src)
                dst_sha = sha256_file(dst)
                expected = dig(census, f["oracle"]) if census else None
                staged_files.append({
                    "staged": f["staged"],
                    "upstream": f["upstream"],
                    "source_root": str(root),
                    "bytes": dst.stat().st_size,
                    "sha256_expected": expected,
                    "sha256_source": src_sha,
                    "sha256_staged": dst_sha,
                    "match": bool(
                        dst_sha == src_sha
                        and (expected is None or dst_sha == expected)),
                })
                if not staged_files[-1]["match"]:
                    copy_ok = False
            rec.update({
                "source_root": str(root),
                "source_worktree": str(root),
                "files": staged_files,
                "status": "ok" if copy_ok else "mismatch",
            })
        elif any(s["reason"] == "sha256 mismatch" for s in scored):
            # All-present-but-mismatched roots exist — a corrupt/stale
            # upstream is a finding, distinct from absent artifacts.
            rec["status"] = "mismatch"
            for s in scored:
                if s["reason"] == "sha256 mismatch":
                    rec.setdefault("mismatch_evidence", []).append(
                        {"root": s["root"],
                         "files": [
                             {"staged": f["staged"],
                              "sha256_expected": f["sha256_expected"],
                              "sha256_source": f["sha256_source"]}
                             for f in s["files"]
                             if f["match"] is False]})
        out[design] = rec
    return out


def committed_verdict(records: list, derived: dict, upstream: dict) -> str:
    if any(not r["present"] for r in records):
        return "missing"
    if any(r["match"] is False for r in records):
        return "mismatch"
    # Oracle-backed inputs whose oracle field went missing are a
    # mismatch, not a silent pass.
    if any(r.get("oracle_status") == "oracle_field_missing"
           for r in records):
        return "mismatch"
    if derived.get("match") is False or derived.get("expected_sha256") is None:
        # A missing oracle field is a census-contract break, not an
        # absent input — mismatch either way.
        return "mismatch"
    for design, rec in upstream.items():
        if rec["status"] == "missing":
            return "missing"
        if rec["status"] == "mismatch":
            return "mismatch"
        if any(not f["match"] for f in rec["files"]):
            return "mismatch"
    return "ok"


def cmd_artifacts() -> int:
    ART_DIR.mkdir(parents=True, exist_ok=True)
    DERIVED_DIR.mkdir(parents=True, exist_ok=True)
    derived = _derive_cts_sdc()
    records = measure_committed_inputs()
    upstream = resolve_upstream()
    verdict = committed_verdict(records, derived, upstream)
    payload = {
        "verdict": verdict,
        "generated_at": iso_now(),
        "probe": "jpeg-guide-accuracy-probe",
        "derived": derived,
        "committed": records,
        "upstream": upstream,
    }
    tmp = ART_DIR / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    print(verdict)
    return 0 if verdict == "ok" else 1


def artifacts_verdict_now() -> str:
    data = read_json(ARTIFACTS_JSON)
    if not isinstance(data, dict):
        return "missing"
    return str(data.get("verdict") or "missing")


def artifacts_block() -> dict | None:
    return read_json(ARTIFACTS_JSON) if ARTIFACTS_JSON.is_file() else None


# ---------------------------------------------------------------------------
# guide-spef — host-side grus-eda sta --parasitics guide --spef-out runs
# ---------------------------------------------------------------------------

# (design, chain) -> (staged legalized DEF, upstream guide, design SDC)
def _grus_spef_inputs(design: str, chain: str):
    if design == "jpeg":
        return (
            UPSTREAM_DIR / "jpeg" / "ours" / "jpeg.cts.legalized.def",
            UPSTREAM_DIR / "jpeg" / "ours" / "jpeg.ours.guide",
            CTS_SDC,
        )
    return (
        UPSTREAM_DIR / "picorv32" / "legalized.def",
        UPSTREAM_DIR / "picorv32" / "guide_iso" / "picorv32.guiso.guide",
        PICO_SDC,
    )


RE_STA_SKIPPED = re.compile(
    r"^skipped: (\d+)/(\d+) arcs \(([^)]+)\), (\d+)/(\d+) endpoints "
    r"\(([^)]+)\)", re.M)


def parse_skipped_summary(text: str) -> dict:
    """grus-eda sta's end-of-run skip summary (stdout, main.rs
    print_skip_summary): `skipped: none` / `skipped: none affecting
    reported timing` / `skipped: N/M arcs (..), N/M endpoints (..)`
    followed by two-space-indented category lines and four-space
    `endpoint ...` detail lines. Categories are captured for both
    the clean-deferred and the nonzero cases."""
    out = {"line": None, "arcs_skipped": None, "arcs_total": None,
           "endpoints_skipped": None, "endpoints_total": None,
           "categories": [], "endpoint_details": 0}
    m = re.search(r"^skipped: (.+)$", text, re.M)
    if not m:
        return out
    out["line"] = m.group(0).strip()
    counts = RE_STA_SKIPPED.match(out["line"])
    if counts:
        out.update({
            "arcs_skipped": inum(counts.group(1)),
            "arcs_total": inum(counts.group(2)),
            "endpoints_skipped": inum(counts.group(4)),
            "endpoints_total": inum(counts.group(5)),
        })
    tail = text[m.end():].splitlines()
    for ln in tail:
        if ln.startswith("    "):
            if ln.strip().startswith("endpoint "):
                out["endpoint_details"] += 1
            continue
        if ln.startswith("  ") and ln.strip():
            out["categories"].append(ln.strip()[:200])
        elif ln.strip():
            break
    return out


def _run_grus_sta(design: str, chain: str) -> dict:
    def_path, guide_path, sdc_path = _grus_spef_inputs(design, chain)
    spef_out = SPEF_DIR / f"{design}.{chain}.guide.spef"
    tag = f"{design}.{chain}"
    out_log = GUIDE_SPEF_DIR / f"{tag}.stdout.log"
    err_log = GUIDE_SPEF_DIR / f"{tag}.stderr.log"
    rec = {
        "design": design,
        "chain": chain,
        "guide_engine": GUIDE_ENGINE[(design, chain)],
        "ran": False,
        "completed": False,
        "inputs": {
            "def": {"path": rel_design(def_path),
                    "present": def_path.is_file(),
                    "sha256": (sha256_file(def_path)
                               if def_path.is_file() else None)},
            "guide": {"path": rel_design(guide_path),
                      "present": guide_path.is_file(),
                      "sha256": (sha256_file(guide_path)
                                 if guide_path.is_file() else None)},
            "sdc": {"path": rel_design(sdc_path),
                    "present": sdc_path.is_file(),
                    "sha256": (sha256_file(sdc_path)
                               if sdc_path.is_file() else None)},
        },
        "argv": None,
        "exit_code": None,
        "runtime_s": None,
        "stdout_log": rel_design(out_log),
        "stderr_log": rel_design(err_log),
        "spef": None,
        "skipped_summary": None,
        "first_error": None,
    }
    missing = [k for k, v in rec["inputs"].items() if not v["present"]]
    if missing or not GRUS.is_file():
        rec["skip_reason"] = (
            f"missing inputs: {', '.join(missing)}" if missing
            else f"grus-eda binary absent: {GRUS}")
        return rec
    argv = [
        str(GRUS), "sta",
        "--lib", str(LIB),
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(def_path),
        "--sdc", str(sdc_path),
        "--parasitics", "guide",
        "--guide", str(guide_path),
        "--spef-out", str(spef_out),
    ]
    rec["argv"] = ["grus-eda"] + [
        logical_path(Path(a)) if a.startswith("/") else a
        for a in argv[1:]
    ]
    rec["ran"] = True
    SPEF_DIR.mkdir(parents=True, exist_ok=True)
    spef_out.unlink(missing_ok=True)
    t0 = time.monotonic()
    try:
        cp = subprocess.run(argv, capture_output=True)
        rc = cp.returncode
        out_b, err_b = cp.stdout, cp.stderr
    except OSError as e:
        rc = None
        out_b, err_b = b"", str(e).encode()
    rec["runtime_s"] = round(time.monotonic() - t0, 3)
    rec["exit_code"] = rc
    out_text = out_b.decode("utf-8", "replace")
    err_text = err_b.decode("utf-8", "replace")
    out_log.write_text(out_text)
    err_log.write_text(err_text)
    rec["skipped_summary"] = parse_skipped_summary(out_text)
    if rc not in (None, 0):
        err_lines = [ln for ln in (out_text + "\n" + err_text).splitlines()
                     if ln.strip()]
        rec["first_error"] = (
            next((ln.strip()[:300] for ln in err_lines
                  if re.search(r"(?i)(error|fail|panic)", ln)),
                 err_lines[-1][:300] if err_lines else None))
    if spef_out.is_file():
        rec["spef"] = {
            "path": rel_design(spef_out),
            "bytes": spef_out.stat().st_size,
            "sha256": sha256_file(spef_out),
        }
    rec["completed"] = bool(
        rc == 0 and rec["spef"] is not None
        and rec["spef"]["bytes"] > 0)
    return rec


def cmd_guide_spef() -> int:
    GUIDE_SPEF_DIR.mkdir(parents=True, exist_ok=True)
    SPEF_DIR.mkdir(parents=True, exist_ok=True)
    if artifacts_verdict_now() != "ok":
        (GUIDE_SPEF_DIR / "skipped.txt").write_text(
            "skipped: artifacts verdict != ok — run "
            "guide_accuracy_probe.sh artifacts first\n")
        print("guide-spef: skipped (artifacts verdict != ok)")
        return 1
    build = {"argv": "cargo build --release -p grus-eda",
             "exit_code": None, "runtime_s": None,
             "log_path": rel_design(GUIDE_SPEF_DIR / "cargo-build.log")}
    log_path = GUIDE_SPEF_DIR / "cargo-build.log"
    t0 = time.monotonic()
    try:
        cp = subprocess.run(
            ["cargo", "build", "--release", "-p", "grus-eda"],
            cwd=REPO_ROOT, capture_output=True)
        build["exit_code"] = cp.returncode
        log_path.write_text(
            cp.stdout.decode("utf-8", "replace")
            + cp.stderr.decode("utf-8", "replace"))
    except OSError as e:
        build["exit_code"] = None
        log_path.write_text(str(e))
    build["runtime_s"] = round(time.monotonic() - t0, 3)
    runs = {}
    if build["exit_code"] == 0:
        for design, chain in GRUS_SPEF_CHAINS:
            tag = f"{design}.{chain}"
            print(f"guide-spef: grus-eda sta {tag} ...", flush=True)
            runs[tag] = _run_grus_sta(design, chain)
            print(f"  exit={runs[tag]['exit_code']} "
                  f"runtime={runs[tag]['runtime_s']}s "
                  f"completed={runs[tag]['completed']}", flush=True)
    else:
        for design, chain in GRUS_SPEF_CHAINS:
            tag = f"{design}.{chain}"
            runs[tag] = {
                "design": design, "chain": chain,
                "guide_engine": GUIDE_ENGINE[(design, chain)],
                "ran": False, "completed": False,
                "skip_reason": "cargo build --release -p grus-eda failed",
            }
    payload = {
        "generated_at": iso_now(),
        "probe": "jpeg-guide-accuracy-probe",
        "build": build,
        "runs": runs,
    }
    tmp = GUIDE_SPEF_JSON.with_suffix(".tmp")
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, GUIDE_SPEF_JSON)
    print(f"wrote {rel_design(GUIDE_SPEF_JSON)}")
    return 0


# ---------------------------------------------------------------------------
# surfaces-meta — the 8-leg manifest the container phase consumes
# ---------------------------------------------------------------------------


def _upstream_host(design: str, rel: str) -> Path:
    return UPSTREAM_DIR / design / rel


def surface_leg_specs() -> list:
    """The 8-leg surface matrix (surfaces.md) with host paths; the
    manifest emitter maps them to container paths."""
    legs = []
    for design in ("jpeg", "picorv32"):
        for chain in CHAINS[design]:
            for stage in ("guide", "routed"):
                if stage == "routed":
                    mode = "routed"
                    guide_file = None
                    guide_spef = None
                elif GUIDE_ENGINE[(design, chain)] == "grus":
                    mode = "guide_ours_spef"
                    guide_file = None
                    guide_spef = SPEF_DIR / f"{design}.{chain}.guide.spef"
                else:
                    mode = "guide_ref"
                    guide_spef = None
                    if design == "jpeg":
                        guide_file = _upstream_host(
                            "jpeg", f"{chain}/jpeg.{chain}.guide")
                    elif chain == "refval":
                        guide_file = _upstream_host(
                            "picorv32", "refval/picorv32.refval.guide")
                    else:
                        # The staged basename is picorv32.guiso.guide
                        # (the ablation probe's guide-iso product), not
                        # picorv32.guide_iso.guide.
                        guide_file = _upstream_host(
                            "picorv32", "guide_iso/picorv32.guiso.guide")
                if design == "jpeg":
                    if stage == "guide":
                        def_host = _upstream_host(
                            "jpeg", f"{chain}/jpeg.cts.legalized.def")
                    else:
                        def_host = _upstream_host(
                            "jpeg",
                            f"{chain}/jpeg.drt.{'ours' if chain == 'ours' else 'ref'}.def")
                else:
                    if stage == "guide":
                        def_host = _upstream_host(
                            "picorv32", "legalized.def")
                    elif chain == "refval":
                        def_host = _upstream_host(
                            "picorv32", "refval/picorv32.drt.refval.def")
                    else:
                        def_host = _upstream_host(
                            "picorv32", "guide_iso/picorv32.drt.guiso.def")
                legs.append({
                    "design": design,
                    "chain": chain,
                    "stage": stage,
                    "mode": mode,
                    "def": def_host,
                    "sdc": DESIGN_SDC[design],
                    "guide_file": guide_file,
                    "guide_spef": guide_spef,
                    "rcx_rules": RCX_RULES,
                    "surface_dir": SURF_DIR / design / chain / stage,
                })
    return legs


def _leg_cpath(p: Path | None) -> str | None:
    """Host -> container path. PDK files go through the /pdk/sky130A
    alias (the same spelling flow_probe.sh's resolve_pdk produces
    inside the container — ~/.ciel/sky130A is a symlink into the Ciel
    store and container_path would resolve it to the versioned real
    path; the alias keeps the generated Tcl byte-comparable with the
    source probes' analysis Tcls)."""
    if p is None:
        return None
    try:
        rel = p.resolve().relative_to(SKY130_DIR.resolve())
        return "/pdk/sky130A/" + str(rel)
    except (ValueError, OSError):
        pass
    return container_path(p)


def _leg_container_record(leg: dict) -> dict:
    def cpath(p):
        return _leg_cpath(p)
    # Mode-aware required inputs (surfaces.md): routed needs DEF+SDC+
    # RCX rules; guide_ref adds the upstream guide; guide_ours_spef
    # adds the host-side grus SPEF. rcx_rules/guide_* paths are still
    # emitted for every leg — the Tcl substitutes all tokens
    # uniformly even when a mode's block does not use them.
    inputs = {
        "def": leg["def"].is_file(),
        "sdc": leg["sdc"].is_file(),
    }
    if leg["mode"] == "routed":
        inputs["rcx_rules"] = leg["rcx_rules"].is_file()
    elif leg["mode"] == "guide_ref":
        inputs["guide_file"] = (
            leg["guide_file"].is_file()
            if leg["guide_file"] is not None else False)
    else:
        inputs["guide_spef"] = (
            leg["guide_spef"].is_file()
            if leg["guide_spef"] is not None else False)
    missing = [k for k, v in inputs.items() if not v]
    return {
        "design": leg["design"],
        "chain": leg["chain"],
        "stage": leg["stage"],
        "mode": leg["mode"],
        "surface_dir": cpath(leg["surface_dir"]),
        "def": cpath(leg["def"]),
        "sdc": cpath(leg["sdc"]),
        "guide_file": cpath(leg["guide_file"]),
        "guide_spef": cpath(leg["guide_spef"]),
        "out_spef": cpath(leg["surface_dir"] / "guide.parasitics.spef")
        if leg["mode"] == "guide_ref" else None,
        "rcx_rules": cpath(leg["rcx_rules"]),
        "lib": cpath(LIB),
        "tlef": cpath(TLEF),
        "lef": cpath(LEF),
        "missing_inputs": missing,
    }


def cmd_surfaces_meta() -> int:
    legs = [_leg_container_record(l) for l in surface_leg_specs()]
    payload = {
        "generated_at": iso_now(),
        "probe": "jpeg-guide-accuracy-probe",
        "container_image": IMAGE,
        "legs": legs,
    }
    print(json.dumps(payload, indent=2))
    return 0


# ---------------------------------------------------------------------------
# surface capture parsing (compare phase)
# ---------------------------------------------------------------------------


def _typed_scalars(raw: dict) -> dict:
    out = {}
    for k in SCALAR_KEYS:
        v = raw.get(k)
        if k in SCALAR_FLOAT_KEYS:
            out[k] = fnum(v)
        else:
            out[k] = inum(v)
    return out


def parse_endpoints_tsv(path: Path):
    """endpoints.tsv -> {pin: {metric: float|None}} plus row count.
    Columns: pin, max_arr_ns, max_req_ns, max_slack_ns, min_arr_ns,
    min_req_ns, min_slack_ns ('-' = no min-corner path)."""
    out = {"rows": 0, "pins": {}, "malformed": 0}
    text = read_text(path)
    if not text:
        return out
    for line in text.splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 7:
            out["malformed"] += 1
            continue
        pin = parts[0]
        vals = {}
        for i, metric in enumerate(
                ["max_arr_ns", "max_req_ns", "max_slack_ns",
                 "min_arr_ns", "min_req_ns", "min_slack_ns"], start=1):
            tok = parts[i].strip()
            vals[metric] = None if tok == "-" else fnum(tok)
        out["pins"][pin] = vals
        out["rows"] += 1
    return out


def _surface_spef_stamp(leg: dict) -> dict | None:
    """Mode-dependent SPEF provenance: routed -> routed.parasitics.spef
    (OpenRCX write_spef output), guide_ref -> guide.parasitics.spef
    (estimate_parasitics -spef_file output), guide_ours_spef -> the
    host-side grus sta --spef-out input."""
    d = leg["surface_dir"]
    mode = leg["mode"]
    if mode == "routed":
        p = d / "routed.parasitics.spef"
        role = "output"
    elif mode == "guide_ref":
        p = d / "guide.parasitics.spef"
        role = "output"
    else:
        p = SPEF_DIR / f"{leg['design']}.{leg['chain']}.guide.spef"
        role = "input"
    if not p.is_file():
        return None
    return {"path": rel_design(p), "bytes": p.stat().st_size,
            "sha256": sha256_file(p), "role": role}


def _leg_required_inputs(leg: dict) -> dict:
    """Host paths the leg consumes — for skip-class attribution and
    sha256 provenance."""
    return {
        "def": leg["def"],
        "sdc": leg["sdc"],
        "guide_file": leg["guide_file"],
        "guide_spef": leg["guide_spef"],
        "rcx_rules": leg["rcx_rules"],
    }


def build_surface_record(leg: dict) -> dict:
    d = leg["surface_dir"]
    rec = {
        "design": leg["design"],
        "chain": leg["chain"],
        "stage": leg["stage"],
        "mode": leg["mode"],
        "dir": rel_design(d),
        "ran": False,
        "ok": False,
        "parse_status": "not_run",
        "skipped_reason": None,
        "openroad_surface": {
            "command": None, "exit_code": None, "runtime_s": None,
            "log_path": None, "exit_present": False,
        },
        "tcl": None,
        "stage_times": {f"{s}_ms": None for s in SURFACE_STAGES},
        "stages_completed": [],
        "scalars": {},
        "scalars_parse_status": "unavailable",
        "endpoint_counts": None,
        "endpoints_tsv": None,
        "spef": None,
        "input_sha256": {},
        "warnings": [],
        "blocking_class": None,
    }
    skip = read_text(d / "skipped.txt").strip()
    if skip:
        rec["skipped_reason"] = skip
        rec["parse_status"] = "skipped"
        return rec

    cap = cap_exit(d, "openroad_surface")
    rec["ran"] = cap["exit_present"]
    rec["openroad_surface"].update({
        "command": cap["command"],
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
        "exit_present": cap["exit_present"],
    })
    log_text = cap["log_text"] or ""

    tcl_path = d / "surface.tcl"
    if tcl_path.is_file():
        rec["tcl"] = {"path": rel_design(tcl_path),
                      "sha256": sha256_file(tcl_path)}

    # findall yields (stage, ms) — the stage capture excludes the
    # literal "_ms" suffix in the marker.
    times = dict(RE_SURFACE_TIME.findall(log_text))
    for s in SURFACE_STAGES:
        if s in times:
            rec["stage_times"][f"{s}_ms"] = inum(times[s])
            rec["stages_completed"].append(s)

    scalars_path = d / "analysis_scalars.tcl"
    raw = parse_scalars(scalars_path)
    rec["scalars"] = _typed_scalars(raw)
    missing = [k for k in SCALAR_KEYS
               if rec["scalars"].get(k) is None]
    rec["scalars_parse_status"] = (
        "ok" if not missing
        else "partial" if raw else "unavailable")
    if missing:
        rec["warnings"].append(
            f"scalar keys missing/unparsable: {', '.join(missing[:6])}")

    tsv_path = d / "endpoints.tsv"
    eps = parse_endpoints_tsv(tsv_path)
    rec["endpoints_tsv"] = (
        {"path": rel_design(tsv_path), "rows": eps["rows"],
         "malformed": eps["malformed"],
         "bytes": tsv_path.stat().st_size,
         "sha256": sha256_file(tsv_path)}
        if tsv_path.is_file() else None)
    m_max = RE_ENDPOINTS_MAX.search(log_text)
    m_min = RE_ENDPOINTS_MIN.search(log_text)
    m_miss = RE_MISSING_MIN.search(log_text)
    rec["endpoint_counts"] = {
        "max": inum(m_max.group(1)) if m_max else None,
        "min": inum(m_min.group(1)) if m_min else None,
        "missing_min": inum(m_miss.group(1)) if m_miss else None,
        "tsv_rows": eps["rows"],
    }
    if eps["malformed"]:
        rec["warnings"].append(
            f"endpoints.tsv malformed rows: {eps['malformed']}")

    rec["spef"] = _surface_spef_stamp(leg)

    for name, p in _leg_required_inputs(leg).items():
        if p is not None and p.is_file():
            rec["input_sha256"][name] = sha256_file(p)

    exit_code = cap["exit_code"]
    all_stages = all(s in rec["stages_completed"] for s in SURFACE_STAGES)
    endpoints_ok = bool(
        rec["endpoint_counts"]
        and (rec["endpoint_counts"]["max"] or 0) > 0
        and eps["rows"] > 0)
    rec["ok"] = bool(
        exit_code == 0 and all_stages and endpoints_ok
        and not missing)
    rec["openroad_surface"]["ok"] = rec["ok"]
    if not rec["ran"]:
        rec["parse_status"] = "not_run"
    elif rec["ok"]:
        rec["parse_status"] = "ok"
    elif exit_code == 0 and all_stages:
        rec["parse_status"] = "partial"
    else:
        rec["parse_status"] = "failed"
    return rec


# ---------------------------------------------------------------------------
# endpoint pairing + error distributions (Q1/Q2/Q3)
# ---------------------------------------------------------------------------


def _percentile(sorted_vals: list, q: float):
    """Linear-interpolation percentile — rank q*(n-1), floor/ceil
    interpolation (the cts-probe documented convention, ~6 lines
    stdlib, no numpy)."""
    n = len(sorted_vals)
    if n == 0:
        return None
    if n == 1:
        return sorted_vals[0]
    rank = q * (n - 1)
    lo = int(rank)
    hi = min(lo + 1, n - 1)
    frac = rank - lo
    return sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * frac


def _round_or_none(v, nd=6):
    return round(v, nd) if v is not None else None


def _dist_block(errs: list) -> dict:
    """errs = [(pin, err, estimate, routed)] — signed and absolute
    distributions plus the argmax-|err| worst record."""
    signed = sorted(e[1] for e in errs)
    absol = sorted(abs(e[1]) for e in errs)
    worst = None
    if errs:
        w = max(errs, key=lambda e: abs(e[1]))
        worst = {"pin": w[0], "estimate": _round_or_none(w[2]),
                 "routed": _round_or_none(w[3]),
                 "err": _round_or_none(w[1])}
    return {
        "n": len(errs),
        "signed": {
            "n": len(signed),
            "min": _round_or_none(signed[0]) if signed else None,
            "max": _round_or_none(signed[-1]) if signed else None,
            "median": _round_or_none(_percentile(signed, 0.50)),
            "p90": _round_or_none(_percentile(signed, 0.90)),
        },
        "abs": {
            "n": len(absol),
            "median": _round_or_none(_percentile(absol, 0.50)),
            "p90": _round_or_none(_percentile(absol, 0.90)),
            "max": _round_or_none(absol[-1]) if absol else None,
        },
        "worst": worst,
    }


def _scalars_delta(est: dict, routed: dict) -> dict:
    """estimate scalars - routed scalars: the four WNS/TNS decision
    deltas plus wcs/lat context."""
    out = {}
    for k in SCALAR_KEYS:
        e, r = est.get(k), routed.get(k)
        out[k] = (_round_or_none(e - r)
                  if e is not None and r is not None else None)
    return out


def pair_endpoints(est_rec: dict, routed_rec: dict,
                   est_label: str, routed_label: str) -> dict:
    """Pair two surface records' endpoints.tsv dumps by pin name and
    score the four endpoint metrics. err = estimate - routed
    (positive = guide over-estimates delay / under-estimates slack)."""
    est_eps = parse_endpoints_tsv(_surface_eps_path(est_rec))
    routed_eps = parse_endpoints_tsv(_surface_eps_path(routed_rec))
    est_pins = est_eps["pins"]
    routed_pins = routed_eps["pins"]
    est_keys = set(est_pins)
    routed_keys = set(routed_pins)
    metrics = {}
    for m in ENDPOINT_METRICS:
        errs = []
        missing_value = 0
        for pin in sorted(est_keys & routed_keys):
            e = est_pins[pin].get(m)
            r = routed_pins[pin].get(m)
            if e is None or r is None:
                missing_value += 1
                continue
            errs.append((pin, e - r, e, r))
        blk = _dist_block(errs)
        blk["missing_value"] = missing_value
        metrics[m] = blk
    return {
        "ok": True,
        "estimate_surface": est_label,
        "routed_surface": routed_label,
        "pins": {
            "estimate_rows": est_eps["rows"],
            "routed_rows": routed_eps["rows"],
            "paired": len(est_keys & routed_keys),
            "estimate_only": len(est_keys - routed_keys),
            "routed_only": len(routed_keys - est_keys),
        },
        "metrics": metrics,
        "wns_tns_deltas": _scalars_delta(
            est_rec.get("scalars") or {}, routed_rec.get("scalars") or {}),
    }


def _surface_eps_path(rec: dict) -> Path:
    """Surface records store dir as a rel_design path; resolve back."""
    return HERE / rec["dir"] / "endpoints.tsv"


def _pair_or_reason(est_rec, routed_rec, est_label, routed_label):
    if not isinstance(est_rec, dict) or not est_rec.get("ok"):
        return {"ok": False,
                "reason": f"estimate surface {est_label} not ok "
                          f"(parse_status="
                          f"{(est_rec or {}).get('parse_status')})"}
    if not isinstance(routed_rec, dict) or not routed_rec.get("ok"):
        return {"ok": False,
                "reason": f"routed surface {routed_label} not ok "
                          f"(parse_status="
                          f"{(routed_rec or {}).get('parse_status')})"}
    return pair_endpoints(est_rec, routed_rec, est_label, routed_label)


# ---------------------------------------------------------------------------
# comparison assembly
# ---------------------------------------------------------------------------


def build_surfaces() -> dict:
    """{(design, chain, stage): surface record} for all 8 legs."""
    out = {}
    for leg in surface_leg_specs():
        key = (leg["design"], leg["chain"], leg["stage"])
        out[key] = build_surface_record(leg)
    return out


def _leg_blocking_class(leg_spec: dict, rec: dict,
                        artifacts_ok: bool,
                        guide_spef_missing: bool) -> str | None:
    """Per-leg first_blocking_class contribution (census.md taxonomy).
    None = leg ok."""
    if not artifacts_ok:
        return "artifact_acquisition"
    if rec.get("skipped_reason"):
        if leg_spec["mode"] == "guide_ours_spef" and guide_spef_missing:
            return "guide_spef"
        return "artifact_acquisition"
    if not rec.get("ran"):
        return "analysis_crash"
    stages = set(rec.get("stages_completed") or [])
    if "read_inputs" not in stages:
        return "def_parse"
    if "parasitics" not in stages:
        return "parasitics"
    if "metrics" not in stages or "endpoints" not in stages:
        return "analysis_crash"
    if (rec.get("openroad_surface") or {}).get("exit_code") not in (None, 0):
        return "analysis_crash"
    ec = rec.get("endpoint_counts") or {}
    if not ((ec.get("max") or 0) > 0
            and (rec.get("endpoints_tsv") or {}).get("rows", 0) > 0):
        return "endpoint_dump"
    if rec.get("scalars_parse_status") != "ok":
        return "output_parse"
    return None


def tcl_identical_modulo_paths(surfaces: dict) -> dict:
    """Within each parasitic mode the generated surface.tcl files must
    be identical modulo /work/-rooted paths (the flow-probe
    tcl_identical_modulo_def_path precedent, adapted: modes differ by
    construction so only within-mode identity is asserted)."""
    out = {}
    for mode in ("guide_ours_spef", "guide_ref", "routed"):
        tcls = []
        for (design, chain, stage), rec in surfaces.items():
            if rec.get("mode") != mode:
                continue
            tcl = rec.get("tcl") or {}
            path = HERE / tcl["path"] if tcl.get("path") else None
            if path and path.is_file():
                tcls.append(read_text(path))
        if len(tcls) < 2:
            out[mode] = None
            continue
        blanked = [
            "\n".join(ln for ln in t.splitlines() if "/work/" not in ln)
            for t in tcls
        ]
        out[mode] = all(b == blanked[0] for b in blanked)
    return out


def build_design_block(design: str, surfaces: dict) -> dict:
    chains = {}
    for chain in CHAINS[design]:
        guide = surfaces.get((design, chain, "guide"))
        routed = surfaces.get((design, chain, "routed"))
        gvr = _pair_or_reason(guide, routed, "guide", "routed")
        chains[chain] = {
            "guide_engine": GUIDE_ENGINE[(design, chain)],
            "guide": guide,
            "routed": routed,
            "guide_vs_routed": gvr,
        }
    chain_names = list(CHAINS[design])
    cross = {}
    for i, a in enumerate(chain_names):
        for b in chain_names[i + 1:]:
            cross[f"{a}_guide_vs_{b}_routed"] = _pair_or_reason(
                surfaces.get((design, a, "guide")),
                surfaces.get((design, b, "routed")),
                "guide", "routed")
            cross[f"{b}_guide_vs_{a}_routed"] = _pair_or_reason(
                surfaces.get((design, b, "guide")),
                surfaces.get((design, a, "routed")),
                "guide", "routed")
    sdc = DESIGN_SDC[design]
    try:
        sdc_path = str(sdc.resolve().relative_to(HERE))
    except ValueError:
        sdc_path = logical_path(sdc)
    return {
        "chains": chains,
        "cross_prediction": cross,
        "sdc": {
            "path": sdc_path,
            "sha256": sha256_file(sdc) if sdc.is_file() else None,
        },
    }


def build_cross_design(designs: dict) -> dict:
    """Q5 compact per-design summary — evidence, not a gate."""
    out = {}
    for design, block in designs.items():
        chains_out = {}
        hints = []
        for chain, crec in (block.get("chains") or {}).items():
            gvr = crec.get("guide_vs_routed") or {}
            ms = ((gvr.get("metrics") or {}).get("max_slack_ns")) or {}
            ab = ms.get("abs") or {}
            wd = (gvr.get("wns_tns_deltas") or {}).get("wns_setup_ns")
            chains_out[chain] = {
                "guide_engine": crec.get("guide_engine"),
                "median_abs_err_max_slack_ns": ab.get("median"),
                "p90_abs_err_max_slack_ns": ab.get("p90"),
                "worst_abs_err_max_slack_ns": ab.get("max"),
                "wns_setup_delta_ns": wd,
            }
            if ab.get("median") is not None:
                hints.append(
                    f"{chain} ({crec.get('guide_engine')}): "
                    f"median |max_slack err| {ab.get('median')} ns, "
                    f"p90 {ab.get('p90')} ns, worst {ab.get('max')} ns")
        out[design] = {
            "guide_engines": {
                c: v.get("guide_engine")
                for c, v in (block.get("chains") or {}).items()},
            "median_abs_err_max_slack": {
                c: v["median_abs_err_max_slack_ns"]
                for c, v in chains_out.items()},
            "p90_abs_err_max_slack": {
                c: v["p90_abs_err_max_slack_ns"]
                for c, v in chains_out.items()},
            "worst_abs_err_max_slack": {
                c: v["worst_abs_err_max_slack_ns"]
                for c, v in chains_out.items()},
            "wns_setup_delta_ns": {
                c: v["wns_setup_delta_ns"]
                for c, v in chains_out.items()},
            "per_chain": chains_out,
            "verdict_hint": "; ".join(hints) if hints else None,
        }
    return out


def build_guide_overlap_context() -> dict:
    """Q4: quote (never recompute) the source censuses' overlap
    values."""
    flow = _load_oracle_census(FLOW_CENSUS) or {}
    abl = _load_oracle_census(ABLATION_CENSUS) or {}
    return {
        "jpeg": {
            "ours_vs_ref_box_weighted_overlap": dig(
                flow, "guides.comparison.ours_vs_ref."
                      "box_weighted_overlap"),
            "layer_aware_weighted_overlap": dig(
                flow, "guides.comparison.ours_vs_ref."
                      "layer_aware_weighted_overlap"),
            "source": "flow_probe_census.json#"
                      "guides.comparison.ours_vs_ref",
        },
        "picorv32": {
            "refval_vs_guide_iso_box_weighted_overlap": dig(
                abl, "guides.comparison.refval_vs_guide_iso."
                     "box_weighted_overlap"),
            "layer_aware_weighted_overlap": dig(
                abl, "guides.comparison.refval_vs_guide_iso."
                     "layer_aware_weighted_overlap"),
            "source": "flow_ablation_probe_census.json#"
                      "guides.comparison.refval_vs_guide_iso",
        },
    }


# routed-surface scalar mapping: our unqualified keys -> source
# census analysis.<leg>.routed_surface fields.
_RECHECK_MAP = {
    "wcs_setup": ("clock_skew", "wcs_setup"),
    "wcs_hold": ("clock_skew", "wcs_hold"),
    "lat_min": ("insertion_latency", "lat_min"),
    "lat_max": ("insertion_latency", "lat_max"),
    "sink_pins": ("insertion_latency", "sink_pins"),
    "wns_setup_ns": ("wns_tns", "wns_setup_ns_routed"),
    "tns_setup_ns": ("wns_tns", "tns_setup_ns_routed"),
    "wns_hold_ns": ("wns_tns", "wns_hold_ns_routed"),
    "tns_hold_ns": ("wns_tns", "tns_hold_ns_routed"),
}


def build_routed_recheck(surfaces: dict) -> dict:
    """Our routed surface's scalars minus the source census's
    routed-surface scalars — the byte-identical-DEF reproducibility
    control. Expected ~0; nonzero is a finding, recorded verbatim."""
    out = {}
    source_censuses = {
        "jpeg": _load_oracle_census(FLOW_CENSUS),
        "picorv32": _load_oracle_census(ABLATION_CENSUS),
    }
    for design in ("jpeg", "picorv32"):
        census = source_censuses.get(design) or {}
        for chain in CHAINS[design]:
            key = f"{design}.{chain}"
            rec = surfaces.get((design, chain, "routed")) or {}
            scalars = rec.get("scalars") or {}
            src = dig(census, f"analysis.{chain}.routed_surface") or {}
            deltas = {}
            ns_abs = []
            for our_key, (block, src_key) in _RECHECK_MAP.items():
                sv = dig(src, f"{block}.{src_key}")
                ov = scalars.get(our_key)
                delta = None
                if ov is not None and isinstance(sv, (int, float)):
                    delta = _round_or_none(ov - sv)
                    if our_key != "sink_pins" and delta is not None:
                        ns_abs.append(abs(delta))
                deltas[our_key] = {
                    "ours": ov, "source": sv, "delta": delta}
            out[key] = {
                "surface_ok": rec.get("ok"),
                "deltas": deltas,
                "max_abs_delta_ns": (
                    _round_or_none(max(ns_abs)) if ns_abs else None),
            }
    return out


def build_environment(surfaces: dict) -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    ver = read_text(SURF_DIR / "openroad.version.txt").splitlines()
    container_env = {}
    env_path = SURF_DIR / "container_env.txt"
    if env_path.is_file():
        for ln in read_text(env_path).splitlines():
            if "=" in ln:
                k, v = ln.split("=", 1)
                container_env[k.strip()] = v.strip()
    return {
        "python": platform.python_version(),
        "platform": host,
        "container_image": IMAGE,
        "openroad_version": ver[0].strip() if ver else None,
        "grus_eda_version": (
            tool_version([str(GRUS), "--version"]) if GRUS.is_file()
            else None),
        "grus_eda_binary": rel_design(GRUS) if GRUS.is_file() else None,
        "container_env": container_env or None,
    }


def _guide_spef_state() -> tuple:
    """(block, missing_tags) from guide-spef/guide_spef.json."""
    data = read_json(GUIDE_SPEF_JSON)
    if not isinstance(data, dict):
        return None, [f"{d}.{c}" for d, c in GRUS_SPEF_CHAINS]
    runs = data.get("runs") or {}
    missing = []
    for d, c in GRUS_SPEF_CHAINS:
        tag = f"{d}.{c}"
        rec = runs.get(tag) or {}
        spef = rec.get("spef") or {}
        if not (rec.get("completed") and spef.get("sha256")):
            missing.append(tag)
    return data, missing


def first_blocking_class(artifacts: dict, surfaces: dict) -> dict:
    """Ordered first-match across the pipeline (census.md taxonomy).
    `surfaces` is the tuple-keyed {(design, chain, stage): record}
    map — the same records comparison.json stores under _surfaces."""
    leg_specs = {(l["design"], l["chain"], l["stage"]): l
                 for l in surface_leg_specs()}
    artifacts_ok = (artifacts.get("verdict") == "ok")
    gspef_data, gspef_missing = _guide_spef_state()
    hits = []
    for key, rec in surfaces.items():
        spec = leg_specs.get(key) or {}
        spef_missing = (
            f"{key[0]}.{key[1]}" in gspef_missing
            if spec.get("mode") == "guide_ours_spef" else False)
        cls = _leg_blocking_class(spec, rec, artifacts_ok, spef_missing)
        if cls:
            hits.append((cls, f"{key[0]}.{key[1]}.{key[2]}",
                         _leg_evidence(rec, cls)))
    # guide-spef phase-level failure (build failed -> both grus legs
    # skipped) surfaces through the legs' own classes; an explicit
    # phase record short-circuits when nothing else hit earlier.
    if not hits:
        if gspef_data is not None:
            build = gspef_data.get("build") or {}
            if build.get("exit_code") not in (None, 0):
                hits.append(("guide_spef", "guide-spef.build",
                             f"cargo build exit={build.get('exit_code')}"))
        elif artifacts_ok:
            hits.append(("guide_spef", "guide-spef",
                         "guide_spef.json absent — phase not run"))
    for cls in BLOCKING_ORDER:
        for hit_cls, leg, evidence in hits:
            if hit_cls == cls:
                return {"class": cls, "leg": leg, "evidence": evidence}
    # Every leg ok -> none (BLOCKING_ORDER ends with "none" but no hit
    # carries it; fall through).
    if all((rec or {}).get("ok") for rec in surfaces.values()) \
            and len(surfaces) == 8 and artifacts_ok:
        return {"class": "none", "leg": None,
                "evidence": "all 8 surfaces ok; artifacts verdict ok"}
    return {"class": "output_parse", "leg": "compare",
            "evidence": "classifier/census inconsistency: no leg "
                        "failure class but not all surfaces ok"}


def _leg_evidence(rec: dict, cls: str) -> str:
    if cls == "artifact_acquisition":
        return (rec.get("skipped_reason")
                or "artifacts verdict != ok")[:300]
    if cls == "guide_spef":
        return (rec.get("skipped_reason")
                or "grus guide SPEF absent — see guide-spef/")[:300]
    if cls == "def_parse":
        return ("read_inputs SURFACE-TIME absent — failed at/before "
                "read_inputs completed")[:300]
    if cls == "parasitics":
        return ("parasitics SURFACE-TIME absent — failed inside the "
                "parasitics stage")[:300]
    if cls == "analysis_crash":
        cap = rec.get("openroad_surface") or {}
        if not rec.get("ran"):
            return "no openroad_surface process capture — leg not run"
        return (f"openroad exit={cap.get('exit_code')}; stages "
                f"{rec.get('stages_completed')}")[:300]
    if cls == "endpoint_dump":
        ec = rec.get("endpoint_counts") or {}
        return (f"endpoints.tsv rows="
                f"{(rec.get('endpoints_tsv') or {}).get('rows')} "
                f"ENDPOINTS_MAX={ec.get('max')}")[:300]
    if cls == "output_parse":
        return (f"scalars_parse_status="
                f"{rec.get('scalars_parse_status')}")[:300]
    return ""


def _surface_public(rec: dict) -> dict:
    """Compact surface record embedded in comparison/census."""
    return {
        "ok": rec.get("ok"),
        "parse_status": rec.get("parse_status"),
        "skipped_reason": rec.get("skipped_reason"),
        "exit": (rec.get("openroad_surface") or {}).get("exit_code"),
        "runtime_s": (rec.get("openroad_surface") or {}).get("runtime_s"),
        "stage_times": rec.get("stage_times"),
        "stages_completed": rec.get("stages_completed"),
        "scalars": rec.get("scalars"),
        "scalars_parse_status": rec.get("scalars_parse_status"),
        "endpoint_counts": rec.get("endpoint_counts"),
        "spef": rec.get("spef"),
        "tcl_sha256": (rec.get("tcl") or {}).get("sha256"),
        "def_sha256": (rec.get("input_sha256") or {}).get("def"),
        "sdc_sha256": (rec.get("input_sha256") or {}).get("sdc"),
        "warnings": rec.get("warnings"),
        "blocking_class": rec.get("blocking_class"),
    }


def build_warnings(artifacts: dict, designs: dict, surfaces: dict,
                   guide_spef: dict, recheck: dict,
                   tcl_ident: dict, comparison: dict) -> list:
    warns = []
    seen = set()

    def add(prefix, text):
        text = str(text).strip()
        if not text:
            return
        key = text[:200]
        if key in seen or len(warns) >= 40:
            return
        seen.add(key)
        warns.append(f"{prefix}: {text[:300]}")

    for f in (artifacts.get("committed") or []):
        if f.get("match") is False or not f.get("present"):
            add("inputs", f"committed input bad: {f.get('key')} "
                f"(present={f.get('present')} match={f.get('match')})")
    for design, rec in (artifacts.get("upstream") or {}).items():
        if rec.get("status") != "ok":
            add("upstream", f"{design}: status={rec.get('status')} "
                f"source_root={rec.get('source_root')}")
        for f in rec.get("files") or []:
            if f.get("match") is False:
                add("upstream", f"{design}:{f.get('staged')} sha256 "
                    f"mismatch expected={f.get('sha256_expected')} "
                    f"got={f.get('sha256_staged') or f.get('sha256_source')}")
    derived = artifacts.get("derived") or {}
    if derived.get("match") is False:
        add("derived", f"jpeg.cts.sdc sha256 {derived.get('sha256')} "
            f"!= oracle {derived.get('expected_sha256')}")

    for tag, rec in ((guide_spef or {}).get("runs") or {}).items():
        if rec.get("skip_reason"):
            add("guide-spef", f"{tag}: {rec['skip_reason']}")
        if rec.get("exit_code") not in (None, 0):
            add("guide-spef", f"{tag}: grus-eda sta exit="
                f"{rec.get('exit_code')}")
        ss = rec.get("skipped_summary") or {}
        if ss.get("arcs_skipped") or ss.get("endpoints_skipped"):
            add("guide-spef", f"{tag}: skipped "
                f"{ss.get('arcs_skipped')}/{ss.get('arcs_total')} arcs, "
                f"{ss.get('endpoints_skipped')}/"
                f"{ss.get('endpoints_total')} endpoints "
                f"categories={ss.get('categories')}")
        if rec.get("first_error"):
            add("guide-spef", f"{tag}: {rec['first_error']}")

    for key, rec in surfaces.items():
        tag = f"{key[0]}.{key[1]}.{key[2]}"
        if rec.get("skipped_reason"):
            add(tag, f"skipped: {rec['skipped_reason']}")
        for w in rec.get("warnings") or []:
            add(tag, w)
        ec = rec.get("endpoint_counts") or {}
        if ec.get("missing_min"):
            add(tag, f"missing_min endpoints (no min-corner path): "
                f"{ec['missing_min']}")

    # estimate_only / routed_only pin counts are data (cross-chain
    # endpoint-set differences), surfaced as warnings.
    for design, block in designs.items():
        for chain, crec in (block.get("chains") or {}).items():
            gvr = crec.get("guide_vs_routed") or {}
            pins = gvr.get("pins") or {}
            if pins.get("estimate_only") or pins.get("routed_only"):
                add(f"{design}.{chain}",
                    f"endpoint pairing: estimate_only="
                    f"{pins.get('estimate_only')} routed_only="
                    f"{pins.get('routed_only')}")
        for xname, xpair in (block.get("cross_prediction") or {}).items():
            if not (xpair or {}).get("ok"):
                add(design, f"{xname}: {(xpair or {}).get('reason')}")
            else:
                pins = xpair.get("pins") or {}
                if pins.get("estimate_only") or pins.get("routed_only"):
                    add(design, f"{xname}: estimate_only="
                        f"{pins.get('estimate_only')} routed_only="
                        f"{pins.get('routed_only')}")

    for mode, ok in (tcl_ident or {}).items():
        if ok is False:
            add("tcl", f"tcl_identical_modulo_paths.{mode} == false")

    for key, rec in (recheck or {}).items():
        mad = rec.get("max_abs_delta_ns")
        if mad:
            add("routed_recheck", f"{key}: max_abs_delta_ns={mad}")

    fbc = comparison.get("first_blocking") or {}
    if fbc.get("class") not in (None, "none"):
        add("blocking", f"first_blocking_class={fbc.get('class')} "
            f"({fbc.get('leg')}): {fbc.get('evidence')}")
    return warns[:40]


def comparison_inputs(artifacts: dict) -> dict:
    out = {"committed": [], "upstream": {}, "derived": {}}
    for f in artifacts.get("committed") or []:
        out["committed"].append({
            "key": f.get("key"), "sha256": f.get("sha256"),
            "oracle": f.get("oracle"), "match": f.get("match"),
            "present": f.get("present"),
        })
    for design, rec in (artifacts.get("upstream") or {}).items():
        out["upstream"][design] = {
            "source_root": rec.get("source_root"),
            "files": [
                {"staged": f.get("staged"), "upstream": f.get("upstream"),
                 "sha256": f.get("sha256_staged") or f.get("sha256_source"),
                 "match": f.get("match")}
                for f in rec.get("files") or []],
        }
    derived = artifacts.get("derived") or {}
    out["derived"]["jpeg.cts.sdc"] = {
        "sha256": derived.get("sha256"), "match": derived.get("match")}
    return out


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    artifacts = artifacts_block() or {"verdict": "missing"}
    surfaces = build_surfaces()
    designs = {d: build_design_block(d, surfaces) for d in ("jpeg", "picorv32")}
    guide_spef_data, _ = _guide_spef_state()
    guide_spef_runs = (guide_spef_data or {}).get("runs") or {}
    guide_spef_block = {
        tag: {k: v for k, v in rec.items() if k != "log_text"}
        for tag, rec in guide_spef_runs.items()}
    tcl_ident = tcl_identical_modulo_paths(surfaces)
    recheck = build_routed_recheck(surfaces)
    overlap = build_guide_overlap_context()
    for design, block in designs.items():
        block["guide_overlap_context"] = overlap.get(design)

    payload = {
        "generated_at": iso_now(),
        "probe": "jpeg-guide-accuracy-probe",
        "container_image": IMAGE,
        "artifacts_verdict": artifacts.get("verdict"),
        "tcl_identical_modulo_paths": tcl_ident,
        "environment": build_environment(surfaces),
        "inputs": comparison_inputs(artifacts),
        "artifacts": artifacts,
        "guide_spef": guide_spef_block,
        "guide_spef_build": (guide_spef_data or {}).get("build"),
        "designs": designs,
        "cross_design": build_cross_design(designs),
        "routed_recheck": recheck,
        "guide_overlap_context": overlap,
        "first_blocking": None,
        "warnings": [],
        "not_run": list(NOT_RUN),
        "_surfaces": {f"{k[0]}.{k[1]}.{k[2]}": v
                      for k, v in surfaces.items()},
    }
    fbc = first_blocking_class(artifacts, surfaces)
    payload["first_blocking"] = fbc
    payload["warnings"] = build_warnings(
        artifacts, designs, surfaces, guide_spef_block,
        recheck, tcl_ident, payload)
    # The bulky per-leg surface records stay available under _surfaces
    # for the census projection; comparison.json keeps them too — they
    # are the leg evidence the spec requires.
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    print(f"first_blocking_class: {fbc['class']} ({fbc.get('leg')})")
    return 0


# ---------------------------------------------------------------------------
# census — compact committed projection
# ---------------------------------------------------------------------------


def _census_surface(rec: dict) -> dict:
    pub = _surface_public(rec)
    return {
        "ok": pub["ok"],
        "parse_status": pub["parse_status"],
        "runtime_s": pub["runtime_s"],
        "stage_times": pub["stage_times"],
        "wns_setup_ns": (pub["scalars"] or {}).get("wns_setup_ns"),
        "tns_setup_ns": (pub["scalars"] or {}).get("tns_setup_ns"),
        "wns_hold_ns": (pub["scalars"] or {}).get("wns_hold_ns"),
        "tns_hold_ns": (pub["scalars"] or {}).get("tns_hold_ns"),
        "wcs_setup": (pub["scalars"] or {}).get("wcs_setup"),
        "wcs_hold": (pub["scalars"] or {}).get("wcs_hold"),
        "lat_min": (pub["scalars"] or {}).get("lat_min"),
        "lat_max": (pub["scalars"] or {}).get("lat_max"),
        "sink_pins": (pub["scalars"] or {}).get("sink_pins"),
        "endpoint_count": (pub["endpoint_counts"] or {}).get("max"),
        "spef_sha256": (pub["spef"] or {}).get("sha256"),
    }


def _census_dist(gvr: dict, metrics=("max_slack_ns",)) -> dict:
    """Project a pair block: full 4-metric detail for guide_vs_routed
    (Q1), max_slack_ns-only for cross-prediction cells (Q3)."""
    if not isinstance(gvr, dict) or not gvr.get("ok"):
        return {"ok": False, "reason": (gvr or {}).get("reason")}
    out = {"ok": True,
           "pins": gvr.get("pins"),
           "wns_tns_deltas": gvr.get("wns_tns_deltas")}
    for m in metrics:
        blk = (gvr.get("metrics") or {}).get(m)
        if blk is not None:
            out[m] = {
                "n": blk.get("n"),
                "signed": blk.get("signed"),
                "abs": blk.get("abs"),
                "worst": blk.get("worst"),
                "missing_value": blk.get("missing_value"),
            }
    return out


def cmd_census() -> int:
    comp = read_json(COMPARISON_JSON)
    comparison = comp if isinstance(comp, dict) else {}
    surfaces = comparison.get("_surfaces") or {}
    artifacts = comparison.get("artifacts") or {}

    designs_out = {}
    for design, block in (comparison.get("designs") or {}).items():
        chains_out = {}
        for chain, crec in (block.get("chains") or {}).items():
            chains_out[chain] = {
                "guide_engine": crec.get("guide_engine"),
                "surfaces": {
                    "guide": _census_surface(
                        surfaces.get(f"{design}.{chain}.guide") or {}),
                    "routed": _census_surface(
                        surfaces.get(f"{design}.{chain}.routed") or {}),
                },
                "guide_vs_routed": _census_dist(
                    crec.get("guide_vs_routed"),
                    metrics=ENDPOINT_METRICS),
            }
        cross_out = {}
        for xname, xpair in (block.get("cross_prediction") or {}).items():
            cross_out[xname] = _census_dist(
                xpair, metrics=("max_slack_ns",))
        designs_out[design] = {
            "chains": chains_out,
            "cross_prediction": cross_out,
            "guide_overlap_context": block.get("guide_overlap_context"),
            "sdc": block.get("sdc"),
        }

    fbc = comparison.get("first_blocking")
    if not isinstance(fbc, dict) or not fbc.get("class"):
        surf_tuple = {}
        for rec in surfaces.values():
            if isinstance(rec, dict):
                surf_tuple[(rec.get("design"), rec.get("chain"),
                            rec.get("stage"))] = rec
        fbc = first_blocking_class(artifacts, surf_tuple)

    inputs_out = {
        "verdict": artifacts.get("verdict"),
        "committed_files": [
            {"key": f.get("key"), "sha256": f.get("sha256"),
             "oracle": f.get("oracle"), "match": f.get("match")}
            for f in artifacts.get("committed") or []],
        "upstream": {
            design: {
                "source_root": rec.get("source_root"),
                "files": [
                    {"staged": f.get("staged"),
                     "upstream": f.get("upstream"),
                     "sha256": f.get("sha256_staged")
                     or f.get("sha256_source"),
                     "match": f.get("match")}
                    for f in rec.get("files") or []],
            }
            for design, rec in
            (artifacts.get("upstream") or {}).items()},
        "derived": {
            "jpeg.cts.sdc": {
                "sha256": (artifacts.get("derived") or {}).get("sha256"),
                "match": (artifacts.get("derived") or {}).get("match"),
            }},
    }

    census = {
        "probe": "jpeg-guide-accuracy-probe",
        "generated_at": iso_now(),
        "container_image": IMAGE,
        "environment": {
            "openroad_version":
                (comparison.get("environment") or {}).get(
                    "openroad_version"),
            "grus_eda_version":
                (comparison.get("environment") or {}).get(
                    "grus_eda_version"),
            "python": (comparison.get("environment") or {}).get("python"),
            "platform": (comparison.get("environment") or {}).get(
                "platform"),
        },
        "methods": {
            "endpoint_error": "estimate - routed, paired by pin name "
                "(get_full_name output); signed {n,min,max,median,p90} "
                "+ abs {n,median,p90,max}; percentiles = linear "
                "interpolation rank q*(n-1)",
            "worst_metric": "max_slack_ns argmax |err| per metric block",
            "wns_tns_delta": "estimate scalars - routed scalars "
                "(unqualified surface keys)",
            "guide_coverage": "guide net counts differ by engine "
                "(source censuses' guides.*.nets); clock-net parasitic "
                "modeling may differ between the grus-SPEF and "
                "OpenROAD-guide paths — exposed via surface "
                "lat_*/wcs_*/sink_pins scalars, recorded not corrected",
        },
        "inputs": inputs_out,
        "guide_spef": comparison.get("guide_spef"),
        "designs": designs_out,
        "cross_design": comparison.get("cross_design"),
        "routed_recheck": comparison.get("routed_recheck"),
        "guide_overlap_context": comparison.get("guide_overlap_context"),
        "tcl_identical_modulo_paths":
            comparison.get("tcl_identical_modulo_paths"),
        "first_blocking_class": fbc.get("class"),
        "blocking_evidence": fbc.get("evidence"),
        "blocking_leg": fbc.get("leg"),
        "warnings": comparison.get("warnings") or [],
        "not_run": (comparison.get("not_run") or []) + _phase_skips(),
    }
    OUT_CENSUS.write_text(json.dumps(census, indent=2) + "\n")
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


def _phase_skips() -> list:
    """Phases skipped by the artifacts verdict — verbatim evidence."""
    skips = []
    for name, path in (
        ("guide-spef", GUIDE_SPEF_DIR / "skipped.txt"),
        ("surfaces", SURF_DIR / "skipped.txt"),
    ):
        text = read_text(path).strip()
        if text:
            skips.append(f"{name}: {text.splitlines()[0][:200]}")
    return skips


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------


def main() -> int:
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return 2
    cmd = args[0]
    if cmd == "artifacts":
        return cmd_artifacts()
    if cmd == "guide-spef":
        return cmd_guide_spef()
    if cmd == "surfaces-meta":
        return cmd_surfaces_meta()
    if cmd in ("compare", "comparison"):
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
