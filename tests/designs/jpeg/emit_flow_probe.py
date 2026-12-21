#!/usr/bin/env python3
"""End-to-end flow-composition probe for grus-eda on jpeg (sky130).

Measurement only, at 6x the picorv32 scale (61,569 cells): runs the
maximal grus-eda chain — `place --target-density 0.6` on the floorplan
DEF -> `cts` with zero flag overrides on *that* output (consuming the
derived propagated jpeg.cts.sdc) -> container `detailed_placement`
legalization -> `route --guide-out` global-route guides -> OpenROAD
`read_guides` + `detailed_route` — against a pure-OpenROAD reference
chain whose CTS leg is generated deterministically inside the probe
(committed flow_probe_cts_ref.tcl: TritonCTS on jpeg.placed.def ->
`detailed_placement` -> `global_route -congestion_iterations 100` ->
the identical `detailed_route` tail), then scores both routed DEFs on
one identical analysis-only Tcl pair (two clean openroad processes per
leg — placement-estimate parasitics surface + check_placement, then
OpenRCX routed-parasitics surface + census). Every prior probe fed its
stage a reference-tool input; this probe measures composition.
Runtime is measured, never bounded: no harness-imposed timeout.

Unlike the gf180 sibling this probe never regenerates reference
artifacts: every pinned input is hash- and content-checked against the
committed oracle JSONs and a missing/mismatched input is a hard
`artifact_acquisition` block, not a regen trigger. The derived
propagated SDC and the in-probe TritonCTS output are probe products,
not reference artifacts.

Stdlib only. Helpers are reused by import from the committed
gf180mcu emit_*_probe.py modules (all main()-guarded, import
side-effect free) — only path-independent pure functions; helpers
bound to the gf180mcu directory (rel_design/cap_exit/file_stamp and
the grus failure classifier's log resolution) are reimplemented
locally. This module never modifies the gf180 files or any committed
census.

Usage:
    emit_flow_probe.py artifacts
    emit_flow_probe.py chain-pre
    emit_flow_probe.py chain-post
    emit_flow_probe.py compare|comparison
    emit_flow_probe.py census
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

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"
sys.path.insert(0, str(GF180_DIR))

import emit_congestion_probe as congestion
import emit_cts_probe as cts
import emit_cts_quality_probe as quality
import emit_drt_probe as drt
import emit_placement_probe as placement
import emit_reader_probe as reader

RUNS = HERE / "runs"
DP = RUNS / "flow-probe"
ART_DIR = DP / "artifacts"
CHAIN_DIR = DP / "chain-ours"
PLACE_DIR = CHAIN_DIR / "place"
CTS_DIR = CHAIN_DIR / "cts"
DPL_DIR = CHAIN_DIR / "dp"
ROUTE_DIR = CHAIN_DIR / "route"
RO_DIR = DP / "route-ours"
CR_DIR = DP / "chain-ref"
AN_DIR = DP / "analyze"
AN_OURS_DIR = AN_DIR / "ours"
AN_REF_DIR = AN_DIR / "ref"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "flow_probe_census.json"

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
GUIDE_COMMITTED = HERE / "jpeg.guide"
REF_JSON = HERE / "jpeg.reference.json"
FLOORPLAN_DEF = HERE / "jpeg.floorplan.def"
PLACED_DEF = HERE / "jpeg.placed.def"
CTS_REF_TCL = HERE / "flow_probe_cts_ref.tcl"
DERIVED_DIR = DP / "derived"
CTS_SDC = DERIVED_DIR / "jpeg.cts.sdc"

PLACE_DEF = PLACE_DIR / "jpeg.place.def"
PLACE_JSON = PLACE_DIR / "place.json"
PLACE_STDOUT = PLACE_DIR / "place.stdout.log"
PLACE_STDERR = PLACE_DIR / "place.stderr.log"
CTS_DEF_OUT = CTS_DIR / "jpeg.cts.def"
CTS_REPORT = CTS_DIR / "jpeg.cts.report.json"
CTS_JSON = CTS_DIR / "cts.json"
CTS_STDOUT = CTS_DIR / "cts.stdout.log"
CTS_STDERR = CTS_DIR / "cts.stderr.log"
LEGAL_DEF = DPL_DIR / "jpeg.cts.legalized.def"
DP_JSON = DPL_DIR / "dp.json"
HPWL_OURS_JSON = DPL_DIR / "hpwl_ours.json"
HPWL_REF_JSON = DPL_DIR / "hpwl_ref.json"
GUIDE_OUT = ROUTE_DIR / "jpeg.ours.guide"
ROUTE_JSON = ROUTE_DIR / "route.json"
ROUTE_STDOUT = ROUTE_DIR / "route.stdout.log"
ROUTE_STDERR = ROUTE_DIR / "route.stderr.log"

RO_ROUTED_DEF = RO_DIR / "jpeg.drt.ours.def"
RO_STAGED_DEF = RO_DIR / "jpeg.cts.def"
RO_DRC = RO_DIR / "jpeg.drt.ours.drc.rpt"
RO_ANT = RO_DIR / "jpeg.antenna.ours.rpt"
CR_CTS_DEF = CR_DIR / "jpeg.cts.def"
CR_CTS_CENSUS = CR_DIR / "cts_census.txt"
CR_CTS_SCALARS = CR_DIR / "cts_scalars.tcl"
CR_LEGAL_DEF = CR_DIR / "jpeg.cts.legalized.def"
CR_GUIDE = CR_DIR / "jpeg.ref.guide"
CR_ROUTED_DEF = CR_DIR / "jpeg.drt.ref.def"
CR_DRC = CR_DIR / "jpeg.drt.ref.drc.rpt"
CR_ANT = CR_DIR / "jpeg.antenna.ref.rpt"

_ct = os.environ.get("CARGO_TARGET_DIR")
GRUS = Path(os.environ["GRUS_EDA_BIN"]) if os.environ.get("GRUS_EDA_BIN") else (
    (Path(_ct) if _ct else REPO_ROOT / "target") / "release" / "grus-eda"
)
# Imported for reference only — the jpeg emitter applies NO subprocess
# timeout to host grus-eda stages (runtime is measured, not bounded).
PROBE_TIMEOUT_S = placement.PROBE_TIMEOUT_S
TARGET_DENSITY = "0.6"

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
parse_place_metrics = placement.parse_place_metrics
parse_placement_analysis = placement.parse_placement_analysis
logical_argv = placement.logical_argv
parse_cts_stdout = cts.parse_cts_stdout
parse_load_phases = cts.parse_load_phases
parse_report_json = cts.parse_report_json
cts_first_error = cts.cts_first_error
parse_scalars = cts.parse_scalars
parse_census_file = cts.parse_census_file
parse_congestion_stdout = congestion.parse_congestion_stdout
probe_completed = congestion.probe_completed
compare_guides = congestion.compare_guides
code_census = drt.code_census
bucket_excerpts = drt.bucket_excerpts
LOG_CODES = drt.LOG_CODES
resolve_vias = drt.resolve_vias
signal_nets_in_def = drt.signal_nets_in_def
DefParseError = drt.DefParseError
nonblank_lines = drt.nonblank_lines
RE_SKEW_TABLE = cts.RE_SKEW_TABLE
RE_ANALYZE_BEFORE = quality.RE_ANALYZE_BEFORE
RE_ANALYZE_TIME = quality.RE_ANALYZE_TIME
_check_block = quality._check_block
_def_units_or_none = cts._def_units_or_none

NOT_RUN = [
    "production_rust_changes",
    "parameter_or_algorithm_tuning",
    "existing_harness_or_golden_modification "
    "(picorv32 + gf180mcu probes unmodified)",
    "reference_artifact_regeneration "
    "(generate_ref.sh / generate_cts_ref.sh / generate_drt_ref.sh / "
    "generate_guide_ref.sh / generate_guide_ours_spef.sh never invoked)",
    "native_grus_eda_detailed_routing",
    "hold_repair",
    "timing_driven_steps",
    "multi_corner",
    "other_designs (aes/ibex)",
    "multi_pdk",
    "opensta_invocation",
    "pdk_data_or_large_artifact_commits",
    "committing_routed_or_post_cts_def_artifacts",
    "spef_artifact_commits",
    "input_mutation",
    "extra_cli_flags",
    "other_probe_census_subcommands",
    "harness_imposed_timeouts",
]

ANALYZE_STAGES = [
    "read_inputs",
    "parasitics_placement",
    "metrics_placement",
    "check_placement",
    "parasitics_routed",
    "metrics_routed",
    "instance_census",
]
ANALYZE_A_STAGES = [
    "read_inputs", "parasitics_placement", "metrics_placement",
    "check_placement",
]
ANALYZE_B_STAGES = [
    "read_inputs", "parasitics_routed", "metrics_routed",
    "instance_census",
]

BLOCKING_CLASSES = {
    "none",
    "artifact_acquisition",
    "container_handoff",
    "place",
    "cts",
    "detailed_placement",
    "guide",
    "tritoncts",
    "drt_input",
    "drt_run",
    "analysis",
    "output_parse",
}

CHAIN_STAGE_KEYS = ("place", "cts", "detailed_placement", "guide")


# ---------------------------------------------------------------------------
# path-bound helpers — local copies bound to THIS design dir (the gf180
# originals resolve rel_design against tests/designs/gf180mcu).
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


def reexec_block(dirpath: Path) -> dict:
    exit_s = read_text(dirpath / "container_reexec.exit").strip()
    rt_s = read_text(dirpath / "container_reexec.runtime_s").strip()
    log = dirpath / "container_reexec.log"
    runtime = None
    try:
        runtime = float(rt_s) if rt_s else None
    except ValueError:
        pass
    return {
        "ran": bool(exit_s),
        "exit_code": inum(exit_s) if exit_s else None,
        "runtime_s": runtime,
        "log_path": rel_design(log) if log.is_file() else None,
    }


def log_tail(path: Path, lines: int = 5) -> str | None:
    text = read_text(path)
    if not text:
        return None
    tail = [ln for ln in text.splitlines() if ln.strip()][-lines:]
    return "\n".join(tail) if tail else None


def _file_stamp(path: Path):
    if not path or not path.is_file():
        return {"path": rel_design(path) if path else None,
                "bytes": None, "sha256": None}
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def _grus_error_text(grus_leg: dict) -> str:
    """Local copy of emit_cts_probe._grus_error_text — resolves the
    stage record's log paths against THIS design dir."""
    parts = []
    if grus_leg.get("first_error"):
        parts.append(grus_leg["first_error"])
    for rel in ((grus_leg.get("logs") or {}).values()):
        if rel:
            parts.append(read_text(HERE / rel))
    return "\n".join(parts)


