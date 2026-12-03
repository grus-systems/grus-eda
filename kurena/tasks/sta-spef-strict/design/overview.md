# sta-spef-strict — overview

Close the named `sta_edge/latch_parasitic` strict residual left by
`sta-borrow-event-prop` (v0.17.4–v0.17.6): **19 zero-wire / 98 SPEF**
endpoint/pulse/aggregate fields vs the OpenSTA golden, pinned in
`latch_parasitic.reference.pinned.json`.

## What the probes established (this planning stage)

All OpenSTA numbers below were measured in the pinned container
(`ghcr.io/librelane/librelane:3.0.16`, `latch_parasitic.def` +
`propagated.sdc`, zero-wire and `--spef`). Transcripts are summarized
in `probe.md`; no GPL source was read.

### Workstream A — min/hold launch pairing

- OpenSTA's `find_timing_paths -path_delay min` at `u_lb3/D`
  (zero-wire) returns **4 paths**, each a distinct
  `(startpoint, data-transition)` pair scored independently:
  `en` port arr 1.135458 / slack 0.521624 (**golden winner**),
  `u_lb2/Q` arr 1.160173 / slack 0.546339 (our reported winner),
  plus the `pol=v` pair at req 0.639021. Paths 1–2 share the same
  required time (0.613834) — **same capture edge**; only the launch
  differs. `clk_skew` separates them: −0.725281 (port-launched) vs
  −0.300000 (latch-launched).
- Our report emits the `u_lb2/Q` path's numbers exactly
  (min_arr 1.160173, min_slack 0.546339). So the `en`-origin
  `ArrivalEvent` either is absent at `u_lb3/D`, carries a wrong
  arrival/slew/mask field, or is mis-scored — the event table
  contents are not yet observed (see `probe.md` §B).
- **The spec's stated mechanism (`par_min=0` → parity-0 fallback →
  full-period realign) is a hypothesis, not yet confirmed.** Code
  reading shows the realign fires only when
  `edge_offset(c0) > edge_offset(g)`; `u_la0/D` — same cell
  (`dlxtn_1`), same clock net (`gclk_net`), same check edge
  (`setup_rising`/`hold_rising` → `edge = RISE`) — matched the
  golden *exactly* on its port-launched winner (d_a0, slack
  0.375009), which a spurious +3.4 ns realign would have destroyed.
  Either `c0` differs per pin (possible only through the
  `clock_parity` per-pin fallback split) or the divergence is in an
  event field other than parity. The design therefore gates the
  parity fix behind the event-dump probe (`steps.md` Step 1).
- SPEF `u_la0/D.min` diverges differently: `min_arr` matches
  (1.1215 vs 1.1209) but `min_req` is +0.396 high
  (1.2491 vs 0.8533) → phantom `hold_violations` ours 1 vs ref 0.
  `req = clk_state.arrival_max[edge] + early_time + unc − credit`,
  so this is the **same gated-clock propagated-state divergence as
  workstream C**, not a pairing bug (Δreq 0.396 ≈ Δslack 0.395).

### Workstream B — `pulse_width` row count (solved)

- OpenSTA emits **21 rows**; we emit 22. The extra row is
  `u_icg/CLK (low)` in both modes.
- Liberty census (`sky130_fd_sc_hd__tt_025C_1v80.lib`): 69 cells
  carry `min_pulse_width` arcs; exactly 6 are non-sequential — and
  those 6 are *exactly* the `clock_gating_integrated_cell` cells
  (`dlclkp_*`, `sdlclkp_*`). OpenSTA's observable rule: pulse-width
  checks exist only on sequential (`ff`/`latch`) cells. Our
  `TimingType::MinPulseWidth` arm collects the arc regardless of
  cell kind; the clock-net retain keeps `u_icg/CLK` because
  `clk_trunk` is a clock net.
- Fix: gate check construction on `lib_cell.is_sequential ||
  is_latch`; the dropped arc counts into
  `recognized_check_arcs` like the existing non-clock-net drops.

### Workstream C — SPEF gated-clock propagated state (slew + arrival)

- `pulse_width` `required_ns` on every `gclk_net` pin is ~1.9–2.2×
  OpenSTA (e.g. `u_fa0/CLK (high)`: ours 1.424868 vs ref 0.651268);
  all `clk_trunk` pins match. `required =
  eval_nldm_constraint(table, state[pin].slew_max[open], …)` and the
  dfxtp `constraint_3_0_1` table is 1-D in slew — back-solving, our
  effective slew ≈ **0.855 ns** vs OpenSTA's vertex
  `slew_r_max = 0.365775` at `u_fa0/CLK` (which reproduces ref
  0.651268 exactly). Our propagated/unified slew at gated-clock
  pins is ~2.3× OpenSTA's under SPEF; zero-wire matches.
- `pulse_width` `actual_ns` on `gclk_net` pins is off by ±0.168 ns
  (ours narrower on `high`, wider on `low` — a phase skew of the
  propagated rise/fall arrivals). OpenSTA SPEF vertex arrivals:
  `u_fa0/CLK` 2.407581/0.829771, `u_icg/GCLK` 2.394461/0.815942,
  `u_icg/CLK` 2.128637/0.440442. Our `clock_state` values at these
  pins are not yet dumped — same probe as the slew.
- Both divergences are SPEF-only and share one region: the
  propagated clock state through `u_icg` (`dlclkp`) onto `gclk_net`
  — arrival per transition and slew. The hold-req divergence on
  `u_la0/D` (workstream A) is the same root via
  `clk_state.arrival_max[edge]`.

## Scope

1. **Step-1 probe (no committed code)**: temporary instrumentation
   dumping `ArrivalEvent` fields + `score_view` picks at the
   diverging endpoints, and `clock_state`/`unified_slew` at the ICG
   and gated-clock pins — resolves which candidate mechanism in
   `mechanism.md` §A is real before any fix lands.
2. **Fix A** per probe outcome (parity masks and/or event-field
   propagation on the borrow cone).
3. **Fix B**: sequential-cell gate on `min_pulse_width` checks.
4. **Fix C**: corrected propagated clock arrival/slew through the
   ICG under SPEF.
5. Re-pin `reference.pinned.json` via the documented procedure only
   for fields that genuinely remain; every moved field root-caused
   in `docs/results.md`.

## Hard constraints (from spec)

- No regression on `sta_edge/*`, `latchscale`/`latch_parasitic`
  census tests, or design goldens (gcd/picorv32/aes/ibex/jpeg).
- `reference*.json` never hand-edited; OpenSTA is GPL — no source
  reading; `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (all change sites)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (pinned re-gen only via
  `generate_pinned.sh`)
- `kurena/tasks/sta-spef-strict/design/`
