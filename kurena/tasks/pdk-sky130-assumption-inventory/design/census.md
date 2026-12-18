# Census — pdk-sky130-assumption-inventory (implement stage)

Machine-readable record: `tests/designs/pdk_assumption_census.json`
(committed, 25 KB, `input_sha256` = hash of the scanned file set).
Human summary: `docs/pdk-portability.md`.

## Method

`tests/designs/pdk_assumption_scan.py` (Python stdlib only,
deterministic — sorted iteration, sorted JSON keys, no timestamps).
Full spec: `scanner.md`; this section records what was actually built.

- **File sets.** `crates/grus-eda/src/**/*.rs` +
  `crates/grus-eda-core/src/**/*.rs` (66 files, group `src`);
  `crates/grus-eda-core/tests/**/*.rs` (4 files, group
  `integration-tests`). Sorted by repo-relative POSIX path.
- **Lexer.** Per-file mask distinguishing code / line+block comments /
  string+char bodies; newlines are preserved inside masked spans so line
  structure survives multi-line strings (an earlier version masked `\n`
  to space and collapsed regions — fixed before the census was taken).
  Hit context is `comment` (auto `documentation-only`) or `code`.
- **Region classifier.** `test-integration` for `tests/` roots;
  `test-file` for files resolved from `#[cfg(test)] mod NAME;`
  declarations (Rust 2018 `mod.rs`/`main.rs`/`lib.rs` resolution);
  `test-inline` for items gated by single-line `#[cfg(test)]`
  attributes — the gated item ends at the first `{`/`;`/`,` at
  paren/bracket depth 0 (`{` brace-matches to `}`). Anything the
  classifier cannot resolve is `unknown` and fails the check; this tree
  produced **zero** unknown spans.
- **Families** (all case-insensitive): `pdk-name` (`sky130\w*`),
  `pdk-lib-path` (`libs\.ref`), `pdk-corner` (`tt_025C_1v80`),
  `site-token` (`unithd` word), `cell-fragment`
  (`clkbuf|clkinv|clkdlybuf\w*`), `layer-token`
  (`li1|mcon|met[1-5]|via[2-5]?` word-bounded — `via12`/`met12` do not
  hit), `magic-rule-id` (dotted-id candidates filtered by `RULE_IDS`),
  `model-id` (`RD_SCALE`, `WIRE_SLEW_FACTOR`, `dbu_per_micron`,
  `site_name`, `site_width_dbu`, `site_height_dbu`, `PDK_ROOT`).
- **`RULE_IDS` extraction.** `rule: "..."` literals plus dotted ids in
  `rule_name:` parenthesized text under `crates/grus-eda-core/src/drc/`,
  unioned with the 13 pre-registered ids, lowercased, deduped →
  **55 ids**; verified the 13 pre-registered ids are a subset.
- **Rows.** `tests/designs/pdk_assumption_rows.json`, schema
  `pdk-assumption-rows/1`, 39 rows, stable unique ids, first-match-wins
  in file order, `regions` default all. `match` is `family` + exactly
  one of `token` (case-insensitive equality) / `pattern` (case-insensitive
  search; `(?-i:…)` groups used where case must discriminate). Match-less
  rows are the manual-audit findings (→ `audit_only_rows`) and the
  test-coupling declarations; they can cover only test-region hits.
- **Coverage rule.** Comment hits → `documentation-only` (no row needed).
  Other hits → first covering row's class; uncovered hits in test regions
  → `test-only`; uncovered hits in `production`/`unknown` → exit 1.
  A match-less row never covers `production`/`unknown` hits, so a new
  production hit in an audit row's `paths` fails loudly instead of being
  silently classified (review fix; `cts-config-sky130-defaults` gained
  explicit per-family matches and split into three rows).
- **Modes.** default = check (exit 0 iff uncovered=0 and census fresh);
  `--write` regenerates `pdk_assumption_census.json` (refuses while
  uncovered hits exist); `--dump-hits` prints every hit with its
  effective class and covering row id.

## Measured results

Scanner wall time ~1.2 s per run (lexical scan, not a reference-tool
comparison). Repeated `--write` runs produce byte-identical census
output; a whitespace-only append to a copied scanned input makes the
committed census stale through `input_sha256`.

- Files: 66 `src` + 4 `integration-tests`.
- Hits: **3,461** total.
  - by family: layer-token 2,179; pdk-name 597; magic-rule-id 342;
    model-id 173; cell-fragment 48; site-token 46; pdk-corner 69;
    pdk-lib-path 7.
  - by region: production 923 (566 code + 357 comment),
    test-inline 1,792, test-integration 470, test-file 276.
  - by class: production-blocker 313, production-parameter 35,
    production-calibration 12, false-positive 205,
    documentation-only 985, test-only 1,911, **uncovered 0**.
- Rows: 39 total — production-blocker 14, production-parameter 14,
  production-calibration 5, false-positive 3, documentation-only 1,
  test-only 2. `audit_only_rows` (12): `congestion-layer-band`,
  `cts-cell-shape`, `cts-max-loads-default`, `drt-layer-stack`,
  `floorplan-site-rows`, `gcell-layer-index-alpha`, `lef-layer-ordering`,
  `lef-site-selection`, `pdn-first-layer`, `placement-site-policy`,
  `power-activity-function-shape`, `techdb-single-site-model`.

