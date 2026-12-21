#!/usr/bin/env python3
"""jpeg-cts-probe — controlled same-input CTS quality comparison.

Measurement only: grus-eda cts AND TritonCTS on the IDENTICAL committed
input placement per design (jpeg.placed.def + jpeg.sdc,
picorv32.placed.def + picorv32.sdc — plain .sdc everywhere), then both
post-CTS DEFs scored on one identical OpenROAD STA surface
(estimate_parasitics -placement, set_propagated_clock core_clk,
report_clock_skew/worst_clock_skew, per-register-clock-pin
arrival_max_rise dump, WNS/TNS, clk* instance census, check_placement).
No production changes, no tuning, no detailed routing, no timeouts.

Stdlib only. Helpers are reused by import: the gf180mcu emit_*_probe
modules (path-independent pure functions) and the sibling jpeg
emit_flow_probe module — whose path-bound helpers (rel_design,
cap_exit, _run_grus, _stage_rec, _not_ran_stage, _classify_grus_failure,
...) are bound to THIS same design dir, so they resolve correctly
unmodified. This module never modifies any sibling file or census.

Usage:
    emit_cts_probe.py artifacts
    emit_cts_probe.py ours
    emit_cts_probe.py compare|comparison
    emit_cts_probe.py census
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
PICO_DIR = REPO_ROOT / "tests" / "designs" / "picorv32"
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"
# GF180 first so `import emit_cts_probe` resolves the gf180 module, not
# this file (the script dir is sys.path[0] for a direct invocation).
sys.path.insert(0, str(GF180_DIR))

import emit_cts_probe as cts
import emit_cts_quality_probe as quality
import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader
import emit_flow_probe as flow

RUNS = HERE / "runs"
DP = RUNS / "cts-probe"
ART_DIR = DP / "artifacts"
OURS_DIR = DP / "ours"
REF_DIR = DP / "ref"
AN_DIR = DP / "analyze"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "cts_probe_census.json"

IMAGE = "ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
SKY130_DIR = PDK_HOST_ROOT / "sky130A"
SC_DIR = SKY130_DIR / "libs.ref" / "sky130_fd_sc_hd"
LIB = SC_DIR / "lib" / "sky130_fd_sc_hd__tt_025C_1v80.lib"
LEF = SC_DIR / "lef" / "sky130_fd_sc_hd.lef"
TLEF = SC_DIR / "techlef" / "sky130_fd_sc_hd__nom.tlef"

DESIGNS = ("jpeg", "picorv32")
ENGINES = ("ours", "ref")
ANALYZE_ORDER = ("ref", "ours")  # reference legs run first per design

PLACED_DEF = {
    "jpeg": HERE / "jpeg.placed.def",
    "picorv32": PICO_DIR / "picorv32.placed.def",
}
DESIGN_SDC = {
    "jpeg": HERE / "jpeg.sdc",
    "picorv32": PICO_DIR / "picorv32.sdc",
}
REF_TCL = {
    "jpeg": HERE / "cts_probe_ref.tcl",
    "picorv32": HERE / "cts_probe_ref_picorv32.tcl",
}
REF_JSON = {
    "jpeg": HERE / "jpeg.reference.json",
    "picorv32": PICO_DIR / "picorv32.reference.json",
}
# Committed sibling censuses that carry the sha256 oracles.
FLOW_CENSUS = HERE / "flow_probe_census.json"
ABLATION_CENSUS = PICO_DIR / "flow_ablation_probe_census.json"
INTEGRATION_CENSUS = PICO_DIR / "flow_integration_probe_census.json"
PICO_CTS_REF_JSON = PICO_DIR / "picorv32.cts.reference.json"
# Authoring-time sha256 pin for the committed picorv32.sdc — the same
# value as tests/designs/picorv32/emit_placement_probe.py::
# PINNED_SDC_SHA256; the file is git-tracked, so the pin is verifiable
# via git rather than via another census dependency.
PINNED_PICO_SDC_SHA256 = (
    "9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1"
)
# Drift baselines — stamped only, never gating.
PICO_CTS_DEF = PICO_DIR / "picorv32.cts.def"
PICO_CTS_OURS_DEF = PICO_DIR / "picorv32.cts.ours.def"
PICO_CTS_OURS_REPORT = PICO_DIR / "picorv32.cts.ours.report.json"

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
probe_warnings = placement.probe_warnings
first_error_with_stream = placement.first_error_with_stream
parse_check_placement = placement.parse_check_placement
logical_argv = placement.logical_argv
container_path = placement.container_path
parse_def_counts = placement.parse_def_counts
parse_cts_stdout = cts.parse_cts_stdout
parse_load_phases = cts.parse_load_phases
parse_report_json = cts.parse_report_json
cts_first_error = cts.cts_first_error
parse_scalars = cts.parse_scalars
parse_census_file = cts.parse_census_file
parse_report_surface = cts.parse_report_surface
_def_units_or_none = cts._def_units_or_none
RE_SKEW_TABLE = cts.RE_SKEW_TABLE
RE_ANALYZE_BEFORE = quality.RE_ANALYZE_BEFORE
RE_ANALYZE_TIME = quality.RE_ANALYZE_TIME
_check_block = quality._check_block
code_census = drt.code_census
bucket_excerpts = drt.bucket_excerpts
LOG_CODES = drt.LOG_CODES

# jpeg-dir-bound helpers from the sibling emitter — same HERE, so the
# bindings are identical to this module's.
rel_design = flow.rel_design
cap_exit = flow.cap_exit
log_tail = flow.log_tail
_file_stamp = flow._file_stamp
_output_stamp = flow._output_stamp
_input_stamp = flow._input_stamp
_build_block = flow._build_block
_not_ran_stage = flow._not_ran_stage
_stage_rec = flow._stage_rec
_run_grus = flow._run_grus
_classify_grus_failure = flow._classify_grus_failure

NOT_RUN = [
    "production_rust_changes",
    "production_cargo_manifest_changes",
    "cts_algorithm_or_parameter_tuning",
    "retargeting_or_ablation_experiments",
    "existing_probe_harness_or_census_modification "
    "(jpeg flow probe, picorv32 probes, gf180 probes unmodified)",
    "reference_artifact_regeneration "
    "(generate_ref.sh / generate_cts_ref.sh / generate_cts_ours.sh / "
    "generate_drt_ref.sh / generate_guide_ref.sh and friends never invoked)",
    "detailed_routing_of_any_kind",
    "hold_time_repair",
    "timing_driven_steps",
    "multi_corner",
    "aes_ibex_latchscale",
    "other_pdks",
    "opensta_invocation",
    "pdk_data_or_large_artifact_commits",
    "committed_post_cts_defs_or_spefs",
    "input_mutation",
    "extra_cli_flag_overrides "
    "(--root-buf/--buf-list/--wire-layer/--max-loads/--dummy-cells "
    "stay at defaults)",
    "other_probe_census_subcommands",
    "harness_imposed_timeouts",
]

ANALYZE_STAGES = [
    "read_inputs",
    "parasitics_placement",
    "metrics",
    "instance_census",
    "check_placement",
]
REQUIRED_SCALARS = ("wcs_setup", "wcs_hold", "lat_min", "lat_max",
                    "sink_pins")

ANALYSIS_INT_KEYS = {
    "sink_pins", "clock_cell_instances", "clock_net_count",
    "def_components", "def_signal_nets", "clock_net_hpwl_dbu",
}
ANALYSIS_FLOAT_KEYS = {
    "lat_min", "lat_max", "wcs_setup", "wcs_hold",
    "wns_setup_ns", "tns_setup_ns", "wns_hold_ns", "tns_hold_ns",
}

EXPECTED_REPORT_KEYS = [
    "design", "clock", "cts_root_buf", "cts_buf_list",
    "inserted_instances", "tree_buffers", "dummy_loads",
    "clock_subnets", "sinks", "tree_depth",
    "avg_sink_wirelength_um", "clock_net_wirelength_um",
    "def_components", "def_signal_nets",
]

METRIC_KEYS = [
    "wcs_setup", "wcs_hold", "lat_min", "lat_max", "lat_spread",
    "sink_pins", "wns_setup_ns", "tns_setup_ns", "wns_hold_ns",
    "tns_hold_ns", "clock_net_hpwl_dbu", "clock_net_count",
    "clock_cell_instances", "def_components", "def_signal_nets",
]

BLOCKING_CLASSES = {
    "none",
    "artifact_acquisition",
    "build_failed",
    "binary_missing",
    "grus_cts",
    "def_parse",
    "tritoncts",
    "clock_identification",
    "placement_illegal",
    "analysis_crash",
    "output_parse",
}

RE_CLOCK_ERR = re.compile(r"(?i)clock")
RE_ERR_LINE = re.compile(
    r"(?i)(error|fatal|can't read|invalid|no such|wrong #|"
    r"expected|unable)")
RE_DEF_ERR = re.compile(r"(?i)\bdef\b")


# ---------------------------------------------------------------------------
# inputs / artifacts — hash-pin + oracle check, never regenerate
# ---------------------------------------------------------------------------


def input_specs():
    """Pinned inputs for BOTH designs (harness.md): the sky130 PDK trio
    (stamped — no committed hash oracle, same as every sibling), the two
    committed plain .sdc files, the committed oracle JSONs
    (presence-checked), the two gitignored placed DEFs
    (provenance_input — sha256 oracle vs sibling censuses + DEF header
    content-check vs <d>.reference.json), and the picorv32 drift
    baselines (stamped only — informational, never gating)."""
    specs = [
        {"group": "pdk", "key": "sky130_fd_sc_hd__tt_025C_1v80.lib",
         "logical_path": logical_path(LIB), "host_path": LIB,
         "container_path": container_path(LIB)},
        {"group": "pdk", "key": "sky130_fd_sc_hd.lef",
         "logical_path": logical_path(LEF), "host_path": LEF,
         "container_path": container_path(LEF)},
        {"group": "pdk", "key": "sky130_fd_sc_hd__nom.tlef",
         "logical_path": logical_path(TLEF), "host_path": TLEF,
         "container_path": container_path(TLEF)},
        {"group": "committed", "key": "jpeg.sdc",
         "logical_path": logical_path(DESIGN_SDC["jpeg"]),
         "host_path": DESIGN_SDC["jpeg"],
         "container_path": container_path(DESIGN_SDC["jpeg"])},
        {"group": "committed", "key": "picorv32.sdc",
         "logical_path": logical_path(DESIGN_SDC["picorv32"]),
         "host_path": DESIGN_SDC["picorv32"],
         "container_path": container_path(DESIGN_SDC["picorv32"])},
        {"group": "provenance_input", "key": "jpeg.placed.def",
         "logical_path": logical_path(PLACED_DEF["jpeg"]),
         "host_path": PLACED_DEF["jpeg"],
         "container_path": container_path(PLACED_DEF["jpeg"])},
        {"group": "provenance_input", "key": "picorv32.placed.def",
         "logical_path": logical_path(PLACED_DEF["picorv32"]),
         "host_path": PLACED_DEF["picorv32"],
         "container_path": container_path(PLACED_DEF["picorv32"])},
    ]
    for p in (REF_JSON["jpeg"], REF_JSON["picorv32"], PICO_CTS_REF_JSON,
              FLOW_CENSUS, ABLATION_CENSUS, INTEGRATION_CENSUS):
        specs.append({
            "group": "committed_oracle", "key": p.name,
            "logical_path": logical_path(p), "host_path": p,
            "container_path": container_path(p),
        })
    for p in (PICO_CTS_DEF, PICO_CTS_OURS_DEF, PICO_CTS_OURS_REPORT):
        specs.append({
            "group": "drift_baseline", "key": p.name,
            "logical_path": logical_path(p), "host_path": p,
            "container_path": container_path(p),
        })
    return specs


def _oracle_json(path: Path) -> dict:
    data = read_json(path)
    return data if isinstance(data, dict) else {}


def _census_file_sha(census_path: Path, key: str,
                     group: str | None = None) -> str | None:
    """sha256 recorded for `key` in a committed census's inputs.files[]."""
    data = read_json(census_path)
    if not isinstance(data, dict):
        return None
    for f in (data.get("inputs") or {}).get("files") or []:
        if not isinstance(f, dict):
            continue
        if group is not None and f.get("group") != group:
            continue
        if f.get("key") == key or f.get("path") == key:
            return f.get("sha256")
    return None


