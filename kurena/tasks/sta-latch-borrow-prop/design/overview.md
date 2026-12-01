# sta-latch-borrow-prop — Overview

## Goal

Fix the latch-Q borrow-launch propagation bug `sta-latch-parasitic`
exposed: data launched through a latch's transparent `D -> Q` arc emits
systematically late arrivals vs OpenSTA (`u_la3/D` max arrival ours
4.2510443 ns vs golden 2.130138 ns on the zero-wire fixture; strict
golden mismatches 27 fields zero-wire / 101 SPEF — re-measured
2026-12-01 baseline, unchanged since). Un-ignore the two
`compare_sta_edge` strict tests if the fix lands inside fixture
tolerance, otherwise re-pin with lineage and record before/after
counts. Record WNS/TNS/hold deltas vs OpenSTA.

## Root cause (named, with code evidence)

`PinTimingState` keeps exactly two arrival extremes per pin per
polarity — `arrival_max[pol]` / `arrival_min[pol]` — plus the
winner-replace/tie-union `merge` discipline
(`crates/grus-eda-core/src/sta/analysis.rs` ~L94-220). That is sound
for combinational logic, where delay is monotone in input arrival and
slew so only the extremes can win. It is **not** sound across a latch
borrow boundary, where OpenSTA scores *each startpoint path* against
its own "time given to startpoint" budget (measured OpenSTA output:
`tests/designs/sta_clocks/probe_t2_latch.txt` L83-149 — `time given to
startpoint` 0.17 at `u_ln/D`, `time borrowed from endpoint` 0.32,
`max time borrow` = pulse − setup).

The borrow edge in `eval_sta` (~L3467-3584) collapses that per-path
state to one extreme:

- it reads only `src.arrival_max[src_pol]` (and `src.dly_max`) at the
  latch D pin — the numerically latest arrival, whichever launch
  event produced it;
- it derives the borrow window from `en.arrival_min[open_pol]` /
  `en.arrival_min[close_pol]` (~L3492-3497) — the *earliest* enable
  edges, i.e. a single fixed window regardless of which clock cycle or
  launch parity the arriving event belongs to;
- it emits one clamped launch
  `min(D_arr, open + pulse − unc − setup) + clk2q` merged into
  `arrival_max`, while the min side contributes nothing (early Q
  arrivals come only from the `latch_opens` clock-to-Q seed, ~L3223).

So intermediate-window launch events — the ones that borrow to slack 0
inside the transparent phase — are invisible downstream. On the
fixture this compounds through the latch chains: our `--paths 6` trace
shows `u_la0` open-edge launch at 2.271 ns → `u_la1/Q` borrow-clamped
to 2.313 ns → `u_la2/Q` 3.023 ns → `u_la3/D` **4.251 ns**, while the
golden reports `u_la3/D` max_arr **2.130 ns** and `u_la2/D` max_arr
**1.487 ns / slack +0.684** — OpenSTA's worst max-side path at
`u_la2/D` is an *earlier* arrival than the one our collapsed max
produces. The borrow launch we propagate through `u_la1 -> u_la2` is
not a valid OpenSTA max path at all; per-launch-event state is what
distinguishes it.

`eval_setup`'s min-extreme slew reuse — the adjacent low named in the
spec — is **already fixed**: revision 2 of `sta-latch-parasitic`
passed the constraint time per call so the latch `arrival_min`
re-check uses `(slew_min, clk slew_min)` (`collect_endpoints` ~L7364-
7496; `docs/results.md` 2026-12-01 entry, "`eval_setup` min-extreme
slew pairing — kept, zero fixture delta"). This task verifies it stays
fixed and regression-free; no further work expected there.

## Approach

1. **Probe before modeling** (`probe.md`): run OpenSTA
   `report_checks -path_delay max -format full` on the latch-D and
   latch-Q-fed endpoints of `latch_parasitic` inside the pinned
   container; extract per-startpoint "time given to startpoint" /
   "time borrowed" / arrival / required / slack. On our side, dump the
   borrow-edge inputs/outputs per latch (temporary instrumentation or
   a `#[cfg(test)]` helper) and census how many distinct arrival
   events actually reach each latch-D pin. These measurements decide
   the event-state bound and confirm the window-selection rule —
   OpenSTA is the reference; nothing is tuned to our own output.
2. **Implement per-launch-event arrival state, bounded** (`api.md`,
   `mechanism.md`): carry a deterministic, capped set of arrival
   events per (pin, polarity) *on the latch-borrow cone* — pins that
   can reach a `latch_borrow` arc or a latch-D check without crossing
   another sequential launch, plus the boundary launch/latch-open/port
   pins that seed those cones. Each event keeps arrival, delay-check
   arrival, slews, parity/CRPR/domain masks and its launch identity so
   exception filtering and endpoint scoring stay per-path. Ordinary
   pins keep the existing two-extreme `PinTimingState`; the event set
   is a side channel inside `eval_sta`, not a rewrite of the whole
   analysis.
3. **Gate honestly** (`steps.md`, `tests.md`): un-ignore the strict
   tests if green; otherwise re-pin with lineage and record counts.
   `latch_borrow`, `non_dlxtn_latch`, `clock_gate` and every other
   `sta_edge/*` fixture must stay green — a moved golden is a
   regression to investigate, not re-pin.
4. **Escalation rule** (from the spec): if the probe census shows the
   event state cannot be bounded small enough for this ticket (e.g.
   combinatorial event growth through long latch chains on
   `latchscale`), land the smallest *correct* increment — borrow-cone
   events at latch-D/latch-Q pins only — name the residual precisely
   with the census evidence, and re-pin the strict tests with lineage
   rather than half-fixing silently.

## Acceptance mapping

- Root cause named with code evidence: this doc + `mechanism.md`
  (PinTimingState extremes ~L94-220; borrow edge ~L3467-3584;
  `latch_opens` seeding ~L3223-3241; `eval_setup` ~L7364-7496).
- Strict golden tests un-ignored+green OR residual re-pinned with
  before/after counts (baseline 27/101 recorded above and in
  `docs/results.md`).
- WNS/TNS/hold deltas vs OpenSTA recorded; `u_la3/D`-class arrivals no
  longer ~2x late — the fixture's `u_la*`/`u_lc*`/`u_lb*` chain
  endpoints are the acceptance probes.
- `eval_setup` min-extreme slew reuse: already fixed in v0.17.2 rev 2;
  verified by the unchanged `latch_parasitic` min-side fields and the
  full `sta::` suite.
- All other `sta_edge/*` + workspace tests green;
  `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (probe transcripts only —
  `latch_parasitic.reference.json` stays OpenSTA-generated, never
  hand-edited)
- `Cargo.toml`
- `Cargo.lock`
- `kurena/tasks/sta-latch-borrow-prop/design/` (this revision)
