# measurement — completed-leg record, extracts, and record contract

Rev 2. All four legs **completed** on 2026-12-02 in the task
worktree; raw logs + DEFs live under
`tests/designs/jpeg/runs/perf-jpeg-2/` (**gitignored** — they die
with the worktree, which is exactly why the committed record must
land before merge). Binaries: `grus-eda-b0` (pre-implement HEAD,
v0.18.0 code) and `grus-eda-b1` (`1f11c8c`, v0.18.1) in the same
gitignored dir.

Machine: Apple M4 Mac mini (Mac16,10), 10 cores, 16 GB —
absolute `route_ms` is contention-inflated; **phase shares, work
counters, DEF sha256, and same-session ratios are the
comparators** (the JS/JO precedent). `route_ms` covers
`route_nets_with_progress` only.

```sh
PDK_TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
PDK_LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
```

Working dir for all legs: `tests/designs/jpeg/` (inputs
`jpeg.placed.def`, `jpeg.guide` — committed). Every leg ran
`GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 … --no-self-drc` (self-DRC
skipped; `self_drc_verdict SKIPPED` line present in each log).

## Leg inventory — all complete

| leg | binary | argv delta | wall (`route_ms`) | routed/unrouted | DEF sha256 |
|---|---|---|---|---|---|
| R1 `r1.steer` | B0 | `--max-iters 2` (steered default) | 6,098,111 | 33,921 / 12,647 | `43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64` |
| R2 `r2.off` | B0 | `--max-iters 2 --no-wave-steer` | 5,592,490 | 32,861 / 13,707 | `fc191d61886d103f6f74566459590c8c287c3477d6d84f3a3b071d97665d7bea` |
| R3 `r3.steer.i3` | B0 | `--max-iters 3` (steered) | 6,920,218 | 33,921 / 12,647 | `43f146a1…13e64` (identical to R1) |
| B1 `b1.steer` | B1 | `--max-iters 2` (steered) | 3,658,292 | 33,921 / 12,647 | `43f146a1…13e64` (identical to R1/R3) |

**Output-invariance evidence (record verbatim in results.md):**
the three steered DEFs are byte-identical — sha256
`43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64`
for `r1.steer.def`, `r3.steer.i3.def`, `b1.steer.def`. `r2.off.def`
differs (`fc191d61…`) — expected: OFF is a different route by
design, not an invariance violation. OFF/Disabled byte-identity
vs the pre-change build is carried by (a) every shipped change
being mode-independent (`wave_steer` only gates
`attach_offers`/`attach_surcharge_table` construction — OFF
never builds them), (b) the steered B0-vs-B1 identity exercising
 the same machinery, and (c) the gcd/picorv32 OFF+Disabled digest
pins green on B1 in `cargo test --workspace --profile verify`.
A jpeg-scale B1-OFF leg is spec'd optional below.

**Contention record:** R1/R2/R3 ran 3-way parallel (logs finished
22:26 / 22:33 / 22:49); B1 finished 22:51 — concurrent with R3
(2-way load) for essentially its whole route phase, versus the
R-legs' 3-way load. Wall deltas are therefore bounds contaminated
in B1's favor — the bit-identical work counters + DEF sha carry
correctness; phase mechanism attribution (`hop` on identical
`pops`, `graph=0` cache hits in `hard top`) carries the speedup
story. An adjacent same-session pair is optional (§optional
legs).

## Per-leg data the results.md entries must carry

### R1 — steered B0 baseline (`r1.steer.log`)

- iter-1 (soft): `search=1514.31s commit=5.34s`; `phases` graph=807.86
  adj=116.29 hop=2225.59 wave=973.99 death=0.89 extract=0.166
  attach=1.29 closure=34.91 geom=0.18 route=3265.18
  commit_probe=1.58 commit_route=3.67; rounds=116515
  pq_pops=2,039,091,198 deaths=1707 cl_pairs=44,237,629
  cl_fills=322,903; `bad=43142 failed=1707 prov=1326557`.
- iter-2 (hard): `hard done … elapsed=4283.08s`; graph=738.83
  adj=63.10 hop=1557.26 wave=1834.21 death=1.32 extract=0.119
  attach=0.579 closure=64.27 geom=0.119 route=3478.48
  commit_route=2.40; rounds=105990 pq_pops=5,034,403,215
  deaths=7322 cl_pairs=169,040,028 cl_fills=301,596;
  `steer_paid=533,528,576 steer_blocked=8,141`.
- `drt: res iter=1` totals: pops=2,039,091,198
  cost_calls=15,860,288,136 cost_hits=15,632,012,933.
