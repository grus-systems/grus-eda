#!/usr/bin/env python3
"""emit_placement_tree_probe — placement tree-constructor accuracy probe.

placement-tree-accuracy (kurena/tasks/placement-tree-accuracy): measure
whether switching the placement-parasitics tree constructor (PD ->
RSMT greedy/precise) closes the residual per-net cap-ratio spread that
placement-rc-model froze. Answers the pre-registered questions with
numbers for docs/results/2026-12.md; ships nothing by itself — the
decision gate lives in the shard entry.

Estimate side comes from the `#[ignore]`d Rust emitters in
`sta/analysis/tests.rs` (release profile):

  cargo test --release -p grus-eda-core placement_tree_probe_dump \
      -- --ignored --nocapture     # -> estimate.<design>.jsonl + .meta.json
  cargo test --release -p grus-eda-core placement_tree_probe_emit \
      -- --ignored --nocapture     # -> <design>.<ctor>.placement.spef
  cargo test --release -p grus-eda-core placement_tree_probe_cts_runtime \
      -- --ignored --nocapture     # -> cts.<design>.json

Phases (all artifacts under tests/designs/<design>/runs/
placement-tree-probe/, gitignored):

  join <design> [--surface ours|ref]
      per-net join of estimate.<design>.jsonl against routed DEF wire
      length (+ ROUTED path geometry) and routed *D_NET caps ->
      joined.<design>[.<surface>].jsonl + .summary.json. Routed truth:
      gcd/picorv32 *.routed.def + *.rcx.spef; jpeg sibling-worktree
      surfaces (upstream/jpeg/<surface>/jpeg.drt.<surface>.def +
      surfaces/jpeg/<surface>/routed/routed.parasitics.spef).
  calibrate
      per-constructor (alpha, kappa) grid search minimizing the
      placement-rc-model score — mean over the four case-surfaces of
      |ln median| + |ln total| on routed_cap/(alpha*W + kappa*C) —
      writes calibration.json into every design's probe dir (the emit
      test reads its own design's copy) plus calibration.grid.jsonl
      with every scored point.
  sweep --ctor CTOR --alpha MIN:MAX:STEP --kappa MIN:MAX:STEP
      [--out NAME] [--promote]
      placement-rc-recalibrate: same committed score and population
      as `calibrate`, caller-chosen grid bounds — resolves the valley
      floor `calibrate`'s fixed grid cannot. Writes every scored
      point as calibration.<ctor>.sweep.jsonl (or --out) under the
      gcd probe dir; --promote rewrites the ctor's entry in
      calibration.json x3 so emit/report consume the winner.
  report
      Q1 wirelength-ratio and Q2 cap-spread tables (markdown, stdout).
  sta <design> <ctor>
      our STA on the emitted <design>.<ctor>.placement.spef vs the
      routed SPEF, per-endpoint slack deltas -> sta.<design>.<ctor>.json
      (gcd + picorv32 only).

Helpers are imported, never copied: emit_placement_rc_probe (SPEF cap
maps, fanout/class helpers, STA runner, jpeg surface discovery),
emit_guide_optimism_probe (parse_spef/_dist/_percentile/fanout_bucket/
unescape), emit_flow_probe (_parse_path_taper) and, through it,
emit_drt_probe (nets_entries/def_units). Neither existing probe is
modified.

Usage:
    emit_placement_tree_probe.py join gcd
    emit_placement_tree_probe.py calibrate
    emit_placement_tree_probe.py sweep --ctor pd \
        --alpha 0.90:1.20:0.01 --kappa 3e-5:8e-5:1e-6
    emit_placement_tree_probe.py report
    emit_placement_tree_probe.py sta picorv32 rsmt-precise
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent          # tests/designs
REPO_ROOT = HERE.parents[1]                       # repo root
sys.path.insert(0, str(HERE / "jpeg"))

import emit_guide_optimism_probe as optimism  # noqa: E402
import emit_flow_probe as flow               # noqa: E402  (self-inserts gf180mcu)
import emit_placement_rc_probe as rcprobe    # noqa: E402

drt = flow.drt                               # emit_drt_probe, via flow's sys.path

CTOR_LABELS = ["pd", "rsmt-greedy", "rsmt-precise"]
# placement-rc-model's committed join anchors (cap-join population:
# estimate-side nets with a tree ∩ routed *D_NET). jpeg gates on the
# `ours` surface — the prior probe's default; `ref` reports the same
# count cross-checked, not gated.
JOIN_ANCHORS = {"gcd": 269, "picorv32": 6744, "jpeg": 46568}
CALIBRATED = {"alpha": 1.04, "kappa": 5.7e-5}  # PlacementCapModel::CALIBRATED

# Routed-DEF discovery for jpeg mirrors rcprobe.default_routed's
# sibling-worktree glob: this worktree first, then siblings sorted.
JPEG_DEF_GLOB = (
    "tests/designs/jpeg/runs/guide-accuracy-probe/upstream/jpeg"
    "/{surface}/jpeg.drt.{surface}.def"
)


def design_dir(design: str) -> Path:
    d = HERE / design
    if not d.is_dir():
        raise SystemExit(f"unknown design {design!r}: no {d}")
    return d


def probe_dir(design: str) -> Path:
    d = design_dir(design) / "runs" / "placement-tree-probe"
    d.mkdir(parents=True, exist_ok=True)
    return d


def estimate_path(design: str) -> Path:
    return probe_dir(design) / f"estimate.{design}.jsonl"


def load_estimate(design: str) -> list:
    path = estimate_path(design)
    if not path.is_file():
        raise SystemExit(
            f"missing {path} — run `cargo test --release -p grus-eda-core "
            "placement_tree_probe_dump -- --ignored` first"
        )
    return [json.loads(line) for line in path.read_text().splitlines() if line]


def load_meta(design: str) -> dict:
    path = probe_dir(design) / f"estimate.{design}.meta.json"
    if not path.is_file():
        raise SystemExit(f"missing {path} — rerun placement_tree_probe_dump")
    return json.loads(path.read_text())


def calibration_path(design: str) -> Path:
    return probe_dir(design) / "calibration.json"


def load_calibration() -> dict:
    """calibration.json is global (per-ctor constants over all four
    case-surfaces); `calibrate` copies the same file into each design's
    probe dir. Read any one — they must be identical."""
    path = calibration_path("gcd")
    if not path.is_file():
        raise SystemExit(
            f"missing {path} — run `emit_placement_tree_probe.py calibrate`"
        )
    return json.loads(path.read_text())


# ---------------------------------------------------------------------------
# routed-side extraction
# ---------------------------------------------------------------------------


def routed_def_path(design: str, surface: str) -> Path:
    if design == "jpeg":
        own = REPO_ROOT / JPEG_DEF_GLOB.format(surface=surface)
        candidates = [own] if own.is_file() else []
        for root in sorted(REPO_ROOT.parent.glob("*")):
            p = root / JPEG_DEF_GLOB.format(surface=surface)
            if p.is_file() and p not in candidates:
                candidates.append(p)
        if not candidates:
            raise SystemExit(
                f"no jpeg routed DEF for surface {surface!r} under "
                f"{REPO_ROOT.parent}/*/ — regenerate via "
                "tests/designs/jpeg/guide_accuracy_probe.sh"
            )
        return candidates[0]
    name = {"gcd": "gcd.routed.def", "picorv32": "picorv32.routed.def"}.get(design)
    if name is None:
        raise SystemExit(f"no routed DEF mapping for design {design!r}")
    p = design_dir(design) / name
    if not p.is_file():
        raise SystemExit(
            f"missing {p} — regenerate via tests/designs/{design}/generate_ref.sh"
        )
    return p


def routed_wl_map(def_path: Path) -> tuple:
    """Routed DEF -> ({unescaped net name: + ROUTED path length in DBU},
    dbu_per_micron). Reuses emit_flow_probe's TAPER-aware
    `_parse_path_taper` per net — the same grammar def_metrics_sky130
    scores, kept per-net."""
    text = def_path.read_text(errors="replace")
    dbu = drt.def_units(text)
    out = {}
    for entry in drt.nets_entries(text):
        name = optimism.unescape_guide_name(entry.split()[0])
        idx = entry.find("+ ROUTED")
        if idx == -1:
            continue
        tokens = re.sub(r"([();])", r" \1 ", entry[idx:]).split()
        if tokens[0] != "+" or tokens[1] != "ROUTED":
            drt._def_fail(f"net {name}: + ROUTED present but token parse lost it")
        length, _vias = flow._parse_path_taper(tokens, name)
        out[name] = length
    return out, dbu


# ---------------------------------------------------------------------------
# join
# ---------------------------------------------------------------------------


def case_label(design: str, surface: str) -> str:
    return f"{design}.{surface}" if design == "jpeg" else design


def cmd_join(design: str, args) -> int:
    surface = getattr(args, "surface", None) or "ours"
    placed, sdc = rcprobe.require_inputs(design)
    estimate = load_estimate(design)
    meta = load_meta(design)
    rdef = routed_def_path(design, surface)
    rspef = rcprobe.default_routed(design, surface)
    if not rspef.is_file():
        raise SystemExit(f"routed SPEF {rspef} does not exist")

    t0 = time.monotonic()
    wl_map, routed_dbu = routed_wl_map(rdef)
    routed_caps = rcprobe.spef_cap_map(rspef, design, case_label(design, surface))
    fanout = rcprobe.parse_placed_def_fanout(placed)
    clock_ports = rcprobe.clock_port_names(sdc)
    placed_text = placed.read_text(errors="replace")
    placed_dbu = drt.def_units(placed_text)

    records = []
    for rec in estimate:
        name = rec["name"]
        r_cap = routed_caps.get(name)
        r_wl_dbu = wl_map.get(name)
        if r_cap is None and r_wl_dbu is None:
            continue  # estimate-side net absent from routed truth
        ctors = {}
        has_tree = False
        for label in CTOR_LABELS:
            c = rec["ctors"][label]
            ctors[label] = {
                "wl_um": (c["wl_dbu"] / placed_dbu) if c["wl_dbu"] is not None else None,
                "w_pf": c["w_pf"],
                "c_pf": c["c_pf"],
            }
            if c["w_pf"] is not None:
                has_tree = True
        records.append({
            "name": name,
            "net_class": "clock" if rcprobe.is_clock_name(name, clock_ports) else "signal",
            "fanout_pins": fanout.get(name),
            "fanout_bucket": optimism.fanout_bucket(fanout.get(name)),
            "driverless": rec["driverless"],
            "has_tree": has_tree,
            "ctors": ctors,
            "routed_wl_um": (r_wl_dbu / routed_dbu) if r_wl_dbu is not None else None,
            "routed_cap_pf": r_cap,
        })

    suffix = f".{surface}" if design == "jpeg" else ""
    jsonl = probe_dir(design) / f"joined.{design}{suffix}.jsonl"
    with open(jsonl, "w") as f:
        for r in records:
            f.write(json.dumps(r, sort_keys=True) + "\n")

    est_names = {r["name"] for r in estimate}
    routed_names = set(routed_caps) | set(wl_map)
    cap_join = [r for r in records if r["has_tree"] and r["routed_cap_pf"] is not None]
    wl_join = [
        r for r in records
        if r["routed_wl_um"] is not None and r["routed_wl_um"] > 0
        and all(c["wl_um"] is not None for c in r["ctors"].values())
    ]
    anchor = JOIN_ANCHORS.get(design)
    summary = {
        "design": design,
        "surface": surface,
        "inputs": {
            "estimate_jsonl": str(estimate_path(design)),
            "estimate_meta": meta,
            "routed_def": {"path": str(rdef), "dbu_per_micron": routed_dbu},
            "routed_spef": rcprobe.file_stamp(rspef),
            "placed_def": rcprobe.file_stamp(placed),
        },
        "counts": {
            "estimate_nets": len(estimate),
            "estimate_names": len(est_names),
            "routed_names": len(routed_names),
            "joined": len(records),
            "cap_join": len(cap_join),
            "wl_join": len(wl_join),
            "only_in_routed": len(routed_names - est_names),
            "only_in_estimate": len(est_names - routed_names),
            "anchor": anchor,
            "anchor_ok": (len(cap_join) == anchor) if anchor else None,
        },
        "runtime_s": round(time.monotonic() - t0, 3),
    }
    spath = probe_dir(design) / f"joined.{design}{suffix}.summary.json"
    spath.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(f"join {case_label(design, surface)}: {len(records)} joined "
          f"(cap_join={len(cap_join)} wl_join={len(wl_join)} "
          f"only_routed={summary['counts']['only_in_routed']} "
          f"only_estimate={summary['counts']['only_in_estimate']}) -> {jsonl}")
    if anchor is not None:
        ok = "OK" if len(cap_join) == anchor else "MISMATCH"
        print(f"  cap_join anchor {anchor}: {len(cap_join)} [{ok}]")
        if len(cap_join) != anchor and not (design == "jpeg" and surface == "ref"):
            raise SystemExit(
                f"cap_join count {len(cap_join)} != committed anchor {anchor} "
                "— stop and diagnose before trusting any table"
            )
    return 0


# ---------------------------------------------------------------------------
# calibrate
# ---------------------------------------------------------------------------


def _percentile(sorted_vals: list, q: float):
    return optimism._percentile(sorted_vals, q)


def _ratio_stats(est_vals: list, routed_vals: list):
    """Per-net routed/est ratios + totals over aligned positive pairs."""
    ratios = []
    sum_est = sum_routed = 0.0
    for est, routed in zip(est_vals, routed_vals):
        if est is None or est <= 0 or routed is None or routed <= 0:
            continue
        ratios.append(routed / est)
        sum_est += est
        sum_routed += routed
    if not ratios or sum_est <= 0:
        return None
    ratios.sort()
    return {
        "median": _percentile(ratios, 0.5),
        "total": sum_routed / sum_est,
        "n": len(ratios),
    }


def _case_score(case_records: dict, ctor: str, alpha: float, kappa: float) -> float:
    """placement-rc-model score: mean over cases of
    |ln median ratio| + |ln total ratio| on routed_cap/(αW+κC)."""
    terms = []
    for _case, recs in case_records.items():
        est_vals, routed_vals = [], []
        for r in recs:
            c = r["ctors"][ctor]
            if c["w_pf"] is None or r["routed_cap_pf"] is None:
                continue
            est = alpha * c["w_pf"] + kappa * c["c_pf"]
            est_vals.append(est)
            routed_vals.append(r["routed_cap_pf"])
        st = _ratio_stats(est_vals, routed_vals)
        if st is None:
            continue
        terms.append(abs(math.log(st["median"])) + abs(math.log(st["total"])))
    if not terms:
        return float("inf")
    return sum(terms) / len(terms)


def _load_joined_cases() -> dict:
    """{case_key: [records]} over the four case-surfaces: gcd,
    picorv32, jpeg.ours, jpeg.ref."""
    cases = {}
    for design, surface in (("gcd", "ours"), ("picorv32", "ours"),
                            ("jpeg", "ours"), ("jpeg", "ref")):
        suffix = f".{surface}" if design == "jpeg" else ""
        path = probe_dir(design) / f"joined.{design}{suffix}.jsonl"
        if not path.is_file():
            raise SystemExit(
                f"missing {path} — run `emit_placement_tree_probe.py "
                f"join {'jpeg --surface ' + surface if design == 'jpeg' else design}` first"
            )
        cases[case_label(design, surface)] = [
            json.loads(line) for line in path.read_text().splitlines() if line
        ]
    return cases


def cmd_calibrate(args) -> int:
    cases = _load_joined_cases()
    grid_path = probe_dir("gcd") / "calibration.grid.jsonl"
    cal = {}
    scored_all = []
    for ctor in CTOR_LABELS:
        t0 = time.monotonic()
        # Coarse grid: alpha 0.5..3.0 step 0.05; kappa 0..1e-4 step 1e-5.
        best = (float("inf"), None, None)
        scored = []
        a = 0.5
        while a <= 3.0001:
            k = 0.0
            while k <= 1.0001e-4:
                s = _case_score(cases, ctor, a, k)
                scored.append({"alpha": round(a, 4), "kappa": k, "score": s})
                if s < best[0]:
                    best = (s, a, k)
                k += 1e-5
            a += 0.05
        # Local refine: alpha +-0.1 step 0.01, kappa +-1e-5 step 1e-6.
        _, a0, k0 = best
        a = max(0.05, a0 - 0.1)
        while a <= a0 + 0.1001:
            k = max(0.0, k0 - 1e-5)
            while k <= k0 + 1.0001e-5:
                s = _case_score(cases, ctor, a, k)
                scored.append({"alpha": round(a, 4), "kappa": round(k, 8),
                               "score": s, "refine": True})
                if s < best[0]:
                    best = (s, a, k)
                k += 1e-6
            a += 0.01
        score, alpha, kappa = best
        cal[ctor] = {
            "alpha": alpha,
            "kappa": kappa,
            "score": score,
        }
        scored_all.extend({"ctor": ctor, **pt} for pt in scored)
        print(f"calibrate {ctor}: alpha={alpha} kappa={kappa} score={score:.4f} "
              f"({len(scored)} grid pts, {time.monotonic() - t0:.1f}s)")

    payload = json.dumps(cal, indent=2, sort_keys=True) + "\n"
    for design in ("gcd", "picorv32", "jpeg"):
        (probe_dir(design) / "calibration.json").write_text(payload)
    with open(grid_path, "w") as f:
        for pt in scored_all:
            f.write(json.dumps(pt, sort_keys=True) + "\n")
    print(f"wrote calibration.json x3 + {grid_path} "
          f"({len(scored_all)} scored points)")
    return 0


# ---------------------------------------------------------------------------
# sweep — caller-bounded (alpha, kappa) grid at the committed score
# ---------------------------------------------------------------------------


def _grid_axis(spec: str, name: str) -> tuple:
    """Parse 'MIN:MAX:STEP' -> (lo, hi, step) floats."""
    parts = spec.split(":")
    if len(parts) != 3:
        raise SystemExit(f"--{name} wants MIN:MAX:STEP, got {spec!r}")
    try:
        lo, hi, step = (float(p) for p in parts)
    except ValueError:
        raise SystemExit(f"--{name} wants numeric MIN:MAX:STEP, got {spec!r}")
    if step <= 0 or hi < lo:
        raise SystemExit(f"--{name} wants 0 < STEP and MIN <= MAX, got {spec!r}")
    return lo, hi, step


def _axis_values(lo: float, hi: float, step: float) -> list:
    """Ascending axis inclusive of MAX within float tolerance — the
    same `while <= bound + eps` idiom as cmd_calibrate's grids."""
    vals = []
    x = lo
    eps = step * 1e-6
    while x <= hi + eps:
        vals.append(x)
        x += step
    return vals


