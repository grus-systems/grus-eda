# code-test-module-extract: move embedded test modules out of oversized sources

First mechanical step of the code-structure cleanup. `sta/analysis.rs`,
`drt/maze.rs`, and `main.rs` each carry a large embedded `#[cfg(test)]
mod tests` inside the same file. Move only those test-module bodies into
Rust child-module files, leaving production code untouched.

Target shape:

- `crates/grus-eda-core/src/sta/analysis.rs` keeps production code and
  declares `#[cfg(test)] mod tests;`; the moved test body lives in
  `crates/grus-eda-core/src/sta/analysis/tests.rs` (or the idiomatic
  equivalent module path if Rust requires a different layout).
- `crates/grus-eda-core/src/drt/maze.rs` likewise moves its embedded
  tests to `crates/grus-eda-core/src/drt/maze/tests.rs`.
- `crates/grus-eda/src/main.rs` likewise moves its embedded tests to
  `crates/grus-eda/src/main/tests.rs`.

This is not a semantic refactor. Do not rename tests, rewrite helpers,
change visibility beyond what the module move requires, or split test
cases across multiple files. The purpose is to reduce navigation and
review cost before deeper architectural work.

## Measurement and invariants

- Record before/after line and byte counts for the six affected files in
  the dated results-shard entry.
- Record before/after `cargo test --workspace --profile verify -- --list`
  test counts per target/test binary (or the closest stable cargo test
  listing command); counts must not shrink.
- The production portions must be byte-identical except for replacing the
  inline test module with the module declaration. Confirm this in the
  design notes with a diff summary.
- No version bump: internal test-module move only, no functional change.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/maze/tests.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/main/tests.rs`
- `kurena/tasks/code-test-module-extract/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
