# Acceptance — drt-blocker-ext-w3

- [ ] Design doc states the keep-3-vs-revert decision rule and
      the route_ms budget justification *before* measurement.
- [ ] picorv32 s4 + gcd s4 re-measured with
      `ATTACH_EXT_MAX_WINDOWS = 3`: whether a third window
      actually fired is recorded (fired_iter, owners, moved/
      recommitted/failed per window via `WE|` census).
- [ ] unrouted nets/pins + `route_ms` before/after recorded;
      marginal gain per added window time stated numerically.
- [ ] picorv32 steered-default + gcd default byte-identical
      (gate untouched) — digests or logs as evidence.
- [ ] Final tree ships either `ATTACH_EXT_MAX_WINDOWS = 3` with
      measured justification, or `= 2` with the "measured sweet
      spot" conclusion recorded in `docs/results.md`.
- [ ] Determinism proven on at least one posture.
- [ ] No new DRC/antenna findings vs same-posture pre-change
      DEF (same-rule instance growth on legitimately changed
      routes acceptable if disclosed).
- [ ] `docs/results.md` entry; committed `.log` extracts;
      `cargo test --workspace --profile verify` + clippy pass.
