#!/usr/bin/env python3
"""Placement probe for grus-eda on the gf180mcuD gcd artifacts.

Measurement only: pins the five inputs the placement probe needs
against the committed scoping census, runs the single
`grus-eda place --target-density 0.55` subprocess on the canonical
floorplan DEF produced by the container `ref` phase, parses the
OpenROAD/grus-eda captures under runs/placement-probe/, and writes the
compact committed census. Everything large stays under gitignored
runs/placement-probe/.

Stdlib only. Small helpers are reused by import from the committed
emit_reader_probe.py (same directory); that module's main() is guarded
so the import is side-effect free.

Usage:
    emit_placement_probe.py artifacts [--post-regen] [--env-exit N] [--flow-exit N]
    emit_placement_probe.py probe
    emit_placement_probe.py census
"""

from __future__ import annotations

import json
import math
import os
import platform
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
PP = RUNS / "placement-probe"
CANON_DIR = PP / "canonical"
REF_DIR = PP / "ref"
PROBE_DIR = PP / "probe"
VALIDATE_DIR = PP / "validate"
ARTIFACTS_JSON = PP / "artifacts.json"
OUT_CENSUS = HERE / "placement_probe_census.json"

IMAGE = "ghcr.io/librelane/librelane:3.0.16"
PIN = "54435919abffb937387ec956209f9cf5fd2dfbee"
FAMILY = "gf180mcu"
VARIANT = "gf180mcuD"
SCL = "gf180mcu_fd_sc_mcu7t5v0"
TARGET_DENSITY = "0.55"
PDK_HOST_ROOT = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
VARIANT_DIR = PDK_HOST_ROOT / "ciel" / FAMILY / "versions" / PIN / VARIANT
SCL_DIR = VARIANT_DIR / "libs.ref" / SCL

LIB = SCL_DIR / "lib" / f"{SCL}__tt_025C_5v00.lib"
LEF = SCL_DIR / "lef" / f"{SCL}.lef"
TLEF = SCL_DIR / "techlef" / f"{SCL}__nom.tlef"

IOPLACEMENT_DEF = RUNS / "probe" / "21-openroad-ioplacement" / "gcd.def"
FINAL_SDC = RUNS / "probe" / "final" / "sdc" / "gcd.sdc"

CANON_DEF = CANON_DIR / "gcd.floorplan.def"
CANON_COUNTS = CANON_DIR / "canonical_counts.json"
REF_DEF = REF_DIR / "gcd.ref.def"
HPWL_REF_JSON = REF_DIR / "hpwl_ref.json"
OURS_DEF = PROBE_DIR / "gcd.ours.def"
PLACE_JSON = PROBE_DIR / "place.json"
HPWL_OURS_JSON = VALIDATE_DIR / "hpwl_ours.json"

GRUS = Path(
    os.environ.get("GRUS_EDA_BIN", str(REPO_ROOT / "target" / "release" / "grus-eda"))
)

PROBE_TIMEOUT_S = 900
MEASURING_STICK = "E2 5% HPWL criterion — measuring stick only, not a support claim"

NOT_RUN = [
    "congestion/global routing",
    "placement-RC STA",
    "SPEF",
    "routing/DRT",
    "DRC",
    "CTS",
    "power",
    "IR-drop",
    "multi-corner measurements",
    "picorv32 scaling",
    "production Rust / Cargo.toml / Cargo.lock changes",
    "multi-PDK abstraction",
    "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA (not required; GPL source never read)",
    "LibreLane final placed DEF as primary reference",
]

iso_now = reader.iso_now
sha256_file = reader.sha256_file
read_json = reader.read_json
read_text = reader.read_text
rel_design = reader.rel_design
logical_path = reader.logical_path
tool_version = reader.tool_version


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------

PDK_PREFIX = f"ciel/{FAMILY}/versions/{PIN}/{VARIANT}"


def container_path(host: Path) -> str | None:
    """Map a host path to its path inside the pinned container."""
    try:
        return "/pdk/" + str(host.resolve().relative_to(PDK_HOST_ROOT))
    except ValueError:
        pass
    try:
        return "/work/" + str(host.resolve().relative_to(REPO_ROOT))
    except ValueError:
        return None


def input_specs():
    def pdk_file(sub: str, host: Path):
        return {
            "group": "pdk",
            "key": sub,
            "logical_path": f"libs.ref/{SCL}/{sub}",
            "host_path": host,
            "container_path": f"/pdk/{PDK_PREFIX}/libs.ref/{SCL}/{sub}",
        }

    def artifact(logical: str, host: Path):
        return {
            "group": "artifacts",
            "key": Path(logical).stem,
            "logical_path": logical,
            "host_path": host,
            "container_path": container_path(host),
        }

    return [
        pdk_file(f"lib/{SCL}__tt_025C_5v00.lib", LIB),
        pdk_file(f"lef/{SCL}.lef", LEF),
        pdk_file(f"techlef/{SCL}__nom.tlef", TLEF),
        artifact("runs/probe/21-openroad-ioplacement/gcd.def", IOPLACEMENT_DEF),
        artifact("runs/probe/final/sdc/gcd.sdc", FINAL_SDC),
    ]


def measure_inputs():
    exp = reader.expected_hashes()
    records = []
    for spec in input_specs():
        e = exp.get((spec["group"], spec["logical_path"])) or {}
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