- `drt: mem`: `post_route rss=1943879680`; iter lines
  `attempt_hi=536656356` (no `cache=` column on B0).
- `drt: hard top` (iter-2, top rows): `clk` elapsed=2002.68
  hop=855.73 wave=659.02 pops=1,669,587,397; `ena` 1048.37
  hop=407.66 wave=528.46; `_41211_` 652.63 hop=213.44 wave=380.41;
  `_40362_` closure=50.71 cl_pair_evals=140,335,038.
- Census: `guided=46568 routed=33921 unrouted=12647`;
  `unrouted_kinds NoPath=16613 Unattachable=6106`;
  `unrouted_blockers l1Net=8361 l2Net=1474` dominant.

### R2 — OFF control (`r2.off.log`)

- iter-2 (hard): `elapsed=3791.20s`; hop=1601.79 wave=1320.36
  graph=743.47 adj=58.75 route=2986.80 closure=55.50;
  rounds=106328 pq_pops=3,547,276,561 deaths=7138
  cl_pairs=142,745,774 cl_fills=291,535; `steer_paid=0` both
  iters (OFF builds no table).
- iter-1 counters identical to R1 (iter-1 is steer-inert —
  `steer_paid=0` on steered too; res totals bit-identical).
- Census: `routed=32861 unrouted=13707` (JO-consistent);
  `unrouted_kinds NoPath=16091 Unattachable=7722`.
- `post_route rss=1828143104`; DEF sha `fc191d61…`.

### R3 — negotiation-tail series (`r3.steer.i3.log`)

- iter-1: identical census/counters to R1 (`bad=43142
  failed=1707 prov=1326557`, pq_pops=2,039,091,198).
- iter-2 (**soft** — `--max-iters 3` keeps iters 1–2 soft):
  `bad=43142 failed=1707 prov=1326557` — **identical census to
  iter-1**; search=1613.62s; route=3559.49 hop=2193.57
  wave=1304.65 graph=749.20 adj=98.60 closure=29.85;
  rounds=112705 pq_pops=2,791,229,127 deaths=1707
  cl_pairs=41,674,333 cl_fills=308,617;
  `foreign_pooled=80 steer_paid=3,296 steer_blocked=0`
  cand_evals=215,534 (steer engages weakly on the soft arm);
  res cost_calls=21,047,336,174 cost_hits=20,822,093,244.
- iter-3 (**hard**): `elapsed=3498.55s`; route=2977.29
  hop=1294.53 wave=1582.69 graph=468.97 adj=50.30 closure=81.35;
  **counters bit-identical to R1's iter-2 hard** (rounds=105990
  pq_pops=5,034,403,215 deaths=7322 cl_pairs=169,040,028
  cl_fills=301,596, steer_paid=533,528,576/8,141) — same bad set
  + same committed non-bad occupancy → same serial arm.
- `guided=46568 routed=33921 unrouted=12647 iterations=3`;
  DEF sha identical to R1.
- `post_route rss=2442969088`.

### B1 — optimized steered (`b1.steer.log`)

- iter-1: search=1253.59s commit=4.67s; route=2939.50 graph=603.25
  adj=98.58 hop=2129.06 wave=753.50 death=0.88 extract=0.177
  attach=1.21 closure=30.55 geom=0.185 commit_route=3.22;
  **all work counters bit-identical to R1** (rounds=116515
  pq_pops=2,039,091,198 deaths=1707 cl_* ec_memo_*
  identical); new fields `offers=6.10 surcharge=12.08
  seeds=3.89 seeds_max=66331`.
- iter-2 (hard): `hard done … elapsed=2130.54s`; graph=274.38
  adj=66.73 hop=509.50 wave=1195.54 death=1.03 extract=0.132
  attach=0.655 closure=60.75 geom=0.125 route=1786.34
  commit_route=2.69; rounds=105990 pq_pops=5,034,403,215
  deaths=7322 cl_* identical; `steer_paid=533,528,576
  steer_blocked=8,141` identical; `offers=4.74 surcharge=7.11
  seeds=3.16 seeds_max=72282`.
- `drt: res iter=1` totals **bit-identical to R1/R2/R3**
  (cost_calls=15,860,288,136 cost_hits=15,632,012,933) — the S2
  fold reproduces direct bumps at 15.8 G scale on real data.
- `drt: hard top` gains `graph=`/`adj=` columns: `clk`
  elapsed=815.62 graph=217.50 adj=1.80 hop=246.45 wave=344.58
  pops=1,669,587,397 (identical pops); `ena` 453.83 graph=0
  adj=0 hop=116.97 wave=334.13 (**cache hit**); `_41211_`
  384.57 graph=0 hop=93.16 wave=289.08 (hit); `_40362_`
  closure=49.995 cl_pair_evals=140,335,038 (identical).
