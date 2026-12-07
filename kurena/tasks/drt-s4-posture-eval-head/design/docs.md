# docs — doc-update spec

## docs/results.md

Append at the end (entries are chronological `###` blocks;
the 2026-12-06 eval entries stay untouched as history):

1. **Per-leg entries** as legs land:
   `### YYYY-MM-DD — drt-s4-posture-eval-head: jpeg
   default-i2 on HEAD` and `### …: jpeg s4-i2 on HEAD
   (capped@2)` — or one combined `jpeg posture pair on HEAD
   (capped@2)` entry if both legs complete in one commit
   window. Contents per decision.md §entry format — census
   numbers verbatim from the extracts, unrouted pins split,
   `iterations` + window fires, `route_ms` + `drt: total`
   wall, DEF sha256 pair, DRC findings + antenna, the
   `default-i2` `43f146a1…` anchor result, attempt-N record
   if any, exact argv (or pointer to
   `design/measurement.md` + deltas), extract filenames.
   Failed/divergent legs get their own entry or a named
   paragraph — never omitted (AGENTS §2, E0-review rule 9).
2. **Closing entry**: `### YYYY-MM-DD — drt-s4-posture-eval-
   head: refreshed posture decision`. The refreshed
   decision-table (decision.md schema with the vintage
   column), the aes dated correction note (which eval cells
   the HEAD numbers supersede and from which ticket's
   artifacts they come), per-design recommendations with
   reasoning recorded **before** any follow-up is named,
   the jpeg keep-opt-in verdict stated explicitly, the
   cross-design verdict restated, the determinism
   spot-check record (which option ran + why), and the
   version-bump decision.

Quotes come from committed extracts verbatim — no hand-
edited or rounded numbers.

## docs/e6-drt.md

- The `drt-s4-posture-eval` paragraph (~lines 1028–1047)
  gains a dated follow-on paragraph: jpeg re-measured on
  HEAD capped@2 (headline deltas only — pointer to
  results.md), the refreshed per-design calls, and the
  revised keep-opt-in caveat. The existing "the aes/jpeg
  keep-opt-in caveat stands" sentence must be updated to
  the new verdict — leaving it stale would contradict the
  refreshed table (AGENTS §7 rule 8: keep docs in step with
  the record).
- No const-table changes (`ATTACH_EXT_*`, `RES_HIST_STEP`
  rows already narrate their own measurements).

## docs/status.md

- E6 row, "Known gaps" cell: append one clause recording
  the HEAD refresh — e.g. the jpeg HEAD unrouted/DRC
  direction and the revised per-design calls — after the
  existing `drt-s4-drc-regression` clause.
- `Last updated:` line: prepend `Last updated: YYYY-MM-DD
  (\`drt-s4-posture-eval-head\` — …)` naming the ticket,
  outcome (measurement-only / version bump if any), and
  demoting the current head to `Previous:` per convention.

## Versioning

- `[workspace.package] version` in root `Cargo.toml`: no
  bump expected — measurement + docs only (the
  `drt-s4-posture-eval`/`drt-blocker-ext-w4` precedent).
  Record the decision in the close-out commit message. A
  bump happens only if implementation unexpectedly ships a
  functional change — which would itself be a scope
  violation to escalate, not absorb.

## Extract/log conventions being followed

- Committed extracts are filtered-verbatim (the eval's
  contract): route extracts via the measurement.md grep
  ERE; DRC extracts keep header + rule table + boundary +
  antenna header + 2-space `  Net:` lines, drop 4-space
  bbox detail; the diff extract is `drc_posture_diff.py`
  stdout verbatim.
- Raw logs/DEFs/DRC JSONs/diff sidecar stay in
  `tests/designs/<d>/runs/drt-s4-posture-eval-head/`
  (gitignored) in the **main checkout** — never committed,
  never left only under `.kurena/wt/` (kurena#39).
