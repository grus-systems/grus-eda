# Acceptance

- [ ] Initial placement uses iterative bound2bound net modeling:
  boundary-pin-only linking, span-dependent weights with a minimum-span
  floor, fanout scaling preserved, multiple solver rounds with
  residual-based early termination.
- [ ] A unit test on a synthetic design demonstrates that a high-fanout
  net's pins are NOT collapsed toward the centroid (e.g. boundary-span
  preservation check) — something the star model fails.
- [ ] Red proof: the test fails with the previous star-model
  implementation.
- [ ] Affected golden files regenerated in the same commit, commit
  message records before/after total HPWL for the golden designs.
- [ ] Placement output remains byte-deterministic across repeated runs.
- [ ] `--diag-json` output continues to capture the initial-placement
  boundary correctly (schema unchanged).
- [ ] `cargo test --workspace --profile verify` and clippy pass;
  workspace version bumped in the same commit.
- [ ] No changes to the Nesterov loop, density solver, lambda schedule,
  WA wirelength, or CLI surface.
