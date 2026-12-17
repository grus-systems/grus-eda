# pdk-gf180-congestion-probe — Overview

Measurement-only probe: how far do the current `grus-eda congestion`
and `grus-eda route` pipelines get on the public gf180mcuD `gcd`
placement produced by the committed `pdk-gf180-placement-probe`
reference? This is the next bounded step after `pdk-gf180-scoping`,
`pdk-gf180-reader-probe`, `pdk-gf180-min-period-recheck`,
`pdk-sky130-assumption-inventory`, and `pdk-gf180-placement-probe`.

It is measurement only: **no production Rust changes, no PDK
abstraction, no gf180mcu/sg13g2/multi-PDK support claim, no
instrumentation to expose inner congestion vectors**. The sky130 E1
per-edge grid/usage comparison and the E4 guide measuring sticks
(box-weighted overlap ≥ 0.70, box count within 15%, OpenROAD
`read_guides` acceptance) are used as measuring sticks only — a miss
is a recorded finding, not a bug to fix here.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Can `runs/placement-probe/ref/gcd.ref.def` be reused with the committed placement-probe hash, or regenerated exactly once through `placement_probe.sh artifacts` + `ref` without rewriting any committed census? | `inputs.artifacts` — per-file match records, `direct_routing_input.decision` (`reused`/`regenerated`/`unavailable`), `placement_rerun` exits/runtimes |
| Q2 | Does OpenROAD `global_route` load that exact DEF in the pinned container and emit a guide plus queryable GCell usage/capacity data? | `reference` — command/exit/runtime/log/version, guide+usage-dump hashes, grid geometry, per-direction capacity/usage/overflow, wirelength, routed nets, parse statuses |
| Q3 | Does `grus-eda congestion --layer-adjust 0.3` load the same DEF and complete? | `grus_eda.congestion` — argv, exit, runtime, stdout/stderr logs, parsed grid/totals/overflow metrics, warnings, first error, build status |
| Q4 | Do the grids match exactly, and how do total capacity/demand/overflow compare? | `comparison.grid_comparison` + `comparison.aggregate_comparison` — per-field equal/mismatch/unavailable, signed integer gaps, signed/abs percent gaps, or classified impossibility |
| Q5 | Does `grus-eda route --layer-adjust 0.3` emit a guide on the same input? | `grus_eda.route` — argv, exit, runtime, parsed metrics, guide net/box counts, layer histogram, output hash, warnings, first error |
| Q6 | How does that guide compare with the OpenROAD guide? | `comparison.guide_comparison` — net-set deltas, box-count delta+percent, box-weighted and layer-aware overlap, per-net median/min share, nets <0.70, missing/extra nets, ≤10 worst nets |
| Q7 | Does OpenROAD `read_guides` accept each guide? | `readback.ref`/`readback.ours` + `comparison.readback_comparison` — exit/runtime/log/SPEF hash per leg, `GRT-0234`/`EST-0026`/other-error counts, `GRT-0008` informational |
| Q8 | First blocking compatibility class, if any. | `first_blocking_class` — pre-registered category or `none`, with basis |

## Verified starting facts (planning-stage inspection, 2026-12-17)

- The scoping census (`tests/designs/gf180mcu/census.json`) pins the
  PDK files and upstream run artifacts; the placement census
  (`tests/designs/gf180mcu/placement_probe_census.json`) pins the
  direct routing input: `runs/placement-probe/ref/gcd.ref.def`
  81,621 B sha256 `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e`.
  In this worktree `runs/probe/` holds the pinned scoping artifacts
  but `runs/placement-probe/` does **not** exist — the `artifacts`
  phase is expected to verdict `regenerated` on first run here and
  must go through `placement_probe.sh artifacts` + `ref` exactly once.
