# Acceptance — code-test-module-extract

- [ ] Embedded test-module bodies are moved out of `sta/analysis.rs`,
      `drt/maze.rs`, and `main.rs` into child-module files.
- [ ] No production logic changes beyond the module declarations needed
      for the move.
- [ ] Test names and assertions are unchanged; test counts do not shrink.
- [ ] Before/after line and byte counts are recorded in the monthly
      results shard.
- [ ] The diff does not alter `crates/grus-eda-core/tests/drt.rs` in this
      ticket.
- [ ] No version bump and no public behavior claim.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
