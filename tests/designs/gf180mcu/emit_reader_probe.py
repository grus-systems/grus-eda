#!/usr/bin/env python3
"""Assemble the gf180mcuD reader/zero-wire-STA probe census.

Unlike emit_census.py (which runs inside the pinned LibreLane
container), this script runs on the host: it hashes the pinned inputs
against the committed scoping census, executes the grus-eda reader
probes as independent subprocesses, compares the zero-wire STA report
against the OpenROAD reference JSON, and writes the compact committed
census. Everything large stays under gitignored runs/reader-probe/.

Usage:
    emit_reader_probe.py artifacts [--post-regen] [--env-exit N] [--flow-exit N]
    emit_reader_probe.py probes
    emit_reader_probe.py transform-sdc
    emit_reader_probe.py census
"""

from __future__ import annotations

import datetime
import hashlib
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
RUNS = HERE / "runs"
RP = RUNS / "reader-probe"
PROBES_DIR = RP / "probes"
REF_DIR = RP / "ref"
SCOPING_CENSUS = HERE / "census.json"
OUT_CENSUS = HERE / "reader_probe_census.json"

IMAGE = "ghcr.io/librelane/librelane:3.0.16"
PIN = "54435919abffb937387ec956209f9cf5fd2dfbee"
FAMILY = "gf180mcu"
VARIANT = "gf180mcuD"
SCL = "gf180mcu_fd_sc_mcu7t5v0"
PDK_HOST_ROOT = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
VARIANT_DIR = PDK_HOST_ROOT / "ciel" / FAMILY / "versions" / PIN / VARIANT
SCL_DIR = VARIANT_DIR / "libs.ref" / SCL

LIB = SCL_DIR / "lib" / f"{SCL}__tt_025C_5v00.lib"
LEF = SCL_DIR / "lef" / f"{SCL}.lef"
TLEF = SCL_DIR / "techlef" / f"{SCL}__nom.tlef"

DEF = RUNS / "probe" / "final" / "def" / "gcd.def"
VERILOG = RUNS / "probe" / "final" / "nl" / "gcd.nl.v"
SDC = RUNS / "probe" / "final" / "sdc" / "gcd.sdc"
JSON_NL = RUNS / "probe" / "02-yosys-synthesis" / "gcd.nl.v.json"
SDC_1NS = RP / "sdc" / "gcd.1ns.sdc"
TRANSFORM_CAPTURE = RP / "sdc-transform.json"
MINPERIOD_TXT = REF_DIR / "min_period_violators.txt"
MINPERIOD_REF_JSON = REF_DIR / "min_period_reference.json"

GRUS = Path(
    os.environ.get("GRUS_EDA_BIN", str(REPO_ROOT / "target" / "release" / "grus-eda"))
)

PROBE_TIMEOUT_S = 900
NAME_CAP = 50
TOP_DIVERGENCES = 20
TOL_ABS_PS = 5.0
TOL_REL = 0.01
MP_TOL_NS = 1e-6
MP_REPRESENTATIVE = 20
MP_DIVERGENCES = 20
STA_PATHS = 100

ENDPOINT_FIELDS = [
    "max_arr_ns",
    "max_req_ns",
    "max_slack_ns",
    "max_slew_ns",
    "min_arr_ns",
    "min_req_ns",
    "min_slack_ns",
    "min_slew_ns",
]
RANK_FIELDS = ["max_slack_ns", "min_slack_ns", "max_arr_ns", "min_arr_ns"]
REPORT_FIELDS = ["wns_max_ns", "tns_max_ns", "wns_min_ns", "tns_min_ns"]

NOT_RUN = [
    "placement/guide RC parasitics",
    "SPEF",
    "routing/DRT",
    "DRC",
    "power/CTS/IR-drop",
    "multi-corner STA",
    "production Rust changes",
    "multi-PDK abstraction",
    "sky130-assumption inventory",
    "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA source reading (GPL — command output only)",
]


def iso_now() -> str:
    return datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def read_json(path: Path):
    try:
        with open(path, "r", errors="replace") as f:
            return json.load(f)
    except (OSError, json.JSONDecodeError):
        return None


def read_text(path: Path) -> str:
    try:
        return path.read_text(errors="replace")
    except OSError:
        return ""


def rel_design(path: Path) -> str:
    """Path relative to the gf180mcu design dir (runs/... style)."""
    try:
        return str(path.resolve().relative_to(HERE))
    except ValueError:
        return str(path)


def logical_path(path: Path) -> str:
    """Repo-relative or pdk-relative path for census argv records."""
    try:
        return str(path.resolve().relative_to(REPO_ROOT))
    except ValueError:
        pass
    try:
        return "pdk/" + str(path.resolve().relative_to(PDK_HOST_ROOT))
    except ValueError:
        return str(path)


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    pdk_prefix = f"ciel/{FAMILY}/versions/{PIN}/{VARIANT}"

    def pdk_file(name: str, host: Path):
        return {
            "group": "pdk",
            "key": name,
            "logical_path": f"libs.ref/{SCL}/{name}",
            "host_path": host,
            "container_path": f"/pdk/{pdk_prefix}/libs.ref/{SCL}/{name}",
        }

    def artifact(logical: str, host: Path):
        return {
            "group": "artifacts",
            "key": Path(logical).stem,
            "logical_path": logical,
            "host_path": host,
            "container_path": None,
        }

    return [
        pdk_file(f"lib/{SCL}__tt_025C_5v00.lib", LIB),
        pdk_file(f"lef/{SCL}.lef", LEF),
        pdk_file(f"techlef/{SCL}__nom.tlef", TLEF),
        artifact("runs/probe/final/def/gcd.def", DEF),
        artifact("runs/probe/final/nl/gcd.nl.v", VERILOG),
        artifact("runs/probe/final/sdc/gcd.sdc", SDC),
        artifact("runs/probe/02-yosys-synthesis/gcd.nl.v.json", JSON_NL),
    ]


def expected_hashes():
    """{(group, logical_path): {bytes, sha256}} from the scoping census."""
    exp = {}
    census = read_json(SCOPING_CENSUS)
    if not isinstance(census, dict):
        return exp
    for a in census.get("artifacts", []):
        exp[("artifacts", a.get("path"))] = {
            "bytes": a.get("bytes"),
            "sha256": a.get("sha256"),
        }
    for rel, v in (census.get("pdk", {}) or {}).get("key_files", {}).items():
        exp[("pdk", rel)] = {"bytes": v.get("bytes"), "sha256": v.get("sha256")}
    return exp


def measure_inputs():
    exp = expected_hashes()
    records = []
    for spec in input_specs():
        e = exp.get((spec["group"], spec["logical_path"])) or {}
        rec = {
            "group": spec["group"],
            "logical_path": spec["logical_path"],
            "host_path": str(spec["host_path"]),
            "present": False,
            "bytes": None,
            "sha256": None,
            "expected_sha256": e.get("sha256"),
            "expected_bytes": e.get("bytes"),
            "match": False,
        }
        if spec["group"] == "pdk":
            rec["container_path"] = spec["container_path"]
        p = spec["host_path"]
        if p.is_file():
            rec["present"] = True
            rec["bytes"] = p.stat().st_size
            rec["sha256"] = sha256_file(p)
            rec["match"] = bool(
                e.get("sha256")
                and rec["sha256"] == e.get("sha256")
                and rec["bytes"] == e.get("bytes")
            )
        records.append(rec)
    return records


def cmd_artifacts(post_regen: bool, env_exit, flow_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    # --post-regen re-measures after probe.sh env+flow; the first-pass
    # verdict recorded by the earlier call must survive the overwrite.
    prior = read_json(RP / "artifacts.json") or {}
    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        flow_rerun = {
            "phases_run": ["env", "flow"],
            "post_regen_all_match": all_match,
            "env_exit": env_exit,
            "flow_exit": flow_exit,
        }
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        flow_rerun = (
            None
            if all_match
            else {"phases_run": [], "post_regen_all_match": None}
        )
    payload = {
        "decision": decision,
        "first_pass_all_match": first_pass,
        "generated_at": iso_now(),
        "files": records,
        "flow_rerun": flow_rerun,
    }
    RP.mkdir(parents=True, exist_ok=True)
    tmp = RP / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, RP / "artifacts.json")
    if not post_regen and all_match:
        print("reused")
    elif post_regen and not all_match:
        print("mismatch")
    else:
        print("regenerated")
    return 0


# ---------------------------------------------------------------------------
# SDC transform (5 ns -> 1 ns clock period, single occurrence)
# ---------------------------------------------------------------------------

# Exactly one create_clock -period 5.0000 line must exist in the pinned
# SDC; zero or multiple matches fail loudly so a regenerated SDC with a
# different shape cannot silently produce a wrong transformed file.
RE_SDC_PERIOD_5NS = re.compile(r"(?m)^[ \t]*create_clock[^\n]*?-period[ \t]+5\.0000\b")
RE_SDC_PERIOD_TOKEN = re.compile(r"(-period[ \t]+)5\.0000\b")