def _classify_grus_failure(grus_leg: dict):
    """Local copy of emit_cts_probe._classify_grus_failure with the
    log resolution bound to this design dir; the regex lists and ordering
    are the committed cts probe's, referenced not duplicated."""
    timed_out = bool(grus_leg.get("timed_out"))
    rc = grus_leg.get("exit_code")
    err = _grus_error_text(grus_leg)
    metrics = grus_leg.get("metrics") or {}
    cts_line = (metrics.get("cts_line") or {}).get("parse_status") == "ok"

    if cts_line and rc not in (None, 0):
        return ("grus_def_write",
                f"CTS: summary printed but exit_code={rc}")
    phases = (grus_leg.get("load_phases") or {}).get("phases") or {}
    if phases.get("cts.write.def") is not None and rc not in (None, 0):
        return ("grus_def_write",
                "phase cts.write.def observed with nonzero exit")
    m = cts._first_match(err, cts.LOAD_ERROR_RES)
    if m:
        return ("grus_input_load", cts._excerpt(err, m))
    m = cts._first_match(err, cts.BUFFER_ERROR_RES)
    if m:
        return ("grus_buffer_resolution", cts._excerpt(err, m))
    m = cts._first_match(err, cts.WIRE_ERROR_RES)
    if m:
        return ("grus_wire_layer", cts._excerpt(err, m))
    m = cts._first_match(err, cts.CLOCK_ERROR_RES)
    if m:
        return ("grus_clock_identification", cts._excerpt(err, m))
    m = cts._first_match(err, cts.TREE_ERROR_RES)
    if m:
        return ("grus_tree_construction", cts._excerpt(err, m))
    m = cts._first_match(err, cts.LEGAL_ERROR_RES)
    if m:
        return ("grus_legalization", cts._excerpt(err, m))
    m = cts._first_match(err, cts.WRITE_ERROR_RES)
    if m:
        idx = err.find(m.group(0))
        if "cts:" not in err[max(0, idx - 400):idx]:
            return ("grus_def_write", cts._excerpt(err, m))
    m = cts.CTS_ANY_RE.search(err)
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


# ---------------------------------------------------------------------------
# sky130 via census — the gf180 via_names_meaning assumes MetalN layer
# names; sky130 cut layers are mcon/via/via2/via3/via4 among li1/met1-5.
# ---------------------------------------------------------------------------

SKY130_CUT_LAYERS = {"mcon", "via", "via2", "via3", "via4"}


def via_names_meaning_sky130(tlef_path: Path) -> dict:
    """{via_name: {cut_layer, layers, kind}} from the pinned sky130
    tech LEF. sky130 VIA DEFAULT blocks list the cut layer first and
    VIARULE GENERATE blocks list it last; both are identified by the
    cut-layer name set, never by position or a MetalN prefix."""
    text = read_text(tlef_path)
    meaning = {}
    for m in drt.RE_VIA_BLOCK.finditer(text):
        layers = drt.RE_LAYER_LINE.findall(m.group(2))
        cuts = [l for l in layers if l in SKY130_CUT_LAYERS]
        meaning[m.group(1)] = {
            "cut_layer": cuts[0] if cuts else (layers[0] if layers else None),
            "layers": layers,
            "kind": "VIA",
        }
    for m in drt.RE_VIARULE_BLOCK.finditer(text):
        layers = drt.RE_LAYER_LINE.findall(m.group(2))
        cuts = [l for l in layers if l in SKY130_CUT_LAYERS]
        meaning[m.group(1)] = {
            "cut_layer": cuts[-1] if cuts else (layers[-1] if layers else None),
            "layers": layers,
            "kind": "VIARULE",
        }
    return meaning


def _parse_guide_file(path: Path) -> dict:
    """congestion.parse_guide_file with the path field re-bound to this
    design dir (the gf180 helper resolves rel_design against gf180mcu)."""
    out = congestion.parse_guide_file(path)
    out["path"] = rel_design(path)
    return out


# ---------------------------------------------------------------------------
# routed-DEF metrics — local copy of emit_drt_probe.{parse_path,
# def_metrics} with one grammar extension: sky130 OpenROAD write_def
# emits `NEW <layer> TAPER ( x y ) [<viarule>|( x y )]` (tapered vias
# and tapered wire segments on the clock nets). The gf180 parser lists
# TAPER in PATH_KEYWORDS precisely so it fails loudly there; here the
# token is consumed as a NEW-path attribute — the following point
# groups carry the geometry, so wirelength/via accounting is unchanged
# (a via point still contributes 0 length because NEW resets
# seg_prev). Everything else is verbatim.
# ---------------------------------------------------------------------------


def _parse_path_taper(tokens, net_name: str):
    length_dbu = 0
    via_counts = {}
    last_point = None
    seg_prev = None
    i = 0
    while i < len(tokens):
        tok = tokens[i]
        if tok == ";":
            i += 1
            break
        if tok == "+":
            kw = tokens[i + 1] if i + 1 < len(tokens) else ""
            if kw in ("ROUTED", "COVERED", "FIXED"):
                if i + 2 >= len(tokens):
                    drt._def_fail(
                        f"net {net_name}: +{kw} without layer token")
                i += 3
                if i < len(tokens) and re.fullmatch(r"\d+", tokens[i]):
                    i += 1
                seg_prev = None
                continue
            if kw in ("SHAPE", "MASK"):
                i += 3
                continue
            drt._def_fail(
                f"net {net_name}: unrecognized +{kw} in routed path: "
                f"{' '.join(tokens[max(0, i - 4):i + 8])!r}")
        elif tok == "NEW":
            if i + 1 >= len(tokens):
                drt._def_fail(f"net {net_name}: NEW without layer token")
            i += 2
            if i < len(tokens) and re.fullmatch(r"\d+", tokens[i]):
                i += 1
            seg_prev = None
        elif tok == "TAPER":
            # sky130 OpenROAD write_def emits `NEW <layer> TAPER ...`
            # and `+ ROUTED <layer> TAPER ...` — TAPER is a segment/via
            # attribute carrying no geometry of its own; the following
            # point groups carry it, so skipping the bare token keeps
            # wirelength and via accounting exact.
            i += 1
            continue
        elif tok == "(":
            j = i + 1
            coords = []
            while j < len(tokens) and tokens[j] != ")":
                coords.append(tokens[j])
                j += 1
            if j >= len(tokens) or len(coords) not in (2, 3):
                drt._def_fail(f"net {net_name}: malformed point at token {i}: "
                              f"{' '.join(tokens[i:i + 7])!r}")
            if len(coords) == 3:
                if coords[2] == "*":
                    drt._def_fail(
                        f"net {net_name}: '*' extension coordinate: "
                        f"{' '.join(coords)!r}")
                if int(coords[2]) != 0:
                    drt._def_fail(
                        f"net {net_name}: nonzero wire-extension value "
                        f"{coords[2]!r} (tapered wire is unmeasured grammar)")
            xy = []
            for axis, t in enumerate(coords[:2]):
                if t == "*":
                    if last_point is None:
                        drt._def_fail(
                            f"net {net_name}: '*' coordinate with no "
                            "previous point")
                    xy.append(last_point[axis])
                else:
                    xy.append(int(t))
            pt = (xy[0], xy[1])
            if seg_prev is not None:
                dx, dy = abs(pt[0] - seg_prev[0]), abs(pt[1] - seg_prev[1])
                if dx and dy:
                    drt._def_fail(
                        f"net {net_name}: non-Manhattan segment "
                        f"{seg_prev} -> {pt} in routed path")
                length_dbu += dx + dy
            seg_prev = pt
            last_point = pt
            i = j + 1
        elif tok == "RECT":
            if (i + 6 >= len(tokens) or tokens[i + 1] != "("
                    or tokens[i + 6] != ")"):
                drt._def_fail(
                    f"net {net_name}: malformed RECT at token {i}: "
                    f"{' '.join(tokens[i:i + 8])!r}")
            i += 7
        elif tok in drt.PATH_KEYWORDS or tok == ")":
            drt._def_fail(
                f"net {net_name}: unexpected token {tok!r} in routed path")
        elif re.fullmatch(r"[A-Za-z_][\w.\[\]/:]*", tok):
            via_counts[tok] = via_counts.get(tok, 0) + 1
            i += 1
        else:
            drt._def_fail(
                f"net {net_name}: unrecognized token {tok!r} in routed path")
    return length_dbu, via_counts


def def_metrics_sky130(def_path: Path) -> dict:
    """drt.def_metrics with the TAPER-aware path parser."""
    text = def_path.read_text(errors="replace")
    dbu = drt.def_units(text)
    def_vias = {}
    m = re.search(r"^VIAS \d+ ;(.*?)^END VIAS", text, re.M | re.S)
    if m:
        for vm in re.finditer(r"^\s+- (\S+)\s+\+ VIARULE (\S+)",
                              m.group(1), re.M):
            def_vias[vm.group(1)] = vm.group(2)
    total_dbu = 0
    via_counts = {}
    routed = 0
    nets_total = 0
    for entry in drt.nets_entries(text):
        nets_total += 1
        net = entry.split()[0]
        idx = entry.find("+ ROUTED")
        if idx == -1:
            continue
        routed += 1
        tokens = re.sub(r"([();])", r" \1 ", entry[idx:]).split()
        if tokens[0] != "+" or tokens[1] != "ROUTED":
            drt._def_fail(
                f"net {net}: + ROUTED present but token parse lost it")
        length, vias = _parse_path_taper(tokens, net)
        total_dbu += length
        for name, n in vias.items():
            via_counts[name] = via_counts.get(name, 0) + n
    return {
        "units_dbu": dbu,
        "nets_total": nets_total,
        "nets_routed": routed,
        "wirelength_dbu": total_dbu,
        "wirelength_um": round(total_dbu / dbu, 3),
        "vias_per_name": via_counts,
        "via_count_total": sum(via_counts.values()),
        "def_vias": def_vias,
    }


