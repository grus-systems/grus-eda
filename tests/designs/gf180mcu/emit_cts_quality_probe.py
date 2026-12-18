#!/usr/bin/env python3
"""Post-CTS timing-quality probe for grus-eda on the gf180mcuD gcd
design.

Measurement only: feeds BOTH post-CTS DEFs — the committed TritonCTS
reference `runs/cts-probe/ref/gcd.cts.def` and a freshly produced
`grus-eda cts` output — through one identical analysis-only OpenROAD
surface inside the pinned LibreLane container, then compares worst
clock skew, insertion latency, WNS/TNS, placement legality, and the
buffer census. No production Rust changes; no CTS tuning; whatever
gap appears is recorded, not fixed.

Stdlib only. Helpers are reused by import from the committed
emit_reader_probe.py, emit_placement_probe.py, emit_drt_probe.py, and
emit_cts_probe.py (all main()-guarded, import side-effect free). This
module never modifies them; it reads cts_probe_census.json /
placement_probe_census.json / census.json as hash and value oracles
and invokes the committed upstream probe phases only through
cts_quality_probe.sh.

Usage:
    emit_cts_quality_probe.py artifacts [--post-regen]
        [--placement-artifacts-exit N] [--placement-ref-exit N]
        [--cts-ref-exit N]
    emit_cts_quality_probe.py ours
    emit_cts_quality_probe.py compare
    emit_cts_quality_probe.py census
"""

from __future__ import annotations

import json
import os
import platform
import re
import subprocess
import sys
import time
from pathlib import Path

import emit_cts_probe as cts
import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
DP = RUNS / "cts-quality-probe"
ART_DIR = DP / "artifacts"
OURS_DIR = DP / "ours"
AN_DIR = DP / "analyze"
REF_A_DIR = AN_DIR / "ref"
OURS_A_DIR = AN_DIR / "ours"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = DP / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "cts_quality_probe_census.json"
SCOPING_CENSUS = HERE / "census.json"
PLACEMENT_CENSUS = HERE / "placement_probe_census.json"
CTS_PROBE_CENSUS = HERE / "cts_probe_census.json"

IMAGE = placement.IMAGE
PIN = placement.PIN
VARIANT = placement.VARIANT
SCL = placement.SCL
PDK_HOST_ROOT = placement.PDK_HOST_ROOT
VARIANT_DIR = placement.VARIANT_DIR

LIB = placement.LIB
LEF = placement.LEF
TLEF = placement.TLEF

FINAL_SDC = RUNS / "probe" / "final" / "sdc" / "gcd.sdc"
SDC_LOGICAL = "runs/probe/final/sdc/gcd.sdc"
REF_DEF = RUNS / "placement-probe" / "ref" / "gcd.ref.def"
REF_DEF_LOGICAL = "runs/placement-probe/ref/gcd.ref.def"
CTS_REF_DEF = RUNS / "cts-probe" / "ref" / "gcd.cts.def"
CTS_REF_DEF_LOGICAL = "runs/cts-probe/ref/gcd.cts.def"

CTS_JSON = OURS_DIR / "cts.json"
CTS_STDOUT = OURS_DIR / "cts.stdout.log"
CTS_STDERR = OURS_DIR / "cts.stderr.log"
OURS_DEF = OURS_DIR / "gcd.cts.ours.def"
OURS_REPORT = OURS_DIR / "cts.report.json"

OPENROAD_VERSION = AN_DIR / "openroad.version.txt"

GRUS = placement.GRUS
PROBE_TIMEOUT_S = placement.PROBE_TIMEOUT_S

iso_now = reader.iso_now
sha256_file = reader.sha256_file
read_json = reader.read_json
read_text = reader.read_text
rel_design = reader.rel_design
logical_path = reader.logical_path
tool_version = reader.tool_version
inum = placement.inum
fnum = placement.fnum
cap_exit = placement.cap_exit
log_tail = placement.log_tail
container_path = placement.container_path
probe_warnings = placement.probe_warnings
parse_check_placement = placement.parse_check_placement
code_census = drt.code_census
bucket_excerpts = drt.bucket_excerpts
LOG_CODES = drt.LOG_CODES
parse_scalars = cts.parse_scalars
parse_census_file = cts.parse_census_file
RE_SKEW_TABLE = cts.RE_SKEW_TABLE
_def_units_or_none = cts._def_units_or_none
parse_cts_stdout = cts.parse_cts_stdout
parse_load_phases = cts.parse_load_phases
parse_report_json = cts.parse_report_json
cts_first_error = cts.cts_first_error
CTS_PHASES = cts.CTS_PHASES

NOT_RUN = [
    "production_rust_changes",
    "cts_algorithm_or_parameter_tuning",
    "cts_probe_harness_or_census_modification",
    "reference_cts_construction_rerun",
    "routed_def_analysis",
    "multi_corner_analysis",
    "picorv32",
    "other_pdk",
    "gf180mcu_other_variants",
    "sg13g2",
    "multi_pdk_support_claims",
    "opensta",
    "pdk_data_or_large_artifacts_committed",
    "committed_post_cts_def",
    "input_mutation",
    "extra_cli_flags_beyond_spec_surface",
    "other_probe_census_phases",
]

# The spec-fixed ours-leg flag surface (goal.md / ours.md) — the gf180
# substitutions vs CtsConfig::default() are recorded in the census.
CTS_ROOT_BUF = f"{SCL}__clkbuf_16"
CTS_BUF_LIST = f"{SCL}__clkbuf_8 {SCL}__clkbuf_4 {SCL}__clkbuf_2"
CTS_WIRE_LAYER = "Metal2"
CTS_DUMMY_SHORT = ("clkbuf_1", "clkbuf_2", "clkbuf_4", "clkbuf_8",
                   "clkbuf_16", "clkinv_2", "inv_4")
CTS_DUMMY_CELLS = " ".join(f"{SCL}__{m}" for m in CTS_DUMMY_SHORT)

# Clock-cell master set for the analysis-only buffer census: the union
# of the ours-leg flag surface (root buf + buf list + dummy cells).
CLOCK_CELL_MACROS = [f"{SCL}__{m}" for m in CTS_DUMMY_SHORT]

# Marker-bracketed stages in the analyze Tcl, in order.
ANALYZE_STAGES = [
    "read_inputs",
    "set_wire_rc",
    "estimate_parasitics",
    "check_placement",
    "report_surface",
    "clock_metrics",
    "timing_slack",
    "instance_census",
]
RE_ANALYZE_BEFORE = re.compile(r"^ANALYZE-BEFORE (\S+)\s*$", re.M)
RE_ANALYZE_TIME = re.compile(r"^ANALYZE-TIME (\S+?)_ms (\d+)\s*$", re.M)

