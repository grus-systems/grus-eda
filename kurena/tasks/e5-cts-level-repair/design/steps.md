# e5-cts-level-repair — Steps

Three commits, mirroring the `cts-pin-balance` precedent. Each lands
green on its own.

**Revision 2** (review feedback): commit 2 gains the per-root
`scope_nets` filter, the `pub(super)`/`dummy_candidates`/
scalar-`repair_key` test surface, the named unit tests, and the
census assertions (`tests.md`); commit 3 gains the
`docs/e5-cts.md` §5 multi-clock residual bullet and §4 test-table
rows (`docs.md`). Commit 1 is unchanged — it already landed.

## Commit 1 — `test:` diagnosis instrumentation

- Extend `cts/mod.rs` `#[cfg(test)]` decomposition: per-pin
  `Δ = arrival_ours − arrival_ref` distribution (mean = level,
  p5/p50/p95/min/max = shape) and worst-K endpoint-field
  launch/capture clock-pin attribution (`diagnosis.md` Q1/Q2).
- Run on committed gcd + picorv32 fixtures; write numbers +
  interpretation into `docs/results.md` (new dated entry).
- No `src/` changes outside tests; no floor changes; no claims —
  measurements only.
- Verify: `cargo test --workspace --profile verify` green;
  clippy `-D warnings` green.

*(Landed as part of the implementation commit — `cts_level_diagnosis`
+ the 2026-12-02 results.md entry.)*

## Commit 2 — `feat:` `repair_clock_levels` pass (+ version bump)

- `tree.rs`: `repair_clock_levels`, `buffer_output_cap`, sibling
  grouping, `plan_dummies`/`apply_dummy`, call site in `run_cts`,
  `tree_buffers` census exclusion of dummy-shaped cells.
- `tree.rs` revision-2 additions: `plan_dummies` `scope_nets`
  param fed from `initial.delays.nets` (per-root scoping —
  `repair.md`), `dummy_candidates(tech, lib)` extraction,
  `repair_key` scalar signature, `pub(super)` on the test surface,
  doc comments stating the scoping contract.
- `delay.rs`: `sink_cap_rise` → `pub(crate)` (already landed);
  `buffer_shape` already `pub(crate)`; `ClockPinDelays.nets` loses
  its test-only `allow(dead_code)` (revision-2 scoping reads it).
- `mod.rs`: constants (`REPAIR_MAX_PASSES`, `REPAIR_SKIP_NS`,
  `SPREAD_GUARD_NS`, `DUMMY_*`), `clkdmy_` naming, T2 assertion
  update (`clkbuf_` → `clkbuf_`|`clkdmy_`), unit tests
  (`test_cts_repair_key`, `test_cts_plan_dummies_gcd`,
  `test_cts_plan_dummies_scope`, `test_cts_apply_dummy`,
  `cts_inserted_cells` helper), `test_cts_census_picorv32`
  dummy-census assertions, gcd `dummy_loads`-empty assertion,
  any floor-constant re-pins with lineage.
- `Cargo.toml`: 0.17.2 → 0.17.3 (patch; additive feature).
- Regenerate `tests/designs/gcd/gcd.cts.ours.def` +
  `.report.json` **iff** gcd's tree changed; review the diff
  (expected: only `clkdmy_` components + their net memberships, or
  nothing if `REPAIR_SKIP_NS` holds); update
  `tests/designs/README.md` row. *(Landed: nothing — skip held,
  committed DEF byte-identical.)*
- Re-measure everything (tests.md); re-pin floor constants
  downward-with-lineage only (the accepted `arr_abs_ns`
  0.095 → 0.096 exception recorded); name residuals.
- picorv32 artifacts are gitignored — regenerate ours via
  `tests/designs/generate_cts_ours.sh picorv32` (host release
  binary) before measuring; refs already committed.
- Verify: full workspace verify profile + clippy; emit-twice
  determinism; `test_cts_untouched_def_identical` green; each new
  unit test's prove-it-red break recorded in results.md.

## Commit 3 — `docs:` results/status/e5-cts sync

- `docs/results.md`: before/after criterion-3 table (worst abs
  slack, `tns_max`, `mem_wdata[11]`, min_req/min_arr clusters),
  census/HPWL informational lines, CTS wall-time before/after,
  residual naming, unit-test prove-it-red record.
- `docs/status.md`: E5 row — criterion status + named residual.
- `docs/e5-cts.md`: §2.9 pass description **including per-root
  scoping**; §3 schema note (`dummy_loads` populated);
  §4 test-table rows for the new unit tests + census assertions;
  §5 gaps — dummy repair done, **multi-clock scoping residual
  named explicitly** (global legalization + unit-test-only
  verification, `repair.md` "Per-root scoping"), wire-cap
  exclusion + bounded-level caveats kept, `_1145x` engine axis
  stays named out-of-scope; §6 numbers.
- `kurena` design docs already committed with the task; final
  read-through for stale claims.

## Ordering rationale

Diagnosis first because the operator choice (dummy equalization vs
targeted level padding vs nothing) depends on Q2's exposure
numbers — if criterion-3 diffs are slew-dominated, the honest
outcome is a smaller-scope commit 2 or a named residual, and we
want that decided by measurement, not hope. Revision 2 does not
change the ordering; it makes commit 2's test surface and the
scoping invariant explicit before implementation continues.
