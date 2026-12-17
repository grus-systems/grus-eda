#!/usr/bin/env python3
"""Sky130-assumption census scanner for grus-eda.

Scans ``crates/grus-eda/src/**/*.rs`` and ``crates/grus-eda-core/src/**/*.rs``
for production code, plus ``crates/grus-eda-core/tests/**/*.rs`` for
test-side coupling, matches a fixed set of lexical token families, classifies
each hit by region (production / test) and curated row
(``tests/designs/pdk_assumption_rows.json``), and verifies that
``tests/designs/pdk_assumption_census.json`` is fresh.

Usage:
    python3 tests/designs/pdk_assumption_scan.py             # check (default)
    python3 tests/designs/pdk_assumption_scan.py --write     # regenerate census
    python3 tests/designs/pdk_assumption_scan.py --dump-hits # debug hit list
    python3 tests/designs/pdk_assumption_scan.py --root PATH # override repo root

Standard library only. Deterministic: sorted iteration, sorted JSON keys, no
timestamps in the committed census output.
"""

import argparse
import bisect
import hashlib
import json
import re
import sys
from pathlib import Path, PurePosixPath

REPO_ROOT = Path(__file__).resolve().parents[2]
SRC_ROOTS = ("crates/grus-eda/src", "crates/grus-eda-core/src")
TEST_ROOTS = ("crates/grus-eda-core/tests",)
ROWS_RELPATH = "tests/designs/pdk_assumption_rows.json"
CENSUS_RELPATH = "tests/designs/pdk_assumption_census.json"
DRC_RULES_RELPATH = "crates/grus-eda-core/src/drc"

CLASSES = (
    "production-blocker",
    "production-parameter",
    "production-calibration",
    "test-only",
    "documentation-only",
    "false-positive",
)
REGIONS = ("production", "test-inline", "test-file", "test-integration", "unknown")
TEST_REGIONS = ("test-inline", "test-file", "test-integration")
FAMILIES = (
    "pdk-name",
    "pdk-lib-path",
    "pdk-corner",
    "site-token",
    "cell-fragment",
    "layer-token",
    "magic-rule-id",
    "model-id",
)

# The 13 rule ids pre-registered by the ticket spec; unioned with the ids
# extracted mechanically from the DRC rule tables so the family keeps working
# even if the extraction drifts.
PRE_REGISTERED_RULE_IDS = frozenset(
    {
        "li.c1",
        "li.1",
        "li.7",
        "mcon.1",
        "met1.1",
        "met2.1",
        "met3.1",
        "met4.1",
        "met5.1",
        "via.1a",
        "via2.1a",
        "via3.1",
        "via4.1",
    }
)

# A dotted identifier candidate for the magic-rule-id family. Membership in
# RULE_IDS decides whether it is a hit, which keeps `p.0`, `self.0`, `foo.bar`
# and version strings out.
MAGIC_CANDIDATE = re.compile(r"(?<![A-Za-z0-9_])[A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z0-9_]+)+")

FAMILY_PATTERNS = {
    "pdk-name": re.compile(r"sky130\w*", re.IGNORECASE),
    "pdk-lib-path": re.compile(r"libs\.ref", re.IGNORECASE),
    "pdk-corner": re.compile(r"tt_025C_1v80", re.IGNORECASE),
    "site-token": re.compile(r"(?<![A-Za-z0-9_])unithd(?![A-Za-z0-9_])", re.IGNORECASE),
    "cell-fragment": re.compile(r"(?:clkbuf|clkinv|clkdlybuf)\w*", re.IGNORECASE),
    "layer-token": re.compile(
        r"(?<![A-Za-z0-9_])(?:li1|mcon|met[1-5]|via[2-5]?)(?![A-Za-z0-9_])",
        re.IGNORECASE,
    ),
    "model-id": re.compile(
        r"(?<![A-Za-z0-9_])(?:RD_SCALE|WIRE_SLEW_FACTOR|dbu_per_micron|site_name"
        r"|site_width_dbu|site_height_dbu|PDK_ROOT)(?![A-Za-z0-9_])",
        re.IGNORECASE,
    ),
}
FAMILY_ORDER = tuple(FAMILIES)

CFG_TEST_ATTR = re.compile(r"#\[\s*cfg\s*\(\s*test\s*\)\s*\]")


