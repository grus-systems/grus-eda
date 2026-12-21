# jpeg-cts-probe — Overview

Measurement-only probe: **where does the jpeg routed-skew
regression come from?** The merged `jpeg-flow-probe` census
(committed `tests/designs/jpeg/flow_probe_census.json`) showed
routed worst skew 0.182 ns (grus-eda chain) vs 0.112 ns
(reference chain) — the first scale at which grus-eda CTS loses
the skew comparison (picorv32 was the reverse). But that
comparison was **confounded**: the two trees were built on
*different* placements (grus-eda `place` output vs committed
`jpeg.placed.def`), and the census's own skew-shift
decomposition showed the gap already exists on the
placement-parasitics surface (0.075 vs −0.049 ns). This probe
removes the confound: **both CTS engines run on the identical
committed input placement DEF, per design**, and both post-CTS
DEFs are scored on the identical OpenROAD STA surface.

Two designs, four engine legs:

```
jpeg:      jpeg.placed.def + jpeg.sdc
             -> grus-eda cts            (host, zero flag overrides)
             -> TritonCTS               (pinned container,
                                          committed cts_probe_ref.tcl)
picorv32:  picorv32.placed.def + picorv32.sdc   (control point —
             grus-eda was previously winning here)
             -> grus-eda cts            (host)
             -> TritonCTS               (pinned container,
                                          committed cts_probe_ref_picorv32.tcl)

then, per design per engine: the post-CTS DEF ->
  ONE identical analysis Tcl in the pinned container:
  estimate_parasitics -placement -> propagated clock ->
  report_clock_skew/-worst_clock_skew setup+hold ->
  per-register-clock-pin arrival dump -> WNS/TNS ->
  check_placement -> clock-cell census
```

**Measurement only: no production changes, no CTS tuning, no
retargeting experiments, no detailed routing** — placement
parasitics only, post-CTS STA is seconds-scale.

The structural template is the committed jpeg flow probe
(`tests/designs/jpeg/flow_probe.sh` + `emit_flow_probe.py` +
`flow_probe_census.json`) and, for the two-engine same-surface
pattern, the gf180 `cts_quality_probe` and picorv32
`flow_ablation_probe` chain-cts-iso leg. This probe reuses that
architecture and capture discipline; it does not modify any
existing harness or census.

## Spec-premise notes (verified at planning, 2026-12-21)

- **"Committed input placement DEF" is the hash-pinned
  generated artifact, not a git-tracked file.** Both
  `jpeg.placed.def` (9,842,843 B, sha256
  `290ff163998697aa6974e92cbab6c9a597cbd390b63ebba19a21d9d250717dae`)
  and `picorv32.placed.def` (1,738,906 B, sha256
  `538df08e67d287c8…` — full hash in the committed
  `flow_ablation_probe_census.json` `inputs.files[]`, group
  `cts_input`) are gitignored (`.gitignore` lines 19, 55),
  seeded into worktrees by `worktree_seed`, and recorded with
  sha256 oracles in committed sibling censuses. Same
  correction every sibling probe recorded: **hash-pin, hard
  fail on missing/mismatch, never regenerate**
  (`generate_ref.sh` is never invoked). The spec's "if present,
  otherwise the documented picorv32 reference placement"
  resolves to: `picorv32.placed.def` **is present** — it is
  the documented reference placement (`generate_ref.sh`
  step 4 `global_placement -density 0.65` +
  `detailed_placement`); absence is an `artifact_acquisition`
  block, not a fallback.
