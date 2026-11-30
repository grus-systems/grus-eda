# sta-latch-parasitic — Test wiring (revision 2)

All changes land in the `#[cfg(test)]` module of
`crates/grus-eda-core/src/sta/analysis.rs` next to the existing
`test_sta_edge_latch_parasitic_*` block (~line 13290), plus one
contained engine edit in `collect_endpoints` (~line 7317). Reused
helpers: `design_dir`, `sky130_hd`, `load_liberty`, `load_tech_db`,
`parse_def`, `load_sdc`, `crate::readers::load_spef`,
`crate::sta::spef_parasitics`, `run_sta_detail`, `within_tolerance`,
`compare_sta_edge`, `Tol::STRICT`.

The fixture, golden and `generate_ref.sh` are unchanged — this is a
test/docs revision only.

## 1. Strict tests stay `#[ignore]`d — docstring corrections only

`test_sta_edge_latch_parasitic_zero_wire` / `_spef` keep
`Tol::STRICT` and their `#[ignore]`s. Update the docstrings:

- "14 latches" -> "13 latches" (the DEF has 5 `dlxtn` + 5 `dlxtp` +
  `dlxbn` + `dlrtp` + `dlrbp`).
- Name the residual precisely (review wording): latch-Q borrow-launch
  paths emit systematically ~2x-late arrivals — our borrow edge clamps
  one arrival extreme to one window's cap
  (`min(D_arr, open + pulse - unc - setup) + clk2q`) while OpenSTA
  scores each startpoint path against its own "time given to
  startpoint"; `PinTimingState` keeps only `arrival_{max,min}` per
  polarity so intermediate-window launch events are invisible. Needs
  per-launch-event arrival state — follow-up ticket (filed by the
  reviewer, not this task).
- `_spef` docstring: replace "~0.3 ns" with the measured deltas —
  `u_la3/D` `max_arr` moves **+1.227 ns ours / +0.624 ns OpenSTA**
  spef-minus-zero-wire (ours ~2x because the victim is itself a
  borrow-launch endpoint inside the residual).
- Re-measure the `failures` counts after the eval_setup item (steps.md
  step 2) and update the "27 / 101" figures if they moved.

## 2. Dedicated structural test — add `recognized_check_arcs`

`test_sta_edge_latch_parasitic_icg_latches_spef` already runs
`run_sta_detail` twice and asserts the skip census. Inside the existing
per-mode loop add:

```rust
let want_checks: BTreeMap<String, usize> = [
    ("Clear".to_string(), 3),
    ("MinPulseWidth".to_string(), 3),
    ("Preset".to_string(), 1),
]
.into_iter()
.collect();
assert_eq!(
    report.skipped.recognized_check_arcs, want_checks,
    "{name}: deferred check arcs (async clear/preset on the dlrt*/dlrb* \
     latches; min_pulse_width arcs off the clock network)"
);
```

Measured identical on both modes. These are recognized-but-deferred
arc families (`build_graph` ~line 1461 `is_deferred_check` arm and the
`pulse_width_checks.retain` ~line 1656): OpenSTA emits no check rows
for them either, so exact-count equality is the honest assert — a new
deferred arc fails loudly and must be named, never absorbed.

## 3. New active gate — `test_sta_edge_latch_parasitic_golden_subset`

The reviewer's "weaker active comparison": endpoint-count equality
plus a named-endpoint subset within loose documented bounds, so the
fixture still guards the parts that DO match OpenSTA while the strict
tests are ignored.

Same load preamble as the dedicated test (lib/tech/def/sdc/spef once),
then `run_sta_detail` twice (`None` and `Some(&parasitics)`) — the STA
runs are ~1-4 ms, no sharing with the other tests needed.

Per mode (`zero_wire`, `spef`):

1. **Pin-set equality**: the sorted `report.endpoints[*].pin` set must
   equal the golden mode's `endpoints[*].pin` set (25 pins). This
   subsumes endpoint-count equality and catches endpoint loss/gain by
   identity, not just cardinality.
