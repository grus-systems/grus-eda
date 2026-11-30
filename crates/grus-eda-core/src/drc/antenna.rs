//! Antenna-ratio checking (`PAR`/`PSR`/`CAR`/`CSR`) — a port of the
//! pinned OpenROAD `check_antennas` pipeline (`openroad-2026-02-17`,
//! commit `3193955f`; BSD-3, studied-not-copied). Semantics source:
//! `kurena/tasks/e7-antenna/design/algorithm.md`.
//!
//! Per routed non-special net: wire+via rects per stack layer minus
//! the net's own pin rects (routing layers only) → closed-touch
//! connected components ("nodes") → pin-probe attachment through a
//! literal simulation of the reference's bottom-up DSU walk →
//! per-(iterm, layer) area/side-area accumulation → PAR/PSR and
//! cumulative CAR/CSR vs the layer's antenna rules.
//!
//! This is a sibling entry point: `report::run_all` and the 50-rule
//! Magic gate are untouched. Reads `DesignDb`/`TechDb` directly —
//! per-net separation and iterm identity are lost in `DrcDesign`.

use crate::design_db::{DesignDb, PlacementStatus};
use crate::drc::geom::expand_via;
use crate::drc::union::{rect_covered, rect_minus, union_area, union_perimeter};
use crate::drc::{DrcLayer, LayerShapes, ShapeRect, ShapeSrc};
use crate::interner::{LayerId, NetId, PinDir, PinId};
use crate::tech_db::{AntennaLayer, AntennaPwl, AntennaRule, RectDbu, TechDb};
use anyhow::{Result, bail};
use std::collections::BTreeSet;

/// One stack element — a routing layer or a cut layer, in LEF order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Elem {
    Routing(LayerId),
    /// Index into `TechDb::cut_layers`.
    Cut(u32),
}

impl Elem {
    fn is_cut(&self) -> bool {
        matches!(self, Elem::Cut(_))
    }

    /// Report-layer form.
    fn report_layer(&self) -> AntennaLayer {
        match self {
            Elem::Routing(l) => AntennaLayer::Routing(*l),
            Elem::Cut(c) => AntennaLayer::Cut(*c),
        }
    }
}

/// Full tech stack bottom→top: each routing layer followed by the cut
/// layers whose `above` is that routing layer (LEF order preserved).
/// Elements below the first routing layer (`licon`) are absent — the
/// pinned walk starts at `findRoutingLayer(1)` and never visits them.
fn stack_elems(tech: &TechDb) -> Vec<Elem> {
    let mut elems = Vec::with_capacity(tech.routing_layers.len() + tech.cut_layers.len());
    for k in 0..tech.routing_layers.len() {
        elems.push(Elem::Routing(LayerId(k as u8)));
        for (ci, cut) in tech.cut_layers.iter().enumerate() {
            if cut.above.0 as usize == k {
                elems.push(Elem::Cut(ci as u32));
            }
        }
    }
    elems
}

/// `getPwlFactor` — empty → `default`; one point → constant; else
/// linear interpolation, past the last point extrapolating with the
/// last segment's slope.
fn pwl_factor(pwl: &[(f64, f64)], x: f64, default: f64) -> f64 {
    let n = pwl.len();
    if n == 0 {
        return default;
    }
    if n == 1 {
        return pwl[0].1;
    }
    let (mut i1, mut r1) = pwl[0];
    let mut slope = f64::NAN;
    for pair in pwl.windows(2) {
        let (i2, r2) = pair[1];
        slope = (r2 - r1) / (i2 - i1);
        if x >= i1 && x < i2 {
            return r1 + (x - i1) * slope;
        }
        i1 = i2;
        r1 = r2;
    }
    r1 + (x - i1) * slope
}

/// Inclusive-bound touch/overlap — the `findNodesWithIntersection`
/// predicate on integer DBU geometry (inflate-by-1 + positive-area
/// overlap ≡ closed touch when all coordinates are integral).
fn rects_touch(a: RectDbu, b: RectDbu) -> bool {
    a.xl <= b.xh && b.xl <= a.xh && a.yl <= b.yh && b.yl <= a.yh
}

/// One connected component of same-element rects under closed touch.
struct Node {
    /// Global node id (stack order, component order).
    id: u32,
    /// Member rects — the polygon the reference keeps as `pol`.
    rects: Vec<RectDbu>,
    /// Indices into the lower stack neighbor's node vector.
    low_adj: Vec<u32>,
    /// Attached iterm indices (this net's `Iterm`s).
    gates: BTreeSet<u32>,
}

/// Per-(iterm, element) accumulated quantities — the pinned
/// `NodeInfo`. `operator+=` sums only PAR/PSR/diff_*/area/side_area;
/// the gate/diff areas and CAR chain stay first-node-only.
#[derive(Clone, Copy, Default)]
struct NodeInfo {
    par: f64,
    psr: f64,
    diff_par: f64,
    diff_psr: f64,
    area: f64,
    side_area: f64,
    iterm_gate_area: f64,
    iterm_diff_area: f64,
    car: f64,
    csr: f64,
    diff_car: f64,
    diff_csr: f64,
}

impl std::ops::AddAssign for NodeInfo {
    fn add_assign(&mut self, a: Self) {
        self.par += a.par;
        self.psr += a.psr;
        self.diff_par += a.diff_par;
        self.diff_psr += a.diff_psr;
        self.area += a.area;
        self.side_area += a.side_area;
    }
}

/// One instance pin of the net — the reference's `PinType`/iterm.
struct Iterm {
    pin: PinId,
    /// `"inst/mterm (master)"` — the reference's pin label.
    label: String,
    valid_gate: bool,
    gate_area: f64,
    diff_area: f64,
    /// `(stack position, placed rect)` per PORT box on a routing layer.
    boxes: Vec<(usize, RectDbu)>,
}

/// Per-element antenna factors — `initAntennaRules` resolved.
struct Factors {
    has_rule: bool,
    metal: f64,
    diff_metal: f64,
    cut: f64,
    diff_cut: f64,
    side_metal: f64,
    diff_side_metal: f64,
    minus_diff: f64,
    /// `ANTENNAGATEPLUSDIFF` evaluated lazily as a PWL at
    /// `iterm_diff_area` (sky130 never declares it; the pinned ODB
    /// accessor returns a scalar — see design notes).
    gate_plus_diff: AntennaPwl,
    area_diff_reduce: AntennaPwl,
    rule: Option<AntennaRule>,
}

fn factors_for(elem: &Elem, tech: &TechDb) -> Factors {
    let rule = match elem {
        Elem::Routing(l) => tech.routing_layers[l.0 as usize].antenna.as_ref(),
        Elem::Cut(c) => tech.cut_layers[*c as usize].antenna.as_ref(),
    };
    let mut f = Factors {
        has_rule: rule.is_some(),
        metal: 1.0,
        diff_metal: 1.0,
        cut: 1.0,
        diff_cut: 1.0,
        side_metal: 1.0,
        diff_side_metal: 1.0,
        minus_diff: 0.0,
        gate_plus_diff: Vec::new(),
        area_diff_reduce: Vec::new(),
        rule: rule.cloned(),
    };
    if let Some(r) = rule {
        let area_factor = r.area_factor.unwrap_or(1.0);
        if r.area_factor_diffuse_only {
            f.diff_metal = area_factor;
            f.diff_cut = area_factor;
        } else {
            f.metal = area_factor;
            f.diff_metal = area_factor;
            f.cut = area_factor;
            f.diff_cut = area_factor;
        }
        let side_factor = r.side_area_factor.unwrap_or(1.0);
        if r.side_area_factor_diffuse_only {
            f.diff_side_metal = side_factor;
        } else {
            f.side_metal = side_factor;
            f.diff_side_metal = side_factor;
        }
        f.minus_diff = r.area_minus_diff.unwrap_or(0.0);
        f.gate_plus_diff = r.gate_plus_diff.clone();
        f.area_diff_reduce = r.area_diff_reduce.clone();
    }
    f
}

