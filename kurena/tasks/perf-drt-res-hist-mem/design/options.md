# options — output-invariant fix candidates

Order is by expected value per unit of risk. Each candidate is a
separate commit with its own invariance gate (gcd digest + census +
work counters; tests.md). "Invariant" below means: identical
`ResHist` demand sets, identical edge costs, identical commit
order, identical `bad`-set membership, identical iteration count —
i.e. bit-identical routing decisions, not merely similar output.

## Family A — `record_hits` write-path churn (S2)

Target: `record_hits` ≈L2369–2449, `cells_sorted` ≈L2289.
Measured: ~868 K calls, ~250 M key pushes, ~400 K per-hit
`BTreeSet` allocs per iter on the serial commit path.

- **A1 — drop the per-hit `d: BTreeSet`.** `demand` is already a
  `BTreeSet<ResKey>`; `rctx.demand.extend(d)` dedups globally, so
  `d` only exists to test emptiness for the fallback. Replace with
  direct `demand.extend(own_spc.intersection(f_plain))` +
  `demand.extend(own_plain.intersection(f_spc))`, and compute the
  fallback predicate by probing the two intersections with
  `.next().is_none()` **before** extending (iterator probe, no
  allocation). Emitted demand set is identical by construction —
  `extend` over a set is order-insensitive and dedup-equivalent.
  Cheapest change, kills ~400 K BTreeSet allocs/iter.
- **A2 — `cells_sorted` without the BTreeSet.** The function sorts
  a bbox's cells then dedups adjacent-equal keys into a `BTreeSet`
  of `(lo,hi)` pairs for the intersection walk. A sorted `Vec` +
  `dedup` + two-pointer merge produces the same pair stream without
  per-call BTreeSet nodes. Same output set, less churn. Do only if
  A1's leg still shows malloc-zone growth.
- **A3 — scratch reuse.** `fcache`/`own_cells`/`keys`/`hits` are
  rebuilt per `record_hits` call (~868 K×/iter). Thread the
  `ResCtx` (or a small `ResScratch` struct) through and `clear()`
  instead of re-allocating — `HashMap::clear`/`BTreeSet::clear`
  retain capacity. Output-invariant (pure buffer reuse); biggest
  alloc-count reduction. Slightly more plumbing; do after A1 if the
  curve still climbs.
- **A4 — direct window-intersection enumeration (stretch).** Compute
  `demand(h)` as the `cells()` of the geometric intersection of the
  hit rect and the foreign paint rect instead of enumerating both
  full grids and intersecting key sets. Eliminates both 250 M-scale
  enumerations. **Requires a correctness proof** that the window's
  cell set equals the key-intersection set for every layer/axis/seg
  combination (boundary cells, partial overlaps). If the proof has
  any hole, this becomes a residual — do not ship unproven.

## Family B — resident accumulators (S3/S4/S5/S1)

- **B1 — `ResHist.map` representation.** If `resmap=` shows the
  BTreeMap is a top term: pack `ResKey` into a `u64` order-preserving
  key (layer:8 | axis:1 | line_idx:… | seg:…) → `BTreeMap<u64,u32>`
  halves entry bytes and speeds compares; or switch to sorted-vec +
  rebuild-per-`apply` (apply is once/iter, lookups are per-hit —
  needs a `BTreeMap` for read locality, so vec is likely worse).
  Dense per-layer arrays are possible only if `line_idx`/`seg`
  ranges are bounded per layer — check `ResKey` domain first; if
  unbounded, named residual. Expected saving ~100–200 MB — only
  worth it if measurement says so.
- **B2 — `AttemptCache` tightening.** If `cache=` + huge VM regions
  dominate: options are (a) lower `ATTEMPT_CACHE_CAP_BYTES`
  (1.5 GiB → e.g. 512 MiB) — first-come admission already biases to
  early nets, so a smaller cap mostly drops late giant nets that
  would rebuild anyway; (b) admit by descending `bytes` (needs two
  passes or a size-sorted retry — changes which pairs are cached,
  **not** routing output since cache hits are bit-identical
  rebuilds); (c) per-iteration cache clear — changes only
  rebuild counts, output-invariant, but forfeits the cross-iter
  reuse that motivated the cache. All output-invariant; pick by
  measured `cache=` bytes vs. rebuild cost (`graph=`/`adj=` phase
  columns).
