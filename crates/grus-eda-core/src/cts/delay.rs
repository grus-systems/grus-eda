//! Per-pin propagated-clock insertion delay on the CTS clock trees,
//! decomposed into wire-RC and cell-delay hops — the instrument
//! `kurena/tasks/cts-pin-balance/design/diagnosis.md` specifies.
//!
//! [`clock_pin_delays`] replays `sta::analysis::propagate_clock`'s RISE
//! arrival walk hop for hop — same port seeds, same `sink_state_with_wire`
//! wire model, same `driver_response` arithmetic — so the wire/cell split
//! is validated pin-by-pin against `run_sta_with_state`'s
//! `arrival_max[RISE]` instead of approximated by a second model. The
//! `cap_scale` hook zeroes individual pin capacitances without a
//! parasitics rebuild (`NetRcTree` stores wire geometry; pin caps are
//! call-time arguments), which is the whole no-dummy counterfactual.
//!
//! Scope limits, all asserted rather than approximated: RISE transition
//! only (the skew metric's edge), cell hops only through
//! clock-buffer-shaped cells (one non-power input, one non-power output
//! driving a net — FFs and dangling-output dummy loads stop the walk
//! automatically), `set_load`-on-nets ignored (the committed cts SDCs
//! carry `set_load` only on `[all_outputs]`). A non-positive-unate arc
//! on a reached path is a hard error naming the cell — the committed
//! trees place inverting cells only as dummy sinks, which the
//! buffer-shape rule already excludes.

use super::tree::ClockRoot;
use crate::design_db::DesignDb;
use crate::interner::{CellId, LibPinId, NetId, PinDir, PinId};
use crate::lib_db::{LibDb, NldmTable, TimingType};
use crate::sta::analysis::{FALL, RISE, RD_SCALE, WIRE_SLEW_FACTOR, arc_legs, delay_tables};
use crate::sta::dmp::{PiModel, driver_waveform_slew, memo_table, solve_dmp};
use crate::sta::nldm::eval_nldm_delay_or_slew;
use crate::sta::parasitics::NetParasitics;
use crate::sta::sdc::{DERATE_CELL, DERATE_NET, Sdc};
use crate::tech_db::TechDb;
use anyhow::{Result, bail};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Per-pin propagated-clock insertion delay, decomposed by hop type.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PinDelay {
    /// `arrival_max[RISE]` at the pin: seed + wire + cell hops.
    pub arrival_ns: f32,
    /// Σ wire-hop delays along the path (post-derate Elmore terms).
    /// Read by the `#[cfg(test)]` decomposition table only.
    #[cfg_attr(not(test), allow(dead_code))]
    pub wire_ns: f32,
    /// Σ cell-arc delays along the path (post-derate `driver_response` terms).
    pub cell_ns: f32,
    /// Propagated RISE slew at the pin (`slew_max == slew_min` on these trees).
    /// Read by the `#[cfg(test)]` decomposition table only.
    #[cfg_attr(not(test), allow(dead_code))]
    pub slew_ns: f32,
}

/// Result of one [`clock_pin_delays`] walk.
pub(crate) struct ClockPinDelays {
    /// Every pin the propagated-clock walk reached → its decomposed delay.
    pub per_pin: BTreeMap<PinId, PinDelay>,
    /// Nets whose canonical driver the walk reached — the clock tree's
    /// net set. `repair_clock_levels` scopes dummy planning to it;
    /// the `#[cfg(test)]` decomposition census reads it too.
    pub nets: BTreeSet<NetId>,
}

/// `(arrival, wire, cell, slew)` accumulator at one pin. `arrival`/`wire`/
/// `cell` belong to the max-arrival candidate; `slew` is the max over all
/// slew contributions — the same winner/independent pairing
/// `PinTimingState::merge` applies.
#[derive(Clone, Copy)]
struct PinAcc {
    arrival: f32,
    wire: f32,
    cell: f32,
    slew: f32,
}

/// Merge one candidate into `acc`: strictly-greater arrival replaces the
/// path accumulators (ties keep the first, matching `merge`), slew always
/// maxes.
fn merge_cand(acc: &mut Option<PinAcc>, cand: PinAcc) {
    match acc {
        None => *acc = Some(cand),
        Some(a) => {
            if cand.arrival > a.arrival {
                a.arrival = cand.arrival;
                a.wire = cand.wire;
                a.cell = cand.cell;
            }
            a.slew = a.slew.max(cand.slew);
        }
    }
}

