# docs — doc-update spec

## docs/results.md

Append at the end (entries are chronological `###` blocks):

1. **Per-design entries** (WP1–WP5, one per design as its legs
   land): `### YYYY-MM-DD — drt-s4-posture-eval: <design>
   posture pair`. Contents per decision.md §entry format — both
   legs' census numbers verbatim, unrouted pins, `iterations` +
   window fires, `route_ms`, DEF sha256 pair, DRC findings +
   antenna counts, anchor-check result, extract filenames, and
   the exact argv (or "templates in
   `kurena/tasks/drt-s4-posture-eval/design/measurement.md` +
   deltas: …"). Failed/divergent legs get their own entry or a
   named paragraph — never omitted (AGENTS §2, E0-review rule 9:
   say what you ran).
2. **Closing entry**: `### YYYY-MM-DD — drt-s4-posture-eval:
   cross-design posture decision`. The decision-table (decision.md
   schema), per-design recommendations with reasoning recorded
   **before** any follow-up is proposed, the named follow-up
   ticket or the named residual, and the determinism spot-check
   record (gcd s4-def sha256 + `cmp` result).

## docs/e6-drt.md

- Const-table `ATTACH_EXT_MAX_WINDOWS` row already narrates
  w3/w4 — extend the posture narrative near the `RES_HIST_STEP`
  row / CLI usage block (~lines 631, 1506) with one dated
  paragraph: the five-design measured comparison (unrouted Δ,
  route_ms ratio, DRC/antenna Δ per design — pointer to
  results.md, not duplicated tables) and the recommendation.
- If keep-opt-in: name the residual here (why the opt-in posture
  stays opt-in) — this is the doc of record for "posture stays".
- If preset/default-candidate: name the concrete follow-up
  ticket slug.

## docs/status.md

- E6 row, "Known gaps" cell: the cell already carries the
  negotiation-arc narrative ("opt-in s4+displacer 790 nets /
  2,431 pins …"). Append the cross-design verdict — e.g., the
  per-design unrouted deltas in one clause and the recommendation
  (keep-opt-in residual name / preset / default-candidate
  follow-up slug).
- `Last updated:` line: new dated entry naming this ticket and
  version (if bumped).

## Versioning

- `[workspace.package] version` in root `Cargo.toml`: bump
  **patch** in WP6 only if the outcome changes shipped behavior
  or documented defaults (e.g., a preset flag — not expected;
  this ticket ships no code). A keep-opt-in measurement outcome
  ships docs+extracts only → likely no bump; record the decision
  in the WP6 commit message (the `drt-blocker-ext-w4` revert
  precedent: measurement-only, "no version bump").

## Extract/log conventions being followed

- Committed extracts are filtered-verbatim (perf-jpeg-2
  contract): route extracts via the measurement.md grep ERE;
  DRC extracts keep header + rule table + boundary + antenna,
  drop per-finding bbox lines.
- Raw logs/DEFs/DRC JSON stay in `tests/designs/<d>/runs/
  drt-s4-posture-eval/` (gitignored) — never committed, never
  left only under `.kurena/wt/` (kurena#39).
