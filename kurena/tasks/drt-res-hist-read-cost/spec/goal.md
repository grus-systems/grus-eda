# drt-res-hist-read-cost: make res_hist viable at picorv32 scale

`drt-res-hist` (merged `c2862b6`, opt-in via `--res-hist-step`,
default 0) proved the mechanism on gcd — unrouted 80 → 57 at
`RES_HIST_STEP=4` — but the picorv32 sweep legs were infeasible:
step-4 iter-1 commit wall was 7.7× base and iter-2 search exceeded
55 min vs ~255 s base. The read side (`res_hist.cells()` per
candidate + per-cell `get()` inside `edge_cost` during wave
search, plus the `stub_committed_rect`/`ResHist::cells` calls in
`try_pin_paint`) is the suspected cost, not the serial commit-side
accumulation.

This task makes the read side cheap enough that
`--res-hist-step 4` completes a picorv32 route in bounded time,
then re-measures whether the gcd gain survives at scale.

## Scope

1. **Profile first.** Instrument or sample the step-4 picorv32
   route far enough to name where the read-side time goes:
   `ResHist::cells` calls per edge/candidate, `edge_cost`'s
   per-cell `get()` loop, `stub_committed_rect` recomputation,
   or something else. Record the split in `docs/results.md`
   before choosing the fix — do not guess.
2. **Fix by measurement.** Candidate directions (pick by the
   profile, combinations allowed):
   - coarser `RES_HIST_QUANTUM` (fewer cells per shape → fewer
     `get()`s; trades price resolution — K1 was per-axis pitch,
     revisit honestly);
   - saturating per-edge res_term cap so long edges stop
     accumulating unbounded sums;
   - cache the per-edge/per-candidate cell-key set + term across
     the `foreign`/score recomputation paths that currently
     recompute it;
   - restrict `res_active` pricing to layers/regions where
     `res_hist` is non-empty (skip the `cells()` walk entirely
     on uncontested layers);
   - dense `Vec`-per-line storage (design doc K3) if hashing
     profiles hot.
3. **Re-measure.** `--res-hist-step 4` on gcd AND picorv32:
   unrouted census, `route_ms`, `iter_prov` tail shape (the §2.4
   rising-tail signal), peak RSS. One leg each is enough unless
   the fix changes the cost model (then a small step sweep
   {2,4,8} on gcd only).
4. **Honest gate.** If no fix gets picorv32 step-4 under a
   defensible bound (target: ≤ ~3× the step-0 leg wall), say so
   with numbers and leave `RES_HIST_STEP_DEFAULT = 0` — do NOT
   flip the default on a maybe. If it does get there AND the
   unrouted/`iter_prov` evidence is good, the default flip is a
   decision-card question — present the data, don't decide
   unilaterally.

## Hard constraints

- Step-0 (`--res-hist-step` unset / 0) must stay byte-identical:
  same digests, `GCD_OCC_OFF_DIGEST`, goldens.
- The cost model change, if any, must be deterministic and
  thread-count independent (same snapshot discipline as today).
- `docs/e6-negotiation.md` §2 constants table updated if knobs move.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (read-side hot paths)
- `crates/grus-eda-core/src/drt/` res-hist store (`ResHist`,
  `ResKey`, `shape_cells` — wherever they live post-merge)
- `docs/results.md` dated entry (profile split + before/after)
- `docs/e6-negotiation.md` if constants/knobs change
