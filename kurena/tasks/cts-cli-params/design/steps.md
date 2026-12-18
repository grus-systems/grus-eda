# cts-cli-params — Steps

One commit: flags + wiring + tests + docs + version bump. No core
changes, no golden regeneration, no default behavior change.

## 1. `crates/grus-eda/src/main.rs`

a. Add `CtsBufList` + `parse_cts_buf_list` directly above `CtsArgs`
   (`api.md` §`CtsBufList`).
b. Add the four `Option` fields to `CtsArgs` after `def_out`, before
   `report`, with the `value_name`s and `help` strings from `api.md`.
c. Add `impl CtsArgs { fn cts_config(&self) -> CtsConfig }` right after
   the struct — destructure `CtsConfig::default()`, override only
   `Some` fields.
d. In `Commands::Cts`, bind `let cts_config = args.cts_config();`
   before the `cts.tree` timing block and pass `&cts_config` to
   `run_cts` in place of `&grus_eda_core::cts::CtsConfig::default()`.
   Leave every other line in the arm untouched.

## 2. `crates/grus-eda/src/tests.rs`

Add the two tests from `tests.md` next to `cli_cts_parse_and_gcd_e2e`:

- `cli_cts_config_flags` — parse/config/help/empty-list assertions; no
  PDK needed.
- `cli_cts_nondefault_buf_list_reaches_run_cts` — real sky130 inputs,
  `--buf-list "sky130_fd_sc_hd__clkbuf_8,cts_probe_missing_buf"`,
  assert `run` errors naming `cts_probe_missing_buf` and neither
  output file exists.

Do not modify `cli_cts_parse_and_gcd_e2e` or any existing assertion.

## 3. `docs/e5-cts.md`

Add `### 2.10 CLI configuration` after §2.9 and the two §4 Tests rows,
per `docs.md`. No other doc edits.

## 4. Version bump

`Cargo.toml` `[workspace.package] version`: `0.18.21 → 0.18.22`
(functional CLI change → patch on 0.x, same commit). Run any cargo
command (`cargo check -p grus-eda` is enough) so `Cargo.lock` picks up
the new workspace version; verify the lock diff touches only the
`grus-eda` and `grus-eda-core` version lines.

## 5. Verify

```bash
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
cargo build -p grus-eda
./target/debug/grus-eda cts --help   # eyeball the four flags + defaults
```

The `--help` eyeball is redundant with the `DisplayHelp` test but cheap;
the test is the committed proof.

## 6. Fail-proof

Break `cts_config()` to ignore `self.buf_list` (always use the default
list), confirm `cli_cts_config_flags` and
`cli_cts_nondefault_buf_list_reaches_run_cts` go red, restore, re-run
green. Record the break/restore in the commit message body.

## 7. Commit

One conventional commit, e.g.:

```
feat: Expose CtsConfig constructor parameters as cts CLI flags

- CtsArgs gains --buf-list/--root-buf/--wire-layer/--max-loads as
  Option fields over CtsConfig::default(); cts_config() overrides only
  present flags so a no-flag run is field-for-field the default
- --buf-list parses one whitespace- or comma-separated value
  (strongest -> weakest) via a clap value_parser; an empty list is a
  usage error before any file load
- run_cts handed &args.cts_config(); unknown macros/layers and
  max_loads < 2 remain the existing loud run_cts errors
- tests: cli_cts_config_flags (parse/config/help/empty) and
  cli_cts_nondefault_buf_list_reaches_run_cts (bogus macro named by
  run_cts); fail-proof: ignoring buf_list turns both red, restored
- docs/e5-cts.md gains the 2.10 CLI table + test rows
- version 0.18.21 -> 0.18.22 (patch: functional CLI addition)

<agent trailer>
```

## Contingencies

- **clap rejects `Option<CtsBufList>` with a custom parser** — fall
  back to `buf_list: Option<String>` where `parse_cts_buf_list`
  returns the normalized `names.join(" ")` after the same nonempty
  check, and split with `split_whitespace()` inside `cts_config()`.
  Same semantics, one less newtype; update `api.md` accordingly.
- **`DisplayHelp` assertion API differs** — `err.kind()` /
  `err.to_string()` are stable clap 4 APIs; if `to_string()` lacks the
  body, use `err.render().to_string()`.
- **`--max-loads 0`/`1` parse but fail late** — intended: `run_cts`'s
  `>= 2` bail is the existing boundary; do not add a clap range
  parser (spec: no other cleverness).
- **PDK missing in CI** — the e2e test uses `require()` like the
  existing CTS CLI test and fails loudly, per AGENTS §2 (no silent
  skips).

## Files

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/e5-cts.md`
- `Cargo.toml`
- `Cargo.lock`
