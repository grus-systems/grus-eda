# jpeg-cts-variance-probe — Overview

Measurement-only probe: **where does the clock
arrival-time variance enter the grus-eda tree versus
the TritonCTS tree?** The committed jpeg CTS probe
census (`tests/designs/jpeg/cts_probe_census.json`)
established the phenomenon on identical inputs:
arrival stdev 16.689 ps (grus-eda) vs 9.138 ps
(TritonCTS) over 4,375 jpeg sinks — while global
spread stays close (71.2 vs 56.4 ps) and worst clock
skew on real paths is correspondingly worse
(+0.116 ns). Both trees enforce uniform sink depth
and fanout, so fanout/load imbalance is already
excluded. This probe decomposes the variance into
the two remaining candidate mechanisms —
**(a) wire geometry** (unequal segment lengths across
regions of varying sink density) versus **(b)
buffering** (weaker drivers / fewer segments making
arrivals more sensitive to whatever wire variation
exists) — using correlation evidence between
clock-net segment geometry and per-sink arrival
deviations. Same for picorv32 as the control design
(grus-eda wins skew there: wcs delta −0.0079 ns).

The pipeline legs are **inherited wholesale** from
`jpeg-cts-probe`: same pinned inputs, same host
`grus-eda cts` argv (zero flag overrides), same
committed-recipe-modulo-paths TritonCTS Tcl pattern,
same identical OpenROAD STA analysis surface. The
new work is entirely downstream: per-leg clock-net
**geometry extraction** from the post-CTS DEFs and
four statistical analyses (Q1–Q4 below) computed
host-side in stdlib Python. **No production changes,
no CTS tuning, no retargeting experiments, no
detailed routing.**

## Spec-premise notes (verified at planning, 2026-12-21)

- **Post-CTS DEFs contain NO routed wires —
  "wire-segment length" is a geometric estimate,
  not routed geometry.** Verified on the committed
  `picorv32.cts.def`: clock nets are plain pin lists
  (`- clknet_0_clk ( clkbuf_2_3_0_clk A ) ... + USE
  CLOCK + NONDEFAULTRULE CTS_NDR_0 ;`) — `CTS_NDR_0`
  = non-default (unrouted) rule; no `+ ROUTED`, no
  `NEW` wire statements. Neither engine routes.
  "Per-level wire-segment length distributions
  computed from the post-CTS DEF geometry" therefore
  means: **pin-position geometry** — for each clock
  net, the driver pin point and every load pin point
  resolved from DEF instance placements + LEF pin
  shapes, yielding star wirelength / HPWL / per-edge
  Manhattan lengths. This is a *proxy* for the wire
  the eventual router will build; it is identical-
  methodology on both engines, which is what the
  geometry-vs-buffering comparison requires. The
  spec's "(or estimated wire RC)" alternative is
  satisfied analytically: `set_wire_rc -layer met2`
  makes estimated wire RC proportional to length, so
  slope-per-µm ≡ slope-per-RC up to a constant
  (recorded in `methods`).
- **Exact pin positions are already available in
  committed probe code — no new LEF/DEF parser
  needed.** `tests/designs/route_quality_census.py`
  provides `parse_placed_components` (inst →
  master/x/y/orient), `parse_def_pins` (top-level
  pins), `parse_lef_macros` (LEF pin rects),
  `cell_pin_point` (exact pin point: LEF PORT
  mean-rect-center offset + DEF orient transform —
  mirrors `design_db.rs::pin_pos_dbu`, the router's
  own convention), `pin_point_ctx`, `hpwl_for_net`;
  `tests/designs/antenna_decompose.py::parse_def`
  provides per-net `component_pins`/`io_pins`. All
  are importable libraries already shared by
  sibling probes (`met1_underuse_census.py`,
  `route_quality_census` consumers); this probe
  imports, never modifies.
- **`cts_probe_census.json` is a four-way
  determinism oracle.** Its `drift` block records
  `fresh_def_sha256` for all four post-CTS DEFs
  produced 2026-12-21 on these exact inputs:
  jpeg ours `f441b222…`, jpeg ref `7ef405eb…`
  (also in `flow_probe_census.json`
  `chains.ref.cts_generation.out_def.sha256`),
  picorv32 ours `afe5f8ca…`, picorv32 ref
  `59556c0c…` (== committed `picorv32.cts.def`).
  This probe's regenerated DEFs are sha256-compared
  against all four — `determinism` block,
  `reference_measured` (warning on diff, never a
  silent substitute). The same census's
  `arrival_stats`/`arrival_per_level`/`level_loads`/
  `buffer_mix`/`engine_mix` are the
  **surface-identity oracle**: our analysis legs must
  reproduce them field-for-field (same DEF bytes +
  same STA surface + same metric stages).
- **The analysis Tcl is a shell heredoc, not a
  committed file.** In `cts_probe.sh`,
  `write_analysis_tcl` generates one template per
  leg differing only in `/work/` path tokens. This
  probe carries its own heredoc — the sibling
  template **verbatim through `check_placement`**
  plus one added degradable stage
  (`node_arrivals`, see `analysis.md`). The
  propagation-ordering constraint is inherited
  verbatim and load-bearing: `set_propagated_clock`
  BEFORE `estimate_parasitics -placement` (measured:
  unpropagated estimation under-annotates clock
  nets by ~0.28 ns on jpeg ref).
