#!/usr/bin/env python3
"""End-to-end flow-composition probe for grus-eda on the gf180mcuD gcd
design.

Measurement only: runs the maximal grus-eda chain — `place` on the
canonical floorplan DEF -> `cts` with the committed gf180 flag surface
on *that* output -> `route --guide-out` global-route guides -> OpenROAD
`read_guides` + `detailed_route` — against a pure-OpenROAD reference
chain (committed TritonCTS post-CTS DEF -> `global_route` ->
`detailed_route`), then scores both routed DEFs on one identical
analysis-only Tcl pair (two clean openroad processes per leg —
placement-estimate parasitics surface + check_placement, then OpenRCX
routed-parasitics surface + census; a single process segfaults inside
OpenSTA — see flow_integration_probe.sh write_analysis_tcls). Every
prior probe fed its stage a
reference-tool input; this probe measures composition. No production
Rust changes; no tuning; whatever breaks is recorded, not fixed.

Stdlib only. Helpers are reused by import from the committed
emit_reader_probe.py, emit_placement_probe.py, emit_cts_probe.py,
emit_cts_quality_probe.py, emit_drt_probe.py, and
emit_congestion_probe.py (all main()-guarded, import side-effect
free). This module never modifies them or any committed census; it
reads placement_probe_census.json / cts_probe_census.json /
cts_quality_probe_census.json / congestion_probe_census.json /
census.json as hash and value oracles and invokes the committed
upstream probe phases only through flow_integration_probe.sh.

Usage:
    emit_flow_integration_probe.py artifacts [--post-regen]
        [--placement-artifacts-exit N] [--placement-ref-exit N]
        [--cts-ref-exit N]
    emit_flow_integration_probe.py chain
    emit_flow_integration_probe.py compare
    emit_flow_integration_probe.py census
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

import emit_congestion_probe as congestion
import emit_cts_probe as cts
import emit_cts_quality_probe as quality
import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
DP = RUNS / "flow-integration-probe"
ART_DIR = DP / "artifacts"
CHAIN_DIR = DP / "chain-ours"
PLACE_DIR = CHAIN_DIR / "place"
CTS_DIR = CHAIN_DIR / "cts"
ROUTE_DIR = CHAIN_DIR / "route"
RO_DIR = DP / "route-ours"
CR_DIR = DP / "chain-ref"
AN_DIR = DP / "analyze"
AN_OURS_DIR = AN_DIR / "ours"
AN_REF_DIR = AN_DIR / "ref"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = DP / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "flow_integration_probe_census.json"
SCOPING_CENSUS = HERE / "census.json"
PLACEMENT_CENSUS = HERE / "placement_probe_census.json"
CTS_PROBE_CENSUS = HERE / "cts_probe_census.json"
QUALITY_CENSUS = HERE / "cts_quality_probe_census.json"
CONGESTION_CENSUS = HERE / "congestion_probe_census.json"

IMAGE = placement.IMAGE
PIN = placement.PIN
VARIANT = placement.VARIANT
SCL = placement.SCL
PDK_HOST_ROOT = placement.PDK_HOST_ROOT
VARIANT_DIR = placement.VARIANT_DIR

LIB = placement.LIB
LEF = placement.LEF
TLEF = placement.TLEF
RCX_RULES = (
    VARIANT_DIR / "libs.tech" / "openlane"
    / "rules.openrcx.gf180mcuD.nom"
)

FINAL_SDC = RUNS / "probe" / "final" / "sdc" / "gcd.sdc"
SDC_LOGICAL = "runs/probe/final/sdc/gcd.sdc"
CANON_DEF = RUNS / "placement-probe" / "canonical" / "gcd.floorplan.def"
CANON_DEF_LOGICAL = "runs/placement-probe/canonical/gcd.floorplan.def"
REF_DEF = RUNS / "placement-probe" / "ref" / "gcd.ref.def"
REF_DEF_LOGICAL = "runs/placement-probe/ref/gcd.ref.def"
CTS_REF_DEF = RUNS / "cts-probe" / "ref" / "gcd.cts.def"
CTS_REF_DEF_LOGICAL = "runs/cts-probe/ref/gcd.cts.def"

PLACE_DEF = PLACE_DIR / "gcd.place.def"
PLACE_JSON = PLACE_DIR / "place.json"
PLACE_STDOUT = PLACE_DIR / "place.stdout.log"
PLACE_STDERR = PLACE_DIR / "place.stderr.log"
CTS_DEF_OUT = CTS_DIR / "gcd.cts.def"
CTS_REPORT = CTS_DIR / "cts.report.json"
CTS_JSON = CTS_DIR / "cts.json"
CTS_STDOUT = CTS_DIR / "cts.stdout.log"
CTS_STDERR = CTS_DIR / "cts.stderr.log"
GUIDE_OUT = ROUTE_DIR / "gcd.ours.guide"
ROUTE_JSON = ROUTE_DIR / "route.json"
ROUTE_STDOUT = ROUTE_DIR / "route.stdout.log"
ROUTE_STDERR = ROUTE_DIR / "route.stderr.log"

RO_ROUTED_DEF = RO_DIR / "gcd.drt.ours.def"
CR_ROUTED_DEF = CR_DIR / "gcd.drt.ref.def"
CR_GUIDE = CR_DIR / "gcd.chain-ref.guide"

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
reexec_block = placement.reexec_block
log_tail = placement.log_tail
container_path = placement.container_path
probe_warnings = placement.probe_warnings
first_error_with_stream = placement.first_error_with_stream
parse_check_placement = placement.parse_check_placement
parse_place_metrics = placement.parse_place_metrics
parse_cts_stdout = cts.parse_cts_stdout
parse_load_phases = cts.parse_load_phases
parse_report_json = cts.parse_report_json
cts_first_error = cts.cts_first_error
parse_scalars = cts.parse_scalars
parse_census_file = cts.parse_census_file
RE_SKEW_TABLE = cts.RE_SKEW_TABLE
parse_congestion_stdout = congestion.parse_congestion_stdout
probe_completed = congestion.probe_completed
parse_guide_file = congestion.parse_guide_file
compare_guides = congestion.compare_guides
code_census = drt.code_census
bucket_excerpts = drt.bucket_excerpts
LOG_CODES = drt.LOG_CODES
file_stamp = drt.file_stamp
nonblank_lines = drt.nonblank_lines
def_metrics = drt.def_metrics
resolve_vias = drt.resolve_vias
via_names_meaning = drt.via_names_meaning
signal_nets_in_def = drt.signal_nets_in_def
DefParseError = drt.DefParseError

NOT_RUN = [
    "production_rust_or_cargo_changes",
    "algorithm_or_parameter_tuning",
    "existing_probe_harness_or_census_modification",
    "reference_placement_or_cts_remeasurement",
    "native_grus_eda_detailed_routing",
    "hold_time_repair",
    "timing_driven_anything",
    "multi_corner",
    "picorv32_or_larger_designs",
    "multi_pdk_or_other_variants",
    "opensta",
    "pdk_data_or_large_artifacts_committed",
    "committed_routed_or_post_cts_defs",
    "spef_commits",
    "input_mutation",
    "extra_cli_flags_beyond_spec_surface",
    "other_probes_census_phases",
]

# Marker-bracketed stages in the analyze Tcl, in order (analysis.md).
ANALYZE_STAGES = [
    "read_inputs",
    "parasitics_placement",
    "metrics_placement",
    "check_placement",
    "parasitics_routed",
    "metrics_routed",
    "instance_census",
]
RE_ANALYZE_BEFORE = quality.RE_ANALYZE_BEFORE
RE_ANALYZE_TIME = quality.RE_ANALYZE_TIME

BLOCKING_CLASSES = {
    "none",
    "artifact_acquisition",
    "container_handoff",
    "place",
    "cts",
    "guide",
    "drt_input",
    "drt_run",
    "analysis",
    "output_parse",
}

CHAIN_STAGE_KEYS = ("place", "cts", "guide")


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    """The seven pinned inputs: 3 PDK files, the scoping flow's final
    SDC, the canonical unplaced DEF (consumed by chain-ours place), the
    reference placed DEF (provenance only — never consumed), and the
    committed TritonCTS post-CTS DEF (consumed by chain-ref)."""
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
            "key": "gcd.floorplan.def",
            "logical_path": CANON_DEF_LOGICAL,
            "host_path": CANON_DEF,
            "container_path": container_path(CANON_DEF),
        }
    )
    specs.append(
        {
            "group": "provenance_input",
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


def _placement_census():
    return read_json(PLACEMENT_CENSUS) or {}


def _cts_census():
    return read_json(CTS_PROBE_CENSUS) or {}


def expected_for(spec: dict):
    """Expected {bytes, sha256} from the committed oracle censuses —
    never recomputed. Returns {} when no oracle value exists."""
    group = spec["group"]
    logical = spec["logical_path"]
    if group == "direct_input":
        canon = (_placement_census().get("canonicalization") or {})
        return {
            "bytes": canon.get("output_bytes"),
            "sha256": canon.get("output_sha256"),
        }
    if group == "provenance_input":
        ref = (_placement_census().get("reference") or {})
        return {
            "bytes": ref.get("def_bytes"),
            "sha256": ref.get("def_sha256"),
        }
    if group == "reference_def":
        out = (
            ((_cts_census().get("reference") or {}).get("outputs") or {})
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
            "runs/flow-integration-probe/artifacts/placement_artifacts.log",
            "runs/flow-integration-probe/artifacts/placement_ref.log",
            "runs/flow-integration-probe/artifacts/cts_ref.log",
        ],
    }


# Groups whose files the artifacts cascade can (re)generate. The
# provenance_input (reference placed DEF) is pinned but regenerated by
# the same placement ref phase; the per-input decision records cover
# every run-produced file.
DIRECT_GROUPS = ("direct_input", "provenance_input", "reference_def")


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
    direct_recs = [r for r in records if r["group"] in DIRECT_GROUPS]
    prior = read_json(ARTIFACTS_JSON) or {}
    prior_direct = {
        d.get("logical_path"): d for d in (prior.get("direct_inputs") or [])
    }

    # A bare re-check after a cascade must not erase the provenance of
    # how the pinned inputs were obtained: when every input still
    # matches and the prior record is a successful regen, carry
    # decision / first_pass / regen / per-input first_pass_match
    # forward unchanged. Without this a stray `artifacts` invocation
    # rewrites the record as reused/regen=[] and the census loses the
    # fact that the committed upstream cascade actually ran.
    preserve = (
        not post_regen
        and all_match
        and prior.get("decision") == "regenerated"
        and bool(prior.get("regen"))
    )

    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        regen = _regen_record(
            placement_artifacts_exit, placement_ref_exit, cts_ref_exit
        )
        regen["post_regen_all_match"] = all_match
    elif preserve:
        decision = prior.get("decision") or "regenerated"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        regen = prior.get("regen")
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        # regen stays [] until the post-regen call records the one-shot
        # upstream cascade this probe is permitted to run.
        regen = []

    provenance_mode = post_regen or preserve
    direct_inputs = []
    for rec in direct_recs:
        prior_d = prior_direct.get(rec["logical_path"]) or {}
        payload = {
            "logical_path": rec["logical_path"],
            "group": rec["group"],
            "decision": _direct_decision(rec, prior_d, provenance_mode),
            "bytes": rec["bytes"],
            "sha256": rec["sha256"],
            "expected_sha256": rec["expected_sha256"],
            "expected_bytes": rec["expected_bytes"],
            "match": rec["match"],
            "first_pass_match": (
                rec["match"] if not provenance_mode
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
# chain-ours — three sequential grus-eda invocations, each its own capture
# ---------------------------------------------------------------------------


def _input_stamp(role: str, path: Path):
    """{role, path, bytes, sha256} hashed at invocation time — the
    composition evidence link between stages."""
    st = {
        "role": role,
        "path": logical_path(path),
        "bytes": None,
        "sha256": None,
        "present": path.is_file(),
    }
    if path.is_file():
        st["bytes"] = path.stat().st_size
        st["sha256"] = sha256_file(path)
    return st


def _output_stamp(path: Path):
    if not path.is_file():
        return {"present": False, "path": rel_design(path),
                "bytes": None, "sha256": None}
    return {
        "present": True,
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def _build_block(build_exit, build_log: Path) -> dict:
    if build_exit is None:
        status = "missing"
    elif build_exit == 0:
        status = "ok"
    else:
        status = "failed"
    return {
        "status": status,
        "exit_code": build_exit,
        "log_path": (rel_design(build_log) if build_log.is_file() else None),
        "binary": "target/release/grus-eda",
    }


def _chain_build() -> tuple:
    be_s = read_text(CHAIN_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    return build_exit, _build_block(build_exit, CHAIN_DIR / "cargo-build.log")


def chain_inputs_reason() -> str | None:
    """Guard for the host chain: every pinned input the grus-eda stages
    consume must be present and match its committed oracle per
    artifacts.json (and still exist on disk)."""
    artifacts = read_json(ARTIFACTS_JSON)
    files = (artifacts or {}).get("files") or []
    if not files:
        return ("artifacts.json missing or empty — run "
                "flow_integration_probe.sh artifacts first")
    consumed = [
        f for f in files
        if f.get("group") in ("pdk", "artifact", "direct_input")
    ]
    bad = [f for f in consumed if not f.get("match")]
    if bad:
        names = ", ".join(f.get("logical_path", "?") for f in bad[:5])
        return f"pinned inputs missing/mismatched per artifacts.json: {names}"
    missing = [
        str(spec["host_path"]) for spec in input_specs()
        if spec["group"] in ("pdk", "artifact", "direct_input")
        and not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


def _not_ran_stage(stage: str, reason: str, build: dict) -> dict:
    rec = {
        "stage": stage,
        "ran": False,
        "reason": reason,
        "argv": None,
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "inputs": [],
        "outputs": {},
        "metrics": {},
        "warnings": [],
        "first_error": None,
        "first_error_source": None,
        "record_path": None,
        "completed": False,
        "build": build,
        "logs": {"stdout": None, "stderr": None},
    }
    if stage == "cts":
        rec["load_phases"] = {
            "observed": False, "phases": {},
            "expected": cts.CTS_PHASES, "missing": cts.CTS_PHASES,
        }
        rec["out_def"] = {"present": False, "path": None,
                          "bytes": None, "sha256": None}
        rec["report"] = {"present": False, "path": None,
                         "bytes": None, "sha256": None}
    if stage == "place":
        rec["out_def"] = {"present": False, "path": None,
                          "bytes": None, "sha256": None}
    if stage == "guide":
        rec["out_guide"] = {"present": False, "path": None,
                            "bytes": None, "sha256": None}
    return rec


def _run_grus(args: list, out_log: Path, err_log: Path,
              env_extra: dict | None = None) -> tuple:
    """One captured grus-eda subprocess; returns (rc, out_text,
    err_text, timed_out, runtime_ms)."""
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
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
    runtime_ms = int((time.monotonic() - t0) * 1000)
    out_text = out_b.decode("utf-8", "replace")
    err_text = err_b.decode("utf-8", "replace")
    out_log.write_text(out_text)
    err_log.write_text(err_text)
    return rc, out_text, err_text, timed_out, runtime_ms


def _stage_rec(stage: str, argv, inputs, outputs, record_path) -> dict:
    return {
        "stage": stage,
        "ran": True,
        "reason": None,
        "argv": argv,
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "inputs": inputs,
        "outputs": outputs,
        "metrics": {},
        "warnings": [],
        "first_error": None,
        "first_error_source": None,
        "record_path": record_path,
        "completed": False,
    }


def _run_place(build: dict) -> dict:
    PLACE_DIR.mkdir(parents=True, exist_ok=True)
    PLACE_DEF.unlink(missing_ok=True)
    rec = _not_ran_stage("place", "not_run", build)
    rec["record_path"] = rel_design(PLACE_JSON)
    if build.get("status") != "ok":
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed"
        )
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not GRUS.is_file():
        rec["reason"] = f"binary_missing ({GRUS})"
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = chain_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "place",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(CANON_DEF),
        "--out-def", str(PLACE_DEF),
        "--target-density", placement.TARGET_DENSITY,
    ]
    inputs = [
        _input_stamp("def", CANON_DEF),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
    ]
    rec = _stage_rec(
        "place", placement.logical_argv(args), inputs,
        {"out_def": {"present": False, "path": None, "bytes": None,
                     "sha256": None}},
        rel_design(PLACE_JSON),
    )
    rec["logs"] = {"stdout": rel_design(PLACE_STDOUT),
                   "stderr": rel_design(PLACE_STDERR)}

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, PLACE_STDOUT, PLACE_STDERR)
    rec["exit_code"] = rc
    rec["runtime_ms"] = runtime_ms
    rec["timed_out"] = timed_out

    rec["metrics"] = parse_place_metrics(out_text)
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["warnings"] = probe_warnings(err_text)
    if timed_out or rc != 0:
        stream, excerpt = first_error_with_stream(err_text, out_text)
        rec["first_error_source"] = stream
        rec["first_error"] = excerpt or (
            f"probe timed out after {PROBE_TIMEOUT_S}s" if timed_out
            else None
        )

    rec["outputs"]["out_def"] = _output_stamp(PLACE_DEF)
    rec["out_def"] = dict(rec["outputs"]["out_def"])

    leg = rec["metrics"].get("legalization") or {}
    write = rec["metrics"].get("write") or {}
    rec["completed"] = bool(
        rc == 0 and not timed_out and rec["out_def"]["present"]
        and leg.get("final_hpwl_dbu") is not None
        and write.get("parse_status") in ("ok", "partial")
    )
    PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"place: exit={rc} {runtime_ms}ms completed={rec['completed']}")
    return rec


def _run_cts(place_rec: dict, build: dict) -> dict:
    CTS_DIR.mkdir(parents=True, exist_ok=True)
    CTS_DEF_OUT.unlink(missing_ok=True)
    CTS_REPORT.unlink(missing_ok=True)
    rec = _not_ran_stage("cts", "not_run", build)
    rec["record_path"] = rel_design(CTS_JSON)
    if not place_rec.get("completed"):
        rec["reason"] = "upstream_place_not_completed"
        rec["first_error"] = (
            f"place stage did not complete "
            f"(completed={place_rec.get('completed')}, "
            f"reason={place_rec.get('reason')})"
        )
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if build.get("status") != "ok" or not GRUS.is_file():
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed" if build.get("status") == "failed"
            else "binary_missing"
        )
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = chain_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "cts",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--lib", str(LIB),
        "--def", str(PLACE_DEF),
        "--sdc", str(FINAL_SDC),
        "--def-out", str(CTS_DEF_OUT),
        "--report", str(CTS_REPORT),
        "--root-buf", quality.CTS_ROOT_BUF,
        "--buf-list", quality.CTS_BUF_LIST,
        "--wire-layer", quality.CTS_WIRE_LAYER,
        "--dummy-cells", quality.CTS_DUMMY_CELLS,
    ]
    inputs = [
        _input_stamp("def", PLACE_DEF),
        _input_stamp("sdc", FINAL_SDC),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
        _input_stamp("lib", LIB),
    ]
    rec = _stage_rec(
        "cts", placement.logical_argv(args), inputs,
        {"out_def": {"present": False, "path": None, "bytes": None,
                     "sha256": None},
         "report": {"present": False, "path": None, "bytes": None,
                    "sha256": None}},
        rel_design(CTS_JSON),
    )
    rec["logs"] = {"stdout": rel_design(CTS_STDOUT),
                   "stderr": rel_design(CTS_STDERR)}
    rec["load_phases"] = {
        "observed": False, "phases": {},
        "expected": cts.CTS_PHASES, "missing": cts.CTS_PHASES,
    }

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, CTS_STDOUT, CTS_STDERR, env_extra={"GRUS_PHASE_TIMING": "1"})
    rec["exit_code"] = rc
    rec["runtime_ms"] = runtime_ms
    rec["timed_out"] = timed_out

    rec["metrics"] = {"cts_line": parse_cts_stdout(out_text)}
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["load_phases"] = parse_load_phases(err_text)
    rec["warnings"] = probe_warnings(err_text)

    rep = parse_report_json(CTS_REPORT)
    rec["metrics"]["report"] = rep.get("report")
    rec["metrics"]["report_parse_status"] = rep.get("parse_status")
    if rep.get("fields") is not None:
        rec["metrics"]["report_fields"] = rep["fields"]

    failed = timed_out or rc != 0
    if failed:
        rec["first_error"], rec["first_error_source"] = cts_first_error(
            err_text, out_text, timed_out, rc
        )
        cls, evidence = cts._classify_grus_failure(rec)
        if cls is not None:
            rec["failure_class"] = cls
            rec["failure_evidence"] = evidence

    rec["outputs"]["out_def"] = _output_stamp(CTS_DEF_OUT)
    rec["outputs"]["report"] = _output_stamp(CTS_REPORT)
    rec["out_def"] = dict(rec["outputs"]["out_def"])
    rec["report"] = dict(rec["outputs"]["report"])

    cts_line_ok = (rec["metrics"]["cts_line"] or {}).get(
        "parse_status") == "ok"
    report_ok = rec["metrics"].get("report_parse_status") == "ok"
    rec["completed"] = bool(
        rc == 0 and not timed_out and rec["out_def"]["present"]
        and cts_line_ok and report_ok
    )
    CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"cts: exit={rc} {runtime_ms}ms completed={rec['completed']}")
    return rec


def _run_route(cts_rec: dict, build: dict) -> dict:
    ROUTE_DIR.mkdir(parents=True, exist_ok=True)
    GUIDE_OUT.unlink(missing_ok=True)
    rec = _not_ran_stage("guide", "not_run", build)
    rec["record_path"] = rel_design(ROUTE_JSON)
    if not cts_rec.get("completed"):
        rec["reason"] = "upstream_cts_not_completed"
        rec["first_error"] = (
            f"cts stage did not complete "
            f"(completed={cts_rec.get('completed')}, "
            f"reason={cts_rec.get('reason')})"
        )
        ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if build.get("status") != "ok" or not GRUS.is_file():
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed" if build.get("status") == "failed"
            else "binary_missing"
        )
        ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = chain_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "route",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(CTS_DEF_OUT),
        "--guide-out", str(GUIDE_OUT),
        "--layer-adjust", congestion.LAYER_ADJUST,
    ]
    inputs = [
        _input_stamp("def", CTS_DEF_OUT),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
    ]
    rec = _stage_rec(
        "guide", placement.logical_argv(args), inputs,
        {"out_guide": {"present": False, "path": None, "bytes": None,
                       "sha256": None}},
        rel_design(ROUTE_JSON),
    )
    rec["logs"] = {"stdout": rel_design(ROUTE_STDOUT),
                   "stderr": rel_design(ROUTE_STDERR)}

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, ROUTE_STDOUT, ROUTE_STDERR)
    rec["exit_code"] = rc
    rec["runtime_ms"] = runtime_ms
    rec["timed_out"] = timed_out

    rec["metrics"] = parse_congestion_stdout(out_text)
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["warnings"] = probe_warnings(err_text)
    if timed_out or rc != 0:
        stream, excerpt = first_error_with_stream(err_text, out_text)
        rec["first_error_source"] = stream
        rec["first_error"] = excerpt or (
            f"probe timed out after {PROBE_TIMEOUT_S}s" if timed_out
            else None
        )

    rec["outputs"]["out_guide"] = _output_stamp(GUIDE_OUT)
    rec["out_guide"] = dict(rec["outputs"]["out_guide"])
    rec["completed"] = probe_completed("route", rec)
    ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"guide: exit={rc} {runtime_ms}ms completed={rec['completed']}")
    return rec


def cmd_chain() -> int:
    """The three-stage grus-eda chain; stops at the first incomplete
    stage — later stages get ran:false records (chain.md)."""
    for d in (PLACE_DIR, CTS_DIR, ROUTE_DIR):
        d.mkdir(parents=True, exist_ok=True)
    # A re-run must not leave stale stage evidence behind — a stage
    # that does not run this time must not keep last run's logs.
    for p in (PLACE_JSON, CTS_JSON, ROUTE_JSON,
              PLACE_STDOUT, PLACE_STDERR,
              CTS_STDOUT, CTS_STDERR,
              ROUTE_STDOUT, ROUTE_STDERR,
              PLACE_DEF, CTS_DEF_OUT, CTS_REPORT, GUIDE_OUT):
        p.unlink(missing_ok=True)
    build_exit, build = _chain_build()
    if build_exit is None:
        print("chain: cargo_build_missing — run "
              "flow_integration_probe.sh chain-ours first")
    place_rec = _run_place(build)
    cts_rec = _run_cts(place_rec, build)
    route_rec = _run_route(cts_rec, build)
    return 0


def _chain_stage_record(path: Path, stage: str, build: dict) -> dict:
    rec = read_json(path)
    if isinstance(rec, dict):
        out = dict(rec)
    else:
        out = _not_ran_stage(stage, "record_missing", build)
    out.setdefault("record_path", rel_design(path))
    out.setdefault("build", build)
    return out


def chains_ours() -> dict:
    """The ours-chain projection for compare/census."""
    _be, build = _chain_build()
    stages = {
        "place": _chain_stage_record(PLACE_JSON, "place", build),
        "cts": _chain_stage_record(CTS_JSON, "cts", build),
        "guide": _chain_stage_record(ROUTE_JSON, "guide", build),
    }
    completion = {}
    for key, rec in stages.items():
        if rec.get("completed"):
            status = "completed"
        elif rec.get("ran"):
            status = "failed"
        elif str(rec.get("reason") or "").startswith("upstream_"):
            status = "skipped"
        else:
            status = "not_run"
        completion[key] = {"status": status, "reason": rec.get("reason")}

    place_def = (stages["place"].get("out_def") or {})
    cts_in_def = next(
        (i for i in (stages["cts"].get("inputs") or [])
         if i.get("role") == "def"), {}
    )
    cts_out_def = (stages["cts"].get("out_def") or {})
    route_in_def = next(
        (i for i in (stages["guide"].get("inputs") or [])
         if i.get("role") == "def"), {}
    )
    guide = (stages["guide"].get("out_guide") or {})
    hashes = {
        "canonical_def": _input_stamp_public(CANON_DEF),
        "place_out_def": {
            "sha256": place_def.get("sha256"),
            "bytes": place_def.get("bytes"),
            "path": place_def.get("path"),
        },
        "cts_input_sha256": cts_in_def.get("sha256"),
        "cts_input_path": cts_in_def.get("path"),
        "cts_out_def": {
            "sha256": cts_out_def.get("sha256"),
            "bytes": cts_out_def.get("bytes"),
            "path": cts_out_def.get("path"),
        },
        "route_input_sha256": route_in_def.get("sha256"),
        "route_input_path": route_in_def.get("path"),
        "guide": {
            "sha256": guide.get("sha256"),
            "bytes": guide.get("bytes"),
            "path": guide.get("path"),
        },
        "links": {
            "place_to_cts": (
                place_def.get("sha256") is not None
                and place_def.get("sha256") == cts_in_def.get("sha256")
            ),
            "cts_to_route": (
                cts_out_def.get("sha256") is not None
                and cts_out_def.get("sha256") == route_in_def.get("sha256")
            ),
        },
        "note": (
            "each stage's recorded input hash vs the upstream stage's "
            "output hash — the composition evidence; links are derived "
            "comparisons of recorded hashes, not assertions"
        ),
    }
    return {
        "stages": stages,
        "completion": completion,
        "composition_hashes": hashes,
        "guide": guide,
    }


def _input_stamp_public(path: Path):
    st = _input_stamp("def", path)
    st.pop("role", None)
    st.pop("present", None)
    return st


def chains_ref() -> dict:
    """Reference-chain provenance — committed artifacts only; routing
    and analysis are freshly run, construction is not re-measured."""
    staged = CR_DIR / "gcd.cts.def"
    src = CTS_REF_DEF
    info = {
        "role": "reference_def",
        "source_path": logical_path(src),
        "source_sha256": (
            sha256_file(src) if src.is_file() else None
        ),
        "source_bytes": src.stat().st_size if src.is_file() else None,
        "path": rel_design(staged) if staged.is_file() else None,
        "bytes": staged.stat().st_size if staged.is_file() else None,
        "sha256": sha256_file(staged) if staged.is_file() else None,
        "matches_source": None,
    }
    if staged.is_file() and info["source_sha256"]:
        info["matches_source"] = (
            info["sha256"] == info["source_sha256"]
        )
    return {
        "input_def": info,
        "provenance": (
            "committed cts_probe ref DEF "
            "(runs/cts-probe/ref/gcd.cts.def, hash-pinned against "
            "cts_probe_census.json reference.outputs.cts_def); its "
            "construction — OpenROAD clock_tree_synthesis on "
            "gcd.ref.def — is not re-measured by this probe"
        ),
    }


# ---------------------------------------------------------------------------
# routing legs — route-ours (read_guides) and chain-ref (global_route)
# ---------------------------------------------------------------------------

ROUTING_LEGS = {
    "ours": {
        "dir": RO_DIR,
        "drt_variant": "delegated",
        "first_phase": "read_guides",
        "stage_order": ["read_inputs", "read_guides", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["read_guides", "detailed_route",
                          "check_antennas"],
        "input_markers": ["read_guides"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "route_ours.tcl",
        "def_out_name": "gcd.drt.ours.def",
        "drc_name": "gcd.ours.drc.rpt",
        "antenna_name": "gcd.ours.antenna.rpt",
        "staged_def_name": "gcd.cts.def",
        "input_def_src": CTS_DEF_OUT,
        "input_def_role": ("chain-ours cts output "
                           "(grus-eda write_def_full)"),
        "guide_src": GUIDE_OUT,
        "guide_role": "input",
    },
    "ref": {
        "dir": CR_DIR,
        "drt_variant": "baseline",
        "first_phase": "global_route",
        "stage_order": ["read_inputs", "global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["global_route", "detailed_route",
                          "check_antennas"],
        "input_markers": [],
        "run_markers": ["global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "tcl_name": "chain_ref.tcl",
        "def_out_name": "gcd.drt.ref.def",
        "drc_name": "gcd.ref.drc.rpt",
        "antenna_name": "gcd.ref.antenna.rpt",
        "staged_def_name": "gcd.cts.def",
        "input_def_src": CTS_REF_DEF,
        "input_def_role": ("committed cts_probe ref DEF "
                           "(TritonCTS post-CTS)"),
        "guide_src": CR_GUIDE,
        "guide_role": "output",
    },
}


def _staged_input_info(cfg: dict) -> dict:
    d = cfg["dir"]
    staged = d / cfg["staged_def_name"]
    src = cfg["input_def_src"]
    info = {
        "role": cfg["input_def_role"],
        "source_path": logical_path(src),
        "source_sha256": sha256_file(src) if src.is_file() else None,
        "source_bytes": src.stat().st_size if src.is_file() else None,
        "path": rel_design(staged) if staged.is_file() else None,
        "bytes": staged.stat().st_size if staged.is_file() else None,
        "sha256": sha256_file(staged) if staged.is_file() else None,
        "matches_source": None,
    }
    if staged.is_file() and info["source_sha256"]:
        info["matches_source"] = info["sha256"] == info["source_sha256"]
    return info


def parse_routing_leg(leg: str, via_meaning: dict) -> dict:
    """One routing-leg record — emit_drt_probe.parse_variant adapted to
    this probe's paths/names plus the staged-input and guide stamps."""
    cfg = ROUTING_LEGS[leg]
    d = cfg["dir"]
    paths = {
        "tcl": d / cfg["tcl_name"],
        "skipped": d / "skipped.txt",
        "version": d / "openroad.version.txt",
        "drc": d / cfg["drc_name"],
        "antenna": d / cfg["antenna_name"],
        "def": d / cfg["def_out_name"],
        "staged_def": d / cfg["staged_def_name"],
        "guide": cfg["guide_src"] if leg == "ref" else None,
        "guide_src": cfg["guide_src"],
    }
    rec = {
        "leg": leg,
        "ran": False,
        "skip_reason": None,
        "tcl_path": rel_design(paths["tcl"]),
        "command": None,
        "exit": None,
        "runtime_s": None,
        "log_path": None,
        "log_present": False,
        "openroad_version": None,
        "version_path": None,
        "container_reexec": {"ran": False, "exit": None,
                             "runtime_s": None, "log_path": None},
        "surface": None,
        "surface_count": 0,
        "antenna_probe": None,
        "fatal": [],
        "times": {},
        "times_ms": {},
        "phases_completed": [],
        "phase_split_status": "not_run",
        "buckets": None,
        "bucket_excerpts": [],
        "warning_error_census": None,
        "coded_lines": 0,
        "drc_violations": None,
        "drc_report": None,
        "antenna": {
            "net_violations": None,
            "pin_violations": None,
            "violations": None,
            "report_lines": None,
            "report": None,
        },
        "signal_nets": {"in_def": None, "routed": None,
                        "unrouted": None},
        "def_units_dbu": None,
        "wirelength_um": None,
        "vias": {"total": None, "per_via_name": {}, "per_cut_layer": {},
                 "def_viarule": {}},
        "outputs": {"guide": None, "routed_def": None,
                    "drc_report": None, "antenna_report": None},
        "input_def": _staged_input_info(cfg),
        "guide_input": None,
        "stage_statuses": {},
        "parse_status": "not_run",
        "sub": {},
    }
    skip = read_text(paths["skipped"]).strip()
    if skip:
        rec["skip_reason"] = skip
    cap = cap_exit(d, "openroad_drt")
    rec["ran"] = cap["exit_present"]
    rec["command"] = cap["command"]
    rec["exit"] = cap["exit_code"]
    rec["runtime_s"] = cap["runtime_s"]
    rec["log_path"] = cap["log_path"]
    rec["log_present"] = bool(cap["log_text"])
    rex = reexec_block(d)
    rec["container_reexec"] = {
        "ran": rex.get("ran"),
        "exit": rex.get("exit_code"),
        "runtime_s": rex.get("runtime_s"),
        "log_path": rex.get("log_path"),
    }
    if paths["version"].is_file():
        lines = read_text(paths["version"]).splitlines()
        rec["openroad_version"] = lines[0].strip() if lines else None
        rec["version_path"] = rel_design(paths["version"])

    # Guide evidence: ours consumes the chain-ours guide (input); ref
    # produces gcd.chain-ref.guide via global_route -guide_file.
    if cfg["guide_role"] == "input":
        g = cfg["guide_src"]
        rec["guide_input"] = (
            {"role": "input", "path": logical_path(g),
             "bytes": g.stat().st_size if g.is_file() else None,
             "sha256": sha256_file(g) if g.is_file() else None,
             "present": g.is_file()}
            if g is not None else None
        )
    else:
        rec["outputs"]["guide"] = file_stamp(paths["guide"])

    if not cap["exit_present"]:
        rec["parse_status"] = "skipped" if skip else "not_run"
        rec["stage_statuses"] = _leg_stage_statuses(cfg, rec)
        return rec

    parsed = drt.parse_log(cap["log_text"], cfg["drt_variant"])
    rec.update({k: parsed[k] for k in (
        "surface", "surface_count", "fatal", "times", "times_ms",
        "phases_completed", "buckets", "bucket_excerpts",
        "warning_error_census", "coded_lines",
    )})
    rec["antenna_probe"] = parsed["probe"]
    rec["phase_split_status"] = parsed["split_status"]
    rec["antenna"]["net_violations"] = parsed["antenna_net"]
    rec["antenna"]["pin_violations"] = parsed["antenna_pin"]
    if parsed["antenna_verdict_ok"]:
        rec["antenna"]["violations"] = (
            parsed["antenna_net"] + parsed["antenna_pin"]
        )

    drc_lines = nonblank_lines(paths["drc"])
    rec["drc_violations"] = drc_lines
    rec["drc_report"] = file_stamp(paths["drc"])
    if rec["drc_report"] is not None:
        rec["drc_report"]["nonblank_lines"] = drc_lines

    ant_lines = nonblank_lines(paths["antenna"])
    rec["antenna"]["report_lines"] = ant_lines
    rec["antenna"]["report"] = file_stamp(paths["antenna"])
    if rec["antenna"]["report"] is not None:
        rec["antenna"]["report"]["nonblank_lines"] = ant_lines

    rec["outputs"]["routed_def"] = file_stamp(paths["def"])
    rec["outputs"]["drc_report"] = rec["drc_report"]
    rec["outputs"]["antenna_report"] = rec["antenna"]["report"]

    # Per-leg input-DEF signal-net denominator — the two chains have
    # different post-CTS netlists; recorded per leg, never merged.
    rec["signal_nets"]["in_def"] = (
        signal_nets_in_def(paths["staged_def"])
        if paths["staged_def"].is_file() else None
    )

    def_ok = False
    def_err = None
    if paths["def"].is_file():
        try:
            metrics = def_metrics(paths["def"])
            resolved = resolve_vias(
                metrics["vias_per_name"], metrics["def_vias"], via_meaning
            )
            rec["def_units_dbu"] = metrics["units_dbu"]
            rec["wirelength_um"] = metrics["wirelength_um"]
            rec["vias"] = {
                "total": metrics["via_count_total"],
                "per_via_name": resolved["per_via_name"],
                "per_cut_layer": resolved["per_cut_layer"],
                "def_viarule": resolved["def_viarule"],
            }
            rec["signal_nets"]["routed"] = metrics["nets_routed"]
            if rec["signal_nets"]["in_def"] is not None:
                rec["signal_nets"]["unrouted"] = (
                    rec["signal_nets"]["in_def"] - metrics["nets_routed"]
                )
            def_ok = True
        except (OSError, DefParseError) as e:
            def_err = str(e)
    else:
        def_err = "routed DEF absent"

    first = cfg["first_phase"]
    expected_ms = [f"{first}_ms", "detailed_route_ms",
                   "check_antennas_ms", "total_route_ms"]
    missing_ms = [k for k in expected_ms if k not in rec["times_ms"]]
    sub = {
        "log": "ok" if rec["log_present"] else "missing",
        "version": "ok" if rec["version_path"] else "missing",
        "surface": ("ok" if rec["surface_count"] == 4
                    else f"expected_4_found_{rec['surface_count']}"),
        "probe": "ok" if rec["antenna_probe"] else "missing",
        "times": "ok" if not missing_ms else f"missing:{','.join(missing_ms)}",
        "drc_report": ("ok" if rec["drc_report"] is not None else "missing"),
        "antenna": (
            "ok" if (parsed["antenna_verdict_ok"]
                     and rec["antenna"]["report"] is not None)
            else "verdict_or_report_missing"
        ),
        "routed_def": ("ok" if def_ok
                       else ("def_parse_error" if def_err and
                             "absent" not in str(def_err)
                             else f"failed:{def_err}")),
        "input_def": (
            "ok" if (rec["input_def"] or {}).get("sha256")
            and rec["input_def"].get("matches_source")
            else "missing_or_mismatch"
        ),
        "warning_census": (
            "ok" if rec["coded_lines"] > 0 else "no_coded_lines"
        ),
        "phase_warnings": rec["phase_split_status"],
    }
    if cfg["guide_role"] == "input":
        sub["guide_input"] = (
            "ok" if (rec["guide_input"] or {}).get("present")
            else "missing"
        )
    else:
        sub["guide_output"] = (
            "ok" if (rec["outputs"].get("guide") or {}).get("sha256")
            else "missing"
        )
    rec["sub"] = sub
    rec["stage_statuses"] = _leg_stage_statuses(cfg, rec)
    rec["parse_status"] = (
        "ok" if all(
            v == "ok" or v == "markers_not_interleaved"
            for k, v in sub.items()
            if k not in ("routed_def", "input_def")
        ) and def_ok else "incomplete"
    )
    return rec


