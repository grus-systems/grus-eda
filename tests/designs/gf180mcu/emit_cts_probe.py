#!/usr/bin/env python3
"""Clock-tree-synthesis probe for grus-eda on the gf180mcuD gcd
placement.

Measurement only: pins the five inputs the CTS probe needs against
the committed scoping census and the placement-probe census; runs one
clean-state OpenROAD `clock_tree_synthesis` reference leg inside the
pinned LibreLane container on the placement probe's reference placed
DEF; runs exactly one as-is `grus-eda cts` invocation on the same
inputs; parses both capture sets under runs/cts-probe/ into the
deliberately asymmetric comparison; parses the gf180 clock-buffer
family census stdlib-only from the pinned cell LEF and tt Liberty;
and writes the compact committed census. Everything large stays under
gitignored runs/cts-probe/.

Stdlib only. Small helpers are reused by import from the committed
emit_reader_probe.py, emit_placement_probe.py, and emit_drt_probe.py
(same directory); all three modules' main() is guarded so the imports
are side-effect free. The sky130 step-A Tcl lives in
tests/designs/generate_cts_ref.sh and the step-B metrics assembly is
ported into this file with degrade-not-fail semantics — neither can
be imported.

Usage:
    emit_cts_probe.py artifacts [--post-regen]
        [--placement-artifacts-exit N] [--placement-ref-exit N]
    emit_cts_probe.py probe
    emit_cts_probe.py compare
    emit_cts_probe.py census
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

import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
DP = RUNS / "cts-probe"
REF_DIR = DP / "ref"
PROBE_DIR = DP / "probe"
CMP_DIR = DP / "compare"
ART_DIR = DP / "artifacts"
ARTIFACTS_JSON = DP / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "cts_probe_census.json"
SCOPING_CENSUS = HERE / "census.json"
PLACEMENT_CENSUS = HERE / "placement_probe_census.json"

IMAGE = placement.IMAGE
PIN = placement.PIN
FAMILY = placement.FAMILY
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

CTS_DEF = REF_DIR / "gcd.cts.def"
CTS_TCL = REF_DIR / "cts.tcl"
CTS_CENSUS_TXT = REF_DIR / "cts_census.txt"
CTS_SCALARS = REF_DIR / "cts_scalars.tcl"
SKIPPED_TXT = REF_DIR / "skipped.txt"
OPENROAD_LOG = REF_DIR / "openroad_cts.log"
OPENROAD_VERSION = REF_DIR / "openroad.version.txt"
CTS_JSON = PROBE_DIR / "cts.json"
CTS_STDOUT = PROBE_DIR / "cts.stdout.log"
CTS_STDERR = PROBE_DIR / "cts.stderr.log"
OURS_DEF = PROBE_DIR / "gcd.cts.ours.def"
OURS_REPORT = PROBE_DIR / "cts.report.json"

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
metric_group = placement.metric_group
cap_exit = placement.cap_exit
reexec_block = placement.reexec_block
log_tail = placement.log_tail
container_path = placement.container_path
first_error_with_stream = placement.first_error_with_stream
probe_warnings = placement.probe_warnings
code_census = drt.code_census
bucket_excerpts = drt.bucket_excerpts
LOG_CODES = drt.LOG_CODES

NOT_RUN = [
    "sta_endpoint_golden_on_post_cts_def",
    "sta_any_corner",
    "routing_drt",
    "drc",
    "antenna_check",
    "irdrop",
    "multi_corner",
    "picorv32_scaling",
    "production_rust_changes",
    "cts_parameterization",
    "renamed_cell_or_layer_inputs",
    "input_mutation",
    "extra_cli_flags",
    "committed_post_cts_def",
    "pdk_data_or_large_artifacts",
    "generate_cts_ref_sh_modification",
    "existing_probe_modification",
    "any_probe_census_phase",
    "gf180mcu_other_variants",
    "sg13g2",
    "multi_pdk_support_claims",
    "opensta",
]

# The spec-fixed reference invocation (goal.md / reference.md) — the
# same strength progression as the sky130 measuring stick, with the
# gf180mcuD cell names and the capitalized Metal2 wire layer.
CTS_ROOT_BUF = f"{SCL}__clkbuf_16"
CTS_BUF_LIST = f"{SCL}__clkbuf_8 {SCL}__clkbuf_4 {SCL}__clkbuf_2"
CTS_WIRE_UNIT = 20
CTS_WIRE_LAYER = "Metal2"

# Marker-bracketed command stages in the reference Tcl, in order.
REF_STAGES = [
    "clock_tree_synthesis",
    "repair_clock_nets",
    "set_wire_rc",
    "estimate_parasitics",
    "report_surface",
    "cts_census",
    "write_def",
]

BLOCKING_CLASSES = {
    "artifact_acquisition",
    "container_handoff",
    "reference_cts",
    "grus_input_load",
    "grus_buffer_resolution",
    "grus_wire_layer",
    "grus_clock_identification",
    "grus_tree_construction",
    "grus_legalization",
    "grus_def_write",
    "output_parse",
    "none",
}

BUF_FAMILY_NS = ("1", "2", "3", "4", "8", "12", "16", "20")
BUF_CELL_PREFIX = f"{SCL}__clkbuf_"


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    """The five pinned inputs: 3 PDK files, the scoping flow's final
    SDC, and the placement probe's reference placed DEF (the direct
    CTS input for both legs)."""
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
        census = read_json(PLACEMENT_CENSUS)
        ref = (census or {}).get("reference") or {}
        return {
            "bytes": ref.get("def_bytes"),
            "sha256": ref.get("def_sha256"),
        }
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


def placement_rerun_record(artifacts_exit, ref_exit) -> dict:
    return {
        "phases_run": ["artifacts", "ref"],
        "exits": {"artifacts": artifacts_exit, "ref": ref_exit},
        "runtimes": {
            "artifacts": _capture_runtime("placement_artifacts"),
            "ref": _capture_runtime("placement_ref"),
        },
        "log_paths": [
            "runs/cts-probe/artifacts/placement_artifacts.log",
            "runs/cts-probe/artifacts/placement_ref.log",
        ],
    }


def _direct_decision(rec: dict, prior: dict, post_regen: bool) -> str:
    if post_regen:
        if prior.get("first_pass_match"):
            return "reused"
        if rec["match"]:
            return "regenerated"
        return "mismatch" if rec["present"] else "unavailable"
    return "reused" if rec["match"] else "regenerated"


def cmd_artifacts(post_regen: bool, placement_artifacts_exit,
                  placement_ref_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    direct_recs = [r for r in records if r["group"] == "direct_input"]
    prior = read_json(ARTIFACTS_JSON) or {}
    prior_direct = {
        d.get("logical_path"): d for d in (prior.get("direct_inputs") or [])
    }

    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        rerun = placement_rerun_record(
            placement_artifacts_exit, placement_ref_exit
        )
        rerun["post_regen_all_match"] = all_match
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        # placement_rerun stays [] until the post-regen call records
        # the one-shot cascade this probe is permitted to run.
        rerun = []

    direct_inputs = []
    for rec in direct_recs:
        prior_d = prior_direct.get(rec["logical_path"]) or {}
        payload = {
            "logical_path": rec["logical_path"],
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
        "placement_rerun": rerun,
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
# grus-eda cts leg
# ---------------------------------------------------------------------------

RE_CTS_LINE = re.compile(
    r"CTS: design=(\S+), clock=(\S+), buffers=(\d+), depth=(\d+), "
    r"sinks=(\d+), clock-net HPWL=(\S+) um"
)
RE_PHASE_LINE = re.compile(
    r"^phase\s+(\S+)\s+([0-9.]+)\s+ms\s+x(\d+)\s*$"
)
CTS_PHASES = [
    "cts.load.lef",
    "cts.load.liberty",
    "cts.load.def",
    "cts.load.sdc",
    "cts.tree",
    "cts.write.def",
]


def parse_cts_stdout(out_text: str) -> dict:
    m = RE_CTS_LINE.search(out_text)
    if not m:
        return metric_group(
            ["design", "clock", "buffers", "depth", "sinks",
             "clock_net_hpwl_um"]
        )
    return metric_group(
        ["design", "clock", "buffers", "depth", "sinks",
         "clock_net_hpwl_um"],
        {
            "design": m.group(1),
            "clock": m.group(2),
            "buffers": inum(m.group(3)),
            "depth": inum(m.group(4)),
            "sinks": inum(m.group(5)),
            "clock_net_hpwl_um": fnum(m.group(6)),
        },
    )


def parse_load_phases(err_text: str) -> dict:
    """`phase <name> <ms> ms x<count>` stderr lines. These print only
    on the success path (timing::print_report runs after write_def);
    on early `?` returns they are absent — recorded, not treated as
    proof of failure position."""
    phases = {}
    for ln in err_text.splitlines():
        m = RE_PHASE_LINE.match(ln.strip())
        if m:
            phases[m.group(1)] = {
                "ms": fnum(m.group(2)),
                "count": inum(m.group(3)),
            }
    observed = [p for p in CTS_PHASES if p in phases]
    return {
        "observed": bool(observed),
        "phases": phases,
        "expected": CTS_PHASES,
        "missing": [p for p in CTS_PHASES if p not in phases],
        "note": (
            "phase lines print only on the success path; absence on a "
            "failed run is expected and is not proof of failure position"
        ),
    }


def parse_report_json(path: Path) -> dict:
    data = read_json(path)
    if not isinstance(data, dict):
        return {"parse_status": "missing" if not path.is_file() else "invalid",
                "fields": None}
    fields = {
        k: (k in data) for k in (
            "design", "clock", "cts_root_buf", "cts_buf_list",
            "inserted_instances", "tree_buffers", "dummy_loads",
            "clock_subnets", "sinks", "tree_depth",
            "avg_sink_wirelength_um", "clock_net_wirelength_um",
            "clock_net_wirelength_basis", "def_components",
            "def_signal_nets",
        )
    }
    return {"parse_status": "ok", "report": data, "fields": fields}


def cts_first_error(err_text: str, out_text: str, timed_out: bool,
                    rc) -> tuple:
    """First-error extraction per probe.md: anyhow Error:/error:/
    panicked lines first, then the deepest cts:-context line, then
    the last non-empty stderr line."""
    if timed_out:
        return (f"probe timed out after {PROBE_TIMEOUT_S}s",
                "timeout")
    stream, excerpt = first_error_with_stream(err_text, out_text)
    if excerpt:
        return (excerpt, f"{stream}:first_err_re")
    cts_lines = [ln for ln in err_text.splitlines() if "cts" in ln]
    if cts_lines:
        return (cts_lines[-1].strip()[:400], "stderr:cts_context")
    tail = [ln for ln in err_text.splitlines() if ln.strip()]
    if tail:
        return (tail[-1].strip()[:400], "stderr:tail")
    return (None, None)


def inputs_unavailable_reason() -> str | None:
    """Guard for the grus leg: every pinned input must be present and
    match its committed oracle per artifacts.json (and still exist on
    disk). Returns a reason string or None."""
    artifacts = read_json(ARTIFACTS_JSON)
    files = (artifacts or {}).get("files") or []
    if not files:
        return ("artifacts.json missing or empty — run "
                "cts_probe.sh artifacts first")
    bad = [f for f in files if not f.get("match")]
    if bad:
        names = ", ".join(f.get("logical_path", "?") for f in bad[:5])
        return f"pinned inputs missing/mismatched per artifacts.json: {names}"
    missing = [
        str(spec["host_path"]) for spec in input_specs()
        if not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


def not_ran_record(reason: str) -> dict:
    return {
        "ran": False,
        "reason": reason,
        "argv": None,
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "build": {"status": "unknown", "exit_code": None,
                  "log_path": None},
        "logs": {"stdout": None, "stderr": None},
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


def cmd_probe() -> int:
    PROBE_DIR.mkdir(parents=True, exist_ok=True)
    # A failed run must not leave stale outputs for compare/census.
    OURS_DEF.unlink(missing_ok=True)
    OURS_REPORT.unlink(missing_ok=True)

    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    build_log = PROBE_DIR / "cargo-build.log"

    def build_block(status: str) -> dict:
        return {
            "status": status,
            "exit_code": build_exit,
            "log_path": (rel_design(build_log)
                         if build_log.is_file() else None),
        }

    if build_exit is None:
        rec = not_ran_record(
            "cargo_build_missing — run cts_probe.sh probe "
            "(it builds target/release/grus-eda first)"
        )
        rec["reason"] = "cargo_build_missing"
        rec["build"] = build_block("missing")
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print("probe: cargo_build_missing")
        return 0
    if build_exit != 0:
        rec = not_ran_record("cargo_build_failed")
        rec["build"] = build_block("failed")
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"probe: cargo_build_failed (exit {build_exit})")
        return 0
    if not GRUS.is_file():
        rec = not_ran_record("binary_missing")
        rec["build"] = build_block("ok")
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"probe: binary_missing ({GRUS})")
        return 0
    reason = inputs_unavailable_reason()
    if reason is not None:
        rec = not_ran_record("inputs_unavailable")
        rec["build"] = build_block("ok")
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"probe: inputs_unavailable ({reason})")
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
        cp = subprocess.run(args, capture_output=True, timeout=PROBE_TIMEOUT_S,
                            env=env)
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
        f"probe: exit={rc} {rec['runtime_ms']}ms "
        f"completed={rec['completed']} out_def={rec['out_def']['present']}"
    )
    return 0


# ---------------------------------------------------------------------------
# reference-leg parsing — sky130 generate_cts_ref.sh step-B arithmetic
# ported with degrade-not-fail semantics (comparison.md).
# ---------------------------------------------------------------------------

RE_CTS_0050 = re.compile(r"CTS-0050\] Root buffer is (\S+)\.")
RE_CLOCK_BIND = re.compile(r'Net "\S+" found for clock "(\S+)"')
RE_BUF_LIST = re.compile(r"^-buf_list:\s+(.+?)\s*$", re.M)
RE_WIRE_UNIT = re.compile(r"^-wire_unit:\s+(\d+)\s*$", re.M)
RE_CTS_TIME = re.compile(r"^CTS-TIME (\S+?)_ms (\d+)\s*$", re.M)
RE_CTS_BEFORE = re.compile(r"^CTS-BEFORE (\S+)\s*$", re.M)
RE_SCALAR_SET = re.compile(r"set (\S+) (.+)")
RE_TREE_DEPTH = re.compile(r"CTS-0102\]\s+Path depth (\d+) - (\d+)")
RE_AVG_SINK_WL = re.compile(r"CTS-0101\]\s+Average sink wire length ([\d.]+) um")
RE_DUMMY_TOTAL = re.compile(r"CTS-0207\]\s+Dummy loads inserted (\d+)")

# report_clock_skew tables (one each for -setup/-hold, in call order):
# clock header, worst-pair source/target latencies, and the skew line —
# the sky130 step-B regex, verbatim.
RE_SKEW_TABLE = re.compile(
    r"Clock (\S+)\n\s*([\d.\-]+) source latency (\S+) [v^]\n"
    r"\s*([\d.\-]+) target latency (\S+) [v^]\n\s*[\d.\-]+ CRPR\n"
    r"-+\n\s*([\d.\-]+) (setup|hold) skew"
)

RCTS_LABELS = ("Clock Roots", "Buffers Inserted", "Clock Subnets",
               "Sinks")
RCTS_KEY = {
    "Clock Roots": "clock_roots",
    "Buffers Inserted": "buffers_inserted",
    "Clock Subnets": "clock_subnets",
    "Sinks": "sinks",
}


def file_stamp(path: Path):
    if not path.is_file():
        return None
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def parse_scalars(path: Path) -> dict:
    """`set key value` lines from cts_scalars.tcl — tool-emitted, never
    hand-written. Missing keys stay absent (None downstream)."""
    out = {}
    for line in read_text(path).splitlines():
        m = RE_SCALAR_SET.match(line.strip())
        if m:
            out[m.group(1)] = m.group(2).strip()
    return out


def parse_ref_commands(log_text: str) -> dict:
    """CTS-BEFORE/CTS-TIME marker completion per stage. Markers are
    evidence, not proof — cross-checked against exit_code downstream."""
    befores = set(RE_CTS_BEFORE.findall(log_text))
    # findall yields (stage, ms) pairs — keys carry no "_ms" suffix.
    times = dict(RE_CTS_TIME.findall(log_text))
    commands = {}
    for stage in REF_STAGES:
        commands[stage] = {
            "present": stage in befores,
            "completed": stage in times,
            "elapsed_ms": inum(times.get(stage)),
        }
    return commands


def rcts_count(log_text: str, label: str):
    m = re.search(rf"Total number of {re.escape(label)}: (\d+)\.",
                  log_text)
    return inum(m.group(1)) if m else None


def master_table(log_text: str, header: str):
    m = re.search(rf"{re.escape(header)}\n((?:  \S+: \d+\n)+)", log_text)
    if not m:
        return None
    return {mm.group(1): inum(mm.group(2))
            for mm in re.finditer(r"  (\S+): (\d+)", m.group(1))}


def parse_report_surface(log_text: str) -> dict:
    """The sky130 report-surface scalars, degrade-not-fail: every
    unmatched expectation is a null + a checks record, never an
    abort."""
    surf = {
        "root_buf": None,
        "clock": None,
        "buf_list": None,
        "wire_unit": None,
        "report_cts": {},
        "cells_used": None,
        "dummys_used": None,
        "skew_tables": {},
        "tree_depth": None,
        "avg_sink_wirelength_um": None,
        "dummy_loads_inserted": None,
    }
    checks = {}
    m = RE_CTS_0050.search(log_text)
    surf["root_buf"] = m.group(1) if m else None
    checks["root_buf_line"] = surf["root_buf"] is not None
    m = RE_CLOCK_BIND.search(log_text)
    surf["clock"] = m.group(1) if m else None
    checks["clock_binding"] = surf["clock"] is not None
    m = RE_BUF_LIST.search(log_text)
    surf["buf_list"] = m.group(1).split() if m else None
    checks["buf_list_line"] = surf["buf_list"] is not None
    m = RE_WIRE_UNIT.search(log_text)
    surf["wire_unit"] = inum(m.group(1)) if m else None
    checks["wire_unit_line"] = surf["wire_unit"] is not None

    for label in RCTS_LABELS:
        surf["report_cts"][RCTS_KEY[label]] = rcts_count(log_text, label)
    checks["report_cts_counts"] = all(
        surf["report_cts"][k] is not None for k in RCTS_KEY.values()
    )

    surf["cells_used"] = master_table(log_text, "Cells used:")
    surf["dummys_used"] = master_table(log_text, "Dummys used:")
    checks["cells_used_table"] = surf["cells_used"] is not None
    checks["dummys_used_table"] = surf["dummys_used"] is not None

    skew = {}
    for clk, src_lat, _sp, tgt_lat, _tp, skew_v, kind in RE_SKEW_TABLE.findall(
        log_text
    ):
        skew[kind] = {
            "clock": clk,
            "skew": fnum(skew_v),
            "source_latency": fnum(src_lat),
            "target_latency": fnum(tgt_lat),
        }
    surf["skew_tables"] = skew
    checks["skew_tables"] = set(skew) == {"setup", "hold"}

    m = RE_TREE_DEPTH.search(log_text)
    surf["tree_depth"] = inum(m.group(2)) if m else None
    checks["tree_depth_line"] = surf["tree_depth"] is not None
    m = RE_AVG_SINK_WL.search(log_text)
    surf["avg_sink_wirelength_um"] = fnum(m.group(1)) if m else None
    checks["avg_sink_wirelength_line"] = (
        surf["avg_sink_wirelength_um"] is not None
    )
    m = RE_DUMMY_TOTAL.search(log_text)
    surf["dummy_loads_inserted"] = inum(m.group(1)) if m else None
    checks["dummy_loads_line"] = surf["dummy_loads_inserted"] is not None
    return {"surface": surf, "checks": checks}


def parse_census_file(path: Path):
    """cts_census.txt `name master outfan` lines -> per-master census
    with fanout min/max/mean, split into tree buffers vs dummy loads
    by the sky130 outfan <= 1 convention."""
    out = {
        "lines": 0,
        "malformed": 0,
        "total": 0,
        "per_master": {},
        "tree": {},
        "dummy": {},
        "parse_status": "missing",
    }
    text = read_text(path)
    if not text:
        return out
    census = []
    for line in text.splitlines():
        parts = line.split()
        if len(parts) != 3:
            if line.strip():
                out["malformed"] += 1
            continue
        try:
            fan = int(parts[2])
        except ValueError:
            out["malformed"] += 1
            continue
        census.append((parts[0], parts[1], fan))
    out["lines"] = len(census) + out["malformed"]
    out["total"] = len(census)
    fans = {}
    for _name, master, fan in census:
        fans.setdefault(master, []).append(fan)
    per_master = {}
    tree, dummy = {}, {}
    for master, fs in sorted(fans.items()):
        per_master[master] = {
            "count": len(fs),
            "fanout_min": min(fs),
            "fanout_max": max(fs),
            "fanout_mean": round(sum(fs) / len(fs), 3),
        }
    # A master can appear in both buckets (a clkbuf used as a dummy
    # load has fanout <= 1 while the same master buffers the tree), so
    # tree/dummy counts are per-instance by the fan <= 1 convention,
    # matching the sky130 step-B census_tree/census_dummy assembly.
    for _name, master, fan in census:
        tgt = dummy if fan <= 1 else tree
        tgt[master] = tgt.get(master, 0) + 1
    out["per_master"] = per_master
    out["tree"] = dict(sorted(tree.items()))
    out["dummy"] = dict(sorted(dummy.items()))
    out["parse_status"] = "ok" if out["malformed"] == 0 else "partial"
    return out


def _def_units_or_none(path) -> int | None:
    """DEF-declared DBU per micron from the written post-CTS DEF, or
    None when unavailable. Degrade-not-fail by design: the um conversion
    is a convenience field over the authoritative DBU scalar, and the
    sky130 /1000 assumption does not hold — gf180 OpenROAD writes
    `UNITS DISTANCE MICRONS 2000` (verified on the routed outputs of the
    drt probe and on this probe's gcd.cts.def)."""
    try:
        text = path.read_text()
    except OSError:
        return None
    m = re.search(r"^UNITS DISTANCE MICRONS (\d+)\s*;", text, re.M)
    return int(m.group(1)) if m else None


def build_reference() -> dict:
    """The reference leg block (reference.md): ran/command/exit/
    runtime/version/outputs/metrics/warning_error_census/
    parse_status."""
    rec = {
        "ran": False,
        "skip_reason": None,
        "tcl_path": rel_design(CTS_TCL) if CTS_TCL.is_file() else None,
        "command": None,
        "exit_code": None,
        "runtime_s": None,
        "log_path": None,
        "log_present": False,
        "openroad_version": None,
        "version_path": None,
        "container_reexec": {"ran": False, "exit": None,
                             "runtime_s": None, "log_path": None},
        "commands": {},
        "metrics": {},
        "checks": {},
        "outputs": {},
        "warning_error_census": None,
        "parse_status": "not_run",
        "ok": False,
    }
    skip = read_text(SKIPPED_TXT).strip()
    if skip:
        rec["skip_reason"] = skip
    cap = cap_exit(REF_DIR, "openroad_cts")
    rec["ran"] = cap["exit_present"]
    rec["command"] = cap["command"]
    rec["exit_code"] = cap["exit_code"]
    rec["runtime_s"] = cap["runtime_s"]
    rec["log_path"] = cap["log_path"]
    rec["log_present"] = bool(cap["log_text"])
    rex = reexec_block(REF_DIR)
    rec["container_reexec"] = {
        "ran": rex.get("ran"),
        "exit": rex.get("exit_code"),
        "runtime_s": rex.get("runtime_s"),
        "log_path": rex.get("log_path"),
    }
    if OPENROAD_VERSION.is_file():
        lines = read_text(OPENROAD_VERSION).splitlines()
        rec["openroad_version"] = (
            lines[0].strip() if lines else None
        )
        rec["version_path"] = rel_design(OPENROAD_VERSION)

    if not cap["exit_present"]:
        rec["parse_status"] = "skipped" if skip else "not_run"
        return rec

    log_text = cap["log_text"]
    rec["commands"] = parse_ref_commands(log_text)

    scalars_raw = parse_scalars(CTS_SCALARS)
    INT_KEYS = {
        "def_components", "def_signal_nets", "sink_pins",
        "clock_net_count", "clock_net_hpwl_dbu",
    }
    FLOAT_KEYS = {"wcs_setup", "wcs_hold", "lat_max", "lat_min"}
    scalars = {}
    for k, v in scalars_raw.items():
        if k in INT_KEYS:
            scalars[k] = inum(v)
        elif k in FLOAT_KEYS:
            scalars[k] = fnum(v)
        else:
            scalars[k] = v
    rec["metrics"]["scalars"] = scalars
    rec["metrics"]["scalars_present"] = sorted(scalars_raw.keys())

    surf = parse_report_surface(log_text)
    rec["metrics"]["report_surface"] = surf["surface"]
    rec["checks"].update(surf["checks"])

    census_agg = parse_census_file(CTS_CENSUS_TXT)
    rec["metrics"]["instance_census"] = census_agg

    # Cross-checks — sky130 step-B expectations demoted to records.
    checks = rec["checks"]
    rep = surf["surface"]["report_cts"]
    cells_used = surf["surface"]["cells_used"] or {}
    dummys_used = surf["surface"]["dummys_used"] or {}
    dummy_sum = sum(dummys_used.values()) if dummys_used else None
    inserted = census_agg["total"] if census_agg["parse_status"] != "missing" else None
    buffers_ins = rep.get("buffers_inserted")
    sinks_rep = rep.get("sinks")
    checks["inserted_eq_buffers_plus_dummys"] = (
        inserted == buffers_ins + dummy_sum
        if (inserted is not None and buffers_ins is not None
            and dummy_sum is not None)
        else None
    )
    checks["census_tree_eq_cells_used"] = (
        census_agg["tree"] == cells_used
        if (census_agg["parse_status"] != "missing" and cells_used)
        else None
    )
    checks["census_dummy_eq_dummys_used"] = (
        census_agg["dummy"] == dummys_used
        if (census_agg["parse_status"] != "missing" and dummys_used is not None)
        else None
    )
    checks["dummy_total_eq_report_dummys"] = (
        surf["surface"]["dummy_loads_inserted"] == dummy_sum
        if (surf["surface"]["dummy_loads_inserted"] is not None
            and dummy_sum is not None)
        else None
    )
    checks["sta_sink_pins_eq_report_sinks"] = (
        scalars.get("sink_pins") == sinks_rep
        if (scalars.get("sink_pins") is not None and sinks_rep is not None)
        else None
    )
    for kind in ("setup", "hold"):
        st = (surf["surface"]["skew_tables"] or {}).get(kind) or {}
        wcs = scalars.get(f"wcs_{kind}")
        rep_skew = st.get("skew")
        checks[f"wcs_{kind}_eq_report_skew"] = (
            abs(wcs - rep_skew) <= 1e-4
            if (wcs is not None and rep_skew is not None)
            else None
        )

    # Golden summary scalars (comparison.md / census.md headline set).
    units_dbu = _def_units_or_none(CTS_DEF)
    rec["metrics"]["golden"] = {
        "inserted_total": inserted,
        "tree_buffers": cells_used or None,
        "dummy_loads": dummys_used if dummys_used is not None else None,
        "buffers_inserted": buffers_ins,
        "clock_roots": rep.get("clock_roots"),
        "clock_subnets": rep.get("clock_subnets"),
        "sinks": sinks_rep,
        "sink_pin_count": scalars.get("sink_pins"),
        "cells_used": cells_used or None,
        "tree_depth": (
            scalars.get("tree_depth")
            if scalars.get("tree_depth") is not None
            else surf["surface"]["tree_depth"]
        ),
        "avg_sink_wirelength_um": surf["surface"]["avg_sink_wirelength_um"],
        "setup_worst_skew": scalars.get("wcs_setup"),
        "hold_worst_skew": scalars.get("wcs_hold"),
        "insertion_latency_max": scalars.get("lat_max"),
        "insertion_latency_min": scalars.get("lat_min"),
        "clock_net_count": scalars.get("clock_net_count"),
        "clock_net_hpwl_dbu": scalars.get("clock_net_hpwl_dbu"),
        "def_units_dbu_per_micron": units_dbu,
        "clock_net_wirelength_um": (
            round(scalars["clock_net_hpwl_dbu"] / units_dbu, 6)
            if (scalars.get("clock_net_hpwl_dbu") is not None
                and units_dbu) else None
        ),
        "def_components": scalars.get("def_components"),
        "def_signal_nets": scalars.get("def_signal_nets"),
        "clock": surf["surface"]["clock"],
        "root_buf": surf["surface"]["root_buf"],
        "buf_list": surf["surface"]["buf_list"],
        "wire_unit": surf["surface"]["wire_unit"],
    }

    for name, path in (
        ("cts_def", CTS_DEF),
        ("cts_census", CTS_CENSUS_TXT),
        ("cts_scalars", CTS_SCALARS),
        ("cts_tcl", CTS_TCL),
    ):
        rec["outputs"][name] = file_stamp(path)

    lines = log_text.splitlines()
    rec["warning_error_census"] = code_census(lines)
    rec["coded_lines"] = sum(1 for ln in lines if LOG_CODES.match(ln))

    # ok: exit 0 is never sufficient — the CTS marker must have
    # completed and the scalar/census evidence must parse (reference.md).
    cts_done = rec["commands"].get("clock_tree_synthesis", {}).get(
        "completed")
    rec["ok"] = bool(
        rec["exit_code"] == 0 and cts_done and inserted is not None
        and scalars.get("def_components") is not None
    )
    degraded = []
    if not cts_done:
        degraded.append("clock_tree_synthesis marker not completed")
    if inserted is None:
        degraded.append("cts_census.txt missing/unparsable")
    if not scalars_raw:
        degraded.append("cts_scalars.tcl missing/unparsable")
    if rec["exit_code"] != 0:
        degraded.append(f"openroad_cts exit={rec['exit_code']}")
    bad_checks = [k for k, v in checks.items() if v is False]
    if bad_checks:
        degraded.append(f"unmatched checks: {','.join(bad_checks[:6])}")
    rec["parse_status"] = (
        "ok" if not degraded
        else "partial" if rec["exit_code"] == 0 else "failed"
    )
    return rec


def build_grus_eda() -> dict:
    """The grus-eda leg record (probe.md / comparison.md): the
    cts.json record — which already carries build/logs/metrics —
    or an explicit not_ran record when the probe phase never
    produced one."""
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    build_log = PROBE_DIR / "cargo-build.log"
    build = {
        "status": ("ok" if build_exit == 0
                   else "failed" if build_exit is not None else "missing"),
        "exit_code": build_exit,
        "log_path": (rel_design(build_log) if build_log.is_file() else None),
    }
    leg = read_json(CTS_JSON)
    if not isinstance(leg, dict):
        leg = not_ran_record(
            "cts.json missing — the probe phase did not run"
        )
    leg["build"] = build
    leg.setdefault("record_path", rel_design(CTS_JSON))
    return leg


# ---------------------------------------------------------------------------
# buffer-family census — stdlib-only parse of the pinned cell LEF and
# tt Liberty (comparison.md).
# ---------------------------------------------------------------------------


def _lef_macro_block(text: str, name: str):
    m = re.search(
        rf"^MACRO\s+{re.escape(name)}\b[^\n]*\n(.*?)^END\s+{re.escape(name)}\b",
        text, re.M | re.S,
    )
    return m.group(1) if m else None


def _lef_clkbuf2(text: str, name: str):
    block = _lef_macro_block(text, name)
    if block is None:
        return {"status": "unparsed:no_macro_block"}
    pins = {}
    for m in re.finditer(
        r"^\s*PIN\s+(\S+)\s*\n\s*DIRECTION\s+(\w+)", block, re.M
    ):
        pins[m.group(1)] = m.group(2).lower()
    if not pins:
        return {"status": "unparsed:no_pin_directions"}
    return {"status": "ok", "pins": pins}


def _lib_cell_body(text: str, name: str):
    m = re.search(rf"cell\s*\(\s*{re.escape(name)}\s*\)\s*\{{", text)
    if not m:
        return None
    depth = 0
    i = m.end() - 1
    start = i
    while i < len(text):
        c = text[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return text[start:i + 1]
        i += 1
    return None


def _lib_pin_bodies(cell_body: str):
    """{pin_name: body} via brace matching inside the cell body."""
    pins = {}
    for m in re.finditer(r"pin\s*\(\s*([^)\s]+)\s*\)\s*\{", cell_body):
        depth = 0
        i = m.end() - 1
        start = i
        while i < len(cell_body):
            c = cell_body[i]
            if c == "{":
                depth += 1
            elif c == "}":
                depth -= 1
                if depth == 0:
                    break
            i += 1
        pins[m.group(1)] = cell_body[start:i + 1]
    return pins


def _lib_clkbuf2(text: str, name: str):
    body = _lib_cell_body(text, name)
    if body is None:
        return {"status": "unparsed:no_cell_body"}
    pins = {}
    functions = {}
    for pname, pbody in _lib_pin_bodies(body).items():
        dm = re.search(r"direction\s*:\s*(\w+)", pbody)
        fm = re.search(r"function\s*:\s*\"([^\"]*)\"", pbody)
        if dm:
            pins[pname] = dm.group(1).lower()
        if fm:
            functions[pname] = fm.group(1)
    if not pins:
        return {"status": "unparsed:no_pin_directions"}
    out_pin = next(
        (p for p, d in pins.items() if d == "output"), None
    )
    inversion = None
    function = None
    if out_pin is not None:
        function = functions.get(out_pin)
        if function is None:
            inversion = "unparsed:no_function"
        elif function.strip() == "I":
            inversion = "non_inverting"
        elif function.strip() == "!I":
            inversion = "inverting"
        else:
            inversion = f"unparsed:{function.strip()[:80]}"
    return {
        "status": "ok",
        "pins": pins,
        "functions": functions,
        "output_pin": out_pin,
        "function": function,
        "inversion": inversion,
    }


def buffer_family_census() -> dict:
    out = {
        "parse_status": "ok",
        "cell_lef": {"present": LEF.is_file(), "path": rel_design(LEF),
                     "sha256": sha256_file(LEF) if LEF.is_file() else None},
        "tt_liberty": {"present": LIB.is_file(),
                       "path": rel_design(LIB),
                       "sha256": sha256_file(LIB) if LIB.is_file() else None},
        "members": {},
        "notes": [],
    }
    lef_text = read_text(LEF) if LEF.is_file() else ""
    lib_text = read_text(LIB) if LIB.is_file() else ""

    lef_status = "ok" if lef_text else "file_missing"
    lib_status = "ok" if lib_text else "file_missing"

    clkbuf2_name = f"{BUF_CELL_PREFIX}2"
    lef2 = _lef_clkbuf2(lef_text, clkbuf2_name) if lef_text else None
    lib2 = _lib_clkbuf2(lib_text, clkbuf2_name) if lib_text else None
    if lef2 is not None and lef2.get("status") != "ok":
        lef_status = "unparsable_structure"
        out["notes"].append(
            f"cell LEF clkbuf_2 detail: {lef2.get('status')}"
        )
    if lib2 is not None and lib2.get("status") != "ok":
        lib_status = "unparsable_structure"
        out["notes"].append(
            f"tt Liberty clkbuf_2 detail: {lib2.get('status')}"
        )

    for n in BUF_FAMILY_NS:
        name = f"{BUF_CELL_PREFIX}{n}"
        member = {}
        member["lef"] = (
            bool(re.search(rf"^MACRO\s+{re.escape(name)}\b", lef_text, re.M))
            if lef_text else None
        )
        member["lib"] = (
            bool(re.search(rf"cell\s*\(\s*{re.escape(name)}\s*\)", lib_text))
            if lib_text else None
        )
        if n == "2":
            if lef2 is not None:
                member["lef_pins"] = lef2.get("pins")
                if lef2.get("status") != "ok":
                    member["lef_detail_status"] = lef2.get("status")
            if lib2 is not None:
                member["pins"] = lib2.get("pins")
                member["lib_pins"] = lib2.get("pins")
                member["lib_functions"] = lib2.get("functions")
                member["output_pin"] = lib2.get("output_pin")
                member["function"] = lib2.get("function")
                member["inversion"] = lib2.get("inversion")
                if lib2.get("status") != "ok":
                    member["lib_detail_status"] = lib2.get("status")
        out["members"][n] = member

    out["cell_lef"]["parse_status"] = lef_status
    out["tt_liberty"]["parse_status"] = lib_status
    statuses = [lef_status, lib_status]
    if all(s == "file_missing" for s in statuses):
        out["parse_status"] = "failed"
    elif any(s != "ok" for s in statuses):
        out["parse_status"] = "partial"
    return out


# ---------------------------------------------------------------------------
# comparison — deliberately asymmetric (comparison.md)
# ---------------------------------------------------------------------------

REF_ONLY_QUANTITIES = [
    "setup_worst_skew", "hold_worst_skew",
    "insertion_latency_max", "insertion_latency_min",
    "sink_pin_count", "clock_net_count", "clock_net_hpwl_dbu",
    "def_components", "def_signal_nets", "clock_subnets",
    "cells_used", "dummy_loads", "buffers_inserted",
    "avg_sink_wirelength_um", "tree_buffers_per_master",
    "output_fanout_stats", "warning_error_census", "report_surface",
    "instance_census", "skew_tables",
]
GRUS_ONLY_QUANTITIES = [
    "first_error", "first_error_source", "load_phases",
    "build_status", "timed_out", "runtime_ms", "argv",
    "lef_skipped_statements", "report_json",
]


def _shared(ref_val, grus_val, units_note=None, extra=None):
    out = {
        "reference": ref_val,
        "grus_eda": grus_val,
        "both_present": ref_val is not None and grus_val is not None,
    }
    if units_note:
        out["units_note"] = units_note
    if extra:
        out.update(extra)
    return out


def build_shared(reference: dict, grus_leg: dict) -> dict:
    ref_gold = (reference.get("metrics") or {}).get("golden") or {}
    ref_surface = (reference.get("metrics") or {}).get(
        "report_surface") or {}
    metrics = grus_leg.get("metrics") or {}
    cts_line = metrics.get("cts_line") or {}
    report = metrics.get("report") or {}
    load_phases = grus_leg.get("load_phases") or {}

    # inputs_loaded — reference: the first CTS marker proves every
    # read_* succeeded; grus: the leg reached cts.tree / printed CTS:,
    # or the error places it at a load stage.
    ref_markers = reference.get("commands") or {}
    ref_loaded = (
        True if (ref_markers.get("clock_tree_synthesis") or {}).get(
            "present")
        else False if reference.get("ran") or reference.get("skip_reason")
        else None
    )
    grus_failed = bool(
        grus_leg.get("timed_out")
        or (grus_leg.get("exit_code") not in (None, 0))
    )
    if grus_leg.get("completed") or cts_line.get("parse_status") == "ok":
        grus_loaded = True
    elif (load_phases.get("phases") or {}).get("cts.tree") is not None:
        grus_loaded = True
    elif grus_failed and grus_leg.get("first_error"):
        fe = grus_leg["first_error"].lower()
        if "cts:" in fe:
            # A cts:-context error can only come from run_cts, which
            # runs after all four input loads — reaching it proves
            # every CLI input opened without a reader error.
            grus_loaded = True
        else:
            load_markers = (
                "failed to open", "failed to parse", "failed to read",
                "lef:", "def:", "liberty", "sdc",
            )
            grus_loaded = (
                False if any(k in fe for k in load_markers) else None
            )
    else:
        grus_loaded = None
    loaded_pair = (ref_loaded, grus_loaded)
    if all(v is True for v in loaded_pair):
        agreement = "both_loaded"
    elif ref_loaded is True and grus_loaded is not True:
        agreement = "reference_only"
    elif grus_loaded is True and ref_loaded is not True:
        agreement = "grus_only"
    elif ref_loaded is False and grus_loaded is False:
        agreement = "neither"
    else:
        agreement = "unknown"

    # clock_identified — reference report_cts clock binding; grus CTS:
    # line / report clock field.
    ref_clock = ref_surface.get("clock") or ref_gold.get("clock")
    grus_clock = (
        cts_line.get("clock") if cts_line.get("parse_status") == "ok"
        else report.get("clock")
    )

    shared = {
        "inputs_loaded": {
            "reference": ref_loaded,
            "grus_eda": grus_loaded,
            "agreement": agreement,
        },
        "clock_identified": _shared(ref_clock, grus_clock),
        "clock_net_hpwl": {
            "reference_dbu": ref_gold.get("clock_net_hpwl_dbu"),
            "grus_um": (
                report.get("clock_net_wirelength_um")
                if report.get("clock_net_wirelength_um") is not None
                else cts_line.get("clock_net_hpwl_um")
            ),
            "basis": "hpwl",
            "both_present": (
                ref_gold.get("clock_net_hpwl_dbu") is not None
                and (
                    report.get("clock_net_wirelength_um") is not None
                    or cts_line.get("clock_net_hpwl_um") is not None
                )
            ),
            "units_note": (
                "reference is DEF-DBU HPWL over clock-tree nets; grus-eda "
                "clock_net_wirelength_um is um over the same net class "
                "(root + clknet_*). Units differ (DBU vs um); recorded "
                "raw, never silently converted."
            ),
        },
        "sinks": _shared(
            ref_gold.get("sinks"),
            report.get("sinks") if report.get("sinks") is not None
            else cts_line.get("sinks"),
        ),
        "tree_depth": _shared(
            ref_gold.get("tree_depth"),
            report.get("tree_depth") if report.get("tree_depth") is not None
            else cts_line.get("depth"),
        ),
        "inserted_instances": _shared(
            ref_gold.get("inserted_total"),
            report.get("inserted_instances"),
        ),
    }
    return shared


def build_single_sided(reference: dict, grus_leg: dict) -> dict:
    ref_gold = (reference.get("metrics") or {}).get("golden") or {}
    metrics = grus_leg.get("metrics") or {}
    report = metrics.get("report") or {}
    ref_only = [
        q for q in REF_ONLY_QUANTITIES
        if ref_gold.get(q) is not None
        or (q == "tree_buffers_per_master"
            and ((reference.get("metrics") or {})
                 .get("instance_census") or {}).get("per_master"))
        or (q == "output_fanout_stats"
            and ((reference.get("metrics") or {})
                 .get("instance_census") or {}).get("per_master"))
        or (q == "warning_error_census"
            and reference.get("warning_error_census"))
        or (q == "report_surface"
            and (reference.get("metrics") or {}).get("report_surface"))
        or (q == "instance_census"
            and ((reference.get("metrics") or {})
                 .get("instance_census") or {}).get("total"))
        or (q == "skew_tables"
            and ((reference.get("metrics") or {})
                 .get("report_surface") or {}).get("skew_tables"))
    ]
    grus_only = []
    if grus_leg.get("first_error"):
        grus_only.append("first_error")
    if grus_leg.get("first_error_source"):
        grus_only.append("first_error_source")
    if (grus_leg.get("load_phases") or {}).get("observed"):
        grus_only.append("load_phases")
    if (grus_leg.get("build") or {}).get("status"):
        grus_only.append("build_status")
    if grus_leg.get("timed_out") is not None:
        grus_only.append("timed_out")
    if grus_leg.get("runtime_ms") is not None:
        grus_only.append("runtime_ms")
    if grus_leg.get("argv"):
        grus_only.append("argv")
    if metrics.get("lef_skipped_statements") is not None:
        grus_only.append("lef_skipped_statements")
    if report:
        grus_only.append("report_json")
    return {"reference_only": ref_only, "grus_only": grus_only}


def comparison_parse_status(reference: dict, grus_leg: dict) -> str:
    ref_ok = bool(reference.get("ran")) and reference.get(
        "parse_status") in ("ok", "partial")
    grus_ok = bool(grus_leg.get("ran"))
    if ref_ok and grus_ok:
        return "ok"
    if ref_ok or grus_ok:
        return "partial"
    return "failed"


COMPARISON_INPUT_KEYS = {
    "tt_liberty": LIB,
    "cell_lef": LEF,
    "tech_lef": TLEF,
    "final_sdc": FINAL_SDC,
    "reference_def": REF_DEF,
}


def comparison_inputs(artifacts: dict) -> dict:
    """comparison.md inputs block: the five pinned inputs under
    their spec names, path + sha256 from the artifacts record
    (live hash as fallback)."""
    by_path = {
        f.get("host_path"): f for f in (artifacts.get("files") or [])
    }
    out = {}
    for key, host in COMPARISON_INPUT_KEYS.items():
        rec = by_path.get(str(host)) or {}
        out[key] = {
            "path": rec.get("host_path") or str(host),
            "sha256": rec.get("sha256")
            or (sha256_file(host) if host.is_file() else None),
        }
    return out


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    reference = build_reference()
    grus_leg = build_grus_eda()

    artifacts = read_json(ARTIFACTS_JSON) or {}
    inputs = comparison_inputs(artifacts)

    shared = build_shared(reference, grus_leg)
    single = build_single_sided(reference, grus_leg)
    buffer_family = buffer_family_census()

    notes = [
        "Deliberately asymmetric comparison: the reference leg produces "
        "golden target numbers; the grus-eda leg produces blocker "
        "evidence. Quantities only one leg produced are single-sided; "
        "no numeric agreement is fabricated across a failed leg.",
        "clock_net_hpwl units differ across legs (reference DEF DBU vs "
        "grus-eda um) — recorded raw with basis, never converted.",
        "grus load_phases print only on the success path "
        "(timing::print_report runs after cts.write.def); absence on a "
        "failed run is expected.",
    ]
    payload = {
        "parse_status": comparison_parse_status(reference, grus_leg),
        "generated_at": iso_now(),
        "inputs": inputs,
        "reference": reference,
        "grus_eda": grus_leg,
        "shared": shared,
        "single_sided": single,
        "buffer_family": buffer_family,
        "notes": notes,
    }
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    return 0


# ---------------------------------------------------------------------------
# first blocking class — the 12 pre-registered categories in evaluation
# order (census.md); classification keys on captured evidence only.
# ---------------------------------------------------------------------------

# grus-eda reader/load-stage error evidence (input reading happens
# before run_cts; a reader error means the leg never reached cts:).
LOAD_ERROR_RES = [
    re.compile(r"Failed to open (LEF|DEF|Liberty) file", re.I),
    re.compile(r"Failed to parse (LEF|DEF|Liberty) file", re.I),
    re.compile(r"Failed to read SDC", re.I),
    re.compile(r"DEF is not valid UTF-8|LEF is not valid UTF-8", re.I),
    re.compile(r"LEF: routing layer .* has no (PITCH|WIDTH)", re.I),
    re.compile(r"SDC line \d+", re.I),
]
BUFFER_ERROR_RES = [
    re.compile(r"cts: buffer macro"),
    re.compile(r"cts: buffer list is empty"),
    re.compile(r"cts: max_loads"),
    re.compile(r"buffer macro `[^`]+` not in the tech DB"),
]
WIRE_ERROR_RES = [
    re.compile(r"cts: sizing wire layer"),
    re.compile(r"WireRc::from_layer"),
    re.compile(r"wire layer `[^`]+`", re.I),
]
CLOCK_ERROR_RES = [
    re.compile(r"cts: clock"),
    re.compile(r"cts: no design clock"),
    re.compile(r"clock_roots"),
    re.compile(r"not an io port"),
    re.compile(r"not connected to a net"),
    re.compile(r"has no driver"),
    re.compile(r"multiple drivers"),
]
TREE_ERROR_RES = [
    re.compile(r"cts: insert"),
    re.compile(r"cts: create"),
    re.compile(r"cts balance:"),
    re.compile(r"cts repair:"),
    re.compile(r"cts: post-build clock balancing"),
    re.compile(r"cts: post-build clock level repair"),
]
LEGAL_ERROR_RES = [
    re.compile(r"cts: legalization of inserted"),
    re.compile(r"cts: post-restore legality"),
]
WRITE_ERROR_RES = [
    re.compile(r"Failed to create (output )?DEF", re.I),
    re.compile(r"write_def"),
    re.compile(r"Wrote CTS report JSON"),  # printed only on success path
]
CTS_ANY_RE = re.compile(r"cts:")


def _first_match(text: str, res_list):
    for rx in res_list:
        m = rx.search(text)
        if m:
            return m
    return None


def _excerpt(text: str, m) -> str:
    """The full line containing match m — the verbatim evidence
    excerpt census.md asks for, not just the regex hit."""
    start = text.rfind("\n", 0, m.start()) + 1
    end = text.find("\n", m.end())
    if end == -1:
        end = len(text)
    return text[start:end].strip()[:300]


def _grus_error_text(grus_leg: dict) -> str:
    parts = []
    if grus_leg.get("first_error"):
        parts.append(grus_leg["first_error"])
    for rel in ((grus_leg.get("logs") or {}).values()):
        if rel:
            parts.append(read_text(HERE / rel))
    return "\n".join(parts)


def _classify_grus_failure(grus_leg: dict):
    """Map a failed grus leg to its stage class from captured evidence.
    Returns (class, evidence) or (None, None) when no stage evidence
    exists (e.g. timed out mid-tree with no error text)."""
    timed_out = bool(grus_leg.get("timed_out"))
    rc = grus_leg.get("exit_code")
    err = _grus_error_text(grus_leg)
    metrics = grus_leg.get("metrics") or {}
    cts_line = (metrics.get("cts_line") or {}).get("parse_status") == "ok"

    # write_def / report stage: CTS summary printed but exit nonzero,
    # or a DEF-write error, or the cts.write.def phase observed with
    # a nonzero exit.
    if cts_line and rc not in (None, 0):
        return ("grus_def_write",
                f"CTS: summary printed but exit_code={rc}")
    phases = (grus_leg.get("load_phases") or {}).get("phases") or {}
    if phases.get("cts.write.def") is not None and rc not in (None, 0):
        return ("grus_def_write",
                "phase cts.write.def observed with nonzero exit")
    # Pattern matching follows the documented pipeline order
    # (census.md): input load, then buffer resolution, wire layer,
    # clock identification, tree construction, legalization, def write.
    # anyhow chains print the outer (later-stage) context first, so the
    # earliest-stage pattern must win the scan, not the first textual
    # hit. The structural write-stage checks above are not part of this
    # ordering: they are positive evidence that earlier stages completed.
    m = _first_match(err, LOAD_ERROR_RES)
    if m:
        return ("grus_input_load", _excerpt(err, m))
    m = _first_match(err, BUFFER_ERROR_RES)
    if m:
        return ("grus_buffer_resolution", _excerpt(err, m))
    m = _first_match(err, WIRE_ERROR_RES)
    if m:
        return ("grus_wire_layer", _excerpt(err, m))
    m = _first_match(err, CLOCK_ERROR_RES)
    if m:
        return ("grus_clock_identification", _excerpt(err, m))
    m = _first_match(err, TREE_ERROR_RES)
    if m:
        return ("grus_tree_construction", _excerpt(err, m))
    m = _first_match(err, LEGAL_ERROR_RES)
    if m:
        return ("grus_legalization", _excerpt(err, m))
    m = _first_match(err, WRITE_ERROR_RES)
    if m:
        # A write-stage error only counts when no earlier cts: context
        # precedes it in the captured text.
        idx = err.find(m.group(0))
        if "cts:" not in err[max(0, idx - 400):idx]:
            return ("grus_def_write", _excerpt(err, m))
    # Residual cts:-prefixed anyhow error — the in-run_cts bucket.
    m = CTS_ANY_RE.search(err)
    if m:
        line = next(
            (ln.strip() for ln in err.splitlines()
             if "cts:" in ln), "cts:"
        )
        return ("grus_tree_construction", line[:300])
    if timed_out:
        return ("grus_tree_construction",
                f"probe timed out after {PROBE_TIMEOUT_S}s with no "
                "CTS: summary and no error text")
    return (None, None)


def first_blocking_class(artifacts: dict, reference: dict,
                         grus_leg: dict, comparison: dict) -> dict:
    """Ordered classifier (census.md). Returns {"class","evidence"} —
    the first category whose captured evidence is present wins."""
    grus_leg = grus_leg or {}

    def res(cls, evidence):
        assert cls in BLOCKING_CLASSES, cls
        return {"class": cls,
                "evidence": (evidence or "")[:400]}

    files = (artifacts or {}).get("files") or []
    decision = (artifacts or {}).get("decision")

    # 1. artifact_acquisition — pinned inputs still missing/mismatched
    # after the one permitted regen pass, regen subprocesses failed
    # with inputs still bad, the decision recorded mismatch, or the
    # container reported missing inputs.
    if not files or decision is None:
        return res("artifact_acquisition",
                   "artifacts.json missing or empty — the artifacts "
                   "phase did not run")
    bad = [f for f in files if not f.get("match")]
    rerun = (artifacts or {}).get("placement_rerun") or {}
    rerun_exits = (rerun.get("exits") or {}) if isinstance(rerun, dict) else {}
    regen_failed = any(
        v not in (None, 0) for v in rerun_exits.values()
    )
    if bad or decision == "mismatch" or regen_failed:
        names = ", ".join(
            f.get("logical_path", "?") for f in bad[:6]
        ) or decision or "placement rerun exits nonzero"
        extra = ""
        if regen_failed:
            extra = (f"; placement rerun exits "
                     f"{json.dumps(rerun_exits)}")
        return res("artifact_acquisition",
                   f"pinned inputs missing/mismatched after the regen "
                   f"cascade: {names}{extra}")
    skip = reference.get("skip_reason")
    if skip:
        return res("artifact_acquisition",
                   f"reference container skipped — missing inputs: "
                   f"{skip[:200]}")

    # 2. container_handoff — the docker/colima re-exec itself failed,
    # or produced no openroad capture at all.
    rex = reference.get("container_reexec") or {}
    if rex.get("ran") and rex.get("exit") not in (None, 0):
        return res("container_handoff",
                   f"container re-exec for ref failed "
                   f"(exit {rex.get('exit')}); see "
                   f"{rex.get('log_path')}")
    if (rex.get("ran") and rex.get("exit") == 0
            and not reference.get("ran") and not skip):
        return res("container_handoff",
                   "container re-exec exited 0 but produced no "
                   "openroad_cts capture and no skipped.txt")

    # 3. reference_cts — the container ran but a required command
    # failed (nonzero openroad exit; the failing stage is identified
    # by the last completed CTS-TIME marker).
    if reference.get("ran") and reference.get("exit_code") not in (None, 0):
        commands = reference.get("commands") or {}
        done = [s for s in REF_STAGES
                if (commands.get(s) or {}).get("completed")]
        last = done[-1] if done else "none"
        nxt = (REF_STAGES[REF_STAGES.index(last) + 1]
               if last in REF_STAGES
               and REF_STAGES.index(last) + 1 < len(REF_STAGES)
               else "epilogue")
        tail = log_tail(REF_DIR / "openroad_cts.log") or ""
        return res("reference_cts",
                   f"openroad_cts exit={reference.get('exit_code')}; "
                   f"last completed stage={last}, failing stage~{nxt}; "
                   f"log tail: {tail[:200]}")

    # 4-11. grus-eda leg, pipeline order.
    build = grus_leg.get("build") or {}
    reason = grus_leg.get("reason")

    if not grus_leg.get("ran"):
        if reason == "inputs_unavailable" or "inputs_unavailable" in str(
            reason
        ):
            return res("artifact_acquisition",
                       f"grus leg not run: {reason}")
        if reason in ("cargo_build_missing", "cargo_build_failed",
                      "binary_missing") or (
            reason and str(reason).startswith("cargo_build")
        ):
            return res("grus_input_load",
                       f"grus leg not run: {reason}; build "
                       f"status={build.get('status')}")
        if reason:
            return res("grus_input_load",
                       f"grus leg not run: {reason}")
        return res("grus_input_load",
                   "grus leg produced no cts.json record")

    if build.get("status") in ("missing", "failed") and not grus_leg.get(
        "ran"
    ):
        return res("grus_input_load",
                   f"cargo build status={build.get('status')}")

    failed = bool(grus_leg.get("timed_out")) or (
        grus_leg.get("exit_code") not in (None, 0)
    )
    if failed:
        cls, evidence = _classify_grus_failure(grus_leg)
        if cls is not None:
            return res(cls, evidence)
        # Nonzero exit with no stage evidence — deepest captured text.
        fe = grus_leg.get("first_error") or ""
        return res("grus_input_load",
                   f"grus-eda cts exit={grus_leg.get('exit_code')} with "
                   f"no stage-class evidence; first_error: {fe[:200]}")

    # Leg exited 0 — output-stage evidence checks (rule 11).
    outputs_bad = []
    if not grus_leg.get("completed"):
        outputs_bad.append("completed=false")
    if not (grus_leg.get("out_def") or {}).get("present"):
        outputs_bad.append("out_def absent")
    rep = ((grus_leg.get("metrics") or {}).get("report_parse_status"))
    if rep not in ("ok",):
        outputs_bad.append(f"report_parse_status={rep}")
    cts_ok = ((grus_leg.get("metrics") or {}).get("cts_line") or {}).get(
        "parse_status") == "ok"
    if not cts_ok:
        outputs_bad.append("CTS: summary line unparsable")
    comp = comparison or {}
    if comp.get("parse_status") in (None, "missing"):
        outputs_bad.append("comparison.json missing/unparsable")
    ref_bad = []
    if reference.get("parse_status") not in ("ok", "partial"):
        ref_bad.append(
            f"reference parse_status={reference.get('parse_status')}")
    elif reference.get("ok") is not True:
        ref_bad.append(
            f"reference leg hollow: ok={reference.get('ok')} with "
            f"parse_status={reference.get('parse_status')}")
    if outputs_bad or ref_bad:
        evid = "; ".join((outputs_bad + ref_bad)[:5])
        return res("output_parse", evid)

    # 12. none — both legs produced usable evidence.
    if reference.get("ok") and grus_leg.get("completed"):
        return res("none",
                   "reference ok and grus-eda cts completed as-is; "
                   "unexpected success recorded, not suppressed")
    # One leg clean, the other legitimately absent/skipped — still no
    # blocking class evidence; record honestly.
    return res("none",
               "no blocking-class evidence; reference.ok="
               f"{reference.get('ok')} grus.completed="
               f"{grus_leg.get('completed')}")


# ---------------------------------------------------------------------------
# warnings — up to 20 [LEVEL CODE-] excerpts, reference first (census.md)
# ---------------------------------------------------------------------------


def build_warnings(reference: dict, grus_leg: dict) -> list:
    warns = []
    seen = set()

    def add(text):
        text = str(text).strip()
        if not text:
            return
        key = text[:200]
        if key in seen or len(warns) >= 20:
            return
        seen.add(key)
        warns.append(text[:200])

    log_text = read_text(REF_DIR / "openroad_cts.log")
    for ln in log_text.splitlines():
        m = LOG_CODES.match(ln)
        if m and m.group(1) in ("WARNING", "ERROR"):
            add(f"[{m.group(1)} {m.group(2)}] {ln.strip()[len(m.group(0)):].strip()[:160]}")
    # Grus stderr WARNING/ERROR-class lines (no [LEVEL CODE] grammar).
    err_text = ""
    for rel in ((grus_leg.get("logs") or {}).values()):
        if rel:
            err_text += read_text(HERE / rel) + "\n"
    for ln in err_text.splitlines():
        if re.search(r"(?i)(warning|error|panicked)", ln):
            lvl = ("ERROR" if re.search(r"(?i)(error|panic)", ln)
                   else "WARNING")
            add(f"[{lvl} STDERR] {ln.strip()[:170]}")
    return warns[:20]


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------


def input_file_records(artifacts: dict) -> list:
    decisions = {
        d.get("logical_path"): d.get("decision")
        for d in (artifacts.get("direct_inputs") or [])
    }
    return [
        {
            "group": f.get("group"),
            "logical_path": f.get("logical_path"),
            "host_path": f.get("host_path"),
            "container_path": f.get("container_path"),
            "present": f.get("present"),
            "bytes": f.get("bytes"),
            "sha256": f.get("sha256"),
            "expected_sha256": f.get("expected_sha256"),
            "expected_bytes": f.get("expected_bytes"),
            "match": f.get("match"),
            "decision": decisions.get(f.get("logical_path")),
        }
        for f in (artifacts.get("files") or [])
    ]


def build_environment(reference: dict) -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    docker = tool_version(["docker", "--version"]) if shutil.which("docker") else None
    colima = tool_version(["colima", "version"]) if shutil.which("colima") else None
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    return {
        "python": platform.python_version(),
        "platform": host,
        "container_image": IMAGE,
        "openroad_version": reference.get("openroad_version"),
        "pdk_root": str(PDK_HOST_ROOT),
        "pdk_variant": VARIANT,
        "scl": SCL,
        "docker": docker,
        "colima": colima,
        "grus_eda": {
            "build_exit": inum(be_s) if be_s else None,
            "binary": "target/release/grus-eda",
        },
    }


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    reference = build_reference()
    grus_leg = build_grus_eda()

    comp_json = read_json(COMPARISON_JSON)
    if isinstance(comp_json, dict):
        comparison = {
            "path": rel_design(COMPARISON_JSON),
            "parse_status": comp_json.get("parse_status", "ok"),
            "shared": comp_json.get("shared"),
            "single_sided": comp_json.get("single_sided"),
        }
        buffer_family = comp_json.get("buffer_family")
    else:
        comparison = {
            "path": rel_design(COMPARISON_JSON),
            "parse_status": "missing",
            "shared": None,
            "single_sided": None,
        }
        buffer_family = None
    if not isinstance(buffer_family, dict):
        buffer_family = buffer_family_census()

    fbc = first_blocking_class(artifacts, reference, grus_leg, comp_json)

    not_run = list(NOT_RUN)
    if not reference.get("ran"):
        not_run.append("reference_cts_openroad")
    if not grus_leg.get("ran"):
        not_run.append("grus_eda_cts")
    if not isinstance(comp_json, dict):
        not_run.append("comparison")

    census = {
        "task": "pdk-gf180-cts-probe",
        "generated_at": iso_now(),
        "environment": build_environment(reference),
        "inputs": {
            "artifacts_decision": artifacts.get("decision"),
            "first_pass_all_match": artifacts.get("first_pass_all_match"),
            "direct_inputs": artifacts.get("direct_inputs") or [],
            "placement_rerun": artifacts.get("placement_rerun"),
            "files": input_file_records(artifacts),
        },
        "reference": reference,
        "grus_eda": grus_leg,
        "buffer_family": buffer_family,
        "comparison": comparison,
        "first_blocking_class": fbc["class"],
        "blocking_evidence": fbc["evidence"],
        "warnings": build_warnings(reference, grus_leg),
        "not_run": not_run,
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
        )
    if cmd == "probe":
        return cmd_probe()
    if cmd == "compare":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