def run_transform_sdc() -> dict:
    """Rewrite the pinned SDC's single 5.0000 clock period to 1.0000.

    Deterministic: same source bytes -> same output bytes; only the
    `5.0000` token on the matched line changes. Writes the provenance
    capture to TRANSFORM_CAPTURE and the transformed SDC to SDC_1NS on
    success; on failure no transformed file is left behind (a stale
    one is removed) so dependents see the absence, not old data.
    """
    capture = {
        "status": "failed",
        "source_path": rel_design(SDC),
        "source_sha256": None,
        "transformed_path": rel_design(SDC_1NS),
        "transformed_sha256": None,
        "replacements": 0,
        "period_from": "5.0000",
        "period_to": "1.0000",
        "error": None,
    }
    RP.mkdir(parents=True, exist_ok=True)
    if not SDC.is_file():
        capture["error"] = "source SDC missing"
    else:
        capture["source_sha256"] = sha256_file(SDC)
        try:
            text = SDC.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as e:
            capture["error"] = f"source SDC unreadable: {e}"
            text = None
        if text is not None:
            matches = list(RE_SDC_PERIOD_5NS.finditer(text))
            if len(matches) == 0:
                capture["error"] = (
                    "zero create_clock 5.0000 period matches — SDC shape changed"
                )
            elif len(matches) > 1:
                capture["error"] = f"{len(matches)} matches — ambiguous"
            else:
                m = matches[0]
                line = m.group(0)
                newline = RE_SDC_PERIOD_TOKEN.sub(r"\g<1>1.0000", line, count=1)
                if newline == line:
                    capture["error"] = "internal: period token substitution failed"
                else:
                    new_text = text[: m.start()] + newline + text[m.end() :]
                    SDC_1NS.parent.mkdir(parents=True, exist_ok=True)
                    SDC_1NS.write_bytes(new_text.encode("utf-8"))
                    capture["status"] = "ok"
                    capture["replacements"] = 1
                    capture["transformed_sha256"] = sha256_file(SDC_1NS)
    if capture["status"] != "ok":
        SDC_1NS.unlink(missing_ok=True)
    TRANSFORM_CAPTURE.write_text(json.dumps(capture, indent=2) + "\n")
    return capture


# ---------------------------------------------------------------------------
# probes
# ---------------------------------------------------------------------------

RE_LIBERTY = re.compile(
    r"Loaded Liberty: library=(\S+), cells=(\d+), pins=(\d+), "
    r"seq_cells=(\d+) \(ff=(\d+), latch=(\d+)\), arcs=(\d+)"
)
RE_LEF = re.compile(
    r"Loaded LEF: dbu/um=(\d+), site=(\S+) \((\d+)x(\d+) dbu\), "
    r"routing_layers=(\d+), macros=(\d+), macro_pins=(\d+)"
)
RE_NETLIST = re.compile(
    r"Loaded (Yosys JSON|Verilog): design=(\S+), cells=(\d+), nets=(\d+), io_pins=(\d+)"
)
RE_DEF = re.compile(
    r"Loaded DEF: design=(\S+), cells=(\d+), rows=(\d+), tracks=(\d+), "
    r"nets=(\d+), io_pins=(\d+), hpwl=([\d.]+)um \((\d+) dbu\)"
)
RE_FLOORPLAN = re.compile(
    r"Floorplan: design=(\S+), cells=(\d+), nets=(\d+), io_pins=(\d+), "
    r"die=(\d+)x(\d+) dbu, rows=(\d+), site=([^,\s]+)"
)
RE_CONGESTION = re.compile(
    r"Congestion Estimation: design=(\S+), grid=(\d+)x(\d+), "
    r"tile_w=(\d+) dbu, tile_h=(\d+) dbu"
)
# {:.6} formatting can yield NaN/inf for absent timing, so slack fields
# take any non-space token rather than a numeric pattern.
RE_STA = re.compile(
    r"STA \(([^)]+)\): endpoints=(\d+), setup wns=(\S+) "
    r"tns=(\S+) viol=(\d+), hold wns=(\S+) "
    r"tns=(\S+) viol=(\d+), elapsed=([\d.]+)ms"
)
RE_PULSE = re.compile(r"pulse-width checks: (\d+) \((\d+) violating\)")
RE_MIN_PERIOD = re.compile(r"min-period checks: (\d+) \((\d+) violating\)")
RE_LEF_SKIP = re.compile(r"lef: skipped (\d+) statements")
FIRST_ERR_RE = re.compile(r"(^|\s)(Error:|error:|panicked)")

# check-e0 stdout stage markers: "Loading X" opens a stage, the matching
# "Loaded X:" line closes it. The last open stage at failure time is the
# one that died; none open after all loads means post_parse.
CHECK_E0_STAGES = [
    ("Loading Liberty", "Loaded Liberty:", "liberty"),
    ("Loading LEF", "Loaded LEF:", "lef"),
    ("Loading Yosys JSON", "Loaded Yosys JSON:", "yosys_json"),
    ("Loading Verilog", "Loaded Verilog:", "verilog"),
    ("Loading DEF", "Loaded DEF:", "def"),
]


def failed_stage_check_e0(stdout_text: str) -> str | None:
    pending = None
    seen = False
    for line in stdout_text.splitlines():
        for load_m, done_m, stage in CHECK_E0_STAGES:
            if load_m in line:
                pending = stage
                seen = True
            elif done_m in line:
                if pending == stage:
                    pending = None
    if not seen:
        return None
    return pending if pending is not None else "post_parse"


def extract_counts(stdout_text: str, stderr_text: str, kind: str) -> dict:
    counts: dict = {}
    for rx, keys in (
        (RE_LIBERTY, ["library", "lib_cells", "lib_pins", "lib_seq_cells", "lib_ff", "lib_latch", "lib_arcs"]),
        (
            RE_LEF,
            ["dbu_per_um", "site", "site_w_dbu", "site_h_dbu", "routing_layers", "lef_macros", "lef_macro_pins"],
        ),
        (RE_NETLIST, ["netlist_kind", "design", "design_cells", "design_nets", "design_io_pins"]),
        (
            RE_DEF,
            ["design", "design_cells", "def_rows", "def_tracks", "design_nets", "design_io_pins", "def_hpwl_um", "def_hpwl_dbu"],
        ),
        (
            RE_FLOORPLAN,
            ["design", "design_cells", "design_nets", "design_io_pins", "floorplan_die_w_dbu", "floorplan_die_h_dbu", "floorplan_rows", "site"],
        ),
        (RE_CONGESTION, ["design", "grid_x", "grid_y", "tile_w_dbu", "tile_h_dbu"]),
        (
            RE_STA,
            [
                "parasitic_mode",
                "endpoints",
                "setup_wns",
                "setup_tns",
                "setup_viol",
                "hold_wns",
                "hold_tns",
                "hold_viol",
                "elapsed_ms",
            ],
        ),
    ):
        m = rx.search(stdout_text)
        if m:
            for k, v in zip(keys, m.groups()):
                counts[k] = v
    m = RE_PULSE.search(stdout_text)
    if m:
        counts["pulse_width_checks"] = m.group(1)
        counts["pulse_width_violating"] = m.group(2)
    m = RE_MIN_PERIOD.search(stdout_text)
    if m:
        counts["min_period_checks"] = m.group(1)
        counts["min_period_violating"] = m.group(2)
    m = RE_LEF_SKIP.search(stderr_text)
    if m:
        counts["lef_skipped_statements"] = m.group(1)
    return counts


def first_error_excerpt(stderr_text: str, stdout_text: str, limit: int = 20) -> str | None:
    for text in (stderr_text, stdout_text):
        lines = text.splitlines()
        for i, line in enumerate(lines):
            if FIRST_ERR_RE.search(line):
                return "\n".join(lines[i : i + limit])
    return None


def stderr_excerpt(stderr_text: str, limit: int = 10) -> str | None:
    lines = [ln for ln in stderr_text.splitlines() if ln.strip()]
    if not lines:
        return None
    return "\n".join(lines[:limit])


def sta_fields_from_json(json_path: Path):
    """Flatten the fields the census `sta` block needs from a StaReport."""
    report = read_json(json_path)
    if not isinstance(report, dict):
        return None
    endpoints = report.get("endpoints")
    skipped = report.get("skipped")
    return {
        "endpoints": len(endpoints) if isinstance(endpoints, list) else None,
        "wns_max_ns": report.get("wns_max_ns"),
        "tns_max_ns": report.get("tns_max_ns"),
        "wns_min_ns": report.get("wns_min_ns"),
        "tns_min_ns": report.get("tns_min_ns"),
        "setup_violations": report.get("setup_violations"),
        "hold_violations": report.get("hold_violations"),
        "pulse_width_checks": (
            len(report["pulse_width_checks"])
            if isinstance(report.get("pulse_width_checks"), list)
            else None
        ),
        "min_period_checks": (
            len(report["min_period_checks"])
            if isinstance(report.get("min_period_checks"), list)
            else None
        ),
        "critical_paths": (
            len(report["critical_paths"])
            if isinstance(report.get("critical_paths"), list)
            else None
        ),
        "domains": (
            len(report["domains"]) if isinstance(report.get("domains"), list) else None
        ),
        "skipped": skipped if isinstance(skipped, dict) else None,
        "report": report,
    }