def _leg_stage_statuses(cfg: dict, rec: dict) -> dict:
    """Per-stage completion for the completion matrix. Marker stages
    come from DRT-TIME evidence; read_inputs is derived from pre-route
    evidence — the DRT-SURFACE dumps and the bare check_antennas probe
    run after read_lef/read_def/read_sdc, so either proves the inputs
    were read even when the first routing command then fails (a ref
    global_route failure is drt_run, not drt_input); write_def has no
    marker — completed iff exit 0 and the routed DEF stamp exists."""
    out = {}
    if rec.get("skip_reason") or not rec.get("ran"):
        for s in cfg["stage_order"]:
            out[s] = "skipped" if rec.get("skip_reason") else "not_run"
        return out
    phases = set(rec.get("phases_completed") or [])
    exit_code = rec.get("exit")
    def_stamp = (rec.get("outputs") or {}).get("routed_def") or {}
    def_ok = bool(def_stamp.get("sha256"))
    inputs_read = ((rec.get("surface_count") or 0) > 0
                   or bool(rec.get("antenna_probe")))
    for s in cfg["stage_order"]:
        if s == "read_inputs":
            out[s] = "completed" if inputs_read else "failed"
        elif s == "write_def":
            if exit_code == 0 and def_ok:
                out[s] = "completed"
            else:
                out[s] = "failed"
        elif s in cfg["marker_stages"]:
            out[s] = "completed" if s in phases else "failed"
        else:
            out[s] = "not_run"
    return out


