# Benchmarks

Runtime measurements extracted from the verification log. Every number here is
copied verbatim from an entry in `docs/results.md`; each section cites the
entry dates so the full measurement context (input files, machine state,
caveats) can be traced. Accuracy comparisons against the reference tools are
**not** in this document — they are the main content of `docs/results.md`.

**Measurement conditions.** Apple Silicon throughout; entries up to 2026-11-13
say only "Apple Silicon", entries from 2026-11-16 onward are an M4 Mac mini
unless noted otherwise. `cargo install` users get release builds; entries mark
whether the measurement was a debug or release binary. Median-of-5 where the
entry says `REPS=5`. This is a research prototype — nothing here is a sign-off
claim.

## Test designs

OpenROAD-flow-scripts `sky130hd` designs plus picorv32; cell/net counts from
the 2026-11-22 perf-profile baseline entry:

| design | cells | nets |
|---|---|---|
| gcd | 384 | 269 |
| picorv32 | 10,205 | 6,811 |
| aes | 12,839 | 9,039 |
| ibex | 16,644 | 12,137 |
| jpeg | 61,569 | 46,568 |

## Readers and file I/O (E0, 2026-11-09; release build)

| input | runtime |
|---|---|
| Liberty `.lib` cold parse (cache explicitly deleted) | 40.75 ms |
| Liberty warm mmap cache load | 5.16 ms |
| tech LEF + cell LEF (18 KB + 1.3 MB) | 4.95 ms |
| Yosys JSON netlist (gcd) | 3.34 ms |
| gate-level Verilog (gcd) | 0.90 ms |
| placed DEF read + HPWL (gcd) | 0.85 ms |

Parser scan optimization (v0.3.6, 2026-11-22, allocation-free SPEF/DEF/VCD
scans): `sta.spef.read` ×1.34–1.39 across designs (jpeg 161 → 115 ms),
`sta.load.def` ×1.17–1.26, VCD activity load ×1.52 (420 → 276 ms).

## Placement (E2, 2026-11-09; v0.3.5 on 2026-11-22)

Full placement pipeline on gcd (global placement + Abacus legalization +
4-round local refinement + DEF write): **17.29 ms** — Nesterov global place
11.30 ms, legalization 5.99 ms, DEF write 1.06 ms.

`grus-eda place` wall after the v0.3.5 incremental-extrema work
(median ms, REPS=5, M4 mini):

| design | before v0.3.5 | after v0.3.5 |
|---|---|---|
| gcd | 10 | 10 |
| picorv32 | 350 | 320 |
| aes | 380 | 370 |
| ibex | 560 | 480 |
| jpeg | 2,170 | 1,560 |

## Static timing analysis and power

Successive optimization records — each row is the cumulative state at that
version. Median ms, REPS=5, same M4 mini within each comparison.

Baseline (v0.3.2, 2026-11-22) — full-cell wall, `sta` with placement RC:

| design | wall (ms) |
|---|---|
| gcd | 50 |
| picorv32 | 860 |
| aes | 1,480 |
| ibex | 670 |
| jpeg | 6,000 |

Cumulative effect of the 2026-11-22 performance tickets:

| change | version | headline result |
|---|---|---|
| parallel `propagate_slew` | v0.3.3 | jpeg sta placement-RC 6,000 → 2,060 ms (×2.9); slew phase itself ×5–5.6 on aes/picorv32 |
| slew-only `sta_pin_slews` | v0.3.4 | jpeg power placement-RC 2,170 → 1,030 ms (×2.1) |
| allocation-free parsers | v0.3.6 | jpeg sta routed-SPEF 1,650 → 1,380 ms (×1.20) |
| DMP hot-loop memoization | v0.3.7 | jpeg sta placement-RC 1,290 → 1,090 ms (×1.18); ibex ×1.24 |

Earlier landmark (E3.6, 2026-11-13): closed-form DMP charge/crossing —
picorv32 SPEF STA **10.45 s → 0.98 s** (×10.7) with setup/hold slacks
unchanged within tolerance.

End-to-end STA on the router's own guide parasitics (v0.3.11, release):
gcd 14.41 ms whole-run elapsed; picorv32 167.62 ms (parasitics phase 30.88 ms).

