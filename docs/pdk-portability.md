# PDK portability — sky130 assumption inventory

This document is the human-readable census of sky130-specific assumptions
in the production Rust sources, measured for the gf180mcuD track. It is a
**measurement of what would have to change** — it is **not multi-PDK
support**, and nothing here claims gf180mcuD, sg13g2, or any other PDK
works end to end.

Evidence:

- `tests/designs/pdk_assumption_scan.py` — stdlib-only scanner/checker
- `tests/designs/pdk_assumption_rows.json` — curated classification rows
- `tests/designs/pdk_assumption_census.json` — committed aggregate output
- `kurena/tasks/pdk-sky130-assumption-inventory/design/census.md` —
  method, per-area audit record, and question mapping

The scan covers `crates/grus-eda/src/**/*.rs`,
`crates/grus-eda-core/src/**/*.rs` (66 files) and
`crates/grus-eda-core/tests/**/*.rs` (4 files, summarized as test-side
coupling only). It found 3,461 raw hits across eight token families;
566 are production code, 357 production comments, and the rest are
test regions. Every production code hit is covered by a row; production
comment hits are auto-classified documentation-only, and `uncovered_hits`
is 0.

## Already input-driven

These surfaces take PDK data as input. They mostly carry no direct sky130
literal; the exceptions are inventoried as rows below:

- LEF/DEF/Liberty/SDC/SPEF/SAIF/VCD readers — layer names, sites, via
  defs, antenna rules, and RC values come from the parsed files
  (`TechDb` fields `dbu_per_micron`, `site_*`, `routing_layers`,
  `cut_layers`, `via_defs` are populated, not hardcoded). The LEF
  reader still has the `unithd` site preference and missing-`UNITS`
  fallback inventoried below.
- `CtsConfig` fields are injectable (`buf_list`, `root_buf`,
  `max_loads`, `wire_layer`) even though `CtsConfig::default()` is
  sky130 — see blockers below for the missing CLI seam.
- `--site-name` CLI override for floorplan; `--wire-layer` for STA
  placement-RC (default `met2` is itself a parameter row). CTS has no
  wire-layer seam — see `cts-config-wire-layer` below.
- PDK/design paths are explicit CLI arguments; no `libs.ref`,
  `tt_025C_1v80`, or PDK-root discovery exists in production code
  (`cli-pdk-discovery` audit: no-finding).
- Antenna factors are LEF `ANTENNA*`-driven with neutral defaults
  (`antenna-rule-source` audit: no-finding).
- `TechDb` field accesses (`dbu_per_micron`, `site_name`,
  `site_width_dbu`, `site_height_dbu`) classify as false-positive —
  they are the parameterization seam itself.

## Blocks gf180mcuD (`production-blocker`, 313 hits / 14 rows)

| row | where | failure mode on gf180 |
|---|---|---|
| `drc-width-layer-tokens` + `drc-width-rule-ids` | `drc/width.rs:47-126` | Silent: every width rule names sky130 layers (`li1`…`via4`) and Magic ids; absent layers skip, so width DRC reports zero violations — a mis-measure, the worst kind. |
| `drc-spacing-layer-tokens` + `drc-spacing-rule-ids` | `drc/spacing.rs:72-213` | Same silent vacuous-DRC mode for spacing. |
| `drc-enclosure-layer-tokens` + `drc-enclosure-rule-ids` | `drc/enclosure.rs:78-151` | Same for enclosure. |
| `drc-area-layer-tokens` + `drc-area-rule-ids` | `drc/area.rs:34-79` | Same for area/hole rules (`area.rs:103` skips silently). |
| `cts-config-sky130-defaults` + `cts-config-cell-names` + `cts-config-wire-layer` | `cts/mod.rs:46-58`, called from `main.rs:2698` | `CtsConfig::default()` hardcodes `sky130_fd_sc_hd__clkbuf_*` and `wire_layer: "met2"` with **no CLI seam** — `run_cts` cannot run on gf180mcuD cells at all. |
| `cts-dummy-candidates` + `cts-dummy-candidate-cells` | `cts/tree.rs:767-778` | `DUMMY_CANDIDATES` is a `const` of seven sky130 cell names with no config seam; dummy insertion silently under-fills sink capacitance. |
| `drt-hull-mask-layer-names` | `drt/graph.rs:416-439` | Hull mask keys on literal `"li1"`/`"met1"` justified by sky130 master internals; on gf180 the mask mis-fires — corridors starve or leak. |

## Needs parameterization (`production-parameter`, 35 hits / 14 rows)

Named seams exist or are implied; the sky130 value is baked in:

- `lef-site-unithd` — LEF site selection prefers the literal site name
  `unithd` (`lef.rs:484-489`); first-CORE fallback exists.
- `lef-units-dbu` — missing LEF `UNITS` silently defaults
  `dbu_per_micron` to 1000 (`lef.rs:242-243`).
- `lef-layer-ordering`, `lef-site-selection`, `techdb-single-site-model`
  (audit rows) — `routing_layers` keep LEF order with an "index 0 =
  local interconnect" convention; `TechDb` stores exactly one site.
- `guide-signal-layers` — guide emission prefers names `met1`/`met2`
  with a direction fallback (`guide.rs:30-65`).
- `parasitics-pin-attach-layer` — pin attach assumes
  `routing_layers[1]` is the met1-equivalent (`parasitics.rs:968`).
- `cli-wire-layer-default` — four `--wire-layer` defaults are `met2`
  (`main.rs:304,392,467,525`).
- `pdn-first-layer` — `VoltageRow.layer` reports the first routing
  layer per the PDNSim convention (`pdn/solve.rs:86-88,250-265`).
