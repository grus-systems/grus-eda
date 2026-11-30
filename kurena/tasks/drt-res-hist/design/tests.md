# tests — as-built pins and verify triage

Three layers are already landed: maze.rs internal unit pins,
tests/drt.rs integration pins, and the digest/golden re-pins the route
change forced. This file records what they prove and how to triage a
verify failure without weakening them.

## 1. Internal unit pins — `maze.rs` `#[cfg(test)] mod tests`

Fixtures: `toy_tech` (1 layer, `pitch=340`, `w=140`, `s=140` →
`w2=70`, `halfw[0]=70`, `spc[0]=140`), `toy_tracks` (coords
`{0,1000,2000,3000}` both axes → `quantum[0]=1000`), `toy_occ`,
`commit_wire` (commits `[lo-70, t-70, hi+70, t+70]` as
`Occupant::Net(7)`).

- `test_shape_cells_buckets` — `cells` vs `rasterize` window parity,
  half-open bucket boundaries, negative-coordinate `div_euclid`,
  degenerate `lo == hi`, and the layer bound.
- `test_shape_cells_endcap` — committed-rect discipline: the exact
  7-key `span_rect` set vs the 5-key un-endcapped paint set, proving
  callers must pass committed rects.
- `test_res_hist_demand_and_apply` — demand nonempty, cross-hit dedup,
  `apply` +1/key/iteration, accumulation, `RES_HIST_CAP` saturation.
- `test_res_hist_fallback` — the strict/inclusive window-edge case,
  including a `lo > hi` gap hit, emits scanned-line keys.
- `test_edge_cost_res_hist` — exact `base + step·Σhist` delta on
  clean and occupied edges; `hard`, `Disabled`, and `Obs`-blocked
  gates; prove-it-red core.
- `test_res_hist_step_zero_inert` — `step = 0` never prices even with
  a populated map (`pricing()` false).
- `drt_search_inputs_are_sync_send` — includes
  `assert_sync_send::<ResHist>()`.

Prove-it-red already recorded (`644afbb` commit body): forcing the res
term off turned `test_edge_cost_res_hist` and
`test_res_hist_step_zero_inert` red — the clean-edge cost dropped to
`Some(1)` (`Some(57)` at the original step-8 pin, `Some(29)` after the
K2 step-4 re-pin). Do not rerun the break-check unless a verify fix
touches the term.

## 2. Integration pins — `tests/drt.rs`

- `GCD_ROUTE_DIGEST = 0xf3f9e726c76ff07d` — re-pinned at the K2 step
  (`routed=189 → 212`, `unrouted=80 → 57`); identical across thread
  counts by the ordered-commit contract. A drift means routed
  geometry, connectivity, or iteration stats changed — find the cause,
  do not re-pin blindly.
- `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` — the `OccMode::Disabled`
  leg captured on the pre-change tree; byte-identity acceptance made
  checkable. A drift here is always an implementation bug (demand
  leaked under `Disabled`, or the read side priced a store it should
  never populate).
- `test_unrouted_probe_gcd` literals — 57 unrouted nets / 78 failed
  pins (`neg_attach_stub` 45, `neg_wave` 29, `geom_pocket` 4) at
  `RES_HIST_STEP = 4`, joined to the golden `ours_router.unguided`.
- `test_res_hist_step_divergence` — identical inputs, enabled step vs
  `0` must produce different gcd route digests. This is the
  route-level prove-it-red. **If the ship posture becomes
  disabled-by-default, this test must compare an explicit enabled
  step (the K2 pick 4) vs `0` — not default-vs-`0`.**
- `test_rayon_route_determinism` / `test_maze_determinism` — gcd
  route digest identical across `threads = 1/8/8` and across repeat
  runs; `&ResHist` is read-only inside `par_iter`.
- `test_maze_census` — asserts `iter_stats` invariants and prints the
  `iter_progress`/`iter_prov` series transcribed into
  `docs/results.md`.

Not pinned: `iter_stats.prov_collisions` direction (the plateau
metric is a measurement, not a test assertion — a "prov decreased"
assert would be flaky across designs); `res_hist` contents (transient
router state — the *effect* is pinned via digest divergence + the
results entry).

## 3. Goldens and digest files

- `tests/designs/gcd/gcd.drt.ours.reference.json` +
  `gcd.drt.ours.routed.def` — regenerated via
  `tests/designs/generate_drt_ours.sh gcd` then verified by
  `check_drt_ours.sh gcd`; `test_e2e_ours_def_deterministic_gcd`
  re-emits byte-equal.
- `tests/designs/picorv32/picorv32.drt.ours.reference.json` and the
  `#[ignore]`d picorv32 probe literals — **deferred**: picorv32 route
  legs are infeasible under res-hist this session (measurement.md §2).
  Do not run the ignored picorv32 legs as part of verify; they are
  stale by name, not silently.

## 4. Verify-failure triage

- `GCD_OCC_OFF_DIGEST` red → code bug; fix `maze.rs`, never the pin.
- `GCD_ROUTE_DIGEST` / probe-literal red → first prove whether a
  verify fix changed route output. If yes, re-capture through the
  committed scripts/tests and name the run in the comment. If no code
  changed, the pin was already stale — find the real cause.
- `test_res_hist_step_divergence` red → the term is inert; check
  `res_hist.pricing()` is reached on iter 2+ and demand is nonempty —
  a design defect, not a test to weaken.
- Determinism red → `&ResHist` must stay read-only inside `par_iter`
  and mutation must stay in the serial commit tail; fix the sharing,
  not the test.
- Golden/script mismatch → rerun the exact committed script, `git
  diff` the output, and find the cause (E0 rule 1); never hand-edit
  golden numbers.

## 5. Contingent posture-change pins

Only if `decision.md` §1 chooses disabled-by-default:

- `GCD_ROUTE_DIGEST` is expected to return to the pre-res-hist Enabled
  digest (the `0xef2b3ff70271a2e9` value named in the test comment),
  but must be re-captured by a fresh run — expected, not assumed.
- `test_unrouted_probe_gcd` literals are expected to return to the
  pre-change decomposition (80 unrouted nets / 93 failed pins;
  `neg_attach_stub` 54, `neg_wave` 35, `geom_pocket` 4 — the totals
  are `e6-negotiation.md` §1, the class split is the `e6-drt.md` §7
  probe paragraph), again proven by run.
- The gcd golden pair is regenerated via the committed scripts for the
  step-0 Enabled route; picorv32 stays deferred.
