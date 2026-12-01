# Acceptance — cts-pin-balance

- [ ] Diagnosis recorded in `docs/results.md`: the +34.4 ps skew
      gap decomposed into wire-RC / buffer-delay / dummy-load
      contributions with numbers, BEFORE the fix is chosen.
- [ ] picorv32 skew within `max(25 ps, 25%)` of the reference
      spread (36.209 ps → bound ≈ 45.3 ps; current 70.563 ps),
      OR an honest named residual with the measured floor.
- [ ] gcd skew does not regress (currently 2.150 vs 1.372 ps,
      inside bound); buffer census + HPWL proxy reported.
- [ ] Per-endpoint STA residuals re-measured; any floor
      re-pin (`PICORV32_CTS_SKEW_ABS_NS` etc.) recorded with
      lineage in results.md.
- [ ] Determinism preserved; `cargo test --workspace --profile
      verify` and clippy `-D warnings` pass.