- **Plain `<design>.sdc` is the SDC for every leg — both
  engines, all four analysis processes.** This is the
  strictest reading of "identical input" and matches the
  reference recipe (`generate_cts_ref.sh` step A and
  `flow_probe_cts_ref.tcl` both `read_sdc` the plain `.sdc`;
  the propagated variant was only ever a *post-CTS consumer*
  constraint). Verified safe for ours: `run_cts`'s
  `clock_roots` and `clock_pin_delays` never read the
  `propagated` flag (`crates/grus-eda-core/src/cts/tree.rs`,
  `delay.rs` — the delay walk seeds `source_latency_ns +
  edge_offset` directly), so `<d>.cts.sdc` vs `<d>.sdc` cannot
  change tree construction; the analysis Tcl issues
  `set_propagated_clock [get_clocks core_clk]` explicitly
  before the report surface, reproducing the propagated state
  the in-CTS processes had. **Built-in falsification check**:
  the fresh picorv32 ours DEF is sha256-compared against the
  stale `picorv32.cts.ours.def` (generated under
  `picorv32.cts.sdc` by `generate_cts_ours.sh`) — a diff
  would disprove the insensitivity claim and is recorded as
  a finding either way (see `engines.md`).
- **Which SDC each leg consumed (census-verified).** The
  committed `cts_probe_census.json` `inputs.files[]`
  records exactly two SDC inputs, both group `committed`:
  `jpeg.sdc` (sha256 `7e968b71c0542163…`, oracle-matched
  vs `flow_probe_census.json`) and `picorv32.sdc` (sha256
  `9aec84e01c4fecbf…`, authoring-time pin — harness.md).
  Every leg — both engines, both designs, CTS generation
  and all four analysis processes — consumed the plain
  `<design>.sdc`; no `.cts.sdc` variant is an input of
  this probe. The two `.cts.sdc` names mean different
  things and neither is consumed here:
  `jpeg.cts.sdc` exists only as the *flow* probe's
  gitignored derived run artifact
  (`runs/flow-probe/derived/jpeg.cts.sdc`, written by
  `emit_flow_probe.py::_derive_cts_sdc` = `jpeg.sdc` +
  `set_propagated_clock`, never committed, never created
  by this probe); `picorv32.cts.sdc` is a committed file
  (`tests/designs/picorv32/`, sha256 `8cec2422f81224fb…`)
  consumed by picorv32's own probes
  (`flow_ablation`/`flow_integration`/`placement`) and by
  `generate_cts_ours.sh`. Any text claiming a `.cts.sdc`
  leg input for this probe is wrong — the results
  shard's Inputs paragraph carried exactly that error
  and is corrected in the review pass (steps.md).
- **Two committed Tcl scripts, not one.** Acceptance requires
  "exactly one committed Tcl script per design". The spec's
  Files list names `cts_probe_ref.tcl` "or equivalent
  committed Tcl" — the second per-design script
  (`cts_probe_ref_picorv32.tcl`) is that equivalent, kept
  beside the first under `tests/designs/jpeg/` so the whole
  probe is self-contained in one directory (it reads
  `/work/tests/designs/picorv32/*` inputs read-only and
  writes only under `runs/cts-probe/`).
- **No committed jpeg post-CTS DEF exists** — same as the
  flow probe; the jpeg ref leg is generated in-probe. But
  unlike the flow probe, a **hash-level drift oracle does
  exist**: `flow_probe_census.json` `chains.ref.
  cts_generation.out_def.sha256` =
  `7ef405eb6ec750363ec7fafa0bc99e74af263d47b38d9a6f1388595ea94fb111`
  recorded the in-probe TritonCTS DEF on the *same*
  `jpeg.placed.def` + `jpeg.sdc` inputs. Our fresh ref DEF's
  sha256 is compared against it (the file itself is not
  committed). For picorv32 the stronger check exists: the
  actual `picorv32.cts.def` file is present in worktrees and
  its sha256 is recorded in two committed censuses
  (`59556c0c7a4da5e4…`).
- **`picorv32.cts.ours.{def,report.json}` are stale
  artifacts, never oracles.** They were generated
  2026-11-23 by `generate_cts_ours.sh`, *before*
  `repair_clock_levels` (e5-cts-level-repair, measured
  2026-12-02: 6 dummy loads on picorv32) and before later
  CTS work. Current `grus-eda cts` may legitimately emit a
  different DEF. They are stamped and drift-compared as
  informational context only.