# ---------------------------------------------------------------------------
# Lexer: per-file code/comment/string mask
# ---------------------------------------------------------------------------


def _char_literal_end(text, i):
    """Return the end offset (exclusive) of a char literal starting at `i`,
    or None when `'` at `i` opens a lifetime instead."""
    n = len(text)
    j = i + 1
    if j >= n:
        return None
    if text[j] == "\\":
        # `\` escapes exactly one char; skip both before scanning for the
        # closing quote so `'\\'` and `'\''` terminate correctly.
        k = j + 2
        while k < n:
            ch = text[k]
            if ch == "\\":
                k += 2
                continue
            if ch == "'":
                return k + 1
            if ch == "\n":
                return None
            k += 1
        return None
    if j + 1 < n and text[j + 1] == "'" and text[j] != "\n":
        return j + 2
    return None


def _string_prefix_at(text, quote_pos):
    """Inspect the characters before a `"` at `quote_pos` for a Rust string
    prefix (`r`, `br`, `cr`, `b`, `c` plus `#` run). Returns
    (body_start, hashes, is_raw) or None for a plain string."""
    i = quote_pos - 1
    hashes = 0
    while i >= 0 and text[i] == "#":
        hashes += 1
        i -= 1
    if i < 0:
        return None
    c = text[i]
    if c == "r":
        # `r`, `br`, `cr` are raw-string prefixes.
        start = i - 1 if i - 1 >= 0 and text[i - 1] in "bc" else i
        is_raw = True
    elif c in "bc":
        # bare `b`/`c` are escaped strings; `rb`/`rc` are not valid Rust
        # prefixes but treating them as raw is the safe direction.
        if i - 1 >= 0 and text[i - 1] == "r":
            start = i - 1
            is_raw = True
        else:
            start = i
            is_raw = False
    else:
        return None
    if start > 0 and (text[start - 1].isalnum() or text[start - 1] in "_'"):
        return None
    if not is_raw and hashes:
        return None  # `b#"`/`c#"` are not valid Rust; treat as plain string
    return (quote_pos + 1, hashes, is_raw)


def lex_source(text):
    """Lex Rust source into two equal-length masked texts.

    Returns (struct_masked, comment_masked):
      - struct_masked blanks comments, string bodies and char-literal bodies
        (string/char delimiters stay) — used for attribute detection and
        brace matching.
      - comment_masked blanks only comments — used to classify hit context.

    Newlines are never masked, so line structure is preserved. The lexer is
    a heuristic, not a Rust parser; failure direction is safe (unterminated
    constructs leave the tail as code, which over-requires row coverage).
    """
    n = len(text)
    spans = []  # (start, end, kind) with kind in {"comment", "body"}, sorted
    i = 0
    state = "code"
    block_depth = 0
    block_start = 0
    body_start = 0
    raw_hashes = 0
    is_raw = False

    while i < n:
        c = text[i]
        if state == "code":
            if c == "/" and i + 1 < n and text[i + 1] == "/":
                j = text.find("\n", i)
                end = n if j == -1 else j
                spans.append((i, end, "comment"))
                i = end
                continue
            if c == "/" and i + 1 < n and text[i + 1] == "*":
                state = "block"
                block_depth = 1
                block_start = i
                i += 2
                continue
            if c == '"':
                pre = _string_prefix_at(text, i)
                if pre is None:
                    state = "string"
                    is_raw = False
                    body_start = i + 1
                    i += 1
                else:
                    body_start, raw_hashes, is_raw = pre
                    state = "raw" if is_raw else "string"
                    i = body_start
                continue
            if c == "'":
                end = _char_literal_end(text, i)
                if end is not None:
                    # delimiters stay code; the interior is a body span
                    spans.append((i + 1, end - 1, "body"))
                    i = end
                    continue
                i += 1
                continue
            i += 1
        elif state == "string":
            if c == "\\":
                i += 2
                continue
            if c == '"':
                spans.append((body_start, i, "body"))
                state = "code"
            i += 1
        elif state == "raw":
            if c == '"' and text[i + 1 : i + 1 + raw_hashes] == "#" * raw_hashes:
                spans.append((body_start, i, "body"))
                i += 1 + raw_hashes
                state = "code"
                continue
            i += 1
        elif state == "block":
            if c == "/" and i + 1 < n and text[i + 1] == "*":
                block_depth += 1
                i += 2
                continue
            if c == "*" and i + 1 < n and text[i + 1] == "/":
                block_depth -= 1
                i += 2
                if block_depth == 0:
                    spans.append((block_start, i, "comment"))
                    state = "code"
                continue
            i += 1

    if state == "block":
        spans.append((block_start, n, "comment"))
    elif state in ("string", "raw"):
        spans.append((body_start, n, "body"))

    blank = re.compile(r"[^\n]").sub

    def apply(mask_comment, mask_body):
        parts = []
        pos = 0
        for s, e, kind in spans:
            if pos < s:
                parts.append(text[pos:s])
            masked = (kind == "comment" and mask_comment) or (kind == "body" and mask_body)
            # Newlines stay so line structure is preserved across
            # multi-line strings and block comments.
            parts.append(blank(" ", text[s:e]) if masked else text[s:e])
            pos = e
        parts.append(text[pos:])
        return "".join(parts)

    return apply(True, True), apply(True, False)


