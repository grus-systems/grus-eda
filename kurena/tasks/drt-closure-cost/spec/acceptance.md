# Acceptance — drt-closure-cost

- [ ] Design doc attributes the closure cost with numbers:
      `closure_calls` volume vs OFF, per-call breakdown
      (`scan_stub` / `attach_verdict` / `probe_collisions` /
      candidate sort), concentration on specific nets or pins,
      and the mechanism by which steering inflates it.
- [ ] Bounded fix implemented per the attribution; change sites
      confined to the closure/attach path (`try_pin_paint`,
      `scan_stub`, candidate enumeration) or justified elsewhere.
- [ ] `wave_steer=false` and `OccMode::Disabled` byte-identical
      (digest pins hold); determinism + rayon contracts intact.
- [ ] picorv32 same-session steered A/B recorded: `route_ms`,
      phase sums (wave/closure/search), `closure_calls`, unrouted
      census, peak RSS — artifacts committed incrementally per leg.
- [ ] gcd smoke leg green; results.md entries for every leg run.
- [ ] Posture decision documented (default-on / opt-in /
      negative) with the BP/BO `route_ms` ratio vs the ≤1.5×
      bound and the census delta.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