- **The analysis surface is single-parasitic** —
  `estimate_parasitics -placement` only, no
  `extract_parasitics`, no SPEF, no second surface. The
  flow probe's two-process split existed because one process
  evaluating *both* surfaces segfaults inside OpenSTA; with
  one surface per process that failure mode does not apply
  (the gf180 cts-quality probe ran this exact metric set in
  one process cleanly).
- **Sink-arrival distribution needs data the existing
  scripts don't emit.** The committed recipes track only
  lat min/max. The analysis Tcl therefore also dumps
  (a) every register clock pin's `arrival_max_rise` + net
  name to `sink_arrivals.tsv`, and (b) every `clk*`-named
  instance's master + in/out nets + fanout to
  `clk_cells.tsv`; `emit_cts_probe.py` reconstructs tree
  levels by BFS and computes all distribution statistics.
  Verified: both placed DEFs contain **zero** `clk*`
  instances in COMPONENTS, so the `clk` name prefix
  identifies CTS-inserted cells for both engines
  (ours `clkbuf_*`/`clkdmy_*`, TritonCTS `clkbuf_*`/
  `clkload*`).
- **Runtime is seconds-scale.** jpeg ours cts measured
  812 ms in the flow probe (on a *different* input DEF);
  TritonCTS jpeg 8.5 s; analysis legs 4–18 s each on jpeg.
  Total probe wall time is dominated by one
  `cargo build --release`. **No harness-imposed timeout
  anywhere** — runtime is measured, not bounded (spec +
  sibling precedent).
- Container image `ghcr.io/librelane/librelane:3.0.16`,
  same docker/colima re-exec pattern;
  `tests/designs/jpeg/runs/` is gitignored. Post-CTS DEFs
  (~1.5–14 MB each ×4) and all TSVs stay under
  `runs/cts-probe/` — never committed.

## Verified starting facts (planning-stage inspection)

- jpeg census (`jpeg.reference.json`, committed, sha256_16
  `7755d82350ecb36c`): 61,569 DEF components, 46,568 signal
  nets, die `[0,0,1015990,1026710)` dbu, UNITS MICRONS 1000.
  Sequential cells in `jpeg.placed.def`: 4,309 `dfxtp_2` +
  64 `dfrtp_2` + 2 `dfstp_2` = **4,375 clock sinks**
  (flow-probe `sink_pins` confirmed 4,375).
- picorv32 (`picorv32.reference.json` +
  `picorv32.cts.reference.json`, committed): placed DEF
  10,205 instances / 6,811 signal nets; **1,597 sinks**;
  TritonCTS ref: 253 inserted (197 tree + 56 dummy), depth
  4, skew −0.034165 ns, latency 0.757265–0.793474 ns.
- The confounded numbers this probe re-measures cleanly
  (flow census, different placements — context only):
  jpeg ours-placement-surface skew +0.0748 ns / lat
  0.9918–1.0818 ns vs jpeg ref-placement-surface skew
  −0.0486 ns / lat 1.2135–1.2711 ns; routed skew 0.182 vs
  0.112 ns.
- TritonCTS jpeg buffer mix (flow census): 513× `clkbuf_16`
  + 94× `clkbuf_8` tree buffers + ~433 dummy loads across
  12 masters (`clkinv_*`, `bufinv_16`, `inv_*`, `clkbuf_4/8`)
  vs grus-eda's 16× `clkbuf_16` + 612× `clkbuf_8`, **zero
  dummies** on that run. picorv32 ref: 129× `clkbuf_16` +
  68× `clkbuf_8` + 56 dummies.
