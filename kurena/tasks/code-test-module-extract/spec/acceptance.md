# Acceptance — code-test-module-extract

- [ ] The embedded test-module body is moved out of `main.rs` into the
      correct crate-root child-module file.
- [ ] No production logic changes beyond the module declaration needed for
      the move.
- [ ] Test names and assertions are unchanged; the normalized before/after
      test-name sets are identical.
- [ ] Before/after line and byte counts are recorded in the monthly results
      shard.
- [ ] The diff does not alter `sta/analysis.rs`, `drt/maze.rs`, or
      `crates/grus-eda-core/tests/drt.rs` in this ticket.
- [ ] No version bump and no public behavior claim.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
