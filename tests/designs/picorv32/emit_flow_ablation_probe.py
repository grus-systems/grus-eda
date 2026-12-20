#!/usr/bin/env python3
"""Flow-ablation probe for grus-eda on picorv32 (sky130) — measurement only.

Decomposes the wirelength/timing gap measured by the sibling
`pico-flow-integration-probe` (committed
`flow_integration_probe_census.json`) into per-stage main effects by
recombining grus-eda and OpenROAD stages on shared intermediate
artifacts. Three chains, all ending in OpenROAD `detailed_route` plus
the identical dual-parasitic-surface analysis Tcl:

  chain-refval      committed picorv32.cts.def -> detailed_placement ->
                    global_route -congestion_iterations 100 ->
                    detailed_route tail            [container]
                    (exact re-run of the sibling's chain-ref; its
                    legalized DEF is the shared joint)
  chain-guide-iso   chain-refval's legalized DEF -> grus-eda
                    `route --guide-out` -> read_guides + detailed_route
                    tail                              [host + container]
  chain-cts-iso     committed picorv32.placed.def -> grus-eda `cts`
                    (sky130 defaults) -> detailed_placement ->
                    global_route -> detailed_route tail
                                                          [host + container]

Decomposition: total = committed ours - ref (sibling census);
guide_effect = chain-guide-iso - chain-refval;
cts_effect = chain-cts-iso - chain-refval;
residual = total - guide_effect - cts_effect (placement + all
interaction terms, unmeasured — main effects only).

Stdlib only. Pure helpers are reused by importing the committed sibling
emitter (`emit_flow_integration_probe`), which itself imports the
gf180mcu emit_*_probe modules; every reused symbol is a pure function
bound either to this same directory or parameterized by its arguments.
Path-bound siblings helpers (leg tables, routing/analysis leg parsers,
classifier, projections) are reimplemented locally — the sibling module
is never modified.

Usage:
    emit_flow_ablation_probe.py artifacts
    emit_flow_ablation_probe.py cts-iso
    emit_flow_ablation_probe.py guide-iso
    emit_flow_ablation_probe.py compare|comparison
    emit_flow_ablation_probe.py census
"""

from __future__ import annotations

import json
import os
import platform
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import emit_flow_integration_probe as efi

# gf180 helper modules reachable through the sibling emitter's imports.
drt = efi.drt
cts = efi.cts
congestion = efi.congestion
placement = efi.placement
quality = efi.quality

RUNS = HERE / "runs"
DP = RUNS / "flow-ablation-probe"
ART_DIR = DP / "artifacts"
RV_DIR = DP / "chain-refval"
GI_DIR = DP / "chain-guide-iso"
GI_STAGE_DIR = GI_DIR / "guide"
RG_DIR = DP / "route-guide-iso"
CI_DIR = DP / "chain-cts-iso"
CI_STAGE_DIR = CI_DIR / "cts"
RC_DIR = DP / "route-cts-iso"
AN_DIR = DP / "analyze"
AN_LEGS = {
    "refval": {"dir": AN_DIR / "refval",
               "source": RV_DIR / "picorv32.drt.refval.def"},
    "guide_iso": {"dir": AN_DIR / "guide-iso",
                  "source": RG_DIR / "picorv32.drt.guiso.def"},
    "cts_iso": {"dir": AN_DIR / "cts-iso",
                "source": RC_DIR / "picorv32.drt.ctsiso.def"},
}
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "flow_ablation_probe_census.json"
SIBLING_CENSUS = HERE / "flow_integration_probe_census.json"
PROBE_NAME = "pico-flow-ablation-probe"
LEG_KEYS = ("refval", "guide_iso", "cts_iso")

# chain-refval artifacts (container leg)
RV_STAGED_DEF = RV_DIR / "picorv32.cts.def"
RV_LEGAL_DEF = RV_DIR / "picorv32.legalized.def"
RV_GUIDE = RV_DIR / "picorv32.refval.guide"
RV_ROUTED_DEF = RV_DIR / "picorv32.drt.refval.def"
RV_DRC = RV_DIR / "picorv32.drt.refval.drc.rpt"
RV_ANT = RV_DIR / "picorv32.antenna.refval.rpt"

# chain-guide-iso host stage (emit guide-iso)
GI_GUIDE = GI_STAGE_DIR / "picorv32.guiso.guide"
GI_ROUTE_JSON = GI_STAGE_DIR / "route.json"
GI_ROUTE_STDOUT = GI_STAGE_DIR / "route.stdout.log"
GI_ROUTE_STDERR = GI_STAGE_DIR / "route.stderr.log"

# route-guide-iso container leg
RG_STAGED_DEF = RG_DIR / "picorv32.legalized.def"
RG_ROUTED_DEF = RG_DIR / "picorv32.drt.guiso.def"
RG_DRC = RG_DIR / "picorv32.drt.guiso.drc.rpt"
RG_ANT = RG_DIR / "picorv32.antenna.guiso.rpt"

# chain-cts-iso host stage (emit cts-iso)
CI_CTS_DEF = CI_STAGE_DIR / "picorv32.cts.grus.def"
CI_CTS_REPORT = CI_STAGE_DIR / "picorv32.cts.grus.report.json"
CI_CTS_JSON = CI_STAGE_DIR / "cts.json"
CI_CTS_STDOUT = CI_STAGE_DIR / "cts.stdout.log"
CI_CTS_STDERR = CI_STAGE_DIR / "cts.stderr.log"

# route-cts-iso container leg
RC_STAGED_DEF = RC_DIR / "picorv32.cts.grus.def"
RC_LEGAL_DEF = RC_DIR / "picorv32.legalized.def"
RC_GUIDE = RC_DIR / "picorv32.ctsiso.guide"
RC_ROUTED_DEF = RC_DIR / "picorv32.drt.ctsiso.def"
RC_DRC = RC_DIR / "picorv32.drt.ctsiso.drc.rpt"
RC_ANT = RC_DIR / "picorv32.antenna.ctsiso.rpt"

# Pinned inputs / oracles — identical paths to the sibling probe.
IMAGE = efi.IMAGE
PDK_HOST_ROOT = efi.PDK_HOST_ROOT
SKY130_DIR = efi.SKY130_DIR
SC_DIR = efi.SC_DIR
LIB = efi.LIB
LEF = efi.LEF
TLEF = efi.TLEF
RCX_RULES = efi.RCX_RULES
CTS_SDC = efi.CTS_SDC
GUIDE_COMMITTED = efi.GUIDE_COMMITTED
REF_JSON = efi.REF_JSON
CTS_REF_JSON = efi.CTS_REF_JSON
DRT_OURS_REF_JSON = efi.DRT_OURS_REF_JSON
FLOORPLAN_DEF = efi.FLOORPLAN_DEF
PLACED_DEF = efi.PLACED_DEF
CTS_DEF_COMMITTED = efi.CTS_DEF_COMMITTED
CTS_OURS_REPORT = HERE / "picorv32.cts.ours.report.json"

GRUS = efi.GRUS
PROBE_TIMEOUT_S = efi.PROBE_TIMEOUT_S

# ---------------------------------------------------------------------------
# pure-helper aliases — every name below is a pure function imported from
# the committed sibling emitter (same directory binding, so rel_design &
# friends resolve identically).
# ---------------------------------------------------------------------------

iso_now = efi.iso_now
sha256_file = efi.sha256_file
read_json = efi.read_json
read_text = efi.read_text
logical_path = efi.logical_path
tool_version = efi.tool_version
rel_design = efi.rel_design
cap_exit = efi.cap_exit
reexec_block = efi.reexec_block
log_tail = efi.log_tail
_file_stamp = efi._file_stamp
file_stamp_public = efi.file_stamp_public
_dp_block_text = efi._dp_block_text
_container_to_host = efi._container_to_host
_classify_grus_failure = efi._classify_grus_failure
via_names_meaning_sky130 = efi.via_names_meaning_sky130
_parse_guide_file = efi._parse_guide_file
_guide_summary = efi._guide_summary
def_metrics_sky130 = efi.def_metrics_sky130
_oracle_json = efi._oracle_json
_def_counts_actual = efi._def_counts_actual
inum = efi.inum
fnum = efi.fnum
probe_warnings = efi.probe_warnings
first_error_with_stream = efi.first_error_with_stream
parse_check_placement = efi.parse_check_placement
parse_placement_analysis = efi.parse_placement_analysis
logical_argv = efi.logical_argv
parse_cts_stdout = efi.parse_cts_stdout
parse_load_phases = efi.parse_load_phases
parse_report_json = efi.parse_report_json
cts_first_error = efi.cts_first_error
parse_scalars = efi.parse_scalars
parse_census_file = efi.parse_census_file
parse_congestion_stdout = efi.parse_congestion_stdout
probe_completed = efi.probe_completed
compare_guides = efi.compare_guides
code_census = efi.code_census
bucket_excerpts = efi.bucket_excerpts
LOG_CODES = efi.LOG_CODES
resolve_vias = efi.resolve_vias
signal_nets_in_def = efi.signal_nets_in_def
DefParseError = efi.DefParseError
nonblank_lines = efi.nonblank_lines
RE_SKEW_TABLE = efi.RE_SKEW_TABLE
RE_ANALYZE_BEFORE = efi.RE_ANALYZE_BEFORE
RE_ANALYZE_TIME = efi.RE_ANALYZE_TIME
_check_block = efi._check_block
_def_units_or_none = efi._def_units_or_none
_input_stamp = efi._input_stamp
_input_stamp_public = efi._input_stamp_public
_output_stamp = efi._output_stamp
_build_block = efi._build_block
_not_ran_stage = efi._not_ran_stage
_stage_rec = efi._stage_rec
_run_grus = efi._run_grus
_staged_input_info = efi._staged_input_info
_leg_stage_statuses = efi._leg_stage_statuses
_leg_input_failed = efi._leg_input_failed
_leg_run_failed = efi._leg_run_failed
_analysis_failed = efi._analysis_failed
_output_parse_gaps = efi._output_parse_gaps
_scalars_typed = efi._scalars_typed
_skew_tables_by_surface = efi._skew_tables_by_surface
_surface_block = efi._surface_block
_staged_def_info_an = efi._staged_def_info_an
_surface_value = efi._surface_value
_wns_field = efi._wns_field
METRIC_KEYS = efi.METRIC_KEYS
ANALYZE_STAGES = efi.ANALYZE_STAGES
ANALYZE_A_STAGES = efi.ANALYZE_A_STAGES
ANALYZE_B_STAGES = efi.ANALYZE_B_STAGES

NOT_RUN = [
    "production_rust_changes",
    "parameter_or_algorithm_tuning",
    "existing_harness_or_census_modification (sibling probe + "
    "gf180 probes untouched)",
    "reference_artifact_regeneration (generate_ref.sh, "
    "generate_cts_ref.sh, generate_drt_ref.sh, "
    "generate_guide_ours_spef.sh never invoked)",
    "chain_ours_rerun (committed census numbers reused with "
    "provenance)",
    "interaction_term_chains (e.g. grus-place + reference-CTS)",
    "native_grus_eda_detailed_routing",
    "hold_repair",
    "timing_driven_steps",
    "multi_corner",
    "other_designs (aes/ibex/jpeg)",
    "multi_pdk",
    "opensta_invocation",
    "pdk_data_or_large_artifact_commits",
    "committing_routed_or_post_cts_def_artifacts",
    "spef_artifact_commits",
    "input_mutation",
    "extra_cli_flags",
    "other_probe_census_subcommands",
]

BLOCKING_CLASSES = {
    "none",
    "artifact_acquisition",
    "container_handoff",
    "detailed_placement",
    "global_route",
    "guide_iso",
    "cts_iso",
    "drt_input",
    "drt_run",
    "analysis",
    "output_parse",
}

DECOMP_CAVEAT = (
    "main_effects_only: interaction terms "
    "(placement×guide, placement×cts, guide×cts, higher order) "
    "are unmeasured; chain-refval is a re-measurement and may "
    "drift from the committed reference baseline — see drift."
)

DRIVING_BASELINE_NOTE = (
    "committed ours/ref values used for total terms and drift "
    "comparison — labeled committed_reference, never merged into "
    "this probe's measured fields"
)


# ---------------------------------------------------------------------------
# inputs / artifacts — sha256 oracle resolution from the committed sibling
# census, content checks vs the committed oracle JSONs, never regenerate
# ---------------------------------------------------------------------------


def _sibling_census() -> dict:
    data = read_json(SIBLING_CENSUS)
    return data if isinstance(data, dict) else {}


def _sibling_oracle_shas() -> tuple:
    """{key: sha256} from the committed sibling census inputs.files[],
    plus the census dict itself (drift/decomposition oracle)."""
    data = _sibling_census()
    files = ((data or {}).get("inputs") or {}).get("files") or []
    out = {}
    for f in files:
        k = f.get("key")
        s = f.get("sha256")
        if k and s:
            out[k] = s
    return out, data