def expected_sha256(spec: dict):
    """(sha256_or_None, source, resolved) — the committed sibling-census
    oracle for this spec (picorv32.sdc resolves to the authoring-time
    pin instead), or (None, None, None) when the group carries
    no oracle (stamped only). `resolved=False` with a source means the
    oracle file exists but the entry is absent — an oracle-resolution
    failure, which the verdict treats as missing, never a skip."""
    group, key = spec["group"], spec["key"]
    if (group, key) == ("committed", "picorv32.sdc"):
        return (PINNED_PICO_SDC_SHA256,
                "authoring-time pin; picorv32.sdc is git-tracked "
                "(emit_placement_probe.py::PINNED_SDC_SHA256)", True)
    table = {
        ("committed", "jpeg.sdc"): (FLOW_CENSUS, "jpeg.sdc", None),
        ("provenance_input", "jpeg.placed.def"):
            (FLOW_CENSUS, "jpeg.placed.def", None),
        ("committed_oracle", "jpeg.reference.json"):
            (FLOW_CENSUS, "jpeg.reference.json", None),
        ("provenance_input", "picorv32.placed.def"):
            (ABLATION_CENSUS, "picorv32.placed.def", "cts_input"),
        ("committed_oracle", "picorv32.reference.json"):
            (ABLATION_CENSUS, "picorv32.reference.json", None),
        ("committed_oracle", "picorv32.cts.reference.json"):
            (ABLATION_CENSUS, "picorv32.cts.reference.json", None),
        ("committed_oracle", "flow_integration_probe_census.json"):
            (ABLATION_CENSUS, "flow_integration_probe_census.json", None),
    }
    ent = table.get((group, key))
    if ent is None:
        return None, None, None
    census_path, ck, cgroup = ent
    if not census_path.is_file():
        # The oracle JSON's own absence is already a `missing` record;
        # surface the dependency explicitly for the evidence trail.
        return None, logical_path(census_path), False
    sha = _census_file_sha(census_path, ck, cgroup)
    return sha, logical_path(census_path), sha is not None


def _def_counts_actual(path: Path) -> dict | None:
    if not path.is_file():
        return None
    try:
        c = parse_def_counts(path)
    except Exception:
        return None
    return {
        "components": c.get("components"),
        "nets": c.get("nets"),
        "special_nets": c.get("special_nets"),
        "pins": c.get("pins"),
        "units_dbu_per_micron": c.get("units_dbu_per_micron"),
    }


def content_check(spec: dict):
    """Oracle-backed content check for one input spec. Returns
    (expected, actual, match) or (None, None, None) when the group has
    no content oracle — stamped only. provenance_input DEFs are
    header-count checked against <d>.reference.json (the sha256 oracle
    is applied separately in measure_inputs)."""
    group, key = spec["group"], spec["key"]
    path = spec["host_path"]
    if group == "provenance_input":
        design = key.split(".", 1)[0]
        oracle = _oracle_json(REF_JSON[design])
        field_map = {
            "components": "instances",
            "nets": "signal_nets",
            "special_nets": "special_nets",
            "pins": "bterms_total",
        }
        actual = _def_counts_actual(path)
        expected = {k: oracle.get(v) for k, v in field_map.items()}
        if actual is None:
            return expected, None, False
        match = all(
            expected[k] is None or actual.get(k) == expected[k]
            for k in field_map
        )
        return expected, actual, match
    return None, None, None


def measure_inputs() -> list:
    records = []
    for spec in input_specs():
        expected, actual, content_match = content_check(spec)
        exp_sha, oracle_src, oracle_resolved = expected_sha256(spec)
        path = spec["host_path"]
        present = path.is_file()
        sha = sha256_file(path) if present else None
        sha_match = None
        if exp_sha is not None and present:
            sha_match = sha == exp_sha
        # match=False on any failed resolved check; True only when at
        # least one check ran and all passed; None when nothing to check.
        checks = [m for m in (content_match, sha_match) if m is not None]
        match = (all(checks) if checks else None)
        rec = {
            "group": spec["group"],
            "key": spec["key"],
            "logical_path": spec["logical_path"],
            "host_path": str(path),
            "container_path": spec.get("container_path"),
            "present": present,
            "bytes": path.stat().st_size if present else None,
            "sha256": sha,
            "expected_sha256": exp_sha,
            "oracle_source": oracle_src,
            "oracle_resolved": oracle_resolved,
            "oracle_unresolved": bool(
                oracle_src is not None and oracle_resolved is False
            ),
            "expected": expected,
            "actual": actual,
            "match": match,
        }
        records.append(rec)
    return records


# Groups whose absence/mismatch fails the verdict. drift_baseline
# entries are stamped for the post-run drift comparisons only —
# their absence degrades those sections to null+reason, never the
# verdict (harness.md).
GATING_GROUPS = frozenset(
    {"pdk", "committed", "committed_oracle", "provenance_input"})


def artifacts_verdict(records: list) -> str:
    gated = [r for r in records if r["group"] in GATING_GROUPS]
    if any(not r["present"] for r in gated):
        return "missing"
    if any(r.get("oracle_unresolved") for r in gated):
        return "missing"
    if any(r["match"] is False for r in gated):
        return "mismatch"
    return "ok"


def cmd_artifacts() -> int:
    ART_DIR.mkdir(parents=True, exist_ok=True)
    records = measure_inputs()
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
    return 0


def artifacts_verdict_now() -> str:
    """Read the pinned verdict without re-hashing (guard path)."""
    data = read_json(ARTIFACTS_JSON)
    if not isinstance(data, dict):
        return "missing"
    return str(data.get("verdict") or "missing")


def stage_inputs_reason(design: str) -> str | None:
    """Guard for the host ours stage and the emitter-side checks: the
    artifacts verdict must be ok and this design's consumed inputs must
    still exist on disk."""
    if artifacts_verdict_now() != "ok":
        return ("artifacts verdict != ok — run "
                "cts_probe.sh artifacts first")
    consumed = [LIB, TLEF, LEF, PLACED_DEF[design], DESIGN_SDC[design]]
    missing = [logical_path(p) for p in consumed if not p.is_file()]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


# ---------------------------------------------------------------------------
# ours — one grus-eda cts per design on the pinned placed DEF + plain .sdc
# ---------------------------------------------------------------------------


def _ours_paths(design: str) -> dict:
    """Ours-leg paths — the hybrid layout from engines.md: the
    tool-written products (--def-out/--report) live design-first at
    runs/cts-probe/<d>/ours/, the probe-side stage record + logs live
    phase-first at runs/cts-probe/ours/<d>/."""
    prod_dir = DP / design / "ours"
    rec_dir = OURS_DIR / design
    return {
        "prod_dir": prod_dir,
        "rec_dir": rec_dir,
        "def_out": prod_dir / f"{design}.cts.ours.def",
        "report": prod_dir / f"{design}.cts.ours.report.json",
        "json": rec_dir / f"{design}.cts.json",
        "stdout": rec_dir / f"{design}.cts.stdout.log",
        "stderr": rec_dir / f"{design}.cts.stderr.log",
        "placed_def": PLACED_DEF[design],
        "sdc": DESIGN_SDC[design],
    }


def _ref_paths(design: str) -> dict:
    """Ref-leg paths — same hybrid: the committed Tcl writes its
    products (cts.def, cts_census.txt, cts_scalars.tcl) design-first at
    runs/cts-probe/<d>/ref/ via absolute /work paths; the probe-side
    openroad_cts_ref captures + skipped.txt live at
    runs/cts-probe/ref/<d>/."""
    prod_dir = DP / design / "ref"
    cap_dir = REF_DIR / design
    return {
        "prod_dir": prod_dir,
        "cap_dir": cap_dir,
        "def": prod_dir / f"{design}.cts.def",
        "census": prod_dir / "cts_census.txt",
        "scalars": prod_dir / "cts_scalars.tcl",
        "skipped": cap_dir / "skipped.txt",
    }


def _ours_build() -> tuple:
    be_s = read_text(OURS_DIR / "cargo-build.exit").strip()
    build_exit = inum(be_s) if be_s else None
    return build_exit, _build_block(build_exit, OURS_DIR / "cargo-build.log")


