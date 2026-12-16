# sta-min-period-checks — overview

Implement Liberty `minimum_period` as an evaluated STA check family,
matching the committed measurement-only fixture
`tests/designs/sta_edge/min_period/` (merged at `23bb3c7`). Public
motivation: the gf180mcuD reader probe saw `grus-eda sta --strict`
exit 1 on `unsupported_arcs["Other"] = 70` — conditional scalar
`timing_type : minimum_period` arcs on flip-flop clock pins. This
ticket implements the check family; the gf180mcuD recheck is a
separate follow-up.

## Measured semantics (from `min_period.reference.json` + census.md)

Per sequential-cell (`ff()`) or latch (`latch()`) clock pin:

1. A scalar `rise_constraint` on a self-related `minimum_period` arc
   beats the pin-level `min_period` attribute regardless of magnitude
   (arc 0.5 beat attr 0.7 in the probe; committed `main`/`both`/`arcs`
   rows agree). No `max(attr, arc)`.
2. Duplicate conditional rise arcs group by **exact `when` expression
   text** in order of first occurrence; keep the first arc per group;
   the **first arc of the last distinct group** supplies the value
   (`u_lt/GATE_N`: 2.950@!D, 2.900@D, 2.850@!D → 2.900). Arcs without
   `when` form one group keyed by the empty string — unconditional
   duplicates are probe-only evidence, not committed-fixture evidence.
3. No usable rise arc → pin-level `min_period` attribute creates the
   row (`u_dfr/CLK_N` = 1.100 attr over inert fall arcs).
4. Fall-only `minimum_period` arcs never create a row without the
   attribute (`noattr`/`arcs` `u_dfr` row absent in all runs).
5. An arc carrying both rise and fall scalar tables reports the
   **rise** table (`both` `u_ff/CLK` = 0.900 over fall 0.800, attr
   1.000). Whether that distinguishes rise-table from a
   `max(rise, fall)`-only rule is NOT measured — do not claim it.
6. `actual` = the check pin's clock-domain period; `slack =
   actual - required`. Uncertainty, propagated clock delay, slews,
   derates do not enter (`viol_unc` ≡ `viol_nounc` ≡ `viol_prop`
   row-for-row).
7. Rows are an independent report family like `pulse_width_checks`:
   never in `endpoints`, WNS/TNS, violation counts, or critical paths.

Carrier rule (same as pulse-width, `sta-pulse-width-row`): only
`is_sequential || is_latch` cells participate. Only **self-related**
arcs participate — target pin and resolved `related_pin` are the same
pin. Mismatches and other carrier shapes are counted loudly, never
evaluated with invented semantics. Non-scalar constraint tables are
counted loudly, never evaluated.

## Approach

- **Liberty layer** (`lib_db.rs`, `readers/liberty.rs`): parse
  `timing_type : minimum_period` into `TimingType::MinimumPeriod`;
  pin-level `min_period` into `LibPin` (time-unit scaled); retain the
  raw `when` text on `LibTimingArc` for all arcs (order-preserving
  group key — never evaluated); bump `CACHE_VERSION` 9 → 10.
- **Analysis** (`sta/analysis.rs`): collect per-pin candidates in
  `build_graph` (arc dispatch arm + a pin-attribute scan), resolve the
  measured selection rule into a `required_ns` per pin, evaluate rows
  in a new `eval_min_period_checks` driven only by the per-pin
  `clock_domain` annotation (`u8::MAX` → named `NoClockDomain` skip,
  never the first SDC clock), expose
  `StaReport::min_period_checks`, merge corners by pin keeping
  smaller slack, count candidates in `total_endpoints`.
- **Reporting** (`sta/mod.rs`, `main.rs`): export the row type, add a
  `min-period checks:` stdout summary mirroring the pulse-width line;
  JSON rides `Serialize` automatically.
- **Tests**: parser unit tests, pure selection-rule unit tests, and
  integration tests that run `patch_min_period.py` into test scratch
  (never committed) and compare all 16 variant×scenario runs against
  `min_period.reference.json` at ≤ 1e-6 ns, plus scenario-invariance
  and ordinary-endpoint isolation assertions.
- **Docs/version**: `docs/e3-sta.md` measured-semantics note,
  `docs/results/2026-12.md` shard entry, `docs/architecture.md` struct
  fields, workspace patch bump `0.18.20` → `0.18.21`.

## Explicit non-claims (spec boundary)

No Boolean `when` evaluation, no unconditional-duplicate evidence
claim, no non-scalar constraint tables, no generated clocks, no
multi-clock min-period, no scan-specific coverage, no multi-PDK, no
gf180mcuD recheck, no folding into ordinary endpoints or `--strict`
cleanup by suppression.

## Files

- `crates/grus-eda-core/src/lib_db.rs`
- `crates/grus-eda-core/src/readers/liberty.rs`
- `crates/grus-eda-core/src/interner.rs` — test `LibPin`/`LibTimingArc`
  literals need the new fields (required though absent from the spec
  Files list; flagged here so the diff guard is not surprised)
- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/sta/mod.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/e3-sta.md`, `docs/architecture.md`, `docs/results/2026-12.md`
- `kurena/tasks/sta-min-period-checks/design/`
