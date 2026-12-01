# candidates — profile → decision

The profile is complete ([`measurement.md`](measurement.md)); the
menu below is evaluated against *measured* shares, not hypotheses.
One fix ships: the cheapest candidate that attacks the dominant row
with a complete byte-identity argument. If its measured delta is
noise, the honest-verdict path (F8) stands.

## Measured shares (CPU-s; wave/closure/hop as % of `route_one_net`
route time, graph+adj as % of attempt total = route+graph+adj+commit)

| phase | iter 1 soft | iter 2 soft | iter 3 probe | picorv32 L1 hard |
|---|---|---|---|---|
| wave | 42,067 (60 %) | 15,227 (69 %) | 14,522 (70 %) | 1,629 (80 %) |
| closure | 19,359 (28 %) | 4,637 (21 %) | 4,372 (21 %) | 263 (13 %) |
| hop | 8,864 (13 %) | 2,147 (10 %) | 1,788 (9 %) | 138 (7 %) |
| graph+adj (caller-side) | 3,098 (~4 %) | 1,277 (~5 %) | 1,077 (~5 %) | 134 (~6 %) |
| death+extract+attach+geom | ~9 (~0 %) | ~3 (~0 %) | ~2 (~0 %) | ~1 (~0 %) |

`wave` is the top row in every leg at both scales; `closure` is the
clear second. Soft iterations 1–2 are ~82 % of jpeg `route_ms` — the
fix must help the *soft* arm, not only the hard arm.

## Selected — F9: per-attempt `edge_cost` memoization

**Target row:** `wave` — specifically the `edge_cost` →
`Occupancy::scan_wire`/`scan_rect` work inside the `extend_once` PQ
loop (`maze.rs:3091`).

**Evidence it is the mechanism, not a guess:**

- `edge_cost` (`maze.rs:1327`) is a pure function of
  `(g, tracks, tech, vias, occ, relax, cover, eidx, own, hist, hard,
  mode, res_hist)`. Inside one `route_one_net` attempt every input is
  constant: `occ` is `&Occupancy` and cannot be mutated until the
  post-search `commit_route`; `hist`/`hard`/`mode`/`res_hist` are
  per-attempt constants (`res_hist.apply` runs in the commit loop
  after all searches). The only outputs are the returned
  `Option<u32>` plus scratch `hits`/`keys`, which the wave loop never
  reads after the call (`maze.rs:3107-3123` uses only `ec`).
- The same `eidx` is re-priced on every `extend_once` round (the tree
  grows pin-by-pin — `clk` has 4,376 pins ⇒ up to ~4 K rounds over the
  same frontier) and on every PQ re-pop of a node. occ-scan totals
  (5.05 T `ivs_visited` in iters 1–2 alone) vs the unique edge space
  (~10⁸ entries across all nets) imply ~10²× repeated evaluation.
- It hits *both* arms for free: `NetRun`/`extend_once` are shared by
  soft iterations and the hard/probe arm, so the fix attacks the
  82 % soft wall and the 16 % hard wall with one mechanism.

**Design:**

- `NetRun` gains `ecost: Vec<u64>` sized
  `edge_space = g.edges.len() + g.via_edges.len() + adj.relax.len()`
  — the same index space `adj_eidx` uses (`e < E` in-plane,
  `E ≤ e < E+V` via, else relax; `maze.rs:1347-1393`). Allocated once
  per attempt in `NetRun::new` (new param), shared across all
  `extend_once` rounds of that attempt, dropped with it. Both
  `NetRun::new` callsites updated: `route_one_net` (`maze.rs:3233`)
  and the `fx_paint` test fixture (`maze.rs:7931` — it never reaches
  `extend_once`, but size the vec the same way for uniformity).
- Encoding: `u64::MAX` = unevaluated, `u64::MAX - 1` = blocked
  (`None`), otherwise the `u32` cost (`≤ u32::MAX`, no sentinel
  collision). ~8 B per edge-space entry per attempt.
- In the wave loop only: look up `ecost[eidx]`; on miss call
  `edge_cost` exactly as today and store the result; on hit use the
  stored `Option<u32>`. The death-attribution call site
  (`maze.rs:3399`) stays direct — it needs `hits` for the blocker
  census and runs once per wave-death, not per arc.
- Optional evidence counters on `RoutePhases`: `ec_memo_hit`,
  `ec_memo_miss` (u64 each, printed on the `drt: phases` line) —
  proves engagement and quantifies the hit rate for results.md.
  Additive fields only; still write-only observational state.

**Determinism / byte-identity:** a cache hit returns bit-identical
`Option<u32>` because the function is pure over the attempt's fixed
inputs — same value the recomputation would produce. PQ keys,
`dist`/`parent` updates, `used_edges`, commit order, occupancy
mutation: all unchanged. The only observable deltas are *fewer*
occ-scan counter increments (`ScanStats` atomics are diagnostics,
never read by routing) and less wall time. No ordering, tie-break,
or floating-point path is touched.

