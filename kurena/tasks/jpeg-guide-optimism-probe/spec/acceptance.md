# Acceptance

- [ ] `guide_optimism_probe.sh` + `emit_guide_optimism_probe.py`
  extract per-net geometric ground truth (wirelength per layer, via
  counts) from the routed DEFs of both chains, per-net guide-implied
  wirelength from the guide files, and per-net RC from both the
  guide-stage and routed SPEFs, with sha256 verification of every
  committed input and hash-verified reuse of prior artifacts.
- [ ] `guide_optimism_probe_census.json` is committed and contains,
  per chain: the wirelength-ratio distributions of question 1 by net
  class, the layer-usage divergence of question 2, the via evidence
  of question 3, the RC comparison of question 4, the clock-versus-
  signal decomposition of question 5, the engine contrast of question
  6, and first_blocking_class with evidence if any stage fails.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  divergent or unexpected values.
