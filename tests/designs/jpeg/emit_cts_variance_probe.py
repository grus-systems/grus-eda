#!/usr/bin/env python3
"""jpeg-cts-variance-probe — WHERE does clock arrival-time variance enter
the grus-eda tree vs the TritonCTS tree?

Measurement only: grus-eda cts AND TritonCTS on the IDENTICAL committed
input placement per design (jpeg.placed.def + jpeg.sdc,
picorv32.placed.def + picorv32.sdc — plain .sdc everywhere), then both
post-CTS DEFs scored on one identical OpenROAD STA surface — the
jpeg-cts-probe template verbatim plus a degradable node_arrivals stage
(per-pin arrival_max_rise for every clk* instance pin). Host-side stdlib
geometry extraction joins the staged DEF pin connectivity to LEF pin
points, and Q1-Q4 statistics decompose arrival variance into
wire-geometry vs buffering mechanisms. No production changes, no tuning,
no detailed routing, no timeouts.

Post-CTS DEFs carry NO routed geometry on clock nets (verified: clknet_*
entries are pin lists; the NEW/ROUTED statements in the DEF are placer
FOLLOWPIN shapes on signal nets). "Wire-segment length" is therefore the
placement-surface pin-point model: Manhattan distance between resolved
LEF pin points (driver output pin -> each load pin), the same estimate
class estimate_parasitics -placement consumes. Documented in methods.

Stdlib only. Helpers are reused by import: the gf180mcu emit_*_probe
modules (path-independent pure functions), the sibling jpeg
emit_flow_probe module (path-bound helpers bound to THIS same design
dir), route_quality_census + antenna_decompose (DEF/LEF geometry), and
the sibling jpeg emit_cts_probe module under an alias — its pure
parsers/topology/stats functions are reused; every path-bound function
is ported with this probe's own constants.

Usage:
    emit_cts_variance_probe.py artifacts
    emit_cts_variance_probe.py ours
    emit_cts_variance_probe.py geometry
    emit_cts_variance_probe.py compare|comparison
    emit_cts_variance_probe.py census
"""

from __future__ import annotations

import importlib.util
import json
import math
import os
import platform
import random
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
PICO_DIR = REPO_ROOT / "tests" / "designs" / "picorv32"
DESIGNS_DIR = REPO_ROOT / "tests" / "designs"
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"
# GF180 first so `import emit_cts_probe` resolves the gf180 module, not
# the jpeg sibling (the script dir is sys.path[0] for a direct run).
sys.path.insert(0, str(GF180_DIR))
sys.path.insert(1, str(DESIGNS_DIR))

import emit_cts_probe as cts
import emit_cts_quality_probe as quality
import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader
import emit_flow_probe as flow
import route_quality_census as rqc
import antenna_decompose as ad

# The jpeg sibling emitter under an alias — its DP-bound helpers are NOT
# reused (they point at runs/cts-probe); only path-independent pure
# functions are called through this handle.
_SIB_SPEC = importlib.util.spec_from_file_location(
    "jpeg_sibling_emit_cts_probe", HERE / "emit_cts_probe.py")
jcts = importlib.util.module_from_spec(_SIB_SPEC)
sys.modules["jpeg_sibling_emit_cts_probe"] = jcts
_SIB_SPEC.loader.exec_module(jcts)