def build_routing(via_meaning: dict) -> dict:
    legs = {
        leg: parse_routing_leg(leg, via_meaning) for leg in ROUTING_LEGS
    }
    ours, ref = legs["ours"], legs["ref"]

    def delta(key, get):
        o = get(ours)
        r = get(ref)
        return {
            "ours": o, "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
        }

    wl_o = ours.get("wirelength_um")
    wl_r = ref.get("wirelength_um")
    rt_o = (ours.get("times") or {}).get("total_route_s")
    rt_r = (ref.get("times") or {}).get("total_route_s")

    def via_layer_count(leg_rec: dict, layer: str):
        """Per-cut-layer via count for one leg; None when the leg
        produced no parsed routed-DEF via census — a missing side
        stays null, never a fabricated 0."""
        vias = leg_rec.get("vias") or {}
        if vias.get("total") is None:
            return None
        return (vias.get("per_cut_layer") or {}).get(layer, 0)

    via_layers = sorted(
        set(((ours.get("vias") or {}).get("per_cut_layer")) or {})
        | set(((ref.get("vias") or {}).get("per_cut_layer")) or {})
    )
    vias_per_cut_layer = {}
    for layer in via_layers:
        o = via_layer_count(ours, layer)
        r = via_layer_count(ref, layer)
        vias_per_cut_layer[layer] = {
            "ours": o,
            "ref": r,
            "delta": (o - r) if (o is not None and r is not None)
                     else None,
        }
    comparison = {
        "runtime_s": {
            "ours": rt_o, "ref": rt_r,
            "delta": (rt_o - rt_r) if (rt_o is not None and rt_r is not None)
            else None,
        },
        "wirelength_um": {
            "ours": wl_o, "ref": wl_r,
            "delta": (round(wl_o - wl_r, 3)
                      if wl_o is not None and wl_r is not None else None),
        },
        "vias_total": delta(
            "vias_total",
            lambda v: (v.get("vias") or {}).get("total")),
        "vias_per_cut_layer": vias_per_cut_layer,
        "vias_per_cut_layer_note": (
            "a null per-layer count means that leg produced no parsed "
            "routed-DEF via census (routing.<leg>.vias.total is null); "
            "0 is a genuine count only when the leg's census exists"
        ),
        "drc_violations": {
            "ours": ours.get("drc_violations"),
            "ref": ref.get("drc_violations"),
            "delta": (
                ours["drc_violations"] - ref["drc_violations"]
                if ours.get("drc_violations") is not None
                and ref.get("drc_violations") is not None else None
            ),
        },
        "antenna_violations": {
            "ours": (ours.get("antenna") or {}).get("violations"),
            "ref": (ref.get("antenna") or {}).get("violations"),
            "delta": (
                ((ours.get("antenna") or {}).get("violations") or 0)
                - ((ref.get("antenna") or {}).get("violations") or 0)
                if (ours.get("antenna") or {}).get("violations") is not None
                and (ref.get("antenna") or {}).get("violations") is not None
                else None
            ),
        },
        "signal_nets": {
            "ours": ours.get("signal_nets"),
            "ref": ref.get("signal_nets"),
            "note": (
                "in_def denominators differ by construction (each leg's "
                "own post-CTS DEF); routed/unrouted recorded per leg, "
                "the cross-leg delta is descriptive, not like-for-like"
            ),
        },
    }
    return {
        "ours": ours,
        "ref": ref,
        "comparison": comparison,
        "via_names_meaning": via_meaning,
    }


