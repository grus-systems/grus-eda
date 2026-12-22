//! The clock-tree constructor internals, as designed in
//! `kurena/tasks/e5-cts-tree/design/algorithm.md`:
//!
//! - **Topology**: count-equalized median bisection, bottom-up. Each
//!   level partitions its load pins into `ceil(n / max_loads)` spatially
//!   coherent groups, so every sink passes through exactly `tree_depth`
//!   buffers — depth balance by construction, load balance to ±1 pin.
//!   A PD-tree/RSMT backbone was the alternative; it optimizes
//!   wirelength, while equal-depth grouping is what bounds skew.
//! - **Fanout via primitive ops, not `insert_buffer_on_net`**: the
//!   convenience method moves *all* sinks of a net into one new net — a
//!   k-way group split needs `insert_cell` + `create_net` +
//!   `connect_pin` directly (same tested primitives).
//! - **Pin-and-place legalization**: pre-existing `Placed` `Core`/
//!   `CoreTie` cells are temporarily marked `Fixed`, Abacus drops only
//!   the inserted buffers into free sub-row gaps, then `Placed` is
//!   restored — the emitted DEF's non-clock component and net lines
//!   stay byte-identical.

use super::delay::{ClockPinDelays, buffer_shape, clock_pin_delays, sink_cap_rise};
use super::{CtsConfig, CtsReport};
use crate::design_db::{DesignDb, PlacementStatus};
use crate::interner::{CellId, LibPinId, MacroId, MacroPinId, NetId, PinDir, PinId, SymbolId};
use crate::lib_db::LibDb;
use crate::placement::legalize_placement;
use crate::sta::parasitics::{
    PlacementCapModel, PlacementTreeKind, WireRc, estimate_placement_parasitics_kind,
};
use crate::sta::sdc::Sdc;
use crate::tech_db::TechDb;
use crate::timing;
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

/// One design clock anchored on the net its source port sits on.
#[derive(Debug)]
pub(super) struct ClockRoot {
    /// `Clock::name` ("core_clk").
    pub(super) clock_name: String,
    /// Net the source port's pin sits on.
    pub(super) root_net: NetId,
    /// `net_driver(root_net)` — a port pin on committed designs, a cell
    /// pin for an internal/generated clock (accepted as-is).
    pub(super) driver_pin: PinId,
}

/// Resolves every `create_clock` with a source port to a single-driver
/// root net — the same resolution `sta/analysis.rs` performs when
/// seeding the propagated-clock walk. Two clock rows naming the same
/// port deduplicate to one tree. Bails loudly on a missing port, an
/// unconnected port pin, a driverless net, and a multi-driver net —
/// the same refusal `insert_buffer_on_net` makes.
pub(super) fn clock_roots(db: &DesignDb, sdc: &Sdc) -> Result<Vec<ClockRoot>> {
    let mut roots = Vec::new();
    let mut seen: HashSet<NetId> = HashSet::new();
    for clock in &sdc.clocks {
        let Some(port) = clock.port.as_deref() else {
            continue; // virtual I/O clock: no tree to build
        };
        let port_pin = db
            .io_pins
            .iter()
            .copied()
            .find(|&p| db.strings.resolve(db.pin_names[p.0 as usize]) == port)
            .with_context(|| {
                format!(
                    "cts: clock `{}` source `{port}` is not an io port",
                    clock.name
                )
            })?;
        let root_net = db.pin_nets[port_pin.0 as usize].with_context(|| {
            format!(
                "cts: clock `{}` port `{port}` is not connected to a net",
                clock.name
            )
        })?;
        let net_name = db.strings.resolve(db.net_names[root_net.0 as usize]);
        let driver = db.net_driver(root_net).with_context(|| {
            format!(
                "cts: clock `{}` root net `{net_name}` has no driver",
                clock.name
            )
        })?;
        if db
            .net_pins(root_net)
            .iter()
            .filter(|&&p| db.pin_is_driver[p.0 as usize])
            .count()
            > 1
        {
            bail!(
                "cts: clock `{}` root net `{net_name}` has multiple drivers",
                clock.name
            );
        }
        if seen.insert(root_net) {
            roots.push(ClockRoot {
                clock_name: clock.name.clone(),
                root_net,
                driver_pin: driver,
            });
        }
    }
    if roots.is_empty() {
        bail!("cts: no design clock resolved to a port-driven net");
    }
    Ok(roots)
}

