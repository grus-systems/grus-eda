# Implementation steps

Ordered so each step compiles and tests before the next begins.
One commit at the end (kurena ticket ≈ one commit); version bump
rides the same commit.

## 1. Liberty data model + parser

`lib_db.rs`: `TimingType::MinimumPeriod`, `LibPin.min_period`,
`LibTimingArc.when` (doc comments as in `liberty.md`).

`readers/liberty.rs`:
- `parse_timing_type` arm.
- `CACHE_VERSION` 9 → 10 + comment.
- `RawArc` struct replacing the arc tuples through
  `parse_timing_body` → `pin_arcs` → `pending_arcs` →
  `LibTimingArc`; `when` captured in the attribute loop.
- `min_period` pin attribute in `parse_pin_body` (time-unit scaled);
  `None` on `IQ`/`IQ_N` placeholders.
- Fix every struct literal the compiler flags (`interner.rs`,
  `analysis/tests.rs`).

Verify: `cargo check -p grus-eda-core` + the new liberty unit tests
(§liberty.md tests 1–4). Parser tests must pass before analysis work.

## 2. Candidate collection in `build_graph`

`analysis.rs`:
- `MinPeriodCheck` struct + `TimingGraph.min_period_checks` field.
- `mp_arcs`/`mp_attrs` locals; `TimingType::MinimumPeriod` dispatch
  arm placed immediately after `MinPulseWidth` (before the latch arm).
- Pin-attribute scan loop + union resolution into
  `graph.min_period_checks`.
- Pure helpers `min_period_usable_rise`,
  `min_period_arc_has_non_scalar`, `select_min_period_required`.
- `SkipReport.min_period_unsupported` + all five method wirings
  (`nonzero`, `arcs_skipped`, `is_clean`, both merge paths).
- `EndpointKind::MinPeriod`, `SkipReason::NoClockDomain`.

Verify: `cargo check` + selection unit tests (§tests.md cases 1–9).
At this point `min_period_checks` is populated but nothing reads it —
add a temporary `debug_assert!` or just proceed; the isolation test
later proves non-interference.

## 3. Evaluation + report plumbing

`analysis.rs`:
- `MinPeriodCheckReport` struct + `StaReport.min_period_checks`.
- `eval_min_period_checks` + `min_period_row_count`.
- `collect_endpoints` 4-tuple + `EvalOutcome.min_period_rows` +
  `eval_sta` forwarding.
- `run_sta_partitioned` merged-path call next to pulse (~L6612).
- `assemble_sta_report` param + sort + field.
- `total_endpoints` `+ min_period_row_count(graph)` at both sites.
- `merge_min_period_rows` + `merge_corner_reports` wiring.

`sta/mod.rs`: export `MinPeriodCheckReport`.

Verify: `cargo check` + `cargo test -p grus-eda-core sta::` — all
existing STA tests must stay green (proves the plumbing didn't leak
into endpoints).

## 4. CLI summary

`main.rs`: `min-period checks:` line after the pulse block.

Verify: `cargo check --workspace`.

## 5. Integration tests

`analysis/tests.rs`: `min_period_lib`/`min_period_run` helpers + the
16-run golden comparison + scenario invariance + unsupported-shape
silence + isolation test (§tests.md).

Verify: `cargo test -p grus-eda-core --profile verify
sta::analysis::tests::min_period` (and the full sta suite). Requires
the sky130 PDK (`PDK_ROOT`/`~/.ciel`) — same prerequisite as every
`sta_edge` test; missing inputs panic loudly by design.

## 6. Mutation check (AGENTS §7.7)

Break → confirm red → restore, per §tests.md. Record mutations tried.

## 7. Docs + version

- `docs/e3-sta.md`: extend the check-family note (~L284–291) and add a
  compact measured-semantics paragraph for `minimum_period` —
  arc-beats-attr, `when`-text grouping (first-per-group, last group
  wins), attr fallback, fall-only inert, both-table → rise (without
  claiming rise-vs-max distinction), domain-period actual, separate
  report family, exclusions (no Boolean `when`, no non-scalar, no
  generated/multi-clock, sequential/latch carriers, self-related
  arcs only).
- `docs/architecture.md`: `LibPin.min_period`, `LibTimingArc.when`,
  `TimingType::MinimumPeriod`, `MinPeriodCheckReport` /
  `StaReport.min_period_checks` field lists.
- `docs/results/2026-12.md`: dated entry — commands run, runtime,
  row counts (30 golden `rows` + 16 `worst_row`; our side: per-run
  counts), tolerance used, mutation checks, what was not run.
- `Cargo.toml` `[workspace.package]` `0.18.20` → `0.18.21`;
  `cargo check` regenerates `Cargo.lock`.
- Do **not** touch `docs/status.md`, `docs/results.md` index,
  `README.md` — no support-claim changes beyond the E3 note.

## 8. Full verification

```
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --profile verify
```

Then `kurena push` flow continues to verify/review stages.

## Files

- `crates/grus-eda-core/src/lib_db.rs`
- `crates/grus-eda-core/src/readers/liberty.rs`
- `crates/grus-eda-core/src/interner.rs`
- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/sta/mod.rs`
- `crates/grus-eda/src/main.rs`
- `Cargo.toml`, `Cargo.lock`
- `docs/e3-sta.md`, `docs/architecture.md`, `docs/results/2026-12.md`
