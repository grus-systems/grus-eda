# Acceptance

- [ ] `pick_buffer` (or its replacement) selects interior buffer drive
  strength as a function of segment wire geometry, not capacitance
  coverage alone; clkbuf_16-class strength is reachable for interior
  segments when the wire justifies it.
- [ ] `docs/e5-cts.md` documents the new selection rule and why.
- [ ] docs/results monthly shard contains the before/after measurement
  from the committed jpeg and picorv32 CTS probe harnesses (fresh
  legs): arrival stdev, slope, wcs, inserted count, min latency —
  with the jpeg improvement and picorv32 non-regression both explicit.
- [ ] Existing CTS regression tests pass, including e2e skew criteria;
  golden files regenerated in the same commit where behavior changed,
  with the regeneration justified by the before/after evidence.
- [ ] grus-eda cts remains byte-deterministic across repeated runs.
- [ ] No changes to probe harnesses or committed census JSON files
  (they are historical records).
