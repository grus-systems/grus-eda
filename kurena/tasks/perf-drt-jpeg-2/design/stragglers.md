# stragglers — attacking the straggler-bound makespan

Rev 1. The spec's framing: jpeg iter wall is set by a handful of
giant single-threaded cluster attempts (`clk`-scale nets inside one
rayon task), not aggregate CPU — the Vec memo's −28 % wave-CPU
produced ~0 % wall for exactly this reason. On the steered +
closure-fixed baseline the shape is confirmed and **closure is no
longer the sink**.

## Evidence — iter-2 hard `drt: hard top` (JS leg)

| bi | net | pins | nodes | edges | elapsed | hop | wave | death | attach | closure | pops |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 38786 | `clk` | 4,376 | 3,403,960 | 6,334,241 | **1,257.2 s** | 577.7 | 468.7 | 0.13 | 0 | 0 | 1.67 G |
| 38815 | `ena` | 3,357 | 2,372,687 | 4,386,427 | **848.3 s** | 325.4 | 393.9 | 0.11 | 0 | 0 | 1.73 G |
| 37880 | `_41211_` | 2,149 | 1,754,970 | 3,235,837 | **414.7 s** | 127.4 | 241.2 | 0.06 | 0 | 0 | 1.08 G |
| 2621 | `_04443_` | 638 | 753,170 | 1,391,049 | 44.0 s | 13.4 | 23.3 | — | — | — | 121 M |
| 37061 | `_40362_` | 4 | 2,524 | 4,655 | 38.8 s | ~0 | ~0 | — | — | **38.78** | 4,485 |
| 2628 | `_04450_` | 508 | 685,819 | 1,272,391 | 30.5 s | 8.8 | 16.9 | — | — | — | 96 M |
| 37952 | `_41285_` | 507 | 677,156 | 1,253,449 | 22.0 s | 5.7 | 11.7 | — | — | — | 66 M |

Top-3 = 2,520 s / `hard done elapsed` 2,918 s = **86 % of the
serial arm's wall**. Within each: `hop`+`wave` = 83 % (`clk`),
85 % (`ena`), 89 % (`_41211_`); the remainder is graph+adj
(caller-side, inside `elapsed`) plus offers/surcharge/seeds
(unattributed inside `route`). Iter-2 totals: `hop=1,083.2 s`,
`wave=1,280.2 s`, `graph=445.6 s`, `adj=44.8 s`, `closure=47.3 s`,
`route=2,426.6 s`, `pq_pops=5.03 G`, `ec_memo_hit=33.0 G`.

Soft arm (iter-1): `search=1,178.8 s` wall vs `route=2,604.0` +
`graph+adj=797.0` CPU-s — ideal 10-thread wall ≈ 340 s; actual
1,179 s ⇒ **the makespan is the `clk`-scale attempt itself**
(same top-3 nets run concurrently early, then straggle). Same
disease in both arms; the fix is intra-attempt.

## Candidate evaluation

### Spec-listed candidates

