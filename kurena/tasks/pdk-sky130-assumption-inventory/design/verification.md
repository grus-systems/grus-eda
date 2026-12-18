# Verification

## Positive checks

1. `python3 tests/designs/pdk_assumption_scan.py` → exit 0.
   - rows.json schema valid; `uncovered_hits: 0`;
     `pdk_assumption_census.json` fresh (all fields match a rescan;
     `input_sha256` covers scanned file bytes, not the git HEAD).
2. `python3 tests/designs/pdk_assumption_scan.py --write && git
   diff --exit-code tests/designs/pdk_assumption_census.json` →
   clean (deterministic regeneration).
3. `wc -c tests/designs/pdk_assumption_census.json` → well under
   1 MB (aggregates only).
4. `python3 tests/designs/pdk_assumption_scan.py --dump-hits | wc
   -l` ≈ census `hit_counts.total` (sanity; exact equality if the
   dump prints one line per hit).
5. Spot-verify region classification survived: `--dump-hits`
   filtered to `crates/grus-eda-core/src/test_support.rs` shows
   `test-file`; `cts/mod.rs` sky130 hits split production (lines
   ~46-58) vs test-inline (lines >110); `legalize.rs` production
   hits are not swallowed by the early `#[cfg(test)]` items.
6. `python3 -c "import json; json.load(open('tests/designs/pdk_assumption_rows.json'))"` — parses; class values ⊆ the six (also enforced by the scanner).
7. Acceptance cross-check, one by one: six classes only; stable
   unique ids; mandated examples classified; `crates/grus-eda-core/tests/`
   hits summarized as test-side; census records file/hit counts +
   uncovered=0 + production rows; docs/results.md count and
   latest-entry updated in the same commit; no production Rust /
   Cargo.* diffs; no support claims added.

## Negative proofs (prove the checker can fail — AGENTS §7 lesson 7)

Each is temporary; restore afterward and re-run the positive check.

1. **Uncovered hit:** append a line containing `sky130` to a
   production file (e.g. a comment-free `const` in
   `crates/grus-eda-core/src/lib.rs` — pick a spot that stays
   `production` region) → check exits 1 and names the hit.
   Restore.
2. **Comment auto-class sanity:** the same token inside a `//`
   comment → still exits 0 (documents the comment policy is real,
   not accidental).
3. **Row removal:** delete one `production-blocker` row → check
   exits 1 listing its hits as uncovered. Restore.
4. **Schema violation:** set a row's `class` to `blocker` →
   exits 1. Restore.
5. **Stale census:** hand-edit one count in `census.json` →
   exits 1. Restore via `--write`.
6. **Region sanity:** if any `unknown` spans appear in
   `unknown_region_spans`, investigate before committing — the
   classifier should produce none on this tree.

## Repo gates

- `cargo test --workspace --profile verify` — must pass (no Rust
  changes; record actual pass counts in the results entry).
- `cargo clippy --workspace --all-targets -- -D warnings` — clean.
- `git status` — only the spec's `## Files` paths changed; no
  `Cargo.toml`/`Cargo.lock`, no `crates/*/src/*.rs` production
  edits, no PDK data, nothing under `runs/` or other gitignored
  dirs staged.
- Python is stdlib-only: `rg -n "^import |^from "
  tests/designs/pdk_assumption_scan.py` shows only stdlib modules
  (`json`, `re`, `sys`, `pathlib`, `hashlib`, `fnmatch`-free
  custom matcher, etc.).
