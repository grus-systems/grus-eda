# sta-analysis-test-extract — overview

## Problem

`crates/grus-eda-core/src/sta/analysis.rs` is 17,194 lines /
728,007 bytes (711 KiB). Lines 9544–17194 are a single embedded
`#[cfg(test)] mod tests { ... }` block (7,651 lines including the
attribute and braces; 7,648 lines of module body, 125 `#[test]`
functions). The production STA code above it is lines 1–9543.

This is the second step of the public code-structure cleanup,
applying the pattern proven by the `code-test-module-extract` CLI
pilot to the largest embedded test module. `drt/maze.rs` and
`crates/grus-eda-core/tests/drt.rs` are explicitly out of scope —
later tickets.

## Approach

Move the module body to a child-module file and replace the
inline block with a declaration:

- `crates/grus-eda-core/src/sta/analysis.rs` keeps lines 1–9543
  byte-identical, then ends with:

  ```rust
  #[cfg(test)]
  mod tests;
  ```

- `crates/grus-eda-core/src/sta/analysis/tests.rs` (new) contains
  the dedented module body — old lines 9546–17193 with exactly 4
  leading spaces removed per line. No `mod tests {}` wrapper, no
  `#[cfg(test)]` inside the file; the attribute stays on the
  declaration in `analysis.rs`.

`sta/mod.rs` declares `pub mod analysis;`, so `analysis.rs` is a
file module and `mod tests;` resolves to
`src/sta/analysis/tests.rs` — **not** `src/sta/tests.rs`. The repo
already uses this layout (`src/drc/report.rs` +
`src/drc/report/regions.rs`). The `analysis/tests/mod.rs`
alternative is rejected: it adds a directory level for a single
file and deviates from the pilot's flat-file choice; there is no
path-sensitive macro forcing either way (see `mechanics.md`).

The move is semantic-free: `tests` remains a child of the
`analysis` module, so `use super::*;` sees the same items with the
same visibility, and test paths stay
`sta::analysis::tests::<name>` — the `-- --list` names are
literally unchanged.

## Invariants (must not weaken)

- **Production portion byte-identical**: `head -n 9543` of the new
  `analysis.rs` equals `head -n 9543` of `HEAD:analysis.rs`; the
  file's tail is exactly the two-line declaration. Proof commands
  in `verification.md`.
- **Moved body is a pure dedent**: `tests.rs` equals old lines
  9546–17193 with 4 leading spaces stripped — provable by `diff`
  against `git show HEAD:... | sed -n '9546,17193p' |
  sed 's/^    //'`. Verified safe at planning time: no tabs, no
  whitespace-only lines, no non-empty line with fewer than 4
  leading spaces, no nested `mod`, no raw strings, and the only
  multi-line string literals are `\`-continuations whose values
  are indent-insensitive (details in `mechanics.md`).
- **Identical test-name set**: sorted, normalized
  `cargo test --workspace --profile verify -- --list` names before
  and after must diff empty — a set comparison, not a count.
- **No assertion/name/helper changes**: no renames, no visibility
  changes, no splitting across files.
- **`#[cfg(test)]` helper disposition recorded**: the only other
  `#[cfg(test)]` item in the file, `pub(crate) fn
  run_sta_with_state` (old lines 2796–2807), stays in
  `analysis.rs` unchanged — it is also called from `cts` tests
  (`crate::sta::analysis::run_sta_with_state`), so moving it into
  the `tests` submodule would change its path.
- **No version bump**: internal test-module move only; workspace
  `Cargo.toml` untouched (spec acceptance; AGENTS §5 bumps apply
  to functional changes).
- **Untouched files**: `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/tests/drt.rs`, and both `Cargo.toml`s /
  `Cargo.lock` are not modified by this ticket.

## Non-goals

- No extraction of `drt/maze.rs` or `tests/drt.rs` — separate
  tickets.
- No redesign of test-helper ownership: `run_sta_with_state` and
  any other `#[cfg(test)]` items outside the module stay put.
- No rustfmt run: formatting is out of scope; the dedent is the
  only whitespace change (same posture as the pilot).
- No `docs/` stage-document updates — this is not a
  reference-tool stage change. Only the monthly results shard
  records the run.
- No architectural split of STA itself (prepare/evaluate/report) —
  explicitly deferred per the spec's follow-up boundary.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `docs/results/2026-12.md`
- `kurena/tasks/sta-analysis-test-extract/design/`
