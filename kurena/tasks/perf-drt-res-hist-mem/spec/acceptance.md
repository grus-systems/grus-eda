# Acceptance — perf-drt-res-hist-mem

- [ ] Design doc names the dominant memory consumer(s) with
      measured per-structure/per-iteration numbers (not guesses).
- [ ] picorv32 `--res-hist-step 4 --ripup-mode displacer` either
      completes on the 16 GB host or a documented RAM floor is
      established; unrouted census + route_ms recorded in
      `docs/results.md`.
- [ ] Fix is output-invariant: DEF digest / census / work counters
      identical on gcd (and picorv32 where reachable).
- [ ] gcd s4 numbers remain ~53 unrouted / ~5 s route_ms (no
      regression on the design that already worked).
- [ ] `cargo test --workspace --profile verify` + clippy pass.