# ---------------------------------------------------------------------------
# inputs / artifacts — hash-pin + content-check, never regenerate
# ---------------------------------------------------------------------------


def input_specs():
    """The pinned inputs (harness.md): 3 PDK files + stamped OpenRCX
    rules, the committed jpeg.sdc + jpeg.guide (both stamped — the
    guide has NO committed hash oracle, its census is descriptive
    committed_reference on the pre-CTS placed.def state), the oracle
    jpeg.reference.json, the floorplan DEF (direct input), the placed
    DEF (provenance + HPWL oracle cross-check + TritonCTS read_def),
    and the derived propagated jpeg.cts.sdc this phase generates."""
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
        {"group": "committed", "key": "jpeg.sdc",
         "logical_path": logical_path(JPEG_SDC), "host_path": JPEG_SDC,
         "container_path": placement.container_path(JPEG_SDC)},
        {"group": "committed", "key": "jpeg.guide",
         "logical_path": logical_path(GUIDE_COMMITTED),
         "host_path": GUIDE_COMMITTED,
         "container_path": placement.container_path(GUIDE_COMMITTED)},
        {"group": "committed_oracle", "key": "jpeg.reference.json",
         "logical_path": logical_path(REF_JSON), "host_path": REF_JSON,
         "container_path": placement.container_path(REF_JSON)},
        {"group": "direct_input", "key": "jpeg.floorplan.def",
         "logical_path": logical_path(FLOORPLAN_DEF),
         "host_path": FLOORPLAN_DEF,
         "container_path": placement.container_path(FLOORPLAN_DEF)},
        {"group": "provenance_input", "key": "jpeg.placed.def",
         "logical_path": logical_path(PLACED_DEF),
         "host_path": PLACED_DEF,
         "container_path": placement.container_path(PLACED_DEF)},
        {"group": "derived", "key": "jpeg.cts.sdc",
         "logical_path": rel_design(CTS_SDC), "host_path": CTS_SDC,
         "container_path": placement.container_path(CTS_SDC),
         "derived_from": JPEG_SDC},
    ]


def _oracle_json(path: Path) -> dict:
    data = read_json(path)
    return data if isinstance(data, dict) else {}