# ---------------------------------------------------------------------------
# Region classification
# ---------------------------------------------------------------------------


def _line_starts(text):
    starts = [0]
    for m in re.finditer("\n", text):
        starts.append(m.end())
    return starts


def _line_of(starts, pos):
    return bisect.bisect_right(starts, pos)  # 1-based line number


def _skip_ws(text, i):
    while i < len(text) and text[i] in " \t\r\n":
        i += 1
    return i


def _item_terminator(struct_text, pos):
    """Scan forward from `pos` (just after a `#[cfg(test)]` attribute) for the
    first `{`, `;`, `,`, or `}` at paren/bracket depth 0.

    Returns (kind, index) where kind is 'brace', 'semi', 'comma', 'close', or
    'eof'."""
    depth = 0
    i = pos
    n = len(struct_text)
    while i < n:
        c = struct_text[i]
        if c in "([":
            depth += 1
        elif c in ")]":
            if depth > 0:
                depth -= 1
        elif depth == 0:
            if c == "{":
                return ("brace", i)
            if c == ";":
                return ("semi", i)
            if c == ",":
                return ("comma", i)
            if c == "}":
                return ("close", i)
        i += 1
    return ("eof", n)


def _brace_end(struct_text, open_pos):
    """Position just after the `}` matching the `{` at `open_pos`, or None."""
    depth = 0
    i = open_pos
    n = len(struct_text)
    while i < n:
        c = struct_text[i]
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return None


_MOD_HEAD = re.compile(
    r"\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\s*\([^)]*\))?\s+)?mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*$"
)


def _mod_decl_name(struct_text, attr_end, term_pos):
    """If the gated item is `mod NAME ;`, return NAME, else None."""
    head = struct_text[attr_end:term_pos]
    head = re.sub(r"#\[[^\]]*\]", "", head)
    m = _MOD_HEAD.match(head)
    return m.group(1) if m else None


def _resolve_mod_file(decl_rel, name):
    """Rust 2018 module-file resolution for `mod NAME;` declared in
    `decl_rel` (repo-relative POSIX path). Returns candidate repo-relative
    paths in priority order."""
    p = PurePosixPath(decl_rel)
    if p.name in ("mod.rs", "main.rs", "lib.rs"):
        base = p.parent
    else:
        base = p.parent / p.stem
    return [base / f"{name}.rs", base / name / "mod.rs"]


