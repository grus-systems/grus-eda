# tests — pins and regression coverage

## 1. Instrumentation integrity (step 1)

- **Signature updates**: the five `close_self_spacing` test call
  sites (`test_closure_fill_dedup` ~8305, `test_closure_reject_droppable`
  ~8352, `test_closure_notch_residual` ~8405, void tests ~8579/8628)
  pass a throwaway `RoutePhases::default()` — existing asserts on
  `fills`/`Reject`/residuals must pass **unchanged** (counters are
  observational; a changed verdict is a plumbing bug).
- **Counter sanity pin** (new, cheap): on `toy_tech`/`toy_occ`
  fixtures, run `close_self_spacing` with a `&mut RoutePhases` and
  assert the accounting identities on a Done result:
  `cl_fills == cl_fix_rounds − 1`-ish per layer (exact relation
  recorded at implementation), `cl_build_ns + cl_fill_ns +
  cl_void_ns <= closure-equivalent total`, `cl_pair_evals > 0`.
  Keep it loose — the pin proves counters move, not exact values.
- **Digest pins are the real regression**: `GCD_ROUTE_DIGEST`,
  `GCD_OCC_OFF_DIGEST`, steered digests recorded in
  `docs/results.md` — instrumentation must not perturb them
  (non-ignored suite + leg IA/IB/IC digest columns).

## 2. Fix-specific pins (step 3, per chosen option)

- **O1 (incremental `'fix`)**: the existing closure tests already
  pin exact `fills` output on fixtures — they are the
  order-equivalence suite. Add one fixture with ≥2 interacting
  fills (a fill that raises a second notch) asserting identical
  `fills`+residuals pre/post refactor; if a stable-id/frontier
  structure lands, a direct unit test on the ordering helper
  (sorted-position stability under insertion) is warranted.
- **O2 (Reject path)**: `test_closure_reject_droppable` already
  pins Reject identity (`ProjStub` before `Access`); any batching
  variant needs a multi-droppable-prong fixture asserting the
  consumed order — expected to be route-affecting, so this pin
  doubles as the opt-in knob's evidence.
- **O3/O4**: existing `test_close_voids_fill_and_residual` +
  notch-residual tests cover verdicts; add a counter assertion
  that the gated path still increments `cl_void_calls` on the
  first `'fp` round.
- **Route-affecting knob** (if any): `MazeConfig` default-off pin
  mirroring `test_wave_steer_disabled_inert` — steered leg with
  knob off must equal the recorded steered digest; knob on gets
  its own recorded digest, never a literal pin (configuration-
  dependent, `docs/results.md` convention).

## 3. Suite-level invariants (unchanged, must stay green)

- `cargo test --workspace --profile verify` — all non-ignored
  tests including digest pins, rayon determinism
  (`route_fresh` double-run comparisons), `OccMode::Disabled`
  byte-identity.
- `cargo clippy --workspace -- -D warnings`.
- Ignored leg tests compile with any new leg configs (filters
  named in `measurement.md`; no new asserts on steered output —
  recorded in `results.md` only).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `#[cfg(test)]` pins
- `crates/grus-eda-core/tests/drt.rs` — leg configs / inert-knob
  pin (only if a route-affecting knob ships)
