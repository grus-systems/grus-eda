# sta-spef-strict — probe plan & measurements

Goal of this stage: pin down, from observable outputs only, (a) how
OpenSTA pairs each min/hold launch candidate with capture edges, (b)
which `ArrivalEvent` field diverges at `u_lb3/D`, and (c) where our
propagated clock state through `u_icg` diverges from OpenSTA's under
SPEF. OpenSTA is GPL — its source is never read; everything below is
tool output or our own code.

## A. OpenSTA measurements (done, planning stage)

Container `ghcr.io/librelane/librelane:3.0.16`, inputs identical to
`generate_ref.sh` (`latch_parasitic.def` + `propagated.sdc`,
`read_spef` for SPEF mode). Scripts were scratch files outside the
repo; nothing under `tests/` was modified.

### A.1 Min-side per-path table (`find_timing_paths -path_delay min`)

`u_lb3/D`, zero-wire, `endpoint_path_count 8` — OpenSTA's 4 paths:

| slack | arr | req | pol | startpoint (from `report_checks`) | clk_skew |
|---|---|---|---|---|---|
| 0.521624 | 1.135458 | 0.613834 | ^ | `en` port | −0.725281 |
| 0.546339 | 1.160173 | 0.613834 | ^ | `u_lb2` latch | −0.300000 |
| 0.552352 | 1.191373 | 0.639021 | v | `u_lb2` latch | −0.300000 |
| 0.552918 | 1.191939 | 0.639021 | v | `en` port | −0.725281 |

- Paths 1–2 share req → same capture edge; the endpoint's reported
  min row is simply the min slack over all `(startpoint, transition)`
  paths. `report_checks -format full` confirms path 1:
  `en (in)` 1.00 → `u_x40/X` 1.14 → `u_lb3/D`; required at
  `u_lb3/GATE_N` = clock rise 0.63 + unc 0.10 + crpr 0.00 − hold 0.11
  = 0.61.
- Our `reference.pinned.json` emits path 2's row verbatim
  (1.160173 / 0.546339) → our `en`-origin event lost the min pick.
- `source_clk_offset = 0.0` on every path; `check_role = hold`,
  `min_max = min`, `is_latch_check = 0` on the path objects.

`u_la0/D`, zero-wire — OpenSTA's worst is the `d_a0` **port** path
(slack 0.375009, arr 0.988834, req 0.613824); our pinned row matches
to all printed digits → our port event scored correctly there.
`u_la0/D` and `u_lb3/D` are both `dlxtn_1` on `gclk_net` with
`GATE_N` clock pins, so any pin-independent parity rule must
reproduce both — the discriminating datum is per-pin
`clock_parity`/event content, not the cell.

### A.2 Propagated clock vertex state (`[$pin vertices]` arrivals)

| pin | net | mode | arr_max | arr_min |
|---|---|---|---|---|
| `u_fa0/CLK`, `u_la1/GATE`, `u_lb2/GATE`, `u_icg/GCLK` | gclk | zero | 2.271087 | 0.625281 |
| `u_lc0/GATE`, `u_icg/CLK`, `u_lc3/GATE` | clk_trunk | zero | 2.083322 | 0.380866 |
| `u_fa0/CLK`, `u_la1/GATE` | gclk | spef | 2.407581 / 2.407578 | 0.829771 / 0.829766 |
| `u_icg/GCLK` | gclk | spef | 2.394461 | 0.815942 |
| `u_icg/CLK` | clk_trunk | spef | 2.128637 | 0.440442 |

SPEF slews at `u_fa0/CLK`: `slew_r_max = 0.365775`,
`slew_f_max = 0.171373`; at `u_icg/GCLK`: 0.365007 / 0.169856;
at `u_icg/CLK`: 0.181116 / 0.125031.

The gated clock arrives ~0.13–0.19 ns later than the ungated trunk
at the ICG (cell delay + `gclk_net` wire), and ~0.013 ns later still
at the far clock pins (per-pin wire delay).

### A.3 `report_pulse_width_checks` (golden = 21 rows both modes)

- Row set = every sequential cell's clock pin on a clock net; **no
  `u_icg/*` rows** — `dlclkp_1`'s `CLK` pin carries a
  `min_pulse_width` arc in Liberty but produces no row.
- Liberty census: 69 cells have `min_pulse_width` arcs; the only 6
  non-sequential ones are exactly the `clock_gating_integrated_cell`
  cells (`dlclkp_1/2/4`, `sdlclkp_1/2/4`). Rule (observable):
  sequential cells only.
