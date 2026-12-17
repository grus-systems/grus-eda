# pdk-sky130-assumption-inventory — Overview

Measurement-only census of sky130-specific assumptions in grus-eda's
production source, for the gf180mcuD portability track. This is the
step after `pdk-gf180-scoping`, `pdk-gf180-reader-probe`, and
`pdk-gf180-min-period-recheck`: those tickets proved the public
gf180mcuD artifacts can be generated, read, and zero-wire-timed, but
did not audit the production implementation for hidden sky130
coupling.

**This ticket changes no production code.** No PDK abstraction, no
parameterization, no gf180mcu/sg13g2/multi-PDK support claim. The
deliverable is a committed scanner + curated inventory + census +
human-readable portability doc + verification-log entry.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Which production-source assumptions are literal sky130/sky130hd library, cell, layer, via, site, rule-name, or PDK-path couplings? | `tests/designs/pdk_assumption_rows.json` rows of class `production-blocker`/`production-parameter` + `pdk_assumption_census.json` hit counts |
| Q2 | Which production behavior would block or mis-measure gf180mcuD even though the reader and zero-wire STA probes already run? | Rows with `gf180_impact` describing a block/mis-measure + `docs/pdk-portability.md` blockers section |
| Q3 | Which assumptions are not immediate blockers but require parameterization or a named per-PDK configuration seam? | `production-parameter` rows + `follow_up` seam names |
| Q4 | Which constants/heuristics are algorithmically generic but calibrated or validated only against sky130 evidence? | `production-calibration` rows (`RD_SCALE`, `WIRE_SLEW_FACTOR`, gcell alphas, …) + required measurement plan per row |
| Q5 | Which hits are test-only, documentation-only, comments, examples, or false positives? | Census `by_class`/`by_region` counts; `test-only`/`documentation-only`/`false-positive` rows; auto-classified comment hits |
| Q6 | What is the smallest ordered set of follow-up tickets that would remove the production blockers without a broad multi-PDK claim? | `docs/pdk-portability.md` ordered follow-up list + `design/census.md` Q6 mapping |

## Verified starting facts (planning-stage inspection, 2026-12-16)

Production (non-`#[cfg(test)]`) couplings already confirmed by
reading the source — the scanner must find these and the inventory
must classify them; they are **not** assumed to be the complete list:

- `crates/grus-eda/src/main.rs:38` — clap `about =
  "Physical-design research toolkit for sky130hd"` (help text).
- `crates/grus-eda/src/main.rs:2698` — the `cts` command calls
  `run_cts(..., &CtsConfig::default(), ...)`; `CtsArgs` (main.rs:547)
  exposes **no** buffer-list/root-buf/wire-layer override, so the
  sky130 defaults in `CtsConfig::default()`
  (`crates/grus-eda-core/src/cts/mod.rs:46-58`: `sky130_fd_sc_hd__clkbuf_{8,4,2}`,
  `clkbuf_16`, `wire_layer: "met2"`) are the only CLI-reachable
  configuration.
- `crates/grus-eda-core/src/cts/tree.rs:770-778` —
  `DUMMY_CANDIDATES`: seven hardcoded `sky130_fd_sc_hd__*` master
  names, a `const` with no config seam.
- `crates/grus-eda-core/src/readers/lef.rs:485` — site selection:
  `is_core && (site_name.is_empty() || site_id.eq_ignore_ascii_case("unithd"))`
  — a literal `unithd` override on top of first-CORE-site selection.
