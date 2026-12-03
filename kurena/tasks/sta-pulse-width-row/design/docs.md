# sta-pulse-width-row — docs

## `docs/results.md`

Append one dated entry, `### YYYY-MM-DD — sta-pulse-width-row:
min_pulse_width checks on sequential cells only (v0.18.3)`, in the
established style (see the 2026-12-03 `sta-spef-strict` entry it
follows). Required content:

- **Mechanism**: OpenSTA rows `report_pulse_width_checks` on
  sequential cells only; `build_graph` now gates
  `TimingType::MinPulseWidth` on `lib_cell.is_sequential ||
  lib_cell.is_latch`, deferring other cells' arcs to
  `recognized_check_arcs["MinPulseWidth"]`. Cite
  `sta-spef-strict/design/mechanism.md` §B as the determining
  analysis; note the rejected `clock_gating_integrated_cell` schema
  alternative stays rejected.
- **Lib census**: 69 `min_pulse_width`-carrying cells in
  `sky130_fd_sc_hd__tt_025C_1v80.lib`; 6 non-sequential
  (`dlclkp_{1,2,4}`, `sdlclkp_{1,2,4}`); only `dlclkp_1` instantiated
  (`latch_parasitic`, `clock_gate` `u_icg`).
- **Before/after table** per mode on `latch_parasitic`:
  `pulse_width` rows 22 -> 21 (`u_icg/CLK (low)` gone),
  `MinPulseWidth` deferred 3 -> 4, `total_endpoints` -1,
  `arcs_skipped` +1.
- **Residual re-measurement**: `pulse_width` count mismatch vs the
  OpenSTA golden resolves; strict residual expected 19 -> 18 per
  mode — record the *measured* numbers (re-run the comparator; the
  pinned tests alone do not measure vs `reference.json`).
- **`clock_gate` caveat**: our report also drops `u_icg/CLK`'s row;
  the fixture golden carries no `pulse_width` array so no comparison
  changes — state this explicitly so the census claim is honest.
- **Regression statement**: `async_arcs`/`check_arcs`/
  `min_pulse_width` pulse goldens unchanged; no design-level STA
  golden has ICG cells; `cargo test --workspace --profile verify` +
  clippy `-D warnings` status; name what ran vs untested.

## `docs/e3-sta.md`

~L288: the deferred-check enumeration "`non_seq_*`, `preserve`,
async `Clear`/`Preset`, and `min_pulse_width` off the clock network"
becomes "...and `min_pulse_width` arcs off the clock network or on
non-sequential cells (OpenSTA rows pulse checks on sequential cells
only — `dlclkp`/`sdlclkp` excluded)". Keep it to the mechanism; point
at the `results.md` entry for numbers. Check the surrounding
latch/parasitic paragraph (~L546 area per `sta-spef-strict` docs.md)
for any clause that now reads stale.

## `docs/status.md`

- **Last-updated chain** (~L8): prepend `Last updated: 2026-12-XX
  (v0.18.3 sta-pulse-width-row — ...)` and demote the current entry
  to `Previous:`, matching the established format.
- **E3 row**: the `sta_edge/latch_parasitic` residual clause
  currently names the launch-pairing family *and* implies the
  pulse-row mismatch; update so the `pulse_width` 22-vs-21
  divergence is recorded as resolved (sequential-cell gate) and the
  residual is the launch-pairing family at the re-measured count.

## `tests/designs/sta_edge/latch_parasitic/PINNED.md`

- Residual-vs-golden section: drop the "`pulse_width` count 22 vs 21"
  clause from both mode descriptions; write the re-measured counts
  (expected 18/18 — confirm).
- Lineage paragraph: unchanged (still our report re-shaped; the
  script is the only writer).

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/PINNED.md`