def probe_table():
    out_dir = PROBES_DIR
    sta_json = out_dir / "sta_zero_wire.sta.json"
    sta_strict_json = out_dir / "sta_zero_wire_strict.sta.json"
    sta_mp_json = out_dir / "sta_min_period_1ns.sta.json"
    fp_json = out_dir / "floorplan_json.def"
    fp_v = out_dir / "floorplan_verilog.def"
    base_sta = [
        "sta",
        "--lib", str(LIB),
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(DEF),
        "--sdc", str(SDC),
        "--parasitics", "none",
        # critical_paths is skip_serializing_if empty and --paths defaults
        # to 0; 100 >= the 53-endpoint design size so every endpoint's
        # worst trace per corner lands in the measured JSON.
        "--paths", str(STA_PATHS),
    ]
    return [
        {
            "name": "liberty",
            "kind": "check-e0",
            "args": ["check-e0", "--lib", str(LIB)],
        },
        {
            "name": "lef",
            "kind": "check-e0",
            "args": [
                "check-e0", "--lib", str(LIB),
                "--tlef", str(TLEF), "--lef", str(LEF),
            ],
        },
        {
            "name": "yosys_json",
            "kind": "check-e0",
            "args": [
                "check-e0", "--lib", str(LIB),
                "--tlef", str(TLEF), "--lef", str(LEF),
                "--json", str(JSON_NL),
            ],
        },
        {
            "name": "verilog",
            "kind": "check-e0",
            "args": [
                "check-e0", "--lib", str(LIB),
                "--tlef", str(TLEF), "--lef", str(LEF),
                "--verilog", str(VERILOG),
            ],
        },
        {
            "name": "def",
            "kind": "check-e0",
            "args": [
                "check-e0", "--lib", str(LIB),
                "--tlef", str(TLEF), "--lef", str(LEF),
                "--def", str(DEF),
            ],
        },
        {
            "name": "lef_def_nolib",
            "kind": "congestion",
            "args": [
                "congestion",
                "--tlef", str(TLEF), "--lef", str(LEF), "--def", str(DEF),
            ],
        },
        {
            "name": "json_nolib",
            "kind": "floorplan",
            "args": [
                "floorplan",
                "--tlef", str(TLEF), "--lef", str(LEF),
                "--json", str(JSON_NL), "--out", str(fp_json),
            ],
        },
        {
            "name": "verilog_nolib",
            "kind": "floorplan",
            "args": [
                "floorplan",
                "--tlef", str(TLEF), "--lef", str(LEF),
                "--verilog", str(VERILOG), "--out", str(fp_v),
            ],
        },
        {
            "name": "sta_zero_wire",
            "kind": "sta",
            "args": base_sta + ["--json", str(sta_json)],
            "sta_json": sta_json,
        },
        {
            "name": "sta_zero_wire_strict",
            "kind": "sta",
            "args": base_sta + ["--strict", "--json", str(sta_strict_json)],
            "sta_json": sta_strict_json,
            "gate_on": "sta_zero_wire",
        },
        {
            # Enumeration leg on the 1 ns transformed SDC: at 1 ns every
            # expected min-period row violates, so the full row set is in
            # the JSON. No --strict (measurement, not a gate) and no
            # --paths (its ordinary endpoint slacks are not a regression
            # baseline — different constraints).
            "name": "sta_min_period_1ns",
            "kind": "sta",
            "args": [
                "sta",
                "--lib", str(LIB),
                "--tlef", str(TLEF),
                "--lef", str(LEF),
                "--def", str(DEF),
                "--sdc", str(SDC_1NS),
                "--parasitics", "none",
                "--json", str(sta_mp_json),
            ],
            "sta_json": sta_mp_json,
            "requires_sdc_1ns": True,
        },
    ]


def run_one_probe(grus: str, spec: dict, records: dict) -> dict:
    name = spec["name"]
    argv = [grus] + spec["args"]
    sta_json = spec.get("sta_json")
    if sta_json:
        sta_json.unlink(missing_ok=True)
    rec = {
        "ran": True,
        "argv": ["grus-eda"] + [logical_path(Path(a)) if a.startswith("/") else a for a in spec["args"]],
        "exit_code": None,
        "runtime_ms": None,
        "counts": {},
        "failed_stage": None,
        "first_error": None,
        "stderr_excerpt": None,
        "stdout_log": rel_design(PROBES_DIR / f"{name}.stdout.log"),
        "stderr_log": rel_design(PROBES_DIR / f"{name}.stderr.log"),
    }
    t0 = time.monotonic()
    try:
        cp = subprocess.run(
            argv, capture_output=True, timeout=PROBE_TIMEOUT_S
        )
        rc = cp.returncode
        out_b, err_b = cp.stdout, cp.stderr
        timed_out = False
    except subprocess.TimeoutExpired as e:
        rc = None
        out_b = e.stdout or b""
        err_b = e.stderr or b""
        timed_out = True
    rec["runtime_ms"] = int((time.monotonic() - t0) * 1000)
    rec["exit_code"] = rc

    out_text = out_b.decode("utf-8", "replace")
    err_text = err_b.decode("utf-8", "replace")
    (PROBES_DIR / f"{name}.stdout.log").write_text(out_text)
    (PROBES_DIR / f"{name}.stderr.log").write_text(err_text)

    rec["counts"] = extract_counts(out_text, err_text, spec["kind"])
    rec["stderr_excerpt"] = stderr_excerpt(err_text)

    failed = timed_out or rc != 0
    if failed:
        if timed_out:
            rec["first_error"] = f"probe timed out after {PROBE_TIMEOUT_S}s"
        else:
            rec["first_error"] = first_error_excerpt(err_text, out_text)
        if spec["kind"] == "check-e0":
            rec["failed_stage"] = failed_stage_check_e0(out_text)

    if spec["kind"] == "sta":
        elapsed = rec["counts"].get("elapsed_ms")
        sta = {
            "ran": True,
            "exit_code": rc,
            "runtime_ms": rec["runtime_ms"],
            "elapsed_ms_reported": (
                float(elapsed) if elapsed is not None else None
            ),
            "json_path": rel_design(spec["sta_json"]),
        }
        fields = sta_fields_from_json(spec["sta_json"])
        if fields is not None:
            report = fields.pop("report")
            sta.update(fields)
            rec["sta_report"] = report
        else:
            sta["report_missing"] = True
        rec.update(sta)

    (PROBES_DIR / f"{name}.json").write_text(json.dumps(rec, indent=2) + "\n")
    records[name] = rec
    return rec


def cmd_probes() -> int:
    PROBES_DIR.mkdir(parents=True, exist_ok=True)
    # Refresh the transformed SDC before the probe loop so
    # sta_min_period_1ns sees a current file; a failed transform leaves
    # no file and the probe records ran:false below.
    transform = run_transform_sdc()
    print(f"transform-sdc: {transform['status']}")
    specs = probe_table()
    records: dict = {}

    build_exit_s = read_text(PROBES_DIR / "cargo-build.exit").strip()
    if build_exit_s and build_exit_s != "0":
        reason = (
            "cargo build --release failed with exit "
            f"{build_exit_s}; see runs/reader-probe/probes/cargo-build.log"
        )
        for spec in specs:
            rec = {"ran": False, "reason": reason, "build_exit": build_exit_s}
            (PROBES_DIR / f"{spec['name']}.json").write_text(
                json.dumps(rec, indent=2) + "\n"
            )
            records[spec["name"]] = rec
        print(f"probes: {reason}")
        return 0

    if not GRUS.is_file():
        reason = f"grus-eda binary not found: {GRUS}"
        for spec in specs:
            rec = {"ran": False, "reason": reason}
            (PROBES_DIR / f"{spec['name']}.json").write_text(
                json.dumps(rec, indent=2) + "\n"
            )
            records[spec["name"]] = rec
        print(f"probes: {reason}")
        return 0

    for spec in specs:
        gate = spec.get("gate_on")
        if gate is not None:
            base = records.get(gate)
            if not (base and base.get("ran") and base.get("exit_code") == 0):
                rec = {
                    "ran": False,
                    "reason": "base sta failed before reporting",
                }
                (PROBES_DIR / f"{spec['name']}.json").write_text(
                    json.dumps(rec, indent=2) + "\n"
                )
                records[spec["name"]] = rec
                continue
        if spec.get("requires_sdc_1ns") and not SDC_1NS.is_file():
            rec = {
                "ran": False,
                "reason": "transformed SDC absent — see runs/reader-probe/sdc-transform.json",
            }
            if spec.get("sta_json"):
                spec["sta_json"].unlink(missing_ok=True)
            (PROBES_DIR / f"{spec['name']}.json").write_text(
                json.dumps(rec, indent=2) + "\n"
            )
            records[spec["name"]] = rec
            continue
        rec = run_one_probe(str(GRUS), spec, records)
        tail = f"exit={rec['exit_code']} {rec['runtime_ms']}ms"
        print(f"probe {spec['name']}: {tail}")
    return 0


# ---------------------------------------------------------------------------
# cell-name census
# ---------------------------------------------------------------------------

RE_MACRO = re.compile(r"^MACRO\s+(\S+)", re.M)
RE_LIB_CELL = re.compile(r'^\s*cell\s*\(\s*"?([^"\s)]+)"?')
RE_VERILOG_TOKEN = re.compile(r"[A-Za-z_\\][A-Za-z0-9_\\\[\].]*")
RE_DEF_COMP = re.compile(r"^-\s+(\S+)\s+(\S+)\s+\+")


def unescape_name(name: str) -> str:
    return name[1:] if name.startswith("\\") else name


def capped(names, cap=NAME_CAP):
    s = sorted(names)
    return {"count": len(s), "names": s[:cap]}


def name_set(path: Path, regex, unescape=False) -> set:
    out = set()
    try:
        with open(path, "r", errors="replace") as f:
            for line in f:
                m = regex.match(line)
                if m:
                    name = m.group(1)
                    out.add(unescape_name(name) if unescape else name)
    except OSError:
        return set()
    return out


def verilog_cell_types(path: Path, lef_macros: set) -> set:
    try:
        text = path.read_text(errors="replace")
    except OSError:
        return set()
    out = set()
    for tok in RE_VERILOG_TOKEN.findall(text):
        t = unescape_name(tok)
        if "__" in t or t in lef_macros:
            out.add(t)
    return out


def yosys_json_types(path: Path) -> set:
    data = read_json(path)
    out = set()
    if not isinstance(data, dict):
        return out
    for mod in (data.get("modules") or {}).values():
        for cell in (mod.get("cells") or {}).values():
            t = cell.get("type") if isinstance(cell, dict) else None
            if isinstance(t, str) and t:
                out.add(unescape_name(t))
    return out


