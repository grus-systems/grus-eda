# sta-pulse-width-row — census / regression surface

Every place a `min_pulse_width` arc can change behaviour, and the
expected delta. Verified by inspection at planning time; the
implementer re-confirms with the test suite.

## Liberty census (pinned PDK, `sky130_fd_sc_hd__tt_025C_1v80.lib`)

69 cells carry `min_pulse_width` timing arcs:

| cell kind | count | gate result |
|-----------|-------|-------------|
| `ff()` sequential | 45 | keep (rows as today) |
| `latch()` | 18 | keep (`is_latch` arm) |
| neither (`clock_gating_integrated_cell`) | 6 | **defer** |

The 6 non-sequential carriers are `dlclkp_{1,2,4}` and
`sdlclkp_{1,2,4}` — matching `sta-spef-strict/design/mechanism.md` §B.
Of these only `dlclkp_1` is instantiated in committed inputs
(`latch_parasitic` `u_icg`, `clock_gate` `u_icg`). `dlclkp_1` has
exactly one `min_pulse_width` arc: declared under `pin ("CLK")` with
`related_pin : "CLK"`, `fall_constraint` only — one `(low)` row per
instance, `pin` resolves to the instance's `CLK` pin.

## Per-fixture expectations

### `sta_edge/latch_parasitic` — affected, golden-tracked

`u_icg/CLK` sits on `clk_trunk` (clock net). Both modes:

- `pulse_width_checks` rows: **22 -> 21**; the `u_icg/CLK (low)` row
  disappears (present in `reference.pinned.json` today; absent from
  the OpenSTA `reference.json` golden's 21).
- `skipped.recognized_check_arcs["MinPulseWidth"]`: **3 -> 4**
  (asserted literally in `test_sta_edge_latch_parasitic_icg_latches_spef`).
- `skipped.total_endpoints`: -1 per mode (`pulse_row_count` shrinks).
- `skipped.arcs_skipped()`: +1 per mode (the arc moves from modelled
  to deferred); `total_arcs`, `is_clean()` unchanged —
  `recognized_check_arcs` is exempt.
- Residual vs the OpenSTA golden: the "pulse_width count 22 vs 21"
  field mismatch resolves -> expected **19 -> 18** mismatches per
  mode (the 21 shared rows already match at `Tol::STRICT`;
  re-measure with the comparator, do not assume — `PINNED.md`).
- `reference.pinned.json` must be regenerated via
  `generate_pinned.sh` (release `grus-eda sta --json` per mode,
  re-shaped by the script's Python) — never hand-edited. `PINNED.md`
  residual section updated to match the re-measured counts.

### `sta_edge/clock_gate` — affected, NOT golden-tracked

`u_icg/CLK` sits on `c1`, which the clock-net walk marks (clkbuf ->
`nand/or/nor/and` gate outputs -> flop `CLK` pins; the pin also
self-seeds as a pulse consumer today). Our report loses the
`u_icg/CLK` pulse row in both `ideal` and `propagated` runs;
`recognized_check_arcs["MinPulseWidth"]` +1; `total_endpoints` -1.

`clock_gate.reference.json` has **no `pulse_width` key** —
`generate_ref.sh` never calls `report_pulse_width_checks`, so
`assert_sta_edge_reference` skips the family entirely (comparison is
`if let Some(rows) = golden.get("pulse_width")`). The two
`compare_sta_edge` tests stay green; no other assertion observes the
row. OpenSTA emits no ICG pulse row in any design, so dropping ours
is convergence. This fixture is the one place the acceptance line
"no pulse-row changes on any other `sta_edge/*` fixture" needs the
documented caveat: the *golden-observable* surface is unchanged; our
report's row set shrinks by the same OpenSTA-divergent row.

### `sta_edge` fixtures with `pulse_width` goldens — unchanged

`async_arcs`, `check_arcs`, `min_pulse_width`: every pulse row sits
on an `ff()`/`latch()` cell (`df*`, `dlxtn`); no ICG cells in their
DEFs. `test_check_arcs_deferred_counts` keeps `MinPulseWidth: 4`
(all carriers sequential; `ebufn`/`einvn`/`einvp` carry no
`min_pulse_width` arcs — confirmed by the lib census: they do not
appear in the 69-cell list).

### All other `sta_edge/*` — unchanged

No `dlclkp`/`sdlclkp` instances; no pulse goldens anyway.

### Design-level STA goldens — unchanged

`gcd`, `picorv32`, `aes`, `ibex`, `jpeg` placed/util/routed DEFs
contain no `dlclkp`/`sdlclkp` cells (grep census over
`tests/designs/**/*.def`); their `*.sta.reference.json` modes carry
no `pulse_width` key. `latchscale`, `microbench`, `sta_clocks`,
`repro_extreme_ceff`: same — latch/ff cells only.

### Skip-accounting tests — self-consistent

- `test_skip_report_counts_latch_arcs` (edge_latch + ibex): the
  `dropped_mpw = all_mpw_arcs - graph.pulse_width_checks.len()`
  recount treats construction-site and retain-site drops identically
  (both land in `recognized_check_arcs["MinPulseWidth"]`), so the
  expected map needs no edit. Neither design instantiates ICG cells,
  so values are unchanged anyway.
- `arcs_skipped() <= total_arcs` and `is_clean()` asserts unaffected.

## Determinism

The gate is a pure function of `LibCell` flags already computed at
parse time — no ordering, hashing, or float involvement. Re-running
`generate_pinned.sh` must reproduce the committed pinned file
byte-for-byte modulo JSON formatting (script's own contract).
