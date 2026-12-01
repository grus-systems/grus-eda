# options — fix candidates and the decision matrix

> **Status @ `fd108d0`:** decided — the profile named per-call
> read cost with no picorv32 search expansion, so R1 + R2b
> landed (`resume.md` §1). R2a/R3a/R3c/R2c remain unimplemented
> candidates; the "stop rule" below is the operative gate.

Candidate fixes for the read-side cost, each with its
semantics-preservation argument and the profile observable that
selects it. Combinations are allowed; the profile
(`profile.md` §4) picks, this file does not pre-choose. Every
option leaves step-0 output byte-identical — the gates
(`enabled()`/`pricing()`/`res_active`) already make step-0 skip all
of this code, and each option's correctness argument is made
explicitly where the mechanism is non-obvious.

## R1 — per-attempt `edge_cost` memo (output-invariant everywhere)

`edge_cost(eidx)` is a **pure function within one `route_one_net`
attempt**: `occ` is the iteration-start snapshot (`&Occupancy`,
never mutated inside the attempt — `commit_route` runs later in
`route_prepared`'s serial loop), `res_hist` is frozen between
`apply`s, and `own`/`hist`/`hard`/`mode`/`g`/`adj.relax`/
`topo.cover`/`tracks`/`tech`/`vias` are all constant for the
attempt. The wave re-evaluates the same edge every time its source
node is popped with a better `f`, and again in each `extend_once`
round (one per pin) — the same `eidx` is priced repeatedly.

Mechanism: `NetRun` gains `cost_cache: HashMap<u32, Option<u32>>`
(keyed by the unified edge index); `extend_once` consults it before
calling `edge_cost` and stores the result after. Only `extend_once`
uses the cache — the `NoPath` diagnostic (~line 3319) reads
`edge_cost`'s `hits` out-param and must keep calling it directly
(cold failure path anyway). On a cache hit `hits`/`keys` keep stale
contents, which `extend_once` never reads post-call (verified: only
`ec` is consumed).

- **Preservation**: pure-function memo — same inputs ⇒ same
  `Option<u32>`; per-attempt lifetime means no cross-net or
  cross-iteration leakage; single-threaded inside the attempt (the
  `par_iter` is across nets, not inside `route_one_net`).
- **Cost**: one `HashMap` lookup+insert per *unique* edge vs the
  full scan+cells+gets per re-evaluation; memory O(distinct edges
  evaluated per attempt) — bounded by the attempt's own search
  volume, counted by `attempt_hi`-style accounting if `mem_on`.
- **Also speeds step-0** (same re-evaluations exist there): output
  byte-identical, wall improves — recorded honestly in
  `results.md`, not hidden.
- **Counters**: `cost_calls`/`cost_hits` quantify the removed
  work on both step values.
- **When**: lands if `ecalls` shows meaningful re-evaluation —
  i.e., whenever `pops`×degree × rounds exceeds unique-edge count
  materially. It is cheap, safe, and helps regardless of which
  disease the profile names; treat as the baseline fix and measure
  the residual.

## R2 — cheaper read per priced edge

Attacks `cells()` enumeration + `sort`/`dedup` + `get()` volume.
Sub-options, combinable:

### R2a — coarser `RES_HIST_QUANTUM` (K1 revisit)

`quantum[l][axis]` is currently the minimum positive track gap
(~340–460 DBU on sky130). Multiply by a small factor `k` (2 or 4)
or quantize to a fixed coarser grid: fewer `seg` buckets per rect
⇒ fewer `ResKey`s emitted ⇒ less enumeration, smaller sort, fewer
`get()`s, smaller `map`. Deterministic; one-line-class change in
`ResHist::new` plus a const (`RES_HIST_QUANTUM_SCALE` or an
absolute floor). **Honest trade**: coarser cells smear the
contention signal over larger areas — the gcd unrouted gain may
shrink; that is exactly what the re-measure leg checks. If the
cost model moves, the gcd step sweep {2,4,8} applies.

### R2b — dense per-line nonzero store (K3)

Replace `map: HashMap<ResKey, u32>` with per-`(layer, axis,
line_idx)` segment maps — e.g. `Vec` per layer of `[Vec<SegMap>;
2]`-shaped storage where `SegMap` is a `BTreeMap<i32, u32>` or
sorted `Vec<(i32, u32)>`. The read side then iterates **only
nonzero cells** inside the band×bucket window instead of emitting
every bucket and looking each up: enumeration drops from
O(band lines × range buckets) to O(nonzero cells in range), and
the residual `get()`s become small-map lookups or vanish into
direct summation. Dedup across an edge's multiple committed rects
(via footprint + stub legs) is still required — collect the
nonzero keys, `sort_unstable`/`dedup`, sum; the vec is far smaller
than today's.

- **Preservation**: the sum is over *distinct* `ResKey`s; zeros
  contribute nothing, so restricting enumeration to nonzero cells
  is value-identical. `apply`/`get`/`cells_sorted` (write side)
  keep identical semantics — write keys route to the same
  `(layer, axis, line_idx, seg)` slot. Internal-only change;
  `ResKey`/`ResHist` stay `pub(crate)`.
- **Cost**: moderate — `ResHist` internals + `cells()`/`get()`/
  `apply()` + the maze.rs unit pins that touch `hist.map`
  directly (`test_res_hist_*` fixture inserts) need updating to
  the new accessor. Memory O(nonzero cells) + per-line container
  overhead.
- **When**: profile shows enumeration/`get()` hot *and* the map
  is sparse relative to the cell space (likely — demand is
  contested cells only). If hashing itself is the hot op
  (`sample` shows `hashbrown`/`SipHash` frames), this is the
  direct answer; R2a is the cheap approximation of the same win.

### R2c — contested-region read gate (cheap partial)

Skip `cells()` on layers/regions with zero demand. Two granularities:

- **Per-layer flag** (`live[l]`, set on `apply`, monotone): read
  sites skip `cells()` when the edge's layer has no history.
  Value-identical — every `get()` there returns 0. Cheap; helps
  only if demand concentrates on few layers.
- **Per-line nonzero index**: the R2b structure doubles as this —
  a band line with no nonzero segs emits nothing.

**Trap to spec correctly**: `cells()` is shared by the *write*
side (`cells_sorted` → `demand(h)`), which MUST keep enumerating
on empty layers — demand *discovers* new contested cells; gating
`cells()` itself would starve the store. The gate belongs at the
read call sites (`edge_cost`, `try_pin_paint`) or in a
`pricing`-only variant — never inside `cells()` unconditionally.

## R3 — cost-shape fixes (when expansion dominates)

If `pops`/`ecalls` balloon, the res term is distorting the
hop-guided wave: per-call cheapening cannot recover a 10× larger
search space. Candidates, combinable with R1/R2:

### R3a — saturating per-edge res-term cap

`extra += min(step · Σ res_hist[cell], RES_TERM_CAP)` — bounds the
perturbation per edge so contested cells cannot dominate the cost
landscape. New const (initial candidate ~`1 << 10`, justified
against `OCC_PENALTY + hist·HIST_STEP` scale in `results.md`).
Changes opt-in outputs → gcd gain re-measured; gcd-only step
sweep {2,4,8} applies since the cost model moved. Cheapest
possible change; does nothing for per-call cost — pair with R1/R2
if both diseases show.

### R3b — restrict pricing to contested regions

R2b's per-line nonzero store *is* this at full strength: edges
whose window covers no nonzero cells pay exactly 0 with no
enumeration — the price field becomes sparse, closer to the
step-0 landscape except where contention actually is. If the
profile shows expansion concentrated where `res_hist` is dense,
this directly shrinks the distorted region.

### R3c — quantum coarsening (R2a) as shape fix

Coarser buckets also *smooth* the price field (fewer, larger
contested regions) — may reduce both per-call cost and expansion.
Measured, not assumed: it is in the sweep if chosen.

## Decision matrix

| profile says | first move | then |
|---|---|---|
| expansion (`pops`/`ecalls` ≫) | R3a cap and/or R3b/R2b region restriction — cheapest shape fix first | add R1; re-measure |
| per-call cost, low re-eval | R2a quantum (cheap) → R2b dense store if insufficient | R1 anyway if `ecalls` says so |
| per-call cost, high re-eval | R1 memo | R2 family for residual |
| attach-side dominant | R2 family (shared `cells()`) + consider per-pin candidate cache | — |
| write-side dominant | R2b (faster `apply`/intersections) | bounded — commit is serial and small vs search |
| mixed | R1 + the dominant R2/R3 piece | iterate once, then gate honestly |

**Stop rule**: if after the chosen combination the picorv32 step-4
leg still cannot complete within the ~3× step-0 bound, or completes
with bad unrouted/`iter_prov` evidence, `RES_HIST_STEP_DEFAULT = 0`
stands — the negative result with numbers is the deliverable, not
a failure.

## Determinism & thread-independence

- R1: per-attempt `HashMap`, single-threaded inside
  `route_one_net`; `par_iter` stays across nets. Output-invariant.
- R2a/R3a: pure functions of frozen inputs; constants are
  compile-time.
- R2b/R2c/R3b: storage/layout change only — same key space, same
  sums (zeros contribute nothing); `apply` order unchanged
  (`BTreeSet` demand iteration).
- All: `&ResHist` stays read-only inside `par_iter`; mutation only
  in `route_prepared`'s serial tail. `test_rayon_route_determinism`
  + `test_maze_determinism` pin it.