## Q1–Q6 mapping

1. **Literal sky130/library/site/cell/layer/via/rule/PDK-path
   couplings** → the 313 `production-blocker` + 35
   `production-parameter` hits: DRC rule tables (`drc-*-layer-tokens`,
   `drc-*-rule-ids`), CTS defaults + dummy consts
   (`cts-config-sky130-defaults`, `cts-config-cell-names`,
   `cts-config-wire-layer`, `cts-dummy-candidates`,
   `cts-dummy-candidate-cells`), hull-mask names
   (`drt-hull-mask-layer-names`), `unithd` (`lef-site-unithd`),
   `met1`/`met2` name preferences (`guide-signal-layers`,
   `parasitics-pin-attach-layer`, `cli-wire-layer-default`), LEF
   `dbu` fallback (`lef-units-dbu`). Audit-only rows add the
   structural couplings with no lexical hit (`lef-layer-ordering`,
   `techdb-single-site-model`, `congestion-layer-band`,
   `drt-layer-stack`, `cts-cell-shape`, `floorplan-site-rows`,
   `placement-site-policy`, `pdn-first-layer`).
2. **What blocks or mis-measures gf180mcuD despite the reader/STA
   probes passing** → blockers: DRC tables mis-measure silently
   (vacuous rules on renamed layers), CTS is unreachable
   (`CtsConfig::default()` has no CLI seam; `DUMMY_CANDIDATES` is a
   `const`), DRT hull mask mis-fires on literal layer names. The
   gf180 reader/zero-wire-STA probes (`docs/results/2026-12.md`
   `pdk-gf180-*`) pass precisely because they never reach these
   stages.
3. **Non-blocker parameterization needs** → the 14
   `production-parameter` rows; each names its seam in `follow_up`
   (site table + selection, layer roles vs names, per-PDK rule-table
   source, UNITS strictness).
4. **Generic algorithms with sky130-only calibration** → the five
   `production-calibration` rows: `RD_SCALE`/`WIRE_SLEW_FACTOR`
   (fitted constants), `cts-max-loads-default` (loads-per-buffer cap
   fitted inside the TritonCTS/sky130 evidence range),
   `gcell-layer-index-alpha` (per-index alphas),
   `power-activity-function-shape` (Liberty `function` = state-var
   naming). Each `follow_up` names a measurement plan, not blind
   reuse.
5. **Test-only / documentation / false positives** → 1,911 test-only
   (rows `test-support-pdk`, `tests-pdk-coupling` + region auto-class),
   985 documentation-only (comments), 205 false-positive (identifier
   collisions: `via`/`Via`/`VIA` Rust names and LEF/DEF keywords,
   `clkbuf_{ctr}` instance naming, `dbu_per_micron` field accesses).
6. **Smallest ordered follow-up set** → the 10-ticket ordering in
   `docs/pdk-portability.md` §Ordered follow-up tickets: DRC tables →
   CTS seam → hull layers → site selection → LEF units → layer roles →
   STA calibration → activity shape → gcell alphas → via stacks.

## Manual audit

Per `manual-audit.md`; files actually read are named. Outcome =
finding (row id) or no-finding (reason).

### 1. LEF/tech-db readers — `readers/lef.rs`, `tech_db.rs`

Read: `lef.rs` (units/site/layer/via/antenna parsing), `tech_db.rs`
(field layout, `layer_by_name`, `cut_layer_by_name`, `via_defs`).
- `unithd` site override → finding `lef-site-unithd` (+ audit
  `lef-site-selection`, `techdb-single-site-model`).
