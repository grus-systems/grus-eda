# Acceptance — drt-neg-wave-blockers

- [ ] Design doc names the dominant `neg_wave` mechanism with
      per-pin/per-iteration numbers: owner-net identity of the
      wave-killing marks, committed-vs-soft split, and overlap
      with the attach-blocker owner sets.
- [ ] Wave-death blocker records carry owner net identity
      (observational path added in Phase A; probe pairing and
      existing class counts preserved).
- [ ] Implemented fix reduces `neg_wave` pins on picorv32 s4 by a
      measured amount (baseline 1,499 pins / 521 nets) without
      increasing unrouted nets (1,091 baseline) on that posture.
- [ ] picorv32 steered-default + gcd s4/default postures measured:
      unrouted totals recorded, none regressed; BothParties
      byte-identical unless the design justifies and documents a
      deliberate change.
- [ ] Determinism proven: identical DEF on a repeated run of at
      least one posture.
- [ ] No new DRC/antenna findings vs the same posture pre-change
      (same-rule instance growth on a legitimately changed route
      is acceptable if disclosed, per card #135 precedent).
- [ ] `docs/results.md` entry with before/after class tables;
      committed extracts per the `.log` convention; E6/status
      cells updated if residual numbers move.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
