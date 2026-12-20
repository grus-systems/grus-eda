//! Iterative bound2bound (B2B) quadratic initial placement.
//!
//! Per net and per axis the strict min/max boundary pins are marked, and
//! every pin pair involving at least one boundary pin is linked by a
//! quadratic spring whose weight is inversely proportional to the pair's
//! coordinate span. Interior pins are pulled toward the boundary pins
//! rather than the net centroid, so high-fanout nets are not collapsed
//! onto their centroid the way the former star model did. Boundary pins
//! and weights are re-evaluated every round (the RePlAce/ePlace-family
//! method, Cheng et al., TCAD 2019; spring topology per OpenROAD
//! `src/gpl/src/initialPlace.cpp`).

use crate::design_db::DesignDb;
use crate::placement::wirelength::WaWirelengthPrecomp;

/// Maximum bound2bound re-linearization rounds (OpenROAD `initialPlaceMaxIter`).
const B2B_MAX_ROUNDS: usize = 20;
/// Minimum rounds before the residual exit may fire.
const B2B_MIN_ROUNDS: usize = 5;
/// Relative residual `||b - Ax|| / ||b||` below which a round counts as solved.
const B2B_RESIDUAL_TOL: f64 = 1e-5;
/// Inner CG iteration budget per axis per round (OpenROAD `initialPlaceMaxSolverIter`).
const B2B_CG_MAX_ITERS: usize = 100;
/// Tikhonov anchor to the entry positions (all movable cells start at the
/// core center). Kept above a purely numerical epsilon so weakly-connected
/// components stay centered; measured on the six-design suite — jpeg's
/// legalized-HPWL gap vs OpenROAD is bistable in REG (1e-6..2e-3 all pass,
/// 3e-3 and above fail) and 3e-4 gives the best jpeg (+0.54%) while
/// picorv32 stays at +4.46%; 1e-1 collapses placement toward the center.
const B2B_REG: f64 = 3e-4;
/// Span floor in DBU (OpenROAD `initialPlaceMinDiffLength`), converted to microns per design.
const B2B_MIN_DIFF_DBU: f64 = 1500.0;
/// Nets at or above this pin count are skipped (OpenROAD `initialPlaceMaxFanout`).
const B2B_MAX_FANOUT: usize = 200;

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
}

impl Axis {
    #[inline]
    fn offset(self, wl: &WaWirelengthPrecomp, pin: usize) -> f32 {
        match self {
            Axis::X => wl.pin_dx_um[pin],
            Axis::Y => wl.pin_dy_um[pin],
        }
    }
}

/// How one boundary pin enters the per-axis quadratic system.
#[derive(Clone, Copy)]
enum Endpoint {
    /// Movable cell coordinate `x_c` plus this pin offset within the cell.
    Movable { cell: usize, offset: f64 },
    /// Absolute pin coordinate folded into the right-hand side.
    Fixed(f64),
}

/// One assembled per-axis quadratic system for a single B2B round.
struct AxisSystem {
    /// Movable-movable springs `(i, j, w)` appended in net order; the
    /// matvec applies only their off-diagonal terms `av[i] -= w * v[j]`
    /// and `av[j] -= w * v[i]` — the `w` diagonal contribution already
    /// lives in `diag`.
    springs: Vec<(u32, u32, f64)>,
    diag: Vec<f64>,
    b: Vec<f64>,
}

impl AxisSystem {
    fn new(n: usize, num_nets: usize) -> Self {
        Self {
            springs: Vec::with_capacity(num_nets),
            diag: vec![0.0; n],
            b: vec![0.0; n],
        }
    }

    fn clear(&mut self) {
        self.springs.clear();
        self.diag.fill(0.0);
        self.b.fill(0.0);
    }
}

/// CG scratch shared by both axes and all rounds. Non-movable entries of
/// `r`/`z`/`p` are never written and stay zero.
struct CgScratch {
    x: Vec<f64>,
    ax: Vec<f64>,
    r: Vec<f64>,
    z: Vec<f64>,
    p: Vec<f64>,
}

