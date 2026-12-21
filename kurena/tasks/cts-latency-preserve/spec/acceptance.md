# Acceptance

- [ ] docs/results monthly shard contains the experiment table for
  questions 1-3: latency decomposition by level, threshold-scan or
  configuration-scan evidence on both jpeg and picorv32 (stdev, slope,
  lat_min, inserted count per configuration), including negative
  results.
- [ ] EITHER: a production change implementing a dominating
  configuration, with jpeg stdev/slope not regressed versus the
  v0.18.27 baseline AND picorv32 lat_min materially recovered toward
  0.725 ns, verified through the committed probe harnesses with
  before/after evidence; OR: a documented negative result in
  docs/e5-cts.md explaining the intrinsic tradeoff with the full
  experiment table as evidence.
- [ ] Existing CTS regression tests pass; any golden changes justified
  in the same commit.
- [ ] No changes to probe harnesses or committed census JSON files.