| candidate | verdict | why |
|---|---|---|
| Split giant cluster nets across rayon tasks | **rejected this ticket** | changes the tree → different route → output differs; needs opt-in flag + same-session A/B + quality story. Named follow-up if the invariant portfolio proves insufficient. |
| Intra-net parallelism for attach/closure phases | **measured small** | iter-2 `attach=0.34 s`, `closure=47.3 s` arm-wide; `try_pin_paint`/`close_self_spacing` are not the sink post-`LayerPieces`. Exception: `_40362_` closure=38.8 s — 1.3 % of arm, named residual ([below](#named-residuals)). |
| Bounding per-attempt work (pop/round caps) | **rejected** | changes output (failed or different routes); the uncapped route is the quality reference. |

### Measured candidates (this doc's pick)

All are **output-invariant by construction** — they compute the
same values, only faster or on more threads. Ranked by measured
share of straggler elapsed:

#### S1 — parallel `hop` BFS — PRIMARY (~40 % of top-3 elapsed)

`extend_once` recomputes `hop[]` — unweighted BFS distance to the
nearest unconnected attachable pin's attach set over every arc —
**every round**, serially (`maze.rs` `VecDeque` loop). `hop` is
1,030 CPU-s across top-3 iter-2 (and 1,711 CPU-s iter-1). BFS
distances are unique: any correct BFS yields the identical `hop[]`
→ identical wave → identical route. Level-synchronous parallel
BFS: frontier `par_iter` → per-node adjacency scan → atomic
claim (`hop: Vec<AtomicU32>`, CAS `MAX→h+1`) → next frontier.
Reads in the wave stay `Relaxed` loads (≈free uncontended).

- **Gate:** size threshold (e.g., `adj` arcs > ~1 M or `n_nodes` >
  ~300 K) — small/medium nets keep the serial BFS (per-level rayon
  dispatch would be pure overhead); jpeg's giants are the only
  nets that cross it, so soft-arm cross-net parallelism is
  undisturbed.
- **Determinism:** `hop[]` identical at any thread count;
  `RAYON_NUM_THREADS=1` leg proves it.
- **Expected:** clk hop 578 s → ~80–150 s wall on the hard arm;
  top-3 hop ≈ 1,030 → ~200 CPU-equivalent wall-s. Soft arm helps
  the makespan tail the same way.

#### S2 — `ResStats` bump batching — PRIMARY (~10–20 % of route CPU, est.)

The wave bumps shared atomics per element: `pops` per PQ pop,
`cost_calls` per arc visit, `cost_hits` per memo hit — iter-2
`cost_calls`≈33.3 G + `cost_hits`≈33.0 G + `pops`=5.03 G ≈
**~71 G locked RMWs/iter** on ~15 `AtomicU64` fields sharing 1–2
cache lines — the exact pathology `ScanStats`' `STAT_TICKET`
comment already names ("a shared AtomicU64 here serialized the
inner scan loops"). On the serial hard arm uncontended ≈ 3–7 ns
each (~210–500 CPU-s of 2,426 s route); on the soft arm 10 threads
contend the same lines — plausibly worse.

- **Design:** per-attempt `ResStatsLocal` (plain `u64`s) owned by
  `NetRun`; wave/`edge_cost` bump the local; `route_one_net` folds
  once into `res_hist.stats` at attempt end (commutative sum —
  bit-identical totals). Commit-side bumps (`probe_collisions`,
  `res_demand`) stay direct — serial, low volume.
- **Safety:** stats are write-only observational — no routing
  decision reads them mid-attempt (`res_hist.get`/`cells` read the
  price map, not stats; `pricing()` reads config). `drt: res iter=`
  prints post-fold → exact; per-net debug eprintlns may read
  pre-fold values mid-iteration (observational, documented).
- **Expected:** removes ~70 G locked ops/iter; biggest
  *guaranteed* constant-factor win — helps every net, both arms.

#### S3 — parallel `attach_offers` — CONDITIONAL (unmeasured)

`attach_offers` (steer price table) is computed once per attempt
over every `(pi, attach-node)` pair — `attach_offer` does
`scan_stub`/`scan_rect`/`res_hist.cells` per candidate. For `clk`
(4,376 pins) this is plausibly tens of CPU-s inside the
unattributed `route` remainder — **currently invisible**. First
add `phases.offers` (and `phases.surcharge`, `phases.seeds`)
timers in the instrumentation commit; parallelize per `(pi,k)`
with `par_iter` + ordered collect + per-task `hits`/`keys`
scratch **only if the timer shows ≥ ~5 % of attempt elapsed**.
`attach_offer` is a pure function of immutable inputs → identical
table → identical surcharge → identical wave.

#### S4 — `attach_surcharge_table` cost — CONDITIONAL (unmeasured)

Per round it allocates `vec![u32::MAX; n_nodes]`, min-fills over
attach ids, then two full `n_nodes` passes (`raw_min` scan +
normalize). For `clk`: 3.4 M nodes × ~hundreds–thousands of rounds
= multi-G-element traffic inside the unattributed remainder.
Options if hot: reuse a scratch `w` across rounds resetting only
touched indices (collect written `v`s during fill), compute
`raw_min` during the fill (global min of final `w` = min over all
unconnected-attachable offers — monotonicity argument in code),
and/or parallelize the element-wise passes. Same `w` values →
identical surcharge → invariant. Gate on the same timer.

#### S5 — graph+adj build — CONDITIONAL (~15 % of straggler `elapsed`)

`elapsed` = `graph`+`adj`+`route`+`commit`; for `clk` the
non-route remainder is ~200 s of which `graph`/`adj` are the
bulk (iter-2 `graph=445.6 s`, `adj=44.8 s` arm-wide; `clk`'s
3.4 M-node build is the largest single share). Two independent
attacks, pick by measurement/memory:

- **S5a — ordered-parallel build sections** (`build_net_graph`,
  `NetAdj::new`, `relaxed_vias`): per-layer node/edge generation,
  per-layer-pair via edges, per-pin `strict_hits`, per-node-range
  arc generation + CSR fill — all `par_iter` + order-preserving
  concat/collect → byte-identical `NetGraph`/`NetAdj`. Moderate
  complexity; helps both arms (soft arm's per-net parallelism
  already covers cross-net, but the giant's own build is serial).
- **S5b — size-gated attempt-pair cache**: `NetGraph`+`NetAdj`
  are **pure functions of (net, topo, shared inputs)** — identical
  across attempts *and* iterations (comment at `route_prepared`
  already states this; rebuild is a memory trade, not a semantic
  one). A bounded cache (nets whose attempt footprint > ~32–64 MB,
  total cap ~1–2 GB, first-come or LRU) lets iter-2+ reuse iter-1's
  pair — saves ~all of iter-2's `graph+adj` for the giants
  (~300–400 CPU-s arm wall est.) **and every later iteration**
  under longer `--max-iters`. Test graphs are KB-scale → never
  cached → zero fixture impact; `mk_graph` determinism per `i`
  must be verified for the test harness (implementation check).
  Memory gate: `GRUS_DRT_MEM` RSS evidence; cap breach → disable.

#### S6 — wave seed-loop trim — SMALL, nearly free

Per round the wave pushes **every** `tree_nodes` entry into the
PQ (`dist=0, dstamp=stamp, f=hop[v]`) — O(tree) heap pushes per
round. Two candidate trims: (a) `BinaryHeap::from(vec)` heapify
(O(n)) instead of n pushes (O(n log n)) — same (f,v) total order
→ identical pop sequence; **implemented**. (b) skip seeds with
`hop==u32::MAX` — **rejected at implementation**: the MAX-region
drain on wave-death is not inert — its pops and `edge_cost` calls
bump `res_hist.stats` (`pops`/`cost_calls`/`cost_hits`/`ecalls*`/
`edges_priced`/`fhits`/`cells_*`), whose totals C4 requires
bit-identical with the `drt: res iter=` lines printing identical
values. Only `phases.pq_pops` was sanctioned to drop; the stats
totals may not. The drain is semantics, not waste. Attribution
(`phases.seeds`/`seeds_max`) shipped regardless.

#### S7 — wave PQ constant-factor — DEFERRED

5.03 G pops iter-2. A radix heap needs monotone extraction keys —
`f = g + hop` monotonicity requires `hop` consistency
(`hop[v] ≤ ec + hop[to]` for every arc), which holds iff every
`edge_cost ≥ 1` — **unproven** (zero-cost arcs would break it).
Measure PQ-vs-relax share first (a `phases.pq_ns` split or a
quick experiment); revisit only if PQ is the majority of `wave`.

## Chosen portfolio and order

1. **Instrumentation commit** (before any optimization):
   `phases.offers`, `phases.surcharge`, `phases.seeds` timers;
   `SlowNet` gains `graph`/`adj` columns (currently lumped in
   `elapsed`); `seeds`/`seeds_max` counters. No behavior change.
2. **S2 `ResStats` batching** — cheapest certain win, smallest
   diff, benefits every net.
3. **S1 parallel `hop` BFS** — largest measured share.
4. **S5b graph+adj cache** *or* **S5a parallel build** — decided
   by the new `SlowNet.graph/adj` columns + `GRUS_DRT_MEM` RSS;
   S5b preferred if memory fits (simpler, bigger, helps all iters).
5. **S3/S4/S6** — only where their timers show ≥ threshold.

Each candidate is its own commit behind the identity battery
([`invariants.md`](invariants.md)); a candidate that fails
invariance or shows no measured win becomes a named residual with
the per-net evidence, not a forced ship.

## Named residuals (pre-registered)

- **Sequential `wave`** — the Dijkstra/A* itself. Parallel
  label-correcting changes settlement order → different
  parent/dist ties → different route (non-invariant). Constant-
  factor work (S2/S7) is the only in-scope attack; beyond that the
  residual is "single-search wall", evidenced by `wave=` shares
  in `hard top`.
- **`_40362_`-class closure stragglers** — `cl_pair_evals`=140 M
  pops on a 2,524-node net (38.8 s, 1.3 % of arm). Post-
  `LayerPieces` pops are cheap but volume remains; a cap or
  parallel candidate discovery changes fill order/output →
  residual unless the portfolio leaves arm wall > ~2,000 s and
  this becomes ≥ ~5 %.
- **Graph+adj rebuild volume** — if S5b's memory cap can't hold
  the giants and S5a measures < ~10 %, the residual is "attempt
  rebuild is a deliberate memory trade" (the `route_prepared`
  comment already documents it).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `RoutePhases` fields,
  `NetRun` (`hop: Vec<AtomicU32>`, stats locals, seed scratch),
  `extend_once` BFS/seed/surcharge paths, `attach_offer` /
  `attach_surcharge_table`, `ResStats` plumbing, `route_one_net`
  fold, hard-arm `pool.install`, `SlowNet` columns
- `crates/grus-eda-core/src/drt/graph.rs` — `build_net_graph`
  ordered-parallel sections (S5a only)
- `crates/grus-eda-core/tests/drt.rs` — unit pins (BFS equivalence,
  stats-fold identity, seed-skip invariance on fixtures)
