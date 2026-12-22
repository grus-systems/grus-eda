# Acceptance

- [ ] docs/results monthly shard contains the placement-stage
  measurement (per-net cap ratio routed/placement-estimate on jpeg
  by net class, plus gcd/picorv32 checks): whether the two-error
  composition exists at placement scale is answered with numbers.
- [ ] EITHER the shipped correction is physically shaped and
  calibrated on that measurement (constants recalibrated for
  placement trees, documented with rationale), with before/after
  evidence showing material improvement on the convicted axis and
  no gcd/picorv32 regression — OR the negative result is documented
  with the measurement evidence and no production change is made.
- [ ] PD-tree topology, resistor values, and pin-attach semantics
  are untouched (guardrail numbers bit-identical or structurally
  unchanged); only capacitance values move.
- [ ] Existing regression tests pass; any golden regeneration is in
  the same commit as the behavior change and justified by the
  before/after evidence.
- [ ] grus-eda remains byte-deterministic across repeated runs.
- [ ] No edits to existing probe harnesses or committed census JSON
  files.