- `dbu_per_micron == 0 → 1000` fallback → finding `lef-units-dbu`
  (the seed's `lef-dbu-default` is the same row).
- Routing/cut ordering + "index 0 = local interconnect" → finding
  `lef-layer-ordering` (consumers: `parasitics.rs:968`,
  `guide.rs:30-47`, `gcell.rs:169`).
- TRACKS/PITCH, via-def cut resolution, missing SPACING/AREA →
  LEF-driven with `unwrap_or(0)` neutral defaults; spec-default
  handling (pitch_y=pitch_x, offset=0) — no-finding for sky130
  coupling.

### 2. DRC — `drc/`

Read: `width.rs`, `spacing.rs`, `enclosure.rs`, `area.rs` (rule
tables), `antenna.rs` (`factors_for`, `pwl_factor`, ratio checks),
`geom.rs`, `report*`.
- Four rule tables → findings `drc-{width,spacing,enclosure,area}-*`
  (8 rows); absent layers skip silently — confirmed mis-measure mode.
- `geom.rs` shape assembly → layer-generic (`DrcLayer` routing/cut
  enums), `via` hits are identifiers — no-finding beyond
  `via-layer-token-false-positive`.
- Antenna factors → LEF `ANTENNA*` rules with `unwrap_or(1.0)`/
  `unwrap_or(0.0)` neutral defaults; no hardcoded ratios —
  **no-finding** (`antenna-rule-source`).

### 3. CTS — `cts/`

Read: `cts/mod.rs` (`CtsConfig`, `CtsReport`), `cts/tree.rs`
(`buffer_signal_pins`, `DUMMY_CANDIDATES`, instance naming,
legalize-inserted-only), `cts/delay.rs` (buffer-shape walk, RC use).
- `CtsConfig::default` sky130 cells + `met2` → findings
  `cts-config-sky130-defaults`, `cts-config-cell-names`,
  `cts-config-wire-layer` (no CLI seam — `main.rs:2698`).
- `CtsConfig::default().max_loads = 8` is justified by TritonCTS's
  ~7–9 loads/buffer range on the committed sky130 designs → finding
  `cts-max-loads-default` (audit row; no lexical sky130 token).
- `DUMMY_CANDIDATES` const → findings `cts-dummy-candidates`,
  `cts-dummy-candidate-cells`.
- `clkbuf_{ctr}`/`clknet_` naming → `cts-instance-naming`
  false-positive (TritonCTS instance convention).
- Buffer shape (1 non-power in / 1 non-power out; inverting cells only
  as dummy sinks) → finding `cts-cell-shape` (audit row).
- Clock-root resolution, `wire_layer` use → input-driven via
  `WireRc::from_layer`; covered by config row.

### 4. STA — `sta/analysis.rs`, `sta/parasitics.rs`, `sta/dmp.rs`,
`sta/nldm.rs`, `sta/sdc.rs`

Read: `analysis.rs` (RD_SCALE/WIRE_SLEW_FACTOR uses), `dmp.rs`
(`solve_dmp` `rd_scale` param), `parasitics.rs` (pin attach,
`WireRc::from_layer` callers), `nldm.rs`, `sdc.rs` (spot).
- `RD_SCALE`/`WIRE_SLEW_FACTOR` → findings `sta-rd-scale`,
  `sta-wire-slew-factor` (calibration).
- Other fitted constants in DMP/Elmore → none found beyond the two
  covered; `solve_dmp` is param-driven.
- Parasitic layer choices → `parasitics-pin-attach-layer`
  (`LayerId((len>1) as u8)` = index-1 assumption); per-layer RC is
  LEF-driven; zero-wire/placement-RC/SPEF boundaries are model
  choices, not sky130 literals — remaining RC-model questions are
  **no-finding** for sky130 coupling (`sta-parasitics-rc` audit:
  covered by the two rows above + LEF-driven RC).

### 5. Parasitics — `sta/parasitics.rs` + `congestion/rsmt.rs`

Covered by §4; `rsmt.rs` read for RC constants — demand model uses
tech-db data, no sky130 literals — no-finding.

### 6. PDN — `pdn.rs`, `pdn/mesh.rs`, `pdn/solve.rs`

Read all three. Rail/stripe/via resistance is LEF `RESISTANCE`-driven
with a loud error on unpriceable cuts (`mesh.rs:356`); layer direction
checks use `LayerDir` (input). `VoltageRow.layer` = first routing
layer name per PDNSim convention → finding `pdn-first-layer`.
Via-stack traversal uses `via_defs`/`cut_layers` (LEF-driven) —
no-finding beyond that.

### 7. Floorplan / placement / congestion

- `floorplan.rs` — site/row geometry entirely from
  `tech_db.site_*` + CLI `site_name` check → findings
  `floorplan-site-rows` (+ `techdb-single-site-model`).
- `placement/` (`legalize.rs`, `density.rs`, `nesterov.rs`,
  `wirelength.rs`) — site width/height are inputs; `density.rs:367-372`
  `max_bin_h = 2×site_h` is a site-scaled heuristic → finding
  `placement-site-policy`.
- `congestion/` — `guide.rs` name-preference + dir fallback →
  `guide-signal-layers`; index-0-skip band convention →
  `congestion-layer-band` (audit); `gcell.rs:169-184` per-index
  alphas 0.30/0.20 → `gcell-layer-index-alpha` (calibration);
  `route.rs`/`rsmt.rs`/`pdr.rs` — no production layer literals —
  no-finding for those files.

### 8. CLI — `crates/grus-eda/src/main.rs`

Read arg definitions and stage wiring. `about` sky130hd →
`cli-about-sky130hd` (documentation-only). `--wire-layer met2`
defaults ×4 → `cli-wire-layer-default`. PDK paths: all explicit args;
env vars are `GRUS_DRT_TIMING`/`RAYON_NUM_THREADS` (generic) —
**no-finding** (`cli-pdk-discovery`). `site_name` override exists —
input-driven as designed.

## Not run

No OpenROAD/OpenSTA reference-tool run — this is a lexical census, not
a stage comparison. `benches/`, docs prose, non-Rust files, and PDK
data not scanned. gf180mcuD/sg13g2 support not claimed or tested here;
the gf180 probe entries in `docs/results/2026-12.md` are the existing
evidence this census builds on.
