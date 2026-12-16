# Acceptance — pdk-sky130-assumption-inventory

- [ ] `tests/designs/pdk_assumption_scan.py` is committed, uses only the
      Python standard library, runs deterministically, and exits nonzero if
      any production/unknown raw hit is neither covered by a curated row nor
      explicitly classified as false-positive/test-only/documentation-only.
- [ ] The scanner covers the pre-registered sky130/library/site/cell/layer,
      via/rule-id, model-constant, site/DBU, and `PDK_ROOT` token families,
      and the exact matching plus inline-test region classification rules are
      recorded.
- [ ] `crates/grus-eda-core/tests/` hits are summarized separately as
      test-side coupling and are not counted as production blockers.
- [ ] `tests/designs/pdk_assumption_rows.json` uses stable ids and only the
      six required classes: `production-blocker`, `production-parameter`,
      `production-calibration`, `test-only`, `documentation-only`, and
      `false-positive`.
- [ ] `tests/designs/pdk_assumption_census.json` is compact (< 1 MB) and
      records scanned file counts, raw-hit counts by family/region/class,
      uncovered-hit count zero, and a deterministic compact list of
      production-relevant rows.
- [ ] The inventory explicitly classifies at least these known examples:
      the CLI sky130hd description, CTS sky130 buffer/dummy candidates, the
      LEF `unithd` site special case, the DRC sky130/Magic width-rule table,
      test-support sky130 PDK paths, `RD_SCALE`, and `WIRE_SLEW_FACTOR`.
- [ ] The manual audit covers the required LEF/tech-db, DRC, CTS, STA,
      parasitics, PDN, floorplan, placement, congestion, and CLI areas; each
      has either a row-backed finding or an explicit no-finding statement.
- [ ] `docs/pdk-portability.md` states what is already input-driven, what
      blocks gf180mcuD, what needs parameterization, what needs recalibration,
      and the smallest ordered follow-up tickets. It explicitly says this is
      not multi-PDK support.
- [ ] The design census answers all six pre-registered questions and maps
      each answer to rows/evidence rather than unsupported narrative.
- [ ] The monthly results-shard entry states exactly what was scanned, row
      and hit counts, manual-audit coverage, runtime, and what was not run.
      The `docs/results.md` count and latest-entry list are updated in the
      same commit.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status multi-PDK, gf180mcu, or sg13g2 support claim is added.
- [ ] No PDK data or large generated artifacts are committed.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
