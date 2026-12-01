# e7-magic-bbox — overview

E7 follow-up: merge our per-finding DRC output into Magic-style
**error regions** and join them against Magic `drc listall` output
at bbox level on `gcd` + `picorv32`. Today the gate compares
*findings* (per shape-pair / per-rule instances) against
`magic_per_rule` *counts* — `docs/e7-drc.md` §18 and the `docs/status.md`
E7 row both name the unit mismatch ("count units are findings not
merged error regions; bbox-level `drc listall` compare is the next
step"). A finding-count delta cannot distinguish "same violation
split differently" from "genuinely different violation"; region-level
bboxes can.

This is a **comparison-depth** change: finding-level output, the
50-rule gate, and the committed goldens stay exactly as they are.
Region merging is additive reporting plus one new reference
artifact.

## What exists today (verified)

- `drc::report::SubsetReport` — 50 `RuleOutcome`s, each with
  `findings: Vec<Finding>`; `Finding.bboxes: Vec<RectDbu>` is the
  per-finding geometry list written for exactly this comparison
  (1 rect for width/enclosure/area/hole, 2 for spacing pairs).
- `generate_drc_ref.sh` step C already runs `drc listall why` and
  step E parses the alternating `{why} {bbox-list}` items — but keeps
  **only the counts** (`magic_per_rule`, `magic_listall_bbox_total`).
  The bbox coordinates are discarded; they survive only in the
  gitignored `runs/drc/magic_{clean,broken}.log` transcripts.
- Goldens `<d>.drc.reference.json` contain **no region geometry** —
  a bbox-level join needs a new committed artifact (see
  `reference.md`).
- `docs/results.md` (2026-11-2x DRT entries) established the unit
  conversion: `drc listall` bboxes are Magic internal units and
  **×5 = DEF DBU** (DEF `UNITS DISTANCE MICRONS 1000` → 1 DBU =
  1 nm; Magic lambda = 5 nm). Verified against the met2 probe
  geometry.

## Evidence for the merge rule (measured, not assumed)

On both sanity-control broken DEFs, Magic reports `met2.2` = **3**
listall bbox fragments while `drc count total` grows by **+2**
(gcd 305→307, picorv32 8049→8051). The three fragments are one
L-cluster: two touch/overlap, the third is disjoint — closed-box
connectivity merge yields exactly 2 regions, reproducing Magic's
count delta. This is the empirical basis for applying the *same*
connectivity rule to both sides (see `merge.md`).

Corollary for verification: merging **all** Magic clean-run
fragments per rule should reproduce `magic_total` (305 / 8049) if
the rule matches Magic's region semantics hierarchy-wide. The join
test checks this as a named cross-check; a mismatch is recorded,
not smoothed.

## What this ticket adds

1. `drc::report::regions` — merge module: per-rule union-find over
   findings (touch-connected member bboxes), per-region records
   `{bbox, member finding indices}`, plus the same merge applied to
   Magic fragment lists, plus the bbox-overlap join producing
   per-rule `RegionDelta` rows. All deterministic, all `Serialize`.
2. `generate_drc_ref.sh` extension — step E additionally emits
   `<design>.drc.regions.json`: per-run (`clean`,
   `sanity_control`) per-why bbox lists **converted to DBU** and
   filtered to `lef_expressible` rule ids. The existing golden JSON
   is untouched (verified byte-identical after regen).
3. Integration coverage in `crates/grus-eda-core/tests/drc.rs` —
   region merge on the clean DEFs (all zero) and on the replayed
   `sanity_control` mutation (the only nonzero comparison surface),
   joined to the artifact; the per-rule table lands in
   `docs/results.md`.
4. Docs: `docs/e7-drc.md` new sections (merge semantics, Magic-side
   units/fragments, join metrics, residual classes, gate posture),
   `docs/results.md` dated entry, `docs/status.md` E7 row.

## Key decisions

- **Sidecar artifact, not golden fields.** "Goldens unchanged" is
  read literally: `<d>.drc.reference.json` stays byte-identical;
  region data lands in `<d>.drc.regions.json` emitted by the same
  script run. Alternative rejected: parsing gitignored
  `runs/drc/*.log` transcripts — not reproducible for anyone
  without the logs (E0 rule 1/2).
- **Filter regions to `lef_expressible` rule ids.** Unfiltered,
  picorv32's nwell fragments alone are ~11 k bboxes (~0.5 MB of
  magic_only noise the checker never claims). The filter reuses the
  golden's own `classification` + the `first_paren_id` join
  convention; `magic_only` regions stay count-only in the golden.
