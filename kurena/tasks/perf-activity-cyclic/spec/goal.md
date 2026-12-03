# perf-activity-cyclic: cut cyclic_fixed_point sweep cost on large cones

Named follow-up from `n7-power-gap` (`docs/results.md` 2026-12-01,
"picorv32 cyclic-iteration runtime — accepted residual"). The cyclic
activity phase on picorv32 runs **512 sweeps × ~6.6k candidates ≈
23 s** standalone debug `grus-eda power` (gcd+picorv32 diagnostic:
41.5 s debug); gcd converges in 34 sweeps. `cyclic_unconverged`
counts stay honest, but the sweep cap is reached on picorv32-scale
sequential cones whose iterates converge geometrically and slowly
(`|Δd|/d ~ 6e-6`/sweep for 800+ sweeps — see `activity.rs` ~L412).

`cyclic_fixed_point` (`crates/grus-eda-core/src/activity.rs` ~L539)
today evaluates **every** grounded leftover candidate once per
Gauss-Seidel sweep in the fixed comb-topo + `NetId` order, with a
per-candidate change test that skips the *write* but not the
*eval*. `docs/roadmap.md` names the direction: worklist/early-exit
iteration that evaluates only candidates whose inputs changed, with
a per-candidate budget — but the in-code note (~L614) records that
a naive change-driven worklist was measured **worse** (>262k evals
on gcd vs bounded sweeps), so the mechanism must be chosen by
measurement, not by assumption.

## Scope

1. **Design first** (`kurena/tasks/perf-activity-cyclic/design/`):
   - Profile where the 23 s goes: eval_producer cost distribution
     (comb vs seq candidates), change-rate decay curve across the
     512 sweeps, how many candidates actually change per sweep.
   - Evaluate candidate mechanisms against that data:
     a. dirty-set worklist — re-evaluate only dependents of nets
        whose value changed last sweep (bounded by cone frontier,
        not sweep count); must beat the naive >262k-eval shape.
     b. per-sweep change-density early exit — stop when the
        fraction/magnitude of changes drops below a bound that
        provably cannot move `inst_feed_total_w` beyond the N7
        tolerance (needs an error-propagation argument).
     c. hybrid — sweeps for the bulk, worklist for the tail.
     d. per-candidate eval budget / iterate extrapolation — only if
        it preserves outputs bit-identically; anything that changes
        converged values is out of scope (accuracy residual is a
        separate named issue).
   - Whatever ships must keep `cyclic_unconverged` semantics
     truthful: candidates still moving at exit are counted, and the
     count must not silently improve by weakening the convergence
     test.
2. **Implement** the chosen mechanism(s).
3. **Measure**: standalone debug `grus-eda power` wall time on
   picorv32 before/after (same machine, sequential runs), plus the
   `test_n7_power_decomposition` diagnostic if feasible. Report
   sweep/eval counts (`cyclic_unconverged`, eval totals if added).

## Hard constraints

- **Bit-identical outputs** on every committed fixture: `mb`,
  `mbw`, `mba`, `mbs` microbenchmarks (incl. `cyclic_unconverged == 0`
  assertions), gcd/picorv32 N7 power golden comparisons
  (`inst_feed_total_w` etc. within existing tolerances — prefer
  exact). If a mechanism legitimately changes iterates, it is out
  of scope for this ticket.
- Determinism preserved; no new deps without justification.
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/activity.rs` (primary — `cyclic_fixed_point`,
  `eval_producer`, sweep order)
- `crates/grus-eda-core/src/power.rs` (only if instrumentation lands there)
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md` (record +
  retire the named follow-up)
- `crates/grus-eda-core/tests/` or in-file tests if new coverage is needed
