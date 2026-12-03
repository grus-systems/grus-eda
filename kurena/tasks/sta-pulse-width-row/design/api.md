# sta-pulse-width-row — api / code shape

All changes in `crates/grus-eda-core/src/sta/analysis.rs` unless noted.
Public API unchanged; everything private. Line numbers are post-v0.18.2
(~17 076 lines).

## 1. `build_graph` arc dispatch (~L1631–1637)

Current:

```rust
// `min_pulse_width` constrains the clock pin it sits on and is
// evaluated, so it is collected as a check, not deferred. The arm
// sits before the latch arm so a latch's pulse-width check
// evaluates here too instead of landing in `latch_arcs_dropped`.
TimingType::MinPulseWidth => {
    graph.pulse_width_checks.push(PulseWidthCheck { pin: dst, lib_arc });
}
```

New:

```rust
// `min_pulse_width` constrains the clock pin it sits on and is
// evaluated, so it is collected as a check, not deferred — but only
// on sequential cells: OpenSTA emits `report_pulse_width_checks`
// rows for flops/latches only, never for the clock-gating cells that
// also carry the arc (`dlclkp`/`sdlclkp`). Non-sequential arcs are
// deferred to `recognized_check_arcs` like the off-clock-network
// retain drop below. The arm sits before the latch arm so a latch's
// pulse-width check evaluates here too instead of landing in
// `latch_arcs_dropped`.
TimingType::MinPulseWidth => {
    if lib_cell.is_sequential || lib_cell.is_latch {
        graph.pulse_width_checks.push(PulseWidthCheck { pin: dst, lib_arc });
    } else {
        *skipped
            .recognized_check_arcs
            .entry("MinPulseWidth".to_string())
            .or_default() += 1;
    }
}
```

`lib_cell` is already bound at L1569 (`let lib_cell =
&cx.lib.cells[lib_cell_id.0 as usize];`) and used by neighbouring arms.
`"MinPulseWidth"` is the same key the retain-drop hardcodes at ~L1846
and `TimingType::MinPulseWidth`'s `Debug` rendering — keep the literal
in both places consistent.

Ordering note: this arm sits **before** the `is_deferred_check()` arm
and the latch arm, so latch cells (`is_latch`, `is_sequential` false in
sky130) keep evaluating their pulse checks — unchanged.

## 2. Comment/doc updates in the same file

- `SkipReport::recognized_check_arcs` doc (~L548–551): extend "an arc
  whose pin is off the clock network still lands here" to also name
  non-sequential cells (OpenSTA's sequential-only pulse-check rule).
- The retain comment (~L1832–1839) stays accurate — it describes the
  off-clock-network drop; optionally cross-reference that
  non-sequential arcs never reach the list. No code change there.
- `PulseWidthCheck` doc (~L1230) and `TimingGraph::pulse_width_checks`
  field doc (~L1225): optionally note the sequential-cell gate; keep
  edits minimal.

## 3. Test literal update (same file, `#[cfg(test)]`)

`test_sta_edge_latch_parasitic_icg_latches_spef` (~L14732–14743):
`want_checks` `MinPulseWidth` `3` -> `4`. The `u_icg` `dlclkp_1` `CLK`
arc moves from retained-check to deferred at construction; the other
three deferred arcs (off-clock-network) are unchanged. Update the
adjacent comment: deferred `min_pulse_width` arcs are now "off the
clock network **or on a non-sequential cell**".

No other test literal changes: `test_check_arcs_deferred_counts`
(`MinPulseWidth: 4`, all carriers `ff()`) and
`test_skip_report_counts_latch_arcs` (its `dropped_mpw =
all_mpw_arcs - graph.pulse_width_checks.len()` recount formula
absorbs both drop sites — sequential gate and retain — into the same
`recognized_check_arcs` counter, so it stays self-consistent).

## 4. Version bump

`Cargo.toml` `[workspace.package]` `0.18.2` -> `0.18.3` (patch — bug
fix), `Cargo.lock` regenerated, in the same commit as the code change
(AGENTS.md §5).

## 5. Consumers verified to need no change

- `pulse_row_count` (~L7765) — iterates `graph.pulse_width_checks`.
- `retain` (~L1840) — still drops sequential arcs off clock nets.
- `propagate_clock`/`unified_slew` gate (~L3161) —
  `any_propagated || !pulse_width_checks.is_empty()`; every fixture
  retaining rows still has sequential carriers, so the walk still
  runs where it did. (A hypothetical design whose *only* pulse checks
  were on ICG cells would skip the walk — no committed fixture is
  that shape.)
- Propagated-consumer seed list (~L3200) and ideal-clock `clock_pins`
  (~L3251) — both chain `pulse_width_checks`; `u_icg/CLK` simply
  leaves the seed set, and nothing else reads its state.
- `merge_pulse_rows` (~L9377) — merges per-corner retained rows.
- `total_endpoints` (~L6263, ~L8258) — `pulse_row_count` shrinks by
  the dropped rows; self-consistent asserts only.
- `clock_net` usefulness prune (~L1793–1831) — pulse pins are
  consumers; removing `u_icg/CLK` cannot unmark `clk_trunk`/`c1`
  (both stay useful via register/latch clock pins and gating arcs).

## Non-goals

- No golden (`*.reference.json`) edits; pinned file via script only.
- No new report fields, no `LibDb`/serde changes, no event-table or
  endpoint-evaluation changes.
- The `clock_gating_integrated_cell` Liberty attribute remains
  unparsed — the sequential test is the observable-equivalent rule.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`, `Cargo.lock`
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.reference.pinned.json` (re-pin only)
- `tests/designs/sta_edge/latch_parasitic/PINNED.md`
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `kurena/tasks/sta-pulse-width-row/design/`