BLOCKING_CLASSES = {
    "none",
    "def_parse",
    "placement_illegal",
    "analysis_crash",
    "output_parse",
}


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    """The six pinned inputs: 3 PDK files, the scoping flow's final SDC,
    the placement probe's reference placed DEF (ours-leg CTS input), and
    the CTS probe's reference post-CTS DEF (analyze reference input)."""
    specs = [
        {**spec, "group": "pdk"}
        for spec in placement.input_specs()
        if spec["group"] == "pdk"
    ]
    specs.append(
        {
            "group": "artifact",
            "key": "gcd.sdc",
            "logical_path": SDC_LOGICAL,
            "host_path": FINAL_SDC,
            "container_path": container_path(FINAL_SDC),
        }
    )
    specs.append(
        {
            "group": "direct_input",
            "key": "gcd.ref.def",
            "logical_path": REF_DEF_LOGICAL,
            "host_path": REF_DEF,
            "container_path": container_path(REF_DEF),
        }
    )
    specs.append(
        {
            "group": "reference_def",
            "key": "gcd.cts.def",
            "logical_path": CTS_REF_DEF_LOGICAL,
            "host_path": CTS_REF_DEF,
            "container_path": container_path(CTS_REF_DEF),
        }
    )
    return specs


_SCOPING_HASHES = None


def _scoping_hashes():
    global _SCOPING_HASHES
    if _SCOPING_HASHES is None:
        _SCOPING_HASHES = reader.expected_hashes()
    return _SCOPING_HASHES


def expected_for(spec: dict):
    """Expected {bytes, sha256} from the committed oracle censuses —
    never recomputed. Returns {} when no oracle value exists."""
    group = spec["group"]
    logical = spec["logical_path"]
    if group == "direct_input":
        census = read_json(PLACEMENT_CENSUS) or {}
        ref = (census or {}).get("reference") or {}
        return {
            "bytes": ref.get("def_bytes"),
            "sha256": ref.get("def_sha256"),
        }
    if group == "reference_def":
        census = read_json(CTS_PROBE_CENSUS) or {}
        out = (
            ((census.get("reference") or {}).get("outputs") or {})
            .get("cts_def")
            or {}
        )
        return {"bytes": out.get("bytes"), "sha256": out.get("sha256")}
    oracle_group = "pdk" if group == "pdk" else "artifacts"
    return _scoping_hashes().get((oracle_group, logical)) or {}


def measure_inputs():
    records = []
    for spec in input_specs():
        e = expected_for(spec)
        rec = {
            "group": spec["group"],
            "logical_path": spec["logical_path"],
            "host_path": str(spec["host_path"]),
            "container_path": spec.get("container_path"),
            "present": False,
            "bytes": None,
            "sha256": None,
            "expected_sha256": e.get("sha256"),
            "expected_bytes": e.get("bytes"),
            "match": False,
        }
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


def _capture_runtime(name: str):
    s = read_text(ART_DIR / f"{name}.runtime_s").strip()
    try:
        return float(s) if s else None
    except ValueError:
        return None


def _regen_record(pa_exit, pr_exit, cr_exit) -> dict:
    return {
        "phases_run": ["placement_artifacts", "placement_ref", "cts_ref"],
        "exits": {
            "placement_artifacts": pa_exit,
            "placement_ref": pr_exit,
            "cts_ref": cr_exit,
        },
        "runtimes_s": {
            "placement_artifacts": _capture_runtime("placement_artifacts"),
            "placement_ref": _capture_runtime("placement_ref"),
            "cts_ref": _capture_runtime("cts_ref"),
        },
        "log_paths": [
            "runs/cts-quality-probe/artifacts/placement_artifacts.log",
            "runs/cts-quality-probe/artifacts/placement_ref.log",
            "runs/cts-quality-probe/artifacts/cts_ref.log",
        ],
    }


def _direct_decision(rec: dict, prior_d: dict, post_regen: bool) -> str:
    if post_regen:
        if prior_d.get("first_pass_match"):
            return "reused"
        if rec["match"]:
            return "regenerated"
        return "mismatch" if rec["present"] else "unavailable"
    return "reused" if rec["match"] else "regenerated"