**Memory bound:** per-attempt `8 B × edge_space`, transient (freed
with `NetRun`). Largest measured attempt: `clk` edge_space ≈
6.33 M in-plane + via + relax (order ~10–20 M ⇒ ~80–160 MB); ×10
concurrent probe/soft attempts ≈ +0.8–1.6 GB worst case on top of
the measured ~3.8 GB post-route RSS — inside the 16 GB host but
record `GRUS_DRT_MEM` `attempt_hi`/peak RSS before/after and treat a
breach as a reject signal (fallback: packed 5 B/entry — u32 cost +
u8 state — or u32 cost + bitmap validity; same semantics). Cache
allocation is `vec![u64::MAX; n]` — memset cost is trivial vs the
ms–ks attempt times it replaces.

**Expected shape of win:** `wave` CPU-s should drop roughly in
proportion to the memo hit rate (unique-edge evaluations / total
calls). Even a conservative 5–10× hit rate on the cluster nets
removes most of the 14.5 K CPU-s probe wave and a comparable share
of the 42 K/15 K soft-iter waves — plausibly hours off the jpeg
route. Measured honestly: same-leg before/after `drt: phases`
`wave=`, occ-scan totals, memo counters, wall.

**Risks / edge cases:**

- `res_active` pricing reads `res_hist` — constant during search,
  mutated only in commit; per-attempt cache cannot leak a stale
  price across iterations because `NetRun` is rebuilt per attempt.
- Cache must NOT be shared across attempts or iterations —
  `occ`/`res_hist` change between them. `NetRun` scope guarantees
  this; do not hoist it.
- `edge_cost` early-returns `None` for gated via pairs
  (`maze.rs:1411-1413`) — cache stores that `None` identically.
- Saturating cost `u32::MAX` encodes fine (< both sentinels as u64).

## Deferred — F5: `close_self_spacing` fixpoint indexing (second sink)

Measured: `closure` = 19,359 CPU-s in soft iter 1 and ~10 jpeg nets
burn 138–2,501 s each inside the fixpoint while `wave` ≈ 1 ms
(`_35540_` alone: 2,501.5 s). Mechanism: `'fix` re-sorts `ps` and
re-enumerates all `(i,j)` pairs after *every* admitted fill
(`maze.rs:4335-4389`); `seen`/`seen_holes` dedup adjudication but not
the O(pieces²) enumeration, and `notch_axis`+`BTreeSet::insert` run
for every pair every pass.

Why deferred, not rejected: the fix must reproduce the *first-found*
notch in `(i,j)` sorted order exactly — fills, residuals, and `Reject`
outcomes all depend on it. A spatial index or incremental candidate
set is provable only with the ordering argument written down first;
that proof burden does not fit "one bounded fix" alongside F9. If F9
lands and `closure` remains the top row on the after-fix profile,
this becomes its own ticket (start with F5(a) `BTreeSet`→`HashSet`
for `seen` — order-unobserved, cheap — then the ordered candidate
index with the proof).

## Evaluated and rejected by the profile

- **F1 hard-arm (graph, adj) prefetch** — `graph`+`adj` ≈ 4–6 % of
  attempt CPU everywhere; even perfect hiding buys ≤6 %. Rejected.
- **F2 `hop` stamp instead of fill** — `hop_bfs` ≈ 7–13 %; real but
  second-order behind `wave`. Not this ticket; revisit if wave
  collapses and hop becomes the top row.
- **F3 `exempt_obs`/`edge_cost` alloc removal** — unmeasured
  allocator share; F9 subsumes the hot path's repeat work anyway.
- **F4 `absorb_taps` incremental** — `attach` ≈ 0–1 %; immaterial.
- **F6 soft-arm commit/patch/census rows** — `commit_probe`+
  `commit_route` ≈ 4–9 CPU-s per jpeg iter; patch 27.5 s wall;
  census 3.8 s. Immaterial at this scale.
- **F7 emit/residual** — emit ≈ 0.1 s; out of scope as before.
- **F8 honest irreducible verdict** — not triggered: a clear,
  bounded, provably-identical fix exists for the dominant row. It
  remains the fallback if F9's measured delta is noise.

## Rejected options (recorded so they stay rejected)

- **Parallelize the hard arm / speculative commit** — violates the
  live-occupancy contract; probe mode exists to *measure* that gap.
- **Resident (graph, adj) cache across attempts** —
  drt-scale-memory regression; working set ≫ any feasible window.
- **Cross-attempt/cross-iteration `edge_cost` cache** — `occ` and
  `res_hist` change between attempts; only the per-attempt scope is
  sound. This is the one place a "bigger cache" would be wrong.
- **Skip "proven unroutable" nets** — wave-death/attach outcomes
  depend on live occupancy; only topo-static early-gate failures are
  occupancy-free.
- **Reorder `bad` / chunked commit** — commit order is the output.
- **Approximate/quantized structures** — determinism contract.
