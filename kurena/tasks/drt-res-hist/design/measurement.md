# measurement — record of measurements (do not rerun)

All route legs for this ticket already ran; `docs/results.md`'s
2026-11-30 `drt-res-hist` entry is the measurement of record. This
file exists so the continuation does not accidentally re-measure:
**no sweep legs, base legs, plateau legs, determinism spot-checks, or
golden-generation runs are to be repeated** unless Step 5 of
`steps.md` approves a posture change that changes shipped defaults.

Machine context for every number below: Mac mini M4 (Mac16,10), 10
cores, 16 GB, macOS 27.2.1; release `cargo build --release -p
grus-eda` at v0.17.0. Sweep legs ran
`GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 target/release/grus-eda drt
--tlef <nom.tlef> --lef <sky130_fd_sc_hd.lef> --def <d>.placed.def
--guide <d>.guide --out-def <out> --reference <d>.drt.reference.json
--no-self-drc [--res-hist-step N]` (gcd: `tests/designs/gcd/`;
picorv32: `tests/designs/picorv32/`).

**route_ms caveat**: a sibling ticket's picorv32 legs shared the host
for most of the gcd sweep — sweep `route_ms`/`search=`/`commit=` wall
times are contended; deterministic counts (`routed`/`unrouted`/
`iter_prov`/digests) are unaffected. A cleaner step-4 point comes
from the golden-generate run (`route_ms=222,095` with only the colima
container sharing).

## 1. Plateau metric — before/after

`iter_prov` = `iter_stats.prov_collisions` full series; tail-3 is the
last three *soft* iteration values (the hard iteration always records
0).

| design | config | iter_prov | tail-3 | verdict |
|---|---|---|---|---|
| gcd | before (recorded) | 6153,4534,4438,4438,4438,4438,4438,0 | 4438,4438,4438 | flat nonzero plateau (fixed point) |
| gcd | step 4 | 6153,4371,3957,4467,4578,5099,4531,0 | 4578,5099,4531 | **rises above before-tail** — §2.4 trigger |
| picorv32 | before (recorded+rerun) | 349821,263770,235911,233745,233745,233745,233745,0 | 233745×3 | flat nonzero plateau |
| picorv32 | step 4 | iter1 only: 349821 (identical — `pricing()` false until the map fills) | — | leg infeasible, §2 |

The gcd after-tail sits *above* the 4438 before-plateau on every
sweep value — the literal `e6-negotiation.md` §2.4 escalation trigger
fires, so the displacer rip-up is the named next mechanism
(`decision.md` §2). The honest nuance recorded in `docs/results.md`:
`iter_progress` (bad-set size) keeps descending under res-hist — gcd
step-4 ends at 140 vs the base fixed-point 227 — and unrouted
improves 80 → 57; the prov count stays high because res-hist keeps
perturbing costs so collisions keep being *found* rather than frozen
identical. Negotiation is still improving at the iteration cap; it is
not converged.

## 2. K2 sweep — RES_HIST_STEP ∈ {4, 8, 16, 32}

Complete on gcd; picorv32 infeasible this session.

| step | routed | unrouted | route_ms | iter_prov tail-3 | iter_progress end |
|---|---|---|---|---|---|
| base | 189 | 80 | ~112k (recorded) | 4438,4438,4438 | 227 (frozen) |
| 4 | 212 | **57** | 228,337 | 4578,5099,4531 | 140 ↓ |
| 8 | 210 | 59 | 154–163k | 4950,5344,4677 | 144 ↓ |
| 16 | 209 | 60 | 310,847 | 5598,5708,5712 | 158 flat |
| 32 | 204 | 65 | 314,341 | 5230,5328,6119 | 167 ↑ |

**Chosen at checkpoint: `RES_HIST_STEP = 4`.** Smallest step whose
plateau tail and unrouted are not worse than neighbors' on gcd —
tail-3 max 5,099 < step-8's 5,344 < step-16's 5,712 and unrouted 57 <
59 < 60 < 65; larger steps additionally stall or reverse the bad-set
descent (herd oscillation). Whether 4 remains the *ship* default is
`decision.md` §1 — the sweep pick and the ship posture are separate
questions after the picorv32 result.

**picorv32 — base leg complete, sweep infeasible this session.**
Pre-change binary leg reproduced the recorded baseline exactly:

| metric | value |
|---|---|
| guided / routed / unrouted | 6,744 / 5,013 / **1,731** (matches recorded) |
| iter_progress | 6744,6058,5656,5575,5569,5569,5569,5569 (frozen from iter 4) |
| iter_prov | 349821,263770,235911,233745×4,0 |
| route_ms | 3,266,663 (nice-0 rerun; recorded 4,130,770 on an earlier build) |
| peak RSS (`post_route rss=`) | 1,032,060,928 B |
| commit= iters 1–7 | 493, 369, 326, 298, 276, 292, 277 ms |

