#!/usr/bin/env python3
"""picorv32 (sky130) placement probe for grus-eda — measurement only.

Isolates the placement main effect left unmeasured by the sibling
pico-flow-ablation-probe (committed flow_ablation_probe_census.json)
and compares the two pre-CTS placements directly:

  Part 1 — chain-P: grus-eda `place` on picorv32.floorplan.def ->
  TritonCTS clock_tree_synthesis (generate_cts_ref.sh step-A verbatim
  modulo paths) -> OpenROAD detailed_placement -> global_route ->
  detailed_route -> the identical dual-parasitic-surface analysis.
  Placement main effect = chain-P minus committed chain-refval per
  metric; interaction = ablation residual - placement main effect
  (additivity caveat per metric).

  Part 2 — placement quality: per-net HPWL distribution and 32x32
  bin-density comparison between the grus-eda placement and the
  committed picorv32.placed.def, both measured by one identical
  quality.tcl in the pinned LibreLane container.

Subcommands:

    artifacts   pin + verify every committed input -> artifacts.json
    place       cargo-build-gated grus-eda place stage -> place.json
    compare     parse every capture -> compare/comparison.json
    census      emit the committed placement_probe_census.json

No production code changes; no baseline re-runs (byte-determinism of
the comparison path is proven by the ablation probe); no modification
of sibling emitters, shell probes, or committed censuses.
"""

from __future__ import annotations

import json
import os
import platform
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"

# This file shares its module name with the gf180 helper
# emit_placement_probe.py that emit_flow_integration_probe imports —
# and gf180mcu also has its own emit_flow_integration_probe.py, so
# path precedence must differ per import. Sequence:
#   1. GF180_DIR first so the shim binds the gf180 placement helpers
#      (this probe runs as __main__, leaving the name free);
#   2. HERE first again so the picorv32 sibling emitter wins over
#      gf180's same-named module. efi re-inserts GF180_DIR itself for
#      its own helper imports, and emit_placement_probe then resolves
#      through the seeded sys.modules entry.
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(GF180_DIR))
import emit_placement_probe as _gf180_placement_shim  # noqa: F401
sys.path.insert(0, str(HERE))

import emit_flow_integration_probe as efi

# gf180 helper modules reachable through the sibling emitter's imports.
drt = efi.drt
cts = efi.cts
congestion = efi.congestion
placement = efi.placement
quality = efi.quality

RUNS = HERE / "runs"
DP = RUNS / "placement-probe"
ART_DIR = DP / "artifacts"
PLACE_DIR = DP / "place"
CTS_DIR = DP / "cts-p"
ROUTE_DIR = DP / "route-p"
QUAL_DIR = DP / "quality"
QUAL_LEGS = {
    "ours": QUAL_DIR / "ours",
    "ref": QUAL_DIR / "ref",
}
AN_DIR = DP / "analyze"
AN_P_DIR = AN_DIR / "p"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
DELTAS_TSV = CMP_DIR / "deltas.tsv"
OUT_CENSUS = HERE / "placement_probe_census.json"
SIBLING_CENSUS = HERE / "flow_integration_probe_census.json"
ABLATION_CENSUS = HERE / "flow_ablation_probe_census.json"
PROBE_NAME = "pico-placement-probe"

# place stage (host)
PLACE_DEF = PLACE_DIR / "picorv32.place.def"
PLACE_JSON = PLACE_DIR / "place.json"
PLACE_STDOUT = PLACE_DIR / "place.stdout.log"
PLACE_STDERR = PLACE_DIR / "place.stderr.log"

# cts-p container leg — staged byte-copy of the grus placement DEF
CTS_P_STAGED_DEF = CTS_DIR / "picorv32.place.def"
CTS_P_DEF = CTS_DIR / "picorv32.cts.p.def"
CTS_CENSUS_TXT = CTS_DIR / "cts_census.txt"
CTS_SCALARS = CTS_DIR / "cts_scalars.tcl"
CTS_P_TCL = CTS_DIR / "cts_p.tcl"

# route-p container leg — staged byte-copy of the cts-p DEF
RP_STAGED_DEF = ROUTE_DIR / "picorv32.cts.p.def"
RP_LEGAL_DEF = ROUTE_DIR / "picorv32.legalized.def"
RP_GUIDE = ROUTE_DIR / "picorv32.p.guide"
RP_ROUTED_DEF = ROUTE_DIR / "picorv32.drt.p.def"
RP_DRC = ROUTE_DIR / "picorv32.drt.p.drc.rpt"
RP_ANT = ROUTE_DIR / "picorv32.antenna.p.rpt"
RP_TCL = ROUTE_DIR / "route_p.tcl"

# quality container legs — staged byte-copies of the two pre-CTS
# placements; each leg emits nets.tsv / insts.tsv / quality_scalars.tcl
QUAL_STAGED_DEF = "picorv32.placement.def"
QUAL_NETS = "nets.tsv"
QUAL_INSTS = "insts.tsv"
QUAL_SCALARS = "quality_scalars.tcl"
QUAL_TCL = "quality.tcl"
QUAL_SOURCES = {"ours": PLACE_DEF, "ref": efi.PLACED_DEF}

# Committed files / oracles — identical bindings to the sibling probe
# plus the pre-CTS constraint set (authoring-time sha256 pin: no
# committed census records picorv32.sdc).
IMAGE = efi.IMAGE
PDK_HOST_ROOT = efi.PDK_HOST_ROOT
SKY130_DIR = efi.SKY130_DIR
SC_DIR = efi.SC_DIR
LIB = efi.LIB
LEF = efi.LEF
TLEF = efi.TLEF
RCX_RULES = efi.RCX_RULES
CTS_SDC = efi.CTS_SDC
REF_JSON = efi.REF_JSON
CTS_REF_JSON = efi.CTS_REF_JSON
FLOORPLAN_DEF = efi.FLOORPLAN_DEF
PLACED_DEF = efi.PLACED_DEF
CTS_DEF_COMMITTED = efi.CTS_DEF_COMMITTED
SDC = HERE / "picorv32.sdc"
PINNED_SDC_SHA256 = (
    "9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1"
)

GRUS = efi.GRUS
PROBE_TIMEOUT_S = efi.PROBE_TIMEOUT_S
TARGET_DENSITY = efi.TARGET_DENSITY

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
via_names_meaning_sky130 = efi.via_names_meaning_sky130
def_metrics_sky130 = efi.def_metrics_sky130
_oracle_json = efi._oracle_json
_def_counts_actual = efi._def_counts_actual
inum = efi.inum
fnum = efi.fnum
probe_warnings = efi.probe_warnings
first_error_with_stream = efi.first_error_with_stream
parse_check_placement = efi.parse_check_placement
parse_placement_analysis = efi.parse_placement_analysis
parse_place_metrics = efi.parse_place_metrics
logical_argv = efi.logical_argv
parse_cts_stdout = efi.parse_cts_stdout
parse_load_phases = efi.parse_load_phases
parse_report_json = efi.parse_report_json
cts_first_error = efi.cts_first_error
parse_scalars = efi.parse_scalars
parse_census_file = efi.parse_census_file
parse_report_surface = cts.parse_report_surface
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
_analysis_process_status = efi._analysis_process_status
METRIC_KEYS = efi.METRIC_KEYS
ANALYZE_STAGES = efi.ANALYZE_STAGES
ANALYZE_A_STAGES = efi.ANALYZE_A_STAGES
ANALYZE_B_STAGES = efi.ANALYZE_B_STAGES
RE_LEF_SKIP = placement.RE_LEF_SKIP

NOT_RUN = [
    "production_rust_changes",
    "parameter_or_algorithm_tuning",
    "existing_harness_or_census_modification (sibling probe + "
    "gf180 probes untouched)",
    "reference_artifact_regeneration (generate_ref.sh, "
    "generate_cts_ref.sh, generate_drt_ref.sh, "
    "generate_guide_ours_spef.sh never invoked)",
    "baseline_chain_reruns (committed chain-refval / chain-ours "
    "values reused with provenance — byte-determinism proven by the "
    "ablation probe)",
    "full_factorial_interaction_chains (interaction terms come from "
    "subtraction with the additivity caveat only)",
    "grus_eda_cts_on_grus_placement (already measured as "
    "chain-cts-iso)",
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
]

BLOCKING_CLASSES = {
    "none",
    "artifact_acquisition",
    "container_handoff",
    "place",
    "tritoncts_cts",
    "detailed_placement",
    "global_route",
    "drt_input",
    "drt_run",
    "placement_quality",
    "analysis",
    "output_parse",
}

BLOCKING_LEGS = {
    "place", "cts_p", "route_p", "quality_ours", "quality_ref",
    "analyze_p", "both", None,
}

ADDCT_CAVEAT = (
    "additivity_assumed: interaction = ablation_residual - "
    "placement_main_effect assumes stage effects add. chain-P "
    "measures the placement main effect under the OpenROAD "
    "downstream tail (TritonCTS + detailed_placement + "
    "global_route + detailed_route), not under grus-eda "
    "CTS/guides — cross-tool interaction terms remain unmeasured."
)

DRIVING_BASELINE_NOTE = (
    "committed chain-refval / chain-ours values used for baseline "
    "terms and interaction arithmetic — labeled "
    "refval_committed / ablation_residual, never merged into this "
    "probe's measured fields"
)

# cts-p stage markers — generate_cts_ref.sh step A re-bracketed.
CTS_P_STAGES = [
    "read_inputs",
    "clock_tree_synthesis",
    "repair_clock_nets",
    "parasitics_placement",
    "report_surface",
    "cts_census",
    "write_def",
]
CTS_P_REQUIRED = [
    "clock_tree_synthesis", "repair_clock_nets", "report_surface",
    "write_def",
]
RE_CTS_BEFORE = re.compile(r"^CTS-BEFORE (\S+)\s*$", re.M)
RE_CTS_TIME = re.compile(r"^CTS-TIME (\S+?)_ms (\d+)\s*$", re.M)
RE_CTS_FATAL = re.compile(
    r"(?i)(fatal|invalid command name|error:|exception|traceback)"
)

# quality.tcl stage markers.
QUALITY_STAGES = [
    "read_inputs",
    "parasitics_placement",
    "clock_pins",
    "nets_dump",
    "insts_dump",
    "scalars",
]
RE_QUALITY_BEFORE = re.compile(r"^QUALITY-BEFORE (\S+)\s*$", re.M)
RE_QUALITY_TIME = re.compile(r"^QUALITY-TIME (\S+?)_ms (\d+)\s*$", re.M)
QUALITY_INT_KEYS = {
    "n_clk_pins", "signal_nets", "def_components", "insts_total",
    "insts_skipped", "clock_nets", "core_bbox_rows",
    "core_bbox_xmin", "core_bbox_ymin", "core_bbox_xmax",
    "core_bbox_ymax", "die_area_dbu",
}

# GRT (global_route) INFO-level census — the sibling warning census
# only covers WARNING/ERROR; GRT-0101 overflow tables are INFO.
RE_GRT_CODE = re.compile(r"\[(?:INFO|WARNING|ERROR) (GRT-\d+)\]")
RE_GRT_0101 = re.compile(r"\[INFO GRT-0101\]")
RE_GRT_0096 = re.compile(r"\[INFO GRT-0096\]")
# Final congestion report rows, e.g.:
#   met1             42825         20483           47.83%             0 /  0 /  0
#   Total           169165         49496           29.26%             0 /  0 /  0
RE_GRT_TABLE_ROW = re.compile(
    r"^\s*(\S+)\s+(\d+)\s+(\d+)\s+([\d.]+)%\s+"
    r"(\d+)\s*/\s*(\d+)\s*/\s*(\d+)\s*$"
)
RE_OVERFLOW = re.compile(r"overflow", re.I)
RE_DRT_BEFORE_GR = re.compile(r"^DRT-BEFORE global_route\s*$", re.M)
RE_DRT_TIME_DR = re.compile(r"^DRT-TIME detailed_route_ms\b", re.M)

GRID_N = 32


def _expected_hpwl() -> dict:
    """Integrity cross-check targets derived from committed sources —
    never hand-written: ref total from picorv32.reference.json
    (placed_hpwl_dbu, itself reproduced by the sibling census
    hpwl.ref_recomputed), ours total from the sibling census
    hpwl.ours.hpwl_dbu (the committed place-DEF recompute), signal
    net count from reference.json."""
    ref_json = _oracle_json(REF_JSON)
    sib = _sibling_census()
    hpwl = (sib or {}).get("hpwl") or {}
    ours = hpwl.get("ours") or {}
    ref_rec = hpwl.get("ref_recomputed") or {}
    return {
        "ref_hpwl_dbu": (
            ref_json.get("placed_hpwl_dbu")
            if ref_json.get("placed_hpwl_dbu") is not None
            else ref_rec.get("hpwl_dbu")
        ),
        "ours_hpwl_dbu": ours.get("hpwl_dbu"),
        "signal_nets": ref_json.get("signal_nets"),
    }