def cmd_artifacts(post_regen: bool, placement_artifacts_exit,
                  placement_ref_exit, cts_ref_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    direct_recs = [
        r for r in records if r["group"] in ("direct_input", "reference_def")
    ]
    prior = read_json(ARTIFACTS_JSON) or {}
    prior_direct = {
        d.get("logical_path"): d for d in (prior.get("direct_inputs") or [])
    }

    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        regen = _regen_record(
            placement_artifacts_exit, placement_ref_exit, cts_ref_exit
        )
        regen["post_regen_all_match"] = all_match
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        # regen stays [] until the post-regen call records the one-shot
        # upstream cascade this probe is permitted to run.
        regen = []

    direct_inputs = []
    for rec in direct_recs:
        prior_d = prior_direct.get(rec["logical_path"]) or {}
        payload = {
            "logical_path": rec["logical_path"],
            "group": rec["group"],
            "decision": _direct_decision(rec, prior_d, post_regen),
            "bytes": rec["bytes"],
            "sha256": rec["sha256"],
            "expected_sha256": rec["expected_sha256"],
            "expected_bytes": rec["expected_bytes"],
            "match": rec["match"],
            "first_pass_match": (
                rec["match"] if not post_regen
                else prior_d.get("first_pass_match")
            ),
        }
        if payload["first_pass_match"] is None:
            payload["first_pass_match"] = False
        direct_inputs.append(payload)

    payload = {
        "decision": decision,
        "first_pass_all_match": first_pass,
        "generated_at": iso_now(),
        "direct_inputs": direct_inputs,
        "regen": regen,
        "files": records,
    }
    DP.mkdir(parents=True, exist_ok=True)
    tmp = DP / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    if not post_regen and all_match:
        print("reused")
    elif post_regen and not all_match:
        print("mismatch")
    else:
        print("regenerated")
    return 0


# ---------------------------------------------------------------------------
# ours leg — one as-is `grus-eda cts` invocation (gf180 flag surface)
# ---------------------------------------------------------------------------


def _ours_specs():
    """The five inputs the ours CTS leg consumes — the reference_def
    group is analyze-only and excluded."""
    return [s for s in input_specs() if s["group"] != "reference_def"]


def inputs_unavailable_reason() -> str | None:
    """Guard for the ours leg: every consumed pinned input must be
    present and match its committed oracle per artifacts.json (and
    still exist on disk). Returns a reason string or None."""
    artifacts = read_json(ARTIFACTS_JSON)
    files = (artifacts or {}).get("files") or []
    if not files:
        return ("artifacts.json missing or empty — run "
                "cts_quality_probe.sh artifacts first")
    ours_files = [f for f in files if f.get("group") != "reference_def"]
    bad = [f for f in ours_files if not f.get("match")]
    if bad:
        names = ", ".join(f.get("logical_path", "?") for f in bad[:5])
        return f"pinned inputs missing/mismatched per artifacts.json: {names}"
    missing = [
        str(spec["host_path"]) for spec in _ours_specs()
        if not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


def _not_ran_record(reason: str, build: dict) -> dict:
    rec = cts.not_ran_record(reason)
    rec["record_path"] = rel_design(CTS_JSON)
    rec["build"] = build
    return rec


def cmd_ours() -> int:
    OURS_DIR.mkdir(parents=True, exist_ok=True)
    # A failed run must not leave stale outputs for analyze/compare/census.
    OURS_DEF.unlink(missing_ok=True)
    OURS_REPORT.unlink(missing_ok=True)

    be_s = read_text(OURS_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    build_log = OURS_DIR / "cargo-build.log"

    def build_block(status: str) -> dict:
        return {
            "status": status,
            "exit_code": build_exit,
            "log_path": (rel_design(build_log)
                         if build_log.is_file() else None),
        }

    if build_exit is None:
        rec = _not_ran_record(
            "cargo_build_missing — run cts_quality_probe.sh ours "
            "(it builds target/release/grus-eda first)",
            build_block("missing"),
        )
        rec["reason"] = "cargo_build_missing"
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print("ours: cargo_build_missing")
        return 0
    if build_exit != 0:
        rec = _not_ran_record("cargo_build_failed", build_block("failed"))
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"ours: cargo_build_failed (exit {build_exit})")
        return 0
    if not GRUS.is_file():
        rec = _not_ran_record("binary_missing", build_block("ok"))
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"ours: binary_missing ({GRUS})")
        return 0
    reason = inputs_unavailable_reason()
    if reason is not None:
        rec = _not_ran_record("inputs_unavailable", build_block("ok"))
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"ours: inputs_unavailable ({reason})")
        return 0

    args = [
        str(GRUS),
        "cts",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--lib", str(LIB),
        "--def", str(REF_DEF),
        "--sdc", str(FINAL_SDC),
        "--def-out", str(OURS_DEF),
        "--report", str(OURS_REPORT),
        "--root-buf", CTS_ROOT_BUF,
        "--buf-list", CTS_BUF_LIST,
        "--wire-layer", CTS_WIRE_LAYER,
        "--dummy-cells", CTS_DUMMY_CELLS,
    ]
    rec = {
        "ran": True,
        "reason": None,
        "argv": placement.logical_argv(args),
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "build": build_block("ok"),
        "logs": {
            "stdout": rel_design(CTS_STDOUT),
            "stderr": rel_design(CTS_STDERR),
        },
        "record_path": rel_design(CTS_JSON),
        "completed": False,
        "metrics": {},
        "load_phases": {"observed": False, "phases": {},
                        "expected": CTS_PHASES, "missing": CTS_PHASES},
        "warnings": [],
        "first_error": None,
        "first_error_source": None,
        "out_def": {"present": False, "path": None, "bytes": None,
                    "sha256": None},
        "report": {"present": False, "path": None, "bytes": None,
                   "sha256": None},
    }

    env = dict(os.environ)
    env["GRUS_PHASE_TIMING"] = "1"
    t0 = time.monotonic()
    try:
        cp = subprocess.run(args, capture_output=True,
                            timeout=PROBE_TIMEOUT_S, env=env)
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
    rec["timed_out"] = timed_out

    out_text = out_b.decode("utf-8", "replace")
    err_text = err_b.decode("utf-8", "replace")
    CTS_STDOUT.write_text(out_text)
    CTS_STDERR.write_text(err_text)

    rec["metrics"] = {"cts_line": parse_cts_stdout(out_text)}
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["load_phases"] = parse_load_phases(err_text)
    rec["warnings"] = probe_warnings(err_text)

    rep = parse_report_json(OURS_REPORT)
    rec["metrics"]["report"] = rep.get("report")
    rec["metrics"]["report_parse_status"] = rep.get("parse_status")
    if rep.get("fields") is not None:
        rec["metrics"]["report_fields"] = rep["fields"]

    failed = timed_out or rc != 0
    if failed:
        rec["first_error"], rec["first_error_source"] = cts_first_error(
            err_text, out_text, timed_out, rc
        )

    if OURS_DEF.is_file():
        rec["out_def"] = {
            "present": True,
            "path": rel_design(OURS_DEF),
            "bytes": OURS_DEF.stat().st_size,
            "sha256": sha256_file(OURS_DEF),
        }
    if OURS_REPORT.is_file():
        rec["report"] = {
            "present": True,
            "path": rel_design(OURS_REPORT),
            "bytes": OURS_REPORT.stat().st_size,
            "sha256": sha256_file(OURS_REPORT),
        }

    cts_line_ok = (rec["metrics"]["cts_line"] or {}).get(
        "parse_status") == "ok"
    report_ok = rec["metrics"].get("report_parse_status") == "ok"
    rec["completed"] = bool(
        rc == 0 and not timed_out and rec["out_def"]["present"]
        and cts_line_ok and report_ok
    )

    CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(
        f"ours: exit={rc} {rec['runtime_ms']}ms "
        f"completed={rec['completed']} out_def={rec['out_def']['present']}"
    )
    return 0