RUNS = HERE / "runs"
DP = RUNS / "cts-variance-probe"
ART_DIR = DP / "artifacts"
OURS_DIR = DP / "ours"
REF_DIR = DP / "ref"
AN_DIR = DP / "analyze"
GEO_DIR = DP / "geometry"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "cts_variance_probe_census.json"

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
    "jpeg": HERE / "cts_variance_probe_ref.tcl",
    "picorv32": HERE / "cts_variance_probe_ref_picorv32.tcl",
}
SIBLING_REF_TCL = {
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
# The jpeg-cts-probe census: oracle source for this probe's input table
# AND the determinism/surface-identity oracle (its drift block records
# the fresh_def_sha256 of all four post-CTS DEFs; its designs block
# records the analysis-leg arrival/level/engine-mix/metric surface this
# probe must reproduce on byte-identical DEFs).
CTS_PROBE_CENSUS = HERE / "cts_probe_census.json"
# Authoring-time sha256 pin for the committed picorv32.sdc — the same
# value as tests/designs/picorv32/emit_placement_probe.py::
# PINNED_SDC_SHA256; the file is git-tracked, so the pin is verifiable
# via git rather than via another census dependency.
PINNED_PICO_SDC_SHA256 = (
    "9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1"
)
# Authoring-time sha256 pin for the committed cts_probe_census.json —
# it is the oracle provider for this probe's determinism +
# surface-identity checks, so a silent edit must fail the verdict.
CTS_PROBE_CENSUS_SHA256 = (
    "dca28d9ea94334decfaf368376f14943635138723e0c29eaadbae6247aef19f8"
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

# Path-independent pure functions reused from the jpeg sibling emitter.
parse_sink_arrivals = jcts.parse_sink_arrivals
parse_clk_cells = jcts.parse_clk_cells
build_topology = jcts.build_topology
arrival_stats = jcts.arrival_stats
_percentile = jcts._percentile
_is_dummy_cell = jcts._is_dummy_cell
_leg_metrics = jcts._leg_metrics
_staged_def_info = jcts._staged_def_info
_delta = jcts._delta
_oracle_json = jcts._oracle_json
_census_file_sha = jcts._census_file_sha
_def_counts_actual = jcts._def_counts_actual
content_check = jcts.content_check
METRIC_KEYS = jcts.METRIC_KEYS

NOT_RUN = [
    "production_rust_changes",
    "production_cargo_manifest_changes",
    "cts_algorithm_or_parameter_tuning",
    "retargeting_or_ablation_experiments",
    "existing_probe_harness_or_census_modification "
    "(jpeg flow/cts probes, picorv32 probes, gf180 probes unmodified)",
    "reference_artifact_regeneration "
    "(generate_ref.sh / generate_cts_ref.sh / generate_cts_ours.sh / "
    "generate_drt_ref.sh / generate_guide_ref.sh and friends never invoked)",
    "detailed_routing_of_any_kind",
    "clock_net_wire_extraction "
    "(post-CTS DEFs carry no routed geometry on clock nets — the "
    "pin-point placement-surface model is used instead; documented in "
    "methods.wire_segment)",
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

# The analysis template adds the degradable node_arrivals stage between
# metrics and instance_census — six stages, node_arrivals included.
ANALYZE_STAGES = [
    "read_inputs",
    "parasitics_placement",
    "metrics",
    "node_arrivals",
    "instance_census",
    "check_placement",
]
REQUIRED_SCALARS = ("wcs_setup", "wcs_hold", "lat_min", "lat_max",
                    "sink_pins")
NODE_PINS_SCALARS = ("node_pins_rows", "node_pins_resolved",
                     "node_pins_missing", "node_pins_sta_matched",
                     "node_pins_sta_missed")

ANALYSIS_INT_KEYS = {
    "sink_pins", "clock_cell_instances", "clock_net_count",
    "def_components", "def_signal_nets", "clock_net_hpwl_dbu",
    "node_pins_rows", "node_pins_resolved", "node_pins_missing",
    "node_pins_sta_matched", "node_pins_sta_missed",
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
    "def_geometry",
    "output_parse",
}

RE_CLOCK_ERR = re.compile(r"(?i)clock")
RE_ERR_LINE = re.compile(
    r"(?i)(error|fatal|can't read|invalid|no such|wrong #|"
    r"expected|unable)")
RE_DEF_ERR = re.compile(r"(?i)\bdef\b")
RE_NODE_ACCESSOR = re.compile(r"^NODE_PINS_ACCESSOR (\S+)\s*$", re.M)

PERM_SEED = 20261221
PERM_COUNT = 200
GRID_N = 8


# ---------------------------------------------------------------------------
# small statistics helpers (stdlib only)
# ---------------------------------------------------------------------------


def _mean(vals):
    return sum(vals) / len(vals) if vals else None


def _pstdev(vals):
    if not vals:
        return None
    m = sum(vals) / len(vals)
    return (sum((v - m) ** 2 for v in vals) / len(vals)) ** 0.5


def _pearson(xs, ys):
    n = len(xs)
    if n < 2:
        return None
    mx, my = sum(xs) / n, sum(ys) / n
    sxy = sum((x - mx) * (y - my) for x, y in zip(xs, ys))
    sxx = sum((x - mx) ** 2 for x in xs)
    syy = sum((y - my) ** 2 for y in ys)
    if sxx <= 0 or syy <= 0:
        return None
    return sxy / (sxx * syy) ** 0.5


def _ranks(vals):
    """Average ranks (1-based) with ties sharing the mean rank."""
    order = sorted(range(len(vals)), key=lambda i: vals[i])
    ranks = [0.0] * len(vals)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and vals[order[j + 1]] == vals[order[i]]:
            j += 1
        r = (i + j) / 2.0 + 1.0
        for k in range(i, j + 1):
            ranks[order[k]] = r
        i = j + 1
    return ranks


def _spearman(xs, ys):
    if len(xs) < 2:
        return None
    return _pearson(_ranks(xs), _ranks(ys))


def _corr_block(xs, ys, x_unit, y_unit):
    """One slope/correlation row-set: OLS slope + Pearson + Spearman +
    spread context. Units recorded, not converted (slope_ps_per_um is
    the ns->ps conversion of slope_ns_per_um)."""
    n = len(xs)
    out = {
        "n": n,
        "x_unit": x_unit,
        "y_unit": y_unit,
        "x_mean": _mean(xs),
        "y_mean": _mean(ys),
        "x_stdev": _pstdev(xs),
        "y_stdev": _pstdev(ys),
        "slope_ns_per_um": None,
        "slope_ps_per_um": None,
        "pearson_r": None,
        "spearman_rho": None,
    }
    if n < 3:
        out["degenerate"] = "n_lt_3"
        return out
    mx, my = sum(xs) / n, sum(ys) / n
    sxx = sum((x - mx) ** 2 for x in xs)
    if sxx <= 0:
        out["degenerate"] = "zero_x_variance"
        return out
    syy = sum((y - my) ** 2 for y in ys)
    if syy <= 0:
        out["degenerate"] = "zero_y_variance"
        return out
    slope = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx
    out["slope_ns_per_um"] = slope
    out["slope_ps_per_um"] = slope * 1000.0
    out["pearson_r"] = _pearson(xs, ys)
    out["spearman_rho"] = _spearman(xs, ys)
    return out


def _grid_between_share(cells, values):
    """Between-cell SS share of total SS for values grouped into the
    8x8 position grid `cells` (cell index per point, precomputed)."""
    n = len(values)
    mean = sum(values) / n
    tot = sum((v - mean) ** 2 for v in values)
    if tot <= 0:
        return None
    acc = {}
    for c, v in zip(cells, values):
        a = acc.get(c)
        if a is None:
            acc[c] = [1, v]
        else:
            a[0] += 1
            a[1] += v
    between = 0.0
    for cnt, s in acc.values():
        cm = s / cnt
        between += cnt * (cm - mean) ** 2
    return between / tot


def _cell_indices(xs, ys):
    """8x8 grid cell index per point over the point bbox."""
    n = len(xs)
    if n == 0:
        return []
    xmin, xmax = min(xs), max(xs)
    ymin, ymax = min(ys), max(ys)
    xspan = (xmax - xmin) or 1.0
    yspan = (ymax - ymin) or 1.0
    cells = []
    for x, y in zip(xs, ys):
        ix = min(GRID_N - 1, int((x - xmin) / xspan * GRID_N))
        iy = min(GRID_N - 1, int((y - ymin) / yspan * GRID_N))
        cells.append(iy * GRID_N + ix)
    return cells


def _nn4_values(xs, ys, vals):
    """For each point, the mean of its 4 nearest neighbors' values
    (brute force, deterministic index order on ties)."""
    n = len(vals)
    out = []
    for i in range(n):
        xi, yi = xs[i], ys[i]
        b0 = b1 = b2 = b3 = 1e300
        v0 = v1 = v2 = v3 = 0.0
        for j in range(n):
            if j == i:
                continue
            dx = xs[j] - xi
            dy = ys[j] - yi
            d = dx * dx + dy * dy
            if d < b0:
                b3, v3 = b2, v2
                b2, v2 = b1, v1
                b1, v1 = b0, v0
                b0, v0 = d, vals[j]
            elif d < b1:
                b3, v3 = b2, v2
                b2, v2 = b1, v1
                b1, v1 = d, vals[j]
            elif d < b2:
                b3, v3 = b2, v2
                b2, v2 = d, vals[j]
            elif d < b3:
                b3, v3 = d, vals[j]
        out.append((v0 + v1 + v2 + v3) / 4.0)
    return out


def _spatial_test(points, values):
    """Residual-structure spatial test: 8x8 grid between-cell SS share
    + fixed-seed permutation p + 4-NN value correlation."""
    n = len(values)
    out = {
        "n": n,
        "grid": f"{GRID_N}x{GRID_N}",
        "between_share": None,
        "perm_p": None,
        "nn_corr": None,
        "permutations": PERM_COUNT,
        "seed": PERM_SEED,
        "method": (
            "between_share = sum_c n_c(mean_c - grand_mean)^2 / "
            "sum_i(v_i - grand_mean)^2 over an 8x8 grid of the point "
            "bbox; perm_p = (1 + #{200 value-permutations with stat >= "
            "observed}) / 201, random.Random(20261221); nn_corr = "
            "Pearson r(v_i, mean of 4 nearest neighbors' values), "
            "brute-force O(n^2)"
        ),
    }
    if n == 0:
        out["degenerate"] = "empty_population"
        return out
    mean = sum(values) / n
    tot = sum((v - mean) ** 2 for v in values)
    if tot <= 0:
        out["degenerate"] = "zero_variance"
        return out
    xs = [p[0] for p in points]
    ys = [p[1] for p in points]
    cells = _cell_indices(xs, ys)
    obs = _grid_between_share(cells, values)
    out["between_share"] = obs
    rng = random.Random(PERM_SEED)
    ge = 0
    for _ in range(PERM_COUNT):
        perm = list(values)
        rng.shuffle(perm)
        st = _grid_between_share(cells, perm)
        if st is not None and obs is not None and st >= obs:
            ge += 1
    out["perm_p"] = (1 + ge) / (PERM_COUNT + 1)
    if n < 5:
        out["nn_corr"] = None
        out["nn_corr_degenerate"] = "n_lt_5"
    else:
        nn_vals = _nn4_values(xs, ys, values)
        out["nn_corr"] = _pearson(values, nn_vals)
    return out


# ---------------------------------------------------------------------------
# inputs / artifacts — hash-pin + oracle check, never regenerate
# ---------------------------------------------------------------------------


def input_specs():
    """Pinned inputs for BOTH designs: the sky130 PDK trio (stamped — no
    committed hash oracle, same as every sibling), the two committed
    plain .sdc files, the committed oracle JSONs (presence-checked; the
    cts_probe_census.json oracle provider is additionally sha256-pinned
    at authoring time), the two gitignored placed DEFs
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
              FLOW_CENSUS, ABLATION_CENSUS, INTEGRATION_CENSUS,
              CTS_PROBE_CENSUS):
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


def expected_sha256(spec: dict):
    """(sha256_or_None, source, resolved) — the committed sibling-census
    oracle for this spec (picorv32.sdc and cts_probe_census.json resolve
    to authoring-time pins instead), or (None, None, None) when the
    group carries no oracle (stamped only). `resolved=False` with a
    source means the oracle file exists but the entry is absent — an
    oracle-resolution failure, which the verdict treats as missing,
    never a skip."""
    group, key = spec["group"], spec["key"]
    if (group, key) == ("committed", "picorv32.sdc"):
        return (PINNED_PICO_SDC_SHA256,
                "authoring-time pin; picorv32.sdc is git-tracked "
                "(emit_placement_probe.py::PINNED_SDC_SHA256)", True)
    if (group, key) == ("committed_oracle", "cts_probe_census.json"):
        return (CTS_PROBE_CENSUS_SHA256,
                "authoring-time pin; cts_probe_census.json is "
                "git-tracked and is this probe's oracle provider",
                True)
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
                "cts_variance_probe.sh artifacts first")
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
    runs/cts-variance-probe/<d>/ours/, the probe-side stage record +
    logs live phase-first at runs/cts-variance-probe/ours/<d>/."""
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
    runs/cts-variance-probe/<d>/ref/ via absolute /work paths; the
    probe-side openroad_cts_ref captures + skipped.txt live at
    runs/cts-variance-probe/ref/<d>/."""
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
# analyze/<d>/<e>/ (jpeg-cts-probe template + node_arrivals stage)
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


def parse_node_pins(path: Path) -> dict:
    """node_pins.tsv — `inst<TAB>port<TAB>iotype<TAB>net<TAB>arrival`
    per signal pin of every clk* instance; arrival is '-' when the
    sta::find_instance/get_pins accessor could not resolve it."""
    out = {"count": 0, "resolved": 0, "missing": 0, "malformed": 0,
           "parse_status": "missing", "output_arrivals": {}}
    if not path.is_file():
        return out
    for line in read_text(path).splitlines():
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 5:
            out["malformed"] += 1
            continue
        inst, port, iotype, net, av = parts
        out["count"] += 1
        arr = None
        if av != "-":
            try:
                arr = float(av)
            except ValueError:
                pass
        if arr is None:
            out["missing"] += 1
        else:
            out["resolved"] += 1
            if iotype == "OUTPUT":
                cur = out["output_arrivals"].get(inst)
                if cur is None or arr > cur:
                    out["output_arrivals"][inst] = arr
    out["parse_status"] = (
        "ok" if out["count"] and not out["malformed"]
        else "partial" if out["count"]
        else "empty"
    )
    return out


def build_analysis_leg(design: str, engine: str) -> dict:
    """One analysis leg block: ran/skipped_reason/staged_def/tcl/
    openroad_analysis/stages/check_placement/clock_skew/
    insertion_latency/wns_tns/def_stats/clock_net/census/
    sink_arrivals/level_loads/buffer_mix/topology/node_pins/metrics/ok
    — degrade-not-fail throughout."""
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
        "node_pins": {
            "rows": 0, "resolved": 0, "missing": 0, "malformed": 0,
            "parse_status": "unavailable", "accessor": None,
            "status": "unavailable",
        },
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

    # node_arrivals — degradable per-pin arrival capture. Rows are
    # counted from the TSV; the per-cell OUTPUT arrivals are kept for
    # the Q3 node-level evidence (re-parsed by the measurement phase).
    npins = parse_node_pins(leg_dir / "node_pins.tsv")
    m_acc = RE_NODE_ACCESSOR.search(log_text)
    np_status = npins["parse_status"]
    rec["node_pins"].update({
        "rows": npins["count"],
        "resolved": npins["resolved"],
        "missing": npins["missing"],
        "malformed": npins["malformed"],
        "parse_status": np_status,
        "accessor": (m_acc.group(1) if m_acc else None),
        "sta_matched": scalars.get("node_pins_sta_matched"),
        "sta_missed": scalars.get("node_pins_sta_missed"),
    })
    if np_status in ("missing", "empty") or npins["count"] == 0:
        rec["node_pins"]["status"] = "unavailable"
    elif npins["resolved"] == 0:
        rec["node_pins"]["status"] = "arrivals_unavailable"
    else:
        rec["node_pins"]["status"] = "ok"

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
    # must have completed and the core scalars must parse. node_arrivals
    # is a required STAGE (its Tcl always completes — per-pin failures
    # degrade to '-' rows, never a stage crash) but its payload is
    # degradable evidence, not a gate.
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


_ANALYSIS_LEG_CACHE: dict = {}


def analysis_leg(design: str, engine: str) -> dict:
    """build_analysis_leg memoized — the leg record is read-only for
    every consumer (comparison/census/drift/recheck/warnings)."""
    key = (design, engine)
    if key not in _ANALYSIS_LEG_CACHE:
        _ANALYSIS_LEG_CACHE[key] = build_analysis_leg(design, engine)
    return _ANALYSIS_LEG_CACHE[key]


# ---------------------------------------------------------------------------
# tcl identity + inheritance — the four analyze.tcl files and the two
# committed ref Tcl files
# ---------------------------------------------------------------------------


def tcl_identical_modulo_input_paths() -> dict:
    """The four generated analyze.tcl files must be identical except the
    per-leg input-path tokens. Tokens LIB/TLEF/LEF are identical
    everywhere; DEF differs per leg by construction and SDC differs per
    design. Lines containing '/work/' are blanked before the pairwise
    diff; the result is a single bool + per-leg sha256s. `false` is a
    probe bug, recorded as a warning — the comparison is still
    emitted."""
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


def tcl_inheritance() -> dict:
    """The two committed ref Tcl files must be verbatim-inherited from
    the sibling cts_probe_ref{,_picorv32}.tcl — comment lines stripped
    and the probe-name path tokens normalized; the remaining body must
    be identical line-for-line."""
    out = {}
    for d in DESIGNS:
        mine = REF_TCL[d]
        sib = SIBLING_REF_TCL[d]
        entry = {
            "ours": rel_design(mine) if mine.is_file() else None,
            "sibling": rel_design(sib) if sib.is_file() else None,
            "ours_sha256": (sha256_file(mine)
                            if mine.is_file() else None),
            "sibling_sha256": (sha256_file(sib)
                               if sib.is_file() else None),
        }
        if not mine.is_file() or not sib.is_file():
            entry["body_identical"] = None
            entry["reason"] = "tcl_missing"
            out[d] = entry
            continue

        def body(path: Path) -> list:
            return [
                ln for ln in read_text(path).splitlines()
                if not ln.lstrip().startswith("#")
            ]

        def norm(lines: list) -> list:
            return [
                ln.replace("cts-variance-probe", "cts-probe")
                  .replace("cts_variance_probe", "cts_probe")
                for ln in lines
            ]

        mn, sn = norm(body(mine)), norm(body(sib))
        diffs = []
        for i, (a, b) in enumerate(zip(mn, sn)):
            if a != b:
                diffs.append({"line": i + 1, "ours": a, "sibling": b})
                if len(diffs) >= 10:
                    break
        if len(mn) != len(sn):
            diffs.append({"line": None,
                          "ours": f"{len(mn)} body lines",
                          "sibling": f"{len(sn)} body lines"})
        entry["body_identical"] = not diffs
        entry["differing_lines"] = diffs
        entry["normalization"] = (
            "strip full-line #-comments; "
            "cts-variance-probe->cts-probe, "
            "cts_variance_probe->cts_probe")
        out[d] = entry
    return out


# ---------------------------------------------------------------------------
# geometry phase — per-leg clock-net pin-point extraction
# ---------------------------------------------------------------------------

_LEF_MACROS_CACHE = None


def _lef_macros() -> dict:
    global _LEF_MACROS_CACHE
    if _LEF_MACROS_CACHE is None:
        _LEF_MACROS_CACHE = rqc.parse_lef_macros(LEF)
    return _LEF_MACROS_CACHE


def _parse_def_net_pins(path: Path) -> dict:
    """NETS-section pin-connectivity projection: {net: {component_pins,
    io_pins, has_geom}}. Reuses antenna_decompose's section/entry/pin
    regexes; geometry statements are skipped entirely — post-CTS clock
    nets carry no routed geometry and the pin-point model needs
    connectivity only. Raises ValueError on malformed structure (the
    caller degrades the leg, never the probe)."""
    text = read_text(path)
    m = ad.RE_NETS.search(text)
    if m is None:
        raise ValueError(f"{path}: no NETS section")
    nets = {}
    lines = m.group(1).splitlines()
    i = 0
    n = len(lines)
    while i < n:
        if not lines[i].strip():
            i += 1
            continue
        hm = ad.RE_ENTRY_START.match(lines[i])
        if hm is None:
            raise ValueError(
                f"{path}: unrecognized NETS line {i}: {lines[i]!r}")
        name = ad.unescape(hm.group(1))
        entry_lines = [hm.group(2)]
        i += 1
        while ";" not in entry_lines[-1]:
            if i >= n:
                raise ValueError(
                    f"{path}: unterminated NETS entry for {name!r}")
            entry_lines.append(lines[i])
            i += 1
        comp, ios = [], []
        header_lines = []
        has_geom = False
        for el in entry_lines:
            if ad.RE_PATH_START.match(el):
                has_geom = True
                break
            header_lines.append(el)
        header = "\n".join(header_lines)
        for pm in ad.RE_PAREN.finditer(header):
            fields = pm.group(1).split()
            if fields and fields[0] == "PIN":
                ios.append(fields[1] if len(fields) > 1 else "")
            elif len(fields) == 2:
                comp.append((fields[0], fields[1]))
            else:
                raise ValueError(
                    f"{path}: unrecognized pin tuple "
                    f"({pm.group(1)!r}) on net {name}")
        nets[name] = {"component_pins": comp, "io_pins": ios,
                      "has_geom": has_geom}
    return nets


def _geometry_leg(design: str, engine: str) -> dict:
    """One leg's clock-net geometry: per-net driver->load pin-point
    edges + star/HPWL, per-level ready. Degrade-never-fail: any
    extraction failure lands as ok:false + reason, never an exception."""
    leg_dir = AN_DIR / design / engine
    rec = {
        "leg": f"geometry/{design}/{engine}",
        "design": design,
        "engine": engine,
        "ok": False,
        "reason": None,
        "def": None,
        "lef_sha256": (sha256_file(LEF) if LEF.is_file() else None),
        "nets": [],
        "excluded_input_nets": [],
        "unresolved_nets": [],
        "sink_points": {},
        "counts": {},
    }
    staged = leg_dir / f"{design}.cts.def"
    clk_path = leg_dir / "clk_cells.tsv"
    arr_path = leg_dir / "sink_arrivals.tsv"
    for path, why in ((staged, "staged_def_missing"),
                      (clk_path, "clk_cells_missing"),
                      (arr_path, "sink_arrivals_missing"),
                      (LEF, "lef_missing")):
        if not path.is_file():
            rec["reason"] = why
            return rec
    try:
        clk = parse_clk_cells(clk_path)
        arr = parse_sink_arrivals(arr_path)
        topo = build_topology(clk, arr)
        if clk["count"] == 0:
            rec["reason"] = "clk_cells_empty"
            return rec
        if arr["count"] == 0:
            rec["reason"] = "sink_arrivals_empty"
            return rec
        cells = clk["cells"]
        net_pins = _parse_def_net_pins(staged)
        ctx = {
            "comps": rqc.parse_placed_components(staged),
            "pins_def": rqc.parse_def_pins(staged),
            "macros": _lef_macros(),
        }

        # sink pin set: (inst, mterm) from the arrivals TSV pin names
        # (flat designs — get_full_name is inst/mterm).
        sink_pins = set()
        malformed_pins = 0
        for row in arr["rows"]:
            if "/" not in row["pin"]:
                malformed_pins += 1
                continue
            inst, mterm = row["pin"].rsplit("/", 1)
            sink_pins.add((inst, mterm))

        # clock-net candidate set: every net driven by a clk* cell's
        # output plus every net named by a classified sink row.
        candidates = set(topo["net_driver"].keys())
        candidates.update(
            r["net"] for r in arr["rows"] if r["net"] != "-")
        excluded = sorted(
            nn for nn in candidates
            if nn not in topo["net_driver"]
            and net_pins.get(nn, {}).get("io_pins"))
        measurable = sorted(candidates.difference(excluded))
        rec["excluded_input_nets"] = excluded

        def classify_load(inst, mterm):
            if inst in cells:
                c = cells[inst]
                return ("cell_dummy" if _is_dummy_cell(c) else "cell",
                        f"cell:{inst}")
            if (inst, mterm) in sink_pins:
                return "sink", f"sink:{inst}/{mterm}"
            return "other", f"other:{inst}/{mterm}"

        n_edges = n_sink_edges = n_unres_loads = 0
        for net in measurable:
            entry = net_pins.get(net)
            drv = topo["net_driver"].get(net)
            unresolved = None
            if entry is None:
                unresolved = "net_absent_in_def"
            elif drv is None:
                unresolved = "no_clk_driver"
            elif drv not in topo["levels"]:
                unresolved = "driver_unreached"
            else:
                drv_tuples = [(i, m) for i, m in entry["component_pins"]
                              if i == drv]
                if not drv_tuples:
                    unresolved = "driver_pin_missing"
                else:
                    dpt, dwhy = rqc.cell_pin_point(
                        ctx, drv, drv_tuples[0][1])
                    if dpt is None:
                        unresolved = f"driver_point:{dwhy}"
            if unresolved is not None:
                rec["unresolved_nets"].append(
                    {"net": net, "reason": unresolved})
                continue

            edges = []
            unres = {}
            load_pts = []
            kind_counts = {"sink": 0, "cell": 0, "cell_dummy": 0,
                           "io": 0, "other": 0}
            for inst, mterm in entry["component_pins"]:
                if inst == drv:
                    continue
                pt, why = rqc.cell_pin_point(ctx, inst, mterm)
                if pt is None:
                    unres[why] = unres.get(why, 0) + 1
                    n_unres_loads += 1
                    continue
                kind, label = classify_load(inst, mterm)
                dist = (abs(pt[0] - dpt[0]) + abs(pt[1] - dpt[1]))
                edges.append({"to": label, "kind": kind,
                              "um": round(dist, 4)})
                kind_counts[kind] += 1
                load_pts.append(pt)
            for iopin in entry["io_pins"]:
                prec = ctx["pins_def"].get(ad.unescape(iopin))
                if prec is None or prec["point"] is None:
                    unres["io_pin_missing"] = \
                        unres.get("io_pin_missing", 0) + 1
                    n_unres_loads += 1
                    continue
                pt = (prec["point"][0] / 1000.0,
                      prec["point"][1] / 1000.0)
                dist = (abs(pt[0] - dpt[0]) + abs(pt[1] - dpt[1]))
                edges.append({"to": f"io:{iopin}", "kind": "io",
                              "um": round(dist, 4)})
                kind_counts["io"] += 1
                load_pts.append(pt)
            all_pts = [dpt] + load_pts
            if len(all_pts) < 2:
                rec["unresolved_nets"].append(
                    {"net": net, "reason": "insufficient_points"})
                continue
            star = sum(
                abs(p[0] - dpt[0]) + abs(p[1] - dpt[1])
                for p in load_pts)
            xs = [p[0] for p in all_pts]
            ys = [p[1] for p in all_pts]
            hpwl = (max(xs) - min(xs)) + (max(ys) - min(ys))
            n_edges += len(edges)
            n_sink_edges += kind_counts["sink"]
            rec["nets"].append({
                "net": net,
                "level": topo["levels"][drv],
                "driver": drv,
                "driver_master": cells[drv]["master"],
                "driver_pt": [round(dpt[0], 4), round(dpt[1], 4)],
                "n_loads": len(edges),
                "n_sink_loads": kind_counts["sink"],
                "n_cell_loads": kind_counts["cell"],
                "n_dummy_loads": kind_counts["cell_dummy"],
                "n_io_loads": kind_counts["io"],
                "n_other_loads": kind_counts["other"],
                "n_unresolved_loads": sum(unres.values()),
                "unresolved": unres,
                "star_um": round(star, 4),
                "hpwl_um": round(hpwl, 4),
                "edges": edges,
            })

        # sink pin positions — every arrivals row, resolved or not.
        sp_res = sp_unres = 0
        for row in arr["rows"]:
            if "/" not in row["pin"]:
                continue
            inst, mterm = row["pin"].rsplit("/", 1)
            pt, _why = rqc.cell_pin_point(ctx, inst, mterm)
            if pt is None:
                sp_unres += 1
            else:
                rec["sink_points"][row["pin"]] = [round(pt[0], 4),
                                                 round(pt[1], 4)]
                sp_res += 1

        rec["def"] = _file_stamp(staged)
        rec["counts"] = {
            "clock_net_candidates": len(candidates),
            "excluded_input_nets": len(excluded),
            "measurable_nets": len(measurable),
            "resolved_nets": len(rec["nets"]),
            "unresolved_nets": len(rec["unresolved_nets"]),
            "unresolved_net_reasons": {},
            "edges": n_edges,
            "sink_edges": n_sink_edges,
            "unresolved_load_pins": n_unres_loads,
            "malformed_sink_pins": malformed_pins,
            "sink_points_resolved": sp_res,
            "sink_points_unresolved": sp_unres,
            "multi_driver_nets": len(topo.get("multi_driver_nets") or {}),
            "unclassified_drivers": topo["unclassified_drivers"],
        }
        for u in rec["unresolved_nets"]:
            r_ = u["reason"].split(":", 1)[0]
            rec["counts"]["unresolved_net_reasons"][r_] = \
                rec["counts"]["unresolved_net_reasons"].get(r_, 0) + 1
        rec["ok"] = len(rec["nets"]) > 0
        if not rec["ok"]:
            rec["reason"] = "no_resolved_clock_nets"
    except SystemExit as exc:
        rec["reason"] = f"geometry_extract_failed: {exc}"
    except Exception as exc:  # degrade-never-fail boundary
        rec["reason"] = (f"geometry_extract_failed: "
                         f"{type(exc).__name__}: {exc}")
    return rec


def cmd_geometry() -> int:
    GEO_DIR.mkdir(parents=True, exist_ok=True)
    for d in DESIGNS:
        for e in ENGINES:
            rec = _geometry_leg(d, e)
            out = GEO_DIR / f"{d}.{e}.json"
            tmp = out.with_suffix(".json.tmp")
            tmp.write_text(json.dumps(rec, indent=2) + "\n")
            os.replace(tmp, out)
            c = rec.get("counts") or {}
            print(f"geometry[{d}/{e}]: ok={rec['ok']} "
                  f"nets={c.get('resolved_nets')}/"
                  f"{c.get('measurable_nets')} "
                  f"reason={rec.get('reason')}")
    return 0


def geometry_index() -> dict:
    """geometry/<d>.<e>.json -> {(d,e): rec}; missing files degrade to
    a stub rec so consumers never KeyError."""
    out = {}
    for d in DESIGNS:
        for e in ENGINES:
            p = GEO_DIR / f"{d}.{e}.json"
            rec = read_json(p)
            if not isinstance(rec, dict):
                rec = {"leg": f"geometry/{d}/{e}", "design": d,
                       "engine": e, "ok": False,
                       "reason": "geometry_record_missing",
                       "nets": [], "unresolved_nets": [],
                       "sink_points": {}, "counts": {}}
            out[(d, e)] = rec
    return out


# ---------------------------------------------------------------------------
# Q1-Q4 measurement — wire segments, slope evidence, variance
# decomposition, residual structure, node-level arrivals
# ---------------------------------------------------------------------------


def _classified_sinks(arr: dict, topo: dict):
    """Sink arrival rows whose net has a resolved clk* driver at a BFS
    level. Returns (rows, excluded_counts)."""
    rows = []
    excluded = {"net_dash": 0, "no_driver": 0, "driver_unreached": 0}
    for r in arr.get("rows", []):
        if r["net"] == "-":
            excluded["net_dash"] += 1
            continue
        drv = topo["net_driver"].get(r["net"])
        if drv is None:
            excluded["no_driver"] += 1
            continue
        if drv not in topo["levels"]:
            excluded["driver_unreached"] += 1
            continue
        rows.append(r)
    return rows, excluded


def _wire_segments(nets: list) -> dict:
    """Q1 — per-level wire-segment distributions. edge_um pools every
    resolved driver->load edge on the level's nets; star_um/hpwl_um are
    per-net totals."""
    by_level: dict = {}
    for nr in nets:
        by_level.setdefault(nr["level"], []).append(nr)
    per_level = []
    all_edges, all_stars, all_hpwls = [], [], []
    for lv in sorted(by_level):
        ns = by_level[lv]
        edges = [e["um"] for n in ns for e in n["edges"]]
        stars = [n["star_um"] for n in ns]
        hpwls = [n["hpwl_um"] for n in ns]
        all_edges += edges
        all_stars += stars
        all_hpwls += hpwls
        per_level.append({
            "level": lv,
            "nets": len(ns),
            "loads": sum(n["n_loads"] for n in ns),
            "total_star_um": round(sum(stars), 3),
            "star_um": arrival_stats(stars),
            "hpwl_um": arrival_stats(hpwls),
            "edge_um": arrival_stats(edges),
        })
    return {
        "per_level": per_level,
        "totals": {
            "nets": len(nets),
            "loads": sum(n["n_loads"] for n in nets),
            "total_star_um": round(sum(all_stars), 3),
            "star_um": arrival_stats(all_stars),
            "hpwl_um": arrival_stats(all_hpwls),
            "edge_um": arrival_stats(all_edges),
        },
    }


def _slope_evidence(geom: dict, arr: dict, topo: dict) -> dict:
    """Q2 — segment-length vs sink-arrival-deviation correlations.
    pin_level: one sample per classified sink with a resolved edge;
    leaf_net: one sample per resolved leaf net (x = star_um, and a
    second row-set on mean sink-edge um; y = mean dev of its sinks)."""
    net_by_name = {n["net"]: n for n in geom.get("nets", [])}
    sink_edge_um = {}
    for n in geom.get("nets", []):
        for e in n["edges"]:
            if e.get("kind") == "sink":
                sink_edge_um[e["to"][5:]] = e["um"]
    cls_rows, excluded = _classified_sinks(arr, topo)
    out = {
        "pin_level": None,
        "leaf_net_star": None,
        "leaf_net_mean_edge": None,
        "classified_sinks": len(cls_rows),
        "excluded": excluded,
        "edge_missing": 0,
        "net_unresolved": 0,
    }
    if not cls_rows:
        out["degenerate"] = "no_classified_sinks"
        return out
    mean_arr = _mean([r["arrival"] for r in cls_rows])
    samples = []
    for r in cls_rows:
        if r["net"] not in net_by_name:
            out["net_unresolved"] += 1
            continue
        um = sink_edge_um.get(r["pin"])
        if um is None:
            out["edge_missing"] += 1
            continue
        samples.append((um, r["arrival"] - mean_arr, r))
    out["matched_sinks"] = len(samples)
    if samples:
        out["pin_level"] = _corr_block(
            [s[0] for s in samples], [s[1] for s in samples],
            "um", "ns")
    # leaf-net aggregates: x = net star_um / mean sink-edge um,
    # y = mean arrival dev of the net's sinks.
    leaf: dict = {}
    for um, dev, r in samples:
        leaf.setdefault(r["net"], []).append((um, dev))
    star_x, star_y, edge_x, edge_y = [], [], [], []
    for net_name, vals in leaf.items():
        nr = net_by_name.get(net_name)
        if nr is None:
            continue
        star_x.append(nr["star_um"])
        star_y.append(_mean([v[1] for v in vals]))
        edge_x.append(_mean([v[0] for v in vals]))
        edge_y.append(_mean([v[1] for v in vals]))
    if star_x:
        out["leaf_net_star"] = _corr_block(star_x, star_y, "um", "ns")
        out["leaf_net_star"]["x_definition"] = "net star_um"
        out["leaf_net_mean_edge"] = _corr_block(edge_x, edge_y, "um", "ns")
        out["leaf_net_mean_edge"]["x_definition"] = (
            "mean driver->sink edge um over the net's sink loads")
    return out


def _node_arrival_levels(leg_dir: Path, topo: dict) -> dict:
    """Q3 supplement — per-BFS-level arrival stats of clk* cell OUTPUT
    pins (worst output arrival per cell), from node_pins.tsv."""
    npins = parse_node_pins(leg_dir / "node_pins.tsv")
    out = {
        "status": ("ok" if npins["output_arrivals"] else
                   ("arrivals_unavailable"
                    if npins["resolved"] else "unavailable")),
        "cells_with_output_arrival": len(npins["output_arrivals"]),
        "per_level": [],
    }
    if not npins["output_arrivals"]:
        return out
    by_level: dict = {}
    unreached = 0
    for inst, arr in npins["output_arrivals"].items():
        lv = topo["levels"].get(inst)
        if lv is None:
            unreached += 1
            continue
        by_level.setdefault(lv, []).append(arr)
    out["unreached_cells"] = unreached
    for lv in sorted(by_level):
        st = arrival_stats(by_level[lv])
        if st is not None:
            st["level"] = lv
            st["cells"] = st.pop("count")
            out["per_level"].append(st)
    return out


def _variance_decomposition(arr: dict, clk: dict, topo: dict,
                            leg_dir: Path) -> dict:
    """Q3 — level-by-level arrival-variance decomposition.

    Method (documented in census methods.variance_decomposition):
    nested ANOVA over the uniform-depth clock tree. Every classified
    sink's ancestor chain is walked driver(B) -> ... -> root(0) through
    the parent map (parent = the clk* cell driving the cell's input
    net; multi-parent cells take the BFS-min-level parent and are
    counted as anomalies). With M = grand mean arrival,

        SS_total = SS_within_leaf + sum_{k=1..B} SS_between_k

    holds EXACTLY (telescoping; verified numerically per leg), where
    SS_within_leaf = sum over leaf drivers d of sum_{i under d}
    (a_i - M_d)^2 and SS_between_k = sum over level-k ancestor cells g
    of n_g (M_g - M_parent(g))^2, M_g = mean arrival of sinks under g,
    M_parent = the level-(k-1) ancestor's mean (level-1 parents are the
    root, whose mean is the grand mean M)."""
    apl = topo.get("arrival_per_level") or []
    out = {
        "status": None,
        "method": (
            "nested ANOVA over the uniform-depth tree: "
            "SS_total = SS_within_leaf + sum_k SS_between_k "
            "(telescoping, exact); groups = ancestor cells per BFS "
            "level; SS_k = sum_g n_g(M_g - M_parent(g))^2"),
        "n_sinks": 0,
        "driver_level_B": None,
        "total_variance_ns2": None,
        "within_leaf_share": None,
        "between_level": {},
        "ss_ns2": {},
        "ss_sum_check": None,
        "excluded": {},
        "parent_anomalies": 0,
        "node_arrival_per_level": None,
    }
    if len(apl) != 1:
        out["status"] = "depth_nonuniform"
        out["per_level_driver_levels"] = [r.get("level") for r in apl]
        out["node_arrival_per_level"] = _node_arrival_levels(
            leg_dir, topo)
        return out
    B = apl[0].get("level")
    out["driver_level_B"] = B
    cells = clk["cells"]
    levels = topo["levels"]
    net_driver = topo["net_driver"]
    root = topo["root"]

    # parent map: cell -> parent cell (BFS-min-level on multi-parent).
    parent = {}
    anomalies = []
    for c in levels:
        if c == root:
            parent[c] = None
            continue
        cands = set()
        for nn in cells[c]["in_nets"]:
            d = net_driver.get(nn)
            if d is not None and d in levels and d != c:
                cands.add(d)
        if not cands:
            parent[c] = None
            anomalies.append({"cell": c, "reason": "no_parent"})
        elif len(cands) > 1:
            anomalies.append({"cell": c,
                              "candidates": sorted(cands)[:5]})
            parent[c] = min(cands, key=lambda x: levels[x])
        else:
            parent[c] = next(iter(cands))
    out["parent_anomalies"] = len(anomalies)
    out["parent_anomaly_sample"] = anomalies[:10]

    cls_rows, _exc = _classified_sinks(arr, topo)
    excluded = {"driver_level_mismatch": 0, "incomplete_chain": 0}
    items = []  # (arrival, driver, chain{level: cell})
    for r in cls_rows:
        d = net_driver.get(r["net"])
        if d is None or levels.get(d) != B:
            excluded["driver_level_mismatch"] += 1
            continue
        chain = {}
        cur = d
        ok = True
        while cur is not None:
            lv = levels.get(cur)
            if lv is None or lv in chain:
                ok = False
                break
            chain[lv] = cur
            if cur == root:
                break
            cur = parent.get(cur)
        if not ok or any(k not in chain for k in range(B + 1)):
            excluded["incomplete_chain"] += 1
            continue
        items.append((r["arrival"], d, chain))
    out["excluded"] = excluded
    out["n_sinks"] = len(items)
    out["node_arrival_per_level"] = _node_arrival_levels(leg_dir, topo)
    if not items:
        out["status"] = "no_chain_complete_sinks"
        return out

    M = _mean([a for a, _d, _c in items])
    ss_total = sum((a - M) ** 2 for a, _d, _c in items)
    out["total_variance_ns2"] = ss_total / len(items)

    # leaf groups = level-B groups (chain[B] is the driver).
    leaf: dict = {}
    for a, d, ch in items:
        leaf.setdefault(d, []).append(a)
    ss_within = 0.0
    for vals in leaf.values():
        md = _mean(vals)
        ss_within += sum((a - md) ** 2 for a in vals)

    level_groups: dict = {}
    level_means: dict = {}
    for k in range(1, B + 1):
        g: dict = {}
        for a, _d, ch in items:
            cell = ch[k]
            e = g.get(cell)
            if e is None:
                g[cell] = {"arr": [a], "parent": ch.get(k - 1)}
            else:
                e["arr"].append(a)
        level_groups[k] = g
        level_means[k] = {c: _mean(e["arr"]) for c, e in g.items()}

    ss_between = {}
    for k in range(1, B + 1):
        ss = 0.0
        for c, e in level_groups[k].items():
            mg = level_means[k][c]
            mp = M if k == 1 else level_means[k - 1].get(e["parent"])
            if mp is None:
                continue
            ss += len(e["arr"]) * (mg - mp) ** 2
        ss_between[k] = ss

    diff = ss_within + sum(ss_between.values()) - ss_total
    out["ss_ns2"] = {"total": ss_total, "within_leaf": ss_within,
                     **{f"between_{k}": v for k, v in ss_between.items()}}
    out["within_leaf_share"] = (
        ss_within / ss_total if ss_total > 0 else None)
    out["between_level"] = {
        str(k): {"ss_ns2": ss_between[k],
                 "share": (ss_between[k] / ss_total
                           if ss_total > 0 else None)}
        for k in sorted(ss_between)
    }
    out["ss_sum_check"] = {
        "diff_ns2": diff,
        "ok": abs(diff) <= 1e-9 * max(1.0, abs(ss_total)),
    }
    out["status"] = "ok"
    return out


def _residual_structure(arr: dict, clk: dict, topo: dict, geom: dict,
                        leg_dir: Path) -> dict:
    """Q4 — residual structure vs tree position. within_leaf residuals
    r_i = a_i - M_driver(i); leaf_means e_d = M_d - M. Spatial test per
    population (8x8 grid share + permutation p + 4-NN corr)."""
    cls_rows, excluded = _classified_sinks(arr, topo)
    cells = clk["cells"]
    net_driver = topo["net_driver"]
    levels = topo["levels"]
    out = {
        "ok": False,
        "reason": None,
        "classified_sinks": len(cls_rows),
        "excluded": excluded,
        "within_leaf": None,
        "leaf_means": None,
        "by_leaf_master": {},
        "by_level": {},
        "corr_fanout": None,
    }
    if not cls_rows:
        out["reason"] = "no_classified_sinks"
        return out
    sink_points = geom.get("sink_points") or {}
    net_by_name = {n["net"]: n for n in geom.get("nets", [])}

    # per-driver mean arrival over classified sinks.
    drv_arr: dict = {}
    sink_drv = []
    for r in cls_rows:
        d = net_driver.get(r["net"])
        if d is None or d not in levels:
            continue
        drv_arr.setdefault(d, []).append(r["arrival"])
        sink_drv.append((r, d))
    drv_mean = {d: _mean(v) for d, v in drv_arr.items()}
    M = _mean([r["arrival"] for r in cls_rows])

    # within_leaf population: (point, residual)
    wpts, wvals, wmeta = [], [], []
    no_pos = 0
    for r, d in sink_drv:
        pt = sink_points.get(r["pin"])
        if pt is None:
            no_pos += 1
            continue
        wpts.append(pt)
        wvals.append(r["arrival"] - drv_mean[d])
        wmeta.append((r, d))
    out["within_leaf"] = {
        "n": len(wvals),
        "residual_stdev": _pstdev(wvals),
        "residual_mean": _mean(wvals),
        "positions_missing": no_pos,
        "spatial": _spatial_test(wpts, wvals),
    }

    # leaf_means population: (driver_pt, M_d - M)
    lpts, lvals, lmeta = [], [], []
    no_drv_pt = 0
    for d, vals in drv_arr.items():
        # the driver's leaf net = the net its classified sinks sit on
        leaf_net = next(
            (r["net"] for r in cls_rows
             if net_driver.get(r["net"]) == d), None)
        nr = net_by_name.get(leaf_net) if leaf_net else None
        if nr is None or not nr.get("driver_pt"):
            no_drv_pt += 1
            continue
        lpts.append(nr["driver_pt"])
        lvals.append(drv_mean[d] - M)
        lmeta.append(d)
    out["leaf_means"] = {
        "n_leaf": len(lvals),
        "positions_missing": no_drv_pt,
        "spatial": _spatial_test(lpts, lvals),
    }

    # by_leaf_master / by_level over within_leaf residuals.
    bm: dict = {}
    bl: dict = {}
    fan_x, fan_y = [], []
    fan_excluded = 0
    net_fanout = {n["net"]: n["n_loads"] for n in geom.get("nets", [])}
    for (r, d), rv in zip(wmeta, wvals):
        master = cells[d]["master"]
        e = bm.setdefault(master, [])
        e.append(rv)
        lv = levels.get(d)
        e2 = bl.setdefault(lv, [])
        e2.append(rv)
        fo = net_fanout.get(r["net"])
        if fo is None:
            fan_excluded += 1
        else:
            fan_x.append(math.log1p(fo))
            fan_y.append(rv)
    for master, vals in bm.items():
        out["by_leaf_master"][master] = {
            "n_sinks": len(vals),
            "residual_mean": _mean(vals),
            "residual_stdev": _pstdev(vals),
        }
    for lv, vals in bl.items():
        out["by_level"][str(lv)] = {
            "n_sinks": len(vals),
            "residual_mean": _mean(vals),
            "residual_stdev": _pstdev(vals),
        }
    out["corr_fanout"] = {
        "pearson_r": _pearson(fan_x, fan_y) if len(fan_x) >= 3 else None,
        "n": len(fan_x),
        "excluded_no_fanout": fan_excluded,
        "x_definition": "log1p(net n_loads) — resolved loads on the "
                        "sink's leaf net",
    }
    out["ok"] = True
    return out


def build_measurement_leg(design: str, engine: str,
                          geom: dict) -> dict:
    """Q1-Q4 + node-level evidence for one leg. Degrade-never-fail:
    a failed geometry leg nulls all four blocks with the reason."""
    leg_dir = AN_DIR / design / engine
    out = {
        "leg": f"measurement/{design}/{engine}",
        "design": design,
        "engine": engine,
        "ok": False,
        "reason": None,
        "wire_segments": None,
        "slope_evidence": None,
        "variance_decomposition": None,
        "residual_structure": None,
        "node_arrival_levels": None,
    }
    if not geom.get("ok"):
        out["reason"] = geom.get("reason") or "geometry_leg_not_ok"
        return out
    arr = parse_sink_arrivals(leg_dir / "sink_arrivals.tsv")
    clk = parse_clk_cells(leg_dir / "clk_cells.tsv")
    if arr["count"] == 0 or clk["count"] == 0:
        out["reason"] = "analysis_tsv_missing"
        return out
    topo = build_topology(clk, arr)
    try:
        out["wire_segments"] = _wire_segments(geom.get("nets", []))
        out["slope_evidence"] = _slope_evidence(geom, arr, topo)
        out["variance_decomposition"] = _variance_decomposition(
            arr, clk, topo, leg_dir)
        out["residual_structure"] = _residual_structure(
            arr, clk, topo, geom, leg_dir)
        out["node_arrival_levels"] = _node_arrival_levels(leg_dir, topo)
        out["ok"] = True
    except Exception as exc:  # degrade-never-fail boundary
        out["reason"] = (f"measurement_failed: "
                         f"{type(exc).__name__}: {exc}")
    return out


# ---------------------------------------------------------------------------
# per-design comparison — sibling metric deltas + measurement deltas
# ---------------------------------------------------------------------------


def _meas_delta(mo: dict | None, mr: dict | None) -> dict:
    """ours-minus-ref deltas on the Q1-Q4 headline numbers + ours/ref
    ratios for the stdev-family quantities."""
    if not mo or not mr or not mo.get("ok") or not mr.get("ok"):
        missing = [n for n, m in (("ours", mo), ("ref", mr))
                   if not m or not m.get("ok")]
        return {"missing_leg": missing}

    def num(d, *path):
        cur = d
        for k in path:
            if not isinstance(cur, dict):
                return None
            cur = cur.get(k)
        return cur if isinstance(cur, (int, float)) else None

    def ratio(a, b):
        return (a / b) if (isinstance(a, (int, float))
                           and isinstance(b, (int, float))
                           and b != 0) else None

    fields = {
        "edge_stdev_um": (
            num(mo, "wire_segments", "totals", "edge_um", "stdev"),
            num(mr, "wire_segments", "totals", "edge_um", "stdev")),
        "star_stdev_um": (
            num(mo, "wire_segments", "totals", "star_um", "stdev"),
            num(mr, "wire_segments", "totals", "star_um", "stdev")),
        "hpwl_stdev_um": (
            num(mo, "wire_segments", "totals", "hpwl_um", "stdev"),
            num(mr, "wire_segments", "totals", "hpwl_um", "stdev")),
        "slope_pin_ps_per_um": (
            num(mo, "slope_evidence", "pin_level", "slope_ps_per_um"),
            num(mr, "slope_evidence", "pin_level", "slope_ps_per_um")),
        "pearson_pin": (
            num(mo, "slope_evidence", "pin_level", "pearson_r"),
            num(mr, "slope_evidence", "pin_level", "pearson_r")),
        "slope_leaf_star_ps_per_um": (
            num(mo, "slope_evidence", "leaf_net_star", "slope_ps_per_um"),
            num(mr, "slope_evidence", "leaf_net_star", "slope_ps_per_um")),
        "within_leaf_share": (
            num(mo, "variance_decomposition", "within_leaf_share"),
            num(mr, "variance_decomposition", "within_leaf_share")),
        "total_variance_ns2": (
            num(mo, "variance_decomposition", "total_variance_ns2"),
            num(mr, "variance_decomposition", "total_variance_ns2")),
        "residual_within_perm_p": (
            num(mo, "residual_structure", "within_leaf", "spatial",
                "perm_p"),
            num(mr, "residual_structure", "within_leaf", "spatial",
                "perm_p")),
        "residual_within_between_share": (
            num(mo, "residual_structure", "within_leaf", "spatial",
                "between_share"),
            num(mr, "residual_structure", "within_leaf", "spatial",
                "between_share")),
        "residual_within_nn_corr": (
            num(mo, "residual_structure", "within_leaf", "spatial",
                "nn_corr"),
            num(mr, "residual_structure", "within_leaf", "spatial",
                "nn_corr")),
        "residual_leaf_perm_p": (
            num(mo, "residual_structure", "leaf_means", "spatial",
                "perm_p"),
            num(mr, "residual_structure", "leaf_means", "spatial",
                "perm_p")),
    }
    out = {"legs_ok": {"ours": True, "ref": True}}
    for k, (o, r) in fields.items():
        out[k] = {"ours": o, "ref": r,
                  "delta_ours_minus_ref": _delta(o, r),
                  "ratio_ours_over_ref": ratio(o, r)}
    # per-level between-level shares, both engines.
    bo = (mo.get("variance_decomposition") or {}).get("between_level") or {}
    br = (mr.get("variance_decomposition") or {}).get("between_level") or {}
    levels = sorted(set(bo) | set(br), key=lambda x: int(x))
    out["between_level_share"] = {
        lv: {"ours": (bo.get(lv) or {}).get("share"),
             "ref": (br.get(lv) or {}).get("share"),
             "delta_ours_minus_ref": _delta(
                 (bo.get(lv) or {}).get("share"),
                 (br.get(lv) or {}).get("share"))}
        for lv in levels
    }
    return out


def build_design_comparison(an_ours: dict, an_ref: dict,
                            meas_o: dict, meas_r: dict) -> dict:
    """Sibling metric/arrival/engine-mix deltas (reused verbatim) +
    measurement deltas + geometry leg status."""
    base = jcts.build_design_comparison(an_ours, an_ref)
    base["measurement_deltas"] = _meas_delta(meas_o, meas_r)
    base["geometry"] = {
        "ours_ok": bool((meas_o or {}).get("ok")),
        "ref_ok": bool((meas_r or {}).get("ok")),
    }
    return base


# ---------------------------------------------------------------------------
# drift + determinism + surface_identity + reference_recheck
# (informational, never gating)
# ---------------------------------------------------------------------------


def _in_cts_scalars(design: str) -> dict:
    """This probe's own in-CTS scalars for the ref leg (the committed
    Tcl's cts_scalars.tcl — written inside the CTS process at the
    design-first product path)."""
    return _cts_scalars_typed(_ref_paths(design)["scalars"])


def _analysis_scalars(design: str, engine: str) -> dict:
    leg = analysis_leg(design, engine)
    return leg.get("scalars") or {}


def build_drift() -> dict:
    """Sibling drift blocks (flow-census oracles, picorv32.cts.def
    byte-compare, stale-artifact note) PLUS a sibling_census
    sub-block per leg: this probe's fresh post-CTS DEF sha256 vs the
    sha256 the committed cts_probe_census.json recorded for the
    identical recipe — the determinism oracle."""
    # Port of the sibling build_drift with this probe's paths — the
    # sibling function is bound to its own module globals, so the body
    # is replicated here against THIS module's helpers.
    drift = {}
    cts_census = _oracle_json(CTS_PROBE_CENSUS)
    cdrift = (cts_census.get("drift") or {})
    for d in DESIGNS:
        stage = _ours_stage_record(d)
        fresh_sha = ((stage.get("out_def") or {}).get("sha256"))
        sib = (cdrift.get(f"ours_{d}") or {}).get("fresh_def_sha256")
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
                "sibling_census": {
                    "oracle_sha256": sib,
                    "oracle_source": (
                        "cts_probe_census.json drift.ours_picorv32."
                        "fresh_def_sha256"),
                    "identical": (fresh_sha is not None
                                  and sib is not None
                                  and fresh_sha == sib),
                },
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
                "sibling_census": {
                    "oracle_sha256": sib,
                    "oracle_source": (
                        "cts_probe_census.json drift.ours_jpeg."
                        "fresh_def_sha256"),
                    "identical": (fresh_sha is not None
                                  and sib is not None
                                  and fresh_sha == sib),
                },
                "note": (
                    "the flow probe's ours leg consumed grus-eda's own "
                    "place DEF — a different input; genuinely new "
                    "measurement, nothing to drift against"),
            }

    # ref legs — sibling flow-census cross-checks (ported verbatim).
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
        "sibling_census": {
            "oracle_sha256": (cdrift.get("ref_jpeg") or {}).get(
                "fresh_def_sha256"),
            "oracle_source": (
                "cts_probe_census.json drift.ref_jpeg."
                "fresh_def_sha256"),
            "identical": (
                fresh_jpeg_sha is not None
                and (cdrift.get("ref_jpeg") or {}).get(
                    "fresh_def_sha256") is not None
                and fresh_jpeg_sha == (cdrift.get("ref_jpeg") or {})
                .get("fresh_def_sha256")),
        },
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
        "sibling_census": {
            "oracle_sha256": (cdrift.get("ref_picorv32") or {}).get(
                "fresh_def_sha256"),
            "oracle_source": (
                "cts_probe_census.json drift.ref_picorv32."
                "fresh_def_sha256"),
            "identical": (
                fresh_pico_sha is not None
                and (cdrift.get("ref_picorv32") or {}).get(
                    "fresh_def_sha256") is not None
                and fresh_pico_sha == (cdrift.get("ref_picorv32") or {})
                .get("fresh_def_sha256")),
        },
        "field_recheck_vs_picorv32_cts_reference_json": field_recheck,
        "note": (
            "generate_cts_ref.sh claims byte-reproduction of "
            "picorv32.cts.def — a diff is a finding, not noise"),
    }
    return drift


def _surface_field_compare(fresh, committed, path: str,
                           mismatches: list, tol: float = 1e-6):
    """Recursive fresh-vs-committed compare; appends up to 10
    mismatches {path, fresh, committed, delta}."""
    if len(mismatches) >= 10:
        return
    if isinstance(committed, dict) and isinstance(fresh, dict):
        for k in sorted(set(committed) | set(fresh)):
            _surface_field_compare(fresh.get(k), committed.get(k),
                                   f"{path}.{k}", mismatches, tol)
        return
    if isinstance(committed, list) and isinstance(fresh, list):
        if len(committed) != len(fresh):
            mismatches.append({"path": path, "fresh": f"len={len(fresh)}",
                               "committed": f"len={len(committed)}"})
            return
        for i, (a, b) in enumerate(zip(fresh, committed)):
            _surface_field_compare(a, b, f"{path}[{i}]", mismatches, tol)
        return
    if isinstance(fresh, (int, float)) and isinstance(committed,
                                                    (int, float)):
        if abs(fresh - committed) > tol:
            mismatches.append({"path": path, "fresh": fresh,
                               "committed": committed,
                               "delta": fresh - committed})
        return
    if fresh != committed:
        mismatches.append({"path": path, "fresh": fresh,
                           "committed": committed})


def build_surface_identity() -> dict:
    """This probe's analysis legs must reproduce the committed
    cts_probe_census.json analysis surface on the byte-identical
    post-CTS DEFs: arrival_stats, arrival_per_level, level_loads,
    engine_mix (buffer_mix), and every METRIC_KEYS entry. Field-by-
    field compare, tolerance 1e-6 on floats, exact on counts."""
    census = _oracle_json(CTS_PROBE_CENSUS)
    out = {}
    for d in DESIGNS:
        cd = ((census.get("designs") or {}).get(d) or {})
        ccomp = cd.get("comparison") or {}
        for e in ENGINES:
            leg = analysis_leg(d, e)
            mismatches = []
            tag = f"{d}.{e}"
            checks = {}

            def check(name, fresh, committed):
                mm = []
                _surface_field_compare(fresh, committed, name, mm)
                checks[name] = {"match": not mm, "mismatches": mm[:10]}

            arr = leg.get("sink_arrivals") or {}
            check("arrival_stats",
                  arr.get("stats"),
                  (cd.get("arrival_stats") or {}).get(e))
            check("arrival_per_level",
                  arr.get("per_level"),
                  (cd.get("arrival_per_level") or {}).get(e))
            check("level_loads",
                  leg.get("level_loads"),
                  (cd.get("level_loads") or {}).get(e))
            check("engine_mix",
                  leg.get("buffer_mix"),
                  (ccomp.get("engine_mix") or {}).get(e))
            metrics = leg.get("metrics") or {}
            cmetrics = ccomp.get("metrics") or {}
            for k in METRIC_KEYS:
                cent = cmetrics.get(k) or {}
                check(f"metrics.{k}", metrics.get(k), cent.get(e))
            out[tag] = {
                "ok": leg.get("ok"),
                "checks": checks,
                "all_match": all(c["match"] for c in checks.values()),
            }
    return out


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


def build_determinism() -> dict:
    """Fresh post-CTS DEF sha256 vs the committed cts_probe_census.json
    drift oracles — the four legs must reproduce byte-identically while
    crates/ is untouched; a diff is a recorded finding."""
    census = _oracle_json(CTS_PROBE_CENSUS)
    cdrift = census.get("drift") or {}
    out = {"reference_measured": True, "legs": {}}
    all_identical = True
    for d in DESIGNS:
        for e in ENGINES:
            if e == "ours":
                fresh = (((_ours_stage_record(d).get("out_def") or {})
                          .get("sha256")))
            else:
                fresh = (((build_ref_leg(d).get("out_def") or {})
                          .get("sha256")))
            oracle = (cdrift.get(f"{e}_{d}") or {}).get(
                "fresh_def_sha256")
            identical = (fresh is not None and oracle is not None
                         and fresh == oracle)
            if not identical:
                all_identical = False
            out["legs"][f"{d}.{e}"] = {
                "fresh_def_sha256": fresh,
                "oracle_sha256": oracle,
                "oracle_source": (
                    "cts_probe_census.json drift."
                    f"{e}_{d}.fresh_def_sha256"),
                "identical": identical,
            }
    out["reference_measured"] = all_identical
    out["note"] = (
        "the committed ref Tcls and the ours argv are the identical "
        "recipes the sibling probe ran; identical fresh sha256 while "
        "crates/ is untouched is expected — a diff is a finding, not "
        "noise")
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


def _def_geometry_hit(geom: dict, tag: str):
    """def_geometry evidence or None: the geometry leg failed or never
    produced a record — Q1-Q4 for that leg degrade to null+reason."""
    if not isinstance(geom, dict):
        return None
    if geom.get("ok"):
        return None
    reason = geom.get("reason") or "geometry_leg_not_ok"
    counts = geom.get("counts") or {}
    return {
        "class": "def_geometry", "leg": tag,
        "evidence": (
            f"{tag} geometry extraction failed: {reason}; "
            f"resolved_nets={counts.get('resolved_nets')}/"
            f"{counts.get('measurable_nets')}"),
    }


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
    taxonomy + def_geometry for the geometry phase). skipped.txt legs
    inherit the upstream class — an ours failure blocks only
    analyze/<d>/ours, a ref failure only analyze/<d>/ref; the other
    design's legs still run and score."""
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
    geoms = []  # (tag, geometry_leg)
    for d in DESIGNS:
        blk = designs.get(d) or {}
        an = blk.get("analysis") or {}
        eng = blk.get("engines") or {}
        geo = blk.get("geometry") or {}
        for e in ENGINES:
            up = ((eng.get(e) or {}).get("stage")
                  if isinstance(eng.get(e), dict) else None) or {}
            legs.append((f"{d}/{e}", an.get(e) or {}, up))
            geoms.append((f"geometry/{d}/{e}", geo.get(e) or {}))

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

    # def_geometry — geometry extraction failures (Q1-Q4 degrade).
    for tag, geom in geoms:
        hit = _def_geometry_hit(geom, tag)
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
    geoms = geometry_index()
    comparison = {
        "generated_at": iso_now(),
        "probe": "jpeg-cts-variance-probe",
        "container_image": IMAGE,
        "artifacts_verdict": artifacts.get("verdict"),
        "tcl_identical_modulo_def_path": tcl_identical_modulo_input_paths(),
        "tcl_inheritance": tcl_inheritance(),
        "designs": {},
        "warnings": [],
        "not_run": NOT_RUN,
    }
    for d in DESIGNS:
        ours_stage = _ours_stage_record(d)
        ref_stage = build_ref_leg(d)
        an_ours = analysis_leg(d, "ours")
        an_ref = analysis_leg(d, "ref")
        geo_o = geoms.get((d, "ours")) or {}
        geo_r = geoms.get((d, "ref")) or {}
        meas_o = build_measurement_leg(d, "ours", geo_o)
        meas_r = build_measurement_leg(d, "ref", geo_r)
        # compact geometry projections for first_blocking_class —
        # the full net/edge records stay in runs/, the comparison keeps
        # counts + unresolved evidence.
        def _geo_block(g):
            return {
                "ok": g.get("ok"),
                "reason": g.get("reason"),
                "counts": g.get("counts") or {},
                "unresolved_nets": (g.get("unresolved_nets")
                                    or [])[:50],
                "excluded_input_nets": g.get("excluded_input_nets"),
                "def": g.get("def"),
                "lef_sha256": g.get("lef_sha256"),
            }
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
            "geometry": {"ours": _geo_block(geo_o),
                         "ref": _geo_block(geo_r)},
            "measurement": {"ours": meas_o, "ref": meas_r},
            "comparison": build_design_comparison(
                an_ours, an_ref, meas_o, meas_r),
        }
    comparison["cross_design"] = build_cross_design(comparison)
    comparison["drift"] = build_drift()
    comparison["determinism"] = build_determinism()
    comparison["surface_identity"] = build_surface_identity()
    comparison["reference_recheck"] = build_reference_recheck()
    comparison["first_blocking_class"] = first_blocking_class(
        artifacts, comparison)
    comparison["warnings"] = build_warnings(comparison)
    return comparison