- `crates/grus-eda-core/src/drc/{width,spacing,enclosure,area}.rs` —
  hardcoded Magic/sky130 rule tables: `WIDTH_RULES` (13,
  width.rs:47-126), `SPACING_RULES` (20, spacing.rs:72-213),
  `ENCLOSURE_RULES` (9, enclosure.rs:78-151), `AREA_RULES`+`HOLE_RULES`
  (6+2, area.rs:34-79). Layer/cut/metal fields are sky130 names
  (`li1`, `mcon`, `met1`–`met5`, `via`, `via2`–`via4`). Bounds come
  from LEF, but **absent layers are silently skipped** — proven by
  `width.rs:524-535` (`test_check_width_skips_missing_layers`) and
  `area.rs:103` (`RuleReport.layer: Option<DrcLayer>`, "None when the
  rule's layer is absent"). On a differently-named PDK the tables
  vacuously check nothing.
- `crates/grus-eda-core/src/drt/graph.rs:421-439` —
  `hull_masked_layer`/`hull_host_open_layer` match routing-layer
  **names** `"li1" | "met1"` / `"met1"` — instance-hull OBS masking
  is keyed to sky130 layer names.
- `crates/grus-eda-core/src/congestion/guide.rs:64-65` —
  `signal_layer(tech_db, "met1", Horizontal)` / `"met2"` with a
  direction-based fallback (guide.rs:30-50).
- `crates/grus-eda-core/src/congestion/gcell.rs:169-184` — routing
  analysis skips `LayerId(0)` and applies per-index alphas
  (`0.30` for index 1 "met1", `0.20` for indices ≤5 "met2..met5") —
  calibrated on the sky130 6-layer stack; no token hit in code, only
  comments — a manual-audit finding.
- `crates/grus-eda-core/src/sta/parasitics.rs:737,968` — placement-RC
  pin attach uses `met1` as a variable name and
  `LayerId((tech.routing_layers.len() > 1) as u8)` — assumes
  `routing_layers[1]` is the first signal metal (index 0 = local
  interconnect).
- `crates/grus-eda-core/src/sta/analysis.rs:23,27` —
  `RD_SCALE: f64 = 3.0` (fitted, `3.01 × delay_slope`, CV 12% on
  shielded picorv32 arcs — sky130-centric evidence) and
  `WIRE_SLEW_FACTOR: f32 = LN_2 * 2.0` (OpenSTA wire-slew model);
  used at analysis.rs:405,1228,2312,2349 and cts/delay.rs:264,414.
- `crates/grus-eda-core/src/tech_db.rs:374-377` —
  `dbu_per_micron`, `site_name`, `site_width_dbu`,
  `site_height_dbu` fields; populated from LEF `UNITS`/`SITE`
  (lef.rs:439,484-489) — already input-driven; `main.rs` exposes a
  `site_name` CLI override (main.rs:1939-1942). These pre-registered
  tokens are mostly field accesses — expect many hits, classify
  carefully (likely `false-positive`/already-parameterized, not
  blockers).
- `crates/grus-eda-core/src/test_support.rs` — the whole file is
  `#[cfg(test)]`-gated (`lib.rs:19-20`); holds `PDK_ROOT` /
  `$HOME/.ciel` / `sky130A/libs.ref/sky130_fd_sc_hd` resolution —
  test-side only.
- Test-region mechanics (verified): nearly every `src/**/*.rs` file
  ends in `#[cfg(test)] mod tests { … }`; `main.rs:3418-3419`,
  `lib.rs:19-20`, and `sta/analysis.rs:9853-9854` use
  `#[cfg(test)] mod name;` file modules (`src/tests.rs`,
  `src/test_support.rs`, `sta/analysis/tests.rs`);
  `crates/grus-eda-core/tests/{drc,drt,irdrop,spef}.rs` are
  integration tests. `#[cfg(test)]` also gates individual items
  (e.g. `legalize.rs:286,581,587`, `analysis.rs:3000`) — the region
  classifier must not treat "everything after the first
  `#[cfg(test)]`" as test code.
- `crates/grus-eda-core/benches/liberty_cache.rs` contains sky130
  references but is **outside the spec's scan roots** — record as a
  documented exclusion, do not scan it.

## What runs vs what does not

**Runs** (all host-side, stdlib Python + cargo verify lanes):

1. `tests/designs/pdk_assumption_scan.py` — scans the three roots,
   classifies regions, matches the pre-registered families, checks
   row coverage, emits/verifies `pdk_assumption_census.json`.
2. `tests/designs/pdk_assumption_rows.json` — curated inventory
   (schema-validated by the scanner).
3. `tests/designs/pdk_assumption_census.json` — committed compact
   generated output (< 1 MB).
4. `docs/pdk-portability.md`,
   `kurena/tasks/pdk-sky130-assumption-inventory/design/census.md`,
   `docs/results/2026-12.md` entry, `docs/results.md` index update.

**Explicitly not run** (must appear in the results entry):

- Any production Rust change; `Cargo.toml`/`Cargo.lock` untouched.
- Any gf180mcuD/sg13g2 flow, STA, placement, routing, DRC, power, or
  IR-drop measurement — this ticket reads existing public evidence
  only.
- OpenSTA at all (GPL; not needed).
- PDK data or large generated artifacts committed.
- Any gf180mcu/sg13g2/multi-PDK support claim in README/status/docs.
- `crates/grus-eda-core/benches/` (outside scan roots).

## Files

- `tests/designs/pdk_assumption_scan.py` — scanner/coverage checker
- `tests/designs/pdk_assumption_rows.json` — curated inventory input
- `tests/designs/pdk_assumption_census.json` — committed compact output
- `docs/pdk-portability.md` — human-readable portability inventory
- `docs/results/2026-12.md` — dated verification entry (or current
  monthly shard if the ticket lands later)
- `docs/results.md` — month count + latest-entry list, same commit
- `kurena/tasks/pdk-sky130-assumption-inventory/design/` — these
  documents plus `census.md` (method + Q1–Q6 mapping, filled at
  implement)
