# Acceptance

- [ ] `estimate_guide_parasitics` (or its replacement) emits per-net
  capacitance that includes physically-shaped correction terms beyond
  the isolated-wire area+edge model; the chosen terms and any fitted
  constants are documented in docs/e4-guides.md with calibration
  values and rationale.
- [ ] docs/results monthly shard contains the before/after
  measurement from the committed accuracy and optimism probe
  harnesses (fresh legs): jpeg and picorv32 median |max slack error|,
  clock/signal cap ratios, res ratio, via-count ratio — with the
  jpeg improvement, the clock-ratio convergence, the signal-ratio
  shaping constraint, and picorv32 non-regression all explicit.
- [ ] The clock/signal asymmetry is respected: the correction is not
  a uniform capacitance inflation, and the shard numbers demonstrate
  it.
- [ ] Existing regression tests pass, including e2e; golden files
  regenerated in the same commit where behavior changed, with the
  regeneration justified by the before/after evidence.
- [ ] grus-eda remains byte-deterministic across repeated runs.
- [ ] No changes to probe harnesses or committed census JSON files
  (they are historical records).