def build_cross_design(comparison: dict) -> dict:
    """Q5 — jpeg vs picorv32 headline comparison: slope ratios, wire
    stdev ratios, decomposition top-share, residual spatial evidence.
    Free-text verdict_hint, not a gate."""
    per = {}
    for d in DESIGNS:
        blk = (comparison.get("designs") or {}).get(d) or {}
        meas = blk.get("measurement") or {}
        mo, mr = meas.get("ours") or {}, meas.get("ref") or {}

        def g(m, *path):
            cur = m
            for k in path:
                if not isinstance(cur, dict):
                    return None
                cur = cur.get(k)
            return cur

        def ratio(a, b):
            return (a / b) if (isinstance(a, (int, float))
                               and isinstance(b, (int, float))
                               and b != 0) else None

        vd_o = g(mo, "variance_decomposition") or {}
        vd_r = g(mr, "variance_decomposition") or {}
        bl_o = vd_o.get("between_level") or {}
        bl_r = vd_r.get("between_level") or {}
        top_o = max(bl_o.items(),
                    key=lambda kv: (kv[1] or {}).get("share") or -1,
                    default=(None, {}))
        top_r = max(bl_r.items(),
                    key=lambda kv: (kv[1] or {}).get("share") or -1,
                    default=(None, {}))
        per[d] = {
            "slope_pin_ps_per_um": {
                "ours": g(mo, "slope_evidence", "pin_level",
                          "slope_ps_per_um"),
                "ref": g(mr, "slope_evidence", "pin_level",
                         "slope_ps_per_um"),
                "ratio_ours_over_ref": ratio(
                    g(mo, "slope_evidence", "pin_level",
                      "slope_ps_per_um"),
                    g(mr, "slope_evidence", "pin_level",
                      "slope_ps_per_um")),
            },
            "edge_stdev_um": {
                "ours": g(mo, "wire_segments", "totals", "edge_um",
                          "stdev"),
                "ref": g(mr, "wire_segments", "totals", "edge_um",
                         "stdev"),
                "ratio_ours_over_ref": ratio(
                    g(mo, "wire_segments", "totals", "edge_um",
                      "stdev"),
                    g(mr, "wire_segments", "totals", "edge_um",
                      "stdev")),
            },
            "star_stdev_um": {
                "ours": g(mo, "wire_segments", "totals", "star_um",
                          "stdev"),
                "ref": g(mr, "wire_segments", "totals", "star_um",
                         "stdev"),
                "ratio_ours_over_ref": ratio(
                    g(mo, "wire_segments", "totals", "star_um",
                      "stdev"),
                    g(mr, "wire_segments", "totals", "star_um",
                      "stdev")),
            },
            "decomposition_top_share": {
                "ours": {"level": top_o[0],
                         "share": (top_o[1] or {}).get("share")},
                "ref": {"level": top_r[0],
                        "share": (top_r[1] or {}).get("share")},
            },
            "residual_within_perm_p": {
                "ours": g(mo, "residual_structure", "within_leaf",
                          "spatial", "perm_p"),
                "ref": g(mr, "residual_structure", "within_leaf",
                         "spatial", "perm_p"),
            },
            "measurement_ok": {"ours": bool(mo.get("ok")),
                               "ref": bool(mr.get("ok"))},
        }
    jd, pd_ = per.get("jpeg") or {}, per.get("picorv32") or {}
    jo = (jd.get("slope_pin_ps_per_um") or {}).get("ratio_ours_over_ref")
    po = (pd_.get("slope_pin_ps_per_um") or {}).get(
        "ratio_ours_over_ref")
    jw = (jd.get("edge_stdev_um") or {}).get("ratio_ours_over_ref")
    pw = (pd_.get("edge_stdev_um") or {}).get("ratio_ours_over_ref")
    hint = "insufficient_data"
    nums = [v for v in (jo, po, jw, pw)
            if isinstance(v, (int, float))]
    if len(nums) == 4:
        # Does the wire-geometry/slope relationship invert on the
        # control design? Compare the ours/ref slope ratio and the
        # ours/ref wire-stdev ratio across designs.
        slope_flip = (jo > 1) != (po > 1)
        wire_flip = (jw > 1) != (pw > 1)
        if slope_flip and wire_flip:
            hint = ("inverts: both the ours/ref slope ratio and the "
                    "ours/ref wire-stdev ratio flip ordering between "
                    f"jpeg (slope {jo:.3g}, wire {jw:.3g}) and "
                    f"picorv32 (slope {po:.3g}, wire {pw:.3g})")
        elif slope_flip:
            hint = ("slope_inverts_only: the ours/ref pin-level slope "
                    "ratio flips ordering between designs while the "
                    "wire-stdev ratio does not")
        elif wire_flip:
            hint = ("wire_inverts_only: the ours/ref wire-stdev ratio "
                    "flips ordering between designs while the slope "
                    "ratio does not")
        else:
            hint = ("same_direction: ours/ref slope and wire-stdev "
                    "ratios do not flip ordering between jpeg and "
                    "picorv32")
    return {"per_design": per, "verdict_hint": hint}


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
    inh = comparison.get("tcl_inheritance") or {}
    for d, v in inh.items():
        if v.get("body_identical") is False:
            add("tcl_inheritance", f"{d}: ref Tcl body differs from "
                                  f"the sibling recipe beyond "
                                  f"comments/paths — see "
                                  f"tcl_inheritance.{d}.differing_lines")
        elif v.get("body_identical") is None:
            add("tcl_inheritance", f"{d}: {v.get('reason')}")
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
            npins = leg.get("node_pins") or {}
            if npins.get("status") not in (None, "ok"):
                add(tag, f"node_pins status={npins.get('status')} "
                         f"(rows={npins.get('rows')} "
                         f"resolved={npins.get('resolved')} "
                         f"missing={npins.get('missing')})")
            if npins.get("malformed"):
                add(tag, f"node_pins malformed rows: "
                         f"{npins['malformed']}")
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
            # geometry + measurement degradations
            geo = ((blk.get("geometry") or {}).get(e)) or {}
            gtag = f"geometry/{d}/{e}"
            if geo.get("reason"):
                add(gtag, f"geometry leg not ok: {geo['reason']}")
            counts = geo.get("counts") or {}
            if counts.get("unresolved_nets"):
                add(gtag, f"unresolved clock nets: "
                          f"{counts['unresolved_nets']} "
                          f"({counts.get('unresolved_net_reasons')})")
            if counts.get("unresolved_load_pins"):
                add(gtag, f"unresolved load pins: "
                          f"{counts['unresolved_load_pins']}")
            if counts.get("sink_points_unresolved"):
                add(gtag, f"sink points unresolved: "
                          f"{counts['sink_points_unresolved']}")
            meas = ((blk.get("measurement") or {}).get(e)) or {}
            if meas.get("reason"):
                add(f"measurement/{d}/{e}",
                    f"measurement not ok: {meas['reason']}")
            vd = meas.get("variance_decomposition") or {}
            if vd.get("status") not in (None, "ok"):
                add(f"measurement/{d}/{e}",
                    f"variance_decomposition status="
                    f"{vd.get('status')}")
            ssc = vd.get("ss_sum_check") or {}
            if ssc.get("ok") is False:
                add(f"measurement/{d}/{e}",
                    f"variance decomposition telescoping check "
                    f"failed: diff={ssc.get('diff_ns2')}")
            rs = meas.get("residual_structure") or {}
            for pop in ("within_leaf", "leaf_means"):
                sp = ((rs.get(pop) or {}).get("spatial")) or {}
                if sp.get("degenerate"):
                    add(f"measurement/{d}/{e}",
                        f"residual {pop} spatial test degenerate: "
                        f"{sp['degenerate']}")
            se = meas.get("slope_evidence") or {}
            for row in ("pin_level", "leaf_net_star",
                        "leaf_net_mean_edge"):
                blk2 = se.get(row) or {}
                if blk2.get("degenerate"):
                    add(f"measurement/{d}/{e}",
                        f"slope_evidence {row} degenerate: "
                        f"{blk2['degenerate']}")
        comp = blk.get("comparison") or {}
        md = comp.get("measurement_deltas") or {}
        if md.get("missing_leg"):
            add(f"analyze/{d}", f"measurement deltas null — missing "
                                f"legs {md['missing_leg']}")
        for k, m in (comp.get("metrics") or {}).items():
            if m.get("missing_leg"):
                add(f"analyze/{d}", f"metric {k} delta null — "
                                    f"missing legs {m['missing_leg']}")
    drift = comparison.get("drift") or {}
    for k, v in drift.items():
        if isinstance(v, dict):
            if v.get("identical") is False:
                add("drift", f"{k}: fresh vs recorded artifact differs "
                             f"(informational)")
            sib = v.get("sibling_census") or {}
            if sib.get("identical") is False:
                add("determinism", f"{k}: fresh post-CTS DEF sha256 "
                                   f"differs from cts_probe_census "
                                   f"drift oracle (informational)")
    det = comparison.get("determinism") or {}
    for k, v in (det.get("legs") or {}).items():
        if v.get("identical") is False:
            add("determinism", f"{k}: fresh sha256 != "
                               f"cts_probe_census drift oracle")
    si = comparison.get("surface_identity") or {}
    for k, v in si.items():
        if v.get("all_match") is False:
            bad = [n for n, c in (v.get("checks") or {}).items()
                   if not c.get("match")]
            add("surface_identity", f"{k}: analysis surface differs "
                                    f"from cts_probe_census on "
                                    f"{bad[:6]}")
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