def cmd_sweep(args) -> int:
    cases = _load_joined_cases()
    ctor = args.ctor
    a_lo, a_hi, a_step = _grid_axis(args.alpha, "alpha")
    k_lo, k_hi, k_step = _grid_axis(args.kappa, "kappa")
    alphas = _axis_values(a_lo, a_hi, a_step)
    kappas = _axis_values(k_lo, k_hi, k_step)
    n_pts = len(alphas) * len(kappas)
    if n_pts > 20000:
        raise SystemExit(
            f"grid too large: {len(alphas)} alpha x {len(kappas)} kappa "
            f"= {n_pts} points — keep sweeps ~3k points or fewer"
        )
    t0 = time.monotonic()
    best = (float("inf"), None, None)
    scored = []
    for a in alphas:
        for k in kappas:
            s = _case_score(cases, ctor, a, k)
            scored.append({"ctor": ctor, "alpha": round(a, 6),
                           "kappa": round(k, 10), "score": s})
            if s < best[0]:
                best = (s, a, k)
    score, alpha, kappa = best
    # Round the promoted constants the same way the JSONL records them —
    # the f32 cast in the emit test makes the residue noise anyway.
    alpha_r, kappa_r = round(alpha, 6), round(kappa, 10)
    out = probe_dir("gcd") / (args.out or f"calibration.{ctor}.sweep.jsonl")
    with open(out, "w") as f:
        for pt in scored:
            f.write(json.dumps(pt, sort_keys=True) + "\n")
    print(f"sweep {ctor}: {n_pts} pts ({len(alphas)} alpha x "
          f"{len(kappas)} kappa; alpha {a_lo}..{a_hi} step {a_step}, "
          f"kappa {k_lo}..{k_hi} step {k_step}) "
          f"in {time.monotonic() - t0:.1f}s")
    print(f"winner: alpha={alpha_r} kappa={kappa_r} score={score:.6f}")
    print("top-10:")
    for i, pt in enumerate(sorted(scored, key=lambda p: p["score"])[:10], 1):
        print(f"  {i:2d}. alpha={pt['alpha']} kappa={pt['kappa']} "
              f"score={pt['score']:.6f}")
    print(f"wrote {out} ({n_pts} scored points)")
    if args.promote:
        entry = {"alpha": alpha_r, "kappa": kappa_r, "score": score}
        for design in ("gcd", "picorv32", "jpeg"):
            path = calibration_path(design)
            cal = json.loads(path.read_text())
            cal[ctor] = entry
            path.write_text(json.dumps(cal, indent=2, sort_keys=True) + "\n")
        print(f"promoted {ctor} -> calibration.json x3")
    return 0