/// Per-net values shared by every hop touching it: the RISE Elmore delay
/// per `net_pins` index plus the pi/lumped driver-load pair.
struct NetEval {
    elmore: Vec<f32>,
    pi: Option<PiModel>,
    load: f32,
}

/// `(src pin, dst pin, lib arc index)` per buffer-shaped cell, `None`
/// until built; empty for non-buffer-shaped or lib-unmapped cells.
type CellModel = Rc<Vec<(PinId, PinId, u32)>>;

/// The clock-buffer shape as `(input, output)` signal pins, or `None`:
/// exactly one non-power `Input` and one non-power `Output` macro pin
/// whose output drives a net. FFs (many pins) and dummy loads
/// (unconnected output) fail it — the same predicate the walk's cell
/// hops and the balancing pass's tree-buffer census share.
pub(crate) fn buffer_shape(
    db: &DesignDb,
    tech: &TechDb,
    cell: CellId,
) -> Option<(PinId, PinId)> {
    let (mut input, mut output) = (None, None);
    for &p in db.cell_pins(cell) {
        let mp = db.pin_macro_pins[p.0 as usize]?;
        let mpin = &tech.macro_pins[mp.0 as usize];
        if mpin.is_power {
            continue;
        }
        match mpin.dir {
            PinDir::Input => {
                if input.is_some() {
                    return None;
                }
                input = Some(p);
            }
            PinDir::Output => {
                if output.is_some() {
                    return None;
                }
                output = Some(p);
            }
            _ => {}
        }
    }
    let out = output?;
    db.pin_nets[out.0 as usize]?;
    Some((input?, out))
}

/// Combinational lib arcs of a buffer-shaped cell resolved to design
/// pins — `(src, dst, lib arc index)`. Empty for non-buffer cells or
/// lib-unmapped cells.
pub(crate) fn buffer_cell_edges(
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    cell: CellId,
) -> Vec<(PinId, PinId, u32)> {
    if buffer_shape(db, tech, cell).is_none() {
        return Vec::new();
    }
    let Some(lcid) = db.cell_lib_ids[cell.0 as usize] else {
        return Vec::new();
    };
    let lib_cell = &lib.cells[lcid.0 as usize];
    let mut v = Vec::new();
    for ai in lib_cell.arc_offset..lib_cell.arc_offset + u32::from(lib_cell.arc_count) {
        let arc = &lib.arcs[ai as usize];
        if !matches!(
            arc.timing_type,
            TimingType::Combinational
                | TimingType::CombinationalRise
                | TimingType::CombinationalFall
                | TimingType::ThreeStateEnable
                | TimingType::ThreeStateDisable
        ) {
            continue;
        }
        let (Some(src), Some(dst)) = (
            cell_pin_for_lib_pin(db, cell, arc.related_pin),
            cell_pin_for_lib_pin(db, cell, arc.target_pin),
        ) else {
            continue;
        };
        v.push((src, dst, ai));
    }
    v
}

struct Walk<'a> {
    db: &'a DesignDb,
    tech: &'a TechDb,
    lib: &'a LibDb,
    sdc: &'a Sdc,
    parasitics: &'a NetParasitics,
    cap_scale: &'a dyn Fn(PinId) -> f32,
    /// `(arrival, slew)` seed per clock-source port pin.
    seeds: BTreeMap<PinId, (f32, f32)>,
    state: Vec<Option<PinAcc>>,
    in_tree: Vec<bool>,
    /// BFS discovery order — on a clock tree every pin's single
    /// predecessor precedes it, so this is already a topological order.
    order: Vec<PinId>,
    queue: Vec<PinId>,
    head: usize,
    nets: BTreeSet<NetId>,
    net_evals: Vec<Option<NetEval>>,
    /// `(src pin, dst pin, lib arc index)` per cell, `None` until built;
    /// empty for non-buffer-shaped or lib-unmapped cells.
    cell_models: Vec<Option<CellModel>>,
    /// `sdc.derate(true, DERATE_*, true, RISE)` — constant across hops.
    net_dr: f32,
    cell_dr: f32,
}

