# Acceptance — drt-attach-refusal-census

- [ ] Every `try_pin_paint` invocation records a terminal outcome
      (attached elem kind / refused reason) for its LAST call,
      keyed per pin; the hard iteration's `prov_enabled=false`
      population is distinguished from soft-iter gate-off skips.
- [ ] Refusal reasons distinguish at least: candidate-empty with
      skip-reason breakdown (immovable / foreign-gate-off /
      mask-skip / tried / non-adjacent / missing-window) and
      `reject_exhausted` from `close_self_spacing`.
- [ ] A cross-tab of probe `RootCause` × attach refusal reason is
      printed for pins of nets unrouted at route end, on BOTH gcd
      and picorv32, reproducible via committed commands.
- [ ] `docs/results.md` dated entry contains the cross-tab, the
      per-reason fraction of `neg_attach_stub` pins, and an explicit
      verdict on remaining attach-side headroom with named
      follow-up ticket(s) or a plain "exhausted" statement.
- [ ] Routed output byte-identical (route digests, `iter_prov`,
      `iter_progress`, goldens unchanged; `GCD_OCC_OFF_DIGEST`
      holds); census is observational only — no routing decision
      reads it.
- [ ] `cargo test --workspace --profile verify` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass;
      new census logic has unit pins in `tests/drt.rs`.
