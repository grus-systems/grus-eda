# jpeg-flow-probe — Chains

Two chains, identical tail discipline, copied from the
picorv32 probe's argv/Tcl surface with jpeg names and the
derived-SDC substitution. Every stage record carries
`{argv, exit_code, runtime_ms|runtime_s, logs, inputs,
outputs, metrics, completed, first_error, warnings}`;
composition is proven by sha256 links, not by trust.
Internal stage names match picorv32: the host `route`
invocation is recorded as stage `guide`.

## chain-ours — grus-eda host stages + OpenROAD DP/GR/DRT

### `place` (host, `emit chain-pre`)

```
grus-eda place --tlef <nom.tlef> --lef <cell lef> \
  --def tests/designs/jpeg/jpeg.floorplan.def \
  --out-def runs/flow-probe/chain-ours/place/jpeg.place.def
  --target-density 0.6
```

- `--target-density 0.6` — jpeg's `config.yaml
  PL_TARGET_DENSITY` and `generate_ref.sh`'s
  `global_placement -density 0.6`; explicit so the argv
  record is self-describing (CLI default agrees).
- stdout/stderr captured to `place.{stdout,stderr}.log`;
  metrics via `parse_place_metrics(stdout)` +
  `RE_LEF_SKIP` on stderr + `probe_warnings`.
- Completion = exit 0 + not timed out + `jpeg.place.def`
  present + `final_hpwl_dbu` parsed + write `parse_status`
  ok/partial. **Non-convergence does not block:**
  `converged`/`iterations`/`final_overflow` are recorded
  measurements (jpeg is the convergence-sensitive design —
  `test_jpeg_place_and_legalize` shows the shipped regime
  converges <300 iters at 0.60 on this floorplan; the
  probe measures what the CLI actually does).
- Record: `chain-ours/place/place.json` (+ `place.def`,
  logs).

### `cts` (host, `emit chain-pre`, runs iff place completed)

```
GRUS_PHASE_TIMING=1 grus-eda cts \
  --tlef <nom.tlef> --lef <cell lef> --lib <tt_025C_1v80.lib> \
  --def runs/flow-probe/chain-ours/place/jpeg.place.def \
  --sdc runs/flow-probe/derived/jpeg.cts.sdc \
  --def-out runs/flow-probe/chain-ours/cts/jpeg.cts.def \
  --report runs/flow-probe/chain-ours/cts/jpeg.cts.report.json
