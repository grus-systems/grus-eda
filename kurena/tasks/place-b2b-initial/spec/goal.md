# place-b2b-initial: iterative bound2bound initial placement replacing the star model

Production ticket replacing the star-model `cg_initial_place` with an
iterative bound2bound (B2B) quadratic initial placement, following the
published RePlAce/ePlace-family method (Cheng et al., TCAD 2019 — a
reimplementation of a published method, fine for the public repository).

Motivation (all public evidence): the picorv32 placement investigation
(committed `tests/designs/picorv32/placement_probe_census.json` and the
`--diag-json` per-net measurements) showed that grus-eda's placement
degrades specifically on high-fanout nets, with routed-wirelength
consequences (+23.6k um placement main effect). The star model used in
`cg_initial_place` collapses high-fanout nets onto their centroid —
evidenced by artificially tiny initial HPWL (e.g. the 33-pin net
`_02814_` measuring 33.8k DBU at initial place, then inflating 22x
during global placement). The reference initial placement instead uses
iterative B2B: only bounding-box boundary pins are linked, with weights
inversely proportional to the pin-pair span, re-anchored over multiple
solver rounds. This matches the HPWL structure: interior pins are free,
and no artificial centroid collapse occurs.

## Scope

Replace the star-model initial placement in
`crates/grus-eda-core/src/placement/nesterov.rs` (`cg_initial_place`)
with an iterative B2B quadratic solve:

- Per net, per direction (x/y independently): identify the min/max
  boundary pins; link boundary pin pairs with weight
  `net_weight / max(span, min_diff)` where `net_weight` scales as
  `1/(degree - 1)` (preserving the current fanout scaling) and `min_diff`
  is a small positive floor preventing division blowup. Interior pins
  carry no quadratic term.
- Iterate: solve the quadratic system (existing Jacobi-preconditioned CG
  machinery may be reused), update positions, recompute boundary pins and
  weights, re-solve — up to 20 rounds, with early termination when the CG
  residual is small (reference uses 1e-5 with a minimum of 5 rounds).
- Fixed/IO pins anchor the system exactly as they do today.
- The existing `--diag-json` `cg_initial_place` boundary capture must
  keep working unchanged (it captures whatever positions the initial
  placement produces).
- Bump the workspace version in the same commit.

## Constraints

- This intentionally changes placement results: the final placed DEFs
  will differ from current goldens. Regenerate affected golden files in
  the same commit, with before/after evidence in the commit message
  (total HPWL of the golden designs before/after, and for picorv32 the
  high-fanout behavior if measurable).
- No changes to the Nesterov loop itself, the density solver, the lambda
  schedule, or the WA wirelength — those are the next ticket's scope.
- No CLI surface changes.
- Deterministic output: same input must produce byte-identical DEF
  across runs (the current placement is byte-deterministic — preserve
  that property).

## Non-goals

- No density-penalty regime change (separate ticket).
- No probe harness or census modifications; the before/after measurement
  on picorv32 is run post-merge outside this ticket.
- No timing-driven or weighted-objective placement.

## Files

- `crates/grus-eda-core/src/placement/nesterov.rs` (replace `cg_initial_place`,
  or factor the initial placement into a new module if cleaner)
- `crates/grus-eda-core/src/placement/mod.rs` if a new module is added
- golden DEF/report files under `tests/` requiring regeneration
- `Cargo.toml` workspace version bump
- unit/integration tests for the B2B initial placement
