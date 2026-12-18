# cts-dummy-params — Overview

`repair_clock_levels` resolves its dummy-load masters from the
hardcoded `DUMMY_CANDIDATES` constant (`crates/grus-eda-core/src/cts/tree.rs:770-778`,
seven sky130 cells: `clkbuf_1/2/4/8/16`, `clkinv_2`, `inv_6`). The
gf180mcuD re-measurement after `cts-cli-params` (v0.18.22) showed the
cost: with `--buf-list`, `--root-buf`, `--wire-layer` pointed at gf180
cells, input load and tree construction complete and the run dies at
`cts repair: dummy macro 'sky130_fd_sc_hd__clkbuf_1' not in tech DB`.
This ticket makes the candidate list a `CtsConfig` parameter with a
`--dummy-cells` CLI flag — the same shape as `cts-cli-params`: one
more config field + one flag + tests + docs, defaults unchanged.

## Key decision — the default lives in `CtsConfig::default()`

`CtsConfig` gains `dummy_cells: Vec<String>`; `Default` carries the
seven literals directly, exactly like `buf_list`/`root_buf` already
do. The `DUMMY_CANDIDATES` const in `tree.rs` is deleted outright —
after the change nothing in `tree.rs` reads a name list; it only sees
`cfg.dummy_cells` through `dummy_candidates(tech, lib, names)`.
`CtsConfig::default()` stays the single source of truth, so a later
default change cannot diverge from a second copy.

Rejected alternatives:

- **Keep `DUMMY_CANDIDATES` as `pub(super)` and have `Default` collect
  it** — saves seven literals but makes the config default depend on a
  `tree.rs` internal and keeps a second name for the same list. The
  `buf_list` precedent (literals in `Default`) is the established
  pattern.
- **clap `default_value`** — duplicates the literals in `main.rs`;
  rejected for the same reason as `cts-cli-params`.
- **Derive the dummy list from `--buf-list` or the Liberty DB** —
  explicitly forbidden by the spec (no PDK inference, no prefix magic,
  no derivation).

## `--dummy-cells` parsing

Same spelling convention as `--buf-list`: one whitespace- or
comma-separated value. The split body is factored into a shared
`split_cts_names` helper used by both `parse_cts_buf_list` and the new
`parse_cts_dummy_cells`; each keeps its own newtype (`CtsBufList`,
`CtsDummyCells`) and its own empty-list error message. Zero names after
splitting is a clap `value_parser` error — nonzero exit during
`Cli::parse`, before `run` and before any file load.

Ordering is a documented tie-break contract, not enforced: the greedy
pick in `plan_dummies` searches all candidates by
`|cap − remaining deficit|` and only uses list order to break exact
cap ties.

## Validation boundary — unchanged in kind, one early guard added

- CLI: empty `--dummy-cells` after splitting is a usage error (same as
  `--buf-list`).
- `run_cts` prologue: `cfg.dummy_cells.is_empty()` bails next to the
  existing `buf_list`/`max_loads` checks — an empty list is a malformed
  config, not "no dummies"; without the guard a programmatic empty
  `CtsConfig` would silently disable §2.9 repair. (Decided addition;
  the CLI already makes it unreachable from the command line.)
- `dummy_candidates` keeps its existing loud-error rule at repair
  time: each name must exist in the tech DB with exactly one non-power
  input and one non-power output; the input pin's Liberty `cap_rise`
  is the load. Unknown or wrong-shaped cells still fail as
  `cts repair: dummy macro ...` — resolution stays where it already
  is, after tree build, before any per-root skip check.

## Non-goals

- No gf180mcuD re-measurement — that is the post-merge probe harness
  run, same as `cts-cli-params`.
- No change to the repair algorithm, greedy pick, deficit/overshoot
  guards, or pass limits.
- No dummy-list derivation from `--buf-list`, no PDK/family inference,
  no filtering of the user-supplied list.
- No STA, legalization, or writeback changes; no report-schema change
  (`CtsReport` does not echo `dummy_cells` — same as it does not echo
  `max_loads`/`wire_layer`).
- `docs/pdk-portability.md` stays untouched: its blocker rows describe
  the census snapshot and its `pdk-cts-config-seam` follow-up item
  covers reconciling them.

## Files

- `crates/grus-eda-core/src/cts/mod.rs`
- `crates/grus-eda-core/src/cts/tree.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/e5-cts.md`
- `Cargo.toml`
- `Cargo.lock`
