# guide-rc-model: close the clock-capacitance under-modeling in guide-stage parasitics

Change the E4.4 guide-stage RC estimator so that per-net capacitance
matches routed-extraction reality — production change with
before/after measurement on the committed accuracy/optimism probe
harnesses. The optimism probe decomposed the systematic guide-STA
optimism and convicted the capacitance model, not topology and not
wirelength. This ticket implements the correction.

Public baseline facts (all committed in this repository):

- `tests/designs/jpeg/guide_optimism_probe_census.json`: routed clock
  capacitance is 30-40% higher than the guide-stage estimate (cap
  ratio routed/guide median 1.31 chain-ours / 1.40 chain-ref; totals
  7.9 -> 11.1 pF) — this alone explains the uniform ~15% clock
  latency growth after routing measured in
  `tests/designs/jpeg/guide_accuracy_probe_census.json` (lat_min
  shift -0.164 ns). Signal-net capacitance ratios sit near or below
  1.0 (0.88-1.02 depending on engine) — the correction must be
  shaped so it closes the clock gap WITHOUT pushing signal nets
  further into overestimation.
- Same census: resistance goes the other way (res ratio median
  0.65-0.67 — guides overestimate R, partly because actual routing
  escapes to lower-resistance upper layers), and via counts are
  undercounted 2x by the guide-implied model (routed mean 7.1 vs
  implied 3.9 vias per net). Total wirelength is accurate (ratio
  1.03) — length is NOT the error.
- `crates/grus-eda-core/src/sta/parasitics.rs`
  `estimate_guide_parasitics` currently: wire capacitance is the
  isolated-wire area+edge term per layer
  (`cap_per_sq_um * width + 2 * edge_cap_per_um`); vias contribute
  resistance ONLY — no via capacitance term exists; no
  coupling/fringe inflation beyond the LEF edge term; via counts come
  from guide-box topology, which the census shows undercounts actual
  routing 2x.
- Accuracy-probe baseline errors to beat (median |max slack error|,
  guide-stage estimate versus final routed STA): jpeg 41.5 ns,
  picorv32 0.92 ns — both already 2x better than the reference
  engine; this ticket attacks the residual systematic optimism.

## Direction (guidance, not prescription)

The implementer chooses the exact model terms; the design constraint
is that the correction must be physically shaped, not a uniform
inflation. Natural candidates, to be combined or rejected based on
scratch-build iteration against the measured ratios:

1. A per-via capacitance term (absent today), scaled by a realistic
   via-count estimate — vias are undercounted 2x and clock nets are
   via-dense, which is a candidate explanation for why the cap gap
   concentrates in clock nets while signal nets do not show it.
2. A fringe/coupling capacitance component beyond the isolated-wire
   edge term, if via capacitance alone cannot close the gap.
3. Via-count estimation correction (the 2x undercount is measured
   ground truth).

Any fitted constant must be documented as calibrated against the
committed census measurements, with the calibration values and
rationale written in docs/e4-guides.md. Do not copy OpenROAD or
OpenSTA code (OpenROAD BSD reading permitted, implementations are our
own; OpenSTA GPL must not be read).

## Pre-registered success criteria

Measured via the existing committed probe harnesses (fresh legs; the
accuracy probe measures slack errors, the optimism probe measures the
cap/res/via ratios — both re-run; census JSONs are historical records
and must not be edited):

1. jpeg median |max slack error| drops materially from 41.5 ns (no
   fixed pass threshold — the before/after delta is the evidence).
2. Clock cap ratio (routed/guide) moves materially toward 1.0 from
   1.31 — the direct calibration target.
3. Signal-net cap ratio does not regress: if it currently sits below
   1.0 it must not move further down materially; the clock/signal
   asymmetry is the shaping constraint.
4. picorv32 median error (0.92 ns) does not regress beyond noise.
5. Res ratio guardrail: does not move materially further below the
   current 0.65-0.67 (the correction must not make the resistance
   overestimate worse).
6. All existing regression tests pass after golden regeneration; the
   regeneration is justified by the before/after evidence.

## Non-goals

- No guide topology or global-routing construction changes — this
  ticket is the parasitics model only.
- No placement-stage (`estimate_placement_parasitics` PD-tree)
  changes — scope is the guide-stage estimator; if the same gap
  exists there it is a follow-up.
- No detailed-routing changes.
- No changes to probe harnesses or committed census JSON files. New
  before/after evidence goes into the docs/results monthly shard.

## Files

- `crates/grus-eda-core/src/sta/parasitics.rs` (estimator)
- `crates/grus-eda-core/src/tech_db.rs` (if new tech constants are
  surfaced)
- `docs/e4-guides.md` (model documentation, calibration record)
- `docs/results/` monthly shard (before/after measurement)
- golden test data regeneration as needed

