# Acceptance — n7-power-gap

- [ ] Gap decomposition table in `docs/results.md`: our N7 total
      vs OpenSTA per-instance feed on gcd + picorv32, split by
      power group and attributed to the named residuals with
      measured contributions — recorded BEFORE fixes.
- [ ] At least one named residual closed or materially reduced,
      with before/after `inst_feed_total_w` deltas (current:
      −72.5% gcd / −43.5% picorv32); microbenchmarks (`mb`,
      `mbw`, `mba`) show no regression vs their recorded
      tolerances.
- [ ] E8 `irdrop.rs` gate re-run; worst-drop/per-pin deltas
      before/after recorded (feed improvement should show up as
      smaller voltage deltas).
- [ ] Remaining gap honestly named in `docs/status.md`/results.md
      — no tolerance widening, no unmeasured claims.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
