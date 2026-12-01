# sta-latch-parasitic — Overview (revision 2)

## Goal

Land the `sta_edge/latch_parasitic` fixture — latch-dominant timing
borrowing under parasitics with an integrated clock-gating cell
(`dlclkp`) on the clock path — gated against OpenSTA on the same
DEF/SDC/SPEF. The fixture, SDC, SPEF, `generate_ref.sh` and the
`zero_wire`/`spef` golden are **already committed** (implement commit
`0ae0b7d`, v0.17.2). Human review accepted the latch-Q borrow-launch
propagation residual and asked for a weaker *active* gate plus the
measurement records and small corrections below. This revision makes
those changes; it does **not** attempt the borrow-launch fix (a
separate spec the reviewer is filing — it needs per-launch-event
arrival state, not the two `arrival_{max,min}` extremes
`PinTimingState` keeps).

## What the first pass measured (all verified 2026-12-01)

- 13 latches (`dlxtn`x5, `dlxtp`x5, `dlxbn`, `dlrtp`, `dlrbp`) on two
  pipes — earlier docs said 14; the DEF has 13.
- `dlclkp` resolves cleanly: `unmapped_cells`, `unmodelled_latch_cells`,
  `cell_driven_clock_nets` all 0; `u_icg/GATE` is an endpoint.
- `recognized_check_arcs` = `{Clear: 3, Preset: 1, MinPulseWidth: 3}`
  on both modes — benign deferred arcs (`build_graph` keeps recognized
  check arcs off the rows OpenSTA does not emit).
- Coupling cap on `d_la3` (aggressor `gclk_net`) moves `u_la3/D`
  `max_arr` spef-minus-zero-wire by **+1.227 ns ours / +0.624 ns
  OpenSTA** — nonzero on both tools, same sign. The "~0.3 ns" figure in
  the first-pass docstrings/results is wrong and gets corrected; ours
  is ~2x OpenSTA because `u_la3/D` is itself a borrow-launch endpoint
  inside the named residual.
- Strict `compare_sta_edge` fails on both modes (first pass recorded
  27 zero_wire / 101 spef `failures` entries; recount after the
  eval_setup item — the counts include aggregate and pulse-row
  failures, not just endpoint fields). Both tests stay `#[ignore]`d.
  The endpoint *check* side matches on the single-window endpoints —
  `u_lb2/D`, `u_lc3/D` max rows agree to <=3e-5 ns.
- `sta.eval.walk` runs **x1** in both modes — there is no latch-D
  re-convergence iteration; borrowing resolves inline in the
  levelized walk (`D -> Q` cycles are rejected outright).
- Borrow-window census (OpenSTA golden, 13 latch-D endpoints, both
  modes): 5 borrow-saturated (`max_slack == 0`), 2 past the cap
  (negative: `u_la3/D`, `u_lc4/D`), 6 positive.

## Revision scope

1. **Active golden-subset gate** (new test, replaces nothing): the two
   strict tests stay `#[ignore]`d, but a new test asserts per mode
   (a) endpoint pin-set equality with the golden and (b) a named
   `(endpoint, field-set)` subset — every endpoint verified to match
   OpenSTA today — within loose documented bounds. This keeps the
   fixture guarding the parts that DO agree (ICG propagation, port-
   launched latch checks, output ports, RESET_B checks) while the
   residual ticket is open.
2. **`recognized_check_arcs` assertion** in the dedicated structural
   test: exact `{Clear: 3, Preset: 1, MinPulseWidth: 3}` per mode,
   named in the failure message.
3. **`eval_setup` min-extreme slew pairing**: the latch min-arrival
   setup eval reuses `late_time` computed at `slew_max`/clock
   `slew_max`; the hold side pairs `arrival_min` with `slew_min`.
   Attempt the contained fix (evaluate the constraint at the
   min-extreme slews for the min-arrival call); keep it only if no
   currently-matching endpoint regresses, else revert and name the
   residual precisely with measured deltas.
4. **Corrections**: 14 -> 13 latch count in the test docstring,
   `tests/designs/README.md`, `docs/e3-sta.md`, `docs/results.md`;
   "~0.3 ns" coupling figure -> measured +1.227/+0.624 in the
   `spef` test docstring and `docs/results.md`.
5. **Measurement records** in `docs/results.md`: fixture wall time
   (release `sta` run, both modes), `sta.eval.walk` count (x1), final
   clock period (3.4 ns) and the latch-D arrival-window census.

## Key decisions

- **Residual accepted, not fixed here.** Per review: land with a
  follow-up ticket (same precedent as the jpeg SPEF `#[ignore]`s). The
  ignore reasons and `docs/results.md` name it precisely: latch-Q
  borrow-launch paths emit systematically ~2x-late arrivals because
  the borrow edge clamps a single arrival extreme to one window's cap
  while OpenSTA scores each startpoint path against its own "time
  given to startpoint"; `PinTimingState` keeps only `arrival_{max,min}`
  per polarity so intermediate-window launch events are invisible.
- **Subset gate is empirical, not derived.** The matching endpoint set
  is measured against the golden and listed explicitly per mode —
  that IS the "named-endpoint subset" the review asked for. If the
  eval_setup fix shifts values, the lists are re-derived and the diff
  recorded; a pin leaves the list only with a named reason.
- **Gate tolerances are loose on purpose** (`arr/req/slack` abs+rel
  0.02, `slew` rel 0.10 / abs 0.01 — ~4-20x the strict floor; observed
  subset residuals <= ~5 ps). The gate catches gross regressions
  (endpoint loss, propagated-clock breakage, model collapse), not
  ps-level drift — strict equality remains the ignored tests' job.
- **No golden regeneration.** The golden is OpenSTA output; engine
  changes cannot move it. `generate_ref.sh` is re-run only to prove
  byte-stability (CI `generate` job).
- **No version bump.** `[workspace.package]` is already 0.17.2 for
  this ticket; review revisions of the same ticket do not bump again.

## Acceptance mapping

- Fixture committed (DEF+SDC+SPEF+`generate_ref.sh`+golden): done in
  `0ae0b7d`, unchanged by this revision.
- `dlclkp` absent from `unmapped_cells`, propagated-clock correct:
  asserted by the dedicated structural test (already green).
- "sta vs OpenSTA within fixture tolerance on WNS/TNS and sampled
  latch-D endpoints": **met with named residual** — the strict tests
  stay `#[ignore]`d on the accepted borrow-launch divergence; the new
  golden-subset gate asserts the agreeing endpoints/counts actively.
  Coupling-cap effect proven nonzero: asserted (ours +1.227 /
  OpenSTA +0.624 ns, same sign).
- Borrowing iteration count + wall time: recorded (`sta.eval.walk`
  x1, release wall ms) in `docs/results.md`.
- `cargo test --workspace --profile verify` + clippy `-D warnings`:
  steps.md §5.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `docs/results.md`
- `docs/e3-sta.md`
- `tests/designs/README.md`
- `kurena/tasks/sta-latch-parasitic/design/` (this revision)