### STA scale — latch-heavy (v0.17.2, 2026-12-01; release, contended)

Zero-wire `sta` on the synthesized `tests/designs/latchscale/` family
(~44% `dlxtp_1`/`dlxtn_1` latches, feed-forward, single ideal clock).
Median of 5 reps (3 for s4) on the loaded M4 mini — see the results.md
entry for the contention caveat and min–max spread; RSS is
contention-insensitive:

| cells | latches | endpoints | wall (s) | peak RSS (MB) |
|---|---|---|---|---|
| 1,109 | 512 | 576 | 0.36 | 23.2 |
| 4,608 | 2,048 | 2,176 | 0.61 | 33.3 |
| 18,773 | 8,192 | 8,448 | 1.83 | 98.6 |
| 76,032 | 32,768 | 33,280 | 5.35 | 325.0 |

Wall is ~linear in graph size (log-log exponent 0.66–0.81 vs
cells/endpoints depending on statistic) — dominated by two
full-graph passes, `sta.prepare.clock.slew` (pulse-width-check slew
propagation) and `sta.eval.walk`. Latch borrowing adds **no**
iteration: every eval phase runs `x1`, borrow arcs replay inline.
*Extrapolation (not measured):* ~100k cells ≈ 5.5–7 s wall,
~350–450 MB RSS — in range for the ~100k-cell target. Full phase
table, fixture provenance and method: `docs/results.md` 2026-12-01.

## IR drop (E8, v0.7.3, 2026-11-23; release)

Sparse DC solve on the PDN mesh:

| design | net | solve elapsed | peak RSS |
|---|---|---|---|
| gcd | VPWR | 0.78 ms | 23.2 MB |
| gcd | VGND | 1.28 ms | 23.2 MB |
| picorv32 | VPWR | 9.42 ms | 41.9 MB |
| picorv32 | VGND | 10.93 ms | 41.9 MB |

Matrix sizes 240×240 (gcd) and ~5.4k×5.4k (picorv32); mesh build, row
generation and CSV I/O are excluded from the solve elapsed.

## DRC (E7, v0.12.0, 2026-11-23; release)

50-rule LEF-expressible subset over the full shape set:

| design | load | assemble | check |
|---|---|---|---|
| gcd | 13.9 ms | 0.7 ms | 55.5 ms |
| picorv32 | 51.0 ms | 13.9 ms | 14,451 ms |

Check is the dominant phase; spacing pair scans dominate.

## Detailed routing (E6; release)

Maze router, 8 iterations per run; since v0.14.3 the soft iterations search in
parallel on a per-call rayon pool (snapshot-search / ordered-commit, hard
iteration serial). Wall-clock for the routing loop is the `route_ms` census
field.

First full router results (v0.12.4, 2026-11-23 — one coherent measurement
series across both designs):

| design | guided | routed | unrouted | collisions | wall |
|---|---|---|---|---|---|
| gcd | 269 | 269 | 0 | 0 | 1,886 ms |
| picorv32 | 6,744 | 6,636 | 108 | 0 | 8,125,811 ms (≈135 min) |

Full Magic-gate leg on picorv32 (v0.12.9, 2026-11-25): `route_ms=8,206,939`
(~2.3 h, 8 iterations), emit census `guided=6,744 routed=4,728 unrouted=2,016
collisions=0`. The `--verify` second route emitted a byte-identical DEF
(determinism check). The unrouted residue is dominated by pins with no legal
access out of their halo (`stub_outside_cover` on 1,988 distinct nets) — the
failure class the post-gate ticket series (`drt-pin-collision`,
`drt-preemit-spacing`, `drt-guide-escape`, `drt-occupancy-ds` — all merged since)
is actively driving down, so per-version census numbers move fast; the dated
rows are in `docs/results.md`.

Parallel-era measurements (2026-11-27, all on the M4 Mac mini machine context
of their entries; `route_ms` median-of-5 on gcd unless noted):