/// `calculateWirePar`/`calculateViaPar` on an accumulated `NodeInfo`.
fn calculate_par(info: &mut NodeInfo, f: &Factors, is_cut: bool) {
    let reduce = pwl_factor(&f.area_diff_reduce, info.iterm_diff_area, 1.0);
    let plus_diff = pwl_factor(&f.gate_plus_diff, info.iterm_diff_area, 0.0);
    if info.iterm_diff_area != 0.0 {
        if is_cut {
            info.par = f.diff_cut * info.area / info.iterm_gate_area;
            info.diff_par = (f.diff_cut * info.area * reduce
                - f.minus_diff * info.iterm_diff_area)
                / (info.iterm_gate_area + plus_diff * info.iterm_diff_area);
        } else {
            info.par = f.diff_metal * info.area / info.iterm_gate_area;
            info.psr = f.diff_side_metal * info.side_area / info.iterm_gate_area;
            info.diff_par = (f.diff_metal * info.area * reduce
                - f.minus_diff * info.iterm_diff_area)
                / (info.iterm_gate_area + plus_diff * info.iterm_diff_area);
            info.diff_psr = (f.diff_side_metal * info.side_area * reduce
                - f.minus_diff * info.iterm_diff_area)
                / (info.iterm_gate_area + plus_diff * info.iterm_diff_area);
        }
    } else {
        if is_cut {
            info.par = f.cut * info.area / info.iterm_gate_area;
            info.diff_par = f.cut * info.area * reduce / info.iterm_gate_area;
        } else {
            info.par = f.metal * info.area / info.iterm_gate_area;
            info.psr = f.side_metal * info.side_area / info.iterm_gate_area;
            info.diff_par = f.metal * info.area * reduce / info.iterm_gate_area;
            info.diff_psr = f.side_metal * info.side_area * reduce / info.iterm_gate_area;
        }
    }
}

/// One ratio comparison — actual vs required with the violated flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RatioCheck {
    pub actual: f64,
    pub required: f64,
    pub violated: bool,
}

/// `checkPAR`/`checkPSR` (margin applied) and `checkCAR`/`checkCSR`
/// (no margin) share one shape: diff branch when the iterm carries
/// diffusion area or the plain ratio is undeclared.
fn ratio_check(
    info: &NodeInfo,
    plain_ratio: f64,
    diff_pwl: &AntennaPwl,
    actual_plain: f64,
    actual_diff: f64,
    margin_pct: f64,
) -> RatioCheck {
    let m = 1.0 - margin_pct / 100.0;
    let plain = plain_ratio * m;
    let diff_required = pwl_factor(diff_pwl, info.iterm_diff_area, 0.0) * m;
    if info.iterm_diff_area != 0.0 || plain_ratio == 0.0 {
        RatioCheck {
            actual: actual_diff,
            required: diff_required,
            violated: diff_required != 0.0 && actual_diff > diff_required,
        }
    } else {
        RatioCheck {
            actual: actual_plain,
            required: plain,
            violated: plain != 0.0 && actual_plain > plain,
        }
    }
}

/// Per-(iterm, element) check row in the report.
#[derive(Clone, Debug, PartialEq)]
pub struct AntennaLayerCheck {
    pub layer: AntennaLayer,
    /// `layer.antenna.is_some()` — checks evaluate only when true.
    pub has_rule: bool,
    pub par: RatioCheck,
    pub car: RatioCheck,
    /// `None` on cut elements — no side area exists there.
    pub psr: Option<RatioCheck>,
    pub csr: Option<RatioCheck>,
}

/// One analyzed iterm (valid gate or not — only valid gates appear).
#[derive(Clone, Debug, PartialEq)]
pub struct AntennaPin {
    pub pin: PinId,
    /// `"inst/mterm (master)"` label, sorted order.
    pub label: String,
    pub violated: bool,
    /// Every `gate_info` element entry, in stack (bottom→top) order.
    pub layers: Vec<AntennaLayerCheck>,
}

/// One analyzed net — routed, non-special.
#[derive(Clone, Debug, PartialEq)]
pub struct AntennaNet {
    pub net: NetId,
    pub violated: bool,
    pub pins: Vec<AntennaPin>,
}

/// The antenna report: counts plus per-net detail.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AntennaReport {
    /// Analyzed nets in `NetId` order.
    pub nets: Vec<AntennaNet>,
    pub violating_nets: usize,
    pub violating_pins: usize,
}

/// Connected components of `rects` under closed touch, as member-rect
/// lists in deterministic (first-member index) order — the same
/// `for_each_pair_within(1)` merge `union::components` applies to the
/// DRC shape DB.
fn components_of(
    rects: &[RectDbu],
    mut census: Option<&mut AntennaCensus>,
) -> Vec<Vec<RectDbu>> {
    let shapes: Vec<ShapeRect> = rects
        .iter()
        .map(|&rect| ShapeRect {
            rect,
            src: ShapeSrc::SignalWire,
            net: None,
            group: 0,
        })
        .collect();
    let ls = LayerShapes::from_rects(shapes);
    if let Some(c) = census.as_mut() {
        // `within(1)` pairs are exactly the closed-touch merge
        // candidates — all land in one component by construction.
        // Corner-only contact (both axes touch at a point) is the
        // gtl-divergence surface the census sizes.
        let c: &mut AntennaCensus = c;
        ls.for_each_pair_within(1, |a, b| {
            let (ra, rb) = (ls.rects[a as usize].rect, ls.rects[b as usize].rect);
            // `within(1)` guarantees per-axis separation <= 0, so a
            // non-point axis is a strict overlap. XOR of the two
            // point tests separates edge touch from corner touch.
            let x_point = ra.xh == rb.xl || rb.xh == ra.xl;
            let y_point = ra.yh == rb.yl || rb.yh == ra.yl;
            if x_point && y_point {
                c.corner_touch_pairs += 1;
            } else if x_point != y_point {
                c.edge_touch_pairs += 1;
            }
        });
    }
    crate::drc::union::components(&ls)
        .members
        .iter()
        .map(|m| m.iter().map(|&i| ls.rects[i as usize].rect).collect())
        .collect()
}

/// Diagnostic counters for the residual-risk census (tests.md §21–23).
/// Computed only when requested — `check` passes `None` throughout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AntennaCensus {
    /// (iterm, element) merges past the first contributing node — the
    /// pinned `NodeInfo::operator+=` first-node quirk fired.
    pub multi_node_iterm_layers: usize,
    /// Same-element rect pairs touching only at a corner point — the
    /// surface where rect-union merge semantics could diverge from
    /// gtl's polygon merge.
    pub corner_touch_pairs: usize,
    /// Same-element rect pairs sharing exactly one edge — merges
    /// cleanly under both semantics; counted for completeness.
    pub edge_touch_pairs: usize,
    /// Pin boxes strictly interior to the pre-subtraction union —
    /// polygon-hole forming (perimeter divergence risk vs gtl).
    pub interior_pin_boxes: usize,
}

/// `check` plus the residual-risk census — same pipeline, extra
/// per-node/pair accounting.
pub fn check_census(db: &DesignDb, tech: &TechDb) -> Result<(AntennaReport, AntennaCensus)> {
    let mut census = AntennaCensus::default();
    let report = run(db, tech, Some(&mut census))?;
    Ok((report, census))
}

