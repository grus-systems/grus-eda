# Acceptance — e5-cts-level-repair

- [ ] Design doc (in `kurena/tasks/e5-cts-level-repair/design/`)
      specifies the level-shift/dummy-load repair mechanism:
      physical model, interaction with the constructor and §2.8
      retarget pass, determinism, cost model.
- [ ] Implemented per design; existing CTS tests stay green.
- [ ] gcd + picorv32 measured with before/after criterion-3
      endpoint fields (worst abs slack, `tns_max`); criteria 1
      and 2 re-verified still met; remaining residual named
      honestly if not fully closed.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
