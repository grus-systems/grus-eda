# Acceptance — drt-blocker-ext-w4

- [ ] Design doc states the keep-4-vs-revert decision rule and
      route_ms budget before measurement.
- [ ] picorv32 s4 + gcd s4 re-measured with
      `ATTACH_EXT_MAX_WINDOWS = 4`: whether a fourth window fired
      (fired_iter=20) recorded with per-window owner outcomes.
- [ ] unrouted nets/pins + `route_ms` before/after; marginal
      gain per added window time stated numerically.
- [ ] picorv32 steered-default + gcd default byte-identical.
- [ ] Final tree ships `ATTACH_EXT_MAX_WINDOWS = 4` with
      justification, or `= 3` with the measured-sweet-spot
      conclusion in `docs/results.md`.
- [ ] Determinism proven on at least one posture.
- [ ] No new DRC/antenna findings vs same-posture pre-change
      DEF (same-rule instance growth on legitimately changed
      routes acceptable if disclosed).
- [ ] `docs/results.md` entry; committed `.log` extracts;
      `cargo test --workspace --profile verify` + clippy pass.