def input_specs():
    """The pinned inputs (harness.md): 3 PDK files + stamped OpenRCX
    rules, the sibling census + three oracle JSONs (self-hash, no
    expected value), the committed post-CTS SDC and guide (sha256
    oracle + content check), the floorplan DEF (pinned, consumed by
    nothing), the placed DEF (grus-eda cts input), and the committed
    TritonCTS post-CTS DEF (chain-refval input)."""
    return [
        {"group": "pdk", "key": "sky130_fd_sc_hd__tt_025C_1v80.lib",
         "logical_path": logical_path(LIB), "host_path": LIB,
         "container_path": placement.container_path(LIB)},
        {"group": "pdk", "key": "sky130_fd_sc_hd.lef",
         "logical_path": logical_path(LEF), "host_path": LEF,
         "container_path": placement.container_path(LEF)},
        {"group": "pdk", "key": "sky130_fd_sc_hd__nom.tlef",
         "logical_path": logical_path(TLEF), "host_path": TLEF,
         "container_path": placement.container_path(TLEF)},
        {"group": "pdk_stamped",
         "key": "rules.openrcx.sky130A.nom.calibre",
         "logical_path": logical_path(RCX_RULES), "host_path": RCX_RULES,
         "container_path": placement.container_path(RCX_RULES)},
        {"group": "committed_oracle",
         "key": "flow_integration_probe_census.json",
         "logical_path": logical_path(SIBLING_CENSUS),
         "host_path": SIBLING_CENSUS,
         "container_path": placement.container_path(SIBLING_CENSUS)},
        {"group": "committed_oracle", "key": "picorv32.reference.json",
         "logical_path": logical_path(REF_JSON), "host_path": REF_JSON,
         "container_path": placement.container_path(REF_JSON)},
        {"group": "committed_oracle",
         "key": "picorv32.cts.reference.json",
         "logical_path": logical_path(CTS_REF_JSON),
         "host_path": CTS_REF_JSON,
         "container_path": placement.container_path(CTS_REF_JSON)},
        {"group": "committed_oracle",
         "key": "picorv32.drt.ours.reference.json",
         "logical_path": logical_path(DRT_OURS_REF_JSON),
         "host_path": DRT_OURS_REF_JSON,
         "container_path": placement.container_path(DRT_OURS_REF_JSON)},
        {"group": "committed", "key": "picorv32.cts.sdc",
         "logical_path": logical_path(CTS_SDC), "host_path": CTS_SDC,
         "container_path": placement.container_path(CTS_SDC),
         "sha_oracle": True},
        {"group": "committed", "key": "picorv32.guide",
         "logical_path": logical_path(GUIDE_COMMITTED),
         "host_path": GUIDE_COMMITTED,
         "container_path": placement.container_path(GUIDE_COMMITTED),
         "sha_oracle": True},
        {"group": "direct_input", "key": "picorv32.floorplan.def",
         "logical_path": logical_path(FLOORPLAN_DEF),
         "host_path": FLOORPLAN_DEF,
         "container_path": placement.container_path(FLOORPLAN_DEF),
         "sha_oracle": True},
        {"group": "cts_input", "key": "picorv32.placed.def",
         "logical_path": logical_path(PLACED_DEF),
         "host_path": PLACED_DEF,
         "container_path": placement.container_path(PLACED_DEF),
         "sha_oracle": True},
        {"group": "reference_def", "key": "picorv32.cts.def",
         "logical_path": logical_path(CTS_DEF_COMMITTED),
         "host_path": CTS_DEF_COMMITTED,
         "container_path": placement.container_path(CTS_DEF_COMMITTED),
         "sha_oracle": True},
    ]


def content_check(spec: dict, oracle_shas: dict):
    """Content/oracle-backed check for one input spec.

    Returns (sha256_oracle, content, match):
      sha256_oracle — {"expected","match","reason"?} for sha_oracle specs
                      resolved from the committed sibling census, or
                      None when the spec is stamped-only.
      content      — {"expected","actual","match"} or None.
      match        — overall bool|None (None = stamped only).
    """
    group = spec["group"]
    key = spec["key"]
    path = spec["host_path"]
    present = path.is_file()

    sha_oracle = None
    if spec.get("sha_oracle"):
        expected = oracle_shas.get(key)
        actual = sha256_file(path) if present else None
        if expected is None:
            sha_oracle = {"expected": None, "match": False,
                          "reason": "oracle_missing — no sha256 entry "
                                    "for this key in the committed "
                                    "sibling census inputs.files[]"}
        else:
            sha_oracle = {
                "expected": expected,
                "match": (actual == expected) if actual else False,
                "oracle_source": "flow_integration_probe_census.json "
                                 "inputs.files[].sha256",
            }

    content = None
    if group == "committed" and key == "picorv32.guide":
        oracle = (_oracle_json(DRT_OURS_REF_JSON).get("guide") or {})
        sha16 = oracle.get("sha256_16")
        nbytes = oracle.get("size_bytes")
        actual = None
        if present:
            actual = {
                "sha256_16": sha256_file(path)[:16],
                "bytes": path.stat().st_size,
            }
        expected = {"sha256_16": sha16, "bytes": nbytes}
        c_match = (
            actual is not None and sha16 is not None
            and actual["sha256_16"] == sha16
            and (nbytes is None or actual["bytes"] == nbytes)
        )
        content = {"expected": expected, "actual": actual,
                   "match": c_match}
    elif group in ("direct_input", "cts_input"):
        oracle = _oracle_json(REF_JSON)
        field_map = {
            "components": "instances",
            "nets": "signal_nets",
            "special_nets": "special_nets",
            "pins": "bterms_total",
        }
        actual = _def_counts_actual(path)
        expected = {k: oracle.get(v) for k, v in field_map.items()}
        if actual is None:
            c_match = False
        else:
            c_match = all(
                expected[k] is None or actual.get(k) == expected[k]
                for k in field_map
            )
        content = {"expected": expected, "actual": actual,
                   "match": c_match}
    elif group == "reference_def":
        oracle = _oracle_json(CTS_REF_JSON)
        field_map = {
            "components": "def_components",
            "nets": "def_signal_nets",
        }
        actual = _def_counts_actual(path)
        expected = {k: oracle.get(v) for k, v in field_map.items()}
        if actual is None:
            c_match = False
        else:
            c_match = all(
                expected[k] is None or actual.get(k) == expected[k]
                for k in field_map
            )
        content = {"expected": expected, "actual": actual,
                   "match": c_match}

    checks = []
    if sha_oracle is not None:
        checks.append(sha_oracle["match"])
    if content is not None:
        checks.append(content["match"])
    match = all(checks) if checks else None
    return sha_oracle, content, match


def measure_inputs(oracle_shas: dict) -> list:
    records = []
    for spec in input_specs():
        sha_oracle, content, match = content_check(spec, oracle_shas)
        path = spec["host_path"]
        present = path.is_file()
        records.append({
            "group": spec["group"],
            "key": spec["key"],
            "logical_path": spec["logical_path"],
            "host_path": str(path),
            "container_path": spec.get("container_path"),
            "present": present,
            "bytes": path.stat().st_size if present else None,
            "sha256": sha256_file(path) if present else None,
            "sha256_oracle": sha_oracle,
            "content": content,
            "match": match,
        })
    return records


def artifacts_verdict(records: list) -> str:
    if any(not r["present"] for r in records):
        return "missing"
    if any(r["match"] is False for r in records):
        return "mismatch"
    return "ok"


def cmd_artifacts() -> int:
    ART_DIR.mkdir(parents=True, exist_ok=True)
    oracle_shas, _sib = _sibling_oracle_shas()
    records = measure_inputs(oracle_shas)
    verdict = artifacts_verdict(records)
    payload = {
        "verdict": verdict,
        "generated_at": iso_now(),
        "files": records,
    }
    tmp = ART_DIR / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    print(verdict)
    return 0 if verdict == "ok" else 1


def artifacts_verdict_now() -> str:
    """Read the pinned verdict without re-hashing (shell-side gate)."""
    data = read_json(ARTIFACTS_JSON)
    if not isinstance(data, dict):
        return "missing"
    return str(data.get("verdict") or "missing")


def host_inputs_reason() -> str | None:
    """Guard for the host stages: the artifacts verdict must be ok and
    every pinned input must still exist on disk."""
    if artifacts_verdict_now() != "ok":
        return ("artifacts verdict != ok — run "
                "flow_ablation_probe.sh artifacts first")
    missing = [
        spec["logical_path"] for spec in input_specs()
        if not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


# ---------------------------------------------------------------------------
# host stages — emit cts-iso / emit guide-iso (grus-eda on the host)
# ---------------------------------------------------------------------------


def _stage_build(dirpath: Path) -> tuple:
    """cargo-build capture written by the shell phase into dirpath."""
    be_s = read_text(dirpath / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    return build_exit, _build_block(build_exit, dirpath / "cargo-build.log")


def _guide_build() -> tuple:
    return _stage_build(GI_DIR)


def _cts_build() -> tuple:
    return _stage_build(CI_DIR)


def _host_stage_record(path: Path, stage: str, build: dict) -> dict:
    rec = read_json(path)
    if isinstance(rec, dict):
        out = dict(rec)
    else:
        out = _not_ran_stage(stage, "record_missing", build)
    out.setdefault("record_path", rel_design(path))
    out.setdefault("build", build)
    return out


def _run_cts_iso(build: dict) -> dict:
    """grus-eda cts on the committed reference placement — the
    generate_cts_ours.sh picorv32 invocation verbatim, zero flag
    overrides."""
    CI_STAGE_DIR.mkdir(parents=True, exist_ok=True)
    for p in (CI_CTS_JSON, CI_CTS_DEF, CI_CTS_REPORT,
              CI_CTS_STDOUT, CI_CTS_STDERR):
        p.unlink(missing_ok=True)
    rec = _not_ran_stage("cts", "not_run", build)
    rec["record_path"] = rel_design(CI_CTS_JSON)
    if build.get("status") != "ok":
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed"
        )
        CI_CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not GRUS.is_file():
        rec["reason"] = f"binary_missing ({GRUS})"
        CI_CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = host_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        CI_CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not PLACED_DEF.is_file():
        rec["reason"] = "input_def_missing"
        rec["first_error"] = f"committed input absent: {PLACED_DEF}"
        rec["first_error_source"] = "guard"
        CI_CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "cts",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--lib", str(LIB),
        "--def", str(PLACED_DEF),
        "--sdc", str(CTS_SDC),
        "--def-out", str(CI_CTS_DEF),
        "--report", str(CI_CTS_REPORT),
    ]
    inputs = [
        _input_stamp("def", PLACED_DEF),
        _input_stamp("sdc", CTS_SDC),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
        _input_stamp("lib", LIB),
    ]
    rec = _stage_rec(
        "cts", logical_argv(args), inputs,
        {"out_def": {"present": False, "path": None, "bytes": None,
                     "sha256": None},
         "report": {"present": False, "path": None, "bytes": None,
                    "sha256": None}},
        rel_design(CI_CTS_JSON),
    )
    rec["logs"] = {"stdout": rel_design(CI_CTS_STDOUT),
                   "stderr": rel_design(CI_CTS_STDERR)}
    rec["load_phases"] = {
        "observed": False, "phases": {},
        "expected": cts.CTS_PHASES, "missing": cts.CTS_PHASES,
    }

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, CI_CTS_STDOUT, CI_CTS_STDERR,
        env_extra={"GRUS_PHASE_TIMING": "1"})
    rec["exit_code"] = rc
    rec["runtime_ms"] = runtime_ms
    rec["timed_out"] = timed_out

    rec["metrics"] = {"cts_line": parse_cts_stdout(out_text)}
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["load_phases"] = parse_load_phases(err_text)
    rec["warnings"] = probe_warnings(err_text)

    rep = parse_report_json(CI_CTS_REPORT)
    rec["metrics"]["report"] = rep.get("report")
    rec["metrics"]["report_parse_status"] = rep.get("parse_status")
    if rep.get("fields") is not None:
        rec["metrics"]["report_fields"] = rep["fields"]

    failed = timed_out or rc != 0
    if failed:
        rec["first_error"], rec["first_error_source"] = cts_first_error(
            err_text, out_text, timed_out, rc
        )
        cls, evidence = _classify_grus_failure(rec)
        if cls is not None:
            rec["failure_class"] = cls
            rec["failure_evidence"] = evidence

    rec["outputs"]["out_def"] = _output_stamp(CI_CTS_DEF)
    rec["outputs"]["report"] = _output_stamp(CI_CTS_REPORT)
    rec["out_def"] = dict(rec["outputs"]["out_def"])
    rec["report"] = dict(rec["outputs"]["report"])

    cts_line_ok = (rec["metrics"]["cts_line"] or {}).get(
        "parse_status") == "ok"
    report_ok = rec["metrics"].get("report_parse_status") == "ok"
    rec["completed"] = bool(
        rc == 0 and not timed_out and rec["out_def"]["present"]
        and cts_line_ok and report_ok
    )
    CI_CTS_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"cts-iso: exit={rc} {runtime_ms}ms completed={rec['completed']}")
    return rec