def _def_counts_actual(path: Path) -> dict | None:
    if not path.is_file():
        return None
    try:
        c = placement.parse_def_counts(path)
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
    no oracle — stamped only. jpeg has no committed guide oracle and
    no committed CTS oracle: the guide is stamped-only (descriptive
    committed_reference) and the reference CTS census is
    reference_measured from the in-probe TritonCTS run."""
    group = spec["group"]
    key = spec["key"]
    path = spec["host_path"]
    if group in ("direct_input", "provenance_input"):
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
        expected, actual, match = content_check(spec)
        path = spec["host_path"]
        present = path.is_file()
        rec = {
            "group": spec["group"],
            "key": spec["key"],
            "logical_path": spec["logical_path"],
            "host_path": str(path),
            "container_path": spec.get("container_path"),
            "present": present,
            "bytes": path.stat().st_size if present else None,
            "sha256": sha256_file(path) if present else None,
            "expected": expected,
            "actual": actual,
            "match": match,
        }
        records.append(rec)
    return records


def artifacts_verdict(records: list) -> str:
    if any(not r["present"] for r in records):
        return "missing"
    if any(r["match"] is False for r in records):
        return "mismatch"
    return "ok"


def _derive_cts_sdc() -> dict:
    """Derive jpeg.cts.sdc = committed jpeg.sdc + the propagated-clock
    line the cts stage requires (same recipe as jpeg.cts.sdc).
    Deterministic probe product under runs/, never committed."""
    DERIVED_DIR.mkdir(parents=True, exist_ok=True)
    src = JPEG_SDC.read_text()
    if "set_propagated_clock" in src:
        text = src if src.endswith("\n") else src + "\n"
    else:
        text = src.rstrip("\n") + "\nset_propagated_clock [get_clocks core_clk]\n"
    tmp = CTS_SDC.with_suffix(".tmp")
    tmp.write_text(text)
    os.replace(tmp, CTS_SDC)
    return {"path": rel_design(CTS_SDC), "bytes": CTS_SDC.stat().st_size,
            "sha256": sha256_file(CTS_SDC),
            "derived_from": rel_design(JPEG_SDC)}


def cmd_artifacts() -> int:
    ART_DIR.mkdir(parents=True, exist_ok=True)
    derived = _derive_cts_sdc()
    records = measure_inputs()
    verdict = artifacts_verdict(records)
    payload = {
        "verdict": verdict,
        "generated_at": iso_now(),
        "derived": derived,
        "files": records,
    }
    tmp = ART_DIR / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    print(verdict)
    return 0


def artifacts_verdict_now() -> str:
    """Read the pinned verdict without re-hashing (shell-side gate)."""
    data = read_json(ARTIFACTS_JSON)
    if not isinstance(data, dict):
        return "missing"
    return str(data.get("verdict") or "missing")


def chain_inputs_reason() -> str | None:
    """Guard for the host chain stages: the artifacts verdict must be
    ok and every pinned input the grus-eda stages consume must still
    exist on disk."""
    if artifacts_verdict_now() != "ok":
        return ("artifacts verdict != ok — run "
                "flow_probe.sh artifacts first")
    consumed = [
        spec for spec in input_specs()
        if spec["group"] in ("pdk", "committed", "direct_input",
                             "derived")
    ]
    missing = [
        spec["logical_path"] for spec in consumed
        if not spec["host_path"].is_file()
    ]
    if missing:
        return f"pinned input files absent: {', '.join(missing[:5])}"
    return None


# ---------------------------------------------------------------------------
# chain-pre — place + cts grus-eda stages (host)
# ---------------------------------------------------------------------------


def _input_stamp(role: str, path: Path):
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


def _input_stamp_public(path: Path):
    st = _input_stamp("def", path)
    st.pop("role", None)
    st.pop("present", None)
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
    if stage == "detailed_placement":
        rec["legalized_def"] = {"present": False, "path": None,
                                "bytes": None, "sha256": None}
        rec["displacement"] = {"parse_status": "unavailable"}
    return rec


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


def _run_grus(args: list, out_log: Path, err_log: Path,
              env_extra: dict | None = None) -> tuple:
    """One captured grus-eda subprocess; returns (rc, out_text,
    err_text, timed_out, runtime_ms). No subprocess timeout: runtime is
    measured, never bounded — a slow detailed route must not be
    misclassified as a failure."""
    env = dict(os.environ)
    if env_extra:
        env.update(env_extra)
    t0 = time.monotonic()
    cp = subprocess.run(args, capture_output=True, env=env)
    rc = cp.returncode
    out_b, err_b = cp.stdout, cp.stderr
    timed_out = False
    runtime_ms = int((time.monotonic() - t0) * 1000)
    out_text = out_b.decode("utf-8", "replace")
    err_text = err_b.decode("utf-8", "replace")
    out_log.write_text(out_text)
    err_log.write_text(err_text)
    return rc, out_text, err_text, timed_out, runtime_ms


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

    # Zero flag overrides — identical flag surface to the committed
    # generate_cts_ours.sh invocation; sky130 defaults live in
    # CtsConfig.
    args = [
        str(GRUS), "cts",
        "--tlef", str(TLEF),
        "--lef", str(LEF),
        "--lib", str(LIB),
        "--def", str(PLACE_DEF),
        "--sdc", str(CTS_SDC),
        "--def-out", str(CTS_DEF_OUT),
        "--report", str(CTS_REPORT),
    ]
    inputs = [
        _input_stamp("def", PLACE_DEF),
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
        cls, evidence = _classify_grus_failure(rec)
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


def cmd_chain_pre() -> int:
    """place -> cts; stops at the first incomplete stage (chain.md)."""
    for d in (PLACE_DIR, CTS_DIR):
        d.mkdir(parents=True, exist_ok=True)
    for p in (PLACE_JSON, CTS_JSON,
              PLACE_STDOUT, PLACE_STDERR,
              CTS_STDOUT, CTS_STDERR,
              PLACE_DEF, CTS_DEF_OUT, CTS_REPORT):
        p.unlink(missing_ok=True)
    build_exit, build = _chain_build()
    if build_exit is None:
        print("chain-pre: cargo_build_missing — run "
              "flow_integration_probe.sh chain-ours first")
    place_rec = _run_place(build)
    _run_cts(place_rec, build)
    return 0


# ---------------------------------------------------------------------------
# chain-ours/dp captures -> dp.json + hpwl sidecars; then the guide stage
# ---------------------------------------------------------------------------


def _dp_block_text(log_text: str) -> str:
    m = re.search(r"DP_BEGIN(.*?)DP_END", log_text, re.S)
    return m.group(1) if m else ""


def _container_to_host(cpath: str) -> Path | None:
    if cpath.startswith("/work/"):
        return REPO_ROOT / cpath[len("/work/"):]
    if cpath.startswith("/pdk/"):
        return PDK_HOST_ROOT / cpath[len("/pdk/"):]
    return Path(cpath) if cpath else None


def _dp_input_def_info() -> dict:
    """The DEF the dpl process actually read — extracted from the
    generated dp_ours.tcl (container path mapped back to host) so the
    cts->dp composition link records the true consumed input."""
    tcl = DPL_DIR / "dp_ours.tcl"
    info = {
        "role": "def",
        "tcl_path": rel_design(tcl) if tcl.is_file() else None,
        "container_path": None,
        "path": None,
        "bytes": None,
        "sha256": None,
        "present": False,
    }
    if not tcl.is_file():
        return info
    m = re.search(r'read_def\s+"([^"]+)"', read_text(tcl))
    if not m:
        return info
    cpath = m.group(1)
    host = _container_to_host(cpath)
    info["container_path"] = cpath
    info["path"] = logical_path(host) if host else cpath
    info["present"] = bool(host and host.is_file())
    if info["present"]:
        info["bytes"] = host.stat().st_size
        info["sha256"] = sha256_file(host)
    return info


def _parse_hpwl_cap(prefix: str, src_def: Path, json_path: Path) -> dict:
    """One HPWL-recompute capture -> a json record. The Tcl prints
    HPWL_DB_U / HPWL_SIGNAL_NETS; dbu->um uses the source DEF's own
    UNITS line."""
    cap = cap_exit(DPL_DIR, prefix)
    log_text = cap["log_text"]
    m_h = re.search(r"^HPWL_DB_U (\d+)\s*$", log_text, re.M)
    m_n = re.search(r"^HPWL_SIGNAL_NETS (\d+)\s*$", log_text, re.M)
    units = _def_units_or_none(src_def) if src_def.is_file() else None
    hpwl_dbu = inum(m_h.group(1)) if m_h else None
    rec = {
        "def": {
            "path": logical_path(src_def),
            "bytes": src_def.stat().st_size if src_def.is_file() else None,
            "sha256": sha256_file(src_def) if src_def.is_file() else None,
            "present": src_def.is_file(),
        },
        "exit_present": cap["exit_present"],
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "command": cap["command"],
        "log_path": cap["log_path"],
        "hpwl_dbu": hpwl_dbu,
        "hpwl_um": (
            round(hpwl_dbu / units, 3)
            if hpwl_dbu is not None and units else None
        ),
        "signal_nets": inum(m_n.group(1)) if m_n else None,
        "def_units_dbu_per_micron": units,
        "parse_status": (
            "ok" if hpwl_dbu is not None
            else "missing" if not cap["exit_present"] else "unparsed"
        ),
    }
    json_path.parent.mkdir(parents=True, exist_ok=True)
    json_path.write_text(json.dumps(rec, indent=2) + "\n")
    return rec


def _parse_dp(build: dict) -> dict:
    """Parse the chain-ours-dp container captures into dp.json and the
    two hpwl sidecars. Degrade-not-fail: missing captures produce a
    ran:false record, never an exception."""
    DPL_DIR.mkdir(parents=True, exist_ok=True)
    skip = read_text(DPL_DIR / "skipped.txt").strip()
    rec = _not_ran_stage("detailed_placement", "not_run", build)
    rec["record_path"] = rel_design(DP_JSON)
    rec["leg"] = "ours"
    rec["stage"] = "detailed_placement"
    rec["input_def"] = None
    rec["legalized_def"] = None
    rec["dpl"] = {"command": None, "exit_code": None, "runtime_s": None,
                  "log_path": None, "exit_present": False}
    rec["dp_markers"] = {"begin": False, "end": False}
    rec["check_placement"] = {
        "violations": None, "violations_parsed": False,
        "failure_lines": 0, "parse_status": "unavailable",
        "tcl_rc": None, "tcl_error": None,
    }
    rec["hpwl"] = {"ours": None, "ref": None}
    rec["hpwl_records"] = {
        "ours": rel_design(HPWL_OURS_JSON),
        "ref": rel_design(HPWL_REF_JSON),
    }

    if skip:
        rec["reason"] = f"skipped: {skip[:200]}"
        DP_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if build.get("status") != "ok":
        rec["reason"] = (
            "cargo_build_missing" if build.get("status") == "missing"
            else "cargo_build_failed"
        )
        DP_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    if not CTS_DEF_OUT.is_file():
        rec["reason"] = "upstream_cts_def_missing"
        DP_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec

    cap = cap_exit(DPL_DIR, "openroad_dpl")
    rec["ran"] = cap["exit_present"]
    if not rec["ran"]:
        rec["reason"] = "record_missing"
        DP_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        return rec
    rec["reason"] = None
    log_text = cap["log_text"]
    rec["dpl"] = {
        "command": cap["command"],
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
        "exit_present": cap["exit_present"],
    }
    rec["dp_markers"] = {
        "begin": "DP_BEGIN" in log_text,
        "end": "DP_END" in log_text,
    }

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
        "violations_parsed": chk.get("violations_parsed"),
        "failure_lines": chk.get("failure_lines"),
        "parse_status": chk.get("parse_status"),
        "tcl_rc": inum(m_rc.group(1)) if m_rc else None,
        "tcl_error": m_err.group(1).strip()[:300] if m_err else None,
    })

    rec["input_def"] = _dp_input_def_info()
    rec["legalized_def"] = _output_stamp(LEGAL_DEF)
    tcl = DPL_DIR / "dp_ours.tcl"
    rec["tcl"] = (
        {"path": rel_design(tcl), "sha256": sha256_file(tcl)}
        if tcl.is_file() else None
    )

    rec["hpwl"]["ours"] = _parse_hpwl_cap(
        "openroad_hpwl_ours", PLACE_DEF, HPWL_OURS_JSON)
    rec["hpwl"]["ref"] = _parse_hpwl_cap(
        "openroad_hpwl_ref", PLACED_DEF, HPWL_REF_JSON)

    rec["completed"] = bool(
        cap["exit_code"] == 0 and rec["dp_markers"]["end"]
        and LEGAL_DEF.is_file()
    )
    DP_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(f"detailed_placement: exit={cap['exit_code']} "
          f"runtime={cap['runtime_s']}s completed={rec['completed']}")
    return rec


def _run_route(dp_rec: dict, build: dict) -> dict:
    """The guide stage — grus-eda route on the legalized post-CTS DEF."""
    ROUTE_DIR.mkdir(parents=True, exist_ok=True)
    GUIDE_OUT.unlink(missing_ok=True)
    rec = _not_ran_stage("guide", "not_run", build)
    rec["record_path"] = rel_design(ROUTE_JSON)
    if not dp_rec.get("completed"):
        rec["reason"] = "upstream_detailed_placement_not_completed"
        rec["first_error"] = (
            f"detailed_placement stage did not complete "
            f"(completed={dp_rec.get('completed')}, "
            f"reason={dp_rec.get('reason')})"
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
        "--def", str(LEGAL_DEF),
        "--guide-out", str(GUIDE_OUT),
    ]
    inputs = [
        _input_stamp("def", LEGAL_DEF),
        _input_stamp("tlef", TLEF),
        _input_stamp("lef", LEF),
    ]
    rec = _stage_rec(
        "guide", logical_argv(args), inputs,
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


def cmd_chain_post() -> int:
    """Parse the chain-ours-dp captures (dp.json + hpwl sidecars),
    then run the guide stage iff detailed_placement completed."""
    for p in (ROUTE_JSON, ROUTE_STDOUT, ROUTE_STDERR, GUIDE_OUT):
        p.unlink(missing_ok=True)
    _be, build = _chain_build()
    dp_rec = _parse_dp(build)
    _run_route(dp_rec, build)
    return 0


# ---------------------------------------------------------------------------
# chain projections for compare/census
# ---------------------------------------------------------------------------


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
    """The ours-chain projection: place -> cts -> detailed_placement ->
    guide, with the sha256 composition links between stages."""
    _be, build = _chain_build()
    stages = {
        "place": _chain_stage_record(PLACE_JSON, "place", build),
        "cts": _chain_stage_record(CTS_JSON, "cts", build),
        "detailed_placement": _chain_stage_record(
            DP_JSON, "detailed_placement", build),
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
    dp_in_def = stages["detailed_placement"].get("input_def") or {}
    dp_out_def = (stages["detailed_placement"].get("legalized_def") or {})
    route_in_def = next(
        (i for i in (stages["guide"].get("inputs") or [])
         if i.get("role") == "def"), {}
    )
    guide = (stages["guide"].get("out_guide") or {})
    hashes = {
        "floorplan_def": _input_stamp_public(FLOORPLAN_DEF),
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
        "dp_input_sha256": dp_in_def.get("sha256"),
        "dp_input_path": dp_in_def.get("path"),
        "dp_input_container_path": dp_in_def.get("container_path"),
        "dp_out_def": {
            "sha256": dp_out_def.get("sha256"),
            "bytes": dp_out_def.get("bytes"),
            "path": dp_out_def.get("path"),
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
            "cts_to_dp": (
                cts_out_def.get("sha256") is not None
                and cts_out_def.get("sha256") == dp_in_def.get("sha256")
            ),
            "dp_to_route": (
                dp_out_def.get("sha256") is not None
                and dp_out_def.get("sha256") == route_in_def.get("sha256")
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


def _parse_cts_scalars(path: Path) -> dict:
    """`set <key> <value>` lines written by flow_probe_cts_ref.tcl to
    cts_scalars.tcl; numeric values typed int/float, anything else kept
    as the raw string."""
    out = {}
    for ln in read_text(path).splitlines():
        m = re.match(r"^set (\w+) (.+?)\s*$", ln)
        if not m:
            continue
        raw = m.group(2)
        try:
            out[m.group(1)] = int(raw)
            continue
        except ValueError:
            pass
        try:
            out[m.group(1)] = float(raw)
        except ValueError:
            out[m.group(1)] = raw
    return out


def _parse_cts_census(path: Path) -> dict:
    """cts_census.txt lines '<inst> <master> <out_fanout>' — one per
    instance TritonCTS inserted. out_fanout counts every ITerm on the
    output net including the driver's, so <= 1 means the output net
    carries no load — the Tcl's dummy-load classifier. tree_buffers
    keeps only masters' non-dummy instances; inserted_by_master is the
    unfiltered per-master census."""
    masters: dict = {}
    dummies: dict = {}
    total = 0
    for ln in read_text(path).splitlines():
        parts = ln.split()
        if len(parts) < 3:
            continue
        total += 1
        master = parts[1]
        masters[master] = masters.get(master, 0) + 1
        try:
            fan = int(parts[2])
        except ValueError:
            fan = None
        if fan is not None and fan <= 1:
            dummies[master] = dummies.get(master, 0) + 1
    tree = {
        m: masters[m] - dummies.get(m, 0)
        for m in masters if masters[m] - dummies.get(m, 0) > 0
    }
    return {
        "total_inserted": total,
        "inserted_by_master": masters,
        "tree_buffers": tree,
        "dummy_loads": dummies,
        "parse_status": (
            "ok" if total else
            ("missing" if not path.is_file() else "empty")
        ),
    }


def chains_ref() -> dict:
    """Reference-chain provenance for jpeg. Unlike picorv32 there is
    no committed post-CTS DEF: TritonCTS is generated in-probe by the
    committed flow_probe_cts_ref.tcl (openroad_cts_ref capture) on the
    pinned jpeg.placed.def, then detailed_placement /
    global_route / detailed_route run in the openroad_drt capture.
    The TritonCTS output hash and runtime are measured, not assumed —
    a TritonCTS failure is a measured finding (first_blocking_class:
    tritoncts), not a probe failure."""
    cts_cap = cap_exit(CR_DIR, "openroad_cts_ref")
    scalars = _parse_cts_scalars(CR_CTS_SCALARS)
    census = _parse_cts_census(CR_CTS_CENSUS)
    cts_def = _file_stamp(CR_CTS_DEF)
    tritoncts = {
        "ran": cts_cap["exit_present"],
        "reason": None if cts_cap["exit_present"] else "record_missing",
        "tcl_path": rel_design(CTS_REF_TCL),
        "tcl_sha256": (sha256_file(CTS_REF_TCL)
                       if CTS_REF_TCL.is_file() else None),
        "command": cts_cap["command"],
        "exit_code": cts_cap["exit_code"],
        "runtime_s": cts_cap["runtime_s"],
        "log_path": cts_cap["log_path"],
        "input_def": _file_stamp(PLACED_DEF),
        "input_sdc": _file_stamp(JPEG_SDC),
        "out_def": cts_def,
        "cts_census": _file_stamp(CR_CTS_CENSUS),
        "cts_scalars": _file_stamp(CR_CTS_SCALARS),
        "scalars": scalars,
        "census_counts": {
            "total_inserted": census.get("total_inserted"),
            "parse_status": census.get("parse_status"),
        },
        "completed": bool(
            cts_cap["exit_present"]
            and cts_cap["exit_code"] == 0
            and CR_CTS_DEF.is_file()
        ),
    }
    return {
        "cts_generation": tritoncts,
        "cts_scalars": scalars,
        "cts_census": census,
        "composition": {
            "input_def": _file_stamp(PLACED_DEF),
            "cts_out_def": cts_def,
            "note": (
                "jpeg.placed.def -> TritonCTS via committed "
                "flow_probe_cts_ref.tcl -> chain-ref/jpeg.cts.def -> "
                "generated chain_ref.tcl (detailed_placement -> "
                "global_route -congestion_iterations 100 -> "
                "detailed_route)"
            ),
        },
        "provenance": (
            "reference chain CTS leg is generated deterministically in "
            "the pinned container by the committed "
            "flow_probe_cts_ref.tcl — reference_measured, no committed "
            "oracle; detailed_placement/global_route/detailed_route "
            "run fresh inside chain-ref's openroad_drt capture"
        ),
    }


# ---------------------------------------------------------------------------
# routing legs — route-ours (read_guides) and chain-ref (DP + GR + DRT)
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
        "def_out_name": "jpeg.drt.ours.def",
        "drc_name": "jpeg.drt.ours.drc.rpt",
        "antenna_name": "jpeg.antenna.ours.rpt",
        "staged_def_name": "jpeg.cts.def",
        "input_def_src": LEGAL_DEF,
        "input_def_role": ("chain-ours detailed_placement legalized DEF "
                           "(byte-copy staged as jpeg.cts.def)"),
        "guide_src": GUIDE_OUT,
        "guide_role": "input",
    },
    "ref": {
        "dir": CR_DIR,
        "drt_variant": "baseline",
        "first_phase": "global_route",
        "stage_order": ["read_inputs", "detailed_placement",
                        "global_route", "detailed_route",
                        "check_antennas", "write_def"],
        "marker_stages": ["global_route", "detailed_route",
                          "check_antennas"],
        "input_markers": ["global_route"],
        "run_markers": ["detailed_route", "check_antennas", "write_def"],
        "tcl_name": "chain_ref.tcl",
        "def_out_name": "jpeg.drt.ref.def",
        "drc_name": "jpeg.drt.ref.drc.rpt",
        "antenna_name": "jpeg.antenna.ref.rpt",
        "staged_def_name": "jpeg.cts.def",
        "input_def_src": CR_CTS_DEF,
        "input_def_role": ("in-probe TritonCTS output jpeg.cts.def — "
                           "written by flow_probe_cts_ref.tcl on "
                           "jpeg.placed.def; consumed directly, no "
                           "byte-copy"),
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
        "guide_produced": None,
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

    # Guide evidence: ours consumes the chain-ours guide (input); ref
    # produces jpeg.ref.guide via global_route -guide_file in the
    # same process — recorded as guide_produced, never guide_input.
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
    if leg == "ref":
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


def file_stamp_public(path: Path):
    """drt.file_stamp re-bound to this design dir."""
    if not path.is_file():
        return None
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def _leg_stage_statuses(cfg: dict, rec: dict) -> dict:
    """Per-stage completion for the completion matrix. Marker stages
    come from DRT-TIME evidence; read_inputs is derived from pre-route
    evidence — the DRT-SURFACE dumps and the bare check_antennas probe
    run after read_lef/read_def/read_sdc, so either proves the inputs
    were read even when the first routing command then fails; the ref
    leg's detailed_placement stage is evidenced by DP_END plus its
    DRT-TIME marker (both emitted only after detailed_placement
    returns); write_def has no marker — completed iff exit 0 and the
    routed DEF stamp exists."""
    out = {}
    if rec.get("skip_reason") or not rec.get("ran"):
        for s in cfg["stage_order"]:
            out[s] = "skipped" if rec.get("skip_reason") else "not_run"
        return out
    phases = set(rec.get("phases_completed") or [])
    times_ms = rec.get("times_ms") or {}
    exit_code = rec.get("exit")
    def_stamp = (rec.get("outputs") or {}).get("routed_def") or {}
    def_ok = bool(def_stamp.get("sha256"))
    inputs_read = ((rec.get("surface_count") or 0) > 0
                   or bool(rec.get("antenna_probe")))
    for s in cfg["stage_order"]:
        if s == "read_inputs":
            out[s] = "completed" if inputs_read else "failed"
        elif s == "detailed_placement":
            done = ("detailed_placement_ms" in times_ms
                    and (rec.get("dp_markers") or {}).get("end"))
            out[s] = "completed" if done else "failed"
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
# guides census — ours output vs ref-produced vs the committed guide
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


def build_guides() -> dict:
    ours_parsed = _parse_guide_file(GUIDE_OUT)
    ref_parsed = _parse_guide_file(CR_GUIDE)
    committed_parsed = _parse_guide_file(GUIDE_COMMITTED)

    committed_summary = _guide_summary(committed_parsed)
    committed_summary["label"] = "committed_reference"
    committed_summary["oracle"] = {
        "source": None,
        "sha256_16": None,
        "size_bytes": None,
        "note": (
            "jpeg has no committed guide hash oracle — jpeg.guide is "
            "a stamped-only pinned input; the committed guide was "
            "produced on the PRE-CTS placed.def, a different design "
            "state than either probe chain; census context only, "
            "never a like-for-like delta"
        ),
    }
    return {
        "ours": _guide_summary(ours_parsed),
        "ref": _guide_summary(ref_parsed),
        "committed_reference": committed_summary,
        "comparison": {
            "ours_vs_ref": compare_guides(ref_parsed, ours_parsed),
            "ours_vs_committed_reference": compare_guides(
                committed_parsed, ours_parsed),
            "ref_vs_committed_reference": compare_guides(
                committed_parsed, ref_parsed),
        },
    }


# ---------------------------------------------------------------------------
# displacement + hpwl sections
# ---------------------------------------------------------------------------


def _dp_record_projection(rec: dict) -> dict:
    """Compact displacement-leg record for comparison.json."""
    if not isinstance(rec, dict):
        return {"ran": False, "parse_status": "missing"}
    disp = rec.get("displacement") or {}
    chk = rec.get("check_placement") or {}
    return {
        "ran": rec.get("ran"),
        "reason": rec.get("reason"),
        "completed": rec.get("completed"),
        "exit_code": (rec.get("dpl") or {}).get("exit_code")
        if isinstance(rec.get("dpl"), dict) else rec.get("exit_code"),
        "runtime_s": (rec.get("dpl") or {}).get("runtime_s")
        if isinstance(rec.get("dpl"), dict) else rec.get("runtime_s"),
        "log_path": (rec.get("dpl") or {}).get("log_path")
        if isinstance(rec.get("dpl"), dict) else rec.get("log_path"),
        "dp_markers": rec.get("dp_markers"),
        "displacement": {
            "total_displacement_um": disp.get("total_displacement_um"),
            "average_displacement_um": disp.get("average_displacement_um"),
            "max_displacement_um": disp.get("max_displacement_um"),
            "original_hpwl_um": disp.get("original_hpwl_um"),
            "legalized_hpwl_um": disp.get("legalized_hpwl_um"),
            "delta_hpwl_percent": disp.get("delta_hpwl_percent"),
            "parse_status": disp.get("parse_status"),
            "log_excerpt": disp.get("log_excerpt"),
        },
        "check_placement": {
            "violations": chk.get("violations"),
            "parse_status": chk.get("parse_status"),
            "tcl_rc": chk.get("tcl_rc"),
            "tcl_error": chk.get("tcl_error"),
        },
        "legalized_def": rec.get("legalized_def"),
        "input_def": rec.get("input_def"),
    }


def _ref_displacement_record() -> dict:
    """The ref leg's displacement census — the DP_BEGIN/DP_END block
    inside chain-ref's single openroad_drt.log."""
    cap = cap_exit(CR_DIR, "openroad_drt")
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
        "legalized_def": _file_stamp(CR_LEGAL_DEF),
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
        and CR_LEGAL_DEF.is_file()
    )
    return rec


