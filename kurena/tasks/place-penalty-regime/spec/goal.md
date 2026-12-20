# place-penalty-regime: fixed density penalty with overflow-adaptive sharpening, replacing geometric penalty growth

Production ticket changing the Nesterov density-penalty regime, following
the published RePlAce architecture (Cheng et al., TCAD 2019 — a
reimplementation of a published method, fine for the public repository).

Motivation (all public evidence): the picorv32 placement investigation
established, in order: (a) grus-eda placement degrades on high-fanout
nets vs OpenROAD — 33-pin nets at 717-798k DBU vs reference 598-647k at
comparable converged overflow, with the gap invariant to gamma, lambda
initial value, target density, initial placement quality, and density
ramp rate; (b) the current regime grows the density penalty
geometrically every iteration (`lambda_k *= mu`, mu up to 1.09), so at
convergence density forces dominate absolutely and wirelength forces
cannot perform local rearrangement even when beneficial; (c) the
reference architecture keeps the density penalty FIXED after
initialization — `densityPenalty = (wlGradSum/densityGradSum) * 0.00008`
— and drives convergence through overflow-adaptive wirelength sharpening
alone: as the WA coefficient sharpens, stretched nets exert
exponentially stronger restoring forces, a self-correcting mechanism
that replaces penalty growth.

## Scope

In `crates/grus-eda-core/src/placement/nesterov.rs`:

- Remove the per-iteration geometric lambda growth (`lambda_k *= mu_k`
  and the associated mu/exponent machinery).
- Initialize the density penalty once, before the first gradient step,
  as `(total wirelength gradient L1 norm / total density gradient L1
  norm) * factor`, with `factor` defaulting to the reference 0.00008 —
  replacing the current `0.15` initialization. If the measured gradient
  ratio at 0.00008 leaves density hopelessly weak for convergence on the
  test designs, the factor may be tuned upward with the tuning rationale
  and numbers documented in the commit message — convergence at the
  target overflow is a hard requirement.
- Keep the existing overflow-adaptive gamma (WA sharpening) schedule as
  the convergence driver. Verify numerically that the schedule reaches
  a sharp terminal state (final gamma small relative to net spans).
- Iteration budget: the fixed regime converges slower per the reference
  behavior; raise `max_iters` as needed (current 300 — the reference
  converged slow-ramp experiment needed ~850) with runtime documented in
  the commit message. Runtime growth within reason is acceptable:
  placement is currently sub-second on a 10k-cell design.
- Bump the workspace version in the same commit.

## Constraints

- Placement results will intentionally change. Regenerate affected
  golden files in the same commit with before/after evidence (total
  HPWL and overflow convergence for the golden designs).
- Every test design must still converge to the target overflow — if any
  cannot, that is a ticket failure, not a tolerance to relax.
- No changes to the WA wirelength computation itself, the density
  solver, the B2B initial placement, or the CLI surface.
- Output must remain byte-deterministic across repeated runs.

## Non-goals

- No divergence-snapshot/revert machinery beyond what exists.
- No probe harness or census modifications; the picorv32 before/after
  measurement is run post-merge outside this ticket.
- No timing-driven placement, no routability-driven inflation.

## Files

- `crates/grus-eda-core/src/placement/nesterov.rs`
- golden DEF/report files under `tests/` requiring regeneration
- `Cargo.toml` workspace version bump
- unit/integration tests as needed