def classify_regions(files, root):
    """files: list of (relpath, group, struct_text). Returns
    (regions, test_files, unknown_spans).

    regions: {relpath: [region per line, 1-based index 0..n-1]}
    test_files: set of relpaths resolved from `#[cfg(test)] mod NAME;`
    unknown_spans: list of {"file", "lines"} for loud failures
    """
    # Pass 1: collect cfg(test) attributes and mod-file declarations.
    attrs = {}  # relpath -> list of (attr_start, attr_end)
    mod_decls = []  # (decl_rel, name)
    for rel, group, struct_text in files:
        if group != "src":
            continue
        found = []
        for m in CFG_TEST_ATTR.finditer(struct_text):
            found.append((m.start(), m.end()))
            kind, term_pos = _item_terminator(struct_text, m.end())
            if kind == "semi":
                name = _mod_decl_name(struct_text, m.end(), term_pos)
                if name is not None:
                    mod_decls.append((rel, name))
        attrs[rel] = found

    all_paths = {rel for rel, _, _ in files}
    test_files = set()
    unresolved = []
    for decl_rel, name in mod_decls:
        resolved = None
        for cand in _resolve_mod_file(decl_rel, name):
            cand_rel = cand.as_posix()
            if cand_rel in all_paths:
                resolved = cand_rel
                break
        if resolved is None:
            unresolved.append({"file": decl_rel, "module": name})
        else:
            test_files.add(resolved)

    # Pass 2: per-file line regions.
    regions = {}
    unknown_spans = []
    for rel, group, struct_text in files:
        n_lines = struct_text.count("\n") + 1
        if group == "integration-tests":
            regions[rel] = ["test-integration"] * n_lines
            continue
        if rel in test_files:
            regions[rel] = ["test-file"] * n_lines
            continue
        line_regions = ["production"] * n_lines
        starts = _line_starts(struct_text)
        for attr_start, attr_end in attrs.get(rel, []):
            kind, term_pos = _item_terminator(struct_text, attr_end)
            attr_line = _line_of(starts, attr_start)
            if kind == "brace":
                end = _brace_end(struct_text, term_pos)
                if end is None:
                    end_line = n_lines
                    line_regions[attr_line - 1 : end_line] = ["unknown"] * (
                        end_line - attr_line + 1
                    )
                    unknown_spans.append(
                        {"file": rel, "lines": f"{attr_line}-{end_line}"}
                    )
                else:
                    end_line = _line_of(starts, end - 1)
                    line_regions[attr_line - 1 : end_line] = ["test-inline"] * (
                        end_line - attr_line + 1
                    )
            elif kind in ("semi", "comma"):
                end_line = _line_of(starts, term_pos)
                line_regions[attr_line - 1 : end_line] = ["test-inline"] * (
                    end_line - attr_line + 1
                )
            elif kind == "close":
                line_regions[attr_line - 1] = "unknown"
                unknown_spans.append({"file": rel, "lines": str(attr_line)})
            else:  # eof
                line_regions[attr_line - 1] = "unknown"
                unknown_spans.append({"file": rel, "lines": str(attr_line)})
        regions[rel] = line_regions

    for u in unresolved:
        unknown_spans.append(
            {"file": u["file"], "lines": f"mod {u['module']};"}
        )
    return regions, test_files, unknown_spans


# ---------------------------------------------------------------------------
# Rows
# ---------------------------------------------------------------------------


def _segment_regex(segment):
    """Translate one glob segment (`*`, `?`, `[...]`) to a regex."""
    out = []
    i = 0
    while i < len(segment):
        c = segment[i]
        if c == "*":
            out.append("[^/]*")
        elif c == "?":
            out.append("[^/]")
        elif c == "[":
            j = segment.find("]", i + 1)
            if j == -1:
                out.append(re.escape(c))
            else:
                inner = segment[i + 1 : j]
                if inner.startswith("!"):
                    inner = "^" + inner[1:]
                out.append("[" + inner.replace("\\", "\\\\") + "]")
                i = j
        else:
            out.append(re.escape(c))
        i += 1
    return "".join(out)


def _glob_match(path, pattern):
    """Segment-wise glob: `**` crosses directories, `*`/`?`/`[...]` stay
    within one segment."""
    pat_parts = pattern.split("/")
    path_parts = path.split("/")

    def seg_match(seg_pat, seg):
        return re.fullmatch(_segment_regex(seg_pat), seg) is not None

    def rec(pi, si):
        if pi == len(pat_parts):
            return si == len(path_parts)
        if pat_parts[pi] == "**":
            return rec(pi + 1, si) or (si < len(path_parts) and rec(pi, si + 1))
        return si < len(path_parts) and seg_match(pat_parts[pi], path_parts[si]) and rec(
            pi + 1, si + 1
        )

    return rec(0, 0)


