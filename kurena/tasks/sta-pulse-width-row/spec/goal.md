# sta-pulse-width-row: emit min_pulse_width checks on sequential cells only

Follow-up to `sta-spef-strict` workstream B. OpenSTA reports
pulse checks only on sequential cells; our `build_graph` emits
`PulseWidthCheck` for every cell carrying `min_pulse_width` arcs,
which adds one spurious row on `latch_parasitic` (`u_icg/CLK`
low, a `clock_gating_integrated_cell`) — `pulse_width` row count
22 vs OpenSTA's 21 in both zero_wire and spef modes.

The fix is **fully determined** in
`kurena/tasks/sta-spef-strict/design/mechanism.md` §B: in
`build_graph`'s arc dispatch (~L1635), emit `PulseWidthCheck`
only when `lib_cell.is_sequential || lib_cell.is_latch`; otherwise
count the arc in `recognized_check_arcs["MinPulseWidth"]` like the
non-clock-net retain drop (~L1840–1850). The
`pulse_row_count`/`pulse_width_checks` consumers key off the
retained list and need no change. The rejected alternative
(`clock_gating_integrated_cell` schema change) is documented in
the design — do not revisit it.

## Scope

1. Implement the §B change exactly as specified.
2. Verify `pulse_width` row count is 21 in both modes on
   `latch_parasitic`; confirm `u_icg/CLK` produces no row and the
   `recognized_check_arcs` counter reflects the drop.
3. Regression: full `sta_edge/*` suite + design-level STA goldens
   unchanged (no other fixture should gain/lose pulse rows —
   verify the census).

## Hard constraints

- No golden edits. Determinism preserved.
- `cargo test --workspace --profile verify` + clippy `-D warnings`.
