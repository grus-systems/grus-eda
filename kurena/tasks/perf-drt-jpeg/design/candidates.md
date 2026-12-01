# candidates — post-merge evaluation

Rev 2. The old-base profile selected F9 (per-attempt `edge_cost`
memo) and it shipped — **on both sides of the merge independently**:
our branch as `ecost: Vec<u64>`, dev as `cost_cache:
HashMap<u32, Option<u32>>` (drt-res-hist-read-cost R1). The
measured shares below are the *pre-memo* old-base numbers — they
stay as the evidence that named the sink; the merged tree starts
*after* that fix.

## What the merge leaves on the table

The only functional delta our branch still carries is the memo's
data structure: dense `Vec<u64>` indexed by `eidx` vs
`HashMap<u32, Option<u32>>` (SipHash + probe per lookup). Everything
else is observational.

### Selected candidate — V1: `cost_cache` HashMap → `ecost` Vec

**Target row:** residual `wave` — now dominated by PQ bookkeeping
plus the memo lookup itself, not `edge_cost`.

**Evidence it may still matter (expectation, to be measured):**

- Post-fix jpeg L3′ iter-3 (old base, Vec memo): `wave` = 864
  CPU-s with `ec_memo_hit` ≈ 20.45 G and `ec_memo_miss` ≈ 225 M.
  ~20.7 G memo lookups per iteration. A `HashMap<u32,_>` probe is
  plausibly ~10–25 ns (hash + bucket + cache miss on a large map);
  a `Vec<u64>` index is ~1–5 ns (plus its own cache misses on a
  ~80–160 MB array for cluster nets). At 20 G lookups the
  difference is hundreds of CPU-s per jpeg iteration — a real,
  bounded share of the residual wave, not the 50× the original
  memo delivered.
- Dev's own R1 entry claims ~88–96 % `edge_cost`-eval removal —
  consistent with our ~96–98.9 % hit rates; the *remaining* cost
  on dev is exactly the lookup overhead V1 attacks.
- Same purity/identity argument as dev's R1 and our F9: per-attempt
  scope, `Option<u32>` out, nothing else read on hit. The Vec
  encoding (`u64::MAX` / `u64::MAX-1` / cost) is already implemented
  and measured byte-identical on the old base.

**Cost:** `vec![u64::MAX; edge_space]` memset per attempt —
trivial vs attempt times; memory ≤ ~8 B × edge_space per
in-flight attempt (~80–160 MB worst case for `clk`-scale nets,
×`threads` concurrent). `GRUS_DRT_MEM` gate stands; packed
5 B/entry fallback documented if RSS breaches.

**Honest prior:** on picorv32-scale legs the delta may be only a
few percent of wall (post-memo L1 ≈ 27 min; iter-8 `ec_memo_hit`
1.89 G ⇒ ~20–40 CPU-s of HashMap probing across the arm). The
jpeg-scale legs are where the lookup volume justifies the change.
If the picorv32 delta is noise, do **not** claim a jpeg win
without the jpeg leg — run L3′ detached (~1.7 h post-memo) or
report the calibrated residual.

### Decision gate (measurement.md §merged-base legs)

| outcome | action |
|---|---|
| Vec measurably faster on picorv32 pair, identity holds | keep `ecost`; record deltas; jpeg L3′ leg if budget allows |
| Vec ≈ HashMap within noise on picorv32 | run jpeg L3′ pair before deciding — lookup volume is ~10× higher there; if still noise, revert to `cost_cache` and ship instrumentation + honest verdict |
| Vec slower or RSS breach | revert to `cost_cache`; instrumentation stands alone |

## Deferred — F5: `close_self_spacing` fixpoint indexing

Unchanged from rev 1, now *more* clearly the residual sink: the
memo removed the wave's repeat `edge_cost`, so `closure` —
19,359 CPU-s in old-base jpeg iter-1, ~10 tiny nets burning
138–2,501 s each in the probe arm — is plausibly the top
remaining per-net cost on the merged tree. Still deferred: the
fix must reproduce the first-found notch in `(i,j)` sorted order
exactly; the ordering proof is its own ticket. If the merged-base
profile confirms `closure` as top row, this becomes the named
follow-up (start `BTreeSet`→`HashSet` for `seen` — order-unobserved
— then the ordered candidate index with the proof).

## Evaluated and rejected (carried forward, still valid)

- **Parallelize the hard arm / speculative commit** — violates the
  live-occupancy contract; HARD_PROBE exists to *measure* that gap.
- **Resident (graph, adj) cache across attempts** — working set ≫
  any feasible window (drt-scale-memory regression).
- **Cross-attempt/cross-iteration memo** — `occ`/`res_hist` change
  between attempts; per-attempt scope only. Dev's `cost_cache`
  and our `ecost` both honor this.
- **Skip "proven unroutable" nets** — outcomes depend on live
  occupancy; only topo-static gate failures are occupancy-free.
- **Reorder `bad` / chunked commit** — commit order is the output.
- **Approximate/quantized structures** — determinism contract.
- **Cache `attach_offer`/`attach_w` across rounds** — dev already
  computes offers once per attempt; `attach_w` rebuild per round is
  O(attach nodes), immaterial next to wave.
- **HashMap→Vec *and* keep both** — pointless double memo; the
  Vec subsumes the map's role.
- **Vec of `u32` cost + separate validity bitmap** — same memory
  order, more code; only if the `u64` encoding's sentinel range
  ever collides (it cannot: costs ≤ `u32::MAX` < both sentinels).