- `drt: mem iter=` lines carry `cache=1543260824`;
  `post_route rss=2571862016` (+32 % vs R1 — the resident
  attempt-pair cache, within the design's ~1–2 GB cap).
- Census identical to R1: `routed=33921 unrouted=12647`,
  same `unrouted_kinds`/`unrouted_blockers`.

## Extract contract (committed artifacts)

One extract per completed leg at the design root (not ignored):

- `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.r1-steer.log`
- `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.r2-off.log`
- `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.r3-steer-i3.log`
- `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.b1-steer.log`

Content = filtered verbatim lines from the raw log (no editing,
no rounding):

- `drt: mem `, `drt: topos`, `drt: premark_obs`
- `drt: phases iter=`, `drt: iter N bad=`, `drt: attach iter=`,
  `drt: res iter=`/`drt: res totals`, `drt: phase iter=`/`drt:
  phase totals`, `drt: mem iter=`
- `drt: hard done`, every `drt: hard top` row
- `drt: attach-census`, `drt: total`
- `guided=` census line, `unrouted_kinds`, `unrouted_blockers`,
  `self_drc_verdict`

Exclude: `drt:   net[…]` per-net lines and `drt: iter N nets`
progress lines (the 40 K-line bulk — they carry no per-leg
summary value). Suggested filter (single-line ERE):
`grep -E '^(drt: (mem |topos |premark_obs |phases |iter [0-9]+ bad=|attach iter|res (iter|totals)|phase (iter|totals)|hard done|hard top|attach-census|total )|guided=|unrouted_|self_drc_)'`
— implementer verifies the extract reproduces the numbers in the
tables above (`diff`-check a few fields).

## results.md entry spec

One dated `### 2026-12-02 — perf-drt-jpeg-2: …` entry **per leg**
(R1, R2, R3, B1) plus one closing summary entry. Each leg entry:
date, binary provenance (B0 = pre-implement HEAD / B1 =
`1f11c8c`), exact command, wall `route_ms`, per-iter phase split,
`cl_*`/`steer_*`/`pq_pops`/`ec_memo_*` counters, `hard done` +
`hard top` (iter-2+), `drt: res`/`drt: phase` totals, RSS +
`cache=` where present, **DEF sha256**, extract filename, and
the verdict it feeds (stall / straggler / tail). The closing
entry carries the B0-vs-B1 delta table, the contention caveat,
and the named residuals. Follow the JS/JO entry's table style
(`docs/results.md` ~line 16291).

## Optional legs (budget-gated — skip is the default)

Run only if the implement stage judges the record incomplete
without them; each is its own extract + results.md entry commit,
raw logs under `runs/perf-jpeg-2/`:

- **Adjacent B0+B1 steered pair** (`--max-iters 2`, both binaries,
  same-session parallel — the JS/JO precedent): a clean wall
  ratio for the −40 % claim. Decision rule: run only if budget
  allows AND the counter+sha identity is judged insufficient
  for the acceptance "measured wall delta" clause; otherwise the
  caveat stands and the mechanism-level deltas (hop −67 % on
  identical pops, `graph=0` cache hits) carry the claim.
- **`b1.off`** (`--max-iters 2 --no-wave-steer` on B1): DEF
  sha256 must equal R2's `fc191d61…` — the direct jpeg-scale OFF
  invariance proof. ~1.5–2 h wall.
- **R4 `--occ disabled` smoke**: not planned — Disabled identity
  is pinned by the `GCD_OCC_OFF_DIGEST`-class tests on B1;
  record that reasoning if skipped.
- **P-leg jpeg unrouted probe**: not planned — tail.md's
  attribution does not need root-cause granularity.

## Record contract (what "done" means for this pass)

- [ ] Four extracts committed at the paths above; each reproduces
  the pinned numbers (spot-check `route_ms`, `hard done
  elapsed`, sha256 recorded in results.md).
- [ ] Four dated results.md leg entries + closing summary with
  the metrics tables and sha256 evidence.
- [ ] Contention caveat stated verbatim-level honestly in the
  closing entry.
- [ ] Optional legs either run (extract+entry committed) or
  explicitly recorded as skipped with reason.

## Files

- `tests/designs/jpeg/` — committed extracts (this contract)
- `tests/designs/jpeg/runs/perf-jpeg-2/` — raw logs + DEFs +
  binaries (gitignored)
- `docs/results.md` — per-leg entries + closing summary
