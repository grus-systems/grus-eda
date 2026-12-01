# measurement — completed legs and harvested numbers

All legs ran to completion on the `d8c34dd` instrumentation build.
Machine: Apple M4 Mac mini (Mac16,10), 10 cores, 16 GB, macOS 27.2.x,
heavily contended — absolute walls are inflated vs the M1 Pro jpeg
baseline; phase *shares* and per-net costs are the transferable
numbers. `route_ms` covers `route_nets_with_progress` only
(premark → topos → iterations → patch → collision censuses); emit
(`apply_routes`, `write_routed_def`) and self-DRC sit outside it
(self-DRC skipped on these legs via `--no-self-drc`).

Common env:

```sh
PDK_TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
PDK_LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
```

## Leg status

| leg | command essence | wall / route_ms | status |
|---|---|---|---|
| L1 picorv32 real | `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 drt --def picorv32.placed.def --guide picorv32.guide --out-def /tmp/picorv32.drt.timing.def --no-self-drc` | route_ms 12,081,958 (~3.36 h) | done, logs `/tmp/picorv32.l1.{err,out}` |
| L2 picorv32 probe | L1 + `GRUS_DRT_HARD_PROBE=1` | route_ms 10,548,026 (~2.93 h) | done, logs `/tmp/picorv32.l2.{err,out}` |
| L3′ jpeg probe | `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 GRUS_DRT_HARD_PROBE=1 drt --def jpeg.placed.def --guide jpeg.guide --out-def /tmp/jpeg.drt.probe.def --no-self-drc --max-iters 3` | route_ms 33,125,481 (~9.2 h) | done, logs `/tmp/jpeg.l3probe.{err,out}` |

L3 (full `--max-iters 8`) was superseded by L3′ mid-run for budget —
recorded decision, see "leg justification". L4 (after-fix legs) is
pending the fix; commands are identical with the fix binary.

DEF anchors (sha256, deterministic ordered commit):

- `/tmp/jpeg.drt.probe.def` = `f305b93f7c88f29e553792a522368f2a61cec54d1cbf73bbed5f57b2f45b6494`
- `/tmp/picorv32.drt.probe.def` = `d2996604cd726690b70b0d344df1f3d329f2ddff15cd6dd17b5c80281f292840`
- `/tmp/picorv32.drt.timing.def` (L1 real) = `e545e3803ba40cc4d2d4d15a862189447d37620dc4e6be6b1f8f9c7246f6e427`

Probe legs are measurement artifacts (snapshot searches →
`collisions` census nonzero by construction): jpeg probe
`collisions=1,379,934`, `unrouted=1,707`, `routed=44,861`,
`area_patches=73`, `residuals=41`; picorv32 probe
`collisions=860,548`, `unrouted=62`, `routed=6,682`,
`area_patches=22`, `residuals=5`. L1 real picorv32:
`collisions=0`, `unrouted=2,137`, `routed=4,607`,
`area_patches=13`, `residuals=0`.

## jpeg L3′ — the phase split of record

`route_ms = 33,125.481 s`. Wall decomposition (seconds; `route_ms`
internal residual ~4.2 s unitemized):

| phase | wall s | share |
|---|---|---|
| premark_obs + topos (+ RouteGraphs build) | 11.046 + 466.083 | 1.4 % |
| soft iter 1 (search + commit) | 21,488.307 + 4.113 | 64.9 % |
| soft iter 2 (search + commit) | 5,765.544 + 4.134 | 17.4 % |
| probe iter 3 hard arm (`drt: hard done elapsed`) | 5,348.430 (+2.255 commit_route) | 16.2 % |
| min-area patch | 27.512 | 0.08 % |
| overlap + pin_overlap census | 1.480 + 2.271 | 0.01 % |
| emit_apply + emit_write | 0.018 + 0.062 | ~0 |

Mem markers: `post_graphs rss=1,012,924,416 graphs=5,530,404,848
(topos=50,412,740)`, `post_route rss=3.78 GB`-class peak during the
probe arm on this contended host.

### Per-iteration `RoutePhases` (CPU-s sums across threads)

