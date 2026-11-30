# Acceptance — sta-latch-borrow-prop

- [ ] Root cause named with code evidence (which arrival state
      is missing/reused on the borrow-launch path) in
      `docs/results.md` or the design doc.
- [ ] `latch_parasitic` strict golden tests un-ignored and
      green, OR residual re-pinned with lineage; field-mismatch
      counts before/after recorded (baseline 27 zero-wire /
      101 SPEF).
- [ ] WNS/TNS/hold-violation deltas vs OpenSTA recorded;
      `u_la3/D`-class arrivals no longer ~2× late.
- [ ] `eval_setup` min-extreme slew reuse fixed or named.
- [ ] All other `sta_edge/*` fixtures + workspace tests stay
      green; `cargo test --workspace --profile verify` and
      clippy `-D warnings` pass.