# ---------------------------------------------------------------------------
# inputs / artifacts — sha256 oracle resolution from the committed sibling
# census, content checks vs the committed oracle JSONs, never regenerate
# ---------------------------------------------------------------------------


def _sibling_census() -> dict:
    data = read_json(SIBLING_CENSUS)
    return data if isinstance(data, dict) else {}


def _ablation_census() -> dict:
    data = read_json(ABLATION_CENSUS)
    return data if isinstance(data, dict) else {}


def _sibling_oracle_shas() -> dict:
    """{key: sha256} from the committed sibling census inputs.files[]."""
    data = _sibling_census()
    files = ((data or {}).get("inputs") or {}).get("files") or []
    out = {}
    for f in files:
        k = f.get("key")
        s = f.get("sha256")
        if k and s:
            out[k] = s
    return out


def input_specs():
    """The pinned inputs (census.md pin table): 3 PDK files + stamped
    OpenRCX rules, four committed oracle JSONs (self-hash, no
    expected value), picorv32.sdc (authoring-time sha256 pin — no
    census records it), picorv32.cts.sdc + the two pre-CTS DEFs +
    the committed post-CTS DEF (sha256 oracle + content check)."""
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
        {"group": "committed_oracle",
         "key": "flow_ablation_probe_census.json",
         "logical_path": logical_path(ABLATION_CENSUS),
         "host_path": ABLATION_CENSUS,
         "container_path": placement.container_path(ABLATION_CENSUS)},
        {"group": "committed_oracle", "key": "picorv32.reference.json",
         "logical_path": logical_path(REF_JSON), "host_path": REF_JSON,
         "container_path": placement.container_path(REF_JSON)},
        {"group": "committed_oracle",
         "key": "picorv32.cts.reference.json",
         "logical_path": logical_path(CTS_REF_JSON),
         "host_path": CTS_REF_JSON,
         "container_path": placement.container_path(CTS_REF_JSON)},
        {"group": "committed", "key": "picorv32.sdc",
         "logical_path": logical_path(SDC), "host_path": SDC,
         "container_path": placement.container_path(SDC),
         "sha_oracle": True},
        {"group": "committed", "key": "picorv32.cts.sdc",
         "logical_path": logical_path(CTS_SDC), "host_path": CTS_SDC,
         "container_path": placement.container_path(CTS_SDC),
         "sha_oracle": True},
        {"group": "direct_input", "key": "picorv32.floorplan.def",
         "logical_path": logical_path(FLOORPLAN_DEF),
         "host_path": FLOORPLAN_DEF,
         "container_path": placement.container_path(FLOORPLAN_DEF),
         "sha_oracle": True},
        {"group": "direct_input", "key": "picorv32.placed.def",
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
      sha256_oracle — {"expected","match","reason"?} for sha_oracle
                      specs resolved from the committed sibling census
                      (picorv32.sdc uses the authoring-time pin), or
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
        if key == "picorv32.sdc":
            expected = PINNED_SDC_SHA256
            oracle_source = (
                "authoring-time pin; picorv32.sdc is git-tracked — "
                "regenerate/verify via git"
            )
        else:
            expected = oracle_shas.get(key)
            oracle_source = ("flow_integration_probe_census.json "
                             "inputs.files[].sha256")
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
                "oracle_source": oracle_source,
            }

    content = None
    if group in ("direct_input",):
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
    oracle_shas = _sibling_oracle_shas()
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
    """Guard for the host place stage: the artifacts verdict must be
    ok and every pinned input must still exist on disk."""
    if artifacts_verdict_now() != "ok":
        return ("artifacts verdict != ok — run "
                "placement_probe.sh artifacts first")
    missing = [
        spec["logical_path"] for spec in input_specs()
        if not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


# ---------------------------------------------------------------------------
# place — grus-eda placement (host), efi._run_place re-bound to this
# probe's paths; verbatim argv, zero flag overrides
# ---------------------------------------------------------------------------


def _place_build() -> tuple:
    """cargo-build capture written by the shell phase into PLACE_DIR."""
    be_s = read_text(PLACE_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    return build_exit, _build_block(build_exit,
                                    PLACE_DIR / "cargo-build.log")


def _run_place(build: dict) -> dict:
    """grus-eda place on picorv32.floorplan.def — the sibling probe's
    exact invocation (efi._run_place), re-bound to this probe's dirs."""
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
    reason = host_inputs_reason()
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not FLOORPLAN_DEF.is_file():
        rec["reason"] = "input_def_missing"
        rec["first_error"] = f"committed input absent: {FLOORPLAN_DEF}"
        rec["first_error_source"] = "guard"
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "place",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--def", str(FLOORPLAN_DEF),
        "--out-def", str(PLACE_DEF),
        "--target-density", TARGET_DENSITY,
    ]
    inputs = [
        _input_stamp("def", FLOORPLAN_DEF),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
    ]
    rec = _stage_rec(
        "place", logical_argv(args), inputs,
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
    m = RE_LEF_SKIP.search(err_text)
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


def cmd_place() -> int:
    _be, build = _place_build()
    _run_place(build)
    return 0


# ---------------------------------------------------------------------------
# cts-p — TritonCTS on the grus-eda placement (container leg).
# parse_cts_p ports generate_cts_ref.sh step B: regexes over the
# transcript + census/scalar cross-checks -> the
# picorv32.cts.reference.json field set, degrade-not-fail.
# ---------------------------------------------------------------------------


def _marker_stages(log_text: str, before_re, time_re) -> dict:
    befores = set(before_re.findall(log_text))
    times = dict(time_re.findall(log_text))
    out = {}
    for stage in CTS_P_STAGES:
        out[stage] = {
            "present": stage in befores,
            "completed": stage in times,
            "elapsed_ms": inum(times.get(stage)),
        }
    return out


def _cts_p_fatals(log_text: str) -> list:
    out = []
    for ln in log_text.splitlines():
        if RE_CTS_FATAL.search(ln):
            out.append(ln.strip()[:240])
            if len(out) >= 5:
                break
    return out


def parse_cts_p() -> dict:
    """chains.cts_p record: staged input, Tcl stamp, openroad capture,
    CTS-TIME stage table, tritoncts_acceptance, the parsed CTS record
    (picorv32.cts.reference.json field set), cts_comparison vs the
    committed oracle, output stamps, fatal lines, parse_status."""
    cap = cap_exit(CTS_DIR, "openroad_cts")
    log_text = cap["log_text"]
    skip = read_text(CTS_DIR / "skipped.txt").strip()

    staged = {
        "source_path": logical_path(PLACE_DEF),
        "source_sha256": (
            sha256_file(PLACE_DEF) if PLACE_DEF.is_file() else None),
        "source_bytes": (
            PLACE_DEF.stat().st_size if PLACE_DEF.is_file() else None),
        "path": (rel_design(CTS_P_STAGED_DEF)
                 if CTS_P_STAGED_DEF.is_file() else None),
        "bytes": (CTS_P_STAGED_DEF.stat().st_size
                  if CTS_P_STAGED_DEF.is_file() else None),
        "sha256": (sha256_file(CTS_P_STAGED_DEF)
                   if CTS_P_STAGED_DEF.is_file() else None),
        "matches_source": None,
    }
    if staged["sha256"] and staged["source_sha256"]:
        staged["matches_source"] = (
            staged["sha256"] == staged["source_sha256"])

    rec = {
        "leg": "cts_p",
        "ran": False,
        "skip_reason": skip or None,
        "staged_input": staged,
        "tcl": ({"path": rel_design(CTS_P_TCL),
                 "sha256": sha256_file(CTS_P_TCL)}
                if CTS_P_TCL.is_file() else None),
        "openroad_cts": {
            "command": cap["command"],
            "exit_code": cap["exit_code"],
            "runtime_s": cap["runtime_s"],
            "log_path": cap["log_path"],
            "log_present": bool(cap["log_text"]),
        },
        "openroad_version": None,
        "version_path": None,
        "container_reexec": {"ran": False, "exit": None,
                             "runtime_s": None, "log_path": None},
        "stages": {},
        "last_completed_stage": None,
        "tritoncts_acceptance": {
            "accepted": None,
            "stages_completed": [],
            "last_completed_stage": None,
            "openroad_exit": None,
            "cts_def": None,
            "census_parsed": None,
            "evidence": None,
        },
        "cts": None,
        "cts_comparison": None,
        "outputs": {
            "cts_def": None, "census": None, "scalars": None,
        },
        "fatal": [],
        "checks": {},
        "parse_status": "not_run",
    }

    ver = CTS_DIR / "openroad.version.txt"
    if ver.is_file():
        lines = read_text(ver).splitlines()
        rec["openroad_version"] = lines[0].strip() if lines else None
        rec["version_path"] = rel_design(ver)
    rex = reexec_block(CTS_DIR)
    rec["container_reexec"] = {
        "ran": rex.get("ran"),
        "exit": rex.get("exit_code"),
        "runtime_s": rex.get("runtime_s"),
        "log_path": rex.get("log_path"),
    }
    rec["outputs"] = {
        "cts_def": _file_stamp(CTS_P_DEF),
        "census": _file_stamp(CTS_CENSUS_TXT),
        "scalars": _file_stamp(CTS_SCALARS),
    }

    if not cap["exit_present"]:
        rec["parse_status"] = "skipped" if skip else "not_run"
        return rec
    rec["ran"] = True
    rec["fatal"] = _cts_p_fatals(log_text)

    stages = _marker_stages(log_text, RE_CTS_BEFORE, RE_CTS_TIME)
    rec["stages"] = stages
    done = [s for s in CTS_P_STAGES if stages[s]["completed"]]
    rec["last_completed_stage"] = done[-1] if done else None

    # --- step-B port: transcript regexes + census/scalars cross-checks.
    surf = parse_report_surface(log_text)
    checks = dict(surf["checks"])

    scalars_raw = parse_scalars(CTS_SCALARS)
    INT_KEYS = {"def_components", "def_signal_nets", "sink_pins",
                "clock_net_count", "clock_net_hpwl_dbu"}
    FLOAT_KEYS = {"wcs_setup", "wcs_hold", "lat_max", "lat_min"}
    scalars = {}
    for k, v in scalars_raw.items():
        if k in INT_KEYS:
            scalars[k] = inum(v)
        elif k in FLOAT_KEYS:
            scalars[k] = fnum(v)
        else:
            scalars[k] = v

    census_agg = parse_census_file(CTS_CENSUS_TXT)
    rep = surf["surface"]
    report_cts = rep.get("report_cts") or {}
    cells_used = rep.get("cells_used") or {}
    dummys_used = rep.get("dummys_used") or {}
    dummy_sum = sum(dummys_used.values()) if dummys_used else None
    buffers_ins = report_cts.get("buffers_inserted")
    sinks_rep = report_cts.get("sinks")
    inserted = (
        census_agg.get("total")
        if census_agg.get("parse_status") != "missing" else None
    )

    # Step-B cross-checks — records, never aborts.
    checks["inserted_eq_buffers_plus_dummys"] = (
        inserted == buffers_ins + dummy_sum
        if (inserted is not None and buffers_ins is not None
            and dummy_sum is not None) else None
    )
    checks["census_tree_eq_cells_used"] = (
        (census_agg.get("tree") or {}) == cells_used
        if (census_agg.get("parse_status") != "missing" and cells_used)
        else None
    )
    checks["census_dummy_eq_dummys_used"] = (
        (census_agg.get("dummy") or {}) == dummys_used
        if (census_agg.get("parse_status") != "missing"
            and dummys_used is not None) else None
    )
    checks["dummy_total_eq_report_dummys"] = (
        rep.get("dummy_loads_inserted") == dummy_sum
        if (rep.get("dummy_loads_inserted") is not None
            and dummy_sum is not None) else None
    )
    checks["sink_pins_eq_report_sinks"] = (
        scalars.get("sink_pins") == sinks_rep
        if scalars.get("sink_pins") is not None and sinks_rep is not None
        else None
    )
    skew_rep = rep.get("skew_tables") or {}
    wcs_checks = {}
    for kind in ("setup", "hold"):
        wcs = scalars.get(f"wcs_{kind}")
        rep_skew = (skew_rep.get(kind) or {}).get("skew")
        wcs_checks[kind] = (
            abs(wcs - rep_skew) <= 1e-4
            if wcs is not None and rep_skew is not None else None
        )
    checks["wcs_eq_report_skew"] = wcs_checks
    rec["checks"] = checks

    cts_rec = {
        "design": "picorv32",
        "clock": rep.get("clock"),
        "cts_root_buf": rep.get("root_buf"),
        "cts_buf_list": rep.get("buf_list"),
        "cts_wire_unit": rep.get("wire_unit"),
        "inserted_instances": inserted,
        "tree_buffers": cells_used or None,
        "dummy_loads": dummys_used or None,
        "clock_subnets": report_cts.get("clock_subnets"),
        "sinks": sinks_rep,
        "tree_depth": rep.get("tree_depth"),
        "avg_sink_wirelength_um": rep.get("avg_sink_wirelength_um"),
        "clock_net_wirelength_um": (
            round(scalars["clock_net_hpwl_dbu"] / 1000.0, 6)
            if scalars.get("clock_net_hpwl_dbu") is not None else None
        ),
        "clock_net_wirelength_basis": "hpwl",
        "skew_setup_ns": scalars.get("wcs_setup"),
        "skew_hold_ns": scalars.get("wcs_hold"),
        "latency_max_ns": scalars.get("lat_max"),
        "latency_min_ns": scalars.get("lat_min"),
        "def_components": scalars.get("def_components"),
        "def_signal_nets": scalars.get("def_signal_nets"),
        "report_cts": report_cts or None,
        "instance_census": census_agg,
        "scalars": scalars,
        "checks": checks,
    }
    rec["cts"] = cts_rec
    rec["cts_comparison"] = build_cts_comparison(cts_rec)

    # --- tritoncts_acceptance: the Q1 verdict, evidence-bearing.
    cts_def_ok = bool((rec["outputs"]["cts_def"] or {}).get("sha256"))
    census_ok = census_agg.get("parse_status") == "ok"
    scalars_ok = bool(scalars)
    required_done = all(stages[s]["completed"] for s in CTS_P_REQUIRED)
    accepted = bool(
        cap["exit_code"] == 0 and required_done and cts_def_ok
        and census_ok and scalars_ok
    )
    last_time = None
    for ln in reversed(log_text.splitlines()):
        if RE_CTS_TIME.match(ln):
            last_time = ln.strip()[:200]
            break
    evidence = (
        f"openroad_cts exit={cap['exit_code']}; "
        f"stages_completed={done}; last_completed={rec['last_completed_stage']}; "
        f"cts_def={'present' if cts_def_ok else 'missing'}; "
        f"census_parsed={census_ok}; scalars={'present' if scalars_ok else 'missing'}"
    )
    if last_time:
        evidence += f"; last marker: {last_time}"
    if not accepted:
        tail = log_tail(CTS_DIR / "openroad_cts.log") or ""
        if tail:
            evidence += f"; log tail: {tail[:600]}"
    rec["tritoncts_acceptance"] = {
        "accepted": accepted,
        "stages_completed": done,
        "last_completed_stage": rec["last_completed_stage"],
        "openroad_exit": cap["exit_code"],
        "cts_def": rec["outputs"]["cts_def"],
        "census_parsed": census_ok,
        "scalars_parsed": scalars_ok,
        "evidence": evidence,
    }

    core_fields = (
        "clock", "cts_root_buf", "inserted_instances", "tree_depth",
        "clock_net_wirelength_um", "def_components",
    )
    core_ok = all(cts_rec.get(k) is not None for k in core_fields)
    if accepted and core_ok:
        rec["parse_status"] = "ok"
    elif cap["exit_code"] == 0:
        rec["parse_status"] = "partial"
    else:
        rec["parse_status"] = "failed"
    return rec


def build_cts_comparison(cts_rec: dict) -> dict:
    """chains.cts_p.cts vs committed picorv32.cts.reference.json —
    per-field {ours_p, reference, delta}; descriptive (a different
    placement legitimately produces a different tree)."""
    ref = _oracle_json(CTS_REF_JSON)
    fields = [
        "clock", "cts_root_buf", "cts_buf_list", "cts_wire_unit",
        "inserted_instances", "tree_buffers", "dummy_loads",
        "clock_subnets", "sinks", "tree_depth",
        "avg_sink_wirelength_um", "clock_net_wirelength_um",
        "skew_setup_ns", "skew_hold_ns",
        "latency_min_ns", "latency_max_ns",
        "def_components", "def_signal_nets",
    ]
    out = {}
    for f in fields:
        o = (cts_rec or {}).get(f)
        r = ref.get(f)
        numeric = (
            isinstance(o, (int, float)) and not isinstance(o, bool)
            and isinstance(r, (int, float)) and not isinstance(r, bool)
        )
        out[f] = {
            "ours_p": o,
            "reference": r,
            "delta": (round(o - r, 6) if numeric else None),
        }
    out["note"] = (
        "ours_p is the chain-P TritonCTS record on the grus-eda "
        "placement; reference is the committed "
        "picorv32.cts.reference.json on picorv32.placed.def — a "
        "different placement legitimately produces a different "
        "tree; deltas are descriptive, not error metrics"
    )
    return out


# ---------------------------------------------------------------------------
# routing leg p — chain-refval skeleton verbatim modulo substituted
# path tokens (route_p.tcl), plus the GRT INFO-level congestion parse
# ---------------------------------------------------------------------------


ROUTING_LEGS = {
    "p": {
        "dir": ROUTE_DIR,
        "drt_variant": "baseline",
        "first_phase": "global_route",
        "stage_order": ["read_inputs", "detailed_placement",
                        "global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["global_route", "detailed_route",
                          "check_antennas"],
        "input_markers": ["global_route"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "route_p.tcl",
        "def_out_name": "picorv32.drt.p.def",
        "drc_name": "picorv32.drt.p.drc.rpt",
        "antenna_name": "picorv32.antenna.p.rpt",
        "staged_def_name": "picorv32.cts.p.def",
        "input_def_src": CTS_P_DEF,
        "input_def_role": (
            "chain-P TritonCTS post-CTS DEF "
            "(byte-copy staged as picorv32.cts.p.def)"),
        "guide_src": RP_GUIDE,
        "guide_role": "output",
        "legal_def_name": "picorv32.legalized.def",
    },
}


def _grt_congestion_table(window: list, i: int) -> dict:
    """The non-coded table block following a `[INFO GRT-0096]` line —
    verbatim excerpt plus tolerant row parse; null-ish fields where
    the format deviates (the raw excerpt is always kept)."""
    excerpt_lines = []
    rows = []
    for j in range(i + 1, len(window)):
        tl = window[j]
        if tl.lstrip().startswith("["):
            break
        if not tl.strip():
            continue
        excerpt_lines.append(tl.rstrip())
        m = RE_GRT_TABLE_ROW.match(tl)
        if m:
            rows.append({
                "layer": m.group(1),
                "resource": inum(m.group(2)),
                "demand": inum(m.group(3)),
                "usage_pct": fnum(m.group(4)),
                "max_h": inum(m.group(5)),
                "max_v": inum(m.group(6)),
                "total_overflow": inum(m.group(7)),
            })
    return {
        "excerpt": "\n".join(excerpt_lines)[:2000] or None,
        "rows": rows,
        "rows_parsed": len(rows),
    }


def parse_grt_log(log_text: str) -> dict:
    """GRT INFO-level census inside the global_route window — the
    sibling warning census only covers WARNING/ERROR; GRT-0101
    overflow tables are INFO (analysis.md). In this OpenROAD build
    GRT-0101 is the "running extra iterations" marker and the
    Layer/Resource/Demand/Usage/Max-H-V-Overflow table is emitted
    under the following [INFO GRT-0096] final congestion report —
    each GRT-0101 is associated with the next GRT-0096 table in the
    window, and every GRT-0096 table is also recorded standalone."""
    out = {
        "window_found": False,
        "grt_code_census": {},
        "grt_0101_count": 0,
        "grt_0101_tables": [],
        "congestion_reports": [],
        "overflow_lines": [],
        "overflow_line_count": 0,
    }
    if not log_text:
        return out
    lines = log_text.splitlines()
    i0 = i1 = None
    for i, ln in enumerate(lines):
        if i0 is None and RE_DRT_BEFORE_GR.match(ln):
            i0 = i
        if RE_DRT_TIME_DR.match(ln):
            i1 = i
            break
    if i0 is None or i1 is None or i1 <= i0:
        return out
    out["window_found"] = True
    window = lines[i0:i1]
    text = "\n".join(window)

    census = {}
    for code in RE_GRT_CODE.findall(text):
        census[code] = census.get(code, 0) + 1
    out["grt_code_census"] = dict(sorted(census.items()))

    g0101_idx = [i for i, ln in enumerate(window)
                 if RE_GRT_0101.search(ln)]
    g0096_idx = [i for i, ln in enumerate(window)
                 if RE_GRT_0096.search(ln)]
    out["grt_0101_count"] = len(g0101_idx)

    reports = []
    for i in g0096_idx:
        tbl = _grt_congestion_table(window, i)
        tbl["line_index"] = i
        reports.append(tbl)
    out["congestion_reports"] = reports

    for i in g0101_idx:
        nxt = next((t for t in reports if t["line_index"] > i), None)
        out["grt_0101_tables"].append({
            "grt_0101_line": window[i].strip()[:240],
            "congestion_report_line_index": (
                nxt["line_index"] if nxt else None),
            "excerpt": (nxt or {}).get("excerpt"),
            "rows": (nxt or {}).get("rows") or [],
            "rows_parsed": (nxt or {}).get("rows_parsed") or 0,
        })

    ov = [ln.strip()[:240] for ln in window if RE_OVERFLOW.search(ln)]
    out["overflow_line_count"] = len(ov)
    out["overflow_lines"] = ov[:20]
    return out


def parse_routing_leg(leg: str, via_meaning: dict) -> dict:
    """One routing-leg record — emit_flow_ablation_probe.
    parse_routing_leg verbatim (leg-table-driven) plus the GRT
    congestion parse under rec['congestion']."""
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
        "guide": cfg["guide_src"] if cfg["guide_role"] == "output"
        else None,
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
        "congestion": None,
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
    rec["congestion"] = parse_grt_log(cap["log_text"])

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
                metrics["vias_per_name"], metrics["def_vias"],
                via_meaning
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
        "times": "ok" if not missing_ms
        else f"missing:{','.join(missing_ms)}",
        "drc_report": ("ok" if rec["drc_report"] is not None
                       else "missing"),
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
        "congestion": (
            "ok" if (rec["congestion"] or {}).get("window_found")
            else "gr_window_missing"
        ),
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
    legs = {leg: parse_routing_leg(leg, via_meaning)
            for leg in ROUTING_LEGS}
    return {"p": legs["p"]}


# ---------------------------------------------------------------------------
# displacement — DP_BEGIN/DP_END Placement Analysis block inside the
# route-p openroad_drt log (sibling _leg_dp_record, single leg p)
# ---------------------------------------------------------------------------


def _leg_dp_record(dirpath: Path, legal_def: Path) -> dict:
    """The route-p leg's displacement census — the DP_BEGIN/DP_END
    block inside the leg's single openroad_drt.log (generalized
    sibling _leg_dp_record)."""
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
    times_ms = dict(re.findall(r"^DRT-TIME (\S+) (\d+)\s*$", log_text,
                               re.M))
    rec["detailed_placement_ms"] = inum(
        times_ms.get("detailed_placement_ms"))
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


def build_displacement() -> dict:
    return {"p": _leg_dp_record(ROUTE_DIR, RP_LEGAL_DEF)}


# ---------------------------------------------------------------------------
# quality legs — per-net HPWL + per-instance bbox on the two pre-CTS
# placements, one identical quality.tcl per leg
# ---------------------------------------------------------------------------


def _staged_def_info(leg_dir: Path, source: Path,
                     staged_name: str) -> dict:
    staged = leg_dir / staged_name
    info = {
        "path": None,
        "bytes": None,
        "sha256": None,
        "source_path": logical_path(source),
        "source_sha256": (
            sha256_file(source) if source.is_file() else None),
        "matches_source": None,
    }
    if staged.is_file():
        info["path"] = rel_design(staged)
        info["bytes"] = staged.stat().st_size
        info["sha256"] = sha256_file(staged)
        if info["source_sha256"]:
            info["matches_source"] = (
                info["sha256"] == info["source_sha256"])
    return info


def parse_nets_tsv(path: Path):
    """nets.tsv `hpwl_dbu<TAB>nterms<TAB>is_clock<TAB>net_name` rows."""
    out = {"path": rel_design(path) if path.is_file() else None,
           "rows": [], "count": 0, "malformed": 0,
           "parse_status": "missing"}
    if not path.is_file():
        return out
    out["bytes"] = path.stat().st_size
    out["sha256"] = sha256_file(path)
    for line in read_text(path).splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) < 4:
            out["malformed"] += 1
            continue
        hpwl = inum(parts[0])
        nterms = inum(parts[1])
        is_clk = inum(parts[2])
        if hpwl is None or nterms is None or is_clk is None:
            out["malformed"] += 1
            continue
        out["rows"].append({
            "hpwl_dbu": hpwl,
            "nterms": nterms,
            "is_clock": is_clk,
            "net_name": "\t".join(parts[3:]),
        })
    out["count"] = len(out["rows"])
    out["parse_status"] = (
        "ok" if out["malformed"] == 0 else "partial")
    return out


def parse_insts_tsv(path: Path):
    """insts.tsv `master<TAB>x1<TAB>y1<TAB>x2<TAB>y2<TAB>inst_name`."""
    out = {"path": rel_design(path) if path.is_file() else None,
           "rows": [], "count": 0, "malformed": 0,
           "parse_status": "missing"}
    if not path.is_file():
        return out
    out["bytes"] = path.stat().st_size
    out["sha256"] = sha256_file(path)
    for line in read_text(path).splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) < 6:
            out["malformed"] += 1
            continue
        vals = [inum(p) for p in parts[1:5]]
        if any(v is None for v in vals):
            out["malformed"] += 1
            continue
        out["rows"].append({
            "master": parts[0],
            "x1": vals[0], "y1": vals[1], "x2": vals[2], "y2": vals[3],
            "inst_name": "\t".join(parts[5:]),
        })
    out["count"] = len(out["rows"])
    out["parse_status"] = (
        "ok" if out["malformed"] == 0 else "partial")
    return out


def parse_quality_leg(leg: str) -> dict:
    """One quality leg record (census.md chains.quality shape)."""
    leg_dir = QUAL_LEGS[leg]
    src = QUAL_SOURCES[leg]
    cap = cap_exit(leg_dir, "openroad_quality")
    log_text = cap["log_text"]
    skip = read_text(leg_dir / "skipped.txt").strip()

    rec = {
        "leg": leg,
        "ran": False,
        "skip_reason": skip or None,
        "staged_def": _staged_def_info(leg_dir, src, QUAL_STAGED_DEF),
        "tcl": ({"path": rel_design(leg_dir / QUAL_TCL),
                 "sha256": sha256_file(leg_dir / QUAL_TCL)}
                if (leg_dir / QUAL_TCL).is_file() else None),
        "openroad_quality": {
            "command": cap["command"],
            "exit_code": cap["exit_code"],
            "runtime_s": cap["runtime_s"],
            "log_path": cap["log_path"],
            "log_present": bool(cap["log_text"]),
        },
        "openroad_version": None,
        "version_path": None,
        "container_reexec": {"ran": False, "exit": None,
                             "runtime_s": None, "log_path": None},
        "stages": {},
        "last_completed_stage": None,
        "nets": None,
        "insts": None,
        "scalars_path": None,
        "scalars": {},
        "scalars_present": [],
        "def_units_dbu_per_micron": None,
        "warning_error_census": None,
        "coded_lines": 0,
        "warning_excerpts": [],
        "parse_status": "not_run",
    }

    # The quality phase re-execs once for both legs — the reexec
    # capture lives at the phase dir, shared by ours and ref.
    ver = QUAL_DIR / "openroad.version.txt"
    if ver.is_file():
        lines = read_text(ver).splitlines()
        rec["openroad_version"] = lines[0].strip() if lines else None
        rec["version_path"] = rel_design(ver)
    rex = reexec_block(QUAL_DIR)
    rec["container_reexec"] = {
        "ran": rex.get("ran"),
        "exit": rex.get("exit_code"),
        "runtime_s": rex.get("runtime_s"),
        "log_path": rex.get("log_path"),
    }

    if not cap["exit_present"]:
        rec["parse_status"] = "skipped" if skip else "not_run"
        return rec
    rec["ran"] = True

    befores = set(RE_QUALITY_BEFORE.findall(log_text))
    times = dict(RE_QUALITY_TIME.findall(log_text))
    for s in QUALITY_STAGES:
        rec["stages"][s] = {
            "present": s in befores,
            "completed": s in times,
            "elapsed_ms": inum(times.get(s)),
        }
    done = [s for s in QUALITY_STAGES if rec["stages"][s]["completed"]]
    rec["last_completed_stage"] = done[-1] if done else None

    nets = parse_nets_tsv(leg_dir / QUAL_NETS)
    insts = parse_insts_tsv(leg_dir / QUAL_INSTS)
    rows = nets["rows"]
    nets["hpwl_total_dbu"] = sum(r["hpwl_dbu"] for r in rows)
    nets["clock_nets"] = sum(1 for r in rows if r["is_clock"] == 1)
    nets["signal_nets"] = sum(1 for r in rows if r["is_clock"] == 0)
    rec["nets"] = nets

    scal_p = leg_dir / QUAL_SCALARS
    rec["scalars_path"] = (
        {"path": rel_design(scal_p), "bytes": scal_p.stat().st_size,
         "sha256": sha256_file(scal_p)}
        if scal_p.is_file() else None
    )
    scalars_raw = parse_scalars(scal_p)
    scalars = {}
    for k, v in scalars_raw.items():
        if k in QUALITY_INT_KEYS:
            scalars[k] = inum(v)
        else:
            scalars[k] = v
    rec["scalars"] = scalars
    rec["scalars_present"] = sorted(scalars_raw.keys())

    inst_rows = insts["rows"]
    insts["skipped"] = scalars.get("insts_skipped")
    insts["total_tcl"] = scalars.get("insts_total")
    rec["insts"] = insts
    rec["def_units_dbu_per_micron"] = (
        _def_units_or_none(leg_dir / QUAL_STAGED_DEF)
        if (leg_dir / QUAL_STAGED_DEF).is_file() else None
    )

    lines = log_text.splitlines()
    rec["warning_error_census"] = code_census(lines)
    rec["coded_lines"] = sum(1 for ln in lines if LOG_CODES.match(ln))
    rec["warning_excerpts"] = bucket_excerpts(lines, limit=10)

    stages_ok = all(rec["stages"][s]["completed"]
                    for s in QUALITY_STAGES)
    nets_ok = nets["parse_status"] == "ok" and nets["count"] > 0
    insts_ok = insts["parse_status"] == "ok" and insts["count"] > 0
    scal_ok = bool(scalars)
    if (cap["exit_code"] == 0 and stages_ok and nets_ok and insts_ok
            and scal_ok):
        rec["parse_status"] = "ok"
    elif cap["exit_code"] == 0:
        rec["parse_status"] = "partial"
    else:
        rec["parse_status"] = "failed"
    return rec


def _percentile(sorted_vals: list, p: float):
    """Nearest-rank percentile over an ascending-sorted list."""
    n = len(sorted_vals)
    if n == 0:
        return None
    idx = max(0, min(n - 1, int(-(-p * n // 100)) - 1))
    return sorted_vals[idx]


def aggregate_per_net_hpwl(ours_rows: list, ref_rows: list,
                           expected: dict) -> dict:
    """Part-2 per-net HPWL distribution (analysis.md): join on
    net_name, totals, delta distribution, concentration, worst nets,
    clock/signal split, integrity cross-checks."""
    o = {r["net_name"]: r for r in ours_rows}
    r = {r["net_name"]: r for r in ref_rows}
    joined_names = sorted(set(o) & set(r))
    only_ours = sorted(set(o) - set(r))
    only_ref = sorted(set(r) - set(o))

    tot_ours = sum(x["hpwl_dbu"] for x in ours_rows)
    tot_ref = sum(x["hpwl_dbu"] for x in ref_rows)

    deltas = []
    field_mismatch = {"nterms": 0, "is_clock": 0}
    for name in joined_names:
        ro, rr = o[name], r[name]
        if ro["nterms"] != rr["nterms"]:
            field_mismatch["nterms"] += 1
        if ro["is_clock"] != rr["is_clock"]:
            field_mismatch["is_clock"] += 1
        deltas.append({
            "net_name": name,
            "nterms": ro["nterms"],
            "is_clock": ro["is_clock"],
            "hpwl_ours": ro["hpwl_dbu"],
            "hpwl_ref": rr["hpwl_dbu"],
            "delta": ro["hpwl_dbu"] - rr["hpwl_dbu"],
        })

    dv = [d["delta"] for d in deltas]
    abs_v = sorted(abs(x) for x in dv)
    n = len(dv)
    sum_abs = sum(abs_v)
    distribution = {
        "n": n,
        "mean": (round(sum(dv) / n, 3) if n else None),
        "min": min(dv) if dv else None,
        "max": max(dv) if dv else None,
        "sum_abs": sum_abs,
        "sum_pos": sum(x for x in dv if x > 0),
        "sum_neg": sum(x for x in dv if x < 0),
        "median": _percentile(sorted(dv), 50),
        "p90_abs": _percentile(abs_v, 90),
        "p99_abs": _percentile(abs_v, 99),
    }

    by_abs = sorted(deltas, key=lambda d: (-abs(d["delta"]), d["net_name"]))
    concentration = {}
    for label, frac in (("top_1pct", 0.01), ("top_5pct", 0.05),
                        ("top_10pct", 0.10)):
        k = max(1, int(round(frac * n))) if n else 0
        top = by_abs[:k]
        concentration[label] = {
            "nets": k,
            "share_of_sum_abs": (
                round(sum(abs(d["delta"]) for d in top) / sum_abs, 6)
                if sum_abs else None
            ),
        }

    worst = [{
        "net_name": d["net_name"],
        "is_clock": d["is_clock"],
        "nterms": d["nterms"],
        "hpwl_ours": d["hpwl_ours"],
        "hpwl_ref": d["hpwl_ref"],
        "delta": d["delta"],
    } for d in by_abs[:20]]

    split = {}
    for clk in (0, 1):
        sub = [d for d in deltas if d["is_clock"] == clk]
        so = sum(d["hpwl_ours"] for d in sub)
        sr = sum(d["hpwl_ref"] for d in sub)
        delta = so - sr
        split[str(clk)] = {
            "nets": len(sub),
            "hpwl_ours": so,
            "hpwl_ref": sr,
            "delta_dbu": delta,
            "delta_percent": (
                round(delta / sr * 100.0, 4)
                if sr not in (None, 0) else None
            ),
        }

    joined_ours = sum(d["hpwl_ours"] for d in deltas)
    joined_ref = sum(d["hpwl_ref"] for d in deltas)
    joined_delta = joined_ours - joined_ref

    ref_exp = expected.get("ref_hpwl_dbu")
    ours_exp = expected.get("ours_hpwl_dbu")
    sig_exp = expected.get("signal_nets")
    integrity = {
        "ref_total_expected_dbu": ref_exp,
        "ref_total_match": (
            tot_ref == ref_exp if ref_exp is not None else None),
        "ours_total_expected_dbu": ours_exp,
        "ours_total_match": (
            tot_ours == ours_exp if ours_exp is not None else None),
        "ours_total_note": (
            "expected value holds iff the place stage reproduced "
            "the committed place DEF byte-identically — see "
            "place_reproducibility; a mismatch is the drift "
            "finding, not an error"
        ),
        "signal_nets_expected": sig_exp,
        "signal_nets_match": {
            "ours": (len(ours_rows) == sig_exp
                     if sig_exp is not None else None),
            "ref": (len(ref_rows) == sig_exp
                    if sig_exp is not None else None),
        },
        "field_mismatches_on_join": field_mismatch,
    }

    return {
        "nets": {
            "ours": len(ours_rows),
            "ref": len(ref_rows),
            "joined": n,
            "only_in_ours": len(only_ours),
            "only_in_ref": len(only_ref),
            "only_in_ours_examples": only_ours[:5],
            "only_in_ref_examples": only_ref[:5],
        },
        "hpwl_total_dbu": {"ours": tot_ours, "ref": tot_ref},
        "delta_dbu": tot_ours - tot_ref,
        "delta_percent": (
            round((tot_ours - tot_ref) / tot_ref * 100.0, 4)
            if tot_ref else None
        ),
        "joined": {
            "hpwl_total_dbu": {"ours": joined_ours, "ref": joined_ref},
            "delta_dbu": joined_delta,
            "delta_percent": (
                round(joined_delta / joined_ref * 100.0, 4)
                if joined_ref else None
            ),
        },
        "clock_signal_split": split,
        "distribution": distribution,
        "concentration": concentration,
        "worst_nets": worst,
        "integrity": integrity,
        "deltas_rows": deltas,
    }


def resolve_core_bbox(scalars: dict, insts: list):
    """core_bbox per leg: rows union from quality_scalars.tcl when
    present, else the inst-bbox union fallback, else none."""
    keys = ("core_bbox_xmin", "core_bbox_ymin",
            "core_bbox_xmax", "core_bbox_ymax")
    if all(scalars.get(k) is not None for k in keys):
        return {
            "xmin": scalars["core_bbox_xmin"],
            "ymin": scalars["core_bbox_ymin"],
            "xmax": scalars["core_bbox_xmax"],
            "ymax": scalars["core_bbox_ymax"],
            "basis": "rows",
            "core_bbox_rows": scalars.get("core_bbox_rows"),
        }
    if insts:
        xs1 = [i["x1"] for i in insts]
        ys1 = [i["y1"] for i in insts]
        xs2 = [i["x2"] for i in insts]
        ys2 = [i["y2"] for i in insts]
        return {
            "xmin": min(xs1), "ymin": min(ys1),
            "xmax": max(xs2), "ymax": max(ys2),
            "basis": "inst_union",
            "core_bbox_rows": scalars.get("core_bbox_rows"),
        }
    return {
        "xmin": None, "ymin": None, "xmax": None, "ymax": None,
        "basis": "none",
        "core_bbox_rows": scalars.get("core_bbox_rows"),
    }


def _bin_density_one(insts: list, bbox: dict) -> dict:
    """32x32 overlap-weighted utilization over the core bbox
    (analysis.md)."""
    if bbox.get("xmin") is None:
        return {
            "grid": {"nx": GRID_N, "ny": GRID_N,
                     "core_bbox_dbu": None,
                     "core_bbox_basis": bbox.get("basis")},
            "utilization": {"max": None, "mean": None, "p95": None,
                            "overall": None},
            "bins": None,
            "top_bins": [],
            "inst_area_total_dbu2": None,
            "core_area_dbu2": None,
        }
    x0, y0 = bbox["xmin"], bbox["ymin"]
    x1, y1 = bbox["xmax"], bbox["ymax"]
    w = x1 - x0
    h = y1 - y0
    bw = w / GRID_N
    bh = h / GRID_N
    bin_area = bw * bh
    core_area = w * h

    util = [[0.0] * GRID_N for _ in range(GRID_N)]
    inst_area = 0
    for it in insts:
        ix1, iy1, ix2, iy2 = it["x1"], it["y1"], it["x2"], it["y2"]
        iw = ix2 - ix1
        ih = iy2 - iy1
        if iw <= 0 or ih <= 0:
            continue
        inst_area += iw * ih
        i_lo = max(0, min(GRID_N - 1, int((ix1 - x0) / bw)))
        i_hi = max(0, min(GRID_N - 1, int((ix2 - x0) / bw)))
        j_lo = max(0, min(GRID_N - 1, int((iy1 - y0) / bh)))
        j_hi = max(0, min(GRID_N - 1, int((iy2 - y0) / bh)))
        for j in range(j_lo, j_hi + 1):
            oy = max(0.0, min(iy2, y0 + (j + 1) * bh)
                     - max(iy1, y0 + j * bh))
            if oy <= 0:
                continue
            for i in range(i_lo, i_hi + 1):
                ox = max(0.0, min(ix2, x0 + (i + 1) * bw)
                         - max(ix1, x0 + i * bw))
                if ox <= 0:
                    continue
                util[j][i] += ox * oy / bin_area

    flat = [util[j][i] for j in range(GRID_N) for i in range(GRID_N)]
    svals = sorted(flat)
    overall = (inst_area / core_area) if core_area else None
    order = sorted(
        ((util[j][i], i, j) for j in range(GRID_N) for i in range(GRID_N)),
        key=lambda t: (-t[0], t[2], t[1]),
    )
    return {
        "grid": {"nx": GRID_N, "ny": GRID_N,
                 "core_bbox_dbu": [x0, y0, x1, y1],
                 "core_bbox_basis": bbox.get("basis")},
        "utilization": {
            "max": svals[-1] if svals else None,
            "mean": (round(sum(flat) / len(flat), 6)
                     if flat else None),
            "p95": _percentile(svals, 95),
            "overall": (round(overall, 6)
                        if overall is not None else None),
        },
        "bins": flat,
        "top_bins": [
            {"ix": i, "iy": j, "util": round(u, 6)}
            for u, i, j in order[:10]
        ],
        "inst_area_total_dbu2": inst_area,
        "core_area_dbu2": core_area,
    }


def aggregate_bin_density(leg_data: dict) -> dict:
    """leg_data = {"ours": {"insts": rows, "scalars": typed},
    "ref": {...}} -> per-leg grids + comparison block."""
    legs = {}
    bboxes = {}
    for leg in ("ours", "ref"):
        data = leg_data.get(leg) or {}
        insts = data.get("insts") or []
        scalars = data.get("scalars") or {}
        bbox = resolve_core_bbox(scalars, insts)
        bboxes[leg] = bbox
        one = _bin_density_one(insts, bbox)
        one["insts_count"] = len(insts)
        one["insts_skipped"] = scalars.get("insts_skipped")
        one["die_area_dbu"] = scalars.get("die_area_dbu")
        legs[leg] = one

    bo, br = bboxes.get("ours") or {}, bboxes.get("ref") or {}
    bbox_match = (
        all(bo.get(k) == br.get(k)
            for k in ("xmin", "ymin", "xmax", "ymax"))
        if bo.get("xmin") is not None and br.get("xmin") is not None
        else None
    )

    uo = legs["ours"].get("bins")
    ur = legs["ref"].get("bins")
    comparison = {
        "core_bbox_match": bbox_match,
        "core_bbox": {"ours": bo, "ref": br},
    }
    if uo and ur:
        diffs = [uo[k] - ur[k] for k in range(len(uo))]
        max_ref = max(ur)
        top_o = {(t["ix"], t["iy"]) for t in legs["ours"]["top_bins"]}
        top_r = {(t["ix"], t["iy"]) for t in legs["ref"]["top_bins"]}
        comparison.update({
            "bins_ours_above_ref_max": sum(
                1 for k in range(len(uo)) if uo[k] > max_ref),
            "max_bin_delta": max(diffs),
            "mean_abs_bin_delta": round(
                sum(abs(x) for x in diffs) / len(diffs), 6),
            "bins_ours_above_ref": sum(1 for x in diffs if x > 0),
            "hotspot_shift": {
                "top10_overlap": len(top_o & top_r),
                "top10_ours_only": sorted(top_o - top_r),
                "top10_ref_only": sorted(top_r - top_o),
            },
        })
    else:
        comparison.update({
            "bins_ours_above_ref_max": None,
            "max_bin_delta": None,
            "mean_abs_bin_delta": None,
            "bins_ours_above_ref": None,
            "hotspot_shift": None,
        })

    return {
        "grid": {"nx": GRID_N, "ny": GRID_N},
        "ours": legs["ours"],
        "ref": legs["ref"],
        "comparison": comparison,
    }


# ---------------------------------------------------------------------------
# analysis leg p — identical dual-process Tcl on the route-p routed DEF
# (emit_flow_ablation_probe.build_analysis_leg verbatim, single-leg
# AN_LEGS table)
# ---------------------------------------------------------------------------

AN_LEGS = {
    "p": {"dir": AN_P_DIR, "source": RP_ROUTED_DEF},
}


def build_analysis_leg(leg: str) -> dict:
    """One analysis leg — emit_flow_ablation_probe.
    build_analysis_leg verbatim (every path is leg_dir-relative)."""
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


# ---------------------------------------------------------------------------
# comparison — placement main effect, interaction arithmetic, Part-2
# aggregations, completion matrix, runtimes, blocking class
# ---------------------------------------------------------------------------


def _sub(a, b):
    return (a - b) if (a is not None and b is not None) else None


def _metric_rec(p_val, committed, residual, units):
    main = _sub(p_val, committed)
    interaction = (
        _sub(residual, main)
        if residual is not None and main is not None else None
    )
    return {
        "p": p_val,
        "refval_committed": committed,
        "placement_main_effect": (
            round(main, 6) if isinstance(main, float) else main),
        "ablation_residual": residual,
        "interaction": (
            round(interaction, 6)
            if isinstance(interaction, float) else interaction),
        "delta_units": units,
        "baseline_found": committed is not None,
        "caveat": ADDCT_CAVEAT,
    }


def build_surface_metrics_p(an_p: dict, abl: dict) -> dict:
    """Single-leg table per parasitic surface: chain-P value vs the
    committed chain-refval baseline + main effect + interaction."""
    abl_metrics = ((abl.get("comparison") or {}).get("metrics") or {})
    abl_decomp = ((abl.get("decomposition") or {}).get("metrics") or {})

    def leg_block(suffix):
        return (an_p or {}).get(f"{suffix}_surface") or {}

    def val(blk, block, field, suffix):
        if block == "wns_tns":
            return _wns_field(blk, suffix, field)
        return _surface_value(blk, block, field)

    def get_def(leg, key):
        return (((leg.get("placement_surface") or {})
                 .get("def_census") or {}).get(key))

    out = {}
    for surface in ("placement_surface", "routed_surface"):
        suffix = "placement" if surface == "placement_surface" \
            else "routed"
        blk = leg_block(suffix)
        committed_surf = abl_metrics.get(surface) or {}
        residual_surf = abl_decomp.get(surface) or {}
        surf_out = {}
        for key, block, field, units in METRIC_KEYS:
            committed_rec = committed_surf.get(key) or {}
            residual_rec = residual_surf.get(key) or {}
            surf_out[key] = _metric_rec(
                val(blk, block, field, suffix),
                committed_rec.get("refval"),
                residual_rec.get("residual"),
                committed_rec.get("delta_units") or units,
            )
        for key, getter, units in (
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
            committed_rec = committed_surf.get(key) or {}
            residual_rec = residual_surf.get(key) or {}
            surf_out[key] = _metric_rec(
                getter(an_p),
                committed_rec.get("refval"),
                residual_rec.get("residual"),
                committed_rec.get("delta_units") or units,
            )
        out[surface] = surf_out
    return out


def build_wirelength_metric_p(routing_p: dict, abl: dict) -> dict:
    committed = (((abl.get("routing") or {}).get("refval") or {})
                 .get("wirelength_um"))
    residual = (((abl.get("decomposition") or {}).get("metrics") or {})
                .get("wirelength_um") or {}).get("residual")
    rec = _metric_rec(
        (routing_p or {}).get("wirelength_um"),
        committed, residual, "um",
    )
    rec["baseline_found"] = committed is not None
    return rec


def build_skew_shift_p(an_p: dict) -> dict:
    pl = (an_p or {}).get("placement_surface") or {}
    rt = (an_p or {}).get("routed_surface") or {}
    wcs_pl = (pl.get("clock_skew") or {}).get("wcs_setup")
    wcs_rt = (rt.get("clock_skew") or {}).get("wcs_setup")
    return {
        "p": {
            "placement_wcs_setup": wcs_pl,
            "routed_wcs_setup": wcs_rt,
            "shift_ns": (
                wcs_rt - wcs_pl
                if wcs_pl is not None and wcs_rt is not None else None
            ),
        },
        "note": (
            "shift_ns is routed_wcs_setup minus placement_wcs_setup "
            "on the chain-P DEF — isolates the parasitic-surface "
            "delta (estimate_parasitics -placement vs OpenRCX)"
        ),
    }


def build_place_reproducibility(place_rec: dict,
                               quality_per_net: dict,
                               sib: dict) -> dict:
    """Did `emit place` reproduce the committed place DEF
    byte-identically? Drift does not invalidate chain-P — it bounds
    how literally 'the same placement' the comparison represents."""
    committed = ((sib.get("hpwl") or {}).get("ours") or {})
    committed_def = committed.get("def") or {}
    stage_rep = committed.get("stage_reported") or {}
    ours_total = (((quality_per_net or {}).get("hpwl_total_dbu") or {})
                  .get("ours"))

    out_def = ((place_rec or {}).get("outputs") or {}).get("out_def") \
        or (place_rec or {}).get("out_def") or {}
    place_sha = out_def.get("sha256")
    stage_hpwl = (((place_rec or {}).get("metrics") or {})
                  .get("legalization") or {}).get("final_hpwl_dbu")
    committed_stage = stage_rep.get("legalization_final_hpwl_dbu")
    committed_hpwl = committed.get("hpwl_dbu")

    def_identical = (
        place_sha is not None
        and committed_def.get("sha256") is not None
        and place_sha == committed_def.get("sha256")
    )
    stage_match = (
        stage_hpwl is not None and committed_stage is not None
        and stage_hpwl == committed_stage
    )
    quality_match = (
        ours_total is not None and committed_hpwl is not None
        and ours_total == committed_hpwl
    )

    ran = bool((place_rec or {}).get("ran"))
    if not ran:
        verdict = "not_run"
    elif not def_identical:
        verdict = "def_drift"
    elif not (stage_match and quality_match):
        verdict = "hpwl_drift"
    else:
        verdict = "identical"

    return {
        "verdict": verdict,
        "place_def": {
            "sha256": place_sha,
            "committed_sha256": committed_def.get("sha256"),
            "def_identical": def_identical,
        },
        "stage_reported_hpwl_dbu": {
            "ours": stage_hpwl,
            "committed": committed_stage,
            "match": stage_match,
        },
        "quality_ours_hpwl_dbu": {
            "ours": ours_total,
            "committed": committed_hpwl,
            "match": quality_match,
        },
        "note": (
            "grus-eda place may or may not be byte-deterministic; "
            "drift does not invalidate chain-P — it measures a grus "
            "placement and bounds how literally 'the same "
            "placement' the comparison represents"
        ),
    }


def build_congestion_reference(abl: dict) -> dict:
    """Committed refval GRT evidence — the like-for-like congestion
    comparison is presence-only (analysis.md)."""
    pv = (((abl.get("routing") or {}).get("refval") or {})
          .get("phase_warnings") or {})
    buckets = pv.get("buckets") or {}
    gr_bucket = buckets.get("global_route") or {}
    info_total = gr_bucket.get("INFO_total")
    excerpts = pv.get("excerpts") or []
    grt_evidence = [e for e in excerpts
                    if "GRT" in str(e) or "overflow" in str(e).lower()]
    return {
        "grt_0101_present": True,
        "evidence": (
            "flow_ablation_probe_census.json routing.refval warning "
            "excerpt ('global_route reported overflow: [INFO "
            "GRT-0101] Running extra iterations ...')"
            if grt_evidence else
            "flow_ablation_probe_census.json routing.refval "
            "phase_warnings (GRT-0101 presence recorded by the "
            "committed probe's overflow-line warning)"
        ),
        "grt_info_total_global_route": info_total,
        "per_layer_table_available": False,
        "note": (
            "like-for-like limited to presence + this probe's "
            "absolute values; per-layer refval numbers would "
            "require a re-run (non-goal)"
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


def _quality_leg_status(rec: dict) -> str:
    if rec.get("skip_reason"):
        return "skipped"
    if not rec.get("ran"):
        return "not_run"
    return "completed" if rec.get("parse_status") == "ok" else "failed"


def _analyze_p_status(rec: dict) -> str:
    if rec.get("skipped_reason"):
        return "skipped"
    if not rec.get("ran"):
        return "not_run"
    return "completed" if rec.get("ok") else "failed"


def build_completion_matrix(chains: dict, routing: dict,
                            quality_legs: dict, analysis: dict) -> dict:
    place_rec = (chains.get("place") or {})
    cts_p = (chains.get("cts_p") or {})
    acceptance = cts_p.get("tritoncts_acceptance") or {}
    route_p = (routing.get("p") or {})

    matrix = {"place": _host_status(place_rec)}

    if cts_p.get("skip_reason"):
        matrix["cts_p"] = "skipped"
    elif not cts_p.get("ran"):
        matrix["cts_p"] = "not_run"
    elif acceptance.get("accepted") is True:
        matrix["cts_p"] = "completed"
    else:
        matrix["cts_p"] = "failed"

    statuses = route_p.get("stage_statuses") or {}
    if route_p.get("skip_reason"):
        matrix["route_p"] = "skipped"
    elif not route_p.get("ran"):
        matrix["route_p"] = "not_run"
    elif all(statuses.get(s) == "completed"
             for s in ROUTING_LEGS["p"]["stage_order"]):
        matrix["route_p"] = "completed"
    else:
        matrix["route_p"] = "failed"

    matrix["quality_ours"] = _quality_leg_status(
        quality_legs.get("ours") or {})
    matrix["quality_ref"] = _quality_leg_status(
        quality_legs.get("ref") or {})
    matrix["analyze_p"] = _analyze_p_status(
        (analysis.get("p") or {}))
    return matrix


_ROUTE_MS_KEYS = {
    "detailed_placement": "detailed_placement_ms",
    "global_route": "global_route_ms",
    "detailed_route": "detailed_route_ms",
    "check_antennas": "check_antennas_ms",
}


def build_runtimes(chains: dict, routing: dict, quality_legs: dict,
                   analysis: dict) -> dict:
    """Flat stage->seconds map for every phase (census.md Q7)."""
    out = {}

    place_rec = (chains.get("place") or {})
    v = place_rec.get("runtime_ms")
    out["place"] = round(v / 1000.0, 3) if v is not None else None

    cts_p = (chains.get("cts_p") or {})
    for s in CTS_P_STAGES:
        ms = ((cts_p.get("stages") or {}).get(s) or {}).get("elapsed_ms")
        if ms is not None:
            out[f"cts_p.{s}"] = round(inum(ms) / 1000.0, 3)
    out["cts_p.process"] = (
        (cts_p.get("openroad_cts") or {}).get("runtime_s"))

    leg = (routing.get("p") or {})
    times = leg.get("times") or {}
    times_ms = leg.get("times_ms") or {}
    for stage, tkey in (
        ("global_route", "global_route_s"),
        ("detailed_route", "detailed_route_s"),
        ("check_antennas", "check_antennas_s"),
        ("total_route", "total_route_s"),
    ):
        if times.get(tkey) is not None:
            out[f"route_p.{stage}"] = times[tkey]
    dp_ms = times_ms.get("detailed_placement_ms")
    if dp_ms is not None:
        out["route_p.detailed_placement"] = round(
            inum(dp_ms) / 1000.0, 3)
    out["route_p.process"] = leg.get("runtime_s")

    for lk in ("ours", "ref"):
        q = (quality_legs.get(lk) or {})
        for s in QUALITY_STAGES:
            ms = ((q.get("stages") or {}).get(s) or {}).get("elapsed_ms")
            if ms is not None:
                out[f"quality_{lk}.{s}"] = round(inum(ms) / 1000.0, 3)
        out[f"quality_{lk}.process"] = (
            (q.get("openroad_quality") or {}).get("runtime_s"))

    an = (analysis.get("p") or {})
    rt = an.get("runtimes") or {}
    out["analyze_p.analyze_a"] = rt.get("analyze_a_s")
    out["analyze_p.analyze_b"] = rt.get("analyze_b_s")
    out["analyze_p.total"] = rt.get("total_s")
    return out


# ---------------------------------------------------------------------------
# first_blocking_class — ordered classifier (census.md, 12 classes)
# ---------------------------------------------------------------------------


def _hit(cls: str, leg, evidence: str) -> dict:
    assert cls in BLOCKING_CLASSES, cls
    assert leg in BLOCKING_LEGS, leg
    return {"class": cls, "leg": leg,
            "evidence": (evidence or "")[:4000]}


def _dp_stage_failed(leg: dict, cfg: dict) -> str | None:
    """detailed_placement evidence or None: leg ran, inputs were
    read, but the DP stage did not complete — or completed without
    writing the legalized DEF."""
    if not leg.get("ran"):
        return None
    statuses = leg.get("stage_statuses") or {}
    if statuses.get("read_inputs") != "completed":
        return None
    if statuses.get("detailed_placement") == "completed":
        if cfg.get("legal_def_name") and not (
                (leg.get("legalized_def") or {}).get("sha256")):
            return ("detailed_placement stage completed but no "
                    "legalized DEF was written")
        return None
    return (
        f"detailed_placement incomplete: exit={leg.get('exit')}, "
        f"dp_markers={leg.get('dp_markers')}, "
        f"phases_completed={leg.get('phases_completed')}, "
        f"log={leg.get('log_path')}"
    )


def _gr_stage_failed(leg: dict, cfg: dict) -> str | None:
    """global_route evidence or None (baseline legs)."""
    if not leg.get("ran"):
        return None
    statuses = leg.get("stage_statuses") or {}
    if statuses.get("global_route") == "completed":
        return None
    if statuses.get("detailed_placement") != "completed":
        return None  # class 5 reports the DP failure first
    return (
        f"global_route incomplete: exit={leg.get('exit')}, "
        f"phases_completed={leg.get('phases_completed')}, "
        f"log={leg.get('log_path')}"
    )


def _quality_leg_blocked(rec: dict) -> str | None:
    """placement_quality evidence or None for one leg."""
    if rec.get("skip_reason"):
        return f"skipped.txt: {rec['skip_reason'][:200]}"
    if not rec.get("ran"):
        return ("no openroad_quality capture and no skipped.txt — "
                "the quality phase did not run this leg")
    oa = rec.get("openroad_quality") or {}
    if oa.get("exit_code") not in (None, 0):
        return f"openroad_quality exit={oa.get('exit_code')}"
    nets = rec.get("nets") or {}
    insts = rec.get("insts") or {}
    if nets.get("parse_status") != "ok" or not nets.get("count"):
        return f"nets.tsv parse_status={nets.get('parse_status')}"
    if insts.get("parse_status") != "ok" or not insts.get("count"):
        return f"insts.tsv parse_status={insts.get('parse_status')}"
    if rec.get("parse_status") != "ok":
        return f"parse_status={rec.get('parse_status')}"
    return None


def first_blocking_class(artifacts: dict, comparison) -> dict:
    """Ordered classifier — census.md's 12 classes in order; the
    first stage where a chain cannot continue wins."""
    comp = comparison if isinstance(comparison, dict) else {}
    chains = comp.get("chains") or {}
    routing = comp.get("routing") or {}
    quality_legs = chains.get("quality") or {}
    analysis = comp.get("analysis") or {}
    place_rec = chains.get("place") or {}
    cts_p = chains.get("cts_p") or {}
    route_p = routing.get("p") or {}
    an_p = analysis.get("p") or {}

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
            "artifact_acquisition", None,
            f"artifacts: verdict={verdict or 'missing'}; "
            f"bad inputs: {'; '.join(bad[:6]) or 'artifacts.json absent'}",
        )

    # 2. container_handoff — cts-p, route-p, quality, analyze in
    # pipeline order.
    for phase, d, leg, produced in (
        ("cts-p", CTS_DIR, "cts_p", "cts"),
        ("route-p", ROUTE_DIR, "route_p", "drt"),
        ("quality", QUAL_DIR, "both", "quality"),
        ("analyze", AN_DIR, "analyze_p", "analyze"),
    ):
        rex = reexec_block(d)
        if not rex.get("ran"):
            continue
        if rex.get("exit_code") not in (None, 0):
            return _hit(
                "container_handoff", leg,
                f"{phase}_reexec: container re-exec for {phase} "
                f"failed (exit {rex.get('exit_code')}); see "
                f"{rex.get('log_path')}",
            )
        if produced == "analyze":
            made = any(
                (AN_P_DIR / f"openroad_analysis_{s}.exit").is_file()
                or (AN_P_DIR / "skipped.txt").is_file()
                for s in ("a", "b")
            )
        elif produced == "quality":
            made = any(
                (ql / "openroad_quality.exit").is_file()
                or (ql / "skipped.txt").is_file()
                for ql in QUAL_LEGS.values()
            )
        elif produced == "cts":
            made = ((CTS_DIR / "openroad_cts.exit").is_file()
                    or (CTS_DIR / "skipped.txt").is_file())
        else:
            made = ((d / "openroad_drt.exit").is_file()
                    or (d / "skipped.txt").is_file())
        if not made:
            return _hit(
                "container_handoff", leg,
                f"{phase}_body: container re-exec for {phase} exited "
                f"0 but produced no openroad capture and no "
                f"skipped.txt; see {rex.get('log_path')}",
            )

    # 3. place.
    if not place_rec.get("completed"):
        evid = (
            f"stage place: ran={place_rec.get('ran')} "
            f"reason={place_rec.get('reason')} "
            f"exit_code={place_rec.get('exit_code')} "
            f"timed_out={place_rec.get('timed_out')} "
            f"first_error={str(place_rec.get('first_error'))[:300]}"
        )
        build = place_rec.get("build") or {}
        if build.get("status") not in (None, "ok"):
            evid += f"; cargo_build={build.get('status')}"
        return _hit("place", "place", f"chain place: {evid}")

    # 4. tritoncts_cts — the reverse-direction composition.
    acceptance = cts_p.get("tritoncts_acceptance") or {}
    if cts_p.get("skip_reason"):
        return _hit(
            "tritoncts_cts", "cts_p",
            f"cts-p skipped.txt: {cts_p['skip_reason'][:300]}",
        )
    if not cts_p.get("ran"):
        return _hit(
            "tritoncts_cts", "cts_p",
            "cts-p: no openroad_cts capture — the container phase "
            "did not run",
        )
    if acceptance.get("accepted") is not True:
        return _hit(
            "tritoncts_cts", "cts_p",
            f"tritoncts_acceptance.accepted={acceptance.get('accepted')}: "
            f"{acceptance.get('evidence')}",
        )

    # 5. detailed_placement.
    hit = _dp_stage_failed(route_p, ROUTING_LEGS["p"])
    if hit:
        return _hit("detailed_placement", "route_p",
                    f"route-p: {hit}")

    # 6. global_route.
    hit = _gr_stage_failed(route_p, ROUTING_LEGS["p"])
    if hit:
        return _hit("global_route", "route_p",
                    f"route-p: {hit}")

    # 7. drt_input — staged DEF/Tcl missing or DRT-FATAL command
    # guard (the guard runs before any routing stage).
    hit = _leg_input_failed(route_p, ROUTING_LEGS["p"])
    if hit:
        return _hit("drt_input", "route_p", f"route-p: {hit}")
    if route_p.get("fatal"):
        return _hit(
            "drt_input", "route_p",
            f"route-p: DRT-FATAL command guard: "
            f"{route_p['fatal'][0][:200]}",
        )

    # 8. drt_run.
    hit = _leg_run_failed(route_p, ROUTING_LEGS["p"])
    if hit:
        return _hit("drt_run", "route_p", f"route-p: {hit}")
    if route_p.get("ran") and not (
            (route_p.get("outputs") or {}).get("routed_def") or {}
    ).get("sha256"):
        return _hit(
            "drt_run", "route_p",
            "route-p: openroad_drt exited cleanly but no "
            "picorv32.drt.p.def was written",
        )

    # 9. placement_quality — independent deliverable; does not mask
    # a healthy chain-P.
    q_ours = _quality_leg_blocked(quality_legs.get("ours") or {})
    q_ref = _quality_leg_blocked(quality_legs.get("ref") or {})
    if q_ours or q_ref:
        evid = []
        if q_ours:
            evid.append(f"quality.ours: {q_ours}")
        if q_ref:
            evid.append(f"quality.ref: {q_ref}")
        leg = ("both" if q_ours and q_ref
               else "quality_ours" if q_ours else "quality_ref")
        return _hit("placement_quality", leg, "; ".join(evid))

    # 10. analysis.
    hit = _analysis_failed(an_p)
    if hit:
        return _hit("analysis", "analyze_p",
                    f"analyze.p: {hit}")

    # 11. output_parse — captures exist but a required parse came
    # back empty where the stage claimed success.
    if route_p.get("ran") and (route_p.get("input_def") or {}).get(
            "matches_source") is False:
        return _hit(
            "output_parse", "route_p",
            "route-p: staged input DEF sha256 != source sha256 "
            "(composition link broken)",
        )
    sub = route_p.get("sub") or {}
    rd = sub.get("routed_def", "")
    if route_p.get("ran") and route_p.get("exit") == 0 \
            and not str(rd).startswith("ok"):
        return _hit(
            "output_parse", "route_p",
            f"routed_def: route-p exited 0 but routed DEF unusable: "
            f"sub.routed_def={rd}",
        )
    d = comp.get("displacement") or {}
    dp_rec = (d.get("p") or {})
    if dp_rec.get("completed"):
        dd = dp_rec.get("displacement") or {}
        if dd.get("parse_status") not in ("ok", "partial"):
            return _hit(
                "output_parse", "route_p",
                f"displacement parse: detailed_placement completed "
                f"but Placement Analysis parse_status="
                f"{dd.get('parse_status')}",
            )
    if an_p.get("ran") and (an_p.get("openroad_analysis") or {}).get(
            "exit_code") == 0:
        gaps = _output_parse_gaps(an_p)
        if gaps or an_p.get("ok") is not True:
            return _hit(
                "output_parse", "analyze_p",
                f"metric_extraction: analyze.p ran clean but metric "
                f"extraction failed: "
                f"{'; '.join(gaps[:6]) or 'ok flag false with no recorded gap'}",
            )

    # 12. none — requires every completion-matrix cell completed.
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
        "comparison: every stage completed and parsed on chain-P "
        "and both quality legs",
    )


# ---------------------------------------------------------------------------
# compare / census
# ---------------------------------------------------------------------------


def _openroad_versions() -> dict:
    """openroad.version.txt from the four container phases must
    agree; disagreement is recorded, never smoothed over."""
    seen = {}
    for name, path in (
        ("cts-p", CTS_DIR / "openroad.version.txt"),
        ("route-p", ROUTE_DIR / "openroad.version.txt"),
        ("quality", QUAL_DIR / "openroad.version.txt"),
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
        tool_version([str(GRUS), "--version"]) if GRUS.is_file()
        else None
    )
    _be, place_build = _place_build()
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
        "grus_build": {"place": place_build},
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
            (ROUTING_LEGS.get(rec.get("leg")) or {})
            .get("stage_order") or []):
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
    cong = rec.get("congestion") or {}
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
        "guide_produced": rec.get("guide_produced"),
        "legalized_def": rec.get("legalized_def"),
        "dp_markers": rec.get("dp_markers"),
        "congestion": cong or None,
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


def _project_quality_leg(rec: dict) -> dict:
    """Compact quality-leg census projection — scalars, stamps,
    summaries; the TSV row tables stay in runs/."""
    if not isinstance(rec, dict):
        return {"ran": False, "parse_status": "missing"}
    nets = rec.get("nets") or {}
    insts = rec.get("insts") or {}
    return {
        "leg": rec.get("leg"),
        "ran": rec.get("ran"),
        "skip_reason": rec.get("skip_reason"),
        "staged_def": rec.get("staged_def"),
        "tcl": rec.get("tcl"),
        "openroad_version": rec.get("openroad_version"),
        "container_reexec": rec.get("container_reexec"),
        "version_path": rec.get("version_path"),
        "def_units_dbu_per_micron": rec.get("def_units_dbu_per_micron"),
        "stages": rec.get("stages"),
        "last_completed_stage": rec.get("last_completed_stage"),
        "nets": {
            "path": nets.get("path"), "bytes": nets.get("bytes"),
            "sha256": nets.get("sha256"),
            "count": nets.get("count"), "malformed": nets.get("malformed"),
            "hpwl_total_dbu": nets.get("hpwl_total_dbu"),
            "clock_nets": nets.get("clock_nets"),
            "signal_nets": nets.get("signal_nets"),
            "parse_status": nets.get("parse_status"),
        },
        "insts": {
            "path": insts.get("path"), "bytes": insts.get("bytes"),
            "sha256": insts.get("sha256"),
            "count": insts.get("count"), "malformed": insts.get("malformed"),
            "skipped": insts.get("skipped"),
            "total_tcl": insts.get("total_tcl"),
            "parse_status": insts.get("parse_status"),
        },
        "scalars_path": rec.get("scalars_path"),
        "scalars": rec.get("scalars"),
        "scalars_present": rec.get("scalars_present"),
        "warning_error_census": rec.get("warning_error_census"),
        "parse_status": rec.get("parse_status"),
    }


def _project_cts_p(rec: dict) -> dict:
    """Compact cts-p census projection — stage records, acceptance
    verdict, parsed CTS record; log stays in runs/."""
    if not isinstance(rec, dict):
        return {"ran": False, "parse_status": "missing"}
    return {
        "leg": rec.get("leg"),
        "ran": rec.get("ran"),
        "skip_reason": rec.get("skip_reason"),
        "staged_input": rec.get("staged_input"),
        "tcl": rec.get("tcl"),
        "openroad_cts": rec.get("openroad_cts"),
        "openroad_version": rec.get("openroad_version"),
        "version_path": rec.get("version_path"),
        "container_reexec": rec.get("container_reexec"),
        "stages": rec.get("stages"),
        "last_completed_stage": rec.get("last_completed_stage"),
        "tritoncts_acceptance": rec.get("tritoncts_acceptance"),
        "cts": rec.get("cts"),
        "cts_comparison": rec.get("cts_comparison"),
        "outputs": rec.get("outputs"),
        "fatal": rec.get("fatal"),
        "checks": rec.get("checks"),
        "parse_status": rec.get("parse_status"),
    }


def build_warnings(artifacts: dict, chains: dict, routing: dict,
                   quality_legs: dict, analysis: dict,
                   comparison: dict, place_repro: dict,
                   per_net: dict, bin_density: dict,
                   displacement: dict) -> list:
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
        sha_ok = ((f.get("sha256_oracle") or {}).get("match"))
        content = f.get("content") or {}
        if sha_ok is True and content.get("match") is False:
            add("inputs", f"content oracle mismatch not caught by "
                f"sha256: {f.get('logical_path')} "
                f"expected={content.get('expected')} "
                f"actual={content.get('actual')}")

    place_rec = (chains.get("place") or {})
    if place_rec.get("first_error"):
        add("place", f"first_error: {place_rec['first_error']}")
    for w in (place_rec.get("warnings") or [])[:3]:
        add("place", w)

    # Composition hash links — derived comparisons of recorded
    # hashes, recorded as warnings when broken.
    cts_p = (chains.get("cts_p") or {})
    staged = cts_p.get("staged_input") or {}
    place_sha = (((place_rec.get("outputs") or {}).get("out_def") or {})
                 .get("sha256"))
    if staged.get("matches_source") is False:
        add("composition", "cts-p staged place.def sha256 != "
            "place out_def sha256 — composition link broken")
    if place_sha and staged.get("source_sha256") \
            and staged["source_sha256"] != place_sha:
        add("composition", "cts-p staged source sha256 != place "
            "out_def sha256 (stale place.def?)")

    route_p = (routing.get("p") or {})
    input_def = route_p.get("input_def") or {}
    cts_def_sha = (((cts_p.get("outputs") or {}).get("cts_def") or {})
                   .get("sha256"))
    if input_def.get("matches_source") is False:
        add("composition", "route-p staged DEF sha256 != cts-p "
            "picorv32.cts.p.def sha256 — composition link broken")
    if cts_def_sha and input_def.get("source_sha256") \
            and input_def["source_sha256"] != cts_def_sha:
        add("composition", "route-p staged source sha256 != cts-p "
            "output sha256 (stale cts.p.def?)")

    # Place reproducibility drift — a finding, never a failure.
    if (place_repro or {}).get("verdict") not in (
            None, "identical", "not_run"):
        add("place_reproducibility",
            f"verdict={(place_repro or {}).get('verdict')}: "
            f"place.def sha256 "
            f"{((place_repro.get('place_def') or {}).get('sha256') or '')[:16]}… "
            f"vs committed "
            f"{((place_repro.get('place_def') or {}).get('committed_sha256') or '')[:16]}…")

    # tritoncts acceptance — the Q1 answer; non-acceptance is already
    # the blocking class, still worth a warning row.
    acceptance = cts_p.get("tritoncts_acceptance") or {}
    if acceptance.get("accepted") is False:
        add("tritoncts_cts",
            f"TritonCTS did not accept the grus-eda placement: "
            f"{str(acceptance.get('evidence'))[:300]}")

    # cts_p stage-level issues that did not block.
    for s, st in ((cts_p.get("stages") or {}).items()):
        if st.get("present") and not st.get("completed"):
            add("cts_p", f"stage {s} started but no CTS-TIME marker")
    for chk_name, chk_val in ((cts_p.get("checks") or {}).items()):
        if chk_val is False:
            add("cts_p", f"cross-check failed: {chk_name}")
        elif isinstance(chk_val, dict):
            for k2, v2 in chk_val.items():
                if v2 is False:
                    add("cts_p", f"cross-check failed: {chk_name}.{k2}")

    # Quality legs.
    for lk in ("ours", "ref"):
        q = quality_legs.get(lk) or {}
        prefix = f"quality.{lk}"
        if q.get("skip_reason"):
            add(prefix, f"skipped: {q['skip_reason']}")
        for w in (q.get("warning_excerpts") or [])[:4]:
            add(prefix, w)
        scal = q.get("scalars") or {}
        if scal.get("n_clk_pins") == 0:
            add(prefix, "n_clk_pins == 0 — is_clock classification "
                "degraded (recorded, warned)")
        if (scal.get("insts_skipped") or 0) > 0:
            add(prefix, f"insts_skipped={scal.get('insts_skipped')} "
                "nonzero — instances with empty/invalid bbox")
    pn = per_net or {}
    nets_info = pn.get("nets") or {}
    if nets_info.get("only_in_ours") or nets_info.get("only_in_ref"):
        add("quality", f"nets join asymmetric: only_in_ours="
            f"{nets_info.get('only_in_ours')} only_in_ref="
            f"{nets_info.get('only_in_ref')}")
    integ = pn.get("integrity") or {}
    if integ.get("ref_total_match") is False:
        add("quality", "ref-leg HPWL total != committed "
            f"{integ.get('ref_total_expected_dbu')} — integrity "
            "cross-check failed")
    if integ.get("ours_total_match") is False:
        add("quality", "ours-leg HPWL total != committed "
            f"{integ.get('ours_total_expected_dbu')} — consistent "
            "with place drift (see place_reproducibility)")

    bd = bin_density or {}
    bdc = bd.get("comparison") or {}
    if bdc.get("core_bbox_match") is False:
        add("quality", "core_bbox mismatch between legs — "
            f"ours={((bdc.get('core_bbox') or {}).get('ours'))} "
            f"ref={((bdc.get('core_bbox') or {}).get('ref'))}")
    for leg in ("ours", "ref"):
        one = bd.get(leg) or {}
        gb = (one.get("grid") or {}).get("core_bbox_basis")
        if gb == "inst_union":
            add("quality", f"{leg}: core_bbox fell back to "
                "inst_union (dbRow::getBBox unavailable)")
        if gb == "none":
            add("quality", f"{leg}: core_bbox unavailable — "
                "bin density not computed")

    # route-p stage evidence.
    for ex in (route_p.get("bucket_excerpts") or [])[:6]:
        add(f"route-p:{ex.get('phase')}", ex.get("excerpt"))
    if route_p.get("skip_reason"):
        add("route-p", f"skipped: {route_p['skip_reason']}")
    if route_p.get("ran") and route_p.get("exit") not in (None, 0):
        tail = (log_tail(HERE / route_p["log_path"])
                if route_p.get("log_path") else None)
        add("route-p", f"openroad_drt exit={route_p.get('exit')}"
                       + (f"; log tail: {tail}" if tail else ""))

    # GRT overflow lines — presence is evidence, not a warning per
    # se; record count + first excerpt when the GR window parsed.
    cong = route_p.get("congestion") or {}
    if cong.get("window_found"):
        ov = cong.get("overflow_lines") or []
        if ov:
            add("route-p.congestion",
                f"global_route overflow lines: {len(ov)} "
                f"(first: {ov[0][:160]})")
        g0101 = (cong.get("grt_0101_tables") or [])
        if not g0101:
            add("route-p.congestion",
                "no GRT-0101 table in the GR window — no overflow "
                "extra iterations needed (vs committed refval which "
                "emitted GRT-0101)")

    # displacement check_placement nonzero verdict.
    dp_rec = ((displacement or {}).get("p") or {})
    chk = dp_rec.get("check_placement") or {}
    if chk.get("violations") not in (None, 0):
        add("displacement", f"route-p check_placement violations="
            f"{chk.get('violations')}")

    an_p = (analysis.get("p") or {})
    for w in (an_p.get("warning_excerpts") or [])[:8]:
        add("analyze.p", w)
    for g in (an_p.get("degraded") or []):
        add("analyze.p", f"degraded: {g}")
    if an_p.get("skipped_reason"):
        add("analyze.p", f"skipped: {an_p['skipped_reason']}")
    cen = an_p.get("census") or {}
    if cen.get("parse_status") not in (None, "ok", "partial"):
        add("analyze.p", f"instance census parse_status="
            f"{cen.get('parse_status')}")
    chk = an_p.get("check_placement") or {}
    if chk.get("violations") not in (None, 0):
        add("analyze.p", f"check_placement violations="
            f"{chk.get('violations')}")

    return warns[:30]


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    artifacts = read_json(ARTIFACTS_JSON) or {}
    sib = _sibling_census()
    abl = _ablation_census()
    sib_generated_at = sib.get("generated_at")
    abl_generated_at = abl.get("generated_at")

    place_rec = _host_stage_record(PLACE_JSON, "place", _place_build()[1])
    chains_cts_p = parse_cts_p()
    via_meaning = via_names_meaning_sky130(TLEF)
    routing = build_routing(via_meaning)
    displacement = build_displacement()
    quality_legs = {
        lk: parse_quality_leg(lk) for lk in ("ours", "ref")
    }
    an_p = build_analysis_leg("p")
    analysis = {"p": an_p}

    # Part-2 aggregations.
    expected = _expected_hpwl()
    ours_nets = (quality_legs["ours"].get("nets") or {}).get("rows") or []
    ref_nets = (quality_legs["ref"].get("nets") or {}).get("rows") or []
    per_net = aggregate_per_net_hpwl(ours_nets, ref_nets, expected)
    deltas_rows = per_net.pop("deltas_rows", [])
    # Full per-net table stays in runs/ (gitignored); census carries
    # the distribution summary + worst nets.
    with open(DELTAS_TSV, "w") as fp:
        fp.write("net_name\tnterms\tis_clock\thpwl_ours\thpwl_ref\tdelta\n")
        for d in sorted(deltas_rows, key=lambda x: x["net_name"]):
            fp.write("{}\t{}\t{}\t{}\t{}\t{}\n".format(
                d["net_name"], d["nterms"], d["is_clock"],
                d["hpwl_ours"], d["hpwl_ref"], d["delta"]))

    bin_leg_data = {}
    for lk in ("ours", "ref"):
        leg_dir = QUAL_LEGS[lk]
        insts_parsed = parse_insts_tsv(leg_dir / QUAL_INSTS)
        bin_leg_data[lk] = {
            "insts": insts_parsed["rows"],
            "scalars": (quality_legs[lk].get("scalars") or {}),
        }
    bin_density = aggregate_bin_density(bin_leg_data)

    congestion_ref = build_congestion_reference(abl)
    congestion_summary = {
        "source": "routing.p.congestion",
        "window_found": ((routing["p"].get("congestion") or {})
                         .get("window_found")),
        "grt_code_census": ((routing["p"].get("congestion") or {})
                            .get("grt_code_census")),
        "grt_0101_table_count": len(
            (routing["p"].get("congestion") or {})
            .get("grt_0101_tables") or []),
        "overflow_line_count": ((routing["p"].get("congestion") or {})
                                .get("overflow_line_count")),
    }
    quality_block = {
        "per_net_hpwl": per_net,
        "bin_density": bin_density,
        "congestion": congestion_summary,
    }

    surface_metrics = build_surface_metrics_p(an_p, abl)
    wirelength_metric = build_wirelength_metric_p(routing["p"], abl)
    metrics = {
        "placement_surface": surface_metrics["placement_surface"],
        "routed_surface": surface_metrics["routed_surface"],
        "wirelength_um": wirelength_metric,
    }
    skew_shift = build_skew_shift_p(an_p)

    chains = {
        "place": place_rec,
        "cts_p": chains_cts_p,
        "route_p": routing["p"],
        "quality": quality_legs,
        "analyze": {"p": an_p},
    }

    place_repro = build_place_reproducibility(
        place_rec, per_net, sib)
    completion_matrix = build_completion_matrix(
        chains, routing, quality_legs, analysis)
    runtimes = build_runtimes(chains, routing, quality_legs, analysis)

    # Composition hash chain — derived links of recorded sha256s.
    cts_out_sha = (((chains_cts_p.get("outputs") or {})
                    .get("cts_def") or {}).get("sha256"))
    route_in = ((routing["p"].get("input_def") or {}))
    route_staged_sha = route_in.get("sha256")
    analyze_staged = ((an_p.get("staged_def") or {}))
    composition = {
        "place_def": ((place_rec.get("outputs") or {})
                      .get("out_def")),
        "cts_p_staged_input": chains_cts_p.get("staged_input"),
        "cts_p_def": ((chains_cts_p.get("outputs") or {})
                      .get("cts_def")),
        "route_p_staged_def": route_in,
        "route_p_legalized_def": routing["p"].get("legalized_def"),
        "route_p_guide": routing["p"].get("guide_produced"),
        "route_p_routed_def": ((routing["p"].get("outputs") or {})
                               .get("routed_def")),
        "analyze_p_staged_def": analyze_staged,
        "links": {
            "place_to_cts_p": (
                ((place_rec.get("outputs") or {}).get("out_def") or {})
                .get("sha256") is not None
                and (chains_cts_p.get("staged_input") or {})
                .get("matches_source") is True),
            "cts_p_to_route_p": (
                cts_out_sha is not None
                and route_staged_sha is not None
                and route_in.get("matches_source") is True),
            "route_p_to_analyze_p": (
                ((routing["p"].get("outputs") or {})
                 .get("routed_def") or {}).get("sha256") is not None
                and analyze_staged.get("matches_source") is True),
        },
        "note": (
            "each stage's recorded input hash vs the upstream "
            "artifact hash — the composition evidence; links are "
            "derived comparisons of recorded hashes, not assertions"
        ),
    }

    payload = {
        "probe": PROBE_NAME,
        "parse_status": "ok",
        "generated_at": iso_now(),
        "inputs": artifacts,
        "chains": chains,
        "routing": {"p": routing["p"]},
        "displacement": displacement,
        "quality": quality_block,
        "analysis": analysis,
        "comparison": {
            "completion_matrix": completion_matrix,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "runtimes": runtimes,
        },
        "place_reproducibility": place_repro,
        "tritoncts_acceptance": chains_cts_p.get("tritoncts_acceptance"),
        "cts_comparison": chains_cts_p.get("cts_comparison"),
        "congestion_reference": congestion_ref,
        "composition": composition,
        "driving_baseline": (
            f"flow_ablation_probe_census.json @ {abl_generated_at} "
            f"(chain-refval committed values + decomposition "
            f"residuals) + flow_integration_probe_census.json @ "
            f"{sib_generated_at} (place-reproducibility oracles); "
            f"this run's artifacts.json sha256="
            f"{sha256_file(ARTIFACTS_JSON) if ARTIFACTS_JSON.is_file() else 'absent'} "
            f"— {DRIVING_BASELINE_NOTE}"
        ),
        "first_blocking": None,  # filled below
        "warnings": [],
        "not_run": list(NOT_RUN),
        "notes": [
            "Symmetric comparison only where both sides produced "
            "the quantity; a missing side is null with its reason, "
            "never a fabricated value.",
            "placement_main_effect = p - refval_committed; "
            "interaction = ablation_residual - "
            "placement_main_effect — subtraction under the "
            "additivity caveat, not a re-measurement of "
            "interactions.",
            "chain-P runs the OpenROAD downstream tail "
            "(TritonCTS + detailed_placement + global_route + "
            "detailed_route) on the grus-eda placement — the "
            "cross-tool interaction terms vs the full-grus chain "
            "remain unmeasured.",
            "quality legs measure the two pre-CTS placements "
            "with one identical quality.tcl; the ref leg's HPWL "
            "total is integrity-checked against the committed "
            "recompute (202,260,808 dbu).",
            "per-net HPWL deltas join on verbatim odb net names; "
            "the full per-net table stays in compare/deltas.tsv "
            "(gitignored).",
        ],
    }
    fbc = first_blocking_class(artifacts, payload)
    payload["first_blocking"] = fbc
    payload["warnings"] = build_warnings(
        artifacts, chains, routing, quality_legs, analysis,
        payload, place_repro, per_net, bin_density, displacement)
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    print(f"first_blocking_class: {fbc['class']} ({fbc.get('leg')})")
    return 0


def _host_stage_record(path: Path, stage: str, build: dict) -> dict:
    rec = read_json(path)
    if isinstance(rec, dict):
        out = dict(rec)
    else:
        out = _not_ran_stage(stage, "record_missing", build)
    out.setdefault("record_path", rel_design(path))
    out.setdefault("build", build)
    return out


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    comp = read_json(COMPARISON_JSON)
    comparison = comp if isinstance(comp, dict) else {}

    chains = comparison.get("chains") or {}
    routing = comparison.get("routing") or {}
    displacement = comparison.get("displacement") or {}
    quality_block = comparison.get("quality") or {}
    quality_legs = chains.get("quality") or {}
    analysis = comparison.get("analysis") or {}
    comp_inner = comparison.get("comparison") or {}
    metrics = comp_inner.get("metrics") or {}
    skew_shift = comp_inner.get("skew_shift") or {}
    completion_matrix = comp_inner.get("completion_matrix") or {}
    runtimes = comp_inner.get("runtimes") or {}
    place_repro = comparison.get("place_reproducibility") or {}
    acceptance = comparison.get("tritoncts_acceptance") or {}
    cts_comparison = comparison.get("cts_comparison") or {}
    congestion_ref = comparison.get("congestion_reference") or {}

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
        "chains": {
            "place": chains.get("place"),
            "cts_p": _project_cts_p(chains.get("cts_p")),
            "route_p": _project_routing_leg(routing.get("p")),
            "quality": {
                "ours": _project_quality_leg(quality_legs.get("ours")),
                "ref": _project_quality_leg(quality_legs.get("ref")),
            },
            "analyze": {
                "p": _project_analysis_leg(analysis.get("p")),
            },
        },
        "routing": {"p": _project_routing_leg(routing.get("p"))},
        "displacement": displacement,
        "quality": {
            "per_net_hpwl": quality_block.get("per_net_hpwl"),
            "bin_density": quality_block.get("bin_density"),
            "congestion": quality_block.get("congestion"),
        },
        "analysis": {
            "p": _project_analysis_leg(analysis.get("p")),
        },
        "comparison": {
            "completion_matrix": completion_matrix,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "runtimes": runtimes,
        },
        "place_reproducibility": place_repro,
        "tritoncts_acceptance": acceptance,
        "cts_comparison": cts_comparison,
        "congestion_reference": congestion_ref,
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
    if cmd == "place":
        return cmd_place()
    if cmd == "compare" or cmd == "comparison":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