| iter | arm | attempted | bad | graph | adj | hop | wave | death | extract | attach | closure | geom | route | commit_probe | commit_route | rounds | pq_pops | deaths |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 | soft | 46,568 | 43,142 | 2,775.4 | 322.1 | 8,863.8 | **42,067.2** | 2.05 | 0.76 | 5.40 | **19,358.5** | 1.04 | 70,334.1 | 1.36 | 2.72 | 116,515 | 2,039,091,198 | 1,707 |
| 2 | soft | 43,142 | 43,142 | 1,169.0 | 108.2 | 2,146.6 | **15,227.2** | 1.16 | 0.20 | 1.21 | 4,636.6 | 0.22 | 22,020.4 | 1.22 | 2.89 | 112,704 | 2,349,971,230 | 1,707 |
| 3 | probe(hard) | 43,142 | 43,142 | 974.5 | 103.0 | 1,788.5 | **14,522.4** | 0.77 | 0.12 | 1.26 | 4,371.9 | 0.15 | 20,690.9 | 0 | 2.25 | 112,648 | 2,740,998,147 | 1,707 |

`wave` is the top phase in every iteration (60–80 % of `route`);
`closure` is second in iter 1 (27.5 %) and ~21 % in the probe arm.
`graph`+`adj` are caller-side (outside `route`) at ~4–6 % of attempt
total — the rebuild-per-attempt memory trade is *not* the wall at
this scale. `hop` ≈ 7–13 % of `route`.

### Occ-scan totals (`drt: iter` lines, iters 1–2; probe arm emits no
per-iter occ line — hard mode has no `probe_collisions`)

| iter | wire_calls | rect_calls | rect_lines | ivs_visited | hits_pushed |
|---|---|---|---|---|---|
| 1 | 24,124,947,503 | 19,349,149,062 | 108,429,021,966 | 1,545,477,910,206 | 21,555,059,371 |
| 2 | 51,423,574,947 | 41,240,416,413 | 231,259,352,493 | 3,508,020,521,647 | 47,078,835,856 |

Sum (iters 1–2): ivs ≈ **5.05 T** interval visits for ~5 K seconds of
search wall — the occupancy scan inside `edge_cost` is the measured
mechanism of the `wave` phase.

### jpeg probe-arm top sinks (`drt: hard top`, verbatim subset)

| bi | net | pins | nodes | edges | elapsed s | hop s | wave s | closure s |
|---|---|---|---|---|---|---|---|---|
| 38815 | ena | 3,357 | 2,372,687 | 4,386,427 | 4,980.9 | 496.5 | 4,251.2 | 0 |
| 38786 | clk | 4,376 | 3,403,960 | 6,334,241 | 4,124.9 | 774.9 | 2,880.4 | 0 |
| 37880 | _41211_ | 2,149 | 1,754,970 | 3,235,837 | 3,623.3 | 265.4 | 3,250.9 | 0 |
| 32422 | _35540_ | 3 | 1,740 | 3,171 | 2,501.5 | ~0 | ~0.001 | **2,501.5** |
| 2621 | _04443_ | 638 | 753,170 | 1,391,049 | 659.3 | 29.8 | 613.2 | 0.04 |
| 37952 | _41285_ | 507 | 677,156 | 1,253,449 | 487.2 | 22.0 | 454.4 | 0.01 |
| 38832 | fdct_zigzag…ddin[3] | 698 | 711,594 | 1,311,164 | 473.7 | 29.8 | 431.1 | 0 |
| 2628 | _04450_ | 508 | 685,819 | 1,272,391 | 466.2 | 20.3 | 434.7 | ~0 |
| 38833/38834/38829/38837 | ddin[4]/[5]/ddgo/[8] | 487–784 | ~0.55–0.75 M | ~1.0–1.4 M | 363–411 | ~15–35 | 337–361 | 0 |
| 26986/5603/… | _29851_, _07559_, coef[24], macu.ext_mult_res[9], _23161_, _21397_, _23332_, _36001_, _29245_ | 3–14 | 1–11 K | 2–20 K | 59–265 | ~0 | ~0.001–0.06 | **138–272 each** |

Two distinct sink shapes, both measured:

1. **wave on the high-fanout cluster** — `ena`+`clk`+`_41211_` alone
   = 10,382 CPU-s of the arm's 20,691 `route` (50 %); wave share of
   those ≈ 70–96 %. These nets have 0.5–3.4 M nodes and re-price the
   same edges every `extend_once` round.
2. **closure fixpoint on tiny nets** — ~10 nets × 138–2,501 s ≈
   3.3 K CPU-s of the 4,372 `closure` total; `wave` ≈ 1 ms on the
   same nets. `close_self_spacing`'s re-sort + all-pairs rescan per
   admitted fill is the mechanism (see candidates.md F5 note).