def build_displacement() -> dict:
    ours_rec = read_json(DP_JSON)
    ours = _dp_record_projection(
        ours_rec if isinstance(ours_rec, dict) else {})
    ours["stage_record"] = rel_design(DP_JSON)
    ref = _ref_displacement_record()
    return {"ours": ours, "ref": ref}


def build_hpwl() -> dict:
    """HPWL comparison: ours getTermBBox recompute on the place output,
    ref recompute on the committed placed.def, and the committed
    jpeg.reference.json oracle. The place stage's own reported
    HPWL is a different accounting surface — kept separate under
    stage_reported, never merged into the recompute."""
    ours = read_json(HPWL_OURS_JSON)
    ref = read_json(HPWL_REF_JSON)
    ours = ours if isinstance(ours, dict) else {"parse_status": "missing"}
    ref = ref if isinstance(ref, dict) else {"parse_status": "missing"}

    place_rec = read_json(PLACE_JSON)
    place_metrics = ((place_rec or {}).get("metrics") or {}) \
        if isinstance(place_rec, dict) else {}
    leg = place_metrics.get("legalization") or {}
    gp = place_metrics.get("global_placement") or {}
    ours["stage_reported"] = {
        "legalization_final_hpwl_dbu": leg.get("final_hpwl_dbu"),
        "global_placement_final_hpwl_um": gp.get("final_hpwl_um"),
        "note": (
            "place stage self-reported HPWL — a different accounting "
            "surface than the getTermBBox recompute; kept separate"
        ),
    }

    oracle_json = _oracle_json(REF_JSON)
    oracle = {
        "placed_hpwl_dbu": oracle_json.get("placed_hpwl_dbu"),
        "placed_hpwl_um": oracle_json.get("placed_hpwl_um"),
        "source": "jpeg.reference.json",
    }
    ref_dbu = ref.get("hpwl_dbu")
    oracle_dbu = oracle.get("placed_hpwl_dbu")
    match = (
        ref_dbu is not None and oracle_dbu is not None
        and ref_dbu == oracle_dbu
    ) if ref_dbu is not None and oracle_dbu is not None else None
    ours_dbu = ours.get("hpwl_dbu")
    delta = (
        ours_dbu - oracle_dbu
        if ours_dbu is not None and oracle_dbu is not None else None
    )
    pct = (
        round(delta / oracle_dbu * 100.0, 4)
        if delta is not None and oracle_dbu else None
    )
    return {
        "ours": ours,
        "ref_recomputed": ref,
        "reference_oracle": oracle,
        "match": match,
        "ours_vs_oracle": {
            "delta_dbu": delta,
            "delta_percent": pct,
            "note": (
                "ours HPWL is grus-eda's own placement — agreement with "
                "the OpenROAD reference is not expected; the delta is "
                "descriptive"
            ),
        },
    }


