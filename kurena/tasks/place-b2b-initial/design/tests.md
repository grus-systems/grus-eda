# place-b2b-initial — Test plan

## New unit test — high-fanout boundary-span preservation

Location: `#[cfg(test)] mod tests` inside `b2b.rs`. The test calls
`b2b_initial_place` directly so it controls the seed positions (`u_x`/`u_y`
are in/out parameters).

### Fixture

Build a `DesignDb`/`TechDb` pair in the style of
`nesterov.rs::tests::synthetic_design()` (single `TEST_MACRO`,
`dbu_per_micron = 1000`, die ~200x200 µm so the seeded spread fits inside
the core), shaped so the assertion is sharp:

- 2 **fixed** cells `F_lo`, `F_hi` (`PlacementStatus::Fixed`;
  `cell_x_dbu`/`cell_y_dbu` at x = 0 µm and x = 100 µm, same y).
- 9 **movable** cells `M0..M7` interior plus `M_edge`
  (`PlacementStatus::Placed`; movable via `WaWirelengthPrecomp::new`'s
  `movable_cell_mask`).
- One net `HF` of degree 11 connecting `F_lo`, `F_hi`, and `M0..M7`,
  `M_edge` (one pin per cell; reuse the single-macro-pin pattern). List
  `F_lo`'s pin **first** in `net_pin_ids` so it wins min-coordinate ties
  (first-wins marking). No other nets — every movable cell's only
  connection is `HF`.
- Seed `u_x` before the call: `M0..M7` at x = 10,20,...,80 µm and
  `M_edge` at x = 110 µm (beyond `F_hi`, so it is the round-1 maxX
  extreme); seed **all** `u_y` (movable and fixed) to the same value so
  every pin's y coordinate is identical (same macro pin offset) and the Y
  axis is degenerate. Fixed cells' `u` entries hold their DEF positions
  (the production convention). `cell_w`/`cell_h` args = the macro size in
  µm; `core` covers the die.

### What the model does on this fixture

- Round 1, axis X: extremes are `F_lo` (pin ≈ 2 µm, fixed) and `M_edge`
  (pin ≈ 112 µm, movable) → one spring `F_lo↔M_edge`; `M_edge` is pulled
  toward `F_lo`.
- Round 2 onward: `M_edge` has collapsed to the low end, so the extremes
  are `F_lo` and `F_hi` — a fixed↔fixed pair → **no spring emitted**.
  `M0..M7` are interior on every round → **zero** springs → they stay at
  their seeds exactly (REG gives `b = REG·x0` ⇒ `x = x0`).
- Axis Y: all pin y-coordinates equal → `p_min == p_max` → no Y springs.
- The fixed↔fixed extreme pair is deliberate: it pins the net's boundary
  span at ~100 µm and guarantees the interior cells are never extreme.

### Assertions

- **Interior spread preserved** (the acceptance check):
  `max(x(M0..M7)) - min(x(M0..M7))` ≥ 60 µm (seeded 70 µm; no force ⇒
  expect ~exactly 70 — the bound leaves FP/clamp margin). The star model
  pulls every movable pin toward the net centroid (~50 µm) and collapses
  this spread to a small fraction of 70.
- **Boundary span preserved**: net x-span
  `(max pin x - min pin x)` stays ≥ ~95 µm (defined by `F_lo`/`F_hi`).
- **Spring engaged but bounded**: `x(M_edge)` ends strictly below its
  110 µm seed (the round-1 spring acted). With `F_lo` winning the min
  tie it settles near the low end; set the lower bound from the observed
  run with margin either way.
- Fixed cells untouched: `u_x`/`u_y` of `F_lo`, `F_hi` unchanged.

If the fixture's die/core sizing makes `WaWirelengthPrecomp` or the core
clamp awkward, adjust geometry (die ≥ seeded spread + cell sizes) — the
assertion structure is what matters.

### Why not an all-movable fixture

With no fixed pins on `HF`, the extreme pair is always movable: each
round the current min/max cells are pulled together, the boundary
 designation rotates to the next pins inward, and the span ratchets
closed over the ≥5 mandatory rounds — under *any* boundary-only variant,
including this spec-literal one. Fixed pins at both ends are what make
"boundary-span preservation" a stable, deterministic assertion.

### Red proof

The test must fail against the star model. Procedure (development-time,
not committed):

1. With `b2b.rs` + test in place but `nesterov.rs` still calling
   `cg_initial_place`, temporarily expose the star solver — e.g. keep
   `cg_initial_place` as `pub(crate)` under a temporary name or copy its
   body into the test — and point the test's solver call at it.