- `grus-eda cts` internals relevant to Q3: depth-balanced
  by construction; `balance_clock_trees` retarget pass
  (≤6 passes, early exit at 25 ps spread, skipped <10 ps;
  one strength step toward `root_buf`, i.e. `clkbuf_8 →
  clkbuf_16`); `repair_clock_levels` dummy pass (≤6 passes,
  skipped <15 ps spread). **`CtsReport` emits no retarget
  count and no before/after spread** — spec Q3 is answered
  only to the extent existing fields allow: `tree_buffers`
  census (clkbuf_16 count beyond the single root ⇒
  retargets), `dummy_loads`, `tree_depth`, and the
  analysis-leg arrival spread. Recorded as
  `balance_evidence: report_fields_only` — no new
  instrumentation (spec constraint).
- `grus-eda cts` CLI (`Commands::Cts`,
  `crates/grus-eda/src/main.rs`): `--tlef --lef --lib --def
  --sdc --def-out --report` plus optional
  `--root-buf/--buf-list/--wire-layer/--max-loads/
  --dummy-cells`. **Zero flag overrides** — sky130
  `CtsConfig::default()` is the configuration under test
  (same argv shape as `generate_cts_ours.sh`).
- Both design clocks are `core_clk`
  (`create_clock -name core_clk -period 5.0/8.0
  [get_ports clk]`), so `set_propagated_clock [get_clocks
  core_clk]` and `set_wire_rc -layer met2` are identical
  tokens on all four legs — the analysis Tcl is literally
  identical modulo the `/work/` input-path tokens (DEF per
  leg, SDC per design).
- sky130 PDK files (stamped, no committed hash oracle —
  same as every sibling): `libs.ref/sky130_fd_sc_hd/{lib/
  sky130_fd_sc_hd__tt_025C_1v80.lib, lef/sky130_fd_sc_hd.lef,
  techlef/sky130_fd_sc_hd__nom.tlef}` under
  `$PDK_ROOT/sky130A` (default `~/.ciel`). The OpenRCX
  rules file is **not pinned** — no `extract_parasitics`
  runs in this probe.

## Phase flow

`cts_probe.sh` phases (large outputs under gitignored
`tests/designs/jpeg/runs/cts-probe/`):

1. `artifacts` (host) — hash-pin inputs for **both**
   designs: 3 sky130 PDK files (stamped), committed
   `jpeg.sdc`/`picorv32.sdc` (jpeg.sdc oracle-matched vs
   `flow_probe_census.json`; picorv32.sdc authoring-time
   sha256 pin), gitignored
   `jpeg.placed.def`/`picorv32.placed.def` (sha256-oracle
   vs the committed sibling censuses + DEF header
   content-check vs `jpeg.reference.json`/
   `picorv32.reference.json`), committed oracle JSONs
   presence-checked (`jpeg.reference.json`,
   `picorv32.reference.json`, `picorv32.cts.reference.json`,
   `flow_probe_census.json`,
   `flow_ablation_probe_census.json`), drift baselines
   stamped (`picorv32.cts.def`,
   `picorv32.cts.ours.{def,report.json}` — informational
   only). Missing/mismatch → verdict, downstream refuses.
   **No regeneration, ever.**
2. `ours` (host) — `cargo build --release -p grus-eda`
   once, then `emit_cts_probe.py ours`: two independent
   `grus-eda cts` invocations (jpeg, picorv32) on the
   pinned placed DEFs + plain `.sdc`, zero flag overrides.
   Per-design stage records; one design's failure never
   blocks the other. No timeout.
3. `ref` (container, own re-exec) — two independent
   `run_openroad` processes running the committed Tcl
   scripts **verbatim**: `cts_probe_ref.tcl` (jpeg) and
   `cts_probe_ref_picorv32.tcl` (picorv32) — the
   `generate_cts_ref.sh` step-A recipe modulo output paths
   (TritonCTS + `repair_clock_nets` + `set_wire_rc met2` +
   `estimate_parasitics -placement` + report surface +
   inserted-instance census + scalars + `write_def`). A
   TritonCTS failure is a measured finding
   (`first_blocking_class: tritoncts`), not a probe
   failure; the other design still runs.
