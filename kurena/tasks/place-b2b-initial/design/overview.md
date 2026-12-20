# place-b2b-initial — Overview

Production algorithm ticket. `cg_initial_place` in
`crates/grus-eda-core/src/placement/nesterov.rs` solves a star-model
quadratic (every pin of a net pulled toward the net centroid with weight
`1/(degree-1)`). The picorv32 placement investigation
(`tests/designs/picorv32/placement_probe_census.json`, the `--diag-json`
per-net phases) showed this collapses high-fanout nets onto their centroid:
the 33-pin net `_02814_` measured 33.8k DBU at initial place and inflated
~22x during global placement. This ticket replaces the star model with an
iterative bound2bound (B2B) quadratic initial placement — the published
RePlAce/ePlace-family method (Cheng et al., TCAD 2019) — per the spec in
`kurena/tasks/place-b2b-initial/spec/`.

## Boundary decisions (recorded choices)

- **Boundary-involving spring topology (implemented).** The spec-literal
  reading (one spring between the two extreme pins, interior pins free)
  was implemented first and measured worse (jpeg legalized +8.9% vs star,
  picorv32 over bound). Per `algorithm.md`'s fallback clause, emission was
  upgraded to the fuller Kraftwerk2/OpenROAD predicate: every pin pair
  involving at least one axis-boundary pin gets a spring, weighted by the
  *pair's* span. Interior pins couple to the boundary pins — this is what
  preserves net span structure and fixes the star model's centroid
  collapse.
- **New module `placement/b2b.rs`.** The solver is ~250 lines plus tests;
  `nesterov.rs` is already ~880 lines. `b2b.rs` exposes
  `pub(crate) fn b2b_initial_place(...)` with the same in/out contract as
  `cg_initial_place` (positions in `u_x`/`u_y` in microns, fixed cells'
  `u` entries already hold their DEF positions). `cg_initial_place` is
  deleted; the call site in `run_nesterov_placement_impl` is a one-line
  swap. `mod.rs` gains `pub mod b2b;`.
- **Constants are internal, not config.** `NesterovConfig` is untouched
  (no CLI surface change). Rounds/tolerance/floors live as named constants
  in `b2b.rs`; see `algorithm.md` for values and their reference mapping.
- **Diag boundary unchanged.** `NesterovNetDiag.cg_initial_place` keeps its
  name and capture point (immediately after the initial-place call, before
  the deterministic perturbation). The schema (`schema_version: 1`, phase
  key `cg_initial_place`) is unchanged; only the human-readable `boundary`
  description string in `main.rs` is reworded. The phase now measures B2B
  output — that is the intended semantics ("captures whatever positions the
  initial placement produces").
- **Fanout escape kept.** OpenROAD's `initialPlaceMaxFanout=200` skips
  nets at or above 200 pins; the boundary-involving emission is O(degree)
  per net per axis so the cap is a modeling choice, not a runtime
  requirement — but measurement showed disabling it worsened jpeg, so
  `B2B_MAX_FANOUT = 200` is kept (`algorithm.md`).
- **REG strengthened to 3e-4 (deviation).** The planned `1e-6` anchor is
  nearly numerical-only; a sweep showed jpeg's legalized gap vs OpenROAD
  is bistable in REG — `3e-4` measured best (+0.54%) with all designs
  inside the 5% bound — see `algorithm.md`.
- **Determinism is a hard requirement.** Springs are stored in flat `Vec`s
  built in net order / pin order; `apply_a`, `diag`, and `b` accumulate in
  that order. No `HashMap`/`HashSet` iteration may influence FP summation
  order. Same input ⇒ byte-identical DEF.

## API shape

- `b2b.rs`: `pub(crate) fn b2b_initial_place(design_db, wl_precomp, u_x,
  u_y, cell_w, cell_h, core)` — same parameters as `cg_initial_place` minus
  `max_iters` (round count and inner CG budget are internal constants).
- Internal per-round pipeline (details in `algorithm.md`): mark boundary
  pins per net per axis → assemble per-axis spring systems → Jacobi-PCG
  solve each axis warm-started at current positions → clamp movable cells
  to core → relative-residual check → repeat up to 20 rounds, early exit
  when residual ≤ 1e-5 after ≥ 5 rounds.
- `nesterov.rs`: call-site swap only; Nesterov loop, density solver, lambda
  schedule, WA wirelength, perturbation, and overflow accounting untouched.
- `main.rs`: only the `boundary` description string inside
  `build_place_diag_report` is reworded (schema-compatible).

## Non-goals

- No changes to the Nesterov loop, density penalty, lambda schedule, WA
  wirelength model, legalization, or any CLI flag/argument.
- No density-regime or weight-tuning follow-ups; if B2B regresses a golden
  beyond its bound, that is surfaced in the commit/results entry, not tuned
  away in this ticket.
- No picorv32 before/after probe harness — the spec scopes the high-fanout
  measurement as "if measurable" post-merge evidence; this ticket records
  total HPWL before/after for the golden designs.
- No new crates.

## Files

- `crates/grus-eda-core/src/placement/b2b.rs` (new)
- `crates/grus-eda-core/src/placement/mod.rs`
- `crates/grus-eda-core/src/placement/nesterov.rs`
- `crates/grus-eda/src/main.rs` (diag `boundary` string only)
- `tests/designs/latchscale/latchscale_s1.placed.def` (regenerated golden)
- `Cargo.toml` (workspace version bump, same commit)
- `docs/e2-placement.md`, `docs/results/2026-12.md`, `docs/status.md`
  (only if measured numbers move the E2 line)
