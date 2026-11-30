# measurement — record of measurements (do not rerun)

All route legs for this ticket already ran; `docs/results.md`'s
2026-11-30 `drt-res-hist` entry is the measurement of record. The
sweep legs, base legs, plateau legs, determinism spot-checks, and
the step-4 golden generation are **not** to be repeated — they
measured the pre-attach-probes base at step 4, and posture B ships
step 0. The only measurements this revision adds are the step-0
re-capture runs of `steps.md` §4 (the shipped default against the
merged tree) — everything else stays frozen.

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

**Base caveat (new)**: every number below was measured on the
pre-`drt-attach-probes` base (`d74c342`). dev gained attach-probes
(v0.16.2) mid-ticket; the merged tree's opt-in (step > 0) behavior
is *unmeasured* — the sweep remains evidence for the K2 pick, not a
guarantee of post-merge numbers. The shipped step-0 route is
covered separately by the Step-4 re-capture.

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
fires; the card **accepted** this and named the displacer rip-up as
follow-up scope (`decision.md` §2, recorded in `docs/results.md`).
The honest nuance recorded in `docs/results.md`: `iter_progress`
(bad-set size) keeps descending under res-hist — gcd step-4 ends at
140 vs the base fixed-point 227 — and unrouted improves 80 → 57;
the prov count stays high because res-hist keeps perturbing costs so
collisions keep being *found* rather than frozen identical.
Negotiation is still improving at the iteration cap; it is not
converged.

Post-merge note: dev's attach-probes route shows its own plateau
shape (`iter_prov=7165×7,0` per dev's golden `cli_lines`) — the
step-0 merged route reproduces it; res-hist step-0 cannot move
collision recording.

## 2. K2 sweep — RES_HIST_STEP ∈ {4, 8, 16, 32}

Complete on gcd; picorv32 infeasible this session.

| step | routed | unrouted | route_ms | iter_prov tail-3 | iter_progress end |
|---|---|---|---|---|---|
| base | 189 | 80 | ~112k (recorded) | 4438,4438,4438 | 227 (frozen) |
| 4 | 212 | **57** | 228,337 | 4578,5099,4531 | 140 ↓ |
| 8 | 210 | 59 | 154–163k | 4950,5344,4677 | 144 ↓ |
| 16 | 209 | 60 | 310,847 | 5598,5708,5712 | 158 flat |
| 32 | 204 | 65 | 314,341 | 5230,5328,6119 | 167 ↑ |

**K2 pick: `RES_HIST_STEP = 4`** — smallest step whose plateau tail
and unrouted are not worse than neighbors' on gcd — tail-3 max 5,099
< step-8's 5,344 < step-16's 5,712 and unrouted 57 < 59 < 60 < 65;
larger steps additionally stall or reverse the bad-set descent
(herd oscillation). Posture B ships it **opt-in**: `RES_HIST_STEP =
4` stays the discoverable pick (`--res-hist-step 4`), the default is
`RES_HIST_STEP_DEFAULT = 0`. The sweep is pre-attach-probes-base
evidence; post-merge opt-in numbers are unmeasured (named residual).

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
was killed as infeasible; steps 8/16/32 were not run. This
infeasibility is the evidence posture B ships around: the mechanism
is opt-in, the default route is unaffected. The per-axis quantum
fix (`model.md` §2) targets the enumeration-cost half of this
regression for future opt-in evaluation; its picorv32 effect is
unmeasured.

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

## 4. Default-config record (checkpoint step = 4 — superseded by posture B)

The step-4 golden-generate record below is historical evidence for
the K2 pick; the shipped default is now step 0 and its record is the
Step-4 re-capture (`steps.md` §4), expected to reproduce dev's
attach-probes baseline.

- gcd golden-generate (`generate_drt_ours.sh gcd`, release binary,
  step 4): `guided=269 routed=212 unrouted=57 projected=12
  route_ms=222,095`, `iter_prov=6153,4371,3957,4467,4578,5099,4531,0`,
  peak RSS `post_route rss=78,086,144` (`GRUS_DRT_MEM=1`),
  `self_drc_verdict CLEAN findings_total=0`. commit= ~10–14 ms/iter
  (`GRUS_DRT_TIMING=1`).
- picorv32: no shipped-step full record exists — the step-4 leg is
  the infeasible one in §2; the base leg in §2 is the comparison.

## 5. Determinism

- Release spot-check (step-4 era): gcd DEF sha256 identical at
  `--threads 1` vs `--threads 8` vs the step-8 sweep binary —
  `62281e72eb9ac2e294b416da3049540ad78d91db5ebca6cb9b2246af030a78ce`
  (byte-identical output ⇒ identical route).
- At the checkpoint step the census `route_digest=0xf3f9e726c76ff07d`
  reproduced identically in the verify-profile `test_maze_census` and
  the release golden-generate run — cross-profile determinism.
- `test_rayon_route_determinism` + `test_maze_determinism` pin it
  structurally (`&ResHist` is read-only inside `par_iter`;
  `assert_sync_send::<ResHist>()`). Post-flip the pinned digest is
  dev's `0xb5e6912dae8f0634` at step 0 — the determinism contract is
  unchanged; only the expected value moved.

## 6. Goldens

- Step-4 era: `generate_drt_ours.sh gcd` → `check_drt_ours.sh gcd`
  regenerated `gcd.drt.ours.routed.def` (OURS-SHA
  `062136ad86071ee4529803a3140016f42cf83392f2120813f06dcb633434b9ac`)
  and `gcd.drt.ours.reference.json` — Magic deck `lef_expressible
  nonzero=0`, `count_total=305`, `magic_only_rows=3`, antenna=0.
  Superseded by the Step-4 re-capture at step 0.
- **Deferred→resolved-by-merge**: `picorv32.drt.ours.reference.json`
  takes dev's attach-probes version at merge (ours was never
  regenerated; dev's records the post-attach-probes census —
  unrouted 2137). The `#[ignore]`d `test_unrouted_probe_picorv32`
  literals are identical on both branches and remain the v0.16.1
  measurement — stale-but-labeled on dev too, since attach-probes
  did not re-run the ~57 min probe leg. The picorv32 *route leg*
  is still not re-run this ticket.