# ---------------------------------------------------------------------------
# cts comparison — ours report.json vs jpeg.cts.reference.json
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


def _ref_cts_surface() -> dict:
    """The reference CTS surface — parsed from the in-probe TritonCTS
    artifacts (cts_scalars.tcl + cts_census.txt written by
    flow_probe_cts_ref.tcl). reference_measured: jpeg has no committed
    CTS oracle, so the ref side exists only when the TritonCTS leg
    produced its census; absent artifacts stay null, never fabricated.
    """
    scalars = _parse_cts_scalars(CR_CTS_SCALARS)
    census = _parse_cts_census(CR_CTS_CENSUS)
    clk_hpwl = scalars.get("clock_net_hpwl_dbu")
    return {
        "def_components": scalars.get("def_components"),
        "def_signal_nets": scalars.get("def_signal_nets"),
        "clock_net_count": scalars.get("clock_net_count"),
        "clock_net_hpwl_dbu": clk_hpwl,
        "clock_net_hpwl_um": (
            round(clk_hpwl / 1000.0, 3)
            if isinstance(clk_hpwl, (int, float)) else None),
        "sink_pins": scalars.get("sink_pins"),
        "latency_min_ns": scalars.get("lat_min"),
        "latency_max_ns": scalars.get("lat_max"),
        "skew_setup_ns": scalars.get("wcs_setup"),
        "skew_hold_ns": scalars.get("wcs_hold"),
        "inserted_instances": (
            census.get("total_inserted")
            if census.get("parse_status") == "ok" else None),
        "tree_buffers": census.get("tree_buffers"),
        "dummy_loads": census.get("dummy_loads"),
        # Not measured by flow_probe_cts_ref.tcl — null by construction.
        "clock_subnets": None,
        "tree_depth": None,
        "avg_sink_wirelength_um": None,
    }


def build_cts_comparison() -> dict:
    cts_rec = read_json(CTS_JSON)
    cts_rec = cts_rec if isinstance(cts_rec, dict) else {}
    report = ((cts_rec.get("metrics") or {}).get("report") or {})
    ref = _ref_cts_surface()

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
        elif ref_v is None:
            out["reason"] = (
                "reference_measured_unavailable — the in-probe "
                "TritonCTS leg did not produce this scalar (see "
                "chains.ref.cts_generation)"
            )
        return out

    return {
        "ours_source": rel_design(CTS_REPORT),
        "ref_source": (
            "runs/flow-probe/chain-ref/cts_scalars.tcl + "
            "cts_census.txt — in-probe TritonCTS "
            "(flow_probe_cts_ref.tcl), reference_measured"
        ),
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
        "sinks": field("sinks", ref_key="sink_pins"),
        "tree_depth": field("tree_depth"),
        "avg_sink_wirelength_um": {
            **field("avg_sink_wirelength_um"),
            "basis": {
                "ours": "mean sink-to-leaf-buffer-output Manhattan distance (grus-eda cts report)",
                "ref": "not measured by flow_probe_cts_ref.tcl",
            },
            "note": "different quantity by definition (docs/e5-cts.md §3); the delta is descriptive, not an error metric",
        },
        "clock_net_wirelength_um": {
            **_three_way(
                report.get("clock_net_wirelength_um"),
                ref.get("clock_net_hpwl_um")),
            "basis": {
                "ours": report.get("clock_net_wirelength_basis"),
                "ref": "sum of clock-net bbox HPWL from cts_scalars.tcl (dbu/1000)",
            },
        },
        "clock_net_hpwl_dbu": field("clock_net_hpwl_dbu"),
        "skew_setup_ns": {
            "ours": None, "ref": ref.get("skew_setup_ns"),
            "delta": None,
            "basis": "worst_clock_skew -setup from flow_probe_cts_ref.tcl",
        },
        "skew_hold_ns": {
            "ours": None, "ref": ref.get("skew_hold_ns"),
            "delta": None,
            "basis": "worst_clock_skew -hold from flow_probe_cts_ref.tcl",
        },
        "latency_min_ns": {
            "ours": None, "ref": ref.get("latency_min_ns"),
            "delta": None,
            "basis": ("min arrival_max_rise over register clock pins "
                      "after set_propagated_clock (flow_probe_cts_ref.tcl)"),
        },
        "latency_max_ns": {
            "ours": None, "ref": ref.get("latency_max_ns"),
            "delta": None,
            "basis": ("max arrival_max_rise over register clock pins "
                      "after set_propagated_clock (flow_probe_cts_ref.tcl)"),
        },
        "latency_spread_ps": {
            "ours": None, "ref": ref_latency_spread,
            "delta": None, "reason": _CTS_MISSING_REASON,
        },
        "def_components": field("def_components"),
        "def_signal_nets": field("def_signal_nets"),
        "note": (
            "ours values come from the freshly-run cts.report.json; "
            "ref values are reference_measured from the in-probe "
            "TritonCTS run on jpeg.placed.def — a different input DEF "
            "than grus-eda's place output, so deltas are descriptive. "
            "The ref tree ran on the committed placed.def; the ours "
            "tree ran on the grus place output."
        ),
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
    # DEF-level census is parasitic-independent — identical on both
    # surfaces, recorded inside each per analysis.md's "identical
    # fields" contract.
    def_census = {
        "def_components": scalars.get("def_components"),
        "def_signal_nets": scalars.get("def_signal_nets"),
        "clock_cell_instances": scalars.get("clock_cell_instances"),
        "clock_net_count": scalars.get("clock_net_count"),
        "clock_net_hpwl_dbu": scalars.get("clock_net_hpwl_dbu"),
    }
    return {
        "clock_skew": clock_skew,
        "insertion_latency": latency,
        "wns_tns": wns_tns,
        "def_census": def_census,
    }


def build_analysis_leg(leg: str) -> dict:
    """One analysis leg — emit_cts_quality_probe.build_analysis_leg
    adapted to the dual-parasitic-surface Tcl (analysis.md) with the
    census contract's placement_surface/routed_surface key names."""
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
                    "write_spef <leg>/jpeg.routed.spef; "
                    "read_spef <leg>/jpeg.routed.spef"),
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

    spef = leg_dir / "jpeg.routed.spef"
    rec["parasitics"]["spef"] = (
        {"path": rel_design(spef), "bytes": spef.stat().st_size,
         "sha256": sha256_file(spef)}
        if spef.is_file() else None
    )

    census = parse_census_file(leg_dir / "analysis_census.txt")
    census["clock_cell_instances"] = scalars.get("clock_cell_instances")
    rec["census"] = census

    staged = leg_dir / "jpeg.routed.def"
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
    staged = leg_dir / "jpeg.routed.def"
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
                if "jpeg.routed.def" not in ln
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
            return leg.get("placement_surface") or {}
        return leg.get("routed_surface") or {}

    o_blk, r_blk = leg_block(an_ours), leg_block(an_ref)

    def val(blk, block, field):
        if block == "wns_tns":
            return _wns_field(blk, suffix, field)
        return _surface_value(blk, block, field)

    metrics = {}
    for key, block, field, units in METRIC_KEYS:
        o = val(o_blk, block, field)
        r = val(r_blk, block, field)
        metrics[key] = {
            "ours": o,
            "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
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
        o, r = get(an_ours), get(an_ref)
        metrics[key] = {
            "ours": o, "ref": r,
            "delta": (o - r) if (o is not None and r is not None) else None,
            "delta_units": units,
        }
    return metrics


def build_skew_shift(an_ours: dict, an_ref: dict) -> dict:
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
        "ours": shift(an_ours),
        "ref": shift(an_ref),
        "note": (
            "shift_ns is routed_wcs_setup minus placement_wcs_setup on "
            "the same DEF per chain — isolates the parasitic-surface "
            "delta (estimate_parasitics -placement vs OpenRCX)"
        ),
    }


def _analysis_process_status(leg: dict, proc: str,
                             stages: list) -> str:
    if leg.get("skipped_reason"):
        return "skipped"
    p = (leg.get("processes") or {}).get(proc) or {}
    if not p.get("exit_present"):
        return "not_run"
    stage_ok = all(
        ((leg.get("stages") or {}).get(s) or {}).get("completed")
        for s in stages
    )
    if p.get("exit_code") == 0 and stage_ok:
        return "completed"
    return "failed"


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

    tr = ((chains.get("ref") or {}).get("cts_generation")) or {}
    if tr.get("completed"):
        matrix["chain-ref.tritoncts"] = "completed"
    elif tr.get("ran"):
        matrix["chain-ref.tritoncts"] = "failed"
    else:
        matrix["chain-ref.tritoncts"] = "not_run"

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
        matrix[f"{prefix}.analyze_a"] = _analysis_process_status(
            leg, "analyze_a", ANALYZE_A_STAGES)
        matrix[f"{prefix}.analyze_b"] = _analysis_process_status(
            leg, "analyze_b", ANALYZE_B_STAGES)
    return matrix


