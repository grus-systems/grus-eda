# Implementation steps

One commit. All line numbers refer to `HEAD`'s
`crates/grus-eda-core/src/sta/analysis.rs` (see `mechanics.md`).

## 0. Baseline capture

Run the §0 commands in `verification.md`: `git rev-parse HEAD`,
`wc -l -c` on `analysis.rs`, workspace `-- --list` into
`/tmp/grus-list-before.txt`, normalize to
`/tmp/grus-names-before.txt`. Do not edit anything before this
finishes — the listing needs the pre-move tree. Expect the
`grus-eda-core` lib to contribute exactly 125 names under
`sta::analysis::tests::*`.

## 1. Extract the body to `analysis/tests.rs`

From a clean tree at the recorded HEAD:

```sh
mkdir -p crates/grus-eda-core/src/sta/analysis
git show HEAD:crates/grus-eda-core/src/sta/analysis.rs \
  | sed -n '9546,17193p' | sed 's/^    //' \
  > crates/grus-eda-core/src/sta/analysis/tests.rs
```

This writes the dedented module body. Do not add a header
comment, `#[cfg(test)]`, or a `mod tests {}` wrapper — the file
*is* the module.

## 2. Replace the inline module with the declaration

```sh
{ head -n 9543 crates/grus-eda-core/src/sta/analysis.rs
  printf '#[cfg(test)]\nmod tests;\n'
} > /tmp/analysis.rs.new \
  && mv /tmp/analysis.rs.new crates/grus-eda-core/src/sta/analysis.rs
```

`head -9543` keeps the blank line 9543 as the separator before
the declaration. Result: 9,545 lines ending in `mod tests;`.

(An editor performing the same two operations — delete lines
9544–17194, insert the two-line declaration — is equivalent; the
§1 proofs in `verification.md` are the arbiter, not the tool
used.)

`run_sta_with_state` (old lines 2796–2807) is inside the kept
region — no action needed; its disposition is recorded in
`mechanics.md`.

## 3. Quick compile check

```sh
cargo test -p grus-eda-core --lib --profile verify -- --list \
  | rg 'sta::analysis::tests::' | wc -l    # expect 125
```

This rebuilds only the `grus-eda-core` lib test target under the
verify profile. A compile error here (e.g. a module-path surprise
— `analysis/tests.rs` not resolving — or a `super::` resolution
issue) is cheap to fix now: if `tests.rs` fails to resolve, the
fallback `analysis/tests/mod.rs` layout is the only alternative,
and reaching for it means updating `mechanics.md` first. Then
run the §1 proof diffs and `wc -l -c`.

## 4. Post-move listing + proofs

Run §1–§2 of `verification.md`: the three `diff`s must be empty,
the normalized name sets must diff empty, and the byte/line
counts must match the predictions (or the discrepancy must be
explained and root-caused — a pure move has no legitimate source
of drift).

## 5. Full verify

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both green. This is the long pole; let it run.

## 6. Results shard + commit

- Append the `docs/results/2026-12.md` entry per
  `verification.md` §4.
- `git status` — stage exactly three paths: `analysis.rs`
  (modified), `analysis/tests.rs` (new),
  `docs/results/2026-12.md` (modified). The
  `kurena/tasks/sta-analysis-test-extract/design/` docs are
  pipeline artifacts — leave them for the pipeline's own commit;
  any other modified file means scope creep, stop and reassess.
- Commit with explicit paths and the message in
  `verification.md` §5.

## Verify

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

## Out of scope (do not touch)

- `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/tests/drt.rs` — later tickets.
- Root `Cargo.toml` / `Cargo.lock` and
  `crates/*/Cargo.toml` — no version bump.
- `run_sta_with_state` and any other `#[cfg(test)]` items outside
  the module — disposition recorded, not moved.
- Any `cargo fmt` run.
