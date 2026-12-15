# Implementation steps

One commit. All line numbers refer to `HEAD`'s
`crates/grus-eda/src/main.rs` (see `mechanics.md`).

## 0. Baseline capture

Run the §0 commands in `verification.md`: `git rev-parse HEAD`,
`wc -l -c` on `main.rs`, workspace `-- --list` into
`/tmp/grus-list-before.txt`, normalize to `/tmp/grus-names-before.txt`.
Do not edit anything before this finishes — the listing needs the
pre-move tree.

## 1. Extract the body to `src/tests.rs`

From a clean tree at the recorded HEAD:

```sh
git show HEAD:crates/grus-eda/src/main.rs \
  | sed -n '3408,4584p' | sed 's/^    //' \
  > crates/grus-eda/src/tests.rs
```

This writes the dedented module body. Do not add a header comment,
`#[cfg(test)]`, or a `mod tests {}` wrapper — the file *is* the
module.

## 2. Replace the inline module with the declaration

```sh
{ head -n 3405 crates/grus-eda/src/main.rs
  printf '#[cfg(test)]\nmod tests;\n'
} > /tmp/main.rs.new \
  && mv /tmp/main.rs.new crates/grus-eda/src/main.rs
```

`head -3405` keeps the blank line 3405 as the separator before the
declaration. Result: 3,407 lines ending in `mod tests;`.

(An editor performing the same two operations — delete lines
3406–4585, insert the two-line declaration — is equivalent; the §1
proofs in `verification.md` are the arbiter, not the tool used.)

## 3. Quick compile check

```sh
cargo test -p grus-eda --profile verify -- --list \
  | rg 'tests::' | wc -l    # expect 15
```

This rebuilds only the `grus-eda` bin under the verify profile. A
compile error here (e.g. a missed `include_str!` path or a
`super::` resolution surprise) is cheap to fix now. Then run the §1
proof diffs and `wc -l -c`.

## 4. Post-move listing + proofs

Run §1–§2 of `verification.md`: the three `diff`s must be empty, the
normalized name sets must diff empty, and the byte/line counts must
match the predictions (or the discrepancy must be explained and
root-caused — a pure move has no legitimate source of drift).

## 5. Full verify

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both green. This is the long pole; let it run.

## 6. Results shard + commit

- Append the `docs/results/2026-12.md` entry per `verification.md` §4.
- `git status` — stage exactly three paths: `main.rs` (modified),
  `src/tests.rs` (new), `docs/results/2026-12.md` (modified). The
  `kurena/tasks/code-test-module-extract/design/` docs are pipeline
  artifacts — leave them for the pipeline's own commit; any other
  modified file means scope creep, stop and reassess.
- Commit with explicit paths and the message in `verification.md` §5.

## Verify

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

## Out of scope (do not touch)

- `crates/grus-eda-core/src/sta/analysis.rs`,
  `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/tests/drt.rs` — later tickets.
- Root `Cargo.toml` — no version bump.
- Any `cargo fmt` run — repo is not fmt-clean; out of scope.
