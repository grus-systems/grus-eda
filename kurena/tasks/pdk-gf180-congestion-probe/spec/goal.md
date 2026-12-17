# pdk-gf180-congestion-probe: measurement-only gf180mcuD congestion/global-route probe

Measure how far the current `grus-eda congestion` and `grus-eda route`
pipeline gets on the public gf180mcuD gcd placement produced by the committed
placement probe. This is the next bounded step after
`pdk-gf180-placement-probe`. It is measurement only: do not implement
production PDK abstraction, do not patch production Rust to make the probe
pass, do not add instrumentation to expose inner congestion vectors, and do
not claim gf180mcu or multi-PDK support.

Public baseline facts:

- The placement probe's clean OpenROAD reference placed DEF is
  `runs/placement-probe/ref/gcd.ref.def` (81,621 bytes, sha256
  `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e` in the
  committed `placement_probe_census.json`). It was produced by OpenROAD
  `global_placement -density 0.55` plus `detailed_placement` on the canonical
  gf180mcuD floorplan DEF.
- The gf180mcuD scoping flow configuration uses `RT_MIN_LAYER: Metal2` and
  `RT_MAX_LAYER: Metal5`; Metal1 carries the standard-cell pins/local
  interconnect role. The routing layers are capitalized `Metal1` through
  `Metal5`, not sky130-style `met1` through `met5`.
