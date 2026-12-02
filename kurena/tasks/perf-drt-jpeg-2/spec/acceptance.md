# Acceptance — perf-drt-jpeg-2

- [ ] jpeg re-baselined on the steered + closure-fixed build:
      per-iter phase split, `cl_*` counters, `steer_paid`,
      `pq_pops`, `hard top` table, RSS — results.md entries per
      completed leg, extracts committed incrementally.
- [ ] Old serial-hard-arm stall status determined explicitly
      (reproduces / resolved by closure fix / different shape).
- [ ] Straggler-bound makespan attacked per design doc: either
      an output-invariant speedup with measured wall delta, or
      a named residual with the per-net evidence.
- [ ] Negotiation tail (`bad`/`failed` series on steered
      baseline) attributed to a mechanism or named residual.
- [ ] `--no-wave-steer` / `OccMode::Disabled` byte-identical;
      determinism + rayon contracts intact.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
