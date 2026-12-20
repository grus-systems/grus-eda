# Acceptance

- [ ] `tests/designs/jpeg/flow_probe.sh` + `emit_flow_probe.py` implement
  both chains in the pinned LibreLane container: chain-ours (grus-eda
  place → cts → detailed_placement → guide → OpenROAD read_guides +
  detailed_route) and chain-ref (committed jpeg.placed.def → TritonCTS
  generated deterministically in-probe → detailed_placement →
  global_route → detailed_route), with sha256 verification of every
  committed input and a hard failure on mismatch.
- [ ] No harness-imposed timeout misclassifies a slow-running detailed
  route as a failure; runtime is measured, not bounded.
- [ ] `flow_probe_census.json` is committed and contains, per chain:
  per-stage completion, runtimes, wirelength, DRC/antenna censuses,
  routed skew/latency, WNS/TNS, the detailed_placement displacement
  census, the TritonCTS output hash, and first_blocking_class with
  evidence.
- [ ] The reference-chain CTS generation is exactly one committed Tcl
  script run in the pinned container — no hand-edits.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  any failed or divergent runs.