- **B3 — chunked commit (bounds `outcomes`, `prov`, `res_demand`,
  `displacers` simultaneously).** Process `bad` in order-preserving
  chunks (e.g. `threads × 8` or fixed 512): `par_iter` search per
  chunk → serial commit per chunk in `bad` order → next chunk.
  **Output-invariant proof obligation**: every search reads the
  iteration-entry `occ` snapshot only (commits mutate `occ`, but
  searches never read mid-iteration `occ` — verify this is true for
  both soft and hard arms before claiming; if any search path reads
  live `occ`, chunking changes results → residual). If invariant,
  commit order is literally unchanged, `prov`/`demand` accumulate
  identically, and peak `outcomes` memory drops by
  `bad.len()/chunk`×. Also bounds S5 sets if they're cleared per
  chunk — **check**: they must NOT be cleared per chunk (they
  accumulate across the whole iteration for the displacer/res-hist
  logic); only `outcomes` chunks. Keep per-chunk `ArmOutcome`
  vectors, fold into the same accumulators.
- **B4 — `HashSet` for order-free sets.** `prov`/`prov_pins`/
  `res_demand`/`displacers` are `BTreeSet`s whose consumers either
  iterate-and-dedup or sort anyway. If any consumer depends on
  sorted order, keep BTree; otherwise `HashSet` cuts node overhead
  ~2×. Verify each consumer before switching — this is the kind of
  change that silently reorders `res_demand` → `apply` → cost
  ties → different routes. **High invariance risk; last resort.**

## Family C — per-attempt transients (S6)

- **C1 — `NetRun.ecost` packing.** `edge_space × u64` where values
  are `Option<u32>`-shaped with two sentinels. Pack cost+sentinel
  into `u64` is already done; a `u32`+side-table or sparse memo
  saves ~4 B/edge but adds a branch in the hottest loop — likely a
  wash; skip unless `attempt_hi_run=` shows ecost dominating.
- **C2 — giant-net lane.** Route nets above a node threshold
  serially (or with reduced parallelism) to cap concurrent
  `NetRun`s. Output-invariant only if searches are pure functions
  of the iter-entry snapshot (same obligation as B3). Complex;
  residual candidate — document the RAM floor instead if C is the
  only remaining term.
- **C3 — `attach_offers`/surcharge laziness.** `attach_offers` is
  built per attempt when `wave_steer`; surcharge table is
  `n_nodes`-sized per round. For `net[4980]` that's ~5 MB×rounds —
  real but bounded; only touch if census names it.

## Family D — allocator (the "nothing else explains it" branch)

- **D1 — swap global allocator** (`mimalloc` crate, one-line
  `#[global_allocator]`). Output-invariant by construction —
  allocator choice cannot change routing decisions, and determinism
  is unaffected (no iteration-order dependence). Directly attacks
  malloc-zone retention/fragmentation if S2/S5 churn is the disease
  but A1–A3 don't shrink it enough. Cost: new dependency (allowed
  per AGENTS §1 — explain in commit; pin a version ≥7 days old).
  Keep as the fallback after A-family measurement, not the first
  move — it treats the symptom and hides the churn numbers.

## Named residuals (out of scope — do NOT ship as "fixes")

- Capping/evicting `ResHist.map` entries (changes demand → costs →
  routes).
- `--max-iters` reduction or early termination (changes output).
- Disabling `cells()` coverage for huge rects (changes demand).
- Any change to `ResKey` semantics, `RES_HIST_CAP`, step size, or
  rip-up mode defaults.
- Skipping `record_hits` for large paints (changes demand).

## Selection rule

After M1: apply the cheapest fix in the row(s) the decision table
names, re-run M0+M1, and iterate. Stop when picorv32 s4 completes
iter-8 + census under ~14 GB phys_footprint on the 16 GB host, or
when the remaining term is a named residual with a measured floor.