def cmd_cts_iso() -> int:
    _be, build = _cts_build()
    _run_cts_iso(build)
    return 0


def _run_guide_iso(build: dict) -> dict:
    """grus-eda route --guide-out on chain-refval's legalized post-CTS
    DEF — zero flag overrides; GCellGrid::build defaults are the
    measuring stick identical to global_route's layer adjustments."""
    GI_STAGE_DIR.mkdir(parents=True, exist_ok=True)
    for p in (GI_ROUTE_JSON, GI_GUIDE, GI_ROUTE_STDOUT, GI_ROUTE_STDERR):
        p.unlink(missing_ok=True)
    rec = _not_ran_stage("guide", "not_run", build)
    rec["record_path"] = rel_design(GI_ROUTE_JSON)
    if build.get("status") != "ok":
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed"
        )
        GI_ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not GRUS.is_file():
        rec["reason"] = f"binary_missing ({GRUS})"
        GI_ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = host_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        GI_ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not RV_LEGAL_DEF.is_file():
        rec["reason"] = "upstream_refval_legalized_def_missing"
        rec["first_error"] = (
            f"chain-refval produced no legalized DEF at {RV_LEGAL_DEF} "
            "— the shared joint does not exist; see "
            "chain-refval/openroad_drt.*"
        )
        rec["first_error_source"] = "guard"
        GI_ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "route",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(RV_LEGAL_DEF),
        "--guide-out", str(GI_GUIDE),
    ]
    inputs = [
        _input_stamp("def", RV_LEGAL_DEF),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
    ]
    rec = _stage_rec(
        "guide", logical_argv(args), inputs,
        {"out_guide": {"present": False, "path": None, "bytes": None,
                       "sha256": None}},
        rel_design(GI_ROUTE_JSON),
    )
    rec["logs"] = {"stdout": rel_design(GI_ROUTE_STDOUT),
                   "stderr": rel_design(GI_ROUTE_STDERR)}

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, GI_ROUTE_STDOUT, GI_ROUTE_STDERR)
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

    rec["outputs"]["out_guide"] = _output_stamp(GI_GUIDE)
    rec["out_guide"] = dict(rec["outputs"]["out_guide"])
    rec["completed"] = probe_completed("route", rec)
    GI_ROUTE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"guide-iso: exit={rc} {runtime_ms}ms completed={rec['completed']}")
    return rec


def cmd_guide_iso() -> int:
    _be, build = _guide_build()
    _run_guide_iso(build)
    return 0


# ---------------------------------------------------------------------------
# routing legs — chain-refval (DP+GR+DRT), route-guide-iso (read_guides+DRT),
# route-cts-iso (DP+GR+DRT). parse_routing_leg is the sibling's adapted to
# this probe's leg table (three legs, per-leg legal-DEF names).
# ---------------------------------------------------------------------------