def load_rows(root):
    rows_path = root / ROWS_RELPATH
    try:
        data = json.loads(rows_path.read_text())
    except (OSError, json.JSONDecodeError) as e:
        print(f"error: cannot load {ROWS_RELPATH}: {e}", file=sys.stderr)
        sys.exit(1)
    if not isinstance(data, dict) or data.get("schema") != "pdk-assumption-rows/1":
        print(f"error: {ROWS_RELPATH} missing schema 'pdk-assumption-rows/1'", file=sys.stderr)
        sys.exit(1)
    rows = data.get("rows")
    if not isinstance(rows, list):
        print(f"error: {ROWS_RELPATH} 'rows' is not a list", file=sys.stderr)
        sys.exit(1)

    seen = set()
    for idx, row in enumerate(rows):
        where = f"{ROWS_RELPATH} rows[{idx}]"
        rid = row.get("id")
        if not isinstance(rid, str) or not rid:
            print(f"error: {where} has no id", file=sys.stderr)
            sys.exit(1)
        if rid in seen:
            print(f"error: duplicate row id {rid!r}", file=sys.stderr)
            sys.exit(1)
        seen.add(rid)
        cls = row.get("class")
        if cls not in CLASSES:
            print(f"error: row {rid}: bad class {cls!r}", file=sys.stderr)
            sys.exit(1)
        paths = row.get("paths")
        if not isinstance(paths, list) or not paths or not all(
            isinstance(p, str) and p for p in paths
        ):
            print(f"error: row {rid}: 'paths' must be a non-empty list", file=sys.stderr)
            sys.exit(1)
        for p in paths:
            if p.startswith("/") or ".." in p.split("/"):
                print(f"error: row {rid}: bad path glob {p!r}", file=sys.stderr)
                sys.exit(1)
        match = row.get("match")
        if match is not None:
            if not isinstance(match, dict) or match.get("family") not in FAMILIES:
                print(f"error: row {rid}: match.family must be one of {FAMILIES}", file=sys.stderr)
                sys.exit(1)
            has_token = "token" in match
            has_pattern = "pattern" in match
            if has_token == has_pattern:
                print(
                    f"error: row {rid}: match needs exactly one of 'token'/'pattern'",
                    file=sys.stderr,
                )
                sys.exit(1)
            if has_token and not isinstance(match["token"], str):
                print(f"error: row {rid}: match.token must be a string", file=sys.stderr)
                sys.exit(1)
            if has_pattern:
                try:
                    re.compile(match["pattern"], re.IGNORECASE)
                except re.error as e:
                    print(f"error: row {rid}: bad match.pattern: {e}", file=sys.stderr)
                    sys.exit(1)
        regions = row.get("regions")
        if regions is not None and (
            not isinstance(regions, list)
            or not regions
            or any(r not in REGIONS for r in regions)
        ):
            print(f"error: row {rid}: bad regions {regions!r}", file=sys.stderr)
            sys.exit(1)
        for field in ("effect", "gf180_impact", "follow_up"):
            if not isinstance(row.get(field), str) or not row[field]:
                print(f"error: row {rid}: '{field}' must be a non-empty string", file=sys.stderr)
                sys.exit(1)
        evidence = row.get("evidence")
        if not isinstance(evidence, list) or not evidence or not all(
            isinstance(e, str) and e for e in evidence
        ):
            print(f"error: row {rid}: 'evidence' must be a non-empty list", file=sys.stderr)
            sys.exit(1)

    compiled = []
    for row in rows:
        compiled.append(
            {
                "id": row["id"],
                "class": row["class"],
                "paths": row["paths"],
                "match": row.get("match"),
                "match_re": (
                    re.compile(row["match"]["pattern"], re.IGNORECASE)
                    if row.get("match") and "pattern" in row["match"]
                    else None
                ),
                "regions": set(row["regions"]) if row.get("regions") else None,
                "effect": row["effect"],
            }
        )
    return rows, compiled


def row_covers(row, hit):
    m = row["match"]
    if m is None and hit["region"] not in TEST_REGIONS:
        # A row without `match` is an audit/test-coupling declaration: it may
        # classify test-region hits but must never silently classify a
        # production or unknown hit — those stay uncovered and fail loudly.
        return False
    if row["regions"] is not None and hit["region"] not in row["regions"]:
        return False
    if not any(_glob_match(hit["file"], p) for p in row["paths"]):
        return False
    if m is None:
        return True
    if m["family"] != hit["family"]:
        return False
    if "token" in m:
        return hit["match_text"].lower() == m["token"].lower()
    return row["match_re"].search(hit["match_text"]) is not None


# ---------------------------------------------------------------------------
# Scanning
# ---------------------------------------------------------------------------


def collect_files(root):
    files = []
    for group, roots in (("src", SRC_ROOTS), ("integration-tests", TEST_ROOTS)):
        for rel_root in roots:
            base = root / rel_root
            if not base.is_dir():
                continue
            for p in sorted(base.rglob("*.rs")):
                files.append((p.relative_to(root).as_posix(), group))
    files.sort(key=lambda t: t[0])
    return files