def def_component_types(path: Path):
    """Cell-type names + instance count, or (None, None) if the DEF is absent/unparseable."""
    types = set()
    count = 0
    in_components = False
    saw_components = False
    closed_components = False
    try:
        with open(path, "r", errors="replace") as f:
            for line in f:
                s = line.strip()
                if s.startswith("COMPONENTS"):
                    in_components = True
                    saw_components = True
                    continue
                if in_components and s.startswith("END COMPONENTS"):
                    closed_components = True
                    break
                if not in_components:
                    continue
                m = RE_DEF_COMP.match(s)
                if m:
                    types.add(m.group(2))
                    count += 1
    except OSError:
        return None, None
    if not saw_components or not closed_components:
        return None, None
    return types, count


def build_cell_names():
    cell = {"def": None, "name_sets": {}, "resolution_diffs": {}, "note": None}
    def_types, def_count = def_component_types(DEF)
    def_parseable = def_types is not None
    def_type_set = def_types or set()
    cell["def"] = {
        "source": "runs/probe/final/def/gcd.def COMPONENTS section",
        "parseable": def_parseable,
        "instances": def_count,
        "distinct_cells": len(def_type_set) if def_parseable else None,
        "gf180_prefixed_cells": sum(
            1 for t in def_type_set if t.startswith(f"{SCL}__")
        ) if def_parseable else None,
        "gf180_prefixed_names": sorted(t for t in def_type_set if t.startswith(f"{SCL}__"))[:NAME_CAP] if def_parseable else None,
        "non_gf180_names": sorted(t for t in def_type_set if not t.startswith(f"{SCL}__"))[:NAME_CAP] if def_parseable else None,
    }

    lef_macros = set()
    for p in (LEF, TLEF):
        if p.is_file():
            lef_macros |= name_set(p, RE_MACRO)
    liberty_cells = name_set(LIB, RE_LIB_CELL) if LIB.is_file() else set()
    v_types = verilog_cell_types(VERILOG, lef_macros) if VERILOG.is_file() else set()
    j_types = yosys_json_types(JSON_NL) if JSON_NL.is_file() else set()

    cell["name_sets"] = {
        "lef_macros": capped(lef_macros) if (LEF.is_file() or TLEF.is_file()) else None,
        "liberty_cells": capped(liberty_cells) if LIB.is_file() else None,
        "verilog_cell_types": capped(v_types) if VERILOG.is_file() else None,
        "yosys_json_types": capped(j_types) if JSON_NL.is_file() else None,
    }

    def diff(a: set, b: set):
        return sorted(a - b)[:NAME_CAP] if a and b else ([] if a == b else None)

    cell["resolution_diffs"] = {
        "def_not_in_lef": diff(def_type_set, lef_macros) if def_parseable else None,
        "def_not_in_liberty": diff(def_type_set, liberty_cells) if def_parseable else None,
        "verilog_not_in_lef": diff(v_types, lef_macros),
        "verilog_not_in_liberty": diff(v_types, liberty_cells),
        "json_not_in_lef": diff(j_types, lef_macros),
        "json_not_in_liberty": diff(j_types, liberty_cells),
        "lef_not_in_liberty": diff(lef_macros, liberty_cells),
    }
    cell["note"] = (
        "unmapped_cells/arc counts live in sta.skipped — they are STA-time "
        "resolution results; the diffs above are the static name-level view "
        "across LEF/Liberty/Verilog/DEF/JSON"
    )
    return cell


# ---------------------------------------------------------------------------
# reference + comparison
# ---------------------------------------------------------------------------


def build_reference():
    ref = {
        "tool": f"openroad (OpenSTA inside {IMAGE})",
        "ran": False,
        "exit_code": None,
        "runtime_s": None,
        "command": None,
        "tcl_path": "runs/reader-probe/ref/dump_sta_ref.tcl",
        "json_path": "runs/reader-probe/ref/sta_reference.json",
        "log_path": "runs/reader-probe/ref/openroad.log",
        "error_excerpt": None,
        "json_valid": False,
        "zero_wire": None,
    }
    exit_s = read_text(REF_DIR / "openroad.exit").strip()
    rt_s = read_text(REF_DIR / "openroad.runtime_s").strip()
    if not exit_s:
        skipped = read_text(REF_DIR / "skipped.txt").strip()
        if skipped:
            ref["skip_reason"] = skipped
        else:
            ref["skip_reason"] = "ref phase did not run (no openroad.exit capture)"
        return ref
    ref["ran"] = True
    ref["exit_code"] = int(exit_s) if exit_s.lstrip("-").isdigit() else None
    try:
        ref["runtime_s"] = float(rt_s) if rt_s else None
    except ValueError:
        ref["runtime_s"] = None
    ref["command"] = read_text(REF_DIR / "openroad.command").strip() or None
    ref["openroad_version"] = (
        read_text(REF_DIR / "openroad.version.txt").splitlines() or [None]
    )[0]

    data = read_json(REF_DIR / "sta_reference.json")
    if isinstance(data, dict):
        zw = data.get("zero_wire")
        if isinstance(zw, dict):
            ref["json_valid"] = True
            eps = zw.get("endpoints")
            ref["zero_wire"] = {
                "wns_max_ns": zw.get("wns_max_ns"),
                "tns_max_ns": zw.get("tns_max_ns"),
                "wns_min_ns": zw.get("wns_min_ns"),
                "tns_min_ns": zw.get("tns_min_ns"),
                "endpoints": len(eps) if isinstance(eps, list) else None,
            }
            ref["_zero_wire_full"] = zw
    if ref["exit_code"] != 0 or not ref["json_valid"]:
        log = read_text(REF_DIR / "openroad.log")
        lines = log.splitlines()
        ref["error_excerpt"] = "\n".join(lines[-20:]) if lines else None
    return ref


def norm_pin(name: str) -> str:
    n = unescape_name(name)
    return re.sub(r"\[(\d+)\]", r"_\1", n)


def endpoint_map(report_endpoints):
    out = {}
    for e in report_endpoints or []:
        if isinstance(e, dict) and isinstance(e.get("pin"), str):
            out[e["pin"]] = e
    return out


def field_stats(ours_map, ref_map, common, field):
    compared = 0
    missing = 0
    ours_null = 0
    ref_null = 0
    max_abs_ps = None
    max_rel = None
    within = 0
    rows = []
    for pin in common:
        o = (ours_map.get(pin) or {}).get(field)
        r = (ref_map.get(pin) or {}).get(field)
        if o is None:
            ours_null += 1
        if r is None:
            ref_null += 1
        if o is None or r is None:
            missing += 1
            continue
        try:
            o_f, r_f = float(o), float(r)
        except (TypeError, ValueError):
            missing += 1
            continue
        compared += 1
        diff_ns = o_f - r_f
        abs_ps = abs(diff_ns) * 1000.0
        rel = abs(diff_ns) / abs(r_f) if r_f != 0 else None
        tol_ps = max(TOL_ABS_PS, abs(r_f) * 1000.0 * TOL_REL)
        ok = abs_ps <= tol_ps
        if ok:
            within += 1
        if max_abs_ps is None or abs_ps > max_abs_ps:
            max_abs_ps = abs_ps
        if rel is not None and (max_rel is None or rel > max_rel):
            max_rel = rel
        rows.append((pin, field, o_f, r_f, abs_ps, rel))
    return {
        "compared": compared,
        "missing_or_null": missing,
        "ours_null": ours_null,
        "ref_null": ref_null,
        "max_abs_diff_ps": max_abs_ps,
        "max_rel_diff": max_rel,
        "within_tolerance": within,
    }, rows


def report_level_stats(ours_report, ref_zw):
    out = {}
    for f in REPORT_FIELDS:
        o = (ours_report or {}).get(f)
        r = (ref_zw or {}).get(f)
        entry = {"ours": o, "ref": r, "missing_or_null": False}
        if o is None or r is None:
            entry["missing_or_null"] = True
            entry.update({"abs_diff_ps": None, "rel_diff": None, "within_tolerance": None})
        else:
            try:
                o_f, r_f = float(o), float(r)
            except (TypeError, ValueError):
                entry["missing_or_null"] = True
                entry.update({"abs_diff_ps": None, "rel_diff": None, "within_tolerance": None})
            else:
                diff_ns = o_f - r_f
                abs_ps = abs(diff_ns) * 1000.0
                rel = abs(diff_ns) / abs(r_f) if r_f != 0 else None
                entry["abs_diff_ps"] = abs_ps
                entry["rel_diff"] = rel
                entry["within_tolerance"] = abs_ps <= max(
                    TOL_ABS_PS, abs(r_f) * 1000.0 * TOL_REL
                )
        out[f] = entry
    return out