```

- Zero flag overrides — sky130 buffer/clock defaults, same
  as picorv32's cts leg and `generate_cts_ours.sh`.
- SDC = the **derived propagated** file (`jpeg.sdc` +
  `set_propagated_clock [get_clocks core_clk]`), the jpeg
  analogue of committed `picorv32.cts.sdc`: every
  post-floorplan consumer (cts, route Tcl, chain_ref.tcl,
  both analyze legs) reads this one file.
- The `--def` is the measured place `out_def`; the
  place→cts sha256 link is recorded via `inputs[]` stamps.
- Metrics = `parse_cts_stdout` + `parse_report_json` +
  `parse_load_phases` (phase timings from
  `GRUS_PHASE_TIMING=1` stderr).
- Completion = exit 0 + `jpeg.cts.def` + `jpeg.cts.report.json`
  present + cts_line parse ok + report parse ok.
- Record: `chain-ours/cts/cts.json` (+ def, report, logs).

### `detailed_placement` leg (container `chain-ours-dp`,
three openroad processes)

`flow_probe.sh chain-ours-dp` re-execs into the pinned
container (host guard pattern identical to picorv32),
then runs `run_openroad` three times in `chain-ours/dp/`:

1. `openroad_dpl` — generated `dp_ours.tcl`
   (same body as picorv32): `read_lef`×2 (tlef+lef) +
   `read_def <post-CTS DEF>` → `DP_BEGIN` /
   `DRT-BEFORE detailed_placement` / `detailed_placement` /
   `DP_END` / `DRT-TIME detailed_placement_ms` →
   `write_def jpeg.cts.legalized.def` → caught
   `check_placement -verbose` inside `CHECK_BEGIN/END` +
   `CHECK_TCL_RC`/`CHECK_TCL_ERROR`. **No read_liberty,
   no read_sdc** — identical to picorv32's dp_ours.tcl.
2. `openroad_hpwl_ours` — `hpwl_ours.tcl`: identical
   getTermBBox HPWL recompute (generate_ref.sh step-8
   expression verbatim) on `chain-ours/place/jpeg.place.def`
   → `HPWL_DB_U`/`HPWL_SIGNAL_NETS` scalars.
3. `openroad_hpwl_ref` — `hpwl_ref.tcl`: same recompute
   on the pinned `jpeg.placed.def` — the integrity check
   whose `hpwl_dbu` must reproduce oracle
   `placed_hpwl_dbu` = 1,031,640,516 (dbu; UNITS 1000 →
   1,031,640.516 µm).

- Emitter `_parse_dp` turns the captures into `dp.json`
  (dpl exit/runtime, DP markers, check_placement verdict,
  `input_def` extracted from the generated Tcl's
  `read_def` line = the true cts→dp composition link,
  `legalized_def` stamp, `tcl` sha256) plus
  `hpwl_ours.json`/`hpwl_ref.json` sidecars
  (`hpwl_dbu`, `hpwl_um`, `signal_nets`, `parse_status`).
- dp completion = dpl exit 0 + `DP_END` marker +
  legalized DEF exists.
- Displacement census = the Placement Analysis block +
  DP markers parsed by `parse_placement_analysis` /
  `parse_displacement` — ours vs ref in
  `comparison.displacement` (Q3).

### `route` → recorded as stage `guide` (host `emit chain-post`)

`chain-post` first runs `_parse_dp` (dp.json + hpwl
sidecars), then `_run_route` iff dp completed:

```
grus-eda route --tlef <nom.tlef> --lef <cell lef> \
  --def runs/flow-probe/chain-ours/dp/jpeg.cts.legalized.def \
  --guide-out runs/flow-probe/chain-ours/route/jpeg.ours.guide
