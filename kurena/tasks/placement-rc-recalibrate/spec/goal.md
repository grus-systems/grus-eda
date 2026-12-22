# placement-rc-recalibrate: ship the better PD optimum found by the wider grid

Small production recalibration ticket. The placement-tree-accuracy
measurement (merged, docs/results/2026-12.md) discovered as a side
finding that the original placement-rc-model sweep grid was too
narrow: on the identical score and population, a wider grid finds a
strictly better PD optimum at (alpha, kappa) = (1.04, 5.7e-5) versus
the shipped CALIBRATED = (1.4, 3e-5). It was correctly not shipped
there as out of scope. This ticket ships the recalibration.

Public baseline facts (all committed in this repository):

- docs/results/2026-12.md placement-tree-accuracy entry: score table
  reproducing the shipped point exactly (0.1468) and the wider-grid
  optimum (1.04, 5.7e-5, score ~0.13 or better — see entry). The
  measured consequence at the Q3 level: pd @ own-fit (1.04, 5.7e-5)
  picorv32 median slack error 0.145 ns versus pd @ shipped 0.261 ns;
  gcd both within noise of each other.
- The calibration score definition, populations, and harness
  (emit_placement_tree_probe.py / emit_placement_rc_probe.py) are
  committed and reused — no new measurement infrastructure should be
  needed.
- PlacementCapModel::CALIBRATED in
  crates/grus-eda-core/src/sta/parasitics.rs is the single constant
  site; NEUTRAL stays {1.0, 0.0} untouched.

## Direction

1. Refine the sweep around the (1.04, 5.7e-5) valley with the
   committed harness/score before picking the shipped point — the
   wider grid point is the starting evidence, not necessarily the
   optimum; document the refined table in the results shard.
2. Ship the winning constants as CALIBRATED with the calibration
   record updated (docs + code comment pointers).
3. Regenerate affected goldens in the same commit with justification
   from before/after evidence.

## Pre-registered success criteria

1. picorv32 median slack error improves materially toward the
   measured 0.145 ns own-fit level from 0.261 ns.
2. jpeg/gcd do not regress beyond noise on cap-ratio spread and
   slack error.
3. The shipped point is the best of the refined sweep by the
   committed score — or the reason a different point ships is
   documented.
4. All regression tests pass; byte-determinism preserved; NEUTRAL
   bit-exact behavior unchanged.

## Non-goals

- No topology changes (PD stays — measured closed).
- No estimator structure changes, no density-field changes.
- No guide-stage changes.
- No edits to committed census JSONs or probe-harness invalidation.

## Files

- `crates/grus-eda-core/src/sta/parasitics.rs` (constants + comment)
- `docs/results/` monthly shard (refined sweep + before/after)
- relevant docs calibration record updates
- golden test data regeneration as needed
