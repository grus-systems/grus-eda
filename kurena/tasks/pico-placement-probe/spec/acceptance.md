# Acceptance

- [ ] `tests/designs/picorv32/placement_probe.sh` +
  `emit_placement_probe.py` implement chain-P (grus-eda place →
  TritonCTS → detailed_placement → global_route → detailed_route) and
  the Part-2 placement-quality comparison in the pinned LibreLane
  container, with sha256 verification of every committed input artifact
  and a hard failure on mismatch.
- [ ] Whether TritonCTS accepts grus-eda's placement is answered
  explicitly with evidence; if it fails, the census records the blocking
  class and evidence instead of degrading silently.
- [ ] `placement_probe_census.json` is committed and contains: chain-P
  per-stage completion, runtimes, wirelength, DRC/antenna censuses,
  routed skew/latency, WNS/TNS; the placement main effect per metric
  against the committed chain-refval baseline (provenance recorded);
  the interaction-term arithmetic with its additivity caveat; and the
  Part-2 per-net HPWL distribution and bin-density comparisons.
- [ ] The `detailed_placement` displacement census on the chain-P
  post-CTS output is recorded.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  any failed or divergent runs.