def build_runtimes(chains: dict, routing: dict, analysis: dict) -> dict:
    """Flat stage->seconds map for both chains (census.md)."""
    ours_stages = (chains.get("ours") or {}).get("stages") or {}
    out = {"ours": {}, "ref": {}}

    def sec_ms(rec):
        v = (rec or {}).get("runtime_ms")
        return round(v / 1000.0, 3) if v is not None else None

    for key in CHAIN_STAGE_KEYS:
        rec = ours_stages.get(key) or {}
        if key == "detailed_placement":
            out["ours"]["chain-ours.detailed_placement"] = (
                (rec.get("dpl") or {}).get("runtime_s")
                if isinstance(rec.get("dpl"), dict) else None
            )
        else:
            out["ours"][f"chain-ours.{key}"] = sec_ms(rec)

    for leg_key, chain in (("ours", "ours"), ("ref", "ref")):
        leg = (routing.get(leg_key) or {})
        times = leg.get("times") or {}
        prefix = "route-ours" if leg_key == "ours" else "chain-ref"
        for stage in ("global_route", "read_guides", "detailed_route",
                      "check_antennas", "total_route"):
            key = f"{stage}_s"
            if times.get(key) is not None:
                out[chain][f"{prefix}.{stage}"] = times[key]
        out[chain][f"{prefix}.process"] = leg.get("runtime_s")
        if leg_key == "ref":
            tr = ((chains.get("ref") or {}).get("cts_generation")) or {}
            out[chain]["chain-ref.tritoncts"] = tr.get("runtime_s")
            dp_ms = (leg.get("times_ms") or {}).get("detailed_placement_ms")
            if dp_ms is not None:
                out[chain]["chain-ref.detailed_placement"] = round(
                    inum(dp_ms) / 1000.0, 3)

    for leg_key, prefix in (("ours", "analyze.ours"),
                            ("ref", "analyze.ref")):
        leg = (analysis.get(leg_key) or {})
        rt = leg.get("runtimes") or {}
        chain = "ours" if leg_key == "ours" else "ref"
        for proc in ("analyze_a", "analyze_b"):
            out[chain][f"{prefix}.{proc}"] = rt.get(f"{proc}_s")
        out[chain][f"{prefix}.total"] = rt.get("total_s")
    return out


# ---------------------------------------------------------------------------
# first_blocking_class — ordered classifier (census.md)
# ---------------------------------------------------------------------------


