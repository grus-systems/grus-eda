# perf-drt-closure-pairs: bound the LayerPieces::add pair-scan volume

Follow-up from `perf-drt-res-hist-mem` (v0.18.5, merged `602947e`).
The completed picorv32 `--res-hist-step 4 --ripup-mode displacer`
leg (`tests/designs/picorv32/runs/drt-res-hist-mem-fix2/route.log`,
extract `tests/designs/picorv32/picorv32.drt.res-hist-mem.postfix.log`)
shows iter-6 `drt: phases`:

- `closure=5757.7s` of `route=6146.4s` — **78 % of the whole
  8-iter route_ms=7,475,236** is one straggler iteration
- `cl_pairs=2,838,378,295` candidate pops (~2 µs each ≈ the wall)
- `cl_fills=423,414` committed fills, `cl_fill=808ms` total —
  `try_fill` itself is negligible
- `cl_build=38ms` — `LayerPieces::new` pair scan is negligible
- `closure_calls=3,369`

Arithmetic: ~423 K fills × ~6.7 K-piece `map` ≈ 2.8 G pair tests.
`LayerPieces::add` (`maze.rs`) currently scans **every** entry of
the per-layer `map` for each committed fill — `notch_axis` +
`seen.contains` per pair — even though a notch pair requires x/y
proximity under spacing `s`. The `seen` gate (6d6a531) stopped
re-insertion into `cand`; the O(N) scan per fill remains.

This is the named residual recorded in `docs/results.md`
(2026-12-04): "genuine frontier volume on `net[4980]`-class nets
remains". Bounding it output-invariantly is the difference between
s4+displacer being a ~2 h quality lever and a plausible default
posture.

## Scope

1. **Attribute first**: confirm `add`-scan dominance with numbers
   (per-net top contributors, `cl_notch_pairs` generation count vs
   pop count, map sizes). `cl_void` (56 s) and any secondary term
   get a line each; the dominant term gets the fix.
2. **Bound output-invariantly**: enumerate only pairs that can
   satisfy `notch_axis` — e.g. an x-interval index / sorted-window
   structure over `map` consulted by `add` (and `new` if it
   shows up). The candidate *set* inserted into `cand`, the
   `PieceKey`/`next` assignment sequence, the `seen` gate
   application, and therefore the BTreeSet pop order must be
   **identical** — same fills, same order, same residuals.
3. **Re-measure**: picorv32 s4 leg (at minimum the iter-6
   straggler; full leg if feasible), gcd s4 parity legs,
   optionally a jpeg spot leg since jpeg showed 140 M-eval
   single-net closures.

## Hard constraints

- **Output-invariant**: identical fill sequence → identical DEF
  digest. picorv32 s4 DEF sha256 must remain
  `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`;
  unrouted census `guided=6744 routed=5292 unrouted=1452` and all
  routing-decision counters identical. `cand` contents and pop
  order identical — `PieceKey.next` ordering is semantic.
- Observational counters (`cl_pairs`, `cl_notch_pairs`,
  `cl_seen_skips`, `cl_*_ns`) may legitimately drop — that is the
  point — but the drop must be documented like the res-hist-mem
  entry did for `cl_pairs`.
- Determinism preserved (no hashmap iteration order leaks).
- Long legs run in the **main checkout**
  (`tests/designs/*/runs/`, gitignored) — never inside
  `.kurena/wt/` (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`LayerPieces`,
  `close_self_spacing`, `notch_axis` window derivation)
- `docs/results.md`, `docs/status.md`, `docs/e6-drt.md`
- `tests/designs/*/runs/` outputs are gitignored — commit
  extracts per the established `.log` convention
