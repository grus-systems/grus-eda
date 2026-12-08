# acceptance: drt-blocker-ext-w4-postb1

- [ ] Design doc commits the K1–K5 decision gate (w4 template)
      with the `G3_p` reference derivation justified **before**
      candidate legs run.
- [ ] Same-session baseline (`=3`) and candidate (`=4`) legs on
      picorv32 s4+displacer and gcd s4+displacer; picorv32 +
      gcd default non-regression legs.
- [ ] Window-4 fire confirmed or refuted per posture via
      `WE|`/iter census (`fired_iter`, owner counts).
- [ ] Explicit K5 answer: `G4_p` vs `G3_p/4` per fired posture,
      with the reference's provenance stated.
- [ ] Outcome is keep-4 (all K pass) or revert-to-3 (final tree
      byte-identical to v0.18.17); either way `docs/results.md`
      records the full measurement table.
- [ ] Unrouted nets non-increasing on every measured posture;
      BothParties digests/xxh3 byte-identical.
- [ ] Determinism: identical digests across 2 processes per
      changed posture.
- [ ] DRC findings + antenna vs baseline DEFs, same-rule deltas
      disclosed.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green; prove-red for re-pins.
- [ ] Long legs in main checkout `runs/` only; `.log` extracts
      committed per convention.
