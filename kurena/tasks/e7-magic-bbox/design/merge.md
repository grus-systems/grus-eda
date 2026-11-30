# e7-magic-bbox — merge semantics

The heart of the ticket: the exact rule that turns findings (ours)
and bbox fragments (Magic's) into error regions, applied
identically to both sides so the join measures geometry, not
merge-rule differences.

## The connectivity predicate

Two axis-aligned DBU rects `a`, `b` **touch** iff closed-box
intersection holds on both axes:

```
a.xl <= b.xh && b.xl <= a.xh && a.yl <= b.yh && b.yl <= a.yh
```

Edge contact and corner contact count — the same convention the
spacing family's connectivity islands and `drc::union`'s component
merge already use ("closed touch regardless of net"). No inflation,
no tolerance: integer-exact, DBU units on both sides after the
Magic ×5 conversion.

## Our side — findings → regions

Per `RuleOutcome` (one implemented rule), union-find over
`findings: Vec<Finding>`:

- **Node** = one `Finding`. Its geometry set is `Finding.bboxes`
  (1 rect for width/enclosure/area/hole; 2 for spacing pairs —
  the offending shape pair `[a, b]`).
- **Edge** between findings `i`, `j` iff *any* member bbox of `i`
  touches *any* member bbox of `j`. A spacing finding whose two
  shapes bridge two otherwise-disjoint clusters merges them —
  correct: the violation involves both shapes.
- **Region** = one connected component. `ErrorRegion.bbox` is the
  union of *all* member findings' *all* bboxes; `ErrorRegion.findings`
  is the ascending list of member indices into `RuleOutcome.findings`.
- **Net-agnostic**: merge is purely spatial within the rule. Magic
  merges error polygons of the same rule that touch regardless of
  net; a same-net vs cross-net distinction is not part of region
  identity. (Net info stays on the member findings for diagnostics.)
- **Precondition**: every `Finding.bboxes` is non-empty — a family
  invariant (`width`/`enclosure`/`area`/`hole` emit exactly 1,
  `spacing` exactly 2). `debug_assert!` in `merge`; no defensive
  handling (AGENTS §4 — errors at boundaries only).

### Determinism

- Union-find processes findings in `Vec` order; member lists are
  ascending by construction.
- Regions are emitted sorted by `(bbox.xl, bbox.yl, bbox.xh,
  bbox.yh, first member index)` — a total order, so output is
  input-order independent.
- Cost is O(n² · k²) per rule with k ≤ 2 bboxes per finding — n is
  the finding count, which is 0 on clean designs and single digits
  on the mutation fixtures. A sweep would be unjustified complexity
  for a reporting path; documented, not hidden.

### What this does NOT do

- **No cross-rule merge** — regions are per `RuleOutcome`, matching
  Magic's per-`why` grouping.
- **No bbox inflation** — Magic's region boundary semantics on
  error polygons are not exactly recoverable from bboxes; exact
  contact is the documented approximation. If the join shows
  systematic split/merge mismatches traceable to this, the fix is a
  named follow-up, not a silent fudge factor.
- **No change to `Finding`, `RuleOutcome`, `SubsetReport`** — the
  merge is a pure function `regions::merge(&SubsetReport)`; finding-
  level serialization is untouched.

## Magic side — fragments → regions

`drc listall why` emits, per `why` string, a flat list of bbox
fragments `{xl yl xh yh}` in Magic internal units (×5 = DEF DBU —
see `reference.md`). These fragments are *not* Magic's final error
regions: evidence from the sanity control shows `drc count total`
merges touch-connected fragments (3 fragments → +2 regions on both
designs). The reference pipeline cannot emit `drc count`'s internal
region objects, so we apply **the same connectivity predicate** to
the fragment list:

- **Node** = one fragment (single bbox).
- Same `boxes_touch` edge rule; same union-find; region bbox =
  union of member fragments.
- Fragments are already grouped per `why` in the transcript; the
  artifact preserves that grouping.

This makes the comparison symmetric: both sides are "connected
components of touching bboxes within a rule". Residual risk — Magic's
true region formation may use polygon connectivity rather than bbox
contact — is named in `docs/e7-drc.md` and `docs/results.md`, with
the +2-vs-3 observation recorded as the supporting evidence.

## Cross-checks the merge enables

1. **Fragment count**: artifact fragment count per `why` must equal
   the golden's `magic_per_rule[why]` / `sanity_control.
   magic_per_rule[why]` — ties the new artifact to the committed
   golden (test assertion).
2. **Region count vs `drc count total`**: merging *all* clean-run
   fragments (including `magic_only` rules, kept aside for this
   check only if the artifact carries them — see `reference.md`'s
   filter decision; otherwise the check is scoped to the observed
   delta) should reproduce `magic_total`. On the sanity control the
   scoped version is exact: `met2.2` fragments merge to 2 regions ==
   `broken_total − clean_total` (+2 on both designs). A mismatch is
   a named residual, not an adjusted expectation.
