# Acceptance — sta-latch-parasitic

- [ ] Fixture committed: latch-dominant sky130 DEF + SDC + SPEF
      + `generate_ref.sh` + OpenSTA `.reference.json`, following
      the `sta_edge/*` pattern.
- [ ] `dlclkp` ICG verified: absent from `unmapped_cells` (or
      divergence from OpenSTA named), propagated-clock treatment
      correct.
- [ ] Our `sta` vs OpenSTA within the fixture tolerance on WNS/
      TNS and sampled latch-D endpoints; coupling-cap effect
      proven nonzero.
- [ ] Borrowing iteration count + fixture wall time recorded.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
