# e5-cts-level-repair — Steps

Three commits, mirroring the `cts-pin-balance` precedent. Each lands
green on its own.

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

## Commit 2 — `feat:` `repair_clock_levels` pass (+ version bump)

- `tree.rs`: `repair_clock_levels`, `output_cap`, sibling grouping,
  `plan_dummies`/`apply_dummies`, call site in `run_cts`,
  `tree_buffers` census exclusion of dummy-shaped cells.
- `delay.rs` (maybe): export `pin_cap_rise` helper if the cap
  lookup isn't already reachable.
- `mod.rs`: constants (`REPAIR_MAX_PASSES`, `REPAIR_SKIP_NS`,
  `SPREAD_GUARD_NS`, `DUMMY_*`), `clkdmy_` naming, T2 assertion
  update (`clkbuf_` → `clkbuf_`|`clkdmy_`), any new unit tests.
- `Cargo.toml`: 0.17.2 → 0.17.3 (patch; additive feature).
- Regenerate `tests/designs/gcd/gcd.cts.ours.def` +
  `.report.json` **iff** gcd's tree changed; review the diff
  (expected: only `clkdmy_` components + their net memberships, or
  nothing if `REPAIR_SKIP_NS` holds); update
  `tests/designs/README.md` row.
- Re-measure everything (tests.md); re-pin floor constants
  downward-with-lineage only; name residuals.
- picorv32 artifacts are gitignored — regenerate ours via
  `tests/designs/generate_cts_ours.sh picorv32` (host release
  binary) before measuring; refs already committed.
- Verify: full workspace verify profile + clippy; emit-twice
  determinism; `test_cts_untouched_def_identical` green.

## Commit 3 — `docs:` results/status/e5-cts sync

- `docs/results.md`: before/after criterion-3 table (worst abs
  slack, `tns_max`, `mem_wdata[11]`, min_req/min_arr clusters),
  census/HPWL informational lines, CTS wall-time before/after,
  residual naming.
- `docs/status.md`: E5 row — criterion status + named residual.
- `docs/e5-cts.md`: §2 new pass, §3 schema note (`dummy_loads`
  populated), §5 gaps (dummy repair done; remaining gaps), §6
  numbers.
- `kurena` design docs already committed with the task; final
  read-through for stale claims.

## Ordering rationale

Diagnosis first because the operator choice (dummy equalization vs
targeted level padding vs nothing) depends on Q2's exposure
numbers — if criterion-3 diffs are slew-dominated, the honest
outcome is a smaller-scope commit 2 or a named residual, and we
want that decided by measurement, not hope.
