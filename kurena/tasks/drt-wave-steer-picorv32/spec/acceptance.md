# Acceptance — drt-wave-steer-picorv32

- [ ] picorv32 A/B measured: `--wave-steer` on vs off —
      unrouted census, `route_ms`, `iter_prov`/`iter_progress`,
      peak RSS, probe negotiation-share delta; artifacts
      committed incrementally per leg.
- [ ] If signal exists: knob sweep (gcd → picorv32 confirm)
      with the chosen values recorded; if not, the negative
      result is recorded with the same numbers.
- [ ] Posture decision documented (default-on / opt-in /
      negative) with the evidence; default unchanged unless
      justified.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