def _hit(cls: str, leg, evidence: str) -> dict:
    assert cls in BLOCKING_CLASSES, cls
    return {"class": cls, "leg": leg, "evidence": (evidence or "")[:4000]}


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
    """analysis evidence or None: leg skipped, never ran, a process
    exited nonzero, or a stage marker is missing."""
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
        blk = leg.get(f"{suffix}_surface") or {}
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
    """Ordered classifier — census.md's classes in order (tritoncts
    inserted before drt_input for the in-probe reference CTS leg); the
    first stage where a chain cannot continue wins."""
    comp = comparison if isinstance(comparison, dict) else {}
    chains = comp.get("chains") or {}
    routing = comp.get("routing") or {}
    guides = comp.get("guides") or {}
    displacement = comp.get("displacement") or {}
    hpwl = comp.get("hpwl") or {}
    analysis = comp.get("analysis") or {}
    ours_stages = ((chains.get("ours") or {}).get("stages")) or {}
    an_ours = analysis.get("ours") or {}
    an_ref = analysis.get("ref") or {}
    leg_ours = routing.get("ours") or {}
    leg_ref = routing.get("ref") or {}
    hashes = ((chains.get("ours") or {}).get("composition_hashes")) or {}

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

    # 2. container_handoff — chain-ours-dp, route-ours, chain-ref,
    # analyze in pipeline order.
    for phase, d, leg in (
        ("chain-ours-dp", DPL_DIR, "ours"),
        ("route-ours", RO_DIR, "ours"),
        ("chain-ref", CR_DIR, "ref"),
        ("analyze", AN_DIR, "both"),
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
        if phase == "analyze":
            produced = any(
                (leg_dir / f"openroad_analysis_{s}.exit").is_file()
                or (leg_dir / "skipped.txt").is_file()
                for leg_dir in (AN_OURS_DIR, AN_REF_DIR)
                for s in ("a", "b")
            )
        elif phase == "chain-ours-dp":
            produced = (
                (d / "openroad_dpl.exit").is_file()
                or (d / "skipped.txt").is_file()
            )
        elif phase == "chain-ref":
            produced = (
                (d / "openroad_cts_ref.exit").is_file()
                or (d / "openroad_drt.exit").is_file()
                or (d / "skipped.txt").is_file()
            )
        else:
            produced = ((d / "openroad_drt.exit").is_file()
                        or (d / "skipped.txt").is_file())
        if not produced:
            return _hit(
                "container_handoff", leg,
                f"{phase}_body: container re-exec for {phase} exited 0 "
                f"but produced no openroad capture and no skipped.txt; "
                f"see {rex.get('log_path')}",
            )

    # 3-4. ours chain place/cts + the place->cts composition link.
    for stage, cls in (("place", "place"), ("cts", "cts")):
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
    links = hashes.get("links") or {}
    if links.get("place_to_cts") is False:
        return _hit(
            "cts", "ours",
            "composition: place->cts link broken — cts --def sha256 != "
            f"place out_def sha256 "
            f"(place={str((hashes.get('place_out_def') or {}).get('sha256'))[:16]}… "
            f"cts_in={str(hashes.get('cts_input_sha256'))[:16]}…)",
        )

    # 5. detailed_placement — ours dpl leg, then the ref chain's DP
    # markers (absent + nonzero exit before GR).
    dp_rec = ours_stages.get("detailed_placement") or {}
    if not dp_rec.get("completed"):
        evid = (
            f"stage detailed_placement: ran={dp_rec.get('ran')} "
            f"reason={dp_rec.get('reason')} "
            f"exit_code={(dp_rec.get('dpl') or {}).get('exit_code')} "
            f"dp_markers={dp_rec.get('dp_markers')}"
        )
        return _hit("detailed_placement", "ours",
                    f"chain-ours.detailed_placement: {evid}")
    ref_statuses = leg_ref.get("stage_statuses") or {}
    if (leg_ref.get("ran")
            and ref_statuses.get("read_inputs") == "completed"
            and ref_statuses.get("detailed_placement") != "completed"):
        disp_ref = (displacement.get("ref") or {})
        return _hit(
            "detailed_placement", "ref",
            "chain-ref detailed_placement: DP markers absent/"
            f"incomplete (exit={leg_ref.get('exit')}, "
            f"dp_markers={disp_ref.get('dp_markers')}, "
            f"log={leg_ref.get('log_path')})",
        )
    # cts->dp composition link (both sides produced their DEFs).
    if links.get("cts_to_dp") is False:
        return _hit(
            "detailed_placement", "ours",
            "composition: cts->dp link broken — dp read_def sha256 != "
            f"cts out_def sha256 "
            f"(cts_out={str((hashes.get('cts_out_def') or {}).get('sha256'))[:16]}… "
            f"dp_in={str(hashes.get('dp_input_sha256'))[:16]}…)",
        )

    # 6. guide — ours route --guide-out + the dp->route link.
    guide_rec = ours_stages.get("guide") or {}
    if not guide_rec.get("completed"):
        evid = (
            f"stage guide: ran={guide_rec.get('ran')} "
            f"reason={guide_rec.get('reason')} "
            f"exit_code={guide_rec.get('exit_code')} "
            f"first_error={str(guide_rec.get('first_error'))[:200]}"
        )
        return _hit("guide", "ours", f"chain-ours.guide: {evid}")
    if links.get("dp_to_route") is False:
        return _hit(
            "guide", "ours",
            "composition: dp->route link broken — route --def sha256 != "
            f"legalized.def sha256 "
            f"(dp_out={str((hashes.get('dp_out_def') or {}).get('sha256'))[:16]}… "
            f"route_in={str(hashes.get('route_input_sha256'))[:16]}…)",
        )

    # 6b. tritoncts — the reference chain's CTS leg is generated
    # in-probe; without jpeg.cts.def the openroad_drt leg cannot run.
    tr = ((chains.get("ref") or {}).get("cts_generation")) or {}
    if tr.get("ran") and not tr.get("completed"):
        return _hit(
            "tritoncts", "ref",
            "chain-ref TritonCTS (flow_probe_cts_ref.tcl): "
            f"exit={tr.get('exit_code')} "
            f"runtime_s={tr.get('runtime_s')} "
            f"out_def={((tr.get('out_def') or {}).get('sha256') or 'absent')} "
            f"log={tr.get('log_path')}",
        )
    if not tr.get("ran") and not leg_ref.get("ran") \
            and not (CR_DIR / "skipped.txt").is_file():
        return _hit(
            "tritoncts", "ref",
            "chain-ref: neither openroad_cts_ref nor openroad_drt "
            "capture exists and no skipped.txt — the phase did not "
            "run",
        )

    # 7. drt_input.
    hit = _leg_input_failed(leg_ours, ROUTING_LEGS["ours"])
    if hit:
        return _hit("drt_input", "ours", f"route-ours: {hit}")
    hit = _leg_input_failed(leg_ref, ROUTING_LEGS["ref"])
    if hit:
        return _hit("drt_input", "ref", f"chain-ref: {hit}")

    # 8. drt_run.
    hit = _leg_run_failed(leg_ours, ROUTING_LEGS["ours"])
    if hit:
        return _hit("drt_run", "ours", f"route-ours: {hit}")
    hit = _leg_run_failed(leg_ref, ROUTING_LEGS["ref"])
    if hit:
        return _hit("drt_run", "ref", f"chain-ref: {hit}")

    # 9. analysis.
    hit = _analysis_failed(an_ours)
    if hit:
        return _hit("analysis", "ours", f"analyze.ours: {hit}")
    hit = _analysis_failed(an_ref)
    if hit:
        return _hit("analysis", "ref", f"analyze.ref: {hit}")

    # 10. output_parse — captures exist but a required parse came back
    # empty where the stage claimed success.
    guide_out = ((guides.get("ours") or {}))
    if (guide_rec.get("completed")
            and guide_out.get("parse_status") != "ok"):
        return _hit(
            "output_parse", "ours",
            f"guide parse: guide stage completed but guide census "
            f"parse_status={guide_out.get('parse_status')}",
        )
    for name, leg, disp in (("chain-ours.detailed_placement",
                             dp_rec, displacement.get("ours")),
                            ("chain-ref.detailed_placement",
                             None, displacement.get("ref"))):
        d = (disp or {}).get("displacement") or {}
        completed = (
            dp_rec.get("completed") if leg is not None
            else (disp or {}).get("completed")
        )
        if completed and d.get("parse_status") not in ("ok", "partial"):
            return _hit(
                "output_parse", "ours" if leg is not None else "ref",
                f"displacement parse: {name} completed but Placement "
                f"Analysis parse_status={d.get('parse_status')}",
            )
    for name, leg in (("route-ours", leg_ours), ("chain-ref", leg_ref)):
        sub = leg.get("sub") or {}
        rd = sub.get("routed_def", "")
        if leg.get("ran") and leg.get("exit") == 0 \
                and not str(rd).startswith("ok"):
            return _hit(
                "output_parse", "ours" if name == "route-ours" else "ref",
                f"routed_def: {name} exited 0 but routed DEF unusable: "
                f"sub.routed_def={rd}",
            )
    for name, leg in (("analyze.ours", an_ours), ("analyze.ref", an_ref)):
        oa = leg.get("openroad_analysis") or {}
        if leg.get("ran") and oa.get("exit_code") == 0:
            gaps = _output_parse_gaps(leg)
            if gaps or leg.get("ok") is not True:
                return _hit(
                    "output_parse",
                    "ours" if name == "analyze.ours" else "ref",
                    f"metric_extraction: {name} ran clean but metric "
                    f"extraction failed: "
                    f"{'; '.join(gaps[:6]) or 'ok flag false with no recorded gap'}",
                )
    hpwl_match = hpwl.get("match")
    if hpwl_match is False:
        return _hit(
            "output_parse", "inputs",
            "hpwl recompute != jpeg.reference.json oracle — the "
            "generated placed.def HPWL does not reproduce",
        )

    # 11. none — requires every completion-matrix cell completed.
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
    via_meaning = via_names_meaning_sky130(TLEF)
    routing = build_routing(via_meaning)
    guides = build_guides()
    displacement = build_displacement()
    hpwl = build_hpwl()
    cts_comparison = build_cts_comparison()
    an_ours = build_analysis_leg("ours")
    an_ref = build_analysis_leg("ref")
    analysis = {
        "ours": an_ours,
        "ref": an_ref,
        "tcl_identical_modulo_def_path": tcl_identical_modulo_def_path(),
        "parasitics_commands": {
            "placement": ("set_wire_rc -layer met2; "
                          "estimate_parasitics -placement"),
            "routed": (
                "define_process_corner -ext_model_index 0 X; "
                "extract_parasitics -ext_model_file "
                "<pdk>/sky130A/libs.tech/openlane/"
                "rules.openrcx.sky130A.nom.calibre -lef_res; "
                "write_spef <leg>/jpeg.routed.spef; "
                "read_spef <leg>/jpeg.routed.spef"),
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
    runtimes = build_runtimes(chains, routing, analysis)

    payload = {
        "probe": "jpeg-flow-probe",
        "design": "jpeg",
        "parse_status": "ok",
        "generated_at": iso_now(),
        "inputs": comparison_inputs(),
        "artifacts": artifacts,
        "chains": chains,
        "routing": routing,
        "guides": guides,
        "displacement": displacement,
        "hpwl": hpwl,
        "cts_comparison": cts_comparison,
        "analysis": analysis,
        "comparison": {
            "completion_matrix": completion_matrix,
            "runtimes": runtimes,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "hpwl": hpwl,
            "cts_comparison": cts_comparison,
        },
        "first_blocking": None,  # filled below
        "warnings": [],
        "not_run": list(NOT_RUN),
        "notes": [
            "Symmetric comparison only where both chains produced the "
            "quantity; a missing side is null with its reason, never "
            "a fabricated value.",
            "deltas are ours - ref, signed; no percentages computed "
            "except where noted.",
            "signal_nets denominators differ per chain by construction "
            "(each leg's own post-CTS DEF); cross-leg net deltas are "
            "descriptive, not like-for-like.",
            "the reference chain's CTS leg is generated in-probe by "
            "the committed flow_probe_cts_ref.tcl on jpeg.placed.def "
            "(reference_measured, hash-recorded); only "
            "detailed_placement, global_route and detailed_route are "
            "freshly run after it.",
            "the committed jpeg.guide is a committed_reference on "
            "the pre-CTS placed.def — descriptive context, not a "
            "like-for-like delta; jpeg.guide is a stamped-only input "
            "with no committed hash oracle.",
            "no harness-imposed timeout bounds any stage — runtime "
            "is measured, never bounded; timed_out fields are always "
            "false by construction.",
        ],
    }
    fbc = first_blocking_class(artifacts, payload)
    payload["first_blocking"] = fbc
    payload["warnings"] = build_warnings(
        chains, routing, analysis, payload, guides, displacement,
        hpwl, cts_comparison)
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
        ("chain-ours-dp", DPL_DIR / "openroad.version.txt"),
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
    if rec.get("leg") == "ref":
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


def build_warnings(chains: dict, routing: dict, analysis: dict,
                   comparison: dict, guides: dict, displacement: dict,
                   hpwl: dict, cts_comparison: dict) -> list:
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

    artifacts = comparison.get("artifacts") or {}
    for f in (artifacts.get("files") or []):
        if f.get("match") is False or not f.get("present"):
            add("inputs", f"pinned input bad: {f.get('logical_path')} "
                f"(present={f.get('present')} match={f.get('match')})")

    hashes = ((chains.get("ours") or {}).get("composition_hashes")) or {}
    links = hashes.get("links") or {}
    for link, ok in links.items():
        if ok is False:
            add("composition", f"composition link broken: {link}")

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
        chk = rec.get("check_placement") or {}
        if chk.get("violations") not in (None, 0):
            add(f"chain-ours.{key}",
                f"check_placement violations={chk.get('violations')}")

    # Guide overlap context — gf180's committed band was ~0.949; a
    # different PDK/grid makes this descriptive only.
    gcmp = (guides.get("comparison") or {})
    for name, ov in gcmp.items():
        share = ((ov or {}).get("box_weighted_overlap")
                 or (ov or {}).get("layer_aware_weighted_overlap")
                 or (ov or {}).get("median_share"))
        if share is not None and not (0.5 <= share <= 1.0):
            add("guides", f"{name}: guide overlap {share} far from the "
                "gf180 ~0.949 reference band (context only)")

    # HPWL oracle divergence.
    if (hpwl or {}).get("match") is False:
        add("hpwl", "hpwl recompute != jpeg.reference.json oracle "
            f"(ref_recomputed={((hpwl.get('ref_recomputed') or {}).get('hpwl_dbu'))} "
            f"oracle={((hpwl.get('reference_oracle') or {}).get('placed_hpwl_dbu'))})")

    # Displacement legs that never reached DP.
    for leg_name in ("ours", "ref"):
        d = (displacement.get(leg_name) or {})
        if d.get("ran") and not (d.get("dp_markers") or {}).get("end"):
            add("displacement", f"{leg_name}: DP_END marker absent — "
                "displacement census unavailable")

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
        # Nonzero DRC/antenna counts are measurements, surfaced as
        # warnings — jpeg routes with antenna violations on both legs.
        if leg.get("drc_violations") not in (None, 0):
            add(prefix, f"drc_violations={leg.get('drc_violations')}")
        ant = leg.get("antenna") or {}
        if ant.get("violations") not in (None, 0):
            add(prefix, "antenna violations="
                f"{ant.get('violations')} (net={ant.get('net_violations')} "
                f"pin={ant.get('pin_violations')})")
        # -allow_congestion residual overflow is evidence, not a block.
        times = leg.get("times") or {}
        if leg_key == "ref" and times.get("global_route_s") is not None:
            pass  # overflow lines surface via bucket_excerpts/warning census

    for leg_key, prefix in (("ours", "analyze.ours"),
                            ("ref", "analyze.ref")):
        leg = (analysis.get(leg_key) or {})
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

    for n in ((comparison or {}).get("notes") or []):
        add("compare", n)
    return warns[:30]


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
    displacement = comparison.get("displacement") or {}
    hpwl = comparison.get("hpwl") or {}
    cts_comparison = comparison.get("cts_comparison") or {}
    analysis = comparison.get("analysis") or {}
    comp_inner = comparison.get("comparison") or {}
    metrics = comp_inner.get("metrics") or comparison.get("metrics") or {}
    skew_shift = (comp_inner.get("skew_shift")
                  or comparison.get("skew_shift") or {})
    completion_matrix = (comp_inner.get("completion_matrix")
                         or comparison.get("completion_matrix") or {})
    runtimes = comp_inner.get("runtimes") or {}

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
        "probe": "jpeg-flow-probe",
        "design": "jpeg",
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
        "displacement": displacement,
        "hpwl": hpwl,
        "cts_comparison": cts_comparison,
        "analysis": {
            "ours": _project_analysis_leg(analysis.get("ours")),
            "ref": _project_analysis_leg(analysis.get("ref")),
            "tcl_identical_modulo_def_path": analysis.get(
                "tcl_identical_modulo_def_path"),
            "parasitics_commands": analysis.get("parasitics_commands"),
        },
        "comparison": {
            "completion_matrix": completion_matrix,
            "runtimes": runtimes,
            "metrics": metrics,
            "skew_shift": skew_shift,
            "hpwl": hpwl,
            "cts_comparison": cts_comparison,
        },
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
    if cmd == "chain-pre":
        return cmd_chain_pre()
    if cmd == "chain-post":
        return cmd_chain_post()
    if cmd == "compare" or cmd == "comparison":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
