# sta-latch-borrow-prop — Probe plan

Goal of this stage: measure OpenSTA's per-startpoint borrow model on the
committed fixture and census how many distinct arrival events reach each
latch-D pin on our side. The measurements decide the event-state bound and
the window-selection rule; nothing is tuned to our own output.

## OpenSTA side (reference only)

Inside the pinned container (`ghcr.io/librelane/librelane:3.0.16`,
`PDK_ROOT` per `tests/designs/sta_edge/latch_parasitic/generate_ref.sh`),
on `latch_parasitic.def` + `propagated.sdc` (zero-wire and `--spef
latch_parasitic.spef`):

- `report_checks -path_delay max -format full` on the borrow-saturated
  latch-D endpoints (`u_lb0/D`, `u_lb2/D`, `u_lc0/D`, `u_lc2/D`,
  `u_lc3/D`), the past-cap endpoints (`u_la3/D`, `u_lc4/D`), and one
  latch-Q-fed FF endpoint (`u_fa0/D` or `u_fb0/D`). Extract per
  startpoint path: clock edge, network delay, `time given to
  startpoint`, arrival at `*/D`, `*/Q` launch time, required time, slack.
- `report_checks -path_delay min -format full` on the same endpoints for
  the hold-side residual (`wns_min` ours −0.128 vs ref +0.234 under SPEF).
- `report_pulse_width_checks` count check: golden has 21 rows, we emit
  22 — identify which `min_pulse_width` arc OpenSTA does not row (SPEF
  `u_fa*/CLK` `required_ns` ~2x is likely the same propagated-gated-clock
  slew residual, verify before scoping it out).

Save transcripts under `tests/designs/sta_edge/latch_parasitic/` as
`probe_*.txt` (same convention as `sta_edge/check_arcs`). They are
measurement artifacts, not reference data — `latch_parasitic.reference.json`
stays OpenSTA-generated and is never hand-edited.

## Our side

- Temporary `#[cfg(test)]`/debug instrumentation (not committed) or a
  `GRUS_STA_DEBUG` env-gated dump in `eval_sta`'s borrow block
  (`analysis.rs` ~L3467-3584): for each `graph.latch_borrow` arc log
  `(src_pin, dst_pin, src.arrival_max[src_pol], src.arrival_min[src_pol],
  src.par_max/dom_max masks, open, close, pulse, unc, setup, cap)`.
- Census per latch-D pin (and per cone pin): how many distinct seed
  `origin`s and arrival clusters actually reach it — in particular
  whether different startpoints share identical `(par, crpr, dom)`
  masks (the case that defeats mask-keyed collapse) and whether any
  intermediate (non-max, non-min) event exists that changes the borrow
  launch or the endpoint slack. This is the acceptance evidence for
  "which arrival state is missing".
- Borrow cone census: mark pins that can reach a `latch_borrow` arc or a
  latch-D check without crossing another sequential launch (reverse BFS
  from `latch_borrow` sources and latch-D `graph.checks`, stopping at
  `graph.launches`/`latch_opens` outputs). Record pin/event counts on
  `latch_parasitic` and on `latchscale` (`tests/designs/latchscale/`,
  read-only input) to size the bound before committing to a
  representation.

## Decision rules

- If the census shows <= a small constant (target <= 8) of
  slack-relevant events per borrow-cone (pin, polarity), implement the
  bounded per-event state in `mechanism.md`/`api.md`.
- If events grow combinatorially through latch chains, land the smallest
  correct increment: per-event state only at latch-D pins and latch-Q
  outputs (the two points where OpenSTA's per-startpoint scoring is
  visible), keep two-extreme `PinTimingState` elsewhere, and name the
  residual with the census numbers.
- If OpenSTA's `time given to startpoint` turns out to be a *required-
  time* propagation (downstream endpoint pulls the latch-D budget back)
  rather than a forward arrival clamp, the fix is a borrow-window
  required-time pass, not arrival-state — record that finding and
  redesign `api.md` before implementing.

## Files

- `tests/designs/sta_edge/latch_parasitic/`
- `kurena/tasks/sta-latch-borrow-prop/design/`
