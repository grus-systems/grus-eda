# options — candidate bounded fixes

Selection rule: the attribution counters pick the disease
(`attribution.md` decision table). Every option must preserve the
routing decision stream — same fills, same `Reject` identity, same
residuals, same `PieceKey.next` sequence — or be gated as
route-affecting (none is planned). "Invariant" below means
bit-identical DEF + identical routing-decision counters, not merely
similar output. Observational `cl_*` counters may drop where the
option removes work; each drop is documented.

## O1 — spatial index for `LayerPieces::add` (scan-reject disease)

Target: `add` (~5789) scans all `map` entries per committed fill.
Replace the full scan with a candidate enumeration that returns a
**superset** of the `notch_axis`-positive partners; `notch_axis`,
the `seen` gate, and `cand.insert` then run exactly as today, so the
inserted `cand` set is identical by construction.

Necessary condition used for the superset: `notch_axis(p,q,s)` is
`Some` only when the two rects are within `s` on **both** axes —
the gap axis has overlap `ov ∈ (-s,0)`, the facing axis has
`ov ≥ 0`; in both cases the 1-D interval separation is `< s`.
Equivalently the partner rect intersects `r` expanded by `s` on all
four sides (closed expansion is a safe superset of the strict
`(-s,0)` gap).

Concrete index (per `LayerPieces`, rebuilt never — insert-only):

- `cell = max(s, 1)` DBU; `buckets: BTreeMap<(i32,i32), Vec<PieceKey>>`
  mapping grid cell → piece keys whose closed rect overlaps the
  cell; `big: BTreeSet<PieceKey>` for pieces overlapping more than
  `BIG_CELLS` (start 256) cells — scanned linearly every query.
- `add`/`new` insert the piece's key into every overlapped cell
  (or `big`); cell coords via `div_euclid` so negative DBU is exact.
- Query: cells overlapped by `r ⊕ s`, collect keys into a scratch
  `BTreeSet<PieceKey>` (dedup — a piece spans many cells), union
  `big`, then run the existing `notch_axis` → `cl_notch_pairs` →
  `seen.contains` → `cand.insert` body unchanged.
- `cl_notch_pairs` stays identical: the superset contains every
  true notch pair, extras return `None` from `notch_axis` and are
  not counted. `cand` contents and pop order are therefore
  identical.

Cost: query = `O(cells_in_window + candidates + big.len())`;
insert = `O(cells_per_piece)` amortized, large pieces deferred to
`big`. Worst case (many `big` pieces, or a huge fill window)
degrades toward the old scan — bounded, never worse than O(map).
Cell size / `BIG_CELLS` are measured constants; if `big.len()`
proves hot on the leg, the named fallback is a centered interval
tree on x with per-node y-sorted lists (more code, same
superset contract) — do not ship it unprompted.

Applies to `new` only if attribution shows `cl_build`/`new` pairs
matter — today `cl_build=38ms`, so `new` keeps its existing
x-window enumeration and only seeds the index.

## O2 — dedup `cand` by adjudicated rect-key (seen-skip disease)

Target: if `cl_pair_evals ≈ cl_seen_skips` — `cand` is full of
distinct `PieceKey` pairs that share one `(RectDbu,RectDbu)`
seen-key (duplicate-rect pieces: repeated identical fills carry
different `next`). They all pop; the first adjudicates, the rest
`seen`-skip — pure pop-stream waste.

Change: alongside `cand`, keep
`cand_rep: BTreeMap<(RectDbu,RectDbu),(PieceKey,PieceKey)>` — the
**minimum** `PieceKey` pair queued per pending seen-key.

- On generation (same `notch_axis`/`seen.contains` gates as now):
  if `seen` already has the rect-key, skip (unchanged). Else let
  `p` be the new pair and `e` the current rep: keep `min(p,e)` —
  remove the loser from `cand`, insert the winner, update `cand_rep`.
- On pop: after `seen.insert(key)` succeeds, remove `cand_rep[key]`
  (the rep is being adjudicated; future generations hit `seen`).

Equivalence argument (the part acceptance gates on): `cand` is a
`BTreeSet` ordered by `(PieceKey,PieceKey)`; among all queued pairs
sharing a seen-key, the minimum pops first and is the only one that
can pass `seen.insert` — every larger duplicate was guaranteed a
`seen`-skip `continue` with no routing effect. Keeping only the
minimum therefore preserves the **adjudication-relevant pop
stream** exactly: same rect-keys reach `try_fill`, in the same
relative order, with the same `axis`/`seen` outcomes. Literal
`cand` contents differ (duplicates removed) — this is the intended
observational change, like `cl_pairs` under `6d6a531`; it is
**not** "cand identical" in the literal sense and must be called
out as such in results.md. `PieceKey.next`/piece creation is
untouched; `cl_notch_pairs` still counts every `Some` generation;
`cl_pair_evals`/`cl_seen_skips` drop (that is the fix).

Gated: ships only if attribution shows seen-skips dominate **and**
the effective-order argument is accepted; otherwise O1/O3 or a
named residual.

## O3 — cheaper `cand` container (pop-cost disease)

If pops remain dominant after O1+O2 (genuine distinct-pair
frontier), the wall is `BTreeSet::pop_first` + `seen` lookup per
pop. Options, all preserving exact pop order:

- Pack `PieceKey`/`cand` keys smaller (bias i32 coords to u32,
  concatenate to `u128` coord + `u64 next`; lexicographic order is
  preserved) — halves node bytes, cheaper compares.
- Replace `cand` with a bucketed priority structure over the
  packed key (most-significant-word buckets + per-bucket `BTreeSet`)
  — same `pop_first` semantics, better cache behavior.

Micro-opts only; do not precede O1/O2 measurement.

## O4 — void-fill `add` enumeration skip (opportunistic)

`close_voids` (~6134) calls `lp.add` for void fills; the adjacent
comment (~5975) asserts a void-fill "cannot open a new notch". If
the attribution counters show `cl_void_fills` material **and**
void-add pair tests yield zero `cl_notch_pairs` across legs,
`add` gains an `enumerate: bool` — void calls insert into
`map`/index but skip pair enumeration. Output-invariant **only**
under the verified zero-notch condition; keep a counter
(`cl_void_pair_tests`/`cl_void_notch`) so a regression is visible.
Small expected win; do not lead with it.

## Named residuals (do NOT ship as fixes)

- Shrinking the *genuine* distinct-rect-pair frontier (fewer real
  notch pairs adjudicated) changes fills/residuals → output-
  affecting → residual, documented with the measured floor.
- Capping `cand` size, evicting `seen`, or altering `PieceKey.next`
  — all semantic.
- Changing `notch_axis`, `try_fill`, `fill_admitted`, or the
  fixpoint/`close_voids` order.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `LayerPieces` index /
  `cand_rep` / container, `RoutePhases` counters, call sites.
