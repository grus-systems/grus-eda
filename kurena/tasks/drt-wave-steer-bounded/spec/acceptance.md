# Acceptance — drt-wave-steer-bounded

- [ ] Design doc evaluates bounded-surcharge / windowed /
      iteration-scoping and names the structural cost bound
      (frontier size or settle count), not just the price level.
- [ ] Implemented per design; `wave_steer=false` and
      `OccMode::Disabled` byte-identical (digest pins hold);
      determinism + rayon contracts intact.
- [ ] gcd + picorv32 same-session A/B recorded: unrouted census,
      `route_ms`, iter tails, peak RSS, probe negotiation-share
      delta — artifacts committed incrementally per leg.
- [ ] Posture decision documented (default-on / opt-in /
      negative); default unchanged unless the ≤1.5× `route_ms`
      bound is met with the census benefit retained.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