# ---------------------------------------------------------------------------
# guides census
# ---------------------------------------------------------------------------


def _guide_summary(parsed: dict) -> dict:
    """Compact guide census; counts are null with a reason when the
    guide file is missing or unparseable — never a fabricated 0."""
    nets = parsed.get("nets") or []
    ok = parsed.get("parse_status") == "ok"
    hist = {}
    if ok:
        for _raw, _key, bx in nets:
            for b in bx:
                hist[b[4]] = hist.get(b[4], 0) + 1
    out = {
        "path": parsed.get("path"),
        "present": parsed.get("present"),
        "parse_status": parsed.get("parse_status"),
        "nets": len(nets) if ok else None,
        "boxes": (sum(len(b) for _r, _k, b in nets) if ok else None),
        "bytes": parsed.get("bytes"),
        "sha256": parsed.get("sha256"),
        "layer_histogram": (
            {k: hist[k] for k in sorted(hist)} if ok else None),
    }
    if not ok:
        out["reason"] = parsed.get("error") or (
            f"guide file {parsed.get('parse_status')}: "
            f"{parsed.get('path')}"
        )
    return out


def _no_cts_committed() -> dict:
    """The congestion probe's committed no-CTS guide census — a
    committed oracle, independent of this run's files."""
    cong = read_json(CONGESTION_CENSUS) or {}
    gc = ((cong.get("comparison") or {}).get("guide_comparison") or {})
    guides = gc.get("guides") or {}
    route = ((cong.get("grus_eda") or {}).get("route") or {})
    metrics = route.get("metrics") or {}
    return {
        "source": "tests/designs/gf180mcu/congestion_probe_census.json",
        "note": ("committed values from the congestion probe's "
                 "unclocked-DEF run; this probe's guides are post-CTS "
                 "— different designs, census-level comparison only"),
        "ours_guide": guides.get("ours"),
        "reference_guide": guides.get("reference"),
        "grus_route": {
            "grid": metrics.get("grid"),
            "totals": metrics.get("totals"),
            "congestion_metrics": metrics.get("congestion_metrics"),
            "guide": metrics.get("guide"),
            "out_guide": route.get("out_guide"),
        },
    }


