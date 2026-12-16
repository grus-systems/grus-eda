# Acceptance — sta-analysis-test-extract

- [ ] The embedded `#[cfg(test)] mod tests` body is moved out of
      `crates/grus-eda-core/src/sta/analysis.rs` into the correct Rust
      child-module file.
- [ ] No production logic changes beyond the module declaration needed for
      the move; small pre-existing `#[cfg(test)]` helpers outside the test
      module are either unchanged or their disposition is explicitly recorded.
- [ ] Test names and assertions are unchanged; the normalized before/after
      test-name sets are identical.
- [ ] Before/after line and byte counts are recorded in the monthly results
      shard.
- [ ] The diff does not alter `drt/maze.rs`,
      `crates/grus-eda-core/tests/drt.rs`, `Cargo.toml`, or `Cargo.lock`.
- [ ] No version bump and no public behavior claim.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
