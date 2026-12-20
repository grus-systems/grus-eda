# Acceptance

- [ ] The per-iteration geometric density-penalty growth is removed;
  the penalty is initialized once from the measured gradient-norm ratio
  times a documented factor and stays fixed through the loop.
- [ ] Convergence to the target overflow is preserved on every test
  design, with iteration counts and runtimes documented in the commit
  message.
- [ ] Affected golden files regenerated in the same commit, commit
  message records before/after total HPWL and final overflow per golden
  design.
- [ ] Placement output remains byte-deterministic across repeated runs.
- [ ] `cargo test --workspace --profile verify` and clippy pass;
  workspace version bumped in the same commit.
- [ ] No changes to WA wirelength, density solver, initial placement,
  or CLI surface.
