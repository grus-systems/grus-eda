# Implementation steps

Ordered so each step leaves the tree checkable. The scanner is
built iteratively against the real tree — do not write all rows
before seeing real hits.

## 1. Scanner skeleton + lexer

- `tests/designs/pdk_assumption_scan.py`: repo-root resolution
  (`parents[2]`, `--root` override), file collection (three roots,
  `*.rs`, sorted posix paths), the per-line code/comment/string
  lexer from `scanner.md`.
- Self-check the lexer on a few known-tricky spots before
  continuing: `format!("…{x}…")` strings with braces
  (`cts/tree.rs:1219`), `r#"…"#` LEF fixtures (`drc/antenna.rs:1110`),
  char-vs-lifetime (`'a` lifetimes are everywhere), nested
  `/* */` if any exist.

## 2. Region classifier

- Pass 1: `#[cfg(test)] mod NAME;` collection + module-file
  resolution; verify it finds exactly `src/tests.rs`,
  `src/test_support.rs`, `sta/analysis/tests.rs`.
- Pass 2: `#[cfg(test)]` item spans (`{`-first → brace match;
  `;`-first → semicolon; EOF → `unknown`); merge spans.
- Spot-check against known cases: `legalize.rs` (cfg(test) items at
  286–763 *before* production code and `mod tests` at 1785 —
  production must NOT be swallowed), `analysis.rs:3000`
  (`#[cfg(test)] fn` mid-file, `mod tests;` at EOF),
  `parasitics.rs:1280` (test mod to EOF).

## 3. Families

- Implement the eight families from `scanner.md`.
- Extract `RULE_IDS`: run the two `rg` commands in
  `inventory.md`, union + lowercase + dedupe; assert the 13
  pre-registered ids are a subset; record count + command in
  `design/census.md`.
- `--dump-hits` mode; eyeball first hits for regex bugs
  (`via12`/`met12`/`p.0` must not hit; `met1.1` should double-hit
  layer-token + magic-rule-id).

## 4. Rows iteration

- Start `pdk_assumption_rows.json` from the seeds in
  `inventory.md` (schema per `scanner.md`); implement rows.json
  validation first so bad rows fail loudly.
- Run check mode; triage uncovered hits into: new rows, region
  classifier fixes (if a hit is genuinely test code misread as
  production), or family-pattern fixes (if a pattern over/under-
  matches). Never silence by widening a pattern blindly — each
  change is recorded.
- Keep rows ordered specific→general (first match wins).

## 5. Manual audit

- Work `manual-audit.md` area by area; for each write the outcome
  (finding → row id, or no-finding + reason). Add `match`-less
  audit rows where needed.
- Cross-check the six mandated examples all have explicit classes.

## 6. Census + docs

- `--write` → `pdk_assumption_census.json`; verify < 1 MB,
  byte-identical on re-run, `uncovered_hits: 0`.
- Write `docs/pdk-portability.md` per `docs.md`.
- Write `design/census.md` (method + measured results + Q1–Q6
  mapping + audit outcomes + not-run list).
- Append `docs/results/2026-12.md` entry; update `docs/results.md`
  count + latest-entry bullet in the same commit.

## 7. Verify + commit

- `python3 tests/designs/pdk_assumption_scan.py` → 0;
  `--dump-hits | wc -l` sanity vs census total.
- Negative proofs per `verification.md`; restore everything.
- `cargo test --workspace --profile verify` and
  `cargo clippy --workspace --all-targets -- -D warnings`.
- `git status`/`git diff` review: only spec files touched; stage
  explicit paths; commit per repo conventions (English Conventional
  Commit + agent trailer).