ROUTING_LEGS = {
    "refval": {
        "dir": RV_DIR,
        "drt_variant": "baseline",
        "first_phase": "global_route",
        "stage_order": ["read_inputs", "detailed_placement",
                        "global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["global_route", "detailed_route",
                          "check_antennas"],
        "input_markers": ["global_route"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "chain_refval.tcl",
        "def_out_name": "picorv32.drt.refval.def",
        "drc_name": "picorv32.drt.refval.drc.rpt",
        "antenna_name": "picorv32.antenna.refval.rpt",
        "staged_def_name": "picorv32.cts.def",
        "input_def_src": CTS_DEF_COMMITTED,
        "input_def_role": ("committed picorv32.cts.def — TritonCTS "
                           "post-CTS (byte-copy staged as "
                           "picorv32.cts.def)"),
        "guide_src": RV_GUIDE,
        "guide_role": "output",
        "legal_def_name": "picorv32.legalized.def",
    },
    "guide_iso": {
        "dir": RG_DIR,
        "drt_variant": "delegated",
        "first_phase": "read_guides",
        "stage_order": ["read_inputs", "read_guides", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["read_guides", "detailed_route",
                          "check_antennas"],
        "input_markers": ["read_guides"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "route_guiso.tcl",
        "def_out_name": "picorv32.drt.guiso.def",
        "drc_name": "picorv32.drt.guiso.drc.rpt",
        "antenna_name": "picorv32.antenna.guiso.rpt",
        "staged_def_name": "picorv32.legalized.def",
        "input_def_src": RV_LEGAL_DEF,
        "input_def_role": ("chain-refval detailed_placement legalized "
                           "DEF — the shared joint (byte-copy staged "
                           "as picorv32.legalized.def)"),
        "guide_src": GI_GUIDE,
        "guide_role": "input",
    },
    "cts_iso": {
        "dir": RC_DIR,
        "drt_variant": "baseline",
        "first_phase": "global_route",
        "stage_order": ["read_inputs", "detailed_placement",
                        "global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["global_route", "detailed_route",
                          "check_antennas"],
        "input_markers": ["global_route"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "route_ctsiso.tcl",
        "def_out_name": "picorv32.drt.ctsiso.def",
        "drc_name": "picorv32.drt.ctsiso.drc.rpt",
        "antenna_name": "picorv32.antenna.ctsiso.rpt",
        "staged_def_name": "picorv32.cts.grus.def",
        "input_def_src": CI_CTS_DEF,
        "input_def_role": ("emit cts-iso grus-eda CTS output DEF "
                           "(byte-copy staged as picorv32.cts.grus.def)"),
        "guide_src": RC_GUIDE,
        "guide_role": "output",
        "legal_def_name": "picorv32.legalized.def",
    },
}


def parse_routing_leg(leg: str, via_meaning: dict) -> dict:
    """One routing-leg record — emit_flow_integration_probe.
    parse_routing_leg adapted to this probe's leg table: three legs,
    per-leg legal-DEF names, dp_markers on every leg that runs
    detailed_placement (not just the reference leg)."""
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
        "guide": cfg["guide_src"] if cfg["guide_role"] == "output" else None,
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
        "guide_produced": None,
        "legalized_def": None,
        "dp_markers": None,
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

    # Guide evidence: guide_iso consumes the chain-guide-iso host-stage
    # guide (input); refval/cts_iso produce their GR guide in the same
    # process — recorded as guide_produced, never guide_input.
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
        rec["guide_produced"] = file_stamp_public(paths["guide"])
        rec["outputs"]["guide"] = rec["guide_produced"]

    if cfg.get("legal_def_name"):
        rec["legalized_def"] = file_stamp_public(
            d / cfg["legal_def_name"])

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
    if "detailed_placement" in cfg["stage_order"]:
        rec["dp_markers"] = {
            "begin": "DP_BEGIN" in cap["log_text"],
            "end": "DP_END" in cap["log_text"],
        }

    drc_lines = nonblank_lines(paths["drc"])
    rec["drc_violations"] = drc_lines
    rec["drc_report"] = _file_stamp(paths["drc"])
    if rec["drc_report"] is not None:
        rec["drc_report"]["nonblank_lines"] = drc_lines

    ant_lines = nonblank_lines(paths["antenna"])
    rec["antenna"]["report_lines"] = ant_lines
    rec["antenna"]["report"] = _file_stamp(paths["antenna"])
    if rec["antenna"]["report"] is not None:
        rec["antenna"]["report"]["nonblank_lines"] = ant_lines

    rec["outputs"]["routed_def"] = _file_stamp(paths["def"])
    rec["outputs"]["drc_report"] = rec["drc_report"]
    rec["outputs"]["antenna_report"] = rec["antenna"]["report"]

    # Per-leg input-DEF signal-net denominator — the three chains have
    # different post-CTS netlists; recorded per leg, never merged.
    rec["signal_nets"]["in_def"] = (
        signal_nets_in_def(paths["staged_def"])
        if paths["staged_def"].is_file() else None
    )

    def_ok = False
    def_err = None
    if paths["def"].is_file():
        try:
            metrics = def_metrics_sky130(paths["def"])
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
    if cfg.get("legal_def_name"):
        sub["legalized_def"] = (
            "ok" if (rec["legalized_def"] or {}).get("sha256")
            else "missing"
        )
    if cfg["guide_role"] == "input":
        sub["guide_input"] = (
            "ok" if (rec["guide_input"] or {}).get("present")
            else "missing"
        )
    else:
        sub["guide_output"] = (
            "ok" if (rec["guide_produced"] or {}).get("sha256")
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


def build_routing(via_meaning: dict) -> dict:
    legs = {
        leg: parse_routing_leg(leg, via_meaning) for leg in ROUTING_LEGS
    }
    rv, gi, ci = legs["refval"], legs["guide_iso"], legs["cts_iso"]

    def sub3(get):
        a, b, c = get(rv), get(gi), get(ci)
        return {
            "refval": a,
            "guide_iso": b,
            "cts_iso": c,
            "guide_effect": (
                b - a if (a is not None and b is not None) else None),
            "cts_effect": (
                c - a if (a is not None and c is not None) else None),
        }

    def via_layer_count(leg_rec: dict, layer: str):
        vias = leg_rec.get("vias") or {}
        if vias.get("total") is None:
            return None
        return (vias.get("per_cut_layer") or {}).get(layer, 0)

    via_layers = sorted(
        set().union(*[
            set(((legs[k].get("vias") or {}).get("per_cut_layer")) or {})
            for k in LEG_KEYS
        ])
    )
    vias_per_cut_layer = {}
    for layer in via_layers:
        vals = {k: via_layer_count(legs[k], layer) for k in LEG_KEYS}
        vias_per_cut_layer[layer] = {
            **vals,
            "guide_effect": (
                vals["guide_iso"] - vals["refval"]
                if vals["guide_iso"] is not None
                and vals["refval"] is not None else None),
            "cts_effect": (
                vals["cts_iso"] - vals["refval"]
                if vals["cts_iso"] is not None
                and vals["refval"] is not None else None),
        }

    wl = {k: legs[k].get("wirelength_um") for k in LEG_KEYS}
    rt = {k: (legs[k].get("times") or {}).get("total_route_s")
          for k in LEG_KEYS}
    comparison = {
        "runtime_s": {
            **rt,
            "guide_effect": (
                rt["guide_iso"] - rt["refval"]
                if rt["guide_iso"] is not None
                and rt["refval"] is not None else None),
            "cts_effect": (
                rt["cts_iso"] - rt["refval"]
                if rt["cts_iso"] is not None
                and rt["refval"] is not None else None),
        },
        "wirelength_um": {
            **{k: (round(wl[k], 3) if wl[k] is not None else None)
               for k in LEG_KEYS},
            "guide_effect": (
                round(wl["guide_iso"] - wl["refval"], 3)
                if wl["guide_iso"] is not None
                and wl["refval"] is not None else None),
            "cts_effect": (
                round(wl["cts_iso"] - wl["refval"], 3)
                if wl["cts_iso"] is not None
                and wl["refval"] is not None else None),
        },
        "vias_total": sub3(lambda v: (v.get("vias") or {}).get("total")),
        "vias_per_cut_layer": vias_per_cut_layer,
        "vias_per_cut_layer_note": (
            "a null per-layer count means that leg produced no parsed "
            "routed-DEF via census (routing.<leg>.vias.total is null); "
            "0 is a genuine count only when the leg's census exists"
        ),
        "drc_violations": sub3(lambda v: v.get("drc_violations")),
        "antenna_violations": sub3(
            lambda v: (v.get("antenna") or {}).get("violations")),
        "signal_nets": {
            k: legs[k].get("signal_nets") for k in LEG_KEYS
        } | {
            "note": (
                "in_def denominators differ by construction (each leg's "
                "own post-CTS DEF); routed/unrouted recorded per leg, "
                "the cross-leg delta is descriptive, not like-for-like"
            ),
        },
    }
    return {
        "refval": rv,
        "guide_iso": gi,
        "cts_iso": ci,
        "comparison": comparison,
        "via_names_meaning": via_meaning,
    }


# ---------------------------------------------------------------------------
# guides census — refval GR guide vs guide-iso grus guide vs committed guide
# ---------------------------------------------------------------------------


def build_guides() -> dict:
    rv_parsed = _parse_guide_file(RV_GUIDE)
    gi_parsed = _parse_guide_file(GI_GUIDE)
    committed_parsed = _parse_guide_file(GUIDE_COMMITTED)
    oracle = (_oracle_json(DRT_OURS_REF_JSON).get("guide") or {})

    committed_summary = _guide_summary(committed_parsed)
    committed_summary["label"] = "committed_reference"
    committed_summary["oracle"] = {
        "source": "picorv32.drt.ours.reference.json",
        "sha256_16": oracle.get("sha256_16"),
        "size_bytes": oracle.get("size_bytes"),
        "note": (
            "committed guide produced on the PRE-CTS placed.def — a "
            "different design state than any probe chain; census "
            "context only, never a like-for-like delta"
        ),
    }
    return {
        "refval": _guide_summary(rv_parsed),
        "guide_iso": _guide_summary(gi_parsed),
        "committed_reference": committed_summary,
        "comparison": {
            "refval_vs_guide_iso": compare_guides(rv_parsed, gi_parsed),
            "refval_vs_committed_reference": compare_guides(
                committed_parsed, rv_parsed),
            "guide_iso_vs_committed_reference": compare_guides(
                committed_parsed, gi_parsed),
        },
    }


# ---------------------------------------------------------------------------
# displacement — DP_BEGIN/DP_END Placement Analysis blocks inside the
# chain-refval and route-cts-iso openroad_drt logs; guide_iso is null
# by construction (no DP stage — it shares chain-refval's legalized
# input, which is the experiment).
# ---------------------------------------------------------------------------


def _leg_dp_record(dirpath: Path, legal_def: Path) -> dict:
    """The refval/cts_iso legs' displacement census — the
    DP_BEGIN/DP_END block inside the leg's single openroad_drt.log
    (generalized sibling _ref_displacement_record)."""
    cap = cap_exit(dirpath, "openroad_drt")
    rec = {
        "ran": cap["exit_present"],
        "reason": None if cap["exit_present"] else "record_missing",
        "completed": None,
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
        "dp_markers": {
            "begin": "DP_BEGIN" in cap["log_text"],
            "end": "DP_END" in cap["log_text"],
        } if cap["exit_present"] else {"begin": False, "end": False},
        "displacement": {"parse_status": "unavailable"},
        "check_placement": {
            "violations": None, "parse_status": "unavailable",
            "tcl_rc": None, "tcl_error": None,
        },
        "legalized_def": _file_stamp(legal_def),
        "input_def": None,
    }
    if not cap["exit_present"]:
        return rec
    log_text = cap["log_text"]
    times_ms = dict(re.findall(r"^DRT-TIME (\S+) (\d+)\s*$", log_text, re.M))
    rec["detailed_placement_ms"] = inum(times_ms.get("detailed_placement_ms"))
    block = _dp_block_text(log_text)
    fields, status = placement.parse_placement_analysis(block or log_text)
    rec["displacement"] = {
        **fields,
        "parse_status": status,
        "log_excerpt": (block.strip()[:2048] or None),
    }
    chk = parse_check_placement(log_text, cap["exit_code"])
    m_rc = re.search(r"^CHECK_TCL_RC (-?\d+)\s*$", log_text, re.M)
    m_err = re.search(r"^CHECK_TCL_ERROR (.*)$", log_text, re.M)
    rec["check_placement"].update({
        "violations": chk.get("violations"),
        "parse_status": chk.get("parse_status"),
        "tcl_rc": inum(m_rc.group(1)) if m_rc else None,
        "tcl_error": m_err.group(1).strip()[:300] if m_err else None,
    })
    rec["completed"] = bool(
        cap["exit_code"] == 0 and rec["dp_markers"]["end"]
        and legal_def.is_file()
    )
    return rec


def build_displacement(sib: dict) -> dict:
    sib_disp = (sib.get("displacement") or {})
    return {
        "refval": _leg_dp_record(RV_DIR, RV_LEGAL_DEF),
        "cts_iso": _leg_dp_record(RC_DIR, RC_LEGAL_DEF),
        # census.md: guide_iso = null + reason — the leg has no
        # detailed_placement stage by design (it shares chain-refval's
        # legalized input; that sharing is the experiment).
        "guide_iso": None,
        "guide_iso_reason": ("no detailed_placement stage; shares "
                             "chain-refval legalized input"),
        # Committed-census context (chains.md Q3): displacement.ours
        # was all-zeros on the grus placement — the expectation for
        # displacement.cts_iso is recorded here, labeled, never a
        # like-for-like delta.
        "committed_reference": {
            "source": "flow_integration_probe_census.json",
            "ours": (sib_disp.get("ours") or {}).get("displacement"),
            "ref": (sib_disp.get("ref") or {}).get("displacement"),
            "note": (
                "committed chain-ours displacement was all zeros on "
                "the grus placement; displacement.cts_iso vs "
                "displacement.refval is the spec-required Q3 "
                "comparison — a nonzero cts_iso result is a finding, "
                "not a failure"
            ),
        },
    }


# ---------------------------------------------------------------------------
# cts comparison — cts-iso grus report.json vs picorv32.cts.reference.json
# (descriptive) + the same-input prior measurement context
# ---------------------------------------------------------------------------

_CTS_MISSING_REASON = (
    "grus-eda cts emits no skew/latency surface — the report JSON and "
    "CTS: stdout line carry tree shape only; post-CTS STA is not a "
    "probe phase"
)


def _three_way(ours_v, ref_v):
    return {
        "ours": ours_v,
        "ref": ref_v,
        "delta": (
            ours_v - ref_v
            if ours_v is not None and ref_v is not None else None
        ),
    }


def _master_map(ours_map: dict, ref_map: dict) -> dict:
    """Per-master {ours, ref, delta} over the union of keys; masters
    present on one side only stay visible with a null side."""
    out = {}
    for name in sorted(set(ours_map or {}) | set(ref_map or {})):
        o = (ours_map or {}).get(name)
        r = (ref_map or {}).get(name)
        out[name] = {
            "ours": o, "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
        }
    return out


def build_cts_comparison() -> dict:
    cts_rec = read_json(CI_CTS_JSON)
    cts_rec = cts_rec if isinstance(cts_rec, dict) else {}
    report = ((cts_rec.get("metrics") or {}).get("report") or {})
    ref = _oracle_json(CTS_REF_JSON)

    ours_latency_spread = None
    ref_latency_spread = None
    lat_min_r = ref.get("latency_min_ns")
    lat_max_r = ref.get("latency_max_ns")
    if lat_min_r is not None and lat_max_r is not None:
        ref_latency_spread = round((lat_max_r - lat_min_r) * 1000.0, 3)

    tree_buffers = _master_map(report.get("tree_buffers"),
                               ref.get("tree_buffers"))
    dummy_loads = _master_map(report.get("dummy_loads"),
                              ref.get("dummy_loads"))
    only_ours_tb = sorted(
        set((report.get("tree_buffers") or {}))
        - set((ref.get("tree_buffers") or {})))
    only_ref_tb = sorted(
        set((ref.get("tree_buffers") or {}))
        - set((report.get("tree_buffers") or {})))
    only_ours_dl = sorted(
        set((report.get("dummy_loads") or {}))
        - set((ref.get("dummy_loads") or {})))
    only_ref_dl = sorted(
        set((ref.get("dummy_loads") or {}))
        - set((report.get("dummy_loads") or {})))

    def field(name, ref_key=None):
        rk = ref_key or name
        ours_v = report.get(name)
        ref_v = ref.get(rk)
        out = _three_way(ours_v, ref_v)
        if ours_v is None and ref_v is not None:
            out["reason"] = _CTS_MISSING_REASON
        return out

    # Same-input prior measurement: generate_cts_ours.sh picorv32 ran
    # the identical grus-eda cts invocation on the identical
    # picorv32.placed.def — a drift oracle for determinism, labeled
    # context, never this probe's output.
    prior = read_json(CTS_OURS_REPORT)
    if isinstance(prior, dict):
        prior_same_input = {
            "path": "picorv32.cts.ours.report.json",
            "generated_by": ("tests/designs/generate_cts_ours.sh "
                             "picorv32 — identical invocation on the "
                             "identical picorv32.placed.def"),
            "inserted_instances": prior.get("inserted_instances"),
            "tree_depth": prior.get("tree_depth"),
            "sinks": prior.get("sinks"),
            "def_components": prior.get("def_components"),
            "def_signal_nets": prior.get("def_signal_nets"),
            "clock_subnets": prior.get("clock_subnets"),
            "note": ("same-input prior measurement — this probe's "
                     "cts-iso on the identical placed.def should "
                     "reproduce it; descriptive drift context, not "
                     "this probe's output"),
        }
    else:
        prior_same_input = {
            "path": "picorv32.cts.ours.report.json",
            "present": False,
            "note": ("same-input prior report absent — regenerate "
                     "with tests/designs/generate_cts_ours.sh "
                     "picorv32 for drift context"),
        }

    return {
        "ours_source": rel_design(CI_CTS_REPORT),
        "ref_source": "picorv32.cts.reference.json",
        "prior_same_input": prior_same_input,
        "inserted_instances": field("inserted_instances"),
        "tree_buffers": {
            "ours": report.get("tree_buffers"),
            "ref": ref.get("tree_buffers"),
            "masters": tree_buffers,
            "masters_only_in_ours": only_ours_tb,
            "masters_only_in_ref": only_ref_tb,
        },
        "dummy_loads": {
            "ours": report.get("dummy_loads"),
            "ref": ref.get("dummy_loads"),
            "masters": dummy_loads,
            "masters_only_in_ours": only_ours_dl,
            "masters_only_in_ref": only_ref_dl,
        },
        "clock_subnets": field("clock_subnets"),
        "sinks": field("sinks"),
        "tree_depth": field("tree_depth"),
        "avg_sink_wirelength_um": {
            **field("avg_sink_wirelength_um"),
            "basis": {
                "ours": "mean sink-to-leaf-buffer-output Manhattan distance (grus-eda cts report)",
                "ref": "TritonCTS CTS-0101 average sink wire length (picorv32.cts.reference.json)",
            },
            "note": "different quantity by definition (docs/e5-cts.md §3); the delta is descriptive, not an error metric",
        },
        "clock_net_wirelength_um": {
            **field("clock_net_wirelength_um"),
            "basis": {
                "ours": report.get("clock_net_wirelength_basis"),
                "ref": ref.get("clock_net_wirelength_basis"),
            },
        },
        "skew_setup_ns": {
            "ours": None, "ref": ref.get("skew_setup_ns"),
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "skew_hold_ns": {
            "ours": None, "ref": ref.get("skew_hold_ns"),
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "latency_min_ns": {
            "ours": None, "ref": ref.get("latency_min_ns"),
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "latency_max_ns": {
            "ours": None, "ref": ref.get("latency_max_ns"),
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "latency_spread_ps": {
            "ours": None, "ref": ref_latency_spread,
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "def_components": field("def_components"),
        "def_signal_nets": field("def_signal_nets"),
        "note": (
            "ours values come from the freshly-run cts-iso "
            "cts.grus.report.json on the committed picorv32.placed.def "
            "— the same placement input the committed TritonCTS "
            "picorv32.cts.def was built on; ref values are the "
            "committed picorv32.cts.reference.json oracle; deltas are "
            "descriptive, not like-for-like (different CTS engines)"
        ),
    }


# ---------------------------------------------------------------------------
# analysis legs — identical dual-surface Tcl on all three routed DEFs
# ---------------------------------------------------------------------------


def build_analysis_leg(leg: str) -> dict:
    """One analysis leg — emit_flow_integration_probe.
    build_analysis_leg adapted to the three-leg AN_LEGS table; the
    body is verbatim (every path is leg_dir-relative)."""
    leg_dir = AN_LEGS[leg]["dir"]
    source = AN_LEGS[leg]["source"]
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
        "processes": {},
        "runtimes": {},
        "stages": {s: {"present": False, "completed": False,
                       "elapsed_ms": None} for s in ANALYZE_STAGES},
        "last_completed_stage": None,
        "check_placement": {
            "violations": None, "violations_parsed": False,
            "failure_lines": 0, "parse_status": "unavailable",
            "violation_lines": [], "check_block_excerpt": None,
        },
        "placement_surface": None,
        "routed_surface": None,
        "parasitics": {
            "placement": {
                "commands": ("set_wire_rc -layer met2; "
                             "estimate_parasitics -placement"),
            },
            "routed": {
                "commands": (
                    "define_process_corner -ext_model_index 0 X; "
                    "extract_parasitics -ext_model_file "
                    "<rules.openrcx.sky130A.nom.calibre> -lef_res; "
                    "write_spef <leg>/picorv32.routed.spef; "
                    "read_spef <leg>/picorv32.routed.spef"),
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
    rec["processes"] = {
        "analyze_a": {
            "exit_present": cap_a["exit_present"],
            "exit_code": cap_a["exit_code"],
            "runtime_s": cap_a["runtime_s"],
            "log_path": cap_a["log_path"],
        },
        "analyze_b": {
            "exit_present": cap_b["exit_present"],
            "exit_code": cap_b["exit_code"],
            "runtime_s": cap_b["runtime_s"],
            "log_path": cap_b["log_path"],
        },
    }
    rec["runtimes"] = {
        "analyze_a_s": cap_a["runtime_s"],
        "analyze_b_s": cap_b["runtime_s"],
        "total_s": runtime_s,
    }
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

    scalars_raw, scalars = _scalars_typed(leg_dir)
    rec["scalars"] = scalars
    rec["scalars_present"] = sorted(scalars_raw.keys())

    skew_by_surface = _skew_tables_by_surface(log_text)
    rec["placement_surface"] = _surface_block(
        scalars, skew_by_surface.get("placement"), "placement")
    rec["routed_surface"] = _surface_block(
        scalars, skew_by_surface.get("routed"), "routed")

    spef = leg_dir / "picorv32.routed.spef"
    rec["parasitics"]["spef"] = (
        {"path": rel_design(spef), "bytes": spef.stat().st_size,
         "sha256": sha256_file(spef)}
        if spef.is_file() else None
    )

    census = parse_census_file(leg_dir / "analysis_census.txt")
    census["clock_cell_instances"] = scalars.get("clock_cell_instances")
    rec["census"] = census

    staged = leg_dir / "picorv32.routed.def"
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


def tcl_identical_modulo_def_path() -> bool | None:
    """All three legs' analyze_{a,b}.tcl pairs must be byte-identical
    except the DEF path — the like-for-like premise of the
    comparison."""
    results = []
    for name in ("analyze_a.tcl", "analyze_b.tcl"):
        texts = []
        for leg in LEG_KEYS:
            t = read_text(AN_LEGS[leg]["dir"] / name)
            if not t:
                return None
            texts.append("\n".join(
                ln for ln in t.splitlines()
                if "picorv32.routed.def" not in ln
            ))
        results.append(all(t == texts[0] for t in texts[1:]))
    return all(results)


# ---------------------------------------------------------------------------
# comparison — metrics, skew shift, completion matrix, runtimes
# ---------------------------------------------------------------------------


def _sub(a, b):
    return (a - b) if (a is not None and b is not None) else None


def build_surface_metrics(an_map: dict, suffix: str) -> dict:
    """Three-leg table for one parasitic surface: {refval, guide_iso,
    cts_iso, guide_effect, cts_effect, delta_units} per metric."""
    def leg_block(leg):
        if suffix == "placement":
            return (leg or {}).get("placement_surface") or {}
        return (leg or {}).get("routed_surface") or {}

    def val(blk, block, field):
        if block == "wns_tns":
            return _wns_field(blk, suffix, field)
        return _surface_value(blk, block, field)

    metrics = {}
    for key, block, field, units in METRIC_KEYS:
        vals = {lk: val(leg_block(an_map.get(lk)), block, field)
                for lk in LEG_KEYS}
        metrics[key] = {
            "refval": vals["refval"],
            "guide_iso": vals["guide_iso"],
            "cts_iso": vals["cts_iso"],
            "guide_effect": _sub(vals["guide_iso"], vals["refval"]),
            "cts_effect": _sub(vals["cts_iso"], vals["refval"]),
            "delta_units": units,
        }
    # DEF-level shared quantities (parasitic-independent).
    def get_def(leg, key):
        return (((leg.get("placement_surface") or {})
                 .get("def_census") or {}).get(key))

    for key, get, units in (
        ("def_components",
         lambda l: get_def(l, "def_components"), "count"),
        ("def_signal_nets",
         lambda l: get_def(l, "def_signal_nets"), "count"),
        ("clock_cell_instances",
         lambda l: get_def(l, "clock_cell_instances"), "count"),
        ("clock_net_count",
         lambda l: get_def(l, "clock_net_count"), "count"),
        ("clock_net_hpwl_dbu",
         lambda l: get_def(l, "clock_net_hpwl_dbu"), "dbu"),
        ("check_placement_violations",
         lambda l: (l.get("check_placement") or {}).get("violations"),
         "count"),
    ):
        vals = {lk: get(an_map.get(lk)) for lk in LEG_KEYS}
        metrics[key] = {
            "refval": vals["refval"],
            "guide_iso": vals["guide_iso"],
            "cts_iso": vals["cts_iso"],
            "guide_effect": _sub(vals["guide_iso"], vals["refval"]),
            "cts_effect": _sub(vals["cts_iso"], vals["refval"]),
            "delta_units": units,
        }
    return metrics


def build_skew_shift(an_map: dict) -> dict:
    def shift(leg):
        pl = (leg or {}).get("placement_surface") or {}
        rt = (leg or {}).get("routed_surface") or {}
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

    return {
        "refval": shift(an_map.get("refval")),
        "guide_iso": shift(an_map.get("guide_iso")),
        "cts_iso": shift(an_map.get("cts_iso")),
        "note": (
            "shift_ns is routed_wcs_setup minus placement_wcs_setup on "
            "the same DEF per chain — isolates the parasitic-surface "
            "delta (estimate_parasitics -placement vs OpenRCX)"
        ),
    }


def _host_status(rec: dict) -> str:
    if rec.get("completed"):
        return "completed"
    if rec.get("ran"):
        return "failed"
    if str(rec.get("reason") or "").startswith("upstream_"):
        return "skipped"
    return "not_run"


_ROUTE_MS_KEYS = {
    "detailed_placement": "detailed_placement_ms",
    "global_route": "global_route_ms",
    "read_guides": "read_guides_ms",
    "detailed_route": "detailed_route_ms",
    "check_antennas": "check_antennas_ms",
}


def _route_chain_stages(leg_key: str, leg_rec: dict,
                        disp_rec: dict) -> dict:
    """Per-stage records for the container route legs — status from
    stage_statuses, runtime from the DRT-TIME marker ms, plus the
    stage's key evidence stamps."""
    cfg = ROUTING_LEGS[leg_key]
    statuses = (leg_rec or {}).get("stage_statuses") or {}
    times_ms = (leg_rec or {}).get("times_ms") or {}
    stages = {}
    for s in cfg["stage_order"]:
        ms = times_ms.get(_ROUTE_MS_KEYS.get(s, ""))
        st = {
            "status": statuses.get(s, "not_run"),
            "runtime_ms": inum(ms) if ms is not None else None,
        }
        if ms is not None:
            st["runtime_s"] = round(inum(ms) / 1000.0, 3)
        stages[s] = st
    dp = stages.get("detailed_placement")
    if dp is not None:
        dp["dp_markers"] = (leg_rec or {}).get("dp_markers")
        dp["legalized_def"] = (leg_rec or {}).get("legalized_def")
        dp["displacement_parse_status"] = (
            ((disp_rec or {}).get("displacement") or {})
            .get("parse_status"))
        dp["check_placement"] = (disp_rec or {}).get("check_placement")
    gr = stages.get("global_route")
    if gr is not None:
        gr["guide"] = (leg_rec or {}).get("guide_produced")
    ri = stages.get("read_inputs")
    if ri is not None:
        ri["input_def"] = (leg_rec or {}).get("input_def")
    wd = stages.get("write_def")
    if wd is not None:
        wd["routed_def"] = ((leg_rec or {}).get("outputs") or {}).get(
            "routed_def")
    return stages


def _refval_hashes(routing_rec: dict) -> dict:
    src = CTS_DEF_COMMITTED
    staged = RV_STAGED_DEF
    src_sha = sha256_file(src) if src.is_file() else None
    st = _file_stamp(staged)
    return {
        "committed_cts_def": _input_stamp_public(src),
        "staged_def": st,
        "links": {
            "committed_to_staged": (
                src_sha is not None and st.get("sha256") == src_sha),
        },
        "legalized_def": (routing_rec or {}).get("legalized_def"),
        "guide": (routing_rec or {}).get("guide_produced"),
        "routed_def": ((routing_rec or {}).get("outputs") or {}).get(
            "routed_def"),
        "note": (
            "each stage's recorded input hash vs the upstream artifact "
            "hash — the composition evidence; links are derived "
            "comparisons of recorded hashes, not assertions"
        ),
    }


def chains_refval(routing_rec: dict, disp_rec: dict) -> dict:
    return {
        "input_def": (routing_rec or {}).get("input_def"),
        "provenance": (
            "committed picorv32.cts.def — TritonCTS post-CTS on "
            "picorv32.placed.def (picorv32.cts.reference.json); exact "
            "re-run of the flow-integration probe's chain-ref leg — "
            "in-probe baseline and reproducibility check"
        ),
        "stages": _route_chain_stages("refval", routing_rec, disp_rec),
        "legalized_def": (routing_rec or {}).get("legalized_def"),
        "guide": (routing_rec or {}).get("guide_produced"),
        "composition_hashes": _refval_hashes(routing_rec),
    }


def _def_input(rec: dict) -> dict:
    for i in (rec or {}).get("inputs") or []:
        if i.get("role") == "def":
            return i
    return {}


def chains_guide_iso(guide_rec: dict, routing_rec: dict) -> dict:
    gin = _def_input(guide_rec)
    legal = _file_stamp(RV_LEGAL_DEF)
    staged = _file_stamp(RG_STAGED_DEF)
    guide_out = ((guide_rec or {}).get("outputs") or {}).get("out_guide")
    read_guides_in = (routing_rec or {}).get("guide_input") or {}
    gin_sha = gin.get("sha256")
    legal_sha = (legal or {}).get("sha256")
    staged_sha = (staged or {}).get("sha256")
    guide_out_sha = (guide_out or {}).get("sha256")
    rg_sha = read_guides_in.get("sha256")
    return {
        "stages": {"guide": guide_rec},
        "composition_hashes": {
            "refval_legalized_def": legal,
            "guide_input_def": gin,
            "route_guide_iso_staged_def": staged,
            "guide_out": guide_out,
            "read_guides_input": read_guides_in,
            "links": {
                "dp_to_guide": (
                    legal_sha is not None and gin_sha == legal_sha),
                "guide_to_drt_def": (
                    gin_sha is not None and staged_sha == gin_sha),
                "guide_file_to_read_guides": (
                    guide_out_sha is not None and rg_sha == guide_out_sha),
            },
            "note": (
                "chain-refval legalized.def sha == emit guide-iso "
                "route --def sha == route-guide-iso staged DEF sha; "
                "guide-out sha == read_guides input sha — the "
                "shared-artifact joints"
            ),
        },
    }


def chains_cts_iso(cts_rec: dict, routing_rec: dict) -> dict:
    cin = _def_input(cts_rec)
    placed = _input_stamp_public(PLACED_DEF)
    out_def = ((cts_rec or {}).get("outputs") or {}).get("out_def")
    staged = _file_stamp(RC_STAGED_DEF)
    cin_sha = cin.get("sha256")
    placed_sha = (placed or {}).get("sha256")
    out_sha = (out_def or {}).get("sha256")
    staged_sha = (staged or {}).get("sha256")
    return {
        "stages": {"cts": cts_rec},
        "composition_hashes": {
            "placed_def": placed,
            "cts_input_def": cin,
            "cts_out_def": out_def,
            "route_cts_iso_staged_def": staged,
            "links": {
                "placed_to_cts": (
                    placed_sha is not None and cin_sha == placed_sha),
                "cts_to_drt": (
                    out_sha is not None and staged_sha == out_sha),
            },
            "note": (
                "picorv32.placed.def sha == emit cts-iso --def sha == "
                "route-cts-iso staged DEF sha — the shared placement "
                "joint"
            ),
        },
    }


def build_completion_matrix(chains: dict, routing: dict,
                            analysis: dict) -> dict:
    matrix = {}
    for s in ROUTING_LEGS["refval"]["stage_order"]:
        matrix[f"chain-refval.{s}"] = (
            (routing.get("refval") or {}).get("stage_statuses") or {}
        ).get(s, "not_run")

    guide_rec = (((chains.get("guide_iso") or {}).get("stages") or {})
                 .get("guide") or {})
    matrix["chain-guide-iso.guide"] = _host_status(guide_rec)

    for s in ROUTING_LEGS["guide_iso"]["stage_order"]:
        matrix[f"route-guide-iso.{s}"] = (
            (routing.get("guide_iso") or {}).get("stage_statuses") or {}
        ).get(s, "not_run")

    cts_rec = (((chains.get("cts_iso") or {}).get("stages") or {})
               .get("cts") or {})
    matrix["chain-cts-iso.cts"] = _host_status(cts_rec)

    for s in ROUTING_LEGS["cts_iso"]["stage_order"]:
        matrix[f"route-cts-iso.{s}"] = (
            (routing.get("cts_iso") or {}).get("stage_statuses") or {}
        ).get(s, "not_run")

    for leg in LEG_KEYS:
        leg_rec = (analysis.get(leg) or {})
        for proc, stages in (("analyze_a", ANALYZE_A_STAGES),
                             ("analyze_b", ANALYZE_B_STAGES)):
            matrix[f"analyze.{leg}.{proc}"] = _analysis_process_status(
                leg_rec, proc, stages)
    return matrix


_analysis_process_status = efi._analysis_process_status


def build_runtimes(chains: dict, routing: dict, analysis: dict) -> dict:
    """Flat stage->seconds map for all three chains + analyze legs
    (census.md)."""
    out = {}

    def sec_ms(rec):
        v = (rec or {}).get("runtime_ms")
        return round(v / 1000.0, 3) if v is not None else None

    guide_rec = (((chains.get("guide_iso") or {}).get("stages") or {})
                 .get("guide") or {})
    out["chain-guide-iso.guide"] = sec_ms(guide_rec)
    cts_rec = (((chains.get("cts_iso") or {}).get("stages") or {})
               .get("cts") or {})
    out["chain-cts-iso.cts"] = sec_ms(cts_rec)

    for leg_key, prefix in (("refval", "chain-refval"),
                            ("guide_iso", "route-guide-iso"),
                            ("cts_iso", "route-cts-iso")):
        leg = (routing.get(leg_key) or {})
        times = leg.get("times") or {}
        for stage, tkey in (
            ("global_route", "global_route_s"),
            ("read_guides", "read_guides_s"),
            ("detailed_route", "detailed_route_s"),
            ("check_antennas", "check_antennas_s"),
            ("total_route", "total_route_s"),
        ):
            if times.get(tkey) is not None:
                out[f"{prefix}.{stage}"] = times[tkey]
        dp_ms = (leg.get("times_ms") or {}).get("detailed_placement_ms")
        if dp_ms is not None:
            out[f"{prefix}.detailed_placement"] = round(
                inum(dp_ms) / 1000.0, 3)
        out[f"{prefix}.process"] = leg.get("runtime_s")

    for leg in LEG_KEYS:
        leg_rec = (analysis.get(leg) or {})
        rt = leg_rec.get("runtimes") or {}
        for proc in ("analyze_a", "analyze_b"):
            out[f"analyze.{leg}.{proc}"] = rt.get(f"{proc}_s")
        out[f"analyze.{leg}.total"] = rt.get("total_s")
    return out


# ---------------------------------------------------------------------------
# drift — chain-refval re-measurement vs the committed sibling census
# ---------------------------------------------------------------------------


def _drift_entry(metric: str, committed, rerun, units=None,
                 context=False) -> dict:
    numeric = (
        isinstance(committed, (int, float))
        and isinstance(rerun, (int, float))
        and not isinstance(committed, bool)
        and not isinstance(rerun, bool)
    )
    e = {
        "metric": metric,
        "committed": committed,
        "rerun": rerun,
        "delta": round(rerun - committed, 6) if numeric else None,
        # No tolerance is invented — same image + same inputs +
        # deterministic tool => identical expected; runtimes are
        # context rows with identical:null.
        "identical": None if context else (rerun == committed),
    }
    if units:
        e["units"] = units
    if context:
        e["context"] = ("runtime — wall time is never expected to "
                        "reproduce")
    return e


def build_drift(sib: dict, routing: dict, metrics: dict,
                skew_shift: dict, displacement: dict) -> dict:
    sib_routing = (sib.get("routing") or {})
    sib_ref = (sib_routing.get("ref") or {})
    sib_outputs = (sib_ref.get("outputs") or {})
    sib_metrics = ((sib.get("comparison") or {}).get("metrics") or {})
    sib_skew = (((sib.get("comparison") or {}).get("skew_shift") or {})
                .get("ref") or {})
    sib_disp = (((sib.get("displacement") or {}).get("ref") or {})
                .get("displacement") or {})

    rv = (routing.get("refval") or {})
    rv_outputs = (rv.get("outputs") or {})
    entries = []

    # Artifact hashes — the strongest determinism signal.
    for name, committed_stamp, rerun_stamp in (
        ("guide.sha256", sib_outputs.get("guide"),
         rv_outputs.get("guide")),
        ("routed_def.sha256", sib_outputs.get("routed_def"),
         rv_outputs.get("routed_def")),
        ("drc_report.sha256", sib_outputs.get("drc_report"),
         rv_outputs.get("drc_report")),
        ("antenna_report.sha256", sib_outputs.get("antenna_report"),
         rv_outputs.get("antenna_report")),
    ):
        entries.append(_drift_entry(
            f"routing.ref.outputs.{name}",
            (committed_stamp or {}).get("sha256"),
            (rerun_stamp or {}).get("sha256"),
        ))

    # Routing scalars.
    for metric, get in (
        ("wirelength_um", lambda v: v.get("wirelength_um")),
        ("drc_violations", lambda v: v.get("drc_violations")),
        ("def_units_dbu", lambda v: v.get("def_units_dbu")),
        ("runtime_s", lambda v: v.get("runtime_s")),
        ("antenna.net_violations",
         lambda v: (v.get("antenna") or {}).get("net_violations")),
        ("antenna.pin_violations",
         lambda v: (v.get("antenna") or {}).get("pin_violations")),
        ("antenna.violations",
         lambda v: (v.get("antenna") or {}).get("violations")),
        ("antenna.report_lines",
         lambda v: (v.get("antenna") or {}).get("report_lines")),
        ("signal_nets.in_def",
         lambda v: (v.get("signal_nets") or {}).get("in_def")),
        ("signal_nets.routed",
         lambda v: (v.get("signal_nets") or {}).get("routed")),
        ("signal_nets.unrouted",
         lambda v: (v.get("signal_nets") or {}).get("unrouted")),
        ("vias.total", lambda v: (v.get("vias") or {}).get("total")),
    ):
        context = metric == "runtime_s"
        entries.append(_drift_entry(
            f"routing.ref.{metric}", get(sib_ref), get(rv),
            context=context))

    sib_vias = (sib_ref.get("vias") or {}).get("per_cut_layer") or {}
    rv_vias = (rv.get("vias") or {}).get("per_cut_layer") or {}
    for layer in sorted(set(sib_vias) | set(rv_vias)):
        entries.append(_drift_entry(
            f"routing.ref.vias.per_cut_layer.{layer}",
            sib_vias.get(layer), rv_vias.get(layer)))

    # Stage runtimes — context rows only.
    sib_times = sib_ref.get("times") or {}
    rv_times = rv.get("times") or {}
    rv_times_ms = rv.get("times_ms") or {}
    for tkey in ("global_route_s", "detailed_route_s",
                 "check_antennas_s", "total_route_s"):
        entries.append(_drift_entry(
            f"routing.ref.times.{tkey}", sib_times.get(tkey),
            rv_times.get(tkey), context=True))
    dp_committed = sib_times.get("detailed_placement_s")
    dp_ms = rv_times_ms.get("detailed_placement_ms")
    entries.append(_drift_entry(
        "routing.ref.times.detailed_placement_s", dp_committed,
        round(inum(dp_ms) / 1000.0, 3) if dp_ms is not None else None,
        context=True))

    # Analysis surfaces — every comparison.metrics key, ref leg.
    for surface in ("placement_surface", "routed_surface"):
        sib_surf = (sib_metrics.get(surface) or {})
        my_surf = (metrics.get(surface) or {})
        for key in sorted(set(sib_surf) | set(my_surf)):
            srec = sib_surf.get(key) or {}
            mrec = my_surf.get(key) or {}
            units = mrec.get("delta_units") or srec.get("delta_units")
            entries.append(_drift_entry(
                f"comparison.metrics.{surface}.{key}.ref",
                srec.get("ref"), mrec.get("refval"), units=units))

    # skew_shift.ref.
    my_skew = (skew_shift.get("refval") or {})
    for k in ("placement_wcs_setup", "routed_wcs_setup", "shift_ns"):
        entries.append(_drift_entry(
            f"comparison.skew_shift.ref.{k}", sib_skew.get(k),
            my_skew.get(k), units="ns"))

    # Displacement — committed displacement.ref vs refval.
    my_disp = ((displacement.get("refval") or {})
               .get("displacement") or {})
    for k in ("total_displacement_um", "average_displacement_um",
              "max_displacement_um", "original_hpwl_um",
              "legalized_hpwl_um", "delta_hpwl_percent"):
        units = ("percent" if k == "delta_hpwl_percent"
                 else "um")
        entries.append(_drift_entry(
            f"displacement.ref.displacement.{k}", sib_disp.get(k),
            my_disp.get(k), units=units))

    findings = [e for e in entries if e.get("identical") is False]
    return {
        "baseline": (
            f"flow_integration_probe_census.json @ "
            f"{sib.get('generated_at')} — committed chain-ref values"),
        "metrics": entries,
        "findings": findings,
    }


# ---------------------------------------------------------------------------
# decomposition — total / guide_effect / cts_effect / residual per metric
# ---------------------------------------------------------------------------


def _decomp_rec(surface: str, units, committed_ours, committed_ref,
                committed_delta, guide_effect, cts_effect) -> dict:
    total = (_sub(committed_ours, committed_ref)
             if committed_ours is not None and committed_ref is not None
             else None)
    residual = None
    if (total is not None and guide_effect is not None
            and cts_effect is not None):
        residual = total - guide_effect - cts_effect
    pct = None
    if total not in (None, 0):
        pct = {}
        for name, v in (("guide_effect", guide_effect),
                        ("cts_effect", cts_effect),
                        ("residual", residual)):
            pct[name] = (round(v / total * 100.0, 4)
                         if v is not None else None)
    check = {
        "committed_delta": committed_delta,
        "recomputed": total,
        # The committed delta field was itself rounded upstream
        # (routing.comparison rounds to 3 decimals); compare at 1e-6
        # so float noise cannot masquerade as an arithmetic mismatch
        # while a real discrepancy still fails.
        "match": (
            abs(total - committed_delta) <= 1e-6
            if total is not None and committed_delta is not None
            else None),
    }
    rec = {
        "surface": surface,
        "total": total,
        "guide_effect": guide_effect,
        "cts_effect": cts_effect,
        "residual": residual,
        "pct_of_total": pct,
        "delta_units": units,
        "committed_delta_check": check,
        "caveat": DECOMP_CAVEAT,
    }
    if any(v is None for v in (total, guide_effect, cts_effect, residual)):
        rec["missing_terms_reason"] = (
            "one or more legs did not produce this metric — see "
            "routing.<leg> / analysis.<leg> for the missing side")
    return rec


def build_decomposition(sib: dict, routing: dict, metrics: dict) -> dict:
    sib_routing = (sib.get("routing") or {})
    sib_routing_cmp = (sib_routing.get("comparison") or {})
    sib_metrics = (((sib.get("comparison") or {}).get("metrics")) or {})
    rv = (routing.get("refval") or {})
    gi = (routing.get("guide_iso") or {})
    ci = (routing.get("cts_iso") or {})

    def wl(leg):
        return leg.get("wirelength_um")

    out_metrics = {
        "wirelength_um": _decomp_rec(
            "routing", "um",
            (sib_routing.get("ours") or {}).get("wirelength_um"),
            (sib_routing.get("ref") or {}).get("wirelength_um"),
            ((sib_routing_cmp.get("wirelength_um") or {})
             .get("delta")),
            _sub(wl(gi), wl(rv)),
            _sub(wl(ci), wl(rv)),
        ),
    }
    for surface in ("placement_surface", "routed_surface"):
        sib_surf = (sib_metrics.get(surface) or {})
        my_surf = (metrics.get(surface) or {})
        surface_out = {}
        for key in sorted(set(sib_surf) | set(my_surf)):
            srec = sib_surf.get(key) or {}
            mrec = my_surf.get(key) or {}
            surface_out[key] = _decomp_rec(
                surface,
                mrec.get("delta_units") or srec.get("delta_units"),
                srec.get("ours"), srec.get("ref"), srec.get("delta"),
                mrec.get("guide_effect"), mrec.get("cts_effect"),
            )
        out_metrics[surface] = surface_out

    return {
        "driving_baseline": (
            f"flow_integration_probe_census.json @ "
            f"{sib.get('generated_at')} — {DRIVING_BASELINE_NOTE}"),
        "caveat": DECOMP_CAVEAT,
        "metrics": out_metrics,
    }


# ---------------------------------------------------------------------------
# first_blocking_class — ordered classifier (census.md, 11 classes)
# ---------------------------------------------------------------------------


def _hit(cls: str, leg, evidence: str) -> dict:
    assert cls in BLOCKING_CLASSES, cls
    return {"class": cls, "leg": leg, "evidence": (evidence or "")[:4000]}


def _dp_stage_failed(leg: dict, cfg: dict) -> str | None:
    """detailed_placement evidence or None: leg ran, inputs were read,
    but the DP stage did not complete — or completed without writing
    the legalized DEF the downstream joint needs."""
    if not leg.get("ran"):
        return None
    statuses = leg.get("stage_statuses") or {}
    if statuses.get("read_inputs") != "completed":
        return None
    if statuses.get("detailed_placement") == "completed":
        if cfg.get("legal_def_name") and not (
                (leg.get("legalized_def") or {}).get("sha256")):
            return ("detailed_placement stage completed but no "
                    "legalized DEF was written — the shared joint is "
                    "absent")
        return None
    return (
        f"detailed_placement incomplete: exit={leg.get('exit')}, "
        f"dp_markers={leg.get('dp_markers')}, "
        f"phases_completed={leg.get('phases_completed')}, "
        f"log={leg.get('log_path')}"
    )


def _gr_stage_failed(leg: dict, cfg: dict) -> str | None:
    """global_route evidence or None on the baseline legs."""
    if not leg.get("ran"):
        return None
    statuses = leg.get("stage_statuses") or {}
    if statuses.get("global_route") == "completed":
        return None
    if statuses.get("detailed_placement") != "completed":
        return None  # class 3 reports the DP failure first
    return (
        f"global_route incomplete: exit={leg.get('exit')}, "
        f"phases_completed={leg.get('phases_completed')}, "
        f"log={leg.get('log_path')}"
    )


def first_blocking_class(artifacts: dict, comparison) -> dict:
    """Ordered classifier — census.md's 11 classes in order; the first
    stage where a chain cannot continue wins."""
    comp = comparison if isinstance(comparison, dict) else {}
    chains = comp.get("chains") or {}
    routing = comp.get("routing") or {}
    guides = comp.get("guides") or {}
    displacement = comp.get("displacement") or {}
    analysis = comp.get("analysis") or {}
    legs = {k: (routing.get(k) or {}) for k in LEG_KEYS}
    an = {k: (analysis.get(k) or {}) for k in LEG_KEYS}
    guide_rec = (((chains.get("guide_iso") or {}).get("stages") or {})
                 .get("guide") or {})
    cts_rec = (((chains.get("cts_iso") or {}).get("stages") or {})
               .get("cts") or {})
    guide_hashes = ((chains.get("guide_iso") or {})
                    .get("composition_hashes") or {})
    cts_hashes = ((chains.get("cts_iso") or {})
                  .get("composition_hashes") or {})

    # 1. artifact_acquisition.
    files = (artifacts or {}).get("files") or []
    verdict = (artifacts or {}).get("verdict")
    if not files or verdict != "ok":
        bad = [
            f"{f.get('logical_path', '?')}(present={f.get('present')},"
            f" match={f.get('match')})"
            for f in files
            if not f.get("present") or f.get("match") is False
        ]
        return _hit(
            "artifact_acquisition", "both",
            f"artifacts: verdict={verdict or 'missing'}; "
            f"bad inputs: {'; '.join(bad[:6]) or 'artifacts.json absent'}",
        )

    # 2. container_handoff — chain-refval, route-guide-iso,
    # route-cts-iso, analyze in pipeline order.
    for phase, d, leg, produced in (
        ("chain-refval", RV_DIR, "refval", "drt"),
        ("route-guide-iso", RG_DIR, "guide_iso", "drt"),
        ("route-cts-iso", RC_DIR, "cts_iso", "drt"),
        ("analyze", AN_DIR, "both", "analyze"),
    ):
        rex = reexec_block(d)
        if not rex.get("ran"):
            continue
        if rex.get("exit_code") not in (None, 0):
            return _hit(
                "container_handoff", leg,
                f"{phase}_reexec: container re-exec for {phase} failed "
                f"(exit {rex.get('exit_code')}); see "
                f"{rex.get('log_path')}",
            )
        if produced == "analyze":
            made = any(
                (AN_LEGS[lk]["dir"] / f"openroad_analysis_{s}.exit").is_file()
                or (AN_LEGS[lk]["dir"] / "skipped.txt").is_file()
                for lk in LEG_KEYS for s in ("a", "b")
            )
        else:
            made = ((d / "openroad_drt.exit").is_file()
                    or (d / "skipped.txt").is_file())
        if not made:
            return _hit(
                "container_handoff", leg,
                f"{phase}_body: container re-exec for {phase} exited 0 "
                f"but produced no openroad capture and no skipped.txt; "
                f"see {rex.get('log_path')}",
            )

    # 3. detailed_placement — refval first (its failure also starves
    # guide-iso), then cts-iso.
    for leg_key in ("refval", "cts_iso"):
        hit = _dp_stage_failed(legs[leg_key], ROUTING_LEGS[leg_key])
        if hit:
            return _hit("detailed_placement", leg_key,
                        f"{leg_key}: {hit}")

    # 4. global_route — refval then cts-iso (guide-iso has no GR).
    for leg_key in ("refval", "cts_iso"):
        hit = _gr_stage_failed(legs[leg_key], ROUTING_LEGS[leg_key])
        if hit:
            return _hit("global_route", leg_key,
                        f"{leg_key}: {hit}")

    # 5. guide_iso — emit guide-iso incomplete, or its guide
    # missing/mismatched, or the dp->guide composition link broken.
    if not guide_rec.get("completed"):
        evid = (
            f"stage guide: ran={guide_rec.get('ran')} "
            f"reason={guide_rec.get('reason')} "
            f"exit_code={guide_rec.get('exit_code')} "
            f"first_error={str(guide_rec.get('first_error'))[:200]}"
        )
        if guide_rec.get("failure_evidence"):
            evid += f"; failure_evidence={guide_rec['failure_evidence'][:200]}"
        return _hit("guide_iso", "guide_iso",
                    f"chain-guide-iso.guide: {evid}")
    gsum = (guides.get("guide_iso") or {})
    if gsum.get("parse_status") != "ok":
        return _hit(
            "guide_iso", "guide_iso",
            f"guide parse: guide stage completed but guide census "
            f"parse_status={gsum.get('parse_status')}",
        )
    if (guide_hashes.get("links") or {}).get("dp_to_guide") is False:
        return _hit(
            "guide_iso", "guide_iso",
            "composition: dp->guide link broken — route --def sha256 "
            f"!= refval legalized.def sha256 "
            f"(legalized={str(((guide_hashes.get('refval_legalized_def') or {}).get('sha256')) or '')[:16]}… "
            f"guide_in={str(((guide_hashes.get('guide_input_def') or {}).get('sha256')) or '')[:16]}…)",
        )

    # 6. cts_iso — emit cts-iso incomplete, or the placed->cts link
    # broken.
    if not cts_rec.get("completed"):
        evid = (
            f"stage cts: ran={cts_rec.get('ran')} "
            f"reason={cts_rec.get('reason')} "
            f"exit_code={cts_rec.get('exit_code')} "
            f"first_error={str(cts_rec.get('first_error'))[:200]}"
        )
        if cts_rec.get("failure_evidence"):
            evid += f"; failure_evidence={cts_rec['failure_evidence'][:200]}"
        return _hit("cts_iso", "cts_iso",
                    f"chain-cts-iso.cts: {evid}")
    if (cts_hashes.get("links") or {}).get("placed_to_cts") is False:
        return _hit(
            "cts_iso", "cts_iso",
            "composition: placed->cts link broken — cts --def sha256 "
            f"!= picorv32.placed.def sha256 "
            f"(placed={str(((cts_hashes.get('placed_def') or {}).get('sha256')) or '')[:16]}… "
            f"cts_in={str(((cts_hashes.get('cts_input_def') or {}).get('sha256')) or '')[:16]}…)",
        )

    # 7. drt_input — pipeline order: refval's DRT tail ran inside
    # chain-refval, then route-guide-iso, then route-cts-iso.
    for leg_key, prefix in (("refval", "chain-refval"),
                            ("guide_iso", "route-guide-iso"),
                            ("cts_iso", "route-cts-iso")):
        hit = _leg_input_failed(legs[leg_key], ROUTING_LEGS[leg_key])
        if hit:
            return _hit("drt_input", leg_key, f"{prefix}: {hit}")

    # 8. drt_run.
    for leg_key, prefix in (("refval", "chain-refval"),
                            ("guide_iso", "route-guide-iso"),
                            ("cts_iso", "route-cts-iso")):
        hit = _leg_run_failed(legs[leg_key], ROUTING_LEGS[leg_key])
        if hit:
            return _hit("drt_run", leg_key, f"{prefix}: {hit}")

    # 9. analysis.
    for leg_key in LEG_KEYS:
        hit = _analysis_failed(an[leg_key])
        if hit:
            return _hit("analysis", leg_key,
                        f"analyze.{leg_key}: {hit}")

    # 10. output_parse — captures exist but a required parse came back
    # empty where the stage claimed success.
    for leg_key, prefix in (("refval", "chain-refval"),
                            ("guide_iso", "route-guide-iso"),
                            ("cts_iso", "route-cts-iso")):
        leg = legs[leg_key]
        if leg.get("ran") and (leg.get("input_def") or {}).get(
                "matches_source") is False:
            return _hit(
                "output_parse", leg_key,
                f"{prefix}: staged input DEF sha256 != source sha256 "
                f"(composition link broken) — see "
                f"{prefix}/picorv32.* staged copy",
            )
        sub = leg.get("sub") or {}
        rd = sub.get("routed_def", "")
        if leg.get("ran") and leg.get("exit") == 0 \
                and not str(rd).startswith("ok"):
            return _hit(
                "output_parse", leg_key,
                f"routed_def: {prefix} exited 0 but routed DEF "
                f"unusable: sub.routed_def={rd}",
            )
    for name, leg_key in (("chain-refval.detailed_placement", "refval"),
                          ("route-cts-iso.detailed_placement", "cts_iso")):
        d = (displacement.get(leg_key) or {})
        if d.get("completed"):
            dd = d.get("displacement") or {}
            if dd.get("parse_status") not in ("ok", "partial"):
                return _hit(
                    "output_parse", leg_key,
                    f"displacement parse: {name} completed but "
                    f"Placement Analysis parse_status="
                    f"{dd.get('parse_status')}",
                )
    for leg_key in LEG_KEYS:
        leg = an[leg_key]
        oa = leg.get("openroad_analysis") or {}
        if leg.get("ran") and oa.get("exit_code") == 0:
            gaps = _output_parse_gaps(leg)
            if gaps or leg.get("ok") is not True:
                return _hit(
                    "output_parse", leg_key,
                    f"metric_extraction: analyze.{leg_key} ran clean "
                    f"but metric extraction failed: "
                    f"{'; '.join(gaps[:6]) or 'ok flag false with no recorded gap'}",
                )

    # 11. none — requires every completion-matrix cell completed.
    matrix = ((comp.get("comparison") or {})
              .get("completion_matrix") or {})
    gaps = [f"{k}={v}" for k, v in matrix.items() if v != "completed"]
    if gaps:
        return _hit(
            "output_parse", "both",
            "completion_matrix: classifier/census inconsistency: "
            "first_blocking_class reached none but matrix cells are "
            f"not all completed: {'; '.join(gaps[:8])}",
        )
    return _hit(
        "none", None,
        "comparison: every stage completed and parsed on all three "
        "chains",
    )


# ---------------------------------------------------------------------------
# compare / census
# ---------------------------------------------------------------------------


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    artifacts = read_json(ARTIFACTS_JSON) or {}
    sib = _sibling_census()
    sib_generated_at = sib.get("generated_at")

    via_meaning = via_names_meaning_sky130(TLEF)
    routing = build_routing(via_meaning)
    guides = build_guides()
    displacement = build_displacement(sib)
    cts_comparison = build_cts_comparison()
    an_map = {leg: build_analysis_leg(leg) for leg in LEG_KEYS}
    analysis = {
        **an_map,
        "tcl_identical_modulo_def_path": tcl_identical_modulo_def_path(),
        "parasitics_commands": {
            "placement": ("set_wire_rc -layer met2; "
                          "estimate_parasitics -placement"),
            "routed": (
                "define_process_corner -ext_model_index 0 X; "
                "extract_parasitics -ext_model_file "
                "<pdk>/sky130A/libs.tech/openlane/"
                "rules.openrcx.sky130A.nom.calibre -lef_res; "
                "write_spef <leg>/picorv32.routed.spef; "
                "read_spef <leg>/picorv32.routed.spef"),
        },
    }
    chains = {
        "refval": chains_refval(routing["refval"],
                                displacement["refval"]),
        "guide_iso": chains_guide_iso(
            _host_stage_record(GI_ROUTE_JSON, "guide", _guide_build()[1]),
            routing["guide_iso"]),
        "cts_iso": chains_cts_iso(
            _host_stage_record(CI_CTS_JSON, "cts", _cts_build()[1]),
            routing["cts_iso"]),
    }
    metrics = {
        "placement_surface": build_surface_metrics(an_map, "placement"),
        "routed_surface": build_surface_metrics(an_map, "routed"),
    }
    skew_shift = build_skew_shift(an_map)
    completion_matrix = build_completion_matrix(chains, routing, analysis)
    runtimes = build_runtimes(chains, routing, analysis)
    drift = build_drift(sib, routing, metrics, skew_shift, displacement)
    decomposition = build_decomposition(sib, routing, metrics)

    payload = {
        "probe": PROBE_NAME,
        "parse_status": "ok",
        "generated_at": iso_now(),
        "inputs": artifacts,
        "chains": chains,
        "routing": routing,
        "guides": guides,
        "displacement": displacement,
        "cts_comparison": cts_comparison,
        "analysis": analysis,
        "comparison": {
            "completion_matrix": completion_matrix,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "runtimes": runtimes,
        },
        "decomposition": decomposition,
        "drift": drift,
        "driving_baseline": (
            f"flow_integration_probe_census.json @ {sib_generated_at} "
            f"— {DRIVING_BASELINE_NOTE}"),
        "first_blocking": None,  # filled below
        "warnings": [],
        "not_run": list(NOT_RUN),
        "notes": [
            "Symmetric comparison only where both sides produced the "
            "quantity; a missing side is null with its reason, never "
            "a fabricated value.",
            "deltas are (grus-eda-side chain) - (reference-side "
            "chain), signed; guide_effect = chain-guide-iso - "
            "chain-refval, cts_effect = chain-cts-iso - chain-refval.",
            "signal_nets denominators differ per leg by construction "
            "(each leg's own post-CTS DEF); cross-leg net deltas are "
            "descriptive, not like-for-like.",
            "chain-guide-iso and chain-cts-iso share chain-refval's "
            "and the committed picorv32.placed.def's upstream state "
            "respectively by construction — that sharing is the "
            "ablation.",
            "the committed picorv32.guide is a committed_reference on "
            "the pre-CTS placed.def — descriptive context, not a "
            "like-for-like delta.",
            "chain-ours numbers enter only as decomposition total "
            "terms with committed-census provenance; this probe "
            "never re-runs chain-ours.",
        ],
    }
    fbc = first_blocking_class(artifacts, payload)
    payload["first_blocking"] = fbc
    payload["warnings"] = build_warnings(
        artifacts, chains, routing, guides, displacement,
        cts_comparison, analysis, payload, drift)
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    print(f"first_blocking_class: {fbc['class']} ({fbc.get('leg')})")
    return 0


def _openroad_versions() -> dict:
    """openroad.version.txt from the four container phases must
    agree; disagreement is recorded, never smoothed over."""
    seen = {}
    for name, path in (
        ("chain-refval", RV_DIR / "openroad.version.txt"),
        ("route-guide-iso", RG_DIR / "openroad.version.txt"),
        ("route-cts-iso", RC_DIR / "openroad.version.txt"),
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
    builds = {}
    for name, build_fn in (("guide_iso", _guide_build),
                           ("cts_iso", _cts_build)):
        _be, builds[name] = build_fn()
    return {
        "python": platform.python_version(),
        "platform": host,
        "container_image": IMAGE,
        "openroad_version": _openroad_versions(),
        "pdk": {
            "root": str(PDK_HOST_ROOT),
            "family": "sky130A",
            "variant": "sky130_fd_sc_hd",
            "corner": "tt_025C_1v80",
            "files": [
                _file_stamp(LIB),
                _file_stamp(LEF),
                _file_stamp(TLEF),
                {**_file_stamp(RCX_RULES),
                 "note": ("stamped, not hash-pinned — no committed "
                          "oracle covers it")},
            ],
        },
        "grus_eda_version": grus_version,
        "grus_build": builds,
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
    if "detailed_placement" in (
            (ROUTING_LEGS.get(rec.get("leg")) or {}).get("stage_order")
            or []):
        dp_ms = (rec.get("times_ms") or {}).get("detailed_placement_ms")
        if dp_ms is not None:
            times_out["detailed_placement_s"] = round(
                inum(dp_ms) / 1000.0, 3)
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
        "guide_produced": rec.get("guide_produced"),
        "legalized_def": rec.get("legalized_def"),
        "dp_markers": rec.get("dp_markers"),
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
        "processes": rec.get("processes"),
        "runtimes": rec.get("runtimes"),
        "stages": stages,
        "last_completed_stage": rec.get("last_completed_stage"),
        "check_placement": rec.get("check_placement"),
        "placement_surface": rec.get("placement_surface"),
        "routed_surface": rec.get("routed_surface"),
        "parasitics": rec.get("parasitics"),
        "census": rec.get("census"),
        "clock_net": rec.get("clock_net"),
        "def_stats": rec.get("def_stats"),
        "scalars_present": rec.get("scalars_present"),
        "degraded": rec.get("degraded"),
        "ok": rec.get("ok"),
        "parse_status": rec.get("parse_status"),
    }


def build_warnings(artifacts: dict, chains: dict, routing: dict,
                   guides: dict, displacement: dict,
                   cts_comparison: dict, analysis: dict,
                   comparison: dict, drift: dict) -> list:
    warns = []
    seen = set()

    def add(prefix, text):
        text = str(text).strip()
        if not text:
            return
        key = text[:200]
        if key in seen or len(warns) >= 30:
            return
        seen.add(key)
        warns.append(f"{prefix}: {text[:300]}")

    for f in ((artifacts or {}).get("files") or []):
        if f.get("match") is False or not f.get("present"):
            add("inputs", f"pinned input bad: {f.get('logical_path')} "
                f"(present={f.get('present')} match={f.get('match')})")
        # Defense in depth: content oracle mismatch the sha256 pin
        # did not already catch.
        sha_ok = ((f.get("sha256_oracle") or {}).get("match"))
        content = f.get("content") or {}
        if sha_ok is True and content.get("match") is False:
            add("inputs", f"content oracle mismatch not caught by "
                f"sha256: {f.get('logical_path')} "
                f"expected={content.get('expected')} "
                f"actual={content.get('actual')}")

    for chain_name in LEG_KEYS:
        hashes = ((chains.get(chain_name) or {})
                  .get("composition_hashes") or {})
        for link, ok in (hashes.get("links") or {}).items():
            if ok is False:
                add("composition", f"{chain_name}: composition link "
                    f"broken: {link}")

    for stage_name, stage_key in (("guide", "guide_iso"),
                                  ("cts", "cts_iso")):
        rec = (((chains.get(stage_key) or {}).get("stages") or {})
               .get(stage_name) or {})
        if rec.get("first_error"):
            add(f"chain-{stage_key}.{stage_name}",
                f"first_error: {rec['first_error']}")
        if rec.get("failure_evidence"):
            add(f"chain-{stage_key}.{stage_name}",
                f"failure: {rec.get('failure_class')} — "
                f"{rec['failure_evidence']}")
        for w in (rec.get("warnings") or [])[:3]:
            add(f"chain-{stage_key}.{stage_name}", w)

    # Guide overlap context — different guide producers/inputs make
    # this descriptive only.
    gcmp = (guides.get("comparison") or {})
    for name, ov in gcmp.items():
        share = ((ov or {}).get("box_weighted_overlap")
                 or (ov or {}).get("layer_aware_weighted_overlap")
                 or (ov or {}).get("median_share"))
        if share is not None and not (0.5 <= share <= 1.0):
            add("guides", f"{name}: guide overlap {share} far from "
                "the reference band (context only)")

    # Drift findings — every non-identical refval metric is itself a
    # reproducibility finding.
    for f in ((drift or {}).get("findings") or []):
        add("drift", f"{f.get('metric')}: committed="
            f"{f.get('committed')} rerun={f.get('rerun')}")

    # Decomposition committed-delta cross-check failures — the
    # recomputed total is used regardless; the mismatch is the
    # warning (census.md honesty rules).  metrics holds one
    # wirelength record plus per-surface dicts of records, so
    # collect every nested dict that carries a committed_delta_check.
    def _decomp_records(node, path=""):
        if isinstance(node, dict):
            if "committed_delta_check" in node:
                yield path, node
            else:
                for k, v in node.items():
                    yield from _decomp_records(v, f"{path}.{k}")

    decomp_metrics = (((comparison or {}).get("decomposition") or {})
                      .get("metrics") or {})
    for path, rec in _decomp_records(decomp_metrics, "decomposition"):
        chk = rec.get("committed_delta_check") or {}
        if chk.get("match") is False:
            add("decomposition", f"{path}: committed delta "
                f"{chk.get('committed_delta')} != recomputed "
                f"{chk.get('recomputed')} — recomputed value used")

    # Displacement: cts_iso materially different from refval — the
    # legalization-free property is input-dependent; a finding.
    d_rv = ((displacement.get("refval") or {}).get("displacement") or {})
    d_ci = ((displacement.get("cts_iso") or {}).get("displacement") or {})
    if (d_rv.get("parse_status") in ("ok", "partial")
            and d_ci.get("parse_status") in ("ok", "partial")):
        diffs = [
            k for k in ("total_displacement_um",
                        "average_displacement_um",
                        "max_displacement_um",
                        "delta_hpwl_percent")
            if d_rv.get(k) != d_ci.get(k)
        ]
        if diffs:
            add("displacement", "cts_iso displacement differs from "
                f"refval on {diffs}: refval="
                f"{d_rv.get('total_displacement_um')}um/"
                f"{d_rv.get('delta_hpwl_percent')}% vs cts_iso="
                f"{d_ci.get('total_displacement_um')}um/"
                f"{d_ci.get('delta_hpwl_percent')}%")

    # check_placement nonzero verdict on any DEF.
    for leg_key in ("refval", "cts_iso"):
        chk = ((displacement.get(leg_key) or {})
               .get("check_placement") or {})
        if chk.get("violations") not in (None, 0):
            add("displacement", f"{leg_key}: check_placement "
                f"violations={chk.get('violations')}")

    # -allow_congestion GR finished with reported overflow (baseline
    # legs only — guide-iso has no global_route).
    for leg_key in ("refval", "cts_iso"):
        leg = (routing.get(leg_key) or {})
        statuses = leg.get("stage_statuses") or {}
        if statuses.get("global_route") != "completed":
            continue
        log_path = leg.get("log_path")
        if not log_path:
            continue
        text = read_text(HERE / log_path)
        hits = [ln.strip() for ln in text.splitlines()
                if re.search(r"(?i)overflow", ln)][:3]
        if hits:
            add(leg_key, "global_route reported overflow: "
                + " | ".join(hits))

    # skipped.txt upstream of a completed stage.
    for leg_key in LEG_KEYS:
        leg = (routing.get(leg_key) or {})
        an_leg = (analysis.get(leg_key) or {})
        if leg.get("skip_reason") and an_leg.get("ran"):
            add("skipped", f"{leg_key}: skipped.txt upstream of a "
                "completed analyze leg — stale-evidence check")

    for leg_key, prefix in (("refval", "chain-refval"),
                            ("guide_iso", "route-guide-iso"),
                            ("cts_iso", "route-cts-iso")):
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

    for leg_key in LEG_KEYS:
        leg = (analysis.get(leg_key) or {})
        prefix = f"analyze.{leg_key}"
        for w in (leg.get("warning_excerpts") or [])[:8]:
            add(prefix, w)
        for g in (leg.get("degraded") or []):
            add(prefix, f"degraded: {g}")
        if leg.get("skipped_reason"):
            add(prefix, f"skipped: {leg['skipped_reason']}")
        cen = leg.get("census") or {}
        if cen.get("parse_status") not in (None, "ok", "partial"):
            add(prefix, f"instance census parse_status="
                f"{cen.get('parse_status')}")
        chk = leg.get("check_placement") or {}
        if chk.get("violations") not in (None, 0):
            add(prefix, f"check_placement violations="
                f"{chk.get('violations')}")

    for n in ((comparison or {}).get("notes") or []):
        add("compare", n)
    return warns[:30]


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    comp = read_json(COMPARISON_JSON)
    comparison = comp if isinstance(comp, dict) else {}

    chains = comparison.get("chains") or {}
    routing = comparison.get("routing") or {}
    guides = comparison.get("guides") or {}
    displacement = comparison.get("displacement") or {}
    cts_comparison = comparison.get("cts_comparison") or {}
    analysis = comparison.get("analysis") or {}
    comp_inner = comparison.get("comparison") or {}
    metrics = comp_inner.get("metrics") or {}
    skew_shift = comp_inner.get("skew_shift") or {}
    completion_matrix = comp_inner.get("completion_matrix") or {}
    runtimes = comp_inner.get("runtimes") or {}
    decomposition = comparison.get("decomposition") or {}
    drift = comparison.get("drift") or {}

    fbc = comparison.get("first_blocking")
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
                "output_parse", "both",
                "completion_matrix: classifier/census inconsistency: "
                "class none with matrix gaps "
                f"{gaps[:8]}",
            )

    census = {
        "probe": PROBE_NAME,
        "generated_at": iso_now(),
        "environment": build_environment(),
        "inputs": artifacts,
        "chains": chains,
        "routing": {
            "refval": _project_routing_leg(routing.get("refval")),
            "guide_iso": _project_routing_leg(routing.get("guide_iso")),
            "cts_iso": _project_routing_leg(routing.get("cts_iso")),
            "comparison": routing.get("comparison"),
        },
        "guides": guides,
        "displacement": displacement,
        "cts_comparison": cts_comparison,
        "analysis": {
            "refval": _project_analysis_leg(analysis.get("refval")),
            "guide_iso": _project_analysis_leg(analysis.get("guide_iso")),
            "cts_iso": _project_analysis_leg(analysis.get("cts_iso")),
            "tcl_identical_modulo_def_path": analysis.get(
                "tcl_identical_modulo_def_path"),
            "parasitics_commands": analysis.get("parasitics_commands"),
        },
        "comparison": {
            "completion_matrix": completion_matrix,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "runtimes": runtimes,
        },
        "decomposition": decomposition,
        "drift": drift,
        "driving_baseline": comparison.get("driving_baseline"),
        "first_blocking_class": fbc.get("class"),
        "blocking_evidence": fbc.get("evidence"),
        "blocking_leg": fbc.get("leg"),
        "warnings": ((comparison.get("warnings") or [])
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
        return cmd_artifacts()
    if cmd == "cts-iso":
        return cmd_cts_iso()
    if cmd == "guide-iso":
        return cmd_guide_iso()
    if cmd == "compare" or cmd == "comparison":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
