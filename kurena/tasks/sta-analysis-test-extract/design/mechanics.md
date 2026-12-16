# mechanics — exact edit recipe

All line numbers refer to `HEAD`'s
`crates/grus-eda-core/src/sta/analysis.rs`
(17,194 lines / 728,007 bytes, verified at planning time on
`dbfdb38`).

## Layout

| region | lines | bytes | fate |
|---|---|---|---|
| production code + trailing blank | 1–9543 | 408,596 | keep byte-identical |
| `#[cfg(test)]` | 9544 | 13 | replaced by declaration |
| `mod tests {` | 9545 | 12 | replaced by `mod tests;` |
| module body | 9546–17193 | 319,384 | moves to `analysis/tests.rs`, dedented |
| closing `}` of module | 17194 | 2 | dropped (file boundary replaces it) |

Sanity: 408,596 + 13 + 12 + 319,384 + 2 = 728,007. ✓

The `#[cfg(test)]`-gated `pub(crate) fn run_sta_with_state`
(old lines 2796–2807, attribute at 2798) is **inside** the
production region and stays untouched — see "Helper disposition"
below.

## Module-path decision: `src/sta/analysis/tests.rs`

`sta/mod.rs` declares `pub mod analysis;`, so `analysis.rs` is a
file module (not `mod.rs`). Under Rust 2018 path rules its
submodules live in `src/sta/analysis/`, so `mod tests;` inside
`analysis.rs` resolves to `src/sta/analysis/tests.rs` or
`src/sta/analysis/tests/mod.rs`. Choose **`tests.rs`**:

- Single flat file matches the pilot's choice (`src/tests.rs` over
  `src/tests/mod.rs`) and the repo's existing
  `src/drc/report.rs` + `src/drc/report/regions.rs` layout.
- No path-sensitive macros exist in the file (verified below), so
  either path would compile — flat is simply the smaller diff.

## Dedent rule

For each of old lines 9546–17193: if the line begins with four
spaces, remove them; otherwise leave unchanged. Implemented as
`sed 's/^    //'`. Verified at planning time over the whole body:

- **Indent floor**: zero non-empty lines match `^ {0,3}[^ \t]` —
  every non-empty line has ≥4 leading spaces, so each loses
  exactly 4 bytes.
- **Tabs**: zero `\t` characters in the body.
- **Whitespace-only lines**: zero (`^ +$` count = 0); 261 truly
  empty `^$` lines, unchanged by the rule.
- **Nested modules**: no `mod` items inside the body; `super::`
  appears only in the header `use super::*;` (old line 9546).
- **No file-relative or compile-time-env macros**: no
  `include_str!`, `include_bytes!`, `include!`, `env!`, `concat!`,
  `file!`, `line!`, `module_path!`, or `#[path]` anywhere in
  `analysis.rs` — unlike the pilot, directory choice cannot break
  a path literal.
- **No raw strings**: no `r"`, `r#"`, `r##"`, `br"`, `br#"`
  occurrences in the file, so no multi-line raw-string literal can
  be corrupted by dedenting.
- **Multi-line string literals**: exactly three clusters, all
  using `\`-at-EOL continuation — old lines 10167–10169
  (`println!` format), 13972–13981 (`parse_sdc` script),
  14849–14851 (`assert_eq!` message). Rust's `\`+newline escape
  skips the newline *and all leading whitespace* of the next
  line, so the string values are independent of indentation;
  dedenting continuation lines is value-preserving. An
  odd-`"`-count scan over the body found only these clusters
  plus `///` doc-comment lines (10050–10051, 13408–13409), which
  are comments and unaffected.

Body composition: 7,648 lines = 7,387 non-empty + 261 empty;
125 `#[test]` functions; 2 real `#[ignore]` attributes (old lines
10043, 10055 — the remaining `#[ignore]` grep hits are inside
`///` doc comments).

## Resulting files

`analysis.rs` tail becomes (line 9543 stays the blank separator):

```rust
#[cfg(test)]
mod tests;
```

`analysis/tests.rs` begins:

```rust
use super::*;
use crate::interner::StringInterner;
use crate::readers::{load_liberty, load_tech_db, parse_def};
use crate::sta::sdc::{load_sdc, parse_sdc};
use crate::test_support::{design_dir, sky130_hd};
```

and ends with the dedented `}` that closed the last test
function (`latch_parasitic_check_arcs` region, old line 17193).

## Helper disposition

`#[cfg(test)]` appears exactly twice in `analysis.rs`:

1. Line 2798 — `#[cfg(test)] pub(crate) fn run_sta_with_state`.
   **Unchanged**, stays in `analysis.rs`. It is called by this
   file's own tests (old lines 11287, 16019) *and* by
   `crate::cts` tests (`cts/mod.rs:897` via
   `use crate::sta::analysis::{..., run_sta_with_state}`). Moving
   it into `analysis::tests` would change its path and break the
   cts call site — out of scope for a move-only ticket.
2. Line 9544 — the `mod tests` declaration itself, which becomes
   `mod tests;`.

No other `#[cfg(test)]` items exist in the file.

## What does not change

- `use super::*;` still resolves: `tests` is a child of `analysis`
  either way; private `analysis` items remain visible to it, and
  `crate::interner` / `crate::readers` / `crate::sta::sdc` /
  `crate::test_support` paths are crate-absolute.
- `crate::test_support` is itself `#[cfg(test)]`-gated
  (`lib.rs:19–20`), so it is available to the moved tests under
  the same cfg.
- Test paths stay `sta::analysis::tests::<name>`; module path is
  unchanged, so `-- --list` names are literally identical.
- No `#[cfg(test)]` inside `tests.rs` — the declaration carries
  it.
- `run_sta_with_state` keeps its `#[cfg(test)] pub(crate)`
  signature and location.

## Predicted measurements (verify, don't trust)

| file | before | after (predicted) |
|---|---|---|
| `analysis.rs` | 17,194 lines / 728,007 B | 9,545 lines / 408,620 B |
| `analysis/tests.rs` | — | 7,648 lines / 289,836 B |

Derivation: `analysis.rs` = 408,596 B (lines 1–9543) +
`#[cfg(test)]\n` (13) + `mod tests;\n` (11) = 408,620 B;
9,543 + 2 = 9,545 lines. `tests.rs` = 319,384 B body −
4 B × 7,387 non-empty lines = 289,836 B; line count unchanged at
7,648. Any deviation means the edit was not purely mechanical —
investigate before proceeding.
