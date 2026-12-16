# sta-analysis-test-extract: extract the STA analysis embedded test module

Second mechanical step of the public code-structure cleanup track. The CLI
pilot (`code-test-module-extract`) validated the pattern; now apply the same
move-only extraction to the embedded `#[cfg(test)] mod tests` body in
`crates/grus-eda-core/src/sta/analysis.rs`.

Current baseline on public `dev`: `analysis.rs` is 711 KB / 17,194 lines;
its embedded test module starts at `#[cfg(test)] mod tests` near line 9,544
and runs to the end of the file. Move only that test-module body out of the
implementation file. Do not include `drt/maze.rs` or
`crates/grus-eda-core/tests/drt.rs` in this ticket.

Target shape:

- `crates/grus-eda-core/src/sta/analysis.rs` keeps production code and
  declares `#[cfg(test)] mod tests;`.
- The moved test body lives at the correct child-module path for the
  existing `crate::sta::analysis` file module, expected to be
  `crates/grus-eda-core/src/sta/analysis/tests.rs` or
  `crates/grus-eda-core/src/sta/analysis/tests/mod.rs`. Verify the path by
  compilation; do not assume the `src/analysis/` stem blindly.
- Small `#[cfg(test)]` helpers outside the embedded `mod tests` block may
  remain in `analysis.rs` if moving them is not required by the mechanical
  extraction. Do not use this ticket to redesign helper ownership.

This is not a semantic refactor. Do not rename test functions, rewrite
helpers, change visibility beyond what the module move requires, reorder
tests, or split test cases across multiple files. The purpose is to reduce
the oversized implementation file while keeping the diff mechanically
auditable.

## Measurement and invariants

- Record before/after line and byte counts for `analysis.rs` and the new
  test-module file in the dated results-shard entry.
- Record before/after `cargo test --workspace --profile verify -- --list`
  output per target/test binary (or the closest stable cargo test listing
  command); normalize it to test names where possible. The sorted test-name
  set must be identical, not merely non-shrinking in count.
- The production portion must be byte-identical except for replacing the
  inline test module with the module declaration. Confirm this in the design
  notes with a diff summary or a small committed reproducibility script if
  useful.
- No version bump: internal test-module move only, no functional change.

## Follow-up boundary

Later tickets may apply the same pattern to `drt/maze.rs` and then design a
non-duplicating split of `crates/grus-eda-core/tests/drt.rs`. Architectural
splits of STA itself (prepare/evaluate/report) are out of scope here.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs` or
  `crates/grus-eda-core/src/sta/analysis/tests/mod.rs`
- `kurena/tasks/sta-analysis-test-extract/design/`
- `docs/results/2026-12.md` or the current monthly shard

## Verify

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