def extract_rule_ids(root):
    ids = set(PRE_REGISTERED_RULE_IDS)
    base = root / DRC_RULES_RELPATH
    if base.is_dir():
        for p in sorted(base.rglob("*.rs")):
            text = p.read_text()
            for m in re.finditer(r'\brule:\s*"([^"]+)"', text):
                ids.add(m.group(1).lower())
            for m in re.finditer(r'\brule_name:\s*"([^"]+)"', text):
                for paren in re.finditer(r"\(([^()]*)\)", m.group(1)):
                    for tok in MAGIC_CANDIDATE.finditer(paren.group(1)):
                        ids.add(tok.group(0).lower())
    return frozenset(ids)


def scan(root):
    rows_raw, rows = load_rows(root)
    rule_ids = extract_rule_ids(root)

    collected = collect_files(root)
    lexed = []
    for rel, group in collected:
        text = (root / rel).read_text()
        struct_masked, comment_masked = lex_source(text)
        raw_lines = text.split("\n")
        struct_lines = struct_masked.split("\n")
        comment_lines = comment_masked.split("\n")
        lexed.append((rel, group, struct_masked, raw_lines, struct_lines, comment_lines))

    regions, test_files, unknown_spans = classify_regions(
        [(rel, group, sm) for rel, group, sm, *_ in lexed], root
    )

    hits = []
    for rel, group, _sm, raw_lines, _sl, comment_lines in lexed:
        line_regions = regions[rel]
        for ln, raw in enumerate(raw_lines, start=1):
            region = line_regions[ln - 1] if ln - 1 < len(line_regions) else "unknown"
            cline = comment_lines[ln - 1] if ln - 1 < len(comment_lines) else ""
            for family in FAMILY_ORDER:
                if family == "magic-rule-id":
                    for m in MAGIC_CANDIDATE.finditer(raw):
                        text_m = m.group(0)
                        if text_m.lower() not in rule_ids:
                            continue
                        ctx = (
                            "comment"
                            if cline[m.start() : m.end()] == " " * (m.end() - m.start())
                            else "code"
                        )
                        hits.append(
                            {
                                "file": rel,
                                "line": ln,
                                "col": m.start() + 1,
                                "family": family,
                                "match_text": text_m,
                                "region": region,
                                "context": ctx,
                            }
                        )
                else:
                    for m in FAMILY_PATTERNS[family].finditer(raw):
                        ctx = (
                            "comment"
                            if cline[m.start() : m.end()] == " " * (m.end() - m.start())
                            else "code"
                        )
                        hits.append(
                            {
                                "file": rel,
                                "line": ln,
                                "col": m.start() + 1,
                                "family": family,
                                "match_text": m.group(0),
                                "region": region,
                                "context": ctx,
                            }
                        )
    hits.sort(key=lambda h: (h["file"], h["line"], h["col"], h["family"]))
    return rows_raw, rows, rule_ids, collected, lexed, regions, test_files, unknown_spans, hits


def scanned_input_sha256(root, collected):
    """Hash the exact scanned input set, independent of git revision.

    Paths and file bytes are length-prefixed before hashing so concatenation
    cannot make two different file sets collide structurally. `collected` is
    sorted again here because this digest is part of the committed contract.
    """
    h = hashlib.sha256()
    for rel, _group in sorted(collected, key=lambda item: item[0]):
        rel_bytes = rel.encode("utf-8")
        data = (root / rel).read_bytes()
        for part in (rel_bytes, data):
            h.update(str(len(part)).encode("ascii"))
            h.update(b"\0")
            h.update(part)
    return h.hexdigest()


# ---------------------------------------------------------------------------
# Census
# ---------------------------------------------------------------------------


