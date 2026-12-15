# code-test-module-extract — overview

## Problem

`crates/grus-eda/src/main.rs` is 4,585 lines / 173,787 bytes. Lines
3406–4585 are a single embedded `#[cfg(test)] mod tests { ... }`
block (1,180 lines including the attribute and braces; 1,177 lines of
module body, 15 `#[test]` functions plus 4 helpers). The production
CLI code above it is lines 1–3405.

This is the pilot for the code-structure cleanup: later tickets apply
the same pattern to `sta/analysis.rs` (125 tests) and `drt/maze.rs`
(67 tests). This ticket moves only the CLI test module, mechanically,
so the extraction pattern and its review surface are proven on the
smallest case first.

## Approach

Move the module body to a crate-root child-module file and replace
the inline block with a declaration:

- `crates/grus-eda/src/main.rs` keeps lines 1–3405 byte-identical,
  then ends with:

  ```rust
  #[cfg(test)]
  mod tests;
  ```

- `crates/grus-eda/src/tests.rs` (new) contains the dedented module
  body — old lines 3408–4584 with exactly 4 leading spaces removed
  per line. No `mod tests {}` wrapper, no `#[cfg(test)]` inside the
  file; the attribute stays on the declaration in `main.rs`.

`main.rs` is the crate root of the `grus-eda` binary, so `mod tests;`
resolves to `src/tests.rs` — **not** `src/main/tests.rs`. The
`src/tests/mod.rs` alternative is rejected: it would change the
directory `include_str!("../../../docs/sdc-examples.md")` resolves
against (see `mechanics.md`).

The move is semantic-free: `tests` remains a child of the crate root,
so `use super::*;` sees the same items with the same visibility, and
test paths stay `tests::<name>` — the `-- --list` names are literally
unchanged.

## Invariants (must not weaken)

- **Production portion byte-identical**: `head -n 3405` of the new
  `main.rs` equals `head -n 3405` of `HEAD:main.rs`; the file's tail
  is exactly the two-line declaration. Proof commands in
  `verification.md`.
- **Moved body is a pure dedent**: `tests.rs` equals old lines
  3408–4584 with 4 leading spaces stripped — provable by `diff`
  against `git show HEAD:... | sed -n '3408,4584p' | sed 's/^    //'`.
  Verified safe: no tabs, no whitespace-only lines, no non-empty line
  with fewer than 4 leading spaces, no multi-line raw strings in the
  body.
- **Identical test-name set**: sorted, normalized
  `cargo test --workspace --profile verify -- --list` names before
  and after must diff empty — a set comparison, not a count.
- **No assertion/name/helper changes**: no renames, no visibility
  changes, no splitting across files.
- **No version bump**: internal test-module move only; workspace
  `Cargo.toml` untouched (spec acceptance; AGENTS §5 bumps apply to
  functional changes).
- **Untouched files**: `crates/grus-eda-core/src/sta/analysis.rs`,
  `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/tests/drt.rs` are not modified by this
  ticket.

## Non-goals

- No extraction of `sta/analysis.rs` or `drt/maze.rs` test modules —
  separate tickets (each is several thousand lines).
- No rustfmt run: the repo is not `cargo fmt`-clean today
  (`cargo fmt --all -- --check` already diffs `main.rs` production
  code), so formatting is out of scope; the dedent is the only
  whitespace change.
- No `docs/` stage-document updates — this is not a reference-tool
  stage change. Only the monthly results shard records the run.

## Files

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/results/2026-12.md`
- `kurena/tasks/code-test-module-extract/design/`
