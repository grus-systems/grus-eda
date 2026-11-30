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
use crate::drc::union::{rect_minus, union_area, union_perimeter};
use crate::drc::{DrcLayer, LayerShapes, ShapeRect, ShapeSrc};
use crate::interner::{LayerId, NetId, PinDir, PinId};
use crate::tech_db::{AntennaLayer, AntennaPwl, AntennaRule, RectDbu, TechDb};
use anyhow::Result;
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
fn pwl_factor(pwl: &AntennaPwl, x: f64, default: f64) -> f64 {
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
fn components_of(rects: &[RectDbu]) -> Vec<Vec<RectDbu>> {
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
    crate::drc::union::components(&ls)
        .members
        .iter()
        .map(|m| m.iter().map(|&i| ls.rects[i as usize].rect).collect())
        .collect()
}

/// Runs the antenna check over every routed non-special net.
pub fn check(db: &DesignDb, tech: &TechDb) -> Result<AntennaReport> {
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
                elem_rects[pos] = rect_minus(std::mem::take(&mut elem_rects[pos]), &subs);
            }
        }

        // --- Nodes per element. ---
        let mut nodes: Vec<Vec<Node>> = Vec::with_capacity(e);
        let mut next_id = 0u32;
        for rects in &elem_rects {
            let mut ns = Vec::new();
            for comp in components_of(rects) {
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
            let (Some(lp), Some(up)) = (pos.checked_sub(1), pos.checked_add(1)) else {
                continue;
            };
            // A cut's lower/upper neighbors are the adjacent stack
            // elements; any element's nodes may be probed.
            let mut lower_hits: Vec<Vec<u32>> = vec![Vec::new(); nodes[pos].len()];
            let mut upper_hits: Vec<Vec<u32>> = vec![Vec::new(); nodes[up].len()];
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
                for (ui, unode) in nodes[up].iter().enumerate() {
                    if node
                        .rects
                        .iter()
                        .any(|&a| unode.rects.iter().any(|&b| rects_touch(a, b)))
                    {
                        upper_hits[ui].push(ni as u32);
                    }
                }
            }
            for (ni, hits) in lower_hits.into_iter().enumerate() {
                nodes[pos][ni].low_adj.extend(hits);
            }
            for (ui, hits) in upper_hits.into_iter().enumerate() {
                nodes[up][ui].low_adj.extend(hits);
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
                        Some(acc) => *acc += info,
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
    use crate::readers::def::parse_def;
    use crate::readers::lef::load_tech_db;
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
}
