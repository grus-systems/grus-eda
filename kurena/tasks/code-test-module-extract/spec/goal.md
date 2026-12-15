# code-test-module-extract: pilot extraction of the CLI test module

First mechanical step of the code-structure cleanup. `main.rs` carries an
embedded `#[cfg(test)] mod tests` block of about 1,180 lines. Move only that
test-module body out of the binary root, leaving production code untouched.
This is a pilot for the later, larger `sta/analysis.rs` and `drt/maze.rs`
extractions; do not include those files in this ticket.

Target shape:

- `crates/grus-eda/src/main.rs` keeps production code and declares
  `#[cfg(test)] mod tests;`.
- The moved test body lives at the correct Rust crate-root child-module path,
  expected to be `crates/grus-eda/src/tests.rs` or
  `crates/grus-eda/src/tests/mod.rs`. Verify the path with compilation; do not
  use `src/main/tests.rs` blindly — `main.rs` is the crate root, not a normal
  file module directory stem.

This is not a semantic refactor. Do not rename test functions, rewrite helpers,
change visibility beyond what the module move requires, or split test cases
across multiple files. The purpose is to validate the mechanical extraction
pattern and reviewability before applying it to much larger modules.

## Measurement and invariants

- Record before/after line and byte counts for `main.rs` and the new test
  module file in the dated results-shard entry.
- Record before/after `cargo test --workspace --profile verify -- --list`
  output per target/test binary (or the closest stable cargo test listing
  command); normalize it to test names where possible. The sorted test-name
  set must be identical, not merely non-shrinking in count.
- The production portion must be byte-identical except for replacing the
  inline test module with the module declaration. Confirm this in the design
  notes with a diff summary.
- No version bump: internal test-module move only, no functional change.

## Follow-up boundary

Later tickets may apply the same pattern to:

- `crates/grus-eda-core/src/sta/analysis.rs` →
  `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/drt/maze.rs` →
  `crates/grus-eda-core/src/drt/maze/tests.rs`

Those are out of scope here because each moves several thousand lines and
needs its own reviewable ticket.

## Files

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs` or `crates/grus-eda/src/tests/mod.rs`
- `kurena/tasks/code-test-module-extract/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