/// `Context::sink_cap` restricted to the RISE transition, with the
/// `cap_scale` hook multiplied into the cell-pin result — zeroing a
/// dummy load's input cap needs no parasitics rebuild. Also the
/// per-pin cap lookup `repair_clock_levels`' `outputCap` sums over a
/// buffer's output-net sinks (`cap_scale` = identity there).
pub(crate) fn sink_cap_rise(
    db: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    pin: PinId,
    cap_scale: &dyn Fn(PinId) -> f32,
) -> f32 {
    let p = pin.0 as usize;
    match (db.pin_cells[p], db.pin_lib_pins[p]) {
        (None, _) if !db.pin_is_driver[p] => {
            sdc.output_load_pf(db.strings.resolve(db.pin_names[p]))
        }
        (None, _) => 0.0,
        (Some(_), Some(lp)) => {
            let lib_pin = &lib.pins[lp.0 as usize];
            if db.pin_is_driver[p] && !lib_pin.is_tristate {
                return 0.0;
            }
            lib_pin.cap_rise * cap_scale(pin)
        }
        (Some(_), None) => 0.0,
    }
}

/// `Context::driver_response` with the pi/lumped pair supplied directly —
/// identical arithmetic (`solve_dmp` + `driver_waveform_slew` on the pi
/// path, `eval_nldm_delay_or_slew` at `net_load` on the lumped path).
fn driver_response(
    pi: Option<PiModel>,
    load: f32,
    delay_table: &NldmTable,
    slew_table: &NldmTable,
    in_slew: f32,
) -> (f32, f32) {
    let lumped = |load: f32| {
        (
            eval_nldm_delay_or_slew(delay_table, in_slew, load),
            eval_nldm_delay_or_slew(slew_table, in_slew, load),
        )
    };
    match pi {
        Some(pi) => {
            let raw = |c: f64| {
                let (d, s) = lumped(c as f32);
                (d as f64, s as f64)
            };
            let memo = RefCell::new(Vec::with_capacity(48));
            let table = memo_table(&memo, &raw);
            let r = solve_dmp(&pi, RD_SCALE, &table);
            let wave_slew = driver_waveform_slew(&pi, &r, &table);
            (r.delay as f32, wave_slew as f32)
        }
        None => lumped(load),
    }
}

fn cell_pin_for_lib_pin(db: &DesignDb, cell: CellId, lib_pin: LibPinId) -> Option<PinId> {
    db.cell_pins(cell)
        .iter()
        .copied()
        .find(|&p| db.pin_lib_pins[p.0 as usize] == Some(lib_pin))
}

impl<'a> Walk<'a> {
    fn new(
        db: &'a DesignDb,
        tech: &'a TechDb,
        lib: &'a LibDb,
        sdc: &'a Sdc,
        parasitics: &'a NetParasitics,
        cap_scale: &'a dyn Fn(PinId) -> f32,
    ) -> Self {
        Self {
            db,
            tech,
            lib,
            sdc,
            parasitics,
            cap_scale,
            seeds: BTreeMap::new(),
            state: vec![None; db.num_pins()],
            in_tree: vec![false; db.num_pins()],
            order: Vec::new(),
            queue: Vec::new(),
            head: 0,
            nets: BTreeSet::new(),
            net_evals: (0..db.num_nets()).map(|_| None).collect(),
            cell_models: vec![None; db.num_cells()],
            net_dr: sdc.derate(true, DERATE_NET, true, RISE),
            cell_dr: sdc.derate(true, DERATE_CELL, true, RISE),
        }
    }

    fn discover(&mut self, pin: PinId) {
        let i = pin.0 as usize;
        if self.in_tree[i] {
            return;
        }
        self.in_tree[i] = true;
        self.order.push(pin);
        self.queue.push(pin);
    }

    /// Resolved combinational edges of one cell instance, built once.
    /// Non-buffer-shaped and lib-unmapped cells get an empty list — the
    /// walk never crosses their arcs.
    fn cell_edges(&mut self, cell: CellId) -> Rc<Vec<(PinId, PinId, u32)>> {
        let ci = cell.0 as usize;
        if self.cell_models[ci].is_none() {
            self.cell_models[ci] = Some(Rc::new(buffer_cell_edges(
                self.db, self.tech, self.lib, cell,
            )));
        }
        self.cell_models[ci].as_ref().unwrap().clone()
    }

