# e7-magic-bbox — documentation updates

## `docs/e7-drc.md` — new sections after §18

- **§19 Error regions — merge semantics**: the `merge.md` rule —
  closed-box touch connectivity, per-rule union-find over findings,
  member bboxes for spacing pairs, union-of-members region bbox,
  net-agnostic, deterministic ordering, no inflation, cost note.
  State plainly: regions are a *reporting* surface; `Finding` /
  `RuleOutcome` / `SubsetReport` unchanged.
- **§20 Magic side — `drc listall` fragments and units**: listall
  emits per-`why` bbox *fragments*, not final regions; ×5 = DEF DBU
  (sky130 lambda vs `UNITS DISTANCE MICRONS 1000`); the same
  connectivity merge is applied to fragments; evidence for the rule
  (met2.2: 3 fragments → +2 `drc count total` regions on both
  designs); artifact schema pointer (`<d>.drc.regions.json`);
  `lef_expressible` filter rationale (picorv32 nwell ~11 k
  magic_only fragments excluded); composite-paren caveat inherited
  from `magic_deltas`.
- **§21 Region-level join**: `RegionDelta` fields, greedy max-IoU
  matching, residual classes (false_positive / missed_violation /
  split_vs_merge / partial_overlap / attribution), the pre-registered
  gate-posture decision rule and its outcome, pointer to the
  `docs/results.md` table.

## `docs/results.md` — dated entry

- Date, both designs, the reference pipeline (`generate_drc_ref.sh`
  rerun, golden byte-identical, regions artifact emitted).
- Per-rule region table for `clean` (all zero) and
  `sanity_control` (met2.2 row with ours/magic regions, fragments,
  matched, IoU stats, unmatched bboxes if any).
- The +2-vs-3 merge evidence restated with the artifact numbers.
- Residual classes observed, each named with root cause or "none".
- Gate posture outcome per the `join.md` decision rule.
- Runtimes: regen wall time per design; test runtime.
- Explicit "what I ran" per AGENTS E0 rule 9/10 (script steps,
  cold/warm where relevant).

## `docs/status.md` — E7 row

Extend the existing E7 entry: region merge + join landed, version
0.17.2, artifact path, gate posture result, remaining named gaps
(nonzero coverage limited to `met2.2`; `magic_only` geometry stays
count-only).

## Not updated (deliberate)

- `docs/roadmap.md` E7 bullet — optional; the status row carries the
  state. Add one line only if the implementer judges the roadmap's
  E7 section stale without it.
- `README.md` — no user-facing surface changed (no CLI flag).
- Golden `*.drc.reference.json` — byte-identical by construction.
