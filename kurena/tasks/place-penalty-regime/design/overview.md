# place-penalty-regime — Overview

Production algorithm ticket. `run_nesterov_placement_impl` in
`crates/grus-eda-core/src/placement/nesterov.rs` currently grows the
density penalty geometrically every iteration (`lambda_k *= mu_k`,
`mu_max` up to 1.090). By convergence the density force dominates
absolutely and wirelength cannot perform local rearrangement — the
picorv32 investigation measured a high-fanout wirelength gap vs OpenROAD
that is invariant to every other knob tried. This ticket switches to the
published RePlAce regime (Cheng et al., TCAD 2019 — a reimplementation
of a published method): the density penalty is initialized **once** from
the measured gradient-norm ratio and stays fixed, and convergence is
driven by the existing overflow-adaptive WA (wirelength) sharpening
schedule alone.

## Boundary decisions (recorded choices)

- **Single-file solver change.** All edits land in `nesterov.rs`'s
  `run_nesterov_placement_impl`. `density.rs`, `wirelength.rs`,
  `b2b.rs`, `legalize.rs` (non-test code), `main.rs`, and the CLI
  surface are untouched. The spec's "no changes to WA wirelength, density
  solver, initial placement, or CLI surface" is a hard boundary.
- **Penalty is an internal constant, not config.** Following the
  `place-b2b-initial` precedent, `NesterovConfig` keeps its fields; the
  only config change is the `Default::max_iters` value (see `regime.md`).
  The penalty factor lives as a named constant
  (`DENSITY_PENALTY_FACTOR`) in `nesterov.rs`. Tuning during development
  edits the constant; the final value and rationale go in the commit
  message. No new CLI flag.
- **Same measurement point for the ratio.** `norm_wl` /
  `norm_force` are already computed once, before the loop, from the
  `gamma_0` WA gradient and the initial density solve at `v_0 = u_0`.
  The fixed penalty reuses exactly those norms — only the `0.15`
  coefficient changes (to `0.00008` or a documented tuned value).
- **Gamma schedule is the convergence driver and stays verbatim.**
  `gamma_k = base_gamma * 10^(2*(tau_k - 0.10))` is unchanged; it is
  what replaces penalty growth. No schedule retuning in this ticket.
- **Iteration budget rises.** `NesterovConfig::default().max_iters`
  goes from 300 to a larger value (working default 1000; final value set
  from measured worst-case iterations with headroom — see `regime.md`).
  `stop_overflow` (0.10) and `target_density` (0.60) defaults unchanged.
- **Per-iteration HPWL evaluation is deleted, not moved.** The
  `compute_hpwl_um` call inside the loop exists only to feed the
  `mu_k`/`lambda_k` update. With the update gone, the call, `hpwl_cur`,
  `est_hpwl_um`, and the whole exponent/mu block are dead code and are
  removed — this also removes an O(pins) pass per iteration.
- **Iteration-count test bounds move with the regime.** Five test sites
  assert `iterations < 300` (`nesterov.rs` gcd test plus the aes/jpeg/
  ibex/picorv32 `place_and_legalize` tests). They are updated to the new
  budget, not deleted — see `tests.md`.
- **Golden surface is one file.** `tests/designs/latchscale/
  latchscale_s1.placed.def` is the only committed artifact produced by
  `grus-eda place` (same finding as `place-b2b-initial`). The five
  ORFS designs' `.placed.def`/`.reference.json` are OpenROAD reference
  outputs; `*.cts.ours.def` / `*.drt.ours.routed.def` consume those
  reference DEFs, not our placer output.
- **Determinism is preserved by construction.** The fixed penalty is a
  pure function of the (unchanged) initial state; removing the per-iter
  HPWL pass removes work, not ordering. Byte-determinism is still
  proven by the double-run check in `tests.md`.

## API shape

- `nesterov.rs`: inside `run_nesterov_placement_impl` only —
  - new `const DENSITY_PENALTY_FACTOR: f64 = 0.00008;` (value may be
    tuned upward per the spec's escape clause; final value documented);
  - `lambda_k` (mutable, geometrically grown) becomes an immutable
    `density_penalty` computed once as
    `factor * norm_wl / norm_force.max(1e-9)`;
  - the loop's lambda-update block and its now-dead HPWL tracking are
    deleted; the preconditioned gradient and BB/Nesterov updates are
    otherwise untouched;
  - `NesterovConfig::default().max_iters` 300 → new budget.
- `NesterovResult`, `NesterovNetDiag`, `run_nesterov_placement`,
  `run_nesterov_placement_with_diag`, and the `--diag-json` schema are
  unchanged. `solver.iterations` will simply report larger counts.
- `legalize.rs`: test-module assertion updates only (iteration bounds);
  no production-code change.

## Non-goals

- No divergence-snapshot/revert machinery; no probe harness, census, or
  `emit_*_probe.py` changes. The picorv32 high-fanout before/after
  measurement is post-merge evidence outside this ticket.
- No timing-driven or routability-driven terms; no WA wirelength,
  density-solver, B2B initial-placement, or legalizer changes.
- No CLI additions or changes; `NesterovConfig` gains no fields.
- No relaxation of `stop_overflow`, the 5% legalized-HPWL bound, or any
  test tolerance. A design that cannot converge, or a legalized-HPWL
  regression past 5%, is surfaced in the commit/results entry — per the
  spec, non-convergence is a ticket failure, not a tolerance to relax.
- No new crates.

## Files

- `crates/grus-eda-core/src/placement/nesterov.rs`
- `crates/grus-eda-core/src/placement/legalize.rs` (test assertions only)
- `tests/designs/latchscale/latchscale_s1.placed.def` (regenerated golden)
- `Cargo.toml` (workspace version bump, same commit)
- `docs/e2-placement.md`, `docs/results/2026-12.md`, `docs/status.md`
  (only if measured numbers move the E2 line — see `docs.md`)