## picorv32 — calibration pair

L1 real vs L2 probe, same inputs, `d8c34dd` build:

| leg | route_ms | hard arm `elapsed` | route CPU-s | wave CPU-s | closure CPU-s | rounds | pq_pops | deaths | unrouted |
|---|---|---|---|---|---|---|---|---|---|
| L1 real (serial) | 12,081.958 | **2,164.963** | 2,030.8 | 1,629.0 | 262.8 | 18,416 | 271.8 M | 793 | 2,137 |
| L2 probe (parallel snapshot) | 10,548.026 | 732.802 | 1,244.8 | 1,043.5 | 10.2 | 19,094 | 158.3 M | 62 | 62* |

*probe artifact — snapshot searches route more nets but with
collisions; not comparable as output.

Serial-interleave calibration (what the probe cannot see):

- real arm does ~1.6× the summed per-net search work
  (route 2,031 vs 1,245 CPU-s; pq_pops 271.8 M vs 158.3 M;
  deaths 793 vs 62) — evolving live occupancy blocks more waves and
  forces more postmortems;
- real arm wall ≈ its CPU sum (serial), probe wall ≈ CPU/threads —
  ~3× apart at picorv32 scale;
- probe `closure` collapses (262.8 → 10.2 CPU-s) because fewer nets
  reach the Routed outcome against the snapshot — a probe-leg
  *underestimate* of closure, noted so jpeg closure numbers are read
  as lower bounds for the real arm.

Soft iters 1–7 (`drt: iter` search walls, L1): 2,016 / 1,858 /
1,421 / 1,464 / 1,168 / 836 / 898 s — soft iterations are ~80 % of
picorv32 `route_ms` too, same shape as jpeg.

## Leg justification (acceptance item 1)

- **jpeg phase split leg = L3′ truncated probe** (`--max-iters 3`),
  not a full re-run: the bad set is already frozen at iter 1
  (`bad=43,142`, `failed=1,707` constant iters 1–3), `hist`/
  `res_hist` are inert under `hard` (`hit_verdict` blocks on foreign
  hits before pricing; `res_active` is `!hard`-gated), so the probe
  iteration's per-net hard costs are representative of the real
  iter-8 arm — only occupancy contents differ (three fewer rip-up
  rounds). Cost: two real soft iters + one parallel probe arm
  (~9.2 h) instead of ~7 soft iters + a ~6–9 h serial arm estimate.
- **Serial-interleave residual = L1-vs-L2 picorv32 pair**: the only
  unmeasured jpeg component (commits visible mid-arm, rasterization
  under growth, lost parallelism) is bounded by the measured
  picorv32 ratio and reported as a calibrated residual, not assumed.
- **Build/emit rows** come from the same legs' `drt:` lines
  (premark/topos/mem markers/patch/census/emit_*).

## Honest residuals

- iters 3–7 of the real jpeg run were not re-measured; iter-2 wall
  (5,766 s) is the best same-design estimate per iter and the probe
  arm (5,348 s) corroborates the order.
- The real serial jpeg hard arm was never run; estimate from probe
  CPU sum (20,691 CPU-s ≈ 5.7 h if per-attempt cost transfers) ×
  the picorv32 serial/probe CPU ratio (~1.6×) ⇒ ~9 h — recorded as
  an estimate, not a measurement.
- Machine contention inflates all walls; deltas must be same-leg,
  same-session comparisons.

## results.md entry skeleton (for the implement stage)

Dated entry `### YYYY-MM-DD — perf-drt-jpeg: jpeg route phase split
+ edge-cost memo|irreducible verdict>`:

1. Machine + legs table (leg, flags, wall, route_ms, peak RSS) —
   probe legs marked as artifacts.
2. Phase-split table: premark/topos / per-iter search / per-iter
   commit / probe arm sub-phases / patch / census / emit / residual.
3. Top-sink table: the `drt: hard top` rows above verbatim + phase
   shares.
4. Occ-scan totals (table above) + memo hit/miss counters once the
   fix lands.
5. Before/after: same-leg wall + phase deltas; identity evidence per
   verification.md.
6. Honest residual + named follow-up (closure fixpoint indexing;
   negotiation quality if the memo underdelivers).

`docs/benchmarks.md` gains one scale-marker row update (jpeg route
wall before → after, leg named) — not a regression row.
