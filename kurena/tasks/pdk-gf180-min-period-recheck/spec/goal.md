# pdk-gf180-min-period-recheck: measurement-only gf180mcuD min-period recheck

Measure what the merged `minimum_period` STA implementation changes on the
public gf180mcuD gcd artifacts. This is the third bounded step toward a
second public PDK, after `pdk-gf180-scoping` and `pdk-gf180-reader-probe`.
It is measurement only: do not implement production PDK abstraction, do not
patch production Rust to make the probe pass, and do not claim gf180mcu or
multi-PDK support.

Public baseline facts from the committed reader-probe census:

- Before the `minimum_period` implementation, zero-wire STA completed with
  53 ordinary endpoints, setup WNS -1.569913 ns / TNS -47.394142 ns, 45
  setup violations, no hold violations, and 140 pulse-width checks.
- The same run had `unsupported_arcs["Other"] = 70`; `sta --strict` exited
  1 with `Error: strict: the run skipped inputs; see the summary above`.
- Those 70 arcs are two conditional `minimum_period` arcs on each of the 35
  flip-flop clock pins in the gcd DEF.
- The pre-change zero-wire endpoint set matched the OpenSTA/OpenROAD
  reference 53/53, with all compared fields inside the measuring-stick
  tolerance `max(5 ps, 1%)`; the largest report-level difference was below
  0.01 ps and the largest endpoint field difference below 0.21 ps.
- The merged production implementation is measured against the committed
  synthetic sky130 `tests/designs/sta_edge/min_period/` fixture. This ticket
  does not re-litigate that fixture; it measures the real gf180mcuD input.

The normal gcd SDC clock period is 5 ns, so the gf180mcuD min-period rows
are expected to be MET in the normal run. OpenSTA's
`report_check_types -min_period` output does not enumerate every MET row.
To make a full-row comparison possible, add a separate enumerating probe
that uses a scratch copy of the SDC with only the `create_clock` period
changed from 5 ns to 1 ns. At 1 ns the library minimum-period constraints
violate, so `report_check_types -min_period -violators -digits 6` can
enumerate the rows in the pinned reference tool.

## Pre-registered questions

1. Do `unsupported_arcs["Other"]` and `skipped.min_period_unsupported`
   become empty on the real gf180mcuD input? If not, record the exact
   remaining counts and shapes.
2. How many min-period rows are emitted at the normal 5 ns clock period,
   how many violate, and what are the compact distributions of actual,
   required, slack, pin, and cell-derived required values? Do the rows stay
   out of ordinary endpoints, WNS/TNS, setup/hold violation counts, and
   critical paths?
3. Does endpoint accounting include the min-period rows as candidates
   (`total_endpoints` compared with ordinary endpoints + pulse-width rows +
   min-period rows)? Record the arithmetic rather than inferring it.
4. Does `sta --strict` now exit 0? If it still exits nonzero, record the
   first error and the complete relevant skip counts.
5. Does the zero-wire endpoint comparison against the OpenSTA/OpenROAD
   reference regress relative to the pre-change baseline: endpoint-set
   equality, report-level differences, per-field differences, and counts
   within `max(5 ps, 1%)`?
6. On the separate 1 ns enumerating copy, does the full grus-eda min-period
   row set match the pinned reference tool's full violated-row set in pins,
   actual/period, required/min-period, slack, and violation signs within
   1e-6 ns?

## Required probe shape

- Extend the committed `tests/designs/gf180mcu/reader_probe.sh` and
  `tests/designs/gf180mcu/emit_reader_probe.py` harness rather than adding a
  parallel one-off harness.
- Preserve the existing artifact-hash reuse/regeneration behavior and the
  existing independent reader probes. Do not rewrite `census.json` merely to
  update timestamps.