- PDK root is `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  (`PDK_ROOT` default `~/.ciel`); container path `/pdk/...` in
  `ghcr.io/librelane/librelane:3.0.16`. `tests/designs/gf180mcu/runs/`
  is gitignored; only census JSONs are committed.
- gf180mcuD tech LEF (`…__nom.tlef`) has exactly five `TYPE ROUTING`
  layers — `Metal1` H, `Metal2` V, `Metal3` H, `Metal4` V, `Metal5` H —
  and **no li1**. Layer names are capitalized (not sky130 `metN`).
  Pitches: 0.56 µm for Metal1–4, 0.9 µm for Metal5; `UNITS DISTANCE
  MICRONS 2000`.
- Consequence for layer-set parity (verified in source): grus-eda
  `GCellGrid::build` loops `layer_idx in 1..num_layers` — the
  "skip li1" index-0 skip lands on `Metal1` for gf180, so the
  congestion estimate covers **Metal2–Metal5 only**, matching
  `set_routing_layers -signal Metal2-Metal5`. `--layer-adjust 0.3`
  builds `layer_adjustments = [0.0, 0.3, 0.3, 0.3, 0.3]`; Metal1 is
  skipped anyway and Metal2–5 derate at 0.3 — the same uniform
  adjustment the spec mandates for OpenROAD (`GRT_ADJUSTMENT: 0.3`
  in the recorded LibreLane gf180mcuD config).
- Grid geometry is **not** assumed equal: grus-eda builds its grid
  from the DEF `GCELLGRID` statement when present (otherwise a
  default grid from `routing_layers[2].pitch_dbu` = Metal3 pitch),
  while the OpenROAD dump reports the route-time `dbGCellGrid`.
  The ioplacement DEF has no `GCELLGRID`; whether the placement-probe
  `write_def` output carries one is determined at run time. Grid
  comparison records exact equality/mismatch per field — a mismatch
  is a finding, not an error.
- grus-eda CLI surface (`crates/grus-eda/src/main.rs`):
  `CongestionArgs`/`RouteArgs` take `--tlef --lef --def` (required),
  `--layer-adjust <f32>`, optional `--gcell-tracks`, `--heatmap`
  (congestion), `--guide-out` (route, required). Both share
  `load_congestion_inputs`. Stdout contract to parse:
  `Congestion Estimation: design={}, grid={}x{}, tile_w={} dbu,
  tile_h={} dbu`; `Routing Resources: total_capacity={:.0},
  total_demand={:.0}, total_overflow={:.1}`; `Congestion Metrics:
  max_edge_overflow={:.1}, top_05pct_overflow={:.2},
  overflow_gcells={}/{}`; `Runtime: load={:.2}ms, estimation={:.2}ms`;
  route adds `Guide: nets={} boxes={} wrote {:?}`. **Grid origin is
  not printed** — ours origin fields record `unavailable`.
- The OpenROAD usage-dump method is committed sky130 practice
  (`tests/designs/aes/generate_ref.sh` step 7f): after
  `global_route`, query `dbGCellGrid` `getCapacity`/`getUsage` per
  layer, sum horizontal-direction layers into H edges and
  vertical-direction layers into V edges, emit `# origin_x_dbu`,
  `# origin_y_dbu`, `# tile_dbu` (square-tile check), `# nx`, `# ny`
  headers and `H|V x y usage capacity` rows only where `u > 0 ||
  c > 0`. Adapted here with `grt_layers {Metal2 Metal3 Metal4
  Metal5}`.
- Guide files: OpenROAD `global_route -guide_file` and grus-eda
  `write_guides` emit the same P-GR text format (`name` / `(` /
  `xlo ylo xhi yhi layer` / `)`), so OpenROAD `read_guides` accepts
  both — the sky130 `check_guide_readback.sh` / `generate_ref.sh`
  step-5d pattern (`read_liberty` + `read_lef`×2 + `read_def` +
  `set_wire_rc -layer <first V layer>` + `read_guides` +
  `estimate_parasitics -global_routing -spef_file`) is the readback
  template. For gf180 the wire-RC layer is `Metal2`.
