# Acceptance — drt-neg-attach-stub

- [ ] Design doc names the dominant `neg_attach_stub` refusal
      mechanism with per-pin/per-iteration numbers (not_in_tree
      retryable-ordering vs foreign-gate vs never-reachable).
- [ ] Implemented fix reduces `neg_attach_stub` pins on picorv32
      s4 by a measured amount (state the before/after: 941 pins /
      836 nets baseline) without increasing total unrouted
      (1,452 baseline) on that posture.
- [ ] picorv32 steered-default + gcd s4/default postures measured:
      unrouted totals recorded, none regressed.
- [ ] Determinism proven: identical DEF on a repeated run of at
      least one posture.
- [ ] No new DRC/antenna findings vs the same posture pre-change.
- [ ] `docs/results.md` entry with before/after class tables;
      committed extracts per the `.log` convention.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