def build_comparison(sta_rec, ref):
    comp = {"possible": False, "endpoint_set": None, "fields": {}, "report_level": {}, "top_divergences": [], "tolerance": None}
    ours_report = (sta_rec or {}).get("sta_report")
    ref_zw = ref.get("_zero_wire_full") if ref else None
    if (sta_rec or {}).get("exit_code") != 0:
        comp["note"] = "no comparison possible: sta probe did not complete successfully"
        return comp
    if not ref or ref.get("exit_code") != 0 or not ref.get("json_valid"):
        comp["note"] = "no comparison possible: reference did not produce valid JSON in this run"
        return comp
    if not isinstance(ours_report, dict) or not isinstance(ref_zw, dict):
        comp["note"] = "no comparison possible: ours or reference report absent"
        return comp

    ours_eps = ours_report.get("endpoints") or []
    ref_eps = ref_zw.get("endpoints") or []
    ours_map = endpoint_map(ours_eps)
    ref_map = endpoint_map(ref_eps)
    ours_names = set(ours_map)
    ref_names = set(ref_map)
    common = sorted(ours_names & ref_names)
    ours_only = sorted(ours_names - ref_names)
    ref_only = sorted(ref_names - ours_names)

    norm_ref = {norm_pin(n) for n in ref_names}
    norm_ours = {norm_pin(n) for n in ours_names}
    matched_norm = sum(1 for n in ours_only if norm_pin(n) in norm_ref) + sum(
        1 for n in ref_only if norm_pin(n) in norm_ours
    )

    comp["possible"] = True
    comp["endpoint_set"] = {
        "ours": len(ours_names),
        "ref": len(ref_names),
        "common": len(common),
        "ours_only": ours_only[:NAME_CAP],
        "ref_only": ref_only[:NAME_CAP],
        "ours_only_count": len(ours_only),
        "ref_only_count": len(ref_only),
        "name_normalization_diagnostic": {
            "label": "non-authoritative: [i]<->_i + backslash-unescape matching only",
            "matched_under_normalization": matched_norm,
        },
    }

    all_rows = []
    for f in ENDPOINT_FIELDS:
        stats, rows = field_stats(ours_map, ref_map, common, f)
        comp["fields"][f] = stats
        if f in RANK_FIELDS:
            all_rows.extend(rows)
    comp["report_level"] = report_level_stats(ours_report, ref_zw)
    comp["top_divergences"] = [
        {
            "pin": pin,
            "field": field,
            "ours": o,
            "ref": r,
            "abs_diff_ps": abs_ps,
            "rel_diff": rel,
        }
        for pin, field, o, r, abs_ps, rel in sorted(
            all_rows, key=lambda x: x[4], reverse=True
        )[:TOP_DIVERGENCES]
    ]
    comp["tolerance"] = "per-field |delta| <= max(5 ps, 1% of |ref|)"
    return comp


# ---------------------------------------------------------------------------
# min_period census section
# ---------------------------------------------------------------------------

# report_check_types -min_period -violators -digits 6 row:
#   <pin> <period> <min_period> <slack> (VIOLATED|MET)
RE_MIN_PERIOD_ROW = re.compile(
    r"^\s*(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+\((MET|VIOLATED)\)\s*$"
)
MP_SCOPE_NOTE = (
    "measurement only — no production change, no gf180mcu/multi-PDK "
    "claim; the 5 ns run is a count/independence measurement (OpenSTA "
    "cannot enumerate MET rows)"
)
MP_FIELD_MAP = [
    ("actual_ns", "period_ns"),
    ("required_ns", "min_period_ns"),
    ("slack_ns", "slack_ns"),
]


def _mp_table_noise(line: str) -> bool:
    """Header/dash/blank lines of the report_check_types table."""
    s = line.strip()
    if not s or set(s) <= {"-"}:
        return True
    return all(tok in ("Min", "Period", "Pin", "Slack") for tok in s.split())


def _is_num(v) -> bool:
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def parse_min_period_report():
    """Parse ref/min_period_violators.txt into rows and write the parsed
    reference JSON under runs/. Returns (rows, parse_status); the raw
    text stays the authoritative capture and every non-table line is
    counted in unmatched_lines rather than dropped silently."""
    rows = []
    unmatched = 0
    status = "ok"
    if not MINPERIOD_TXT.is_file():
        status = "failed"
    else:
        try:
            lines = MINPERIOD_TXT.read_text(errors="replace").splitlines()
        except OSError:
            status = "failed"
            lines = []
        for line in lines:
            if _mp_table_noise(line):
                continue
            m = RE_MIN_PERIOD_ROW.match(line)
            parsed = None
            if m:
                pin, period, req, slack, st = m.groups()
                try:
                    parsed = {
                        "pin": pin,
                        "period_ns": float(period),
                        "min_period_ns": float(req),
                        "slack_ns": float(slack),
                        "status": st,
                    }
                except ValueError:
                    parsed = None
            if parsed is None:
                unmatched += 1
            else:
                rows.append(parsed)
    rows.sort(key=lambda r: r["pin"])
    parse_status = {
        "rows_parsed": len(rows),
        "unmatched_lines": unmatched,
        "status": status,
    }
    payload = {
        "design": "gf180mcuD gcd",
        "pdk": SCL,
        "corner": "nom_tt_025C_5v00",
        "sdc": rel_design(SDC_1NS),
        "report_command": "report_check_types -min_period -violators -digits 6",
        "rows": rows,
        "parse_status": parse_status,
    }
    MINPERIOD_REF_JSON.parent.mkdir(parents=True, exist_ok=True)
    MINPERIOD_REF_JSON.write_text(json.dumps(payload, indent=2) + "\n")
    return rows, parse_status


def _mp_rows(report):
    """`min_period_checks` rows of a StaReport dict, or None when absent."""
    if not isinstance(report, dict):
        return None
    rows = report.get("min_period_checks")
    return rows if isinstance(rows, list) else None


def _mp_pin_set(rows) -> set:
    return {
        r["pin"]
        for r in rows or []
        if isinstance(r, dict) and isinstance(r.get("pin"), str)
    }


def _mp_slack_neg(row) -> bool:
    s = row.get("slack_ns") if isinstance(row, dict) else None
    return _is_num(s) and float(s) < 0.0


def mp_field_distribution(rows, field: str) -> dict:
    numeric = [
        float(r[field])
        for r in rows or []
        if isinstance(r, dict) and _is_num(r.get(field))
    ]
    vals = sorted(set(numeric))
    return {
        "count": len(numeric),
        "min": vals[0] if vals else None,
        "max": vals[-1] if vals else None,
        "distinct_count": len(vals),
        "distinct_values": vals[:MP_REPRESENTATIVE],
        "distinct_truncated": len(vals) > MP_REPRESENTATIVE,
    }


def build_min_period_normal(rec) -> dict:
    """The 5 ns sta_zero_wire run: row count, violation count, compact
    distributions, and deterministic representative rows. A count /
    independence measurement only — the reference cannot enumerate MET
    rows, so no full-row equality is claimed here."""
    out = {
        "ran": bool((rec or {}).get("ran")),
        "rows": None,
        "violating": None,
        "met": None,
        "distributions": None,
        "representative_rows": None,
        "sort": "slack_ns,pin",
    }
    rows = _mp_rows((rec or {}).get("sta_report"))
    if rows is None:
        return out
    out["rows"] = len(rows)
    violating = sum(1 for r in rows if _mp_slack_neg(r))
    out["violating"] = violating
    out["met"] = len(rows) - violating
    out["distributions"] = {
        f: mp_field_distribution(rows, f)
        for f in ("actual_ns", "required_ns", "slack_ns")
    }
    rep = sorted(
        (
            r
            for r in rows
            if isinstance(r, dict) and _is_num(r.get("slack_ns"))
        ),
        key=lambda r: (float(r["slack_ns"]), str(r.get("pin", ""))),
    )[:MP_REPRESENTATIVE]
    out["representative_rows"] = [
        {
            "pin": r.get("pin"),
            "actual_ns": r.get("actual_ns"),
            "required_ns": r.get("required_ns"),
            "slack_ns": r.get("slack_ns"),
        }
        for r in rep
    ]
    return out


def build_min_period_skip_accounting(report) -> dict:
    """The strict-relevant fields of StaReport.skipped plus the arc-family
    maps — exactly what SkipReport::is_clean judges."""
    skipped = report.get("skipped") if isinstance(report, dict) else None
    measured = isinstance(skipped, dict) and bool(skipped)
    skipped = skipped if measured else {}
    se = skipped.get("skipped_endpoints")
    se_list = se if isinstance(se, list) else []
    by_kind = {}
    for e in se_list:
        if isinstance(e, dict):
            k = e.get("kind")
            k = k if isinstance(k, str) else "unknown"
            by_kind[k] = by_kind.get(k, 0) + 1

    def get(k):
        return skipped.get(k) if measured else None

    return {
        "unsupported_arcs": get("unsupported_arcs"),
        "recognized_check_arcs": get("recognized_check_arcs"),
        "min_period_unsupported": get("min_period_unsupported"),
        "latch_arcs_dropped": get("latch_arcs_dropped"),
        "unresolved_arcs": get("unresolved_arcs"),
        "incomplete_checks": get("incomplete_checks"),
        "unreached_endpoints": get("unreached_endpoints"),
        "cross_domain_endpoints": get("cross_domain_endpoints"),
        "undeclared_endpoints": get("undeclared_endpoints"),
        "unmapped_cells": get("unmapped_cells"),
        "unmodelled_latch_cells": get("unmodelled_latch_cells"),
        "cell_driven_clock_nets": get("cell_driven_clock_nets"),
        "unresolved_driving_cells": get("unresolved_driving_cells"),
        "unsupported_multicycle_endpoints": get("unsupported_multicycle_endpoints"),
        "unsupported_path_delay_endpoints": get("unsupported_path_delay_endpoints"),
        "unresolved_exception_selectors": get("unresolved_exception_selectors"),
        "unresolved_load_selectors": get("unresolved_load_selectors"),
        "false_path_endpoints": get("false_path_endpoints"),
        "sdc_ignored_options": get("sdc_ignored_options"),
        "sdc_ignored_commands": get("sdc_ignored_commands"),
        "skipped_endpoints_count": len(se_list) if measured else None,
        "skipped_endpoints_by_kind": by_kind if measured else None,
        "total_arcs": get("total_arcs"),
        "note": "exactly the SkipReport::is_clean inputs plus arc-family maps — what --strict judges",
    }


