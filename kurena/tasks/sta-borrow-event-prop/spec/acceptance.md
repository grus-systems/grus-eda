# Acceptance — sta-borrow-event-prop

- [ ] Borrow-cone census recorded in `docs/results.md`: events
      per (pin, polarity) on `latch_parasitic` zero-wire + SPEF,
      cone size on `latchscale`; `EVENT_CAP` justified by data.
- [ ] `ArrivalEvent` side-channel implemented per
      `design/{mechanism,api}.md`: cone membership, origin ids,
      `merge_event`, cap pruning retaining extremes; borrow arm
      and endpoint scoring consume events on cone pins only.
- [ ] `latch_parasitic` strict golden tests un-ignored and green,
      OR residual re-pinned with lineage; before/after
      field-mismatch counts recorded (baseline 27 zero-wire /
      101 SPEF); `u_la3/D`-class arrivals no longer ~2× late.
- [ ] WNS/TNS/hold deltas vs OpenSTA recorded; sta wall time
      delta recorded.
- [ ] All other `sta_edge/*` fixtures + workspace tests stay
      green; `eval_setup` slew reuse fixed or named;
      `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
