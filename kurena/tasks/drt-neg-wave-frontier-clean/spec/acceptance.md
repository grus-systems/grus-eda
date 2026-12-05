# Acceptance — drt-neg-wave-frontier-clean

- [ ] Design doc names the `frontier_clean` wave-death mechanism
      with per-pin/per-iteration numbers on picorv32 s4 (344-pin
      baseline) — budget exhaustion vs all-seen topology vs
      postmortem miscount vs other, with the evidence.
- [ ] If the mechanism is a postmortem/census miscount, the
      census is corrected and `frontier_clean` recounts reflect
      the true class (evidence: before/after `WX|` buckets).
- [ ] If a bounded routing fix ships: picorv32 s4 unrouted nets
      must not increase (790 baseline) and the affected class
      recounts are recorded; gcd s4 + default postures measured,
      none regressed; BothParties byte-identical unless justified.
- [ ] Determinism proven if routing output changed.
- [ ] No new DRC/antenna findings vs same-posture pre-change DEF.
- [ ] `docs/results.md` entry; committed `.log` extracts; a
      named-residual conclusion with evidence is acceptable if
      no bounded fix survives.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