def build_ours_leg() -> dict:
    """The ours-leg projection for comparison/census — the cts.json
    record plus the cargo-build block (same shape as the cts probe's
    grus_eda leg)."""
    be_s = read_text(OURS_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    build_log = OURS_DIR / "cargo-build.log"
    build = {
        "status": ("ok" if build_exit == 0
                   else "failed" if build_exit is not None else "missing"),
        "exit_code": build_exit,
        "log_path": (rel_design(build_log) if build_log.is_file() else None),
    }
    leg = read_json(CTS_JSON)
    if not isinstance(leg, dict):
        leg = cts.not_ran_record(
            "cts.json missing — the ours phase did not run"
        )
        leg["record_path"] = rel_design(CTS_JSON)
    leg["build"] = build
    leg.setdefault("record_path", rel_design(CTS_JSON))
    return leg


# ---------------------------------------------------------------------------
# analysis legs — identical-Tcl OpenROAD captures under analyze/{ref,ours}
# ---------------------------------------------------------------------------

ANALYSIS_INT_KEYS = {
    "def_components", "def_signal_nets", "clock_cell_instances",
    "sink_pins", "clock_net_count", "clock_net_hpwl_dbu",
}
ANALYSIS_FLOAT_KEYS = {
    "lat_min", "lat_max", "wcs_setup", "wcs_hold",
    "wns_setup_ns", "tns_setup_ns", "wns_hold_ns", "tns_hold_ns",
}


def _staged_def_info(leg_dir: Path, source: Path) -> dict:
    staged = leg_dir / "gcd.cts.def"
    info = {
        "path": None,
        "bytes": None,
        "sha256": None,
        "source_path": rel_design(source),
        "source_sha256": (
            sha256_file(source) if source.is_file() else None
        ),
        "matches_source": None,
    }
    if staged.is_file():
        info["path"] = rel_design(staged)
        info["bytes"] = staged.stat().st_size
        info["sha256"] = sha256_file(staged)
        if info["source_sha256"]:
            info["matches_source"] = (
                info["sha256"] == info["source_sha256"]
            )
    return info


def parse_analyze_stages(log_text: str) -> dict:
    """ANALYZE-BEFORE/ANALYZE-TIME marker pairs per stage. Markers are
    evidence, not proof — cross-checked against exit_code downstream."""
    befores = set(RE_ANALYZE_BEFORE.findall(log_text))
    times = dict(RE_ANALYZE_TIME.findall(log_text))
    stages = {}
    for stage in ANALYZE_STAGES:
        stages[stage] = {
            "present": stage in befores,
            "completed": stage in times,
            "elapsed_ms": inum(times.get(stage)),
        }
    done = [s for s in ANALYZE_STAGES if stages[s]["completed"]]
    return {
        "stages": stages,
        "last_completed_stage": done[-1] if done else None,
    }


def _scalars_typed(leg_dir: Path) -> tuple:
    raw = parse_scalars(leg_dir / "analysis_scalars.tcl")
    out = {}
    for k, v in raw.items():
        if k in ANALYSIS_INT_KEYS:
            out[k] = inum(v)
        elif k in ANALYSIS_FLOAT_KEYS:
            out[k] = fnum(v)
        else:
            out[k] = v
    return raw, out


def _check_block(log_text: str) -> tuple:
    """(block_text, violation_lines, excerpt) from CHECK_BEGIN..END."""
    m = re.search(r"CHECK_BEGIN(.*?)CHECK_END", log_text, re.S)
    if not m:
        return "", [], None
    block = m.group(1)
    lines = [
        ln.strip()[:200] for ln in block.splitlines()
        if placement.RE_CHECK_NOISE.search(ln)
    ]
    return block, lines[:20], block.strip()[:2048] or None


def build_analysis_leg(leg: str) -> dict:
    """One analysis leg block (comparison.md): ran/skipped_reason/
    staged_def/tcl/openroad_analysis/stages/check_placement/
    clock_skew/insertion_latency/wns_tns/census/clock_net/def_stats/
    warnings/ok — degrade-not-fail throughout."""
    leg_dir = REF_A_DIR if leg == "ref" else OURS_A_DIR
    source = CTS_REF_DEF if leg == "ref" else OURS_DEF
    rec = {
        "leg": leg,
        "ran": False,
        "skipped_reason": None,
        "staged_def": _staged_def_info(leg_dir, source),
        "tcl": None,
        "openroad_analysis": {
            "command": None, "exit_code": None, "runtime_s": None,
            "log_path": None, "ok": False,
        },
        "stages": {s: {"present": False, "completed": False,
                       "elapsed_ms": None} for s in ANALYZE_STAGES},
        "last_completed_stage": None,
        "check_placement": {
            "violations": None, "violations_parsed": False,
            "failure_lines": 0, "parse_status": "unavailable",
            "violation_lines": [], "check_block_excerpt": None,
        },
        "clock_skew": {
            "wcs_setup": None, "wcs_hold": None,
            "setup_table": None, "hold_table": None,
            "parse_status": "unavailable",
        },
        "insertion_latency": {
            "lat_min": None, "lat_max": None, "sink_pins": None,
            "parse_status": "unavailable",
        },
        "wns_tns": {
            "wns_setup_ns": None, "tns_setup_ns": None,
            "wns_hold_ns": None, "tns_hold_ns": None,
            "parse_status": "unavailable",
        },
        "census": None,
        "clock_net": {
            "count": None, "hpwl_dbu": None,
            "def_units_dbu_per_micron": None, "hpwl_um": None,
        },
        "def_stats": {
            "components": None, "signal_nets": None,
            "def_units_dbu_per_micron": None,
        },
        "scalars": {},
        "scalars_present": [],
        "warning_error_census": None,
        "coded_lines": 0,
        "warning_excerpts": [],
        "ok": False,
        "parse_status": "not_run",
    }

    skip = read_text(leg_dir / "skipped.txt").strip()
    if skip:
        rec["skipped_reason"] = skip
        rec["parse_status"] = "skipped"
        return rec

    tcl = leg_dir / "analyze.tcl"
    if tcl.is_file():
        rec["tcl"] = {"path": rel_design(tcl), "sha256": sha256_file(tcl)}

    cap = cap_exit(leg_dir, "openroad_analysis")
    rec["ran"] = cap["exit_present"]
    rec["openroad_analysis"].update({
        "command": cap["command"],
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
    })
    if not cap["exit_present"]:
        rec["parse_status"] = "not_run"
        return rec

    log_text = cap["log_text"]
    exit_code = cap["exit_code"]
    st = parse_analyze_stages(log_text)
    rec["stages"] = st["stages"]
    rec["last_completed_stage"] = st["last_completed_stage"]

    # check_placement — violations + bounded per-kind detail (Q2).
    chk = parse_check_placement(log_text, exit_code)
    _block, viol_lines, excerpt = _check_block(log_text)
    m_rc = re.search(r"^CHECK_TCL_RC (-?\d+)\s*$", log_text, re.M)
    m_err = re.search(r"^CHECK_TCL_ERROR (.*)$", log_text, re.M)
    rec["check_placement"].update({
        "violations": chk.get("violations"),
        "violations_parsed": chk.get("violations_parsed"),
        "failure_lines": chk.get("failure_lines"),
        "parse_status": chk.get("parse_status"),
        "tcl_rc": inum(m_rc.group(1)) if m_rc else None,
        "tcl_error": m_err.group(1).strip()[:300] if m_err else None,
        "violation_lines": viol_lines,
        "check_block_excerpt": excerpt,
    })

    # Scalars — tool-emitted analysis_scalars.tcl, never hand-computed.
    scalars_raw, scalars = _scalars_typed(leg_dir)
    rec["scalars"] = scalars
    rec["scalars_present"] = sorted(scalars_raw.keys())

    skew = {}
    for clk, src_lat, _sp, tgt_lat, _tp, skew_v, kind in (
        RE_SKEW_TABLE.findall(log_text)
    ):
        skew[kind] = {
            "clock": clk,
            "skew": fnum(skew_v),
            "source_latency": fnum(src_lat),
            "target_latency": fnum(tgt_lat),
        }
    skew_ok = set(skew) == {"setup", "hold"}
    rec["clock_skew"].update({
        "wcs_setup": scalars.get("wcs_setup"),
        "wcs_hold": scalars.get("wcs_hold"),
        "setup_table": skew.get("setup"),
        "hold_table": skew.get("hold"),
        "parse_status": "ok" if skew_ok else (
            "partial" if skew else "unavailable"),
    })

    lat_keys = ("lat_min", "lat_max", "sink_pins")
    rec["insertion_latency"].update({
        "lat_min": scalars.get("lat_min"),
        "lat_max": scalars.get("lat_max"),
        "sink_pins": scalars.get("sink_pins"),
        "parse_status": (
            "ok" if all(scalars.get(k) is not None for k in lat_keys)
            else "partial" if any(
                scalars.get(k) is not None for k in lat_keys
            ) else "unavailable"),
    })

    wns_keys = ("wns_setup_ns", "tns_setup_ns",
                "wns_hold_ns", "tns_hold_ns")
    rec["wns_tns"].update({
        "wns_setup_ns": scalars.get("wns_setup_ns"),
        "tns_setup_ns": scalars.get("tns_setup_ns"),
        "wns_hold_ns": scalars.get("wns_hold_ns"),
        "tns_hold_ns": scalars.get("tns_hold_ns"),
        "parse_status": (
            "ok" if all(scalars.get(k) is not None for k in wns_keys)
            else "partial" if any(
                scalars.get(k) is not None for k in wns_keys
            ) else "unavailable"),
    })

    census = parse_census_file(leg_dir / "analysis_census.txt")
    census["clock_cell_instances"] = scalars.get("clock_cell_instances")
    rec["census"] = census

    staged = leg_dir / "gcd.cts.def"
    units = _def_units_or_none(staged) if staged.is_file() else None
    hpwl_dbu = scalars.get("clock_net_hpwl_dbu")
    rec["clock_net"].update({
        "count": scalars.get("clock_net_count"),
        "hpwl_dbu": hpwl_dbu,
        "def_units_dbu_per_micron": units,
        "hpwl_um": (
            round(hpwl_dbu / units, 6)
            if hpwl_dbu is not None and units else None
        ),
    })
    rec["def_stats"].update({
        "components": scalars.get("def_components"),
        "signal_nets": scalars.get("def_signal_nets"),
        "def_units_dbu_per_micron": units,
    })

    lines = log_text.splitlines()
    rec["warning_error_census"] = code_census(lines)
    rec["coded_lines"] = sum(1 for ln in lines if LOG_CODES.match(ln))
    rec["warning_excerpts"] = bucket_excerpts(lines, limit=20)

    # ok: exit 0 alone is never success — every required stage marker
    # must have completed and the core scalars must parse.
    markers_done = all(
        rec["stages"][s]["completed"] for s in ANALYZE_STAGES
    )
    core_scalars = all(
        scalars.get(k) is not None
        for k in ("wcs_setup", "lat_min", "lat_max", "sink_pins")
    )
    rec["ok"] = bool(exit_code == 0 and markers_done and core_scalars)
    rec["openroad_analysis"]["ok"] = rec["ok"]

    degraded = []
    if exit_code != 0:
        degraded.append(f"openroad_analysis exit={exit_code}")
    missing_markers = [
        s for s in ANALYZE_STAGES
        if not rec["stages"][s]["completed"]
    ]
    if missing_markers:
        degraded.append(f"incomplete stages: {','.join(missing_markers)}")
    if not core_scalars:
        degraded.append("core scalars missing/unparsable")
    rec["parse_status"] = (
        "ok" if rec["ok"]
        else "partial" if exit_code == 0 else "failed"
    )
    if degraded:
        rec["degraded"] = degraded
    return rec


def tcl_identical_modulo_def_path() -> bool | None:
    """Both analyze.tcl files must be byte-identical except the DEF
    path — the like-for-like premise of the comparison."""
    t_ref = read_text(REF_A_DIR / "analyze.tcl")
    t_ours = read_text(OURS_A_DIR / "analyze.tcl")
    if not t_ref or not t_ours:
        return None

    def blanked(text: str) -> str:
        return "\n".join(
            ln for ln in text.splitlines() if "gcd.cts.def" not in ln
        )

    return blanked(t_ref) == blanked(t_ours)


# ---------------------------------------------------------------------------
# comparison — two-sided metrics, reference recheck, buffer census
# ---------------------------------------------------------------------------

# (key, block, field, units) — delta = ours − ref, signed.
METRIC_ROWS = [
    ("worst_clock_skew_setup_ns", "clock_skew", "wcs_setup", "ns"),
    ("worst_clock_skew_hold_ns", "clock_skew", "wcs_hold", "ns"),
    ("insertion_latency_min_ns", "insertion_latency", "lat_min", "ns"),
    ("insertion_latency_max_ns", "insertion_latency", "lat_max", "ns"),
    ("clock_sinks", "insertion_latency", "sink_pins", "count"),
    ("wns_setup_ns", "wns_tns", "wns_setup_ns", "ns"),
    ("tns_setup_ns", "wns_tns", "tns_setup_ns", "ns"),
    ("wns_hold_ns", "wns_tns", "wns_hold_ns", "ns"),
    ("tns_hold_ns", "wns_tns", "tns_hold_ns", "ns"),
    ("check_placement_violations", "check_placement", "violations",
     "count"),
    ("clock_cell_instances", "census", "clock_cell_instances", "count"),
    ("clock_net_hpwl_dbu", "clock_net", "hpwl_dbu", "dbu"),
    ("def_components", "def_stats", "components", "count"),
]


def _leg_value(leg: dict, block: str, field: str):
    b = (leg or {}).get(block)
    if not isinstance(b, dict):
        return None
    return b.get(field)


def build_metrics(ref_leg: dict, our_leg: dict) -> dict:
    metrics = {}
    for key, block, field, units in METRIC_ROWS:
        ours_v = _leg_value(our_leg, block, field)
        ref_v = _leg_value(ref_leg, block, field)
        delta = (
            ours_v - ref_v
            if ours_v is not None and ref_v is not None else None
        )
        metrics[key] = {
            "ours": ours_v,
            "ref": ref_v,
            "delta": delta,
            "delta_units": units,
        }
    return metrics


RECHECK_KEYS = [
    "skew_setup_ns", "skew_hold_ns", "latency_min_ns",
    "latency_max_ns", "clock_cell_instances", "clock_net_hpwl_dbu",
    "clock_net_hpwl_um", "def_components", "def_signal_nets",
    "sinks", "tree_depth",
]

_GOLDEN_MAP = {
    "skew_setup_ns": "setup_worst_skew",
    "skew_hold_ns": "hold_worst_skew",
    "latency_min_ns": "insertion_latency_min",
    "latency_max_ns": "insertion_latency_max",
    "clock_cell_instances": "inserted_total",
    "clock_net_hpwl_dbu": "clock_net_hpwl_dbu",
    "clock_net_hpwl_um": "clock_net_wirelength_um",
    "def_components": "def_components",
    "def_signal_nets": "def_signal_nets",
    "sinks": "sinks",
    "tree_depth": "tree_depth",
}


def build_reference_recheck(ref_leg: dict) -> dict:
    """Q4: the committed in-CTS census values vs this run's
    analysis-only re-measurement of the same DEF."""
    cts_census = read_json(CTS_PROBE_CENSUS) or {}
    golden = (
        ((cts_census.get("reference") or {}).get("metrics") or {})
        .get("golden") or {}
    )
    in_cts = {k: golden.get(g) for k, g in _GOLDEN_MAP.items()}
    leg = ref_leg or {}
    census = leg.get("census") or {}
    clock_net = leg.get("clock_net") or {}
    def_stats = leg.get("def_stats") or {}
    lat = leg.get("insertion_latency") or {}
    skew = leg.get("clock_skew") or {}
    clock_cell_instances = census.get("clock_cell_instances")
    if clock_cell_instances is None:
        clock_cell_instances = census.get("total")
    analysis_only = {
        "skew_setup_ns": skew.get("wcs_setup"),
        "skew_hold_ns": skew.get("wcs_hold"),
        "latency_min_ns": lat.get("lat_min"),
        "latency_max_ns": lat.get("lat_max"),
        "clock_cell_instances": clock_cell_instances,
        "clock_net_hpwl_dbu": clock_net.get("hpwl_dbu"),
        "clock_net_hpwl_um": clock_net.get("hpwl_um"),
        "def_components": def_stats.get("components"),
        "def_signal_nets": def_stats.get("signal_nets"),
        "sinks": lat.get("sink_pins"),
        # The analysis leg emits no tree-depth scalar — single-sided.
        "tree_depth": None,
    }
    deltas = {}
    for k in RECHECK_KEYS:
        a, i = analysis_only.get(k), in_cts.get(k)
        deltas[k] = (a - i) if (a is not None and i is not None) else None
    missing = [k for k in RECHECK_KEYS
               if in_cts.get(k) is None and analysis_only.get(k) is None]
    return {
        "source": "tests/designs/gf180mcu/cts_probe_census.json",
        "oracle_path": rel_design(CTS_PROBE_CENSUS),
        "in_cts": in_cts,
        "analysis_only": analysis_only,
        "deltas": deltas,
        "parse_status": (
            "ok" if in_cts else "missing_oracle"
        ),
        "note": (
            "in_cts values were captured inside the CTS process; "
            "analysis_only re-measures the same DEF in a clean "
            "analysis-only process — deltas expose any "
            "process-dependent difference. tree_depth is "
            "single-sided (in-CTS only; the analysis Tcl emits no "
            "depth scalar)."
        ),
    }


def build_buffer_census(ref_leg: dict, our_leg: dict) -> dict:
    ref_c = (ref_leg or {}).get("census") or {}
    our_c = (our_leg or {}).get("census") or {}
    ref_pm = ref_c.get("per_master") or {}
    our_pm = our_c.get("per_master") or {}
    masters = sorted(set(ref_pm) | set(our_pm))
    per_master = {}
    for m in masters:
        r = (ref_pm.get(m) or {}).get("count")
        o = (our_pm.get(m) or {}).get("count")
        per_master[m] = {
            "ref_count": r,
            "ours_count": o,
            "delta": (o - r) if (o is not None and r is not None)
            else None,
        }
    return {
        "selection": (
            "master-based: every instance whose master is in the "
            "7-macro clock-cell set (clkbuf_{1,2,4,8,16} + clkinv_2 + "
            "inv_4) — counts all clock-cell-master instances, "
            "including any pre-existing ones; it cannot distinguish "
            "CTS-inserted from already-present cells"
        ),
        "per_master": per_master,
        "tree": {"ref": ref_c.get("tree"), "ours": our_c.get("tree")},
        "dummy": {"ref": ref_c.get("dummy"), "ours": our_c.get("dummy")},
        "totals": {
            "ref": ref_c.get("total"),
            "ours": our_c.get("total"),
            "delta": (
                (our_c.get("total") or 0) - (ref_c.get("total") or 0)
                if our_c.get("total") is not None
                and ref_c.get("total") is not None else None
            ),
        },
    }


def build_ours_construction(ours_leg: dict) -> dict:
    """The ours leg's cts.report.json construction counts — recorded
    separately from the DEF-level census (they can disagree; both are
    evidence, never merged)."""
    report = ((ours_leg or {}).get("metrics") or {}).get("report") or {}
    fields = (
        "inserted_instances", "tree_buffers", "dummy_loads",
        "clock_subnets", "sinks", "tree_depth",
        "avg_sink_wirelength_um", "clock_net_wirelength_um",
        "clock_net_wirelength_basis", "def_components",
        "def_signal_nets", "cts_root_buf", "cts_buf_list",
    )
    return {
        "parse_status": (
            (ours_leg or {}).get("metrics", {}).get(
                "report_parse_status") or "missing"
        ),
        "report": {k: report.get(k) for k in fields},
    }


def comparison_inputs() -> dict:
    """The six pinned inputs under their spec names, path + sha256
    from the artifacts record (live hash as fallback)."""
    artifacts = read_json(ARTIFACTS_JSON) or {}
    by_path = {
        f.get("host_path"): f for f in (artifacts.get("files") or [])
    }
    out = {}
    for spec in input_specs():
        key = spec["group"] + ":" + spec["key"]
        rec = by_path.get(str(spec["host_path"])) or {}
        out[key] = {
            "path": rec.get("host_path") or str(spec["host_path"]),
            "sha256": rec.get("sha256")
            or (sha256_file(spec["host_path"])
                if spec["host_path"].is_file() else None),
        }
    return out


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    ours_leg = build_ours_leg()
    ref_leg = build_analysis_leg("ref")
    our_leg = build_analysis_leg("ours")
    tcl_same = tcl_identical_modulo_def_path()

    metrics = build_metrics(ref_leg, our_leg)
    recheck = build_reference_recheck(ref_leg)
    buffer_census = build_buffer_census(ref_leg, our_leg)
    ours_construction = build_ours_construction(ours_leg)

    ran_count = sum(
        1 for leg in (ours_leg, ref_leg, our_leg) if leg.get("ran")
    )
    parse_status = (
        "ok" if ran_count == 3
        else "partial" if ran_count else "failed"
    )
    if tcl_same is False:
        parse_status = "partial"

    payload = {
        "parse_status": parse_status,
        "generated_at": iso_now(),
        "inputs": comparison_inputs(),
        "ours_leg": ours_leg,
        "analysis": {
            "ref": ref_leg,
            "ours": our_leg,
            "tcl_identical_modulo_def_path": tcl_same,
        },
        "metrics": metrics,
        "reference_recheck": recheck,
        "buffer_census": buffer_census,
        "ours_construction": ours_construction,
        "notes": [
            "Symmetric comparison only where both legs produced the "
            "quantity; a missing side is null with its reason, never "
            "a fabricated value.",
            "analysis.ref re-measures the committed reference DEF in "
            "a clean analysis-only process; its values are compared "
            "against the in-CTS census under reference_recheck.",
            "The buffer census is master-based (all instances with "
            "clock-cell masters), not inserted-vs-pre-CTS diffed — "
            "see buffer_census.selection.",
            "deltas are ours − ref, signed; no percentages computed.",
        ],
    }
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    return 0


# ---------------------------------------------------------------------------
# first_blocking_class — ordered classifier (comparison.md)
# ---------------------------------------------------------------------------


def _def_parse_hit(leg: dict, leg_name: str, ours_cts: dict):
    """def_parse evidence or None: DEF absent (leg skipped) or the
    analysis failed at/before read_inputs completed."""
    if leg.get("skipped_reason"):
        if leg_name == "ours":
            cts_rec = ours_cts or {}
            fe = cts_rec.get("first_error") or cts_rec.get("reason")
            evid = (
                f"ours DEF absent — analyze/ours skipped: "
                f"{leg['skipped_reason']}; ours/cts.json "
                f"exit_code={cts_rec.get('exit_code')} "
                f"reason={cts_rec.get('reason')} "
                f"first_error={str(fe)[:200]}"
            )
        else:
            evid = (
                f"{leg_name} DEF absent — analyze/{leg_name} skipped: "
                f"{leg['skipped_reason']}"
            )
        return {"class": "def_parse", "leg": leg_name,
                "evidence": evid}
    if not leg.get("ran"):
        return None
    ri = (leg.get("stages") or {}).get("read_inputs") or {}
    if not ri.get("completed"):
        oa = leg.get("openroad_analysis") or {}
        return {
            "class": "def_parse",
            "leg": leg_name,
            "evidence": (
                f"{leg_name} read_inputs stage did not complete "
                f"(last_completed_stage="
                f"{leg.get('last_completed_stage')}, exit_code="
                f"{oa.get('exit_code')}); log: {oa.get('log_path')}"
            ),
        }
    return None


def _analysis_crash_hit(leg: dict, leg_name: str):
    """analysis_crash evidence or None: nonzero exit, missing required
    markers past read_inputs, or no capture at all."""
    if leg.get("skipped_reason"):
        return None
    oa = leg.get("openroad_analysis") or {}
    if not leg.get("ran"):
        return {
            "class": "analysis_crash",
            "leg": leg_name,
            "evidence": (
                f"{leg_name} produced no openroad_analysis capture "
                f"and no skipped.txt — container body or handoff "
                f"failure; see analyze/container_reexec.log"
            ),
        }
    exit_code = oa.get("exit_code")
    missing = [
        s for s in ANALYZE_STAGES
        if not ((leg.get("stages") or {}).get(s) or {}).get("completed")
    ]
    if exit_code not in (None, 0) or missing:
        tail = ""
        log_path = oa.get("log_path")
        if log_path:
            tail = (log_tail(HERE / log_path) or "")[:200]
        return {
            "class": "analysis_crash",
            "leg": leg_name,
            "evidence": (
                f"{leg_name} openroad_analysis exit_code={exit_code}; "
                f"last_completed_stage={leg.get('last_completed_stage')}; "
                f"incomplete stages={missing or 'none'}; "
                f"log tail: {tail}"
            ),
        }
    return None


def _output_parse_gaps(leg: dict) -> list:
    """Gaps that make a cleanly-run leg's metrics unparsable."""
    gaps = []
    scalars = leg.get("scalars") or {}
    for k in ("wcs_setup", "lat_min", "lat_max", "sink_pins"):
        if scalars.get(k) is None:
            gaps.append(f"scalar {k} missing")
    cen = leg.get("census") or {}
    if cen.get("parse_status") not in ("ok", "partial"):
        gaps.append(f"census parse_status={cen.get('parse_status')}")
    elif cen.get("total") is None:
        gaps.append("census total missing")
    skew = leg.get("clock_skew") or {}
    if skew.get("setup_table") is None or skew.get("hold_table") is None:
        gaps.append("skew tables missing")
    wns = leg.get("wns_tns") or {}
    for k in ("wns_setup_ns", "tns_setup_ns",
              "wns_hold_ns", "tns_hold_ns"):
        if wns.get(k) is None:
            gaps.append(f"wns_tns {k} missing")
    return gaps


def _output_parse_hit(leg: dict, leg_name: str):
    if leg.get("skipped_reason") or not leg.get("ran"):
        return None
    oa = leg.get("openroad_analysis") or {}
    if oa.get("exit_code") != 0:
        return None
    missing = [
        s for s in ANALYZE_STAGES
        if not ((leg.get("stages") or {}).get(s) or {}).get("completed")
    ]
    if missing:
        return None
    gaps = _output_parse_gaps(leg)
    if not gaps:
        return None
    return {
        "class": "output_parse",
        "leg": leg_name,
        "evidence": (
            f"{leg_name} ran clean (exit 0, all markers) but metric "
            f"extraction failed: {'; '.join(gaps[:6])}"
        ),
    }


def first_blocking_class(artifacts: dict, comparison, ours_leg: dict):
    """Ordered classifier: ours leg first, then the reference leg.
    Returns {"class","leg","evidence"} — evidence is verbatim."""
    ours_leg = ours_leg or {}
    comparison = comparison if isinstance(comparison, dict) else {}
    analysis = comparison.get("analysis") or {}
    our_leg = analysis.get("ours") or {}
    ref_leg = analysis.get("ref") or {}

    files = (artifacts or {}).get("files") or []
    if not files:
        return {"class": "def_parse", "leg": "ours",
                "evidence": ("artifacts.json missing or empty — the "
                             "artifacts phase did not run")}

    # 1. def_parse — ours first, then reference.
    for leg, name in ((our_leg, "ours"), (ref_leg, "ref")):
        hit = _def_parse_hit(leg, name, ours_leg)
        if hit:
            return hit

    # 2. placement_illegal — ours only; ref violations are a finding,
    #    not a blocker. A hard check_placement error (violations
    #    unparsable but failure lines present) is illegal evidence too.
    our_chk = our_leg.get("check_placement") or {}
    viol = our_chk.get("violations")
    illegal = (
        (viol is not None and viol > 0)
        or (viol is None and (our_chk.get("failure_lines") or 0) > 0)
    )
    if illegal:
        excerpt = (our_chk.get("check_block_excerpt") or "")[:300]
        return {
            "class": "placement_illegal",
            "leg": "ours",
            "evidence": (
                f"ours check_placement violations={viol} "
                f"failure_lines={our_chk.get('failure_lines')} "
                f"parse_status={our_chk.get('parse_status')} "
                f"tcl_error={our_chk.get('tcl_error')}; "
                f"check block excerpt: {excerpt}"
            ),
        }

    # 3. analysis_crash — ours first, then reference.
    for leg, name in ((our_leg, "ours"), (ref_leg, "ref")):
        hit = _analysis_crash_hit(leg, name)
        if hit:
            return hit

    # 4. output_parse — ours first, then reference; also fires when
    #    comparison.json itself is missing/malformed.
    if not comparison:
        return {"class": "output_parse", "leg": "compare",
                "evidence": ("compare/comparison.json missing or "
                             "malformed")}
    for leg, name in ((our_leg, "ours"), (ref_leg, "ref")):
        hit = _output_parse_hit(leg, name)
        if hit:
            return hit

    # 5. none.
    return {
        "class": "none",
        "leg": None,
        "evidence": (
            f"ours leg ok={our_leg.get('ok')} "
            f"violations={viol} ref leg ok={ref_leg.get('ok')} "
            f"violations={_leg_value(ref_leg, 'check_placement', 'violations')}"
        ),
    }


# ---------------------------------------------------------------------------
# buffer-family / clock-cell presence census (census.md)
# ---------------------------------------------------------------------------


def clock_cell_family_census() -> dict:
    """LEF+Liberty presence for all 7 clock-cell flag-surface macros —
    extends emit_cts_probe.buffer_family_census's check to clkinv_2
    and the substituted inv_4."""
    lef_text = read_text(LEF)
    lib_text = read_text(LIB)
    out = {
        "parse_status": "ok" if (lef_text and lib_text) else (
            "partial" if (lef_text or lib_text) else "failed"),
        "cell_lef": {"present": LEF.is_file(),
                     "path": rel_design(LEF),
                     "sha256": sha256_file(LEF) if LEF.is_file() else None},
        "tt_liberty": {"present": LIB.is_file(),
                       "path": rel_design(LIB),
                       "sha256": sha256_file(LIB) if LIB.is_file() else None},
        "macros": list(CTS_DUMMY_SHORT),
        "lef": {},
        "lib": {},
        "all_present": None,
    }
    all_ok = True
    for short in CTS_DUMMY_SHORT:
        full = f"{SCL}__{short}"
        lef_ok = bool(
            lef_text
            and re.search(rf"^MACRO\s+{re.escape(full)}\b", lef_text, re.M)
        )
        lib_ok = bool(
            lib_text
            and re.search(rf"cell\s*\(\s*{re.escape(full)}\s*\)", lib_text)
        )
        out["lef"][short] = {"present": lef_ok, "macro": full}
        out["lib"][short] = {"present": lib_ok, "cell": full}
        all_ok = all_ok and lef_ok and lib_ok
    out["all_present"] = all_ok if (lef_text and lib_text) else None
    return out


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------

SUBSTITUTIONS = [
    {
        "parameter": "root_buf",
        "default": "sky130_fd_sc_hd__clkbuf_16",
        "value": CTS_ROOT_BUF,
    },
    {
        "parameter": "buf_list",
        "default": "sky130 clkbuf_{8,4,2}",
        "value": CTS_BUF_LIST,
    },
    {
        "parameter": "wire_layer",
        "default": "met2",
        "value": CTS_WIRE_LAYER,
    },
    {
        "parameter": "dummy_cells",
        "default": ("sky130 clkbuf_{1,2,4,8,16} + clkinv_2 + inv_6"),
        "value": CTS_DUMMY_CELLS,
        "note": (
            "inv_4 substitutes for sky130's inv_6, which gf180mcuD "
            "does not carry; inv_4 is the strongest inverting dummy "
            "candidate in the pinned LEF/Liberty (clock_cell_family "
            "census)"
        ),
    },
]


def _file_stamp(path: Path):
    if not path or not path.is_file():
        return {"path": rel_design(path) if path else None,
                "bytes": None, "sha256": None}
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def build_environment() -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    openroad_version = None
    if OPENROAD_VERSION.is_file():
        lines = read_text(OPENROAD_VERSION).splitlines()
        openroad_version = lines[0].strip() if lines else None
    grus_version = (
        tool_version([str(GRUS), "--version"]) if GRUS.is_file() else None
    )
    be_s = read_text(OURS_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    if build_exit == 0:
        build_status = "ok"
    elif build_exit is not None:
        build_status = "failed"
    else:
        build_status = "missing"
    return {
        "python": platform.python_version(),
        "platform": host,
        "container_image": IMAGE,
        "container_image_pin": PIN,
        "openroad_version": openroad_version,
        "pdk": {
            "root": str(PDK_HOST_ROOT),
            "variant": VARIANT,
            "lib": _file_stamp(LIB),
            "lef": _file_stamp(LEF),
            "tlef": _file_stamp(TLEF),
        },
        "grus_eda_version": grus_version,
        "grus_build": {
            "status": build_status,
            "exit_code": build_exit,
            "binary": "target/release/grus-eda",
        },
    }


def build_warnings(ours_leg: dict, comparison: dict) -> list:
    warns = []
    seen = set()

    def add(prefix, text):
        text = str(text).strip()
        if not text:
            return
        key = text[:200]
        if key in seen or len(warns) >= 20:
            return
        seen.add(key)
        warns.append(f"{prefix}: {text[:200]}")

    ours_leg = ours_leg or {}
    if ours_leg.get("first_error"):
        add("ours", f"first_error: {ours_leg['first_error']}")
    for w in (ours_leg.get("warnings") or [])[:5]:
        add("ours", w)
    analysis = (comparison or {}).get("analysis") or {}
    for leg_name, prefix in (("ours", "analysis.ours"),
                             ("ref", "analysis.ref")):
        leg = analysis.get(leg_name) or {}
        for w in (leg.get("warning_excerpts") or [])[:8]:
            add(prefix, w)
        for g in (leg.get("degraded") or []):
            add(prefix, f"degraded: {g}")
        if leg.get("skipped_reason"):
            add(prefix, f"skipped: {leg['skipped_reason']}")
    for n in ((comparison or {}).get("notes") or []):
        add("compare", n)
    return warns[:20]


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    comp = read_json(COMPARISON_JSON)
    comparison = comp if isinstance(comp, dict) else {}

    ours_leg = comparison.get("ours_leg")
    if not isinstance(ours_leg, dict):
        ours_leg = build_ours_leg()
    analysis = comparison.get("analysis") or {}

    fbc = first_blocking_class(artifacts, comparison, ours_leg)

    census = {
        "probe": "cts-quality-probe",
        "generated_at": iso_now(),
        "environment": build_environment(),
        "inputs": artifacts,
        "ours_leg": ours_leg,
        "analysis": {
            "ref": analysis.get("ref"),
            "ours": analysis.get("ours"),
            "tcl_identical_modulo_def_path": analysis.get(
                "tcl_identical_modulo_def_path"),
        },
        "comparison": {
            "metrics": comparison.get("metrics"),
            "reference_recheck": comparison.get("reference_recheck"),
            "buffer_census": comparison.get("buffer_census"),
            "ours_construction": comparison.get("ours_construction"),
        },
        "substitutions": SUBSTITUTIONS,
        "clock_cell_family": clock_cell_family_census(),
        "first_blocking_class": fbc["class"],
        "blocking_evidence": [fbc["evidence"]],
        "blocking_leg": fbc.get("leg"),
        "warnings": build_warnings(ours_leg, comparison),
        "not_run": list(NOT_RUN),
    }
    OUT_CENSUS.write_text(json.dumps(census, indent=2) + "\n")
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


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
        post_regen = "--post-regen" in args

        def opt_int(name):
            for i, a in enumerate(args):
                if a == name and i + 1 < len(args):
                    try:
                        return int(args[i + 1])
                    except ValueError:
                        return None
            return None

        return cmd_artifacts(
            post_regen,
            opt_int("--placement-artifacts-exit"),
            opt_int("--placement-ref-exit"),
            opt_int("--cts-ref-exit"),
        )
    if cmd == "ours":
        return cmd_ours()
    if cmd == "compare" or cmd == "comparison":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
