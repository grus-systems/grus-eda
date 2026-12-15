# verification — measurement protocol

This ticket's evidence is structural, not a reference-tool
comparison. Record everything in a `docs/results/2026-12.md` entry
(append at the end of the shard; match the existing `### YYYY-MM-DD —
slug:` style, state machine/what-ran-vs-untested honestly).

## 0. Baseline capture — before any edit

```sh
git rev-parse HEAD
wc -l -c crates/grus-eda/src/main.rs

cargo test --workspace --profile verify -- --list \
  > /tmp/grus-list-before.txt 2>&1

# normalized test-name set
rg ': test$' /tmp/grus-list-before.txt \
  | sed 's/: test$//' | sort -u > /tmp/grus-names-before.txt
wc -l /tmp/grus-names-before.txt
```

The `--list` run doubles as the verify-profile build warm-up; it
compiles all test targets but runs nothing (no PDK/design inputs
needed). Expect the `grus-eda` bin to contribute exactly 15 names,
all `tests::*`.

## 1. Mechanical proofs (after the edit, before the full suite)

```sh
# production portion byte-identical through line 3405
diff <(git show HEAD:crates/grus-eda/src/main.rs | head -n 3405) \
     <(head -n 3405 crates/grus-eda/src/main.rs)
# -> empty

# tail is exactly the declaration
tail -n 2 crates/grus-eda/src/main.rs
# -> #[cfg(test)] / mod tests;

# moved body is a pure dedent of old lines 3408-4584
diff <(git show HEAD:crates/grus-eda/src/main.rs \
       | sed -n '3408,4584p' | sed 's/^    //') \
     crates/grus-eda/src/tests.rs
# -> empty

wc -l -c crates/grus-eda/src/main.rs crates/grus-eda/src/tests.rs
# -> compare with mechanics.md predictions
```

## 2. Test-name set equality

```sh
cargo test --workspace --profile verify -- --list \
  > /tmp/grus-list-after.txt 2>&1

rg ': test$' /tmp/grus-list-after.txt \
  | sed 's/: test$//' | sort -u > /tmp/grus-names-after.txt

diff /tmp/grus-names-before.txt /tmp/grus-names-after.txt
# -> empty; record both wc -l counts in the shard
```

Set equality, not count equality: a rename that preserves the count
must still fail this check.

## 3. Full verify (the ticket's Verify block)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both must pass. The suite is heavy (workflow.toml notes ~2196 s for
dev-profile drt legs on M4; verify profile is faster but still long —
this is expected, not a hang).

## 4. Shard entry contents

Append to `docs/results/2026-12.md`:

- date `2026-12-16`, slug `code-test-module-extract`, one-line
  verdict (mechanical move, no version bump, no behavior claim);
- machine + profile, matching neighboring entries' preamble style;
- before/after `wc -l -c` table for `main.rs` and `src/tests.rs`;
- the normalized `-- --list` name counts before/after and the empty
  `diff` result (state the exact commands);
- the three proof diffs from §1 (state they were empty);
- explicit "what ran vs untested": full workspace suite + clippy ran;
  no reference-tool comparison applies — this is a structural move;
- note that `sta/analysis.rs` and `drt/maze.rs` extractions are
  deferred to later tickets.

## 5. Commit

One commit, explicit paths only (never `git add -A`):

- `crates/grus-eda/src/main.rs`
- `crates/grus-eda/src/tests.rs`
- `docs/results/2026-12.md`

Suggested message (Conventional Commits, repo trailer convention):

```
refactor: Extract the CLI test module into src/tests.rs

- Replace the inline #[cfg(test)] mod tests block in main.rs with
  `#[cfg(test)] mod tests;` and move the body, dedented, to
  crates/grus-eda/src/tests.rs
- Pilot for the sta/analysis.rs and drt/maze.rs extractions;
  production code is byte-identical outside the declaration
- Record before/after line/byte counts and the identical
  --list test-name set in docs/results/2026-12.md
- No version bump: test-module move only, no functional change

Generated with [Devin](https://devin.ai)

Co-Authored-By: Devin <158243242+devin-ai-integration[bot]@users.noreply.github.com>
```

## Risks

- **`include_str!` path**: resolved by choosing `src/tests.rs`
  (same directory as `main.rs`); a wrong choice fails at compile
  time in `sdc_examples_parse`, caught by `cargo check --tests` or
  the first `cargo test` build — cheap and loud.
- **Dedent drift**: the §1 diff proof catches any line the mechanical
  rule missed; do not hand-fix discrepancies — redo the extraction.
- **Name-set false pass**: comparing counts instead of sorted names
  would miss renames — the protocol diffs sorted unique names.
- **Accidental extra edits**: `git status` before commit must show
  exactly the three files above (plus already-committed design docs);
  anything else means scope creep — stop and reassess.
