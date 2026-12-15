# mechanics — exact edit recipe

All line numbers refer to `HEAD`'s `crates/grus-eda/src/main.rs`
(4,585 lines / 173,787 bytes, verified at planning time).

## Layout

| region | lines | bytes | fate |
|---|---|---|---|
| production code + trailing blank | 1–3405 | 132,102 | keep byte-identical |
| `#[cfg(test)]` | 3406 | — | replaced by declaration |
| `mod tests {` | 3407 | — | replaced by `mod tests;` |
| module body | 3408–4584 | 41,658 | moves to `src/tests.rs`, dedented |
| closing `}` of module | 4585 | — | dropped (file boundary replaces it) |

Sanity: 132,102 + 41,685 (lines 3406–4585) = 173,787. ✓

## Module-path decision: `src/tests.rs`, not `src/tests/mod.rs`

`main.rs` is the binary crate root, so `mod tests;` resolves to
`src/tests.rs` or `src/tests/mod.rs`. Choose **`src/tests.rs`**:

- `include_str!("../../../docs/sdc-examples.md")` (in
  `sdc_examples_parse`, old line ~3941) resolves relative to the
  directory of the file containing the macro. `src/main.rs` and
  `src/tests.rs` share directory `crates/grus-eda/src/`, so the path
  still lands on `<repo>/docs/sdc-examples.md`. Under
  `src/tests/mod.rs` the same literal would resolve to
  `crates/grus-eda/docs/...` and fail to compile — fixing it would
  mean editing test code, which the spec forbids.
- `env!("CARGO_MANIFEST_DIR")` users (`../../tests/designs/gcd`, six
  sites) are unaffected either way: it is a compile-time package
  variable, not file-relative.

## Dedent rule

For each of old lines 3408–4584: if the line begins with four spaces,
remove them; otherwise leave unchanged. Verified at planning time:

- every non-empty line starts with ≥4 spaces (no line has 0–3 leading
  spaces then content);
- zero tabs in the body;
- zero whitespace-only lines (74 truly empty lines, all `^$`);
- no multi-line raw strings — all `r#"..."#` literals are single-line;
- no nested `mod`, no `crate::`/`super::` paths beyond the header
  `use super::*;`, no `#[ignore]`, no `#[path]`.

`sed 's/^    //'` implements exactly this rule.

## Resulting files

`main.rs` tail becomes (line 3405 stays the blank separator):

```rust
#[cfg(test)]
mod tests;
```

`src/tests.rs` begins:

```rust
use super::*;
use std::path::Path;

fn sky130_hd() -> PathBuf {
```

and ends with the dedented `}` that closed
`sta_sweep_format_table_and_json`.

## Predicted measurements (verify, don't trust)

| file | before | after (predicted) |
|---|---|---|
| `main.rs` | 4,585 lines / 173,787 B | 3,407 lines / 132,126 B |
| `src/tests.rs` | — | 1,177 lines / 37,246 B |

Derivation: `tests.rs` = 41,658 B body − 4 B × 1,103 non-empty lines
= 37,246 B. `main.rs` = 132,102 B + `#[cfg(test)]\n` (13) +
`mod tests;\n` (11) = 132,126 B. Any deviation means the edit was not
purely mechanical — investigate before proceeding.

## What does not change

- `use super::*;` still resolves: `tests` is a child of the crate
  root either way; private root items remain visible to it.
- `use std::path::Path;` stays as-is (it duplicates a name the glob
  already provides — legal, and it was already there).
- Test paths stay `tests::<name>`; module path is unchanged.
- No `#[cfg(test)]` inside `tests.rs` — the declaration carries it.