/// Splits `loads` into `ceil(n / max_loads)` groups whose sizes differ
/// by at most one pin, each spatially coherent: recursively bisect the
/// set on the longer bbox axis (ties broken by the other axis, then
/// `PinId` — fully deterministic), giving each sub-problem a count of
/// groups proportional to its share of the loads.
fn partition(loads: &[(PinId, (i32, i32))], max_loads: usize) -> Vec<Vec<(PinId, (i32, i32))>> {
    let n = loads.len();
    if n == 0 {
        return Vec::new();
    }
    let g = n.div_ceil(max_loads);
    if g <= 1 {
        return vec![loads.to_vec()];
    }
    let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
    let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
    for &(_, (x, y)) in loads {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let mut sorted = loads.to_vec();
    // Split the bbox's longer axis; ties on the other axis, then PinId.
    if max_x - min_x >= max_y - min_y {
        sorted.sort_by_key(|&(p, (x, y))| (x, y, p.0));
    } else {
        sorted.sort_by_key(|&(p, (x, y))| (y, x, p.0));
    }
    let g_lo = g / 2;
    // Proportional split: the left sub-problem takes `g_lo` of the `g`
    // groups, so it receives `floor(n * g_lo / g)` loads — that is what
    // keeps every leaf group within one pin of `n / g`.
    let n_lo = n * g_lo / g;
    let mut out = partition(&sorted[..n_lo], max_loads);
    out.extend(partition(&sorted[n_lo..], max_loads));
    out
}

/// Mean per-branch Elmore delay (ns) of the wire segment one group
/// would drive — `pick_buffer`'s wire-severity term. `members` carries
/// `(x_dbu, y_dbu, pin cap pF)` per member; the centroid uses the
/// identical `(Σ as i64 / n as i64) as i32` expression `run_cts` seeds
/// buffers at, so severity is measured about the position the buffer
/// will occupy. Branch `i` sees wire resistance `r′·d_i` charging its
/// own distributed cap `c′·d_i` (half-effective at the far end) plus
/// the member's pin cap — the standard uniform-RC Elmore term; the
/// mean (not max) is the typical per-load delay because `partition`
/// groups are spatially coherent. Units: `kΩ/µm · µm · pF = ns`.
pub(super) fn group_wire_tau_ns(
    members: &[(i32, i32, f32)],
    rc: WireRc,
    dbu_per_micron: i32,
) -> f32 {
    let n = members.len();
    if n == 0 {
        return 0.0;
    }
    let cx = (members.iter().map(|m| m.0 as i64).sum::<i64>() / n as i64) as i32;
    let cy = (members.iter().map(|m| m.1 as i64).sum::<i64>() / n as i64) as i32;
    let dbu = dbu_per_micron.max(1) as f32;
    members
        .iter()
        .map(|&(x, y, c_pf)| {
            let d_um = ((cx - x).abs() + (cy - y).abs()) as f32 / dbu;
            rc.r_kohm_per_um * d_um * (rc.c_pf_per_um * d_um * 0.5 + c_pf)
        })
        .sum::<f32>()
        / n as f32
}

/// Mean-branch Elmore severity (ns) above which `root_buf` joins the
/// trunk-level candidate ladder — 0.15 ps, calibrated on the
/// construction-time severity histograms of the committed designs
/// (docs/results/2026-12.md, cts-drive-strength): every genuine trunk
/// group on the committed designs clears it (jpeg levels 1–3 at
/// 0.245–7.5 ps, picorv32 levels 1–2 at 0.288–1.46 ps) while wire RC
/// is still small enough that weaker drive would pass segment
/// resistance into arrival variance.
const TRUNK_UPGRADE_TAU_NS: f32 = 0.00015;

/// Leaf-level floor (ns) — 0.01 ps. Leaf segments drive sink pins
/// directly over ~10–30 µm edges whose delay is driver-R·C_load
/// dominated: wire resistance is negligible at that scale, so strong
/// drive is justified whenever the segment carries a real wire load.
/// The floor is deliberately minimal — it admits every leaf group on
/// the committed designs (jpeg min 0.018 ps, picorv32 0.021 ps, gcd
/// 0.031 ps) while still excluding degenerate zero-wire groups; the
/// wire-severity discrimination lives at trunk level where wire
/// resistance is comparable to driver resistance. Mixed leaf
/// strengths measurably hurt: at a mid-range threshold the
/// clkbuf_16/clkbuf_8 split on one level raised within-level
/// imbalance enough for the level-repair pass to over-insert dummies
/// (jpeg variance probe, cts-drive-strength).
const LEAF_UPGRADE_TAU_NS: f32 = 0.00001;

/// Picks the tree buffer for one group. Capacitance coverage is
/// unchanged: sink pin `cap_nom`s plus `c_pf_per_um` of the sizing
/// layer over the group's bbox half perimeter must fit the candidate's
/// output-pin Liberty `max_cap`. When the group's mean branch wire
/// delay (`group_wire_tau_ns`) exceeds `upgrade_tau_ns`, `root_buf`
/// joins the candidate ladder at the strong end so a long segment
/// gets `clkbuf_16`-class drive instead of passing wire RC into
/// arrival-time variance; otherwise the ladder is `buf_list` alone
/// (strongest → weakest). First covering candidate wins; the fallback
/// is the strongest *admitted* entry. An unmapped sink contributes 0
/// capacitance (still counted in `sinks`). Returns the resolved
/// `MacroId` — every candidate name is pre-validated by `run_cts`
/// before any group is sized.
#[allow(clippy::too_many_arguments)]
pub(super) fn pick_buffer(
    group: &[(PinId, (i32, i32))],
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    buf_list: &[String],
    root_buf: &str,
    rc: WireRc,
    upgrade_tau_ns: f32,
) -> MacroId {
    let mut c_est = 0.0f32;
    let mut members = Vec::with_capacity(group.len());
    let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
    let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
    for &(p, (x, y)) in group {
        let cap_pf = db.pin_lib_pins[p.0 as usize]
            .map(|lp| lib.pins[lp.0 as usize].cap_nom)
            .unwrap_or(0.0);
        c_est += cap_pf;
        members.push((x, y, cap_pf));
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    let half_perim_um =
        ((max_x - min_x) + (max_y - min_y)) as f32 / tech.dbu_per_micron.max(1) as f32;
    c_est += rc.c_pf_per_um * half_perim_um;

    let tau_wire_ns = group_wire_tau_ns(&members, rc, tech.dbu_per_micron);

    // Candidate ladder: `root_buf` admitted at the strong end only when
    // wire severity clears the threshold. Dedup by name, first
    // occurrence wins, so a config repeating `root_buf` inside
    // `buf_list` cannot double-evaluate or reorder.
    let mut names: Vec<&str> = Vec::with_capacity(buf_list.len() + 1);
    if tau_wire_ns > upgrade_tau_ns {
        names.push(root_buf);
    }
    for name in buf_list {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }
    let max_cap = |name: &str| {
        lib.strings
            .get(name)
            .and_then(|s| lib.cell_by_name.get(&s))
            .and_then(|&lcid| {
                lib.cell_pins(&lib.cells[lcid.0 as usize])
                    .iter()
                    .find(|p| p.dir == PinDir::Output)
                    .and_then(|p| p.max_cap)
            })
    };
    let picked = names
        .iter()
        .copied()
        .find(|&name| max_cap(name).is_some_and(|mc| mc >= c_est))
        .unwrap_or(names[0]);
    let sym = tech
        .strings
        .get(picked)
        .unwrap_or_else(|| panic!("cts: buffer macro `{picked}` not in the tech DB"));
    *tech
        .macro_by_name
        .get(&sym)
        .unwrap_or_else(|| panic!("cts: buffer macro `{picked}` not in the tech DB"))
}

/// The buffer cell's single non-power `Input` and `Output` pins —
/// `(in, out)`. The `is_power` guard is load-bearing: `clkbuf_*` power
/// pins are `DIRECTION INOUT` in LEF and would pass a direction-only
/// filter. `run_cts` validates the exactly-one-of-each shape for every
/// configured macro before mutating, so `expect` cannot fire here.
fn buffer_signal_pins(db: &DesignDb, cell: CellId, tech: &TechDb) -> (PinId, PinId) {
    let (mut input, mut output) = (None, None);
    for &p in db.cell_pins(cell) {
        let mp = db.pin_macro_pins[p.0 as usize].expect("inserted pin has a MacroPin");
        let mpin = &tech.macro_pins[mp.0 as usize];
        if mpin.is_power {
            continue;
        }
        match mpin.dir {
            PinDir::Input => input = Some(p),
            PinDir::Output => output = Some(p),
            _ => {}
        }
    }
    (
        input.expect("buffer macro has no signal input pin"),
        output.expect("buffer macro has no signal output pin"),
    )
}

/// Legalizes only the inserted cells: every pre-existing movable
/// (`Placed`/`Unplaced`) `Core`/`CoreTie` cell is temporarily `Fixed`
/// so Abacus treats it as a row obstacle and drops the new buffers
/// into free sub-row gaps near their seeds. Original statuses are
/// restored afterwards — even on failure — keeping every pre-existing
/// component line byte-identical in the emitted DEF.
/// `legalize_placement` self-verifies its output, but under the pinned
/// statuses; `run_cts` re-verifies after the restore.
fn legalize_inserted_only(
    db: &mut DesignDb,
    tech: &TechDb,
    inserted: &HashSet<CellId>,
) -> Result<()> {
    let mut pinned = Vec::new();
    for c in 0..db.num_cells() {
        let status = db.cell_status[c];
        if inserted.contains(&CellId(c as u32))
            || !matches!(status, PlacementStatus::Placed | PlacementStatus::Unplaced)
        {
            continue;
        }
        // Pin regardless of macro class: `Fixed`/`Cover` are the only
        // statuses Abacus buckets as row obstacles, so a `Placed`
        // welltap or spacer left as-is would be neither movable nor
        // obstacle — a cell a buffer could silently overlap.
        db.cell_status[c] = PlacementStatus::Fixed;
        pinned.push((CellId(c as u32), status));
    }
    let dbu = db.dbu_per_micron.max(1) as f32;
    let gp_x: Vec<f32> = db.cell_x_dbu.iter().map(|&x| x as f32 / dbu).collect();
    let gp_y: Vec<f32> = db.cell_y_dbu.iter().map(|&y| y as f32 / dbu).collect();
    let result = legalize_placement(db, tech, &gp_x, &gp_y);
    for &(c, status) in &pinned {
        db.cell_status[c.0 as usize] = status;
    }
    result.map(|_| ())
}

/// Per-net HPWL from member-pin positions — the same arithmetic as
/// `compute_hpwl_dbu`, restricted to one net.
pub(super) fn net_hpwl_dbu(db: &DesignDb, tech: &TechDb, net: NetId) -> i64 {
    let pins = db.net_pins(net);
    if pins.len() <= 1 {
        return 0;
    }
    let (mut min_x, mut max_x) = (i32::MAX, i32::MIN);
    let (mut min_y, mut max_y) = (i32::MAX, i32::MIN);
    for &p in pins {
        let (px, py) = db.pin_pos_dbu(p, tech);
        min_x = min_x.min(px);
        max_x = max_x.max(px);
        min_y = min_y.min(py);
        max_y = max_y.max(py);
    }
    (max_x - min_x) as i64 + (max_y - min_y) as i64
}

// ---------------------------------------------------------------------------
// Post-build latency balancing (`kurena/tasks/cts-pin-balance`)
// ---------------------------------------------------------------------------

/// Pass bound: each pass costs one parasitics rebuild + one delay walk.
const BALANCE_MAX_PASSES: usize = 6;
/// Below this spread the tree is already tight enough that balancing
/// cannot pay for its parasitics rebuilds (gcd's ~2 ps exits here).
const BALANCE_SKIP_NS: f32 = 0.010;
/// Early-exit target — well inside the criterion's 25 ps floor.
const BALANCE_TARGET_NS: f32 = 0.025;
/// Median±this band separates fast/slow sinks for both operators.
const BALANCE_OUTLIER_NS: f32 = 0.005;
/// Buffer retargets applied per pass (bounds interaction; measured next pass).
const BALANCE_RESIZE_PER_PASS: usize = 3;

/// One root's measured clock-pin delays plus the derived sink set.
struct RootMeasure {
    delays: ClockPinDelays,
    /// Sink `PinId`s (sorted) — non-driver reached pins whose cell is
    /// not CTS-inserted; stable under reparent/dummy/resize.
    sinks: Vec<PinId>,
    spread: f32,
    min_arrival: f32,
    median_arrival: f32,
}

/// Buffer-retarget plan for one pass.
#[derive(Default)]
struct BalancePlan {
    /// `(cell, stronger macro)` retargets, benefit-sorted.
    resizes: Vec<(CellId, MacroId)>,
}

/// Non-driver pin reached by the walk whose cell is not CTS-inserted —
/// the clock sinks the spread is measured over. `driver_pins` excludes
/// the propagated-clock port seeds (input ports are not `pin_is_driver`).
fn is_clock_sink(
    db: &DesignDb,
    inserted: &HashSet<CellId>,
    driver_pins: &HashSet<PinId>,
    p: PinId,
) -> bool {
    !db.pin_is_driver[p.0 as usize]
        && !driver_pins.contains(&p)
        && db
            .pin_cells[p.0 as usize]
            .is_none_or(|c| !inserted.contains(&c))
}

/// `(min, median)` of sink arrivals plus the spread — `median` is the
/// lower-middle order statistic (deterministic on ties).
fn arrival_stats(measure: &RootMeasure) -> (f32, f32, f32) {
    let mut a: Vec<f32> = measure
        .sinks
        .iter()
        .map(|&p| measure.delays.per_pin[&p].arrival_ns)
        .collect();
    a.sort_by(f32::total_cmp);
    let spread = a[a.len() - 1] - a[0];
    (a[0], a[a.len() / 2], spread)
}

/// Per-trial measurement context for [`measure_root`]: sizing RC, the
/// placement-parasitics tree constructor, and the optional call
/// counter. `Copy` so balance/repair hand it to every trial; bundles
/// what would otherwise push the signatures past clippy's
/// `too_many_arguments`.
#[derive(Clone, Copy)]
pub(super) struct MeasureCtx<'a> {
    rc: WireRc,
    tree: PlacementTreeKind,
    probe: Option<&'a AtomicUsize>,
}

fn measure_root(
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    root: &ClockRoot,
    inserted: &HashSet<CellId>,
    ctx: MeasureCtx<'_>,
) -> Result<RootMeasure> {
    // CTS always prices under CALIBRATED: the placement-tree-accuracy
    // probe measures runtime, which the tree — not (α, κ) — determines.
    // The phase scope attributes the per-trial estimator cost under
    // `GRUS_PHASE_TIMING` (docs/results/2026-12.md).
    let parasitics = {
        let _p = timing::phase("cts.measure_root.parasitics");
        estimate_placement_parasitics_kind(
            db,
            tech,
            ctx.rc,
            ctx.tree,
            PlacementCapModel::CALIBRATED,
        )
    };
    if let Some(p) = ctx.probe {
        p.fetch_add(1, Ordering::Relaxed);
    }
    let delays = clock_pin_delays(
        db,
        tech,
        lib,
        sdc,
        &parasitics,
        std::slice::from_ref(root),
        &|_| 1.0,
    )?;
    let driver_pins: HashSet<PinId> = [root.driver_pin].into_iter().collect();
    let mut sinks: Vec<PinId> = delays
        .per_pin
        .keys()
        .copied()
        .filter(|&p| is_clock_sink(db, inserted, &driver_pins, p))
        .collect();
    sinks.sort_by_key(|p| p.0);
    let mut measure = RootMeasure {
        delays,
        sinks,
        spread: 0.0,
        min_arrival: 0.0,
        median_arrival: 0.0,
    };
    // A root whose tree built no sinks (or whose walk reached none)
    // has no spread to balance — leave the zeroed stats.
    if measure.sinks.is_empty() {
        return Ok(measure);
    }
    let (lo, med, spread) = arrival_stats(&measure);
    measure.min_arrival = lo;
    measure.median_arrival = med;
    measure.spread = spread;
    Ok(measure)
}

/// A cell is a dummy load when it is buffer-shaped *ignoring* output
/// connectivity — one non-power input and one non-power output — and
/// its output pin is unconnected or drives a net with at most one pin
/// (the reference census's `outfan <= 1` rule).
pub(super) fn is_dummy_cell(db: &DesignDb, tech: &TechDb, cell: CellId) -> bool {
    let (mut ins, mut outs) = (0usize, 0usize);
    let mut out_pin = None;
    for &p in db.cell_pins(cell) {
        let Some(mp) = db.pin_macro_pins[p.0 as usize] else {
            continue;
        };
        let mpin = &tech.macro_pins[mp.0 as usize];
        if mpin.is_power {
            continue;
        }
        match mpin.dir {
            PinDir::Input => ins += 1,
            PinDir::Output => {
                outs += 1;
                out_pin = Some(p);
            }
            _ => {}
        }
    }
    if ins != 1 || outs != 1 {
        return false;
    }
    match out_pin.and_then(|o| db.pin_nets[o.0 as usize]) {
        None => true,
        Some(n) => db.net_pins(n).len() <= 1,
    }
}

/// Retargets `cell` to `macro_id` in place: every pin keeps its net
/// and name but takes the new macro's pin geometry/lib ids. Requires
/// the pin name sets to match exactly — the `clkbuf_*` family shares
/// one LEF template, so a mismatch means the operator is impossible
/// for that pair (caller skips, never guesses).
fn retarget_cell_macro(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    cell: CellId,
    macro_id: MacroId,
) -> Result<()> {
    let mac = &tech.macros[macro_id.0 as usize];
    let macro_name = tech.strings.resolve(mac.name);
    let lib_cell_id = lib
        .strings
        .get(macro_name)
        .and_then(|s| lib.cell_by_name.get(&s).copied());
    // (MacroPinId, offset_x, offset_y, dir, pin name SymbolId)
    let mut pin_map: BTreeMap<String, (u32, i32, i32, PinDir, SymbolId)> = BTreeMap::new();
    for (i, mpin) in tech.macro_pins(mac).iter().enumerate() {
        pin_map.insert(
            tech.strings.resolve(mpin.name).to_string(),
            (
                mac.pin_offset + i as u32,
                mpin.offset_x_dbu,
                mpin.offset_y_dbu,
                mpin.dir,
                mpin.name,
            ),
        );
    }
    let pins: Vec<PinId> = db.cell_pins(cell).to_vec();
    // Resolve every pin before mutating anything — a mid-loop bail must
    // not leave the cell half-retargeted.
    if pins.len() != pin_map.len() {
        bail!(
            "cts balance: macro `{macro_name}` has {} pins, cell has {} — retarget impossible",
            pin_map.len(),
            pins.len()
        );
    }
    let mut resolved = Vec::with_capacity(pins.len());
    for q in pins {
        let qi = q.0 as usize;
        let name = db.strings.resolve(db.pin_names[qi]).to_string();
        let Some(&(mpin_idx, ox, oy, dir, sym)) = pin_map.get(&name) else {
            bail!("cts balance: macro `{macro_name}` lacks pin `{name}`");
        };
        let lib_pin = lib_cell_id.and_then(|lcid| {
            let lcell = &lib.cells[lcid.0 as usize];
            lib.cell_pins(lcell)
                .iter()
                .position(|lp| lib.strings.resolve(lp.name) == name)
                .map(|idx| LibPinId((lcell.pin_offset as usize + idx) as u16))
        });
        resolved.push((qi, mpin_idx, ox, oy, dir, sym, lib_pin));
    }
    for (qi, mpin_idx, ox, oy, dir, sym, lib_pin) in resolved {
        db.pin_names[qi] = sym;
        db.pin_dirs[qi] = dir;
        db.pin_macro_pins[qi] = Some(MacroPinId(mpin_idx));
        db.pin_lib_pins[qi] = lib_pin;
        db.pin_offset_x_dbu[qi] = ox;
        db.pin_offset_y_dbu[qi] = oy;
        db.pin_is_driver[qi] = dir == PinDir::Output;
    }
    let ci = cell.0 as usize;
    db.cell_macros[ci] = macro_id;
    db.cell_lib_ids[ci] = lib_cell_id;
    Ok(())
}

/// Plan-time mirror of `retarget_cell_macro`'s pin-name-set precondition:
/// an incompatible `(cell, macro)` pair is skipped here so the apply
/// loop cannot bail mid-plan.
fn retarget_compatible(db: &DesignDb, tech: &TechDb, cell: CellId, macro_id: MacroId) -> bool {
    let mac = &tech.macros[macro_id.0 as usize];
    // `retarget_cell_macro` keys on a name→pin map, so duplicate macro
    // pin names would collapse it — require distinct names too.
    let names: HashSet<String> = tech
        .macro_pins(mac)
        .iter()
        .map(|m| tech.strings.resolve(m.name).to_string())
        .collect();
    let pins = db.cell_pins(cell);
    names.len() == tech.macro_pins(mac).len()
        && pins.len() == names.len()
        && pins.iter().all(|&p| {
            names.contains(db.strings.resolve(db.pin_names[p.0 as usize]))
        })
}

/// Per-buffer subtree stats accumulated bottom-up: real-sink count,
/// slow-sink count (arrival above `median + OUTLIER`), min/max sink
/// arrival beneath the buffer. Interior nets contribute only through
/// children because buffer inputs and dummy loads are CTS-inserted.
#[derive(Clone, Copy, Default)]
struct SubtreeStats {
    sinks: usize,
    slow: usize,
    min_arrival: f32,
    max_arrival: f32,
}

/// Builds this pass's plan on `db`'s current (pre-apply) state.
fn plan_balance(
    db: &DesignDb,
    tech: &TechDb,
    measure: &RootMeasure,
    inserted: &HashSet<CellId>,
    strength: &[(String, MacroId)],
) -> BalancePlan {
    let mut plan = BalancePlan::default();
    let slow_line = measure.median_arrival + BALANCE_OUTLIER_NS;
    // The measured sink set is the membership test — it already encodes
    // non-driver + off-inserted-cell + walk-reached, so net members that
    // fail any of those (unreached pins included) cannot panic the walk.
    let sink_set: HashSet<PinId> = measure.sinks.iter().copied().collect();

    // --- Buffer subtree stats -------------------------------------------
    // buffer cells: inserted + buffer_shape (output drives a net).
    let mut infos: BTreeMap<CellId, (PinId, PinId, NetId, f32)> = BTreeMap::new();
    for c in 0..db.num_cells() {
        let cell = CellId(c as u32);
        if !inserted.contains(&cell) {
            continue;
        }
        let Some((inp, out)) = buffer_shape(db, tech, cell) else {
            continue;
        };
        let Some(&net) = db.pin_nets[out.0 as usize].as_ref() else {
            continue;
        };
        let (Some(&xa), Some(&aa)) = (
            measure.delays.per_pin.get(&out),
            measure.delays.per_pin.get(&inp),
        ) else {
            continue;
        };
        infos.insert(cell, (inp, out, net, xa.cell_ns - aa.cell_ns));
    }
    // parent/child links: a buffer's input pin sits on its parent's
    // output net; the parent buffer is that net's driver cell.
    let mut children: BTreeMap<CellId, Vec<CellId>> = BTreeMap::new();
    for (&cell, &(inp, _, _, _)) in &infos {
        let Some(n) = db.pin_nets[inp.0 as usize] else { continue };
        let Some(drv) = db.net_driver(n) else { continue };
        let Some(dcell) = db.pin_cells[drv.0 as usize] else {
            continue; // root buffer: parent is the port
        };
        if infos.contains_key(&dcell) {
            children.entry(dcell).or_default().push(cell);
        }
    }
    // Post-order accumulation: sort by output arrival ascending gives
    // parents before children (arrival is strictly monotone downstream).
    let mut order: Vec<CellId> = infos.keys().copied().collect();
    order.sort_by(|&a, &b| {
        let ka = measure.delays.per_pin[&infos[&a].1].arrival_ns;
        let kb = measure.delays.per_pin[&infos[&b].1].arrival_ns;
        ka.total_cmp(&kb).then(a.0.cmp(&b.0))
    });
    let mut stats: BTreeMap<CellId, SubtreeStats> = BTreeMap::new();
    for &cell in order.iter().rev() {
        let (_, _, net, _) = infos[&cell];
        let mut st = SubtreeStats {
            min_arrival: f32::INFINITY,
            max_arrival: f32::NEG_INFINITY,
            ..Default::default()
        };
        for &m in db.net_pins(net) {
            if !sink_set.contains(&m) {
                continue;
            }
            let a = measure.delays.per_pin[&m].arrival_ns;
            st.sinks += 1;
            if a > slow_line {
                st.slow += 1;
            }
            st.min_arrival = st.min_arrival.min(a);
            st.max_arrival = st.max_arrival.max(a);
        }
        if let Some(ch) = children.get(&cell) {
            for &k in ch {
                let s = stats[&k];
                st.sinks += s.sinks;
                st.slow += s.slow;
                st.min_arrival = st.min_arrival.min(s.min_arrival);
                st.max_arrival = st.max_arrival.max(s.max_arrival);
            }
        }
        stats.insert(cell, st);
    }

    // --- Resize candidates ----------------------------------------------
    // Upsize only subtrees that contain slow sinks. A subtree touching
    // the global min is skipped — speeding it up can only deepen the
    // fast tail; every other mispredicted retarget is bounded by the
    // per-pass adopt check, not by a local guard.
    let mut cands: Vec<(f32, CellId, MacroId)> = Vec::new();
    for (&cell, &(_, _, _, arc)) in &infos {
        let st = stats[&cell];
        if st.slow == 0
            || st.min_arrival == f32::INFINITY
            || st.min_arrival <= measure.min_arrival + BALANCE_OUTLIER_NS
        {
            continue;
        }
        let cur_name = tech.strings.resolve(
            tech.macros[db.cell_macros[cell.0 as usize].0 as usize].name,
        );
        let Some(pos) = strength.iter().position(|(n, _)| n == cur_name) else {
            continue;
        };
        if pos == 0 {
            continue; // already strongest
        }
        let target = strength[pos - 1].1;
        if !retarget_compatible(db, tech, cell, target) {
            continue; // pin layouts differ — retarget impossible for this pair
        }
        cands.push((arc * st.slow as f32, cell, target));
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.0.cmp(&b.1.0)));
    plan.resizes = cands
        .into_iter()
        .take(BALANCE_RESIZE_PER_PASS)
        .map(|(_, c, m)| (c, m))
        .collect();

    plan
}