4. `analyze` (container, own re-exec) — stage a
   hash-recorded byte-copy of each post-CTS DEF under
   `analyze/<design>/<engine>/<design>.cts.def`, generate
   **one** Tcl template instantiated per leg differing only
   in the `/work/` input-path tokens, run one clean
   `openroad -no_init -no_splash` process per leg
   (reference legs first within each design; all four
   independent — a failure skips only its own leg via
   `skipped.txt`).
5. `compare`/`census` (host) — degrade-not-fail parsing
   into `compare/comparison.json` and the committed
   `cts_probe_census.json`.

**Explicitly not run** (must appear in `not_run`):
production Rust / `Cargo.*` changes, CTS algorithm or
parameter tuning, retargeting or ablation experiments,
modification of any existing harness/census/golden (the
jpeg flow probe, picorv32 probes, gf180 probes included),
reference-artifact regeneration (`generate_ref.sh`,
`generate_cts_ref.sh`, `generate_cts_ours.sh`,
`generate_drt_ref.sh`, `generate_guide_ref.sh` and friends
are never invoked), detailed routing of any kind,
hold-time repair, timing-driven steps, multi-corner,
aes/ibex/latchscale, other PDKs, OpenSTA, PDK data or
large artifacts committed, committed post-CTS DEFs or
SPEFs, input mutation, extra CLI flags beyond the spec
surface (`--root-buf`/`--buf-list`/`--wire-layer`/
`--max-loads`/`--dummy-cells` all stay at defaults), any
other probe's census subcommand, any harness-imposed
timeout.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | On the identical input placement, grus-eda cts worst skew (setup/hold), latency min/max/spread vs TritonCTS on the same OpenROAD STA surface? | `designs.<d>.comparison.metrics` — ours−ref deltas on `wcs_setup/hold`, `lat_min/max/spread`, WNS/TNS, per design; full skew tables + scalars per leg in `analysis.<d>.<engine>` |
| Q2 | Sink-arrival distribution shape for our tree — spread, bimodality, per-level structure, die regions? | `analysis.<d>.<engine>.arrival_stats` — count/min/max/spread/mean/stdev/p50/p90/p99 over the per-pin `arrival_max_rise` dump; `per_level` table (BFS depth from root buffer); per-level arrival stats; spatial note via pin→instance→DEF-position join is *not* emitted (positions are in the DEF, not the TSV — recorded as a named residual if reviewers want it) |
| Q3 | Does `balance_clock_trees` measurably converge at jpeg scale? | `engines.<d>.ours.report` fields verbatim (`tree_buffers` clkbuf_16 count beyond root ⇒ retargets, `dummy_loads`, `tree_depth`) + `balance_evidence: report_fields_only` — retarget count/spread-before-after are **not emitted** by `CtsReport`; no new instrumentation (spec) |
| Q4 | Load imbalance — per-level fanout/load distribution of the grus-eda tree vs TritonCTS's ~400-dummy-load compensation? | `analysis.<d>.<engine>.level_loads` — per-level {buffers, sinks, dummies, fanout min/max/mean} reconstructed from `clk_cells.tsv` + `sink_arrivals.tsv`; dummy census by master |
| Q5 | Is the clkbuf_8-dominant mix a driver of the skew surface? | `comparison.engine_mix` — buffer-mix census next to the skew/latency deltas; **correlation only, no retargeting experiments** (spec non-goal) |
| Q6 | Does the answer flip between designs? | `cross_design` census block — jpeg vs picorv32 deltas side by side; interpreted in the results shard |

## Review corrections (2026-12-21, post-measurement)

The human review rejected the first pass on
documentation/pinning grounds only — **the measurement
itself was accepted and must not be re-run**. All
measured numbers in `cts_probe_census.json` and the
results shard stay unchanged; the corrections are:

