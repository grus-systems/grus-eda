# Acceptance

- [ ] `tests/designs/picorv32/flow_ablation_probe.sh` +
  `emit_flow_ablation_probe.py` implement the three chains (chain-refval,
  chain-guide-iso, chain-cts-iso) exactly as specified, in the pinned
  LibreLane container, with sha256 hash verification of every committed
  input artifact before use and a hard failure on mismatch.
- [ ] chain-refval reproduces the reference chain of the flow-integration
  probe faithfully (same inputs, same stage sequence), and the census
  records the drift comparison against the committed flow-integration
  numbers.
- [ ] chain-guide-iso uses grus-eda-generated guides on the identical
  legalized post-CTS input as chain-refval; chain-cts-iso uses grus-eda
  CTS on the committed reference placement; both chains end in OpenROAD
  `detailed_route` plus the identical post-route analysis surface.
- [ ] `flow_ablation_probe_census.json` is committed and contains, per
  chain: per-stage completion, runtimes, wirelength, DRC and antenna
  censuses, routed skew/latency, WNS/TNS setup+hold; plus the
  decomposition arithmetic (guide effect, cts effect,
  placement-plus-interaction residual) for wirelength, WNS, and TNS with
  the main-effects-only caveat stated.
- [ ] The displacement census of `detailed_placement` on the grus-eda CTS
  output in chain-cts-iso is recorded.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched); the
  existing probe harnesses and censuses are unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  any failed or divergent runs.
