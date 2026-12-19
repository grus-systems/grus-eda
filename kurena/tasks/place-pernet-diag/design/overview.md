# place-pernet-diag — Overview

Instrumentation-only ticket. The placement probe showed the routed-wirelength
gap is a placement main effect concentrated in high-fanout nets, but the engine
only exposes scalar HPWL (`initial_hpwl_um`, `final_hpwl_um`). This ticket adds
an opt-in per-net HPWL surface at two global-placement boundaries so a follow-up
ticket can localize the degradation (star-model `cg_initial_place` vs. WA gamma
annealing vs. density-force balance) without changing the solver.

## Boundary decisions (recorded choices)

- **Boundary 1 — `cg_initial_place`.** Capture immediately after
  `cg_initial_place(...)` returns in `run_nesterov_placement`, after
  `drop(t_init)` and **before** the deterministic perturbation loop and before
  `v_x/v_y` are cloned for the Nesterov iteration. Rationale: the question is
  whether the star-model CG solve itself distorts high-fanout geometry; the
  perturbation is a separate initializer and would only blur that measurement.
  Consequence to document: `NesterovResult::initial_hpwl_um` is computed *after*
  the perturbation, so `phases.cg_initial_place.total_hpwl_um` is not expected
  to equal `solver.initial_hpwl_um`.
- **Boundary 2 — `global_placement`.** Capture on the returned `u_x/u_y`
  solution at the same point `final_hpwl_um` is computed (after the post-loop
  overflow recheck, before `NesterovResult` is built). This is pre-legalization
  continuous-coordinate HPWL in microns, not legalized DBU HPWL.
- **No solver perturbation.** Diagnostics are computed by a read-only pass over
  `design_db`, `WaWirelengthPrecomp`, and the boundary coordinate slices. They
  never write `u_x/u_y`, `v_x/v_y`, density state, or any gradient buffer.
  `run_nesterov_placement` keeps its signature and delegates to the same
  implementation with collection disabled, so the default path is the old path.

## API shape

- `wirelength.rs` gains a per-net HPWL value type and a collector that shares
  the exact pin-position/bbox arithmetic of `compute_hpwl_um`.
- `nesterov.rs` gains `NesterovNetDiag` (two `Vec<PerNetHpwl>` phases) and
  `run_nesterov_placement_with_diag(...) -> (NesterovResult, NesterovNetDiag)`.
  The existing `run_nesterov_placement(...)` becomes a thin wrapper over an
  internal implementation with `collect_diag = false`.
- `grus-eda place` gains `--diag-json <path>`. Without the flag it calls the
  unchanged `run_nesterov_placement`; with the flag it calls the `_with_diag`
  variant and writes the JSON report after the placed DEF is written.

## Non-goals

- No algorithm, parameter, schedule, or numerics changes; no probe harness or
  census changes; no legalization/DRT diagnostics.
- No picorv32 analysis run as part of the feature — only the byte-identical
  verification leg. The measurement that consumes the JSON is a follow-up.
- No new crates: `serde`/`serde_json` are already workspace dependencies and
  already used by the CLI report surface.

## Files

- `crates/grus-eda-core/src/placement/wirelength.rs`
- `crates/grus-eda-core/src/placement/nesterov.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `Cargo.toml`
- `docs/e2-placement.md`
