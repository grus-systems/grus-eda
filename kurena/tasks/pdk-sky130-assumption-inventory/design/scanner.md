# Scanner, rows, and census — `pdk_assumption_scan.py`

One stdlib-only Python file does scan → classify → coverage-check →
emit/verify census. Everything below is deterministic: sorted file
order, sorted JSON keys, no timestamps, no wall-clock data in the
committed output.

## File sets

```python
REPO_ROOT = Path(__file__).resolve().parents[2]   # tests/designs/ → root
SRC_ROOTS   = ["crates/grus-eda/src", "crates/grus-eda-core/src"]
TEST_ROOTS  = ["crates/grus-eda-core/tests"]
```

- Collect `*.rs` under each root, sorted by repo-relative POSIX path.
- `TEST_ROOTS` files are group `integration-tests`; `SRC_ROOTS` files
  are group `src`. (`crates/grus-eda/src/tests.rs` lives in `src` but
  is classified `test-file` by the region rules below.)
- `--root PATH` overrides `REPO_ROOT` (used by the negative tests).
- `benches/`, `build.rs`, non-`.rs` files: not scanned.

## Per-file lexer (code/comment/string mask)

The scanner needs two things from Rust source text: (a) brace
matching that ignores braces inside strings/comments, and (b) a
per-character class so a hit inside a `//`/`/* */` comment can be
auto-classified `documentation-only`.

Produce, per line, a parallel class array with values:

- `code` — real code, including string/char **delimiters** and
  literal contents. A token inside `"sky130_fd_sc_hd__clkbuf_8"` or
  `'x'` is `code` context (it is behavior).
- `comment` — inside `//` line comments or (nested) `/* … */` block
  comments, delimiters included.
- `string` — inside the *content* of a string literal. Treated as
  `code` for hit context (see below); the separate class exists only
  so delimiters vs content stay distinct if needed later.

States carried across lines: `code`, `line_comment`,
`block_comment(depth)` (Rust block comments nest), `string`,
`raw_string(hash_count)`, `char`. Handle `"…"` with `\` escapes;
`r"…"`, `r#"…"#`, `r##"…"##`; prefixed forms `b"…"`, `br#"…"#`,
`c"…"`, `cr#"…"#` (the `b`/`c`/`r`/`#` prefix chars are `code`, the
quoted body is `string`); char literals `'x'`, `'\n'`, `'\''` — a `'`
opens a char literal only when followed by (escape | exactly one
char) then `'`; otherwise it is a lifetime and stays `code`.

The lexer is a heuristic, not a Rust parser. If it ever disagrees
with reality the failure direction must be safe: an unterminated
string/comment at EOF leaves the rest of the file `code` (hits then
need rows — loud, never silent). Documented limitation: multi-line
`#[cfg( … )]` attributes are not recognized (see region rules).

## Token families

All matching is case-insensitive (`re.IGNORECASE`). A *hit* is
`(file, line, col, family, match_text, region, context)` where
`match_text` is the regex match and `context ∈ {code, comment}`
(`string` content reports as `code`).

| family id | matcher | notes |
|---|---|---|
| `pdk-name` | regex `sky130\w*` | substring; `\w*` captures `sky130`, `sky130hd`, `sky130_fd_sc_hd`, `sky130A`, `sky130_fd_sc_hd__tt_025C_1v80` as distinct `match_text`s |
| `pdk-lib-path` | regex `libs\.ref` | PDK `libs.ref` path component |
| `pdk-corner` | regex `tt_025C_1v80` | sky130 tt Liberty corner filename |
| `site-token` | regex `(?<![A-Za-z0-9_])unithd(?![A-Za-z0-9_])` | word-bounded site name |
| `cell-fragment` | regex `(?:clkbuf|clkinv|clkdlybuf)\w*` | substring; captures `clkbuf_8`, `clkbuf_`, `clkinv_2`, `clkdlybuf*` |
| `layer-token` | regex `(?<![A-Za-z0-9_])(?:li1|mcon|met[1-5]|via[2-5]?)(?![A-Za-z0-9_])` | word-bounded; `via`/`via2`–`via5`; rejects `via12`, `met12`, `xmet1` |
| `magic-rule-id` | candidate regex `[A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+` **filtered by membership** in `RULE_IDS` (lowercased frozenset) | avoids `p.0`/`foo.0` false hits; `RULE_IDS` = every `rule: "…"` literal in `crates/grus-eda-core/src/drc/**/*.rs` plus every `(id)` inside `rule_name` templates, plus the 13 pre-registered ids — extracted mechanically at implement time (see inventory.md); record the extraction command in census.md |
| `model-id` | regex `(?<![A-Za-z0-9_])(?:RD_SCALE|WIRE_SLEW_FACTOR|dbu_per_micron|site_name|site_width_dbu|site_height_dbu|PDK_ROOT)(?![A-Za-z0-9_])` | pre-registered config identifiers |

