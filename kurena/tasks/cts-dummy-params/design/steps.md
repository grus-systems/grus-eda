# cts-dummy-params — Steps

One commit: core field + threading + CLI flag + tests + docs + version
bump. No algorithm change, no golden regeneration, no default behavior
change.

## 1. `crates/grus-eda-core/src/cts/mod.rs`

a. Add `pub dummy_cells: Vec<String>` to `CtsConfig` after `wire_layer`
   with the field doc from `api.md` (tie-break-only ordering, 1-in/1-out
   non-power macro resolved at repair time, family rationale).
b. `Default` gains the seven `sky130_fd_sc_hd__*` literals in the
   `DUMMY_CANDIDATES` order (`api.md` §`CtsConfig::dummy_cells`).
c. In `cts::tests`, add `test_cts_config_default_dummy_cells` pinning
   the exact ordered list (`tests.md`).
d. `repair_fixture`: bind `let cfg = CtsConfig::default();`, pass `&cfg`
   to `run_cts`, and call
   `dummy_candidates(&tech, &lib, &cfg.dummy_cells)` (`tests.md`).

## 2. `crates/grus-eda-core/src/cts/tree.rs`

a. Delete the `DUMMY_CANDIDATES` const and its doc (`tree.rs:766-778`).
b. `dummy_candidates(tech, lib, names: &[String])`: signature + doc per
   `api.md`; body unchanged apart from iterating `names`.
c. `repair_clock_levels`: `dummy_candidates(tech, lib, &cfg.dummy_cells)?`.
d. `run_cts` prologue: `cfg.dummy_cells.is_empty()` bail next to the
   `buf_list`/`max_loads` checks.

## 3. `crates/grus-eda/src/main.rs`

a. Extract `split_cts_names` from `parse_cts_buf_list`; keep the
   buf-list parser's message.
b. Add `CtsDummyCells` + `parse_cts_dummy_cells` after the buf-list
   parser block (`api.md`).
c. Add the `dummy_cells: Option<CtsDummyCells>` field after `max_loads`,
   before `report`, with the help text from `api.md`.
d. `cts_config()`: destructure gains `dummy_cells`; construction gains
   the `self.dummy_cells ... unwrap_or(dummy_cells)` arm.

## 4. `crates/grus-eda/src/tests.rs`

a. Extend `cli_cts_config_flags` per `tests.md` (identity, override,
   empty-parse-error, help needles).
b. Add `cli_cts_nondefault_dummy_cells_reaches_run_cts` next to the
   buf-list e2e. Do not modify `cli_cts_parse_and_gcd_e2e` or any
   existing assertion.

## 5. `docs/e5-cts.md`

Per `docs.md`: §2.9 names the configured list, §2.10 gains the fifth
flag row + paragraph, §4 Tests table gains/updates rows. No other doc
edits.

## 6. Version bump

`Cargo.toml` `[workspace.package] version`: `0.18.22 → 0.18.23`
(functional change → patch on 0.x, same commit). Run any cargo command
(`cargo check -p grus-eda` suffices) so `Cargo.lock` picks up the new
workspace version; verify the lock diff touches only the `grus-eda` and
`grus-eda-core` version lines.

## 7. Verify

```bash
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p grus-eda
./target/debug/grus-eda cts --help   # eyeball --dummy-cells + default
```

The `--help` eyeball is redundant with the `DisplayHelp` test but
cheap; the test is the committed proof.

## 8. Fail-proof

Break `cts_config()` to ignore `self.dummy_cells` (always use the
default list); confirm `cli_cts_config_flags` and
`cli_cts_nondefault_dummy_cells_reaches_run_cts` go red. Restore,
re-run green. Record the break/restore in the commit message body.

## 9. Commit

One conventional commit, e.g.:

```
feat: Expose CTS dummy-load candidates as a CtsConfig parameter and CLI flag

- CtsConfig gains dummy_cells: Vec<String>; Default carries the
  previous seven DUMMY_CANDIDATES sky130 masters in order and is now
  the single source (the tree.rs const is deleted)
- dummy_candidates takes the caller-supplied name list;
  repair_clock_levels passes cfg.dummy_cells; run_cts bails on an
  empty list like buf_list
- cts gains --dummy-cells <NAMES>: one whitespace- or comma-separated
  value sharing the --buf-list splitter; empty is a clap usage error,
  unknown/wrong-shaped cells remain the loud
  "cts repair: dummy macro ..." errors inside dummy_candidates
- tests: cli_cts_config_flags covers the fifth flag;
  cli_cts_nondefault_dummy_cells_reaches_run_cts proves a non-default
  list reaches candidate resolution; test_cts_config_default_dummy_cells
  pins the default; fail-proof: ignoring dummy_cells in cts_config()
  turns both CLI tests red, restored
- docs/e5-cts.md: §2.9 names the configured list, §2.10 gains the flag
  row and contract, §4 test rows updated
- version 0.18.22 -> 0.18.23 (patch: functional CLI addition)

<agent trailer>
```

## Contingencies

- **`&String` vs `&str` in `dummy_candidates`** — `StringInterner::get`
  takes `&str`; deref coercion should cover `&String`, but if not, pass
  `name.as_str()` at the two `get` sites only.
- **clippy `ptr_arg`-style lint on `&[String]`** — if clippy prefers
  `&[impl AsRef<str>]` or complains, the simplest compliant shape is
  `names: &[String]` kept and any lint addressed locally; do not switch
  the config field type.
- **`Vec<String>` vs `[&str; 7]` assert in the new core test** — compare
  via `assert_eq!(cfg.dummy_cells, vec![...String...])` or map to
  `Vec<&str>`; pick whichever compiles cleanest.
- **Reviewer vetoes the `run_cts` empty-`dummy_cells` bail** — it is a
  three-line decided addition (overview §"Validation boundary"); the
  CLI still rejects empty, so removal is safe but leaves the silent
  no-dummy API path.
- **PDK missing in CI** — the e2e test uses `require()` like the
  existing CTS CLI tests and fails loudly, per AGENTS §2 (no silent
  skips).

## Files

- `crates/grus-eda-core/src/cts/mod.rs`
- `crates/grus-eda-core/src/cts/tree.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/e5-cts.md`
- `Cargo.toml`
- `Cargo.lock`
