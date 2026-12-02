# stragglers — attacking the straggler-bound makespan

Rev 2. Rev 1's portfolio shipped in `1f11c8c` (v0.18.1); this rev
records the as-built outcome against the B1 leg and updates the
named residuals. The spec's framing stands: jpeg iter wall is set
by a handful of giant single-threaded cluster attempts
(`clk`-scale nets inside one rayon task), not aggregate CPU.

## Evidence — iter-2 hard `drt: hard top` (R1 leg, B0 steered)

| bi | net | pins | nodes | edges | elapsed | hop | wave | death | attach | closure | pops |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 38786 | `clk` | 4,376 | 3,403,960 | 6,334,241 | **2,002.7 s** | 855.7 | 659.0 | 0.16 | 0 | 0 | 1.67 G |
| 38815 | `ena` | 3,357 | 2,372,687 | 4,386,427 | **1,048.4 s** | 407.7 | 528.5 | 0.11 | 0 | 0 | 1.73 G |
| 37880 | `_41211_` | 2,149 | 1,754,970 | 3,235,837 | **652.6 s** | 213.4 | 380.4 | 0.15 | 0 | 0 | 1.08 G |
| 2621 | `_04443_` | 638 | 753,170 | 1,391,049 | 60.9 s | 21.1 | 30.6 | — | — | — | 121 M |
| 37061 | `_40362_` | 4 | 2,524 | 4,655 | 50.7 s | ~0 | ~0 | — | — | **50.71** | 4,485 |
| 2628 | `_04450_` | 508 | 685,819 | 1,272,391 | 50.4 s | 13.0 | 32.2 | — | — | — | 96 M |
| 37952 | `_41285_` | 507 | 677,156 | 1,253,449 | 37.2 s | 10.4 | 18.3 | — | — | — | 66 M |

Top-3 = 3,704 s / `hard done elapsed` 4,283.1 s = **86 % of the
serial arm's wall** (R1 ran 3-way contended; JS leg's uncontended
shape was 2,520 s / 2,918 s = same 86 %). Within each: `hop`+`wave`
= 76 % (`clk`), 89 % (`ena`), 91 % (`_41211_`); the remainder is
graph+adj (caller-side, inside `elapsed`) plus offers/surcharge/
seeds (unattributed inside `route` on B0 — instrumented on B1).
Iter-2 totals (R1): `hop=1,557.3 s`, `wave=1,834.2 s`,
`graph=738.8 s`, `adj=63.1 s`, `closure=64.3 s`,
`route=3,478.5 s`, `pq_pops=5.03 G`, `ec_memo_hit=33.0 G`.

## Candidate evaluation (rev-1 decisions, as built)

### Spec-listed candidates

| candidate | verdict | why |
|---|---|---|
| Split giant cluster nets across rayon tasks | **rejected** | changes the tree → different route → output differs; needs opt-in flag + same-session A/B + quality story. Named follow-up if the invariant portfolio proves insufficient — it proved sufficient (−40 % `route_ms`, DEF-identical). |
| Intra-net parallelism for attach/closure phases | **measured small** | B1 timers: iter-2 `attach=0.65 s`, `closure=60.7 s` arm-wide; offers+surcharge ≈0.6 % of `route=` — not the sink post-`LayerPieces`. `_40362_` closure=50.0 s is the only closure straggler (2.3 % of B1 arm wall). |
| Bounding per-attempt work (pop/round caps) | **rejected** | changes output (failed or different routes); the uncapped route is the quality reference. |

### Measured candidates — as-built outcome

All shipped candidates are **output-invariant by construction** —
same computed values, faster or on more threads. B1 leg evidence
(`b1.steer.log`; wall deltas carry the measurement.md contention
caveat — R-legs 3-way parallel, B1 concurrent with R3 under
2-way load):

