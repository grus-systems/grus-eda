# Inventory — candidate rows and mandated classifications

Classes below are **provisional** (planning-stage judgment); the
implement stage confirms each against the real scan output and the
manual audit, and may split/merge rows. Every row needs `effect`,
`gf180_impact`, `evidence`, `follow_up` per `scanner.md`.

## Mandated examples (spec requires explicit classification)

| example | where | provisional class | notes |
|---|---|---|---|
| CLI sky130hd description | `crates/grus-eda/src/main.rs:38` (`about = "…sky130hd"`) | `documentation-only` | help text; no behavior. Row still useful to record the audit looked at it |
| CTS sky130 buffer/dummy candidates | `cts/mod.rs:46-58` (`CtsConfig::default`), `cts/tree.rs:770-778` (`DUMMY_CANDIDATES`) | `production-blocker` | `run_cts` is only reachable via `CtsConfig::default()` from `main.rs:2698` — no CLI seam; `DUMMY_CANDIDATES` is a `const` with no config at all. gf180mcuD lacks these cells → CTS either fails to find macros or silently repairs nothing |
| LEF `unithd` site special case | `readers/lef.rs:485` | `production-parameter` | first-CORE-site fallback exists, but the `unithd` override is a sky130 name; on gf180 the override never fires — site dims come from whichever CORE site parses first. Verify gf180 site naming before final class |
| DRC sky130/Magic width-rule table | `drc/width.rs:47-126` (+ spacing/enclosure/area tables) | `production-blocker` | absent layers silently skipped (width.rs:524-535, area.rs:103) → vacuous DRC on differently-named layers. This is a *mis-measure*, the worst kind for the census |
| test-support sky130 PDK paths | `test_support.rs`, `crates/*/tests/**`, inline `#[cfg(test)]` mods | `test-only` | auto-classified by region; rows optional for explicitness |
| `RD_SCALE` | `sta/analysis.rs:23` (+ uses 1228; `cts/delay.rs:264`) | `production-calibration` | fitted `3.01×` on sky130/picorv32 arcs; needs per-PDK measurement plan, not blind reuse |
| `WIRE_SLEW_FACTOR` | `sta/analysis.rs:27` (+ uses 405,2312,2349; `cts/delay.rs:414`) | `production-calibration` | OpenSTA wire-slew model constant; algorithmically generic but validation evidence is sky130-centric |

## Lexical-row seeds (hit-backed)

| row id (suggested) | paths | match | class | evidence |
|---|---|---|---|---|
| `cli-about-sky130hd` | `crates/grus-eda/src/main.rs` | pdk-name | documentation-only | main.rs:38 |
| `lef-site-unithd` | `crates/grus-eda-core/src/readers/lef.rs` | site-token `unithd` | production-parameter | lef.rs:485 |
| `cts-config-sky130-defaults` | `crates/grus-eda-core/src/cts/mod.rs` | pdk-name / cell-fragment / layer-token(`met2`) | production-blocker | cts/mod.rs:46-58; main.rs:2698 |
| `cts-dummy-candidates` | `crates/grus-eda-core/src/cts/tree.rs` | pdk-name / cell-fragment | production-blocker | tree.rs:770-778 |
| `drc-width-rules` | `crates/grus-eda-core/src/drc/width.rs` | magic-rule-id + layer-token (family-wide or per-table) | production-blocker | width.rs:47-126 |
| `drc-spacing-rules` | `crates/grus-eda-core/src/drc/spacing.rs` | same | production-blocker | spacing.rs:72-213 |
| `drc-enclosure-rules` | `crates/grus-eda-core/src/drc/enclosure.rs` | same | production-blocker | enclosure.rs:78-151 |
| `drc-area-hole-rules` | `crates/grus-eda-core/src/drc/area.rs` | same | production-blocker | area.rs:34-79 |
| `drt-hull-mask-layer-names` | `crates/grus-eda-core/src/drt/graph.rs` | layer-token (`li1`,`met1`) | production-blocker or parameter — decide by whether mask-off mis-routes or just loses an optimization; the doc says strict variant "starves every net", so mask-off likely corrupts routing → lean blocker | graph.rs:421-439 |
| `guide-signal-layers` | `crates/grus-eda-core/src/congestion/guide.rs` | layer-token (`met1`,`met2`) | production-parameter | guide.rs:64-65, fallback 30-50 |
| `parasitics-met1-index` | `crates/grus-eda-core/src/sta/parasitics.rs` | layer-token (`met1` ident) | production-parameter | parasitics.rs:737,968 |
| `sta-rd-scale` | `crates/grus-eda-core/src/sta/analysis.rs`, `crates/grus-eda-core/src/cts/delay.rs` | model-id `RD_SCALE` | production-calibration | analysis.rs:23,1228; delay.rs:264 |
| `sta-wire-slew-factor` | same two paths | model-id `WIRE_SLEW_FACTOR` | production-calibration | analysis.rs:27,405,2312,2349; delay.rs:414 |
| `techdb-pdk-fields` | `crates/grus-eda-core/src/**` (or narrower) | model-id `dbu_per_micron`/`site_name`/`site_width_dbu`/`site_height_dbu` | false-positive or production-parameter — fields are LEF-populated inputs; decide per token. `site_name` has a CLI override already (main.rs:1939-1942) | tech_db.rs:374-377; lef.rs:439,484-489; main.rs:1751-54,1909,1939-55,2044,3245 |
| `test-support-pdk` | `crates/grus-eda-core/src/test_support.rs` | pdk-name/pdk-lib-path/PDK_ROOT | test-only | test_support.rs:7-20 |
| `tests-pdk-coupling` | `crates/grus-eda-core/tests/**`, plus per-file test-inline rows only if census attribution needs them | various | test-only | summarized separately per spec |

