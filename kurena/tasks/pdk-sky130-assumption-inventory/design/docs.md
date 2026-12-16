# Documentation deliverables

## `docs/pdk-portability.md` (new)

The human-readable current inventory. Required content per spec:

1. **Header + scope statement.** What this document is (the
   sky130-assumption census for the gf180mcuD track), the evidence
   pointers (`tests/designs/pdk_assumption_scan.py`,
   `pdk_assumption_rows.json`, `pdk_assumption_census.json`,
   `kurena/tasks/pdk-sky130-assumption-inventory/design/census.md`),
   and an explicit sentence: **this is not multi-PDK support** — it
   is a measurement of what would have to change, with gf180mcuD
   probes as the measuring stick.
2. **Already input-driven.** Surfaces that already take PDK data as
   input: LEF/DEF/Liberty/SDC/SPEF readers, `TechDb` fields
   (`dbu_per_micron`, `site_*`), `CtsConfig` injectability (fields
   are configurable even though defaults are sky130), the
   `site_name` CLI override, PDK paths via explicit args.
3. **Blocks gf180mcuD.** `production-blocker` rows: what the
   assumption is, where, and the expected gf180 failure mode
   (hard error vs silent mis-measure — call out the DRC silent-skip
   and the CTS unreachable-config cases explicitly).
4. **Needs parameterization.** `production-parameter` rows + the
   named per-PDK seam each suggests (e.g. site-selection policy,
   signal-layer resolution by role not name, rule-table source).
5. **Needs recalibration.** `production-calibration` rows: for each,
   the sky130-only evidence and the measurement plan required before
   reuse on another PDK (name the comparison, not just "re-measure").
6. **Test-side coupling.** Summary counts from the census
   (`test-only` hits by family/area) — explicitly not blockers.
7. **Ordered follow-up tickets.** The smallest ordered set that
   removes production blockers without a broad multi-PDK claim —
   one ticket ≈ one commit per AGENTS sizing; each names its rows.
8. **Not scanned / out of scope.** `benches/`, docs, non-Rust files;
   the boundary that this census covers `src/` +
   `grus-eda-core/tests/` only.

## `kurena/tasks/pdk-sky130-assumption-inventory/design/census.md` (new, implement stage)

Required by spec: "the detailed method and answer-to-question
mapping". Sections:

- **Method.** Scanner algorithm summary (file sets, lexer, region
  classifier, families incl. the `magic-rule-id` extraction
  command + set size, coverage rule, CLI modes), rows schema,
  census schema — concise, pointing at `scanner.md` for the full
  spec rather than duplicating it.
- **Measured results.** File counts, hit counts by
  family/region/class (copy the census aggregates), row counts by
  class, uncovered = 0, runtime, `input_revision`.
- **Q1–Q6 mapping.** Each pre-registered question → the row ids /
  census counters / audit areas that answer it. Answers must cite
  rows/evidence, not narrative.
- **Manual audit.** Per-area outcomes per `manual-audit.md`.
- **Not run.** Same list as the results entry.

## `docs/results/2026-12.md` (append dated entry)

House format (see existing entries — `###` level, em-dash):
`### YYYY-MM-DD — pdk-sky130-assumption-inventory: <one-line
outcome>` then prose
covering exactly:

- what was scanned (roots, file counts, family list summary);
- row counts by class and hit counts by region/class;
- manual-audit coverage (areas + finding/no-finding counts);
- runtime (scanner wall time; note it is a lexical scan, not a
  reference-tool comparison — no OpenROAD/OpenSTA run);
- verify lanes run (`cargo test --workspace --profile verify`,
  clippy `-D warnings` — expected pass counts; state them
  honestly);
- what was NOT run (the overview.md exclusion list);
- negative-proof note (checker shown to fail on an injected hit /
  removed row, then restored).

## `docs/results.md` (same commit)

- Month table: `2026-12` entry count +1 (verify with
  `rg -c "^#{2,3} 2026-" docs/results/2026-12.md` — do not trust the
  index's current number blindly).
- "Latest dated entries": append one bullet in the established
  style, newest at the end of the list.

## Explicit non-changes

- No edits to `README.md`, `docs/status.md`, `docs/roadmap.md`
  support claims — the spec forbids new gf180mcu/sg13g2/multi-PDK
  claims; `pdk-portability.md` carries the careful wording instead.
- No `Cargo.toml`/`Cargo.lock`, no `crates/*/src/*.rs` production
  edits (the scanner/rows/census/docs are the only payload).