| candidate | status | measured delta (B1 vs R1, iter-2 hard unless noted) |
|---|---|---|
| **S1 parallel `hop` BFS** | **shipped** | `hop=` 509.5 s vs 1,557.3 s (**−67 %**) on **bit-identical `pq_pops`=5,034,403,215**; `clk` attempt hop 246.5 s vs 855.7 s on identical pops=1,669,587,397. Level-synchronous `par_iter` behind `PAR_BFS_MIN_NODES`/`_ARCS`/`_LEVEL_MIN` gates; `hop: Vec<AtomicU32>` CAS-claimed; serial fallback below gates. |
| **S2 `ResStats` batching** | **shipped** | `pops`/`cost_calls`/`cost_hits` fold once per `extend_once` round; `drt: res iter=1` totals **bit-identical** to B0 at 15.86 G `cost_calls` scale; iter-2 `wave=` 1,195.5 s vs 1,834.2 s (−35 %, shared with S6a + contention). |
| **S5b attempt-pair cache** | **shipped** | `(NetGraph, NetAdj)` reuse across attempts+iterations, size/byte-gated first-come; iter-2 `graph=` 274.4 s vs 738.8 s (−63 %), `adj=` 66.7 s vs 63.1 s; `hard top` shows `graph=0 adj=0` cache hits (`ena`, `_41211_`) vs `clk` graph=217.5 s one-time miss; `cache=`=1,543,260,824 B resident, RSS +32 %. |
| **S6a seed heapify** | **shipped** | `BinaryHeap::from(seeds)`; `seeds=`/`seeds_max=` attribution shipped (iter-2 seeds=3.16 s, seeds_max=72,282); pop sequence identical (counters bit-identical). |
| **S3 parallel `attach_offers`** | **not shipped — sub-threshold** | `offers=` 6.10 s (iter-1) / 4.74 s (iter-2) of `route=` 2,939.5 / 1,786.3 s ≈ **0.2–0.3 %** — far below the ≥5 % gate. Timer evidence recorded; parallelization declined. |
| **S4 `attach_surcharge_table` cost** | **not shipped — sub-threshold** | `surcharge=` 12.08 s / 7.11 s ≈ **0.4–0.7 %** of `route=` — below gate. |
| **S6b MAX-hop seed skip** | **rejected at implementation** | the wave-death MAX-region drain is `res_hist.stats` semantics — its pops/`edge_cost` calls feed totals C4 requires bit-identical; only `phases.pq_pops` was sanctioned to drop. |
| **S7 wave PQ constant-factor** | **deferred** | radix-heap monotone-key precondition (`edge_cost ≥ 1` on every arc) unproven; PQ-vs-relax share never measured dominant enough to justify. |

`route_ms` 3,658,292 vs 6,098,111 (**−40.0 %**) with the
contention caveat; iter-1 `route=` −10.0 %, iter-2 hard
`elapsed=` −50.3 %. DEF sha256 + every work counter
(`pq_pops`/`rounds`/`deaths`/`cl_*`/`ec_memo_*`/`steer_*`/res
totals) **bit-identical** B0-vs-B1.

## Named residuals (updated with B1 evidence)

- **Sequential `wave`** — now the dominant straggler cost: B1
  iter-2 `wave=`=1,195.5 s of `route=`=1,786.3 s (67 %);
  `clk` attempt wave=344.6 s on 1.67 G pops. Parallel
  label-correcting changes settlement order → different route
  (non-invariant); constant-factor work (S2 shipped, S7
  deferred) is the only in-scope attack. Residual =
  "single-search wall", evidenced by `wave=` shares in `hard
  top`.
- **`_40362_`-class closure stragglers** — `cl_pair_evals`=140.3 M
  on a 2,524-node net: 50.0 s of B1's 2,130.5 s arm (2.3 % —
  smaller share post-fix, still the only closure-bound giant).
  Residual unless a later portfolio leaves it ≥ ~5 %.
- **Graph+adj rebuild volume** — largely retired by S5b: cache
  hits show `graph=0` on repeat attempts; `clk`'s 217.5 s build
  is the one-time miss — its pair didn't fit the remaining byte
  cap (`ATTEMPT_CACHE_CAP_BYTES`=1.5 GiB, `cache=`=1.54 GB
  resident; first-come, no eviction). Residual shrinks to
  "first-attempt build + cap-overflow rebuilds".
- **Net-splitting / per-attempt work bounds** — remain rejected
  (output-changing); named follow-up only if a future ticket
  needs more than the invariant portfolio delivers.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — shipped: `RoutePhases`
  fields, `NetRun` (`hop: Vec<AtomicU32>`, stats locals, seed
  scratch), `compute_hop`/`bfs_claim_node`, `extend_once`
  seed/surcharge paths, `ResStats` fold, `route_one_net` fold,
  hard-arm `pool.install`, `SlowNet` `graph`/`adj` columns,
  `AttemptCache`; `mod tests` unit pins (BFS equivalence,
  stats-fold identity, seed-drain, cache gates)
- `crates/grus-eda-core/src/drt/graph.rs` — untouched (S5a not
  needed; S5b shipped instead)
- `crates/grus-eda-core/tests/drt.rs` — untouched this ticket
  (pins are private-item unit tests in `maze.rs mod tests`;
  rev-1 §Files drift corrected here and in invariants.md)
