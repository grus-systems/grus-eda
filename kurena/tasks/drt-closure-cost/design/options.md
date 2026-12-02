# options — candidate bounded fixes

Selection rule: the attribution counters pick the disease; the fix
must preserve `ClosureResult` semantics exactly (same fills, same
Reject order, same residuals) unless it is explicitly gated as
route-affecting and measured. **Output-invariant speedups are
strongly preferred** — they hold every digest pin on both legs and
need no `MazeConfig` surface. Change sites stay inside the
closure/attach path (`close_self_spacing`, `close_voids`, `try_fill`,
`'outer`/`try_pin_paint`) per the ticket scope.

## O1 — incremental `'fix` adjudication (fill-cascade disease)

Today each admitted fill triggers `ps.sort_by_key` + a full
`O(pairs)` re-walk; `seen` skips re-adjudication but the walk itself
repeats per round → O(fills × pairs).

Exact-order-preserving restructure:

- Give each piece a stable id at build; keep `ps` in the same
  sorted order the per-round `sort_by_key` produces (stable sort ⇒
  new fills insert after equal-key incumbents — `partition_point`
  insertion replicates it).
- A pair's `notch_axis` verdict is immutable (rects never mutate
  inside a call; `occ`/`mask`/`cover` are read-only during closure).
  Cache per-pair state `Notch/NotNotch/Adjudicated` keyed by
  `(min_id, max_id)` — replaces the `(RectDbu,RectDbu)` `seen` set
  and kills the re-walk of resolved pairs.
- The subtlety: `break 'pair` leaves later pairs unadjudicated, and
  insertion reorders indices — the "first admissible pair in current
  sorted order" must be reproduced exactly. Implement as an ordered
  candidate frontier over stable ids (lazy pair enumeration in
  (position_i, position_j) order with an order-maintenance list), or
  prove the simpler variant below equivalent.
- **Simpler equivalent-risk variant**: keep the per-round full walk
  but make each step O(1)-ish — precompute per-piece sorted partner
  lists once per call (x-window via `partition_point` on the sorted
  `ps`), iterate only in-window pairs, and skip `seen` pairs via a
  per-piece bitset/`BTreeSet` of adjudicated partner ids. Still
  O(rounds × in-window pairs) but with a much smaller constant and
  no `BTreeSet<(RectDbu,RectDbu)>` allocs per revisit. Whether this
  is enough depends on `cl_pair_evals` magnitude.

Cost: medium-high (order semantics are the risk). Win: removes the
quadratic-in-fills term entirely if the frontier version lands;
constant-factor only for the variant.

## O2 — `'outer` Reject batching / incremental pieces (Reject disease)

If `cl_rejects` dominates: each Reject pays a full piece rebuild +
fixpoint rerun. Options:

- **O2a — batch independent Rejects**: `close_self_spacing`
  collects *all* droppable-src notch failures in one pass instead of
  returning on the first. Changes consumption order → route-affecting
  → opt-in knob + same-session A/B. Only if O2 is the disease AND
  batching proves digest-stable on the legs (unlikely — different
  tried-order picks different attaches).
- **O2b — incremental piece maintenance across `'outer` passes**:
  `remove_paint`/`try_pin_paint` already know their deltas; keep the
  merged piece structure and apply deltas instead of rebuild.
  Output-invariant (pieces are a pure function of the line sets) but
  the merge/split logic is delicate — medium-high complexity.
- **O2c — work bound**: `MazeConfig.closure_max_passes` (or a
  `closure_work` budget) — strictly route-affecting, opt-in,
  last resort. OFF stays byte-identical only if the default is
  "unbounded"; a steered-only default would still need measurement.

## O3 — `close_voids` gating/caching (void disease)

If `cl_void_ns`/`cl_fp_rounds`/`cl_solid` dominate:

- Skip `close_voids` on `'fp` rounds where the drawn-component set is
  unchanged since the last void pass — fills append pieces, but a
  cheap component-count/hash pre-check can prove "no new
  drawn-component adjacency" without the full `components`+`solid`
  rebuild. Must be proven conservative (a missed void-fill changes
  output → not output-invariant unless the check is exact).
- Cheaper `solid`: `ps`-sourced rects are already known; only the
  `occ.scan_rect(window)` hits need collecting — already minimal.
  `enclosed_voids` cost scales with `solid.len()`; a per-component
  early-out when `window.area` can't enclose under `bound`… the
  bound is on *void* area, not window — no cheap prune; instead
  consider caching `scan_rect` results per window across `'fp`
  rounds (windows shift as pieces grow — likely low hit rate).
- Realistic O3: run `close_voids` only when `'fix` admitted ≥1 fill
  this `'fp` round **or** it is the first `'fp` round — today it
  already runs once per `'fp`; `'fp` count = void-progress+1, so the
  saving is only if void-progress rounds are wasteful. Likely a
  small win; keep as fallback.

## O4 — `try_fill`/`fill_admitted` probe cost (per-notch disease)

If `cl_fill_ns`/`cl_try_fills` dominate:

- `fill_admitted` re-scans `occ.scan_rect(l, f)` for each surviving
  slab after `try_fill` already scanned the gap — the slab ⊆ gap;
  filtering the gap hit list by `overlaps_closed(f)` may replace the
  second scan **only if** `scan_rect`'s band semantics are replicated
  exactly (hits are mark-band overlaps, not rect overlaps — verify
  before claiming equivalence; otherwise keep the scan).
- Early-exit variant of `scan_rect` (predicate callback, stop at
  first `fill_blocked` hit) — `fill_admitted` currently collects all
  hits then `any()`s; blocked fills in dense regions pay full scans.
  Output-invariant (same verdict, less work).
- `rect_minus` blocker decomposition is already slab-count-bounded.

## O5 — piece-build cost (`cl_build_ns` disease — unlikely)

`ivs.clone()`+sort per line per `'outer` call. Only matters if
`'outer` passes are numerous AND build dominates — contradicted by
`attach≈0`/`closure_calls≈5.4k` averages. Skip unless attribution
says otherwise.

## O6 — `try_pin_paint` pruning (attach disease — expected refuted)

`attach=` ≈ 30 ms/iter already rules this out; `cand_evals`/
`stub_scans`/`verdicts` counters close it formally. No fix
pre-committed; if somehow hot, candidate pruning/caps are
route-affecting → opt-in only.

## MazeConfig surface

- Output-invariant fixes (O1, O3-exact, O4): **no new knobs** —
  behavior identical by construction, digest pins hold on both legs.
- Route-affecting variants (O2a/O2c): new `MazeConfig` field +
  `main.rs` CLI flag + `probe.rs` threading, default = current
  behavior; ships only with same-session A/B evidence and an
  explicit posture decision.
- Instrumentation: no knobs (`GRUS_DRT_TIMING` gates emission).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — whichever O lands
- `crates/grus-eda-core/src/drt/probe.rs`, `crates/grus-eda/src/main.rs`
  — only for a route-affecting knob
