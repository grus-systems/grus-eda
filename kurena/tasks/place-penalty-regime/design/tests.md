# place-penalty-regime — Test plan

## Existing tests that must move

All five `iterations < 300` assertions encode the old geometric-growth
regime's speed and must be updated to the new budget — convergence
itself (`converged`, `final_overflow <= stop`) is the real gate:

- `nesterov.rs::test_gcd_nesterov_global_placement` (~line 430):
  `res.iterations < 300` → assert against the new default budget
  (e.g. `res.iterations <= NesterovConfig::default().max_iters`, which
  `converged` already implies — keep an explicit bound only if it adds
  information, otherwise assert `converged` and record the measured
  count). `initial_overflow > 0.30` is pre-loop and must not change.
  `final_hpwl_um < 5000.0` is re-measured; tighten or keep at the
  measured value with margin, do not widen blindly.
- `legalize.rs::test_{aes,jpeg,ibex,picorv32}_place_and_legalize`
  (~lines 2368, 2431, 2494, 2557): `gp_res.converged &&
  gp_res.iterations < 300` → same treatment. The
  `gap.abs() <= 0.05` legalized-HPWL-vs-OpenROAD assertion is
  **unchanged** — it is the E2 done-when gate. picorv32 currently sits
  at +4.46%; a regression past +5% is a finding to surface in the
  commit/results entry (and likely a factor-tuning trigger per
  `regime.md`), never a tolerance to relax in this ticket.
- `legalize.rs::test_gcd_place_and_legalize`: no iteration assertion;
  only the 5% HPWL bound applies.

## Existing tests that must not change

- `nesterov.rs::test_convergence_accounting_iteration_limit` and
  `test_convergence_accounting_initial_overflow_satisfies_stop` —
  synthetic design, explicit `max_iters`/`stop_overflow`; the regime
  change does not alter the accounting paths they pin.
- `nesterov.rs::test_run_nesterov_placement_with_diag_matches_undagged`
  — asserts the diag pass is read-only; unaffected structurally.
- `tests.rs::cli_place_diag_json` — asserts schema_version, phase keys,
  `global_placement.total_hpwl_um == solver.final_hpwl_um`, and a
  byte-identical DEF with/without `--diag-json`. The `boundary` strings
  and schema are unchanged; `solver.iterations` is emitted but not
  value-asserted.
- All `density.rs` / `wirelength.rs` / `b2b.rs` unit tests — those
  modules are untouched.
- `borrow_cone_census_latchscale` /
  `borrow_event_cap_sensitivity_latchscale` (STA, active tests) —
  placement-agnostic assertions over the regenerated golden; expected
  green, run to confirm.

## New tests

None required by the spec. The regime is behavioral: convergence,
iteration budget, determinism, and the golden DEF are the coverage.
(A test asserting "lambda stays fixed" is not observable through the
public result; do not add solver-internal hooks for it.)

## Golden regeneration

Only one committed artifact is produced by `grus-eda place`:

- `tests/designs/latchscale/latchscale_s1.placed.def`

Procedure (same as `place-b2b-initial`):

1. `tests/designs/latchscale/latchscale_s1.{synth.v,synth.json,
   floorplan.def}` and `runs/` are all gitignored and absent in a fresh
   worktree — run the full `tests/designs/latchscale/generate.sh s1`
   (the yosys leg needs Docker/Colima + the PDK at `~/.ciel`; floorplan
   + place run on the host with `target/release/grus-eda`). If a
   `latchscale_s1.floorplan.def` already exists locally, only the place
   leg is needed — same argv as `generate.sh`'s place step.
2. `git diff --stat` the DEF; confirm only `COMPONENTS` placements
   moved. Record before/after legalized HPWL dbu (from the `place`
   stdout or a DBU HPWL recount) for the commit message.
3. Everything else placement-adjacent is **not** affected: the five
   ORFS designs' `.placed.def` are OpenROAD reference outputs;
   `*.cts.ours.def`, `*.drt.ours.routed.def`, guides, and SPEFs consume
   those reference DEFs.

## Byte-determinism

- Run `grus-eda place` twice on `tests/designs/gcd/gcd.floorplan.def`
  into two temp DEFs and `cmp` — must be byte-identical; record both
  sha256 in the results entry (matches the repo's `OURS-DETERMINISTIC`
  convention).
- Re-run the latchscale place leg a second time and confirm the golden
  DEF is byte-identical to the committed regeneration.

## Before/after measurement (commit-message + results-entry evidence)

For each of gcd, aes, jpeg, ibex, picorv32 (floorplan.def inputs — all
present as gitignored seeds in the worktree; the verify lane panics if
missing, never skip) plus latchscale s1:

1. **Before**: build the parent commit (scratch worktree or
   `git stash`), run `grus-eda place` (release binary) on each
   floorplan.def; record GP `final_hpwl_um`, `final_overflow`,
   `iterations`, wall runtime, and legalized `final_hpwl_dbu` (from
   `place` stdout or `place_and_legalize` test prints).
2. **After**: same commands on the working tree.
3. Commit-message table per design: iterations before → after, GP HPWL
   before → after, legalized HPWL before → after, runtime before →
   after, final overflow (must be ≤ 0.10 on every design), and the
   chosen `DENSITY_PENALTY_FACTOR`/`max_iters` with tuning rationale if
   the default 0.00008 was not used.
4. Mirror the table as a dated entry in `docs/results/2026-12.md` per
   the monthly-shard comparison rule, including the terminal-gamma
   sharpness numbers from `regime.md`.

## Verification gates

```bash
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --check
```

Both configured verify lanes (`test-workspace`, `clippy`) must pass.
Note the runtime implication: the five `place_and_legalize` tests plus
the gcd nesterov test now run up to ~3x more GP iterations; placement
was sub-second at 300 iters on ~10k-cell designs, so expect single-digit
seconds per design in the release-profile verify lane — record actuals.
