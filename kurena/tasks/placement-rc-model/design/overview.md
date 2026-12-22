# placement-rc-model — design overview

Apply the shipped `guide-rc-model` lesson to the placement-stage
parasitics estimator: measure whether the same two-error cap
composition (sparse wire over-charged by the isolated-wire formula,
dense regions under-charged for lack of coupling) exists in
`estimate_placement_parasitics`, and either ship a calibrated
density-aware cap model or record an honest negative result.

## Evidence

- `guide-rc-model` (merged `b2f2f89`, v0.18.28) convicted the
  composition for guide-stage parasitics and fixed it:
  `wire_cap_scale = 0.36` + `coupling_kappa = 1.15e-4` over a
  leave-one-out per-(layer, GCell) density field. jpeg guide-vs-routed
  slack error 41.55 → 18.98 ns, picorv32 0.919 → 0.210 ns,
  clock cap ratio 1.31 → 1.03 with signal unmoved
  (`docs/results/2026-12.md`, `docs/e4-guides.md` §10.1).
- `estimate_placement_parasitics`
  (`crates/grus-eda-core/src/sta/parasitics.rs:156`) uses the same
  bare isolated-wire LEF formula — `WireRc::from_layer` gives
  `c_pf_per_um = cap_per_sq_um·width + 2·edge_cap_per_um` — with no
  coupling term and no density awareness. This is the exact
  pre-fix state of the guide estimator.
- PD-tree topology is already proven equivalent to OpenROAD's
  placement estimate: `test_pd_edge_multiset_vs_placement_spef` and
  `test_pd_vs_spef_parasitics_agree` assert edge-identical trees and
  per-pin Elmore agreement ≤ 1e-5 / 5e-3 ns against
  `*.routed.spef`. Only cap *values* may move.

## Key differences from the guide case (design drivers)

1. **No guide boxes, no layers.** Placement trees come from the PD
   constructor (`congestion/pdr.rs`) on pin points — segments carry
   no layer and no box. The density field must be derived from the
   placement trees themselves: attributed segment length per GCell.
   The estimator is single-layer (`WireRc` on one layer, default
   `met2`), so the density field is per-GCell, not per-(layer, GCell).
2. **`*.routed.spef` is NOT routed extraction.** `generate_ref.sh`
   produces `tests/designs/<d>/<d>.routed.spef` via OpenROAD's own
   `estimate_parasitics -placement -spef_file` — the reference
   *placement estimate*, despite the filename (confirmed in
   `tests/designs/README.md` and `analysis/tests.rs:581`). Real
   routed ground truth is `<d>.rcx.spef` (OpenRCX
   `extract_parasitics`): committed for gcd, gitignored-but-present
   for picorv32, and for jpeg only inside the guide-accuracy-probe's
   sibling-worktree `runs/` surfaces. The spec's "jpeg.routed.spef is
   ground truth" claim is wrong; `measurement.md` names the correct
   sources.
3. **Pre-CTS clock.** At placement time the clock net is an ordinary
   high-fanout net — the guide-stage clock/signal asymmetry may look
   different. Measure, do not assume.
4. **Hot call path.** `estimate_placement_parasitics` runs inside
   `cts/tree.rs:441` `measure_root` per CTS trial. A full
   `GCellGrid::build` per call would be a serious regression — the
   density field needs grid *geometry* only, extracted cheaply.

## Direction

Measure first, then branch:

- **Step 1 (no production change):** per-net cap-ratio join
  `routed SPEF *D_NET total / placement-estimate *D_NET total` on
  jpeg by net class (clock/signal via the committed probe's
  `is_clock` rule), plus gcd/picorv32 at whatever granularity is
  cheap. New script `tests/designs/emit_placement_rc_probe.py`
  (reuse-by-import from `emit_guide_optimism_probe.py`; outputs under
  gitignored `runs/`).
- **Step 2a (composition exists):** ship a two-term cap model —
  `α` isolated-wire scaling + `κ` density-proportional coupling over
  a leave-one-out per-GCell density field rasterized from the PD
  segments themselves. Constants recalibrated for placement trees;
  copying the guide constants unmeasured is a defect.
- **Step 2b (composition absent):** documented negative result in
  `docs/results/`, no production change, ticket closes
  measurement-only.

## Scope decisions

- **Two terms only — no via term.** PD segments carry no layer, so
  there is no via concept to charge; the guide path's per-implied-via
  `C_via` was evaluated and rejected during its calibration anyway.
- **Density source: PD-segment attribution** (chosen). Rejected:
  pin-cluster density (ignores wire routing), HPWL-bbox density
  (cruder than the actual tree), and reusing guide boxes (none exist
  at this stage).
- **NEUTRAL model escape hatch.** `PlacementCapModel { 1.0, 0.0 }`
  reproduces today's bit-exact behavior; the OpenROAD-equivalence
  tests (`test_pd_vs_spef_parasitics_agree`, the cap-multiset arm of
  `test_pd_edge_multiset_vs_placement_spef`,
  `test_placement_vs_spef_sta_agree`) re-point to it so the
  tree≡SPEF evidence survives the intentional calibrated divergence.
- **Grid geometry, not `GCellGrid::build`.** Extract the
  origin/step/nx/ny computation into a cheap helper in `gcell.rs`;
  the congestion-capacity build stays where it is.

## Doc map

- `model.md` — cap model, density field, two-pass flow, API changes,
  frozen semantics, rejected alternatives.
- `measurement.md` — ground-truth sources, probe script, metrics,
  calibration protocol, acceptance mapping, negative-result branch.
- `tests.md` — affected-test inventory and dispositions, new tests,
  golden regeneration, re-pin policy, fail-proof, verify lanes.
- `steps.md` — ordered work sequence with gates.
- `docs.md` — documentation checklist.
- `revision-2.md` — **authoritative for the post-review bookkeeping
  revision**: the implementation shipped (v0.18.29) and human review
  rejected on three bookkeeping items — `docs/results.md` index
  update, stale pre-calibration comments, `pd_check_failed_nets`
  counting semantics. No re-measurement; numbers/constants/goldens
  stay as committed.

## Files

Expected implementation touch set (repo-relative) — realized by the
shipped commits; the remaining revision-2 bookkeeping touch set is
in `revision-2.md` §Files:

- `crates/grus-eda-core/src/sta/parasitics.rs` — estimator, model,
  density field, tests.
- `crates/grus-eda-core/src/congestion/gcell.rs` — cheap grid-geometry
  extraction shared with `GCellGrid::build`.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — neutral-model
  re-points, `*_PLACEMENT` tolerance re-pins.
- `crates/grus-eda-core/src/cts/mod.rs` — only if CTS assertions need
  re-pins (decision-level numbers may move).
- `tests/designs/emit_placement_rc_probe.py` — NEW measurement script.
- `tests/designs/generate_placement_ours_spef.sh` — NEW golden
  generator (host-side, mirrors `generate_guide_ours_spef.sh`).
- `tests/designs/gcd/gcd.placement.ours.spef`,
  `tests/designs/gcd/gcd.placement.model.caps.txt` — NEW committed
  goldens; picorv32 analogues gitignored.
- `tests/designs/gcd/gcd.cts.ours.def`,
  `tests/designs/gcd/gcd.cts.ours.report.json` — regenerated ONLY if
  CTS decisions move.
- `tests/designs/*/power*` / irdrop goldens — regenerated ONLY if the
  slew/cap deltas move them (audit in tests.md).
- `docs/e3-sta.md`, `docs/results/2026-12.md`, `docs/results.md`,
  `docs/status.md` (conditional), `Cargo.toml` (patch bump).