- Add a committed, deterministic generation step for a scratch SDC under
  gitignored `tests/designs/gf180mcu/runs/reader-probe/`:
  - read the pinned final `runs/probe/final/sdc/gcd.sdc`;
  - replace exactly one `create_clock` period `5.0000` with `1.0000` (or the
    exact equivalent single occurrence in that pinned file);
  - fail loudly if zero or multiple replacements would be made;
  - record the source/transformed paths and hashes in the compact census.
- Add a grus-eda zero-wire STA probe using that transformed SDC, without
  `--strict`, writing its full JSON only under gitignored `runs/`. This probe
  is for min-period enumeration; do not use its ordinary endpoint slacks as
  a regression baseline.
- Extend the OpenSTA/OpenROAD reference phase so that, independently of the
  normal endpoint reference, it reads the same public inputs plus the
  transformed SDC and captures
  `report_check_types -min_period -violators -digits 6` command output.
  Parse the emitted table into a small reference JSON under gitignored
  `runs/`; keep the command, exit code, runtime, log path, and parse status.
  OpenSTA is GPL: use command output only.
- Parse the new CLI `min-period checks: N (M violating)` summary when
  present, but treat the JSON report as authoritative for row data.
- Extend the compact `reader_probe_census.json` with a small `min_period`
  section containing:
  - normal-run row count, violating count, min/max and distinct-value
    distributions for actual/required/slack, and up to 20 representative
    rows sorted deterministically;
  - `unsupported_arcs`, `recognized_check_arcs`,
    `min_period_unsupported`, unresolved/skip counts relevant to strict;
  - the endpoint-accounting arithmetic described above;
  - strict exit code and first error or a null/absent error when it passes;
  - transformed-SDC provenance and hashes;
  - reference comparison outcome, row-set counts/differences, per-field
    maxima, count within 1e-6 ns, and up to 20 divergences.
- Do not commit full min-period tables beyond the compact representative
  rows/divergences; full JSON and logs stay ignored.
- Record details in `kurena/tasks/pdk-gf180-min-period-recheck/design/` and
  a dated entry in `docs/results/2026-12.md` (or the current monthly shard
  if the ticket lands later).

## Comparison rules

- Treat row pin names as strings; report missing/extra rows before numeric
  comparison.
- Map reference `period_ns` to grus-eda `actual_ns` and reference
  `min_period_ns` to grus-eda `required_ns`; compare slack directly.
- Use absolute tolerance no looser than 1e-6 ns for actual, required, and
  slack in the 1 ns enumerating comparison.
- Require every compared row in the 1 ns reference run to be violating;
  report any MET row in that comparison as a finding rather than silently
  dropping it.
- Do not claim full MET-row equality for the normal 5 ns run; the reference
  tool exposes only the worst MET row there. The normal run is a count and
  independence measurement.
- Compare the ordinary zero-wire endpoint report exactly as the existing
  reader probe does. The min-period implementation must not weaken that
  comparison or convert an adverse regression into a pass claim.

## Follow-up boundary

Out of scope for this ticket and requiring separate specs:

- Any production Rust change, including parser or STA fixes for newly
  discovered mismatches.
- Multi-corner STA, placement/guide RC parasitics, SPEF, routing, DRC,
  power, CTS, or IR-drop measurements.
- Inventorying or removing sky130-specific assumptions in production source.
- Multi-PDK command-line or configuration abstractions.
- Any gf180mcu, sg13g2, or multi-PDK support claim in README or status docs.

## Hard constraints

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or large generated artifacts.
- Do not edit production Rust code, `Cargo.toml`, or `Cargo.lock`.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: use command output only; do not read or copy its source.

## Files

- `tests/designs/gf180mcu/reader_probe.sh`
- `tests/designs/gf180mcu/emit_reader_probe.py`
- `tests/designs/gf180mcu/reader_probe_census.json`
- `tests/designs/README.md` only if the probe inventory entry needs a precise
  cross-reference
- `kurena/tasks/pdk-gf180-min-period-recheck/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `test-workspace`
- `clippy`
