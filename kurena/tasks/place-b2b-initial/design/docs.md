# place-b2b-initial — Documentation updates

## `docs/e2-placement.md`

- **E2.3 init bullet (~line 174)**: replace the star-model description
  ("up to 60 iterations of Jacobi-preconditioned CG solving the
  regularized star quadratic wirelength minimization …") with the B2B
  description: up to 20 rounds of boundary-pin marking + span-weighted
  bound-to-bound springs + warm-started Jacobi-PCG per axis, residual
  exit ≤1e-5 after ≥5 rounds, `min_diff` floor 1500 dbu, interior pins
  carry no quadratic term. Keep it one bullet, same style.
- **`--diag-json` section (~line 314)**: `phases.cg_initial_place` keeps
  its name (schema unchanged) but the prose "after the star-model
  `cg_initial_place` solve" becomes "after the iterative B2B initial
  placement". The note that its total differs from
  `solver.initial_hpwl_um` (pre- vs post-perturbation) stays true.

## `docs/results/2026-12.md`

- New dated entry: design, reference value where applicable, our
  before/after GP + legalized HPWL, runtime if notably changed, and the
  determinism double-run shas — per the monthly-shard comparison rule.
  Include the picorv32 high-fanout observation if the `--diag-json`
  before/after was run.

## `docs/status.md`

- E2 section: update the picorv32 legalized-HPWL figure (currently
  "+4.88%") and the PASS line only if the new measurement moves it;
  otherwise leave untouched. Do not pre-write numbers — fill from the
  actual runs.

## `kurena/tasks/place-b2b-initial/spec/`

- No edits; spec is the contract. If implementation deviates (e.g. the
  reviewer prefers the fuller boundary-involving variant), record the
  decision in the commit message and `algorithm.md` instead.