def build_min_period_endpoint_accounting(report) -> dict:
    """Raw arithmetic: total_endpoints vs ordinary endpoints + pulse-width
    rows + min-period rows. residual is computed, not interpreted — the
    residual_components name the skip categories that can explain it."""
    skipped = report.get("skipped") if isinstance(report, dict) else None
    skipped = skipped if isinstance(skipped, dict) else {}
    endpoints = report.get("endpoints") if isinstance(report, dict) else None
    pulse = report.get("pulse_width_checks") if isinstance(report, dict) else None
    mp = _mp_rows(report)
    ordinary = len(endpoints) if isinstance(endpoints, list) else None
    pulse_n = len(pulse) if isinstance(pulse, list) else None
    mp_n = len(mp) if mp is not None else None
    total = skipped.get("total_endpoints")
    parts = (ordinary, pulse_n, mp_n)
    residual = (
        total - sum(parts)
        if _is_num(total) and all(p is not None for p in parts)
        else None
    )
    se = skipped.get("skipped_endpoints")
    return {
        "total_endpoints": total,
        "ordinary_endpoints": ordinary,
        "pulse_width_rows": pulse_n,
        "min_period_rows": mp_n,
        "residual": residual,
        "residual_components": {
            "skipped_endpoints_count": (
                len(se) if isinstance(se, list) else None
            ),
            "false_path_endpoints": skipped.get("false_path_endpoints"),
            "unsupported_multicycle_endpoints": skipped.get(
                "unsupported_multicycle_endpoints"
            ),
            "unsupported_path_delay_endpoints": skipped.get(
                "unsupported_path_delay_endpoints"
            ),
            "undeclared_endpoints": skipped.get("undeclared_endpoints"),
        },
        "note": "total_endpoints = endpoint_pins + pulse_row_count + min_period_candidates (analysis.rs); residual = candidates that produced no reported row — compare against residual_components, do not infer",
    }


def build_min_period_strict(rec) -> dict:
    """Mirror of probes.sta_zero_wire_strict: --json lands before the
    --strict bail, so the report exists even on exit 1."""
    rec = rec or {}
    json_written = False
    json_path = rec.get("json_path")
    if isinstance(json_path, str):
        jp = HERE / json_path
        json_written = jp.is_file() and isinstance(read_json(jp), dict)
    return {
        "ran": bool(rec.get("ran")),
        "exit_code": rec.get("exit_code"),
        "runtime_ms": rec.get("runtime_ms"),
        "elapsed_ms_reported": rec.get("elapsed_ms_reported"),
        "first_error": rec.get("first_error"),
        "json_written": json_written,
    }


def build_min_period_transform() -> dict:
    cap = read_json(TRANSFORM_CAPTURE)
    if not isinstance(cap, dict):
        return {
            "status": "missing",
            "error": "sdc-transform.json absent — transform-sdc did not run",
        }
    return cap


def build_min_period_enumerating(rec) -> dict:
    rec = rec or {}
    report = rec.get("sta_report")
    rows = _mp_rows(report)
    violating = (
        sum(1 for r in rows if _mp_slack_neg(r)) if rows is not None else None
    )
    return {
        "ran": bool(rec.get("ran")),
        "exit_code": rec.get("exit_code"),
        "runtime_ms": rec.get("runtime_ms"),
        "min_period_rows": len(rows) if rows is not None else None,
        "min_period_violating": violating,
        "json_path": rec.get("json_path"),
        "note": "ordinary endpoint slacks on this run are NOT a regression baseline — different constraints",
    }


def build_min_period_independence(report) -> dict:
    """Measured-JSON evidence that min-period rows stay out of the
    ordinary endpoint family on the 5 ns run: pin-set overlaps, the
    slack-histogram sum vs endpoints.len(), and critical-path endpoint
    overlap. Launch-anchor clock pins legitimately appear in
    stages[] — the check is on the endpoint field only."""
    report = report if isinstance(report, dict) else {}
    endpoints = report.get("endpoints")
    endpoints = endpoints if isinstance(endpoints, list) else []
    mp_rows = _mp_rows(report) or []
    mp_pins = _mp_pin_set(mp_rows)
    ep_pins = {
        e["pin"]
        for e in endpoints
        if isinstance(e, dict) and isinstance(e.get("pin"), str)
    }
    hist = report.get("slack_histogram")
    hist = hist if isinstance(hist, list) else []
    hist_total = sum(
        b.get("count", 0) for b in hist if isinstance(b, dict) and _is_num(b.get("count"))
    )
    cps = report.get("critical_paths")
    cps = cps if isinstance(cps, list) else []
    cp_endpoints = {
        c["endpoint"]
        for c in cps
        if isinstance(c, dict) and isinstance(c.get("endpoint"), str)
    }
    domains = report.get("domains")
    domains = domains if isinstance(domains, list) else []
    domains_sum = sum(
        d.get("endpoints", 0)
        for d in domains
        if isinstance(d, dict) and _is_num(d.get("endpoints"))
    )
    return {
        "endpoint_minperiod_pin_overlap": len(ep_pins & mp_pins),
        "slack_histogram_total": hist_total,
        "endpoints_reported": len(endpoints),
        "critical_paths_requested": STA_PATHS,
        "critical_paths_emitted": len(cps),
        "critical_path_endpoint_minperiod_overlap": len(cp_endpoints & mp_pins),
        "critical_path_stage_note": "launch-anchor clock pins legitimately appear in stages[]; the check is on the endpoint field only",
        "report_counts": {
            "wns_max_ns": report.get("wns_max_ns"),
            "tns_max_ns": report.get("tns_max_ns"),
            "setup_violations": report.get("setup_violations"),
            "hold_violations": report.get("hold_violations"),
            "domains_endpoints_sum": domains_sum,
        },
    }


def build_min_period_reference(ref_rows, parse_status) -> dict:
    """The min-period leg of the ref phase: independent OpenROAD capture
    of report_check_types -min_period -violators on the transformed SDC."""
    exit_s = read_text(REF_DIR / "openroad_minperiod.exit").strip()
    rt_s = read_text(REF_DIR / "openroad_minperiod.runtime_s").strip()
    skip = read_text(REF_DIR / "min_period_skipped.txt").strip()
    out = {
        "ran": False,
        "exit_code": None,
        "runtime_s": None,
        "command": None,
        "tcl_path": "runs/reader-probe/ref/dump_min_period_ref.tcl",
        "report_txt_path": "runs/reader-probe/ref/min_period_violators.txt",
        "json_path": "runs/reader-probe/ref/min_period_reference.json",
        "log_path": "runs/reader-probe/ref/openroad_minperiod.log",
        "skip_reason": skip or None,
        "parse_status": parse_status,
    }
    if not exit_s:
        if not skip:
            out["skip_reason"] = (
                "min-period ref leg did not run (no openroad_minperiod.exit capture)"
            )
        return out
    out["ran"] = True
    out["exit_code"] = int(exit_s) if exit_s.lstrip("-").isdigit() else None
    try:
        out["runtime_s"] = float(rt_s) if rt_s else None
    except ValueError:
        out["runtime_s"] = None
    out["command"] = (
        read_text(REF_DIR / "openroad_minperiod.command").strip() or None
    )
    if out["exit_code"] != 0 or parse_status.get("status") == "failed":
        log = read_text(REF_DIR / "openroad_minperiod.log")
        lines = log.splitlines()
        out["error_excerpt"] = "\n".join(lines[-20:]) if lines else None
    return out


def _mp_comparison_blocked(blocker: str) -> dict:
    return {
        "possible": False,
        "blocker": blocker,
        "tolerance_ns": MP_TOL_NS,
        "row_set": None,
        "fields": {},
        "sign_mismatches": None,
        "met_findings": None,
        "top_divergences": [],
    }