Families are independent: `met1.1` yields both a `layer-token`
(`met1`) and a `magic-rule-id` (`met1.1`) hit on the same line.
Overlaps are expected and counted per family — do not deduplicate
across families.

## Region classifier

Regions: `production`, `test-inline`, `test-file`,
`test-integration`, `unknown`.

Two passes over the collected files.

**Pass 1 — collect `#[cfg(test)] mod NAME;` file declarations.**
For every `src` file, scan the code-masked text for the attribute
regex `#\[\s*cfg\s*\(\s*test\s*\)\s*\]` (single line only). For each
hit, find the gated item (below); when the item head matches
`mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;`, resolve the module file:

- declaring file basename ∈ {`mod.rs`, `main.rs`, `lib.rs`} → base
  dir = its parent directory;
- otherwise → base = `<parent>/<file_stem>/` (Rust 2018 path rules).
- candidates: `base/NAME.rs`, then `base/NAME/mod.rs`; first that
  exists becomes a `test-file`. If neither exists, record the
  declaration site as an `unknown` region span (loud — this should
  never happen in a compiling repo).

This resolves the three real cases: `main.rs` → `src/tests.rs`,
`lib.rs` → `src/test_support.rs`, `sta/analysis.rs` →
`sta/analysis/tests.rs`.

**Pass 2 — per-file line regions.**

1. `integration-tests` group → every line `test-integration`.
2. File ∈ test-file set → every line `test-file`.
3. Otherwise, walk `#[cfg(test)]` attributes in code-mask order.
   For each, scan forward from just after the attribute's `]`
   (same line remainder included) tracking `()`/`[]` depth; the
   first `{` or `;` at depth 0 decides:
   - `{` → brace-match over code-masked text to the closing `}`;
     span = attribute line … closing-brace line → `test-inline`.
     Covers `mod tests { }`, `#[cfg(test)] fn … { }`,
     `#[cfg(test)] static X: T = T { … };`, etc.
   - `;` → span = attribute line … semicolon line → `test-inline`.
     If the item head is `mod NAME ;`, pass 1 already consumed it
     for file resolution; the declaration lines themselves are
     `test-inline`.
   - brace match hits EOF first → span = attribute line … EOF →
     **`unknown`** (never silently test).
   - attribute with no item before EOF → that line `unknown`.
4. Merge overlapping spans; every other line → `production`.

`#[cfg(test)]` on a struct field (`legalize.rs:581`) or a single
`use`/`const` item yields a small `test-inline` span — correct,
since `cfg(test)` excludes it from production builds.
`#[cfg(all(test, …))]`, `#[cfg_attr(test, …)]`, and multi-line
`#[cfg( … )]` are **not** recognized → their items stay
`production` (conservative: may over-require rows, never
under-covers). `#[cfg(test)]` inside comments/strings is invisible
(masked). Nested `#[cfg(test)]` inside an already-test span is
harmless (union of spans).

A hit's region is the region of its line. Hits never span lines
(all patterns are single-line).

## Hit context and auto-classification

- `context = comment` when every character of `match_text`'s span is
  class `comment` on that line; otherwise `code` (string content
  counts as `code`).
- Comment hits are **always** effective-class `documentation-only`
  and never require a row — a token inside a comment cannot affect
  behavior. This is the documented "explicitly grouped" escape in
  the spec. Rows cannot claim comment hits.
- Uncovered hits in region `test-inline`/`test-file`/
  `test-integration` are effective-class `test-only` (summarized as
  test-side coupling, never production blockers — including the
  `crates/grus-eda-core/tests/` summary the spec requires).
- Uncovered hits in region `production`/`unknown` with
  `context = code` → **uncovered** → checker exits nonzero and
  prints `file:line: family: match_text` for each.

## Rows — `tests/designs/pdk_assumption_rows.json`

```jsonc
{
  "schema": "pdk-assumption-rows/1",
  "rows": [
    {
      "id": "lef-site-unithd",                    // stable kebab-case id, unique
      "class": "production-parameter",            // one of the six, enforced
      "paths": ["crates/grus-eda-core/src/readers/lef.rs"],   // segment globs
      "match": {"family": "site-token", "token": "unithd"}, // optional
      "regions": ["production", "unknown"],       // optional; default all
      "effect": "what the assumption does",
      "gf180_impact": "what breaks or mis-measures on gf180mcuD",
      "evidence": ["crates/grus-eda-core/src/readers/lef.rs:485"],
      "follow_up": "named seam or follow-up ticket"
    }
  ]
}
```

Rules:

- `class` ∈ {`production-blocker`, `production-parameter`,
  `production-calibration`, `test-only`, `documentation-only`,
  `false-positive`} — anything else is a schema error.
- `paths`: non-empty list of repo-relative POSIX globs. Matching is
  segment-wise: `**` crosses directories, `*`/`?`/`[...]` stay within
  one path segment (implement a small matcher; do **not** use
  `fnmatch` on the whole path — its `*` crosses `/`).
