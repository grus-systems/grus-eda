# placement-rc-model: close the same two-error cap composition in placement-stage parasitics

Apply the guide-rc-model lesson to the placement-stage parasitics
estimator: measure whether the same two-error composition (sparse
wire over-charged by the isolated-wire formula, dense regions
under-charged for lack of coupling) exists in the PD-tree estimate,
and correct it with a physically-shaped density-aware capacitance
model calibrated against routed-extraction ground truth. Production
change with before/after measurement.

Public baseline facts (all committed in this repository):

- The guide-rc-model ticket (merged `b2f2f89`, v0.18.28) convicted
  the composition for guide-stage parasitics and fixed it: alpha =
  0.36 isolated-wire scaling plus a density-proportional coupling
  term over a leave-one-out per-(layer, GCell) density field —
  jpeg median guide-vs-routed slack error 41.55 -> 18.98 ns,
  picorv32 0.919 -> 0.210 ns, clock cap ratio 1.31 -> 1.03 with
  signal unmoved. docs/results/2026-12.md holds the full record;
  docs/e4-guides.md section 10.1 documents the model.
- `crates/grus-eda-core/src/sta/parasitics.rs`
  `estimate_placement_parasitics` uses the SAME bare isolated-wire
  LEF formula (`cap_per_sq_um * width + 2 * edge_cap_per_um`) with
  no coupling term — the exact pre-fix state of the guide
  estimator. The guide-rc-model spec explicitly scoped this out:
  "if the same gap exists there it is a follow-up". This is that
  follow-up.
- Ground truth exists: `tests/designs/jpeg/jpeg.routed.spef` +
  `jpeg.placed.def` are committed, and the optimism probe
  methodology (per-net name-join of routed SPEF `*D_NET` totals
  against estimator per-net output) is committed in
  `tests/designs/jpeg/emit_guide_optimism_probe.py` — reusable, not
  to be edited.
- IMPORTANT DIFFERENCE from the guide case: placement trees come
  from the PD constructor, not guide boxes — there is no guide-box
  density input. The density field must be derived from the
  placement trees themselves (attributed tree-segment length per
  region), or another physically-motivated local density measure the
  implementer justifies. Also, at placement time the clock net is
  still an ordinary high-fanout net (pre-CTS), so the clock/signal
  asymmetry may look different from the guide-stage measurement —
  measure, do not assume.

## Direction (guidance, not prescription)

1. Measure first (scratch iteration, no production change): per-net
   cap ratio routed/placement-estimate on jpeg, by net class —
   does the two-error composition exist here, and with what
   magnitudes? Include gcd/picorv32 checks at whatever granularity
   is cheap.
2. Then implement the shaped correction calibrated on that
   measurement — natural candidate is the same alpha-scaling plus
   density coupling structure, but the constants MUST be
   recalibrated for placement trees (topology differs from guide
   boxes; copying the guide constants unmeasured is a defect).
   If the measurement shows the composition does NOT exist at
   placement scale, the correct outcome is a documented negative
   result in docs/results, not a forced change.
3. Any fitted constant documented as calibrated in the relevant
   docs (e3-sta.md or wherever placement parasitics is documented)
   with calibration values and rationale.

## Pre-registered success criteria

1. If a correction is shipped: jpeg placement-estimate-vs-routed
   measurement improves materially on the convicted error axis
   (whatever the measurement in step 1 convicts — cap ratio gap,
   slack error, or both); gcd/picorv32 do not regress beyond noise.
2. The correction is physically shaped (not uniform inflation) —
   demonstrated by per-class or per-bucket numbers in the results
   shard.
3. Resistance/topology guardrails: the PD tree topology, resistor
   values, and pin-attach semantics are untouched — only capacitance
   values may move.
4. If no correction is shipped (negative result): the measurement
   evidence and the reasoning are recorded in docs/results and the
   ticket closes as measurement-only.
5. All existing regression tests pass after any golden regeneration,
   justified by the before/after evidence.

## Non-goals

- No PD-tree topology changes, no FLUTE changes.
- No changes to the guide-stage estimator (already fixed).
- No changes to probe harnesses or committed census JSON files.
  Reuse-by-import is fine; editing them is not. New measurement
  scripts may be added as new files if needed.
- No routed-extraction changes.

## Files

- `crates/grus-eda-core/src/sta/parasitics.rs` (estimator)
- `docs/e3-sta.md` or the document covering placement parasitics
- `docs/results/` monthly shard (measurement + before/after)
- golden test data regeneration as needed
- any NEW measurement scripts under `tests/designs/` if required
