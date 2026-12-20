# place-b2b-initial — Implementation steps

Order puts the self-contained solver first, then the one-line call-site
swap, then tests, then goldens/docs. Each step should compile on its own.

## 1. `b2b.rs` — solver skeleton

- Create `crates/grus-eda-core/src/placement/b2b.rs` with the constants
  and `pub(crate) fn b2b_initial_place` per `algorithm.md`.
- Implement boundary marking, spring assembly, REG fold-in, and the
  Jacobi-PCG solve reusing the existing buffer/early-stop structure from
  `cg_initial_place` (copy the CG loop shape; the matvec becomes a spring
  `Vec` scan + diagonal).
- Early return when no movable cells (same guard as today).
- `mod.rs`: add `pub mod b2b;`.
- Steps 1–2 land in the same commit, so the not-yet-called function never
  exists in a committed tree; `cargo check` mid-work may warn dead_code —
  proceed straight to step 2.

## 2. `nesterov.rs` — call-site swap

- In `run_nesterov_placement_impl`, replace the `cg_initial_place(...)`
  call with `b2b::b2b_initial_place(...)` (drop the `max_iters` argument).
- Delete `cg_initial_place` entirely — except during the red-proof window
  described in `tests.md`, where it is temporarily kept `#[cfg(test)]`-visible
  or the test is run against a scratch copy. The committed tree must not
  contain the star model.
- Do not touch the perturbation loop, `v_x/v_y` clone, Nesterov loop,
  overflow accounting, or the diag capture points.
- Verify: `cargo test -p grus-eda-core nesterov` — existing tests may show
  changed `initial_overflow`/HPWL numbers; bounds that legitimately move
  are updated with the measured values recorded (see `tests.md`).

## 3. `main.rs` — diag description string

- Reword the `boundary` text for `phases.cg_initial_place` in
  `build_place_diag_report` to name the iterative B2B solve. Phase key,
  field names, and `schema_version` unchanged.
- Verify: `cargo test -p grus-eda cli_place_diag_json` passes (it asserts
  schema + byte-identical DEF, not the description text).

## 4. Unit test + red proof (`b2b.rs` tests)

- Add the fixture and assertions from `tests.md`.
- Red proof per `tests.md` (temporary star-model path), then remove it.
- Verify: `cargo test -p grus-eda-core b2b` green.

## 5. Measurement + goldens + docs + version

- Before/after HPWL measurement per `tests.md` (parent commit vs. working
  tree, same inputs).
- Regenerate `tests/designs/latchscale/latchscale_s1.placed.def` per
  `tests.md`; `git diff` it and record the byte delta.
- Byte-determinism double-run check per `tests.md`.
- Update `docs/e2-placement.md` (init-step description and the
  `phases.cg_initial_place` boundary text), add the comparison entry to
  `docs/results/2026-12.md`, and update `docs/status.md` E2 numbers if
  they moved.
- Bump `[workspace.package] version` in root `Cargo.toml`
  (0.18.25 → 0.18.26, patch: functional fix).
- Final gates: `cargo test --workspace --profile verify`, clippy
  `-D warnings`, `cargo fmt --check`.
- Commit message: conventional `feat:`/`fix:` prefix, bullet list of
  changes, before/after total HPWL table for the golden designs, picorv32
  high-fanout note if measured, agent trailer.
