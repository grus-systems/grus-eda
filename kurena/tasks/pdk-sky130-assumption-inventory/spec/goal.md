# pdk-sky130-assumption-inventory: measurement-only production portability census

Inventory the sky130-specific assumptions in grus-eda's production source
that matter for the gf180mcuD portability track. This is the next bounded
step after `pdk-gf180-scoping`, `pdk-gf180-reader-probe`, and
`pdk-gf180-min-period-recheck`: those tickets showed that the public
gf180mcuD artifacts can be generated, read, and zero-wire-timed for gcd, but
they did not audit the production implementation for hidden sky130 coupling.

This ticket is measurement and documentation only. Do not implement a PDK
abstraction, do not patch production Rust to make the inventory cleaner, and
do not claim gf180mcu, sg13g2, or multi-PDK support.

## Public baseline facts

- `docs/roadmap.md` names this inventory as part of the second-public-PDK
  track after artifact generation and reader/STA probing.
- The gf180mcuD probes are measurement-only evidence, not support claims.
- Known examples already visible in production source include the CLI
  description `Physical-design research toolkit for sky130hd`, hardcoded
  sky130 buffer names in the CTS level-repair candidate list, the `unithd`
  special case in LEF site selection, and the sky130/Magic width-rule table
  in DRC. These examples must be classified, not assumed to be the complete
  list.
- `RD_SCALE` and `WIRE_SLEW_FACTOR` are production timing-model constants
  whose validation evidence is currently sky130-centric even though their
  names are not sky130 strings. The audit must distinguish such calibration
  risks from literal string coupling.

## Pre-registered questions

1. Which production-source assumptions are literal sky130/sky130hd library,
   cell, layer, via, site, rule-name, or PDK-path couplings?
2. Which production behavior would block or mis-measure gf180mcuD even
   though the gf180mcuD reader and zero-wire STA probes already run?
3. Which assumptions are not immediate blockers but require parameterization
   or a named per-PDK configuration seam?
4. Which constants or heuristics are algorithmically generic but calibrated
   or validated only against sky130 evidence, and therefore require a
   measurement plan rather than blind reuse?
5. Which hits are test-only, documentation-only, comments, examples, or
   false positives rather than production behavior?
6. What is the smallest ordered set of follow-up tickets that would remove
   the production blockers without making a broad multi-PDK claim?

## Required inventory shape

- Add a committed Python standard-library-only scanner/coverage checker at
  `tests/designs/pdk_assumption_scan.py`.
- Scan `crates/grus-eda/src/**/*.rs` and `crates/grus-eda-core/src/**/*.rs`.
  Also scan `crates/grus-eda-core/tests/**/*.rs` only to summarize test-side
  coupling; integration-test hits must not be counted as production blockers.
- The initial lexical census must cover at least these case-insensitive
  token/regex families, with exact matching rules recorded in the output:
  - `sky130`, `sky130_fd_sc_hd`, `unithd`, `libs.ref`, `tt_025C_1v80`
  - standard-cell/name fragments `clkbuf`, `clkinv`, `clkdlybuf`
  - sky130 layer/cut names as word-like tokens: `li1`, `mcon`, `met1`,
    `met2`, `met3`, `met4`, `met5`, `via`, `via2`, `via3`, `via4`, `via5`
  - sky130/Magic rule ids seen in the DRC tables, including `li.c1`, `li.1`,
    `li.7`, `mcon.1`, `met1.1`, `met2.1`, `met3.1`, `met4.1`, `met5.1`,
    `via.1a`, `via2.1a`, and `via3.1`
  - model/config identifiers `RD_SCALE`, `WIRE_SLEW_FACTOR`,
    `dbu_per_micron`, `site_name`, `site_width_dbu`, `site_height_dbu`, and
    `PDK_ROOT`
- The scanner may be conservative. False-positive raw hits are acceptable,
  but every raw hit in production or unknown region must either be covered
  by a curated inventory row or explicitly grouped as false-positive /
  test-only / documentation-only. Uncovered production/unknown hits must
  make the checker fail.
