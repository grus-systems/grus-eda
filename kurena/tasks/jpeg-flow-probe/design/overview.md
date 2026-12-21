# jpeg-flow-probe — Overview

Measurement-only probe: does the grus-eda flow **compose**
end-to-end at 6× the picorv32 scale on sky130 jpeg
(61,569 DEF components — 46,548 logic + 15,021 physical —
46,568 signal nets, ~4,375 sequential cells / clock sinks,
die 1,015.99 × 1,026.71 µm)? The `pico-flow-integration-probe`
proved composition at 10,205 cells; nothing is proven beyond
that. jpeg is the interesting scaling step: 6× cells, a design
the placement penalty sweep showed is convergence-sensitive,
and a dominant detailed-routing stage whose runtime is a
first-class question. **Measurement only: no production
changes, no tuning, no claims beyond what the numbers say.**

The chain under test:

```
grus-eda place        jpeg.floorplan.def              (host)
  -> grus-eda cts     <that place DEF> + derived
                      propagated jpeg.cts.sdc         (host)
  -> detailed_placement  post-CTS DEF + displacement census +
                       legalized DEF                     (container)
  -> grus-eda route --guide-out   legalized DEF -> guide  (host)
  -> OpenROAD read_guides + detailed_route -output_drc
                       + check_antennas + write_def       (container)
```

against a pure-OpenROAD reference chain whose CTS leg is
**generated deterministically inside the probe** (jpeg has no
committed post-CTS DEF — see premise corrections):

```
flow_probe_cts_ref.tcl (committed, run verbatim)
  read jpeg.placed.def + jpeg.sdc
  -> clock_tree_synthesis -root_buf clkbuf_16
     -buf_list "clkbuf_8 clkbuf_4 clkbuf_2" -wire_unit 20
     + repair_clock_nets + report surface + write_def
  -> detailed_placement (same displacement census) +
     legalized DEF                                       (container)
  -> global_route -verbose -allow_congestion -guide_file
     -congestion_iterations 100                          (container)
  -> the identical detailed_route/check_antennas/write_def tail
```

Both routed DEFs are then scored on **one identical
analysis-only Tcl pair** (two clean openroad processes per
leg, differing only in DEF path): placement-estimate
parasitics surface → routed OpenRCX parasitics surface →
clock skew / WNS / TNS on both. Runtime is measured, never
bounded: no harness-imposed timeout may misclassify a
slow-running stage as a failure.

The structural template is the committed picorv32 probe
(`tests/designs/picorv32/flow_integration_probe.sh` +
`emit_flow_integration_probe.py` +
`flow_integration_probe_census.json`, kurena
`pico-flow-integration-probe`), itself modelled on the
gf180mcuD probe. This probe reuses that architecture and
capture discipline; it does not modify the picorv32 or
gf180mcu harnesses or censuses.

## Spec-premise corrections (verified at planning, 2026-12-20)

`goal.md` lists "committed jpeg artifacts: `jpeg.floorplan.def`,
`jpeg.placed.def` (OpenROAD reference placement), `jpeg.sdc`,
`generate_ref.sh`". **The two DEFs are not committed.**
`.gitignore` lines 54–55 ignore them; `git ls-files` confirms
they are untracked generated products (8.99 MB / 9.84 MB),
produced by `tests/designs/jpeg/generate_ref.sh` steps 3–4
(LibreLane ioplacement DEF → CORE instances UNPLACED →
`global_placement -density 0.6` + `detailed_placement`).
Kurena's `worktree_seed = ["tests/designs/"]` copies them
into task worktrees (this worktree has them; sha256_16
prefixes below match the `tests/designs/README.md` recorded
values). Resolution — same as the picorv32 probe: the
artifacts phase **hash-pins** the inputs, **missing inputs
are a hard failure**, and the probe **never regenerates
reference artifacts**. Prerequisites are documented in
`tests/designs/README.md` and the results entry.

Three further premise gaps, same section of the spec:

- **There is no committed `jpeg.cts.sdc`.** picorv32's
  probe used the committed `picorv32.cts.sdc` (= `picorv32.sdc`
  + `set_propagated_clock [get_clocks core_clk]`) for the CTS
  input and every post-CTS stage. jpeg's spec `Files` list
  commits no such file, so the probe **derives** it
  deterministically in the artifacts phase:
  `runs/flow-probe/derived/jpeg.cts.sdc` = `jpeg.sdc` bytes +
  `set_propagated_clock [get_clocks core_clk]`, sha256-recorded
  as a `derived` input group. The committed `jpeg.sdc`
  itself stays the hash-pinned input.
