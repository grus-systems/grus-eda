# e7-magic-bbox — test plan

Two layers: unit tests inside `regions.rs` (synthetic geometry, no
PDK/Docker) and integration tests in `tests/drc.rs` (real DEFs +
committed artifact). Fail-proofs per AGENTS E0 rule 7.

## Unit tests (`src/drc/report/regions.rs`)

Synthetic `SubsetReport`/`Finding` fixtures — construct minimal
`RuleOutcome`s directly; no family checkers needed.

`boxes_touch` / `components`:
- disjoint rects → 2 components
- edge-touch (`a.xh == b.xl`) → 1 component
- corner-touch (`a.xh == b.xl && a.yh == b.yl`) → 1 component
- containment (one rect inside another) → 1 component
- chain: A touches B, B touches C, A disjoint C → 1 component,
  members `[0,1,2]`

`merge` (findings → regions):
- spacing finding `[a,b]` bridging two otherwise-disjoint clusters
  → single region (the "any member bbox touches" rule)
- two findings sharing no bbox contact → 2 regions, sorted order,
  `findings` indices ascending
- deterministic: same input → identical `Vec<RuleRegions>`
- region bbox = union of all member bboxes (assert exact `RectDbu`)

`merge_fragments`:
- synthetic L-cluster mimicking the real met2.2 shape (two
  overlapping + one disjoint fragment) → 2 regions
- empty input → empty output

`compare` / `iou`:
- identical bboxes → IoU 1.0, matched
- partial overlap → IoU = inter/union exact value
- disjoint → unmatched, lands in `ours_only`/`magic_only`
- greedy one-to-one: one our-region overlapping two magic regions
  matches only the higher-IoU one; the loser is `magic_only`
- artifact whys with no implemented rule → `unclaimed_whys`
- `run` section missing → `anyhow` error (loud, not skip)

## Integration tests (`crates/grus-eda-core/tests/drc.rs`)

Reuse the existing local helpers (`pdk_root`, `design_dir`,
`require`) and `drc::report::run_all` — `test_support` is
crate-private and unreachable from `tests/`.

`test_regions_clean_zero` (both designs):
- `run_all` on the committed clean DEF → `regions::merge` →
  `regions::compare` vs artifact `"clean"` → every rule:
  `ours_regions == 0`, `magic_fragments == 0`, `magic_regions == 0`,
  `matched == 0`, `unclaimed_whys` empty.
- Exercises the full pipeline end-to-end; the empty sections are
  the committed evidence.

`test_regions_sanity_control_met2` (both designs):
- Build the mutation DEF text exactly as
  `test_spacing_mutation_met2_probe` does (lines ~426–469: read the
  design's `sanity_control.mutation` from its golden, anchor `NEW
  <layer> (...)` on `net_b`'s NETS record) — refactor that block
  into a shared `sanity_control_def_text(design) -> String` helper
  used by both tests. The existing test keeps its gcd-only
  assertions; the helper is parameterized by design because
  picorv32's golden carries the same mutation shape
  (`add_spacing_probe_wire`, `met2.2` = 3). `parse_def_bytes` takes
  bytes — no temp file needed.
- `run_all` → `merge` → `compare` vs artifact `"sanity_control"`.
- Assertions (values measured on first run, then pinned — see
  steps.md step 3):
  - `met2.2.magic_fragments == 3` and equals the golden
    `sanity_control.magic_per_rule["Metal2 spacing < 0.14um
    (met2.2)"]` — ties artifact to golden (cross-check).
  - `met2.2.magic_regions == 2` (3 fragments → 2 touch-components;
    matches the `drc count total` +2 delta — the merge.md evidence).
  - `met2.2.matched > 0` — proves the join actually overlaps ours
    and Magic (a vacuous all-unmatched result would mean the
    comparison is broken, not clean).
  - `ours_regions`, `matched`, IoU stats: measured, printed, pinned
    with a comment naming the residual class (`join.md`).
  - All other 49 rules: zero across all fields.
  - `ours_regions == matched + ours_only.len()` and
    `magic_regions == matched + magic_only.len()` — accounting
    identities on every rule.
- Print the full per-rule `RegionDelta` table (rule, ours/magic
  regions, matched, IoU mean, unmatched counts) — this output is
  the source for the `docs/results.md` table.

`test_regions_determinism`:
- `merge` and `compare` run twice on the same inputs → identical
  results (`PartialEq` on the report types).

## Fail-proofs (AGENTS E0 rule 7)

1. `boxes_touch` strict-overlap variant → unit tests red
   (edge/corner cases) AND `test_regions_sanity_control_met2`
   red (`magic_regions` 3 instead of 2, `matched` drops) → restore.
2. ×5 conversion removed in the script (emit Magic units) →
   plausibility assert or integration bbox assertions red → restore.
   (Cheaper variant: hand-edit one committed artifact bbox ×5 →
   test red → `git checkout` restore — no regen needed.)
3. `first_paren_id` join broken (e.g., compare against wrong run
   section) → `sanity_control` assertions red → restore.

## What is NOT tested (named)

- Magic's true internal region-merge semantics beyond the +2-vs-3
  observation — inferred, documented as evidence in `merge.md`.
- Polygon-level fidelity — bboxes only, by design.
- Non-`met2.2` rules at nonzero counts — no committed fixture
  exercises them; widening coverage is named future work.
- `magic_only` region geometry — filtered out of the artifact by
  design (count-only in the golden).