def build_guides() -> dict:
    ours_parsed = parse_guide_file(GUIDE_OUT)
    ref_parsed = parse_guide_file(CR_GUIDE)
    overlap = compare_guides(ref_parsed, ours_parsed)

    no_cts = _no_cts_committed()
    no_cts_ours = no_cts.get("ours_guide") or {}
    ours_sum = _guide_summary(ours_parsed)
    # ours guide vs the committed no-CTS census values — box/net deltas
    # only; the committed guide geometry is not in this worktree, so
    # box-level overlap is null with reason.
    no_cts_cmp = {
        "nets_delta": (
            ours_sum["nets"] - no_cts_ours["nets"]
            if ours_sum.get("nets") is not None
            and no_cts_ours.get("nets") is not None else None
        ),
        "boxes_delta": (
            ours_sum["boxes"] - no_cts_ours["boxes"]
            if ours_sum.get("boxes") is not None
            and no_cts_ours.get("boxes") is not None else None
        ),
        "bytes_delta": (
            ours_sum["bytes"] - no_cts_ours["bytes"]
            if ours_sum.get("bytes") is not None
            and no_cts_ours.get("bytes") is not None else None
        ),
        "box_overlap": None,
        "box_overlap_reason": (
            "the committed no-CTS guide file lives under "
            "runs/congestion-probe/ which is not regenerated by this "
            "probe; only census-level deltas are possible"
        ),
    }
    return {
        "ours": ours_sum,
        "ref": _guide_summary(ref_parsed),
        "no_cts_committed": no_cts,
        "comparison": {
            "ours_vs_ref": overlap,
            "ours_vs_no_cts_committed": no_cts_cmp,
        },
    }


# ---------------------------------------------------------------------------
# analysis legs — identical dual-surface Tcl on both routed DEFs
# ---------------------------------------------------------------------------

ANALYSIS_INT_KEYS = {
    "def_components", "def_signal_nets", "clock_cell_instances",
    "clock_net_count", "clock_net_hpwl_dbu",
    "sink_pins_placement", "sink_pins_routed",
}
ANALYSIS_FLOAT_KEYS = {
    "lat_min_placement", "lat_max_placement",
    "lat_min_routed", "lat_max_routed",
    "wcs_setup_placement", "wcs_hold_placement",
    "wcs_setup_routed", "wcs_hold_routed",
    "wns_setup_ns_placement", "tns_setup_ns_placement",
    "wns_hold_ns_placement", "tns_hold_ns_placement",
    "wns_setup_ns_routed", "tns_setup_ns_routed",
    "wns_hold_ns_routed", "tns_hold_ns_routed",
}


def _analysis_leg_paths(leg: str):
    return AN_REF_DIR if leg == "ref" else AN_OURS_DIR


def _analysis_leg_source(leg: str) -> Path:
    return CR_ROUTED_DEF if leg == "ref" else RO_ROUTED_DEF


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


def _skew_tables_by_surface(log_text: str) -> dict:
    """Positional skew tables: report_clock_skew runs once per metrics
    stage; a table belongs to the surface whose metrics stage encloses
    it (nearest preceding ANALYZE-BEFORE marker)."""
    befores = [(m.start(), m.group(1))
               for m in RE_ANALYZE_BEFORE.finditer(log_text)]
    surfaces = {"metrics_placement": "placement",
                "metrics_routed": "routed"}
    out = {"placement": {}, "routed": {}}
    for m in RE_SKEW_TABLE.finditer(log_text):
        clk, src_lat, _sp, tgt_lat, _tp, skew_v, kind = m.groups()
        stage = None
        for pos, name in befores:
            if pos < m.start():
                stage = name
            else:
                break
        surface = surfaces.get(stage)
        if surface is None:
            continue
        out[surface][kind] = {
            "clock": clk,
            "skew": fnum(skew_v),
            "source_latency": fnum(src_lat),
            "target_latency": fnum(tgt_lat),
        }
    return out


def _surface_block(scalars: dict, skew: dict, suffix: str) -> dict:
    """One parasitic surface's metric group (analysis.md scalar
    suffixes)."""
    def s(key):
        return scalars.get(f"{key}_{suffix}")

    clock_skew = {
        "wcs_setup": s("wcs_setup"),
        "wcs_hold": s("wcs_hold"),
        "setup_table": (skew or {}).get("setup"),
        "hold_table": (skew or {}).get("hold"),
        "parse_status": (
            "ok" if (skew or {}).get("setup") and (skew or {}).get("hold")
            else "partial" if skew else "unavailable"
        ),
    }
    latency = {
        "lat_min": s("lat_min"),
        "lat_max": s("lat_max"),
        "sink_pins": s("sink_pins"),
        "parse_status": (
            "ok" if all(s(k) is not None
                        for k in ("lat_min", "lat_max", "sink_pins"))
            else "partial" if any(
                s(k) is not None
                for k in ("lat_min", "lat_max", "sink_pins"))
            else "unavailable"
        ),
    }
    wns_keys = ("wns_setup_ns", "tns_setup_ns",
                "wns_hold_ns", "tns_hold_ns")
    wns_tns = {
        f"{k}_{suffix}": s(k) for k in wns_keys
    }
    wns_tns["parse_status"] = (
        "ok" if all(wns_tns.get(f"{k}_{suffix}") is not None
                    for k in wns_keys)
        else "partial" if any(
            wns_tns.get(f"{k}_{suffix}") is not None for k in wns_keys)
        else "unavailable"
    )
    return {
        "clock_skew": clock_skew,
        "insertion_latency": latency,
        "wns_tns": wns_tns,
    }