/// Runs the antenna check over every routed non-special net.
pub fn check(db: &DesignDb, tech: &TechDb) -> Result<AntennaReport> {
    run(db, tech, None)
}

fn run(db: &DesignDb, tech: &TechDb, mut census: Option<&mut AntennaCensus>) -> Result<AntennaReport> {
    // lef.md unmodeled policy: any `ANTENNA*` keyword outside the
    // modeled grammar makes the antenna data incomplete — refuse
    // loudly rather than approximate. Layer-scope keywords also live
    // in `AntennaRule::unmodeled`; both are checked so a `TechDb`
    // whose flat list predates the field still refuses. Pin-scope
    // partial/MAX lists are parsed but unread by the pinned
    // `calculateAreas` — non-empty means unmodeled rule terms.
    let mut unmodeled: Vec<String> = tech
        .antenna_unmodeled
        .iter()
        .map(|&s| tech.strings.resolve(s).to_string())
        .collect();
    for rule in tech
        .routing_layers
        .iter()
        .filter_map(|l| l.antenna.as_ref())
        .chain(tech.cut_layers.iter().filter_map(|c| c.antenna.as_ref()))
    {
        for &s in &rule.unmodeled {
            let name = tech.strings.resolve(s).to_string();
            if !unmodeled.contains(&name) {
                unmodeled.push(name);
            }
        }
    }
    for mp in &tech.macro_pins {
        let unused = !mp.antenna.partial_metal_area.is_empty()
            || !mp.antenna.partial_metal_side_area.is_empty()
            || !mp.antenna.partial_cut_area.is_empty()
            || !mp.antenna.max_area_car.is_empty()
            || !mp.antenna.max_side_area_car.is_empty()
            || !mp.antenna.max_cut_car.is_empty();
        if unused {
            let name = tech.strings.resolve(mp.name).to_string();
            let msg = format!("pin {name} carries partial/MAX antenna terms");
            if !unmodeled.contains(&msg) {
                unmodeled.push(msg);
            }
        }
    }
    if !unmodeled.is_empty() {
        unmodeled.sort();
        bail!(
            "antenna check refused: unmodeled LEF antenna data present: {}",
            unmodeled.join(", ")
        );
    }

    // model.md I-A2: every recorded cut must resolve to a routing
    // layer — `stack_elems` would silently drop `above >= R`.
    for cut in &tech.cut_layers {
        if cut.above.0 as usize >= tech.routing_layers.len() {
            bail!(
                "antenna: cut layer {} has `above` index {} but only {} routing layers exist",
                tech.strings.resolve(cut.name),
                cut.above.0,
                tech.routing_layers.len()
            );
        }
    }
    if tech.routing_layers.is_empty() {
        bail!("antenna: tech has no routing layers — nothing to check");
    }

    let elems = stack_elems(tech);
    let e = elems.len();
    // Element position lookups.
    let mut pos_of_routing = vec![usize::MAX; tech.routing_layers.len()];
    let mut pos_of_cut = vec![usize::MAX; tech.cut_layers.len()];
    for (i, el) in elems.iter().enumerate() {
        match el {
            Elem::Routing(l) => pos_of_routing[l.0 as usize] = i,
            Elem::Cut(c) => pos_of_cut[*c as usize] = i,
        }
    }
    let factors: Vec<Factors> = elems.iter().map(|el| factors_for(el, tech)).collect();
    let dbu = db.dbu_per_micron as f64;

    let mut report = AntennaReport::default();

    for net_idx in 0..db.num_nets() {
        let net = NetId(net_idx as u32);
        let Some(geom) = db.net_geoms.get(net_idx) else {
            continue;
        };
        // `wire != nullptr` analog: routed shapes present.
        if geom.wire_rects.is_empty() && geom.vias.is_empty() {
            continue;
        }

        // --- Per-element rect collection (wire + via metals/cuts). ---
        let mut elem_rects: Vec<Vec<RectDbu>> = vec![Vec::new(); e];
        for &(lid, r) in &geom.wire_rects {
            let p = pos_of_routing[lid.0 as usize];
            if p != usize::MAX {
                elem_rects[p].push(r);
            }
        }
        for via in &geom.vias {
            for (layer, r) in expand_via(via, tech)? {
                let p = match layer {
                    DrcLayer::Routing(l) => pos_of_routing[l.0 as usize],
                    DrcLayer::Cut(c) => pos_of_cut[c as usize],
                };
                if p != usize::MAX {
                    elem_rects[p].push(r);
                }
            }
        }

        // --- Iterms: instance pins on placed cells with a macro pin. ---
        let mut iterms: Vec<Iterm> = Vec::new();
        for &p in db.net_pins(net) {
            let Some(cell) = db.pin_cells[p.0 as usize] else {
                continue;
            };
            let c = cell.0 as usize;
            if !matches!(
                db.cell_status[c],
                PlacementStatus::Placed | PlacementStatus::Fixed | PlacementStatus::Cover
            ) {
                continue;
            }
            let Some(mp_id) = db.pin_macro_pins[p.0 as usize] else {
                continue;
            };
            let mpin = &tech.macro_pins[mp_id.0 as usize];
            let mac = &tech.macros[db.cell_macros[c].0 as usize];
            let (cx, cy, orient) = (db.cell_x_dbu[c], db.cell_y_dbu[c], db.cell_orient[c]);
            let mut boxes = Vec::new();
            for &(lid, r) in &mpin.rects {
                let p = pos_of_routing[lid.0 as usize];
                if p == usize::MAX {
                    continue;
                }
                let r = DesignDb::orient_rect(r, mac.width_dbu, mac.height_dbu, orient);
                boxes.push((
                    p,
                    RectDbu::new(cx + r.xl, cy + r.yl, cx + r.xh, cy + r.yh),
                ));
            }
            let inst = db.strings.resolve(db.cell_names[c]).to_string();
            let mterm = tech.strings.resolve(mpin.name).to_string();
            let master = tech.strings.resolve(mac.name).to_string();
            let gate_area = mpin
                .antenna
                .gate_area
                .iter()
                .map(|v| v.value)
                .fold(0.0f64, f64::max);
            let diff_area = mpin
                .antenna
                .diff_area
                .iter()
                .map(|v| v.value)
                .fold(0.0f64, f64::max);
            iterms.push(Iterm {
                pin: p,
                label: format!("{inst}/{mterm} ({master})"),
                valid_gate: mpin.dir == PinDir::Input && gate_area > 0.0,
                gate_area,
                diff_area,
                boxes,
            });
        }
        iterms.sort_by(|a, b| a.label.cmp(&b.label));
        let m = iterms.len();

        // --- Pin-rect subtraction on routing elements. ---
        // `avoidPinIntersection`: each iterm's PORT rects come out of
        // the layer's polygon set before node extraction.
        for (pos, el) in elems.iter().enumerate() {
            if el.is_cut() {
                continue;
            }
            let mut subs: Vec<RectDbu> = Vec::new();
            for it in &iterms {
                for &(bp, r) in &it.boxes {
                    if bp == pos {
                        subs.push(r);
                    }
                }
            }
            if !subs.is_empty() {
                if let Some(c) = census.as_mut() {
                    // Hole census: the box inflated by 1 DBU must be
                    // covered by the pre-subtraction union — a
                    // sufficient condition for a polygon hole.
                    let mut bb: Option<RectDbu> = None;
                    for r in &elem_rects[pos] {
                        bb = Some(match bb {
                            None => *r,
                            Some(b) => RectDbu::new(
                                b.xl.min(r.xl),
                                b.yl.min(r.yl),
                                b.xh.max(r.xh),
                                b.yh.max(r.yh),
                            ),
                        });
                    }
                    if let Some(b) = bb {
                        for &s in &subs {
                            let inf =
                                RectDbu::new(s.xl - 1, s.yl - 1, s.xh + 1, s.yh + 1);
                            if inf.xl >= b.xl
                                && inf.yl >= b.yl
                                && inf.xh <= b.xh
                                && inf.yh <= b.yh
                                && rect_covered(&elem_rects[pos], &inf)
                            {
                                c.interior_pin_boxes += 1;
                            }
                        }
                    }
                }
                elem_rects[pos] = rect_minus(std::mem::take(&mut elem_rects[pos]), &subs);
            }
        }

        // --- Nodes per element. ---
        let mut nodes: Vec<Vec<Node>> = Vec::with_capacity(e);
        let mut next_id = 0u32;
        for rects in &elem_rects {
            let mut ns = Vec::new();
            for comp in components_of(rects, census.as_deref_mut()) {
                ns.push(Node {
                    id: next_id,
                    rects: comp,
                    low_adj: Vec::new(),
                    gates: BTreeSet::new(),
                });
                next_id += 1;
            }
            nodes.push(ns);
        }

        // --- pin_nbrs: probe each PORT box on its layer + neighbors. ---
        let mut pin_nbrs: Vec<Vec<u32>> = vec![Vec::new(); m];
        for (ii, it) in iterms.iter().enumerate() {
            for &(pos, rect) in &it.boxes {
                for probe_pos in [pos.wrapping_sub(1), pos, pos + 1] {
                    // wrapping_sub marks "no lower neighbor" for pos 0;
                    // pos + 1 may exceed the stack — both filtered below.
                    if probe_pos == usize::MAX || probe_pos >= e {
                        continue;
                    }
                    // Only the box's own layer and its full-stack
                    // neighbors are probed — that is exactly
                    // {pos-1, pos, pos+1} intersected with the stack.
                    for node in &nodes[probe_pos] {
                        if node.rects.iter().any(|&nr| rects_touch(nr, rect)) {
                            pin_nbrs[ii].push(node.id);
                        }
                    }
                }
            }
        }

        // --- Cut-layer adjacency: node.low_adj into lower neighbor. ---
        // Hits are collected before mutation so `nodes` stays immutably
        // borrowed while probing.
        for pos in 0..e {
            if !elems[pos].is_cut() {
                continue;
            }
            // A cut at the top of the stack has no upper neighbor but
            // still contributes lower adjacency (model.md §stack).
            let Some(lp) = pos.checked_sub(1) else {
                continue;
            };
            let up = pos.checked_add(1).filter(|&u| u < e);
            // A cut's lower/upper neighbors are the adjacent stack
            // elements; any element's nodes may be probed.
            let mut lower_hits: Vec<Vec<u32>> = vec![Vec::new(); nodes[pos].len()];
            let mut upper_hits: Vec<Vec<u32>> = up
                .map(|u| vec![Vec::new(); nodes[u].len()])
                .unwrap_or_default();
            for (ni, node) in nodes[pos].iter().enumerate() {
                for (li, lnode) in nodes[lp].iter().enumerate() {
                    if node
                        .rects
                        .iter()
                        .any(|&a| lnode.rects.iter().any(|&b| rects_touch(a, b)))
                    {
                        lower_hits[ni].push(li as u32);
                    }
                }
                if let Some(u) = up {
                    for (ui, unode) in nodes[u].iter().enumerate() {
                        if node
                            .rects
                            .iter()
                            .any(|&a| unode.rects.iter().any(|&b| rects_touch(a, b)))
                        {
                            upper_hits[ui].push(ni as u32);
                        }
                    }
                }
            }
            for (ni, hits) in lower_hits.into_iter().enumerate() {
                nodes[pos][ni].low_adj.extend(hits);
            }
            if let Some(u) = up {
                for (ui, hits) in upper_hits.into_iter().enumerate() {
                    nodes[u][ui].low_adj.extend(hits);
                }
            }
        }

        // --- Literal DSU walk (saveGates). ---
        let mut dsu: Vec<u32> = (0..next_id as usize).map(|i| i as u32).collect();
        fn find(dsu: &mut [u32], mut x: u32) -> u32 {
            while dsu[x as usize] != x {
                dsu[x as usize] = dsu[dsu[x as usize] as usize];
                x = dsu[x as usize];
            }
            x
        }
        // (level desc) pin_polys — one entry per PORT box.
        let mut pin_polys: Vec<(u32, u32)> = Vec::new();
        for (ii, it) in iterms.iter().enumerate() {
            for &(pos, _) in &it.boxes {
                let level = match elems[pos] {
                    Elem::Routing(l) => l.0 as u32 + 1,
                    Elem::Cut(_) => 0,
                };
                pin_polys.push((level, ii as u32));
            }
        }
        pin_polys.sort_by_key(|p| std::cmp::Reverse(p.0));

        for pos in 0..e {
            if let Some(lp) = pos.checked_sub(1)
                && let Elem::Routing(l) = elems[lp]
            {
                let layer_level = l.0 as u32 + 1;
                while let Some(&(level, ii)) = pin_polys.last()
                    && level <= layer_level
                {
                    pin_polys.pop();
                    // Chain-union all of the pin's neighbor nodes.
                    let mut last: Option<u32> = None;
                    for &nid in &pin_nbrs[ii as usize] {
                        if let Some(prev) = last {
                            let (a, b) = (find(&mut dsu, prev), find(&mut dsu, nid));
                            if a != b {
                                dsu[a as usize] = b;
                            }
                        }
                        last = Some(nid);
                    }
                }
            }
            // low_adj unions with the lower stack neighbor.
            if let Some(lp) = pos.checked_sub(1) {
                for node in &nodes[pos] {
                    for &li in &node.low_adj {
                        let (a, b) = (
                            find(&mut dsu, node.id),
                            find(&mut dsu, nodes[lp][li as usize].id),
                        );
                        if a != b {
                            dsu[a as usize] = b;
                        }
                    }
                }
            }
            // Gate attachment: a pin marks a node when any of its
            // neighbor nodes shares the node's DSU set.
            for node in &mut nodes[pos] {
                for ii in 0..m as u32 {
                    if pin_nbrs[ii as usize]
                        .iter()
                        .any(|&nid| find(&mut dsu, nid) == find(&mut dsu, node.id))
                    {
                        node.gates.insert(ii);
                    }
                }
            }
        }

        // --- calculateAreas → gate_info[iterm][elem]. ---
        // gate_info[iterm] = Vec<Option<NodeInfo>> indexed by elem pos.
        let mut gate_info: Vec<Vec<Option<NodeInfo>>> = vec![vec![None; e]; m];
        for (pos, el) in elems.iter().enumerate() {
            let is_cut = el.is_cut();
            for node in &nodes[pos] {
                if node.gates.is_empty() {
                    continue;
                }
                let mut info = NodeInfo {
                    area: ((union_area(&node.rects) as f64 / dbu) / dbu),
                    ..Default::default()
                };
                if !is_cut
                    && let Elem::Routing(l) = el
                {
                    let thick_um =
                        tech.routing_layers[l.0 as usize].thickness_dbu as f64 / dbu;
                    info.side_area = (union_perimeter(&node.rects) as f64 * thick_um) / dbu;
                }
                for &ii in &node.gates {
                    let it = &iterms[ii as usize];
                    info.iterm_gate_area += it.gate_area;
                    info.iterm_diff_area += it.diff_area;
                }
                for &ii in &node.gates {
                    let it = &iterms[ii as usize];
                    if !it.valid_gate {
                        continue;
                    }
                    let slot = &mut gate_info[ii as usize][pos];
                    match slot {
                        Some(acc) => {
                            *acc += info;
                            if let Some(c) = census.as_mut() {
                                c.multi_node_iterm_layers += 1;
                            }
                        }
                        None => *slot = Some(info),
                    }
                }
            }
        }

        // --- calculatePAR + calculateCAR per iterm. ---
        for row in &mut gate_info {
            // PAR in place, then the CAR/CSR cumulative chains in
            // stack order (routing and cut sums accumulate separately).
            for pos in 0..e {
                if let Some(info) = &mut row[pos] {
                    calculate_par(info, &factors[pos], elems[pos].is_cut());
                }
            }
            // CAR: routing chain and cut chain accumulate separately,
            // in stack order.
            let mut sum_wire = NodeInfo::default();
            let mut sum_via = NodeInfo::default();
            for pos in 0..e {
                let Some(info) = &mut row[pos] else {
                    continue;
                };
                if elems[pos].is_cut() {
                    sum_via += *info;
                    info.car += sum_via.par;
                    info.csr += sum_via.psr;
                    info.diff_car += sum_via.diff_par;
                    info.diff_csr += sum_via.diff_psr;
                } else {
                    sum_wire += *info;
                    info.car += sum_wire.par;
                    info.csr += sum_wire.psr;
                    info.diff_car += sum_wire.diff_par;
                    info.diff_csr += sum_wire.diff_psr;
                }
            }
        }

        // --- checkGates: counts + report rows. ---
        let mut net_violated = false;
        let mut pin_violations = 0usize;
        let mut out_pins: Vec<AntennaPin> = Vec::with_capacity(m);
        for ii in 0..m {
            let it = &iterms[ii];
            let mut layers_out: Vec<AntennaLayerCheck> = Vec::new();
            let mut pin_violated = false;
            for pos in 0..e {
                let Some(info) = &gate_info[ii][pos] else {
                    continue;
                };
                let f = &factors[pos];
                let r = &f.rule;
                let (par_ratio, psr_ratio, car_ratio, csr_ratio) = r
                    .as_ref()
                    .map(|r| (r.par, r.psr, r.car, r.csr))
                    .unwrap_or((0.0, 0.0, 0.0, 0.0));
                let (diff_par, diff_psr, diff_car, diff_csr) = r
                    .as_ref()
                    .map(|r| {
                        (
                            r.diff_par.clone(),
                            r.diff_psr.clone(),
                            r.diff_car.clone(),
                            r.diff_csr.clone(),
                        )
                    })
                    .unwrap_or_default();
                let par = ratio_check(info, par_ratio, &diff_par, info.par, info.diff_par, 0.0);
                let car = ratio_check(
                    info,
                    car_ratio,
                    &diff_car,
                    info.car,
                    info.diff_car,
                    0.0,
                );
                let (psr, csr) = if elems[pos].is_cut() {
                    (None, None)
                } else {
                    (
                        Some(ratio_check(
                            info, psr_ratio, &diff_psr, info.psr, info.diff_psr, 0.0,
                        )),
                        Some(ratio_check(
                            info, csr_ratio, &diff_csr, info.csr, info.diff_csr, 0.0,
                        )),
                    )
                };
                let mut row_violated = par.violated || car.violated;
                if let (Some(p), Some(c)) = (&psr, &csr) {
                    row_violated = row_violated || p.violated || c.violated;
                }
                if f.has_rule && row_violated {
                    pin_violated = true;
                    net_violated = true;
                }
                // Violated flags are gated on `has_rule` — the reference
                // skips rule-less layers entirely.
                let gate = |mut rc: RatioCheck| {
                    if !f.has_rule {
                        rc.violated = false;
                    }
                    rc
                };
                layers_out.push(AntennaLayerCheck {
                    layer: elems[pos].report_layer(),
                    has_rule: f.has_rule,
                    par: gate(par),
                    car: gate(car),
                    psr: psr.map(gate),
                    csr: csr.map(gate),
                });
            }
            if pin_violated {
                pin_violations += 1;
            }
            out_pins.push(AntennaPin {
                pin: it.pin,
                label: it.label.clone(),
                violated: pin_violated,
                layers: layers_out,
            });
        }
        if net_violated {
            report.violating_nets += 1;
            report.violating_pins += pin_violations;
        }
        report.nets.push(AntennaNet {
            net,
            violated: net_violated,
            pins: out_pins,
        });
    }

    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interner::StringInterner;
    use crate::readers::def::{parse_def, parse_def_bytes};
    use crate::readers::lef::{load_tech_db, parse_lef_bytes};
    use crate::test_support::{design_dir, require, sky130_hd};

    fn sky130_tech() -> (TechDb, StringInterner) {
        let tlef = require(sky130_hd().join("techlef/sky130_fd_sc_hd__nom.tlef"));
        let lef = require(sky130_hd().join("lef/sky130_fd_sc_hd.lef"));
        let mut interner = StringInterner::new();
        let (tech, _report) = load_tech_db(&tlef, &lef, &mut interner).expect("load sky130 tech");
        (tech, interner)
    }

    fn check_design(design: &str, def_name: &str) -> AntennaReport {
        let (tech, _interner) = sky130_tech();
        let def = require(design_dir(design).join(def_name));
        let db = parse_def(&def, &tech, None).expect("parse DEF");
        check(&db, &tech).expect("antenna check")
    }

    /// Reference baseline (`picorv32.antenna.baseline.rpt` /
    /// OpenROAD `check_antennas`): 19 violating nets / 19 pins.
    #[test]
    fn picorv32_routed_counts() {
        let report = check_design("picorv32", "picorv32.routed.def");
        assert_eq!(report.violating_nets, 19, "violating nets");
        assert_eq!(report.violating_pins, 19, "violating pins");
    }

    /// `gcd.routed.def` reference: 0 violations.
    #[test]
    fn gcd_routed_counts() {
        let report = check_design("gcd", "gcd.routed.def");
        assert_eq!(report.violating_nets, 0);
        assert_eq!(report.violating_pins, 0);
    }

    /// `gcd.drt.ours.routed.def` reference: 0 violations.
    #[test]
    fn gcd_drt_ours_counts() {
        let report = check_design("gcd", "gcd.drt.ours.routed.def");
        assert_eq!(report.violating_nets, 0);
        assert_eq!(report.violating_pins, 0);
    }

    /// Per-net/per-pin/per-layer join against the committed OpenROAD
    /// `antenna_per_net` golden (`picorv32.drc.reference.json`, emitted
    /// by `generate_drc_ref.sh` inside the LibreLane container).
    #[test]
    fn picorv32_per_net_matches_reference() {
        let (tech, _interner) = sky130_tech();
        let def = require(design_dir("picorv32").join("picorv32.routed.def"));
        let db = parse_def(&def, &tech, None).expect("parse DEF");
        let report = check(&db, &tech).expect("antenna check");

        let golden_path = require(
            design_dir("picorv32").join("picorv32.drc.reference.json"),
        );
        let golden: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(golden_path).expect("read golden"),
        )
        .expect("parse golden");
        let expected = golden["antenna_per_net"].as_array().expect("antenna_per_net");

        // net name -> sorted "inst/pin" labels + sorted violated layers.
        let layer_name = |l: &AntennaLayer| -> String {
            let sym = match l {
                AntennaLayer::Routing(id) => tech.routing_layers[id.0 as usize].name,
                AntennaLayer::Cut(c) => tech.cut_layers[*c as usize].name,
            };
            tech.strings.resolve(sym).to_string()
        };
        // The verbose golden lists every iterm that reached `gate_info`
        // under `Pin:` (not only the violating ones) and unions
        // `(VIOLATED)` layers across the whole net block.
        let mut ours: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
        for net in &report.nets {
            if !net.violated {
                continue;
            }
            let net_name = db.strings.resolve(db.net_names[net.net.0 as usize]).to_string();
            let mut pins: Vec<String> = Vec::new();
            let mut layers: Vec<String> = Vec::new();
            for pin in &net.pins {
                if pin.layers.is_empty() {
                    continue;
                }
                pins.push(pin.label.split(" (").next().unwrap().to_string());
                for l in &pin.layers {
                    let hit = l.par.violated
                        || l.car.violated
                        || l.psr.as_ref().is_some_and(|r| r.violated)
                        || l.csr.as_ref().is_some_and(|r| r.violated);
                    if hit {
                        let name = layer_name(&l.layer);
                        if !layers.contains(&name) {
                            layers.push(name);
                        }
                    }
                }
            }
            pins.sort();
            layers.sort();
            ours.push((net_name, pins, layers));
        }
        ours.sort();

        let mut want: Vec<(String, Vec<String>, Vec<String>)> = expected
            .iter()
            .map(|e| {
                let mut layers: Vec<String> = e["violated_layers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v.as_str().unwrap().to_string())
                    .collect();
                layers.sort();
                (
                    // OpenROAD prints Tcl-escaped net names (`a\[0\]`).
                    e["net"]
                        .as_str()
                        .unwrap()
                        .replace("\\[", "[")
                        .replace("\\]", "]"),
                    e["pins"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_str().unwrap().to_string())
                        .collect(),
                    layers,
                )
            })
            .collect();
        want.sort();

        assert_eq!(ours.len(), want.len(), "violating net count");
        for (o, w) in ours.iter().zip(want.iter()) {
            assert_eq!(o, w, "antenna_per_net mismatch");
        }
    }

    // --- Synthetic fixtures (tests.md §6–15) -------------------------
    //
    // Stack: li1 / mcon / met1 / via12 / met2 — `stack_elems` order
    // [li1(0), mcon(1), met1(2), via12(3), met2(4)]. met1 is 0.14 µm
    // wide × 0.3 µm thick; DEF wires inflate the path bbox by half the
    // LEF width on every side.

    const ANT_LEF: &str = r#"
VERSION 5.8 ;
UNITS
  DATABASE MICRONS 1000 ;
END UNITS
SITE unithd
  CLASS CORE ;
  SIZE 1.0 BY 1.0 ;
END unithd
LAYER li1
  TYPE ROUTING ;
  DIRECTION VERTICAL ;
  PITCH 0.5 ;
  WIDTH 0.17 ;
  THICKNESS 0.2 ;
  ANTENNADIFFSIDEAREARATIO 75.0 ;
END li1
LAYER mcon
  TYPE CUT ;
  WIDTH 0.15 ;
  RESISTANCE 1.0 ;
  ANTENNADIFFAREARATIO 4.0 ;
END mcon
LAYER met1
  TYPE ROUTING ;
  DIRECTION HORIZONTAL ;
  PITCH 0.5 ;
  WIDTH 0.14 ;
  THICKNESS 0.3 ;
  ANTENNASIDEAREARATIO 5.0 ;
  ANTENNADIFFSIDEAREARATIO PWL ( ( 0 400 ) ( 100 400 ) ) ;
  ANTENNAAREAMINUSDIFF 0.5 ;
  ANTENNAGATEPLUSDIFF PWL ( ( 0 0.0 ) ( 10 1.0 ) ) ;
  ANTENNAAREADIFFREDUCEPWL PWL ( ( 0 1.0 ) ( 10 0.5 ) ) ;
END met1
LAYER via12
  TYPE CUT ;
  WIDTH 0.15 ;
  ANTENNADIFFAREARATIO 6.0 ;
END via12
LAYER met2
  TYPE ROUTING ;
  DIRECTION VERTICAL ;
  PITCH 0.5 ;
  WIDTH 0.14 ;
  THICKNESS 0.3 ;
  ANTENNASIDEAREARATIO 5.0 ;
  ANTENNADIFFSIDEAREARATIO PWL ( ( 0 400 ) ( 100 400 ) ) ;
END met2
VIA stack_a
  LAYER met1 ;
    RECT -0.07 -0.07 0.07 0.07 ;
  LAYER via12 ;
    RECT -0.07 -0.07 0.07 0.07 ;
  LAYER met2 ;
    RECT -0.07 -0.07 0.07 0.07 ;
END stack_a
MACRO buf
  CLASS CORE ;
  SIZE 2.0 BY 2.0 ;
  PIN A
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.05 0.975 0.15 1.025 ;
    END
    ANTENNAGATEAREA 1.0 ;
  END A
  PIN B
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.9 0.2 1.1 ;
    END
    ANTENNAGATEAREA 2.0 ;
  END B
  PIN Y
    DIRECTION OUTPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.9 0.2 1.1 ;
    END
    ANTENNADIFFAREA 2.0 ;
  END Y
  PIN D
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met2 ;
        RECT 0.4 1.9 0.6 2.1 ;
    END
    ANTENNAGATEAREA 1.5 ;
  END D
END buf
END LIBRARY
"#;

    fn ant_db(lef: &str, def: &str) -> (DesignDb, TechDb) {
        let mut interner = StringInterner::new();
        let mut tech = TechDb::new();
        parse_lef_bytes(lef.as_bytes(), &mut tech, &mut interner)
            .expect("antenna LEF must parse");
        tech.strings = interner.clone();
        tech.rebuild_maps();
        let db = parse_def_bytes(def.as_bytes(), &tech, None).expect("antenna DEF must parse");
        (db, tech)
    }

    fn ant_def(body: &str) -> String {
        format!(
            "VERSION 5.8 ;\nDIVIDERCHAR \"/\" ;\nBUSBITCHARS \"[]\" ;\nDESIGN top ;\nUNITS DISTANCE MICRONS 1000 ;\nDIEAREA ( 0 0 ) ( 10000 10000 ) ;\nROW ROW_0 unithd 0 0 N DO 10 BY 1 STEP 1000 1000 ;\n{body}\nEND DESIGN\n"
        )
    }

    fn met1_layer() -> AntennaLayer {
        AntennaLayer::Routing(LayerId(1))
    }

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} != {b}");
    }

    /// tests.md §6: one met1 wire + one input pin, pin rect strictly
    /// interior → polygon hole. Hand-computed: wire (430,1930)–
    /// (1570,2070) = 159600 − hole 5000 = 154600 DBU² = 0.1546 µm²;
    /// perimeter 2560 + 600 = 3160? — no: outer 2·(1140+140)=2560,
    /// hole 2·(100+50)=300 → 2860 → side 2860·0.3/1000 = 0.858.
    #[test]
    fn antenna_single_wire_single_gate() {
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 1000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA A ) + USE SIGNAL\n  + ROUTED met1 ( 500 2000 ) ( 1500 2000 ) ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let (report, census) = check_census(&db, &tech).expect("antenna census");
        // The strictly-interior pin box is the hole-forming case the
        // census exists to count.
        assert_eq!(census.interior_pin_boxes, 1);
        assert_eq!(report.violating_nets, 0);
        assert_eq!(report.nets.len(), 1);
        let net = &report.nets[0];
        assert_eq!(net.pins.len(), 1);
        let pin = &net.pins[0];
        assert_eq!(pin.label, "uA/A (buf)");
        assert!(!pin.violated);
        assert_eq!(pin.layers.len(), 1, "only met1 carries gate_info");
        let row = &pin.layers[0];
        assert_eq!(row.layer, met1_layer());
        assert!(row.has_rule);
        // iterm_diff_area == 0 → plain branch of calculate_par; PAR's
        // plain ratio is undeclared → diff branch of ratio_check with
        // required 0.
        approx(row.par.actual, 0.1546);
        approx(row.par.required, 0.0);
        approx(row.psr.as_ref().unwrap().actual, 0.858);
        approx(row.psr.as_ref().unwrap().required, 5.0);
        approx(row.car.actual, 0.1546);
        approx(row.csr.as_ref().unwrap().actual, 0.858);
        assert!(!row.par.violated && !row.car.violated);
        assert!(!row.psr.as_ref().unwrap().violated);
        assert!(!row.csr.as_ref().unwrap().violated);
    }

    /// tests.md §7: met1 wire → via → met2 wire feeding one gate.
    /// CAR accumulates routing pars only (met2.car = par_met1 +
    /// par_met2 = 0.5942, the via's 0.0196 stays in the cut chain);
    /// CSR likewise side-only. Via cut node area 140·140 = 0.0196.
    #[test]
    fn antenna_via_chain_two_car_chains() {
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 1000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA A ) + USE SIGNAL\n  + ROUTED met1 ( 500 2000 ) ( 2500 2000 )\n  NEW met1 ( 2500 2000 ) stack_a\n  + ROUTED met2 ( 2500 2000 ) ( 2500 4000 ) ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let report = check(&db, &tech).expect("antenna check");
        assert_eq!(report.violating_nets, 0);
        let pin = &report.nets[0].pins[0];
        assert_eq!(pin.layers.len(), 3, "met1 + via12 + met2 rows");
        assert_eq!(pin.layers[0].layer, met1_layer());
        assert_eq!(pin.layers[1].layer, AntennaLayer::Cut(1));
        assert_eq!(pin.layers[2].layer, AntennaLayer::Routing(LayerId(2)));
        assert!(pin.layers[1].psr.is_none() && pin.layers[1].csr.is_none());

        // met1: 2140·140 − 5000 hole = 294600 → 0.2946; side
        // (4560 + 300)·0.3/1000 = 1.458.
        approx(pin.layers[0].par.actual, 0.2946);
        approx(pin.layers[0].psr.as_ref().unwrap().actual, 1.458);
        // via12: 140·140 = 19600 → 0.0196, gate_area 1.0.
        approx(pin.layers[1].par.actual, 0.0196);
        approx(pin.layers[1].car.actual, 0.0196);
        // met2: wire 140·2140 = 299600 → 0.2996 (via rect inside);
        // side 4560·0.3/1000 = 1.368. car = 0.2946 + 0.2996.
        approx(pin.layers[2].par.actual, 0.2996);
        approx(pin.layers[2].psr.as_ref().unwrap().actual, 1.368);
        approx(pin.layers[2].car.actual, 0.5942);
        approx(pin.layers[2].csr.as_ref().unwrap().actual, 2.826);
        approx(pin.layers[2].car.required, 0.0);
    }

    /// tests.md §8+§9: pin B's 200×200 box covers the wire's full
    /// height → subtraction splits met1 into two disjoint nodes; both
    /// attach. `+=` sums area/side but keeps the FIRST node's
    /// iterm_gate_area (2.0, not 4.0) — par = 0.8316/2.0 = 0.4158.
    #[test]
    fn antenna_pin_split_and_first_node_quirk() {
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 3000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA B ) + USE SIGNAL\n  + ROUTED met1 ( 0 2000 ) ( 6000 2000 ) ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let (report, census) = check_census(&db, &tech).expect("antenna census");
        assert_eq!(census.multi_node_iterm_layers, 1, "one += merge");
        let pin = &report.nets[0].pins[0];
        assert_eq!(pin.label, "uA/B (buf)");
        assert_eq!(pin.layers.len(), 1);
        let row = &pin.layers[0];
        // Nodes: (−70,1930)–(3000,2070) = 429800 and
        // (3200,1930)–(6070,2070) = 401800 → 831600 → 0.8316;
        // perimeters 6420 + 6020 = 12440 → side 3.732.
        approx(row.par.actual, 0.4158);
        approx(row.psr.as_ref().unwrap().actual, 1.866);
        // If gate_area had summed (4.0) par would be 0.2079 — the
        // first-node quirk keeps it at 2.0.
    }

    /// tests.md §10+§11: pin D lives on met2 (top routing). Its probes
    /// span via12/met2 only; the DSU walk gates via12 (self member of
    /// pin_nbrs) and met2, but met1 — geometrically connected below —
    /// is processed before the unions exist and gets NO gate_info row.
    /// The top-layer pin also never pops (no routing above met2).
    #[test]
    fn antenna_top_pin_walk_order_attachment() {
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 2000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA D ) + USE SIGNAL\n  + ROUTED met1 ( 500 2000 ) ( 2500 2000 ) ( 2500 3000 )\n  NEW met1 ( 2500 3000 ) stack_a\n  + ROUTED met2 ( 2500 2900 ) ( 2500 4000 ) ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let report = check(&db, &tech).expect("antenna check");
        let pin = &report.nets[0].pins[0];
        assert_eq!(pin.label, "uA/D (buf)");
        let layers: Vec<AntennaLayer> = pin.layers.iter().map(|r| r.layer).collect();
        assert_eq!(
            layers,
            vec![AntennaLayer::Cut(1), AntennaLayer::Routing(LayerId(2))],
            "via12 + met2 only — met1 must not see the upper pin"
        );
        // met2 splits into 9800 + 135800 = 145600 → 0.1456; side
        // (420 + 2220)·0.3/1000 = 0.792; gate_area 1.5 first-node only.
        let met2 = &pin.layers[1];
        approx(met2.par.actual, 0.0970667);
        approx(met2.psr.as_ref().unwrap().actual, 0.528);
        approx(pin.layers[0].par.actual, 0.0130667); // via12: 0.0196/1.5
    }

    /// tests.md §12: output pin Y shares the left node with input A —
    /// its diff_area makes iterm_diff_area = 2.0 → diff-PWL branch
    /// with minus/plus/reduce factors on the synthetic met1 rule.
    /// diff_par = (0.3548·0.9 − 0.5·2.0)/(1.0 + 0.2·2.0) = −0.4862;
    /// diff_psr = (1.716·0.9 − 1.0)/1.4 ≈ 0.388857 vs required 400.
    #[test]
    fn antenna_diff_area_branch_factors() {
        let def = ant_def(
            "COMPONENTS 2 ;\n- uA buf + PLACED ( 1000 1000 ) N ;\n- uB buf + PLACED ( 3000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA A ) ( uB Y ) + USE SIGNAL\n  + ROUTED met1 ( 500 2000 ) ( 4500 2000 ) ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let report = check(&db, &tech).expect("antenna check");
        let net = &report.nets[0];
        assert_eq!(net.pins.len(), 2, "output iterm retained, empty layers");
        assert_eq!(net.pins[0].label, "uA/A (buf)");
        assert!(net.pins[1].layers.is_empty());
        let row = &net.pins[0].layers[0];
        assert_eq!(row.layer, met1_layer());
        // Left node only: (430,1930)–(3000,2070) = 359800 − 5000 hole
        // = 354800 → 0.3548; perim 5420 + 300 = 5720 → side 1.716.
        approx(row.par.actual, -0.4862);
        approx(row.psr.as_ref().unwrap().actual, 0.3888571);
        approx(row.psr.as_ref().unwrap().required, 400.0);
        approx(row.car.actual, -0.4862);
        approx(row.csr.as_ref().unwrap().actual, 0.3888571);
        assert!(!net.violated);
    }

    /// tests.md §13: `getPwlFactor` edges — empty → default, one
    /// point → constant, interior interpolation, last-slope
    /// extrapolation in BOTH directions (the pinned loop leaves
    /// (i1, r1) at the last point).
    #[test]
    fn antenna_pwl_factor_edges() {
        assert_eq!(pwl_factor(&[], 5.0, 1.0), 1.0);
        assert_eq!(pwl_factor(&[(0.0, 4.0)], 9.0, 0.0), 4.0);
        let pwl = vec![(0.0, 10.0), (10.0, 20.0)];
        approx(pwl_factor(&pwl, 5.0, 0.0), 15.0);
        approx(pwl_factor(&pwl, 20.0, 0.0), 30.0);
        approx(pwl_factor(&pwl, -5.0, 0.0), 5.0);
    }

    /// tests.md §14: net violation iff ≥1 pin violation; unrouted
    /// nets are skipped entirely (`wire == nullptr` analog).
    #[test]
    fn antenna_counting_and_unrouted_skip() {
        // Wire long enough that met1 PSR (5.658 > 5.0) violates;
        // n2 has no routing → absent from the report.
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 1000 1000 ) N ;\nEND COMPONENTS\nNETS 2 ;\n- n1 ( uA A ) + USE SIGNAL\n  + ROUTED met1 ( 0 2000 ) ( 9000 2000 ) ;\n- n2 ( uA B ) + USE SIGNAL ;\nEND NETS",
        );
        let (db, tech) = ant_db(ANT_LEF, &def);
        let report = check(&db, &tech).expect("antenna check");
        assert_eq!(report.nets.len(), 1, "unrouted n2 skipped");
        assert_eq!(report.violating_nets, 1);
        assert_eq!(report.violating_pins, 1);
        let pin = &report.nets[0].pins[0];
        assert!(pin.violated);
        let met1 = pin.layers.iter().find(|r| r.layer == met1_layer()).unwrap();
        assert!(met1.psr.as_ref().unwrap().violated);
        assert!(!met1.par.violated && !met1.car.violated);
        assert!(!met1.csr.as_ref().unwrap().violated);
    }

    /// lef.md unmodeled policy at all three scopes: layer keyword,
    /// pin keyword, macro keyword → `check` refuses loudly.
    #[test]
    fn antenna_refuses_unmodeled_keywords() {
        for (name, lef) in [
            (
                "layer",
                ANT_LEF.replacen(
                    "ANTENNASIDEAREARATIO 5.0 ;",
                    "ANTENNASIDEAREARATIO 5.0 ;\n  ANTENNACUMROUTINGPLUSCUT 1.0 ;",
                    1,
                ),
            ),
            (
                "pin",
                ANT_LEF.replacen(
                    "ANTENNAGATEAREA 1.0 ;",
                    "ANTENNAGATEAREA 1.0 ;\n    ANTENNAMODEL OXIDE2 ;",
                    1,
                ),
            ),
            (
                "macro",
                ANT_LEF.replace("END buf", "ANTENNAMODEL OXIDE2 ;\nEND buf"),
            ),
        ] {
            let def = ant_def(
                "COMPONENTS 1 ;\n- uA buf + PLACED ( 1000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA A ) + USE SIGNAL\n  + ROUTED met1 ( 500 2000 ) ( 1500 2000 ) ;\nEND NETS",
            );
            let (db, tech) = ant_db(&lef, &def);
            let err = check(&db, &tech).unwrap_err();
            assert!(
                format!("{err:#}").contains("refused"),
                "{name}-scope unmodeled keyword must refuse: {err:#}"
            );
        }
    }

    /// model.md I-A2: a cut whose `above` is not a valid routing index
    /// is rejected at checker entry (`stack_elems` would drop it).
    #[test]
    fn antenna_rejects_cut_above_out_of_range() {
        let mut tech = TechDb::new();
        tech.dbu_per_micron = 1000;
        let name = tech.strings.intern("badcut");
        tech.cut_layers.push(crate::tech_db::CutLayer {
            name,
            above: LayerId(0),
            width_dbu: 0,
            spacing_dbu: 0,
            enc_below_dbu: [0, 0],
            enc_above_dbu: [0, 0],
            antenna: None,
        });
        let err = check(&DesignDb::default(), &tech).unwrap_err();
        assert!(format!("{err:#}").contains("badcut"), "{err:#}");
    }

    /// A cut above the TOP routing layer has no upper neighbor — it
    /// must still contribute lower adjacency so gates propagate
    /// through it (previously the whole adjacency was skipped).
    /// `via_top` sits at stack position 5; pin D on met2 unions
    /// through it and gains a gate_info row.
    #[test]
    fn antenna_top_cut_keeps_lower_adjacency() {
        let lef = ANT_LEF.replace(
            "END LIBRARY",
            "LAYER via_top\n  TYPE CUT ;\n  WIDTH 0.15 ;\nEND via_top\nVIA top_via\n  LAYER met1 ;\n    RECT -0.07 -0.07 0.07 0.07 ;\n  LAYER via_top ;\n    RECT -0.07 -0.07 0.07 0.07 ;\n  LAYER met2 ;\n    RECT -0.07 -0.07 0.07 0.07 ;\nEND top_via\nEND LIBRARY",
        );
        let def = ant_def(
            "COMPONENTS 1 ;\n- uA buf + PLACED ( 2000 1000 ) N ;\nEND COMPONENTS\nNETS 1 ;\n- n1 ( uA D ) + USE SIGNAL\n  + ROUTED met2 ( 2500 2800 ) ( 2500 4000 )\n  NEW met2 ( 2500 3500 ) top_via ;\nEND NETS",
        );
        let (db, tech) = ant_db(&lef, &def);
        let report = check(&db, &tech).expect("antenna check");
        let pin = &report.nets[0].pins[0];
        let layers: Vec<AntennaLayer> = pin.layers.iter().map(|r| r.layer).collect();
        assert_eq!(
            layers,
            vec![AntennaLayer::Routing(LayerId(2)), AntennaLayer::Cut(2)],
            "met2 + via_top rows — via_top only reachable via lower adjacency"
        );
        assert!(!pin.layers[1].has_rule, "via_top declares no antenna rule");
        approx(pin.layers[0].par.actual, 0.1064);
    }

    /// tests.md §21–23 census on the committed routed DEFs — printed
    /// for `docs/e7-drc.md`; exact counts pinned as regression.
    #[test]
    fn antenna_census_on_reference_defs() {
        for (design, def_name, expected) in [
            ("gcd", "gcd.routed.def", (0, 2, 0, 2560)),
            ("picorv32", "picorv32.routed.def", (0, 46, 0, 622397)),
        ] {
            let (tech, _interner) = sky130_tech();
            let def = require(design_dir(design).join(def_name));
            let db = parse_def(&def, &tech, None).expect("parse DEF");
            let (_report, census) = check_census(&db, &tech).expect("antenna census");
            eprintln!(
                "{design}: corner_touch_pairs={} edge_touch_pairs={} interior_pin_boxes={} multi_node_iterm_layers={}",
                census.corner_touch_pairs, census.edge_touch_pairs,
                census.interior_pin_boxes, census.multi_node_iterm_layers
            );
            assert_eq!(
                (
                    census.corner_touch_pairs,
                    census.edge_touch_pairs,
                    census.interior_pin_boxes,
                    census.multi_node_iterm_layers,
                ),
                expected,
                "{design} census drifted — re-check the residual surface"
            );
        }
    }
}