- LibreLane's recorded gf180mcuD flow configuration has `GRT_ADJUSTMENT:
  0.3`. Use a uniform layer adjustment of 0.3 on the signal routing layers as
  the comparison condition.
- The existing sky130 E1 per-edge comparison reads committed GCell usage
  vectors in Rust tests. The current `grus-eda congestion` CLI prints only
  aggregate grid/capacity/demand/overflow metrics (plus an optional coarse
  heatmap), and `grus-eda route` exposes the downstream committed-edge result
  only as an OpenROAD-format guide file. This probe must use those external
  observables; adding per-edge output or test-only production instrumentation
  is out of scope.
- The existing sky130 E4 measuring sticks are box-weighted guide overlap at
  least 0.70 and total guide-box count within 15% of OpenROAD, with OpenROAD
  `read_guides` acceptance as a separate compatibility check. Use them here
  as measuring sticks only, not as support claims.

## Pre-registered questions

1. Can the direct input `runs/placement-probe/ref/gcd.ref.def` be reused with
   the committed placement-probe hash, or regenerated exactly once through the
   committed placement-probe `artifacts` + `ref` phases without rewriting any
   committed census?
2. Does OpenROAD `global_route` load that exact DEF in the pinned container,
   route it with signal layers `Metal2-Metal5` and uniform adjustment 0.3,
   and emit a guide plus queryable GCell usage/capacity data? Record grid
   geometry, per-direction capacity/usage/overflow, total wirelength, routed
   net count, runtime, warnings, errors, and output hashes.
3. Does `grus-eda congestion --layer-adjust 0.3` load the same DEF and
   complete? Record exit code, runtime, grid geometry, total capacity,
   demand, overflow, maximum edge overflow, overflow GCell count, warnings,
   first error, and whether each metric was parsed.
4. Do the OpenROAD and grus-eda grids match exactly (origin, tile width and
   height, nx, ny)? Compare total capacity, total demand, and total overflow
   as signed integer and percentage gaps. Treat mismatches as measurements;
   do not tune flags or production code in this ticket.
5. Does `grus-eda route --layer-adjust 0.3` emit a guide on the same input?
   Record exit code, runtime, net count, box count, layer histogram, output
   hash, warnings, and first error.
6. How does that guide compare with the OpenROAD guide on the exact same
   input? Measure net-set differences, total box-count delta, strict-positive
   geometric overlap weighted over reference boxes, same-layer overlap
   weighted over reference boxes, per-net share distribution, and the worst
   per-net cases.
7. Does OpenROAD `read_guides` accept the grus-eda guide and the reference
   guide? For each, record exit status, SPEF output presence/hash, counts of
   `GRT-0234` unknown-net and `EST-0026` missing-route warnings, other
   errors, and whether `estimate_parasitics -global_routing` completed. The
   stale `GRT-0008` warning is not by itself a failure.
8. What is the first blocking compatibility class, if any: environment or
   artifact acquisition, reference generation, grus-eda load/parse,
   congestion estimation, guide emission, readback validation, comparison
   impossibility, or none?

## Required probe shape

- Add a committed `tests/designs/gf180mcu/congestion_probe.sh` phase harness
  and `tests/designs/gf180mcu/emit_congestion_probe.py` emitter. The Python
  side must be stdlib-only. It may copy or import small helpers from the
  committed placement/reader probe harnesses, but do not weaken or rewrite
  existing probe behavior.
- Inputs must be pinned before use against the committed scoping and
  placement censuses: the tt Liberty, cell LEF, tech LEF, final SDC,
  `runs/probe/21-openroad-ioplacement/gcd.def` as the upstream regeneration
  input, and especially `runs/placement-probe/ref/gcd.ref.def` as the direct
  routing input. Record present/missing, bytes, sha256, expected
  bytes/sha256, and match for every input.
- If the direct routing input is missing or mismatched, run the committed
  `placement_probe.sh artifacts` phase once and then `placement_probe.sh ref`
  once. Never run `placement_probe.sh census` and never run `probe.sh census`
  to rewrite a committed census. Re-hash afterward and record whether the
  input was reused or regenerated. If it is still missing or mismatched,
  classify artifact acquisition as the blocker rather than measuring a
  substituted input.
- All generated outputs stay under gitignored
  `tests/designs/gf180mcu/runs/congestion-probe/`. Invalidate the relevant
  outputs before each regeneration or container handoff so a failed handoff
  cannot be compared against stale captures.
- The OpenROAD reference must run inside the pinned
  `ghcr.io/librelane/librelane:3.0.16` container on the exact direct input:
  - read the pinned tech LEF and cell LEF, then the reference placed DEF;
  - run `set_routing_layers -signal Metal2-Metal5`;
  - run `set_global_routing_layer_adjustment Metal2-Metal5 0.3`;
  - run `global_route -verbose -allow_congestion -guide_file <scratch
    reference guide>`;
  - query `dbGCellGrid` capacities and usages with the same H/V edge
    accounting method as the committed sky130 usage-dump scripts, summing
    horizontal layers into H edges and vertical layers into V edges over the
    signal layers `Metal2`-`Metal5`;
  - write a scratch usage dump with headers `origin_x_dbu`, `origin_y_dbu`,
    `tile_dbu`, `nx`, `ny` and rows `H|V x y usage capacity`;
  - record command, exit code, runtime, logs, OpenROAD version, guide hash,
    usage-dump hash, grid geometry, total/per-direction capacity, usage and
    overflow, total wirelength, routed net count, and parse status.
- The grus-eda probes must be separate host-side processes after
  `cargo build --release -p grus-eda`:
  - `grus-eda congestion --tlef <gf180 tlef> --lef <gf180 cell lef> --def
    <reference placed DEF> --layer-adjust 0.3 --heatmap`;
  - `grus-eda route --tlef <gf180 tlef> --lef <gf180 cell lef> --def
    <reference placed DEF> --guide-out <scratch ours guide> --layer-adjust
    0.3`.
  Do not pass `--gcell-tracks`; the default-grid behavior is part of the
  measurement. Record argv, exit code, runtime, stdout/stderr files, parsed
  metrics, warnings, first error, output presence/hash, and build exit
  status. A nonzero exit or missing output must not erase later artifact or
  reference evidence already collected.
- Independently compare the two guide files in the Python emitter. Parse the
  OpenROAD guide format directly. A pair of boxes overlaps only when their
  interiors intersect strictly (`a.xl < b.xh && b.xl < a.xh && a.yl < b.yh
  && b.yl < a.yh`). For every reference net and box, compute whether any
  same-net grus-eda box overlaps it and whether any same-net grus-eda box on
  the same layer overlaps it. Report reference/ours box counts, signed count
  delta and percent, box-weighted overlap, layer-aware weighted overlap,
  per-net median/minimum share, number of nets below 0.70, missing/extra net
  counts, and up to 10 worst nets with counts.
- Validate guide readback inside the pinned container in separate OpenROAD
  processes for the reference guide and the grus-eda guide: read the pinned
  tt Liberty, tech+cell LEFs, and same DEF; run `set_wire_rc -layer Metal2`,
  `read_guides <guide>`, and `estimate_parasitics -global_routing -spef_file
  <scratch spef>`. Record command, exit code, runtime, log, SPEF
  presence/hash, warning counts, errors, and parse status.
- Emit one compact committed
  `tests/designs/gf180mcu/congestion_probe_census.json` (well under 1 MB)
  with environment, input hashes, reuse/regeneration decision, OpenROAD
  reference summary, grus-eda congestion summary, grus-eda route summary,
  aggregate grid/resource comparison, guide comparison, readback comparison,
  first blocking class, up to 20 warning/error excerpts, and an explicit
  `not_run` list. Full logs, Tcl scripts, guides, SPEFs, usage dumps, and
  large reports stay ignored under `runs/congestion-probe/`.
- Record method and measured narrative in
  `kurena/tasks/pdk-gf180-congestion-probe/design/` and a dated entry in
  `docs/results/2026-12.md` (or the current monthly shard if this lands
  later). Update `docs/results.md` only in the same style as neighboring
  entries. Update `tests/designs/README.md` only if the gf180mcu probe
  inventory needs a precise cross-reference.

## Comparison rules

- Use the exact same reference placed DEF for OpenROAD, `grus-eda
  congestion`, `grus-eda route`, and readback validation.
- Use signal layers `Metal2-Metal5` and uniform adjustment 0.3 for the
  OpenROAD reference, and `--layer-adjust 0.3` for both grus-eda commands.
  Do not silently substitute sky130 layer names or a different adjustment.
- Do not pass `--gcell-tracks`; compare the default grids. If they differ,
  record that as a finding and classify whether aggregate comparison remains
  meaningful.
- Capacity and demand comparisons must come from the OpenROAD usage dump
  (`capacity` and `usage` summed over H and V rows) and the parsed grus-eda
  stdout totals. Report signed integer gaps `(ours - reference)`, signed
  percent gaps, and absolute percent gaps. Zero overflow is not evidence of
  detailed routability; gcd is a small low-utilization design.
- Guide comparisons are geometric topology measurements, not proof of
  detailed-route correctness. Weighted overlap and box-count deltas are
  measuring sticks only. Do not convert a pass into a gf180mcu support claim
  or hide a miss behind the small design size.
- Do not treat `global_route`, `read_guides`, or `estimate_parasitics` log
  success phrases as proof unless the command exit code, output excerpt, and
  parsed metrics are recorded. If a metric cannot be parsed, say so and
  classify it.
- A capacity/demand mismatch, low guide overlap, missing readback routes, or
  nonzero overflow is a measured finding to report, not a bug to fix in this
  measurement-only ticket.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Any production Rust change, including routing-layer selection, capacity
  modeling, guide layer assignment, pin-access stubs, router behavior, or
  output instrumentation.
- STA with guide parasitics, placement-RC or routed-RC timing comparison,
  detailed routing, antenna checks, DRC, CTS, power, IR-drop, multi-corner
  measurements, or picorv32 scaling.
- Implementing any item from the sky130 assumption inventory follow-up list.
- Multi-PDK command-line or configuration abstractions.
- Any gf180mcu, sg13g2, or multi-PDK support claim in README or status docs.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not edit production Rust code, `Cargo.toml`, or `Cargo.lock`.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: this ticket should not need OpenSTA; in any case use
  command output only and never read or copy its source.

## Files

- `tests/designs/gf180mcu/congestion_probe.sh`
- `tests/designs/gf180mcu/emit_congestion_probe.py`
- `tests/designs/gf180mcu/congestion_probe_census.json`
- `tests/designs/README.md` only if the probe inventory entry needs a precise
  cross-reference
- `kurena/tasks/pdk-gf180-congestion-probe/design/`
- `docs/results/2026-12.md` or the current monthly shard
- `docs/results.md`

## Verify

- `test-workspace`
- `clippy`