/// Post-build latency balancing per `design/balancing.md`: measure the
/// propagated-clock delay breakdown, retarget the strongest-benefit
/// buffers one strength step per pass, and adopt the best spread
/// measured. The diagnosis indicted the buffer-delay term only —
/// dummy insert and sink reparent measured ~0 contribution on
/// picorv32, so they are not implemented. No-op when the tree is
/// already tight.
pub(super) fn balance_clock_trees(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    cfg: &CtsConfig,
    inserted: &HashSet<CellId>,
    ctx: MeasureCtx<'_>,
) -> Result<()> {
    let roots = clock_roots(db, sdc)?;
    // Strength order: root_buf strongest, then buf_list order.
    let mut strength: Vec<(String, MacroId)> = Vec::new();
    for name in std::iter::once(&cfg.root_buf).chain(cfg.buf_list.iter()) {
        let sym = tech
            .strings
            .get(name)
            .with_context(|| format!("cts balance: macro `{name}` not in tech DB"))?;
        let &mid = tech
            .macro_by_name
            .get(&sym)
            .with_context(|| format!("cts balance: macro `{name}` not in tech DB"))?;
        strength.push((name.clone(), mid));
    }

    for root in &roots {
        // Cell-driven roots (internally generated clocks) have no port
        // seed for the delay replay — `clock_pin_delays` refuses them,
        // so leave their trees untouched.
        if db.pin_cells[root.driver_pin.0 as usize].is_some() {
            continue;
        }
        // Adopt-if-better makes every per-root failure a skip, never a
        // run_cts error: an input that built a legal tree (e.g. an
        // inverting buffer the RISE-only replay cannot follow) keeps
        // its unbalanced tree.
        let Ok(mut measure) = measure_root(db, tech, lib, sdc, root, inserted, ctx) else {
            continue;
        };
        if measure.sinks.len() < 2 || measure.spread <= BALANCE_SKIP_NS {
            continue;
        }
        let initial_spread = measure.spread;
        let mut best_db = db.clone();
        let mut best_spread = measure.spread;
        let mut trial = db.clone();

        for _pass in 0..BALANCE_MAX_PASSES {
            let plan = plan_balance(&trial, tech, &measure, inserted, &strength);
            if plan.resizes.is_empty() {
                break;
            }
            // A retarget failure abandons this pass's trial state; the
            // best spread measured so far is still adoptable.
            if plan
                .resizes
                .iter()
                .any(|&(cell, mid)| retarget_cell_macro(&mut trial, tech, lib, cell, mid).is_err())
            {
                break;
            }
            if legalize_inserted_only(&mut trial, tech, inserted).is_err() {
                break;
            }
            let Ok(m) = measure_root(&trial, tech, lib, sdc, root, inserted, ctx) else {
                break;
            };
            measure = m;
            if measure.spread < best_spread {
                best_spread = measure.spread;
                best_db = trial.clone();
            }
            if measure.spread <= BALANCE_TARGET_NS {
                break;
            }
        }
        if best_spread < initial_spread {
            *db = best_db;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Post-build level repair (`kurena/tasks/e5-cts-level-repair`)
// ---------------------------------------------------------------------------

/// Pass bound — same shape as §2.8: each pass costs one parasitics
/// rebuild + one delay walk + ≤ `MAX_DUMMIES_PER_PASS` inserts.
const REPAIR_MAX_PASSES: usize = 6;
/// Below this spread the tree is already tight; the level repair's
/// dummy loads are only worth their DEF growth when imbalance is real
/// (gcd's ~2 ps exits here).
const REPAIR_SKIP_NS: f32 = 0.015;
/// Adopt guard: a trial's spread may exceed the post-§2.8 baseline by
/// at most this much — criterion 1 is protected by construction.
pub(super) const SPREAD_GUARD_NS: f32 = 0.005;
/// Below this deficit (pF) no candidate is useful — filters float noise.
pub(super) const DUMMY_MIN_DEFICIT_PF: f32 = 0.0005;
/// A candidate may overshoot the remaining deficit by at most this
/// much (pF); beyond it the pick is left as residual.
pub(super) const DUMMY_OVERSHOOT_PF: f32 = 0.001;
/// Dummy inserts allowed on one buffer's output net per pass.
pub(super) const MAX_DUMMIES_PER_NET_PER_PASS: usize = 3;
/// Dummy inserts allowed per pass across the whole design.
pub(super) const MAX_DUMMIES_PER_PASS: usize = 64;

/// A resolved dummy candidate: macro id plus its input pin's
/// Liberty `cap_rise` (pF) — the load one dummy adds to its net.
pub(super) struct DummyCand {
    pub(super) macro_id: MacroId,
    pub(super) cap_pf: f32,
}

/// `outputCap(buffer)`: the Σ of input-pin caps over the non-driver
/// members of the net `out_pin` drives — pin caps only, wire caps
/// excluded (upstream `// TODO` parity, named limitation). Dummy
/// inputs already on the net count automatically → self-limiting
/// across passes.
pub(super) fn buffer_output_cap(db: &DesignDb, lib: &LibDb, sdc: &Sdc, out_pin: PinId) -> f32 {
    let Some(net) = db.pin_nets[out_pin.0 as usize] else {
        return 0.0;
    };
    db.net_pins(net)
        .iter()
        .filter(|&&m| !db.pin_is_driver[m.0 as usize])
        .map(|&m| sink_cap_rise(db, lib, sdc, m, &|_| 1.0f32))
        .sum()
}

/// One planned dummy insert: the deficient buffer (position seed and
/// census anchor), the macro, and the net its input joins — the
/// buffer's own output net.
pub(super) struct DummyInsert {
    pub(super) buffer: CellId,
    pub(super) macro_id: MacroId,
    pub(super) net: NetId,
}

/// Plans this pass's dummy inserts on `db`'s current state — the
/// TritonCTS `writeDummyLoadsToDb` semantics re-implemented: sibling
/// buffers (inputs sharing one parent net) equalize `outputCap` at the
/// group max by hanging a dummy sized `ideal − outputCap` on each
/// deficient buffer's own output net. Returns `(buffer, macro)` pairs
/// ranked by deficit desc then `CellId`, capped at
/// `MAX_DUMMIES_PER_PASS`.
///
/// `scope_nets` must be the repaired root's tree nets (`delays.nets`
/// of that root's `measure_root`) — planning outside the scope would
/// let one root's adopt commit another root's mutations.
pub(super) fn plan_dummies(
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    scope_nets: &BTreeSet<NetId>,
    inserted: &HashSet<CellId>,
    candidates: &[DummyCand],
) -> Vec<DummyInsert> {
    // (input pin, output pin, output cap) per buffer-shaped inserted
    // cell. Dummies fail `buffer_shape` (unconnected output) and
    // pre-CTS cells fail `inserted` — both excluded by construction.
    let mut infos: BTreeMap<CellId, (PinId, PinId, f32)> = BTreeMap::new();
    for c in 0..db.num_cells() {
        let cell = CellId(c as u32);
        if !inserted.contains(&cell) {
            continue;
        }
        let Some((inp, out)) = buffer_shape(db, tech, cell) else {
            continue;
        };
        infos.insert(cell, (inp, out, buffer_output_cap(db, lib, sdc, out)));
    }
    // Sibling groups: buffers whose input pins share one parent net.
    // The root buffer's input sits alone on the port-driven root net →
    // group of 1 → never deficient (upstream parity). Only buffers
    // whose input net is in `scope_nets` are considered — sibling
    // groups cannot span roots (nets belong to one tree), so this is
    // the repaired root's tree and nothing else.
    let mut groups: BTreeMap<NetId, Vec<CellId>> = BTreeMap::new();
    for (&cell, &(inp, _, _)) in &infos {
        if let Some(n) = db.pin_nets[inp.0 as usize]
            && scope_nets.contains(&n)
        {
            groups.entry(n).or_default().push(cell);
        }
    }
    // (deficit, buffer CellId, pick seq, insert) — flattened then
    // ranked; per-net picks are generated in candidate-greedy order.
    let mut ranked: Vec<(f32, CellId, usize, DummyInsert)> = Vec::new();
    for members in groups.values() {
        if members.len() < 2 {
            continue;
        }
        let ideal = members
            .iter()
            .map(|c| infos[c].2)
            .fold(0.0f32, f32::max);
        for &cell in members {
            let (_, out, cap) = infos[&cell];
            let mut remaining = ideal - cap;
            if remaining <= DUMMY_MIN_DEFICIT_PF {
                continue;
            }
            let net = db.pin_nets[out.0 as usize].expect("buffer output is connected");
            let mut seq = 0usize;
            while remaining > 0.0 && seq < MAX_DUMMIES_PER_NET_PER_PASS {
                // Greedy: candidate minimizing |cap − remaining| among
                // those not overshooting beyond DUMMY_OVERSHOOT_PF;
                // candidate order breaks exact ties deterministically.
                let mut best: Option<(f32, usize)> = None;
                for (i, cand) in candidates.iter().enumerate() {
                    if cand.cap_pf <= 0.0 || cand.cap_pf > remaining + DUMMY_OVERSHOOT_PF {
                        continue;
                    }
                    let err = (cand.cap_pf - remaining).abs();
                    let better = match best {
                        None => true,
                        Some((be, bi)) => err < be || (err == be && i < bi),
                    };
                    if better {
                        best = Some((err, i));
                    }
                }
                let Some((_, i)) = best else { break };
                ranked.push((
                    ideal - cap,
                    cell,
                    seq,
                    DummyInsert {
                        buffer: cell,
                        macro_id: candidates[i].macro_id,
                        net,
                    },
                ));
                remaining -= candidates[i].cap_pf;
                seq += 1;
            }
        }
    }
    ranked.sort_by(|a, b| {
        b.0.total_cmp(&a.0)
            .then(a.1.0.cmp(&b.1.0))
            .then(a.2.cmp(&b.2))
    });
    ranked
        .into_iter()
        .take(MAX_DUMMIES_PER_PASS)
        .map(|(_, _, _, ins)| ins)
        .collect()
}

/// Inserts one dummy load: `clkdmy_<dctr>_<root>` seeded at the
/// deficient buffer's position, input pin joined to the buffer's
/// output net, output left unconnected — the reference DEF's shape,
/// classified by `is_dummy_cell` and rejected by `buffer_shape`.
/// Returns the new cell's `CellId`.
pub(super) fn apply_dummy(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    ins: &DummyInsert,
    name: &str,
    inserted: &mut HashSet<CellId>,
) -> Result<CellId> {
    let cell = db
        .insert_cell(name, ins.macro_id, tech, Some(lib))
        .with_context(|| format!("cts repair: insert {name}"))?;
    let (in_pin, _) = buffer_signal_pins(db, cell, tech);
    db.connect_pin(in_pin, ins.net);
    let ci = cell.0 as usize;
    let bi = ins.buffer.0 as usize;
    db.cell_x_dbu[ci] = db.cell_x_dbu[bi];
    db.cell_y_dbu[ci] = db.cell_y_dbu[bi];
    inserted.insert(cell);
    Ok(cell)
}

/// Adopt key: among states whose spread stays within `SPREAD_GUARD_NS`
/// of the post-§2.8 baseline, maximize `min_arrival` (the level floor —
/// raising the fastest sinks is the repair goal), tie-break lower
/// spread. Inadmissible spreads always sort last. Scalar arguments so
/// the adopt rule is unit-testable without a `RootMeasure` fixture.
pub(super) fn repair_key(spread: f32, min_arrival: f32, baseline_spread: f32) -> (u8, i64, i64) {
    let admissible = spread <= baseline_spread + SPREAD_GUARD_NS;
    (
        if admissible { 0 } else { 1 },
        -(min_arrival * 1e6) as i64,
        (spread * 1e6) as i64,
    )
}

/// Resolves the configured dummy-cell list (`CtsConfig::dummy_cells`)
/// against the tech/lib DBs — the same loud-error rule as `buf_list`:
/// each macro must exist with exactly one non-power input and output,
/// and its input pin's Liberty `cap_rise` (pF) is the load one dummy
/// adds. Unmapped lib → 0 → never picked. Extracted so tests build the
/// identical candidate list without running the pass.
pub(super) fn dummy_candidates(
    tech: &TechDb,
    lib: &LibDb,
    names: &[String],
) -> Result<Vec<DummyCand>> {
    let mut candidates = Vec::with_capacity(names.len());
    for name in names {
        let sym = tech
            .strings
            .get(name)
            .with_context(|| format!("cts repair: dummy macro `{name}` not in tech DB"))?;
        let &macro_id = tech
            .macro_by_name
            .get(&sym)
            .with_context(|| format!("cts repair: dummy macro `{name}` not in tech DB"))?;
        let mac = &tech.macros[macro_id.0 as usize];
        let ins = tech
            .macro_pins(mac)
            .iter()
            .filter(|m| !m.is_power && m.dir == PinDir::Input)
            .count();
        let outs = tech
            .macro_pins(mac)
            .iter()
            .filter(|m| !m.is_power && m.dir == PinDir::Output)
            .count();
        if ins != 1 || outs != 1 {
            bail!("cts repair: dummy macro `{name}` has {ins} inputs / {outs} outputs; need 1/1");
        }
        // Input-pin `cap_rise` from the Liberty cell — the load one
        // dummy adds. Unmapped lib → 0 → never picked.
        let cap_pf = lib
            .strings
            .get(name)
            .and_then(|s| lib.cell_by_name.get(&s))
            .and_then(|&lcid| {
                lib.cell_pins(&lib.cells[lcid.0 as usize])
                    .iter()
                    .find(|p| p.dir == PinDir::Input)
                    .map(|p| p.cap_rise)
            })
            .unwrap_or(0.0);
        candidates.push(DummyCand { macro_id, cap_pf });
    }
    Ok(candidates)
}

/// Post-build per-pin level repair (`design/repair.md`): after §2.8
/// settles the shape, hang dummy loads on deficient sibling buffers'
/// output nets so fast subtrees gain the delay the reference's
/// `repair_clock_nets` gave them. Adopt-if-better per root against the
/// §2.8 baseline — a no-op is an honest outcome. `inserted` gains the
/// dummy cells so downstream census and the delay walk classify them
/// correctly.
pub(super) fn repair_clock_levels(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    cfg: &CtsConfig,
    inserted: &mut HashSet<CellId>,
    ctx: MeasureCtx<'_>,
) -> Result<()> {
    let candidates = dummy_candidates(tech, lib, &cfg.dummy_cells)?;
    let roots = clock_roots(db, sdc)?;

    for root in &roots {
        // Same skip rules as §2.8: cell-driven roots have no port seed
        // for the delay replay; per-root failure abandons only that
        // root's repair, never the run.
        if db.pin_cells[root.driver_pin.0 as usize].is_some() {
            continue;
        }
        let Ok(initial) = measure_root(db, tech, lib, sdc, root, inserted, ctx) else {
            continue;
        };
        if initial.sinks.len() < 2 || initial.spread <= REPAIR_SKIP_NS {
            continue;
        }
        let baseline_spread = initial.spread;
        // This root's tree nets — the scope `plan_dummies` plans
        // within. Pass-invariant: dummy inserts add cells, never nets.
        // `legalize_inserted_only` below stays global (shared placement
        // grid) — the residual is named in docs/e5-cts.md §5.
        let scope = &initial.delays.nets;
        let initial_key = repair_key(initial.spread, initial.min_arrival, baseline_spread);
        let mut best_key = initial_key;
        let mut best_db = db.clone();
        let mut best_inserted = inserted.clone();
        let mut trial = db.clone();
        let mut trial_inserted = inserted.clone();
        let mut dctr = 0usize;

        for _pass in 0..REPAIR_MAX_PASSES {
            let plan = plan_dummies(&trial, tech, lib, sdc, scope, &trial_inserted, &candidates);
            if plan.is_empty() {
                break;
            }
            let root_name = db
                .strings
                .resolve(db.net_names[root.root_net.0 as usize])
                .to_string();
            let mut failed = false;
            for ins in &plan {
                let name = format!("clkdmy_{dctr}_{root_name}");
                dctr += 1;
                if apply_dummy(&mut trial, tech, lib, ins, &name, &mut trial_inserted)
                    .is_err()
                {
                    failed = true;
                    break;
                }
            }
            if failed {
                break;
            }
            if legalize_inserted_only(&mut trial, tech, &trial_inserted).is_err() {
                break;
            }
            let Ok(m) =
                measure_root(&trial, tech, lib, sdc, root, &trial_inserted, ctx)
            else {
                break;
            };
            let key = repair_key(m.spread, m.min_arrival, baseline_spread);
            if key < best_key {
                best_key = key;
                best_db = trial.clone();
                best_inserted = trial_inserted.clone();
            }
        }
        if best_key < initial_key {
            *db = best_db;
            *inserted = best_inserted;
        }
    }
    Ok(())
}

/// Builds a depth-balanced buffer tree on every design clock's root
/// net and legalizes the inserted cells only. See [`crate::cts`] for
/// the construction contract.
pub fn run_cts(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    cfg: &CtsConfig,
) -> Result<CtsReport> {
    run_cts_impl(
        db,
        tech,
        lib,
        sdc,
        cfg,
        PlacementTreeKind::SHIPPED,
        None,
    )
}

/// `run_cts` parameterized over the placement-parasitics tree
/// constructor — `tree` reaches `measure_root`'s per-trial estimate,
/// `probe` counts those calls. Production callers go through
/// [`run_cts`]; the placement-tree-accuracy probe uses
/// [`run_cts_with_tree`].
fn run_cts_impl(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    cfg: &CtsConfig,
    tree: PlacementTreeKind,
    probe: Option<&AtomicUsize>,
) -> Result<CtsReport> {
    if cfg.buf_list.is_empty() {
        bail!("cts: buffer list is empty");
    }
    if cfg.max_loads < 2 {
        bail!("cts: max_loads must be >= 2 (1 yields one group per load — the tree never terminates)");
    }
    if cfg.dummy_cells.is_empty() {
        bail!("cts: dummy cell list is empty");
    }
    // Validate every configured macro before mutating: it must exist in
    // the tech DB and have exactly one non-power input and output pin.
    let mut macro_ids = Vec::new();
    for name in cfg.buf_list.iter().chain(std::iter::once(&cfg.root_buf)) {
        let sym = tech
            .strings
            .get(name)
            .with_context(|| format!("cts: buffer macro `{name}` not in the tech DB"))?;
        let &macro_id = tech
            .macro_by_name
            .get(&sym)
            .with_context(|| format!("cts: buffer macro `{name}` not in the tech DB"))?;
        let mac = &tech.macros[macro_id.0 as usize];
        let ins = tech
            .macro_pins(mac)
            .iter()
            .filter(|m| !m.is_power && m.dir == PinDir::Input)
            .count();
        let outs = tech
            .macro_pins(mac)
            .iter()
            .filter(|m| !m.is_power && m.dir == PinDir::Output)
            .count();
        if ins != 1 || outs != 1 {
            bail!(
                "cts: buffer macro `{name}` has {ins} signal inputs and {outs} signal outputs; need exactly one of each"
            );
        }
        macro_ids.push(macro_id);
    }
    let root_macro = *macro_ids.last().unwrap();
    let wire_rc = WireRc::from_layer(tech, &cfg.wire_layer)
        .with_context(|| format!("cts: sizing wire layer `{}`", cfg.wire_layer))?;

    let roots = clock_roots(db, sdc)?;

    let mut tree_buffers: BTreeMap<String, usize> = BTreeMap::new();
    let mut clock_names = Vec::new();
    let mut inserted: HashSet<CellId> = HashSet::new();
    let mut tree_nets: Vec<NetId> = Vec::new();
    // (original sink pin, the leaf buffer output pin driving it) — the
    // post-legalization `avg_sink_wirelength_um` pairs.
    let mut sink_drivers: Vec<(PinId, PinId)> = Vec::new();
    let mut tree_depth = 0usize;
    let mut sinks_total = 0usize;

    for root in &roots {
        // Snapshot the sinks before any mutation: never iterate a CSR
        // segment while mutating it.
        let sinks: Vec<PinId> = db
            .net_pins(root.root_net)
            .iter()
            .copied()
            .filter(|&p| p != root.driver_pin)
            .collect();
        clock_names.push(root.clock_name.clone());
        if sinks.is_empty() {
            continue; // empty tree: the clock is reported but builds nothing
        }
        sinks_total += sinks.len();
        tree_nets.push(root.root_net);
        let root_name = db
            .strings
            .resolve(db.net_names[root.root_net.0 as usize])
            .to_string();
        // Existing cells never move under pin-and-place legalization,
        // so these positions stay valid through construction.
        let mut loads: Vec<(PinId, (i32, i32))> = sinks
            .iter()
            .map(|&p| (p, db.pin_pos_dbu(p, tech)))
            .collect();
        let mut ctr = 0usize;
        let mut level = 0usize;
        loop {
            let groups = partition(&loads, cfg.max_loads);
            let is_top = groups.len() == 1;
            let mut buf_ins = Vec::with_capacity(groups.len());
            for g in &groups {
                let macro_id = if is_top {
                    root_macro
                } else {
                    let upgrade_tau_ns = if level == 0 {
                        LEAF_UPGRADE_TAU_NS
                    } else {
                        TRUNK_UPGRADE_TAU_NS
                    };
                    pick_buffer(
                        g,
                        db,
                        tech,
                        lib,
                        &cfg.buf_list,
                        &cfg.root_buf,
                        wire_rc,
                        upgrade_tau_ns,
                    )
                };
                let cell_name = format!("clkbuf_{ctr}_{root_name}");
                let net_name = format!("clknet_{ctr}_{root_name}");
                let cell = db
                    .insert_cell(&cell_name, macro_id, tech, Some(lib))
                    .with_context(|| format!("cts: insert {cell_name}"))?;
                let net = db
                    .create_net(&net_name)
                    .with_context(|| format!("cts: create {net_name}"))?;
                let (in_pin, out_pin) = buffer_signal_pins(db, cell, tech);
                db.connect_pin(out_pin, net); // driver -> index 0
                for &(p, _) in g {
                    db.connect_pin(p, net); // sink -> segment end
                    if level == 0 {
                        sink_drivers.push((p, out_pin));
                    }
                }
                let cx =
                    (g.iter().map(|&(_, (x, _))| x as i64).sum::<i64>() / g.len() as i64) as i32;
                let cy =
                    (g.iter().map(|&(_, (_, y))| y as i64).sum::<i64>() / g.len() as i64) as i32;
                db.cell_x_dbu[cell.0 as usize] = cx;
                db.cell_y_dbu[cell.0 as usize] = cy;
                inserted.insert(cell);
                tree_nets.push(net);
                buf_ins.push(in_pin);
                ctr += 1;
            }
            if buf_ins.len() == 1 {
                // The tree root buffer: the root net ends as
                // `{driver, root_buf.in}` — the TritonCTS shape.
                db.connect_pin(buf_ins[0], root.root_net);
                break;
            }
            loads = buf_ins
                .iter()
                .map(|&p| (p, db.pin_pos_dbu(p, tech)))
                .collect();
            level += 1;
        }
        tree_depth = tree_depth.max(level + 1);
    }

    legalize_inserted_only(db, tech, &inserted)
        .context("cts: legalization of inserted clock buffers failed")?;

    let ctx = MeasureCtx {
        rc: wire_rc,
        tree,
        probe,
    };
    balance_clock_trees(db, tech, lib, sdc, cfg, &inserted, ctx)
        .context("cts: post-build clock balancing failed")?;

    repair_clock_levels(db, tech, lib, sdc, cfg, &mut inserted, ctx)
        .context("cts: post-build clock level repair failed")?;

    // Buffer census is read back after balancing and level repair:
    // retargets rewrite `cell_macros`, and dummy loads are inserted
    // cells that must not count as tree buffers.
    for &cell in &inserted {
        if is_dummy_cell(db, tech, cell) {
            continue;
        }
        let mac = &tech.macros[db.cell_macros[cell.0 as usize].0 as usize];
        *tree_buffers
            .entry(tech.strings.resolve(mac.name).to_string())
            .or_default() += 1;
    }

    // legalize_placement self-verified while the pre-existing cells
    // were still pinned `Fixed`; re-verify the restored final state.
    crate::placement::verify_legality(db, tech)
        .context("cts: post-restore legality check failed")?;

    // Dummy-load census: buffer-shaped inserted cells whose output
    // drives at most one pin — the reference `dummy_loads` metric.
    let mut dummy_loads: BTreeMap<String, usize> = BTreeMap::new();
    for &cell in &inserted {
        if is_dummy_cell(db, tech, cell) {
            let mac = &tech.macros[db.cell_macros[cell.0 as usize].0 as usize];
            *dummy_loads
                .entry(tech.strings.resolve(mac.name).to_string())
                .or_default() += 1;
        }
    }

    let dbu = db.dbu_per_micron.max(1) as f64;
    let avg_sink_wirelength_um = if sink_drivers.is_empty() {
        0.0
    } else {
        let sum: i64 = sink_drivers
            .iter()
            .map(|&(sink, drv)| {
                let (sx, sy) = db.pin_pos_dbu(sink, tech);
                let (dx, dy) = db.pin_pos_dbu(drv, tech);
                (sx - dx).abs() as i64 + (sy - dy).abs() as i64
            })
            .sum();
        sum as f64 / sink_drivers.len() as f64 / dbu
    };
    let clock_net_wirelength_dbu: i64 = tree_nets.iter().map(|&n| net_hpwl_dbu(db, tech, n)).sum();

    Ok(CtsReport {
        design: db.design_name.clone(),
        clock: clock_names.join(","),
        cts_root_buf: cfg.root_buf.clone(),
        cts_buf_list: cfg.buf_list.clone(),
        inserted_instances: inserted.len(),
        clock_subnets: tree_buffers.values().sum(),
        tree_buffers,
        dummy_loads,
        sinks: sinks_total,
        tree_depth,
        avg_sink_wirelength_um,
        clock_net_wirelength_um: clock_net_wirelength_dbu as f64 / dbu,
        clock_net_wirelength_basis: "hpwl".to_string(),
        def_components: db.num_cells(),
        def_signal_nets: db.num_nets(),
    })
}

/// `run_cts` under a chosen placement-parasitics tree constructor,
/// returning the report plus the `measure_root` call count — the
/// placement-tree-accuracy probe's Q4 runtime instrument
/// (`docs/results/2026-12.md`). Wall time alone conflates per-call
/// cost × trial count, and non-PD caps can change balance/repair
/// decisions, so the count travels with the result.
#[cfg(test)]
pub(super) fn run_cts_with_tree(
    db: &mut DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    cfg: &CtsConfig,
    tree: PlacementTreeKind,
) -> Result<(CtsReport, usize)> {
    let calls = AtomicUsize::new(0);
    let report = run_cts_impl(db, tech, lib, sdc, cfg, tree, Some(&calls))?;
    Ok((report, calls.load(Ordering::Relaxed)))
}
