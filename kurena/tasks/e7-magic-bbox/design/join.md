# e7-magic-bbox — region join

How our merged regions and Magic's merged regions become the
acceptance comparison: per-rule count delta, bbox overlap stats,
unmatched-region examples. Pure function of the two region sets —
no file I/O, no Magic invocation at compare time.

## Inputs

- Ours: `regions::merge(report)` → per-rule `Vec<ErrorRegion>`
  (bbox = union of offending geometry; `findings` = member indices).
- Magic: `regions.json` artifact section (`clean` / `sanity_control`)
  → per-`why` fragment lists → `merge_fragments` → per-rule
  `Vec<RectDbu>` regions.
- Rule attribution on both sides via `report::first_paren_id` —
  the identical join `magic_deltas` performs; composite-paren
  mis-attribution caveat is inherited, not re-solved.

## The join — `RegionDelta` per rule

For each of the 50 implemented rules (all present, zeros included —
same coverage shape as `MagicDelta`):

| field | meaning |
|---|---|
| `ours_regions` | count of our merged error regions |
| `magic_fragments` | raw listall fragment count — cross-checked == golden `magic_per_rule` / `sanity_control.magic_per_rule` |
| `magic_regions` | Magic fragments after our documented connectivity merge |
| `matched` | greedy one-to-one pairs with IoU > 0 (max-IoU-first) |
| `ours_only` / `magic_only` | unmatched region bboxes — the residual classes |
| `iou_min/mean/max` | IoU over matched pairs |

`RegionReport.unclaimed_whys` carries artifact whys whose
`first_paren_id` matched no implemented rule — the same
mis-attribution bookkeeping role as `MagicDelta::unclaimed`.

## Residual classes (named, not smoothed)

Every unmatched region falls in exactly one class; `docs/results.md`
names the observed ones:

- **false_positive** — `ours_only`: our finding where Magic reports
  nothing. Today impossible on clean (both zero); possible on the
  mutation fixture if our spacing pair has no Magic counterpart.
- **missed_violation** — `magic_only`: Magic region with no ours.
  The most dangerous class — names a checker blind spot.
- **split_vs_merge** — count delta with `matched` showing the
  counterparts: our region count ≠ Magic's for the *same* physical
  violation (e.g., our two findings disjoint where Magic's polygon
  connectivity merged them, or vice versa). Diagnosed by checking
  whether `ours_only` ∪ `magic_only` bboxes touch/overlap — if they
  do, it's a merge-semantics gap, not a detection gap.
- **partial_overlap** — `matched` with low IoU: both sides see the
  violation but paint different geometry (our offending-shape union
  vs Magic's violation-space polygon bbox). Expected and
  structural — our bbox is *offending geometry*, Magic's is
  *violation space*; they are different objects by design
  (`merge.md`). Low-but-nonzero IoU is reported, not asserted away.
- **attribution** — regions present on both sides but joined to
  different rule ids (composite-paren caveat). Detected via
  `unclaimed_whys` + cross-rule `ours_only`/`magic_only` pairs.

## What "match" means here

- **Finding-level gate is unchanged and authoritative**:
  `ours == magic` per rule on `magic_per_rule` counts.
- **Region-level agreement** is reported as: per-rule count deltas
  (`ours_regions` vs `magic_regions`), match rate
  (`matched / max(ours_regions, magic_regions)`), and mean IoU —
  for every rule, on every run.
- A rule is **region-consistent** when `ours_only` and
  `magic_only` are both empty (exact region-set equality up to
  ordering). Partial overlap (`matched > 0`, IoU < 1) is reported
  as such — geometric-object difference, not inconsistency.

## Gate posture decision rule (recorded before looking at data)

The spec's "finding-level gate unchanged" leaves open whether
region agreement may ever *strengthen* the gate. This design fixes
the rule in advance:

- If, on every exercised rule and run, `ours_only` and
  `magic_only` are both empty → region-level agreement supports
  citing region counts alongside finding counts for those rules in
  `docs/e7-drc.md`/`docs/status.md`.
- If any residual class appears → it is named with root cause in
  `docs/results.md`; the finding-level gate remains the sole
  authoritative surface and the region comparison stays
  reporting-only until the residual is resolved or explicitly
  accepted.
- Given today's coverage (only `met2.2` nonzero, on the mutation
  fixture), the expected landing is the second branch unless the
  join surprises — either outcome is recorded honestly.

## Reporting surface

`compare` returns `RegionReport` (serializable types except the
top struct — derive `Serialize` too for symmetry with
`DrcJsonReport`'s shape; cheap and consistent). Tests print the
per-rule table consumed by `docs/results.md`. No CLI flag in this
ticket (see overview.md).
