//! Per-rule error regions: merge findings (ours) and `drc listall`
//! bbox fragments (Magic) into touch-connected regions under one
//! documented connectivity rule, then join the two region sets per
//! rule. This is a reporting surface only — `Finding`, `RuleOutcome`
//! and `SubsetReport` are unchanged, and the finding-level
//! `magic_per_rule` gate stays authoritative. See `docs/e7-drc.md`
//! §19–§21 for the merge semantics, the Magic-side units, and the
//! residual classes the join names.

use super::{SubsetReport, first_paren_id};
use crate::tech_db::RectDbu;
use serde::Serialize;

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

/// One rule's region-level comparison row vs Magic.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RegionDelta {
    pub rule: &'static str,
    pub rule_name: &'static str,
    /// Our merged region count.
    pub ours_regions: usize,
    /// Magic fragment count (== `magic_per_rule` /
    /// `sanity_control.magic_per_rule` value — cross-checked by the
    /// integration test).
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

/// Closed-box touch on both axes — edge and corner contact count.
/// The same convention the spacing family's connectivity islands and
/// `drc::union`'s component merge use ("closed touch regardless of
/// net"). No inflation, no tolerance: integer-exact, DBU units on
/// both sides after the Magic ×5 conversion.
fn boxes_touch(a: &RectDbu, b: &RectDbu) -> bool {
    a.xl <= b.xh && b.xl <= a.xh && a.yl <= b.yh && b.yl <= a.yh
}

fn union_rect(a: &RectDbu, b: &RectDbu) -> RectDbu {
    RectDbu::new(
        a.xl.min(b.xl),
        a.yl.min(b.yl),
        a.xh.max(b.xh),
        a.yh.max(b.yh),
    )
}

/// Connected components of touch-connected item groups — the shared
/// union-find core behind `merge` (items = `Finding.bboxes`) and
/// `merge_fragments` (items = one-bbox slices). An edge exists between
/// nodes `i`, `j` iff any member rect of `i` touches any member rect
/// of `j`; a spacing finding whose two shapes bridge two otherwise
/// disjoint clusters merges them, because the violation involves
/// both shapes. Returns `(union bbox, ascending member indices)` per
/// component. O(n²·k²) with k ≤ 2 member rects per node — n is the
/// finding count, single digits on every committed fixture.
fn components(items: &[&[RectDbu]]) -> Vec<(RectDbu, Vec<usize>)> {
    let n = items.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    for i in 0..n {
        for j in i + 1..n {
            let linked = items[i]
                .iter()
                .any(|a| items[j].iter().any(|b| boxes_touch(a, b)));
            if linked {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                if ri != rj {
                    parent[rj] = ri;
                }
            }
        }
    }
    let mut groups: std::collections::BTreeMap<usize, Vec<usize>> =
        std::collections::BTreeMap::new();
    for i in 0..n {
        groups.entry(find(&mut parent, i)).or_default().push(i);
    }
    groups
        .into_values()
        .map(|members| {
            let mut bbox = RectDbu::new(i32::MAX, i32::MAX, i32::MIN, i32::MIN);
            for &m in &members {
                for r in items[m] {
                    bbox = union_rect(&bbox, r);
                }
            }
            (bbox, members)
        })
        .collect()
}

/// Merge each rule's findings into touch-connected error regions.
/// Pure; deterministic — regions are emitted sorted by
/// `(xl, yl, xh, yh, first member index)`, a total order, so output is
/// input-order independent. Merge is per `RuleOutcome` and
/// net-agnostic: region identity is spatial within the rule, matching
/// Magic's per-`why` grouping.
pub fn merge(report: &SubsetReport) -> Vec<RuleRegions> {
    report
        .rules
        .iter()
        .map(|o| {
            debug_assert!(
                o.findings.iter().all(|f| !f.bboxes.is_empty()),
                "rule {}: finding with empty bboxes",
                o.rule
            );
            let items: Vec<&[RectDbu]> = o
                .findings
                .iter()
                .map(|f| f.bboxes.as_slice())
                .collect();
            let mut regions: Vec<ErrorRegion> = components(&items)
                .into_iter()
                .map(|(bbox, findings)| ErrorRegion { bbox, findings })
                .collect();
            regions.sort_by(|a, b| {
                (
                    a.bbox.xl,
                    a.bbox.yl,
                    a.bbox.xh,
                    a.bbox.yh,
                    a.findings[0],
                )
                    .cmp(&(
                        b.bbox.xl,
                        b.bbox.yl,
                        b.bbox.xh,
                        b.bbox.yh,
                        b.findings[0],
                    ))
            });
            RuleRegions {
                rule: o.rule,
                rule_name: o.rule_name,
                regions,
            }
        })
        .collect()
}