| version | change | gcd `route_ms` | picorv32 |
|---|---|---|---|
| v0.14.2 | dense track-indexed occupancy vectors | 12,656 → 11,960 ms (−5.5%) | — |
| v0.14.3 | rayon snapshot-search / ordered-commit | 11,953 → **3,490 ms** at 8 threads (−70.8%); threads=1 7,122 | — |
| v0.15.1 | streamed per-attempt graph rebuild (memory) | peak RSS 153.1 → 95.2 MB; `route_ms` median 3,823 ms | peak RSS 2.37 GB → **958 MB** (−59.6%); `route_ms` 7,229,267 → 4,130,770 ms (−42.9%) |
| v0.17.3 | per-attempt `edge_cost` memo in the wave (`cost_cache: HashMap` on dev; mechanism numbers below measured pre-merge) | — | `route_ms` 12,081,958 → **1,605,869 ms** (−86.7%, ~7.5×) on the L1 real leg; DEF sha256 + unrouted census byte-identical; peak RSS 921 → 1,055 MB (+14.5%) |
| v0.17.4 | dense `ecost: Vec<u64>` memo replacing the HashMap + `RoutePhases`/`GRUS_DRT_HARD_PROBE` instrumentation | — | picorv32 L1 real on dev `d577aae`: `route_ms` 1,513,888 → **1,312,605 ms** (−13.3 %), wave CPU −19.6 %; DEF sha256 + every work counter bit-identical; `post_route` RSS −37 MB |

The v0.15.1 `route_ms` rows compare different machine states across the
ticket's measurement series — the entry's own reconciliation applies; treat
the time delta as secondary to the RSS delta the ticket measured for.

Comparability warning: rows across versions are **not** like-for-like. Router
features added after v0.12.4 (pin-collision occupancy costing, hull masking,
notch fill, halo escape) change both the work per iteration and the achievable
unrouted count, and some census rows in the log are debug runs at
`MazeConfig::default()` rather than gate configuration. Treat this section as
scale markers, not a regression series.

Scale baselines beyond picorv32 (2026-11-28/29, one detached rep each on
different machines — scale markers only, not regression rows; full census in
`docs/results.md`): aes unrouted 3,267/9,039 guided in ~21.6 min, ibex
3,694/12,129 in ~63 min, jpeg 13,493/46,568 in ~30.5 h. All three hit the
same negotiation fixed-point (`iter_prov` plateau) that picorv32 escapes —
the dominant residual class is negotiation, not geometry.

The per-attempt `edge_cost` memo (2026-12-01, M4 Mac mini, measured on
base `9319326` before either memo implementation existed — the numbers
below are the *mechanism's* delta, not a specific build's): picorv32
real route `route_ms` 12,081,958 → 1,605,869 ms (−86.7 %); jpeg
truncated probe leg (`--max-iters 3`, `GRUS_DRT_HARD_PROBE`
measurement artifact) `route_ms` 33,125,481 → 6,122,973 ms (−81.5 %,
~9.2 h → ~1.7 h wall). DEF sha256 byte-identical to the pre-fix
anchors on every leg. The full 8-iteration jpeg route was not re-run —
see the 2026-12-01 `docs/results.md` entry for the honest residual.

The memo then shipped twice independently: dev as v0.17.3
`cost_cache: HashMap` (`drt-res-hist-read-cost`), this branch as the
dense `ecost: Vec<u64>` upgrade (v0.17.4). The merged-base
Vec-vs-HashMap delta is the Epoch-B measurement in the same
`docs/results.md` entry.

## Flow composition probe — sky130 picorv32 (v0.18.24, 2026-12-19; release)

Single captured invocation per stage (not median-of-5), from
`tests/designs/picorv32/flow_integration_probe.sh` — the chain-ours leg
feeds each stage grus-eda's own upstream output. Host stages on the M4
arm64 macOS 27.2.0 machine; container stages inside
`ghcr.io/librelane/librelane:3.0.16` (openroad `dcf36133`). First
recorded picorv32 `cts` and guide-stage runtimes at this scale.

| stage | engine | runtime |
|---|---|---|
| `place --target-density 0.55` (`picorv32.floorplan.def` → place DEF, 10,205 cells) | grus-eda | 684 ms wall (stage-internal 311 ms) |
| `cts` (place DEF + `picorv32.cts.sdc` → CTS DEF) | grus-eda | 109 ms |
| `detailed_placement` (post-CTS DEF → legalized DEF) | OpenROAD | 1,563 ms (openroad_dpl) |
| `route --guide-out` (legalized DEF → guide) | grus-eda | 34 ms |
| `read_guides` + `detailed_route -output_drc` + `check_antennas` | OpenROAD | 346,941 ms total (DRT 335,780 ms) |
| same tail on a `global_route` guide (pure-OpenROAD reference chain) | OpenROAD | 354,132 ms total (DRT 343,364 ms) |
| analysis Tcl pair ×2 processes per leg (both routed DEFs) | OpenROAD | ~3.0–3.3 s per leg |