- **There is no committed reference CTS artifact for jpeg**
  (no `jpeg.cts.def`, no `jpeg.cts.reference.json` —
  `generate_cts_ref.sh` supports only gcd/picorv32 and
  requires a `<design>.cts.sdc` jpeg lacks). The spec already
  mandates in-probe generation; the design makes it exactly
  one committed Tcl script (`flow_probe_cts_ref.tcl`,
  `cts_ref.md`) mirroring `generate_cts_ref.sh` step A's
  recipe, and the parsed TritonCTS census replaces the
  committed-oracle role in `cts_comparison` (labelled
  `reference_measured`, never an oracle).
- **`jpeg.guide` IS committed** (12 MB, 487,999 lines,
  commit `b42afb0`, produced by `generate_guide_ref.sh` on
  `jpeg.placed.def` under the sky130 measuring stick) — but
  **no committed hash oracle records it** (unlike
  picorv32's `picorv32.drt.ours.reference.json`). It is
  pinned as stamped-only and censused descriptively as
  `committed_reference` — a pre-CTS, no-clock-tree design
  state, so the overlap numbers are context, not a gate.

## Verified starting facts (planning-stage inspection)

- jpeg netlist census (`jpeg.reference.json`, committed,
  sha256_16 `7755d82350ecb36c`): `instances` 61,569,
  `logic_instances` 46,548, `physical_instances` 15,021
  (14,283 `tapvpwrvgnd_1` + 738 `decap_3` — verified by
  master census of `jpeg.placed.def`), `signal_nets` 46,568,
  `special_nets` 2, `bterms_total` 49, `def_inst_pins`
  383,766, `placed_hpwl_dbu` 1,031,640,516 (the HPWL
  oracle), die `[0,0,1015990,1026710)` dbu, UNITS
  MICRONS 1000, `gcell_nx=ny=129` tile 6,900 dbu.
- Sequential cells in `jpeg.placed.def`: `dfxtp_2` ×4,309 +
  `dfrtp_2` ×64 + `dfstp_2` ×2 = **4,375 flops** — the
  expected clock-sink order of magnitude (vs picorv32's
  1,597; ~2.7× sinks at 6× cells).
- `grus-eda place` on `jpeg.floorplan.def` **converges
  under the current regime**: `test_jpeg_place_and_legalize`
  (`placement/legalize.rs`) asserts GP convergence <300
  iterations at target density 0.60 and legalized HPWL
  within 5 % of the reference on this exact floorplan DEF.
  The `place-penalty-regime` finding (jpeg never converges)
  applies to the *rejected fixed-penalty variant*, not the
  shipped `lambda_k` schedule — recorded so the place
  stage's `converged`/`final_overflow` fields are read as
  measurements, not assumed.
- **`--target-density 0.6`**, not picorv32's 0.55: jpeg's
  `config.yaml PL_TARGET_DENSITY` is 0.6 and
  `generate_ref.sh` step 4 runs `global_placement
  -density 0.6`; the grus-eda CLI default is also 0.60, but
  the flag is passed explicitly so the argv record is
  self-describing. Recorded as a decision.
- `jpeg.sdc`: `create_clock -name core_clk -period 5.0`,
  I/O delays 1.0 ns, input transition 0.15, load 0.05 —
  same shape as picorv32's; the analyze Tcl's
  `get_clocks core_clk` token carries over unchanged.
- Prior jpeg routing evidence is **grus-eda `drt`**, a
  different engine: `drt --def jpeg.placed.def --guide
  jpeg.guide` probe leg `route_ms` 33,125,481 (~9.2 h) and
  the real 8-iteration route ~30.5 h
  (`docs/results/2026-12.md` 2026-12-01 perf-drt-jpeg
  entries). **OpenROAD `detailed_route` has never been run
  on jpeg** — `jpeg.routed.spef` is a *placement-estimate*
  SPEF (`estimate_parasitics -spef_file`, generate_ref.sh
  step 5), not a routed extraction. picorv32's OpenROAD DRT
  was ~345 s/chain at 10k cells; jpeg's is unmeasured and
  expected to dominate wall time — possibly hours per leg.
- `PROBE_TIMEOUT_S = 900` in the picorv32 emitter bounds
  only the host grus-eda stages; container `run_openroad`
  and the docker re-exec are already unbounded. The spec
  requires *no* harness-imposed timeout anywhere: the jpeg
  emitter drops the subprocess timeout entirely
  (`timed_out` stays in stage records, always `false`, for
  schema parity) — runtime is measured, not bounded.
- Environment risk, recorded not fixed: colima runs
  `--memory 12 --cpu 8` (AGENTS.md); OpenROAD DRT and the
  OpenRCX `extract_parasitics` on a 61k-cell routed DEF are
  unmeasured at this scale. An OOM kill surfaces as a
  nonzero `.exit` (137) or a docker failure — classified
  `drt_run`/`container_handoff` with verbatim evidence,
  which is the deliverable, not a probe bug.
- PDK: sky130A at `$PDK_ROOT/sky130A`
  (`PDK_ROOT` default `~/.ciel`), files
  `libs.ref/sky130_fd_sc_hd/{lib/sky130_fd_sc_hd__tt_025C_1v80.lib,
  lef/sky130_fd_sc_hd.lef, techlef/sky130_fd_sc_hd__nom.tlef}`
  + stamped `libs.tech/openlane/rules.openrcx.sky130A.nom.calibre`.
  No committed oracle records sky130 file hashes — stamped
  (path/bytes/sha256), never oracle-matched (same resolution
  as the picorv32 probe).
- Container image `ghcr.io/librelane/librelane:3.0.16`,
  same docker/colima re-exec pattern; `tests/designs/jpeg/runs/`
  is already gitignored (`.gitignore`).
- sky130 measuring stick (identical to picorv32/generate_
  guide_ref.sh): `set_routing_layers -signal met1-met5
  -clock met3-met5`, `set_global_routing_layer_adjustment
  met1 0.30` + `met2-met5 0.20`, `global_route -verbose
  -allow_congestion -guide_file … -congestion_iterations
  100`, `detailed_route -output_drc … -verbose 0`,
  `check_antennas -report_file …`, `write_def`. grus-eda
  `route --guide-out` with no overrides uses
  `GCellGrid::build` defaults met1 0.30 / met2–met5 0.20 —
  symmetric by construction.
- The gf180/picorv32 lesson this probe is built around:
  raw post-CTS output can fail `detailed_route` outright;
  ORFS inserts `detailed_placement` after CTS. Both chains
  here get **exactly one** `detailed_placement` between CTS
  and routing; per-chain displacement is measured evidence.

## Phase flow

`flow_probe.sh` phases (large outputs under gitignored
`tests/designs/jpeg/runs/flow-probe/`):

1. `artifacts` (host) — hash-pin the inputs: 3 sky130 PDK
   files + RCX rules (stamped), committed `jpeg.sdc` +
   `jpeg.guide` (stamped; guide has no oracle), oracle
   `jpeg.reference.json`, gitignored `jpeg.floorplan.def` /
   `jpeg.placed.def` (content-checked vs the oracle), then
   **derive** `derived/jpeg.cts.sdc`. Missing or mismatched
   → recorded verdict; downstream phases refuse. **No
   regeneration, ever.**
2. `chain-ours` (host + one container leg) —
   `cargo build --release -p grus-eda`, then
   `emit chain-pre`: `place --target-density 0.6` on the
   floorplan DEF → `cts` (sky130 defaults, zero flag
   overrides) on *that* output with the derived propagated
   SDC; then the container leg `chain-ours-dp`:
   `detailed_placement` on the post-CTS DEF with
   displacement census + legalized DEF written, plus
   getTermBBox HPWL recomputes of the ours place DEF and
   the pinned placed DEF; then `emit chain-post`:
   `route --guide-out` on the *legalized* DEF. Stops at
   the first incomplete stage — but **non-convergence is
   not incompleteness**: a place stage that exits 0 with a
   DEF and parsed metrics completes even at high overflow;
   `converged`/`final_overflow` are recorded measurements.
   The dp leg is three openroad processes (`openroad_dpl`
   + two HPWL recomputes), matching picorv32.
3. `route-ours` (container) — one OpenROAD process:
   staged legalized DEF + `read_guides` the chain-ours
   guide + `detailed_route -output_drc` +
   `check_antennas -report_file` + `write_def`;
   DRT marker surface. **No timeout.**
4. `chain-ref` (container) — **two** openroad processes:
   `openroad_cts_ref` runs the committed
   `flow_probe_cts_ref.tcl` verbatim on the pinned
   `jpeg.placed.def` + `jpeg.sdc` → `jpeg.cts.def` +
   report surface + `cts_census.txt`/`cts_scalars.tcl`
   (the spec's "exactly one committed Tcl script" —
   `generate_cts_ref.sh` step A verbatim modulo paths);
   then `openroad_drt` runs the generated
   `chain_ref.tcl`: `detailed_placement` (same census,
   legalized DEF written) → `global_route` under the
   measuring-stick prelude → the identical
   `detailed_route`/`check_antennas`/`write_def` tail.
   A TritonCTS failure is a measured finding
   (`first_blocking_class: tritoncts`, leg ref), not a
   probe failure; the DRT process records `skipped.txt`
   when its input DEF is absent.
5. `analyze` (container) — both routed DEFs through one
   identical dual-process Tcl pair per leg (differing only
   in DEF path): placement-estimate parasitics → metrics +
   caught `check_placement`; then OpenRCX routed parasitics
   → same metrics + clock-cell/DEF census. Marker-bracketed.
6. `compare`/`census` (host) — degrade-not-fail parsing
   into `compare/comparison.json` and the committed
   `flow_probe_census.json`.

**Explicitly not run** (must appear in `not_run`):
production Rust / `Cargo.toml` / `Cargo.lock` changes,
algorithm or parameter tuning, modification of any
existing harness/census/golden (picorv32 and gf180 probes
included), reference-artifact regeneration (`generate_ref.sh`,
`generate_cts_ref.sh`, `generate_drt_ref.sh`,
`generate_guide_ref.sh`, `generate_guide_ours_spef.sh` are
never invoked), native grus-eda detailed routing, hold-time
repair, timing-driven anything, multi-corner, aes/ibex,
other PDKs or non-sky130 claims, OpenSTA, PDK data or large
artifacts committed, committed routed/post-CTS DEFs or
SPEFs, input mutation, extra CLI flags beyond the spec
surface, any other probe's census subcommand, any
harness-imposed timeout on a probe stage.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Does `grus-eda place` complete and converge on jpeg's floorplan; runtime scaling vs picorv32 (684 ms at 10k cells)? | `chains.ours.stages.place` record (argv, exit, wall ms, `parse_place_metrics`: converged, iterations, final_overflow, post-legal HPWL) + `comparison.hpwl` (ours getTermBBox recompute vs `jpeg.reference.json placed_hpwl_dbu` 1,031,640,516, ref-side recompute as integrity check) |
| Q2 | Does `grus-eda cts` accept the placement — sink count, buffer census, depth, runtime scaling? | `chains.ours.stages.{place,cts}` records + `composition_hashes` link (cts `--def` sha256 == place `out_def` sha256) + `cts_comparison` vs the in-probe TritonCTS census |
| Q3 | Is the post-CTS output still legalization-free at this scale (displacement census)? | `displacement.ours` (Placement Analysis block + DP markers from `chain-ours-dp`) vs `displacement.ref` (same block inside `chain-ref`) |
| Q4 | Does grus-eda guide generation complete; runtime/output size? | `chains.ours.stages.guide` record + `guides.{ours,ref}` censuses (parse_guide_file nets/boxes/layer histogram) + `guide_comparison` overlap |
| Q5 | Does OpenROAD `detailed_route` complete on both chains — exit, DRC, antenna, wirelength, runtime? | `routing.{ours,ref}` variant records — DRT markers verbatim, stage times, `drc_violations`, antenna verdicts, `wirelength_um`, `vias`, `signal_nets`, `runtime_s` |
| Q6 | On the identical analysis surface: routed skew/latency, WNS/TNS vs the reference chain? | `analysis.{ours,ref}` leg records (two parasitic surfaces each) + `comparison.metrics` deltas + `comparison.skew_shift` |
| Q7 | Does TritonCTS complete on the reference placement at all? | `chains.ref.cts_generation` record (script sha256, exit, runtime, log, output DEF sha256) + parsed census (`cts_census.txt`/`cts_scalars.tcl` + report surface: sinks, depth, buffers, skew, latency) — failure → `first_blocking_class: tritoncts` |
| Q8 | `first_blocking_class` — where, if anywhere, does either chain stop? | `first_blocking_class` + `blocking_evidence` + `blocking_leg` — ordered classifier per `census.md` |

## Files

- `tests/designs/jpeg/flow_probe.sh` —
  committed phase harness (`all|artifacts|chain-ours|
  chain-ours-dp|route-ours|chain-ref|analyze|
  compare|comparison|census`)
- `tests/designs/jpeg/emit_flow_probe.py` — path
  resolution, input pinning + SDC derivation,
  chain/routing/analysis/dp capture parsing,
  TritonCTS log parsing, comparison + census emission
  (stdlib-only; pure parsers imported from the committed
  gf180mcu emit modules and path-independent helpers from
  the committed picorv32 `emit_flow_integration_probe.py`,
  never modified)
- `tests/designs/jpeg/flow_probe_cts_ref.tcl` — the one
  committed Tcl script for deterministic TritonCTS
  generation on `jpeg.placed.def` (run verbatim, no
  hand-edits)
- `tests/designs/jpeg/flow_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `docs/results/2026-12.md` — one dated verification entry
  in the established format (failed/divergent legs logged
  with root cause — they are the deliverable)
- `docs/results.md` — month count + one index line under
  the dated entries
- `docs/benchmarks.md` — jpeg flow-composition runtimes
  **only if actually captured** by this probe's captures,
  in the established format
- `tests/designs/README.md` — jpeg section: the probe
  scripts + census + Tcl, the regeneration prerequisites,
  and the scope sentence
- `kurena/tasks/jpeg-flow-probe/design/` — these documents