- **Same connectivity both sides.** One documented merge rule
  (closed-box touch, no inflation) applied to our finding bboxes
  *and* to Magic's fragments — the comparison then measures geometry
  differences, not merge-rule differences. Magic's own region merge
  is inferred from the +2-vs-3 evidence above, not from Magic
  source (Magic is not a pinned-readable reference here; the
  observation is recorded as evidence, residual risk named).
- **Our region bbox = union of member finding bboxes.** This is
  *offending geometry* (the metal/cut rects); Magic's error bbox is
  *violation space* (the gap/edge region). They are different
  objects — overlap statistics are similarity signals, expected
  partial, never asserted equal. Documented in `join.md`.
- **No CLI change.** Spec `## Files` covers `report.rs` + merge
  module, tests, docs. Regions are emitted as serializable records
  through the library and inspected via tests; a `--json` surface
  is a possible follow-up, not this ticket.
- **Version `0.17.1 → 0.17.2`** (patch: additive library feature on
  0.x), riding the functional commit per AGENTS §5.

## Nonzero coverage honesty

The only nonzero region comparison available without new Magic
runs is the committed `sanity_control` mutation (`met2.2` probe on
both designs). Clean runs contribute the all-zero row set — still
run through the join to prove the pipeline. Widening mutation
coverage to other families is named future work, not smuggled in.

## Risks / watch items

- **picorv32 routed DEF is gitignored** and absent from fresh
  worktrees — copy `tests/designs/picorv32/picorv32.routed.def`
  from the main checkout before regen/tests (same class of seeded
  artifact as the other generated inputs).
- **Golden byte-identity after script edit** — step E's `out` dict
  must not change; `git diff` on both `*.drc.reference.json` must be
  empty after regen. Any drift is a bug in the edit, not a rebase.
- **×5 factor is PDK-specific** (sky130 lambda vs DEF DBU). It is
  recorded in the artifact and asserted plausible in step E; a
  future PDK change must revisit it (documented in `reference.md`).
- **Composite-paren join caveat inherited**: `(met4.3 - via3.4)` and
  `(met5.3 - via4.4)` are shared by `lef_expressible` and `magic_only`
  MiM names — `first_paren_id` attribution can mis-assign a MiM
  variant's regions to our rule. Same caveat `magic_deltas` already
  carries; documented, not new.

## Files

Spec `## Files` expansion, noted for review: the regions artifact
and its emitting script live under `tests/designs/` — the artifact
must sit next to the golden it derives from and be emitted by the
committed reference script (E0 rules 1–2). Everything else stays
inside the spec's declared paths.

- `crates/grus-eda-core/src/drc/report.rs` (`pub mod regions;`)
- `crates/grus-eda-core/src/drc/report/regions.rs` (new — merge + join)
- `crates/grus-eda-core/tests/drc.rs` (region gate tests)
- `tests/designs/generate_drc_ref.sh` (step E emits regions artifact)
- `tests/designs/gcd/gcd.drc.regions.json` (new, committed)
- `tests/designs/picorv32/picorv32.drc.regions.json` (new, committed)
- `Cargo.toml`, `Cargo.lock` (0.17.1 → 0.17.2)
- `docs/e7-drc.md`, `docs/results.md`, `docs/status.md`