    /// Lazily evaluate one net's RISE Elmore delays, pi model and lumped
    /// load — the `wire_delays`/`pi_models`/`net_load` triple of
    /// `prepare_sta`, computed only for nets the walk actually crosses.
    fn ensure_net(&mut self, net: NetId) {
        let idx = net.0 as usize;
        if self.net_evals[idx].is_some() {
            return;
        }
        let pins = self.db.net_pins(net);
        let caps: Vec<f32> = pins
            .iter()
            .map(|&p| sink_cap_rise(self.db, self.lib, self.sdc, p, self.cap_scale))
            .collect();
        let (elmore, pi, wire_pf) = match self.parasitics.net(net) {
            Some(t) if !t.lumped => (
                t.elmore_ns(&caps),
                Some(t.pi_model(&caps)),
                t.total_wire_cap_pf - t.dead_wire_cap_pf,
            ),
            // Lumped and tree-less nets get zero wire delay and no pi
            // model, exactly like `wire_delays`/`build_pi`.
            _ => (vec![0.0; pins.len()], None, 0.0),
        };
        let load = wire_pf + caps.iter().sum::<f32>();
        self.net_evals[idx] = Some(NetEval { elmore, pi, load });
    }

    /// BFS expansion of one reached pin: net fanout when it is the net's
    /// canonical driver, arc fanout through its cell's buffer-shaped edges.
    fn expand(&mut self, p: PinId) {
        if let Some(net) = self.db.pin_nets[p.0 as usize]
            && self.db.net_driver(net) == Some(p)
        {
            self.nets.insert(net);
            for &m in self.db.net_pins(net).iter().skip(1) {
                // `pin_driver` exists for every index>=1 non-canonical
                // member, but the hop itself is guarded by `!pin_is_driver`
                // — a second driver pin reaches its state through arcs only.
                if m != p && !self.db.pin_is_driver[m.0 as usize] {
                    self.discover(m);
                }
            }
        }
        if let Some(cell) = self.db.pin_cells[p.0 as usize] {
            let edges = self.cell_edges(cell);
            for &(src, dst, _) in edges.iter() {
                // `propagate_clock` skips arcs into a netless dst entirely.
                if src == p && self.db.pin_nets[dst.0 as usize].is_some() {
                    self.discover(dst);
                }
            }
        }
    }

    /// Evaluate one pin in discovery order: its single predecessor's
    /// state is already final.
    fn eval_pin(&mut self, p: PinId) -> Result<()> {
        let pi = p.0 as usize;
        let mut acc = self
            .seeds
            .get(&p)
            .copied()
            .map(|(arrival, slew)| PinAcc {
                arrival,
                wire: 0.0,
                cell: 0.0,
                slew,
            });

        // Net hop — `sink_state_with_wire` for the RISE transition. The
        // hop REPLACES the accumulated state, as `propagate_clock`'s
        // `next =` does (seeds are drivers and never take this arm).
        if !self.db.pin_is_driver[pi]
            && let Some(net) = self.db.pin_nets[pi]
            && let Some(drv) = self.db.net_driver(net)
            && drv != p
            && let Some(ds) = self.state[drv.0 as usize]
        {
            let pins = self.db.net_pins(net);
            if let Some(idx) = pins.iter().position(|&x| x == p) {
                self.ensure_net(net);
                let elmore = self.net_evals[net.0 as usize].as_ref().unwrap().elmore[idx];
                let degrade = WIRE_SLEW_FACTOR * elmore;
                let is_port = self.db.pin_cells[drv.0 as usize].is_none();
                let (late, slew) = if is_port {
                    (
                        (std::f32::consts::LN_2 * elmore) * self.net_dr,
                        ds.slew + degrade,
                    )
                } else {
                    (elmore * self.net_dr, ds.slew.hypot(degrade))
                };
                acc = Some(PinAcc {
                    arrival: ds.arrival + late,
                    wire: ds.wire + late,
                    cell: ds.cell,
                    slew,
                });
            }
        }

        // Cell hops — every resolved edge-type arc of p's own cell whose
        // dst is p, evaluated like `propagate_clock`'s `incoming_to` loop.
        if let Some(out_net) = self.db.pin_nets[pi]
            && let Some(cell) = self.db.pin_cells[pi]
        {
            let edges = self.cell_edges(cell);
            for &(src, dst, lib_arc) in edges.iter() {
                if dst != p {
                    continue;
                }
                let Some(ss) = self.state[src.0 as usize] else {
                    continue;
                };
                let arc = &self.lib.arcs[lib_arc as usize];
                for &(src_pol, dst_pol) in arc_legs(arc) {
                    if dst_pol != RISE {
                        continue;
                    }
                    if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                        || (arc.timing_type == TimingType::CombinationalFall
                            && dst_pol != FALL)
                    {
                        continue;
                    }
                    let (Some(delay_table), Some(slew_table)) = delay_tables(arc, RISE) else {
                        continue;
                    };
                    if src_pol != RISE {
                        let pin_name = self
                            .db
                            .strings
                            .resolve(self.db.pin_names[p.0 as usize]);
                        let cell_name = self
                            .db
                            .strings
                            .resolve(self.db.cell_names[cell.0 as usize]);
                        bail!(
                            "cts delay: non-positive-unate arc into `{cell_name}/{pin_name}` — \
                             the RISE-only replay cannot follow it"
                        );
                    }
                    self.ensure_net(out_net);
                    let ne = self.net_evals[out_net.0 as usize].as_ref().unwrap();
                    let (dly, out_slew) =
                        driver_response(ne.pi, ne.load, delay_table, slew_table, ss.slew);
                    let late = dly * self.cell_dr;
                    merge_cand(
                        &mut acc,
                        PinAcc {
                            arrival: ss.arrival + late,
                            wire: ss.wire,
                            cell: ss.cell + late,
                            slew: out_slew,
                        },
                    );
                }
            }
        }
        self.state[pi] = acc;
        Ok(())
    }
}

