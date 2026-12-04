# tests — pins for the closure-pair bound

## Already-green regression net

From `crates/grus-eda-core/tests/drt.rs` and `maze.rs`'s `mod
tests` (~L8394–12950): `GCD_ROUTE_DIGEST` /
`GCD_ROUTE_DIGEST_OFF` and the picorv32 recorded digests;
`test_displacer_ripup_*`; `test_closure_fill_dedup` (asserts
`cl_fix_rounds == cl_fills + cl_fp_rounds` and `cl_pair_evals > 0`);
`test_net_graph_rebuild_identity`; AttemptCache / res-hist
determinism / rayon determinism tests. The leg-level parity from
`perf-drt-res-hist-mem` (gcd DEF sha256 `facb82e3…`, picorv32 iters
1–5 counters) is the baseline these must not move except the
documented observational `cl_*` drops.

## New pins (prove-it-red per AGENTS §2 rule 7)

### P1 — index superset equivalence (O1)

`test_layerpieces_index_matches_brute_force`: build a `LayerPieces`
on a fixture set (use `toy_tech`/`toy_tracks`/`Occupancy` seams or a
hand-built `ps: Vec<(RectDbu, BTreeSet<PaintSrc>)>`), run a scripted
`add` sequence covering: same-`xl` ties, wide pieces crossing the
window, pieces outside `s`, duplicate rects with distinct `next`,
and a fill that lands between two prongs. After each `add`, assert:

1. `lp.cand` equals the pair set a test-local brute-force
   reimplementation of the old full-map scan produces (nested loop
   over `map`, `notch_axis`, `seen` gate, `cand.insert`) —
   **literal set equality**, not just cardinality.
2. `phases.cl_notch_pairs` equals the brute-force `Some` count.
3. Draining `cand` yields the same `(ka,kb)` pop sequence as the
   brute-force frontier.
4. On a sparse fixture, `cl_pair_tests` for one `add` is `<
   map.len()` — the bound actually engages (guards against an
   index that silently scans everything).

Prove-it-red: shrink the query expansion (`r ⊕ s` → `r ⊕ (s-1)`
or drop the `big` list) → assertion 1/2 must go red on the
wide/duplicate fixtures; restore. A correct-but-slow index (scan
all) stays green on 1–3 — that is why assertion 4 exists; prove it
red by short-circuiting the index to full scan and checking 4
fails on the sparse fixture.

### P2 — `cand` dedup effective-order equivalence (O2, if it ships)

`test_layerpieces_cand_dedup_preserves_adjudication_order`:
fixture with duplicate-rect pieces (same `RectDbu`, distinct
`next`) arranged so several `PieceKey` pairs share one seen-key.
Run the fixpoint far enough to pop them; record the sequence of
seen-keys that reach `try_fill` (instrument via a test hook or by
comparing `cl_try_fills`/`cl_fills`/residual outputs). Assert:

1. The adjudicated seen-key sequence is identical with dedup on
   vs off.
2. `cl_fills`/`cl_rejects`/`cl_fix_rounds`/`cl_fp_rounds`/
   residuals identical; `cl_pair_evals`/`cl_seen_skips` drop
   (observational).
3. `cand` literal contents differ only by removed duplicate-rect
   pairs (assert the removed set is exactly the non-minimal
   `PieceKey` pairs per seen-key).

Prove-it-red: keep the **max** `PieceKey` representative instead of
min → the adjudication order inverts on the fixture → assertion 1
red; restore.

### P3 — counter identity (both options)

`test_closure_fill_dedup` already pins `cl_fix_rounds ==
cl_fills + cl_fp_rounds` and `cl_pair_evals > 0`; extend or add a
sibling asserting `cl_pair_evals <= cl_notch_pairs` (every pop was
a `Some` generation; `seen`-at-generation skips insertions) and
`cl_try_fills <= cl_pair_evals` (only seen-passing pops reach
`try_fill`) — cheap invariants that catch a counter wired to the
wrong event.

## Verify commands (final gate)

```
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `mod tests` pins only;
  production change is `LayerPieces`/`RoutePhases` per options.md.