The step-4 leg completed iteration 1 bit-identically to base
(`bad=6058 failed=62 prov=349821` — `pricing()` is false while the
map is empty, proving the read gate) but its **commit phase cost
7.7× base**: `commit=3,799 ms` vs `493 ms`. Iteration 2 then ran
>55 min without completing a single progress print (base iter-2
`search=` was 255 s): the res term perturbs the cost landscape enough
that guided search expands far more of the ~300 K-node graphs — a
search-time regression beyond the per-call enumeration cost,
consistent with heuristic-guidance loss on contested cells. The leg
was killed as infeasible; steps 8/16/32 were not run. Recorded
honestly: **Mechanism A helps gcd (unrouted −29 %) but its read-side
cost is not yet viable at picorv32 scale** — the named next
mechanisms are the §2.4 displacer and/or a cost cap / coarser
quantum revisit; recorded for reviewer decision, not silently shipped
around.

## 3. Write-side cost watch

`commit=` before/after:

- gcd **improves**: base ~23–25 ms/iter → step-4 ~10–14 ms/iter (the
  shrinking bad-set means fewer foreign hits to price).
- picorv32 iter-1 **regresses 7.7×** (above) — over the ~2× trigger,
  so fallback (a), the per-`record_hits`-call foreign-bbox cell
  cache (`fcache`), is implemented. Its picorv32 effect is
  **unmeasured** (legs infeasible); gcd unit pins cover correctness.
- The route-level `(layer, rect)` cache (fallback b) remains deferred
  until a feasible measurement demands it.

## 4. Default-config record (checkpoint step = 4)

One release run per available design at the checkpoint step:

- gcd golden-generate (`generate_drt_ours.sh gcd`, release binary):
  `guided=269 routed=212 unrouted=57 projected=12 route_ms=222,095`,
  `iter_prov=6153,4371,3957,4467,4578,5099,4531,0`, peak RSS
  `post_route rss=78,086,144` (`GRUS_DRT_MEM=1`),
  `self_drc_verdict CLEAN findings_total=0`. commit= ~10–14 ms/iter
  (`GRUS_DRT_TIMING=1`).
- picorv32: no shipped-step full record exists — the step-4 leg is
  the infeasible one in §2; the base leg in §2 is the comparison.

## 5. Determinism

- Release spot-check: gcd DEF sha256 identical at `--threads 1` vs
  `--threads 8` vs the step-8 sweep binary —
  `62281e72eb9ac2e294b416da3049540ad78d91db5ebca6cb9b2246af030a78ce`
  (byte-identical output ⇒ identical route).
- At the checkpoint step the census `route_digest=0xf3f9e726c76ff07d`
  reproduced identically in the verify-profile `test_maze_census` and
  the release golden-generate run (same `iter_prov`/counts) —
  cross-profile determinism.
- `test_rayon_route_determinism` + `test_maze_determinism` pin it
  structurally (`&ResHist` is read-only inside `par_iter`;
  `assert_sync_send::<ResHist>()`).

## 6. Goldens

- `generate_drt_ours.sh gcd` → `check_drt_ours.sh gcd` regenerated
  `gcd.drt.ours.routed.def` (OURS-SHA
  `062136ad86071ee4529803a3140016f42cf83392f2120813f06dcb633434b9ac`)
  and `gcd.drt.ours.reference.json` — Magic deck `lef_expressible
  nonzero=0`, `count_total=305`, `magic_only_rows=3`, antenna=0;
  `test_e2e_ours_def_deterministic_gcd` re-emit is the byte-equal pin.
- **Deferred (named)**: `picorv32.drt.ours.reference.json` and the
  `#[ignore]`d `test_unrouted_probe_picorv32` literals (1,731 nets
  etc.) are stale under res-hist — picorv32 route legs are infeasible
  this session, same deferral class as the v0.16.1 golden staleness.

## 7. Contingent re-capture rule

If `decision.md` §1 chooses disabled-by-default, the gcd Enabled
step-0 route digest/probe literals/golden must be re-captured through
the committed scripts because the shipped default changes — expected
to return to the pre-res-hist base, but proven by run, not assumed.
That is the only measurement re-run this ticket permits, and it is
recorded as an addendum to the 2026-11-30 entry, not a rewrite. Any
other posture (keep step 4, or a cap/quantum change) either needs no
re-measurement (keep 4) or is follow-up scope (cap/quantum).
