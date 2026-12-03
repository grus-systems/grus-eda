# Acceptance — sta-pulse-width-row

- [ ] `PulseWidthCheck` emitted only for sequential/latch cells;
      non-sequential `min_pulse_width` arcs counted in
      `recognized_check_arcs["MinPulseWidth"]`.
- [ ] `latch_parasitic` `pulse_width` row count 21 in both
      zero_wire and spef modes (was 22); `u_icg/CLK` row gone.
- [ ] No pulse-row changes on any other `sta_edge/*` fixture or
      design-level STA golden.
- [ ] `docs/results.md` entry with before/after row counts.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