- The E4 metric definitions to mirror in stdlib Python are the Rust
  test's (`crates/grus-eda-core/src/congestion/guide.rs`): strict
  interior overlap `a.xl < b.xh && b.xl < a.xh && a.yl < b.yh &&
  b.yl < a.yh`, box-weighted and layer-aware weighted shares over
  reference boxes, upper-median per-net share (`sorted[len//2]`),
  nets <0.70 counted over all reference nets.
- Known readback caveats to record, not fail on: `GRT-0008`
  (stale "does not allow parasitics estimation from the guides"
  warning — informational), `EST-0026` missing-route warnings,
  `GRT-0234` unknown-net errors for nets absent from the DEF.

## What runs vs what does not

**Runs** (see `harness.md`/`reference.md`/`comparison.md` for detail):

1. `artifacts` (host) — pin 6 inputs (3 PDK files + final SDC +
   ioplacement DEF + `gcd.ref.def`); on any miss/mismatch run
   `placement_probe.sh artifacts` then `placement_probe.sh ref`
   exactly once each, re-hash, record `reused`/`regenerated`/
   `mismatch`. Never `placement_probe.sh census`/`probe.sh census`.
2. `ref` (pinned container) — one OpenROAD process: read tlef+lef+
   `gcd.ref.def`, `set_routing_layers -signal Metal2-Metal5`,
   `set_global_routing_layer_adjustment Metal2-Metal5 0.3`,
   `global_route -verbose -allow_congestion -guide_file`, then the
   dbGCellGrid usage dump — all in one Tcl so the dump sees
   post-route state (sky130 step-7f method).
3. `probe` (host) — `cargo build --release -p grus-eda`, then two
   separate subprocesses: `grus-eda congestion … --layer-adjust 0.3
   --heatmap` and `grus-eda route … --layer-adjust 0.3 --guide-out`,
   no `--gcell-tracks`.
4. `readback` (pinned container) — two separate OpenROAD processes
   (`read_guides` + `estimate_parasitics -global_routing`) on the
   reference guide and the grus-eda guide.
5. `compare` (host) — parse usage dump + grus-eda stdout + both
   guides + readback logs; emit `runs/congestion-probe/compare/
   comparison.json` (grid/aggregate/guide/readback comparisons).
6. `census` (host) — `emit_congestion_probe.py census` writes the
   compact committed `congestion_probe_census.json`.

**Explicitly not run** (must appear in `not_run` and the results
entry): detailed routing, SPEF-based or placement/routed-RC STA,
antenna checks, DRC, CTS, power, IR-drop, multi-corner measurements,
picorv32 scaling, any production Rust/`Cargo.toml`/`Cargo.lock`
change, multi-PDK abstraction, PDK data or large artifacts
committed, any gf180mcu/sg13g2/multi-PDK support claim, OpenSTA
(GPL — not needed; command output only in any case), per-edge
congestion vectors or test-only production instrumentation (the
CLI exposes aggregates + guide only), `--gcell-tracks` overrides,
`-congestion_iterations` overrides, and substituting sky130 layer
names or a different adjustment.

## Files

- `tests/designs/gf180mcu/congestion_probe.sh` — committed phase
  harness (artifacts → ref → probe → readback → compare → census)
- `tests/designs/gf180mcu/emit_congestion_probe.py` — path
  resolution, artifact pinning, grus-eda probe execution/parsing,
  comparison computation, census emission (stdlib-only)
- `tests/designs/gf180mcu/congestion_probe_census.json` — committed
  compact census (written by the emitter after a real run)
- `tests/designs/gf180mcu/runs/congestion-probe/` — gitignored
  scratch Tcl/DEF-adjacent outputs/logs/guides/SPEFs/usage dumps/JSONs
- `tests/designs/README.md` — gf180mcu probe-inventory
  cross-reference update (committed-file list + measurement-only
  scope line)
- `kurena/tasks/pdk-gf180-congestion-probe/design/` — these
  documents plus `census.md` measured-results narrative filled at
  implement
- `docs/results/2026-12.md` — dated verification entry (or current
  monthly shard if this lands later)
- `docs/results.md` — "Latest dated entries" pointer + month count
  per the index rules
