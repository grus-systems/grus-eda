# perf-drt-jpeg-2 — jpeg route cost on the steered + closure-fixed baseline: overview

**Status: rev 2 — record/close-out pass.** Rev 1's design shipped in
`1f11c8c` (v0.18.1) and all four jpeg legs (R1 steered baseline,
R2 OFF, R3 `--max-iters 3`, B1 optimized) completed with excellent
results — but review rejected the merge because none of it was
committed: no `docs/results.md` entries, no committed extracts, no
sha256 evidence in the diff (the IB-leg loss pattern, kurena#39).
Approve would have deleted the worktree and orphaned the gitignored
raw logs/DEFs. This rev specifies the remaining work: **land the
measurement record, fix three lows, close out docs**. No
route-affecting changes are planned or permitted in this pass.

## Terrain since `perf-drt-jpeg` (unchanged from rev 1)

| merge | what changed for jpeg DRT |
|---|---|
| `drt-closure-cost` (v0.17.9, `956d558`) | `close_self_spacing` piece-pair rescan → `LayerPieces` candidate queue. jpeg iter-1 `cl_fills`=301,596 was exactly the blowup shape; the suspected serial-hard-arm stall cause is gone — iter-2 `hard done` completes on every leg. |
| `drt-wave-steer-default` (v0.18.0, `e51336f`) | steered `RelativeMin` is the shipped default; `--no-wave-steer` opt-out reproduces OFF byte-identically. |

## What shipped (rev 1 → `1f11c8c`, v0.18.1)

All in `crates/grus-eda-core/src/drt/maze.rs`, output-invariant by
construction:

- **Instrumentation** — `RoutePhases` += `offers`/`surcharge`/
  `seeds`/`seeds_max`; `SlowNet` and `drt: hard top` gain `graph`/
  `adj` columns; `drt: mem iter=` gains `cache=` (attempt-pair
  cache resident bytes).
- **S1 parallel `hop` BFS** — level-synchronous `par_iter`
  expansion behind size gates (`PAR_BFS_MIN_NODES`=300 K,
  `PAR_BFS_MIN_ARCS`=1 M, `PAR_BFS_LEVEL_MIN`=512); `hop` is
  `Vec<AtomicU32>`, CAS-claimed, serial fallback below the gates.
- **S2 `ResStats` batching** — the wave's three hot census bumps
  (`pops`/`cost_calls`/`cost_hits`, ~71 G locked RMWs/iter)
  accumulate in plain locals and fold into `res_hist.stats` once
  per `extend_once` round.
- **S5b attempt-pair cache** — size-gated cross-iteration
  `(NetGraph, NetAdj)` reuse (`AttemptCache`, first-come, byte
  cap); a pure-function cache returning bit-identical structures.
- **S6a seed heapify** — `BinaryHeap::from(seeds)` O(tree) instead
  of O(tree·log tree) pushes; identical pop sequence.
- **Correctly not shipped** — S3/S4 (parallel offers/surcharge):
  measured `offers`+`surcharge` = 18.2 s of iter-1 `route=`=2,939.5 s
  and 11.9 s of iter-2 `route=`=1,786.3 s on B1 (**≈0.6 %**, far
  below the ≥5 % gate); S6b MAX-hop seed skip: rejected at
  implementation (the wave-death drain feeds `res_hist.stats`
  totals C4 requires bit-identical); S7 wave-PQ constant factor:
  deferred (monotone-key precondition unproven).

## Measured outcome (legs complete — full tables in [`measurement.md`](measurement.md))

| metric | R1 steered B0 | B1 steered | delta |
|---|---|---|---|
| `route_ms` (`--max-iters 2`) | 6,098,111 | 3,658,292 | **−40.0 %** (contention caveat below) |
| iter-2 `hard done elapsed` | 4,283.08 s | 2,130.54 s | −50.3 % |
| iter-2 `hop=` / `wave=` / `graph=` | 1,557.3 / 1,834.2 / 738.8 s | 509.5 / 1,195.5 / 274.4 s | −67 % / −35 % / −63 % |
| out-def sha256 | `43f146a1…13e64` | `43f146a1…13e64` | **identical** |
| work counters (`pq_pops`, `rounds`, `deaths`, `cl_*`, `ec_memo_*`, `steer_*`) | — | — | **bit-identical** |
| `drt: res` totals (`cost_calls`/`cost_hits`/…) | 15.86 G / 15.63 G | 15.86 G / 15.63 G | **bit-identical** |
| peak RSS (`post_route rss=`) | 1,943,879,680 B | 2,571,862,016 B | +32 % (`cache=`=1.54 GB) |

- **Stall verdict (acceptance item 2): resolved by the closure
  fix.** Every leg's iter-2+ `hard done` completes; `cl_pairs`=169.0 M
  (not the pre-fix billions shape), arm-wide `closure=`≈47–81 s.
- **Output invariance proven:** `r1.steer`/`r3.steer.i3`/`b1.steer`
  DEFs are byte-identical (same sha256); `r2.off` differs
  (`fc191d61…`) as expected — OFF routes differently by design.
- **Contention caveat (honest):** R1/R2/R3 ran 3-way parallel;
  B1 ran concurrent with R3's tail under 2-way load. Wall deltas
  are bounds, not precise ratios — the DEF-sha + bit-identical
  work-counter identity carries the correctness claim, and the
  mechanism-level deltas (parallel BFS on identical `pops`, cache
  hits visible as `graph=0` in `hard top`) carry the attribution.
  An adjacent same-session B0+B1 pair is spec'd as budget-gated
  optional in [`measurement.md`](measurement.md).
- **Negotiation tail (acceptance item 3):** R3 shows a
  **plateau/fixed-point** — iter-2 soft reproduced iter-1's
  `bad`/`failed`/`prov` census exactly and iter-3 hard reproduced
  iter-2-hard's counters and DEF byte-for-byte. Attribution in
  [`tail.md`](tail.md).

## Remaining work (this pass)

1. **Land the measurement record** ([`measurement.md`](measurement.md)
   §record contract): four committed extracts under
   `tests/designs/jpeg/`, dated `docs/results.md` entries per leg
   with the metrics tables + sha256 evidence, closing summary
   entry.
2. **Three lows** (review memo §5): diamond/shared-sink fixture
   for `test_compute_hop_serial_parallel_identical` (zero CAS
   contention today); `invariants.md`/`stragglers.md` §Files drift
   (pins landed in `maze.rs mod tests`, not `tests/drt.rs`);
   `res_hist` mid-iter lag note (batched counters fold per wave).
3. **Docs close-out**: `docs/e6-drt.md` instrumentation +
   intra-attempt parallelism notes, `docs/e6-negotiation.md` tail
   attribution, `docs/status.md` residual update.
4. **Optional budget-gated legs**: adjacent B0+B1 steered pair
   (clean wall claim), `b1.off` sha check — decision rules in
   measurement.md; skip is the default.

## Documents

- [`measurement.md`](measurement.md) — completed-leg record,
  extract contract, optional legs, record contract.
- [`stragglers.md`](stragglers.md) — straggler evidence, candidate
  evaluation, as-built outcome, named residuals.
- [`tail.md`](tail.md) — negotiation-tail attribution (R3
  actuals).
- [`invariants.md`](invariants.md) — identity/determinism/rayon
  contracts, counter semantics incl. the res-lag note, battery.
- [`steps.md`](steps.md) — commit sequence and gates for this pass.

## Files

Expected touch set for this pass (the design dir itself is written
in the planning stage):

- `crates/grus-eda-core/src/drt/maze.rs` — diamond/shared-sink
  fixture in `mod tests`; `res_hist` fold-site comment extension
- `tests/designs/jpeg/` — committed leg extracts
  (`jpeg.drt.perf-jpeg-2.{r1-steer,r2-off,r3-steer-i3,b1-steer}.log`)
- `docs/results.md` — per-leg entries + closing summary
- `docs/e6-drt.md` — instrumentation/parallelism/cache notes +
  res-lag note
- `docs/e6-negotiation.md` — tail attribution
- `docs/status.md` — status/residual update
- `crates/grus-eda-core/tests/drt.rs` — only if the optional
  jpeg unrouted probe ships (not planned)
- `tests/designs/jpeg/runs/` — raw logs + DEFs (gitignored;
  already present, never committed)
