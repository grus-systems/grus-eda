# sta-min-period-checks: evaluated Liberty `minimum_period` checks

Implement `minimum_period` as an evaluated STA check family. The authoritative
semantics are the committed measurement-only fixture in
`tests/designs/sta_edge/min_period/` merged at `23bb3c7`; do not replace those
measurements with the older exploratory probe notes.

Public motivation: the gf180mcuD reader probe measured clean ordinary readers
and zero-wire endpoint agreement, but `grus-eda sta --strict` exits 1 because
`unsupported_arcs["Other"] = 70` out of 2,060 arcs. Public-input inspection
attributes those arcs to conditional scalar `timing_type : minimum_period`
arcs on flip-flop clock pins. The base sky130hd library has no such arcs, so
the committed synthetic sky130hd fixture is the regression input for the
selection semantics. This ticket implements the check family; the gf180mcuD
recheck is a separate follow-up ticket.

## Measured semantics to implement

For each sequential-cell or latch clock pin:

1. A scalar `rise_constraint` on a `minimum_period` timing arc takes
   precedence over the pin-level `min_period` attribute even when the pin
   attribute is larger. Do not implement `max(attr, arc)`.
2. For duplicate conditional rise arcs, group arcs by exact `when` expression
   text in order of first occurrence, keep the first arc in each group, and
   use the first arc of the last distinct `when` group. This refutes simple
   first-arc, later-arc, minimum, maximum, and middle-arc rules. Use the
   empty string as the group key for arcs without `when`, but do not claim
   that the unconditional-duplicate corner is committed-fixture evidence.
3. If no usable rise arc exists, a pin-level `min_period` attribute creates
   the row.
4. Fall-only `minimum_period` timing arcs do not create a row when the pin
   attribute is absent.
5. If the selected arc carries both rise and fall scalar tables, use the
   rise table. The fixture excludes attr-first, fall-first, and min-table
   selection; it does not by itself distinguish rise-table selection from a
   `max(rise, fall)`-only rule. Do not claim that residual as measured.
6. The actual value is the clock period. Clock uncertainty, propagated
   clock-network delay, slews, and derates do not affect it. Slack is
   `actual - required` (negative means violated).
7. Rows are a separate report family like `pulse_width_checks`: they must
   not enter ordinary endpoints, WNS/TNS, setup/hold violation counts, or
   critical paths.

The measured inputs use self-related arcs on the clock pin: the timing
arc's target pin is the scanned clock pin and its `related_pin` resolves to
that same pin. Only that shape is usable for row selection. Target/related
mismatches and other carrier shapes are outside the measured model; count
them loudly rather than silently inventing semantics for them.

## Implementation scope

- Parse `timing_type : minimum_period` into a distinct
  `TimingType::MinimumPeriod` instead of `Other`.
- Parse pin-level `min_period` into `LibPin`, scaled by the Liberty time
  unit like other time attributes.
- Retain enough exact `when` expression text (or an equivalent
  order-preserving grouping key) on `LibTimingArc` to implement the measured
  grouping rule. Do not evaluate the Boolean expression.
- Bump the Liberty cache format version because the serialized layout and
  `TimingType` discriminants change.
- Collect rows by scanning sequential/latch clock pins, not only by scanning
  arcs: the pin-attribute fallback can exist without a usable arc.
- For the first implementation, only scalar constraint tables are in scope.
  A non-scalar `minimum_period` constraint must be counted loudly as an
  unsupported shape rather than silently evaluated with unmeasured semantics.
- Select the actual period from the existing per-pin clock-domain
  annotation. If a check pin has no clock-domain annotation, emit no row and
  count a named skipped candidate rather than silently choosing the first
  SDC clock. Single-clock behavior is the measured scope; multi-clock
  correctness is not claimed.
- Evaluate one row per selected clock pin and expose it in `StaReport` as an
  independent sorted family (pin, actual, required, slack), following the
  `pulse_width_checks` integration pattern for construction, skipped-endpoint
  accounting, corner merge, JSON serialization, stdout summary, and strict
  accounting. Rows that exist in both setup/hold corner libraries merge by
  pin and keep the smaller slack; mismatched row sets are an error.
- Follow the existing sequential/latch carrier rule used by pulse-width
  checks. Non-sequential carriers are outside the measured model and must be
  counted rather than evaluated.
- Keep the fixture's ordinary endpoint behavior unchanged. This ticket must
  not alter setup/hold arrival or slack computation.

## Regression coverage

Add tests that prove the implementation can fail:

- Liberty parser unit coverage for `minimum_period`, pin-level `min_period`,
  exact `when` retention, scalar values, and cache round-trip behavior.
- Selection-rule unit coverage for arc-beats-larger-attr, first-in-each
  `when` group plus last-group selection, pin-attribute fallback, fall-only
  no-row behavior, and both-table rise selection.
- Integration coverage against `tests/designs/sta_edge/min_period/` using
  patched libraries generated into test scratch by the committed
  `patch_min_period.py`. The test must fail loudly if `python3`, the public
  sky130hd input library, or the committed reference JSON is missing. Do not
  commit patched library content.
- For every variant x violating scenario in the committed reference JSON
  (`main`, `noattr`, `both`, `arcs` x `viol_unc`, `viol_nounc`,
  `viol_prop`), compare the full row set, pin names, actual/required/slack,
  and signs against the golden. Use tolerance no looser than 1e-6 ns; these
  are scalar period/constraint values, not interpolated endpoints.
- For the nonviolating `ideal` scenario, compare the visible worst-row pin
  and values and assert that no row is violating. Do not claim full MET-row
  equality because OpenSTA does not enumerate MET rows.
- Assert the uncertainty and propagated-clock scenarios produce the same
  min-period rows as the no-uncertainty ideal-clock scenario.
- Assert min-period rows do not change ordinary endpoint counts, endpoint
  slacks, WNS/TNS, or setup/hold violation counts in the fixture.

## Documentation

- Update `docs/e3-sta.md` with the implemented measured semantics and the
  explicit exclusions. Keep it concise; do not claim general Boolean `when`
  evaluation, unconditional-duplicate evidence, non-scalar support,
  generated-clock support, multi-clock support, scan-specific coverage, or
  multi-PDK support.
- Add a dated monthly results-shard entry with exact commands, runtime,
  row counts, the fixture comparison result, and what was not run.
- Do not update README/status support claims beyond the narrow E3 semantic
  note. gf180mcuD claims belong to the separate recheck ticket after
  measurement.
- Bump the workspace patch version in the same commit as the functional
  change.

## Hard constraints / out of scope

- Public evidence only. No private design data and no private-review text.
- Do not commit PDK data or patched library copies.
- Do not silently upgrade LibreLane/Ciel/OpenROAD/OpenSTA versions.
- OpenSTA is GPL: use command output only; do not read or copy its source.
- No generated clocks, logic-state evaluation of `when`, non-scalar
  constraint-table semantics, or multi-clock min-period claims.
- No gf180mcuD recheck in this ticket; sequence it after this implementation.
- Do not fold min-period rows into ordinary endpoint reports or use them to
  make `--strict` clean without evaluation.

## Files

- `crates/grus-eda-core/src/lib_db.rs`
- `crates/grus-eda-core/src/readers/liberty.rs`
- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/sta/mod.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `Cargo.lock`
- `docs/e3-sta.md`
- `docs/results/2026-12.md` or the current monthly shard
- `kurena/tasks/sta-min-period-checks/design/`

## Verify

- `test-workspace`
- `clippy`
