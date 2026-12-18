#!/usr/bin/env python3
"""Congestion/global-route probe for grus-eda on the gf180mcuD gcd
placement artifacts.

Measurement only: pins the six inputs the congestion probe needs
against the committed scoping census and placement-probe census,
runs the two grus-eda subprocesses (`congestion` and `route`) on the
placement probe's reference placed DEF, parses the OpenROAD
container captures under runs/congestion-probe/, computes the
grid/aggregate/guide/readback comparisons, and writes the compact
committed census. Everything large stays under gitignored
runs/congestion-probe/.

Stdlib only. Small helpers are reused by import from the committed
emit_reader_probe.py and emit_placement_probe.py (same directory);
both modules' main() is guarded so the imports are side-effect free.

Usage:
    emit_congestion_probe.py artifacts [--post-regen]
        [--placement-artifacts-exit N] [--placement-ref-exit N]
    emit_congestion_probe.py probe
    emit_congestion_probe.py compare
    emit_congestion_probe.py census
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

import emit_placement_probe as placement
import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
CP = RUNS / "congestion-probe"
PP = RUNS / "placement-probe"
REF_DIR = CP / "ref"
PROBE_DIR = CP / "probe"
RB_DIR = CP / "readback"
RB_REF_DIR = RB_DIR / "ref"
RB_OURS_DIR = RB_DIR / "ours"
COMPARE_DIR = CP / "compare"
ART_DIR = CP / "artifacts"
ARTIFACTS_JSON = CP / "artifacts.json"
COMPARISON_JSON = COMPARE_DIR / "comparison.json"
OUT_CENSUS = HERE / "congestion_probe_census.json"
PLACEMENT_CENSUS = HERE / "placement_probe_census.json"

IMAGE = placement.IMAGE
PIN = placement.PIN
VARIANT = placement.VARIANT
SCL = placement.SCL
PDK_HOST_ROOT = placement.PDK_HOST_ROOT
VARIANT_DIR = placement.VARIANT_DIR

LEF = placement.LEF
TLEF = placement.TLEF

REF_DEF = PP / "ref" / "gcd.ref.def"
REF_DEF_LOGICAL = "runs/placement-probe/ref/gcd.ref.def"

REF_GUIDE = REF_DIR / "gcd.ref.guide"
REF_USAGE = REF_DIR / "gcd.ref.usage.txt"
OURS_GUIDE = PROBE_DIR / "gcd.ours.guide"
REF_SPEF_NAME = "gcd.ref.guide.spef"
OURS_SPEF_NAME = "gcd.ours.guide.spef"

GRUS = placement.GRUS
PROBE_TIMEOUT_S = 900
LAYER_ADJUST = "0.3"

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

NOT_RUN = [
    "detailed routing",
    "guide-parasitics STA",
    "placement/routed-RC STA",
    "SPEF extraction beyond readback",
    "antenna checks",
    "DRC",
    "CTS",
    "power",
    "IR-drop",
    "multi-corner measurements",
    "picorv32 scaling",
    "production Rust / Cargo.toml / Cargo.lock changes",
    "per-edge congestion vector output or test-only instrumentation",
    "multi-PDK abstraction",
    "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA (not required; GPL source never read)",
    "--gcell-tracks override",
    "-congestion_iterations override",
    "sky130 layer names or non-0.3 adjustment substitution",
]


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    """The six pinned inputs: 3 PDK files, 2 upstream run artifacts, and
    the placement probe's reference placed DEF (the direct routing
    input)."""
    specs = []
    for spec in placement.input_specs():
        group = "pdk" if spec["group"] == "pdk" else "artifact"
        specs.append({**spec, "group": group})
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


def placement_rerun_record(artifacts_exit, ref_exit) -> dict:
    def runtime_s(name):
        s = read_text(ART_DIR / f"{name}.runtime_s").strip()
        try:
            return float(s) if s else None
        except ValueError:
            return None

    return {
        "phases_run": ["artifacts", "ref"],
        "artifacts_exit": artifacts_exit,
        "ref_exit": ref_exit,
        "artifacts_runtime_s": runtime_s("placement_artifacts"),
        "ref_runtime_s": runtime_s("placement_ref"),
        "log_paths": [
            "runs/congestion-probe/artifacts/placement_artifacts.log",
            "runs/congestion-probe/artifacts/placement_ref.log",
        ],
    }


def cmd_artifacts(post_regen: bool, placement_artifacts_exit, placement_ref_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    direct_rec = next(r for r in records if r["group"] == "direct_input")
    prior = read_json(ARTIFACTS_JSON) or {}
    prior_direct = prior.get("direct_routing_input") or {}

    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        if prior_direct.get("first_pass_match"):
            d_decision = "reused"
        elif direct_rec["match"]:
            d_decision = "regenerated"
        else:
            d_decision = "unavailable"
        rerun = placement_rerun_record(placement_artifacts_exit, placement_ref_exit)
        rerun["post_regen_all_match"] = all_match
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        d_decision = "reused" if direct_rec["match"] else "regenerated"
        rerun = (
            None
            if all_match
            else {"phases_run": [], "post_regen_all_match": None}
        )

    direct_payload = {
        "logical_path": direct_rec["logical_path"],
        "decision": d_decision,
        "bytes": direct_rec["bytes"],
        "sha256": direct_rec["sha256"],
        "expected_sha256": direct_rec["expected_sha256"],
        "expected_bytes": direct_rec["expected_bytes"],
        "match": direct_rec["match"],
        "first_pass_match": direct_rec["match"] if not post_regen else prior_direct.get("first_pass_match"),
    }
    if post_regen and "first_pass_match" not in prior_direct:
        direct_payload["first_pass_match"] = False

    payload = {
        "decision": decision,
        "first_pass_all_match": first_pass,
        "generated_at": iso_now(),
        "direct_routing_input": direct_payload,
        "placement_rerun": rerun,
        "files": records,
    }
    CP.mkdir(parents=True, exist_ok=True)
    tmp = CP / "artifacts.json.tmp"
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
# grus-eda congestion / route probes
# ---------------------------------------------------------------------------

# {:.N} formatting can yield nan/inf for absent values, so float fields
# take any non-space token; inum/fnum sanitize to None when needed.
RE_CONG_EST = re.compile(
    r"Congestion Estimation: design=(\S+), grid=(\d+)x(\d+), "
    r"tile_w=(\d+) dbu, tile_h=(\d+) dbu"
)
RE_ROUTING_RES = re.compile(
    r"Routing Resources: total_capacity=(\S+), total_demand=(\S+), "
    r"total_overflow=(\S+)"
)
RE_CONG_METRICS = re.compile(
    r"Congestion Metrics: max_edge_overflow=(\S+), "
    r"top_05pct_overflow=(\S+), overflow_gcells=(\d+)/(\d+)"
)
RE_RUNTIME = re.compile(r"Runtime: load=(\S+)ms, estimation=(\S+)ms")
RE_GUIDE_LINE = re.compile(r"Guide: nets=(\d+) boxes=(\d+) wrote (.+)")
RE_LEF_SKIP = re.compile(r"lef: skipped (\d+) statements")


def parse_congestion_stdout(out_text: str) -> dict:
    """Parsed metrics groups for both `congestion` and `route` — the
    route arm prints the same four summary lines plus `Guide:`."""
    metrics = {}

    m = RE_CONG_EST.search(out_text)
    if m:
        metrics["grid"] = metric_group(
            [
                "design",
                "nx",
                "ny",
                "tile_w_dbu",
                "tile_h_dbu",
                "origin_x_dbu",
                "origin_y_dbu",
            ],
            {
                "design": m.group(1),
                "nx": inum(m.group(2)),
                "ny": inum(m.group(3)),
                "tile_w_dbu": inum(m.group(4)),
                "tile_h_dbu": inum(m.group(5)),
                # The CLI prints no grid origin; the fields stay null and
                # the comparison marks them unavailable.
            },
        )
    else:
        metrics["grid"] = metric_group(
            [
                "design",
                "nx",
                "ny",
                "tile_w_dbu",
                "tile_h_dbu",
                "origin_x_dbu",
                "origin_y_dbu",
            ]
        )

    m = RE_ROUTING_RES.search(out_text)
    if m:
        metrics["totals"] = metric_group(
            ["total_capacity", "total_demand", "total_overflow"],
            {
                "total_capacity": inum(m.group(1)),
                "total_demand": inum(m.group(2)),
                "total_overflow": fnum(m.group(3)),
            },
        )
    else:
        metrics["totals"] = metric_group(
            ["total_capacity", "total_demand", "total_overflow"]
        )

    m = RE_CONG_METRICS.search(out_text)
    if m:
        metrics["congestion_metrics"] = metric_group(
            [
                "max_edge_overflow",
                "top_05pct_overflow",
                "overflow_gcells",
                "grid_cells",
            ],
            {
                "max_edge_overflow": fnum(m.group(1)),
                "top_05pct_overflow": fnum(m.group(2)),
                "overflow_gcells": inum(m.group(3)),
                "grid_cells": inum(m.group(4)),
            },
        )
    else:
        metrics["congestion_metrics"] = metric_group(
            [
                "max_edge_overflow",
                "top_05pct_overflow",
                "overflow_gcells",
                "grid_cells",
            ]
        )

    m = RE_RUNTIME.search(out_text)
    if m:
        metrics["runtime"] = metric_group(
            ["load_ms", "estimation_ms"],
            {"load_ms": fnum(m.group(1)), "estimation_ms": fnum(m.group(2))},
        )
    else:
        metrics["runtime"] = metric_group(["load_ms", "estimation_ms"])

    m = RE_GUIDE_LINE.search(out_text)
    if m:
        metrics["guide"] = metric_group(
            ["nets", "boxes", "wrote"],
            {"nets": inum(m.group(1)), "boxes": inum(m.group(2)), "wrote": m.group(3)},
        )
    else:
        metrics["guide"] = metric_group(["nets", "boxes", "wrote"])

    return metrics


def probe_completed(kind: str, rec: dict) -> bool:
    metrics = rec.get("metrics") or {}
    if rec.get("exit_code") != 0 or rec.get("timed_out"):
        return False
    if kind == "congestion":
        return (
            (metrics.get("grid") or {}).get("parse_status") == "ok"
            and (metrics.get("totals") or {}).get("parse_status") == "ok"
        )
    # route: exit 0 AND guide file present AND Guide: line parsed
    return (
        (rec.get("out_guide") or {}).get("present") is True
        and (metrics.get("guide") or {}).get("parse_status") == "ok"
    )


def run_grus_probe(kind: str, args: list, out_log: Path, err_log: Path) -> dict:
    rec = {
        "ran": True,
        "argv": [
            "grus-eda",
            *[logical_path(Path(a)) if a.startswith("/") else a for a in args[1:]],
        ],
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "stdout_log": rel_design(out_log),
        "stderr_log": rel_design(err_log),
        "record_path": None,
        "completed": False,
        "metrics": {},
        "warnings": [],
        "first_error": None,
        "first_error_stream": None,
        "stderr_excerpt": None,
    }
    t0 = time.monotonic()
    try:
        cp = subprocess.run(args, capture_output=True, timeout=PROBE_TIMEOUT_S)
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
    out_log.write_text(out_text)
    err_log.write_text(err_text)

    rec["metrics"] = parse_congestion_stdout(out_text)
    m = RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["warnings"] = probe_warnings(err_text)
    rec["stderr_excerpt"] = reader.stderr_excerpt(err_text)

    failed = timed_out or rc != 0
    if failed:
        stream, excerpt = first_error_with_stream(err_text, out_text)
        rec["first_error_stream"] = stream
        rec["first_error"] = excerpt or (
            f"probe timed out after {PROBE_TIMEOUT_S}s" if timed_out else None
        )
    return rec


def not_ran_record(kind: str, reason: str) -> dict:
    rec = {
        "ran": False,
        "reason": reason,
        "argv": None,
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "stdout_log": None,
        "stderr_log": None,
        "record_path": None,
        "completed": False,
        "metrics": {},
        "warnings": [],
        "first_error": None,
        "first_error_stream": None,
        "stderr_excerpt": None,
    }
    if kind == "route":
        rec["out_guide"] = {"present": False, "path": None, "bytes": None, "sha256": None}
    return rec


def cmd_probe() -> int:
    PROBE_DIR.mkdir(parents=True, exist_ok=True)
    # A failed run must not leave a stale guide behind for readback or
    # the census to pick up.
    OURS_GUIDE.unlink(missing_ok=True)

    build_exit_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_exit = inum(build_exit_s) if build_exit_s else None

    def guard(kind: str) -> dict | None:
        if build_exit is None:
            return not_ran_record(
                kind,
                "cargo build capture missing — run congestion_probe.sh probe "
                "(it builds target/release/grus-eda first)",
            )
        if build_exit != 0:
            return not_ran_record(
                kind,
                f"cargo build --release -p grus-eda failed with exit {build_exit}; "
                "see runs/congestion-probe/probe/cargo-build.log",
            )
        if not GRUS.is_file():
            return not_ran_record(kind, f"grus-eda binary not found: {GRUS}")
        if not REF_DEF.is_file():
            return not_ran_record(
                kind,
                "reference placed DEF absent — the placement probe did not "
                "produce runs/placement-probe/ref/gcd.ref.def",
            )
        return None

    records = {}
    for kind in ("congestion", "route"):
        blocked = guard(kind)
        if blocked is not None:
            records[kind] = blocked
            continue
        if kind == "congestion":
            args = [
                str(GRUS),
                "congestion",
                "--tlef",
                str(TLEF),
                "--lef",
                str(LEF),
                "--def",
                str(REF_DEF),
                "--layer-adjust",
                LAYER_ADJUST,
                "--heatmap",
            ]
            out_log = PROBE_DIR / "congestion.stdout.log"
            err_log = PROBE_DIR / "congestion.stderr.log"
            json_path = PROBE_DIR / "congestion.json"
        else:
            args = [
                str(GRUS),
                "route",
                "--tlef",
                str(TLEF),
                "--lef",
                str(LEF),
                "--def",
                str(REF_DEF),
                "--guide-out",
                str(OURS_GUIDE),
                "--layer-adjust",
                LAYER_ADJUST,
            ]
            out_log = PROBE_DIR / "route.stdout.log"
            err_log = PROBE_DIR / "route.stderr.log"
            json_path = PROBE_DIR / "route.json"
        rec = run_grus_probe(kind, args, out_log, err_log)
        rec["record_path"] = rel_design(json_path)
        if kind == "route" and OURS_GUIDE.is_file():
            rec["out_guide"] = {
                "present": True,
                "path": rel_design(OURS_GUIDE),
                "bytes": OURS_GUIDE.stat().st_size,
                "sha256": sha256_file(OURS_GUIDE),
            }
        else:
            rec.setdefault(
                "out_guide",
                {"present": False, "path": None, "bytes": None, "sha256": None},
            )
        rec["completed"] = probe_completed(kind, rec)
        json_path.write_text(json.dumps(rec, indent=2) + "\n")
        records[kind] = rec
        print(
            f"{kind}: exit={rec['exit_code']} {rec['runtime_ms']}ms "
            f"completed={rec['completed']}"
        )
    return 0


# ---------------------------------------------------------------------------
# usage dump + reference log parsing
# ---------------------------------------------------------------------------

RE_USAGE_HEADER = re.compile(r"^#\s*(\w+)\s+(-?\d+)\s*$")
RE_USAGE_ROW = re.compile(r"^([HV])\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s*$")


def _zero_group(keys):
    g = {k: None for k in keys}
    g["parse_status"] = "unavailable"
    return g


def parse_usage_dump(path: Path) -> dict:
    """Parse the committed sky130-method per-edge usage dump:
    `# origin_x_dbu N`-style headers then `H|V x y usage capacity`
    rows emitted only where usage > 0 or capacity > 0."""
    out = {
        "path": rel_design(path),
        "parse_status": "missing",
        "bytes": None,
        "sha256": None,
        "grid": _zero_group(
            ["origin_x_dbu", "origin_y_dbu", "tile_dbu", "nx", "ny"]
        ),
        "totals": _zero_group(
            ["capacity", "usage", "overflow", "row_count", "h_rows", "v_rows"]
        ),
        "per_direction": {
            "H": _zero_group(["capacity", "usage", "overflow", "rows"]),
            "V": _zero_group(["capacity", "usage", "overflow", "rows"]),
        },
    }
    if not path.is_file():
        return out
    out["bytes"] = path.stat().st_size
    out["sha256"] = sha256_file(path)
    text = read_text(path)
    if not text.strip():
        out["parse_status"] = "invalid"
        return out

    headers = {}
    rows = []
    bad = None
    for ln, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        if line.startswith("#"):
            m = RE_USAGE_HEADER.match(line)
            if m:
                headers[m.group(1)] = inum(m.group(2))
            else:
                bad = f"line {ln}: malformed header `{line[:80]}`"
                break
            continue
        m = RE_USAGE_ROW.match(line)
        if not m:
            bad = f"line {ln}: unrecognized row `{line[:80]}`"
            break
        rows.append((m.group(1), inum(m.group(2)), inum(m.group(3)), inum(m.group(4)), inum(m.group(5))))

    required = ("origin_x_dbu", "origin_y_dbu", "tile_dbu", "nx", "ny")
    if bad is None and any(headers.get(k) is None for k in required):
        missing = [k for k in required if headers.get(k) is None]
        bad = f"missing headers: {', '.join(missing)}"
    if bad is not None:
        out["parse_status"] = "invalid"
        out["error"] = bad
        return out

    grid = {
        "origin_x_dbu": headers["origin_x_dbu"],
        "origin_y_dbu": headers["origin_y_dbu"],
        "tile_dbu": headers["tile_dbu"],
        "nx": headers["nx"],
        "ny": headers["ny"],
        "parse_status": "ok",
    }
    out["grid"] = grid

    totals = {
        "capacity": 0,
        "usage": 0,
        "overflow": 0,
        "row_count": 0,
        "h_rows": 0,
        "v_rows": 0,
    }
    per = {
        "H": {"capacity": 0, "usage": 0, "overflow": 0, "rows": 0},
        "V": {"capacity": 0, "usage": 0, "overflow": 0, "rows": 0},
    }
    for direction, _x, _y, usage, capacity in rows:
        ov = max(0, usage - capacity)
        totals["capacity"] += capacity
        totals["usage"] += usage
        totals["overflow"] += ov
        totals["row_count"] += 1
        totals["h_rows" if direction == "H" else "v_rows"] += 1
        d = per[direction]
        d["capacity"] += capacity
        d["usage"] += usage
        d["overflow"] += ov
        d["rows"] += 1
    totals["parse_status"] = "ok"
    for d in per.values():
        d["parse_status"] = "ok"
    out["totals"] = totals
    out["per_direction"] = per
    out["parse_status"] = "ok"
    return out


# OpenROAD `global_route -verbose` corroborating lines, keyed by the
# GRT-XXXX message ids this container build prints (verified against
# runs/congestion-probe/ref/openroad_route.log). Each metric carries
# its own parse_status — unavailable when the line is absent. The
# usage dump remains the primary capacity/demand source.
RE_LOG_MIN_LAYER = re.compile(r"GRT-0020\] Min routing layer:\s*(\S+)")
RE_LOG_MAX_LAYER = re.compile(r"GRT-0021\] Max routing layer:\s*(\S+)")
RE_LOG_GLOBAL_ADJ = re.compile(r"GRT-0022\] Global adjustment:\s*([0-9.]+)%")
RE_LOG_GRID_ORIGIN = re.compile(
    r"GRT-0023\] Grid origin:\s*\(\s*(-?\d+)\s*,\s*(-?\d+)\s*\)"
)
RE_LOG_RES_ROW = re.compile(
    r"^\s*(Metal\d+)\s+(Horizontal|Vertical)\s+(\d+)\s+(\d+)\s+([0-9.]+)%\s*$",
    re.M,
)
RE_LOG_WIRELENGTH = re.compile(r"GRT-0018\] Total wirelength:\s*([0-9.]+)\s*um")
RE_LOG_ROUTED_NETS = re.compile(r"GRT-0014\] Routed nets:\s*(\d+)")
RE_LOG_FINAL_TOTAL = re.compile(
    r"^\s*Total\s+(\d+)\s+(\d+)\s+([0-9.]+)%\s+(\d+)\s*/\s*(\d+)\s*/\s*(\d+)\s*$",
    re.M,
)


def parse_reference_log(text: str) -> dict:
    """Corroborating metrics from `global_route -verbose`."""
    metrics = {}

    def put(key, value):
        metrics[key] = {
            "value": value,
            "parse_status": "ok" if value is not None else "unavailable",
        }

    m = RE_LOG_MIN_LAYER.search(text)
    put("min_routing_layer", m.group(1) if m else None)
    m = RE_LOG_MAX_LAYER.search(text)
    put("max_routing_layer", m.group(1) if m else None)
    # GRT-0022 is the *global* adjustment parameter (0% here), not the
    # per-layer set_global_routing_layer_adjustment value — the 0.3 is
    # only visible indirectly through the derated resource column.
    m = RE_LOG_GLOBAL_ADJ.search(text)
    put("global_adjustment_pct", fnum(m.group(1)) if m else None)
    # The per-layer `set_global_routing_layer_adjustment Metal2-Metal5
    # 0.3` value is not echoed anywhere in `global_route -verbose`
    # output on this build — recorded as unavailable rather than
    # inferred; resource_derating below is the observable evidence.
    metrics["layer_adjustment"] = {
        "value": None,
        "parse_status": "unavailable",
        "note": "per-layer adjustment not echoed by this OpenROAD build; "
        "see resource_derating",
    }

    m = RE_LOG_GRID_ORIGIN.search(text)
    put(
        "grid_origin",
        {"x_dbu": inum(m.group(1)), "y_dbu": inum(m.group(2))} if m else None,
    )

    # GRT-0053 routing-resources table: sum Original/Derated across the
    # routing layers — the derating is the observable effect of the
    # 0.3 layer adjustment.
    orig = derated = 0
    res_rows = 0
    for m in RE_LOG_RES_ROW.finditer(text):
        orig += inum(m.group(3))
        derated += inum(m.group(4))
        res_rows += 1
    put(
        "resource_derating",
        {
            "layers": res_rows,
            "original": orig,
            "derated": derated,
            "reduction_pct": (
                round(100.0 * (orig - derated) / orig, 4) if orig else None
            ),
        }
        if res_rows
        else None,
    )

    m = RE_LOG_WIRELENGTH.search(text)
    put("total_wirelength_um", fnum(m.group(1)) if m else None)

    m = RE_LOG_ROUTED_NETS.search(text)
    put("routed_nets", inum(m.group(1)) if m else None)

    # GRT-0096 final congestion report `Total` row:
    # Resource Demand Usage(%) MaxH / MaxV / TotalOverflow
    m = RE_LOG_FINAL_TOTAL.search(text)
    put(
        "final_congestion",
        {
            "resource": inum(m.group(1)),
            "demand": inum(m.group(2)),
            "usage_pct": fnum(m.group(3)),
            "max_h_overflow": inum(m.group(4)),
            "max_v_overflow": inum(m.group(5)),
            "total_overflow": inum(m.group(6)),
        }
        if m
        else None,
    )

    return metrics


# ---------------------------------------------------------------------------
# guide parsing + comparison (mirrors guide.rs test arithmetic)
# ---------------------------------------------------------------------------


def unescape_guide_name(token: str) -> str:
    """Resolve `\\X` -> `X` escapes; both writers escape the same set so
    unescaped keys match across files."""
    out = []
    i = 0
    while i < len(token):
        c = token[i]
        if c == "\\" and i + 1 < len(token):
            out.append(token[i + 1])
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def parse_guide_file(path: Path) -> dict:
    """Parse the P-GR guide format: `name` / `(` / `xlo ylo xhi yhi
    layer` / `)` blocks. Returns nets as (raw_name, key, boxes) where a
    box is (xl, yl, xh, yh, layer)."""
    out = {
        "path": rel_design(path),
        "present": path.is_file(),
        "bytes": None,
        "sha256": None,
        "parse_status": "missing",
        "nets": [],
        "error": None,
    }
    if not path.is_file():
        return out
    out["bytes"] = path.stat().st_size
    out["sha256"] = sha256_file(path)
    text = read_text(path)
    nets = []
    name = None
    boxes = None
    for ln, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line:
            continue
        if name is None:
            if line == "(":
                out["parse_status"] = "invalid"
                out["error"] = f"line {ln}: box group without a net name"
                return out
            name = line
            continue
        if boxes is None:
            if line != "(":
                out["parse_status"] = "invalid"
                out["error"] = f"line {ln}: expected `(` after a net name, got `{line[:80]}`"
                return out
            boxes = []
            continue
        if line == ")":
            nets.append((name, unescape_guide_name(name), boxes))
            name = None
            boxes = None
            continue
        fields = line.split()
        if len(fields) != 5:
            out["parse_status"] = "invalid"
            out["error"] = f"line {ln}: box line must be `xlo ylo xhi yhi layer`"
            return out
        try:
            xl, yl, xh, yh = (int(f) for f in fields[:4])
        except ValueError:
            out["parse_status"] = "invalid"
            out["error"] = f"line {ln}: non-integer box coordinate"
            return out
        boxes.append((xl, yl, xh, yh, fields[4]))
    if name is not None:
        out["parse_status"] = "invalid"
        out["error"] = "truncated file (a net block is missing `)`)"
        return out
    out["nets"] = nets
    out["parse_status"] = "ok"
    return out


def _interior_overlap(a, b) -> bool:
    return a[0] < b[2] and b[0] < a[2] and a[1] < b[3] and b[1] < a[3]


def compare_guides(ref_guide: dict, ours_guide: dict) -> dict:
    """Guide comparison mirroring crates/grus-eda-core/src/congestion/
    guide.rs `guide_metrics`: strict interior overlap, box-weighted and
    layer-aware weighted shares over reference boxes, upper-median
    per-net share, nets <0.70 over all reference nets."""
    ref_nets = ref_guide.get("nets") or []
    ours_nets = ours_guide.get("nets") or []

    def layer_hist(nets):
        hist = {}
        for _raw, _key, boxes in nets:
            for b in boxes:
                hist[b[4]] = hist.get(b[4], 0) + 1
        return {k: hist[k] for k in sorted(hist)}

    base = {
        "possible": False,
        "blocker": None,
        "guides": {
            "reference": {
                "path": ref_guide.get("path"),
                "present": ref_guide.get("present"),
                "parse_status": ref_guide.get("parse_status"),
                "nets": len(ref_nets),
                "boxes": sum(len(b) for _r, _k, b in ref_nets),
                "bytes": ref_guide.get("bytes"),
                "sha256": ref_guide.get("sha256"),
            },
            "ours": {
                "path": ours_guide.get("path"),
                "present": ours_guide.get("present"),
                "parse_status": ours_guide.get("parse_status"),
                "nets": len(ours_nets),
                "boxes": sum(len(b) for _r, _k, b in ours_nets),
                "bytes": ours_guide.get("bytes"),
                "sha256": ours_guide.get("sha256"),
            },
        },
        "ref_boxes": 0,
        "ours_boxes": 0,
        "box_delta": None,
        "box_delta_percent": None,
        "box_weighted_overlap": None,
        "layer_aware_weighted_overlap": None,
        "median_share": None,
        "min_share": None,
        "nets_below_070": None,
        "ref_nets": len(ref_nets),
        "nets_with_shares": 0,
        "missing_nets": None,
        "ours_only_nets": None,
        "over": None,
        "under": None,
        "worst_nets": [],
        "layer_histogram": {"reference": layer_hist(ref_nets), "ours": layer_hist(ours_nets)},
        "e41_weighted_ok": None,
        "e42_box_count_ok": None,
    }

    if ref_guide.get("parse_status") != "ok":
        base["blocker"] = (
            f"reference guide {ref_guide.get('parse_status')} "
            f"({ref_guide.get('path')})"
        )
        return base
    if ours_guide.get("parse_status") != "ok":
        base["blocker"] = (
            f"ours guide {ours_guide.get('parse_status')} "
            f"({ours_guide.get('path')})"
        )
        return base

    ref_total = sum(len(b) for _r, _k, b in ref_nets)
    ours_by_key = {}
    for raw, key, boxes in ours_nets:
        ours_by_key.setdefault(key, []).append(boxes)
    ours_total = sum(len(b) for _r, _k, b in ours_nets)
    if ref_total == 0:
        base["blocker"] = "reference guide has no boxes"
        return base

    ref_keys = set()
    covered_total = 0
    covered_layer_total = 0
    shares = []  # (share, raw_name, ref_count, ours_count)
    missing_nets = 0
    over = 0
    under = 0

    for raw, key, ref_boxes in ref_nets:
        ref_keys.add(key)
        ours_box_lists = ours_by_key.get(key)
        if not ours_box_lists:
            missing_nets += 1
            shares.append((0.0, raw, len(ref_boxes), 0))
            under += 1
            continue
        # Same normalized key should appear once per file; concatenate
        # defensively if a writer ever emits a duplicate block.
        ours_boxes = [b for bl in ours_box_lists for b in bl]
        ours_count = len(ours_boxes)
        covered = 0
        covered_layer = 0
        for rb in ref_boxes:
            rb_rect = rb[:4]
            if any(_interior_overlap(ob[:4], rb_rect) for ob in ours_boxes):
                covered += 1
            if any(
                ob[4] == rb[4] and _interior_overlap(ob[:4], rb_rect)
                for ob in ours_boxes
            ):
                covered_layer += 1
        covered_total += covered
        covered_layer_total += covered_layer
        n_ref = len(ref_boxes)
        share = covered / n_ref if n_ref else 0.0
        shares.append((share, raw, n_ref, ours_count))
        delta = ours_count - n_ref
        if delta > 0:
            over += 1
        elif delta < 0:
            under += 1

    ours_only = sum(
        1 for _r, key, _b in ours_nets if key not in ref_keys
    )
    # Ours-only nets count as `over` per the Rust rel_deltas convention
    # (delta = +|O_n|); matched missing nets already counted `under`.
    over += ours_only

    share_vals = sorted(s for s, _r, _rb, _ob in shares)
    median_share = share_vals[len(share_vals) // 2] if share_vals else None
    min_share = share_vals[0] if share_vals else None
    nets_below = sum(1 for s in share_vals if s < 0.70)
    weighted = covered_total / ref_total
    layer_weighted = covered_layer_total / ref_total
    box_delta = ours_total - ref_total
    box_delta_pct = 100.0 * box_delta / ref_total

    worst = sorted(shares, key=lambda t: (t[0], t[1]))[:10]

    base.update(
        possible=True,
        blocker=None,
        ref_boxes=ref_total,
        ours_boxes=ours_total,
        box_delta=box_delta,
        box_delta_percent=round(box_delta_pct, 4),
        box_weighted_overlap=round(weighted, 6),
        layer_aware_weighted_overlap=round(layer_weighted, 6),
        median_share=median_share,
        min_share=min_share,
        nets_below_070=nets_below,
        nets_with_shares=len(shares),
        missing_nets=missing_nets,
        ours_only_nets=ours_only,
        over=over,
        under=under,
        worst_nets=[
            {"name": raw, "share": s, "ref_boxes": rb, "ours_boxes": ob}
            for s, raw, rb, ob in worst
        ],
        e41_weighted_ok=weighted >= 0.70,
        e42_box_count_ok=abs(box_delta_pct) <= 15.0,
    )
    return base


# ---------------------------------------------------------------------------
# readback leg parsing
# ---------------------------------------------------------------------------

RE_RB_GRT0234 = re.compile(r"GRT-0234")
RE_RB_EST0026 = re.compile(r"EST-0026")
RE_RB_GRT0008 = re.compile(r"GRT-0008")
RE_RB_ERROR = re.compile(r"\[(?:ERROR|FATAL)")
RE_RB_WARNING = re.compile(r"\[WARNING")


def parse_readback_leg(dirpath: Path, spef_name: str) -> dict:
    """One readback leg: openroad_readback.* captures + leg SPEF +
    warning-code counts from the log."""
    out = {
        "ran": False,
        "skip_reason": None,
        "command": None,
        "tcl_path": rel_design(dirpath / "readback.tcl"),
        "exit_code": None,
        "runtime_s": None,
        "log_path": None,
        "spef": {"present": False, "path": None, "bytes": None, "sha256": None},
        "warnings": {
            "grt_0234": None,
            "est_0026": None,
            "grt_0008": None,
            "error_lines": None,
            "other_errors": None,
            "warning_lines": None,
        },
        "estimate_completed": None,
        "parse_status": "unavailable",
    }
    skip = read_text(dirpath / "skipped.txt").strip()
    cap = cap_exit(dirpath, "openroad_readback")
    out["ran"] = cap["exit_present"]
    out["command"] = cap["command"]
    out["exit_code"] = cap["exit_code"]
    out["runtime_s"] = cap["runtime_s"]
    out["log_path"] = cap["log_path"]
    if not cap["exit_present"]:
        if skip:
            out["skip_reason"] = skip
        return out

    log_text = cap["log_text"]
    grt0234 = sum(1 for ln in log_text.splitlines() if RE_RB_GRT0234.search(ln))
    est0026 = sum(1 for ln in log_text.splitlines() if RE_RB_EST0026.search(ln))
    grt0008 = sum(1 for ln in log_text.splitlines() if RE_RB_GRT0008.search(ln))
    error_lines = sum(1 for ln in log_text.splitlines() if RE_RB_ERROR.search(ln))
    warning_lines = sum(1 for ln in log_text.splitlines() if RE_RB_WARNING.search(ln))
    out["warnings"] = {
        "grt_0234": grt0234,
        "est_0026": est0026,
        "grt_0008": grt0008,
        "error_lines": error_lines,
        # GRT-0234 is reported at error severity but is the counted
        # unknown-net category, not "other".
        "other_errors": max(0, error_lines - grt0234),
        "warning_lines": warning_lines,
    }
    out["parse_status"] = "ok"

    spef = dirpath / spef_name
    if spef.is_file():
        out["spef"] = {
            "present": True,
            "path": rel_design(spef),
            "bytes": spef.stat().st_size,
            "sha256": sha256_file(spef),
        }
    out["estimate_completed"] = bool(
        cap["exit_code"] == 0
        and out["spef"]["present"]
        and (out["spef"]["bytes"] or 0) > 0
    )
    return out


def _rb_compact(leg: dict) -> dict:
    w = leg.get("warnings") or {}
    spef = leg.get("spef") or {}
    return {
        "exit_code": leg.get("exit_code"),
        "runtime_s": leg.get("runtime_s"),
        "grt_0234": w.get("grt_0234"),
        "est_0026": w.get("est_0026"),
        "grt_0008": w.get("grt_0008"),
        "error_lines": w.get("error_lines"),
        "other_errors": w.get("other_errors"),
        "warning_lines": w.get("warning_lines"),
        "spef_present": spef.get("present"),
        "spef_bytes": spef.get("bytes"),
        "spef_sha256": spef.get("sha256"),
        "estimate_completed": leg.get("estimate_completed"),
        "parse_status": leg.get("parse_status"),
        "skip_reason": leg.get("skip_reason"),
    }


def build_readback_comparison(ref_leg: dict, ours_leg: dict) -> dict:
    out = {
        "possible": False,
        "blocker": None,
        "reference": _rb_compact(ref_leg),
        "ours": _rb_compact(ours_leg),
        "deltas": {"grt_0234": None, "est_0026": None, "other_errors": None},
    }
    if not ref_leg.get("ran") and not ours_leg.get("ran"):
        out["blocker"] = "both readback legs absent (skipped or never ran)"
        return out
    out["possible"] = True
    if ref_leg.get("ran") and ours_leg.get("ran"):
        for k in out["deltas"]:
            rv = (ref_leg.get("warnings") or {}).get(k)
            ov = (ours_leg.get("warnings") or {}).get(k)
            if rv is not None and ov is not None:
                out["deltas"][k] = ov - rv
    return out


# ---------------------------------------------------------------------------
# grid / aggregate comparison
# ---------------------------------------------------------------------------


def _field_cmp(ref_val, ours_val):
    if ref_val is None and ours_val is None:
        return {"reference": None, "ours": None, "status": "impossible"}
    if ref_val is None or ours_val is None:
        return {
            "reference": ref_val,
            "ours": ours_val,
            "status": "unavailable",
        }
    return {
        "reference": ref_val,
        "ours": ours_val,
        "status": "equal" if ref_val == ours_val else "mismatch",
    }


def build_grid_comparison(usage: dict, congestion_rec: dict) -> dict:
    cong_metrics = (congestion_rec or {}).get("metrics") or {}
    ours_grid = cong_metrics.get("grid") or {}
    ref_grid = (usage or {}).get("grid") or {}
    ours_parsed = ours_grid.get("parse_status") == "ok"
    ref_parsed = (usage or {}).get("parse_status") == "ok"

    out = {
        "possible": False,
        "blocker": None,
        "fields": {},
        "all_available_fields_equal": None,
        "grid_geometry_match": None,
        "meaningfulness": None,
    }
    if not ref_parsed:
        out["blocker"] = (
            f"usage dump parse_status={(usage or {}).get('parse_status')}"
        )
        return out
    if not ours_parsed:
        out["blocker"] = (
            "ours congestion grid line missing/unparsable "
            f"(parse_status={ours_grid.get('parse_status')})"
        )
        return out

    tile = ref_grid.get("tile_dbu")
    fields = {
        "origin_x_dbu": _field_cmp(ref_grid.get("origin_x_dbu"), ours_grid.get("origin_x_dbu")),
        "origin_y_dbu": _field_cmp(ref_grid.get("origin_y_dbu"), ours_grid.get("origin_y_dbu")),
        "tile_width_dbu": _field_cmp(tile, ours_grid.get("tile_w_dbu")),
        "tile_height_dbu": _field_cmp(tile, ours_grid.get("tile_h_dbu")),
        "nx": _field_cmp(ref_grid.get("nx"), ours_grid.get("nx")),
        "ny": _field_cmp(ref_grid.get("ny"), ours_grid.get("ny")),
    }
    out["fields"] = fields
    available = [f for f in fields.values() if f["status"] in ("equal", "mismatch")]
    all_eq = all(f["status"] == "equal" for f in available)
    origins_eq = (
        fields["origin_x_dbu"]["status"] == "equal"
        and fields["origin_y_dbu"]["status"] == "equal"
    )
    out["all_available_fields_equal"] = all_eq
    # Exact grid equality needs both origins; ours never prints them, so
    # this stays False in practice — all_available_fields_equal keeps
    # the tile/nx/ny verdict visible.
    out["grid_geometry_match"] = bool(all_eq and origins_eq)
    if all_eq:
        out["meaningfulness"] = (
            "all grid fields available on both sides are equal; ours grid "
            "origin is not printed by the CLI so exact grid equality is "
            "not confirmable"
        )
    else:
        out["meaningfulness"] = (
            "grid geometry mismatch: per-edge populations differ and "
            "aggregate capacity/demand gaps conflate grid geometry "
            "with routing demand"
        )
    out["possible"] = True
    return out


def _agg_metric(name, ref_val, ours_val):
    out = {
        "reference": ref_val,
        "ours": ours_val,
        "diff": None,
        "diff_percent": None,
        "abs_percent": None,
        "status": "impossible",
    }
    if ref_val is None or ours_val is None:
        return out
    diff = ours_val - ref_val
    out["diff"] = diff
    if ref_val == 0:
        out["status"] = "undefined_zero_reference"
    else:
        pct = 100.0 * diff / ref_val
        out["diff_percent"] = round(pct, 4)
        out["abs_percent"] = round(abs(pct), 4)
        out["status"] = "ok"
    return out


def build_aggregate_comparison(usage: dict, congestion_rec: dict, grid_cmp: dict) -> dict:
    ref_totals = (usage or {}).get("totals") or {}
    ours_metrics = (congestion_rec or {}).get("metrics") or {}
    ours_totals = ours_metrics.get("totals") or {}
    ours_ok = ours_totals.get("parse_status") == "ok"
    ref_ok = (usage or {}).get("parse_status") == "ok"

    blockers = []
    if not ref_ok:
        blockers.append(
            f"usage dump parse_status={(usage or {}).get('parse_status')}"
        )
    if not ours_ok:
        blockers.append(
            "ours congestion totals missing/unparsable "
            f"(parse_status={ours_totals.get('parse_status')})"
        )

    capacity = _agg_metric(
        "capacity", ref_totals.get("capacity"), ours_totals.get("total_capacity")
    )
    demand = _agg_metric(
        "demand", ref_totals.get("usage"), ours_totals.get("total_demand")
    )
    overflow = _agg_metric(
        "overflow", ref_totals.get("overflow"), ours_totals.get("total_overflow")
    )

    # Demand/capacity mapping note (comparison.md): ours total_demand is
    # the usage-dump `usage` counterpart; ours total_capacity is the
    # derated (0.3) capacity counterpart of the dump `capacity` column.
    # Both sides cover Metal2-Metal5 only.
    out = {
        "possible": not blockers,
        "blocker": "; ".join(blockers) if blockers else None,
        "capacity": capacity,
        "demand": demand,
        "overflow": overflow,
        "grid_note": {
            "all_available_fields_equal": (grid_cmp or {}).get(
                "all_available_fields_equal"
            ),
            "grid_geometry_match": (grid_cmp or {}).get("grid_geometry_match"),
            "meaningfulness": (grid_cmp or {}).get("meaningfulness"),
        },
    }
    return out


# ---------------------------------------------------------------------------
# compare
# ---------------------------------------------------------------------------


def cmd_compare() -> int:
    COMPARE_DIR.mkdir(parents=True, exist_ok=True)

    usage = parse_usage_dump(REF_USAGE)
    route_log_text = read_text(REF_DIR / "openroad_route.log")
    reference_log = (
        {"parse_status": "ok", "metrics": parse_reference_log(route_log_text)}
        if route_log_text
        else {"parse_status": "unavailable", "metrics": {}}
    )

    cong_rec = read_json(PROBE_DIR / "congestion.json")
    route_rec = read_json(PROBE_DIR / "route.json")

    def ours_projection(rec, kind):
        if not isinstance(rec, dict):
            return {
                "ran": False,
                "reason": f"{kind}.json missing — the probe phase did not run",
                "exit_code": None,
                "completed": False,
                "metrics": {},
            }
        metrics = rec.get("metrics") or {}
        guide_metrics = metrics.get("guide") or {}
        out_guide = rec.get("out_guide") or {}
        out = {
            "ran": rec.get("ran"),
            "reason": rec.get("reason"),
            "exit_code": rec.get("exit_code"),
            "runtime_ms": rec.get("runtime_ms"),
            "completed": rec.get("completed"),
            "metrics": metrics,
        }
        if kind == "route":
            out.update(
                {
                    "guide_nets": guide_metrics.get("nets"),
                    "guide_boxes": guide_metrics.get("boxes"),
                    "guide_path": out_guide.get("path"),
                    "guide_sha256": out_guide.get("sha256"),
                    "out_guide": out_guide,
                }
            )
        return out

    ref_guide = parse_guide_file(REF_GUIDE)
    ours_guide = parse_guide_file(OURS_GUIDE)
    guide_cmp = compare_guides(ref_guide, ours_guide)

    rb_ref = parse_readback_leg(RB_REF_DIR, REF_SPEF_NAME)
    rb_ours = parse_readback_leg(RB_OURS_DIR, OURS_SPEF_NAME)
    rb_cmp = build_readback_comparison(rb_ref, rb_ours)

    grid_cmp = build_grid_comparison(usage, cong_rec)
    agg_cmp = build_aggregate_comparison(usage, cong_rec, grid_cmp)

    payload = {
        "generated_at": iso_now(),
        "usage_dump": usage,
        "reference_log": reference_log,
        "ours_congestion": ours_projection(cong_rec, "congestion"),
        "ours_route": ours_projection(route_rec, "route"),
        "grid_comparison": grid_cmp,
        "aggregate_comparison": agg_cmp,
        "guide_comparison": guide_cmp,
        "readback_comparison": rb_cmp,
        # Demand/capacity mapping note (comparison.md): ours
        # total_demand is the OpenROAD usage-dump `usage` column's
        # counterpart (per-edge routing demand summed over H+V edges);
        # ours total_capacity is the derated (0.3) capacity counterpart
        # of the dump `capacity` column. Both sides cover Metal2-Metal5
        # only: OpenROAD via `set_routing_layers -signal Metal2-Metal5`,
        # grus-eda because GCellGrid::build skips routing_layers[0]
        # (Metal1 — gf180 has no li1).
        "notes": (
            "ours total_demand is the OpenROAD usage-dump `usage` "
            "counterpart (per-edge routing demand summed over H+V edges); "
            "ours total_capacity is the derated (0.3) capacity counterpart "
            "of the dump `capacity` column. Both sides cover Metal2-Metal5 "
            "only: OpenROAD via `set_routing_layers -signal Metal2-Metal5`, "
            "grus-eda because GCellGrid::build skips routing_layers[0] "
            "(Metal1 — gf180 has no li1)."
        ),
    }
    tmp = COMPARE_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    return 0


# ---------------------------------------------------------------------------
# census section builders
# ---------------------------------------------------------------------------


def build_reference() -> dict:
    cap = cap_exit(REF_DIR, "openroad_route")
    version_file = REF_DIR / "openroad.version.txt"
    openroad_version = None
    if version_file.is_file():
        lines = read_text(version_file).splitlines()
        openroad_version = lines[0].strip() if lines else None

    usage = parse_usage_dump(REF_USAGE)
    guide = parse_guide_file(REF_GUIDE)
    log_metrics = parse_reference_log(read_text(REF_DIR / "openroad_route.log"))

    return {
        "ran": cap["exit_present"],
        "command": cap["command"],
        "tcl_path": "runs/congestion-probe/ref/make_route.tcl",
        "exit_code": cap["exit_code"],
        "runtime_s": cap["runtime_s"],
        "log_path": cap["log_path"],
        "version_path": (
            rel_design(version_file) if version_file.is_file() else None
        ),
        "openroad_version": openroad_version,
        "guide": {
            "path": rel_design(REF_GUIDE),
            "bytes": guide.get("bytes"),
            "sha256": guide.get("sha256"),
            "parse_status": guide.get("parse_status"),
        },
        "usage_dump": usage,
        "log_metrics": log_metrics,
        "container_reexec": reexec_block(REF_DIR),
    }


def build_grus_eda() -> dict:
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_log = PROBE_DIR / "cargo-build.log"
    build = {
        "exit_code": inum(be_s) if be_s else None,
        "log_path": rel_design(build_log) if build_log.is_file() else None,
    }

    def leg(json_path: Path, default_reason: str):
        rec = read_json(json_path)
        if isinstance(rec, dict):
            out = dict(rec)
        else:
            out = not_ran_record(
                json_path.stem, f"{json_path.name} missing — {default_reason}"
            )
        out.setdefault("record_path", rel_design(json_path))
        return out

    return {
        "build": build,
        "congestion": leg(
            PROBE_DIR / "congestion.json",
            "the probe phase did not run",
        ),
        "route": leg(
            PROBE_DIR / "route.json",
            "the probe phase did not run",
        ),
    }


def build_readback() -> dict:
    return {
        "ref": parse_readback_leg(RB_REF_DIR, REF_SPEF_NAME),
        "ours": parse_readback_leg(RB_OURS_DIR, OURS_SPEF_NAME),
        "container_reexec": reexec_block(RB_DIR),
    }


def build_comparison() -> dict:
    comp = read_json(COMPARISON_JSON)
    if not isinstance(comp, dict):
        return {
            "path": rel_design(COMPARISON_JSON),
            "parse_status": "missing",
            "grid_comparison": None,
            "aggregate_comparison": None,
            "guide_comparison": None,
            "readback_comparison": None,
        }
    return {
        "path": rel_design(COMPARISON_JSON),
        "parse_status": "ok",
        "grid_comparison": comp.get("grid_comparison"),
        "aggregate_comparison": comp.get("aggregate_comparison"),
        "guide_comparison": comp.get("guide_comparison"),
        "readback_comparison": comp.get("readback_comparison"),
    }


def input_file_records(artifacts: dict) -> list:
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
        }
        for f in (artifacts.get("files") or [])
    ]


# ---------------------------------------------------------------------------
# first blocking class (deterministic pipeline order — census.md)
# ---------------------------------------------------------------------------


def _has_summary(kind: str) -> bool:
    out = read_text(PROBE_DIR / f"{kind}.stdout.log")
    return "Congestion Estimation:" in out


def first_blocking_class(
    artifacts: dict, grus: dict, readback: dict, comparison: dict,
) -> dict:
    def res(cls, side, stage, basis):
        return {"class": cls, "side": side, "stage": stage, "basis": basis}

    cong = (grus or {}).get("congestion") or {}
    route = (grus or {}).get("route") or {}

    # 1. environment / artifact acquisition
    files = (artifacts or {}).get("files") or []
    decision = (artifacts or {}).get("decision")
    if not files or decision is None:
        return res(
            "environment_or_artifact_acquisition", "ours", "artifacts",
            "artifacts.json missing — the artifacts phase did not run",
        )
    missing = [f for f in files if f.get("present") is False]
    mismatched = [
        f for f in files
        if f.get("present") is True and f.get("match") is False
    ]
    if missing or mismatched or decision == "mismatch":
        names = ", ".join(f["logical_path"] for f in missing + mismatched)
        basis = (
            f"pinned inputs missing/mismatched in artifacts.json: {names}"
            if names
            else "pinned inputs mismatch the committed censuses after regeneration"
        )
        return res("environment_or_artifact_acquisition", "ours", "artifacts", basis)
    if not VARIANT_DIR.is_dir():
        return res(
            "environment_or_artifact_acquisition", "ours", "artifacts",
            f"PDK variant dir absent: {VARIANT_DIR}",
        )
    ref_skip = read_text(REF_DIR / "skipped.txt").strip()
    if ref_skip:
        return res(
            "environment_or_artifact_acquisition", "ours", "artifacts",
            f"ref container reported missing inputs: {ref_skip[:200]}",
        )
    for leg_dir, leg_name in ((RB_REF_DIR, "readback/ref"), (RB_OURS_DIR, "readback/ours")):
        skip = read_text(leg_dir / "skipped.txt").strip()
        if skip and ".guide" not in skip:
            return res(
                "environment_or_artifact_acquisition", "ours", "artifacts",
                f"{leg_name} container reported missing inputs: {skip[:200]}",
            )
    for d, name in ((REF_DIR, "ref"), (RB_DIR, "readback")):
        rc_info = reexec_block(d)
        if rc_info.get("ran") and rc_info.get("exit_code") not in (None, 0):
            return res(
                "environment_or_artifact_acquisition", "ours",
                f"{name}_container_reexec",
                f"container re-exec for {name} failed (exit {rc_info.get('exit_code')}); "
                f"see {rel_design(d / 'container_reexec.log')}",
            )
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    be = inum(be_s) if be_s else None
    if be is None:
        return res(
            "environment_or_artifact_acquisition", "ours", "probe_build",
            "cargo build capture missing — the probe phase did not run",
        )
    if be != 0:
        return res(
            "environment_or_artifact_acquisition", "ours", "probe_build",
            f"cargo build --release -p grus-eda failed (exit {be})",
        )
    if not GRUS.is_file():
        return res(
            "environment_or_artifact_acquisition", "ours", "probe_build",
            f"grus-eda release binary not found: {GRUS}",
        )

    # 2. reference generation
    ref_cap = cap_exit(REF_DIR, "openroad_route")
    if ref_cap["exit_present"] and ref_cap["exit_code"] != 0:
        return res(
            "reference_generation", "reference", "ref",
            f"openroad_route exit={ref_cap['exit_code']}; "
            f"see {rel_design(REF_DIR / 'openroad_route.log')}",
        )
    if not ref_cap["exit_present"] and not ref_skip:
        return res(
            "reference_generation", "reference", "ref",
            "ref phase produced no openroad_route capture and no skipped.txt",
        )
    if not REF_GUIDE.is_file() and ref_cap["exit_present"]:
        return res(
            "reference_generation", "reference", "ref",
            "openroad_route exited 0 but gcd.ref.guide is absent",
        )

    # 3-5. grus-eda probes
    for kind, rec in (("congestion", cong), ("route", route)):
        if not rec.get("ran"):
            reason = rec.get("reason") or f"{kind} probe did not run"
            return res(
                "environment_or_artifact_acquisition", "ours", "probe",
                f"grus-eda {kind} did not run: {reason}",
            )
    for kind, rec in (("congestion", cong), ("route", route)):
        failed = rec.get("timed_out") or rec.get("exit_code") != 0
        has_summary = _has_summary(kind)
        if failed and not has_summary:
            return res(
                "grus_eda_load_parse", "ours", "probe",
                f"grus-eda {kind} exited nonzero before the congestion "
                f"summary (exit={rec.get('exit_code')}); load/parse stage",
            )
    cong_metrics = cong.get("metrics") or {}
    cong_required_ok = (
        (cong_metrics.get("grid") or {}).get("parse_status") == "ok"
        and (cong_metrics.get("totals") or {}).get("parse_status") == "ok"
    )
    cong_failed = cong.get("timed_out") or cong.get("exit_code") != 0
    if cong_failed or not cong_required_ok:
        return res(
            "congestion_estimation", "ours", "congestion",
            f"grus-eda congestion probe incomplete "
            f"(exit={cong.get('exit_code')}, timed_out={cong.get('timed_out')}, "
            f"required_metrics_ok={cong_required_ok})",
        )
    route_metrics = route.get("metrics") or {}
    route_failed = route.get("timed_out") or route.get("exit_code") != 0
    guide_missing = not (route.get("out_guide") or {}).get("present")
    guide_line_bad = (
        (route_metrics.get("guide") or {}).get("parse_status") != "ok"
    )
    if route_failed or guide_missing or guide_line_bad:
        parts = []
        if route_failed:
            parts.append(f"exit={route.get('exit_code')}")
        if guide_missing:
            parts.append("gcd.ours.guide absent")
        if guide_line_bad:
            parts.append("Guide: line unparsable")
        return res(
            "guide_emission", "ours", "route",
            "grus-eda route probe incomplete: " + ", ".join(parts),
        )

    # 6. readback validation — a leg's nonzero exit makes "does
    # read_guides accept" unanswerable for that guide.
    for leg_name, leg in (("ref", readback.get("ref") or {}), ("ours", readback.get("ours") or {})):
        if leg.get("ran") and leg.get("exit_code") not in (None, 0):
            side = "reference" if leg_name == "ref" else "ours"
            return res(
                "readback_validation", side, f"readback/{leg_name}",
                f"openroad_readback exit={leg.get('exit_code')}; "
                f"see {leg.get('log_path')}",
            )

    # 7. comparison impossibility — missing/unparsable evidence for
    # Q4/Q6 that earlier rules did not already attribute.
    if (comparison or {}).get("parse_status") != "ok":
        return res(
            "comparison_impossibility", "none", "comparison",
            "comparison.json missing — the compare phase did not run",
        )
    comp = read_json(COMPARISON_JSON)
    usage_dump = comp.get("usage_dump") or {}
    if usage_dump.get("parse_status") != "ok":
        return res(
            "comparison_impossibility", "reference", "comparison",
            f"usage dump parse_status={usage_dump.get('parse_status')}",
        )
    guides = ((comp.get("guide_comparison") or {}).get("guides") or {})
    ref_g = (guides.get("reference") or {}).get("parse_status")
    ours_g = (guides.get("ours") or {}).get("parse_status")
    if ref_g != "ok":
        return res(
            "comparison_impossibility", "reference", "comparison",
            f"reference guide parse_status={ref_g}",
        )
    if ours_g != "ok":
        return res(
            "comparison_impossibility", "ours", "comparison",
            f"ours guide parse_status={ours_g}",
        )
    if not REF_DEF.is_file():
        return res(
            "comparison_impossibility", "reference", "comparison",
            "reference placed DEF never produced",
        )

    # 8. none — quality outcomes are findings, not blockers.
    return res(
        "none", "none", "comparison",
        "all evidence present; quality outcomes recorded as findings",
    )


# ---------------------------------------------------------------------------
# warnings
# ---------------------------------------------------------------------------


def build_warnings(grus: dict, readback: dict) -> list:
    warns = []

    def add(stage, stream, excerpt):
        if excerpt and len(warns) < 20:
            warns.append(
                {"stage": stage, "stream": stream,
                 "excerpt": str(excerpt).strip()[:300]}
            )

    for kind in ("congestion", "route"):
        rec = (grus or {}).get(kind) or {}
        for w in (rec.get("warnings") or [])[:8]:
            add(kind, "stderr", w)
        if rec.get("first_error"):
            add(
                kind,
                rec.get("first_error_stream") or "stderr",
                rec["first_error"],
            )

    # Readback legs: warning/error excerpts when counts are nonzero.
    for leg_name, leg in (("ref", readback.get("ref") or {}),
                          ("ours", readback.get("ours") or {})):
        w = leg.get("warnings") or {}
        substantive = any(
            (w.get(k) or 0) > 0 for k in ("grt_0234", "est_0026", "other_errors")
        )
        if substantive:
            d = RB_REF_DIR if leg_name == "ref" else RB_OURS_DIR
            add(f"readback_{leg_name}", "log", log_tail(d / "openroad_readback.log"))

    # Failed legs get a tail excerpt.
    for d, prefix, stage in (
        (REF_DIR, "openroad_route", "reference"),
        (RB_REF_DIR, "openroad_readback", "readback_ref"),
        (RB_OURS_DIR, "openroad_readback", "readback_ours"),
    ):
        cap = cap_exit(d, prefix)
        if cap["exit_present"] and cap["exit_code"] not in (None, 0):
            add(stage, "log", log_tail(d / f"{prefix}.log"))

    for d, name in ((REF_DIR, "ref"), (RB_DIR, "readback")):
        rc = reexec_block(d)
        if rc.get("ran") and rc.get("exit_code") not in (None, 0):
            add(name, "log", log_tail(d / "container_reexec.log"))

    return warns[:20]


# ---------------------------------------------------------------------------
# environment + inputs projection
# ---------------------------------------------------------------------------


def build_environment(openroad_version) -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    docker = tool_version(["docker", "--version"]) if shutil.which("docker") else None
    colima = tool_version(["colima", "version"]) if shutil.which("colima") else None
    grus_version = tool_version([str(GRUS), "--version"]) if GRUS.is_file() else None
    git_rev = tool_version(["git", "-C", str(REPO_ROOT), "rev-parse", "HEAD"])
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_log = PROBE_DIR / "cargo-build.log"
    return {
        "host": host,
        "docker": docker,
        "colima": colima,
        "image": IMAGE,
        "openroad": openroad_version,
        "grus_eda": {
            "binary": "target/release/grus-eda",
            "version": grus_version,
            "git_rev": git_rev,
            "build_profile": "release",
            "binary_present": GRUS.is_file(),
            "build_exit": inum(be_s) if be_s else None,
            "build_log": rel_design(build_log) if build_log.is_file() else None,
        },
    }


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    reference = build_reference()
    grus = build_grus_eda()
    readback = build_readback()
    comparison = build_comparison()

    files = input_file_records(artifacts)
    pdk_files = [f for f in files if f.get("group") == "pdk"]
    direct = artifacts.get("direct_routing_input") or {}
    rerun = artifacts.get("placement_rerun")

    census = {
        "ticket": "pdk-gf180-congestion-probe",
        "generated_at": iso_now(),
        "environment": build_environment(reference.get("openroad_version")),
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
                "source_censuses": [
                    "tests/designs/gf180mcu/census.json",
                    "tests/designs/gf180mcu/placement_probe_census.json",
                ],
                "decision": artifacts.get("decision"),
                "first_pass_all_match": artifacts.get("first_pass_all_match"),
                "direct_routing_input": {
                    "logical_path": direct.get("logical_path"),
                    "decision": direct.get("decision"),
                    "bytes": direct.get("bytes"),
                    "sha256": direct.get("sha256"),
                    "expected_sha256": direct.get("expected_sha256"),
                    "expected_bytes": direct.get("expected_bytes"),
                    "match": direct.get("match"),
                },
                "placement_rerun": rerun,
                "files": files,
            },
        },
        "reference": reference,
        "grus_eda": grus,
        "readback": readback,
        "comparison": comparison,
        "first_blocking_class": first_blocking_class(
            artifacts, grus, readback, comparison
        ),
        "warnings": build_warnings(grus, readback),
        "not_run": NOT_RUN,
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