impl CgScratch {
    fn new(n: usize) -> Self {
        Self {
            x: vec![0.0; n],
            ax: vec![0.0; n],
            r: vec![0.0; n],
            z: vec![0.0; n],
            p: vec![0.0; n],
        }
    }
}

/// Absolute pin coordinate on `axis`: cell iterate (movable) or DEF
/// position (non-movable) plus the pin offset; primary I/O pins are
/// absolute already.
#[inline]
fn pin_coord(
    design_db: &DesignDb,
    wl: &WaWirelengthPrecomp,
    axis: Axis,
    u_axis: &[f32],
    pin: usize,
) -> f64 {
    let off = axis.offset(wl, pin) as f64;
    match design_db.pin_cells[pin] {
        Some(cell) => u_axis[cell.0 as usize] as f64 + off,
        None => off,
    }
}

/// Resolves a boundary pin to its quadratic-system endpoint.
#[inline]
fn endpoint(
    design_db: &DesignDb,
    wl: &WaWirelengthPrecomp,
    movable: &[bool],
    axis: Axis,
    u_axis: &[f32],
    pin: usize,
) -> Endpoint {
    let off = axis.offset(wl, pin) as f64;
    match design_db.pin_cells[pin] {
        Some(cell) => {
            let cid = cell.0 as usize;
            if movable[cid] {
                Endpoint::Movable {
                    cell: cid,
                    offset: off,
                }
            } else {
                Endpoint::Fixed(u_axis[cid] as f64 + off)
            }
        }
        None => Endpoint::Fixed(off),
    }
}

/// Per-net scratch reused across nets and rounds to avoid allocation.
struct NetScratch {
    /// Absolute axis coordinate of each pin (movable iterate or fixed position).
    coords: Vec<f64>,
    /// Quadratic-system endpoint of each pin.
    eps: Vec<Endpoint>,
}

/// Folds one boundary-involving spring into `sys`.
fn emit_spring(sys: &mut AxisSystem, a: Endpoint, b: Endpoint, w: f64) {
    match (a, b) {
        (
            Endpoint::Movable {
                cell: i,
                offset: oi,
            },
            Endpoint::Movable {
                cell: j,
                offset: oj,
            },
        ) if i != j => {
            sys.springs.push((i as u32, j as u32, w));
            sys.diag[i] += w;
            sys.diag[j] += w;
            sys.b[i] += w * (oj - oi);
            sys.b[j] += w * (oi - oj);
        }
        (
            Endpoint::Movable {
                cell: i,
                offset: oi,
            },
            Endpoint::Fixed(f),
        ) => {
            sys.diag[i] += w;
            sys.b[i] += w * (f - oi);
        }
        (
            Endpoint::Fixed(f),
            Endpoint::Movable {
                cell: j,
                offset: oj,
            },
        ) => {
            sys.diag[j] += w;
            sys.b[j] += w * (f - oj);
        }
        _ => {}
    }
}