Note `model-id` hits are numerous (`dbu_per_micron` alone appears in
~15 production files). Prefer a small number of path-glob rows over
per-file rows; keep token filters so `RD_SCALE`/
`WIRE_SLEW_FACTOR` rows stay distinct from the field-access rows.

## Manual-audit row seeds (weak or no lexical hits)

These correspond to findings the lexical scan cannot see (or sees
only as comments). Each becomes either a row with `match` omitted
(zero-hit audit row → `audit_only_rows`) or an explicit no-finding
in `manual-audit.md` / `docs/pdk-portability.md`.

| row id (suggested) | area | suspected class | evidence to check |
|---|---|---|---|
| `gcell-layer-index-alpha` | congestion/gcell.rs:169-184 | production-calibration | per-index alphas 0.30/0.20 + skip-index-0, calibrated on sky130 stack; comments name met1..met5 but code uses indices |
| `lef-dbu-default` | readers/lef.rs:242-243 | production-parameter or false-positive | `dbu_per_micron == 0 → 1000` default when LEF lacks UNITS — sky130 DBU assumption as fallback |
| `lef-layer-ordering` | readers/lef.rs, tech_db.rs | audit | routing/cut layer ordering, "index 0 = local interconnect" conventions consumers rely on (parasitics.rs:968, guide.rs:47 `.skip(1)`, gcell.rs:169) |
| `pdn-first-layer` | pdn.rs, pdn/mesh.rs, pdn/solve.rs | audit | "first routing-layer name" PDNSim convention (solve.rs:86-88 comment); rail/layer naming assumptions |
| `cts-cell-shape` | cts/tree.rs, cts/delay.rs | audit | 1-in/1-out buffer shape, `is_power` INOUT pins, `clkbuf_*`/`clknet_*` naming (tree.rs:1215 — TritonCTS convention, probably false-positive), buffer-shape rule excluding inverting cells (delay.rs:20-22) |
| `sta-parasitics-rc` | sta/parasitics.rs, sta/analysis.rs | audit | zero-wire/placement-RC model: which layer supplies RC (`WireRc::from_layer` callers), layer-independent treatment, fitted constants beyond RD_SCALE/WIRE_SLEW_FACTOR |
| `floorplan-site-rows` | floorplan.rs, placement/* | audit | site/row assumptions vs LEF SITE/DEF ROW inputs; aspect-ratio or row-height heuristics |
| `placement-site-policy` | placement/legalize.rs, density.rs, nesterov.rs | audit | site-width/height usage — input-driven or hardcoded? |
| `congestion-layer-band` | congestion/route.rs, guide.rs, gcell.rs, rsmt.rs | audit | which layer indices form the "signal band" (guide.rs `.skip(1)`, gcell index loops, route.rs layer picks) |
| `drt-layer-stack` | drt/*.rs | audit | via-stack adjacency assumptions, `via_edges_per_pair` met2–met3 note (graph.rs:205), track-layer merge (tracks.rs — comments only so far), `hull_masked_layer` covered lexically |
| `cli-pdk-discovery` | main.rs | audit | PDK path defaults/env vars beyond explicit args; stage availability assumptions; `site_name` override already exists — record as already-input-driven |
| `antenna-rule-source` | drc/antenna.rs | audit | antenna factors are LEF `ANTENNA*`-driven (Factors struct) — likely no-finding; verify no hardcoded ratios/thresholds in production code (hits at antenna.rs:162 are a comment) |
| `power-activity` | power.rs, activity.rs | audit | `activity.rs:332` comment claims sky130 seq functions are all `IQ`/`IQ_N` — the code has a Default→Unknown fallback; assess whether that's calibration-only (comment hit → auto documentation-only; the *behavioral* question is manual) |

## `magic-rule-id` set extraction (implement step)

The family needs the full literal set, not just the 13
pre-registered ids. Extract mechanically:

```
rg -o 'rule: "[^"]+"' crates/grus-eda-core/src/drc/ | sort -u
rg -o '\([a-z][a-z0-9]*\.[0-9]+[a-z]?\)' crates/grus-eda-core/src/drc/ | sort -u
```

Union both, lowercase, dedupe → `RULE_IDS`. Verify the 13
pre-registered ids (`li.c1`, `li.1`, `li.7`, `mcon.1`, `met1.1`–`met5.1`,
`via.1a`, `via2.1a`, `via3.1`, `via4.1`) are a subset — they must be,
since width.rs defines them. Record the extraction command and count
in `design/census.md`.
