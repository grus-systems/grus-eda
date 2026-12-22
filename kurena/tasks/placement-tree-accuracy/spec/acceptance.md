# Acceptance

- [ ] docs/results monthly shard answers the pre-registered questions
  with numbers: per-constructor wirelength ratios vs routed (jpeg +
  picorv32 + gcd, fanout-bucketed), per-constructor cap-ratio spread
  with per-constructor recentered calibration, STA slack error per
  constructor, runtime cost per constructor.
- [ ] EITHER a constructor switch ships with mandatory alpha/kappa
  recalibration documented with rationale, before/after spread
  improvement, runtime justification, and no gcd/picorv32 regression
  — OR the negative result is documented with the evidence and no
  production change is made.
- [ ] E1 congestion tree choice and congestion ranking are untouched.
- [ ] Existing regression tests pass; golden regeneration in the same
  commit as behavior change, justified by before/after evidence.
- [ ] Byte-determinism preserved across repeated runs.
- [ ] No edits to committed census JSONs; existing probe harnesses
  not invalidated.