/// Replays `propagate_clock`'s RISE arrival on the clock trees rooted at
/// `roots`, decomposing each hop into wire (`wire_ns`) and cell
/// (`cell_ns`) parts. `cap_scale(pin)` multiplies cell-pin capacitance —
/// `|_| 1.0` normally, `0.0` on dummy-load pins for the no-dummy
/// counterfactual.
///
/// Named limitation: `unified_slew` is not replicated — the replay
/// propagates only the clock-path slew, while STA merges slew over all
/// incoming arcs. Verified bitwise on buffer-only clock trees (every
/// arc into a clock pin is a clock arc); a pin with a non-clock
/// incoming arc would skew the estimate. The balancing pass's
/// adopt-if-better compares like-for-like measurements, so the bias
/// cancels there; treat absolute numbers on exotic trees with care.
pub(crate) fn clock_pin_delays(
    db: &DesignDb,
    tech: &TechDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: &NetParasitics,
    roots: &[ClockRoot],
    cap_scale: &dyn Fn(PinId) -> f32,
) -> Result<ClockPinDelays> {
    let mut w = Walk::new(db, tech, lib, sdc, parasitics, cap_scale);
    for root in roots {
        let d = root.driver_pin;
        if db.pin_cells[d.0 as usize].is_some() {
            bail!(
                "cts delay: clock `{}` root driver is a cell pin — only port-driven roots replay",
                root.clock_name
            );
        }
        let port = db.strings.resolve(db.pin_names[d.0 as usize]);
        let mut arrival = f32::NEG_INFINITY;
        let mut matched = false;
        for c in &sdc.clocks {
            if c.port.as_deref() == Some(port) {
                matched = true;
                arrival = arrival.max(c.source_latency_ns + c.edge_offset(RISE));
            }
        }
        if !matched {
            bail!(
                "cts delay: clock `{}` port `{port}` matches no sdc clock row",
                root.clock_name
            );
        }
        let slew = sdc.input_transition_ns(port);
        w.seeds.insert(d, (arrival, slew));
        w.discover(d);
    }
    while w.head < w.queue.len() {
        let p = w.queue[w.head];
        w.head += 1;
        w.expand(p);
    }
    let order = std::mem::take(&mut w.order);
    for p in order {
        w.eval_pin(p)?;
    }
    let per_pin = w
        .state
        .iter()
        .enumerate()
        .filter_map(|(i, s)| {
            s.map(|a| {
                (
                    PinId(i as u32),
                    PinDelay {
                        arrival_ns: a.arrival,
                        wire_ns: a.wire,
                        cell_ns: a.cell,
                        slew_ns: a.slew,
                    },
                )
            })
        })
        .collect();
    Ok(ClockPinDelays {
        per_pin,
        nets: w.nets,
    })
}
