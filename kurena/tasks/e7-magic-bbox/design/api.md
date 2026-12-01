# e7-magic-bbox — API surface

New module `crates/grus-eda-core/src/drc/report/regions.rs`, wired
as `pub mod regions;` inside `drc/report.rs` → path
`grus_eda_core::drc::report::regions`. No changes to `Finding`,
`RuleOutcome`, `SubsetReport`, `magic_deltas`, or any family checker.

## Types

```rust
/// One merged error region over a rule's findings.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ErrorRegion {
    /// Union of every member finding's bboxes, DBU.
    pub bbox: RectDbu,
    /// Indices into the owning `RuleOutcome.findings`, ascending.
    pub findings: Vec<usize>,
}

/// Per-rule merge outcome, parallel to `SubsetReport.rules` order.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RuleRegions {
    pub rule: &'static str,
    pub rule_name: &'static str,
    /// Sorted by (xl, yl, xh, yh, first member index).
    pub regions: Vec<ErrorRegion>,
}
```

```rust
/// One rule's region-level comparison row vs Magic.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionDelta {
    pub rule: &'static str,
    pub rule_name: &'static str,
    /// Our merged region count.
    pub ours_regions: usize,
    /// Magic fragment count (== `magic_per_rule`/`sanity_control.
    /// magic_per_rule` value — cross-checked, see tests.md).
    pub magic_fragments: usize,
    /// Magic merged region count (same connectivity as ours).
    pub magic_regions: usize,
    /// Greedy one-to-one matches with IoU > 0.
    pub matched: usize,
    /// Unmatched our-region bboxes (candidates: false positives or
    /// merge-split artifacts — named per case in docs).
    pub ours_only: Vec<RectDbu>,
    /// Unmatched Magic-region bboxes (missed violations or
    /// merge-merge artifacts).
    pub magic_only: Vec<RectDbu>,
    /// IoU stats over matched pairs; `None` fields when matched == 0.
    pub iou_min: Option<f64>,
    pub iou_mean: Option<f64>,
    pub iou_max: Option<f64>,
}

/// Top-level comparison result, mirroring `MagicDelta`'s shape.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionReport {
    /// One row per implemented rule, `SubsetReport.rules` order.
    pub deltas: Vec<RegionDelta>,
    /// Artifact `why` keys whose `first_paren_id` claimed no rule,
    /// each with its fragment count — visible mis-attribution
    /// bookkeeping, same role as `MagicDelta::unclaimed`.
    pub unclaimed_whys: Vec<(String, usize)>,
}
```

## Functions

```rust
/// Merge each rule's findings into touch-connected error regions.
/// Pure; deterministic (see merge.md). O(n²·k²) per rule, k ≤ 2.
pub fn merge(report: &SubsetReport) -> Vec<RuleRegions>;

/// Merge a flat single-bbox fragment list (Magic `drc listall`
/// records, already in DBU) with the same connectivity predicate.
/// Returns merged region bboxes sorted by (xl, yl, xh, yh).
pub fn merge_fragments(fragments: &[RectDbu]) -> Vec<RectDbu>;

/// Join our merged regions against a `<design>.drc.regions.json`
/// artifact's `run` section ("clean" or "sanity_control"):
/// per-rule count deltas, greedy max-IoU one-to-one matching,
/// unmatched-region lists, IoU stats.
///
/// `run` selects the artifact section; the artifact is the committed
/// reference surface — parse failures are `anyhow` errors at this
/// boundary, matching `magic_deltas`.
pub fn compare(
    report: &SubsetReport,
    artifact: &serde_json::Value,
    run: &str,
) -> anyhow::Result<RegionReport>;
```

Internals (private):

- `boxes_touch(a: &RectDbu, b: &RectDbu) -> bool` — the shared
  closed-box predicate from `merge.md`.
- `components(items: &[&[RectDbu]]) -> Vec<(RectDbu, Vec<usize>)>` —
  union-find core shared by `merge` (items = `Finding.bboxes`) and
  `merge_fragments` (items = `&[bbox]`). One implementation, two
  callers — no duplicated connectivity logic.
- `iou(a: &RectDbu, b: &RectDbu) -> f64` — `inter / union` in i64
  geometry → f64; 0.0 for disjoint or degenerate unions.
- `first_paren_id` is reused from `report` for the why→rule join —
  the same attribution `magic_deltas` uses, including its
  composite-paren caveat.

## Matching algorithm (deterministic)

Per rule, with `O` our regions and `M` magic regions:

1. Compute IoU for every `(o, m)` pair with nonzero intersection.
2. Sort candidate pairs by `(-iou, o_idx, m_idx)` — descending
   IoU, ties by index — and greedily assign one-to-one.
3. `matched` = assigned pairs; `ours_only` / `magic_only` = the
   leftovers' bboxes (already in region-sort order).
4. `iou_min/mean/max` over the matched pairs' IoU values.

Greedy max-IoU is chosen over Hungarian/exact assignment because
region counts per rule are tiny (0–few) and the statistic is a
similarity signal, not an assignment problem — documented as a
simplification, not hidden.

## Artifact contract (consumed, not defined here)

`compare` reads `artifact[run]` as `{ "<rendered why>": [[x1,y1,x2,y2], ...] }`
with coordinates already in DBU. Schema and emission are specified
in `reference.md`; the function validates shape loudly (`anyhow`)
but does not re-derive units — the ×5 conversion happens once, in
the committed script.