```

- Zero overrides: `GCellGrid::build` defaults (met1 0.30
  / met2–met5 0.20 adjustments, met1–met5 signal layers)
  — symmetric with the reference `global_route` constants
  by construction.
- Metrics = `parse_congestion_stdout`; completion =
  `probe_completed("route", rec)`; warnings via
  `probe_warnings`.
- Record: `chain-ours/route/route.json` (+ guide, logs).

## chain-ref — in-probe TritonCTS + OpenROAD DP/GR/DRT

Two openroad processes in `chain-ref/`, **one phase** —
the jpeg structural delta vs picorv32 (which `cp`'d a
committed `picorv32.cts.def`).

### Process 1 — `openroad_cts_ref` (committed Tcl, verbatim)

`flow_probe_cts_ref.tcl` (see `cts_ref.md`) runs on the
pinned `jpeg.placed.def` + `jpeg.sdc` and writes
`chain-ref/jpeg.cts.def` — directly under the staged
basename, so it doubles as the `chain_ref.tcl` `read_def`
input (no second copy needed; `chains.ref.cts_generation`
records script sha256 + input sha256s + output sha256).
Captures: `openroad_cts_ref.{command,exit,runtime_s,log}`
plus the script's own `cts_census.txt`/`cts_scalars.tcl`
file outputs and the stdout report surface. Failure →
`skipped.txt` for process 2 + `first_blocking_class:
tritoncts`.

### Process 2 — `openroad_drt` (generated `chain_ref.tcl`)

Same generated Tcl as picorv32's `write_chain_ref_tcl`,
jpeg paths, reading staged `chain-ref/jpeg.cts.def`:

1. Identical prelude: `read_liberty`/`read_lef`×2/
   `read_def`/`read_sdc <derived jpeg.cts.sdc>` +
   `set_routing_layers -signal met1-met5 -clock met3-met5`
   + `set_global_routing_layer_adjustment met1 0.30` +
   `met2-met5 0.20`.
2. DRT-SURFACE/FATAL/PROBE markers → caught
   `detailed_placement` inside `DP_BEGIN/END` (same
   census as ours) → `write_def jpeg.cts.legalized.def` →
   CHECK block.
3. `GR_BEFORE`/`GR_TIME` → `global_route -verbose
   -allow_congestion -guide_file jpeg.ref.guide
   -congestion_iterations 100`.
4. Identical DRT tail: `read_guides` is implicit (guide
   written by global_route in-process — picorv32's
   chain_ref.tcl routes the guide it just wrote; the
   `read_guides` command appears only on the ours leg) →
   `detailed_route -output_drc jpeg.drt.ref.drc.rpt
   -verbose 0` → `check_antennas -report_file
   jpeg.antenna.ref.rpt` → `write_def jpeg.drt.ref.def`,
   all inside `DRT-BEFORE`/`DRT-TIME …_ms` markers +
   `total_route_ms`.

- `skipped.txt` written for process 2 when
  `jpeg.cts.def` is absent — the phase still completes so
  the census classifies (`tritoncts`).
- HPWL/placed-def recomputes for the ref leg ride inside
  `chain_ref.tcl`'s own surface? **No** — picorv32's
  `hpwl_ref.tcl` already covers the pinned `jpeg.placed.def`
  (the pre-CTS reference placement) inside the
  chain-ours-dp leg; the ref chain's post-DP DEF HPWL is
  captured by `def_metrics_sky130` on the legalized/routed
  DEFs at compare time. Same as picorv32.

## Composition hash chain (recorded in `comparison.json`)

```
jpeg.floorplan.def ──sha256──> place --def
place out_def (jpeg.place.def) ──sha256──> cts --def
cts out_def (jpeg.cts.def) ──sha256──> dp_ours.tcl read_def
                               └──sha256──> LEGAL_DEF
                                   ──sha256──> route --def
                                   ──sha256──> staged
                                   route-ours/jpeg.cts.def
jpeg.placed.def ──sha256──> flow_probe_cts_ref.tcl read_def
                          ──sha256──> chain-ref/jpeg.cts.def
                          ──sha256──> chain_ref.tcl read_def
                          └──> DP -> jpeg.cts.legalized.def
analyze legs: staged byte-copies
  chain-ref/jpeg.drt.ref.def  -> analyze/ref/jpeg.routed.def
  route-ours/jpeg.drt.ours.def -> analyze/ours/jpeg.routed.def
  each with matches_source sha256 check
```

Every arrow is a measured sha256 in a stage record's
`inputs[]`/`outputs[]` or `_staged_input_info` —
a broken link is a census warning, not a silent pass.

## Measuring-stick decisions (recorded, symmetric)

| decision | ours | ref |
|---|---|---|
| placement density | `--target-density 0.6` | n/a (pinned placed.def) |
| CTS | grus-eda cts, zero flag overrides, derived propagated SDC | TritonCTS `clkbuf_16` root / `clkbuf_8 clkbuf_4 clkbuf_2` / `-wire_unit 20` + `repair_clock_nets`, plain `jpeg.sdc` (generate_cts_ref.sh recipe) |
| post-CTS legalization | one `detailed_placement` (dp_ours.tcl) | one `detailed_placement` (same body inside chain_ref.tcl) |
| global routing | grus-eda `route` implicit defaults met1 0.30 / met2–5 0.20 | `global_route` explicit same constants + `-congestion_iterations 100` |
| routing layers | `set_routing_layers -signal met1-met5 -clock met3-met5` in both DRT Tcls | identical |
| detailed routing | OpenROAD `detailed_route -output_drc -verbose 0` | identical command |
| antenna | `check_antennas -report_file` | identical |
| SDC (all post-floorplan stages) | derived `jpeg.cts.sdc` | same file |