2. **Named subset**: for each pin in the mode's list below, assert the
   listed field set against the golden via `within_tolerance` at
   `GATE_TOL` (constants local to the test, documented):
   - `max_arr_ns`, `max_req_ns`, `min_arr_ns`, `min_req_ns`:
     rel 0.02, abs 0.02 ns
   - `*_slack_ns`: rel 0.02, abs 0.02 ns
   - `*_slew_ns`: rel 0.10, abs 0.01 ns

   `FULL` pins assert all 8 fields; `MAX_ONLY` pins assert only the
   four `max_*` fields (their min side is inside the named residual).

   ```rust
   /// Endpoints verified to match OpenSTA on the zero_wire golden —
   /// everything outside this list plus MAX_ONLY is inside the named
   /// latch-Q borrow-launch residual (docs/results.md 2026-12-01).
   const ZERO_WIRE_FULL: &[&str] = &[
       "u_fb0/RESET_B", "u_ffn/D", "u_icg/GATE", "u_la0/D", "u_la1/D",
       "u_lb1/D", "u_lc1/D", "u_lc3/RESET_B", "u_lc4/RESET_B",
       "y_a", "y_b", "y_c", "y_n",
   ];
   const SPEF_FULL: &[&str] = &[
       "u_fb0/RESET_B", "u_ffn/D", "u_icg/GATE", "u_lc0/D", "u_lc1/D",
       "u_lc3/RESET_B", "u_lc4/RESET_B", "y_b", "y_n",
   ];
   /// Setup side matches on both modes; min side is residual.
   const MAX_ONLY: &[&str] = &["u_lb2/D", "u_lc3/D"];
   ```

   These lists are the measured agreement set (report.endpoints vs
   golden, STRICT tolerances, 2026-12-01). Observed worst residual on
   the subset: ~4.6 ps slew (`y_b` spef) / ~3.2 ps arr (`y_n` spef) —
   the gate bounds sit ~4-20x above, so they catch gross regressions
   (endpoint loss, propagated-clock breakage, borrow-model collapse)
   without re-creating the strict test. **Re-derive the lists if the
   eval_setup item (§4) moves values**: run both modes, recompute the
   agreement set, keep every pin that still matches, and record any
   pin that left the list with its measured delta in `docs/results.md`.

3. **Not asserted**: `wns_*/tns_*`, violation counts, `pulse_width`
   rows — all inside the named residual (ours emits 22 pulse rows vs
   OpenSTA's 21; spef `u_fa*/CLK` rows read ~2x `required_ns`). The
   ignored strict tests keep ownership of those families.

4. Prove it can fail (AGENTS.md §7.7): temporarily rename one listed
   pin in the DEF (e.g. `u_icg` -> `u_icg_x`), watch the pin-set assert
   go red, restore. Record the break-it run in the commit message.

## 4. `eval_setup` min-extreme slew pairing (fix-or-name)

`collect_endpoints` ~line 7317 computes `late_time` once per polarity
from `s.slew_max[pol]` + `clk_state.slew_max[edge]`; the `eval_setup`
closure (~7357) reuses it for both the `arrival_max` call (~7469) and
the latch-only `arrival_min` call (~7472). The hold side pairs
`arrival_min` with `slew_min`/`clk_state.slew_min` (`early_time`,
~7481) — the min-arrival *setup* eval is the inconsistent one.

**Attempt the fix**: evaluate the constraint at the slew extreme
matching the arrival extreme — pass the constraint time (or the slew
pair) into `eval_setup`; the max call keeps `(slew_max, clk
slew_max)`, the min call uses `(s.slew_min[pol], clk_state.slew_min[edge])`.
The `late` constraint *table* stays the same for both — only the NLDM
slew inputs change. ~15 lines, latch-check min side only.

**Keep criterion**: after the change, re-run the fixture both modes —
(a) every pin in the §3 lists still matches at GATE_TOL (re-derive
lists if shifted, record deltas), (b) `cargo test -p grus-eda-core
--lib sta::` stays green (the `latch_borrow`/`sta_edge`/`sta_clocks`/
design goldens are the regression net), (c) the change is explained
in `docs/results.md` with per-endpoint min-side deltas on the latch-D
endpoints.

**Fallback**: if any currently-matching endpoint regresses beyond
GATE_TOL, revert and name precisely instead — "the latch min-arrival
setup eval reuses the late-slew constraint (`slew_max` data +
`slew_max` clock) rather than the min-extreme slews; bounded by the
setup arc's NLDM slew sensitivity, subsumed by the borrow-launch
residual on chained endpoints" — plus the measured per-endpoint deltas
that decided it.

## 5. Measurement records (docs only, no asserts)

Record in `docs/results.md` (numbers below measured on the debug
build; re-measure on `--release` per probe.md P5):

- Fixture wall time: `GRUS_PHASE_TIMING=1 cargo run --release -p
  grus-eda -- sta --lib <tt_025C_1v80.lib> --tlef <nom.tlef> --lef
  <sky130_fd_sc_hd.lef> --def latch_parasitic.def --sdc
  propagated.sdc --spef latch_parasitic.spef --json /tmp/lp.json` —
  total wall ms and the `sta.eval.walk` line. Debug-build preview:
  `sta.eval.walk` 0.09 ms zero-wire / 3.47 ms spef, **x1** both modes.
- Iteration count: `sta.eval.walk` x1 — no latch-D re-convergence
  iteration exists; borrowing resolves inline in the levelized walk.
  This is the "borrowing iteration count" the acceptance asks for.
- Borrow window: period **3.4 ns** (`propagated.sdc`); OpenSTA golden
  latch-D census — 5 borrow-saturated (`max_slack == 0`), 2 past cap
  (`u_la3/D`, `u_lc4/D` negative), 6 positive — identical shape in
  both modes.
- Coupling deltas: ours +1.227 ns / OpenSTA +0.624 ns on `u_la3/D`
  `max_arr` (spef − zero_wire), replacing the wrong "~0.3 ns".
- `recognized_check_arcs` = `{Clear: 3, Preset: 1, MinPulseWidth: 3}`
  both modes.