/// Marks the strict min/max boundary pins of every net on `axis` and
/// emits a span-weighted spring for every pin pair involving a boundary
/// pin into `sys`. Nets with `degree >= B2B_MAX_FANOUT` pins are skipped
/// entirely (OpenROAD `initialPlaceMaxFanout` escape).
#[allow(clippy::too_many_arguments)]
fn assemble_axis(
    design_db: &DesignDb,
    wl: &WaWirelengthPrecomp,
    movable: &[bool],
    min_diff_um: f64,
    axis: Axis,
    u_axis: &[f32],
    sys: &mut AxisSystem,
    net: &mut NetScratch,
) {
    for e in 0..design_db.num_nets() {
        let s = design_db.net_pin_offsets[e] as usize;
        let en = design_db.net_pin_offsets[e + 1] as usize;
        let deg = en - s;
        if !(2..B2B_MAX_FANOUT).contains(&deg) {
            continue;
        }
        let net_w = 1.0 / (deg - 1) as f64;

        net.coords.clear();
        net.eps.clear();
        for &p in &design_db.net_pin_ids[s..en] {
            let pid = p.0 as usize;
            net.coords.push(pin_coord(design_db, wl, axis, u_axis, pid));
            net.eps
                .push(endpoint(design_db, wl, movable, axis, u_axis, pid));
        }

        // Strict `<`/`>` keeps the earliest scanned pin on ties.
        let mut min_i = 0usize;
        let mut max_i = 0usize;
        for i in 1..deg {
            if net.coords[i] < net.coords[min_i] {
                min_i = i;
            }
            if net.coords[i] > net.coords[max_i] {
                max_i = i;
            }
        }

        // Every unordered pair with at least one boundary endpoint:
        // all (min, k) — which includes (min, max) — then all
        // (max, k) with k outside {min, max}.
        for k in 0..deg {
            if k == min_i {
                continue;
            }
            let w = net_w / (net.coords[min_i] - net.coords[k]).abs().max(min_diff_um);
            emit_spring(sys, net.eps[min_i], net.eps[k], w);
        }
        if max_i != min_i {
            for k in 0..deg {
                if k == max_i || k == min_i {
                    continue;
                }
                let w = net_w / (net.coords[max_i] - net.coords[k]).abs().max(min_diff_um);
                emit_spring(sys, net.eps[max_i], net.eps[k], w);
            }
        }
    }
}

/// Folds the REG diagonal anchor to the entry positions into `sys`.
fn fold_reg(movable: &[bool], sys: &mut AxisSystem, x0: &[f64]) {
    for c in 0..sys.diag.len() {
        if movable[c] {
            sys.diag[c] += B2B_REG;
            sys.b[c] += B2B_REG * x0[c];
        }
    }
}

/// `av = A v` for the assembled system: off-diagonal spring terms in
/// build order, then the full diagonal (spring stiffness, fixed-pin
/// anchors, and REG) — `diag` is the exact matrix diagonal, which the
/// Jacobi preconditioner relies on.
fn apply_a(sys: &AxisSystem, v: &[f64], av: &mut [f64]) {
    av.fill(0.0);
    for &(i, j, w) in &sys.springs {
        let (i, j) = (i as usize, j as usize);
        av[i] -= w * v[j];
        av[j] -= w * v[i];
    }
    for c in 0..av.len() {
        av[c] += sys.diag[c] * v[c];
    }
}

/// Jacobi-preconditioned CG warm-started at the current `u_axis`; writes
/// the clamped solution back and returns the relative residual
/// `||b - Ax|| / (||b|| + 1e-30)` of this round's system.
#[allow(clippy::too_many_arguments)]
fn solve_axis(
    sys: &AxisSystem,
    movable: &[bool],
    u_axis: &mut [f32],
    sizes: &[f32],
    lo: f32,
    hi: f32,
    scratch: &mut CgScratch,
) -> f64 {
    let n = sys.diag.len();
    for c in 0..n {
        scratch.x[c] = u_axis[c] as f64;
    }
    apply_a(sys, &scratch.x, &mut scratch.ax);
    let mut rz_old = 0.0f64;
    for c in 0..n {
        if movable[c] {
            scratch.r[c] = sys.b[c] - scratch.ax[c];
            scratch.z[c] = scratch.r[c] / sys.diag[c];
            scratch.p[c] = scratch.z[c];
            rz_old += scratch.r[c] * scratch.z[c];
        }
    }
    for _ in 0..B2B_CG_MAX_ITERS {
        if rz_old < 1e-12 {
            break;
        }
        apply_a(sys, &scratch.p, &mut scratch.ax);
        let mut pap = 0.0f64;
        for c in 0..n {
            if movable[c] {
                pap += scratch.p[c] * scratch.ax[c];
            }
        }
        if pap <= 1e-20 {
            break;
        }
        let alpha = rz_old / pap;
        let mut rz_new = 0.0f64;
        for c in 0..n {
            if movable[c] {
                scratch.x[c] += alpha * scratch.p[c];
                scratch.r[c] -= alpha * scratch.ax[c];
                scratch.z[c] = scratch.r[c] / sys.diag[c];
                rz_new += scratch.r[c] * scratch.z[c];
            }
        }
        let beta = rz_new / rz_old;
        for c in 0..n {
            if movable[c] {
                scratch.p[c] = scratch.z[c] + beta * scratch.p[c];
            }
        }
        rz_old = rz_new;
    }

    apply_a(sys, &scratch.x, &mut scratch.ax);
    let mut num = 0.0f64;
    let mut den = 0.0f64;
    for c in 0..n {
        if movable[c] {
            let res = sys.b[c] - scratch.ax[c];
            num += res * res;
            den += sys.b[c] * sys.b[c];
        }
    }
    let rel = num.sqrt() / (den.sqrt() + 1e-30);

    for c in 0..n {
        if movable[c] {
            u_axis[c] = (scratch.x[c] as f32).clamp(lo, hi - sizes[c]);
        }
    }
    rel
}

