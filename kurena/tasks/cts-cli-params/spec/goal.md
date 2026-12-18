# cts-cli-params: expose CtsConfig constructor parameters as `grus-eda cts` CLI flags

`grus-eda cts` currently invokes `run_cts` with `CtsConfig::default()` —
hardcoded sky130 buffer macros (`sky130_fd_sc_hd__clkbuf_8/4/2`, root
`clkbuf_16`), hardcoded wire layer `met2`, hardcoded `max_loads = 8` — and
the CLI exposes no override. The gf180mcuD CTS probe measured the cost of
that: every input load phase succeeds on gf180mcuD and the run then dies at
`cts: buffer macro 'sky130_fd_sc_hd__clkbuf_8' not in the tech DB`
(`first_blocking_class: grus_buffer_resolution`, committed in
`tests/designs/gf180mcu/cts_probe_census.json`). This ticket makes the four
constructor parameters real CLI flags with unchanged defaults. It is a
small production change: flags + wiring + tests + docs, nothing else.

Public baseline facts:

- `crates/grus-eda-core/src/cts/mod.rs` documents `CtsConfig` as
  "constructor parameters mirroring the TritonCTS command-line knobs":
  `buf_list` (ordered strongest → weakest), `root_buf`, `max_loads`,
  `wire_layer`. `CtsConfig::default()` pins the sky130/TritonCTS values.
- `crates/grus-eda/src/main.rs` `Commands::Cts` builds
  `CtsConfig::default()` inline; `CtsArgs` today carries only file paths
  plus `--report`.
- The workspace version is `0.18.21` in the root `Cargo.toml`; per
  `AGENTS.md` a functional change bumps patch in the same commit.
- Existing CTS tests (`cts::tests::*`, `cli_cts_parse_and_gcd_e2e`) and
  the committed goldens (`tests/designs/gcd/gcd.cts.reference.json` etc.)
  all exercise the default configuration; they must keep passing
  byte-identically because defaults do not change.

## Required change

- Add four flags to `CtsArgs` in `crates/grus-eda/src/main.rs`:
  - `--buf-list <NAMES>` — tree buffer macros strongest → weakest, as a
    single whitespace- or comma-separated value mirroring the TritonCTS
    `-buf_list "..."` spelling; default exactly
    `sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2`.
  - `--root-buf <NAME>` — default exactly `sky130_fd_sc_hd__clkbuf_16`.
  - `--wire-layer <LAYER>` — default exactly `met2`.
  - `--max-loads <N>` — default exactly `8`.
- Wire them into the `CtsConfig` passed to `run_cts` in the
  `Commands::Cts` handler instead of `CtsConfig::default()`. When no flag
  is given the constructed config must be field-for-field identical to
  today's default — no behavior change, no reordering, no revalidation.
- `--help` text must state the default and the ordering contract
  (strongest → weakest) for `--buf-list`.
- Input validation belongs at the existing boundary: empty `--buf-list`
  (after splitting/trimming) is a CLI usage error, not a runtime panic.
  No other cleverness — unknown cell names or layers remain the loud
  runtime errors they already are inside `run_cts`.
- Bump `[workspace.package] version` to `0.18.22` in the same commit as
  the functional change.

## Required evidence

- Unit- or integration-level proof that non-default flag values reach the
  `CtsConfig` handed to `run_cts` (e.g. an arg-parsing test plus a config
  construction test, or an end-to-end invocation that fails inside
  `run_cts` naming the non-default macro — either is fine as long as the
  wiring is what is proven).
- The existing CTS test suite passes unchanged: no golden edits, no
  expectation edits, because defaults are byte-identical.
- Update the `grus-eda cts` CLI documentation in `docs/e5-cts.md` (or
  wherever the CLI surface is documented) with the four flags and their
  defaults, in the established style.

## Non-goals

- No change to any default value, tree construction, sizing, delay model,
  or legalization logic.
- No PDK-name inference, cell-name rewriting, or automatic prefix magic —
  the user passes exact macro names.
- No gf180 probe harness changes and no gf180 re-measurement in this
  ticket; re-measuring with the new flags is a separate step after merge.
- No changes to other subcommands, no refactoring beyond what the wiring
  needs.

## Files

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs` (or wherever CLI-level tests live)
- `Cargo.toml`
- `Cargo.lock`
- `docs/e5-cts.md`

## Verify

- test-workspace
- clippy