/// Merge a flat single-bbox fragment list (Magic `drc listall`
/// records, already in DBU) with the same connectivity predicate.
/// Returns merged region bboxes sorted by (xl, yl, xh, yh).
pub fn merge_fragments(fragments: &[RectDbu]) -> Vec<RectDbu> {
    let items: Vec<&[RectDbu]> = fragments.iter().map(std::slice::from_ref).collect();
    let mut regions: Vec<RectDbu> =
        components(&items).into_iter().map(|(bbox, _)| bbox).collect();
    regions.sort();
    regions
}

/// `inter / union` in i64 geometry → f64; 0.0 for disjoint or
/// degenerate unions.
fn iou(a: &RectDbu, b: &RectDbu) -> f64 {
    let ix = (a.xh.min(b.xh) - a.xl.max(b.xl)).max(0) as i64;
    let iy = (a.yh.min(b.yh) - a.yl.max(b.yl)).max(0) as i64;
    let inter = ix * iy;
    let union = a.area() + b.area() - inter;
    if union <= 0 {
        return 0.0;
    }
    inter as f64 / union as f64
}

fn parse_fragments(value: &serde_json::Value, why: &str) -> anyhow::Result<Vec<RectDbu>> {
    let bad = |what: &str| anyhow::anyhow!("regions artifact `{why}` {what}");
    let arr = value
        .as_array()
        .ok_or_else(|| bad("is not a bbox array"))?;
    arr.iter()
        .map(|b| {
            let b = b.as_array().ok_or_else(|| bad("bbox is not an array"))?;
            if b.len() != 4 {
                return Err(bad("bbox does not have 4 coordinates"));
            }
            let mut c = [0i32; 4];
            for (i, v) in b.iter().enumerate() {
                c[i] = v
                    .as_i64()
                    .and_then(|n| i32::try_from(n).ok())
                    .ok_or_else(|| bad("bbox coordinate is not an i32"))?;
            }
            Ok(RectDbu::new(c[0], c[1], c[2], c[3]))
        })
        .collect()
}