# ---------------------------------------------------------------------------
# report — Q1 wirelength ratios, Q2 cap-ratio spread
# ---------------------------------------------------------------------------


def _load_joined_all() -> dict:
    """{case_key: records} for report — same four cases as calibrate."""
    return _load_joined_cases()


def _wl_ratio_dists(cases: dict) -> str:
    """Q1: per ctor x case x fanout bucket — n/median/mean/p10/p90 of
    ctor_wl/routed_wl (units cancel: both sides converted to um)."""
    buckets = optimism.FANOUT_BUCKETS + ["unknown"]
    lines = []
    lines.append("| ctor | case | bucket | n | median | mean | p10 | p90 |")
    lines.append("|---|---|---|---:|---:|---:|---:|---:|")
    for ctor in CTOR_LABELS:
        for case, recs in cases.items():
            for bucket in ["all"] + buckets:
                vals = []
                for r in recs:
                    rw = r["routed_wl_um"]
                    cw = r["ctors"][ctor]["wl_um"]
                    if rw is None or rw <= 0 or cw is None or cw <= 0:
                        continue
                    if bucket != "all" and r["fanout_bucket"] != bucket:
                        continue
                    vals.append(cw / rw)
                if not vals:
                    continue
                vals.sort()
                d = {
                    "n": len(vals),
                    "median": _percentile(vals, 0.5),
                    "mean": sum(vals) / len(vals),
                    "p10": _percentile(vals, 0.1),
                    "p90": _percentile(vals, 0.9),
                }
                lines.append(
                    f"| {ctor} | {case} | {bucket} | {d['n']} | "
                    f"{d['median']:.4f} | {d['mean']:.4f} | "
                    f"{d['p10']:.4f} | {d['p90']:.4f} |"
                )
    return "\n".join(lines)