def build_analysis_leg(leg: str) -> dict:
    """One analysis leg — emit_cts_quality_probe.build_analysis_leg
    adapted to the dual-parasitic-surface Tcl (analysis.md)."""
    leg_dir = _analysis_leg_paths(leg)
    source = _analysis_leg_source(leg)
    rec = {
        "leg": leg,
        "ran": False,
        "skipped_reason": None,
        "staged_def": _staged_def_info_an(leg_dir, source),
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
        "metrics_placement": None,
        "metrics_routed": None,
        "parasitics": {
            "placement": {
                "commands": ("set_wire_rc -layer Metal2; "
                             "estimate_parasitics -placement"),
            },
            "routed": {
                "commands": (
                    "define_process_corner -ext_model_index 0 X; "
                    "extract_parasitics -ext_model_file "
                    "<rules.openrcx.gf180mcuD.nom> -lef_res; "
                    "write_spef <leg>/gcd.routed.spef; "
                    "read_spef <leg>/gcd.routed.spef"),
                "rules_path": logical_path(RCX_RULES),
            },
            "spef": None,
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

    tcls = {}
    for suffix in ("a", "b"):
        tcl_path = leg_dir / f"analyze_{suffix}.tcl"
        tcls[suffix] = (
            {"path": rel_design(tcl_path), "sha256": sha256_file(tcl_path)}
            if tcl_path.is_file() else None
        )
    rec["tcl"] = tcls

    # Two clean openroad processes per leg: analyze_a.tcl covers
    # read_inputs -> parasitics_placement -> metrics_placement ->
    # check_placement; analyze_b.tcl covers read_inputs ->
    # parasitics_routed -> metrics_routed -> instance_census. A single
    # process evaluating STA under placement-estimate parasitics and
    # then again after extract_parasitics segfaults inside OpenSTA
    # (sta::ClkSkew::srcLatency -> sta::Tag::clkEdge, measured on this
    # PDK image); separate processes give each surface an unpolluted
    # STA state. Stage markers are identical in both files, so the
    # union of the two logs parses exactly like the single-process
    # layout.
    cap_a = cap_exit(leg_dir, "openroad_analysis_a")
    cap_b = cap_exit(leg_dir, "openroad_analysis_b")
    caps = {"a": cap_a, "b": cap_b}
    rec["ran"] = any(c["exit_present"] for c in caps.values())
    exits = [caps[k]["exit_code"] for k in ("a", "b")
             if caps[k]["exit_present"]]
    exit_code = next(
        (e for e in exits if e not in (None, 0)),
        exits[-1] if exits else None,
    )
    log_cap = next(
        (caps[k] for k in ("a", "b")
         if caps[k]["exit_present"]
         and caps[k]["exit_code"] not in (None, 0)),
        cap_b if cap_b["exit_present"] else cap_a,
    )
    log_text = "\n".join(
        caps[k]["log_text"] for k in ("a", "b")
        if caps[k].get("log_text")
    )
    runtime_s = sum(
        caps[k]["runtime_s"] or 0.0 for k in ("a", "b")
        if caps[k]["exit_present"]
    ) or None
    rec["openroad_analysis"].update({
        "a": {k: cap_a.get(k) for k in
              ("command", "exit_code", "runtime_s", "log_path",
               "exit_present")},
        "b": {k: cap_b.get(k) for k in
              ("command", "exit_code", "runtime_s", "log_path",
               "exit_present")},
        "command": log_cap.get("command"),
        "exit_code": exit_code,
        "runtime_s": runtime_s,
        "log_path": log_cap.get("log_path"),
    })
    if not rec["ran"]:
        rec["parse_status"] = "not_run"
        return rec
    befores = set(RE_ANALYZE_BEFORE.findall(log_text))
    times = dict(RE_ANALYZE_TIME.findall(log_text))
    for s in ANALYZE_STAGES:
        rec["stages"][s] = {
            "present": s in befores,
            "completed": s in times,
            "elapsed_ms": inum(times.get(s)),
        }
    done = [s for s in ANALYZE_STAGES if rec["stages"][s]["completed"]]
    rec["last_completed_stage"] = done[-1] if done else None

    chk = parse_check_placement(log_text, exit_code)
    _block, viol_lines, excerpt = quality._check_block(log_text)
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

    scalars_raw, scalars = _scalars_typed(leg_dir)
    rec["scalars"] = scalars
    rec["scalars_present"] = sorted(scalars_raw.keys())

    skew_by_surface = _skew_tables_by_surface(log_text)
    rec["metrics_placement"] = _surface_block(
        scalars, skew_by_surface.get("placement"), "placement")
    rec["metrics_routed"] = _surface_block(
        scalars, skew_by_surface.get("routed"), "routed")

    spef = leg_dir / "gcd.routed.spef"
    rec["parasitics"]["spef"] = (
        {"path": rel_design(spef), "bytes": spef.stat().st_size,
         "sha256": sha256_file(spef)}
        if spef.is_file() else None
    )

    census = parse_census_file(leg_dir / "analysis_census.txt")
    census["clock_cell_instances"] = scalars.get("clock_cell_instances")
    rec["census"] = census

    staged = leg_dir / "gcd.routed.def"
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

    markers_done = all(
        rec["stages"][s]["completed"] for s in ANALYZE_STAGES
    )
    core = (
        "wcs_setup_placement", "lat_min_placement", "lat_max_placement",
        "sink_pins_placement", "wns_setup_ns_placement",
        "wcs_setup_routed", "lat_min_routed", "lat_max_routed",
        "sink_pins_routed", "wns_setup_ns_routed",
    )
    core_ok = all(scalars.get(k) is not None for k in core)
    rec["ok"] = bool(exit_code == 0 and markers_done and core_ok)
    rec["openroad_analysis"]["ok"] = rec["ok"]

    degraded = []
    for k in ("a", "b"):
        c = caps[k]
        if c["exit_present"] and c["exit_code"] not in (None, 0):
            degraded.append(f"openroad_analysis_{k} exit={c['exit_code']}")
    missing_markers = [
        s for s in ANALYZE_STAGES
        if not rec["stages"][s]["completed"]
    ]
    if missing_markers:
        degraded.append(f"incomplete stages: {','.join(missing_markers)}")
    if not core_ok:
        degraded.append("core scalars missing/unparsable")
    rec["parse_status"] = (
        "ok" if rec["ok"]
        else "partial" if exit_code == 0 else "failed"
    )
    if degraded:
        rec["degraded"] = degraded
    return rec


def _staged_def_info_an(leg_dir: Path, source: Path) -> dict:
    staged = leg_dir / "gcd.routed.def"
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


def _def_units_or_none(path):
    return cts._def_units_or_none(path)


def tcl_identical_modulo_def_path() -> bool | None:
    """Both legs' analyze_{a,b}.tcl pairs must be byte-identical except
    the DEF path — the like-for-like premise of the comparison."""
    results = []
    for name in ("analyze_a.tcl", "analyze_b.tcl"):
        t_ref = read_text(AN_REF_DIR / name)
        t_ours = read_text(AN_OURS_DIR / name)
        if not t_ref or not t_ours:
            return None

        def blanked(text: str) -> str:
            return "\n".join(
                ln for ln in text.splitlines()
                if "gcd.routed.def" not in ln
            )

        results.append(blanked(t_ref) == blanked(t_ours))
    return all(results)


# ---------------------------------------------------------------------------
# comparison — metrics, skew shift, completion matrix, blocking class
# ---------------------------------------------------------------------------

METRIC_KEYS = [
    ("worst_clock_skew_setup_ns", "clock_skew", "wcs_setup", "ns"),
    ("worst_clock_skew_hold_ns", "clock_skew", "wcs_hold", "ns"),
    ("insertion_latency_min_ns", "insertion_latency", "lat_min", "ns"),
    ("insertion_latency_max_ns", "insertion_latency", "lat_max", "ns"),
    ("clock_sinks", "insertion_latency", "sink_pins", "count"),
    ("wns_setup_ns", "wns_tns", "wns_setup_ns", "ns"),
    ("tns_setup_ns", "wns_tns", "tns_setup_ns", "ns"),
    ("wns_hold_ns", "wns_tns", "wns_hold_ns", "ns"),
    ("tns_hold_ns", "wns_tns", "tns_hold_ns", "ns"),
]


def _surface_value(surface_block: dict, block: str, field: str):
    b = (surface_block or {}).get(block)
    if not isinstance(b, dict):
        return None
    # Routed-surface wns_tns keys carry the _routed suffix already.
    return b.get(field)


def _wns_field(surface_block: dict, suffix: str, key: str):
    return ((surface_block or {}).get("wns_tns") or {}).get(
        f"{key}_{suffix}")


def build_surface_metrics(an_ours: dict, an_ref: dict,
                          suffix: str) -> dict:
    """Two-sided table for one parasitic surface: ours vs ref + delta
    (ours - ref), null where either side is missing."""
    def leg_block(leg):
        if suffix == "placement":
            return leg.get("metrics_placement") or {}
        return leg.get("metrics_routed") or {}

    o_blk, r_blk = leg_block(an_ours), leg_block(an_ref)

    def val(blk, block, field):
        if block == "wns_tns":
            return _wns_field(blk, suffix, field)
        return _surface_value(blk, block, field)

    metrics = {}
    for key, block, field, units in METRIC_KEYS:
        # wns_tns fields are stored suffixed; the metric key names the
        # base quantity.
        lookup = field if block != "wns_tns" else field
        o = val(o_blk, block, lookup)
        r = val(r_blk, block, lookup)
        metrics[key] = {
            "ours": o,
            "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
            "delta_units": units,
        }
    # DEF-level shared quantities (parasitic-independent).
    for key, get, units in (
        ("def_components",
         lambda l: (l.get("def_stats") or {}).get("components"), "count"),
        ("def_signal_nets",
         lambda l: (l.get("def_stats") or {}).get("signal_nets"), "count"),
        ("clock_cell_instances",
         lambda l: ((l.get("census") or {}).get("clock_cell_instances")),
         "count"),
        ("clock_net_count",
         lambda l: (l.get("clock_net") or {}).get("count"), "count"),
        ("clock_net_hpwl_dbu",
         lambda l: (l.get("clock_net") or {}).get("hpwl_dbu"), "dbu"),
        ("check_placement_violations",
         lambda l: (l.get("check_placement") or {}).get("violations"),
         "count"),
    ):
        o, r = get(an_ours), get(an_ref)
        metrics[key] = {
            "ours": o, "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
            "delta_units": units,
        }
    return metrics


def build_skew_shift(an_ours: dict, an_ref: dict) -> dict:
    def shift(leg):
        pl = ((leg or {}).get("metrics_placement") or {})
        rt = ((leg or {}).get("metrics_routed") or {})
        wcs_pl = (pl.get("clock_skew") or {}).get("wcs_setup")
        wcs_rt = (rt.get("clock_skew") or {}).get("wcs_setup")
        return {
            "placement_wcs_setup": wcs_pl,
            "routed_wcs_setup": wcs_rt,
            "shift_ns": (
                wcs_rt - wcs_pl
                if wcs_pl is not None and wcs_rt is not None else None
            ),
        }

    quality = read_json(QUALITY_CENSUS) or {}
    q_metrics = ((quality.get("comparison") or {}).get("metrics") or {})
    q_row = q_metrics.get("worst_clock_skew_setup_ns") or {}
    return {
        "ours": shift(an_ours),
        "ref": shift(an_ref),
        "quality_probe_committed": {
            "ours": q_row.get("ours"),
            "ref": q_row.get("ref"),
            "source": ("cts_quality_probe_census.json "
                       "comparison.metrics.worst_clock_skew_setup_ns"),
            "note": (
                "the quality probe measured -placement-estimate skew "
                "on different DEFs (post-CTS, unrouted); this probe's "
                "shift is routed-minus-placement on the SAME DEF per "
                "chain — context, not a like-for-like delta"
            ),
        },
        "note": (
            "shift_ns is routed_wcs_setup minus placement_wcs_setup on "
            "the same DEF per chain"
        ),
    }


def _analysis_stage_status(leg: dict, stage: str) -> str:
    if leg.get("skipped_reason"):
        return "skipped"
    if not leg.get("ran"):
        return "not_run"
    st = (leg.get("stages") or {}).get(stage) or {}
    return "completed" if st.get("completed") else "failed"


def build_completion_matrix(chains: dict, routing: dict,
                            analysis: dict) -> dict:
    matrix = {}
    ours_stages = (chains.get("ours") or {}).get("stages") or {}
    for key in CHAIN_STAGE_KEYS:
        rec = ours_stages.get(key) or {}
        if rec.get("completed"):
            status = "completed"
        elif rec.get("ran"):
            status = "failed"
        elif str(rec.get("reason") or "").startswith("upstream_"):
            status = "skipped"
        else:
            status = "not_run"
        matrix[f"chain-ours.{key}"] = status

    for leg_key, prefix in (("ours", "route-ours"),
                            ("ref", "chain-ref")):
        leg = (routing.get(leg_key) or {})
        statuses = leg.get("stage_statuses") or {}
        cfg = ROUTING_LEGS[leg_key]
        for s in cfg["stage_order"]:
            matrix[f"{prefix}.{s}"] = statuses.get(s, "not_run")

    for leg_key, prefix in (("ours", "analyze.ours"),
                            ("ref", "analyze.ref")):
        leg = (analysis.get(leg_key) or {})
        for s in ANALYZE_STAGES:
            matrix[f"{prefix}.{s}"] = _analysis_stage_status(leg, s)
    return matrix


# ---------------------------------------------------------------------------
# first_blocking_class — ordered classifier (comparison.md)
# ---------------------------------------------------------------------------


def _hit(cls: str, leg, evidence: str) -> dict:
    assert cls in BLOCKING_CLASSES, cls
    return {"class": cls, "leg": leg, "evidence": (evidence or "")[:500]}


def _leg_input_failed(leg: dict, cfg: dict) -> str | None:
    """drt_input evidence or None: leg skipped, phase never ran, or an
    input-side stage (read_inputs + the leg's input markers) incomplete."""
    if leg.get("skip_reason"):
        return f"skipped.txt: {leg['skip_reason'][:200]}"
    if not leg.get("ran"):
        return ("no openroad_drt capture and no skipped.txt — the "
                "container phase did not run")
    statuses = leg.get("stage_statuses") or {}
    checks = ["read_inputs"] + list(cfg["input_markers"])
    bad = [s for s in checks if statuses.get(s) != "completed"]
    if bad:
        phases = leg.get("phases_completed") or []
        return (
            f"input stages incomplete: {bad}; phases_completed="
            f"{phases}; exit={leg.get('exit')}; see {leg.get('log_path')}"
        )
    return None


def _leg_run_failed(leg: dict, cfg: dict) -> str | None:
    """drt_run evidence or None: run-side stages incomplete, nonzero
    exit, or a DRT-FATAL line."""
    if leg.get("skip_reason") or not leg.get("ran"):
        return None
    statuses = leg.get("stage_statuses") or {}
    bad = [s for s in cfg["run_markers"] if statuses.get(s) != "completed"]
    fatal = leg.get("fatal") or []
    exit_code = leg.get("exit")
    if not bad and exit_code in (None, 0) and not fatal:
        return None
    phases = leg.get("phases_completed") or []
    parts = []
    if bad:
        parts.append(f"run stages incomplete: {bad}")
    if exit_code not in (None, 0):
        parts.append(f"openroad_drt exit={exit_code}")
    if fatal:
        parts.append(f"DRT-FATAL: {fatal[0][:160]}")
    parts.append(f"phases_completed={phases}; last marker vs first "
                 f"missing recorded in stage_statuses")
    tail = ""
    if leg.get("log_path"):
        tail = (log_tail(HERE / leg["log_path"]) or "")[:200]
    if tail:
        parts.append(f"log tail: {tail}")
    return "; ".join(parts)


def _analysis_failed(leg: dict) -> str | None:
    """analysis evidence or None: leg skipped, never ran, or failed
    before instance_census / nonzero exit / Tcl error."""
    if leg.get("skipped_reason"):
        return f"skipped.txt: {leg['skipped_reason'][:200]}"
    if not leg.get("ran"):
        return ("no openroad_analysis_{a,b} capture and no skipped.txt — "
                "the analyze phase did not run this leg")
    oa = leg.get("openroad_analysis") or {}
    exit_code = oa.get("exit_code")
    stages = leg.get("stages") or {}
    missing = [s for s in ANALYZE_STAGES
               if not (stages.get(s) or {}).get("completed")]
    chk = leg.get("check_placement") or {}
    tcl_err = chk.get("tcl_error")
    if exit_code in (None, 0) and not missing:
        return None
    parts = [f"openroad_analysis exit={exit_code}",
             f"last_completed_stage={leg.get('last_completed_stage')}"]
    if missing:
        parts.append(f"incomplete stages={missing}")
    if tcl_err:
        parts.append(f"CHECK_TCL_ERROR {tcl_err[:120]}")
    if oa.get("log_path"):
        tail = (log_tail(HERE / oa["log_path"]) or "")[:200]
        if tail:
            parts.append(f"log tail: {tail}")
    return "; ".join(parts)


def _output_parse_gaps(leg: dict) -> list:
    """Gaps that make a cleanly-run leg's metrics unparsable."""
    gaps = []
    scalars = leg.get("scalars") or {}
    for k in ("wcs_setup_placement", "lat_min_placement",
              "lat_max_placement", "sink_pins_placement",
              "wcs_setup_routed", "lat_min_routed",
              "lat_max_routed", "sink_pins_routed"):
        if scalars.get(k) is None:
            gaps.append(f"scalar {k} missing")
    for suffix in ("placement", "routed"):
        blk = leg.get(f"metrics_{suffix}") or {}
        skew = blk.get("clock_skew") or {}
        if skew.get("setup_table") is None or skew.get("hold_table") is None:
            gaps.append(f"{suffix} skew tables missing")
        wns = blk.get("wns_tns") or {}
        for k in ("wns_setup_ns", "tns_setup_ns",
                  "wns_hold_ns", "tns_hold_ns"):
            if wns.get(f"{k}_{suffix}") is None:
                gaps.append(f"{suffix} wns_tns {k} missing")
    cen = leg.get("census") or {}
    if cen.get("parse_status") not in ("ok", "partial"):
        gaps.append(f"census parse_status={cen.get('parse_status')}")
    elif cen.get("total") is None:
        gaps.append("census total missing")
    return gaps


def first_blocking_class(artifacts: dict, comparison) -> dict:
    """Ordered classifier — the first stage where a chain cannot
    continue, scanning in pipeline order (comparison.md)."""
    comp = comparison if isinstance(comparison, dict) else {}
    chains = comp.get("chains") or {}
    routing = comp.get("routing") or {}
    analysis = comp.get("analysis") or {}
    ours_stages = ((chains.get("ours") or {}).get("stages")) or {}
    an_ours = analysis.get("ours") or {}
    an_ref = analysis.get("ref") or {}
    leg_ours = routing.get("ours") or {}
    leg_ref = routing.get("ref") or {}

    # 1. artifact_acquisition.
    files = (artifacts or {}).get("files") or []
    if not files:
        return _hit("artifact_acquisition", "inputs",
                    "artifacts: artifacts.json missing or empty — the "
                    "artifacts phase did not run")
    decision = (artifacts or {}).get("decision")
    bad = [f for f in files if not f.get("match")]
    regen = (artifacts or {}).get("regen") or []
    regen_exits = {}
    regen_list = regen if isinstance(regen, list) else [regen]
    for r in regen_list:
        if isinstance(r, dict):
            regen_exits.update(r.get("exits") or {})
    regen_failed = any(v not in (None, 0) for v in regen_exits.values())
    if (decision not in ("reused", "regenerated") or bad
            or decision == "mismatch" or regen_failed):
        names = ", ".join(
            f"{f.get('logical_path', '?')}"
            f"(expected {str(f.get('expected_sha256'))[:12]}… "
            f"got {str(f.get('sha256'))[:12]}…)"
            for f in bad[:4]
        )
        return _hit(
            "artifact_acquisition", "inputs",
            f"artifacts: decision={decision}; mismatched/absent pinned "
            f"inputs: {names or 'none'}; "
            f"regen exits={regen_exits or 'n/a'}",
        )

    # 2. container_handoff — route-ours -> chain-ref -> analyze order.
    for phase, d in (("route-ours", RO_DIR), ("chain-ref", CR_DIR),
                     ("analyze", AN_DIR)):
        rex = reexec_block(d)
        if not rex.get("ran"):
            continue
        if rex.get("exit_code") not in (None, 0):
            return _hit(
                "container_handoff", "container",
                f"{phase}_reexec: container re-exec for {phase} failed "
                f"(exit {rex.get('exit_code')}); see "
                f"{rex.get('log_path')}",
            )
        # exit 0 but the body produced no openroad capture and no
        # skipped.txt — the handoff reached docker but the phase body
        # died before writing evidence.
        if phase == "analyze":
            produced = any(
                (leg_dir / f"openroad_analysis_{s}.exit").is_file()
                or (leg_dir / "skipped.txt").is_file()
                for leg_dir in (AN_OURS_DIR, AN_REF_DIR)
                for s in ("a", "b")
            )
        else:
            produced = ((d / "openroad_drt.exit").is_file()
                        or (d / "skipped.txt").is_file())
        if not produced:
            return _hit(
                "container_handoff", phase,
                f"{phase}_body: container re-exec for {phase} exited 0 "
                f"but produced no openroad capture and no skipped.txt; "
                f"see {rex.get('log_path')}",
            )

    # 3-5. ours chain stages, pipeline order.
    for stage, cls in (("place", "place"), ("cts", "cts"),
                       ("guide", "guide")):
        rec = ours_stages.get(stage) or {}
        if not rec.get("completed"):
            evid = (
                f"stage {stage}: ran={rec.get('ran')} "
                f"reason={rec.get('reason')} "
                f"exit_code={rec.get('exit_code')} "
                f"first_error={str(rec.get('first_error'))[:200]}"
            )
            if rec.get("failure_evidence"):
                evid += f"; failure_evidence={rec['failure_evidence'][:200]}"
            return _hit(cls, "ours", f"chain-ours.{stage}: {evid}")

    # 6. drt_input (ours).
    hit = _leg_input_failed(leg_ours, ROUTING_LEGS["ours"])
    if hit:
        return _hit("drt_input", "ours", f"route-ours: {hit}")

    # 7. drt_run (ours).
    hit = _leg_run_failed(leg_ours, ROUTING_LEGS["ours"])
    if hit:
        return _hit("drt_run", "ours", f"route-ours: {hit}")

    # 8. analysis (ours) — only when both routing legs produced DEFs.
    both_defs = all(
        (((routing.get(k) or {}).get("outputs") or {})
         .get("routed_def") or {}).get("sha256")
        for k in ("ours", "ref")
    )
    if both_defs:
        hit = _analysis_failed(an_ours)
        if hit:
            return _hit("analysis", "ours", f"analyze.ours: {hit}")

    # 9. drt_input (ref).
    hit = _leg_input_failed(leg_ref, ROUTING_LEGS["ref"])
    if hit:
        return _hit("drt_input", "ref", f"chain-ref: {hit}")

    # 10. drt_run (ref) — global_route failure maps here too.
    hit = _leg_run_failed(leg_ref, ROUTING_LEGS["ref"])
    if hit:
        return _hit("drt_run", "ref", f"chain-ref: {hit}")

    # 11. analysis (ref).
    hit = _analysis_failed(an_ref)
    if hit:
        return _hit("analysis", "ref", f"analyze.ref: {hit}")

    # 12. output_parse.
    if not comp:
        return _hit("output_parse", "compare",
                    "comparison.json: compare/comparison.json missing "
                    "or malformed")
    for name, leg in (("route-ours", leg_ours), ("chain-ref", leg_ref)):
        sub = leg.get("sub") or {}
        rd = sub.get("routed_def", "")
        if leg.get("ran") and leg.get("exit") == 0 \
                and not str(rd).startswith("ok"):
            return _hit(
                "output_parse", name,
                f"routed_def: {name} exited 0 but routed DEF unusable: "
                f"sub.routed_def={rd}",
            )
    for name, leg in (("analyze.ours", an_ours), ("analyze.ref", an_ref)):
        oa = leg.get("openroad_analysis") or {}
        if leg.get("ran") and oa.get("exit_code") == 0:
            gaps = _output_parse_gaps(leg)
            if gaps or leg.get("ok") is not True:
                return _hit(
                    "output_parse", name,
                    f"metric_extraction: {name} ran clean but metric "
                    f"extraction failed: "
                    f"{'; '.join(gaps[:6]) or 'ok flag false with no recorded gap'}",
                )

    # 13. none — requires every completion-matrix cell completed.
    matrix = comp.get("completion_matrix") or {}
    gaps = [f"{k}={v}" for k, v in matrix.items() if v != "completed"]
    if gaps:
        return _hit(
            "output_parse", "compare",
            "completion_matrix: classifier/census inconsistency: "
            "first_blocking_class reached none but matrix cells are "
            f"not all completed: {'; '.join(gaps[:8])}",
        )
    return _hit(
        "none", None,
        "comparison: every stage completed and parsed on both chains",
    )


# ---------------------------------------------------------------------------
# compare / census
# ---------------------------------------------------------------------------


def comparison_inputs() -> dict:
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
    artifacts = read_json(ARTIFACTS_JSON) or {}
    chains = {
        "ours": chains_ours(),
        "ref": chains_ref(),
    }
    via_meaning = via_names_meaning(TLEF)
    routing = build_routing(via_meaning)
    guides = build_guides()
    an_ours = build_analysis_leg("ours")
    an_ref = build_analysis_leg("ref")
    analysis = {
        "ours": an_ours,
        "ref": an_ref,
        "tcl_identical_modulo_def_path": tcl_identical_modulo_def_path(),
        "parasitics_commands": {
            "placement": ("set_wire_rc -layer Metal2; "
                          "estimate_parasitics -placement"),
            "routed": (
                "define_process_corner -ext_model_index 0 X; "
                "extract_parasitics -ext_model_file "
                "<pdk>/libs.tech/openlane/"
                "rules.openrcx.gf180mcuD.nom -lef_res; "
                "write_spef <leg>/gcd.routed.spef; "
                "read_spef <leg>/gcd.routed.spef"),
        },
    }
    metrics = {
        "placement_surface": build_surface_metrics(
            an_ours, an_ref, "placement"),
        "routed_surface": build_surface_metrics(
            an_ours, an_ref, "routed"),
    }
    skew_shift = build_skew_shift(an_ours, an_ref)
    completion_matrix = build_completion_matrix(chains, routing, analysis)

    payload = {
        "parse_status": "ok",
        "generated_at": iso_now(),
        "inputs": artifacts,
        "chains": chains,
        "routing": routing,
        "guides": guides,
        "analysis": analysis,
        "metrics": metrics,
        "skew_shift": skew_shift,
        "completion_matrix": completion_matrix,
        "first_blocking_class": None,  # filled below
        "notes": [
            "Symmetric comparison only where both chains produced the "
            "quantity; a missing side is null with its reason, never "
            "a fabricated value.",
            "deltas are ours - ref, signed; no percentages computed "
            "except where noted.",
            "signal_nets denominators differ per chain by construction "
            "(each leg's own post-CTS DEF); cross-leg net deltas are "
            "descriptive, not like-for-like.",
            "the reference chain's construction inputs are committed "
            "artifacts; only routing and analysis are freshly run.",
        ],
    }
    fbc = first_blocking_class(artifacts, payload)
    payload["first_blocking_class"] = fbc
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    print(f"first_blocking_class: {fbc['class']} ({fbc.get('leg')})")
    return 0


def _file_stamp(path: Path):
    if not path or not path.is_file():
        return {"path": rel_design(path) if path else None,
                "bytes": None, "sha256": None}
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def _openroad_versions() -> dict:
    """openroad.version.txt from the three container phases must
    agree; disagreement is recorded, never smoothed over."""
    seen = {}
    for name, path in (
        ("route-ours", RO_DIR / "openroad.version.txt"),
        ("chain-ref", CR_DIR / "openroad.version.txt"),
        ("analyze", AN_DIR / "openroad.version.txt"),
    ):
        if path.is_file():
            lines = read_text(path).splitlines()
            seen[name] = lines[0].strip() if lines else None
    uniq = sorted({v for v in seen.values() if v})
    return {
        "per_phase": seen,
        "version": uniq[0] if len(uniq) == 1 else None,
        "agree": (len(uniq) <= 1),
        "versions_found": uniq,
    }


def build_environment() -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    grus_version = (
        tool_version([str(GRUS), "--version"]) if GRUS.is_file() else None
    )
    _be, build = _chain_build()
    return {
        "python": platform.python_version(),
        "platform": host,
        "container_image": IMAGE,
        "container_image_pin": PIN,
        "openroad_version": _openroad_versions(),
        "pdk": {
            "root": str(PDK_HOST_ROOT),
            "variant": VARIANT,
            "lib": _file_stamp(LIB),
            "lef": _file_stamp(LEF),
            "tlef": _file_stamp(TLEF),
            "openrcx_rules": {
                **_file_stamp(RCX_RULES),
                "note": ("stamped, not hash-pinned — no committed "
                         "oracle covers it"),
            },
        },
        "grus_eda_version": grus_version,
        "grus_build": build,
    }


def _project_routing_leg(rec: dict) -> dict:
    """Compact per-leg census projection (census.md)."""
    if not isinstance(rec, dict):
        return {"ran": False, "parse_status": "missing"}
    vias = rec.get("vias") or {}
    ant = rec.get("antenna") or {}
    times = rec.get("times") or {}
    first = (ROUTING_LEGS.get(rec.get("leg")) or {}).get("first_phase")
    times_out = {
        f"{first}_s": times.get(f"{first}_s"),
        "detailed_route_s": times.get("detailed_route_s"),
        "check_antennas_s": times.get("check_antennas_s"),
        "total_route_s": times.get("total_route_s"),
    } if first else times
    pw = None
    if rec.get("buckets") is not None:
        pw = {
            "split_status": rec.get("phase_split_status"),
            "buckets": rec.get("buckets"),
            "excerpts": (rec.get("bucket_excerpts") or [])[:10],
        }
    elif rec.get("phase_split_status") not in (None, "not_run"):
        pw = {"split_status": rec.get("phase_split_status"),
              "buckets": None, "excerpts": []}

    def out_stamp(stamp):
        if not stamp:
            return None
        return {"bytes": stamp.get("bytes"), "sha256": stamp.get("sha256"),
                "path": stamp.get("path")}

    outputs = rec.get("outputs") or {}
    return {
        "ran": rec.get("ran"),
        "skip_reason": rec.get("skip_reason"),
        "tcl_path": rec.get("tcl_path"),
        "command": rec.get("command"),
        "exit": rec.get("exit"),
        "runtime_s": rec.get("runtime_s"),
        "openroad_version": rec.get("openroad_version"),
        "container_reexec": rec.get("container_reexec"),
        "times": times_out,
        "phases_completed": rec.get("phases_completed") or [],
        "stage_statuses": rec.get("stage_statuses") or {},
        "surface": rec.get("surface"),
        "antenna_probe": rec.get("antenna_probe"),
        "drc_violations": rec.get("drc_violations"),
        "antenna": {
            "net_violations": ant.get("net_violations"),
            "pin_violations": ant.get("pin_violations"),
            "violations": ant.get("violations"),
            "report_lines": ant.get("report_lines"),
        },
        "signal_nets": rec.get("signal_nets"),
        "def_units_dbu": rec.get("def_units_dbu"),
        "wirelength_um": rec.get("wirelength_um"),
        "vias": {
            "total": vias.get("total"),
            "per_via_name": vias.get("per_via_name"),
            "per_cut_layer": vias.get("per_cut_layer"),
            "def_viarule": vias.get("def_viarule"),
        },
        "outputs": {
            k: out_stamp(outputs.get(k)) for k in
            ("guide", "routed_def", "drc_report", "antenna_report")
        },
        "input_def": rec.get("input_def"),
        "guide_input": rec.get("guide_input"),
        "warning_error_census": rec.get("warning_error_census"),
        "phase_warnings": pw,
        "parse_status": rec.get("parse_status"),
        "sub": rec.get("sub"),
    }


def _project_analysis_leg(rec: dict) -> dict:
    if not isinstance(rec, dict):
        return {"ran": False, "parse_status": "missing"}
    stages = rec.get("stages") or {}
    return {
        "leg": rec.get("leg"),
        "ran": rec.get("ran"),
        "skipped_reason": rec.get("skipped_reason"),
        "staged_def": rec.get("staged_def"),
        "tcl": rec.get("tcl"),
        "openroad_analysis": rec.get("openroad_analysis"),
        "stages": stages,
        "last_completed_stage": rec.get("last_completed_stage"),
        "check_placement": rec.get("check_placement"),
        "metrics_placement": rec.get("metrics_placement"),
        "metrics_routed": rec.get("metrics_routed"),
        "parasitics": rec.get("parasitics"),
        "census": rec.get("census"),
        "clock_net": rec.get("clock_net"),
        "def_stats": rec.get("def_stats"),
        "scalars_present": rec.get("scalars_present"),
        "degraded": rec.get("degraded"),
        "ok": rec.get("ok"),
        "parse_status": rec.get("parse_status"),
    }


def _substitutions() -> list:
    """Copied verbatim from the committed quality-probe census (same
    flag surface, same PDK); falls back to the emitter constants."""
    q = read_json(QUALITY_CENSUS) or {}
    subs = q.get("substitutions")
    if isinstance(subs, list) and subs:
        return subs
    return quality.SUBSTITUTIONS


def build_warnings(chains: dict, routing: dict, analysis: dict,
                   comparison: dict) -> list:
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

    ours_stages = (chains.get("ours") or {}).get("stages") or {}
    for key in CHAIN_STAGE_KEYS:
        rec = ours_stages.get(key) or {}
        if rec.get("first_error"):
            add(f"chain-ours.{key}", f"first_error: {rec['first_error']}")
        if rec.get("failure_evidence"):
            add(f"chain-ours.{key}",
                f"failure: {rec['failure_class']} — "
                f"{rec['failure_evidence']}")
        for w in (rec.get("warnings") or [])[:3]:
            add(f"chain-ours.{key}", w)
    for leg_key, prefix in (("ours", "route-ours"),
                            ("ref", "chain-ref")):
        leg = (routing.get(leg_key) or {})
        for ex in (leg.get("bucket_excerpts") or [])[:6]:
            add(f"{prefix}:{ex.get('phase')}", ex.get("excerpt"))
        if leg.get("skip_reason"):
            add(prefix, f"skipped: {leg['skip_reason']}")
        if leg.get("ran") and leg.get("exit") not in (None, 0):
            tail = (log_tail(HERE / leg["log_path"])
                    if leg.get("log_path") else None)
            add(prefix, f"openroad_drt exit={leg.get('exit')}"
                       + (f"; log tail: {tail}" if tail else ""))
    for leg_key, prefix in (("ours", "analyze.ours"),
                            ("ref", "analyze.ref")):
        leg = (analysis.get(leg_key) or {})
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

    chains = comparison.get("chains") or {
        "ours": chains_ours(),
        "ref": chains_ref(),
    }
    routing = comparison.get("routing") or {}
    guides = comparison.get("guides") or {}
    analysis = comparison.get("analysis") or {}
    metrics = comparison.get("metrics") or {}
    skew_shift = comparison.get("skew_shift") or {}
    completion_matrix = comparison.get("completion_matrix") or {}

    fbc = comparison.get("first_blocking_class")
    if not isinstance(fbc, dict) or not fbc.get("class"):
        fbc = first_blocking_class(artifacts, comparison)

    # Consistency self-check (census.md): "none" requires every
    # completion-matrix cell completed — a gap here is a census bug.
    consistency_warnings = []
    if fbc.get("class") == "none" and completion_matrix:
        gaps = [k for k, v in completion_matrix.items()
                if v != "completed"]
        if gaps:
            consistency_warnings.append(
                "first_blocking_class=none but completion_matrix has "
                f"non-completed cells: {gaps[:8]} — downgraded to "
                "output_parse"
            )
            fbc = _hit(
                "output_parse", "compare",
                "completion_matrix: classifier/census inconsistency: "
                "class none with matrix gaps "
                f"{gaps[:8]}",
            )

    ours_completion = {}
    for key in CHAIN_STAGE_KEYS:
        ours_completion[key] = (
            (chains.get("ours") or {}).get("completion") or {}
        ).get(key) or {"status": "not_run", "reason": None}

    census = {
        "probe": "flow-integration-probe",
        "generated_at": iso_now(),
        "environment": build_environment(),
        "inputs": artifacts,
        "chains": {
            "ours": {
                "stages": (chains.get("ours") or {}).get("stages"),
                "completion": ours_completion,
                "composition_hashes": (
                    (chains.get("ours") or {})
                    .get("composition_hashes")
                ),
                "guide": (chains.get("ours") or {}).get("guide"),
            },
            "ref": chains.get("ref"),
        },
        "routing": {
            "ours": _project_routing_leg(routing.get("ours")),
            "ref": _project_routing_leg(routing.get("ref")),
            "comparison": (routing.get("comparison")),
        },
        "guides": guides,
        "analysis": {
            "ours": _project_analysis_leg(analysis.get("ours")),
            "ref": _project_analysis_leg(analysis.get("ref")),
            "tcl_identical_modulo_def_path": analysis.get(
                "tcl_identical_modulo_def_path"),
            "parasitics_commands": analysis.get("parasitics_commands"),
        },
        "comparison": {
            "completion_matrix": completion_matrix,
            "metrics": metrics,
            "skew_shift": skew_shift,
        },
        "substitutions": _substitutions(),
        "clock_cell_family": quality.clock_cell_family_census(),
        "first_blocking_class": fbc.get("class"),
        "blocking_evidence": fbc.get("evidence"),
        "blocking_leg": fbc.get("leg"),
        "warnings": (build_warnings(chains, routing, analysis, comparison)
                     + consistency_warnings),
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
    if cmd == "chain":
        return cmd_chain()
    if cmd == "compare" or cmd == "comparison":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