/// Join our merged regions against a `<design>.drc.regions.json`
/// artifact's `run` section ("clean" or "sanity_control"). Per rule:
/// count deltas, greedy max-IoU one-to-one matching, unmatched-region
/// lists, IoU stats. `run` selects the artifact section; the artifact
/// is the committed reference surface — parse failures are `anyhow`
/// errors at this boundary, matching `magic_deltas`.
///
/// Matching is greedy, not an assignment problem: candidate pairs are
/// sorted by `(-iou, our_idx, magic_idx)` and assigned one-to-one.
/// Region counts per rule are tiny (0–few) and the statistic is a
/// similarity signal — Hungarian/exact assignment would be
/// unjustified complexity here.
pub fn compare(
    report: &SubsetReport,
    artifact: &serde_json::Value,
    run: &str,
) -> anyhow::Result<RegionReport> {
    let merged = merge(report);
    let section = artifact
        .get(run)
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| anyhow::anyhow!("regions artifact has no `{run}` object"))?;

    // why keys sorted so `unclaimed_whys` order does not depend on
    // the JSON map's iteration order.
    let mut whys: Vec<(&String, &serde_json::Value)> = section.iter().collect();
    whys.sort_by(|a, b| a.0.cmp(b.0));

    let mut pools: Vec<Vec<RectDbu>> = vec![Vec::new(); report.rules.len()];
    let mut frag_counts = vec![0usize; report.rules.len()];
    let mut unclaimed_whys = Vec::new();
    for (why, value) in whys {
        let frags = parse_fragments(value, why)?;
        let n = frags.len();
        match first_paren_id(why)
            .and_then(|id| report.rules.iter().position(|o| o.rule == id.as_str()))
        {
            Some(i) => {
                pools[i].extend(frags);
                frag_counts[i] += n;
            }
            None => unclaimed_whys.push((why.clone(), n)),
        }
    }

    let mut deltas = Vec::with_capacity(report.rules.len());
    for (i, o) in report.rules.iter().enumerate() {
        let ours_boxes: Vec<RectDbu> =
            merged[i].regions.iter().map(|r| r.bbox).collect();
        let magic_regions = merge_fragments(&pools[i]);

        let mut cands: Vec<(f64, usize, usize)> = Vec::new();
        for (oi, ob) in ours_boxes.iter().enumerate() {
            for (mi, mb) in magic_regions.iter().enumerate() {
                let v = iou(ob, mb);
                if v > 0.0 {
                    cands.push((v, oi, mi));
                }
            }
        }
        cands.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.cmp(&b.2))
        });
        let mut o_used = vec![false; ours_boxes.len()];
        let mut m_used = vec![false; magic_regions.len()];
        let mut ious = Vec::new();
        for (v, oi, mi) in cands {
            if !o_used[oi] && !m_used[mi] {
                o_used[oi] = true;
                m_used[mi] = true;
                ious.push(v);
            }
        }
        let matched = ious.len();
        let (iou_min, iou_mean, iou_max) = if matched == 0 {
            (None, None, None)
        } else {
            (
                Some(ious.iter().copied().fold(f64::INFINITY, f64::min)),
                Some(ious.iter().sum::<f64>() / matched as f64),
                Some(ious.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
            )
        };
        let ours_only = ours_boxes
            .iter()
            .zip(&o_used)
            .filter(|(_, used)| !**used)
            .map(|(b, _)| *b)
            .collect();
        let magic_only = magic_regions
            .iter()
            .zip(&m_used)
            .filter(|(_, used)| !**used)
            .map(|(b, _)| *b)
            .collect();

        deltas.push(RegionDelta {
            rule: o.rule,
            rule_name: o.rule_name,
            ours_regions: merged[i].regions.len(),
            magic_fragments: frag_counts[i],
            magic_regions: magic_regions.len(),
            matched,
            ours_only,
            magic_only,
            iou_min,
            iou_mean,
            iou_max,
        });
    }
    Ok(RegionReport {
        deltas,
        unclaimed_whys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drc::report::{Family, Finding, Measured, RuleOutcome};

    fn r(xl: i32, yl: i32, xh: i32, yh: i32) -> RectDbu {
        RectDbu::new(xl, yl, xh, yh)
    }

    fn finding(boxes: &[RectDbu]) -> Finding {
        Finding {
            bboxes: boxes.to_vec(),
            bound: 100,
            measured: Measured::Width {
                min_side_dbu: 100,
            },
            nets: Vec::new(),
        }
    }

    fn outcome(rule: &'static str, findings: Vec<Finding>) -> RuleOutcome {
        RuleOutcome {
            family: Family::Width,
            rule,
            rule_name: rule,
            layer: None,
            bound: Some(100),
            candidates: findings.len(),
            findings,
        }
    }

    fn report(rules: Vec<RuleOutcome>) -> SubsetReport {
        SubsetReport { rules }
    }

    #[test]
    fn test_boxes_touch() {
        let a = r(0, 0, 10, 10);
        assert!(boxes_touch(&a, &r(10, 0, 20, 10)), "edge contact x");
        assert!(boxes_touch(&a, &r(5, 10, 15, 20)), "edge contact y");
        assert!(boxes_touch(&a, &r(10, 10, 20, 20)), "corner contact");
        assert!(boxes_touch(&a, &r(2, 2, 8, 8)), "containment");
        assert!(!boxes_touch(&a, &r(11, 0, 20, 10)), "disjoint x");
        assert!(!boxes_touch(&a, &r(0, 11, 10, 20)), "disjoint y");
    }

    #[test]
    fn test_components_connectivity() {
        let a = [r(0, 0, 10, 10)];
        let b = [r(10, 0, 20, 10)];
        // Disjoint pair -> two components.
        let c = [r(30, 0, 40, 10)];
        let items: Vec<&[RectDbu]> = vec![&a, &c];
        assert_eq!(components(&items).len(), 2);
        // Edge-touching pair -> one component, ascending members.
        let items: Vec<&[RectDbu]> = vec![&a, &b];
        let comps = components(&items);
        assert_eq!(comps.len(), 1);
        assert_eq!(comps[0].1, vec![0, 1]);
        // Chain a-b-c where a,c are disjoint -> one component [0,1,2].
        let c2 = [r(20, 0, 30, 10)];
        let items: Vec<&[RectDbu]> = vec![&a, &b, &c2];
        let comps = components(&items);
        assert_eq!(comps.len(), 1);
        assert_eq!(comps[0].1, vec![0, 1, 2]);
        assert_eq!(comps[0].0, r(0, 0, 30, 10));
        // Multi-rect item bridges two clusters through either member.
        let bridge = [r(0, 0, 10, 10), r(100, 0, 110, 10)];
        let left = [r(10, 0, 20, 10)];
        let right = [r(90, 0, 100, 10)];
        let items: Vec<&[RectDbu]> = vec![&bridge, &left, &right];
        let comps = components(&items);
        assert_eq!(comps.len(), 1);
        assert_eq!(comps[0].1, vec![0, 1, 2]);
        assert_eq!(comps[0].0, r(0, 0, 110, 10));
    }

    #[test]
    fn test_merge_regions() {
        // Two findings sharing no bbox contact -> two regions, emitted
        // in (xl, yl, xh, yh) order with ascending member indices.
        let rep = report(vec![outcome(
            "t.1",
            vec![finding(&[r(50, 50, 60, 60)]), finding(&[r(0, 0, 10, 10)])],
        )]);
        let merged = merge(&rep);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].regions.len(), 2);
        assert_eq!(merged[0].regions[0].bbox, r(0, 0, 10, 10));
        assert_eq!(merged[0].regions[0].findings, vec![1]);
        assert_eq!(merged[0].regions[1].bbox, r(50, 50, 60, 60));
        assert_eq!(merged[0].regions[1].findings, vec![0]);

        // Region bbox is the union of all member bboxes.
        let rep = report(vec![outcome(
            "t.1",
            vec![
                finding(&[r(0, 0, 10, 10), r(100, 0, 110, 10)]),
                finding(&[r(10, 0, 20, 10)]),
                finding(&[r(90, 0, 100, 10)]),
            ],
        )]);
        let merged = merge(&rep);
        assert_eq!(merged[0].regions.len(), 1);
        assert_eq!(merged[0].regions[0].bbox, r(0, 0, 110, 10));
        assert_eq!(merged[0].regions[0].findings, vec![0, 1, 2]);

        // Deterministic: identical input -> identical output.
        assert_eq!(merge(&rep), merge(&rep));
    }

    #[test]
    fn test_merge_fragments() {
        // L-cluster shape: two overlapping + one disjoint fragment.
        let frags = [r(0, 0, 10, 10), r(5, 5, 15, 15), r(100, 100, 110, 110)];
        assert_eq!(
            merge_fragments(&frags),
            vec![r(0, 0, 15, 15), r(100, 100, 110, 110)]
        );
        assert!(merge_fragments(&[]).is_empty());
    }

    #[test]
    fn test_iou() {
        assert_eq!(iou(&r(0, 0, 10, 10), &r(0, 0, 10, 10)), 1.0);
        // Half-overlap: inter 50, union 150.
        let v = iou(&r(0, 0, 10, 10), &r(5, 0, 15, 10));
        assert!((v - 1.0 / 3.0).abs() < 1e-12, "{v}");
        assert_eq!(iou(&r(0, 0, 10, 10), &r(20, 0, 30, 10)), 0.0);
    }

    /// Artifact with a single run section holding `whys` verbatim.
    fn artifact(run: &str, whys: serde_json::Value) -> serde_json::Value {
        serde_json::json!({ run: whys })
    }

    #[test]
    fn test_compare_identical_regions() {
        let rep = report(vec![outcome("met2.2", vec![finding(&[r(0, 0, 10, 10)])])]);
        let art = artifact(
            "run",
            serde_json::json!({
                "Metal2 spacing < 0.14um (met2.2)": [[0, 0, 10, 10]]
            }),
        );
        let cmp = compare(&rep, &art, "run").unwrap();
        assert_eq!(cmp.deltas.len(), 1);
        let d = &cmp.deltas[0];
        assert_eq!(d.rule, "met2.2");
        assert_eq!(d.ours_regions, 1);
        assert_eq!(d.magic_fragments, 1);
        assert_eq!(d.magic_regions, 1);
        assert_eq!(d.matched, 1);
        assert!(d.ours_only.is_empty() && d.magic_only.is_empty());
        assert_eq!(d.iou_min, Some(1.0));
        assert_eq!(d.iou_mean, Some(1.0));
        assert_eq!(d.iou_max, Some(1.0));
        assert!(cmp.unclaimed_whys.is_empty());
    }

    #[test]
    fn test_compare_matched_iou_stats() {
        // Our two disjoint regions vs Magic's: fragments 0+1 overlap
        // and merge into one region, fragment 2 stays disjoint.
        let rep = report(vec![outcome(
            "met2.2",
            vec![finding(&[r(0, 0, 10, 10)]), finding(&[r(500, 500, 510, 510)])],
        )]);
        let art = artifact(
            "run",
            serde_json::json!({
                "Metal2 spacing < 0.14um (met2.2)": [[0, 0, 10, 10], [5, 0, 15, 10], [500, 500, 510, 510]]
            }),
        );
        let cmp = compare(&rep, &art, "run").unwrap();
        let d = &cmp.deltas[0];
        assert_eq!(d.ours_regions, 2);
        assert_eq!(d.magic_fragments, 3);
        assert_eq!(d.magic_regions, 2);
        assert_eq!(d.matched, 2);
        assert!(d.ours_only.is_empty());
        assert!(d.magic_only.is_empty());
        // IoU pairs: identical (1.0) and 100/150 (2/3).
        assert_eq!(d.iou_max, Some(1.0));
        assert!((d.iou_min.unwrap() - 2.0 / 3.0).abs() < 1e-12);
        assert!((d.iou_mean.unwrap() - 5.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn test_compare_greedy_one_to_one() {
        // One our region overlapping two disjoint magic regions
        // (strips with a y-gap so they cannot merge): only the
        // higher-IoU magic region matches; the loser is magic_only.
        let rep = report(vec![outcome("met2.2", vec![finding(&[r(0, 0, 10, 10)])])]);
        let art = artifact(
            "run",
            serde_json::json!({
                "Metal2 spacing < 0.14um (met2.2)": [[0, 0, 10, 6], [0, 8, 10, 10]]
            }),
        );
        let cmp = compare(&rep, &art, "run").unwrap();
        let d = &cmp.deltas[0];
        assert_eq!(d.magic_regions, 2);
        assert_eq!(d.matched, 1);
        assert_eq!(d.magic_only, vec![r(0, 8, 10, 10)]);
        assert_eq!(d.iou_min, Some(0.6));
        assert_eq!(d.iou_mean, Some(0.6));
        assert_eq!(d.iou_max, Some(0.6));
    }

    #[test]
    fn test_compare_unclaimed_and_missing_run() {
        let rep = report(vec![outcome("met2.2", vec![])]);
        let art = artifact(
            "run",
            serde_json::json!({
                "N-well spacing < 1.27um (nwell.2a)": [[0, 0, 1, 1], [2, 2, 3, 3]],
                "Metal2 spacing < 0.14um (met2.2)": [[0, 0, 5, 5]]
            }),
        );
        let cmp = compare(&rep, &art, "run").unwrap();
        assert_eq!(
            cmp.unclaimed_whys,
            vec![("N-well spacing < 1.27um (nwell.2a)".to_string(), 2)]
        );
        // The claimed why pools into met2.2 even with zero findings.
        let d = &cmp.deltas[0];
        assert_eq!(d.magic_fragments, 1);
        assert_eq!(d.magic_regions, 1);
        assert_eq!(d.matched, 0);
        assert_eq!(d.magic_only, vec![r(0, 0, 5, 5)]);
        assert_eq!(d.iou_min, None);
        // Missing run section is a loud error, not a skip.
        assert!(compare(&rep, &art, "sanity_control").is_err());
        // Malformed fragment shape is a loud error too.
        let bad = artifact("run", serde_json::json!({"x (met2.2)": [[0, 0, 1]]}));
        assert!(compare(&rep, &bad, "run").is_err());
    }

    #[test]
    fn test_compare_pools_whys_per_rule() {
        // Two rendered whys sharing the (met2.2) id pool their
        // fragments before merging: touching fragments across whys
        // become one region, but magic_fragments counts both.
        let rep = report(vec![outcome("met2.2", vec![finding(&[r(0, 0, 20, 20)])])]);
        let art = artifact(
            "run",
            serde_json::json!({
                "Metal2 spacing < 0.14um (met2.2)": [[0, 0, 10, 10]],
                "Metal2 spacing < 0.17um (met2.2)": [[10, 0, 20, 10]]
            }),
        );
        let cmp = compare(&rep, &art, "run").unwrap();
        let d = &cmp.deltas[0];
        assert_eq!(d.magic_fragments, 2);
        assert_eq!(d.magic_regions, 1);
        assert_eq!(d.matched, 1);
        assert!(d.magic_only.is_empty());
    }
}
