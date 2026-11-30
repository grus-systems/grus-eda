# sta-latch-parasitic — Overview

## Goal

Add a `sta_edge` fixture that exercises the regime no public design
reaches: **latch-dominant timing borrowing under parasitics with an
integrated clock-gating cell (`dlclkp`) on the clock path**. The latch
borrowing model (R5, `v0.1.68`) is pinned only on the small, zero-wire,
hand-shaped `sta_edge/latch_borrow`; `dlclkp` appears in synth netlists
but in zero placed instances of the committed designs. This fixture
puts both under a hand-written SPEF and gates our `sta` against OpenSTA
on the same DEF/SDC/SPEF.

## Approach

New case `tests/designs/sta_edge/latch_parasitic/` following the
`sta_edge/*` pattern (`latch_borrow` for structure, `resistor_loop` for
the SPEF leg, `min_pulse_width` for the scratch-dir + pulse-row emit
style):

- `latch_parasitic.def` — hand-written sky130 DEF, latch-dominant:
  ~13 transparent latches across `dlxtn`/`dlxtp`/`dlxbn`/`dlrtp`/
  `dlrbp` arranged as two feed-forward latch pipes (master/slave phase
  alternation), one `dlclkp_1` ICG gating one pipe's clock branch, a few
  `dfxtp`/`dfrtn` sinks, `en`/`rst_n`/data ports.
- `propagated.sdc` — one SDC, `set_propagated_clock` (the ICG regime),
  staggered `set_input_delay` so latch-D arrivals land at different
  positions inside the borrow window.
- `latch_parasitic.spef` — hand-written SPEF covering all signal nets,
  with a designated coupling-cap-dominated net.
- `generate_ref.sh` — OpenSTA in `ghcr.io/librelane/librelane:3.0.16`,
  two modes sharing the SDC: `zero_wire` (no `read_spef`) and `spef`
  (`read_spef`). Golden keys `zero_wire` / `spef` in
  `latch_parasitic.reference.json`, each carrying the standard endpoint
  fields plus `pulse_width` rows.
- Tests in `crates/grus-eda-core/src/sta/analysis.rs`: two
  `compare_sta_edge` calls at `Tol::STRICT`, plus one dedicated test
  for the explicit acceptance checks (dlclkp mapping/skips, latch-D
  endpoint census, coupling-nonzero proof).
- `docs/results.md` dated entry: numbers, coupling delta, wall time,
  eval-pass count, any named residuals.

## Key decisions

- **Two parasitic modes, one SDC.** `zero_wire` vs `spef` goldens let
  the coupling-cap effect be proven nonzero on *both* sides (OpenSTA's
  own delta and ours), not just asserted ours-vs-ours. Cost is one
  extra `run_sta` call.
- **Feed-forward latch pipes only.** Latch `Q -> comb -> latch D` is
  valid (levelizes fine — it is a DAG), but any `D -> Q` cycle is
  rejected by `topological_levels` (documented restriction, R5). The
  pipes must not loop back. This topology is exactly the
  latch-Q→latch-D chain that `docs/path-delays.md` §5 names as
  *ungoldened* (through-latch `dly` clamp) — a divergence there is a
  bug report per the spec, not a fixture defect.
- **`dlclkp` treated as combinational clock gate + cell checks.** It
  has no `function`, so `gating_enables` does not claim its GATE pin;
  GATE gets the cell's `setup_rising`/`hold_rising` arcs (endpoint
  `u_icg/GATE`, as in `clock_gate`), CLK→GCLK propagates as an ordinary
  arc, and its `min_pulse_width` arc lands in `pulse_width_checks`.
  All `sky130_fd_sc_hd` cells come from the committed PDK libs — no
  invented Liberty.
- **`pulse_width` rows in the golden.** Every latch GATE and the ICG
  CLK carry `min_pulse_width` arcs; collecting them (proc copied from
  `min_pulse_width/generate_ref.sh`) extends the comparison to that
  family. Fallback if it diverges for out-of-scope reasons: drop the
  `pulse_width` key and name the divergence — `compare_sta_edge` only
  checks the family when the golden carries it.
- **Tolerance: `Tol::STRICT`** like every other `sta_edge` case.
  Residuals get named with numbers in `docs/results.md`; the tolerance
  is never widened silently.
- **Version**: patch bump `0.17.1 -> 0.17.2` (kurena fixture-ticket
  precedent: `async-latch-delay` 0.1.94→0.1.95, `deferred-check-arcs`).

## Risks / open questions (see `probe.md`)

1. Through-latch `dly` clamp (`path-delays.md` §5 known gap) may
   diverge under the pipe chains — measure first, fix or name.
2. OpenSTA's `read_spef` coupling-cap and bare-port-node handling on a
   hand-written file — measured rule exists for `gcd.rcx.spef`
   (full-on-first-node + half-on-second-node-owner), confirm on this
   fixture's shapes.
3. `pulse_width` family coverage on 13 latches + 1 ICG under propagated
   clock + SPEF.
4. Borrow-window sizing is iterative: pick period/delays/RC so arrivals
   span the window with a few past the cap (nonzero WNS/TNS).

## Files

- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.def`
- `tests/designs/sta_edge/latch_parasitic/propagated.sdc`
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.spef`
- `tests/designs/sta_edge/latch_parasitic/generate_ref.sh`
- `tests/designs/sta_edge/latch_parasitic/latch_parasitic.reference.json`
- `crates/grus-eda-core/src/sta/analysis.rs`
- `tests/designs/README.md`
- `docs/results.md`
- `docs/e3-sta.md`
- `Cargo.toml`
- `Cargo.lock`