- `match` (optional — omit for manual-audit rows that correspond to
  no scanned token, e.g. the gcell per-index alphas, and for the
  test-coupling declaration rows):
  - `family` required when `match` is present;
  - exactly one of `token` (case-insensitive equality against the
    hit's `match_text`) or `pattern` (regex, `re.IGNORECASE`,
    `re.search` against `match_text`).
  - **A match-less row can never classify a `production` or
    `unknown` hit** — it covers only test-region hits. This keeps
    audit rows from silently absorbing a future production hit in
    their `paths`; such a hit stays uncovered and fails the check.
    Every production/unknown hit therefore needs a row with an
    explicit `match`.
- `regions` (optional): subset of the five region names; default =
  all regions. Use it to keep a `production-blocker` row from
  absorbing `test-inline` hits in the same file (those stay
  `test-only` in the census class counts).
- `evidence`, `effect`, `gf180_impact`, `follow_up`: non-empty
  strings/lists. `evidence` is documentary (`path:line`, symbol
  names); coverage never depends on line numbers — they drift.
- Rows are evaluated **in file order; first covering row wins** a
  hit's class. Write specific rows before broad ones (e.g. token
  rows before a family-wide row). The scanner validates: unique ids,
  legal class, non-empty required fields, `paths` globs parse,
  `match.family` ∈ known families — violations exit nonzero.
- A row may cover zero hits (manual-audit findings). The census
  lists them under `audit_only_rows` so they stay visible.

## Census — `tests/designs/pdk_assumption_census.json`

Written by `--write`, verified fresh by the default check mode.
Compact aggregates only — **no per-hit dump**. Shape:

```jsonc
{
  "schema": "pdk-assumption-census/1",
  "ticket": "pdk-sky130-assumption-inventory",
  "input_sha256": "<sha256 of the exact scanned input set>",
  "scanner": {
    "path": "tests/designs/pdk_assumption_scan.py",
    "families": {"<id>": {"kind": "regex|literal-set", "source": "<pattern or extraction note>"}},
    "matching_rules": "<one-paragraph exact rules, mirrors this doc>",
    "region_rules": "<one-paragraph exact rules, mirrors this doc>",
    "coverage_rule": "<one-paragraph exact rules, mirrors this doc>"
  },
  "scan": {
    "file_counts": {"src": N, "integration-tests": N},
    "hit_counts": {
      "total": N,
      "by_family": {"<family>": N, ...},
      "by_region": {"<region>": N, ...},
      "by_context": {"code": N, "comment": N},
      "by_class": {"<class>": N, ...},
      "by_family_region_class": [
        {"family": "...", "region": "...", "class": "...", "count": N}, ...
      ]
    },
    "uncovered_hits": 0,
    "unknown_region_spans": [{"file": "...", "lines": "a-b"}, ...]
  },
  "rows": {
    "total": N,
    "by_class": {"<class>": N, ...},
    "production_rows": [
      {"id": "...", "class": "...", "paths": [...], "effect": "..."}
    ],
    "audit_only_rows": ["<row-id>", ...]
  }
}
```

- `by_family_region_class` sorted by (family, region, class);
  `production_rows` = rows whose class starts `production-`, sorted
  by id, compact fields only; `audit_only_rows` = row ids covering
  zero hits, sorted.
- `input_sha256` is provenance and freshness input: a SHA-256 over the
  sorted scanned relative paths and file bytes. Each path/byte string
  is encoded as decimal-byte-length ASCII, NUL, then the bytes before
  hashing. Unlike `git rev-parse HEAD`, it does not change when a
  commit only adds the census itself, so `--write` is byte-identical
  on an unchanged input set.
- Must stay well under 1 MB; if it ever approaches that, the design
  is wrong (aggregates only).

## CLI

```
python3 tests/designs/pdk_assumption_scan.py            # check (default)
python3 tests/designs/pdk_assumption_scan.py --write    # regenerate census.json
python3 tests/designs/pdk_assumption_scan.py --dump-hits [--root P]
```

Default check mode, in order:

1. Load + schema-validate `pdk_assumption_rows.json`.
2. Scan; compute hits, regions, contexts, coverage.
3. Any uncovered production/unknown code hit → print each
   `file:line: family: match_text` to stderr, exit 1.
4. `pdk_assumption_census.json` missing, unparseable, or any field
   differs from a fresh in-memory census → print a one-line diff
   summary, exit 1 (stale census is a failure — the census must
   describe the current tree).
5. Exit 0.

`--dump-hits` prints every hit sorted by (file, line, family) — a
debug aid, never committed output.

## Determinism

- `sorted()` everywhere: file list, hits, JSON object keys
  (`json.dumps(..., sort_keys=True, indent=2)`), row lists.
- No timestamps, durations, PIDs, or environment data in the
  census. Running twice on the same tree must produce
  byte-identical `census.json`.
- The scanner itself must run in well under a second on this tree
  (~50 small files); record actual runtime in the results entry.
