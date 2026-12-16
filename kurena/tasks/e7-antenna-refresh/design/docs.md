# docs — planned edits (all text in English per AGENTS.md §4)

Edit only after WP1–WP5 numbers are final; every figure below
is a placeholder filled from the regenerated artifacts — never
pre-write a number.

## `docs/results.md` — new dated entry

Append a `### YYYY-MM-DD — e7-antenna-refresh: …` entry at the
end of the file (the file is chronological; match the
2026-11-25 `e6-drt-e2e-picorv32` entry's shape). Required
content per acceptance:

- **Header line**: date, ticket, one-line verdict
  (measurement/artifact refresh, no version bump).
- **Emit legs**: per design — command verbatim
  (`generate_drt_ours.sh <d> [--verify]`), DEF sha256/size,
  `OURS-SHA`, `guided=` census line, `self_drc` verdict,
  `unrouted_kinds`/`unrouted_blockers`, wall time vs
  `route_ms`, verify arms run (gcd `OURS-DETERMINISTIC` sha;
  picorv32 not-run + reason).
- **gcd DEF diff** (only if bytes moved): before/after sha,
  moved-net attribution per measurement.md §4.
- **Check legs**: `check_drt_ours.sh <d>` inside the pinned
  image — `DRC-SUMMARY` line, `runtime.json` contents,
  `input_def_sha_prefix` join to the emit sha.
- **Gate table**: `lef_expressible` nonzero `ours` rows
  old→new per rule id (the "Magic `lef_expressible` surface
  delta"), `magic_only` rows (expected: still all inherited),
  `unclassified_fired`, sanity-control result.
- **Antenna table** per measurement.md §5 — both checkers, both
  designs, vs committed delegated/baseline variant numbers,
  per-net join outcome, better/worse statement.
- **Determinism record**: which verify arms ran; gcd
  byte-equality result.
- **Version decision**: no bump — artifact/docs/test-pin
  refresh only, `Cargo.toml` untouched.
- If picorv32 pending: the exact reproduction command and
  what remains unmeasured.

## `docs/e7-drc.md` §20 ("Gate posture and residuals")

Current text to replace (lines ~727–730):

> `picorv32.drt.ours`
> antenna surface untested — its routed DEF is gitignored and was
> not regenerated (the committed reference JSON records OpenROAD
> 115/184; spec text quoting 106/152 is stale).

Replace with measured numbers, same terse style as the
surrounding residuals list:

- `picorv32.drt.ours.routed.def` regenerated at the current
  emit (version + DEF sha + date): our `drc::antenna` reports
  **N net / M pin** violations; OpenROAD `check_antennas` on the
  same DEF reports **A net / B pin** (`antenna_per_net` join:
  exact / named divergences); vs the committed
  `picorv32.drt.reference.json` variants the delta is ±X —
  state whether the surplus sits on unrouted-net stub paint as
  before or moved.
- `gcd.drt.ours.routed.def` refreshed: antenna 0/0 (both
  checkers), `lef_expressible` ours == placed on all 50 rules
  (or name any moved residual).
- Correct the stale-count note: the "spec text quoting
  106/152" parenthetical is dropped; if a historical note is
  kept it must state the actual committed-JSON record (was
  OpenROAD-check 115/184 on the v0.16.2 emit) — do not repeat
  an unverified number. The stale 106/152 quote lives in
  `kurena/tasks/e7-antenna/spec/{goal,acceptance}.md` and its
  design docs — those are historical artifacts of a closed
  ticket; leave them, the §20 text is the corrected surface.
- Keep the surrounding residuals (node-order quirk, rect-union
  perimeter) untouched; add the new emit's census only where
  §20 already tracks it.

Also scan §20 for any other now-stale counts (e.g. Magic
`count_total`=8104 quoted at line ~1723 of e6-drt.md is a
different file — here check only e7-drc.md) and fix in the
same edit.

## `docs/e6-drt.md` §9 (small status refresh)

The picorv32 paragraph (lines ~1711–1734) describes the
v0.16.2 golden as current ("golden regenerated at `v0.16.2` by
drt-attach-probes"). Add/adjust one clause recording the
HEAD refresh: new emit version, DEF sha prefix, headline
census (`routed`/`unrouted`/`unguided`), `lef_expressible`
nonzero rows, antenna counts, pointer to the results.md
dated entry. Do not rewrite the historical narrative — it is
a dated record; the refresh is a new sentence, not a
revision. (This file is not in the spec's Files list; it is
included under AGENTS.md lesson 8 "keep docs/ in step with the
code" — a one-clause status update, flagged here so review
can veto it cheaply.)

## `docs/status.md`

- **Numbered gap item 4** (the "Next" list, currently:
  "…`picorv32.drt.ours` antenna surface awaits a
  routed-DEF regeneration…"): rewrite to the measured
  outcome — e.g. "`picorv32.drt.ours` antenna surface
  measured at the HEAD emit (`drc::antenna` N/M vs OpenROAD
  check A/B; `docs/results.md` YYYY-MM-DD)".
- **E7 row** (the big status table row): only if the antenna
  surface status text changes — append a short clause to the
  row's known-gaps cell naming the refresh date/version, same
  style as neighboring clauses. Do not restructure the row.
- **Last-updated header**: prepend a new
  `Last updated: 2026-12-09 (e7-antenna-refresh — …, no version
  bump)` entry ahead of the existing chain, matching the
  established format (summary in the same compressed style;
  "Previous:" chain preserved).

## `kurena/tasks/e7-antenna-refresh/design/run-record.md`

Written by the implement stage (not this planning pass):
exact commands, wall times, sha256s, verify arms, every
deviation from steps.md, and the pending-leg note if the
picorv32 emit did not finish. This file is the ticket's
run record per the spec Files list.