2. `cargo test -p grus-eda-core b2b` → the interior-spread assertion must
   fail (star collapses `M0..M7` toward the centroid).
3. Restore the B2B call, re-run → green. Delete every trace of the star
   path; `git grep cg_initial_place` in `src/` must return only the diag
   phase name/string literals.

## Existing tests that may move

- `nesterov.rs::test_gcd_nesterov_global_placement` — asserts
  `initial_overflow > 0.30` and HPWL bounds calibrated on the star model.
  B2B changes initial positions → `initial_overflow`, `initial_hpwl_um`,
  `final_overflow`, `final_hpwl_um` all shift. Update bounds only to
  measured values with rationale in the commit; do not widen blindly.
- `legalize.rs::test_{gcd,aes,jpeg,ibex,picorv32}_place_and_legalize` —
  assert legalized `final_hpwl_dbu` within 5% of `*.reference.json`
  `placed_hpwl_dbu` (OpenROAD). picorv32 sits at +4.88% — inside the bound
  by 0.12pt. If B2B regresses picorv32 past 5%, that is a real finding:
  record it in `docs/results/2026-12.md` and the commit message rather
  than loosening the tolerance in this ticket.
- `tests.rs::cli_place_diag_json` — asserts `schema_version`, phase key
  `cg_initial_place`, `global_placement.total_hpwl_um ==
  solver.final_hpwl_um`, and byte-identical DEF with/without the flag.
  All must still hold unchanged; the `boundary` string is not asserted.
- `test_run_nesterov_placement_with_diag_matches_undagged` — asserts the
  diag pass does not perturb the solver; unaffected structurally.

## Golden regeneration

Only one committed artifact is produced by `grus-eda place`:

- `tests/designs/latchscale/latchscale_s1.placed.def`

Procedure:

1. Check for the gitignored intermediate
   `tests/designs/latchscale/latchscale_s1.floorplan.def`. If present,
   re-run only the place leg with the release binary (same invocation as
   `generate.sh` lines ~84–89):
   `grus-eda place --tlef <nom.tlef> --lef <hd.lef> --def
   latchscale_s1.floorplan.def --out-def latchscale_s1.placed.def`.
   If absent, run `tests/designs/latchscale/generate.sh s1` (the yosys
   synth leg needs the container; floorplan+place run on host).
2. `git diff --stat` the DEF; confirm only `COMPONENTS` placements moved
   (NETS/columns/pins byte-stable modulo placement-driven track/pin
   shifts — inspect the diff, don't assume).
3. Downstream consumers of `latchscale_s1.placed.def` are the STA census
   tests `borrow_cone_census_latchscale` /
   `borrow_event_cap_sensitivity_latchscale` — both are placement-agnostic
   assertions (census print / cap-invariance), expected to pass unchanged;
   run them to confirm.

Everything else placement-adjacent is **not** affected: the five designs'
`*.placed.def`/`*.reference.json` are OpenROAD reference outputs;
`*.cts.ours.def`, `*.drt.ours.routed.def`, guides, and SPEF consume those
reference DEFs, not our placer output.

## Byte-determinism

- Run `grus-eda place` twice on `tests/designs/gcd/gcd.floorplan.def`
  (smallest real design) into two temp DEFs and `cmp` — must be
  byte-identical. Record both sha256 in the results entry.
- The algorithm is deterministic by construction (ordered accumulation,
  no RNG, no hash iteration); the double-run is the proof, matching the
  repo's `OURS-DETERMINISTIC` convention.

## Before/after HPWL measurement (commit-message evidence)

For each of gcd, aes, jpeg, ibex, picorv32 (floorplan.def inputs; the
large ones are gitignored but must exist for the verify lane — panic if
missing, never skip) plus latchscale s1:

1. **Before**: `git stash` the working changes (or build the parent
   commit in a scratch worktree), run
   `cargo test -p grus-eda-core place_and_legalize -- --nocapture` and/or
   `grus-eda place` on each floorplan.def; record GP `final_hpwl_um` and
   legalized `final_hpwl_dbu`.
2. **After**: same commands on the working tree.
3. Commit message table: design | GP HPWL before → after | legalized
   HPWL before → after | Δ%. Also note picorv32's `cg_initial_place`
   boundary total if a `--diag-json` run is cheap (the spec's "high-fanout
   behavior if measurable" — e.g. whether `_02814_`-class nets start closer
   to their final span).
4. Mirror the same numbers as a dated entry in `docs/results/2026-12.md`
   per the repo comparison-log rule.
