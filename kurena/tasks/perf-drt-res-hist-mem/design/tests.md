# tests — remaining pins for the closeout

## Already-green regression net (verified on this branch)

From `crates/grus-eda-core/tests/drt.rs` and `maze.rs`'s
`mod tests`:

- `GCD_ROUTE_DIGEST` (`0x9e55ce1b47630d34`) / `GCD_ROUTE_DIGEST_OFF`
  and the picorv32 recorded digests — semantic-drift pins.
- `test_displacer_ripup_*`, `test_closure_fill_dedup` (asserts
  `cl_fix_rounds == cl_fills + cl_fp_rounds` and
  `cl_pair_evals > 0`), `test_net_graph_rebuild_identity`,
  AttemptCache tests, res-hist determinism tests
  (`route_digest(&rh0) == route_digest(&bp)`), rayon
  determinism tests.
- Leg-level parity already recorded in `docs/results.md`
  2026-12-04: gcd DEF sha256 `facb82e3…` byte-identical across
  the census/fix/fix2 legs; picorv32 `drt: res iter=` /
  `drt: iter` / `drt: phases` counters identical for iters 1–5
  except `cl_pairs` (observational — see docs.md §1).

## New pin — `cells_sorted`/`intersect_sorted` demand equality

The memo asks for the prescribed unit pins "if cheap" — they
are: every seam already exists in `maze.rs`'s `mod tests`
(`toy_tech`, `toy_tracks`, `Occupancy::new`, `ResHist::new`,
`commit_wire`, `scan_wire`, `ResCtx`, `record_hits`,
`res_hist_fixture`, `span_rect`, `rect_expand_s`,
`fallback_line_keys` — ≈L8394–12950).

Add `test_cells_sorted_intersect_demand_equality` (name
indicative) with three assertions:

1. **`cells_sorted` ≡ set semantics.** For a spread of rects
   (committed `span_rect`, `⊕ s`-expanded via
   `rect_expand_s`, disjoint, degenerate),
   `cells_sorted(hist, occ, layer, r)` equals
   `hist.cells(occ, layer, r, &mut v, CellSite::Write)`
   collected into a `BTreeSet` then iterated — i.e. sorted,
   deduped, same membership as the pre-change `BTreeSet`
   collect the function replaced.
2. **`intersect_sorted` ≡ `BTreeSet::intersection`.** On
   synthetic sorted-deduped `ResKey` slices (empty, disjoint,
   partial overlap, equal, nested ranges), the drained output
   collected into a set equals the `BTreeSet` intersection;
   each common key is emitted once per call.
3. **`record_hits` end-to-end.** On the `commit_wire` fixture
   used by `test_res_hist_demand_and_apply`, run `record_hits`
   and assert `rctx.demand` equals a test-local reference that
   recomputes `demand(h)` with `BTreeSet` intersections over
   `cells_sorted` outputs plus the `fallback_line_keys` rule
   (both intersections empty → fallback). If assertion 3's
   fixture plumbing exceeds ~80 lines, ship assertions 1+2 and
   record 3 as a named follow-up in the commit message — the
   memo's "if cheap" clause permits this.

## Prove-it-red (AGENTS §2 rule 7)

- Break `intersect_sorted` (e.g. drop the `Equal`-arm push or
  swap a comparison arm) → assertion 2/3 must go red; restore.
- Break `cells_sorted` dedup (remove `v.dedup()`) → assertion 1
  must go red on a fixture with duplicate emissions; restore.
- Existing pins are not expected to move — the change under
  test already landed; if one does go red that is a real
  regression to investigate, not noise.

## Verify commands (final gate)

```
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

No release build or leg re-run is required — the pin is
test-module-only and the legs are complete.