def cmd_artifacts(post_regen: bool, env_exit, flow_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    # --post-regen re-measures after probe.sh env+flow; the first-pass
    # verdict recorded by the earlier call must survive the overwrite.
    prior = read_json(ARTIFACTS_JSON) or {}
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
    PP.mkdir(parents=True, exist_ok=True)
    tmp = PP / "artifacts.json.tmp"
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
# grus-eda place probe
# ---------------------------------------------------------------------------

# {:.N} formatting can yield nan/inf for absent values, so float fields
# take any non-space token and are sanitized to null when non-finite.
RE_PLACE_LOAD = re.compile(
    r"Loaded design (\S+): (\d+) cells \((\d+) movable\), (\d+) nets, "
    r"(\d+) rows, elapsed=(\S+?)ms"
)
RE_GP_CONVERGED = re.compile(
    r"Global placement: converged in (\d+) iters, final_overflow=(\S+?), "
    r"final_hpwl=(\S+?)um, elapsed=(\S+?)ms \((\S+?)us/iter\)"
)
RE_GP_NOT_CONVERGED = re.compile(
    r"Global placement: did not converge \(iteration limit reached\) in "
    r"(\d+) iters, final_overflow=(\S+?), final_hpwl=(\S+?)um, "
    r"elapsed=(\S+?)ms \((\S+?)us/iter\)"
)
RE_PLACE_LEGAL = re.compile(
    r"Legalization: pre_legal_hpwl=(\d+) dbu, post_abacus_hpwl=(\d+) dbu, "
    r"final_hpwl=(\d+) dbu \((\S+?)um\), avg_disp=(\S+?)um, "
    r"max_disp=(\S+?)um, elapsed=(\S+?)ms"
)
RE_PLACE_WRITE = re.compile(
    r"Wrote placed DEF successfully in (\S+?)ms "
    r"\(total placement runtime: (\S+?)ms\)"
)
RE_LEF_SKIP = re.compile(r"lef: skipped (\d+) statements")
WARN_LINE_RE = re.compile(r"(?i)(warning|warn|skipped|lef:)")


def fnum(s):
    """float or None; non-finite (nan/inf) collapses to None for JSON."""
    if s is None:
        return None
    try:
        v = float(s)
    except (TypeError, ValueError):
        return None
    return v if math.isfinite(v) else None


def inum(s):
    try:
        return int(s)
    except (TypeError, ValueError):
        return None


def metric_group(keys, values=None, status="unavailable"):
    g = {k: None for k in keys}
    g["parse_status"] = status
    if values:
        g.update(values)
        g["parse_status"] = (
            "partial" if any(v is None for v in values.values()) else "ok"
        )
    return g


def parse_place_metrics(out_text: str) -> dict:
    metrics = {}

    m = RE_PLACE_LOAD.search(out_text)
    if m:
        metrics["load"] = metric_group(
            ["design", "cells", "movable", "nets", "rows", "elapsed_ms"],
            {
                "design": m.group(1),
                "cells": inum(m.group(2)),
                "movable": inum(m.group(3)),
                "nets": inum(m.group(4)),
                "rows": inum(m.group(5)),
                "elapsed_ms": fnum(m.group(6)),
            },
        )
    else:
        metrics["load"] = metric_group(
            ["design", "cells", "movable", "nets", "rows", "elapsed_ms"]
        )

    m = RE_GP_CONVERGED.search(out_text)
    converged = True
    if not m:
        m = RE_GP_NOT_CONVERGED.search(out_text)
        converged = False
    if m:
        metrics["global_placement"] = metric_group(
            [
                "converged",
                "iterations",
                "initial_overflow",
                "final_overflow",
                "final_hpwl_um",
                "elapsed_ms",
                "us_per_iter",
            ],
            {
                "converged": converged,
                "iterations": inum(m.group(1)),
                # grus-eda prints no initial overflow; the key stays null
                # from metric_group rather than counting as a parsed value.
                "final_overflow": fnum(m.group(2)),
                "final_hpwl_um": fnum(m.group(3)),
                "elapsed_ms": fnum(m.group(4)),
                "us_per_iter": fnum(m.group(5)),
            },
        )
    else:
        metrics["global_placement"] = metric_group(
            [
                "converged",
                "iterations",
                "initial_overflow",
                "final_overflow",
                "final_hpwl_um",
                "elapsed_ms",
                "us_per_iter",
            ]
        )

    m = RE_PLACE_LEGAL.search(out_text)
    if m:
        metrics["legalization"] = metric_group(
            [
                "pre_legal_hpwl_dbu",
                "post_abacus_hpwl_dbu",
                "final_hpwl_dbu",
                "final_hpwl_um",
                "avg_disp_um",
                "max_disp_um",
                "elapsed_ms",
            ],
            {
                "pre_legal_hpwl_dbu": inum(m.group(1)),
                "post_abacus_hpwl_dbu": inum(m.group(2)),
                "final_hpwl_dbu": inum(m.group(3)),
                "final_hpwl_um": fnum(m.group(4)),
                "avg_disp_um": fnum(m.group(5)),
                "max_disp_um": fnum(m.group(6)),
                "elapsed_ms": fnum(m.group(7)),
            },
        )
    else:
        metrics["legalization"] = metric_group(
            [
                "pre_legal_hpwl_dbu",
                "post_abacus_hpwl_dbu",
                "final_hpwl_dbu",
                "final_hpwl_um",
                "avg_disp_um",
                "max_disp_um",
                "elapsed_ms",
            ]
        )

    m = RE_PLACE_WRITE.search(out_text)
    if m:
        metrics["write"] = metric_group(
            ["elapsed_ms", "total_runtime_ms"],
            {"elapsed_ms": fnum(m.group(1)), "total_runtime_ms": fnum(m.group(2))},
        )
    else:
        metrics["write"] = metric_group(["elapsed_ms", "total_runtime_ms"])

    return metrics


def first_error_with_stream(stderr_text: str, stdout_text: str, limit: int = 20):
    for stream, text in (("stderr", stderr_text), ("stdout", stdout_text)):
        lines = text.splitlines()
        for i, line in enumerate(lines):
            if reader.FIRST_ERR_RE.search(line):
                return stream, "\n".join(lines[i : i + limit])
    return None, None


def probe_warnings(err_text: str, limit: int = 10) -> list:
    lines = [
        ln.strip()[:200]
        for ln in err_text.splitlines()
        if ln.strip() and WARN_LINE_RE.search(ln)
    ]
    if not lines:
        lines = [ln.strip()[:200] for ln in err_text.splitlines() if ln.strip()][:5]
    return lines[:limit]


def logical_argv(args) -> list:
    return [
        "grus-eda",
        *[logical_path(Path(a)) if a.startswith("/") else a for a in args[1:]],
    ]


def cmd_probe() -> int:
    PROBE_DIR.mkdir(parents=True, exist_ok=True)
    # A failed run must not leave a stale DEF behind for the validate
    # phase or the census to pick up.
    OURS_DEF.unlink(missing_ok=True)

    build_exit_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build_exit = inum(build_exit_s) if build_exit_s else None

    def not_ran(reason: str) -> int:
        rec = {
            "ran": False,
            "reason": reason,
            "argv": None,
            "exit_code": None,
            "runtime_ms": None,
            "completed": False,
            "metrics": {},
            "warnings": [],
            "first_error": None,
            "first_error_stream": None,
            "out_def": {"present": False, "path": None, "bytes": None, "sha256": None},
        }
        PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
        print(f"probe: {reason}")
        return 0

    if build_exit is None:
        return not_ran(
            "cargo build capture missing — run placement_probe.sh probe "
            "(it builds target/release/grus-eda first)"
        )
    if build_exit != 0:
        return not_ran(
            f"cargo build --release -p grus-eda failed with exit {build_exit}; "
            "see runs/placement-probe/probe/cargo-build.log"
        )
    if not GRUS.is_file():
        return not_ran(f"grus-eda binary not found: {GRUS}")
    if not CANON_DEF.is_file():
        return not_ran(
            "canonical floorplan DEF absent — the ref phase did not "
            "produce runs/placement-probe/canonical/gcd.floorplan.def"
        )

    args = [
        str(GRUS),
        "place",
        "--tlef",
        str(TLEF),
        "--lef",
        str(LEF),
        "--def",
        str(CANON_DEF),
        "--out-def",
        str(OURS_DEF),
        "--target-density",
        TARGET_DENSITY,
    ]
    rec = {
        "ran": True,
        "argv": logical_argv(args),
        "exit_code": None,
        "runtime_ms": None,
        "timed_out": False,
        "stdout_log": rel_design(PROBE_DIR / "place.stdout.log"),
        "stderr_log": rel_design(PROBE_DIR / "place.stderr.log"),
        "record_path": rel_design(PLACE_JSON),
        "completed": False,
        "metrics": {},
        "warnings": [],
        "first_error": None,
        "first_error_stream": None,
        "out_def": {"present": False, "path": None, "bytes": None, "sha256": None},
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
    (PROBE_DIR / "place.stdout.log").write_text(out_text)
    (PROBE_DIR / "place.stderr.log").write_text(err_text)

    rec["metrics"] = parse_place_metrics(out_text)
    m = RE_LEF_SKIP.search(err_text)
    if m:
        rec["metrics"]["lef_skipped_statements"] = inum(m.group(1))
    rec["warnings"] = probe_warnings(err_text)

    failed = timed_out or rc != 0
    if failed:
        stream, excerpt = first_error_with_stream(err_text, out_text)
        rec["first_error_stream"] = stream
        rec["first_error"] = excerpt or (
            f"probe timed out after {PROBE_TIMEOUT_S}s" if timed_out else None
        )

    if OURS_DEF.is_file():
        rec["out_def"] = {
            "present": True,
            "path": rel_design(OURS_DEF),
            "bytes": OURS_DEF.stat().st_size,
            "sha256": sha256_file(OURS_DEF),
        }

    leg = rec["metrics"].get("legalization") or {}
    write = rec["metrics"].get("write") or {}
    rec["completed"] = bool(
        rc == 0
        and rec["out_def"]["present"]
        and leg.get("final_hpwl_dbu") is not None
        and write.get("parse_status") in ("ok", "partial")
    )

    PLACE_JSON.write_text(json.dumps(rec, indent=2) + "\n")
    print(
        f"probe: exit={rc} {rec['runtime_ms']}ms "
        f"completed={rec['completed']} out_def={rec['out_def']['present']}"
    )
    return 0


# ---------------------------------------------------------------------------
# DEF-text counts (host-side view of the canonical floorplan DEF)
# ---------------------------------------------------------------------------

RE_DEF_UNITS = re.compile(r"^UNITS\s+DISTANCE\s+MICRONS\s+(\d+)", re.M)
RE_DEF_DIEAREA = re.compile(
    r"^DIEAREA\s+\(\s*(-?\d+)\s+(-?\d+)\s*\)\s*\(\s*(-?\d+)\s+(-?\d+)\s*\)",
    re.M,
)
RE_DEF_ROW = re.compile(r"^ROW\s+(\S+)\s+(\S+)")
RE_DEF_ROW_STEP = re.compile(r"\bSTEP\s+(\d+)")
RE_DEF_SECTION = re.compile(r"^(PINS|COMPONENTS|NETS|SPECIALNETS)\s+(\d+)\s*;", re.M)


def parse_def_counts(path: Path):
    """Section-aware DEF text counts; SPECIALNETS must not be counted
    as NETS, so only anchored section headers are used."""
    try:
        text = path.read_text(errors="replace")
    except OSError:
        return None
    out = {
        "units_dbu_per_micron": None,
        "die_area_dbu": None,
        "rows": 0,
        "row_sites": [],
        "row_step_dbu": None,
        "tracks_statements": 0,
        "pins": None,
        "components": None,
        "nets": None,
        "special_nets": None,
    }
    m = RE_DEF_UNITS.search(text)
    if m:
        out["units_dbu_per_micron"] = inum(m.group(1))
    m = RE_DEF_DIEAREA.search(text)
    if m:
        out["die_area_dbu"] = [inum(g) for g in m.groups()]

    sites = set()
    steps = set()
    rows = 0
    for line in text.splitlines():
        if not line.startswith("ROW "):
            continue
        rows += 1
        m = RE_DEF_ROW.match(line)
        if m:
            sites.add(m.group(2))
        sm = RE_DEF_ROW_STEP.search(line)
        if sm:
            steps.add(inum(sm.group(1)))
    out["rows"] = rows
    out["row_sites"] = sorted(sites)
    out["row_step_dbu"] = next(iter(steps)) if len(steps) == 1 else None
    out["tracks_statements"] = len(re.findall(r"(?m)^TRACKS\s", text))

    sections = {}
    for m in RE_DEF_SECTION.finditer(text):
        sections[m.group(1)] = inum(m.group(2))
    out["pins"] = sections.get("PINS")
    out["components"] = sections.get("COMPONENTS")
    out["nets"] = sections.get("NETS")
    out["special_nets"] = sections.get("SPECIALNETS")
    return out


# ---------------------------------------------------------------------------
# OpenROAD capture parsers
# ---------------------------------------------------------------------------

RE_OR_GP_ITER = re.compile(r"Global placement finished at iteration (\d+)")
RE_OR_DENSITY = re.compile(r"Placement target density:\s*([0-9.]+)")
RE_CHECK_FAILED = re.compile(r"check failed \((\d+)\)", re.I)
RE_CHECK_FAILED_ANY = re.compile(r"check failed", re.I)
RE_CHECK_NOISE = re.compile(r"(?i)(check failed|error|fatal)")
RE_ERROR_FATAL = re.compile(r"(?i)(ERROR|FATAL)")

PLACEMENT_ANALYSIS_RES = {
    "total_displacement_um": re.compile(r"total displacement\s+([0-9.]+)\s*u"),
    "average_displacement_um": re.compile(
        r"average displacement\s+([0-9.]+)\s*u"
    ),
    "max_displacement_um": re.compile(r"max displacement\s+([0-9.]+)\s*u"),
    "original_hpwl_um": re.compile(r"original HPWL\s+([0-9.]+)\s*u"),
    "legalized_hpwl_um": re.compile(r"legalized HPWL\s+([0-9.]+)\s*u"),
    "delta_hpwl_percent": re.compile(r"delta HPWL\s+([0-9.+-]+)\s*%"),
}


def parse_placement_analysis(text: str):
    """Parse the OpenROAD Placement Analysis displacement/HPWL block.
    parse_status: ok (all six), partial (some), unavailable (none)."""
    fields = {}
    found = 0
    for key, rx in PLACEMENT_ANALYSIS_RES.items():
        m = rx.search(text)
        if m:
            fields[key] = fnum(m.group(1))
            found += 1
        else:
            fields[key] = None
    status = "ok" if found == len(PLACEMENT_ANALYSIS_RES) else (
        "partial" if found else "unavailable"
    )
    return fields, status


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


def parse_check_placement(log_text: str, exit_code) -> dict:
    """Violations = sum of `check failed (N)` counts inside the
    CHECK_BEGIN..CHECK_END block. A counted sum is only trustworthy
    when every `check failed` line carries a count; zero requires a
    fully clean block plus exit 0 and no ERROR/FATAL lines."""
    out = {
        "violations": None,
        "violations_parsed": False,
        "failure_lines": 0,
        "parse_status": "unavailable",
    }
    m = re.search(r"CHECK_BEGIN(.*?)CHECK_END", log_text, re.S)
    if not m:
        out["parse_status"] = "missing_block" if log_text else "unavailable"
        return out
    block = m.group(1)
    lines = block.splitlines()
    out["failure_lines"] = sum(1 for ln in lines if RE_CHECK_NOISE.search(ln))
    counts = []
    uncounted = 0
    for ln in lines:
        if RE_CHECK_FAILED_ANY.search(ln):
            mm = RE_CHECK_FAILED.search(ln)
            if mm:
                counts.append(int(mm.group(1)))
            else:
                uncounted += 1
    if uncounted:
        out["parse_status"] = "unparsed_failure_lines"
        return out
    if counts:
        out["violations"] = sum(counts)
        out["violations_parsed"] = True
        out["parse_status"] = "ok"
    elif (
        out["failure_lines"] == 0
        and exit_code == 0
        and not RE_ERROR_FATAL.search(log_text)
    ):
        out["violations"] = 0
        out["violations_parsed"] = True
        out["parse_status"] = "ok"
    elif out["failure_lines"] > 0:
        out["parse_status"] = "unparsed_failure_lines"
    return out


def hpwl_json_block(json_path: Path, rel: str) -> dict:
    out = {
        "json_path": rel,
        "hpwl_dbu": None,
        "signal_nets": None,
        "special_nets": None,
        "connected_net_pins": None,
        "parse_status": "missing",
    }
    data = read_json(json_path)
    if isinstance(data, dict) and data.get("hpwl_dbu") is not None:
        try:
            out["hpwl_dbu"] = int(data["hpwl_dbu"])
        except (TypeError, ValueError):
            out["parse_status"] = "invalid"
            return out
        for k in ("signal_nets", "special_nets", "connected_net_pins"):
            v = data.get(k)
            out[k] = inum(v) if v is not None else None
        out["parse_status"] = "ok"
    elif json_path.is_file():
        out["parse_status"] = "invalid"
    return out


# ---------------------------------------------------------------------------
# census section builders
# ---------------------------------------------------------------------------


def build_canonicalization() -> dict:
    out = {
        "ran": False,
        "command": None,
        "tcl_path": "runs/placement-probe/canonical/make_canonical.tcl",
        "exit_code": None,
        "runtime_s": None,
        "log_path": None,
        "output_path": "runs/placement-probe/canonical/gcd.floorplan.def",
        "output_bytes": None,
        "output_sha256": None,
        "counts_json_path": "runs/placement-probe/canonical/canonical_counts.json",
        "counts_parse_status": "missing",
        "marked_core": None,
        "pre_counts": None,
        "post_counts": None,
        "def_counts": None,
        # The canonicalization leg runs inside the ref phase's single
        # container re-exec; the capture lives under ref/.
        "container_reexec": reexec_block(REF_DIR),
    }
    cap = cap_exit(CANON_DIR, "openroad_canonical")
    out["ran"] = cap["exit_present"]
    out["command"] = cap["command"]
    out["exit_code"] = cap["exit_code"]
    out["runtime_s"] = cap["runtime_s"]
    out["log_path"] = cap["log_path"]

    if CANON_DEF.is_file():
        out["output_bytes"] = CANON_DEF.stat().st_size
        out["output_sha256"] = sha256_file(CANON_DEF)
    out["def_counts"] = parse_def_counts(CANON_DEF)

    if CANON_COUNTS.is_file():
        counts = read_json(CANON_COUNTS)
        if isinstance(counts, dict) and counts:
            out["counts_parse_status"] = "ok"
            for k in (
                "instances",
                "marked_core",
                "rows",
                "nets",
                "signal_nets",
                "special_nets",
                "pre_counts",
                "post_counts",
            ):
                out[k] = counts.get(k)
        else:
            out["counts_parse_status"] = "invalid"
    return out


def build_reference() -> dict:
    out = {
        "ran": False,
        "command": None,
        "tcl_path": "runs/placement-probe/ref/make_ref.tcl",
        "exit_code": None,
        "runtime_s": None,
        "log_path": None,
        "version_path": "runs/placement-probe/ref/openroad.version.txt",
        "def_path": "runs/placement-probe/ref/gcd.ref.def",
        "def_bytes": None,
        "def_sha256": None,
        "gp_iterations": None,
        "target_density": None,
        "dpl": {
            "total_displacement_um": None,
            "average_displacement_um": None,
            "max_displacement_um": None,
            "original_hpwl_um": None,
            "legalized_hpwl_um": None,
            "delta_hpwl_percent": None,
            "parse_status": "unavailable",
        },
        "hpwl_ref": hpwl_json_block(HPWL_REF_JSON, "runs/placement-probe/ref/hpwl_ref.json"),
        "container_reexec": reexec_block(REF_DIR),
    }
    version_file = REF_DIR / "openroad.version.txt"
    if version_file.is_file():
        lines = read_text(version_file).splitlines()
        out["openroad_version"] = lines[0].strip() if lines else None

    cap = cap_exit(REF_DIR, "openroad_ref")
    out["ran"] = cap["exit_present"]
    out["command"] = cap["command"]
    out["exit_code"] = cap["exit_code"]
    out["runtime_s"] = cap["runtime_s"]
    out["log_path"] = cap["log_path"]
    log_text = cap["log_text"]

    if REF_DEF.is_file():
        out["def_bytes"] = REF_DEF.stat().st_size
        out["def_sha256"] = sha256_file(REF_DEF)

    m = RE_OR_GP_ITER.search(log_text)
    if m:
        out["gp_iterations"] = inum(m.group(1))
    m = RE_OR_DENSITY.search(log_text)
    if m:
        out["target_density"] = fnum(m.group(1))
    fields, status = parse_placement_analysis(log_text)
    out["dpl"].update(fields)
    out["dpl"]["parse_status"] = status
    return out


def build_probe() -> dict:
    be_s = read_text(PROBE_DIR / "cargo-build.exit").strip()
    build = {
        "exit_code": inum(be_s) if be_s else None,
        "log_path": (
            rel_design(PROBE_DIR / "cargo-build.log")
            if (PROBE_DIR / "cargo-build.log").is_file()
            else None
        ),
    }
    rec = read_json(PLACE_JSON)
    if isinstance(rec, dict):
        probe = dict(rec)
    else:
        probe = {
            "ran": False,
            "reason": "place.json missing — the probe phase did not run",
            "argv": None,
            "exit_code": None,
            "runtime_ms": None,
            "completed": False,
            "metrics": {},
            "warnings": [],
            "first_error": None,
            "first_error_stream": None,
            "out_def": {"present": False, "path": None, "bytes": None, "sha256": None},
        }
    probe.setdefault("record_path", "runs/placement-probe/probe/place.json")
    return {"build": build, "probe": probe}


def build_validation() -> dict:
    out = {
        "check_placement": {
            "ran": False,
            "skip_reason": None,
            "command": None,
            "tcl_path": "runs/placement-probe/validate/check_hpwl.tcl",
            "exit_code": None,
            "runtime_s": None,
            "log_path": None,
            "violations": None,
            "violations_parsed": False,
            "failure_lines": 0,
            "parse_status": "unavailable",
        },
        "detailed_placement": {
            "ran": False,
            "skip_reason": None,
            "command": None,
            "tcl_path": "runs/placement-probe/validate/dpl_validate.tcl",
            "exit_code": None,
            "runtime_s": None,
            "log_path": None,
            "total_displacement_um": None,
            "average_displacement_um": None,
            "max_displacement_um": None,
            "original_hpwl_um": None,
            "legalized_hpwl_um": None,
            "delta_hpwl_percent": None,
            "moved": None,
            "dpl_accepted": None,
            "parse_status": "unavailable",
            "note": "post-validation mutated placement is not the grus-eda output",
        },
        "hpwl_ours": hpwl_json_block(
            HPWL_OURS_JSON, "runs/placement-probe/validate/hpwl_ours.json"
        ),
        "container_reexec": reexec_block(VALIDATE_DIR),
    }
    skip = read_text(VALIDATE_DIR / "skipped.txt").strip()

    cap = cap_exit(VALIDATE_DIR, "openroad_check")
    chk = out["check_placement"]
    chk["ran"] = cap["exit_present"]
    chk["command"] = cap["command"]
    chk["exit_code"] = cap["exit_code"]
    chk["runtime_s"] = cap["runtime_s"]
    chk["log_path"] = cap["log_path"]
    if not chk["ran"] and skip:
        chk["skip_reason"] = skip
        out["detailed_placement"]["skip_reason"] = skip
    if cap["exit_present"]:
        parsed = parse_check_placement(cap["log_text"], cap["exit_code"])
        chk.update(parsed)

    cap = cap_exit(VALIDATE_DIR, "openroad_dpl")
    dpl = out["detailed_placement"]
    dpl["ran"] = cap["exit_present"]
    dpl["command"] = cap["command"]
    dpl["exit_code"] = cap["exit_code"]
    dpl["runtime_s"] = cap["runtime_s"]
    dpl["log_path"] = cap["log_path"]
    if cap["exit_present"]:
        fields, status = parse_placement_analysis(cap["log_text"])
        dpl.update(fields)
        dpl["parse_status"] = status
        total = dpl.get("total_displacement_um")
        maxd = dpl.get("max_displacement_um")
        if total is not None or maxd is not None:
            dpl["moved"] = bool(
                (total is not None and total > 0)
                or (maxd is not None and maxd > 0)
            )
        else:
            # Displacement fields unparsed — fall back to HPWL evidence
            # rather than asserting "no movement" without data.
            orig = dpl.get("original_hpwl_um")
            legal = dpl.get("legalized_hpwl_um")
            delta = dpl.get("delta_hpwl_percent")
            if orig is not None and legal is not None:
                dpl["moved"] = bool(
                    legal != orig or (delta is not None and delta != 0.0)
                )
            elif delta is not None:
                dpl["moved"] = bool(delta != 0.0)
        dpl["dpl_accepted"] = bool(
            cap["exit_code"] == 0 and "DPL_END" in cap["log_text"]
        )
    return out


def build_hpwl_comparison(hpwl_ours: dict, hpwl_ref: dict, ref_def_present: bool) -> dict:
    comp = {
        "possible": False,
        "blocker": None,
        "ours_hpwl_dbu": None,
        "ref_hpwl_dbu": None,
        "diff_dbu": None,
        "diff_percent": None,
        "abs_percent": None,
        "within_5pct": None,
        "measuring_stick": MEASURING_STICK,
        "net_counts_match": None,
    }
    ours_ok = hpwl_ours.get("parse_status") == "ok" and isinstance(
        hpwl_ours.get("hpwl_dbu"), int
    )
    ref_ok = (
        hpwl_ref.get("parse_status") == "ok"
        and isinstance(hpwl_ref.get("hpwl_dbu"), int)
        and ref_def_present
    )
    if not ours_ok and not ref_ok:
        comp["blocker"] = (
            "both HPWL recomputations missing/unparsable "
            f"(ours: {hpwl_ours.get('parse_status')}, "
            f"ref: {hpwl_ref.get('parse_status')}, ref_def_present: {ref_def_present})"
        )
        return comp
    if not ours_ok:
        comp["blocker"] = (
            "hpwl_ours missing/unparsable — "
            f"parse_status={hpwl_ours.get('parse_status')}"
        )
        return comp
    if not ref_ok:
        comp["blocker"] = (
            "hpwl_ref missing/unparsable or reference DEF absent — "
            f"parse_status={hpwl_ref.get('parse_status')}, "
            f"ref_def_present={ref_def_present}"
        )
        return comp

    ours = hpwl_ours["hpwl_dbu"]
    ref = hpwl_ref["hpwl_dbu"]
    diff = ours - ref
    pct = (diff / ref * 100.0) if ref != 0 else None
    comp.update(
        possible=True,
        ours_hpwl_dbu=ours,
        ref_hpwl_dbu=ref,
        diff_dbu=diff,
        diff_percent=round(pct, 4) if pct is not None else None,
        abs_percent=round(abs(pct), 4) if pct is not None else None,
        within_5pct=(abs(pct) <= 5.0) if pct is not None else None,
    )
    comp["net_counts_match"] = all(
        hpwl_ours.get(k) is not None
        and hpwl_ref.get(k) is not None
        and hpwl_ours.get(k) == hpwl_ref.get(k)
        for k in ("signal_nets", "special_nets", "connected_net_pins")
    )
    return comp


def build_stdout_hpwl(probe_rec: dict, hpwl_ours: dict) -> dict:
    out = {
        "parse_status": "unavailable",
        "reason": None,
        "grus_final_hpwl_dbu": None,
        "openroad_recompute_hpwl_dbu": None,
        "diff_dbu": None,
        "match": None,
    }
    metrics = (probe_rec or {}).get("metrics") or {}
    leg = metrics.get("legalization") or {}
    grus_val = leg.get("final_hpwl_dbu")
    recompute = (
        hpwl_ours.get("hpwl_dbu")
        if hpwl_ours.get("parse_status") == "ok"
        else None
    )
    if not isinstance(grus_val, int):
        out["reason"] = (
            "legalization final_hpwl_dbu absent or unparsable in grus-eda stdout"
        )
    elif recompute is None:
        out["reason"] = (
            "OpenROAD getTermBBox recompute on the grus-eda DEF "
            "missing/unparsable"
        )
    else:
        out.update(
            parse_status="ok",
            grus_final_hpwl_dbu=grus_val,
            openroad_recompute_hpwl_dbu=recompute,
            diff_dbu=grus_val - recompute,
            match=grus_val == recompute,
        )
    return out


# ---------------------------------------------------------------------------
# first blocking class (deterministic pipeline order)
# ---------------------------------------------------------------------------


def first_blocking_class(
    artifacts: dict, canon: dict, ref: dict, probe_rec: dict,
    validation: dict, hpwl_ours: dict, hpwl_ref: dict, hpwl_cmp: dict,
) -> dict:
    def res(cls, side, stage, basis):
        return {"class": cls, "side": side, "stage": stage, "basis": basis}

    files = (artifacts or {}).get("files") or []
    decision = (artifacts or {}).get("decision")

    # 1. environment / artifact acquisition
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
            else "pinned inputs mismatch the scoping census after regeneration"
        )
        return res("environment_or_artifact_acquisition", "ours", "artifacts", basis)
    if not VARIANT_DIR.is_dir():
        return res(
            "environment_or_artifact_acquisition", "ours", "artifacts",
            f"PDK variant dir absent: {VARIANT_DIR}",
        )
    for skip_path in (CANON_DIR / "skipped.txt", REF_DIR / "skipped.txt"):
        if skip_path.is_file():
            detail = read_text(skip_path).strip().replace("\n", " ")[:200]
            return res(
                "environment_or_artifact_acquisition", "ours", "artifacts",
                f"container reported missing inputs ({skip_path.name}): {detail}",
            )
    for d, name in ((REF_DIR, "ref"), (VALIDATE_DIR, "validate")):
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
    if be not in (None, 0):
        return res(
            "environment_or_artifact_acquisition", "ours", "probe_build",
            f"cargo build --release -p grus-eda failed (exit {be})",
        )
    if not GRUS.is_file():
        return res(
            "environment_or_artifact_acquisition", "ours", "probe_build",
            f"grus-eda release binary not found: {GRUS}",
        )

    # 2. canonicalization
    canon_ran = bool(canon.get("ran"))
    canon_exit = canon.get("exit_code")
    canon_def_ok = CANON_DEF.is_file()
    counts_ok = canon.get("counts_parse_status") == "ok"
    if (canon_ran and canon_exit != 0) or not canon_def_ok or not counts_ok:
        parts = []
        if canon_ran and canon_exit != 0:
            parts.append(f"openroad exit={canon_exit}")
        if not canon_def_ok:
            parts.append("canonical DEF absent")
        if not counts_ok:
            parts.append(
                f"canonical_counts.json {canon.get('counts_parse_status')}"
            )
        return res(
            "canonicalization", "reference", "canonicalization",
            "; ".join(parts) or "canonicalization produced no usable output",
        )

    # 3. reference generation
    ref_ran = bool(ref.get("ran"))
    ref_exit = ref.get("exit_code")
    ref_def_ok = REF_DEF.is_file()
    if (ref_ran and ref_exit != 0) or not ref_def_ok:
        parts = []
        if ref_ran and ref_exit != 0:
            parts.append(f"openroad exit={ref_exit}")
        if not ref_def_ok:
            parts.append("ref/gcd.ref.def absent")
        return res(
            "reference_generation", "reference", "reference",
            "; ".join(parts) or "reference leg produced no usable output",
        )

    # 4-7. grus-eda probe, by furthest stdout stage marker
    if not (probe_rec or {}).get("ran"):
        reason = (probe_rec or {}).get("reason") or "probe did not run"
        return res(
            "environment_or_artifact_acquisition", "ours", "probe",
            f"grus-eda probe did not run: {reason}",
        )
    metrics = probe_rec.get("metrics") or {}
    movable = ((metrics.get("load") or {}).get("movable"))
    stdout_text = read_text(PROBE_DIR / "place.stdout.log")
    has_loaded = "Loaded design" in stdout_text
    has_gp_result = "Global placement:" in stdout_text
    has_legal = "Legalization:" in stdout_text

    if movable == 0:
        return res(
            "grus_eda_load_parse", "ours", "probe",
            "movable cell count is 0 — cell-classification compatibility",
        )
    if probe_rec.get("timed_out") or probe_rec.get("exit_code") != 0:
        if not has_loaded:
            return res(
                "grus_eda_load_parse", "ours", "probe",
                "probe exited nonzero before/at the Loaded design line",
            )
        if not has_gp_result:
            return res(
                "global_placement", "ours", "probe",
                "probe exited nonzero during global placement",
            )
        if not has_legal:
            return res(
                "legalization", "ours", "probe",
                "probe exited nonzero during legalization",
            )
        return res(
            "def_write", "ours", "probe",
            "probe exited nonzero during DEF write",
        )
    if not OURS_DEF.is_file():
        return res(
            "def_write", "ours", "probe",
            "probe exited 0 but the output DEF is absent",
        )

    # 8. OpenROAD legality validation of the grus-eda output
    vskip = read_text(VALIDATE_DIR / "skipped.txt").strip()
    if vskip:
        if "gcd.ours.def" in vskip:
            return res(
                "openroad_legality_validation", "ours", "validate",
                f"validate skipped — ours DEF unavailable: {vskip[:160]}",
            )
        return res(
            "environment_or_artifact_acquisition", "ours", "artifacts",
            f"validate container inputs missing: {vskip[:160]}",
        )
    chk = (validation or {}).get("check_placement") or {}
    dpl = (validation or {}).get("detailed_placement") or {}
    if chk.get("ran") and not chk.get("violations_parsed"):
        return res(
            "openroad_legality_validation", "ours", "validate",
            "openroad_check produced no parseable violation evidence "
            f"(exit={chk.get('exit_code')}, parse={chk.get('parse_status')})",
        )
    if dpl.get("ran") and dpl.get("parse_status") not in ("ok", "partial"):
        return res(
            "openroad_legality_validation", "ours", "validate",
            "openroad_dpl produced no parseable Placement Analysis "
            f"(exit={dpl.get('exit_code')}, parse={dpl.get('parse_status')})",
        )

    # 9. HPWL comparison impossibility
    if not (hpwl_cmp or {}).get("possible"):
        ours_bad = hpwl_ours.get("parse_status") != "ok"
        return res(
            "comparison_impossibility",
            "ours" if ours_bad else "reference",
            "comparison",
            (hpwl_cmp or {}).get("blocker") or "HPWL comparison impossible",
        )

    # 10. none — quality outcomes are findings, not blockers
    basis = "all evidence present; quality outcomes recorded as findings"
    if (hpwl_cmp or {}).get("net_counts_match") is False:
        basis = (
            "net-count mismatch between ours and reference HPWL recomputes "
            f"(ours signal={hpwl_ours.get('signal_nets')}, "
            f"special={hpwl_ours.get('special_nets')}, "
            f"pins={hpwl_ours.get('connected_net_pins')}; "
            f"reference signal={hpwl_ref.get('signal_nets')}, "
            f"special={hpwl_ref.get('special_nets')}, "
            f"pins={hpwl_ref.get('connected_net_pins')}); "
            "quality outcomes recorded as findings"
        )
    return res("none", "none", "comparison", basis)


# ---------------------------------------------------------------------------
# warnings
# ---------------------------------------------------------------------------


def build_warnings(
    probe_rec: dict, canon: dict, ref: dict, validation: dict
) -> list:
    warns = []

    def add(stage, stream, excerpt):
        if excerpt and len(warns) < 20:
            warns.append(
                {"stage": stage, "stream": stream, "excerpt": str(excerpt).strip()[:300]}
            )

    for w in (probe_rec.get("warnings") or [])[:10]:
        add("probe", "stderr", w)
    if probe_rec.get("first_error"):
        add(
            "probe",
            probe_rec.get("first_error_stream") or "stderr",
            probe_rec["first_error"],
        )

    legs = [
        (
            "canonicalization",
            CANON_DIR,
            "openroad_canonical",
            lambda cap: cap["exit_code"] != 0
            or not CANON_DEF.is_file()
            or (canon or {}).get("counts_parse_status") != "ok",
        ),
        (
            "reference",
            REF_DIR,
            "openroad_ref",
            lambda cap: cap["exit_code"] != 0 or not REF_DEF.is_file(),
        ),
        (
            "reference_hpwl",
            REF_DIR,
            "openroad_hpwl_ref",
            lambda cap: (ref or {}).get("hpwl_ref", {}).get("parse_status")
            != "ok",
        ),
        (
            "check_placement",
            VALIDATE_DIR,
            "openroad_check",
            lambda cap: not (validation or {})
            .get("check_placement", {})
            .get("violations_parsed"),
        ),
        (
            "detailed_placement",
            VALIDATE_DIR,
            "openroad_dpl",
            lambda cap: (validation or {})
            .get("detailed_placement", {})
            .get("parse_status")
            == "unavailable",
        ),
    ]
    for stage, d, prefix, bad_fn in legs:
        cap = cap_exit(d, prefix)
        if not cap["exit_present"]:
            continue
        if bad_fn(cap):
            add(stage, "log", log_tail(d / f"{prefix}.log"))

    for d, name in ((REF_DIR, "ref"), (VALIDATE_DIR, "validate")):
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


def project_input_files(artifacts: dict) -> tuple:
    files = artifacts.get("files") or []

    def proj(f):
        return {
            "logical_path": f.get("logical_path"),
            "container_path": f.get("container_path"),
            "present": f.get("present"),
            "bytes": f.get("bytes"),
            "sha256": f.get("sha256"),
            "expected_sha256": f.get("expected_sha256"),
            "expected_bytes": f.get("expected_bytes"),
            "match": f.get("match"),
        }

    pdk_files = [proj(f) for f in files if f.get("group") == "pdk"]
    artifact_files = [proj(f) for f in files if f.get("group") == "artifacts"]
    return pdk_files, artifact_files


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    canon = build_canonicalization()
    ref = build_reference()
    grus = build_probe()
    validation = build_validation()
    probe_rec = grus["probe"]
    hpwl_ours = validation["hpwl_ours"]
    hpwl_ref = ref["hpwl_ref"]
    hpwl_cmp = build_hpwl_comparison(
        hpwl_ours, hpwl_ref, REF_DEF.is_file()
    )
    stdout_hpwl = build_stdout_hpwl(probe_rec, hpwl_ours)
    pdk_files, artifact_files = project_input_files(artifacts)

    census = {
        "ticket": "pdk-gf180-placement-probe",
        "generated_at": iso_now(),
        "environment": build_environment(ref.get("openroad_version")),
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
        "canonicalization": canon,
        "reference": ref,
        "grus_eda": grus,
        "validation": validation,
        "hpwl_comparison": hpwl_cmp,
        "stdout_hpwl": stdout_hpwl,
        "first_blocking_class": first_blocking_class(
            artifacts, canon, ref, probe_rec, validation,
            hpwl_ours, hpwl_ref, hpwl_cmp,
        ),
        "warnings": build_warnings(probe_rec, canon, ref, validation),
        "not_run": NOT_RUN,
    }
    OUT_CENSUS.write_text(json.dumps(census, indent=2) + "\n")
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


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
            elif a == "--flow-exit" and i + 1 < len(args):
                flow_exit = int(args[i + 1])
        return cmd_artifacts(post_regen, env_exit, flow_exit)
    if cmd == "probe":
        return cmd_probe()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