The two DRT rows are like-for-like OpenROAD runs on different input
DEFs/guides — a routing-runtime marker, not a grus-eda router number.

## Flow ablation probe — sky130 picorv32 (v0.18.24, 2026-12-19; release)

Single captured invocation per stage (not median-of-5), from
`tests/designs/picorv32/flow_ablation_probe.sh` — three recombined
chains that decompose the flow-composition wirelength gap into
per-stage main effects. Host stages on the M4 arm64 macOS 27.2.0
machine; container stages inside `ghcr.io/librelane/librelane:3.0.16`
(openroad `dcf36133`). chain-refval re-runs the committed reference
chain as a drift oracle (byte-identical routed DEF, 0/65 drift
findings); chain-guide-iso and chain-cts-iso each swap exactly one
stage producer on a shared upstream artifact.

| stage | engine | runtime |
|---|---|---|
| chain-refval `detailed_placement` + `global_route` + `detailed_route` + `check_antennas` (committed `picorv32.cts.def` → routed DEF) | OpenROAD | 325.638 s process (DP 48 ms, GR 480 ms, DRT 314,169 ms, antennas 9,912 ms) |
| `route --guide-out` on refval's legalized DEF → `picorv32.guiso.guide` | grus-eda | 334 ms |
| route-guide-iso `read_guides` + `detailed_route` + `check_antennas` on the grus guide | OpenROAD | 476.615 s process (read_guides 140 ms, DRT 465,579 ms, antennas 10,365 ms) |
| `cts` on committed `picorv32.placed.def` → `picorv32.cts.grus.def` | grus-eda | 606 ms |
| route-cts-iso `detailed_placement` + `global_route` + `detailed_route` + `check_antennas` on the grus CTS DEF | OpenROAD | 243.676 s process (DP 21 ms, GR 244 ms, DRT 233,620 ms, antennas 9,322 ms) |
| analysis Tcl pair ×2 processes per leg (all three routed DEFs) | OpenROAD | ~2.7 s per leg |

The route-guide-iso DRT row is ~48 % slower than chain-refval's on the
same legalized DEF — the grus-eda guide routes 4,965 µm *shorter*
(321,032.135 vs 325,997.28 µm wirelength) but costs OpenROAD DRT
wall time; both are measurements, not router claims.

## Placement probe — sky130 picorv32 (v0.18.24, 2026-12-19; release)

Single captured invocation per stage (not median-of-5), from
`tests/designs/picorv32/placement_probe.sh` — chain-P feeds the
grus-eda `place` output through the OpenROAD downstream tail
(TritonCTS → detailed_placement → global_route → detailed_route),
plus two pre-CTS placement-quality legs. Host stages on the M4 arm64
macOS 27.2.0 machine; container stages inside
`ghcr.io/librelane/librelane:3.0.16` (openroad `dcf36133`).

| stage | engine | runtime |
|---|---|---|
| `place --target-density 0.55` (`picorv32.floorplan.def` → place DEF, 10,205 cells) | grus-eda | 640 ms wall (byte-identical to the committed oracle DEF) |
| `cts-p`: TritonCTS + repair + placement parasitics + census on the grus place DEF | OpenROAD/TritonCTS | 6.677 s process (CTS 2,306 ms, read_inputs 1,258 ms, parasitics 1,004 ms) |
| `route-p`: `detailed_placement` + `global_route` + `detailed_route` + `check_antennas` on the chain-P post-CTS DEF | OpenROAD | 243.605 s process (DP 27 ms, GR 1,168 ms, DRT 232,494 ms, antennas 9,339 ms) |
| `quality` ours/ref legs: per-net HPWL + inst bbox dumps on both pre-CTS placements | OpenROAD | 0.812 s / 0.644 s |
| `analyze` leg p: dual-surface Tcl pair (2 processes) on the routed DEF | OpenROAD | 2.967 s total |