- `cts-cell-shape` — buffer-shape rule (one non-power in/out, inverting
  cells only as dummy sinks) validated on the sky130 clock family.
- `floorplan-site-rows`, `placement-site-policy` — row/site geometry
  and density binning consume the single selected site
  (`density.rs:367-372` caps bins at 2× site height).
- `congestion-layer-band` — the "index 0 skipped, met1..met5 signal"
  band convention across `guide.rs`/`gcell.rs`.
- `drt-layer-stack` — via candidates model only adjacent
  `(l, l+1)` pairs; multi-cut/stacking vias become named `unmatched`/
  `gaps` findings (`drt/via.rs:102-123`).

## Needs recalibration (`production-calibration`, 12 hits / 5 rows)

Algorithmically generic, but the constants were fitted or validated on
sky130 evidence only:

- `sta-rd-scale` — `RD_SCALE` = 3.0 in the DMP/Elmore path
  (`sta/analysis.rs:23,1228`; `cts/delay.rs:264`; `sta/dmp.rs` `rd_scale`
  parameter). The shipped constant was fitted as 3.01× `delay_slope` on
  sky130/picorv32 shielded arcs; needs a per-PDK fit before reuse on
  gf180 Liberty.
- `sta-wire-slew-factor` — `WIRE_SLEW_FACTOR` in the OpenSTA-style slew
  model (`sta/analysis.rs:27,405,2312,2349`; `cts/delay.rs:414`).
- `cts-max-loads-default` — `CtsConfig::default().max_loads = 8` sits in
  TritonCTS's ~7–9 loads/buffer range on the committed sky130 designs;
  the cap is generic, but its calibration depends on sky130 buffer drive
  strength and design evidence, and no CLI seam exposes it.
- `gcell-layer-index-alpha` — per-index congestion alphas 0.30/0.20/0.0
  calibrated on the sky130 six-layer stack (`gcell.rs:169-184`).
- `power-activity-function-shape` — sequential activity assumes the
  Liberty `function` equals `state_var`/`state_var_n` names (sky130's
  `IQ`/`IQ_N`); expression-form functions degrade to `Unknown`
  (`activity.rs:305-360`).

## Test-side coupling (not blockers)

1,911 `test-only` hits: `test_support.rs`/`tests.rs` PDK paths
(`PDK_ROOT`, `sky130_hd()`), `crates/grus-eda-core/tests/**` corner and
path references, and inline `#[cfg(test)]` modules that build sky130
fixtures. These never reach production stages; they matter only when
writing gf180 fixtures.

985 `documentation-only` hits are comments/doc-strings naming sky130
layers and rules — accurate today, stale only if the code changes.

205 `false-positive` hits are identifiers that collide with the token
families (`for via in`, `ResistorKind::Via`, LEF/DEF `VIA` keywords,
`clkbuf_{ctr}` instance naming, `dbu_per_micron` field accesses).

## Ordered follow-up tickets

Smallest ordered set that removes the production blockers without a
broad multi-PDK claim (one ticket ≈ one commit):

1. **pdk-drc-rule-tables** — source the four DRC rule tables
   (width/spacing/enclosure/area) from per-PDK data or gate `drc` per
   PDK; rows: all eight `drc-*-layer-tokens`/`drc-*-rule-ids`.
2. **pdk-cts-config-seam** — expose `CtsConfig` (buf_list, root_buf,
   max_loads, wire_layer) via CLI/spec, derive `DUMMY_CANDIDATES` from
   the library, and recalibrate the loads-per-buffer cap per PDK; rows:
   `cts-config-sky130-defaults`, `cts-config-cell-names`,
   `cts-config-wire-layer`, `cts-dummy-candidates`,
   `cts-dummy-candidate-cells`, `cts-max-loads-default`.
3. **pdk-drt-hull-layers** — derive hull-mask/open layers from master
   OBS/pin layer usage; row: `drt-hull-mask-layer-names`.
4. **pdk-site-selection** — site table in `TechDb` + explicit selection
   (unithd preference becomes a parameter); rows: `lef-site-unithd`,
   `lef-site-selection`, `techdb-single-site-model`,
   `floorplan-site-rows`.
5. **pdk-lef-units-strict** — fail on missing LEF `UNITS` or parameterize
   the fallback; row: `lef-units-dbu`.
6. **pdk-signal-layer-roles** — resolve guide/parasitic/CLI-default
   layers by role (first signal layer, preferred direction) instead of
   `met1`/`met2` names; rows: `guide-signal-layers`,
   `parasitics-pin-attach-layer`, `cli-wire-layer-default`,
   `lef-layer-ordering`, `congestion-layer-band`.
7. **pdk-sta-calibration** — per-PDK fit plan for `RD_SCALE` /
   `WIRE_SLEW_FACTOR` against the reference tool; rows:
   `sta-rd-scale`, `sta-wire-slew-factor`.
8. **pdk-activity-seq-shape** — extend seq activity to expression-form
   `next_state` or document per-PDK coverage; row:
   `power-activity-function-shape`.
9. **pdk-gcell-alpha** — derive congestion alphas from layer
   properties; row: `gcell-layer-index-alpha`.
10. **pdk-drt-via-stacks** — arbitrary via stacks when a PDK needs
    them; row: `drt-layer-stack`.

## Not scanned / out of scope

`benches/`, docs prose, non-Rust files, and PDK data itself. The census
covers `src/` trees plus `crates/grus-eda-core/tests/` for test-side
coupling only. Region classification is a conservative lexer heuristic;
`unknown` regions would fail the check rather than pass silently, and
this tree currently has none.