def build_census(root, rows_raw, rows, rule_ids, collected, regions, unknown_spans, hits):
    by_family = {}
    by_region = {}
    by_context = {}
    by_class = {}
    frc = {}
    uncovered = []
    row_hit_counts = {row["id"]: 0 for row in rows_raw}

    for hit in hits:
        by_family[hit["family"]] = by_family.get(hit["family"], 0) + 1
        by_region[hit["region"]] = by_region.get(hit["region"], 0) + 1
        by_context[hit["context"]] = by_context.get(hit["context"], 0) + 1

        if hit["context"] == "comment":
            cls = "documentation-only"
        else:
            covering = None
            for row in rows:
                if row_covers(row, hit):
                    covering = row
                    break
            if covering is not None:
                cls = covering["class"]
                row_hit_counts[covering["id"]] += 1
            elif hit["region"] in TEST_REGIONS:
                cls = "test-only"
            else:
                cls = None
                uncovered.append(hit)
        if cls is None:
            cls = "uncovered"
        by_class[cls] = by_class.get(cls, 0) + 1
        key = (hit["family"], hit["region"], cls)
        frc[key] = frc.get(key, 0) + 1

    file_counts = {"src": 0, "integration-tests": 0}
    for _rel, group in collected:
        file_counts[group] += 1

    production_rows = [
        {
            "id": r["id"],
            "class": r["class"],
            "paths": r["paths"],
            "effect": r["effect"],
        }
        for r in sorted(rows_raw, key=lambda r: r["id"])
        if r["class"].startswith("production-")
    ]
    audit_only = sorted(r["id"] for r in rows_raw if row_hit_counts[r["id"]] == 0)
    rows_by_class = {}
    for r in rows_raw:
        rows_by_class[r["class"]] = rows_by_class.get(r["class"], 0) + 1

    return {
        "schema": "pdk-assumption-census/1",
        "ticket": "pdk-sky130-assumption-inventory",
        "input_sha256": scanned_input_sha256(root, collected),
        "scanner": {
            "path": "tests/designs/pdk_assumption_scan.py",
            "families": {
                "pdk-name": {
                    "kind": "regex",
                    "source": r"sky130\w* (case-insensitive)",
                },
                "pdk-lib-path": {
                    "kind": "regex",
                    "source": r"libs\.ref (case-insensitive)",
                },
                "pdk-corner": {
                    "kind": "regex",
                    "source": r"tt_025C_1v80 (case-insensitive)",
                },
                "site-token": {
                    "kind": "regex",
                    "source": r"(?<![A-Za-z0-9_])unithd(?![A-Za-z0-9_])",
                },
                "cell-fragment": {
                    "kind": "regex",
                    "source": r"(?:clkbuf|clkinv|clkdlybuf)\w*",
                },
                "layer-token": {
                    "kind": "regex",
                    "source": (
                        r"(?<![A-Za-z0-9_])(?:li1|mcon|met[1-5]|via[2-5]?)"
                        r"(?![A-Za-z0-9_])"
                    ),
                },
                "magic-rule-id": {
                    "kind": "literal-set",
                    "source": (
                        "dotted-id candidates filtered by RULE_IDS "
                        f"({len(rule_ids)} ids: rule:/rule_name: literals in "
                        "crates/grus-eda-core/src/drc/**/*.rs + 13 "
                        "pre-registered)"
                    ),
                },
                "model-id": {
                    "kind": "regex",
                    "source": (
                        r"(?<![A-Za-z0-9_])(?:RD_SCALE|WIRE_SLEW_FACTOR"
                        r"|dbu_per_micron|site_name|site_width_dbu"
                        r"|site_height_dbu|PDK_ROOT)(?![A-Za-z0-9_])"
                    ),
                },
            },
            "matching_rules": (
                "All matching is case-insensitive. A hit is (file, line, col, "
                "family, match_text, region, context); families are "
                "independent and overlapping matches are counted per family. "
                "Hits never span lines. magic-rule-id matches the candidate "
                "regex [A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z0-9_]+)+ only when the "
                "lowercased match_text is in RULE_IDS."
            ),
            "region_rules": (
                "Regions: production, test-inline, test-file, "
                "test-integration, unknown. Files under "
                "crates/grus-eda-core/tests are test-integration; files "
                "resolved from `#[cfg(test)] mod NAME;` declarations are "
                "test-file. Other files: each single-line `#[cfg(test)]` "
                "attribute spans its gated item — first `{`, `;`, or `,` at "
                "paren/bracket depth 0 decides; `{` brace-matches to `}` "
                "(test-inline), `;`/`,` end the item (test-inline), EOF or a "
                "stray `}` yields unknown. #[cfg(all(test,..))], "
                "#[cfg_attr(..)] and multi-line attributes are not recognized "
                "(items stay production — conservative)."
            ),
            "coverage_rule": (
                "Comment-context hits are always documentation-only and never "
                "need a row. Other hits are covered by the first row (JSON "
                "file order) whose paths glob, match (family + token equality "
                "or pattern search, case-insensitive) and regions (default "
                "all) apply. A row without `match` covers only test-region "
                "hits — it can never classify production or unknown hits, so "
                "a new production hit in an audit row's paths fails loudly. "
                "Uncovered hits in test regions are test-only; uncovered hits "
                "in production/unknown regions fail the check."
            ),
        },
        "scan": {
            "file_counts": file_counts,
            "hit_counts": {
                "total": len(hits),
                "by_family": {k: by_family[k] for k in sorted(by_family)},
                "by_region": {k: by_region[k] for k in sorted(by_region)},
                "by_context": {k: by_context[k] for k in sorted(by_context)},
                "by_class": {k: by_class[k] for k in sorted(by_class)},
                "by_family_region_class": [
                    {"family": f, "region": r, "class": c, "count": n}
                    for (f, r, c), n in sorted(frc.items())
                ],
            },
            "uncovered_hits": len(uncovered),
            "unknown_region_spans": sorted(
                unknown_spans, key=lambda u: (u["file"], u["lines"])
            ),
        },
        "rows": {
            "total": len(rows_raw),
            "by_class": {k: rows_by_class[k] for k in sorted(rows_by_class)},
            "production_rows": production_rows,
            "audit_only_rows": audit_only,
        },
        "_uncovered": uncovered,  # internal; stripped before write
    }


