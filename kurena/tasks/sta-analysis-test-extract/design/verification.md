# verification — measurement protocol

This ticket's evidence is structural, not a reference-tool
comparison. Record everything in a `docs/results/2026-12.md`
entry (append at the end of the shard; match the existing
`### YYYY-MM-DD — slug:` style — the
`code-test-module-extract` entry at line ~10283 is the closest
template — and state what-ran-vs-untested honestly).

## 0. Baseline capture — before any edit

```sh
git rev-parse HEAD
wc -l -c crates/grus-eda-core/src/sta/analysis.rs

cargo test --workspace --profile verify -- --list \
  > /tmp/grus-list-before.txt 2>&1

# normalized test-name set
rg ': test$' /tmp/grus-list-before.txt \
  | sed 's/: test$//' | sort -u > /tmp/grus-names-before.txt
wc -l /tmp/grus-names-before.txt
```

The `--list` run doubles as the verify-profile build warm-up; it
compiles all test targets but runs nothing (no PDK/design inputs
needed for listing). Expect the `grus-eda-core` lib to contribute
exactly 125 names matching `sta::analysis::tests::*`.

## 1. Mechanical proofs (after the edit, before the full suite)

```sh
# production portion byte-identical through line 9543
diff <(git show HEAD:crates/grus-eda-core/src/sta/analysis.rs \
       | head -n 9543) \
     <(head -n 9543 crates/grus-eda-core/src/sta/analysis.rs)
# -> empty

# tail is exactly the declaration
tail -n 2 crates/grus-eda-core/src/sta/analysis.rs
# -> #[cfg(test)] / mod tests;

# moved body is a pure dedent of old lines 9546-17193
diff <(git show HEAD:crates/grus-eda-core/src/sta/analysis.rs \
       | sed -n '9546,17193p' | sed 's/^    //') \
     crates/grus-eda-core/src/sta/analysis/tests.rs
# -> empty

wc -l -c crates/grus-eda-core/src/sta/analysis.rs \
        crates/grus-eda-core/src/sta/analysis/tests.rs
# -> compare with mechanics.md predictions:
#    analysis.rs  9,545 lines / 408,620 B
#    tests.rs     7,648 lines / 289,836 B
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

Set equality, not count equality: a rename that preserves the
count must still fail this check. Spot-check that the
`sta::analysis::tests::*` names are present in the after-list
(e.g. `rg 'sta::analysis::tests::' /tmp/grus-names-after.txt |
wc -l` = 125).

## 3. Full verify (the ticket's Verify block)

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both must pass. The suite is heavy — this is expected, not a
hang.

## 4. Shard entry contents

Append to `docs/results/2026-12.md` (template: the
`code-test-module-extract` entry, same date):

- date `2026-12-16`, slug `sta-analysis-test-extract`, one-line
  verdict (mechanical move, no version bump, no behavior claim);
- machine + profile + baseline `HEAD`, matching neighboring
  entries' preamble style;
- before/after `wc -l -c` table for `analysis.rs` and
  `analysis/tests.rs`;
- the normalized `-- --list` name counts before/after and the
  empty `diff` result (state the exact commands);
- the three proof diffs from §1 (state they were empty);
- explicit "what ran vs untested": full workspace suite + clippy
  ran; no reference-tool comparison applies — this is a
  structural move;
- note that `drt/maze.rs` and `tests/drt.rs` extractions remain
  deferred, and that `run_sta_with_state` stayed in `analysis.rs`
  (still used by `cts` tests).

## 5. Commit

One commit, explicit paths only (never `git add -A`):

- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `docs/results/2026-12.md`

Suggested message (Conventional Commits, repo trailer convention):

```
refactor: Extract the STA analysis test module into sta/analysis/tests.rs

- Replace the inline #[cfg(test)] mod tests block in
  crates/grus-eda-core/src/sta/analysis.rs with
  `#[cfg(test)] mod tests;` and move the body, dedented, to
  crates/grus-eda-core/src/sta/analysis/tests.rs
- Second step of the code-structure cleanup after the CLI
  pilot; production code is byte-identical outside the
  declaration
- run_sta_with_state stays in analysis.rs: cts tests call it
  via crate::sta::analysis
- Record before/after line/byte counts and the identical
  --list test-name set in docs/results/2026-12.md
- No version bump: test-module move only, no functional change

Generated with [Devin](https://devin.ai)

Co-Authored-By: Devin <158243242+devin-ai-integration[bot]@users.noreply.github.com>
```

## Risks

- **Module-path surprise**: if `analysis/tests.rs` does not
  resolve (it should — `analysis.rs` is a file module, the
  `drc/report.rs` precedent applies), compilation fails loudly
  at `cargo check --tests`; the only fallback is
  `analysis/tests/mod.rs`, which would need a `mechanics.md`
  update. Cheap and loud either way.
- **Dedent drift**: the §1 diff proof catches any line the
  mechanical rule missed; do not hand-fix discrepancies — redo
  the extraction.
- **Multi-line string hazard** (specific to this file, checked
  at planning time): the three `\`-continued literals are
  indent-insensitive by Rust semantics; had any plain
  multi-line `"..."` literal existed, dedenting would silently
  change its value — the planning scan found none, and the §1
  diff cannot see inside string values, so this rests on the
  recorded scan, not the diff.
- **Name-set false pass**: comparing counts instead of sorted
  names would miss renames — the protocol diffs sorted unique
  names.
- **Accidental extra edits**: `git status` before commit must
  show exactly the three files above (plus already-committed
  design docs); anything else means scope creep — stop and
  reassess.