def _run_cts(design: str, build: dict) -> dict:
    """One `grus-eda cts` invocation — the generate_cts_ours.sh argv
    shape with the plain committed .sdc and zero flag overrides."""
    p = _ours_paths(design)
    p["prod_dir"].mkdir(parents=True, exist_ok=True)
    p["rec_dir"].mkdir(parents=True, exist_ok=True)
    p["def_out"].unlink(missing_ok=True)
    p["report"].unlink(missing_ok=True)
    rec = _not_ran_stage("cts", "not_run", build)
    rec["record_path"] = rel_design(p["json"])
    rec["design"] = design
    if build.get("status") != "ok":
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed"
        )
        p["json"].write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not GRUS.is_file():
        rec["reason"] = f"binary_missing ({GRUS})"
        p["json"].write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    reason = stage_inputs_reason(design)
    if reason is not None:
        rec["reason"] = "inputs_unavailable"
        rec["first_error"] = reason
        rec["first_error_source"] = "guard"
        p["json"].write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    args = [
        str(GRUS), "cts",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--lib", str(LIB),
        "--def", str(p["placed_def"]),
        "--sdc", str(p["sdc"]),
        "--def-out", str(p["def_out"]),
        "--report", str(p["report"]),
    ]
    inputs = [
        _input_stamp("def", p["placed_def"]),
        _input_stamp("sdc", p["sdc"]),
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
        rel_design(p["json"]),
    )
    rec["design"] = design
    rec["logs"] = {"stdout": rel_design(p["stdout"]),
                   "stderr": rel_design(p["stderr"])}
    rec["load_phases"] = {
        "observed": False, "phases": {},
        "expected": cts.CTS_PHASES, "missing": cts.CTS_PHASES,
    }

    rc, out_text, err_text, timed_out, runtime_ms = _run_grus(
        args, p["stdout"], p["stderr"], env_extra={"GRUS_PHASE_TIMING": "1"})
    rec["exit_code"] = rc
    rec["runtime_ms"] = runtime_ms
    rec["timed_out"] = timed_out

    rec["metrics"] = {"cts_line": parse_cts_stdout(out_text)}
    m = placement.RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["load_phases"] = parse_load_phases(err_text)
    rec["warnings"] = probe_warnings(err_text)

    rep = parse_report_json(p["report"])
    report = rep.get("report")
    rec["metrics"]["report"] = report
    rec["metrics"]["report_parse_status"] = rep.get("parse_status")
    if rep.get("fields") is not None:
        rec["metrics"]["report_fields"] = rep["fields"]
    if isinstance(report, dict):
        rec["metrics"]["report_missing_fields"] = [
            k for k in EXPECTED_REPORT_KEYS if k not in report
        ]

    placed_sha = (sha256_file(p["placed_def"])
                  if p["placed_def"].is_file() else None)
    def_arg_sha = next(
        (i.get("sha256") for i in inputs if i.get("role") == "def"), None)
    rec["composition_link"] = {
        "def_arg_sha256": def_arg_sha,
        "placed_def_sha256": placed_sha,
        "match": bool(def_arg_sha and def_arg_sha == placed_sha),
    }

    failed = timed_out or rc != 0
    if failed:
        rec["first_error"], rec["first_error_source"] = cts_first_error(
            err_text, out_text, timed_out, rc
        )
        cls, evidence = _classify_grus_failure(rec)
        if cls is not None:
            rec["failure_class"] = cls
            rec["failure_evidence"] = evidence

    rec["outputs"]["out_def"] = _output_stamp(p["def_out"])
    rec["outputs"]["report"] = _output_stamp(p["report"])
    rec["out_def"] = dict(rec["outputs"]["out_def"])
    rec["report"] = dict(rec["outputs"]["report"])

    cts_line_ok = (rec["metrics"]["cts_line"] or {}).get(
        "parse_status") == "ok"
    report_ok = rec["metrics"].get("report_parse_status") == "ok"
    rec["completed"] = bool(
        rc == 0 and not timed_out and rec["out_def"]["present"]
        and cts_line_ok and report_ok
    )
    p["json"].write_text(json.dumps(rec, indent=2) + "\n")
    print(f"cts[{design}]: exit={rc} {runtime_ms}ms "
          f"completed={rec['completed']}")
    return rec


def cmd_ours() -> int:
    _be, build = _ours_build()
    for d in DESIGNS:
        _run_cts(d, build)
    return 0


# ---------------------------------------------------------------------------
# ref leg record — the in-probe TritonCTS captures under ref/<d>/
# ---------------------------------------------------------------------------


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


def _cts_scalars_typed(path: Path) -> dict:
    """`set k v` lines from the ref Tcl's cts_scalars.tcl — typed."""
    raw = parse_scalars(path)
    out = {}
    int_keys = {"def_components", "def_signal_nets", "sink_pins",
                "clock_net_count", "clock_net_hpwl_dbu"}
    float_keys = {"wcs_setup", "wcs_hold", "lat_min", "lat_max"}
    for k, v in raw.items():
        if k in int_keys:
            out[k] = inum(v)
        elif k in float_keys:
            out[k] = fnum(v)
        else:
            out[k] = v
    return out


def build_ref_leg(design: str) -> dict:
    """The ref-leg projection for comparison/census: the
    openroad_cts_ref process quartet (phase-first captures) plus the
    parsed cts_census.txt / cts_scalars.tcl / report surface (the
    design-first products the committed Tcl wrote). A TritonCTS
    failure is a measured finding (first_blocking_class: tritoncts),
    not a probe failure."""
    rp = _ref_paths(design)
    cap = cap_exit(rp["cap_dir"], "openroad_cts_ref")
    def_path = rp["def"]
    census_path = rp["census"]
    scalars_path = rp["scalars"]
    tcl_path = REF_TCL[design]
    skipped = read_text(rp["skipped"]).strip() or None
    census = parse_census_file(census_path)
    surface = ({"surface": {}, "checks": {}}
               if not cap["log_text"]
               else parse_report_surface(cap["log_text"]))
    rec = {
        "design": design,
        "engine": "ref",
        "ran": cap["exit_present"],
        "reason": (None if cap["exit_present"]
                   else ("skipped" if skipped else "record_missing")),
        "skipped_reason": skipped,
        "tcl": {
            "path": rel_design(tcl_path),
            "sha256": (sha256_file(tcl_path)
                       if tcl_path.is_file() else None),
        },
        "command": cap["command"],
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
        "input_def": _file_stamp(PLACED_DEF[design]),
        "input_sdc": _file_stamp(DESIGN_SDC[design]),
        "out_def": _file_stamp(def_path),
        "cts_census_file": _file_stamp(census_path),
        "cts_scalars_file": _file_stamp(scalars_path),
        "scalars": _cts_scalars_typed(scalars_path),
        "census": census,
        "report_surface": surface.get("surface") or {},
        "report_checks": surface.get("checks") or {},
        "completed": bool(
            cap["exit_present"]
            and cap["exit_code"] == 0
            and def_path.is_file()
        ),
    }
    return rec


def _ours_stage_record(design: str) -> dict:
    p = _ours_paths(design)
    _be, build = _ours_build()
    rec = read_json(p["json"])
    if isinstance(rec, dict):
        out = dict(rec)
    else:
        out = _not_ran_stage("cts", "record_missing", build)
    out.setdefault("record_path", rel_design(p["json"]))
    out.setdefault("build", build)
    out.setdefault("design", design)
    return out


# ---------------------------------------------------------------------------
# analysis legs — the identical-Tcl OpenROAD captures under
# analyze/<d>/<e>/
# ---------------------------------------------------------------------------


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


def _staged_def_info(leg_dir: Path, source: Path,
                     staged_name: str) -> dict:
    staged = leg_dir / staged_name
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


def parse_sink_arrivals(path: Path) -> dict:
    """sink_arrivals.tsv — `pin<TAB>arrival_max_rise<TAB>net_name` per
    register clock pin (the extended per-pin dump; the committed recipes
    kept only min/max)."""
    out = {"rows": [], "count": 0, "malformed": 0,
           "net_unclassified": 0, "parse_status": "missing"}
    if not path.is_file():
        return out
    for line in read_text(path).splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 3:
            out["malformed"] += 1
            continue
        try:
            arr = float(parts[1])
        except ValueError:
            out["malformed"] += 1
            continue
        if parts[2] == "-":
            out["net_unclassified"] += 1
        out["rows"].append(
            {"pin": parts[0], "arrival": arr, "net": parts[2]})
    out["count"] = len(out["rows"])
    out["parse_status"] = (
        "ok" if out["count"] and not out["malformed"]
        else "partial" if out["count"]
        else "empty"
    )
    return out


def parse_clk_cells(path: Path) -> dict:
    """clk_cells.tsv — `iname<TAB>master<TAB>in_nets<TAB>out_nets
    <TAB>out_fanouts` per clk*-named instance; `-` marks an empty field,
    `|` joins multi-entry fields, out_fanouts[i] is the ITerm count of
    out_nets[i] (same convention as cts_census.txt: <= 1 is the
    dummy-load classifier)."""
    out = {"cells": {}, "order": [], "count": 0, "malformed": 0,
           "parse_status": "missing"}
    if not path.is_file():
        return out
    for line in read_text(path).splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 5:
            out["malformed"] += 1
            continue
        iname, master, in_n, out_n, out_f = parts
        in_nets = [] if in_n == "-" else in_n.split("|")
        out_nets = [] if out_n == "-" else out_n.split("|")
        fan_raw = [] if out_f == "-" else out_f.split("|")
        out_fanouts = []
        for tok in fan_raw:
            try:
                out_fanouts.append(int(tok))
            except ValueError:
                out_fanouts.append(None)
        while len(out_fanouts) < len(out_nets):
            out_fanouts.append(None)
        out["cells"][iname] = {
            "master": master,
            "in_nets": in_nets,
            "out_nets": out_nets,
            "out_fanouts": out_fanouts[:len(out_nets)],
        }
        out["order"].append(iname)
    out["count"] = len(out["cells"])
    out["parse_status"] = (
        "ok" if out["count"] and not out["malformed"]
        else "partial" if out["count"]
        else "empty"
    )
    return out


def _percentile(sorted_vals: list, q: float):
    """Linear-interpolation percentile — rank q*(n-1), the numpy
    default / statistics.quantiles inclusive equivalent, stdlib only."""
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


