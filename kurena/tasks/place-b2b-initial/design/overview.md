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

- **Spec-literal spring topology.** Per net, per axis (x/y independently),
  only the min-boundary pin and the max-boundary pin are linked by one
  quadratic spring. Interior pins carry **no** quadratic term. This is the
  literal spec text ("link boundary pin pairs", "interior pins are free",
  "interior pins carry no quadratic term") and is also the strictest reading
  of "bound2bound". See `algorithm.md` for the considered-and-rejected
  fuller variant (Kraftwerk2/OpenROAD link every pin pair involving a
  boundary pin, interior↔boundary included) and why the literal reading was
  chosen.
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
- **No fanout escape.** OpenROAD's `initialPlaceMaxFanout=200` exists
  because its pair loop is O(degree²). Boundary-only linking emits at most
  one spring per net per axis, so assembly is O(total pins) per round and no
  fanout cap is needed. Nets of any degree ≥ 2 participate.
- **REG kept.** The existing `REG = 1e-6` diagonal anchor to the entry
  positions (`u` at function entry = core center for movable cells) is
  retained per axis so spring-free cells stay put and every connected
  component stays positive definite.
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
