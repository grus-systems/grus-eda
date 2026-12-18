# cts-cli-params — Overview

`grus-eda cts` builds `CtsConfig::default()` inline in the `Commands::Cts`
arm (`crates/grus-eda/src/main.rs:2693-2699`), so the four constructor
knobs documented on `CtsConfig` (`buf_list`, `root_buf`, `max_loads`,
`wire_layer` — `crates/grus-eda-core/src/cts/mod.rs:28-44`) are
unreachable from the CLI. The gf180mcuD CTS probe measured the cost:
every input load phase succeeds and the run dies at
`cts: buffer macro 'sky130_fd_sc_hd__clkbuf_8' not in the tech DB`
(`tests/designs/gf180mcu/cts_probe_census.json`,
`first_blocking_class: grus_buffer_resolution`). This ticket exposes
those four existing knobs as flags with unchanged defaults.

## Key decision — `Option` flags over `CtsConfig::default()`

`CtsArgs` gains four `Option` fields plus a private `cts_config()` that
destructures `CtsConfig::default()` and overrides only the `Some`
fields. A no-flag run is therefore field-for-field identical to today's
`CtsConfig::default()` **by construction**, and `CtsConfig::default()`
stays the single source of truth — the CLI never duplicates the sky130
literals, so a later default change cannot diverge silently.

Rejected alternatives:

- **clap `default_value` / `default_value_t`** — duplicates the default
  literals in `main.rs`; a later `CtsConfig::default()` change would
  silently diverge from the CLI.
- **`Vec<String>` + `value_delimiter`** — cannot express "one
  whitespace- or comma-separated value" plus the empty-list usage error
  cleanly, and invites repeated-flag semantics the spec does not ask
  for.
- **CLI-side macro/layer validation** — the spec keeps unknown names as
  the loud `run_cts` errors they already are (`tree.rs:1124-1155`).

## `--buf-list` parsing

`--buf-list` is a single clap value parsed by `parse_cts_buf_list`
into a private `CtsBufList(Vec<String>)`: split on `,` or any
whitespace, drop empty tokens, preserve input order. The
strongest → weakest ordering is a documented contract (it is what
`pick_buffer` and `balance_clock_trees` assume), not something the CLI
enforces. Zero names after splitting is a clap `value_parser` error —
nonzero exit during `Cli::parse`, before `run` and before any
LEF/DEF/Liberty/SDC load, never a panic.

`--root-buf`, `--wire-layer`, and `--max-loads` are plain `Option`s.
`run_cts` keeps its existing validations: `max_loads >= 2`, exactly-one-
input/output buffer shape, macro presence in the tech DB, and
`WireRc::from_layer` for the sizing layer. The CLI adds no cleverness.

## Boundary — what this does not fix

`repair_clock_levels` resolves `DUMMY_CANDIDATES` (`tree.rs:770-778`,
seven sky130 masters) unconditionally before its per-root skip checks,
so a non-sky130 run that gets past buffer and wire-layer resolution can
still fail at `cts repair: dummy macro ... not in tech DB`. That is the
separate `pdk-cts-config-seam` follow-up named in
`docs/pdk-portability.md`, not this ticket. There is no PDK inference,
cell-name rewriting, or prefix magic here — the user passes exact macro
and layer names.

## Non-goals

- No change to any default value, tree construction, sizing, delay
  model, legalization, or report schema.
- No changes to other subcommands; `CtsConfig` and `run_cts` signatures
  are unchanged.
- No gf180 probe-harness changes and no gf180 re-measurement; this is
  the seam that makes a later parameterized probe possible.
- No `docs/results.md` comparison entry — this is a CLI wiring change,
  not a reference-tool measurement.

## Files

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/e5-cts.md`
- `Cargo.toml`
- `Cargo.lock`