def build_min_period_comparison(
    ours_rows, ref_rows, parse_status
) -> dict:
    """Full row-set comparison of the 1 ns enumerating run vs the parsed
    reference -violators table. Pin names first, then actual/period,
    required/min-period and slack within 1e-6 ns absolute; violation
    signs checked; MET rows in the -violators output are findings."""
    transform = read_json(TRANSFORM_CAPTURE)
    if not isinstance(transform, dict) or transform.get("status") != "ok":
        return _mp_comparison_blocked("transform_failed")
    # ours_rows is None here only when the probe ran but its report is
    # missing — the did-not-run case is classified by the caller.
    if ours_rows is None:
        return _mp_comparison_blocked("ours_report_missing")
    exit_s = read_text(REF_DIR / "openroad_minperiod.exit").strip()
    if not exit_s:
        return _mp_comparison_blocked("ref_capture_missing")
    ref_exit = int(exit_s) if exit_s.lstrip("-").isdigit() else None
    if ref_exit != 0:
        # Covers a nonzero exit and an unparsable exit capture alike.
        return _mp_comparison_blocked("ref_openroad_failed")
    if not MINPERIOD_TXT.is_file():
        return _mp_comparison_blocked("ref_report_missing")
    if not isinstance(parse_status, dict) or parse_status.get("status") == "failed":
        return _mp_comparison_blocked("ref_parse_failed")

    comp = _mp_comparison_blocked(None)
    comp["possible"] = True

    ours_map = {
        r["pin"]: r
        for r in ours_rows
        if isinstance(r, dict) and isinstance(r.get("pin"), str)
    }
    ref_map = {
        r["pin"]: r
        for r in ref_rows or []
        if isinstance(r, dict) and isinstance(r.get("pin"), str)
    }
    ours_only = sorted(set(ours_map) - set(ref_map))
    ref_only = sorted(set(ref_map) - set(ours_map))
    common = sorted(set(ours_map) & set(ref_map))
    comp["row_set"] = {
        "ours": len(ours_map),
        "ref": len(ref_map),
        "common": len(common),
        "ours_only_count": len(ours_only),
        "ref_only_count": len(ref_only),
        "ours_only": ours_only[:MP_REPRESENTATIVE],
        "ref_only": ref_only[:MP_REPRESENTATIVE],
    }

    cells = []
    for of, rf in MP_FIELD_MAP:
        compared = within = 0
        max_abs = None
        max_rel = None
        for pin in common:
            o = ours_map[pin].get(of)
            r = ref_map[pin].get(rf)
            if not _is_num(o) or not _is_num(r):
                continue
            o_f, r_f = float(o), float(r)
            compared += 1
            d = abs(o_f - r_f)
            if d <= MP_TOL_NS:
                within += 1
            if max_abs is None or d > max_abs:
                max_abs = d
            rel = d / abs(r_f) if r_f != 0 else None
            if rel is not None and (max_rel is None or rel > max_rel):
                max_rel = rel
            cells.append((pin, of, o_f, r_f, d))
        comp["fields"][of] = {
            "compared": compared,
            "within_tolerance": within,
            "max_abs_diff_ns": max_abs,
            "max_rel_diff": max_rel,
        }

    sign_rows = []
    for pin in common:
        o_slack = ours_map[pin].get("slack_ns")
        r = ref_map[pin]
        r_status = r.get("status")
        r_slack = r.get("slack_ns")
        ours_viol = _is_num(o_slack) and float(o_slack) < 0.0
        if r_status == "VIOLATED":
            ref_viol = True
        elif r_status == "MET":
            ref_viol = False
        else:
            ref_viol = _is_num(r_slack) and float(r_slack) < 0.0
        if ours_viol != ref_viol:
            sign_rows.append(
                {
                    "pin": pin,
                    "ours_slack": o_slack,
                    "ref_status": r_status,
                    "ref_slack": r_slack,
                }
            )
    comp["sign_mismatches"] = {
        "count": len(sign_rows),
        "rows": sign_rows[:MP_DIVERGENCES],
    }

    ref_met_pins = sorted(
        pin for pin, r in ref_map.items() if r.get("status") == "MET"
    )
    ours_only_met = sorted(
        pin
        for pin in ours_only
        if _is_num(ours_map[pin].get("slack_ns"))
        and float(ours_map[pin]["slack_ns"]) >= 0.0
    )
    comp["met_findings"] = {
        "ref_rows_status_met": len(ref_met_pins),
        "ref_met_pins": ref_met_pins[:MP_REPRESENTATIVE],
        "ours_only_met_rows": {
            "count": len(ours_only_met),
            "pins": ours_only_met[:MP_REPRESENTATIVE],
        },
        "note": "MET rows are not enumerable by the reference (-violators prints VIOLATED only); ours-only MET rows are consistent with that invisibility, not silently dropped — ours-MET rows matched to a ref row surface in sign_mismatches instead",
    }

    comp["top_divergences"] = [
        {
            "pin": pin,
            "field": field,
            "ours": o,
            "ref": r,
            "abs_diff_ns": d,
        }
        for pin, field, o, r, d in sorted(
            cells, key=lambda c: (-c[4], c[0], c[1])
        )[:MP_DIVERGENCES]
    ]
    return comp


def build_min_period(probes) -> dict:
    normal_rec = probes.get("sta_zero_wire") or {}
    strict_rec = probes.get("sta_zero_wire_strict") or {}
    mp1_rec = probes.get("sta_min_period_1ns") or {}
    normal_report = normal_rec.get("sta_report")
    ref_rows, parse_status = parse_min_period_report()

    # ours_rows None covers both "probe did not run" and "report missing";
    # split them for the classified blocker.
    ours_rows = _mp_rows(mp1_rec.get("sta_report"))
    ours_probe_ran = bool(mp1_rec.get("ran"))
    if ours_rows is None and not ours_probe_ran:
        comparison = _mp_comparison_blocked("ours_probe_missing")
    elif ours_rows is None:
        comparison = _mp_comparison_blocked("ours_report_missing")
    else:
        comparison = build_min_period_comparison(ours_rows, ref_rows, parse_status)

    return {
        "scope_note": MP_SCOPE_NOTE,
        "normal_run": build_min_period_normal(normal_rec),
        "skip_accounting": build_min_period_skip_accounting(normal_report),
        "endpoint_accounting": build_min_period_endpoint_accounting(normal_report),
        "strict": build_min_period_strict(strict_rec),
        "sdc_transform": build_min_period_transform(),
        "enumerating_run": build_min_period_enumerating(mp1_rec),
        "independence": build_min_period_independence(normal_report),
        "reference": build_min_period_reference(ref_rows, parse_status),
        "comparison": comparison,
    }


# ---------------------------------------------------------------------------
# blocking classification
# ---------------------------------------------------------------------------

STAGE_CLASS = {
    "liberty": "liberty_construct",
    "lef": "lef_construct",
    "yosys_json": "netlist_syntax",
    "verilog": "netlist_syntax",
    "def": "def_construct",
}
TIER1_SUBJECT = {
    "liberty": "liberty_construct",
    "lef": "lef_construct",
    "yosys_json": "netlist_syntax",
    "verilog": "netlist_syntax",
    "def": "def_construct",
}


def probe_failed(rec) -> bool:
    return bool(rec) and rec.get("ran") is True and rec.get("exit_code") != 0


def tier1_class(rec, subject_default: str) -> str:
    st = rec.get("failed_stage")
    if st in STAGE_CLASS:
        return STAGE_CLASS[st]
    if st == "post_parse":
        return subject_default
    return subject_default


def tier2_lef_def_class(rec) -> str:
    """`lef_def_nolib` has no stage markers; LEF completion is evidenced by the
    stderr skip summary, everything past it is DEF-side."""
    err = "\n".join(
        x for x in (rec.get("first_error"), rec.get("stderr_excerpt")) if x
    )
    log = read_text(PROBES_DIR / "lef_def_nolib.stderr.log")
    if RE_LEF_SKIP.search(log):
        return "def_construct"
    if re.search(r"(?i)\b(lef|macro|site|routing layer|via|track)\b", err):
        return "lef_construct"
    return "def_construct"


def classify_sta_failure(rec) -> str:
    err = "\n".join(
        x for x in (rec.get("first_error"), rec.get("stderr_excerpt")) if x
    )
    if re.search(
        r"(?i)\b(sdc|set_clock|set_input_delay|set_output_delay|set_max_"
        r"|set_min_|set_false_path|set_multicycle|set_propagated|"
        r"constraint|clock period|clock uncertainty)\b",
        err,
    ):
        return "sdc_command"
    return "sta_graph_construction"


def classify_reference_failure(ref) -> str:
    excerpt = ref.get("error_excerpt") or ""
    log = read_text(REF_DIR / "openroad.log")
    tail = "\n".join((excerpt + "\n" + log).splitlines()[-60:])
    if re.search(
        r"(?i)(containerized ref re-exec failed|docker|mise|colima|permission denied|cannot connect)",
        tail,
    ):
        return "env_unavailable"
    classes = {
        "read_liberty": "liberty_construct",
        "read_lef": "lef_construct",
        "read_def": "def_construct",
        "read_sdc": "sdc_command",
    }
    best_pos, best_cls = -1, "sta_graph_construction"
    for kw, cls in classes.items():
        pos = tail.rfind(kw)
        if pos > best_pos:
            best_pos, best_cls = pos, cls
    for kw in ("sta::", "find_timing_paths", "worst_slack", "estimate_parasitics"):
        pos = tail.rfind(kw)
        if pos > best_pos:
            best_pos, best_cls = pos, "sta_graph_construction"
    return best_cls