def arrival_stats(values: list) -> dict | None:
    """Population stats over one leg's own sink set — never pooled."""
    if not values:
        return None
    sv = sorted(values)
    n = len(sv)
    mean = sum(sv) / n
    var = sum((x - mean) ** 2 for x in sv) / n
    return {
        "count": n,
        "min": round(sv[0], 6),
        "max": round(sv[-1], 6),
        "spread": round(sv[-1] - sv[0], 6),
        "mean": round(mean, 6),
        "stdev": round(var ** 0.5, 6),
        "p50": round(_percentile(sv, 0.50), 6),
        "p90": round(_percentile(sv, 0.90), 6),
        "p99": round(_percentile(sv, 0.99), 6),
    }


def _is_dummy_cell(cell: dict) -> bool:
    """out_nets empty (dangling output) or every out_fanouts <= 1 —
    the reference fanout <= 1 convention. A None fanout (malformed
    field) is treated as tree, never silently dummy."""
    if not cell["out_nets"]:
        return True
    return all(f is not None and f <= 1 for f in cell["out_fanouts"])


def build_topology(clk: dict, arrivals: dict) -> dict:
    """BFS level reconstruction + per-level load/fanout tables +
    buffer mix, per census.md. All joins are on net-name strings —
    both TSVs come from the same DEF so names are unique per net."""
    cells = clk["cells"]
    topo = {
        "root": None,
        "root_anomaly": None,
        "levels": {},
        "unreached_cells": [],
        "net_driver": {},
        "unclassified_drivers": 0,
        "level_loads": [],
        "arrival_per_level": [],
        "buffer_mix": {"tree": {}, "dummy": {}, "total": len(cells)},
    }
    if not cells:
        topo["root_anomaly"] = {"reason": "no clk* cells parsed"}
        return topo

    # net -> driving clk cell (first writer wins; one driver per net in
    # a well-formed tree — multi-driver nets are recorded, not hidden).
    net_drivers: dict = {}
    for iname, c in cells.items():
        for nn in c["out_nets"]:
            net_drivers.setdefault(nn, []).append(iname)
    topo["net_driver"] = {
        nn: drv[0] for nn, drv in net_drivers.items() if drv
    }
    multi = {nn: d for nn, d in net_drivers.items() if len(d) > 1}
    if multi:
        topo["multi_driver_nets"] = {
            nn: d[:5] for nn, d in sorted(multi.items())[:20]
        }

    driven_nets = set(net_drivers.keys())
    roots = [
        iname for iname, c in cells.items()
        if c["in_nets"]
        and all(nn not in driven_nets for nn in c["in_nets"])
    ]
    if len(roots) != 1:
        topo["root_anomaly"] = {
            "candidate_count": len(roots),
            "candidates": sorted(roots)[:20],
        }
    else:
        topo["root"] = roots[0]

    # BFS: level(c) = 1 + min(level(d) for d in drivers(c)). Relaxation
    # order handles the DAG; clk trees have no cycles. Children of a
    # cell are the clk cells whose INPUT nets include this cell's
    # output nets — net_drivers maps net->driver and cannot descend.
    net_loads: dict = {}
    for iname, c in cells.items():
        for nn in c["in_nets"]:
            net_loads.setdefault(nn, []).append(iname)
    levels: dict = {}
    queue = []
    for r in roots:
        levels[r] = 0
        queue.append(r)
    head = 0
    while head < len(queue):
        cur = queue[head]
        head += 1
        for nn in cells[cur]["out_nets"]:
            for child in net_loads.get(nn, []):
                if child == cur:
                    continue
                nl = levels[cur] + 1
                if child not in levels or nl < levels[child]:
                    levels[child] = nl
                    queue.append(child)
    topo["levels"] = levels
    topo["unreached_cells"] = sorted(
        i for i in cells if i not in levels)

    # buffer_mix — tree vs dummy master histograms.
    tree_mix: dict = {}
    dummy_mix: dict = {}
    for iname, c in cells.items():
        tgt = dummy_mix if _is_dummy_cell(c) else tree_mix
        tgt[c["master"]] = tgt.get(c["master"], 0) + 1
    topo["buffer_mix"] = {
        "tree": dict(sorted(tree_mix.items())),
        "dummy": dict(sorted(dummy_mix.items())),
        "total": len(cells),
        "dummy_cells": sum(dummy_mix.values()),
        "tree_cells": sum(tree_mix.values()),
    }

    # Per-level populations. Buffers/dummies sit AT their BFS level;
    # a sink's level is level(driver) + 1 (it hangs below its driver).
    buffers_by_level: dict = {}
    dummies_by_level: dict = {}
    for iname, lv in levels.items():
        c = cells[iname]
        tgt = (dummies_by_level if _is_dummy_cell(c)
               else buffers_by_level)
        tgt.setdefault(lv, []).append(iname)

    sink_levels: dict = {}
    sink_values: dict = {}
    for row in arrivals.get("rows", []):
        drv = topo["net_driver"].get(row["net"])
        if drv is None or drv not in levels:
            topo["unclassified_drivers"] += 1
            continue
        sl = levels[drv] + 1
        sink_levels[sl] = sink_levels.get(sl, 0) + 1
        sink_values.setdefault(sl, []).append(row["arrival"])

    all_levels = sorted(
        set(buffers_by_level) | set(dummies_by_level) | set(sink_levels))
    for lv in all_levels:
        bufs = buffers_by_level.get(lv, [])
        dums = dummies_by_level.get(lv, [])
        fans = [
            f for iname in bufs for f in cells[iname]["out_fanouts"]
            if f is not None
        ]
        topo["level_loads"].append({
            "level": lv,
            "buffers": len(bufs),
            "sinks": sink_levels.get(lv, 0),
            "dummies": len(dums),
            "fanout_min": min(fans) if fans else None,
            "fanout_max": max(fans) if fans else None,
            "fanout_mean": (
                round(sum(fans) / len(fans), 3) if fans else None),
        })

    # arrival per_level — level = the sink driver's BFS level, so
    # level 0 = sinks driven directly by the root buffer's output net.
    per_level_vals: dict = {}
    for row in arrivals.get("rows", []):
        drv = topo["net_driver"].get(row["net"])
        if drv is None or drv not in levels:
            continue
        dl = levels[drv]
        per_level_vals.setdefault(dl, []).append(row["arrival"])
    for dl in sorted(per_level_vals):
        vals = per_level_vals[dl]
        st = arrival_stats(vals)
        if st is not None:
            st["level"] = dl
            st["sinks"] = st.pop("count")
            topo["arrival_per_level"].append(st)
    return topo


def _leg_metrics(scalars: dict) -> dict:
    lat_min = scalars.get("lat_min")
    lat_max = scalars.get("lat_max")
    spread = (lat_max - lat_min
              if lat_min is not None and lat_max is not None else None)
    return {k: scalars.get(k) for k in METRIC_KEYS if k != "lat_spread"} | {
        "lat_spread": spread,
    }