## Flow composition probe — sky130 jpeg (v0.18.26, 2026-12-20; release)

Single captured invocation per stage (not median-of-5), from
`tests/designs/jpeg/flow_probe.sh` — the chain-ours leg feeds each
stage grus-eda's own upstream output (place → cts → container
detailed_placement → route --guide-out → OpenROAD read_guides +
detailed_route); chain-ref runs the committed `flow_probe_cts_ref.tcl`
TritonCTS leg then the pure-OpenROAD DP/GR/DRT tail. Host stages on
the M4 arm64 macOS 27.2.0 machine; container stages inside
`ghcr.io/librelane/librelane:3.0.16` (openroad `dcf36133`).
61,569-cell scale — ~6x picorv32; first jpeg `cts`, DP, and guide
runtimes at this size.

| stage | engine | runtime |
|---|---|---|
| `place --target-density 0.6` (`jpeg.floorplan.def` → place DEF, 61,569 cells) | grus-eda | 3,362 ms wall (stage-internal 2,970.8 ms; GP converged 267 iters) |
| `cts` (place DEF + `jpeg.cts.sdc` → CTS DEF) | grus-eda | 812 ms |
| `detailed_placement` (post-CTS DEF → legalized DEF) | OpenROAD | 823 ms (openroad_dpl) |
| `route --guide-out` (legalized DEF → guide) | grus-eda | 155 ms |
| `read_guides` + `detailed_route -output_drc` + `check_antennas` | OpenROAD | 2,281,629 ms process (read_guides 546 ms, DRT 1,942,955 ms, antennas 333,780 ms) |
| TritonCTS `flow_probe_cts_ref.tcl` on `jpeg.placed.def` → `jpeg.cts.def` | OpenROAD/TritonCTS | 8,512 ms process |
| chain-ref `detailed_placement` + `global_route` + `detailed_route` + `check_antennas` | OpenROAD | 1,856,461 ms process (DP 266 ms, GR 6,372 ms, DRT 1,486,443 ms, antennas 357,068 ms) |
| analysis Tcl pair ×2 processes per leg (both routed DEFs) | OpenROAD | ~4.4–12 s per process |

The two DRT rows are like-for-like OpenROAD runs on different
input DEFs/guides — a routing-runtime marker, not a grus-eda router
number. The two `detailed_placement` rows likewise differ in input
(the grus-eda post-CTS DEF vs the TritonCTS post-CTS DEF).

## jpeg-cts-probe (2026-12-21)

`tests/designs/jpeg/cts_probe.sh` — `grus-eda cts` on the committed
`jpeg.placed.def`/`picorv32.placed.def` + `.cts.sdc` vs TritonCTS
(`cts_probe_ref*.tcl`) on the identical inputs, then one identical
`estimate_parasitics -placement` analysis Tcl per post-CTS DEF.
Host stages on the M4 arm64 macOS 27.2.0 machine; container stages
inside `ghcr.io/librelane/librelane:3.0.16` (openroad `dcf36133`).

| stage | engine | runtime |
|---|---|---|
| `cts` (`jpeg.placed.def` + `jpeg.cts.sdc` → CTS DEF, 61,569 cells, 4,375 sinks) | grus-eda | 1,020 ms |
| `cts` (`picorv32.placed.def` + `picorv32.cts.sdc` → CTS DEF, 1,597 sinks) | grus-eda | 98 ms |
| TritonCTS `cts_probe_ref.tcl` on `jpeg.placed.def` → `jpeg.cts.def` | OpenROAD/TritonCTS | 5,810 ms process |
| TritonCTS `cts_probe_ref_picorv32.tcl` on `picorv32.placed.def` → `picorv32.cts.def` | OpenROAD/TritonCTS | 2,525 ms process |
| analysis Tcl per post-CTS DEF (×4 legs) | OpenROAD | 0.695–3.086 s per leg |

The two `cts` rows are different engines on the same committed inputs
— a stage-runtime marker, not a like-for-like comparison (the flow
probe's jpeg `cts` 812 ms row ran on grus-eda's own place output, a
different DEF).

## Source

`docs/results.md` — entries current through 2026-12-21. Discrepancies or
updated numbers should be fixed there first; this document is a digest, not
a record of its own.