- **Two committed Tcl scripts, one per design** —
  `cts_variance_probe_ref.tcl` /
  `cts_variance_probe_ref_picorv32.tcl`,
  verbatim-inheriting `cts_probe_ref{,_picorv32}.tcl`
  bodies with output paths re-pointed to
  `runs/cts-variance-probe/<d>/ref/` (acceptance:
  "reuse or verbatim-inherit the existing committed
  recipes"). The in-CTS report surface they emit
  (skew scalars, census, DEF scalars) is kept —
  free drift evidence.
- **Expect `first_blocking_class:
  placement_illegal` again.** The sibling run's
  final class was `placement_illegal` on the ref
  legs only (TritonCTS-inserted cells vs
  `check_placement`), with all metrics still
  recorded. Same inputs + same Tcl ⇒ same
  expectation; it is evidence, not a gate, and the
  taxonomy/order is inherited unchanged plus one
  new class (`def_geometry`).
- **Sink-arrival surface needs nothing new.** The
  sibling already dumps every register clock pin's
  `arrival_max_rise` + DEF-canonical net name
  (`sink_arrivals.tsv`, pin→net via db
  `findInst`+MTerm-match+ITerm `getNet` —
  `PIN_DB_HIT`/`PIN_DB_MISS` counters, zero misses
  measured) and every `clk*` instance's
  master/in/out nets/fanouts (`clk_cells.tsv`).
  Q1–Q4 consume these plus the new geometry
  extraction; the only new capture is
  `node_pins.tsv` (clock-cell pin arrivals, for
  per-level node-arrival evidence in Q3 —
  degradable).
- **Runtime is seconds-scale per leg; geometry
  parse is the new host cost.** Four DEF parses
  (~1.5–14 MB each) + one LEF macro parse + pin
  resolution over ~5k clock-pin lookups per leg —
  expected tens of seconds total, measured not
  assumed. **No harness-imposed timeout
  anywhere.**
- Container image `ghcr.io/librelane/librelane:
  3.0.16`, same docker/colima re-exec pattern;
  `tests/designs/jpeg/runs/` is gitignored. All
  outputs under `runs/cts-variance-probe/` —
  post-CTS DEFs, TSVs, geometry JSONs never
  committed.

## Verified starting facts (planning-stage inspection)

- jpeg census (`cts_probe_census.json`, committed):
  ours arrival `{count 4375, mean 1.020986,
  stdev 0.016689, spread 0.071154}` vs ref `{mean
  1.239400, stdev 0.009138, spread 0.056389}`;
  `wcs_setup` delta ours−ref `+0.115974`; engine mix
  ours 19×`clkbuf_16`+609×`clkbuf_8` tree / 0 dummies
  vs ref 513×`clkbuf_16`+94×`clkbuf_8` tree / 433
  dummies; `level_loads` ours buffers at BFS levels
  0–4 (fanout 8–9) sinks at level 5, ref buffers
  0–6 sinks+dummies at level 7.
- picorv32 (control): ours `{count 1597, mean
  0.751731, stdev 0.010009, spread 0.042222}` vs ref
  `{mean 0.780073, stdev 0.006687, spread 0.036209}`;
  `wcs_setup` delta `−0.007852` (ours wins skew);
  ours 230 tree buffers (levels 0–3, fanout 8–9) +
  6 dummies, ref 197 tree + 56 dummies (levels 0–3).
- `arrival_per_level` has exactly ONE row per leg on
  all four legs — every sink's driving buffer sits at
  the max buffer BFS level. The Q3 decomposition
  requires this uniformity; it is verified
  programmatically per leg (`depth_nonuniform`
  degrade path, `statistics.md`).
- `grus-eda cts` CLI and `CtsReport` surface are
  unchanged since the sibling probe (same worktree
  family, v0.18.26); zero flag overrides remain the
  configuration under test.
- Both design clocks are `core_clk`; `set_wire_rc
  -layer met2` and `set_propagated_clock [get_clocks
  core_clk]` are identical tokens on all four legs.
- sky130 PDK trio stamped (no committed hash oracle —
  same as every sibling); OpenRCX rules file not an
  input (no `extract_parasitics`).

## Phase flow

`cts_variance_probe.sh` phases (large outputs under
gitignored `tests/designs/jpeg/runs/cts-variance-probe/`):

1. `artifacts` (host) — identical pin set to the
   sibling plus `cts_probe_census.json` as a
   `committed_oracle` input; verdict
   `ok|missing|mismatch`; **no regeneration, ever**.
2. `ours` (host) — `cargo build --release -p
   grus-eda` once, then one `grus-eda cts` per
   design on the pinned placed DEF + plain `.sdc`,
   zero flag overrides; outputs to this probe's
   `runs/cts-variance-probe/<d>/ours/`.
3. `ref` (container, own re-exec) — the two
   committed `cts_variance_probe_ref*.tcl` scripts
   verbatim; TritonCTS + `repair_clock_nets` +
   `set_wire_rc met2` + `estimate_parasitics
   -placement` + report surface + census +
   `write_def`.
4. `analyze` (container, own re-exec) — staged
   byte-copies of the four post-CTS DEFs, one
   generated `analyze.tcl` per leg (sibling
   template + `node_arrivals` stage), one clean
   `openroad` process per leg.
5. `geometry` (host) — per-leg DEF/LEF geometry
   extraction → `geometry/<d>.<e>.json`
   (degrade-never-fail per leg).
6. `compare`/`census` (host) — statistics +
   projection → `compare/comparison.json` and the
   committed `cts_variance_probe_census.json`.

**Explicitly not run** (must appear in `not_run`):
production Rust / `Cargo.*` changes, CTS algorithm
or parameter tuning, retargeting or ablation
experiments, modification of any existing
harness/census/golden (the jpeg flow probe, the
jpeg CTS probe, picorv32 probes, gf180 probes —
including `cts_probe.sh`, `emit_cts_probe.py`,
`cts_probe_ref*.tcl`, `cts_probe_census.json` —
unmodified), reference-artifact regeneration,
detailed routing of any kind, hold-time repair,
timing-driven steps, multi-corner,
aes/ibex/latchscale, other PDKs, OpenSTA, PDK data
or large artifacts committed, committed post-CTS
DEFs or SPEFs, input mutation, extra CLI flags
beyond the spec surface, any other probe's census
subcommand, any harness-imposed timeout.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Wire-segment geometry per engine: distribution (mean, stdev, percentiles) of clock-net segment wirelengths per tree level, from post-CTS DEF geometry — is the wire variation itself larger in the grus-eda tree? | `designs.<d>.legs.<e>.wire_segments.per_level[]` — per-level {nets, star_um, hpwl_um, edge_um} distribution stats (same stat convention as `arrival_stats`); `methods.wire_segment` documents the estimate |
| Q2 | Slope evidence: per-leaf-segment correlation between segment wirelength (or estimated wire RC) and arrival-time deviation of the sinks behind it — steeper slope for grus-eda at comparable wire variation ⇒ buffering; comparable slopes + larger wire variation ⇒ geometry | `designs.<d>.legs.<e>.slope_evidence` — pin-level OLS slope + Pearson/Spearman over all sinks, leaf-net-level slope over leaf nets, plus wire-variation context stats; interpretation in the results shard |
| Q3 | Level-by-level variance decomposition: how much of each engine's total arrival variance is attributable to each tree level | `designs.<d>.legs.<e>.variance_decomposition` — nested-ANOVA sums of squares (exact telescoping), per-level between-group shares + within-leaf share, method string; `node_arrival_per_level` supporting stats when `node_pins.tsv` resolves |
| Q4 | Does the balance pass leave systematic structure — are residuals random or spatially/structurally clustered? | `designs.<d>.legs.<e>.residual_structure` — leaf-demeaned residual spatial test (grid between-cell share + seeded permutation p + nearest-neighbor correlation), leaf-mean spatial test, structural breakdowns (leaf-driver master, fanout) |
| Q5 | Control: same measurements on picorv32 — does the wire-geometry/slope relationship invert? | identical blocks under `designs.picorv32` + `cross_design` summary (slope/wire-var ratios, decomposition profiles, `verdict_hint`) |

## Files

- `tests/designs/jpeg/cts_variance_probe.sh` —
  committed phase harness (`all|artifacts|ours|
  ref|analyze|geometry|compare|comparison|census`),
  structure copied from `cts_probe.sh` incl. the
  docker/colima re-exec guard and the extended
  `write_analysis_tcl` heredoc
- `tests/designs/jpeg/emit_cts_variance_probe.py` —
  stdlib-only emitter: path/input/verdict machinery
  (ported from `emit_cts_probe.py`), host
  `grus-eda cts` stage runners (local variants —
  sibling's are bound to its run dir), container-
  capture parsers, geometry extraction driver,
  Q1–Q4 statistics, comparison + census emission.
  Reuses by import the verified-pure helper surface
  of `emit_cts_probe.py` / `emit_flow_probe.py` /
  gf180 `emit_*_probe` modules and the
  `tests/designs/` DEF-geometry libraries — never
  modifies them
- `tests/designs/jpeg/cts_variance_probe_ref.tcl` —
  jpeg TritonCTS, verbatim-inherited recipe, run
  verbatim
- `tests/designs/jpeg/cts_variance_probe_ref_picorv32.tcl`
  — picorv32 TritonCTS, same
- `tests/designs/jpeg/cts_variance_probe_census.json`
  — committed compact census (written by `emit
  census` after a real run)
- `docs/results/2026-12.md` — one dated entry in the
  established format (all measured values incl.
  divergent/unexpected, with root cause — they are
  the deliverable)
- `docs/results.md` — month entry count +
  latest-entry list update (established
  convention, same commit as the shard entry)
- `kurena/tasks/jpeg-cts-variance-probe/design/` —
  these documents