- `required_ns` reproduces the 1-D `constraint_3_0_1` table
  (index_1 = slew 0.01/0.5/1.5 → values 0.1687/0.8333/2.5 for
  dfxtp rise) evaluated at the pin's slew: ref `u_fa0/CLK (high)`
  0.651268 ⇐ slew ≈ 0.3658 = OpenSTA's vertex `slew_r_max`. Our
  implied slew ≈ 0.855 ⇒ our `state[pin].slew_max[RISE]` on
  `gclk_net` pins is ~2.3× OpenSTA's under SPEF.
- `actual_ns` is the min over corners of
  `arr[close] − arr[open]` (+period wrap) of the *propagated* clock
  state — our gclk values are skewed ∓0.168 ns vs OpenSTA.

## B. Our-side probe (implementation Step 1 — temporary, uncommitted)

`eval_seed_events`/`eval_sta`/`collect_endpoints` are `pub(crate)`;
no external harness exists. Add a `#[cfg(test)]` or
`GRUS_STA_DEBUG`-gated dump (same pattern as
`sta-latch-borrow-prop/design/probe.md`), run on
`latch_parasitic` zero-wire + SPEF:

1. **Event census at `u_lb3/D`, `u_la0/D`, `u_la2/D`, `u_lc4/D`,
   `u_fa0/D`** (latch-D pins) and `u_x40/X` (the `en` fork): per
   `ArrivalEvent` print `origin → seed name`, `pol`,
   `arrival_min/max`, `slew_min/max`, `par_min/max`, `dom_min/max`,
   `crpr_min/max`. Confirms whether the `en`/`d_a0` port event is
   present at `u_lb3/D` and with what fields.
2. **`score_view` picks per event** at `u_lb3/D` and `u_la0/D`:
   for each event print `(d, g)` bits tried, `arr` after realign,
   `req`, `slack` for both `max_pick` and `min_pick`. Directly
   shows which field makes the `en` event lose (arrival value,
   `slew_min → early_time → req`, `crpr_min → credit`, `dom_min →
   domain branch`, or `par_min → realign`).
3. **`clock_parity` at `u_la0/GATE_N` vs `u_lb3/GATE_N`** and
   `edge_parity(clk, RISE)` (`c0`) for both checks — settles whether
   the parity realign can even fire (needs `edge_offset(c0) >
   edge_offset(g)`).
4. **`clock_state` + `unified_slew` at `u_icg/{CLK,GCLK}`,
   `u_fa0/CLK`, `u_la1/GATE`, `u_lc0/GATE`** (arrival_min/max,
   slew_min/max per transition) vs the OpenSTA vertex table in §A.2 —
   isolates whether the SPEF divergence enters at the ICG arc, the
   `gclk_net` wire stage, or the sink slew lookup.

## C. Decision rules

- **A — pairing**: if the dump shows the `en` event present with
  `arrival_min ≈ 1.1355` but `min_pick.slack > 0.5463`, the losing
  field names the fix (parity mask, slew, crpr, or dom). If the
  event is absent → `EVENT_CAP`/`merge_event` keep-set issue instead.
  If `par_min` realign is confirmed as the loser *and* `c0 = 1`, the
  candidate fix is port seeds carrying both parities
  (`par_min = 3`) — the min pick then keeps the worst pairing,
  matching OpenSTA's per-path min-slack semantics; the max side is
  evaluated separately for regression risk.
- **B — row count**: fixed by construction (sequential-cell gate);
  verify 21 rows both modes and no other fixture's row count moves
  (any design with ICG cells + `min_pulse_width` arcs — census via
  `pulse_row_count` before/after on `gcd`/`aes`/`ibex`/`jpeg` STA
  runs).
- **C — gated clock**: if `clock_state` arrivals at `u_icg/GCLK`
  already diverge → the ICG arc leg (delay/slew lookup under SPEF
  load) is at fault; if only sink pins diverge → `gclk_net` wire
  stage (`sink_state_with_wire`/`wire_delays_per_net`) or per-pin
  slew lookup. `unified_slew` divergence localizes slew vs arrival.
  The `u_la0/D` hold-req residual must move with the arrival fix —
  if it doesn't, there is a second cause and it gets its own entry.

## Files

- `tests/designs/sta_edge/latch_parasitic/` (read-only inputs;
  `generate_pinned.sh` re-pin only after fixes land)
- `crates/grus-eda-core/src/sta/analysis.rs` (temporary probe only,
  Step 1; not committed)
- `kurena/tasks/sta-spef-strict/design/`