def _cap_at(rec: dict, ctor: str, alpha: float, kappa: float):
    c = rec["ctors"][ctor]
    if c["w_pf"] is None or rec["routed_cap_pf"] is None:
        return None
    est = alpha * c["w_pf"] + kappa * c["c_pf"]
    if est <= 0 or rec["routed_cap_pf"] <= 0:
        return None
    return rec["routed_cap_pf"] / est


def _cap_ratio_dists(cases: dict, cal: dict) -> str:
    """Q2: per case — each ctor at its own fit, plus pd at shipped
    CALIBRATED and pd at its own fit. Spread = median/p10/p90/max and
    p90/median of cap_ratio; fanout-bucketed medians appended."""
    fits = {c: (cal[c]["alpha"], cal[c]["kappa"]) for c in CTOR_LABELS}
    fits["pd@shipped"] = (CALIBRATED["alpha"], CALIBRATED["kappa"])
    columns = [(c, *fits[c]) for c in CTOR_LABELS] + [("pd@shipped", *fits["pd@shipped"])]
    # pd@own fit is already the `pd` column — label it explicitly in
    # the header note instead of duplicating.
    lines = []
    lines.append("columns: " + ", ".join(
        f"{name}@(a={a},k={k})" for name, a, k in columns))
    lines.append("")
    lines.append("| case | column | n | median | p10 | p90 | max | p90/median |")
    lines.append("|---|---|---:|---:|---:|---:|---:|---:|")
    for case, recs in cases.items():
        for col, alpha, kappa in columns:
            ctor = "pd" if col == "pd@shipped" else col
            vals = [v for v in (_cap_at(r, ctor, alpha, kappa) for r in recs)
                    if v is not None]
            if not vals:
                continue
            vals.sort()
            med = _percentile(vals, 0.5)
            p90 = _percentile(vals, 0.9)
            lines.append(
                f"| {case} | {col} | {len(vals)} | {med:.4f} | "
                f"{_percentile(vals, 0.1):.4f} | {p90:.4f} | {vals[-1]:.4f} | "
                f"{p90 / med:.4f} |"
            )
    lines.append("")
    lines.append("fanout-bucketed cap_ratio medians:")
    lines.append("")
    lines.append("| case | bucket | " + " | ".join(c[0] for c in columns) + " |")
    lines.append("|---|---|" + "---:|" * len(columns))
    buckets = optimism.FANOUT_BUCKETS + ["unknown"]
    for case, recs in cases.items():
        for bucket in buckets:
            sub = [r for r in recs if r["fanout_bucket"] == bucket]
            if not sub:
                continue
            cells = []
            any_val = False
            for col, alpha, kappa in columns:
                ctor = "pd" if col == "pd@shipped" else col
                vals = sorted(v for v in (_cap_at(r, ctor, alpha, kappa) for r in sub)
                              if v is not None)
                if vals:
                    any_val = True
                    cells.append(f"{_percentile(vals, 0.5):.4f} (n={len(vals)})")
                else:
                    cells.append("—")
            if any_val:
                lines.append(f"| {case} | {bucket} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def cmd_report(args) -> int:
    cases = _load_joined_all()
    cal = load_calibration()
    print("## Q1 — ctor wirelength / routed wirelength\n")
    print(_wl_ratio_dists(cases))
    print("\n## Q2 — cap_ratio = routed_cap / (alpha*W + kappa*C)\n")
    print(_cap_ratio_dists(cases, cal))
    return 0


# ---------------------------------------------------------------------------
# sta — per-ctor emitted SPEF vs routed SPEF, endpoint slack deltas
# ---------------------------------------------------------------------------


def cmd_sta(design: str, args) -> int:
    if design not in ("gcd", "picorv32"):
        raise SystemExit("sta phase covers gcd + picorv32 only (jpeg STA leg "
                         "is out of scope — OpenSTA #582)")
    ctor = args.ctor
    placed, sdc = rcprobe.require_inputs(design)
    spef = probe_dir(design) / f"{design}.{ctor}.placement.spef"
    if not spef.is_file():
        raise SystemExit(
            f"missing {spef} — run placement_tree_probe_emit after calibrate"
        )
    routed = rcprobe.default_routed(design, "ours")
    out_dir = probe_dir(design)

    rep_est = rcprobe.run_sta_json(
        design, placed, sdc, out_dir / f"sta.{design}.{ctor}.est.json",
        ["--spef", str(spef)])
    rep_routed = rcprobe.run_sta_json(
        design, placed, sdc, out_dir / f"sta.{design}.{ctor}.routed.json",
        ["--spef", str(routed)])

    def ep_map(rep):
        return {e["pin"]: e for e in rep.get("endpoints", [])}

    ep_e, ep_r = ep_map(rep_est), ep_map(rep_routed)
    common = sorted(set(ep_e) & set(ep_r))
    deltas_max, deltas_min = [], []
    for pin in common:
        a, b = ep_e[pin], ep_r[pin]
        if a.get("max_slack_ns") is not None and b.get("max_slack_ns") is not None:
            deltas_max.append(a["max_slack_ns"] - b["max_slack_ns"])
        if a.get("min_slack_ns") is not None and b.get("min_slack_ns") is not None:
            deltas_min.append(a["min_slack_ns"] - b["min_slack_ns"])

    summary = {
        "design": design,
        "ctor": ctor,
        "inputs": {
            "ctor_spef": rcprobe.file_stamp(spef),
            "routed_spef": rcprobe.file_stamp(routed),
            "placed_def": rcprobe.file_stamp(placed),
        },
        "estimate": {
            "wns_max_ns": rep_est.get("wns_max_ns"),
            "tns_max_ns": rep_est.get("tns_max_ns"),
            "endpoints": len(rep_est.get("endpoints", [])),
        },
        "routed": {
            "wns_max_ns": rep_routed.get("wns_max_ns"),
            "tns_max_ns": rep_routed.get("tns_max_ns"),
            "endpoints": len(rep_routed.get("endpoints", [])),
        },
        "endpoint_join": {
            "common": len(common),
            "only_estimate": len(set(ep_e) - set(ep_r)),
            "only_routed": len(set(ep_r) - set(ep_e)),
            # estimate minus routed: positive = estimate optimistic.
            "delta_max_slack_ns": optimism._dist(deltas_max),
            "delta_min_slack_ns": optimism._dist(deltas_min),
        },
    }
    out = out_dir / f"sta.{design}.{ctor}.json"
    out.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    dm = summary["endpoint_join"]["delta_max_slack_ns"]
    print(f"sta {design}/{ctor}: endpoints joined {len(common)} -> {out}")
    print(f"  delta max_slack (est-routed) ns: median={dm['median']} "
          f"mean={dm['mean']} p90={dm['p90']}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("join", "sta"):
        p = sub.add_parser(name)
        p.add_argument("design", choices=("gcd", "picorv32", "jpeg"))
        if name == "join":
            p.add_argument("--surface", choices=("ours", "ref"),
                           default="ours",
                           help="jpeg routed surface (default ours)")
        else:
            p.add_argument("ctor",
                           choices=CTOR_LABELS + ["pd-shipped"])
    sub.add_parser("calibrate")
    p = sub.add_parser("sweep")
    p.add_argument("--ctor", choices=CTOR_LABELS, required=True)
    p.add_argument("--alpha", required=True, metavar="MIN:MAX:STEP")
    p.add_argument("--kappa", required=True, metavar="MIN:MAX:STEP")
    p.add_argument("--out", help="grid JSONL name "
                   "(default calibration.<ctor>.sweep.jsonl)")
    p.add_argument("--promote", action="store_true",
                   help="write the winner into calibration.json x3")
    sub.add_parser("report")
    args = ap.parse_args()
    if args.cmd == "join":
        return cmd_join(args.design, args)
    if args.cmd == "calibrate":
        return cmd_calibrate(args)
    if args.cmd == "sweep":
        return cmd_sweep(args)
    if args.cmd == "report":
        return cmd_report(args)
    return cmd_sta(args.design, args)


if __name__ == "__main__":
    sys.exit(main())