# Statistical/topological/geometric conventions behind the committed
# numbers — kept in the census itself so the record is self-describing.
CENSUS_METHODS = {
    "arrival_stats": (
        "population over the leg's own sink set (never pooled); "
        "spread = max - min (same quantity as lat_spread); stdev = "
        "population standard deviation; p50/p90/p99 = "
        "linear-interpolation percentiles (rank q*(n-1))"
    ),
    "per_level": (
        "BFS levels reconstructed from clk_cells.tsv + "
        "sink_arrivals.tsv; arrival_per_level[].level is the driving "
        "cell's own BFS level while level_loads sink/dummy rows use "
        "level(driver)+1 — the two tables' level fields are not "
        "directly comparable"
    ),
    "dummy_classifier": (
        "out_nets == ['-'] or all out_fanouts <= 1 "
        "(reference fanout <= 1 convention)"
    ),
    "wire_segment": (
        "post-CTS DEFs carry NO routed geometry on clock nets "
        "(verified: clknet_* entries are pin lists; NEW/ROUTED "
        "statements belong to placer FOLLOWPIN shapes on signal "
        "nets). Segment length is therefore the placement-surface "
        "pin-point model: Manhattan distance between resolved LEF "
        "pin points — driver output pin -> each load pin — the same "
        "estimate class estimate_parasitics -placement consumes. "
        "edge_um pools every resolved driver->load edge on the "
        "level's nets; star_um = sum of a net's load distances; "
        "hpwl_um = bbox HPWL over all resolved pin points incl. the "
        "driver. Level = the driving cell's BFS level "
        "(arrival_per_level convention)."
    ),
    "slope_evidence": (
        "classified sinks = arrivals rows whose net has a resolved "
        "clk* driver at a BFS level. y = arrival - mean(arrivals of "
        "classified sinks) in ns; pin_level x = that sink's "
        "driver->sink edge length in um (one sample per sink); "
        "leaf_net x = the net's star_um (and a second row-set on the "
        "mean driver->sink edge um), y = mean dev of the net's sinks. "
        "OLS slope + Pearson r + Spearman rho; slope_ps_per_um = "
        "slope_ns_per_um * 1000."
    ),
    "variance_decomposition": (
        "nested ANOVA over the uniform-depth tree (requires a single "
        "sink-driver BFS level B — all four legs qualify). Parent of "
        "a cell = the clk* cell driving its input net; multi-parent "
        "cells take the BFS-min-level parent and are counted as "
        "anomalies. SS_total = SS_within_leaf + sum_{k=1..B} "
        "SS_between_k holds EXACTLY (telescoping; ss_sum_check "
        "verifies |diff| <= 1e-9*SS_total per leg). SS_within_leaf = "
        "sum over leaf drivers d of sum_{i under d} (a_i - M_d)^2; "
        "SS_between_k = sum over level-k ancestor cells g of "
        "n_g (M_g - M_parent(g))^2 where M_g = mean arrival of sinks "
        "under g and M_parent is the level-(k-1) ancestor's mean "
        "(level-1 parents are the root whose mean is the grand mean)."
    ),
    "residual_structure": (
        "within_leaf residuals r_i = a_i - M_driver(i); leaf_means "
        "e_d = M_d - M per leaf driver. Spatial test per population: "
        "positions = resolved LEF pin points (sink pins for "
        "within_leaf, driver pin point of the leaf net for "
        "leaf_means); between_share = between-cell SS share over an "
        "8x8 grid of the point bbox; perm_p = (1 + #{200 fixed-seed "
        "value permutations with stat >= observed}) / 201, "
        "random.Random(20261221); nn_corr = Pearson r(v_i, mean of "
        "4 nearest neighbors' values), brute-force O(n^2). "
        "corr_fanout = Pearson r(r_i, log1p(n_loads of the sink's "
        "leaf net))."
    ),
    "node_arrivals": (
        "node_pins.tsv: one row per signal pin of every clk* "
        "instance (inst, port, iotype, DEF net, arrival_max_rise); "
        "arrival resolved via sta::find_instance + get_pins -of + "
        "port_name match (verified on the pinned image: "
        "all_instances does not exist in this OpenSTA); '-' marks "
        "unresolved pins, counted never fatal. node_arrival_levels "
        "groups each cell's worst OUTPUT-pin arrival by BFS level."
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
    leg = analysis_leg(design, engine)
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


def _stage_summary_geometry(design: str, engine: str,
                            geoms: dict) -> dict:
    g = geoms.get((design, engine)) or {}
    c = g.get("counts") or {}
    return {
        "ok": g.get("ok"),
        "reason": g.get("reason"),
        "resolved_nets": c.get("resolved_nets"),
        "measurable_nets": c.get("measurable_nets"),
        "edges": c.get("edges"),
        "sink_points_resolved": c.get("sink_points_resolved"),
    }


def cmd_census() -> int:
    comparison = read_json(COMPARISON_JSON)
    if not isinstance(comparison, dict):
        comparison = build_comparison()
    artifacts = read_json(ARTIFACTS_JSON)
    if not isinstance(artifacts, dict):
        artifacts = {"verdict": "missing", "files": []}
    geoms = geometry_index()

    designs = {}
    for d in DESIGNS:
        blk = (comparison.get("designs") or {}).get(d) or {}
        an = blk.get("analysis") or {}
        meas = blk.get("measurement") or {}
        arr_o = ((an.get("ours") or {}).get("sink_arrivals") or {})
        arr_r = ((an.get("ref") or {}).get("sink_arrivals") or {})
        designs[d] = {
            "comparison": blk.get("comparison"),
            "measurement": meas,
            "stage_summaries": {
                "ours_cts": _stage_summary_ours(d),
                "ref_cts": _stage_summary_ref(d),
                "analysis_ours": _stage_summary_analysis(d, "ours"),
                "analysis_ref": _stage_summary_analysis(d, "ref"),
                "geometry_ours": _stage_summary_geometry(d, "ours",
                                                         geoms),
                "geometry_ref": _stage_summary_geometry(d, "ref",
                                                        geoms),
            },
            "arrival_stats": {
                "ours": arr_o.get("stats"),
                "ref": arr_r.get("stats"),
            },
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
        "probe": "jpeg-cts-variance-probe",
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
        "determinism": comparison.get("determinism"),
        "surface_identity": comparison.get("surface_identity"),
        "reference_recheck": comparison.get("reference_recheck"),
        "tcl_inheritance": comparison.get("tcl_inheritance"),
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
    if cmd == "geometry":
        return cmd_geometry()
    if cmd in ("compare", "comparison"):
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main())