- Use a documented, deterministic region classifier for inline `#[cfg(test)]`
  modules. If precise Rust parsing is out of scope, use a conservative brace
  or prefix heuristic and label uncertain regions `unknown`; never silently
  treat unknown production code as test-only.
- Add a curated machine-readable inventory input at
  `tests/designs/pdk_assumption_rows.json`. Each row must include a stable
  id, path or path glob, matching token/pattern or symbol, classification,
  portability effect, gf180mcuD impact, evidence lines or symbols, and the
  recommended follow-up seam. Classes must be one of:
  - `production-blocker`
  - `production-parameter`
  - `production-calibration`
  - `test-only`
  - `documentation-only`
  - `false-positive`
- Add the committed generated compact output
  `tests/designs/pdk_assumption_census.json` (well under 1 MB) recording scan
  timestamp-independent input revision if available, scanned file counts,
  raw-hit counts by family/region/classification, uncovered-hit count, and a
  deterministic compact list of production-relevant rows. Do not commit a
  large line-by-line dump.
- Add `docs/pdk-portability.md` as the human-readable current inventory:
  what is already input-driven, what blocks gf180mcuD, what needs
  parameterization, what needs recalibration, and the ordered follow-up
  tickets. It must explicitly say this is not multi-PDK support.
- Record the detailed method and answer-to-question mapping in
  `kurena/tasks/pdk-sky130-assumption-inventory/design/census.md`.
- Add a dated entry in `docs/results/2026-12.md` (or the current monthly
  shard if the ticket lands later) stating exactly what was scanned, the row
  and hit counts, what was manually audited, and what was not run.

## Required manual audit scope

The lexical scan alone is not sufficient. Manually audit at least these
production areas for structural PDK assumptions even when they contain no
`sky130` string, and record either a finding or an explicit no-finding:

- `crates/grus-eda-core/src/readers/lef.rs` and `tech_db.rs`: site selection,
  DBU assumptions, routing/cut layer ordering, layer defaults.
- `crates/grus-eda-core/src/drc/`: whether rule identities, layer names, or
  Magic rule-name strings are hardcoded beyond LEF-derived bounds.
- `crates/grus-eda-core/src/cts/`: buffer/inverter candidate families,
  clock-tree cell-shape assumptions, and level-repair dummy candidates.
- `crates/grus-eda-core/src/sta/analysis.rs` and `sta/parasitics.rs`:
  fitted constants, zero-wire/RC model assumptions, layer-independent RC
  treatment, and validation-only sky130 coupling.
- `crates/grus-eda-core/src/pdn/`: first-routing-layer conventions and power
  rail/layer naming assumptions.
- `crates/grus-eda-core/src/floorplan.rs`, `placement/`, and `congestion/`:
  site/row/layer assumptions that are inputs versus hardcoded policy.
- `crates/grus-eda/src/main.rs`: CLI defaults, help text, design/PDK path
  discovery, and stage availability assumptions.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Any production Rust change, including parameterizing a discovered blocker.
- Any CLI configuration change or multi-PDK abstraction.
- Any new gf180mcuD flow, STA, placement, routing, power, CTS, DRC, or IR
  measurement beyond reading existing public evidence.
- Any change to reference-tool versions or PDK acquisition.
- Any gf180mcu, sg13g2, or multi-PDK support claim in README or status docs.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not edit production Rust files, `Cargo.toml`, or `Cargo.lock`.
- Python scanner/checker must use only the standard library.
- Do not silently drop ambiguous hits; classify or fail loudly.
- OpenSTA is GPL: do not read or copy its source. This ticket should not
  need to run OpenSTA at all.

## Files

- `tests/designs/pdk_assumption_scan.py`
- `tests/designs/pdk_assumption_rows.json`
- `tests/designs/pdk_assumption_census.json`
- `docs/pdk-portability.md`
- `docs/results/2026-12.md` or the current monthly shard
- `docs/results.md` only to keep the month count and latest-entry list in
  the same commit, as required by the index rules
- `kurena/tasks/pdk-sky130-assumption-inventory/design/`

## Verify

- `test-workspace`
- `clippy`
