# Acceptance — perf-drt-jpeg

- [ ] Phase-split profile recorded (build / soft iters / hard
      arm / emit) with numbers and the leg used (full run,
      truncated, or timing-line reconstruction) justified.
- [ ] Top time sink(s) named with evidence — not assumed.
- [ ] Implemented fix keeps output byte-identical on every
      touched design (digests, goldens, unrouted census); speed
      gain measured and recorded, or an honest "irreducible"
      verdict with the profile.
- [ ] gcd + picorv32 regression legs show no wall-time or
      output regression; determinism pins hold.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