1. **Inputs paragraph (medium).** The results shard's
   `**Inputs.**` paragraph claimed the picorv32 legs
   consumed `picorv32.cts.sdc` and that `jpeg.cts.sdc`
   was a derived probe product recorded with its
   sha256 — both false per the census `inputs.files[]`
   (see the spec-premise bullet above). Rewritten to
   state the per-leg SDC consumption and the true
   nature of both `.cts.sdc` names.
2. **`picorv32.sdc` pin (medium).** It was stamped-only
   (`expected_sha256`/`match` null in the census). Now
   pinned by an authoring-time sha256 constant in
   `emit_cts_probe.py` — the
   `emit_placement_probe.py::PINNED_SDC_SHA256` pattern
   for the same file (same committed value, git-
   verifiable, no extra census dependency).
   `artifacts` + `census` re-run refreshes the committed
   census entry; `expected_sha256` and `match` become
   non-null. No measurement leg re-runs.
3. **Topology level-count wording (low).** The results
   entry's "8 buffer levels" for jpeg ref is wrong:
   `level_loads` shows buffer levels 0–6 (7 levels,
   607 buffers) with sinks+dummies at level 7 —
   corrected to "7 buffer levels". `census.md` now
   spells out the two level conventions
   (`arrival_per_level` uses the *driving cell's* BFS
   level; `level_loads` sink rows use driver+1).
4. **Unused bindings (low).** `PROBE_TIMEOUT_S` and
   `reexec_block` in `emit_cts_probe.py` were bound but
   never referenced — removed together with the stale
   comment that claimed otherwise.

## Files

- `tests/designs/jpeg/cts_probe.sh` — committed phase
  harness (`all|artifacts|ours|ref|analyze|compare|
  comparison|census`), bash `set -euo pipefail`,
  docker/colima re-exec guard for the two container
  phases, `run_openroad`/`write_tcl`/
  `skip_unless_artifacts_ok` helpers, per-phase
  invalidators — structure copied from `flow_probe.sh`
- `tests/designs/jpeg/emit_cts_probe.py` — stdlib-only
  emitter: path resolution, `input_specs()`/
  `measure_inputs`/`content_check`/`artifacts_verdict`,
  host `grus-eda cts` stage runners, container-capture
  parsers, comparison + census emission, arrival/topology
  statistics. Reuses by import the same verified-pure
  helper surface as `emit_flow_probe.py` (gf180mcu
  `emit_*_probe` modules + path-independent picorv32
  helpers) — never modifies them
- `tests/designs/jpeg/cts_probe_ref.tcl` — the one
  committed Tcl script for jpeg TritonCTS (run verbatim;
  `generate_cts_ref.sh` step-A recipe modulo output paths)
- `tests/designs/jpeg/cts_probe_ref_picorv32.tcl` — the
  one committed Tcl script for picorv32 TritonCTS (same
  recipe, picorv32 paths — the spec's "or equivalent
  committed Tcl" for the second design)
- `tests/designs/jpeg/cts_probe_census.json` — committed
  compact census (written by `emit census` after a real
  run)
- `docs/results/2026-12.md` — one dated verification
  entry in the established format (divergent/unexpected
  values logged with root cause — they are the deliverable);
  the review pass corrects its `**Inputs.**` paragraph
  (per-leg SDC consumption + `.cts.sdc` truth) and the
  jpeg-ref level count, numbers unchanged
- `docs/results.md` — one index line under the dated
  entries (established convention for every measurement)
- `kurena/tasks/jpeg-cts-probe/design/` — these documents

**Deliberately not in the spec's `## Files` list** (same
precedent as `pdk-gf180-cts-quality-probe`):
`tests/designs/README.md` — the jpeg section's probe
roster stays untouched; flagged here so the reviewer can
decide whether a scope sentence belongs in a follow-up.
