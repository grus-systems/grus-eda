# Acceptance — drt-neg-wave-residual

- [ ] Design doc names the post-extension `neg_wave` mechanism
      with numbers: owner moved/recommitted/failed split across
      the extension window, and the cause of the unpaired-net
      blocker-census gap (637/1,051 nets on picorv32 s4).
- [ ] Phase-A counters are observational-only on the attribution
      path (no routing-decision reads added without a Phase-B
      fix consuming them).
- [ ] If a Phase-B fix ships: picorv32 s4 `neg_wave` pins reduced
      vs the 1,406-pin / 442-net baseline without increasing
      unrouted nets (1,051 baseline); class recounts recorded.
- [ ] picorv32 steered-default + gcd s4/default measured; unrouted
      totals recorded, none regressed; BothParties byte-identical
      unless justified and documented.
- [ ] Determinism proven: identical DEF on a repeated run.
- [ ] No new DRC/antenna findings vs same posture pre-change
      (same-rule instance growth on legitimately changed routes
      acceptable if disclosed).
- [ ] `docs/results.md` entry; committed `.log` extracts; E6 /
      status cells updated if residual numbers move. A
      named-residual conclusion with evidence is an acceptable
      outcome if no bounded fix survives measurement.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