def build_analysis_leg(design: str, engine: str) -> dict:
    """One analysis leg block: ran/skipped_reason/staged_def/tcl/
    openroad_analysis/stages/check_placement/clock_skew/
    insertion_latency/wns_tns/def_stats/clock_net/census/
    sink_arrivals/level_loads/buffer_mix/topology/metrics/ok —
    degrade-not-fail throughout."""
    leg_dir = AN_DIR / design / engine
    if engine == "ours":
        source = _ours_paths(design)["def_out"]
    else:
        source = _ref_paths(design)["def"]
    staged_name = f"{design}.cts.def"
    rec = {
        "leg": f"{design}/{engine}",
        "design": design,
        "engine": engine,
        "ran": False,
        "skipped_reason": None,
        "staged_def": _staged_def_info(leg_dir, source, staged_name),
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
            "lat_min": None, "lat_max": None, "lat_spread": None,
            "sink_pins": None, "parse_status": "unavailable",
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
        "sink_arrivals": {"parse_status": "unavailable"},
        "level_loads": [],
        "buffer_mix": None,
        "topology": None,
        "scalars": {},
        "scalars_present": [],
        "pin_net_accessor": {"db_lookup_hit": None,
                             "db_lookup_miss": None, "method": None},
        "warning_error_census": None,
        "coded_lines": 0,
        "warning_excerpts": [],
        "metrics": {},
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

    lat_min = scalars.get("lat_min")
    lat_max = scalars.get("lat_max")
    lat_keys = ("lat_min", "lat_max", "sink_pins")
    rec["insertion_latency"].update({
        "lat_min": lat_min,
        "lat_max": lat_max,
        "lat_spread": (
            lat_max - lat_min
            if lat_min is not None and lat_max is not None else None
        ),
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

    arrivals = parse_sink_arrivals(leg_dir / "sink_arrivals.tsv")
    clk_cells = parse_clk_cells(leg_dir / "clk_cells.tsv")
    topo = build_topology(clk_cells, arrivals)
    rec["sink_arrivals"] = {
        "count": arrivals["count"],
        "malformed": arrivals["malformed"],
        "net_unclassified": arrivals["net_unclassified"],
        "parse_status": arrivals["parse_status"],
        "stats": arrival_stats(
            [r["arrival"] for r in arrivals["rows"]]),
        "per_level": topo["arrival_per_level"],
    }
    by_master: dict = {}
    for c in clk_cells["cells"].values():
        by_master[c["master"]] = by_master.get(c["master"], 0) + 1
    rec["census"] = {
        "count": clk_cells["count"],
        "malformed": clk_cells["malformed"],
        "parse_status": clk_cells["parse_status"],
        "by_master": dict(sorted(by_master.items())),
        "clock_cell_instances_tcl": scalars.get("clock_cell_instances"),
    }
    rec["level_loads"] = topo["level_loads"]
    rec["buffer_mix"] = topo["buffer_mix"]
    rec["topology"] = {
        "root": topo["root"],
        "root_anomaly": topo["root_anomaly"],
        "unreached_cells": topo["unreached_cells"],
        "unclassified_drivers": topo["unclassified_drivers"],
        "multi_driver_nets": topo.get("multi_driver_nets"),
        "max_bfs_level": (max(topo["levels"].values())
                          if topo["levels"] else None),
    }

    m_hit = re.search(r"^PIN_DB_HIT (\d+)\s*$", log_text, re.M)
    m_miss = re.search(r"^PIN_DB_MISS (\d+)\s*$", log_text, re.M)
    rec["pin_net_accessor"] = {
        "db_lookup_hit": inum(m_hit.group(1)) if m_hit else None,
        "db_lookup_miss": inum(m_miss.group(1)) if m_miss else None,
        "method": ("db findInst + MTerm-name match + ITerm getNet "
                   "(STA get_nets -of_objects returns non-DEF "
                   "namespace names — verified on the pinned image)"),
    }

    staged = leg_dir / staged_name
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

    # Sanity cross-checks — Tcl counts vs Python reconstruction vs the
    # engine's own report (census.md). Recorded, never forced.
    tcl_cc = scalars.get("clock_cell_instances")
    py_cc = clk_cells["count"]
    tcl_sp = scalars.get("sink_pins")
    py_sp = arrivals["count"]
    dummy_py = topo["buffer_mix"]["dummy_cells"]
    dummy_engine = None
    if engine == "ours":
        stage = _ours_stage_record(design)
        rep = ((stage.get("metrics") or {}).get("report") or {})
        dl = rep.get("dummy_loads")
        if isinstance(dl, dict):
            dummy_engine = sum(v for v in dl.values()
                               if isinstance(v, (int, float)))
        tree_depth_engine = rep.get("tree_depth")
    else:
        ref = build_ref_leg(design)
        cen = ref.get("census") or {}
        dummy_engine = sum(
            (cen.get("dummy") or {}).values()) or None
        tree_depth_engine = (
            (ref.get("report_surface") or {}).get("tree_depth"))
    max_bfs = topo["levels"] and max(topo["levels"].values())
    rec["topology"]["cross_checks"] = {
        "clock_cell_instances_tcl": tcl_cc,
        "clock_cell_instances_python": py_cc,
        "clock_cell_instances_match": (
            tcl_cc is not None and py_cc is not None
            and tcl_cc == py_cc),
        "sink_pins_tcl": tcl_sp,
        "sink_pins_python": py_sp,
        "sink_pins_match": (
            tcl_sp is not None and py_sp is not None
            and tcl_sp == py_sp),
        "dummy_loads_python": dummy_py,
        "dummy_loads_engine": dummy_engine,
        "dummy_loads_match": (
            dummy_engine is not None and dummy_py == dummy_engine),
        "tree_depth_engine": tree_depth_engine,
        "tree_depth_bfs_max_level_plus1": (
            max_bfs + 1 if max_bfs is not None else None),
    }

    lines = log_text.splitlines()
    rec["warning_error_census"] = code_census(lines)
    rec["coded_lines"] = sum(1 for ln in lines if LOG_CODES.match(ln))
    rec["warning_excerpts"] = bucket_excerpts(lines, limit=20)

    rec["metrics"] = _leg_metrics(scalars)

    # ok: exit 0 alone is never success — every required stage marker
    # must have completed and the core scalars must parse.
    markers_done = all(
        rec["stages"][s]["completed"] for s in ANALYZE_STAGES
    )
    core_scalars = all(
        scalars.get(k) is not None for k in REQUIRED_SCALARS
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


# ---------------------------------------------------------------------------
# tcl identity + per-design comparison
# ---------------------------------------------------------------------------


def tcl_identical_modulo_input_paths() -> dict:
    """The four generated analyze.tcl files must be identical except the
    per-leg input-path tokens. Tokens LIB/TLEF/LEF are identical
    everywhere; DEF differs per leg by construction and SDC differs per
    design (jpeg.sdc vs picorv32.sdc — different committed files, so the
    'only DEF path differs' phrasing of the design doc is realized as
    'only the /work/-rooted input paths differ'). Lines containing
    '/work/' are blanked before the pairwise diff; the result is a
    single bool + per-leg sha256s. `false` is a probe bug, recorded as
    a warning — the comparison is still emitted."""
    legs = {}
    texts = {}
    for d in DESIGNS:
        for e in ENGINES:
            tcl = AN_DIR / d / e / "analyze.tcl"
            key = f"{d}/{e}"
            legs[key] = {
                "path": rel_design(tcl) if tcl.is_file() else None,
                "sha256": sha256_file(tcl) if tcl.is_file() else None,
            }
            if tcl.is_file():
                texts[key] = read_text(tcl)

    def blanked(text: str) -> str:
        return "\n".join(
            "<INPUT_PATH>" if "/work/" in ln else ln
            for ln in text.splitlines()
        )

    blanked_texts = {k: blanked(t) for k, t in texts.items()}
    ok = None
    if len(blanked_texts) == 4:
        vals = list(blanked_texts.values())
        ok = all(v == vals[0] for v in vals)
    return {
        "ok": ok,
        "legs": legs,
        "blanked": "lines containing /work/ (DEF + SDC input paths)",
    }


def _delta(a, b):
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return round(a - b, 6)
    return None


def build_design_comparison(an_ours: dict, an_ref: dict) -> dict:
    """ours-vs-ref deltas on the normalized metric surface + arrival
    stats + engine mix. Deltas are computed only when both legs are ok;
    otherwise null with the missing leg named."""
    mo = (an_ours.get("metrics") or {}) if an_ours.get("ok") else {}
    mr = (an_ref.get("metrics") or {}) if an_ref.get("ok") else {}
    metrics = {}
    for k in METRIC_KEYS:
        o, r = mo.get(k), mr.get(k)
        entry = {"ours": o, "ref": r,
                 "delta_ours_minus_ref": _delta(o, r)}
        if not an_ours.get("ok") or not an_ref.get("ok"):
            missing = [
                n for n, leg in (("ours", an_ours), ("ref", an_ref))
                if not leg.get("ok")
            ]
            entry["missing_leg"] = missing
        metrics[k] = entry

    so = ((an_ours.get("sink_arrivals") or {}).get("stats")
          if an_ours.get("ok") else None)
    sr = ((an_ref.get("sink_arrivals") or {}).get("stats")
          if an_ref.get("ok") else None)
    arr_delta = {}
    for k in ("min", "max", "spread", "mean", "stdev", "p50", "p90",
              "p99"):
        arr_delta[k] = _delta(
            (so or {}).get(k), (sr or {}).get(k))

    bo = an_ours.get("buffer_mix") if an_ours.get("ok") else None
    br = an_ref.get("buffer_mix") if an_ref.get("ok") else None
    return {
        "legs_ok": {"ours": bool(an_ours.get("ok")),
                    "ref": bool(an_ref.get("ok"))},
        "metrics": metrics,
        "arrival": {
            "ours": so, "ref": sr, "delta_ours_minus_ref": arr_delta,
        },
        "engine_mix": {"ours": bo, "ref": br},
    }


# ---------------------------------------------------------------------------
# drift + reference_recheck (informational, never gating)
# ---------------------------------------------------------------------------


def _in_cts_scalars(design: str) -> dict:
    """This probe's own in-CTS scalars for the ref leg (the committed
    Tcl's cts_scalars.tcl — written inside the CTS process at the
    design-first product path)."""
    return _cts_scalars_typed(_ref_paths(design)["scalars"])


def _analysis_scalars(design: str, engine: str) -> dict:
    leg = build_analysis_leg(design, engine)
    return leg.get("scalars") or {}


def build_drift() -> dict:
    drift = {}
    # ours legs
    for d in DESIGNS:
        stage = _ours_stage_record(d)
        fresh_sha = ((stage.get("out_def") or {}).get("sha256"))
        if d == "picorv32":
            stale_sha = (sha256_file(PICO_CTS_OURS_DEF)
                         if PICO_CTS_OURS_DEF.is_file() else None)
            identical = (fresh_sha is not None
                         and stale_sha is not None
                         and fresh_sha == stale_sha)
            drift["ours_picorv32"] = {
                "fresh_def_sha256": fresh_sha,
                "stale_def_sha256": stale_sha,
                "stale_path": rel_design(PICO_CTS_OURS_DEF),
                "identical": identical,
                "note": (
                    "stale picorv32.cts.ours.def was generated "
                    "2026-11-23 under picorv32.cts.sdc by "
                    "generate_cts_ours.sh, before repair_clock_levels "
                    "and later CTS work — informational only, never "
                    "an oracle"),
                "expected_cause_if_different": (
                    "repair_clock_levels dummy pass postdates the "
                    "stale artifact" if not identical else None),
            }
        else:
            drift["ours_jpeg"] = {
                "status": "no_baseline",
                "fresh_def_sha256": fresh_sha,
                "note": (
                    "the flow probe's ours leg consumed grus-eda's own "
                    "place DEF — a different input; genuinely new "
                    "measurement, nothing to drift against"),
            }

    # ref legs
    flow_census = _oracle_json(FLOW_CENSUS)
    ch = ((flow_census.get("chains") or {}).get("ref") or {})
    gen = ch.get("cts_generation") or {}
    recorded_sha = ((gen.get("out_def") or {}).get("sha256"))
    jpeg_ref = build_ref_leg("jpeg")
    fresh_jpeg_sha = ((jpeg_ref.get("out_def") or {}).get("sha256"))
    fresh_scalars = _in_cts_scalars("jpeg")
    recorded_scalars = ch.get("cts_scalars") or gen.get("scalars") or {}
    scalar_recheck = {}
    for k in ("def_components", "def_signal_nets", "wcs_setup",
              "wcs_hold", "lat_min", "lat_max", "sink_pins",
              "clock_net_hpwl_dbu", "clock_net_count"):
        fv, rv = fresh_scalars.get(k), recorded_scalars.get(k)
        scalar_recheck[k] = {
            "fresh": fv, "recorded": rv,
            "delta": (_delta(fv, rv)
                      if isinstance(fv, (int, float))
                      and isinstance(rv, (int, float)) else None),
        }
    drift["ref_jpeg"] = {
        "fresh_def_sha256": fresh_jpeg_sha,
        "recorded_def_sha256": recorded_sha,
        "recorded_source": logical_path(FLOW_CENSUS),
        "identical": (fresh_jpeg_sha is not None
                      and recorded_sha is not None
                      and fresh_jpeg_sha == recorded_sha),
        "scalar_recheck": scalar_recheck,
        "note": (
            "flow_probe_census.json chains.ref.cts_generation recorded "
            "the in-probe TritonCTS DEF on the same jpeg.placed.def + "
            "jpeg.sdc inputs and recipe — reference_measured drift "
            "check, not an oracle gate"),
    }

    pico_ref = build_ref_leg("picorv32")
    fresh_pico_sha = ((pico_ref.get("out_def") or {}).get("sha256"))
    committed_pico_sha = (sha256_file(PICO_CTS_DEF)
                          if PICO_CTS_DEF.is_file() else None)
    ref_json = _oracle_json(PICO_CTS_REF_JSON)
    surf = pico_ref.get("report_surface") or {}
    cen = pico_ref.get("census") or {}
    sc = _in_cts_scalars("picorv32")
    field_recheck = {
        "inserted_instances": {
            "fresh": cen.get("total"),
            "committed": ref_json.get("inserted_instances"),
        },
        "tree_depth": {
            "fresh": surf.get("tree_depth"),
            "committed": ref_json.get("tree_depth"),
        },
        "skew_setup_ns": {
            "fresh": ((surf.get("skew_tables") or {}).get("setup")
                      or {}).get("skew"),
            "committed": ref_json.get("skew_setup_ns"),
        },
        "latency_max_ns": {
            "fresh": sc.get("lat_max"),
            "committed": ref_json.get("latency_max_ns"),
        },
        "latency_min_ns": {
            "fresh": sc.get("lat_min"),
            "committed": ref_json.get("latency_min_ns"),
        },
        "def_components": {
            "fresh": sc.get("def_components"),
            "committed": ref_json.get("def_components"),
        },
        "def_signal_nets": {
            "fresh": sc.get("def_signal_nets"),
            "committed": ref_json.get("def_signal_nets"),
        },
        "sinks": {
            "fresh": sc.get("sink_pins"),
            "committed": ref_json.get("sinks"),
        },
    }
    drift["ref_picorv32"] = {
        "fresh_def_sha256": fresh_pico_sha,
        "committed_def_sha256": committed_pico_sha,
        "committed_path": rel_design(PICO_CTS_DEF),
        "identical": (fresh_pico_sha is not None
                      and committed_pico_sha is not None
                      and fresh_pico_sha == committed_pico_sha),
        "field_recheck_vs_picorv32_cts_reference_json": field_recheck,
        "note": (
            "generate_cts_ref.sh claims byte-reproduction of "
            "picorv32.cts.def — a diff is a finding, not noise"),
    }
    return drift


def build_reference_recheck() -> dict:
    """in-CTS process numbers vs this probe's analysis-process numbers
    on the SAME post-CTS DEF — the gf180 reference_recheck precedent:
    process-dependent STA differences (~1 ps class) are themselves
    recorded. Only the ref legs have an in-CTS OpenROAD surface; the
    ours legs' in-tool report is a different engine, not a recheck."""
    out = {}
    for d in DESIGNS:
        in_cts = _in_cts_scalars(d)
        an = _analysis_scalars(d, "ref")
        entry = {"in_cts": {}, "analysis": {}, "delta": {}}
        for k_in, k_an in (("wcs_setup", "wcs_setup"),
                           ("wcs_hold", "wcs_hold"),
                           ("lat_min", "lat_min"),
                           ("lat_max", "lat_max"),
                           ("sink_pins", "sink_pins")):
            iv, av = in_cts.get(k_in), an.get(k_an)
            entry["in_cts"][k_in] = iv
            entry["analysis"][k_an] = av
            entry["delta"][k_an] = _delta(iv, av)
        entry["note"] = (
            "same DEF, two processes — in-CTS scalars vs the "
            "analysis-only placement-parasitics surface; expected "
            "class is ~1 ps process-dependent STA deltas. "
            "estimate_parasitics -placement is propagation-state "
            "sensitive (measured: unpropagated-clock estimation "
            "under-annotates clock-tree nets by ~0.28 ns latency on "
            "jpeg ref), so the analyze Tcl propagates the clock "
            "BEFORE parasitics — this recheck is the guard that the "
            "ordering reproduces the in-CTS surface"
        )
        out[f"{d}.ref"] = entry
        out[f"{d}.ours"] = {
            "status": "no_in_cts_oracle",
            "note": (
                "grus-eda cts emits no OpenROAD-STA in-CTS surface; "
                "the ours comparison is analysis-leg vs analysis-leg "
                "only"),
        }
    return out


# ---------------------------------------------------------------------------
# first_blocking_class — ordered first-match across the leg graph
# ---------------------------------------------------------------------------


def _log_error_lines(log_text: str) -> list:
    return [
        ln.strip()[:200] for ln in log_text.splitlines()
        if RE_ERR_LINE.search(ln)
    ]


def _def_parse_hit(leg: dict, upstream: dict, tag: str):
    """def_parse evidence or None: the analysis leg failed at/before
    read_inputs completed, or a DEF parse ERROR appears in the log.
    skipped.txt legs inherit the upstream class — they fire here only
    when the upstream engine stage claims completion yet the source
    DEF is absent."""
    if leg.get("skipped_reason"):
        if upstream.get("completed"):
            return {
                "class": "def_parse", "leg": tag,
                "evidence": (
                    f"{tag} source DEF absent despite upstream "
                    f"completion — analyze leg skipped: "
                    f"{leg['skipped_reason'][:200]}"),
            }
        return None
    if not leg.get("ran"):
        return None
    ri = (leg.get("stages") or {}).get("read_inputs") or {}
    oa = leg.get("openroad_analysis") or {}
    if not ri.get("completed"):
        return {
            "class": "def_parse", "leg": tag,
            "evidence": (
                f"{tag} read_inputs stage did not complete "
                f"(last_completed_stage="
                f"{leg.get('last_completed_stage')}, exit_code="
                f"{oa.get('exit_code')}); log: {oa.get('log_path')}"),
        }
    log_text = ""
    lp = oa.get("log_path")
    if lp:
        log_text = read_text(HERE / lp)
    def_errs = [ln for ln in _log_error_lines(log_text)
                if RE_DEF_ERR.search(ln)]
    if def_errs:
        return {
            "class": "def_parse", "leg": tag,
            "evidence": (
                f"{tag} DEF parse ERROR in log: "
                f"{def_errs[0]}"),
        }
    return None


def _tritoncts_hit(ref: dict, tag: str):
    """tritoncts evidence or None: ref stage nonzero exit / missing
    <d>.cts.def / unparsable census / no capture at all."""
    if not ref.get("ran"):
        return {
            "class": "tritoncts", "leg": tag,
            "evidence": (
                f"{tag} produced no openroad_cts_ref capture "
                f"(reason={ref.get('reason')}); see ref/ "
                f"container_reexec.log"),
        }
    if ref.get("exit_code") not in (None, 0):
        return {
            "class": "tritoncts", "leg": tag,
            "evidence": (
                f"{tag} openroad_cts_ref exit_code="
                f"{ref.get('exit_code')}; log: {ref.get('log_path')}"),
        }
    if not ((ref.get("out_def") or {}).get("sha256")):
        return {
            "class": "tritoncts", "leg": tag,
            "evidence": (
                f"{tag} TritonCTS produced no <d>.cts.def "
                f"(exit 0 but write_def output absent)"),
        }
    cen = ref.get("census") or {}
    if cen.get("parse_status") == "missing" or not cen.get("total"):
        return {
            "class": "tritoncts", "leg": tag,
            "evidence": (
                f"{tag} cts_census.txt unparsable "
                f"(parse_status={cen.get('parse_status')}, "
                f"total={cen.get('total')})"),
        }
    return None


def _clock_identification_hit(leg: dict, tag: str):
    """clock_identification evidence or None: analysis completed but
    sink_pins == 0, the skew clock is not core_clk, or the metrics
    stage died on a clock-related error."""
    if leg.get("skipped_reason") or not leg.get("ran"):
        return None
    oa = leg.get("openroad_analysis") or {}
    scalars = leg.get("scalars") or {}
    stages = leg.get("stages") or {}
    all_done = all(
        (stages.get(s) or {}).get("completed") for s in ANALYZE_STAGES)
    if all_done and oa.get("exit_code") == 0:
        if scalars.get("sink_pins") == 0:
            return {
                "class": "clock_identification", "leg": tag,
                "evidence": (
                    f"{tag} analysis completed but sink_pins == 0 — "
                    f"no register clock pins identified"),
            }
        for kind in ("setup", "hold"):
            tbl = ((leg.get("clock_skew") or {}).get(
                f"{kind}_table") or {})
            clk = tbl.get("clock")
            if clk is not None and clk != "core_clk":
                return {
                    "class": "clock_identification", "leg": tag,
                    "evidence": (
                        f"{tag} skew {kind} table clock={clk} — "
                        f"expected core_clk"),
                }
        return None
    # metrics-stage clock error: the stage after parasitics died with
    # clock-related error text.
    lp = oa.get("log_path")
    if lp and not (stages.get("metrics") or {}).get("completed"):
        log_text = read_text(HERE / lp)
        clk_errs = [
            ln for ln in _log_error_lines(log_text)
            if RE_CLOCK_ERR.search(ln)
        ]
        if clk_errs:
            return {
                "class": "clock_identification", "leg": tag,
                "evidence": (
                    f"{tag} metrics stage incomplete with clock "
                    f"error: {clk_errs[0]}"),
            }
    return None


def _placement_illegal_hit(leg: dict, tag: str):
    chk = leg.get("check_placement") or {}
    viol = chk.get("violations")
    illegal = (
        (viol is not None and viol > 0)
        or (viol is None and (chk.get("failure_lines") or 0) > 0)
    )
    if not illegal:
        return None
    excerpt = (chk.get("check_block_excerpt") or "")[:300]
    return {
        "class": "placement_illegal", "leg": tag,
        "evidence": (
            f"{tag} check_placement violations={viol} "
            f"failure_lines={chk.get('failure_lines')} "
            f"parse_status={chk.get('parse_status')}; "
            f"check block excerpt: {excerpt}"),
    }


def _analysis_crash_hit(leg: dict, tag: str):
    """analysis_crash evidence or None: nonzero exit / missing
    ANALYZE-TIME at a stage, or no capture and no skipped.txt."""
    if leg.get("skipped_reason"):
        return None
    oa = leg.get("openroad_analysis") or {}
    if not leg.get("ran"):
        return {
            "class": "analysis_crash", "leg": tag,
            "evidence": (
                f"{tag} produced no openroad_analysis capture "
                f"and no skipped.txt — container body or handoff "
                f"failure; see analyze/container_reexec.log"),
        }
    exit_code = oa.get("exit_code")
    missing = [
        s for s in ANALYZE_STAGES
        if not ((leg.get("stages") or {}).get(s) or {}).get("completed")
    ]
    if exit_code not in (None, 0) or missing:
        tail = ""
        lp = oa.get("log_path")
        if lp:
            tail = (log_tail(HERE / lp) or "")[:200]
        return {
            "class": "analysis_crash", "leg": tag,
            "evidence": (
                f"{tag} openroad_analysis exit_code={exit_code}; "
                f"last_completed_stage={leg.get('last_completed_stage')}; "
                f"incomplete stages={missing or 'none'}; "
                f"log tail: {tail}"),
        }
    return None


def _output_parse_gaps(leg: dict) -> list:
    gaps = []
    scalars = leg.get("scalars") or {}
    for k in REQUIRED_SCALARS:
        if scalars.get(k) is None:
            gaps.append(f"scalar {k} missing")
    skew = leg.get("clock_skew") or {}
    if skew.get("setup_table") is None or skew.get("hold_table") is None:
        gaps.append("skew tables missing")
    arr = leg.get("sink_arrivals") or {}
    if arr.get("parse_status") not in ("ok", "partial"):
        gaps.append(f"sink_arrivals parse_status="
                    f"{arr.get('parse_status')}")
    cen = leg.get("census") or {}
    if cen.get("parse_status") not in ("ok", "partial"):
        gaps.append(f"clk_cells parse_status={cen.get('parse_status')}")
    wns = leg.get("wns_tns") or {}
    for k in ("wns_setup_ns", "tns_setup_ns",
              "wns_hold_ns", "tns_hold_ns"):
        if wns.get(k) is None:
            gaps.append(f"wns_tns {k} missing")
    return gaps


def _output_parse_hit(leg: dict, tag: str):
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
        "class": "output_parse", "leg": tag,
        "evidence": (
            f"{tag} ran clean (exit 0, all markers) but metric "
            f"extraction failed: {'; '.join(gaps[:6])}"),
    }


def first_blocking_class(artifacts: dict, comparison: dict) -> dict:
    """Ordered first-match across the four-leg graph (census.md
    taxonomy). skipped.txt legs inherit the upstream class — an ours
    failure blocks only analyze/<d>/ours, a ref failure only
    analyze/<d>/ref; the other design's legs still run and score."""
    if (artifacts or {}).get("verdict") != "ok":
        files = (artifacts or {}).get("files") or []
        bad = [r.get("key") for r in files
               if not r.get("present")
               or r.get("oracle_unresolved")
               or r.get("match") is False]
        return {
            "class": "artifact_acquisition", "leg": None,
            "evidence": (
                f"artifacts verdict={(artifacts or {}).get('verdict')}; "
                f"failing inputs: {bad[:8] or 'see artifacts.json'}"),
        }

    designs = (comparison or {}).get("designs") or {}
    legs = []  # (tag, analysis_leg, upstream_stage_record)
    for d in DESIGNS:
        blk = designs.get(d) or {}
        an = blk.get("analysis") or {}
        eng = blk.get("engines") or {}
        for e in ENGINES:
            up = ((eng.get(e) or {}).get("stage")
                  if isinstance(eng.get(e), dict) else None) or {}
            legs.append((f"{d}/{e}", an.get(e) or {}, up))

    # binary_missing / build_failed — ours legs only.
    for d in DESIGNS:
        blk = designs.get(d) or {}
        st = ((blk.get("engines") or {}).get("ours") or {}).get(
            "stage") or {}
        reason = st.get("reason")
        if reason in ("cargo_build_failed", "cargo_build_missing"):
            return {"class": "build_failed", "leg": f"{d}/ours",
                    "evidence": (
                        f"{d} ours cargo build failed "
                        f"(reason={reason}); see ours/cargo-build.log")}
        if reason == "binary_missing" or (
                reason or "").startswith("binary_missing"):
            return {"class": "binary_missing", "leg": f"{d}/ours",
                    "evidence": (
                        f"{d} ours binary missing "
                        f"(reason={reason})")}

    # grus_cts — ours stage nonzero exit / missing def-out / report
    # or CTS-line parse failure.
    for d in DESIGNS:
        blk = designs.get(d) or {}
        st = ((blk.get("engines") or {}).get("ours") or {}).get(
            "stage") or {}
        if not st.get("ran"):
            continue
        metrics = st.get("metrics") or {}
        cts_line_ok = ((metrics.get("cts_line") or {}).get(
            "parse_status") == "ok")
        report_ok = (metrics.get("report_parse_status") == "ok")
        bad = (
            st.get("exit_code") not in (None, 0)
            or not ((st.get("out_def") or {}).get("present"))
            or not report_ok
            or not cts_line_ok
        )
        if bad:
            return {
                "class": "grus_cts", "leg": f"{d}/ours",
                "evidence": (
                    f"{d} ours cts stage exit_code="
                    f"{st.get('exit_code')} completed="
                    f"{st.get('completed')} "
                    f"first_error={str(st.get('first_error'))[:200]} "
                    f"failure_class={st.get('failure_class')}"),
            }

    # def_parse — analysis legs that ran failing at/before
    # read_inputs, or DEF parse ERROR in log.
    for tag, leg, up in legs:
        hit = _def_parse_hit(leg, up, tag)
        if hit:
            return hit

    # tritoncts — ref stage failures.
    for d in DESIGNS:
        blk = designs.get(d) or {}
        ref = ((blk.get("engines") or {}).get("ref") or {}).get(
            "stage") or {}
        hit = _tritoncts_hit(ref, f"{d}/ref")
        if hit:
            return hit

    # clock_identification.
    for tag, leg, _up in legs:
        hit = _clock_identification_hit(leg, tag)
        if hit:
            return hit

    # placement_illegal — violations > 0 on any leg (metrics still
    # recorded and compared).
    for tag, leg, _up in legs:
        hit = _placement_illegal_hit(leg, tag)
        if hit:
            return hit

    # analysis_crash.
    for tag, leg, _up in legs:
        hit = _analysis_crash_hit(leg, tag)
        if hit:
            return hit

    # output_parse — also fires when comparison.json itself is
    # missing/malformed.
    if not comparison:
        return {"class": "output_parse", "leg": "compare",
                "evidence": ("compare/comparison.json missing or "
                             "malformed")}
    for tag, leg, _up in legs:
        hit = _output_parse_hit(leg, tag)
        if hit:
            return hit

    oks = [leg.get("ok") for _t, leg, _u in legs]
    return {
        "class": "none", "leg": None,
        "evidence": (
            f"all four analysis legs ok={all(oks)} "
            f"({[leg.get('leg') for _t, leg, _u in legs]})"),
    }


# ---------------------------------------------------------------------------
# comparison assembly
# ---------------------------------------------------------------------------


def build_environment() -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    grus_version = None
    if GRUS.is_file():
        grus_version = tool_version([str(GRUS), "--version"])
    or_version = None
    for cand in (AN_DIR / "openroad.version.txt",
                 REF_DIR / "openroad.version.txt"):
        if cand.is_file():
            or_version = (read_text(cand).strip().splitlines() or
                          [None])[0]
            break
    return {
        "host": host,
        "python": platform.python_version(),
        "grus_eda_version": grus_version,
        "openroad_version": or_version,
    }


def _design_inputs_block(design: str, ours: dict, ref: dict) -> dict:
    placed = _file_stamp(PLACED_DEF[design])
    sdc = _file_stamp(DESIGN_SDC[design])
    link = ours.get("composition_link") or {}
    return {
        "placed_def_sha256": (placed or {}).get("sha256"),
        "placed_def_bytes": (placed or {}).get("bytes"),
        "sdc_sha256": (sdc or {}).get("sha256"),
        "composition_link_ok": link.get("match"),
        "ref_tcl_sha256": (ref.get("tcl") or {}).get("sha256"),
    }


def build_comparison() -> dict:
    artifacts = read_json(ARTIFACTS_JSON)
    if not isinstance(artifacts, dict):
        artifacts = {"verdict": "missing", "files": []}
    comparison = {
        "generated_at": iso_now(),
        "probe": "jpeg-cts-probe",
        "container_image": IMAGE,
        "artifacts_verdict": artifacts.get("verdict"),
        "tcl_identical_modulo_def_path": tcl_identical_modulo_input_paths(),
        "designs": {},
        "warnings": [],
        "not_run": NOT_RUN,
    }
    analysis_all = {}
    for d in DESIGNS:
        ours_stage = _ours_stage_record(d)
        ref_stage = build_ref_leg(d)
        an_ours = build_analysis_leg(d, "ours")
        an_ref = build_analysis_leg(d, "ref")
        analysis_all[(d, "ours")] = an_ours
        analysis_all[(d, "ref")] = an_ref
        comparison["designs"][d] = {
            "inputs": _design_inputs_block(d, ours_stage, ref_stage),
            "engines": {
                "ours": {
                    "stage": ours_stage,
                    "out_def": ours_stage.get("out_def"),
                },
                "ref": {
                    "stage": ref_stage,
                    "out_def": ref_stage.get("out_def"),
                    "census": ref_stage.get("census"),
                },
            },
            "analysis": {"ours": an_ours, "ref": an_ref},
            "comparison": build_design_comparison(an_ours, an_ref),
        }
    comparison["cross_design"] = build_cross_design(comparison)
    comparison["drift"] = build_drift()
    comparison["reference_recheck"] = build_reference_recheck()
    comparison["first_blocking_class"] = first_blocking_class(
        artifacts, comparison)
    comparison["warnings"] = build_warnings(comparison)
    return comparison


def build_cross_design(comparison: dict) -> dict:
    """Q6 flip summary — free-text evidence, not a gate."""
    deltas = {}
    for d in DESIGNS:
        comp = ((comparison.get("designs") or {}).get(d) or {}).get(
            "comparison") or {}
        metrics = comp.get("metrics") or {}
        deltas[d] = {
            "wcs_setup_delta": (metrics.get("wcs_setup") or {}).get(
                "delta_ours_minus_ref"),
            "lat_spread_delta": (metrics.get("lat_spread") or {}).get(
                "delta_ours_minus_ref"),
            "legs_ok": comp.get("legs_ok"),
        }
    jd = deltas.get("jpeg") or {}
    pd = deltas.get("picorv32") or {}
    jw = jd.get("wcs_setup_delta")
    pw = pd.get("wcs_setup_delta")
    hint = "insufficient_data"
    if isinstance(jw, (int, float)) and isinstance(pw, (int, float)):
        if (jw > 0) != (pw > 0):
            hint = ("sign_flip: ours-minus-ref wcs_setup delta is "
                    f"positive on jpeg ({jw}) and negative on "
                    f"picorv32 ({pw}) — the answer flips between "
                    "designs")
        else:
            hint = ("same_sign: ours-minus-ref wcs_setup delta does "
                    f"not flip sign between designs (jpeg {jw}, "
                    f"picorv32 {pw})")
    return {"per_design": deltas, "verdict_hint": hint}


def build_warnings(comparison: dict) -> list:
    warns = []

    def add(prefix, text):
        warns.append(f"{prefix}: {text}")

    tcl = comparison.get("tcl_identical_modulo_def_path") or {}
    if tcl.get("ok") is False:
        add("tcl", "generated analyze.tcl files differ beyond the "
                   "input-path tokens — probe bug, comparison still "
                   "emitted")
    elif tcl.get("ok") is None:
        add("tcl", "fewer than four analyze.tcl files present — "
                   "identity check unavailable")
    for d in DESIGNS:
        blk = (comparison.get("designs") or {}).get(d) or {}
        for e in ENGINES:
            leg = ((blk.get("analysis") or {}).get(e)) or {}
            tag = f"analyze/{d}/{e}"
            if leg.get("skipped_reason"):
                add(tag, f"skipped: {leg['skipped_reason'][:200]}")
            sd = leg.get("staged_def") or {}
            if sd.get("matches_source") is False:
                add(tag, "staged DEF sha256 != source DEF sha256")
            topo = leg.get("topology") or {}
            if topo.get("root_anomaly"):
                add(tag, f"root_anomaly: {topo['root_anomaly']}")
            if topo.get("unreached_cells"):
                add(tag, f"unreached clk cells: "
                         f"{len(topo['unreached_cells'])}")
            if topo.get("unclassified_drivers"):
                add(tag, f"sinks with no clk* driver: "
                         f"{topo['unclassified_drivers']}")
            if topo.get("multi_driver_nets"):
                add(tag, f"multi-driver clock nets: "
                         f"{len(topo['multi_driver_nets'])}")
            arr = leg.get("sink_arrivals") or {}
            if arr.get("net_unclassified"):
                add(tag, f"sink_arrivals rows with net '-': "
                         f"{arr['net_unclassified']}")
            if arr.get("malformed"):
                add(tag, f"sink_arrivals malformed rows: "
                         f"{arr['malformed']}")
            cen = leg.get("census") or {}
            if cen.get("malformed"):
                add(tag, f"clk_cells malformed rows: {cen['malformed']}")
            pna = leg.get("pin_net_accessor") or {}
            if pna.get("db_lookup_miss"):
                add(tag, f"pin->net db lookup misses: "
                         f"{pna['db_lookup_miss']} of "
                         f"{(pna.get('db_lookup_hit') or 0) + pna['db_lookup_miss']}")
            cc = topo.get("cross_checks") or {}
            for ck, detail in (
                ("clock_cell_instances_match",
                 f"tcl={cc.get('clock_cell_instances_tcl')} "
                 f"python={cc.get('clock_cell_instances_python')}"),
                ("sink_pins_match",
                 f"tcl={cc.get('sink_pins_tcl')} "
                 f"python={cc.get('sink_pins_python')}"),
                ("dummy_loads_match",
                 f"python={cc.get('dummy_loads_python')} "
                 f"engine={cc.get('dummy_loads_engine')}"),
            ):
                if cc.get(ck) is False:
                    add(tag, f"cross-check failed: {ck} ({detail})")
            stage = ((blk.get("engines") or {}).get(e) or {}).get(
                "stage") or {}
            if stage.get("failure_class"):
                add(f"{d}/{e}", f"grus failure_class="
                               f"{stage['failure_class']} evidence="
                               f"{str(stage.get('failure_evidence'))[:160]}")
            if e == "ours":
                missing_fields = ((stage.get("metrics") or {}).get(
                    "report_missing_fields"))
                if missing_fields:
                    add(f"{d}/ours", f"report_missing_fields: "
                                     f"{missing_fields}")
        comp = blk.get("comparison") or {}
        for k, m in (comp.get("metrics") or {}).items():
            if m.get("missing_leg"):
                add(f"analyze/{d}", f"metric {k} delta null — "
                                    f"missing legs {m['missing_leg']}")
    drift = comparison.get("drift") or {}
    for k, v in drift.items():
        if isinstance(v, dict) and v.get("identical") is False:
            add("drift", f"{k}: fresh vs recorded artifact differs "
                         f"(informational)")
    # reference_recheck: in-CTS vs analysis-surface deltas on the same
    # DEF. Expected class is ~1 ps; the propagation-ordering fix makes
    # this the guard that the analyze surface reproduces the in-CTS
    # surface — anything past 10 ps is a finding, not noise.
    for k, v in (comparison.get("reference_recheck") or {}).items():
        deltas = (v or {}).get("delta") or {}
        for field, dv in deltas.items():
            if dv is None:
                continue
            if field == "sink_pins":
                if dv != 0:
                    add("recheck", f"{k}.{field}: in-CTS vs analysis "
                                   f"delta {dv} (expected 0)")
            elif isinstance(dv, (int, float)) and abs(dv) > 0.01:
                add("recheck", f"{k}.{field}: in-CTS vs analysis "
                               f"delta {dv} ns exceeds the ~1 ps "
                               f"expected class")
    return warns


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    comparison = build_comparison()
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(comparison, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"comparison: {COMPARISON_JSON}")
    return 0


# ---------------------------------------------------------------------------
# census — the committed compact record
# ---------------------------------------------------------------------------


# Statistical/topological conventions behind the committed numbers —
# kept in the census itself so the record is self-describing.
CENSUS_METHODS = {
    "arrival_stats": (
        "population over the leg's own sink set (never pooled); "
        "spread = max - min (same quantity as lat_spread); stdev = "
        "population standard deviation (statistics.pstdev); "
        "p50/p90/p99 = linear-interpolation percentiles (sorted "
        "values, rank q*(n-1), interpolate floor/ceil — the numpy "
        "'linear' default)"
    ),
    "per_level": (
        "BFS levels reconstructed from clk_cells.tsv + "
        "sink_arrivals.tsv; arrival_per_level[].level is the driving "
        "cell's own BFS level (level 0 = sinks on the root buffer's "
        "output net) while level_loads sink/dummy rows use "
        "level(driver)+1 — the two tables' level fields are not "
        "directly comparable"
    ),
    "dummy_classifier": (
        "out_nets == ['-'] or all out_fanouts <= 1 "
        "(reference fanout <= 1 convention)"
    ),
}


def _stage_summary_ours(design: str) -> dict:
    st = _ours_stage_record(design)
    rep = ((st.get("metrics") or {}).get("report") or {})
    return {
        "exit": st.get("exit_code"),
        "runtime_ms": st.get("runtime_ms"),
        "completed": st.get("completed"),
        "sinks": rep.get("sinks"),
        "tree_depth": rep.get("tree_depth"),
        "inserted": rep.get("inserted_instances"),
        "first_error": st.get("first_error"),
        "failure_class": st.get("failure_class"),
    }


def _stage_summary_ref(design: str) -> dict:
    ref = build_ref_leg(design)
    sc = ref.get("scalars") or {}
    cen = ref.get("census") or {}
    return {
        "exit": ref.get("exit_code"),
        "runtime_s": ref.get("runtime_s"),
        "sinks": sc.get("sink_pins"),
        "inserted": cen.get("total"),
        "first_error": None,
    }


def _stage_summary_analysis(design: str, engine: str) -> dict:
    leg = build_analysis_leg(design, engine)
    sc = leg.get("scalars") or {}
    return {
        "ok": leg.get("ok"),
        "runtime_s": (leg.get("openroad_analysis") or {}).get(
            "runtime_s"),
        "wcs_setup": sc.get("wcs_setup"),
        "wcs_hold": sc.get("wcs_hold"),
        "lat_min": sc.get("lat_min"),
        "lat_max": sc.get("lat_max"),
    }


def cmd_census() -> int:
    comparison = read_json(COMPARISON_JSON)
    if not isinstance(comparison, dict):
        comparison = build_comparison()
    artifacts = read_json(ARTIFACTS_JSON)
    if not isinstance(artifacts, dict):
        artifacts = {"verdict": "missing", "files": []}

    designs = {}
    for d in DESIGNS:
        blk = (comparison.get("designs") or {}).get(d) or {}
        an = blk.get("analysis") or {}
        arr_o = ((an.get("ours") or {}).get("sink_arrivals") or {})
        arr_r = ((an.get("ref") or {}).get("sink_arrivals") or {})
        designs[d] = {
            "comparison": blk.get("comparison"),
            "stage_summaries": {
                "ours_cts": _stage_summary_ours(d),
                "ref_cts": _stage_summary_ref(d),
                "analysis_ours": _stage_summary_analysis(d, "ours"),
                "analysis_ref": _stage_summary_analysis(d, "ref"),
            },
            "balance_evidence": "report_fields_only",
            "arrival_stats": {
                "ours": arr_o.get("stats"),
                "ref": arr_r.get("stats"),
            },
            # Per-level breakdowns are small (5-8 rows/leg) and are the
            # Q2/Q4 evidence — committed here, not only in runs/.
            "arrival_per_level": {
                "ours": arr_o.get("per_level"),
                "ref": arr_r.get("per_level"),
            },
            "level_loads": {
                "ours": ((an.get("ours") or {}).get("level_loads")),
                "ref": ((an.get("ref") or {}).get("level_loads")),
            },
        }

    census = {
        "probe": "jpeg-cts-probe",
        "generated_at": iso_now(),
        "container_image": IMAGE,
        "environment": build_environment(),
        "methods": CENSUS_METHODS,
        "inputs": {
            "verdict": artifacts.get("verdict"),
            "files": artifacts.get("files") or [],
        },
        "designs": designs,
        "cross_design": comparison.get("cross_design"),
        "drift": comparison.get("drift"),
        "reference_recheck": comparison.get("reference_recheck"),
        "first_blocking_class": (
            comparison.get("first_blocking_class") or {}
        ).get("class"),
        "first_blocking_evidence": (
            comparison.get("first_blocking_class") or {}
        ).get("evidence"),
        "warnings": comparison.get("warnings") or [],
        "not_run": comparison.get("not_run") or NOT_RUN,
    }
    tmp = OUT_CENSUS.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(census, indent=2) + "\n")
    os.replace(tmp, OUT_CENSUS)
    print(f"census: {OUT_CENSUS}")
    return 0


def main() -> int:
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "artifacts":
        return cmd_artifacts()
    if cmd == "ours":
        return cmd_ours()
    if cmd in ("compare", "comparison"):
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())