def census_public(census):
    return {k: v for k, v in census.items() if not k.startswith("_")}


def census_fresh(census, committed):
    return census_public(census) == committed


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--write", action="store_true", help="regenerate census.json")
    ap.add_argument("--dump-hits", action="store_true", help="print all hits")
    ap.add_argument("--root", type=Path, default=REPO_ROOT, help="repo root")
    args = ap.parse_args(argv)
    root = args.root.resolve()

    rows_raw, rows, rule_ids, collected, lexed, regions, test_files, unknown_spans, hits = scan(root)

    if args.dump_hits:
        # Recompute effective classes for display.
        for hit in hits:
            if hit["context"] == "comment":
                cls = "documentation-only"
            else:
                covering = next((r for r in rows if row_covers(r, hit)), None)
                if covering is not None:
                    cls = f"{covering['class']} [{covering['id']}]"
                elif hit["region"] in TEST_REGIONS:
                    cls = "test-only"
                else:
                    cls = "UNCovered"
            print(
                f"{hit['file']}:{hit['line']}:{hit['col']} "
                f"{hit['family']} {hit['match_text']!r} "
                f"{hit['region']}/{hit['context']}/{cls}"
            )
        return 0

    census = build_census(
        root, rows_raw, rows, rule_ids, collected, regions, unknown_spans, hits
    )
    uncovered = census.pop("_uncovered")

    census_path = root / CENSUS_RELPATH
    if args.write:
        if uncovered:
            for h in uncovered:
                print(
                    f"UNCovered {h['file']}:{h['line']}:{h['col']} "
                    f"{h['family']} {h['match_text']!r} ({h['region']})",
                    file=sys.stderr,
                )
            print(f"error: {len(uncovered)} uncovered hits; census not written", file=sys.stderr)
            return 1
        census_path.write_text(json.dumps(census, indent=2, sort_keys=True) + "\n")
        print(f"wrote {CENSUS_RELPATH}")
        return 0

    if uncovered:
        for h in uncovered:
            print(
                f"UNCovered {h['file']}:{h['line']}:{h['col']} "
                f"{h['family']} {h['match_text']!r} ({h['region']})",
                file=sys.stderr,
            )
        print(f"error: {len(uncovered)} uncovered production/unknown hits", file=sys.stderr)
        return 1

    try:
        committed = json.loads(census_path.read_text())
    except (OSError, json.JSONDecodeError) as e:
        print(f"error: cannot read {CENSUS_RELPATH}: {e}", file=sys.stderr)
        return 1
    if not census_fresh(census, committed):
        print(
            f"error: {CENSUS_RELPATH} is stale — rerun with --write",
            file=sys.stderr,
        )
        return 1
    print("pdk-assumption census OK "
          f"({census['scan']['hit_counts']['total']} hits, "
          f"{census['rows']['total']} rows)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
