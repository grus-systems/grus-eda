# Acceptance

- [ ] docs/results monthly shard contains the refined sweep table
  around the (1.04, 5.7e-5) valley and the before/after evidence:
  picorv32 slack error improvement explicit, jpeg/gcd non-regression
  explicit.
- [ ] Shipped CALIBRATED constants are the refined-sweep winner by
  the committed score, or the divergence is justified in the shard.
- [ ] Goldens regenerated in the same commit as the constant change,
  justified by the evidence; regression tests pass.
- [ ] NEUTRAL behavior bit-exact unchanged; byte-determinism
  preserved.
- [ ] No topology or estimator-structure changes; no census edits.
