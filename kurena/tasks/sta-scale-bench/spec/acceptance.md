# Acceptance — sta-scale-bench

- [ ] Latch-heavy netlist family synthesized at ≥3 sizes with
      real `dlxtp`/`dlxtn`-class cells; cell/latch/net counts
      recorded per size.
- [ ] `grus-eda sta` wall time + peak RSS per size, zero-wire
      (SPEF leg if run); phase split named where instrumented.
- [ ] Scaling law stated (linear / superlinear-in-latches /
      other) with the borrowing-iteration count evidence;
      ~100k-cell extrapolation labeled as extrapolation.
- [ ] `docs/results.md` + `docs/benchmarks.md` updated; fixture
      regeneration documented.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass (bench artifacts don't break the suite).
