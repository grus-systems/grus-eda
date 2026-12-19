# Acceptance

- [ ] `grus-eda place` gains an opt-in diagnostic JSON output capturing
  per-net HPWL (net identity, pin count, HPWL) at both phase boundaries:
  post-`cg_initial_place` and post-global-placement.
- [ ] Output DEF and existing report outputs are byte-identical with and
  without the diagnostic flag, for picorv32 and for existing goldens —
  proven by test or documented verification in the commit message.
- [ ] The diagnostic JSON schema is documented (fields, units, net
  identification).
- [ ] Unit test coverage for the diagnostic emission on a synthetic
  design with verifiable per-net values.
- [ ] `cargo test --workspace --profile verify` and clippy pass; workspace
  version bumped in the same commit.
- [ ] No algorithm, parameter, or numerics changes; no probe harness or
  census modifications.