/// Iterative bound2bound initial placement. `u_x`/`u_y` hold movable
/// cells' current coordinates in microns and non-movable cells' DEF
/// positions; movable entries are updated in place.
#[allow(clippy::too_many_arguments)]
pub(crate) fn b2b_initial_place(
    design_db: &DesignDb,
    wl_precomp: &WaWirelengthPrecomp,
    u_x: &mut [f32],
    u_y: &mut [f32],
    cell_w: &[f32],
    cell_h: &[f32],
    core: (f32, f32, f32, f32),
) {
    let movable = wl_precomp.movable_cell_mask.as_slice();
    if !movable.iter().any(|&m| m) {
        return;
    }
    let n = design_db.num_cells();
    let min_diff_um = B2B_MIN_DIFF_DBU / wl_precomp.dbu_per_um as f64;
    // x0 anchors the REG term to the positions at function entry
    // (core center for every movable cell).
    let x0_x: Vec<f64> = u_x.iter().map(|&v| v as f64).collect();
    let x0_y: Vec<f64> = u_y.iter().map(|&v| v as f64).collect();
    let mut sys_x = AxisSystem::new(n, design_db.num_nets());
    let mut sys_y = AxisSystem::new(n, design_db.num_nets());
    let mut scratch = CgScratch::new(n);
    let mut net = NetScratch {
        coords: Vec::new(),
        eps: Vec::new(),
    };
    for round in 1..=B2B_MAX_ROUNDS {
        sys_x.clear();
        sys_y.clear();
        // Both axes are marked and assembled from the same round-start
        // positions: no write-back happens until both solves finish.
        assemble_axis(
            design_db,
            wl_precomp,
            movable,
            min_diff_um,
            Axis::X,
            u_x,
            &mut sys_x,
            &mut net,
        );
        assemble_axis(
            design_db,
            wl_precomp,
            movable,
            min_diff_um,
            Axis::Y,
            u_y,
            &mut sys_y,
            &mut net,
        );
        fold_reg(movable, &mut sys_x, &x0_x);
        fold_reg(movable, &mut sys_y, &x0_y);

        let rel_x = solve_axis(&sys_x, movable, u_x, cell_w, core.0, core.1, &mut scratch);
        let rel_y = solve_axis(&sys_y, movable, u_y, cell_h, core.2, core.3, &mut scratch);
        let round_err = rel_x.max(rel_y);
        if round >= B2B_MIN_ROUNDS && round_err <= B2B_RESIDUAL_TOL {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_db::{Orient, PlacementStatus};
    use crate::interner::{CellId, MacroId, MacroPinId, NetId, PinDir, PinId, StringInterner};
    use crate::tech_db::{MacroClass, MacroDef, MacroPin, RectDbu, TechDb};

    /// High-fanout fixture: two fixed cells `F_lo`/`F_hi` at x = 0/100 um
    /// anchor one 11-pin net `HF`; nine movable cells sit between them.
    /// Under the star model every movable pin is pulled toward the net
    /// centroid and the interior spread collapses; under B2B the
    /// boundary-involving springs have the seeded positions as a fixed
    /// point (weight ~ 1/distance balances the two fixed extremes), so
    /// interior pins — including the outlier `M_out` — keep their spread.
    ///
    /// Cell/pin indices: 0 = F_lo, 1 = F_hi, 2..=9 = M0..M7, 10 = M_out.
    fn hf_fixture() -> (DesignDb, TechDb, WaWirelengthPrecomp) {
        let mut tech_db = TechDb::new();
        tech_db.dbu_per_micron = 1000;
        tech_db.site_height_dbu = 2000;
        let mut interner = StringInterner::new();

        let m_name = interner.intern("TEST_MACRO");
        let mp_name = interner.intern("A");
        tech_db.macro_pins.push(MacroPin {
            name: mp_name,
            dir: PinDir::Input,
            is_power: false,
            offset_x_dbu: 2000,
            offset_y_dbu: 1000,
            offset_x_frac: false,
            offset_y_frac: false,
            layer: None,
            rects: Vec::new(),
            antenna: Default::default(),
        });
        tech_db.macros.push(MacroDef {
            name: m_name,
            class: MacroClass::Core,
            width_dbu: 4000,
            height_dbu: 2000,
            pin_offset: 0,
            pin_count: 1,
            obs_rects: Vec::new(),
            obs_rects_raw: Vec::new(),
            pin_obs_rects: Vec::new(),
        });
        tech_db.macro_by_name.insert(m_name, MacroId(0));

        let num_cells = 11usize;
        let mut design_db = DesignDb::new();
        design_db.dbu_per_micron = 1000;
        design_db.die_area = RectDbu::new(0, 0, 200000, 200000);
        design_db.design_name = "hf_fixture".to_string();

        for i in 0..num_cells {
            let cname = interner.intern(&format!("c{}", i));
            design_db.cell_names.push(cname);
            design_db.cell_macros.push(MacroId(0));
            design_db.cell_lib_ids.push(None);
            design_db.cell_orient.push(Orient::N);
            // Cells 0/1 are fixed anchors; 2..=10 are movable.
            design_db.cell_status.push(if i < 2 {
                PlacementStatus::Fixed
            } else {
                PlacementStatus::Placed
            });
            design_db.cell_x_dbu.push(if i == 1 { 100_000 } else { 0 });
            design_db.cell_y_dbu.push(0);
            design_db.cell_pin_offsets.push(i as u32);
            design_db.cell_pin_ids.push(PinId(i as u32));

            let pname = interner.intern(&format!("p{}", i));
            design_db.pin_names.push(pname);
            design_db.pin_cells.push(Some(CellId(i as u32)));
            design_db.pin_nets.push(Some(NetId(0)));
            design_db.pin_macro_pins.push(Some(MacroPinId(0)));
            design_db.pin_lib_pins.push(None);
            design_db.pin_dirs.push(PinDir::Input);
            design_db.pin_offset_x_dbu.push(2000);
            design_db.pin_offset_y_dbu.push(1000);
            design_db.pin_io_layer.push(None);
            design_db.pin_io_rects.push(Vec::new());
            design_db.pin_is_driver.push(i == 0);
        }
        design_db.cell_pin_offsets.push(num_cells as u32);

        let nname = interner.intern("HF");
        design_db.net_names.push(nname);
        design_db.net_pin_offsets.push(0);
        // F_lo's pin first so it wins min-coordinate ties (first-wins marking).
        design_db
            .net_pin_ids
            .extend((0..num_cells as u32).map(PinId));
        design_db.net_pin_offsets.push(num_cells as u32);

        let wl = WaWirelengthPrecomp::new(&design_db, &tech_db);
        assert_eq!(
            wl.movable_cell_mask,
            vec![
                false, false, true, true, true, true, true, true, true, true, true
            ]
        );
        (design_db, tech_db, wl)
    }

    #[test]
    fn test_b2b_preserves_high_fanout_boundary_span() {
        let (design_db, _tech_db, wl) = hf_fixture();
        let num_cells = design_db.num_cells();

        // Seeds: fixed cells hold their DEF positions; movable cells get
        // the spread the star model would collapse. All y seeds are equal
        // so the Y axis is degenerate (every pin shares one y coordinate).
        let mut u_x = vec![0.0f32; num_cells];
        let mut u_y = vec![0.0f32; num_cells];
        u_x[1] = 100.0; // F_hi DEF position
        for (k, c) in (2..=9).enumerate() {
            u_x[c] = 10.0 + 10.0 * k as f32; // M0..M7 at 10..80 um
        }
        u_x[10] = 95.0; // M_out: interior outlier below F_hi's pin at 102 um

        let cell_w = vec![4.0f32; num_cells];
        let cell_h = vec![2.0f32; num_cells];
        let core = (0.0f32, 200.0, 0.0, 200.0);

        b2b_initial_place(&design_db, &wl, &mut u_x, &mut u_y, &cell_w, &cell_h, core);

        // Interior spread preserved: M0..M7 seeded 10..80 um apart must
        // not collapse toward the net centroid (the star-model failure
        // mode, measured at ~0.0007 um spread).
        let interior: Vec<f32> = (2..=9).map(|c| u_x[c]).collect();
        let spread = interior.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - interior.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(
            spread >= 60.0,
            "interior spread must stay >= 60 um, got {}",
            spread
        );

        // Boundary span preserved: the net's x span stays pinned by the
        // two fixed anchors (~100 um between F_lo and F_hi pin positions).
        let pin_x = |c: usize| u_x[c] + wl.pin_dx_um[c];
        let net_min = (0..num_cells).map(&pin_x).fold(f32::INFINITY, f32::min);
        let net_max = (0..num_cells).map(&pin_x).fold(f32::NEG_INFINITY, f32::max);
        assert!(
            net_max - net_min >= 95.0,
            "net x-span must stay >= 95 um, got {}",
            net_max - net_min
        );

        // Interior pins are not dragged to the centroid either: M_out was
        // seeded at 95 um and must stay near it (the star model pulls it
        // to the ~52 um centroid).
        assert!(
            u_x[10] > 85.0,
            "M_out must stay near its 95 um seed, got {}",
            u_x[10]
        );

        // Fixed cells are never written.
        assert_eq!(u_x[0], 0.0);
        assert_eq!(u_x[1], 100.0);
        assert!(u_y.iter().all(|&v| v == 0.0));
    }

    /// Degree-2 net `MM` between two movable cells `A`/`B` seeded at
    /// x = 10/90 um: the only boundary pair is movable-movable, so this
    /// exercises the mm spring path that the high-fanout fixture (fixed
    /// anchors only) never reaches. The spring energy `w*(x_a - x_b)^2`
    /// is invariant under the common mode `s = (x_a + x_b)/2`, so the
    /// REG anchor alone fixes `s` at the seed midpoint — a diagonal
    /// double-count would add an unphysical `w*(x_a^2 + x_b^2)` term
    /// pulling `s` toward the die corner instead.
    fn mm_fixture() -> (DesignDb, TechDb, WaWirelengthPrecomp) {
        let mut tech_db = TechDb::new();
        tech_db.dbu_per_micron = 1000;
        tech_db.site_height_dbu = 2000;
        let mut interner = StringInterner::new();

        let m_name = interner.intern("TEST_MACRO");
        let mp_name = interner.intern("A");
        tech_db.macro_pins.push(MacroPin {
            name: mp_name,
            dir: PinDir::Input,
            is_power: false,
            offset_x_dbu: 2000,
            offset_y_dbu: 1000,
            offset_x_frac: false,
            offset_y_frac: false,
            layer: None,
            rects: Vec::new(),
            antenna: Default::default(),
        });
        tech_db.macros.push(MacroDef {
            name: m_name,
            class: MacroClass::Core,
            width_dbu: 4000,
            height_dbu: 2000,
            pin_offset: 0,
            pin_count: 1,
            obs_rects: Vec::new(),
            obs_rects_raw: Vec::new(),
            pin_obs_rects: Vec::new(),
        });
        tech_db.macro_by_name.insert(m_name, MacroId(0));

        let mut design_db = DesignDb::new();
        design_db.dbu_per_micron = 1000;
        design_db.die_area = RectDbu::new(0, 0, 200000, 200000);
        design_db.design_name = "mm_fixture".to_string();

        for i in 0..2usize {
            let cname = interner.intern(&format!("c{}", i));
            design_db.cell_names.push(cname);
            design_db.cell_macros.push(MacroId(0));
            design_db.cell_lib_ids.push(None);
            design_db.cell_orient.push(Orient::N);
            design_db.cell_status.push(PlacementStatus::Placed);
            design_db.cell_x_dbu.push(0);
            design_db.cell_y_dbu.push(0);
            design_db.cell_pin_offsets.push(i as u32);
            design_db.cell_pin_ids.push(PinId(i as u32));

            let pname = interner.intern(&format!("p{}", i));
            design_db.pin_names.push(pname);
            design_db.pin_cells.push(Some(CellId(i as u32)));
            design_db.pin_nets.push(Some(NetId(0)));
            design_db.pin_macro_pins.push(Some(MacroPinId(0)));
            design_db.pin_lib_pins.push(None);
            design_db.pin_dirs.push(PinDir::Input);
            design_db.pin_offset_x_dbu.push(2000);
            design_db.pin_offset_y_dbu.push(1000);
            design_db.pin_io_layer.push(None);
            design_db.pin_io_rects.push(Vec::new());
            design_db.pin_is_driver.push(i == 0);
        }
        design_db.cell_pin_offsets.push(2);

        let nname = interner.intern("MM");
        design_db.net_names.push(nname);
        design_db.net_pin_offsets.push(0);
        design_db.net_pin_ids.extend([PinId(0), PinId(1)]);
        design_db.net_pin_offsets.push(2);

        let wl = WaWirelengthPrecomp::new(&design_db, &tech_db);
        assert_eq!(wl.movable_cell_mask, vec![true, true]);
        (design_db, tech_db, wl)
    }

    #[test]
    fn test_b2b_movable_movable_spring() {
        let (design_db, _tech_db, wl) = mm_fixture();

        // Pin coordinates are cell + 2 um offset: 12 and 92 um, span 80.
        let mut u_x = vec![10.0f32, 90.0];
        let mut u_y = vec![50.0f32, 50.0];
        let cell_w = vec![4.0f32, 4.0];
        let cell_h = vec![2.0f32, 2.0];
        let core = (0.0f32, 200.0, 0.0, 200.0);

        b2b_initial_place(&design_db, &wl, &mut u_x, &mut u_y, &cell_w, &cell_h, core);

        // The mm spring is common-mode blind, so REG alone sets the
        // midpoint at the seed mean (50 um). A double-counted diagonal
        // would drag it toward ~22 um (die-corner anchor).
        let mid = (u_x[0] + u_x[1]) / 2.0;
        assert!(
            (mid - 50.0).abs() < 3.0,
            "common-mode midpoint must stay at the 50 um seed mean, got {}",
            mid
        );

        // The spring still acts: the 80 um separation collapses toward
        // the min_diff floor (weight ~ 1/span grows as the pair closes).
        let sep = u_x[1] - u_x[0];
        assert!(
            sep > 0.0 && sep < 10.0,
            "mm spring must pull the pair together (seed sep 80 um), got {}",
            sep
        );

        // Degenerate Y axis (equal seeds): equal pin offsets keep the
        // mm y-spring a fixed point at 50 um.
        assert!(u_y.iter().all(|&v| (v - 50.0).abs() < 1e-3));
    }
}