## 7. Step-0 re-capture — the only measurement this revision adds

Posture B's proof obligation (card decision): the shipped default
(step 0) must reproduce the pre-res-hist baseline **by run**, on the
merged tree where the baseline is dev@`013c6cd` (attach-probes).
Expected values (`tests.md` §5, `steps.md` §4):

| artifact | expected |
|---|---|
| `GCD_ROUTE_DIGEST` | `0xb5e6912dae8f0634` (dev's pin) |
| `test_unrouted_probe_gcd` | 80 nets / 93 pins; 53/36/4 |
| `GCD_OCC_OFF_DIGEST` | `0xb774792adf87d13e` expected to hold |
| `gcd.drt.ours.routed.def` | byte-identical to dev's committed file |
| `gcd.drt.ours.reference.json` | regenerated; route-derived blocks match dev's |
| `test_res_hist_step_divergence` | step-4 ≠ step-0 digests on merged tree |

Mechanism: `cargo build --release -p grus-eda`, then
`tests/designs/generate_drt_ours.sh gcd` +
`tests/designs/check_drt_ours.sh gcd` (CLI defaults = step 0),
`git diff` the routed DEF against `git show
dev:tests/designs/gcd/gcd.drt.ours.routed.def` — empty diff is the
golden proof; focused verify-profile `tests/drt.rs` legs green
against dev-value pins is the digest/literal proof. Results are
appended to the 2026-11-30 `docs/results.md` entry as the
ship-posture paragraph — a record addition, not a rewrite of the
sweep tables above.
