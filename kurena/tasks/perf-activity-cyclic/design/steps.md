# perf-activity-cyclic — implementation order and gates

## Step 0 — Preconditions and baseline

- Clean worktree on `kurena/perf-activity-cyclic`; confirm
  `tests/designs/picorv32/picorv32.placed.def` and the PDK exist
  (loud-fail if not — regenerate via `generate_ref.sh`, never skip).
- `cargo build -p grus-eda` (debug) on the clean tree;
  `cargo test --workspace --profile verify` green baseline (record
  test counts for the results entry).
- Baseline measurements per [`measurement.md`](measurement.md):
  REPS=3 picorv32 + gcd debug `power` runs with
  `GRUS_PHASE_TIMING=1`; save `power --json` outputs for picorv32 +
  gcd (+ microbench set) as `/tmp/*.before.json` for the `cmp` gate.

## Step 1 — Profile (ephemeral, uncommitted)

Apply the [`profile.md`](profile.md) instrumentation to
`activity.rs` as a local patch (`GRUS_CYCLIC_PROFILE=<path>` gated).
Run picorv32 + gcd debug `power`; save `/tmp/cyc-*.txt` and
`/tmp/cyclic-profile.patch`. Revert the file.

Gate: numbers recorded; decision rules applied; `overview.md` /
`decision.md` updated with the actuals (evals split, change-density
decay, dirty_next/live, level widths, unique-function count). If
rule 1 fires (eval model wrong) or rule 2/3 gate a contingent
mechanism in, adjust scope before coding.

## Step 2 — Implement O1 (compiled evaluators)

Per [`mechanism.md`](mechanism.md):

1. `bool_expr.rs`: extract `sensitivity`'s diff construction into a
   shared helper; add `CompiledExpr` (arena `Leaf`/`Split`),
   `of_prob`/`of_sensitivity` with `MAX_OPS`-equivalent budgets, `eval`;
   `#[cfg(test)]` equivalence battery.
2. `activity.rs`: `CombFunc.compiled` field, `comb_function_table`
   `Rc` cache keyed on the function `SymbolId`, `eval_producer`
   dispatch with per-call fallback; add
   `timing::phase("power.activity.cyclic")` at the top of
   `cyclic_fixed_point` (env-gated, zero-cost when off) so the
   before/after phase wall is durable without the ephemeral patch.
3. Contingent O2/O3 **only** if Step-1 gates opened them — each is a
   separate commit-sized increment; do not bundle.

Gate: `cargo test -p grus-eda-core --lib bool_expr::` +
`--lib power::` green; `cargo clippy --workspace --all-targets --
-D warnings` clean.

## Step 3 — Verification battery

Per [`verification.md`](verification.md), in order:

1. `power --json` `cmp` picorv32 + gcd (+ microbench set) before vs
   after binaries — must be byte-identical;
2. `cyclic_unconverged` counts confirmed (5922 / 0);
3. repeat-run determinism `cmp`;
4. fail-proof mutation → red → restore → green;
5. `cargo test --workspace --profile verify` full gate.

## Step 4 — Measure, record, commit

- After-build debug `power` runs (REPS=3, same session discipline as
  Step 0) + `test_n7_power_decomposition` if feasible; fill the
  [`measurement.md`](measurement.md) skeleton into `docs/results.md`
  verbatim numbers.
- Update `docs/status.md` (N7 residuals: runtime follow-up retired,
  overshoot residual re-stated unchanged) and `docs/roadmap.md`
  (N8 list + item-3 note).
- Bump `[workspace.package] version` `0.18.3` → `0.18.4` in root
  `Cargo.toml` (+ `Cargo.lock`) in the functional commit.
- Commit(s): functional change + tests + docs + bump; stage explicit
  paths only (never `git add -A`); design docs under
  `kurena/tasks/perf-activity-cyclic/design/` ride along. Do **not**
  commit `/tmp` artifacts, the profile patch, or regenerated
  gitignored DEFs.

## Failure handling

- **Identity break** (`cmp` or goldens red): the bit-identity
  argument has a hole — find it (most likely suspects: op-order in
  `eval`, `diff_i` divergence, `p` indexing vs var order, ops-budget
  edge). Do not widen tolerances; fix or revert to fallback-only.
- **Profile contradicts the cost model** (evals ≪ expected): re-open
  mechanism choice per `decision.md`; the wall may sit outside the
  sweep loop — measure before coding more.
- **O1 lands but misses the bar**: evaluate gated O2/O3 per
  `decision.md`; if neither gates in, record the achieved speedup
  honestly and re-state the residual bound — a partial win is still
  a landed ticket if identity holds.
- **picorv32.placed.def missing**: regenerate via
  `tests/designs/picorv32/generate_ref.sh`; never substitute another
  DEF for the baseline comparison.

## Files

- `crates/grus-eda-core/src/bool_expr.rs`
- `crates/grus-eda-core/src/activity.rs`
- `docs/results.md`
- `docs/status.md`
- `docs/roadmap.md`
- `Cargo.toml`
- `Cargo.lock`
- `kurena/tasks/perf-activity-cyclic/design/`