def first_blocking_class(artifacts, probes, ref, comparison):
    files = (artifacts or {}).get("files") or []
    missing = [f for f in files if f.get("present") is False]
    decision = (artifacts or {}).get("decision")
    recs = probes or {}

    def result(cls, side, stage, basis):
        return {"class": cls, "side": side, "stage": stage, "basis": basis}

    # 1. environment / artifacts unobtainable
    if not files or decision is None:
        return result(
            "env_unavailable", "ours", "artifacts",
            "artifacts.json missing — the artifacts phase did not run",
        )
    if missing or not VARIANT_DIR.is_dir():
        names = ", ".join(f["logical_path"] for f in missing) or "PDK variant dir"
        return result(
            "env_unavailable", "ours", "artifacts",
            f"inputs unobtainable after probe.sh env+flow: {names}",
        )
    tier1_missing = all(
        (recs.get(n) or {}).get("ran") is False
        for n in ("liberty", "lef", "yosys_json")
    )
    tier1_reason = next(
        ((recs.get(n) or {}).get("reason") or "" for n in ("liberty", "lef", "yosys_json") if (recs.get(n) or {}).get("reason")),
        "",
    )
    if tier1_missing and "cargo build" in tier1_reason:
        return result(
            "env_unavailable", "ours", "probes",
            tier1_reason[:240],
        )
    if tier1_missing and all(
        "binary not found" in ((recs.get(n) or {}).get("reason") or "")
        for n in ("liberty", "lef", "yosys_json")
    ):
        return result(
            "env_unavailable", "ours", "probes",
            "grus-eda release binary not found on host",
        )

    # 2-6. reader probes in pipeline order
    for name in ("liberty", "lef", "yosys_json", "verilog", "def"):
        rec = recs.get(name)
        if probe_failed(rec):
            cls = tier1_class(rec, TIER1_SUBJECT[name])
            basis = rec.get("failed_stage") or (rec.get("first_error") or "")[:160]
            return result(cls, "ours", name, f"{name} probe failed: {basis}")

    rec = recs.get("lef_def_nolib")
    if probe_failed(rec):
        # LEF-stage failure only counts when the tier-1 lef probe did not
        # already classify it; anything past LEF is DEF-side.
        cls = tier2_lef_def_class(rec)
        basis = (rec.get("first_error") or "")[:160] or "congestion probe failed"
        return result(cls, "ours", "lef_def_nolib", f"lef_def_nolib: {basis}")

    # 7. zero-wire STA
    sta = recs.get("sta_zero_wire")
    if probe_failed(sta):
        cls = classify_sta_failure(sta)
        basis = (sta.get("first_error") or "")[:200]
        return result(cls, "ours", "sta_zero_wire", basis or "sta failed")

    # 8. degenerate zero-endpoint report
    if sta and sta.get("ran") and sta.get("exit_code") == 0:
        eps = sta.get("endpoints")
        _, def_cells = def_component_types(DEF)
        if eps == 0 and def_cells is not None and def_cells > 0:
            return result(
                "sta_graph_construction", "ours", "sta_zero_wire",
                f"sta reported 0 endpoints while the DEF has {def_cells} components",
            )

    # 9. reference
    if not ref or not ref.get("ran") or ref.get("exit_code") != 0 or not ref.get("json_valid"):
        cls = classify_reference_failure(ref or {})
        basis = (ref or {}).get("error_excerpt") or (ref or {}).get("skip_reason") or "reference failed"
        side = "ours" if cls == "env_unavailable" else "reference"
        return result(cls, side, "reference", str(basis)[:240])

    # 10. both machine-readable reports exist and the comparison built
    comp = comparison or {}
    if not comp.get("possible"):
        if not isinstance((sta or {}).get("sta_report"), dict):
            return result(
                "sta_graph_construction", "ours", "sta_zero_wire",
                "sta exited 0 but its --json report is missing or unparseable",
            )
        return result(
            "sta_graph_construction", "reference", "reference",
            "reference zero-wire JSON validated but is unavailable to the comparison",
        )

    ours_eps = ((sta or {}).get("endpoints"))
    ref_eps = ((ref.get("zero_wire") or {}).get("endpoints"))
    if ours_eps == 0 and ref_eps != 0:
        return result("numeric_semantics", "ours", "comparison",
                      "ours reported 0 endpoints, reference nonzero")
    if ref_eps == 0 and ours_eps != 0:
        return result("numeric_semantics", "reference", "comparison",
                      "reference reported 0 endpoints, ours nonzero")
    fields = comp.get("fields") or {}
    common = (comp.get("endpoint_set") or {}).get("common", 0)
    if common and fields:
        # numeric_semantics: every endpoint field null on one whole side
        ours_report = (sta or {}).get("sta_report")
        ref_zw = (ref or {}).get("_zero_wire_full")
        ours_map = (
            endpoint_map(ours_report.get("endpoints"))
            if isinstance(ours_report, dict)
            else None
        )
        ref_map = (
            endpoint_map(ref_zw.get("endpoints"))
            if isinstance(ref_zw, dict)
            else None
        )
        if ours_map is not None and ref_map is not None:
            common_pins = sorted(set(ours_map) & set(ref_map))
            if common_pins:
                for side, emap in (("ours", ours_map), ("reference", ref_map)):
                    all_null = all(
                        (emap.get(p) or {}).get(f) is None
                        for p in common_pins
                        for f in ENDPOINT_FIELDS
                    )
                    if all_null:
                        return result(
                            "numeric_semantics", side, "comparison",
                            f"all endpoint fields null on the {side} side",
                        )
    return result(
        "none", "none", "comparison",
        "both zero-wire reports produced; per-field differences recorded",
    )


# ---------------------------------------------------------------------------
# environment
# ---------------------------------------------------------------------------


def tool_version(argv, timeout=15):
    try:
        cp = subprocess.run(argv, capture_output=True, timeout=timeout)
        out = (cp.stdout or cp.stderr).decode("utf-8", "replace").strip()
        return out.splitlines()[0] if out else None
    except (OSError, subprocess.TimeoutExpired):
        return None


def build_environment(ref):
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    docker = tool_version(["docker", "--version"]) if shutil.which("docker") else None
    colima = tool_version(["colima", "version"]) if shutil.which("colima") else None
    grus_version = None
    if GRUS.is_file():
        grus_version = tool_version([str(GRUS), "--version"])
    git_rev = tool_version(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"])
    build_exit_s = read_text(PROBES_DIR / "cargo-build.exit").strip()
    build_exit = int(build_exit_s) if build_exit_s.isdigit() else None
    build_log = PROBES_DIR / "cargo-build.log"
    return {
        "host": host,
        "docker": docker,
        "colima": colima,
        "grus_eda": {
            "binary": "target/release/grus-eda",
            "version": grus_version,
            "git_rev": git_rev,
            "build_profile": "release",
            "binary_present": GRUS.is_file(),
            "build_exit": build_exit,
            "build_log": rel_design(build_log) if build_log.is_file() else None,
        },
        "openroad": (ref or {}).get("openroad_version"),
        "image": IMAGE,
    }


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------


def cmd_census() -> int:
    artifacts = read_json(RP / "artifacts.json") or {}

    probes = {}
    for spec in probe_table():
        rec = read_json(PROBES_DIR / f"{spec['name']}.json")
        probes[spec["name"]] = rec if isinstance(rec, dict) else {"ran": False}

    # strip the bulky full report from probe records before embedding;
    # the originals in `probes` keep it for comparison/classification
    probes_out = {}
    for name, rec in probes.items():
        rec = dict(rec)
        rec.pop("sta_report", None)
        probes_out[name] = rec

    ref = build_reference()
    sta_rec = probes.get("sta_zero_wire") or {}
    comparison = build_comparison(sta_rec, ref)

    sta_block = {"ran": False}
    if sta_rec.get("ran"):
        sta_block = {
            "ran": True,
            "exit_code": sta_rec.get("exit_code"),
            "runtime_ms": sta_rec.get("runtime_ms"),
            "elapsed_ms_reported": sta_rec.get("elapsed_ms_reported"),
            "endpoints": sta_rec.get("endpoints"),
            "wns_max_ns": sta_rec.get("wns_max_ns"),
            "tns_max_ns": sta_rec.get("tns_max_ns"),
            "wns_min_ns": sta_rec.get("wns_min_ns"),
            "tns_min_ns": sta_rec.get("tns_min_ns"),
            "setup_violations": sta_rec.get("setup_violations"),
            "hold_violations": sta_rec.get("hold_violations"),
            "pulse_width_checks": sta_rec.get("pulse_width_checks"),
            "min_period_checks": sta_rec.get("min_period_checks"),
            "critical_paths": sta_rec.get("critical_paths"),
            "domains": sta_rec.get("domains"),
            "skipped": sta_rec.get("skipped"),
            "json_path": sta_rec.get("json_path"),
        }
    else:
        sta_block["reason"] = sta_rec.get("reason", "sta probe did not run")

    files = artifacts.get("files") or []
    pdk_files = [
        {
            "logical_path": f["logical_path"],
            "container_path": f.get("container_path"),
            "bytes": f.get("bytes"),
            "sha256": f.get("sha256"),
            "expected_sha256": f.get("expected_sha256"),
            "match": f.get("match"),
        }
        for f in files
        if f.get("group") == "pdk"
    ]
    artifact_files = [
        {
            "logical_path": f["logical_path"],
            "bytes": f.get("bytes"),
            "sha256": f.get("sha256"),
            "expected_sha256": f.get("expected_sha256"),
            "expected_bytes": f.get("expected_bytes"),
            "match": f.get("match"),
        }
        for f in files
        if f.get("group") == "artifacts"
    ]

    census = {
        "ticket": "pdk-gf180-min-period-recheck",
        "generated_at": iso_now(),
        "environment": build_environment(ref),
        "inputs": {
            "pdk": {
                "repo": "https://github.com/google/open_pdks",
                "open_pdks_rev": PIN,
                "scl": SCL,
                "variant": VARIANT,
                "pdk_root": str(PDK_HOST_ROOT),
                "files": pdk_files,
            },
            "artifacts": {
                "source_census": "tests/designs/gf180mcu/census.json",
                "decision": artifacts.get("decision"),
                "first_pass_all_match": artifacts.get("first_pass_all_match"),
                "flow_rerun": artifacts.get("flow_rerun"),
                "files": artifact_files,
            },
        },
        "probes": probes_out,
        "sta": sta_block,
        "cell_names": build_cell_names(),
        "reference": {k: v for k, v in ref.items() if not k.startswith("_")},
        "comparison": comparison,
        "min_period": build_min_period(probes),
        "first_blocking_class": first_blocking_class(
            artifacts, {**probes_out, "sta_zero_wire": sta_rec}, ref, comparison
        ),
        "not_run": NOT_RUN,
    }
    OUT_CENSUS.write_text(json.dumps(census, indent=2) + "\n")
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


# ---------------------------------------------------------------------------


def main() -> int:
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return 2
    cmd = args[0]
    if cmd == "artifacts":
        post_regen = "--post-regen" in args
        env_exit = flow_exit = None
        for i, a in enumerate(args):
            if a == "--env-exit" and i + 1 < len(args):
                env_exit = int(args[i + 1])
            if a == "--flow-exit" and i + 1 < len(args):
                flow_exit = int(args[i + 1])
        return cmd_artifacts(post_regen, env_exit, flow_exit)
    if cmd == "probes":
        return cmd_probes()
    if cmd == "transform-sdc":
        cap = run_transform_sdc()
        suffix = f" ({cap['error']})" if cap.get("error") else ""
        print(f"transform-sdc: {cap['status']}{suffix}")
        return 0 if cap["status"] == "ok" else 1
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
