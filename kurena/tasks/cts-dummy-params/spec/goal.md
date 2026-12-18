# cts-dummy-params: expose the dummy-load candidate list as a CtsConfig parameter and CLI flag

`repair_clock_levels` resolves its dummy-load masters from the hardcoded
`DUMMY_CANDIDATES` constant in `crates/grus-eda-core/src/cts/tree.rs` —
seven sky130 cells (`sky130_fd_sc_hd__clkbuf_1/2/4/8/16`,
`sky130_fd_sc_hd__clkinv_2`, `sky130_fd_sc_hd__inv_6`). The gf180mcuD
re-measurement after `cts-cli-params` (v0.18.22, with `--buf-list`,
`--root-buf`, `--wire-layer` pointed at gf180 cells) showed the cost:
input load and tree construction complete on gf180mcuD, and the run then
dies at `cts repair: dummy macro 'sky130_fd_sc_hd__clkbuf_1' not in tech
DB` in post-build clock level repair. This ticket makes the candidate
list a `CtsConfig` parameter with a `--dummy-cells` CLI flag, defaults
unchanged. It is a small production change in the exact shape of
`cts-cli-params`: one more config field + one flag + tests + docs.

Public baseline facts:

- `crates/grus-eda-core/src/cts/tree.rs` `DUMMY_CANDIDATES` is a fixed
  `#[str; 7]` constant. `dummy_candidates(tech, lib)` resolves it
  against the tech/lib DBs with the same loud-error rule as `buf_list`:
  each macro must exist with exactly one non-power input and one output;
  the input pin's Liberty `cap_rise` is the load one dummy adds. The
  order is a tie-break only — the greedy pick searches all candidates by
  |cap − remaining deficit|.
- `repair_clock_levels` already takes `cfg: &CtsConfig`, so a new config
  field reaches the resolution site without signature gymnastics.
- `CtsConfig` in `crates/grus-eda-core/src/cts/mod.rs` documents itself
  as "constructor parameters mirroring the TritonCTS command-line
  knobs"; `cts-cli-params` (v0.18.22) exposed the first four as CLI
  flags with the defaults pinned to the current sky130 values.
- Existing CTS tests and goldens exercise the default configuration;
  they must keep passing byte-identically because defaults do not
  change.
- The workspace version is `0.18.22` in the root `Cargo.toml`; per
  `AGENTS.md` a functional change bumps patch in the same commit.

## Required change

- Add a `dummy_cells: Vec<String>` field to `CtsConfig` with its
  `Default` exactly the current `DUMMY_CANDIDATES` list, in the current
  order. Document in the field comment that ordering is a tie-break only
  and that each cell must be a 1-input/1-output non-power macro resolved
  against the tech DB at repair time.
- Thread it through: `dummy_candidates` takes the name list as a
  parameter instead of reading the constant; `repair_clock_levels`
  passes `cfg.dummy_cells`. Remove the `DUMMY_CANDIDATES` constant or
  reduce it to the single source of the `Default` impl — no duplicated
  lists.
- Add `--dummy-cells <NAMES>` to `CtsArgs` in
  `crates/grus-eda/src/main.rs`, same spelling convention as
  `--buf-list` (one whitespace- or comma-separated value). Wire it into
  the `CtsConfig` construction exactly like the other four flags. When
  no flag is given the constructed config must be field-for-field
  identical to today's default.
- `--help` text states the default and that these are the dummy-load
  candidates for post-build clock level repair.
- Validation stays at the existing boundary: empty `--dummy-cells`
  (after splitting/trimming) is a CLI usage error. Unknown or
  wrong-shaped cells remain the loud runtime errors they already are
  inside `dummy_candidates`. No PDK inference, no prefix magic, no
  filtering of the user-supplied list.
- Bump `[workspace.package] version` to `0.18.23` in the same commit as
  the functional change.

## Required evidence

- Unit- or integration-level proof that a non-default `--dummy-cells`
  value reaches the candidate resolution (arg-parsing test plus config
  construction test, or an end-to-end invocation failing inside
  `dummy_candidates` naming the non-default macro — same standard as
  `cts-cli-params`).
- The existing CTS test suite passes unchanged: no golden edits, no
  expectation updates, no tolerance loosening.
- `cargo test --workspace --profile verify` and the clippy lane both
  pass.

## Non-goals

- No gf180mcuD re-measurement in this ticket — that happens after merge
  through the probe harness, same as `cts-cli-params`.
- No change to the repair algorithm, the greedy pick, the
  deficit/overshoot guards, or pass limits.
- No dummy-list derivation from `--buf-list`, no PDK or family
  inference.
- No STA, legalization, or writeback changes.

## Files

- `crates/grus-eda-core/src/cts/tree.rs`
- `crates/grus-eda-core/src/cts/mod.rs`
- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/e5-cts.md`
- `Cargo.toml`
- `Cargo.lock`
