# sta-pulse-width-row — overview

Emit `PulseWidthCheck` only for sequential/latch cells. Follow-up to
`sta-spef-strict` workstream B — the fix was fully determined there
(`kurena/tasks/sta-spef-strict/design/mechanism.md` §B,
`api.md` §1) and is implemented here unchanged.

## Problem

`build_graph`'s arc dispatch collects every `min_pulse_width` arc
into `graph.pulse_width_checks`; the clock-network `retain` (~L1840)
then drops only arcs whose pin is off the clock nets. OpenSTA reports
pulse checks **only on sequential cells**, so a non-sequential cell
whose `min_pulse_width` pin sits on a clock net still produces a
spurious row:

- `sta_edge/latch_parasitic`: `u_icg` is `sky130_fd_sc_hd__dlclkp_1`
  (a `clock_gating_integrated_cell`, neither `ff()` nor `latch()` in
  Liberty). Its single `min_pulse_width` arc — `CLK -> CLK`,
  `fall_constraint` only — yields one extra `(low)` row: ours 22 vs
  OpenSTA 21 in both `zero_wire` and `spef` modes.
- `sta_edge/clock_gate`: same cell on `u_icg/CLK` (net `c1` is a
  clock net via the `clkbuf -> gate -> flop CLK` walk). Its golden
  never collects `report_pulse_width_checks`, so no comparison
  observes the row — but our report carries it today and drops it
  under this fix. Same OpenSTA-divergent class, so this is
  convergence, not regression.

## Fix

In `build_graph` (~L1635), gate the `TimingType::MinPulseWidth` arm
on `lib_cell.is_sequential || lib_cell.is_latch`; otherwise count the
arc in `skipped.recognized_check_arcs["MinPulseWidth"]`, the same
destination as the retain-drop for off-clock-network pins. All
consumers (`pulse_row_count` ~L7765, the `retain` ~L1840,
`propagate_clock` gating ~L3161, the propagated/ideal clock-pin seed
lists ~L3200/L3251, `merge_pulse_rows` ~L9377) key off the retained
list and need no change.

The rejected alternative — parsing `clock_gating_integrated_cell`
into `LibDb` — is documented in `sta-spef-strict/design/mechanism.md`
§B and is not revisited: a schema/serde change for a rule the
sequential test already reproduces on sky130_hd.

## Census (verified against the pinned PDK lib)

`sky130_fd_sc_hd__tt_025C_1v80.lib`: 69 cells carry
`min_pulse_width` arcs; exactly 6 are neither `ff()` nor `latch()` —
`dlclkp_{1,2,4}` and `sdlclkp_{1,2,4}` (the clock-gating cells).
Only `dlclkp_1` is instantiated in any committed fixture/design
(`latch_parasitic`, `clock_gate`). Per-fixture expectations are in
`census.md`.

## Non-goals

- No `LibDb` schema change, no new Liberty attribute parsing.
- No edits to `*.reference.json` OpenSTA goldens; the pinned file is
  regenerated only via `generate_pinned.sh`.
- No changes to endpoint evaluation, event propagation, or any other
  check family.
- Determinism preserved: the gate is a pure per-arc classification.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock` (patch bump `0.18.2` -> `0.18.3`)
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.reference.pinned.json` (re-pin via script only)
- `tests/designs/sta_edge/latch_parasitic/PINNED.md`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `kurena/tasks/sta-pulse-width-row/design/`
