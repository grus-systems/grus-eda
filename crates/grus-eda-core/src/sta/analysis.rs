use super::dmp::{PiModel, driver_waveform_slew, solve_dmp};
use super::nldm::{eval_nldm_constraint, eval_nldm_delay_or_slew};
use super::parasitics::NetParasitics;
use super::sdc::{
    CellSel, Clock, DERATE_CELL, DERATE_CHECK, DERATE_NET, ExceptionKind, ObjSel, PathDelayKind,
    Sdc,
};
use crate::design_db::DesignDb;
use crate::interner::{CellId, LibPinId, NetId, PinDir, PinId};
use crate::lib_db::{LibCell, LibDb, LibPin, NldmTable, TimingSense, TimingType};
use anyhow::{Result, bail};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

pub const RISE: usize = 0;
pub const FALL: usize = 1;

/// Converts the table's delay-vs-load slope into the driver resistance of the DMP ramp model.
/// Fitted (`3.01 x delay_slope`, CV 12% across shielded `picorv32` arcs; `docs/history/e35/01-rd-and-wave-slew.md`
/// Section 5) and paired with `driver_waveform_slew`; the single-pole value `1/ln 2` is much worse.
/// `pub(crate)` for the cts delay breakdown, which replays the same arithmetic.
pub(crate) const RD_SCALE: f64 = 3.0;

/// Wire Elmore → slew degradation factor (`ln 2 * 2`, OpenSTA's wire slew model).
/// `pub(crate)` for the cts delay breakdown.
pub(crate) const WIRE_SLEW_FACTOR: f32 = std::f32::consts::LN_2 * 2.0;

/// Combinational arc between two pins of one cell instance.
#[derive(Clone, Copy, Debug)]
struct ArcEdge {
    src: PinId,
    dst: PinId,
    lib_arc: u32,
}

/// `CLK -> Q` arc of a flip-flop, the launch of every register-to-register path.
/// `edge` is the clock transition that launches Q (RISE for `rising_edge`, FALL for
/// `falling_edge` cells such as `dfrtn`).
#[derive(Clone, Copy, Debug)]
struct LaunchArc {
    clk: PinId,
    q: PinId,
    lib_arc: u32,
    edge: usize,
}

/// Enable-to-output arc of a latch: the output launches on the opening clock edge
/// (FALL for `dlxtn`-style `GATE_N` enables, RISE for `dlxtp` `GATE`). Data already
/// waiting when the latch opens propagates through this clock-to-Q arc.
#[derive(Clone, Copy, Debug)]
struct LatchOpen {
    enable: PinId,
    q: PinId,
    lib_arc: u32,
    open_pol: usize,
}

/// A transparent latch's borrowing window, keyed to `D -> Q` combinational arcs
/// through `latch_borrow`. `open_pol` is the clock transition the latch opens on —
/// the opposite of its setup check's clock edge.
#[derive(Clone, Copy, Debug)]
struct LatchInfo {
    enable: PinId,
    open_pol: usize,
    /// Setup arc of the latch's data pin: the borrow cap is the closing edge minus
    /// this arc's per-transition constraint.
    setup_arc: u32,
}

/// Timing checks of one constrained pin. D pins carry setup and hold; asynchronous set/reset pins
/// carry recovery and removal, which take the same role (late and early bound) against the same clock.
/// `latch` marks a latch D pin, whose setup arc closes the latch (see `collect_endpoints`).
/// `edge` is the clock transition the check fires on: RISE for `*Rising` check types, FALL for
/// `*Falling` (inverting-clock flip-flops such as `dfrtn`).
#[derive(Clone, Copy, Debug, Default)]
struct RegisterCheck {
    clk: Option<PinId>,
    latch: bool,
    edge: usize,
    setup_arc: Option<u32>,
    hold_arc: Option<u32>,
    recovery_arc: Option<u32>,
    removal_arc: Option<u32>,
}

impl RegisterCheck {
    fn late_arc(&self) -> Option<u32> {
        self.setup_arc.or(self.recovery_arc)
    }

    fn early_arc(&self) -> Option<u32> {
        self.hold_arc.or(self.removal_arc)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PinTimingState {
    /// `pub(crate)` for the cts tests' clock-latency collection; every
    /// other field stays module-private.
    pub(crate) arrival_max: [f32; 2],
    pub(crate) arrival_min: [f32; 2],
    /// Arrival extremes referenced to the delay edge (`set_max_delay`/
    /// `set_min_delay` checks report these as their data arrival). Identical
    /// to `arrival_*` for port and flop launches; a launch through a latch's
    /// open edge re-bases to the delay edge by stripping the opening-edge
    /// clock arrival (measured: `delay_allregs`'s `u_f0/D` reports the
    /// clock-to-Q delay, not the open-edge wait). Merged independently of
    /// which source wins `arrival_*`, the same discipline as `slew_*`.
    dly_max: [f32; 2],
    dly_min: [f32; 2],
    slew_max: [f32; 2],
    slew_min: [f32; 2],
    /// Bitmask of the launch-edge parities (bit `p` = clock-edge index parity `p`)
    /// that produced `arrival_max` / `arrival_min` at this pin and transition; 0 while
    /// unreached. Setup/hold required times shift by a period depending on the launch
    /// parity, so the extremes must keep every parity that ties them: equal arrivals
    /// from different clock-edge parities keep both bits and the endpoint resolves the
    /// worst slack across them.
    par_max: [u8; 2],
    par_min: [u8; 2],
    /// Bitmask of the CRPR launch tags (bits into `StaPrepared::crpr_tags`) that
    /// produced the corresponding arrival extreme; same winner-replace/tie-union
    /// discipline as `par_*`. OpenSTA credits a path the launch/capture clock
    /// spread at their last shared point, so the credit must know which launch
    /// won each extreme — the merged state alone does not remember.
    crpr_max: [u8; 2],
    crpr_min: [u8; 2],
    /// Bitmask of the launch clock-domain tags (`Sdc::clocks` row indices) that
    /// produced `arrival_max` / `arrival_min` at this pin and transition; same
    /// winner-replace/tie-union discipline as `par_*`. An endpoint check may be
    /// evaluated only when the mask is exactly the capture domain's bit —
    /// anything else is a cross-domain contribution mc-xdomain must pair.
    dom_max: [u8; 2],
    dom_min: [u8; 2],
}

impl PinTimingState {
    const UNREACHED: Self = Self {
        arrival_max: [f32::NEG_INFINITY; 2],
        arrival_min: [f32::INFINITY; 2],
        dly_max: [f32::NEG_INFINITY; 2],
        dly_min: [f32::INFINITY; 2],
        slew_max: [f32::NEG_INFINITY; 2],
        slew_min: [f32::INFINITY; 2],
        par_max: [0; 2],
        par_min: [0; 2],
        crpr_max: [0; 2],
        crpr_min: [0; 2],
        dom_max: [0; 2],
        dom_min: [0; 2],
    };

    fn reached(&self, pol: usize) -> bool {
        self.arrival_max[pol] > f32::NEG_INFINITY
    }

    #[allow(clippy::too_many_arguments)]
    fn merge(
        &mut self,
        pol: usize,
        arr_max: f32,
        arr_min: f32,
        dly_max: f32,
        dly_min: f32,
        slew_max: f32,
        slew_min: f32,
        par_max: u8,
        par_min: u8,
        crpr_max: u8,
        crpr_min: u8,
        dom_max: u8,
        dom_min: u8,
    ) {
        // Slews are merged independently of which arc wins the arrival (OpenSTA GraphDelayCalc).
        // The parity and tag arguments are masks: a strictly better arrival replaces
        // the mask, an equal one unions it so endpoint checks see every tying launch.
        if arr_max > self.arrival_max[pol] {
            self.arrival_max[pol] = arr_max;
            self.par_max[pol] = par_max;
            self.crpr_max[pol] = crpr_max;
            self.dom_max[pol] = dom_max;
        } else if arr_max == self.arrival_max[pol] {
            self.par_max[pol] |= par_max;
            self.crpr_max[pol] |= crpr_max;
            self.dom_max[pol] |= dom_max;
        }
        if arr_min < self.arrival_min[pol] {
            self.arrival_min[pol] = arr_min;
            self.par_min[pol] = par_min;
            self.crpr_min[pol] = crpr_min;
            self.dom_min[pol] = dom_min;
        } else if arr_min == self.arrival_min[pol] {
            self.par_min[pol] |= par_min;
            self.crpr_min[pol] |= crpr_min;
            self.dom_min[pol] |= dom_min;
        }
        self.dly_max[pol] = self.dly_max[pol].max(dly_max);
        self.dly_min[pol] = self.dly_min[pol].min(dly_min);
        self.slew_max[pol] = self.slew_max[pol].max(slew_max);
        self.slew_min[pol] = self.slew_min[pol].min(slew_min);
    }

    /// Element-wise worst-of merge across exception-signature runs: the union
    /// of per-class arrivals is the unfiltered arrival, and slews are identical
    /// across runs because every source merges them unfiltered.
    fn merge_all(&mut self, o: &Self) {
        for pol in [RISE, FALL] {
            self.arrival_max[pol] = self.arrival_max[pol].max(o.arrival_max[pol]);
            self.arrival_min[pol] = self.arrival_min[pol].min(o.arrival_min[pol]);
            self.dly_max[pol] = self.dly_max[pol].max(o.dly_max[pol]);
            self.dly_min[pol] = self.dly_min[pol].min(o.dly_min[pol]);
            self.slew_max[pol] = self.slew_max[pol].max(o.slew_max[pol]);
            self.slew_min[pol] = self.slew_min[pol].min(o.slew_min[pol]);
            self.par_max[pol] |= o.par_max[pol];
            self.par_min[pol] |= o.par_min[pol];
            self.crpr_max[pol] |= o.crpr_max[pol];
            self.crpr_min[pol] |= o.crpr_min[pol];
            self.dom_max[pol] |= o.dom_max[pol];
            self.dom_min[pol] |= o.dom_min[pol];
        }
    }
}

/// Per-(pin, transition) bound on the borrow cone's [`ArrivalEvent`] set.
/// Census 2026-12-01 (`borrow_cone_census_*`, `docs/results.md`
/// `sta-borrow-event-prop` entry): max events per `(pin, pol)` is 4 on
/// `latch_parasitic` (zero-wire and SPEF identical) and 8 on `latchscale`
/// s1 — `max(8, next_pow2(4)) = 8`, no slot exceeds the cap on either
/// fixture, so pruning never fires in the regression matrix. The
/// per-field keep-set in [`merge_event`] retains every extreme the
/// scalar borrow merge consumes — unconditionally only for `cap >= 6`;
/// capped-vs-uncapped equality is enforced by the cap-retention test.
/// `usize::MAX` disables pruning (census runs).
const EVENT_CAP: usize = 8;

/// One launch's arrival at a borrow-cone pin, per transition. `origin` is
/// the seed ordinal (port seeds, then launch seeds, then latch seeds —
/// see `eval_seed_events`); it distinguishes startpoints that share
/// `(par, crpr, dom)` masks. Both corners are carried because latch
/// hold/setup scoring is per-path on both sides; a borrow arc fills only
/// the `*_max` half (`arrival_min`/`dly_min` stay at the unreached
/// sentinels), exactly like the scalar merge. Sentinels mirror
/// `PinTimingState`: `arrival_min`/`dly_min` unreached = `+INF`,
/// `arrival_max`/`dly_max` unreached = `-INF`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrivalEvent {
    pub origin: u32,
    /// `RISE` | `FALL` — the transition at this pin.
    pub pol: u8,
    pub arrival_max: f32,
    pub arrival_min: f32,
    pub dly_max: f32,
    pub dly_min: f32,
    pub slew_max: f32,
    pub slew_min: f32,
    pub par_max: u8,
    pub par_min: u8,
    pub crpr_max: u8,
    pub crpr_min: u8,
    pub dom_max: u8,
    pub dom_min: u8,
}

/// `(field accessor, keep-the-max?)` pair for `merge_event`'s forced
/// keep-set and the cap-retention census check.
type EventFieldPick = (fn(&ArrivalEvent) -> f32, bool);

/// Insert `e` into a pin's event list: same-`(origin, pol)` arrivals merge
/// per-corner extremes (one startpoint keeps its worst arrival per corner,
/// OpenSTA's per-vertex-per-path reduction); different origins never merge.
/// Mask fields track the arrival extreme that set them — a strictly better
/// arrival replaces the masks, an equal one unions them, mirroring
/// [`PinTimingState::merge`]. Borrow re-anchoring makes same-origin events
/// carry different masks (a latch-open launch vs the data path's own
/// domain), so first-wins masks would pair one path's arrival with another
/// path's launch identity.
/// `cap` bounds the per-`pol` count; `usize::MAX` disables pruning (the
/// census runs uncapped). Overflow keeps the arg-extreme event of each of
/// `{arrival, dly, slew} × {max, min}` — every extreme the scalar borrow
/// merge can consume — then fills remaining slots by
/// `(arr_max desc, arr_min asc, slew_max desc, slew_min asc, origin asc)`
/// with `f32::total_cmp`, so reruns are bit-stable. The unconditional
/// all-six-extremes retention holds only for `cap >= 6`; for smaller caps
/// the keep-set is truncated in construction order — the field picks in
/// `{arrival_max, arrival_min, dly_max, dly_min, slew_max, slew_min}`
/// order, then ranked-fill entries — so arrival extremes outrank delay
/// extremes outrank slew extremes.
fn merge_event(events: &mut Vec<ArrivalEvent>, e: ArrivalEvent, cap: usize) {
    if let Some(x) = events
        .iter_mut()
        .find(|x| x.origin == e.origin && x.pol == e.pol)
    {
        if e.arrival_max > x.arrival_max {
            x.arrival_max = e.arrival_max;
            x.par_max = e.par_max;
            x.crpr_max = e.crpr_max;
            x.dom_max = e.dom_max;
        } else if e.arrival_max == x.arrival_max {
            x.par_max |= e.par_max;
            x.crpr_max |= e.crpr_max;
            x.dom_max |= e.dom_max;
        }
        if e.arrival_min < x.arrival_min {
            x.arrival_min = e.arrival_min;
            x.par_min = e.par_min;
            x.crpr_min = e.crpr_min;
            x.dom_min = e.dom_min;
        } else if e.arrival_min == x.arrival_min {
            x.par_min |= e.par_min;
            x.crpr_min |= e.crpr_min;
            x.dom_min |= e.dom_min;
        }
        x.dly_max = x.dly_max.max(e.dly_max);
        x.dly_min = x.dly_min.min(e.dly_min);
        x.slew_max = x.slew_max.max(e.slew_max);
        x.slew_min = x.slew_min.min(e.slew_min);
        return;
    }
    events.push(e);
    if cap == usize::MAX {
        return;
    }
    let pol = e.pol;
    let slot: Vec<usize> = events
        .iter()
        .enumerate()
        .filter_map(|(i, x)| (x.pol == pol).then_some(i))
        .collect();
    if slot.len() <= cap {
        return;
    }
    // Forced keep-set: the arg-extreme event of each per-corner field
    // (dedup by index, at most six). Ties keep the earliest-inserted event.
    let picks: [EventFieldPick; 6] = [
        (|e| e.arrival_max, true),
        (|e| e.arrival_min, false),
        (|e| e.dly_max, true),
        (|e| e.dly_min, false),
        (|e| e.slew_max, true),
        (|e| e.slew_min, false),
    ];
    let mut keep: Vec<usize> = Vec::with_capacity(6);
    for (pick, want_max) in picks {
        let mut best = slot[0];
        for &i in &slot[1..] {
            let ord = pick(&events[i]).total_cmp(&pick(&events[best]));
            if (want_max && ord == std::cmp::Ordering::Greater)
                || (!want_max && ord == std::cmp::Ordering::Less)
            {
                best = i;
            }
        }
        if !keep.contains(&best) {
            keep.push(best);
        }
    }
    // Fill the remaining slots by the deterministic ranking.
    let mut ranked = slot.clone();
    ranked.sort_by(|&a, &b| {
        let (x, y) = (&events[a], &events[b]);
        y.arrival_max
            .total_cmp(&x.arrival_max)
            .then_with(|| x.arrival_min.total_cmp(&y.arrival_min))
            .then_with(|| y.slew_max.total_cmp(&x.slew_max))
            .then_with(|| x.slew_min.total_cmp(&y.slew_min))
            .then_with(|| x.origin.cmp(&y.origin))
    });
    for &i in &ranked {
        if keep.len() >= cap {
            break;
        }
        if !keep.contains(&i) {
            keep.push(i);
        }
    }
    // `cap` is a hard bound for every value: with `cap < 6` the forced
    // keep-set alone can exceed it, so truncate in construction order —
    // the six field picks first (arrival extremes before delay before
    // slew), then ranked-fill entries.
    keep.truncate(cap);
    // `keep` holds absolute indices; events of the other polarity survive.
    let mut idx = 0usize;
    events.retain(|e| {
        let keep_it = e.pol != pol || keep.contains(&idx);
        idx += 1;
        keep_it
    });
}

/// Event analogue of [`sink_state_with_wire`]: shift one launch's event by
/// the net's wire delay and slew degradation at sink `pin_idx`, on the
/// event's own transition. A `None` wire leaves the event untouched, the
/// same early return the scalar takes.
fn shift_event_wire(
    e: &mut ArrivalEvent,
    wire: Option<&[Vec<f32>; 2]>,
    pin_idx: u32,
    is_port: bool,
    sdc: &Sdc,
) {
    let Some(wire) = wire else { return };
    let pol = e.pol as usize;
    let elmore = wire[pol][pin_idx as usize];
    let degrade = WIRE_SLEW_FACTOR * elmore;
    if is_port {
        let delay = std::f32::consts::LN_2 * elmore;
        let late = delay * sdc.derate(true, DERATE_NET, false, pol);
        let early = delay * sdc.derate(false, DERATE_NET, false, pol);
        e.arrival_max += late;
        e.arrival_min += early;
        e.dly_max += late;
        e.dly_min += early;
        e.slew_max += degrade;
        e.slew_min += degrade;
    } else {
        let late = elmore * sdc.derate(true, DERATE_NET, false, pol);
        let early = elmore * sdc.derate(false, DERATE_NET, false, pol);
        e.arrival_max += late;
        e.arrival_min += early;
        e.dly_max += late;
        e.dly_min += early;
        e.slew_max = e.slew_max.hypot(degrade);
        e.slew_min = e.slew_min.hypot(degrade);
    }
}

/// One endpoint's reported check per corner. The `max_*`/`min_*` fields are
/// `None` when the corner produced no check — a `set_output_delay` anchored
/// on one corner only times that corner (measured `t2_clkcor2`); `None`
/// serializes as `null` in `--sta-json` and the scenario goldens.
#[derive(Clone, Debug, Serialize)]
pub struct EndpointReport {
    pub pin: String,
    pub max_arr_ns: Option<f32>,
    pub max_req_ns: Option<f32>,
    pub max_slack_ns: Option<f32>,
    pub max_slew_ns: Option<f32>,
    pub min_arr_ns: Option<f32>,
    pub min_req_ns: Option<f32>,
    pub min_slack_ns: Option<f32>,
    pub min_slew_ns: Option<f32>,
    /// Worst slack over *all* of the endpoint's checks in the corner — a
    /// port anchored on several `-clock`s produces one check per path
    /// group, but OpenSTA's endpoint table reports only the last group's
    /// while `worst_slack`/`total_negative_slack` span them all
    /// (`t2_clkcor2` `yb`). Drives wns/tns/violations; never serialized.
    #[serde(skip)]
    pub(crate) worst_max_slack_ns: Option<f32>,
    #[serde(skip)]
    pub(crate) worst_min_slack_ns: Option<f32>,
    /// `dom` of the reported candidate (picked `max` `Worst`, `min`'s as
    /// fallback) — `None` when the reported check has no clock anchor.
    /// Drives `domains`/`slack_histogram`; never serialized.
    #[serde(skip)]
    pub(crate) domain_row: Option<usize>,
    /// `sdc.clocks[row].period_ns` at `domain_row`, carried so
    /// `merge_corner_reports` can bucket without an `Sdc`.
    #[serde(skip)]
    pub(crate) domain_period_ns: Option<f32>,
}

/// What kind of timing endpoint an [`SkippedEndpoint`] was.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndpointKind {
    /// Register data or asynchronous set/reset check.
    Check,
    /// Clock-gate enable check.
    ClockGate,
    /// Top-level output port.
    OutputPort,
    /// `min_pulse_width` check on a clock pin.
    MinPulseWidth,
    /// `minimum_period` check on a clock pin.
    MinPeriod,
}

/// Which half of the clock period a `min_pulse_width` check bounds. The names
/// mirror OpenSTA's `(high)`/`(low)` row suffix in `report_pulse_width_checks`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PulseEdge {
    /// High pulse: the width between the rising and the next falling arrival.
    High,
    /// Low pulse: the width between the falling and the next rising arrival.
    Low,
}

/// One evaluated `min_pulse_width` check — a separate report family from
/// `endpoints`, matching OpenSTA where pulse checks never enter
/// `find_timing_paths`, `worst_slack`, or `total_negative_slack` (measured:
/// `viol.sdc` reports 9 violated rows while `tns_min` stays 0.0).
#[derive(Clone, Debug, Serialize)]
pub struct PulseWidthCheckReport {
    pub pin: String,
    pub edge: PulseEdge,
    /// Liberty constraint-table bound for this pulse direction.
    pub required_ns: f32,
    /// Measured pulse width: the smaller of the early and late arrival-pair
    /// widths (OpenSTA picks the narrower pulse).
    pub actual_ns: f32,
    /// `actual_ns - required_ns` (negative = violated), the report column.
    pub slack_ns: f32,
}

/// One evaluated `minimum_period` row — an independent report family
/// like `pulse_width_checks`: never enters `endpoints`, WNS/TNS,
/// setup/hold violation counts, or critical paths (measured
/// `sta_edge/min_period`).
#[derive(Clone, Debug, Serialize)]
pub struct MinPeriodCheckReport {
    pub pin: String,
    /// The check pin's clock-domain period — the SDC `create_clock`
    /// period. Uncertainty, propagated clock delay, input slews and
    /// derates do not enter (measured: `viol_unc` ≡ `viol_nounc` ≡
    /// `viol_prop` row-for-row).
    pub actual_ns: f32,
    /// Selected Liberty bound: scalar `rise_constraint` of the
    /// winning arc, else the pin-level `min_period` attribute.
    pub required_ns: f32,
    /// `actual_ns - required_ns`; negative = violated.
    pub slack_ns: f32,
}

/// Why an endpoint candidate produced no check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    /// The check lacks a clock pin or a late/early arc pair.
    IncompleteCheck,
    /// The check's or clock gate's clock pin never received a clock edge
    /// (propagated clock only). `related` names the clock pin.
    NoClock,
    /// The endpoint pin itself never received a data arrival. `related` names the
    /// net driver to inspect next, or is `None` when the net has no driver.
    NoPath,
    /// The endpoint's net driver is a cell that produces no timed arrival: either it
    /// has no Liberty mapping at all, or its Liberty cell declares no timing arcs
    /// (constants such as `conb`, taps, fillers). `related` names the driver. This is
    /// the benign `NoPath` subcase behind most real-design unreached endpoints.
    UntimedDriver,
    /// The endpoint pin was reached but none of its arrived transitions had a
    /// usable NLDM constraint table, so no setup/hold bound could be evaluated.
    NoConstraintTable,
    /// An arrival extreme tying this endpoint was launched on a different
    /// clock domain than the capture and no edge pair exists in the search
    /// window — defensive; commensurate grids always pair. `related` names
    /// the launch and capture clocks.
    CrossDomain,
    /// An arrival extreme tying this endpoint was launched by a register
    /// whose clock pin sits on no declared clock net — the edge-0 clk->Q
    /// launch OpenSTA applies for `-to` delay checks (`t2_u2`) while
    /// dropping the ordinary clock check entirely (`t2_u1`). `related`
    /// names the capture clock; the launch side reads `<undeclared>`.
    UndeclaredLaunch,
    /// The pin's clock-domain annotation is absent (`u8::MAX`), so no
    /// period exists to compare against — never falls back to the
    /// first SDC clock or `sdc.period_ns()`.
    NoClockDomain,
}

/// One endpoint candidate that produced no check, with the pin and the reason.
/// `skipped_endpoints` holds one entry per `incomplete_checks` +
/// `unreached_endpoints` + `cross_domain_endpoints` count.
#[derive(Clone, Debug, Serialize)]
pub struct SkippedEndpoint {
    /// Endpoint pin name (`inst/pin` for cell pins, port name for top-level pins).
    pub pin: String,
    pub kind: EndpointKind,
    pub reason: SkipReason,
    /// Context pin or description: the unreached clock pin for `NoClock`, the net
    /// driver for `NoPath`/`UntimedDriver`, the missing piece for `IncompleteCheck`.
    pub related: Option<String>,
}

/// Inputs and checks the analysis left out, counted per category, with the totals they are a
/// share of. A non-zero count means the report is missing timing that the design has.
#[derive(Clone, Debug, Default, Serialize)]
pub struct SkipReport {
    /// Instances that have no Liberty cell mapping (`design.cell_lib_ids[c]` is `None`).
    pub unmapped_cells: usize,
    /// Latch instances whose enable pin does not resolve (`latch_enable` finds no
    /// `setup_*` check): every one of their arcs is dropped, counted per `TimingType` in
    /// `latch_arcs_dropped`.
    pub unmodelled_latch_cells: usize,
    /// Arcs that have no model on non-latch cells, by `TimingType` name.
    pub unsupported_arcs: BTreeMap<String, usize>,
    /// Recognised Liberty check-arc types the endpoint model defers: `non_seq_*`,
    /// `preserve` and async `clear`/`preset`. They constrain a
    /// pin rather than propagate data, so they add endpoints outside the modelled set
    /// instead of altering arrivals. Counted here and shown in the summary; like the
    /// design rules they are exempt from `--strict` (see `is_clean`), because dropping a
    /// check arc cannot change the arrival or slack of an endpoint the model does report.
    /// `min_pulse_width` used to count here; it is now an evaluated check family
    /// reported under `StaReport::pulse_width_checks` — though an arc whose pin is
    /// off the clock network still lands here, as does an arc on a
    /// non-sequential cell (OpenSTA rows pulse checks on sequential cells
    /// only). `three_state_*` also left this map
    /// in v0.2.11: OpenSTA propagates both arcs as delay edges.
    pub recognized_check_arcs: BTreeMap<String, usize>,
    /// Arcs that have no model on latch cells, by `TimingType` name: anything that is
    /// neither a modelled check, the opening edge arc, a `D -> Q` transparent arc nor a
    /// deferred check arc (those count in `recognized_check_arcs` on every cell kind).
    pub latch_arcs_dropped: BTreeMap<String, usize>,
    /// Arcs whose related or target pin does not resolve on the instance.
    pub unresolved_arcs: usize,
    /// Register checks without a clock or without a late/early arc pair.
    pub incomplete_checks: usize,
    /// Checks and outputs that no polarity of a path reached.
    pub unreached_endpoints: usize,
    /// Endpoints whose launch domain differs from their capture domain and
    /// could not be paired — named in `skipped_endpoints` with reason
    /// `CrossDomain`; defensive (every committed scenario pairs).
    pub cross_domain_endpoints: usize,
    /// Endpoints reached only by an unclocked register's edge-0 launch —
    /// OpenSTA produces no ordinary check there (`t2_u1`), so they are
    /// named with reason `UndeclaredLaunch` rather than reported.
    pub undeclared_endpoints: usize,
    /// Per-endpoint detail for every `incomplete_checks` +
    /// `unreached_endpoints` + `cross_domain_endpoints` skip: which pin
    /// produced no check and why.
    pub skipped_endpoints: Vec<SkippedEndpoint>,
    /// Clock nets driven by a cell output (buffered or gated clock). Counted only for nets
    /// the active clock model does not propagate: all of them under the ideal clock, and the
    /// unreached ones under `set_propagated_clock`.
    pub cell_driven_clock_nets: usize,
    /// `set_driving_cell` rules whose cell or pin does not resolve in the Liberty library; the
    /// port falls back to `set_input_transition`.
    pub unresolved_driving_cells: usize,
    /// Arcs of all Liberty-mapped cell instances, the denominator for the arc share. Unmapped
    /// cells have no Liberty arcs to count, so their arcs are outside this total.
    pub total_arcs: usize,
    /// Endpoint candidates (constrained pins, clock-gate enables, output ports,
    /// `min_pulse_width` check rows and `minimum_period` check rows), the
    /// denominator for the endpoint share.
    pub total_endpoints: usize,
    /// SDC options accepted but not applied (`-lib_cell`, `-pin`), by flag.
    pub sdc_ignored_options: BTreeMap<String, usize>,
    /// SDC commands accepted but not applied to the timing model, by command name.
    pub sdc_ignored_commands: BTreeMap<String, usize>,
    /// Top-level SDC commands evaluated while parsing, the denominator for `sdc_ignored_options`.
    pub sdc_commands: usize,
    /// Endpoint candidates removed entirely by `set_false_path` (every
    /// signature class covering them was dropped). Exempt from `is_clean`
    /// like design rules: the exception is applied, not skipped.
    pub false_path_endpoints: usize,
    /// Endpoint candidates an applicable `set_multicycle_path` could not
    /// shift because their kind has no rigid required-time model (latch-D
    /// checks and clock-gate enables). They keep their unshifted slack.
    pub unsupported_multicycle_endpoints: usize,
    /// Endpoint candidates a covering `set_max_delay`/`set_min_delay` could
    /// not replace because the endpoint kind is outside the supported set
    /// (output ports, clock-gate enables, latch-D and async recovery/removal
    /// checks). They keep their ordinary clock-check values — loudly partial.
    pub unsupported_path_delay_endpoints: usize,
    /// `-from`/`-to` selector sides that resolved to no launch source or no
    /// endpoint, plus bare selector names matching nothing — and `-to`
    /// objects that resolve but cannot be an endpoint (a non-output port,
    /// a non-endpoint pin), the counted form of OpenSTA's `STA-1551
    /// ... is not a valid endpoint` warnings (`t2_toinv`).
    pub unresolved_exception_selectors: usize,
    /// `set_load` `get_nets` names that do not resolve in the design (OpenSTA
    /// warns per missing name and applies the rest — `ld_badnet`), plus net
    /// annotations the parasitic path cannot honour: the measured net
    /// annotation replaces the net's wire capacitance, which the distributed
    /// RC model does not represent, so under `NetParasitics` every selected
    /// net counts here instead of being approximated.
    pub unresolved_load_selectors: usize,
    /// `minimum_period` shapes outside the measured self-related scalar
    /// model, by shape key (`non_sequential_carrier`, `non_self_related`,
    /// `non_scalar_constraint`, `unresolved_pin`). Counted loudly —
    /// never evaluated with invented semantics — and non-empty fails
    /// `is_clean`, same contract as `unsupported_arcs` (unlike
    /// `recognized_check_arcs`, which is exempt: an unevaluated
    /// min-period shape can hide a row OpenSTA reports).
    pub min_period_unsupported: BTreeMap<String, usize>,
}

impl SkipReport {
    /// Each non-zero category as `name=count`; arc maps are listed by timing type.
    pub fn nonzero(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (name, map) in [
            ("unsupported_arcs", &self.unsupported_arcs),
            ("recognized_check_arcs", &self.recognized_check_arcs),
            ("latch_arcs_dropped", &self.latch_arcs_dropped),
            ("min_period_unsupported", &self.min_period_unsupported),
            ("sdc_ignored_options", &self.sdc_ignored_options),
            ("sdc_ignored_commands", &self.sdc_ignored_commands),
        ] {
            if !map.is_empty() {
                let by_kind: Vec<String> = map.iter().map(|(t, n)| format!("{t}={n}")).collect();
                out.push(format!("{name}[{}]", by_kind.join(", ")));
            }
        }
        for (name, count) in [
            ("unmapped_cells", self.unmapped_cells),
            ("unmodelled_latch_cells", self.unmodelled_latch_cells),
            ("unresolved_arcs", self.unresolved_arcs),
            ("incomplete_checks", self.incomplete_checks),
            ("unreached_endpoints", self.unreached_endpoints),
            ("cross_domain_endpoints", self.cross_domain_endpoints),
            ("undeclared_endpoints", self.undeclared_endpoints),
            ("cell_driven_clock_nets", self.cell_driven_clock_nets),
            ("unresolved_driving_cells", self.unresolved_driving_cells),
            (
                "unsupported_multicycle_endpoints",
                self.unsupported_multicycle_endpoints,
            ),
            (
                "unsupported_path_delay_endpoints",
                self.unsupported_path_delay_endpoints,
            ),
            (
                "unresolved_exception_selectors",
                self.unresolved_exception_selectors,
            ),
            (
                "unresolved_load_selectors",
                self.unresolved_load_selectors,
            ),
        ] {
            if count > 0 {
                out.push(format!("{name}={count}"));
            }
        }
        out
    }

    /// Arcs that never entered the timing graph: unresolved pins, unmodelled or
    /// deferred-from-endpoint timing, and latch arcs. Deferred check arcs count here
    /// even though `is_clean` exempts them, so the skipped share stays honest.
    pub fn arcs_skipped(&self) -> usize {
        self.unresolved_arcs
            + self.unsupported_arcs.values().sum::<usize>()
            + self.recognized_check_arcs.values().sum::<usize>()
            + self.latch_arcs_dropped.values().sum::<usize>()
            + self.min_period_unsupported.values().sum::<usize>()
    }

    /// Endpoint candidates that produced no check: incomplete pairs, unreached
    /// pins, undeclared launches, or unpairable cross-domain deferrals.
    pub fn endpoints_skipped(&self) -> usize {
        self.incomplete_checks
            + self.unreached_endpoints
            + self.cross_domain_endpoints
            + self.undeclared_endpoints
    }

    /// True when the run left nothing out. Two kinds of skip are exempt because they cannot
    /// change a compared number: SDC design-rule commands (`set_max_*`) and
    /// `set_fanout_load` — OpenSTA accepts it but warns it is unsupported (STA-0461)
    /// and applies nothing, so ignoring it reproduces the reference — and
    /// `recognized_check_arcs`, recognised Liberty check arcs deferred from
    /// the endpoint model — they add checks outside the reported endpoint set rather than
    /// altering an arrival or slack the report does produce — and `undeclared_endpoints`,
    /// unclocked launches OpenSTA drops from the endpoint table too (`t2_u1`), so the
    /// named skip changes no compared number. All stay visible in the
    /// summary; `--strict` only fails on skips that can make a reported number wrong.
    pub fn is_clean(&self) -> bool {
        const DESIGN_RULES: [&str; 4] = [
            "set_max_transition",
            "set_max_capacitance",
            "set_max_fanout",
            "set_fanout_load",
        ];
        self.unmapped_cells == 0
            && self.unmodelled_latch_cells == 0
            && self.unresolved_arcs == 0
            && self.incomplete_checks == 0
            && self.unreached_endpoints == 0
            && self.cross_domain_endpoints == 0
            && self.cell_driven_clock_nets == 0
            && self.unresolved_driving_cells == 0
            && self.unsupported_multicycle_endpoints == 0
            && self.unsupported_path_delay_endpoints == 0
            && self.unresolved_exception_selectors == 0
            && self.unresolved_load_selectors == 0
            && self.unsupported_arcs.is_empty()
            && self.latch_arcs_dropped.is_empty()
            && self.min_period_unsupported.is_empty()
            && self.sdc_ignored_options.is_empty()
            && self
                .sdc_ignored_commands
                .keys()
                .all(|k| DESIGN_RULES.contains(&k.as_str()))
    }
}

/// Which timing corner a [`CriticalPath`] was reported on: `Max` is the
/// setup/late side, `Min` the hold/early side — the same `max_*`/`min_*`
/// naming as the rest of the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PathCorner {
    Max,
    Min,
}

/// How a [`PathStage`]'s pin was reached from the previous stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PathEdge {
    /// Register/latch clock pin (or latch enable) — the path's launch anchor,
    /// carrying the seeded/propagated clock arrival as both delay and arrival.
    Clock,
    /// Latch enable pin of a `LatchOpen` launch (a data-clock pin, not a flop CK).
    LatchOpen,
    /// Top-level input port launch anchor: one stage folding clock latency,
    /// edge offset, `set_input_delay` and the driving-cell/wire delay.
    Port,
    /// `set_*_delay -from get_pins` segment-check startpoint.
    Pin,
    /// Combinational or `clk -> Q` cell arc (`driver_response` delay, derated).
    CellArc,
    /// Net traversal driver -> sink (Elmore wire delay; `ln2 * Elmore` for a
    /// port-driven net; 0 under the zero-wire model).
    Net,
}

/// Transition at a [`PathStage`]'s pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PathTransition {
    Rise,
    Fall,
}

impl PathTransition {
    fn of(pol: usize) -> Self {
        if pol == RISE {
            Self::Rise
        } else {
            Self::Fall
        }
    }
}

/// One ordered stage of a [`CriticalPath`], from the launch anchor to the
/// endpoint pin.
#[derive(Clone, Debug, Serialize)]
pub struct PathStage {
    /// `inst/pin` for cell pins, bare port name for top-level pins.
    pub pin: String,
    pub edge: PathEdge,
    pub transition: PathTransition,
    /// This stage's own delay contribution in ns: the derated cell-arc or
    /// wire delay (a latch `D -> Q` borrow stage folds the borrow clamp into
    /// this value), or the launch/external anchor value for `clock`/`port`.
    /// `arrival_ns` always equals the previous stage's `arrival_ns` plus
    /// `delay_ns`.
    pub delay_ns: f32,
    /// Cumulative arrival at `pin`, ns — the recorded state extreme.
    pub arrival_ns: f32,
    /// Recorded pin slew; `null` where unreached.
    pub slew_ns: Option<f32>,
}

/// One worst-slack startpoint -> endpoint trace (`--paths` / `critical_paths`).
#[derive(Clone, Debug, Serialize)]
pub struct CriticalPath {
    pub corner: PathCorner,
    /// Register cell name, input port, or `-from` pin.
    pub startpoint: String,
    /// Launch clock name when the startpoint has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub startpoint_clock: Option<String>,
    /// Check pin (`inst/pin`) or output port name.
    pub endpoint: String,
    /// Capture clock name when the endpoint has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capture_clock: Option<String>,
    /// The reported check values, not re-derived from the stages:
    /// `data_arrival_ns` can sit a period off the last stage's `arrival_ns`
    /// on a realigned hold/cross-domain path (see `docs/e9-reporting.md`).
    pub data_arrival_ns: f32,
    pub required_ns: f32,
    pub slack_ns: f32,
    /// Ordered launch -> endpoint; `stages[0]` is the clock/port/pin anchor.
    pub stages: Vec<PathStage>,
    /// Honest record of anything untraceable: an un-traced predecessor
    /// (named pin), an ambiguous launch anchor, an undeclared launch, a
    /// `-from` pin segment start, a union-state trace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// One clock domain's slack roll-up. `clock` is the `create_clock` name;
/// `null` marks the unattributed row (endpoints whose reported check has
/// no clock anchor — internal delay-check leaves, unclocked captures).
#[derive(Clone, Debug, Serialize)]
pub struct DomainSummary {
    pub clock: Option<String>,
    /// Endpoints whose *reported* check anchors on this domain.
    pub endpoints: u32,
    /// Same folds as `StaReport`'s globals, over this row's subset:
    /// min(`worst_max_slack_ns`), Σ min(0, `worst_max_slack_ns`), and the
    /// hold-side twins. `wns` is `INFINITY` on an empty row (serializes
    /// as `null`, same convention as the globals).
    pub wns_max_ns: f32,
    pub tns_max_ns: f32,
    pub wns_min_ns: f32,
    pub tns_min_ns: f32,
    pub setup_violations: u32,
    pub hold_violations: u32,
}

/// Slack bucket key of `slack_histogram`: the endpoint's
/// `worst_max_slack_ns` expressed as a fraction of its capture period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SlackBucketKind {
    /// `s < 0` — count equals `setup_violations` by construction.
    Negative,
    /// `0 <= s < 0.2 * P`
    #[serde(rename = "p0_to_20")]
    P0To20,
    /// `0.2 * P <= s <= 0.5 * P` — the 0.5 boundary lands here.
    #[serde(rename = "p20_to_50")]
    P20To50,
    /// `s > 0.5 * P`
    #[serde(rename = "over_50")]
    Over50,
    /// No period reference (`domain_period_ns` is `None`) or no max-side
    /// candidate to bucket.
    NoPeriod,
}

#[derive(Clone, Debug, Serialize)]
pub struct SlackBucket {
    pub bucket: SlackBucketKind,
    pub count: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct StaReport {
    pub wns_max_ns: f32,
    pub tns_max_ns: f32,
    pub wns_min_ns: f32,
    pub tns_min_ns: f32,
    /// Endpoints whose worst setup (max) slack is negative.
    pub setup_violations: u32,
    /// Endpoints whose worst hold (min) slack is negative.
    pub hold_violations: u32,
    pub endpoints: Vec<EndpointReport>,
    /// Evaluated `min_pulse_width` checks, one row per (check pin, pulse
    /// direction with a constraint table). Sorted by pin name, `High` first.
    pub pulse_width_checks: Vec<PulseWidthCheckReport>,
    /// Evaluated `minimum_period` rows, sorted by pin name — separate
    /// from `pulse_width_checks` and `endpoints` (measured
    /// `sta_edge/min_period` semantics; see `docs/e3-sta.md`).
    pub min_period_checks: Vec<MinPeriodCheckReport>,
    /// Worst-`--paths` startpoint -> endpoint traces per corner; absent from
    /// JSON when empty — either `--paths` was not passed or no endpoint
    /// produced a trace. `merge_corner_reports` keeps setup's `max` rows and
    /// hold's `min` rows.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub critical_paths: Vec<CriticalPath>,
    /// One row per `sdc.clocks` entry, in file order, plus a trailing
    /// `clock: null` row iff any endpoint is unattributed. Empty array
    /// when no clocks are declared.
    #[serde(default)]
    pub domains: Vec<DomainSummary>,
    /// Worst max-slack distribution over `endpoints`, bucketed by share
    /// of the capture period. Always all five buckets, `Negative` first,
    /// `NoPeriod` last; counts sum to `endpoints.len()`.
    #[serde(default)]
    pub slack_histogram: Vec<SlackBucket>,
    pub skipped: SkipReport,
}

struct Context<'a> {
    design: &'a DesignDb,
    lib: &'a LibDb,
    sdc: &'a Sdc,
    parasitics: Option<&'a NetParasitics>,
    /// Driving-point pi model of every net with parasitics, per output transition.
    pi_models: Vec<Option<[PiModel; 2]>>,
    /// `set_load` wire-capacitance override per net (measured OpenSTA
    /// semantics: the annotation *replaces* the net's wire capacitance,
    /// last-wins per net, additive to pin capacitance). Empty under
    /// `NetParasitics` — the override cannot be injected into the distributed
    /// RC model, so those nets count as `unresolved_load_selectors` instead.
    net_wire_loads: Vec<Option<f32>>,
}

impl Context<'_> {
    fn pin_name(&self, pin: PinId) -> String {
        let p = pin.0 as usize;
        let name = self.design.strings.resolve(self.design.pin_names[p]);
        match self.design.pin_cells[p] {
            Some(cell) => {
                let cell_name = self
                    .design
                    .strings
                    .resolve(self.design.cell_names[cell.0 as usize]);
                format!("{cell_name}/{name}")
            }
            None => name.to_string(),
        }
    }

    fn port_name(&self, pin: PinId) -> &str {
        self.design
            .strings
            .resolve(self.design.pin_names[pin.0 as usize])
    }

    /// Capacitance of one pin of a net for one transition. Zero-wire mode has no wire capacitance,
    /// only sink pins and port loads. A tristate driver pin keeps its capacitance
    /// on the net — OpenSTA loads it for the arcs driving it too
    /// (`sta_edge/check_arcs`, ebufn_1 Z on net z1).
    fn sink_cap(&self, pin: PinId, pol: usize) -> f32 {
        let p = pin.0 as usize;
        match (self.design.pin_cells[p], self.design.pin_lib_pins[p]) {
            (None, _) if !self.design.pin_is_driver[p] => {
                self.sdc.output_load_pf(self.port_name(pin))
            }
            (None, _) => 0.0,
            (Some(_), Some(lp)) => {
                let lib_pin = &self.lib.pins[lp.0 as usize];
                if self.design.pin_is_driver[p] && !lib_pin.is_tristate {
                    return 0.0;
                }
                if pol == RISE {
                    lib_pin.cap_rise
                } else {
                    lib_pin.cap_fall
                }
            }
            (Some(_), None) => 0.0,
        }
    }

    /// Total capacitance on the net driven by an output pin for one output transition.
    fn net_load(&self, net: NetId, pol: usize) -> f32 {
        // A `set_load` net annotation replaces the net's wire capacitance
        // (measured: an SPEF wire cap is overridden, not summed).
        let wire = self.net_wire_loads[net.0 as usize].unwrap_or_else(|| {
            self.parasitics
                .and_then(|par| par.net(net))
                // A lumped (dead-pin) net charges no wire capacitance at all:
                // OpenSTA's fallback load is the pin-capacitance sum only —
                // measured `report_dcalc` `total_output_net_capacitance` on
                // `gcd.guide.ours.spef` `_332_`/`_284_` equals Σ pin caps to
                // 6 digits while `*D_NET` carries the full wire cap.
                .map_or(0.0, |t| {
                    if t.lumped {
                        0.0
                    } else {
                        // A dead island's caps never enter the pi model, so
                        // they never load the driver either.
                        t.total_wire_cap_pf - t.dead_wire_cap_pf
                    }
                })
        });
        // Dead pins still contribute their pin capacitance: on a lumped net
        // the whole pin-cap sum is OpenSTA's load, and on a pi/elmore net
        // the pi model (not this sum) drives the cell lookup — the only
        // place a dead pin cap leaks through is the `set_driving_cell`
        // port path, which was left unprobed (≤ one pin cap).
        wire + self
            .design
            .net_pins(net)
            .iter()
            .map(|&pin| self.sink_cap(pin, pol))
            .sum::<f32>()
    }

    /// `(slew, delay)` at an input port, per output transition (RISE, FALL). A
    /// `set_driving_cell` rule makes the port behave like the driver cell's output pin: the
    /// worst slew and delay over the cell's combinational arcs into the named pin. Slew is
    /// evaluated at the rule's input transition and the net load; delay uses the source
    /// transition's table at zero load — for an inverting driver the output rise is the
    /// cell's fall delay, and the ideal driver does not see the net's load. This measured
    /// closest to OpenSTA (worst residual ~0.7 ps on `inv_2`, ~10 ps on `inv_16`). Without a
    /// rule, `set_input_transition` applies and the delay is zero.
    /// `(slew_max, slew_min, early_delay, late_delay)` per output transition. The delay is
    /// the worst arc delay derated by its **source** transition — `-rise`/`-fall` derates
    /// select the transition entering the arc, which differs from the output transition on
    /// inverting drivers (measured on OpenSTA). Slew extremes are taken across source
    /// transitions independently of the delay pairing.
    fn port_drive(&self, pin: PinId, skipped: &mut SkipReport) -> [(f32, f32, f32, f32); 2] {
        let port = self.port_name(pin);
        let fallback = || {
            let t = self.sdc.input_transition_ns(port);
            [(t, t, 0.0, 0.0), (t, t, 0.0, 0.0)]
        };
        let Some(rule) = self.sdc.driving_cell(port, true) else {
            return fallback();
        };
        let resolved = (|| {
            let cell_sym = self.lib.strings.get(&rule.cell)?;
            let cell_id = *self.lib.cell_by_name.get(&cell_sym)?;
            let cell = &self.lib.cells[cell_id.0 as usize];
            let pin_sym = self.lib.strings.get(&rule.pin)?;
            let pin_idx = self
                .lib
                .cell_pins(cell)
                .iter()
                .position(|p| p.name == pin_sym)?;
            let target = LibPinId((cell.pin_offset + pin_idx as u32) as u16);
            let net = self.design.pin_nets[pin.0 as usize];
            let mut slew_max = [f32::NEG_INFINITY; 2];
            let mut slew_min = [f32::INFINITY; 2];
            // Worst and best raw delay per (output, source) transition pair; derating is
            // applied per source transition below, before the cross-source extreme. The
            // early delay takes the minimum: `arrival_min` must not be inflated by a
            // slower sibling arc (non-unate or multi-input driving cells).
            let mut delay_max = [[f32::NEG_INFINITY; 2]; 2];
            let mut delay_min = [[f32::INFINITY; 2]; 2];
            for i in cell.arc_offset..cell.arc_offset + cell.arc_count as u32 {
                let arc = &self.lib.arcs[i as usize];
                if arc.target_pin != target {
                    continue;
                }
                let related = &self.lib.pins[arc.related_pin.0 as usize];
                if related.dir != PinDir::Input {
                    continue;
                }
                let combinational = matches!(
                    arc.timing_type,
                    TimingType::Combinational
                        | TimingType::CombinationalRise
                        | TimingType::CombinationalFall
                );
                if !combinational {
                    continue;
                }
                for &(src_pol, dst_pol) in polarities(arc.timing_sense) {
                    if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                        || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                    {
                        continue;
                    }
                    let in_slew = if src_pol == RISE {
                        rule.in_trans_rise
                    } else {
                        rule.in_trans_fall
                    };
                    let load = net.map_or(0.0, |n| self.net_load(n, dst_pol));
                    if let Some(table) = delay_tables(arc, dst_pol).1 {
                        let s = eval_nldm_delay_or_slew(table, in_slew, load);
                        slew_max[dst_pol] = slew_max[dst_pol].max(s);
                        slew_min[dst_pol] = slew_min[dst_pol].min(s);
                    }
                    // The driver is ideal: its delay does not see the net's load. The table is
                    // indexed by the source transition — for an inverting driver the output
                    // rise is the cell's fall delay — which measured closest to OpenSTA.
                    if let Some(table) = delay_tables(arc, src_pol).0 {
                        let d = eval_nldm_delay_or_slew(table, in_slew, 0.0);
                        delay_max[dst_pol][src_pol] = delay_max[dst_pol][src_pol].max(d);
                        delay_min[dst_pol][src_pol] = delay_min[dst_pol][src_pol].min(d);
                    }
                }
            }
            let mut out = [(
                f32::NEG_INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ); 2];
            for dst_pol in [RISE, FALL] {
                let mut early = f32::INFINITY;
                let mut late = f32::NEG_INFINITY;
                for src_pol in [RISE, FALL] {
                    if delay_max[dst_pol][src_pol].is_finite() {
                        late = late.max(
                            delay_max[dst_pol][src_pol]
                                * self.sdc.derate(true, DERATE_CELL, false, src_pol),
                        );
                    }
                    if delay_min[dst_pol][src_pol].is_finite() {
                        early = early.min(
                            delay_min[dst_pol][src_pol]
                                * self.sdc.derate(false, DERATE_CELL, false, src_pol),
                        );
                    }
                }
                out[dst_pol] = (slew_max[dst_pol], slew_min[dst_pol], early, late);
            }
            (out[RISE].0.is_finite()
                && out[RISE].1.is_finite()
                && out[RISE].2.is_finite()
                && out[RISE].3.is_finite()
                && out[FALL].0.is_finite()
                && out[FALL].1.is_finite()
                && out[FALL].2.is_finite()
                && out[FALL].3.is_finite())
            .then_some(out)
        })();
        match resolved {
            Some(out) => out,
            None => {
                skipped.unresolved_driving_cells += 1;
                fallback()
            }
        }
    }

    /// Driver delay and output slew for a NLDM arc. With an RC load the table is read at the
    /// effective capacitance of the net's pi model; without one, at the lumped pin and port load.
    fn driver_response(
        &self,
        net: NetId,
        pol: usize,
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
        match &self.pi_models[net.0 as usize] {
            Some(pi) => {
                let raw = |c: f64| {
                    let (d, s) = lumped(c as f32);
                    (d as f64, s as f64)
                };
                // Per-call memo: `solve_dmp` and `driver_waveform_slew` re-read
                // the same table points (bailout, slope and `hi` evaluations).
                let memo = std::cell::RefCell::new(Vec::with_capacity(48));
                let table = super::dmp::memo_table(&memo, &raw);
                let r = solve_dmp(&pi[pol], RD_SCALE, &table);
                let wave_slew = driver_waveform_slew(&pi[pol], &r, &table);
                (r.delay as f32, wave_slew as f32)
            }
            None => lumped(self.net_load(net, pol)),
        }
    }

    /// Elmore wire delay from the driver to every pin of the net, per transition, in `net_pins` order.
    /// OpenSTA's lumped fallback for dead-pin nets delivers no wire delay at
    /// all — dead pins and live pins alike.
    fn wire_delays(&self, net: NetId) -> Option<[Vec<f32>; 2]> {
        let tree = self.parasitics?.net(net)?;
        if tree.lumped {
            let z = || vec![0.0; self.design.net_pins(net).len()];
            return Some([z(), z()]);
        }
        let pins = self.design.net_pins(net);
        let delays = |pol| {
            tree.elmore_ns(
                &pins
                    .iter()
                    .map(|&p| self.sink_cap(p, pol))
                    .collect::<Vec<_>>(),
            )
        };
        Some([delays(RISE), delays(FALL)])
    }

    fn cell_pin_for_lib_pin(
        &self,
        cell: CellId,
        lib_pin: crate::interner::LibPinId,
    ) -> Option<PinId> {
        self.design
            .cell_pins(cell)
            .iter()
            .copied()
            .find(|&p| self.design.pin_lib_pins[p.0 as usize] == Some(lib_pin))
    }
}

struct TimingGraph {
    edges: Vec<ArcEdge>,
    /// CSR adjacency: outgoing edge indices of pin `p` are
    /// `edges_from[edges_from_offsets[p]..edges_from_offsets[p + 1]]`.
    edges_from: Vec<u32>,
    edges_from_offsets: Vec<u32>,
    launches: Vec<LaunchArc>,
    latch_opens: Vec<LatchOpen>,
    latch_info: Vec<LatchInfo>,
    /// `(src, dst)` pin ids of latch `D -> Q` combinational arcs, to `latch_info` indices.
    latch_borrow: BTreeMap<(u32, u32), u32>,
    /// `(enable, clock input, kind)` of clock gates on clock nets (see `gating_enables`).
    /// The clock input is kept so a propagated clock can replace the ideal latency in the
    /// enable's required times.
    gating_enables: Vec<GatingEnable>,
    /// Per net: reached by a register clock pin or by a gated clock output. Such nets keep the ideal
    /// clock latency, so data arriving at a clock gate does not propagate onto them.
    clock_net: Vec<bool>,
    /// Register checks sorted by data pin id.
    checks: Vec<(u32, RegisterCheck)>,
    /// `min_pulse_width` arcs on clock pins of sequential cells, evaluated in
    /// [`eval_pulse_width_checks`]. Non-sequential carriers (clock-gating
    /// cells) are deferred to `recognized_check_arcs` at construction.
    pulse_width_checks: Vec<PulseWidthCheck>,
    /// `minimum_period` candidates on sequential/latch clock pins —
    /// self-related arcs plus the pin-attribute fallback, with the
    /// Liberty bound already selected. Evaluated in
    /// [`eval_min_period_checks`]; shapes outside the measured model are
    /// counted in `SkipReport::min_period_unsupported`.
    min_period_checks: Vec<MinPeriodCheck>,
}

/// `min_pulse_width` arc on a clock pin: one Liberty arc whose
/// `rise_constraint` bounds the high pulse and `fall_constraint` the low
/// pulse — up to two check rows at `pin` (a missing table emits no row,
/// measured on `dlxtn_1`).
#[derive(Clone, Copy, Debug)]
struct PulseWidthCheck {
    pin: PinId,
    lib_arc: u32,
}

/// One `minimum_period` candidate resolved at graph-build time:
/// the check pin plus the Liberty bound selection already applied
/// (scalar winning-arc `rise_constraint`, else the pin attribute).
/// Rows are evaluated later against the pin's clock-domain period.
#[derive(Clone, Copy, Debug)]
struct MinPeriodCheck {
    pin: PinId,
    required_ns: f32,
}

impl TimingGraph {
    /// Indices into `edges` of the combinational arcs leaving `pin`, in scan order.
    fn outgoing(&self, pin: PinId) -> &[u32] {
        let p = pin.0 as usize;
        &self.edges_from
            [self.edges_from_offsets[p] as usize..self.edges_from_offsets[p + 1] as usize]
    }
}

/// Enable pin, opening polarity, and data-setup arc of a latch: the enable is the
/// clock pin of the latch's setup check on D (`dlxtn`: GATE_N, `dlxtp`: GATE). A
/// `setup_rising` check closes the latch at the rising enable edge, so the latch
/// opens on FALL; `setup_falling` latches open on RISE. Latches without a setup
/// check on a pin resolvable on the instance are not modelled.
fn latch_enable(cx: &Context, cell: CellId, lib_cell: &LibCell) -> Option<(PinId, usize, u32)> {
    for i in lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32 {
        let arc = &cx.lib.arcs[i as usize];
        let open_pol = match arc.timing_type {
            TimingType::SetupRising => FALL,
            TimingType::SetupFalling => RISE,
            _ => continue,
        };
        if let Some(pin) = cx.cell_pin_for_lib_pin(cell, arc.related_pin) {
            return Some((pin, open_pol, i));
        }
    }
    None
}

/// Which clock edge a clock-gate enable check is referenced to. OpenSTA 3.0.16 reports
/// AND/NAND gates as "rising clock gating-check end-points" (setup vs the clock rise at
/// the gate input, hold vs the preceding fall) and OR/NOR as "falling" ones with both
/// edges swapped; the distinction is only visible in the Liberty `function` expression,
/// not in the timing arcs (and2/or2 arcs are identical).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum GateKind {
    Rising,
    Falling,
}

/// One clock-gate enable check: `enable` must be stable while `clk_pin` carries the clock.
#[derive(Clone, Copy, Debug)]
struct GatingEnable {
    enable: PinId,
    clk_pin: PinId,
    kind: GateKind,
}

/// Boolean expression of a Liberty `function` attribute, kept only as deep as clock-gate
/// classification needs.
enum FuncExpr<'a> {
    Lit(&'a str, bool),
    And(Vec<FuncExpr<'a>>),
    Or(Vec<FuncExpr<'a>>),
    Not(Box<FuncExpr<'a>>),
}

struct FuncParser<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> FuncParser<'a> {
    fn peek(&mut self) -> Option<u8> {
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        self.b.get(self.pos).copied()
    }

    fn eat(&mut self, c: u8) -> bool {
        if self.peek() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn ident(&mut self) -> Option<&'a str> {
        while self.pos < self.b.len() && self.b[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        let start = self.pos;
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c.is_ascii_alphanumeric() || c == b'_' || c == b'[' || c == b']' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos > start {
            std::str::from_utf8(&self.b[start..self.pos]).ok()
        } else {
            None
        }
    }

    fn parse_expr(&mut self) -> Option<FuncExpr<'a>> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Option<FuncExpr<'a>> {
        let mut v = vec![self.parse_and()?];
        while self.eat(b'|') {
            v.push(self.parse_and()?);
        }
        Some(if v.len() == 1 {
            v.pop().unwrap()
        } else {
            FuncExpr::Or(v)
        })
    }

    fn parse_and(&mut self) -> Option<FuncExpr<'a>> {
        let mut v = vec![self.parse_unary()?];
        while self.eat(b'&') {
            v.push(self.parse_unary()?);
        }
        Some(if v.len() == 1 {
            v.pop().unwrap()
        } else {
            FuncExpr::And(v)
        })
    }

    fn parse_unary(&mut self) -> Option<FuncExpr<'a>> {
        if self.eat(b'!') {
            Some(FuncExpr::Not(Box::new(self.parse_unary()?)))
        } else if self.eat(b'(') {
            let e = self.parse_or()?;
            if self.eat(b')') { Some(e) } else { None }
        } else {
            self.ident().map(|n| FuncExpr::Lit(n, false))
        }
    }
}

/// Classify a clock-gate output from its Liberty `function`: a single AND or OR of
/// literals covering every input pin, all literals of the same polarity. AND-of-positive
/// and OR-of-negative (NAND) are Rising endpoints; OR-of-positive and AND-of-negative
/// (NOR) are Falling. Whole-expression negation preserves the class, so leading `!`s are
/// peeled. Anything else (muxes, partial functions, mixed polarity) returns `None`.
fn gate_kind(lib: &LibDb, cell: &LibCell, out: &LibPin) -> Option<GateKind> {
    let src = lib.strings.resolve(out.function?);
    let mut p = FuncParser {
        b: src.as_bytes(),
        pos: 0,
    };
    let ast = p.parse_expr()?;
    if p.peek().is_some() {
        return None;
    }
    let mut node = &ast;
    while let FuncExpr::Not(inner) = node {
        node = inner;
    }
    let (is_and, ops) = match node {
        FuncExpr::And(v) => (true, v),
        FuncExpr::Or(v) => (false, v),
        _ => return None,
    };
    let mut neg: Option<bool> = None;
    let mut names = HashSet::new();
    for op in ops {
        // Peel redundant negations (`!!A`) so only the net polarity matters.
        let mut node = op;
        let mut n = false;
        while let FuncExpr::Not(inner) = node {
            n = !n;
            node = inner;
        }
        let &FuncExpr::Lit(name, p) = node else {
            return None;
        };
        let n = n != p;
        match neg {
            None => neg = Some(n),
            Some(prev) if prev == n => {}
            _ => return None,
        }
        if !names.insert(name) {
            return None;
        }
    }
    let inputs: HashSet<&str> = lib
        .cell_pins(cell)
        .iter()
        .filter(|p| p.dir == PinDir::Input)
        .map(|p| lib.strings.resolve(p.name))
        .collect();
    if names.len() != inputs.len() || !names.iter().all(|n| inputs.contains(n)) {
        return None;
    }
    let all_negated = neg.unwrap_or(false);
    Some(if is_and != all_negated {
        GateKind::Rising
    } else {
        GateKind::Falling
    })
}

/// `(enable, clock input, kind)` of clock gates: a combinational output on a clock
/// net whose Liberty `function` is a plain AND/OR/NAND/NOR of its inputs. The input on
/// the clock net is the clock input; every other input with an arc to that output is an
/// enable. Outputs without a `function` attribute fall back to the legacy positive-unate
/// AND assumption (Rising), which cannot distinguish OR/NAND-type cells.
fn gating_enables(cx: &Context, graph: &TimingGraph) -> Vec<GatingEnable> {
    let design = cx.design;
    let has_arc = |lib_cell: &LibCell, from: PinId, to: PinId| {
        let (Some(f), Some(t)) = (
            design.pin_lib_pins[from.0 as usize],
            design.pin_lib_pins[to.0 as usize],
        ) else {
            return false;
        };
        (lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32).any(|i| {
            let arc = &cx.lib.arcs[i as usize];
            arc.related_pin == f && arc.target_pin == t
        })
    };
    let positive_arc = |lib_cell: &LibCell, from: PinId, to: PinId| {
        let (Some(f), Some(t)) = (
            design.pin_lib_pins[from.0 as usize],
            design.pin_lib_pins[to.0 as usize],
        ) else {
            return false;
        };
        (lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32).any(|i| {
            let arc = &cx.lib.arcs[i as usize];
            arc.related_pin == f
                && arc.target_pin == t
                && arc.timing_sense == TimingSense::PositiveUnate
        })
    };
    let on_clock =
        |pin: PinId| design.pin_nets[pin.0 as usize].is_some_and(|n| graph.clock_net[n.0 as usize]);
    let mut enables = Vec::new();
    for c in 0..design.num_cells() {
        let Some(lib_cell_id) = design.cell_lib_ids[c] else {
            continue;
        };
        let lib_cell = &cx.lib.cells[lib_cell_id.0 as usize];
        if lib_cell.is_sequential || lib_cell.is_latch {
            continue;
        }
        let pins = design.cell_pins(CellId(c as u32));
        for &out in pins.iter().filter(|&&p| design.pin_is_driver[p.0 as usize]) {
            if !on_clock(out) {
                continue;
            }
            let inputs = || {
                pins.iter()
                    .copied()
                    .filter(|&p| !design.pin_is_driver[p.0 as usize])
            };
            // `None` = no `function` attribute (legacy AND guess); `Some(None)` = a
            // declared function that does not classify (mux, partial function).
            let kind = design.pin_lib_pins[out.0 as usize].and_then(|i| {
                let lp = &cx.lib.pins[i.0 as usize];
                lp.function.map(|_| gate_kind(cx.lib, lib_cell, lp))
            });
            // `use_positive` keeps the legacy positive-unate requirement for cells
            // without a `function` attribute.
            let (clk_in, kind, use_positive) = match kind {
                // A declared function that does not classify (mux, partial function)
                // means the cell is not a plain clock gate: no enable checks at all.
                Some(None) => continue,
                Some(Some(k)) => {
                    let Some(clk) = inputs().find(|&p| on_clock(p) && has_arc(lib_cell, p, out))
                    else {
                        continue;
                    };
                    (clk, k, false)
                }
                // No `function` attribute: keep the legacy positive-unate AND guess.
                None => {
                    let Some(clk) =
                        inputs().find(|&p| on_clock(p) && positive_arc(lib_cell, p, out))
                    else {
                        continue;
                    };
                    (clk, GateKind::Rising, true)
                }
            };
            enables.extend(
                inputs()
                    .filter(|&p| {
                        !on_clock(p)
                            && if use_positive {
                                positive_arc(lib_cell, p, out)
                            } else {
                                has_arc(lib_cell, p, out)
                            }
                    })
                    .map(|enable| GatingEnable {
                        enable,
                        clk_pin: clk_in,
                        kind,
                    }),
            );
        }
    }
    enables
}

/// A `minimum_period` arc supplies a usable bound only through a
/// **scalar** `rise_constraint` table (`values.len() == 1`); anything
/// else was already counted under `non_scalar_constraint` and never
/// reaches selection.
fn min_period_usable_rise(arc: &crate::lib_db::LibTimingArc) -> bool {
    arc.rise_constraint
        .as_ref()
        .is_some_and(|t| t.values.len() == 1)
}

/// Any non-scalar `rise_constraint`/`fall_constraint` table on the arc —
/// counted once per arc under `non_scalar_constraint`.
fn min_period_arc_has_non_scalar(arc: &crate::lib_db::LibTimingArc) -> bool {
    [&arc.rise_constraint, &arc.fall_constraint]
        .into_iter()
        .flatten()
        .any(|t| t.values.len() != 1)
}

/// Measured row selection (`sta_edge/min_period`): among usable-rise
/// arcs, group by exact `when` text — arcs with `when: None` form one
/// group, distinct interned strings are distinct groups (a literal
/// `when : ""` is its own group; degenerate and unmeasured) — keep the
/// first arc per group in library order, and the **first arc of the
/// last distinct group** supplies the required value. No usable rise
/// arc → the pin attribute. Neither → `None`.
///
/// This is string grouping, never Boolean evaluation; the
/// unconditional-duplicate corner is mechanics, not committed-fixture
/// evidence.
fn select_min_period_required(
    lib: &LibDb,
    attr_ns: Option<f32>,
    arc_indices: &[u32],
) -> Option<f32> {
    let mut groups: Vec<(Option<crate::interner::SymbolId>, u32)> = Vec::new();
    for &ai in arc_indices {
        let arc = &lib.arcs[ai as usize];
        if !min_period_usable_rise(arc) {
            continue;
        }
        if !groups.iter().any(|(w, _)| *w == arc.when) {
            groups.push((arc.when, ai));
        }
    }
    if let Some(&(_, ai)) = groups.last() {
        return lib.arcs[ai as usize]
            .rise_constraint
            .as_ref()
            .map(|t| t.values[0]);
    }
    attr_ns
}

fn build_graph(cx: &Context, skipped: &mut SkipReport) -> TimingGraph {
    let design = cx.design;
    let mut checks: BTreeMap<u32, RegisterCheck> = BTreeMap::new();
    // `minimum_period` candidate collection: self-related arc indices per
    // design pin (in library order) and pin-level `min_period` attributes.
    // Both resolve into `graph.min_period_checks` after the cell loop.
    let mut mp_arcs: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut mp_attrs: BTreeMap<u32, f32> = BTreeMap::new();
    let mut graph = TimingGraph {
        edges: Vec::new(),
        edges_from: Vec::new(),
        edges_from_offsets: Vec::new(),
        launches: Vec::new(),
        latch_opens: Vec::new(),
        latch_info: Vec::new(),
        latch_borrow: BTreeMap::new(),
        gating_enables: Vec::new(),
        clock_net: Vec::new(),
        checks: Vec::new(),
        pulse_width_checks: Vec::new(),
        min_period_checks: Vec::new(),
    };
    for c in 0..design.num_cells() {
        let cell = CellId(c as u32);
        let Some(lib_cell_id) = design.cell_lib_ids[c] else {
            skipped.unmapped_cells += 1;
            continue;
        };
        let lib_cell = &cx.lib.cells[lib_cell_id.0 as usize];
        skipped.total_arcs += lib_cell.arc_count as usize;
        let latch = if lib_cell.is_latch {
            match latch_enable(cx, cell, lib_cell) {
                Some((enable, open_pol, setup_arc)) => {
                    let idx = graph.latch_info.len() as u32;
                    graph.latch_info.push(LatchInfo {
                        enable,
                        open_pol,
                        setup_arc,
                    });
                    Some((enable, open_pol, idx))
                }
                None => {
                    skipped.unmodelled_latch_cells += 1;
                    for i in lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32 {
                        let timing = format!("{:?}", cx.lib.arcs[i as usize].timing_type);
                        *skipped.latch_arcs_dropped.entry(timing).or_default() += 1;
                    }
                    continue;
                }
            }
        } else {
            None
        };
        for i in 0..lib_cell.arc_count as u32 {
            let lib_arc = lib_cell.arc_offset + i;
            let arc = &cx.lib.arcs[lib_arc as usize];
            let (Some(src), Some(dst)) = (
                cx.cell_pin_for_lib_pin(cell, arc.related_pin),
                cx.cell_pin_for_lib_pin(cell, arc.target_pin),
            ) else {
                skipped.unresolved_arcs += 1;
                continue;
            };
            match arc.timing_type {
                TimingType::SetupRising | TimingType::SetupFalling => {
                    let check = checks.entry(dst.0).or_default();
                    check.clk = Some(src);
                    check.latch = lib_cell.is_latch;
                    check.edge = check_transition(arc);
                    check.setup_arc = Some(lib_arc);
                }
                TimingType::HoldRising | TimingType::HoldFalling => {
                    let check = checks.entry(dst.0).or_default();
                    check.clk = Some(src);
                    check.latch = lib_cell.is_latch;
                    check.edge = check_transition(arc);
                    check.hold_arc = Some(lib_arc);
                }
                TimingType::RecoveryRising | TimingType::RecoveryFalling => {
                    let check = checks.entry(dst.0).or_default();
                    check.clk = Some(src);
                    check.edge = check_transition(arc);
                    check.recovery_arc = Some(lib_arc);
                }
                TimingType::RemovalRising | TimingType::RemovalFalling => {
                    let check = checks.entry(dst.0).or_default();
                    check.clk = Some(src);
                    check.edge = check_transition(arc);
                    check.removal_arc = Some(lib_arc);
                }
                // `min_pulse_width` constrains the clock pin it sits on and is
                // evaluated, so it is collected as a check, not deferred — but
                // only on sequential cells: OpenSTA emits
                // `report_pulse_width_checks` rows for flops/latches only,
                // never for the clock-gating cells that also carry the arc
                // (`dlclkp`/`sdlclkp`). Non-sequential arcs are deferred to
                // `recognized_check_arcs` like the off-clock-network retain
                // drop below. The arm sits before the latch arm so a latch's
                // pulse-width check evaluates here too instead of landing in
                // `latch_arcs_dropped`.
                TimingType::MinPulseWidth => {
                    if lib_cell.is_sequential || lib_cell.is_latch {
                        graph
                            .pulse_width_checks
                            .push(PulseWidthCheck { pin: dst, lib_arc });
                    } else {
                        *skipped
                            .recognized_check_arcs
                            .entry("MinPulseWidth".to_string())
                            .or_default() += 1;
                    }
                }
                // `minimum_period` is an intra-cell check on the clock pin,
                // measured only as a self-related arc on sequential/latch
                // cells (`sta_edge/min_period`). The arc is consumed here —
                // never an edge, never arrival propagation — so ordinary
                // endpoints cannot move. Shapes outside the measured model
                // (non-sequential carrier, target/related mismatch,
                // non-scalar constraint table) are counted loudly, never
                // evaluated with invented semantics. The arm sits before the
                // latch arm so a latch's `minimum_period` arc is consumed
                // here instead of landing in `latch_arcs_dropped`.
                TimingType::MinimumPeriod => {
                    if !(lib_cell.is_sequential || lib_cell.is_latch) {
                        *skipped
                            .min_period_unsupported
                            .entry("non_sequential_carrier".into())
                            .or_default() += 1;
                    } else if src != dst {
                        // `src == dst` iff `arc.related_pin == arc.target_pin`
                        // (lib→design pin mapping is injective); library order
                        // is preserved because arcs drain per pin in
                        // declaration order.
                        *skipped
                            .min_period_unsupported
                            .entry("non_self_related".into())
                            .or_default() += 1;
                    } else {
                        mp_arcs.entry(dst.0).or_default().push(lib_arc);
                        if min_period_arc_has_non_scalar(arc) {
                            *skipped
                                .min_period_unsupported
                                .entry("non_scalar_constraint".into())
                                .or_default() += 1;
                        }
                    }
                }
                // Recognised check arcs (`non_seq_*`, `preserve`, `clear`,
                // `preset`) constrain a pin rather than propagate data.
                // They are deferred to `recognized_check_arcs`, distinct from the unknown
                // `unsupported_arcs` catch-all, so the summary separates "known check we do
                // not endpoint-model" from "arc type we do not recognise". The arm sits
                // before the latch arm so a latch's deferred check counts here too
                // instead of inflating `latch_arcs_dropped`, which `--strict` rejects.
                t if t.is_deferred_check() => {
                    *skipped
                        .recognized_check_arcs
                        .entry(format!("{t:?}"))
                        .or_default() += 1
                }
                _ if let Some((enable, open_pol, latch_idx)) = latch => {
                    // The enable pin's clock-to-Q arc of the opening polarity models
                    // data waiting for the latch to open. Other data pins' combinational
                    // arcs are the transparent D -> Q borrowing path. Anything else on a
                    // latch cell has no model and is dropped like before.
                    if src == enable
                        && design.pin_is_driver[dst.0 as usize]
                        && matches!(
                            arc.timing_type,
                            TimingType::RisingEdge | TimingType::FallingEdge
                        )
                        && check_transition(arc) == open_pol
                    {
                        graph.latch_opens.push(LatchOpen {
                            enable,
                            q: dst,
                            lib_arc,
                            open_pol,
                        });
                    } else if design.pin_is_driver[dst.0 as usize]
                        && matches!(
                            arc.timing_type,
                            TimingType::Combinational
                                | TimingType::CombinationalRise
                                | TimingType::CombinationalFall
                        )
                    {
                        graph.latch_borrow.insert((src.0, dst.0), latch_idx);
                        graph.edges.push(ArcEdge { src, dst, lib_arc });
                    } else {
                        *skipped
                            .latch_arcs_dropped
                            .entry(format!("{:?}", arc.timing_type))
                            .or_default() += 1;
                    }
                }
                // `three_state_*` arcs carry delay tables like combinational
                // arcs, and OpenSTA 3.0.16 propagates both with their declared
                // `timing_sense` (measured on `sta_edge/check_arcs`: a path
                // through `TE_B -> Z` survives `set_disable_timing A->Z`, and
                // delaying the enable port shifts the `Z` arrival).
                TimingType::Combinational
                | TimingType::CombinationalRise
                | TimingType::CombinationalFall
                | TimingType::ThreeStateEnable
                | TimingType::ThreeStateDisable => {
                    graph.edges.push(ArcEdge { src, dst, lib_arc });
                }
                TimingType::RisingEdge | TimingType::FallingEdge => {
                    graph.launches.push(LaunchArc {
                        clk: src,
                        q: dst,
                        lib_arc,
                        edge: check_transition(arc),
                    })
                }
                _ => {
                    *skipped
                        .unsupported_arcs
                        .entry(format!("{:?}", arc.timing_type))
                        .or_default() += 1
                }
            }
        }
    }
    // CSR adjacency: count outgoing edges per pin, prefix-sum, then scatter edge
    // indices in `edges` order, so each pin's list keeps the cell/arc scan order.
    let n = design.num_pins();
    let mut offsets = vec![0u32; n + 1];
    for edge in &graph.edges {
        offsets[edge.src.0 as usize + 1] += 1;
    }
    for i in 1..=n {
        offsets[i] += offsets[i - 1];
    }
    graph.edges_from_offsets = offsets;
    graph.edges_from = vec![0; graph.edges.len()];
    let mut cursor = graph.edges_from_offsets[..n].to_vec();
    for (i, edge) in graph.edges.iter().enumerate() {
        let s = edge.src.0 as usize;
        graph.edges_from[cursor[s] as usize] = i as u32;
        cursor[s] += 1;
    }
    graph.checks = checks.into_iter().collect();

    // Pin-level `min_period` attributes on sequential/latch cells.
    // Non-sequential carriers are counted loudly, never evaluated.
    for (c, lcid) in design.cell_lib_ids.iter().enumerate() {
        let cell = CellId(c as u32);
        let Some(lcid) = lcid else {
            continue;
        };
        let lib_cell = &cx.lib.cells[lcid.0 as usize];
        let carrier_ok = lib_cell.is_sequential || lib_cell.is_latch;
        for lp in lib_cell.pin_offset..lib_cell.pin_offset + u32::from(lib_cell.pin_count) {
            let lib_pin = &cx.lib.pins[lp as usize];
            let Some(min_period) = lib_pin.min_period else {
                continue;
            };
            if !carrier_ok {
                *skipped
                    .min_period_unsupported
                    .entry("non_sequential_carrier".into())
                    .or_default() += 1;
                continue;
            }
            match cx.cell_pin_for_lib_pin(cell, LibPinId(lp as u16)) {
                Some(pin) => {
                    mp_attrs.entry(pin.0).or_insert(min_period);
                }
                None => {
                    *skipped
                        .min_period_unsupported
                        .entry("unresolved_pin".into())
                        .or_default() += 1;
                }
            }
        }
    }
    // Resolve each candidate pin: the winning Liberty bound is selected
    // here so evaluation only needs the clock-domain period. Pins with
    // neither a usable arc nor an attribute (fall-only, no attr) are
    // inert — OpenSTA emits no row either, so nothing is counted.
    let mp_pins: BTreeSet<u32> = mp_arcs.keys().chain(mp_attrs.keys()).copied().collect();
    for pin_idx in mp_pins {
        let attr = mp_attrs.get(&pin_idx).copied();
        let arc_ids = mp_arcs.get(&pin_idx).map_or(&[][..], Vec::as_slice);
        if let Some(required_ns) = select_min_period_required(cx.lib, attr, arc_ids) {
            graph.min_period_checks.push(MinPeriodCheck {
                pin: PinId(pin_idx),
                required_ns,
            });
        }
    }

    // Clock nets: seeds are the clock source port's net and every net a register or latch
    // clock pin sits on (a latch or unmapped cell can feed a clock net without a
    // combinational arc to cross). From there, combinational arcs are followed forward so
    // the intermediate nets of a buffered/inverting/gated tree are marked too —
    // `gating_enables` needs them to find AND gates whose output reaches no clock pin
    // directly, and the data pass must not let data propagate onto them.
    graph.clock_net = vec![false; design.num_nets()];
    let mut clock_stack: Vec<NetId> = Vec::new();
    let mark_clock_net = |net: NetId, graph: &mut TimingGraph, stack: &mut Vec<NetId>| {
        if !graph.clock_net[net.0 as usize] {
            graph.clock_net[net.0 as usize] = true;
            stack.push(net);
        }
    };
    // Every design clock port seeds the walk; each domain's tree is marked on
    // its own, so a second clock network is never mistaken for data logic.
    for clock in &cx.sdc.clocks {
        if let Some(port) = clock.port.as_deref().and_then(|name| {
            design
                .io_pins
                .iter()
                .copied()
                .find(|&p| cx.port_name(p) == name)
        }) && let Some(net) = design.pin_nets[port.0 as usize]
        {
            mark_clock_net(net, &mut graph, &mut clock_stack);
        }
    }
    // Pulse-check pins are deliberately absent: a `min_pulse_width` arc can
    // sit on a non-clock pin (`dfrtn`'s RESET_B arc) and marking that net a
    // clock net would block the data arrivals feeding its real checks.
    let register_clock_nets: Vec<NetId> = graph
        .launches
        .iter()
        .map(|l| l.clk)
        .chain(graph.checks.iter().filter_map(|(_, c)| c.clk))
        .filter_map(|pin| design.pin_nets[pin.0 as usize])
        .collect();
    for net in register_clock_nets {
        mark_clock_net(net, &mut graph, &mut clock_stack);
    }
    while let Some(net) = clock_stack.pop() {
        let mut next = Vec::new();
        for &pin in design.net_pins(net) {
            for &edge in graph.outgoing(pin) {
                if let Some(dst_net) = design.pin_nets[graph.edges[edge as usize].dst.0 as usize] {
                    next.push(dst_net);
                }
            }
        }
        for dst_net in next {
            mark_clock_net(dst_net, &mut graph, &mut clock_stack);
        }
    }
    // The forward walk also marks clock-fed branches that never reach a clock pin (clock
    // dividers, clock-as-data logic). Prune them: a marked net stays a clock net only when
    // a combinational path from it reaches a pin that consumes a clock edge.
    let mut useful = vec![false; design.num_nets()];
    let consumer_nets = graph
        .launches
        .iter()
        .map(|l| l.clk)
        .chain(graph.checks.iter().filter_map(|(_, c)| c.clk))
        .chain(graph.latch_opens.iter().map(|o| o.enable))
        .chain(graph.pulse_width_checks.iter().map(|c| c.pin))
        .filter_map(|pin| design.pin_nets[pin.0 as usize]);
    for net in consumer_nets {
        useful[net.0 as usize] = true;
    }
    loop {
        let mut changed = false;
        for edge in &graph.edges {
            let (Some(src_net), Some(dst_net)) = (
                design.pin_nets[edge.src.0 as usize],
                design.pin_nets[edge.dst.0 as usize],
            ) else {
                continue;
            };
            if useful[dst_net.0 as usize]
                && graph.clock_net[src_net.0 as usize]
                && graph.clock_net[dst_net.0 as usize]
                && !useful[src_net.0 as usize]
            {
                useful[src_net.0 as usize] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (net, is_useful) in useful.iter().enumerate() {
        if !is_useful {
            graph.clock_net[net] = false;
        }
    }
    // OpenSTA only carries the check on a pin that sees the clock network —
    // `dfrtn`'s RESET_B `min_pulse_width` arc produces no
    // `report_pulse_width_checks` row (measured: the fixture's golden has 9
    // rows, not 10). Pulse pins count as consumers above so a clock branch
    // ending at a bare pulse check is not pruned away first. Dropped arcs
    // are deferred, not modelled: they count in `recognized_check_arcs` so
    // `arcs_skipped()` still covers every arc (ibex drops ~1.7k of these on
    // async set/reset pins).
    graph.pulse_width_checks.retain(|c| {
        let keep = design.pin_nets[c.pin.0 as usize]
            .is_some_and(|n| graph.clock_net[n.0 as usize]);
        if !keep {
            *skipped
                .recognized_check_arcs
                .entry("MinPulseWidth".to_string())
                .or_default() += 1;
        }
        keep
    });
    // Under `set_propagated_clock` these nets are modelled by `propagate_clock` instead;
    // `prepare_sta` counts per domain the ones it cannot reach. The gate is
    // "any propagated row", not "the design row is propagated": a mixed-mode
    // design must not count its propagated domain's nets here.
    if !cx.sdc.clocks.iter().any(|c| c.propagated) {
        for (net, _) in graph
            .clock_net
            .iter()
            .enumerate()
            .filter(|(_, is_clock)| **is_clock)
        {
            if design
                .net_driver(NetId(net as u32))
                .is_some_and(|d| design.pin_cells[d.0 as usize].is_some())
            {
                skipped.cell_driven_clock_nets += 1;
            }
        }
    }

    let enables = gating_enables(cx, &graph);
    graph.gating_enables = enables;
    graph
}

struct LevelizedGraph {
    /// CSR levels: pins of level `l` are
    /// `level_pins[level_offsets[l]..level_offsets[l + 1]]`.
    level_offsets: Vec<u32>,
    level_pins: Vec<PinId>,
    /// CSR reverse adjacency of combinational arcs: incoming `(source pin, lib arc)`
    /// pairs of pin `p` are `edges_to[edges_to_offsets[p]..edges_to_offsets[p + 1]]`.
    edges_to: Vec<(PinId, u32)>,
    edges_to_offsets: Vec<u32>,
    pin_driver: Vec<Option<(u32, u32, PinId)>>,
}

impl LevelizedGraph {
    fn level(&self, l: usize) -> &[PinId] {
        &self.level_pins[self.level_offsets[l] as usize..self.level_offsets[l + 1] as usize]
    }

    fn incoming_to(&self, pin: PinId) -> &[(PinId, u32)] {
        let p = pin.0 as usize;
        &self.edges_to[self.edges_to_offsets[p] as usize..self.edges_to_offsets[p + 1] as usize]
    }
}

/// Kahn topological levels over net edges (driver -> sink) and combinational arcs,
/// plus reverse indices so every level is data-parallel with zero write contention.
/// Register `CLK -> Q` arcs are not edges: they start new paths.
fn topological_levels(
    cx: &Context,
    graph: &TimingGraph,
    include_seq: bool,
) -> Result<LevelizedGraph> {
    let design = cx.design;
    let n = design.num_pins();
    let mut indegree = vec![0u32; n];
    // Count incoming combinational arcs per pin for the `edges_to` CSR.
    let mut edges_to_offsets = vec![0u32; n + 1];
    for src_p in 0..n {
        for &e in graph.outgoing(PinId(src_p as u32)) {
            let edge = graph.edges[e as usize];
            indegree[edge.dst.0 as usize] += 1;
            edges_to_offsets[edge.dst.0 as usize + 1] += 1;
        }
    }
    // `include_seq` adds register clock-to-Q and latch enable-to-Q arcs as ordering
    // edges. Slew needs them: a clock gate's enable can sit on a clock net deeper
    // than the register output it drives, so without the edge the output pin would
    // be levelized before its own clock/enable source. The data pass keeps them out
    // (`false`) because it evaluates those arcs as separate pre-passes instead.
    let mut seq_adj: Vec<Vec<PinId>> = if include_seq {
        vec![Vec::new(); n]
    } else {
        Vec::new()
    };
    if include_seq {
        // Only arcs whose output pin actually drives a net become ordering edges:
        // `propagate_slew` evaluates a sequential arc under the same `pin_nets`
        // guard, so an unconnected Q gains no slew dependency and must not add a
        // cycle constraint either.
        for l in &graph.launches {
            if design.pin_nets[l.q.0 as usize].is_some() {
                indegree[l.q.0 as usize] += 1;
                seq_adj[l.clk.0 as usize].push(l.q);
            }
        }
        for o in &graph.latch_opens {
            if design.pin_nets[o.q.0 as usize].is_some() {
                indegree[o.q.0 as usize] += 1;
                seq_adj[o.enable.0 as usize].push(o.q);
            }
        }
    }
    for i in 1..=n {
        edges_to_offsets[i] += edges_to_offsets[i - 1];
    }
    let mut edges_to = vec![(PinId(0), 0); edges_to_offsets[n] as usize];
    let mut cursor = edges_to_offsets[..n].to_vec();
    for src_p in 0..n {
        let src_pin = PinId(src_p as u32);
        for &e in graph.outgoing(src_pin) {
            let edge = graph.edges[e as usize];
            let d = edge.dst.0 as usize;
            edges_to[cursor[d] as usize] = (src_pin, edge.lib_arc);
            cursor[d] += 1;
        }
    }
    let mut pin_driver: Vec<Option<(u32, u32, PinId)>> = vec![None; n];
    for net in 0..design.num_nets() {
        if let Some(driver) = design.net_driver(NetId(net as u32)) {
            for (i, &sink) in design
                .net_pins(NetId(net as u32))
                .iter()
                .enumerate()
                .skip(1)
            {
                if sink != driver {
                    indegree[sink.0 as usize] += 1;
                    pin_driver[sink.0 as usize] = Some((net as u32, i as u32, driver));
                }
            }
        }
    }
    let mut depth = vec![0u32; n];
    let mut order: Vec<PinId> = (0..n as u32)
        .filter(|&p| indegree[p as usize] == 0)
        .map(PinId)
        .collect();
    let mut head = 0;
    while head < order.len() {
        let pin = order[head];
        head += 1;
        let p = pin.0 as usize;
        let next_depth = depth[p] + 1;
        let mut release = |target: PinId, order: &mut Vec<PinId>| {
            let t = target.0 as usize;
            if next_depth > depth[t] {
                depth[t] = next_depth;
            }
            let d = &mut indegree[t];
            *d -= 1;
            if *d == 0 {
                order.push(target);
            }
        };
        // Release a net's sinks only when this pin is the net's canonical driver. A pin
        // that merely has `pin_is_driver` set (e.g. an INOUT or a second driver on a
        // multi-driver net) must not release them: the indegree was charged against
        // `net_driver`, and releasing early would underflow it.
        if let Some(net) = design.pin_nets[p]
            && design.net_driver(net) == Some(pin)
        {
            for &sink in design.net_pins(net).iter().skip(1) {
                if sink != pin {
                    release(sink, &mut order);
                }
            }
        }
        for &e in graph.outgoing(PinId(p as u32)) {
            release(graph.edges[e as usize].dst, &mut order);
        }
        if include_seq {
            for &dst in &seq_adj[p] {
                release(dst, &mut order);
            }
        }
    }
    if order.len() != n {
        bail!(
            "combinational loop: {} of {} pins could not be levelized",
            n - order.len(),
            n
        );
    }
    let max_depth = depth.iter().copied().max().unwrap_or(0) as usize;
    let num_levels = max_depth + 1;
    // CSR levels: count pins per depth, prefix-sum, then scatter in `order` sequence.
    let mut level_offsets = vec![0u32; num_levels + 1];
    for pin in &order {
        level_offsets[depth[pin.0 as usize] as usize + 1] += 1;
    }
    for i in 1..=num_levels {
        level_offsets[i] += level_offsets[i - 1];
    }
    let mut level_pins = vec![PinId(0); order.len()];
    let mut cursor = level_offsets[..num_levels].to_vec();
    for pin in order {
        let d = depth[pin.0 as usize] as usize;
        level_pins[cursor[d] as usize] = pin;
        cursor[d] += 1;
    }
    Ok(LevelizedGraph {
        level_offsets,
        level_pins,
        edges_to,
        edges_to_offsets,
        pin_driver,
    })
}

/// `driver_state` plus the net's wire delay and slew degradation at sink `pin_idx`.
/// Port-driven nets use `ln 2 * Elmore` delay and additive slew; cell-driven nets use the
/// Elmore delay and slew hypot. Shared by the data pass and `propagate_clock`.
fn sink_state_with_wire(
    driver_state: PinTimingState,
    wire: Option<&[Vec<f32>; 2]>,
    pin_idx: u32,
    is_port: bool,
    clock_path: bool,
    sdc: &Sdc,
) -> PinTimingState {
    let mut sink_state = driver_state;
    let Some(wire) = wire else { return sink_state };
    let i = pin_idx as usize;
    for pol in [RISE, FALL] {
        let elmore = wire[pol][i];
        let degrade = WIRE_SLEW_FACTOR * elmore;
        if is_port {
            let delay = std::f32::consts::LN_2 * elmore;
            let late = delay * sdc.derate(true, DERATE_NET, clock_path, pol);
            let early = delay * sdc.derate(false, DERATE_NET, clock_path, pol);
            sink_state.arrival_max[pol] += late;
            sink_state.arrival_min[pol] += early;
            sink_state.dly_max[pol] += late;
            sink_state.dly_min[pol] += early;
            sink_state.slew_max[pol] = driver_state.slew_max[pol] + degrade;
            sink_state.slew_min[pol] = driver_state.slew_min[pol] + degrade;
        } else {
            let late = elmore * sdc.derate(true, DERATE_NET, clock_path, pol);
            let early = elmore * sdc.derate(false, DERATE_NET, clock_path, pol);
            sink_state.arrival_max[pol] += late;
            sink_state.arrival_min[pol] += early;
            sink_state.dly_max[pol] += late;
            sink_state.dly_min[pol] += early;
            sink_state.slew_max[pol] = driver_state.slew_max[pol].hypot(degrade);
            sink_state.slew_min[pol] = driver_state.slew_min[pol].hypot(degrade);
        }
    }
    sink_state
}

/// Slew-only counterpart of [`sink_state_with_wire`]: the wire degradation applied to a
/// driver's slew at one sink, without touching arrival fields.
fn slew_sink(
    driver: PinTimingState,
    wire: Option<&[Vec<f32>; 2]>,
    pin_idx: u32,
    is_port: bool,
) -> PinTimingState {
    let mut sink = driver;
    let Some(wire) = wire else { return sink };
    let i = pin_idx as usize;
    for pol in [RISE, FALL] {
        let degrade = WIRE_SLEW_FACTOR * wire[pol][i];
        if is_port {
            sink.slew_max[pol] = driver.slew_max[pol] + degrade;
            sink.slew_min[pol] = driver.slew_min[pol] + degrade;
        } else {
            sink.slew_max[pol] = driver.slew_max[pol].hypot(degrade);
            sink.slew_min[pol] = driver.slew_min[pol].hypot(degrade);
        }
    }
    sink
}

/// Accumulate one arc's output slew into a pin's slew bounds: the larger-input-slew
/// result feeds `slew_max`, the smaller feeds `slew_min` (same pairing as `merge`).
fn merge_slew(state: &mut PinTimingState, pol: usize, out_max: f32, out_min: f32) {
    state.slew_max[pol] = state.slew_max[pol].max(out_max);
    state.slew_min[pol] = state.slew_min[pol].min(out_min);
}

fn slew_reached(state: &PinTimingState, pol: usize) -> bool {
    state.slew_max[pol] > f32::NEG_INFINITY
}

/// Unified `slew_max`/`slew_min` for every pin. OpenSTA merges the slew of *every*
/// incoming arc at a vertex — clock and data arcs alike — so a clock gate's enable
/// arc can dominate the slew its clock output pin (and downstream clock pins) see.
/// Propagating only clock-reached arcs, as `propagate_clock` does for arrival, loses
/// that merge. Slew is arrival-independent (each arc's output slew is a function of
/// the source slew and the net load only), so one levelized pass over all arcs —
/// combinational, register clock-to-Q and latch enable-to-Q — reproduces it exactly.
/// Only the slew fields of the returned states are meaningful.
fn propagate_slew(
    cx: &Context,
    graph: &TimingGraph,
    wire_delays_per_net: &[Option<[Vec<f32>; 2]>],
    state: &[PinTimingState],
) -> Result<Vec<PinTimingState>> {
    let design = cx.design;
    let sdc = cx.sdc;
    let n = design.num_pins();
    // Sequential arcs are ordering edges here (unlike the data pass, which handles
    // them as pre-passes): a register output's slew depends on its clock pin's slew,
    // which can sit deeper in the clock tree than the output's own level.
    // On real cores they close a giant cycle instead — a clock-gate latch's Q
    // fans into the gated clock net, and every downstream launch's clk -> Q
    // edge closes the loop (ibex: 42k pins). The seq edges only order a slew
    // dependency, so on the cycle fall back to the data-edge order: a Q may
    // miss its launch-arc slew contribution, but every clock pin's slew —
    // all `propagate_clock` and the pulse-width checks consume — is exact.
    let levelized = match topological_levels(cx, graph, true) {
        Ok(l) => l,
        Err(_) => topological_levels(cx, graph, false)?,
    };
    let mut slew = vec![PinTimingState::UNREACHED; n];

    // Register clock-to-Q and latch enable-to-Q arcs are not in the combinational
    // `edges_to` CSR; index them by output pin so the levelized pass merges their
    // slew like any other incoming arc. The usize is the fixed source polarity
    // (the launching clock edge / the latch's opening edge).
    let mut seq_in: Vec<Vec<(PinId, u32, usize)>> = vec![Vec::new(); n];
    for l in &graph.launches {
        seq_in[l.q.0 as usize].push((l.clk, l.lib_arc, l.edge));
    }
    for o in &graph.latch_opens {
        seq_in[o.q.0 as usize].push((o.enable, o.lib_arc, o.open_pol));
    }

    // Input ports seed slew. Data inputs take the slew the data pass already computed
    // (`port_drive`, which honours `set_driving_cell`); the clock port takes
    // `set_input_transition`, matching `propagate_clock`'s source seed.
    for &pin in &design.io_pins {
        let p = pin.0 as usize;
        if design.pin_dirs[p] != PinDir::Input {
            continue;
        }
        if sdc.is_clock_port(cx.port_name(pin)) {
            let tr = sdc.input_transition_ns(cx.port_name(pin));
            for pol in [RISE, FALL] {
                slew[p].slew_max[pol] = tr;
                slew[p].slew_min[pol] = tr;
            }
        } else {
            slew[p].slew_max = state[p].slew_max;
            slew[p].slew_min = state[p].slew_min;
        }
    }

    // Output slew of one arc for `dst_pol` at both input-slew bounds.
    let arc_slew = |out_net: NetId,
                    arc: &crate::lib_db::LibTimingArc,
                    dst_pol: usize,
                    s_max: f32,
                    s_min: f32|
     -> Option<(f32, f32)> {
        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol) else {
            return None;
        };
        let (_, out_max) = cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_max);
        let out_min = if s_min == s_max {
            out_max
        } else {
            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_min)
                .1
        };
        Some((out_max, out_min))
    };

    // Position of each pin inside `level_pins`, used by the seq fixup below to
    // tell "same level, earlier position" from every other source placement.
    let mut rank = vec![0u32; n];
    for (i, &p) in levelized.level_pins.iter().enumerate() {
        rank[p.0 as usize] = i as u32;
    }

    for lvl in 1..levelized.level_offsets.len() - 1 {
        let level = levelized.level(lvl);
        let lo = levelized.level_offsets[lvl] as usize;
        let eval_pin = |slew: &[PinTimingState],
                        pin: PinId|
         -> Option<(usize, PinTimingState)> {
            let p = pin.0 as usize;
            let mut next = slew[p];
            let mut changed = false;

            // Net loads take their driver's slew through the wire model.
            if !design.pin_is_driver[p]
                && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
            {
                let ds = slew[drv.0 as usize];
                if slew_reached(&ds, RISE) || slew_reached(&ds, FALL) {
                    let wire = wire_delays_per_net
                        .get(net_idx as usize)
                        .and_then(|w| w.as_ref());
                    let is_port = design.pin_cells[drv.0 as usize].is_none();
                    next = slew_sink(ds, wire, pin_idx, is_port);
                    changed = true;
                }
            }

            // Driver pins merge the slew of every incoming arc. Combinational arcs
            // come through `incoming_to`; sequential arcs through `seq_in`.
            if let Some(out_net) = design.pin_nets[p] {
                for &(src_pin, lib_arc) in levelized.incoming_to(pin) {
                    let arc = &cx.lib.arcs[lib_arc as usize];
                    let src = slew[src_pin.0 as usize];
                    // Latch `D -> Q` borrow edges propagate the same transition at
                    // both ends, mirroring the data pass.
                    let borrow = graph.latch_borrow.contains_key(&(src_pin.0, p as u32));
                    let legs: &[(usize, usize)] = if borrow {
                        &[(RISE, RISE), (FALL, FALL)]
                    } else {
                        arc_legs(arc)
                    };
                    for &(src_pol, dst_pol) in legs {
                        let s_max = src.slew_max[src_pol];
                        let s_min = src.slew_min[src_pol];
                        if s_max == f32::NEG_INFINITY {
                            continue;
                        }
                        if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                            || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                        {
                            continue;
                        }
                        if let Some((out_max, out_min)) =
                            arc_slew(out_net, arc, dst_pol, s_max, s_min)
                        {
                            merge_slew(&mut next, dst_pol, out_max, out_min);
                            changed = true;
                        }
                    }
                }
                for &(src_pin, lib_arc, src_pol) in &seq_in[p] {
                    let arc = &cx.lib.arcs[lib_arc as usize];
                    let src = slew[src_pin.0 as usize];
                    let s_max = src.slew_max[src_pol];
                    let s_min = src.slew_min[src_pol];
                    if s_max == f32::NEG_INFINITY {
                        continue;
                    }
                    for dst_pol in [RISE, FALL] {
                        if let Some((out_max, out_min)) =
                            arc_slew(out_net, arc, dst_pol, s_max, s_min)
                        {
                            merge_slew(&mut next, dst_pol, out_max, out_min);
                            changed = true;
                        }
                    }
                }
            }

            changed.then_some((p, next))
        };

        if level.len() < 32 {
            for &pin in level {
                if let Some((p, next)) = eval_pin(&slew, pin) {
                    slew[p] = next;
                }
            }
        } else {
            let updates: Vec<(usize, PinTimingState)> = level
                .par_iter()
                .filter_map(|&pin| eval_pin(&slew, pin))
                .collect();
            for (p, next) in updates {
                slew[p] = next;
            }
        }

        // Under the include_seq=false fallback a seq arc's source can sit in the
        // same level as its destination. The serial loop read such a source's
        // post-update slew when it stood earlier in `level_pins`; the parallel
        // body read UNREACHED and merged nothing. Replay exactly those merges
        // here, in level order, so both modes agree bit-for-bit. Sources at a
        // later position (or level) read UNREACHED serially too — replaying
        // them would add slew the serial pass never saw. In include_seq=true
        // mode seq edges are ordering edges and `lo <= r < i` never fires; on
        // the serial small-level path the body already merged the applied
        // source value and re-merging it is a no-op (max/min are idempotent).
        for (j, &pin) in level.iter().enumerate() {
            let i = lo + j;
            let p = pin.0 as usize;
            let Some(out_net) = design.pin_nets[p] else {
                continue;
            };
            for &(src_pin, lib_arc, src_pol) in &seq_in[p] {
                let r = rank[src_pin.0 as usize] as usize;
                if r < lo || r >= i {
                    continue;
                }
                let src = slew[src_pin.0 as usize];
                let s_max = src.slew_max[src_pol];
                let s_min = src.slew_min[src_pol];
                if s_max == f32::NEG_INFINITY {
                    continue;
                }
                let arc = &cx.lib.arcs[lib_arc as usize];
                for dst_pol in [RISE, FALL] {
                    if let Some((out_max, out_min)) =
                        arc_slew(out_net, arc, dst_pol, s_max, s_min)
                    {
                        merge_slew(&mut slew[p], dst_pol, out_max, out_min);
                    }
                }
            }
        }
    }
    Ok(slew)
}

/// Arrival of the propagated clock at every pin the clock source reaches through
/// combinational arcs and net wiring, per transition. Kept in a separate state so clock
/// timing can never leak into data endpoints: a pin is filled only when the clock itself
/// arrives there, and arcs contribute only from pins the clock already reached. The caller
/// copies the result onto the pins that consume clock edges (register clock pins, latch
/// enables, clock-gate clock inputs); everything else stays unreached.
///
/// The returned parity marks, per pin and transition, the clock-edge index (mod 2) of the
/// earliest edge that produced the arrival: 0 for the source rise, 1 for its fall. Inverting
/// cells flip it, so a pin behind an odd number of inversions sees its first rise on clock
/// edge 1. `u8::MAX` means unreached.
fn propagate_clock(
    cx: &Context,
    levelized: &LevelizedGraph,
    wire_delays_per_net: &[Option<[Vec<f32>; 2]>],
    unified_slew: &[PinTimingState],
) -> (Vec<PinTimingState>, Vec<[u8; 2]>) {
    let design = cx.design;
    let sdc = cx.sdc;
    let mut clk = vec![PinTimingState::UNREACHED; design.num_pins()];
    let mut parity = vec![[u8::MAX; 2]; design.num_pins()];
    // Every design row seeds its own port with that row's source latency,
    // half period and `set_input_transition` slew — the walk is
    // mode-independent: consumer seeding picks propagated vs. ideal per
    // domain, and the pulse-width oracle needs propagated arrivals on ideal
    // domains too. The dom bits ride along (harmless downstream: capture
    // identity comes from `clock_domain`, not from `clk_state`).
    for (row, clock) in sdc.clocks.iter().enumerate() {
        let Some(port_name) = clock.port.as_deref() else {
            continue;
        };
        let Some(port) = design
            .io_pins
            .iter()
            .copied()
            .find(|&p| cx.port_name(p) == port_name)
        else {
            continue;
        };
        // Each edge leaves the source at its waveform instant
        // (`edge_offset` — P/2 apart for the default 50% duty cycle).
        // The propagated slew starts at the clock port's `set_input_transition` (the port is
        // an input): `set_input_transition 0.15 [all_inputs]` gives 0.15 at directly connected
        // clock pins, while `set_clock_transition` does not reach the propagated network at
        // all (measured on sta_edge/hold_violation and sta_edge/propagated_clock).
        let lat = clock.source_latency_ns;
        let tr = sdc.input_transition_ns(port_name);
        let p = port.0 as usize;
        let dom = dom_bit(row);
        let rise = lat + clock.edge_offset(0);
        let fall = lat + clock.edge_offset(1);
        clk[p].merge(RISE, rise, rise, rise, rise, tr, tr, 1, 1, 0, 0, dom, dom);
        clk[p].merge(FALL, fall, fall, fall, fall, tr, tr, 2, 2, 0, 0, dom, dom);
        parity[p] = [0, 1];
    }

    for lvl in 1..levelized.level_offsets.len() - 1 {
        for &pin in levelized.level(lvl) {
            let p = pin.0 as usize;
            let mut next = clk[p];
            let mut next_par = parity[p];
            let mut changed = false;

            if !design.pin_is_driver[p]
                && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
            {
                let driver_state = clk[drv.0 as usize];
                if driver_state.reached(RISE) || driver_state.reached(FALL) {
                    let wire = wire_delays_per_net
                        .get(net_idx as usize)
                        .and_then(|w| w.as_ref());
                    let is_port = design.pin_cells[drv.0 as usize].is_none();
                    next = sink_state_with_wire(driver_state, wire, pin_idx, is_port, true, sdc);
                    next_par = parity[drv.0 as usize];
                    changed = true;
                }
            }

            let incoming = levelized.incoming_to(pin);
            if !incoming.is_empty()
                && let Some(out_net) = design.pin_nets[p]
            {
                for &(src_pin, lib_arc) in incoming {
                    let arc = &cx.lib.arcs[lib_arc as usize];
                    let src = clk[src_pin.0 as usize];
                    let src_par = parity[src_pin.0 as usize];
                    for &(src_pol, dst_pol) in arc_legs(arc) {
                        if !src.reached(src_pol) {
                            continue;
                        }
                        if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                            || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                        {
                            continue;
                        }
                        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol)
                        else {
                            continue;
                        };
                        // Delay lookups use the unified slew: a clock gate's enable
                        // arc can dominate the slew at its output pin, and that slew
                        // is what downstream clock arcs must see as their input slew.
                        let src_slew = unified_slew[src_pin.0 as usize];
                        let s_max = src_slew.slew_max[src_pol];
                        let s_min = src_slew.slew_min[src_pol];
                        if s_max == f32::NEG_INFINITY {
                            continue;
                        }
                        let (late_delay, late_slew) =
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_max);
                        let (early_delay, early_slew) = if s_min == s_max {
                            (late_delay, late_slew)
                        } else {
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_min)
                        };
                        let cand_min = src.arrival_min[src_pol]
                            + early_delay * sdc.derate(false, DERATE_CELL, true, src_pol);
                        // The parity of a transition is the clock-edge index that produced it;
                        // keep the one belonging to the earliest arrival at this pin.
                        if cand_min < next.arrival_min[dst_pol] {
                            next_par[dst_pol] = src_par[src_pol];
                        }
                        let cand_max = src.arrival_max[src_pol]
                            + late_delay * sdc.derate(true, DERATE_CELL, true, src_pol);
                        next.merge(
                            dst_pol,
                            cand_max,
                            cand_min,
                            cand_max,
                            cand_min,
                            late_slew,
                            early_slew,
                            1 << src_par[src_pol],
                            1 << src_par[src_pol],
                            0,
                            0,
                            src.dom_max[src_pol],
                            src.dom_min[src_pol],
                        );
                        changed = true;
                    }
                }
            }

            if changed {
                clk[p] = next;
                parity[p] = next_par;
            }
        }
    }
    (clk, parity)
}

/// Edge parity (source clock-edge index mod 2) and owning clock domain of every
/// pin transition under the ideal clock. The clock network is traversed exactly
/// like `propagate_clock` but with no timing: every reached transition keeps
/// the parity of the source edge that produces it, so a pin behind an odd
/// number of inverting cells sees its rise on clock edge 1. `u8::MAX` =
/// unreached; consumers fall back to the source-port convention (rise 0, fall 1).
/// Ties (a transition reachable from both parities, e.g. non-unate logic)
/// resolve to the first candidate in levelized order — the same
/// earliest-wins policy `propagate_clock` applies to equal arrivals.
///
/// The second return value tags each pin with the `Sdc::clocks` row whose port
/// seed reached it (`u8::MAX` when no seed did). Seeding every design row keeps
/// a second domain's clock network on its own lattice instead of folding it
/// onto the first row's, and gives every clock consumer its capture domain.
fn ideal_clock_parity(
    cx: &Context,
    levelized: &LevelizedGraph,
) -> (Vec<[u8; 2]>, Vec<u8>) {
    let design = cx.design;
    let mut par = vec![[u8::MAX; 2]; design.num_pins()];
    let mut dom = vec![u8::MAX; design.num_pins()];
    for (row, clock) in cx.sdc.clocks.iter().enumerate() {
        let Some(port_name) = clock.port.as_deref() else {
            continue;
        };
        let Some(port) = design
            .io_pins
            .iter()
            .copied()
            .find(|&p| cx.port_name(p) == port_name)
        else {
            continue;
        };
        par[port.0 as usize] = [0, 1];
        dom[port.0 as usize] = row as u8;
    }
    for lvl in 1..levelized.level_offsets.len() - 1 {
        for &pin in levelized.level(lvl) {
            let p = pin.0 as usize;
            let mut next = par[p];
            let mut next_dom = dom[p];
            if !design.pin_is_driver[p]
                && let Some((_, _, drv)) = levelized.pin_driver[p]
            {
                let d = par[drv.0 as usize];
                if d[RISE] != u8::MAX || d[FALL] != u8::MAX {
                    next = d;
                    next_dom = dom[drv.0 as usize];
                }
            }
            for &(src_pin, lib_arc) in levelized.incoming_to(pin) {
                let arc = &cx.lib.arcs[lib_arc as usize];
                let src_par = par[src_pin.0 as usize];
                for &(src_pol, dst_pol) in arc_legs(arc) {
                    if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                        || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                    {
                        continue;
                    }
                    if src_par[src_pol] != u8::MAX && next[dst_pol] == u8::MAX {
                        next[dst_pol] = src_par[src_pol];
                        next_dom = dom[src_pin.0 as usize];
                    }
                }
            }
            par[p] = next;
            dom[p] = next_dom;
        }
    }
    (par, dom)
}

/// `pub(crate)` for the cts delay breakdown's arc-leg replay.
pub(crate) fn polarities(sense: TimingSense) -> &'static [(usize, usize)] {
    match sense {
        TimingSense::PositiveUnate => &[(RISE, RISE), (FALL, FALL)],
        TimingSense::NegativeUnate => &[(RISE, FALL), (FALL, RISE)],
        TimingSense::NonUnate => &[(RISE, RISE), (FALL, RISE), (RISE, FALL), (FALL, FALL)],
    }
}

/// (src, dst) transition legs of a graph edge. Ordinary arcs apply their
/// `timing_sense`; `three_state_*` arcs use OpenSTA 3.0.16's measured edge
/// model (`report_edges` on `sta_edge/check_arcs`): the arc fires only on the
/// enable-toggling source edge — `positive_unate` fires on the source rise,
/// `negative_unate` on the source fall — and produces *both* output
/// transitions (`Z1`/`0Z` merge into dst rise, `Z0`/`1Z` into dst fall). The
/// delay/transition tables are looked up by dst polarity like any other arc.
/// `pub(crate)` for the cts delay breakdown's arc-leg replay.
pub(crate) fn arc_legs(arc: &crate::lib_db::LibTimingArc) -> &'static [(usize, usize)] {
    match arc.timing_type {
        TimingType::ThreeStateEnable | TimingType::ThreeStateDisable => {
            match arc.timing_sense {
                TimingSense::PositiveUnate => &[(RISE, RISE), (RISE, FALL)],
                TimingSense::NegativeUnate => &[(FALL, RISE), (FALL, FALL)],
                TimingSense::NonUnate => polarities(TimingSense::NonUnate),
            }
        }
        _ => polarities(arc.timing_sense),
    }
}

/// `pub(crate)` for the cts delay breakdown's driver-response replay.
pub(crate) fn delay_tables(
    arc: &crate::lib_db::LibTimingArc,
    dst_pol: usize,
) -> (Option<&NldmTable>, Option<&NldmTable>) {
    if dst_pol == RISE {
        (arc.cell_rise.as_ref(), arc.rise_transition.as_ref())
    } else {
        (arc.cell_fall.as_ref(), arc.fall_transition.as_ref())
    }
}

/// Clock transition a timing arc fires on or is derated by: every `*Falling` check/launch
/// type pairs with the falling clock edge (the transition entering the arc at the clock pin).
fn check_transition(arc: &crate::lib_db::LibTimingArc) -> usize {
    match arc.timing_type {
        TimingType::FallingEdge
        | TimingType::SetupFalling
        | TimingType::HoldFalling
        | TimingType::RecoveryFalling
        | TimingType::RemovalFalling => FALL,
        _ => RISE,
    }
}

fn constraint_table(arc: &crate::lib_db::LibTimingArc, pol: usize) -> Option<&NldmTable> {
    if pol == RISE {
        arc.rise_constraint.as_ref()
    } else {
        arc.fall_constraint.as_ref()
    }
}

/// Worst (`slew_max`) transition slew in ns at each pin, per transition. Unreached
/// pins keep `f32::NEG_INFINITY`; power table lookups treat them as missing.
#[derive(Clone, Copy, Debug, Default, Serialize)]
pub struct PinSlew {
    pub rise_ns: f32,
    pub fall_ns: f32,
}

impl PinSlew {
    pub fn reached(&self, pol: usize) -> bool {
        let s = if pol == RISE {
            self.rise_ns
        } else {
            self.fall_ns
        };
        s.is_finite() && s > 0.0
    }
}

/// Per-pin worst slews for consumers that need operating-point data (e.g.
/// `internal_power` table lookups) rather than the endpoint report. Slew is
/// exception-invariant — every source merges it unfiltered — so this replays
/// `eval_sta`'s slew legs without computing arrivals: shared preparation (the
/// propagated-clock block re-gated on `any_propagated`), the shared seed
/// state, and a slew+`reached`-only walk. A `latch_borrow` edge whose Q sits
/// off a clock net cannot be replayed — its borrow window reads real
/// arrivals — so that case falls back to the full eval tail
/// ([`eval_state_full`]), keeping the partitioned union semantics.
pub fn sta_pin_slews(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
) -> Result<Vec<PinSlew>> {
    let prepared = prepare_sta(design, lib, sdc, parasitics, true)?;
    let state = slew_eval_state(&prepared)?;
    Ok(state
        .iter()
        .map(|s| PinSlew {
            rise_ns: s.slew_max[RISE],
            fall_ns: s.slew_max[FALL],
        })
        .collect())
}

/// Zero-wire STA when `parasitics` is `None`; otherwise wire capacitance and Elmore wire delay are added.
pub fn run_sta(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
) -> Result<StaReport> {
    run_sta_inner(design, lib, sdc, parasitics, true, 0).map(|(report, _)| report)
}

/// [`run_sta`] plus `critical_paths`: the `path_count` worst-slack endpoints
/// per corner get a full startpoint -> endpoint stage trace. `0` matches
/// [`run_sta`].
pub fn run_sta_with_paths(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    path_count: usize,
) -> Result<StaReport> {
    run_sta_inner(design, lib, sdc, parasitics, true, path_count).map(|(report, _)| report)
}

/// [`run_sta`] without the per-category skip warnings on stderr; the caller
/// merges or reports the [`SkipReport`] itself.
pub fn run_sta_quiet(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
) -> Result<StaReport> {
    run_sta_inner(design, lib, sdc, parasitics, false, 0).map(|(report, _)| report)
}

/// [`run_sta_with_paths`] without the skip warnings; the corner-merge path
/// uses this so each corner can report its own warnings.
pub fn run_sta_quiet_with_paths(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    path_count: usize,
) -> Result<StaReport> {
    run_sta_inner(design, lib, sdc, parasitics, false, path_count).map(|(report, _)| report)
}

fn run_sta_inner(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    emit_warnings: bool,
    path_count: usize,
) -> Result<(StaReport, Vec<PinTimingState>)> {
    let (report, state, _) = run_sta_detail(
        design,
        lib,
        sdc,
        parasitics,
        emit_warnings,
        path_count,
    )?;
    Ok((report, state))
}

/// [`run_sta`] that also returns the per-pin timing state (the tests compare it pin by pin).
/// `pub(crate)` so the `cts` tests can read propagated clock-pin arrivals on a CTS DEF.
#[cfg(test)]
pub(crate) fn run_sta_with_state(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
) -> Result<(StaReport, Vec<PinTimingState>)> {
    let (report, state, _) = run_sta_detail(design, lib, sdc, parasitics, true, 0)?;
    Ok((report, state))
}

fn run_sta_detail(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    emit_warnings: bool,
    path_count: usize,
) -> Result<StaDetail> {
    run_sta_detail_cap(
        design,
        lib,
        sdc,
        parasitics,
        emit_warnings,
        path_count,
        EVENT_CAP,
    )
}

/// `run_sta_detail` with an `ArrivalEvent` cap override — the
/// cap-sensitivity comparison (`design/tests.md`) runs the same
/// pipeline at `usize::MAX` vs `EVENT_CAP`.
fn run_sta_detail_cap(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    emit_warnings: bool,
    path_count: usize,
    event_cap: usize,
) -> Result<StaDetail> {
    let prepared = prepare_sta(design, lib, sdc, parasitics, false)?;
    if !sdc.exceptions.is_empty() || !sdc.path_delays.is_empty() || !sdc.clock_groups.is_empty() {
        return run_sta_partitioned(&prepared, emit_warnings, path_count, event_cap);
    }
    let outcome = eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        event_cap,
    )?;
    let t_asm = crate::timing::phase("sta.assemble");
    let (mut report, polarities) = assemble_sta_report(
        outcome.entries,
        outcome.pulse_rows,
        outcome.min_period_rows,
        outcome.skipped,
        sdc,
    );
    drop(t_asm);
    if path_count > 0 {
        report.critical_paths = trace_critical_paths(
            &prepared,
            &report,
            &polarities,
            &outcome.state,
            &outcome.events,
            &[],
            &[],
            &[],
            path_count,
        );
    }
    if emit_warnings {
        emit_sta_warnings(&report);
    }
    Ok((report, outcome.state, polarities))
}

/// One seeded input port's unfiltered merge arguments, per transition:
/// `(arr_max, arr_min, slew_max, slew_min)`. `eval_sta` merges the arrival
/// fields only for ports in the run's allowed set but always merges slew —
/// downstream delay lookups depend on the physical slew at the pin.
/// `dom` carries the per-corner launch-domain masks — `[max, min]` — the
/// union of `launch_domain` bits across the corner's anchored
/// `set_input_delay` entries; an unanchored corner contributes 0 and its
/// arrivals sit at the merge sentinels.
struct PortSeed {
    pin: PinId,
    dom: [u8; 2],
    per_pol: [(f32, f32, f32, f32); 2],
}

/// One output transition of a launch's precomputed merge arguments:
/// `(arr_max, arr_min, dly_max, dly_min, slew_max, slew_min)`.
#[derive(Clone, Copy)]
struct LaunchPair {
    q: PinId,
    dst_pol: usize,
    arr_max: f32,
    arr_min: f32,
    dly_max: f32,
    dly_min: f32,
    slew_max: f32,
    slew_min: f32,
}

impl LaunchPair {
    const UNREACHED: Self = Self {
        q: PinId(0),
        dst_pol: RISE,
        arr_max: f32::NEG_INFINITY,
        arr_min: f32::NEG_INFINITY,
        dly_max: f32::NEG_INFINITY,
        dly_min: f32::NEG_INFINITY,
        slew_max: f32::NEG_INFINITY,
        slew_min: f32::NEG_INFINITY,
    };
}

/// One launch's precomputed output pairs plus the clock-edge parity that
/// launched them. `pairs` is indexed by output transition. `tag` is the CRPR
/// launch-tag bitmask for every arrival this seed produces; `dom` is the
/// `Sdc::clocks` row of the clock pin's domain — `u8::MAX` when no design
/// clock reached the pin, in which case `pairs` is all-`UNREACHED` anyway.
struct LaunchSeed {
    q: PinId,
    par: u8,
    tag: u8,
    dom: u8,
    pairs: [LaunchPair; 2],
}

/// Everything `eval_sta` needs that does not depend on which launch sources a
/// run allows: the design context, timing graph, levelization, wire delays,
/// clock seeds, and the precomputed port/launch/latch contributions.
struct StaPrepared<'a> {
    cx: Context<'a>,
    graph: TimingGraph,
    levelized: LevelizedGraph,
    wire_delays_per_net: Vec<Option<[Vec<f32>; 2]>>,
    skipped: SkipReport,
    /// Clock-consumer seeds only (propagated-clock consumers or ideal clock
    /// pins); data arrivals are merged per eval run on top of this.
    base_state: Vec<PinTimingState>,
    port_seeds: Vec<PortSeed>,
    launch_seeds: Vec<LaunchSeed>,
    latch_seeds: Vec<LaunchSeed>,
    clock_parity: Option<Vec<[u8; 2]>>,
    /// Capture-domain identity per pin: the `Sdc::clocks` row whose port seed
    /// reached the pin through the clock network, `u8::MAX` on pins no design
    /// clock reaches. Register/gate checks and latch enables read their row's
    /// period, latency and uncertainty through it.
    clock_domain: Vec<u8>,
    clock_state: Option<Vec<PinTimingState>>,
    /// CRPR launch-tag table: index 0 is the no-credit sentinel (bit 0 of every
    /// `crpr_*` mask — ports, latch clock-to-Q launches, unresolvable or
    /// contested sources); entries 1.. are a launch's `(clock net, clock edge)`
    /// pair. `u8` masks cap the table at 8 entries — past that, launches are
    /// seeded with the sentinel bit (conservative: no credit).
    crpr_tags: Vec<(NetId, usize)>,
    /// Pins whose arrival set must keep per-launch events: the reverse
    /// cone of latch-`D` checks and `latch_borrow` sources, stopping at
    /// launch/latch seed `Q` pins and input port seeds — those boundary
    /// pins are marked members (they hold the seed events the cone
    /// propagates) but are not expanded through.
    borrow_cone: Vec<bool>,
}

struct EvalOutcome {
    /// `(pin, report, polarities)` triples, unsorted; `assemble_sta_report`
    /// sorts and reduces them.
    entries: EndpointEntries,
    /// Evaluated `min_pulse_width` rows; `assemble_sta_report` sorts them.
    pulse_rows: Vec<PulseWidthCheckReport>,
    /// Evaluated `minimum_period` rows; `assemble_sta_report` sorts them.
    min_period_rows: Vec<MinPeriodCheckReport>,
    state: Vec<PinTimingState>,
    /// Per-pin per-launch events on `borrow_cone` members only (empty
    /// elsewhere). Internal to `eval_sta`'s consumers — never serialized.
    events: Vec<Vec<ArrivalEvent>>,
    skipped: SkipReport,
}

/// Run-invariant preparation: context, pi models, wire delays, timing graph,
/// levelization, clock propagation/seeding, and the per-source launch and
/// port contributions. Clock-pin state is identical for every exception
/// signature class, so it is seeded once into `base_state`.
fn prepare_sta<'a>(
    design: &'a DesignDb,
    lib: &'a LibDb,
    sdc: &'a Sdc,
    parasitics: Option<&'a NetParasitics>,
    for_slew: bool,
) -> Result<StaPrepared<'a>> {
    // Domain tags ride in `u8` masks on every arrival extreme; more than 8
    // clock rows (design and virtual) cannot be tagged.
    if sdc.clocks.len() > u8::BITS as usize {
        anyhow::bail!(
            "sta: {} clocks declared; at most {} domains can be tagged",
            sdc.clocks.len(),
            u8::BITS
        );
    }
    let mut cx = Context {
        design,
        lib,
        sdc,
        parasitics,
        pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
    };
    // Resolve `set_load` `get_nets` rules once, before any net capacitance
    // consumer: exact names only, file order (last-wins per net), missing
    // names counted like OpenSTA's per-name warning. Under parasitics the
    // annotation's replace-wire-cap semantics do not map onto the distributed
    // RC model, so resolved nets count as unresolved instead of being
    // approximated (measured restriction, `docs/results.md` 2026-11-19).
    let mut unresolved_load_selectors = 0;
    let t_loads = crate::timing::phase("sta.prepare.loads");
    if sdc.net_loads().next().is_some() {
        let net_by_name: HashMap<_, u32> = design
            .net_names
            .iter()
            .enumerate()
            .map(|(i, &s)| (s, i as u32))
            .collect();
        for (names, value_pf) in sdc.net_loads() {
            for name in names {
                match design.strings.get(name).and_then(|s| net_by_name.get(&s)) {
                    Some(&net) => cx.net_wire_loads[net as usize] = Some(value_pf),
                    None => unresolved_load_selectors += 1,
                }
            }
        }
        if parasitics.is_some() {
            unresolved_load_selectors += cx.net_wire_loads.iter().flatten().count();
            cx.net_wire_loads.fill(None);
        }
    }
    drop(t_loads);
    let build_pi = |n: usize| {
        let net = NetId(n as u32);
        let tree = parasitics?.net(net)?;
        // A lumped net gets no pi model in OpenSTA — `driver_response`'s
        // `None` arm already charges the pin-capacitance load.
        if tree.lumped {
            return None;
        }
        let pins = design.net_pins(net);
        let pi = |pol| {
            tree.pi_model(
                &pins
                    .iter()
                    .map(|&p| cx.sink_cap(p, pol))
                    .collect::<Vec<_>>(),
            )
        };
        Some([pi(RISE), pi(FALL)])
    };
    let n_nets = design.num_nets();
    let t_pi = crate::timing::phase("sta.prepare.pi_models");
    cx.pi_models = if parasitics.is_none() {
        vec![None; n_nets]
    } else if n_nets < 512 {
        (0..n_nets).map(build_pi).collect()
    } else {
        (0..n_nets).into_par_iter().map(build_pi).collect()
    };
    drop(t_pi);

    let t_wd = crate::timing::phase("sta.prepare.wire_delays");
    let wire_delays_per_net: Vec<Option<[Vec<f32>; 2]>> = if parasitics.is_some() {
        if n_nets < 512 {
            (0..n_nets)
                .map(|n| cx.wire_delays(NetId(n as u32)))
                .collect()
        } else {
            (0..n_nets)
                .into_par_iter()
                .map(|n| cx.wire_delays(NetId(n as u32)))
                .collect()
        }
    } else {
        Vec::new()
    };
    drop(t_wd);

    let mut skipped = SkipReport {
        unresolved_load_selectors,
        ..Default::default()
    };
    let t_graph = crate::timing::phase("sta.prepare.graph");
    let graph = build_graph(&cx, &mut skipped);
    drop(t_graph);
    let t_levels = crate::timing::phase("sta.prepare.levels");
    let levelized = topological_levels(&cx, &graph, false)?;
    drop(t_levels);
    // Primary inputs: ideal drivers. No clock port is a data startpoint —
    // `is_clock_port` covers every design row, so a second domain's source
    // port stays out of the data seeds too. Seeds are stored unfiltered;
    // `eval_sta` re-merges them per allowed set. `state_ports` additionally
    // feeds `propagate_slew`, which must see every source's slew regardless
    // of exception filtering.
    let mut port_seeds = Vec::new();
    let mut slew_seeds = Vec::new();
    let mut state_ports = vec![PinTimingState::UNREACHED; design.num_pins()];
    let t_ports = crate::timing::phase("sta.prepare.ports");
    for &pin in &design.io_pins {
        let p = pin.0 as usize;
        let name = cx.port_name(pin);
        if design.pin_dirs[p] != PinDir::Input || sdc.is_clock_port(name) {
            continue;
        }
        // Each anchored `set_input_delay` entry launches on its own `-clock`
        // row's grid (measured `t2_clkcor2`): the launch edge is the row's
        // rising instant — a `-waveform` instant, 0 for the default duty
        // cycle (`t2_wave`) — and `launch_domain` maps a virtual row onto
        // the design grid it coincides with, so an I/O clock sharing the
        // design period pairs same-domain instead of deferring every
        // endpoint. A corner keeps the worst candidate's arrival with the
        // union of the contributing domains; an unanchored corner leaves
        // its arrivals at the merge sentinels.
        let anchors = sdc.declared_input_clock_rows(name);
        let drive = cx.port_drive(pin, &mut skipped);
        let mut per_pol = [(0.0f32, 0.0, 0.0, 0.0); 2];
        let mut dom = [0u8; 2];
        for pol in [RISE, FALL] {
            let (slew_max, slew_min, drv_early, drv_late) = drive[pol];
            let mut arr_max = f32::NEG_INFINITY;
            let mut arr_min = f32::INFINITY;
            for &(row, delay) in &anchors[1] {
                let arr = sdc.clock_row_latency_ns(row)
                    + sdc.clocks[row].edge_offset(0)
                    + delay
                    + drv_late;
                arr_max = arr_max.max(arr);
                dom[0] |= dom_bit(launch_domain(sdc, row));
            }
            for &(row, delay) in &anchors[0] {
                let arr = sdc.clock_row_latency_ns(row)
                    + sdc.clocks[row].edge_offset(0)
                    + delay
                    + drv_early;
                arr_min = arr_min.min(arr);
                dom[1] |= dom_bit(launch_domain(sdc, row));
            }
            // An input delay is referenced to the clock's rising edge: launch parity 0.
            per_pol[pol] = (arr_max, arr_min, slew_max, slew_min);
            state_ports[p].merge(
                pol,
                arr_max,
                arr_min,
                arr_max,
                arr_min,
                slew_max,
                slew_min,
                u8::from(arr_max.is_finite()),
                0,
                u8::from(arr_max.is_finite()),
                u8::from(arr_min.is_finite()),
                dom[0],
                dom[1],
            );
        }
        // A port becomes a data startpoint only when a `set_input_delay`
        // rule names `-clock` — measured `t2_noclk`: `-clock`-less (and
        // absent) input delays produce no timed path at all in OpenSTA.
        // The port still drives its net physically, so its slew seeds
        // `base_state` below regardless; `state_ports` likewise feeds
        // `propagate_slew`, which reads only the slew fields.
        if !anchors[0].is_empty() || !anchors[1].is_empty() {
            port_seeds.push(PortSeed { pin, dom, per_pol });
        } else {
            slew_seeds.push((p, per_pol));
        }
    }
    drop(t_ports);

    let mut base_state = vec![PinTimingState::UNREACHED; design.num_pins()];
    // Unclocked input ports seed slew only — the same contribution a
    // false-path-filtered seed keeps in `eval_sta`, unconditional because
    // no exception removes a physical driver.
    for &(p, per_pol) in &slew_seeds {
        for pol in [RISE, FALL] {
            merge_slew(&mut base_state[p], pol, per_pol[pol].2, per_pol[pol].3);
        }
    }
    // The ideal walk runs unconditionally: `clock_domain` is every consumer's
    // capture-domain identity in both clock modes, and `ideal_par` supplies
    // parity wherever the propagated walk does not reach (ideal domains, and
    // pins behind cells `propagate_clock` cannot cross).
    let t_cpar = crate::timing::phase("sta.prepare.clock.parity");
    let (ideal_par, clock_domain) = ideal_clock_parity(&cx, &levelized);
    drop(t_cpar);
    let mut clock_parity = ideal_par.clone();
    let mut clock_state: Option<Vec<PinTimingState>> = None;
    let any_propagated = sdc.clocks.iter().any(|c| c.propagated);
    // OpenSTA's clock-pin vertices carry propagated source-latency +
    // cell-delay arrivals even under the ideal clock — `report_arrival`
    // shows them and `report_pulse_width_checks` measures pulse widths
    // from them. The walk therefore runs whenever any row is propagated or
    // any pulse-width check exists; it seeds every design row's port, so a
    // mixed-mode design still gets real arrivals on each clock network.
    // Pin-slew consumers (`sta_pin_slews`) never read pulse checks, clock
    // parity, or propagated-only arrivals, so the slew mode gates the block
    // on `any_propagated` alone — the propagated-consumer `base_state` copy
    // it produces is itself `any_propagated`-gated.
    if any_propagated || (!for_slew && !graph.pulse_width_checks.is_empty()) {
        // `set_clock_latency` without `-source` is ideal network latency and does
        // not apply; `-source` latency and `set_clock_transition` seed the source
        // port. Slew comes from the unified pass: OpenSTA merges clock and data
        // arcs at every vertex, so a clock gate's enable arc can dominate the
        // slew its output pin (and downstream clock pins) see. `propagate_clock`
        // uses those slews for delay lookups; the returned states carry arrival,
        // and their slew fields are overwritten with the unified values below.
        let t_cslew = crate::timing::phase("sta.prepare.clock.slew");
        let unified_slew = propagate_slew(&cx, &graph, &wire_delays_per_net, &state_ports)?;
        drop(t_cslew);
        let t_cwalk = crate::timing::phase("sta.prepare.clock.walk");
        let (mut clk_state, clk_parity) =
            propagate_clock(&cx, &levelized, &wire_delays_per_net, &unified_slew);
        for (c, u) in clk_state.iter_mut().zip(unified_slew.iter()) {
            c.slew_max = u.slew_max;
            c.slew_min = u.slew_min;
        }
        drop(t_cwalk);
        let t_cseed = crate::timing::phase("sta.prepare.clock.seed");
        if any_propagated {
            // The propagated parity is authoritative only on propagated rows;
            // ideal domains keep the ideal walk's answer so a clock pin on an
            // unpropagated domain reads parity exactly as the all-ideal mode
            // reports it.
            for (i, p) in clk_parity.iter().enumerate() {
                let propagated = clock_domain[i] != u8::MAX
                    && sdc.clocks[clock_domain[i] as usize].propagated;
                if propagated && (p[RISE] != u8::MAX || p[FALL] != u8::MAX) {
                    clock_parity[i] = *p;
                }
            }
            let consumers = graph
                .launches
                .iter()
                .map(|l| l.clk)
                .chain(graph.checks.iter().filter_map(|(_, c)| c.clk))
                .chain(graph.latch_opens.iter().map(|o| o.enable))
                .chain(graph.gating_enables.iter().map(|g| g.clk_pin))
                .chain(graph.pulse_width_checks.iter().map(|c| c.pin));
            for pin in consumers {
                let idx = pin.0 as usize;
                let dom = clock_domain[idx];
                if dom == u8::MAX || !sdc.clocks[dom as usize].propagated {
                    continue;
                }
                let s = clk_state[idx];
                if s.reached(RISE) || s.reached(FALL) {
                    base_state[idx] = s;
                }
            }
            // Clock nets on propagated domains the propagation did not reach
            // (e.g. behind a latch or an unmapped cell) keep no timing; their
            // endpoints surface as unreached. A cell-driven net on an ideal
            // domain is the same approximation the all-ideal mode reports in
            // `build_graph`, so it counts here too.
            for (net, _) in graph.clock_net.iter().enumerate().filter(|(_, c)| **c) {
                if let Some(d) = design.net_driver(NetId(net as u32))
                    && design.pin_cells[d.0 as usize].is_some()
                {
                    let idx = d.0 as usize;
                    let dom = clock_domain[idx];
                    let modelled = dom != u8::MAX
                        && sdc.clocks[dom as usize].propagated
                        && (clk_state[idx].reached(RISE) || clk_state[idx].reached(FALL));
                    if !modelled {
                        skipped.cell_driven_clock_nets += 1;
                    }
                }
            }
        }
        drop(t_cseed);
        clock_state = Some(clk_state);
    }
    // Ideal-clock seeding: every consumer whose domain row is not propagated
    // sees an edge at that row's clock latency (source + network), but the
    // edge's phase still follows the clock network: `ideal_clock_parity`
    // tracks inverting cells so a transition produced by clock-edge parity
    // `p` is seeded half a period later per unit of `p` (rise on edge 0 at
    // the latency, fall on edge 1 half a period on). `set_clock_transition`
    // is the clock pin's slew; without it the slew is zero. A propagated row
    // whose network did not reach the pin leaves it UNREACHED — the NoClock
    // skip — rather than silently taking an ideal edge.
    let clock_pins = graph
        .launches
        .iter()
        .map(|l| l.clk)
        .chain(graph.checks.iter().filter_map(|(_, c)| c.clk))
        .chain(graph.latch_opens.iter().map(|o| o.enable))
        .chain(graph.gating_enables.iter().map(|g| g.clk_pin))
        .chain(graph.pulse_width_checks.iter().map(|c| c.pin));
    let t_iseed = crate::timing::phase("sta.prepare.clock.seed");
    for clk in clock_pins {
        let idx = clk.0 as usize;
        let dom = clock_domain[idx];
        if dom == u8::MAX || sdc.clocks[dom as usize].propagated {
            continue;
        }
        let row = &sdc.clocks[dom as usize];
        let ideal_latency = row.latency_ns + row.source_latency_ns;
        let transition = row.transition_ns;
        for pol in [RISE, FALL] {
            // Unreached pins keep the source-port convention: transition
            // `pol` sits on clock-edge parity `pol`.
            let p = ideal_par[idx][pol];
            let edge_par = if p <= 1 { p as usize } else { pol };
            base_state[idx].merge(
                pol,
                ideal_latency + row.edge_offset(edge_par),
                ideal_latency + row.edge_offset(edge_par),
                ideal_latency + row.edge_offset(edge_par),
                ideal_latency + row.edge_offset(edge_par),
                transition,
                transition,
                1 << edge_par,
                1 << edge_par,
                0,
                0,
                dom_bit(dom as usize),
                dom_bit(dom as usize),
            );
        }
    }
    drop(t_iseed);
    let clock_parity = Some(clock_parity);

    // A launch produces separate late/early arrivals: the clock edge time is not
    // derated, but the cell arc delay is, per `set_timing_derate`. `edge_pol` selects which
    // clock transition launches: RISE for flip-flops, FALL for the opening of a `dlxtn` latch.
    // The clock edge's phase is already inside `clk_state`'s arrivals (real under a
    // propagated clock, parity-seeded under the ideal clock).
    // `delay_edge` is true only for latch open-edge launches: the delay-check
    // arrival (`dly`) re-bases them to the delay edge by stripping the
    // opening clock edge (measured on `latch_borrow` `delay_allregs`:
    // `u_f0/D` reports `u_ln`'s clock-to-Q delay alone). Flop and port
    // launches keep their clock edge, so their `dly` equals `arr`.
    let eval_launch = |q: PinId,
                       clk_state: PinTimingState,
                       lib_arc: u32,
                       edge_pol: usize,
                       delay_edge: bool|
     -> [LaunchPair; 2] {
        let q_net = design.pin_nets[q.0 as usize];
        let arc = &lib.arcs[lib_arc as usize];
        let mut res = [LaunchPair::UNREACHED; 2];
        // An unreached clock edge has infinite slew; do not feed it to the delay calculator.
        if !clk_state.reached(edge_pol) {
            return res;
        }
        if let Some(q_net) = q_net {
            for dst_pol in [RISE, FALL] {
                if let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol) {
                    let (late_delay, late_slew) = cx.driver_response(
                        q_net,
                        dst_pol,
                        delay_table,
                        slew_table,
                        clk_state.slew_max[edge_pol],
                    );
                    let (early_delay, early_slew) =
                        if clk_state.slew_min[edge_pol] == clk_state.slew_max[edge_pol] {
                            (late_delay, late_slew)
                        } else {
                            cx.driver_response(
                                q_net,
                                dst_pol,
                                delay_table,
                                slew_table,
                                clk_state.slew_min[edge_pol],
                            )
                        };
                    let arr_max = clk_state.arrival_max[edge_pol]
                        + late_delay * sdc.derate(true, DERATE_CELL, false, edge_pol);
                    let arr_min = clk_state.arrival_min[edge_pol]
                        + early_delay * sdc.derate(false, DERATE_CELL, false, edge_pol);
                    let (dly_max, dly_min) = if delay_edge {
                        (
                            arr_max - clk_state.arrival_max[edge_pol],
                            arr_min - clk_state.arrival_min[edge_pol],
                        )
                    } else {
                        (arr_max, arr_min)
                    };
                    res[dst_pol] = LaunchPair {
                        q,
                        dst_pol,
                        arr_max,
                        arr_min,
                        dly_max,
                        dly_min,
                        slew_max: late_slew,
                        slew_min: early_slew,
                    };
                }
            }
        }
        res
    };
    // Clock-edge parity (mod 2) of the edge that launches `edge` at clock pin `clk`:
    // the propagated clock's tracked parity, or the ideal clock's parity walk
    // (which sees inverting paths). Recorded on the launched arrivals so endpoint
    // checks can tell whether the capture edge is the first edge after the launch.
    let launch_parity = |clk: PinId, edge: usize| -> u8 {
        clock_parity
            .as_ref()
            .and_then(|p| p.get(clk.0 as usize).map(|e| e[edge]))
            .filter(|&v| v <= 1)
            .unwrap_or(edge as u8)
    };
    // CRPR launch tags: each distinct `(launch clock net, launch edge)` gets a
    // bit so a data-pin extreme records which clock network launched it — the
    // credit is per path, not per cone. Launches whose clock pin sits on no
    // net, and every launch once the table overflows the `u8` mask, degrade to
    // the sentinel bit (no credit).
    let mut crpr_tags: Vec<(NetId, usize)> = vec![(NetId(u32::MAX), usize::MAX)];
    for l in &graph.launches {
        let Some(net) = design.pin_nets[l.clk.0 as usize] else {
            continue;
        };
        let tag = (net, l.edge);
        if !crpr_tags.contains(&tag) {
            crpr_tags.push(tag);
        }
    }
    let launch_tag = |l: &LaunchArc| -> u8 {
        if crpr_tags.len() > u8::BITS as usize {
            return 1;
        }
        let Some(net) = design.pin_nets[l.clk.0 as usize] else {
            return 1;
        };
        let idx = crpr_tags
            .iter()
            .position(|&t| t == (net, l.edge))
            .expect("tag interned above");
        1 << idx
    };
    // Launch and latch-open contributions are run-invariant — they read only
    // clock-pin state, which `base_state` already carries — so the pairs are
    // computed once here; `eval_sta` merges them filtered by allowed source.
    // A register on no declared clock net still launches clk->Q from edge 0 —
    // OpenSTA drops its ordinary checks (`t2_u1`) but times a `-to` delay
    // check on it (`t2_u2`), so the launch must exist. The zero dom mask it
    // carries defers the ordinary checks as `UndeclaredLaunch`.
    let launch_pairs = |l: &LaunchArc| -> [LaunchPair; 2] {
        let clk_state = base_state[l.clk.0 as usize];
        if clk_state.reached(l.edge) || clock_domain[l.clk.0 as usize] != u8::MAX {
            eval_launch(l.q, clk_state, l.lib_arc, l.edge, false)
        } else {
            // OpenSTA launches an unclocked register's clk->Q at edge 0
            // with the clock pin's real vertex slew — the driver chain's
            // output slew, not a zero seed (`t2_u2`: u_clkb drives cb,
            // measured ~0.04 at u_fb0/CLK).
            let mut zero = PinTimingState::UNREACHED;
            let s = driver_input_slew(&cx, &levelized, design, sdc, l.clk, l.edge, 16);
            zero.merge(l.edge, 0.0, 0.0, 0.0, 0.0, s, s, 0, 0, 0, 0, 0, 0);
            eval_launch(l.q, zero, l.lib_arc, l.edge, false)
        }
    };
    let t_launch = crate::timing::phase("sta.prepare.launch");
    let launch_seeds: Vec<LaunchSeed> = if graph.launches.len() < 64 {
        graph
            .launches
            .iter()
            .map(|l| LaunchSeed {
                q: l.q,
                par: launch_parity(l.clk, l.edge),
                tag: launch_tag(l),
                dom: clock_domain[l.clk.0 as usize],
                pairs: launch_pairs(l),
            })
            .collect()
    } else {
        graph
            .launches
            .par_iter()
            .map(|l| LaunchSeed {
                q: l.q,
                par: launch_parity(l.clk, l.edge),
                tag: launch_tag(l),
                dom: clock_domain[l.clk.0 as usize],
                pairs: launch_pairs(l),
            })
            .collect()
    };
    // A latch opens on the clock transition named by `open_pol` (FALL for `dlxtn`,
    // RISE for `dlxtp`). The enable pin's seeded state already carries the edge's
    // phase (real under a propagated clock, parity-seeded under the ideal clock).
    // `open_pol` is passed in both modes so `-fall` derates reach the arc.
    let latch_seeds: Vec<LaunchSeed> = graph
        .latch_opens
        .iter()
        .map(|open| LaunchSeed {
            q: open.q,
            par: launch_parity(open.enable, open.open_pol),
            // Latch clock-to-Q launches take the sentinel: latch CRPR is not
            // modelled, so arrivals through the open edge claim no credit.
            tag: 1,
            dom: clock_domain[open.enable.0 as usize],
            pairs: eval_launch(
                open.q,
                base_state[open.enable.0 as usize],
                open.lib_arc,
                open.open_pol,
                true,
            ),
        })
        .collect();
    drop(t_launch);

    // Borrow cone: pins whose arrivals must keep per-launch events. Reverse
    // BFS from latch-`D` checks and `latch_borrow` sources through
    // combinational arcs and net driver hops, under the same guards the
    // forward walk applies (`!clock_net` on both hops). Sequential and port
    // seed pins are marked members but not expanded — their events come
    // from the seeds, and sequential outputs have no combinational in-arcs.
    let mut borrow_cone = vec![false; design.num_pins()];
    {
        let mut seeds: HashSet<u32> = HashSet::new();
        for s in &port_seeds {
            seeds.insert(s.pin.0);
        }
        for s in launch_seeds.iter().chain(&latch_seeds) {
            seeds.insert(s.q.0);
        }
        let mut stack: Vec<u32> = Vec::new();
        for &(d, check) in &graph.checks {
            if check.latch {
                stack.push(d);
            }
        }
        for &(d_pin, _) in graph.latch_borrow.keys() {
            stack.push(d_pin);
        }
        while let Some(p) = stack.pop() {
            let pi = p as usize;
            if borrow_cone[pi] {
                continue;
            }
            borrow_cone[pi] = true;
            if seeds.contains(&p) {
                continue;
            }
            if let Some(out_net) = design.pin_nets[pi]
                && !graph.clock_net[out_net.0 as usize]
            {
                for &(src, _) in levelized.incoming_to(PinId(p)) {
                    stack.push(src.0);
                }
            }
            if !design.pin_is_driver[pi]
                && let Some((net_idx, _, drv)) = levelized.pin_driver[pi]
                && !graph.clock_net[net_idx as usize]
            {
                stack.push(drv.0);
            }
        }
    }

    Ok(StaPrepared {
        cx,
        graph,
        levelized,
        wire_delays_per_net,
        skipped,
        base_state,
        port_seeds,
        launch_seeds,
        latch_seeds,
        clock_parity,
        clock_domain,
        clock_state,
        crpr_tags,
        borrow_cone,
    })
}

/// `eval_sta`'s seed pass: `base_state` plus the port and launch/latch
/// contributions. Every source merges slew unconditionally — `allowed` flips
/// only the arrival half of each merge — so `None` produces the unfiltered
/// state the slew replay also seeds from.
fn eval_seed_state(prepared: &StaPrepared, allowed: Option<&HashSet<u32>>) -> Vec<PinTimingState> {
    let mut state = prepared.base_state.clone();
    for seed in &prepared.port_seeds {
        let p = seed.pin.0 as usize;
        let ok = allowed.is_none_or(|a| a.contains(&seed.pin.0));
        for pol in [RISE, FALL] {
            let (arr_max, arr_min, slew_max, slew_min) = seed.per_pol[pol];
            if ok {
                // A port is no flip-flop launch: the CRPR sentinel bit. The
                // par/dom masks are per corner — an unanchored corner's
                // sentinel arrivals carry no domain or parity bits.
                state[p].merge(
                    pol,
                    arr_max,
                    arr_min,
                    arr_max,
                    arr_min,
                    slew_max,
                    slew_min,
                    u8::from(arr_max.is_finite()),
                    0,
                    u8::from(arr_max.is_finite()),
                    u8::from(arr_min.is_finite()),
                    seed.dom[0],
                    seed.dom[1],
                );
            } else {
                state[p].merge(
                    pol,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    slew_max,
                    slew_min,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                );
            }
        }
    }
    for seed in prepared.launch_seeds.iter().chain(&prepared.latch_seeds) {
        let ok = allowed.is_none_or(|a| a.contains(&seed.q.0));
        for pair in seed.pairs.iter() {
            if pair.arr_max > f32::NEG_INFINITY {
                if ok {
                    state[pair.q.0 as usize].merge(
                        pair.dst_pol,
                        pair.arr_max,
                        pair.arr_min,
                        pair.dly_max,
                        pair.dly_min,
                        pair.slew_max,
                        pair.slew_min,
                        1 << seed.par,
                        1 << seed.par,
                        seed.tag,
                        seed.tag,
                        dom_bit(seed.dom as usize),
                        dom_bit(seed.dom as usize),
                    );
                } else {
                    state[pair.q.0 as usize].merge(
                        pair.dst_pol,
                        f32::NEG_INFINITY,
                        f32::INFINITY,
                        f32::NEG_INFINITY,
                        f32::INFINITY,
                        pair.slew_max,
                        pair.slew_min,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                    );
                }
            }
        }
    }
    state
}

/// `eval_sta`'s event seed pass: one [`ArrivalEvent`] per reached seed
/// corner on each `borrow_cone` pin. Mirrors `eval_seed_state`'s `allowed`
/// filter exactly — a disallowed seed produces no events (the scalar still
/// merges its slew/sentinels). `origin` is the dense seed ordinal in
/// `(port_seeds, launch_seeds, latch_seeds)` order.
fn eval_seed_events(
    prepared: &StaPrepared,
    allowed: Option<&HashSet<u32>>,
) -> Vec<Vec<ArrivalEvent>> {
    let design = prepared.cx.design;
    let mut events = vec![Vec::new(); design.num_pins()];
    let mut origin = 0u32;
    for seed in &prepared.port_seeds {
        let ok = allowed.is_none_or(|a| a.contains(&seed.pin.0));
        if ok && prepared.borrow_cone[seed.pin.0 as usize] {
            for pol in [RISE, FALL] {
                let (arr_max, arr_min, slew_max, slew_min) = seed.per_pol[pol];
                // A corner with no finite arrival on either side seeds no event.
                if arr_max <= f32::NEG_INFINITY && arr_min >= f32::INFINITY {
                    continue;
                }
                // Ports pass arrival as delay and carry the per-corner
                // domain masks; the `par_min = 0` / `crpr_min = finite`
                // split mirrors `eval_seed_state` verbatim.
                events[seed.pin.0 as usize].push(ArrivalEvent {
                    origin,
                    pol: pol as u8,
                    arrival_max: arr_max,
                    arrival_min: arr_min,
                    dly_max: arr_max,
                    dly_min: arr_min,
                    slew_max,
                    slew_min,
                    par_max: u8::from(arr_max.is_finite()),
                    par_min: 0,
                    crpr_max: u8::from(arr_max.is_finite()),
                    crpr_min: u8::from(arr_min.is_finite()),
                    dom_max: seed.dom[0],
                    dom_min: seed.dom[1],
                });
            }
        }
        origin += 1;
    }
    for seed in prepared.launch_seeds.iter().chain(&prepared.latch_seeds) {
        let ok = allowed.is_none_or(|a| a.contains(&seed.q.0));
        if ok && prepared.borrow_cone[seed.q.0 as usize] {
            for pair in seed.pairs.iter() {
                if pair.arr_max > f32::NEG_INFINITY {
                    events[pair.q.0 as usize].push(ArrivalEvent {
                        origin,
                        pol: pair.dst_pol as u8,
                        arrival_max: pair.arr_max,
                        arrival_min: pair.arr_min,
                        dly_max: pair.dly_max,
                        dly_min: pair.dly_min,
                        slew_max: pair.slew_max,
                        slew_min: pair.slew_min,
                        par_max: 1 << seed.par,
                        par_min: 1 << seed.par,
                        crpr_max: seed.tag,
                        crpr_min: seed.tag,
                        dom_max: dom_bit(seed.dom as usize),
                        dom_min: dom_bit(seed.dom as usize),
                    });
                }
            }
        }
        origin += 1;
    }
    events
}

/// One exception-signature eval run: seed `base_state` with the allowed
/// sources' arrivals (every source still merges slew), propagate data through
/// the levelized graph, and collect endpoint candidates.
/// `disabled_borrow` holds `(D, Q)` latch borrow arcs silenced for this class:
/// a `set_max_delay` covering a latch's D pin stops the transparent `D -> Q`
/// forward for every downstream path of the class — covered endpoints or not
/// (measured on `latch_borrow` `delay_from`: `u_f2/D` loses the `p_lp -> u_lp
/// D -> Q` contribution even though its own launch is uncovered). Slew still
/// propagates — slew is physical, not path-scoped.
fn eval_sta(
    prepared: &StaPrepared,
    allowed: Option<&HashSet<u32>>,
    disabled_borrow: &HashSet<(u32, u32)>,
    skipped_seed: SkipReport,
    event_cap: usize,
) -> Result<EvalOutcome> {
    let cx = &prepared.cx;
    let (design, lib, sdc) = (cx.design, cx.lib, cx.sdc);
    let graph = &prepared.graph;
    let levelized = &prepared.levelized;
    let wire_delays_per_net = &prepared.wire_delays_per_net;
    let t_seeds = crate::timing::phase("sta.eval.seeds");
    let mut state = eval_seed_state(prepared, allowed);
    let mut events = eval_seed_events(prepared, allowed);
    drop(t_seeds);

    let t_walk = crate::timing::phase("sta.eval.walk");
    for lvl in 1..levelized.level_offsets.len() - 1 {
        let level = levelized.level(lvl);
        let eval_pin = |state: &[PinTimingState],
                        events: &[Vec<ArrivalEvent>],
                        pin: PinId|
         -> Option<(usize, PinTimingState, Vec<ArrivalEvent>)> {
            let p = pin.0 as usize;
            let mut next = state[p];
            // Seed events survive; propagation appends through `merge_event`.
            let mut next_events: Vec<ArrivalEvent> = if prepared.borrow_cone[p] {
                events[p].clone()
            } else {
                Vec::new()
            };
            let mut changed = false;
            let mut events_changed = false;

            if !design.pin_is_driver[p]
                && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
                // A pin on a clock net keeps the clock state the consumer seeding wrote;
                // a reached data driver must not overwrite it with a data arrival.
                && !graph.clock_net[net_idx as usize]
            {
                let driver_state = state[drv.0 as usize];
                let net_wire = || {
                    wire_delays_per_net
                        .get(net_idx as usize)
                        .and_then(|w| w.as_ref())
                };
                let is_port = design.pin_cells[drv.0 as usize].is_none();
                // Event analogue of `sink_state_with_wire`: each driver
                // event shifts by this sink's wire delay and slew
                // degradation, transition unchanged. Runs ahead of the
                // scalar `reached`/`slew_reached` split — `reached` tests
                // only the max corner, and a driver holding min-only
                // events (`arrival_max = -INF`, `arrival_min` finite)
                // must still cross the net, matching the arc-leg event
                // propagation below which precedes its own `!reached`
                // scalar gate.
                if prepared.borrow_cone[p] && !events[drv.0 as usize].is_empty() {
                    for e in &events[drv.0 as usize] {
                        let mut ev = *e;
                        shift_event_wire(&mut ev, net_wire(), pin_idx, is_port, sdc);
                        merge_event(&mut next_events, ev, event_cap);
                    }
                    events_changed = true;
                }
                if driver_state.reached(RISE) || driver_state.reached(FALL) {
                    next = sink_state_with_wire(driver_state, net_wire(), pin_idx, is_port, false, sdc);
                    changed = true;
                } else if slew_reached(&driver_state, RISE) || slew_reached(&driver_state, FALL) {
                    // An unclocked or false-path-filtered driver carries no
                    // arrival, yet still drives the net physically — propagate
                    // slew so `sta_pin_slews` stays honest for power.
                    let sink = slew_sink(driver_state, net_wire(), pin_idx, is_port);
                    for pol in [RISE, FALL] {
                        merge_slew(&mut next, pol, sink.slew_max[pol], sink.slew_min[pol]);
                    }
                    changed = true;
                }
            }

            let incoming = levelized.incoming_to(PinId(p as u32));
            if !incoming.is_empty()
                && let Some(out_net) = design.pin_nets[p]
                && !graph.clock_net[out_net.0 as usize]
            {
                for &(src_pin, lib_arc) in incoming {
                    let arc = &lib.arcs[lib_arc as usize];
                    let src = state[src_pin.0 as usize];
                    let borrow = graph.latch_borrow.get(&(src_pin.0, p as u32));
                    // A covered `set_max_delay` silences the latch's transparent
                    // forward class-wide; the arc still merges slew.
                    let borrow_disabled =
                        borrow.is_some() && disabled_borrow.contains(&(src_pin.0, p as u32));
                    // OpenSTA propagates the transparent `D -> Q` path with the same
                    // transition at both ends (a `v` arrival at D launches `v` at Q),
                    // even where the Q_N arc is negative-unate, so latch borrow edges
                    // launch each transition from the same-polarity arrival.
                    let legs: &[(usize, usize)] = if borrow.is_some() {
                        &[(RISE, RISE), (FALL, FALL)]
                    } else {
                        arc_legs(arc)
                    };
                    for &(src_pol, dst_pol) in legs {
                        let reached = src.reached(src_pol);
                        // Slew propagation is physical: an unclocked or
                        // false-path-filtered source carries no arrival yet
                        // still drives its net — pass slew-only legs through.
                        if !reached && !slew_reached(&src, src_pol) {
                            continue;
                        }
                        if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                            || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                        {
                            continue;
                        }
                        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol)
                        else {
                            continue;
                        };
                        let s_max = src.slew_max[src_pol];
                        let s_min = src.slew_min[src_pol];
                        let (late_delay, late_slew) =
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_max);
                        let (early_delay, early_slew) = if s_min == s_max {
                            (late_delay, late_slew)
                        } else {
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_min)
                        };
                        // Per-launch events propagate through ordinary arcs
                        // even when the scalar `reached` gate below would
                        // `continue` — a src pin can be scalar-!reached while
                        // holding min-only events whose early corner must
                        // still advance. Both arrival corners advance
                        // unconditionally; sentinels survive the adds.
                        if borrow.is_none() && prepared.borrow_cone[p] {
                            for e in &events[src_pin.0 as usize] {
                                if e.pol as usize != src_pol {
                                    continue;
                                }
                                let (ld, ls) = cx.driver_response(
                                    out_net,
                                    dst_pol,
                                    delay_table,
                                    slew_table,
                                    e.slew_max,
                                );
                                let (ed, es) = if e.slew_min == e.slew_max {
                                    (ld, ls)
                                } else {
                                    cx.driver_response(
                                        out_net,
                                        dst_pol,
                                        delay_table,
                                        slew_table,
                                        e.slew_min,
                                    )
                                };
                                let late_d = ld * sdc.derate(true, DERATE_CELL, false, src_pol);
                                let early_d =
                                    ed * sdc.derate(false, DERATE_CELL, false, src_pol);
                                merge_event(
                                    &mut next_events,
                                    ArrivalEvent {
                                        origin: e.origin,
                                        pol: dst_pol as u8,
                                        arrival_max: e.arrival_max + late_d,
                                        arrival_min: e.arrival_min + early_d,
                                        dly_max: e.dly_max + late_d,
                                        dly_min: e.dly_min + early_d,
                                        slew_max: ls,
                                        slew_min: es,
                                        par_max: e.par_max,
                                        par_min: e.par_min,
                                        crpr_max: e.crpr_max,
                                        crpr_min: e.crpr_min,
                                        dom_max: e.dom_max,
                                        dom_min: e.dom_min,
                                    },
                                    event_cap,
                                );
                            }
                            events_changed = true;
                        }
                        if borrow_disabled || !reached {
                            merge_slew(&mut next, dst_pol, late_slew, early_slew);
                            changed = true;
                            continue;
                        }
                        // Latch `D -> Q` transparent path: only the late side borrows; the early
                        // arrival at Q comes from the open-edge clock-to-Q arc instead. Each
                        // surviving D-pin event launches at its own clamped arrival — the
                        // borrow cap is per event because uncertainty and setup read the
                        // event's domain and slew, not the collapsed extremes. Data arriving
                        // before the latch opens contributes nothing — the clock-to-Q launch
                        // covers it. `dly` goes through the same cap; the early side
                        // contributes nothing (clock-to-Q-only launch rule, as for arrivals).
                        if let Some(&li) = borrow {
                            let info = &graph.latch_info[li as usize];
                            let en = state[info.enable.0 as usize];
                            let close_pol = 1 - info.open_pol;
                            let en_dom = prepared.clock_domain[info.enable.0 as usize];
                            if !en.reached(info.open_pol)
                                || !en.reached(close_pol)
                                || en_dom == u8::MAX
                            {
                                continue;
                            }
                            // The borrow window and cap read the enable's own
                            // domain row — a latch on a second clock borrows
                            // against its period and uncertainty, not the
                            // design clock's.
                            let en_clk = &sdc.clocks[en_dom as usize];
                            let open = en.arrival_min[info.open_pol];
                            let mut close = en.arrival_min[close_pol];
                            if close <= open {
                                close += en_clk.period_ns;
                            }
                            let pulse = close - open;
                            let Some(setup_table) =
                                constraint_table(&lib.arcs[info.setup_arc as usize], src_pol)
                            else {
                                continue;
                            };
                            // A borrowed launch is anchored to the latch's own
                            // open edge — domain, parity and (sentinel) CRPR
                            // tag are the enable's, not the data source's, so
                            // `u_ln -> u_fb0` pairs ckb->ckb even though `d2`
                            // launched cka (`t2_xlat`).
                            let open_par = prepared
                                .clock_parity
                                .as_deref()
                                .and_then(|p| {
                                    p.get(info.enable.0 as usize).map(|e| e[info.open_pol])
                                })
                                .filter(|&v| v <= 1)
                                .unwrap_or(info.open_pol as u8);
                            // Every surviving D-pin event launches its own
                            // arrival at Q — scalar `next` and the cone's
                            // event table get the same per-event value. The
                            // dst event inherits the enable's open-edge
                            // masks (the borrow is mid-path, not a new
                            // launch) and the D event's `origin`.
                            let setup_trans =
                                check_transition(&lib.arcs[info.setup_arc as usize]);
                            let par_m = 1u8 << open_par;
                            let dom_m = dom_bit(en_dom as usize);
                            let cone_dst = prepared.borrow_cone[p];
                            for e in &events[src_pin.0 as usize] {
                                if e.pol as usize != src_pol {
                                    continue;
                                }
                                let unc_e =
                                    unc_worst(sdc, e.dom_max, en_dom as usize, false);
                                if e.arrival_max <= open - unc_e {
                                    continue;
                                }
                                // Transparency windows repeat every clock
                                // period. Data landing inside window_k
                                // borrows window_{k-1}'s saturated budget —
                                // OpenSTA scores `t2_xlat2` `u_ln`'s 1.9 ns
                                // (inside window [1.7, 2.2]) against window
                                // 0's clamp and launches Q at 1.1545 ns.
                                // Dead-zone data past window_k's close is
                                // judged by the causality bound below,
                                // folded back k periods so window_0's
                                // `k_e`/bound apply.
                                let k_win = ((e.arrival_max - open)
                                    / en_clk.period_ns)
                                    .floor()
                                    .max(0.0);
                                let phase = e.arrival_max - open - k_win * en_clk.period_ns;
                                let (arr_c, dly_c, off) = if phase > pulse {
                                    (
                                        e.arrival_max - k_win * en_clk.period_ns,
                                        e.dly_max - k_win * en_clk.period_ns,
                                        k_win * en_clk.period_ns,
                                    )
                                } else {
                                    let back = (k_win - 1.0).max(0.0) * en_clk.period_ns;
                                    (e.arrival_max - back, e.dly_max - back, back)
                                };
                                let setup_e = eval_nldm_constraint(
                                    setup_table,
                                    e.slew_max,
                                    en.slew_max[close_pol],
                                ) * sdc.derate(true, DERATE_CHECK, false, setup_trans);
                                let k_e = open + pulse - unc_e - setup_e;
                                let (ld_e, ls_e) = cx.driver_response(
                                    out_net,
                                    dst_pol,
                                    delay_table,
                                    slew_table,
                                    e.slew_max,
                                );
                                // The borrow dst event carries only the
                                // late corner — the min side stays at
                                // the unreached sentinels — so only the
                                // early slew lookup is needed.
                                let es_e = if e.slew_min == e.slew_max {
                                    ls_e
                                } else {
                                    cx.driver_response(
                                        out_net,
                                        dst_pol,
                                        delay_table,
                                        slew_table,
                                        e.slew_min,
                                    )
                                    .1
                                };
                                let late_d =
                                    ld_e * sdc.derate(true, DERATE_CELL, false, src_pol);
                                // Causality bound: the clamped launch lands
                                // at `k_e + late_d`; dead-zone data arriving
                                // well past it cannot have caused that Q
                                // transition — OpenSTA pairs such arrivals
                                // with the next window's required time
                                // instead of borrowing (`latch_parasitic`:
                                // `u_lb1/Q -> u_lb2/D` 2.87 ns rejects,
                                // `en -> u_la3/D` 2.75 ns borrows). The
                                // pulse-fraction margin admits
                                // `latch_borrow`'s dead-zone `p_lp` arrivals
                                // (3.12/3.16 ns vs close 2.5) that OpenSTA
                                // clamps to `k_e` as well.
                                if phase > pulse
                                    && arr_c > k_e + late_d + unc_e + 0.2 * pulse
                                {
                                    continue;
                                }
                                let arr_e = arr_c.min(k_e) + late_d + off;
                                let dly_e = dly_c.min(k_e) + late_d + off;
                                next.merge(
                                    dst_pol,
                                    arr_e,
                                    f32::INFINITY,
                                    dly_e,
                                    f32::INFINITY,
                                    ls_e,
                                    es_e,
                                    par_m,
                                    0,
                                    1,
                                    0,
                                    dom_m,
                                    0,
                                );
                                if cone_dst {
                                    merge_event(
                                        &mut next_events,
                                        ArrivalEvent {
                                            origin: e.origin,
                                            pol: dst_pol as u8,
                                            arrival_max: arr_e,
                                            arrival_min: f32::INFINITY,
                                            dly_max: dly_e,
                                            dly_min: f32::INFINITY,
                                            slew_max: ls_e,
                                            slew_min: es_e,
                                            par_max: par_m,
                                            par_min: 0,
                                            crpr_max: 1,
                                            crpr_min: 0,
                                            dom_max: dom_m,
                                            dom_min: 0,
                                        },
                                        event_cap,
                                    );
                                }
                            }
                            events_changed |= cone_dst;
                            changed = true;
                            continue;
                        }
                        next.merge(
                            dst_pol,
                            src.arrival_max[src_pol]
                                + late_delay * sdc.derate(true, DERATE_CELL, false, src_pol),
                            src.arrival_min[src_pol]
                                + early_delay * sdc.derate(false, DERATE_CELL, false, src_pol),
                            src.dly_max[src_pol]
                                + late_delay * sdc.derate(true, DERATE_CELL, false, src_pol),
                            src.dly_min[src_pol]
                                + early_delay * sdc.derate(false, DERATE_CELL, false, src_pol),
                            late_slew,
                            early_slew,
                            src.par_max[src_pol],
                            src.par_min[src_pol],
                            src.crpr_max[src_pol],
                            src.crpr_min[src_pol],
                            src.dom_max[src_pol],
                            src.dom_min[src_pol],
                        );
                        changed = true;
                    }
                }
            }

            (changed || events_changed).then_some((p, next, next_events))
        };

        if level.len() < 32 {
            for &pin in level {
                if let Some((p, next, nev)) = eval_pin(&state, &events, pin) {
                    state[p] = next;
                    events[p] = nev;
                }
            }
        } else {
            let updates: Vec<(usize, PinTimingState, Vec<ArrivalEvent>)> = level
                .par_iter()
                .filter_map(|&pin| eval_pin(&state, &events, pin))
                .collect();
            for (p, next, nev) in updates {
                state[p] = next;
                events[p] = nev;
            }
        }
    }
    drop(t_walk);

    let t_ep = crate::timing::phase("sta.eval.endpoints");
    let (entries, pulse_rows, min_period_rows, skipped) = collect_endpoints(
        cx,
        graph,
        levelized,
        prepared.clock_state.as_deref(),
        &state,
        &events,
        prepared.clock_parity.as_deref(),
        &prepared.clock_domain,
        &prepared.crpr_tags,
        skipped_seed,
    )?;
    drop(t_ep);
    Ok(EvalOutcome {
        entries,
        pulse_rows,
        min_period_rows,
        state,
        events,
        skipped,
    })
}

/// `sta_pin_slews`'s fallback predicate: a `latch_borrow` edge whose Q pin
/// drives a non-clock net carries an arrival-coupled slew decision (the borrow
/// window `eval_sta` computes) that the slew replay cannot reproduce. A Q on a
/// clock net is safe — the `!clock_net` guard silences the leg in both paths.
fn uncovered_borrow(prepared: &StaPrepared) -> bool {
    let design = prepared.cx.design;
    prepared.graph.latch_borrow.keys().any(|&(_d, q)| {
        design.pin_nets[q as usize].is_some_and(|n| !prepared.graph.clock_net[n.0 as usize])
    })
}

/// The per-pin state `run_sta_detail`'s dispatch produces. Everything up to
/// the assembled report still runs — `eval_sta` collects endpoints, and the
/// partitioned branch builds a full report that is then discarded.
/// `sta_pin_slews` reaches for this only when the slew replay cannot
/// reproduce an arrival-coupled decision (`latch_borrow` off a clock net);
/// a partitioned run is required there because the union of per-class slew
/// maps, not one class's, is today's `PinSlew` output.
fn eval_state_full(prepared: &StaPrepared) -> Result<Vec<PinTimingState>> {
    let sdc = prepared.cx.sdc;
    if !sdc.exceptions.is_empty() || !sdc.path_delays.is_empty() || !sdc.clock_groups.is_empty() {
        return Ok(run_sta_partitioned(prepared, false, 0, EVENT_CAP)?.1);
    }
    Ok(eval_sta(
        prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        EVENT_CAP,
    )?
    .state)
}

/// `eval_sta`'s levelized walk restricted to what `slew_max`/`slew_min` read:
/// the same net-sink and arc legs, the same `driver_response` lookups, but
/// slew merges only. `arrival_max` carries a `reached` marker instead of a
/// real arrival — eval's leg gate is `reached || slew_reached` and `reached`
/// is not implied by `slew_reached` (a propagated clock pin can be
/// arrival-reached with `slew_max = -inf` and still fire the gate), so the
/// marker must track which sources eval would count as reached. The replay
/// never reads `arrival_max` for value. The one arrival-coupled slew decision
/// — the borrow window on a `latch_borrow` edge — is unreachable here: the
/// caller routes any borrow edge whose Q sits off a clock net through
/// [`eval_state_full`] instead.
fn slew_eval(prepared: &StaPrepared) -> Vec<PinTimingState> {
    let cx = &prepared.cx;
    let (design, lib) = (cx.design, cx.lib);
    let graph = &prepared.graph;
    let levelized = &prepared.levelized;
    let wire_delays_per_net = &prepared.wire_delays_per_net;
    let t_seeds = crate::timing::phase("sta.slew.seeds");
    let mut state = eval_seed_state(prepared, None);
    drop(t_seeds);

    let t_walk = crate::timing::phase("sta.slew.walk");
    for lvl in 1..levelized.level_offsets.len() - 1 {
        let level = levelized.level(lvl);
        let eval_pin = |state: &[PinTimingState], pin: PinId| -> Option<(usize, PinTimingState)> {
            let p = pin.0 as usize;
            let mut next = state[p];
            let mut changed = false;

            if !design.pin_is_driver[p]
                && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
                // Same guard as `eval_sta`: a pin on a clock net keeps exactly
                // its seed slew — no wire slew merges there.
                && !graph.clock_net[net_idx as usize]
            {
                let driver_state = state[drv.0 as usize];
                let net_wire = || {
                    wire_delays_per_net
                        .get(net_idx as usize)
                        .and_then(|w| w.as_ref())
                };
                let is_port = design.pin_cells[drv.0 as usize].is_none();
                if driver_state.reached(RISE) || driver_state.reached(FALL) {
                    // Whole-state assignment, as eval's `sink_state_with_wire`:
                    // the sink inherits the driver's `reached` markers through
                    // `arrival_max` exactly as the arrival merge would set them.
                    next = slew_sink(driver_state, net_wire(), pin_idx, is_port);
                    changed = true;
                } else if slew_reached(&driver_state, RISE) || slew_reached(&driver_state, FALL) {
                    let sink = slew_sink(driver_state, net_wire(), pin_idx, is_port);
                    for pol in [RISE, FALL] {
                        merge_slew(&mut next, pol, sink.slew_max[pol], sink.slew_min[pol]);
                    }
                    changed = true;
                }
            }

            let incoming = levelized.incoming_to(PinId(p as u32));
            if !incoming.is_empty()
                && let Some(out_net) = design.pin_nets[p]
                && !graph.clock_net[out_net.0 as usize]
            {
                for &(src_pin, lib_arc) in incoming {
                    let arc = &lib.arcs[lib_arc as usize];
                    let src = state[src_pin.0 as usize];
                    // Borrow legs keep eval's same-polarity leg set even though
                    // the fallback means this lookup never decides a merge —
                    // the leg set cannot drift from eval's.
                    let legs: &[(usize, usize)] =
                        if graph.latch_borrow.contains_key(&(src_pin.0, p as u32)) {
                            &[(RISE, RISE), (FALL, FALL)]
                        } else {
                            arc_legs(arc)
                        };
                    for &(src_pol, dst_pol) in legs {
                        let reached = src.reached(src_pol);
                        if !reached && !slew_reached(&src, src_pol) {
                            continue;
                        }
                        if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                            || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                        {
                            continue;
                        }
                        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol)
                        else {
                            continue;
                        };
                        let s_max = src.slew_max[src_pol];
                        let s_min = src.slew_min[src_pol];
                        let (_late_delay, late_slew) =
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_max);
                        let early_slew = if s_min == s_max {
                            late_slew
                        } else {
                            cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_min)
                                .1
                        };
                        merge_slew(&mut next, dst_pol, late_slew, early_slew);
                        if reached {
                            // The replay keeps `reached` only — `arrival_max`
                            // holds a finite marker, not a real arrival.
                            next.arrival_max[dst_pol] = next.arrival_max[dst_pol].max(0.0);
                        }
                        changed = true;
                    }
                }
            }

            changed.then_some((p, next))
        };

        if level.len() < 32 {
            for &pin in level {
                if let Some((p, next)) = eval_pin(&state, pin) {
                    state[p] = next;
                }
            }
        } else {
            let updates: Vec<(usize, PinTimingState)> = level
                .par_iter()
                .filter_map(|&pin| eval_pin(&state, pin))
                .collect();
            for (p, next) in updates {
                state[p] = next;
            }
        }
    }
    drop(t_walk);
    state
}

/// `sta_pin_slews`'s state choice: the [`slew_eval`] replay, or the full eval
/// tail ([`eval_state_full`]) when an uncovered `latch_borrow` edge makes a
/// slew arrival-coupled. Shared with the parity test, which compares the
/// returned state's `slew_min` field by field.
fn slew_eval_state(prepared: &StaPrepared) -> Result<Vec<PinTimingState>> {
    if uncovered_borrow(prepared) {
        eval_state_full(prepared)
    } else {
        Ok(slew_eval(prepared))
    }
}

/// `domains` + `slack_histogram` from the endpoint list alone:
/// `clock_names[row]` is the JSON/stdout name of `domain_row == row`,
/// in `sdc.clocks` order. `assemble_sta_report` passes the Sdc names;
/// `merge_corner_reports` passes the clock names of `setup.domains`
/// (same row order). Pure: identical inputs give identical rows, which
/// is what the consistency test re-derives. Grouping is by `domain_row`
/// index, not by name — two `create_clock`s may share a `-name` and
/// each is still its own row.
fn summarize_domains(
    endpoints: &[EndpointReport],
    clock_names: &[String],
) -> (Vec<DomainSummary>, Vec<SlackBucket>) {
    let empty = || DomainSummary {
        clock: None,
        endpoints: 0,
        wns_max_ns: f32::INFINITY,
        tns_max_ns: 0.0,
        wns_min_ns: f32::INFINITY,
        tns_min_ns: 0.0,
        setup_violations: 0,
        hold_violations: 0,
    };
    // Slot `clock_names.len()` accumulates the unattributed row.
    let mut acc: Vec<DomainSummary> = (0..=clock_names.len()).map(|_| empty()).collect();
    let mut buckets = [0u32; 5];
    for e in endpoints {
        let row = e
            .domain_row
            .filter(|&r| r < clock_names.len())
            .unwrap_or(clock_names.len());
        let d = &mut acc[row];
        d.endpoints += 1;
        if let Some(s) = e.worst_max_slack_ns {
            d.wns_max_ns = d.wns_max_ns.min(s);
            d.tns_max_ns += s.min(0.0);
            d.setup_violations += u32::from(s < 0.0);
        }
        if let Some(s) = e.worst_min_slack_ns {
            d.wns_min_ns = d.wns_min_ns.min(s);
            d.tns_min_ns += s.min(0.0);
            d.hold_violations += u32::from(s < 0.0);
        }
        // `s < 0` wins over a missing period — that is what keeps the
        // `negative` count identical to `setup_violations`.
        let bucket = match e.worst_max_slack_ns {
            Some(s) if s < 0.0 => SlackBucketKind::Negative,
            Some(s) => match e.domain_period_ns {
                Some(p) if s < 0.2 * p => SlackBucketKind::P0To20,
                Some(p) if s <= 0.5 * p => SlackBucketKind::P20To50,
                Some(_) => SlackBucketKind::Over50,
                None => SlackBucketKind::NoPeriod,
            },
            None => SlackBucketKind::NoPeriod,
        };
        buckets[bucket as usize] += 1;
    }
    let unattributed = acc.pop().expect("unattributed slot");
    let mut domains: Vec<DomainSummary> = clock_names
        .iter()
        .zip(acc)
        .map(|(name, mut d)| {
            d.clock = Some(name.clone());
            d
        })
        .collect();
    if unattributed.endpoints > 0 {
        domains.push(unattributed);
    }
    let slack_histogram = [
        SlackBucketKind::Negative,
        SlackBucketKind::P0To20,
        SlackBucketKind::P20To50,
        SlackBucketKind::Over50,
        SlackBucketKind::NoPeriod,
    ]
    .into_iter()
    .zip(buckets)
    .map(|(bucket, count)| SlackBucket { bucket, count })
    .collect();
    (domains, slack_histogram)
}

/// Sort endpoint entries by pin name and reduce them to the report plus the
/// per-endpoint polarities parallel to `report.endpoints`.
fn assemble_sta_report(
    mut entries: EndpointEntries,
    mut pulse_rows: Vec<PulseWidthCheckReport>,
    mut min_period_rows: Vec<MinPeriodCheckReport>,
    skipped: SkipReport,
    sdc: &Sdc,
) -> (StaReport, Vec<(PinId, EndpointPolarities)>) {
    entries.sort_by(|a, b| a.1.pin.cmp(&b.1.pin));
    pulse_rows.sort_by(|a, b| a.pin.cmp(&b.pin).then(a.edge.cmp(&b.edge)));
    min_period_rows.sort_by(|a, b| a.pin.cmp(&b.pin));
    let (endpoints, polarities): (Vec<_>, Vec<_>) =
        entries.into_iter().map(|(pin, r, p)| (r, (pin, p))).unzip();
    let wns = |f: fn(&EndpointReport) -> Option<f32>| {
        endpoints.iter().filter_map(f).fold(f32::INFINITY, f32::min)
    };
    let tns = |f: fn(&EndpointReport) -> Option<f32>| {
        endpoints
            .iter()
            .filter_map(f)
            .map(|s| s.min(0.0))
            .sum::<f32>()
    };
    let clock_names: Vec<String> = sdc.clocks.iter().map(|c| c.name.clone()).collect();
    let (domains, slack_histogram) = summarize_domains(&endpoints, &clock_names);
    (
        StaReport {
            wns_max_ns: wns(|e| e.worst_max_slack_ns),
            tns_max_ns: tns(|e| e.worst_max_slack_ns),
            wns_min_ns: wns(|e| e.worst_min_slack_ns),
            tns_min_ns: tns(|e| e.worst_min_slack_ns),
            setup_violations: endpoints
                .iter()
                .filter(|e| e.worst_max_slack_ns.is_some_and(|s| s < 0.0))
                .count() as u32,
            hold_violations: endpoints
                .iter()
                .filter(|e| e.worst_min_slack_ns.is_some_and(|s| s < 0.0))
                .count() as u32,
            endpoints,
            pulse_width_checks: pulse_rows,
            min_period_checks: min_period_rows,
            critical_paths: Vec::new(),
            domains,
            slack_histogram,
            skipped,
        },
        polarities,
    )
}

/// Endpoint classification for exception application. `Check { latch }`
/// distinguishes latch-D checks — their required time is piecewise under
/// time borrowing, so a multicycle path cannot shift it rigidly.
#[derive(Clone, Copy, PartialEq)]
enum ExceptionEndpointKind {
    Check { latch: bool },
    ClockGate,
    OutputPort,
}

/// Name/index context for resolving symbolic exception selectors against the
/// prepared design: launch sources, endpoint candidates, and the sequential
/// cells `all_registers` means.
struct ExceptionCtx<'p, 'd> {
    prepared: &'p StaPrepared<'d>,
    cell_by_name: HashMap<String, CellId>,
    seq_cells: HashSet<CellId>,
    launch_keys: HashSet<u32>,
    keys_by_cell: HashMap<CellId, Vec<u32>>,
    endpoint_pins: HashSet<u32>,
    eps_by_cell: HashMap<CellId, Vec<u32>>,
    output_ports: Vec<u32>,
    ep_kinds: HashMap<u32, ExceptionEndpointKind>,
    /// `instance/pin` -> PinId for every cell pin (`get_pins` and bare pin
    /// specs resolve through this; port pins are not in it, matching
    /// OpenSTA where `get_pins <port>` returns nothing usable).
    pin_by_path: HashMap<String, u32>,
    /// Sequential clock/enable pin -> the launch keys it launches. Measured
    /// OpenSTA semantics: `-from [get_pins inst/CLK]` selects the launches,
    /// while `inst/Q` and `inst/D` cover nothing.
    clk_launch: HashMap<u32, Vec<u32>>,
    /// Launch key -> `Sdc::clocks` rows anchoring it: a port carries the
    /// dedup'd declared `-clock` rows of both corners (a virtual row keeps
    /// its identity — measured `t2_clkcor2` a corner can anchor on a
    /// different clock each), a register output its clock pin's domain row.
    /// `ObjSel::Clocks` and bare clock `-name`s match on intersection —
    /// the cut stays pin-granular (`docs/multi-clock.md` records the
    /// split-anchor approximation); an unclocked port has no entry and is
    /// never covered.
    key_dom: HashMap<u32, Vec<usize>>,
    /// Endpoint pin -> `Sdc::clocks` rows it is captured/anchored on: check
    /// and gate rows come from `clock_domain`, an output port's are the
    /// dedup'd declared `-clock` rows of both corners. `-to [get_clocks]`
    /// selects on intersection (measured `t2_selfb`), pin-granular like
    /// `key_dom`.
    ep_cap: HashMap<u32, Vec<usize>>,
    unresolved: usize,
}

impl ExceptionCtx<'_, '_> {
    fn design(&self) -> &DesignDb {
        self.prepared.cx.design
    }

    fn sdc(&self) -> &Sdc {
        self.prepared.cx.sdc
    }

    /// `CellSel` -> the instance cells it names. Unresolvable instance names
    /// are counted, not fatal: the selector still applies to what it found.
    fn cell_sel_ids(&mut self, sel: &CellSel) -> HashSet<CellId> {
        match sel {
            CellSel::Cells(names) => {
                let mut ids = HashSet::new();
                for n in names {
                    match self.cell_by_name.get(n) {
                        Some(&c) => {
                            ids.insert(c);
                        }
                        None => self.unresolved += 1,
                    }
                }
                ids
            }
            CellSel::AllRegisters => self.seq_cells.clone(),
            CellSel::Except { base, excluded } => {
                let mut ids = self.cell_sel_ids(base);
                for n in excluded {
                    if let Some(&c) = self.cell_by_name.get(n) {
                        ids.remove(&c);
                    }
                }
                ids
            }
        }
    }

    /// Launch keys covered by one `instance/pin` spec. Measured OpenSTA
    /// semantics: only a sequential cell's clock/enable pin is a launch
    /// object — `inst/Q` and `inst/D` resolve but cover nothing. Unknown
    /// specs count as unresolved.
    fn pin_launches(&mut self, spec: &str, out: &mut HashSet<u32>) {
        match self.pin_by_path.get(spec) {
            Some(&pid) => {
                if let Some(qs) = self.clk_launch.get(&pid) {
                    out.extend(qs.iter().copied());
                }
            }
            None => self.unresolved += 1,
        }
    }

    /// Endpoint pins covered by one `instance/pin` spec: the pin must exist
    /// and be an endpoint (check data pin, clock-gate enable). Unknown specs
    /// count as unresolved.
    fn pin_endpoints(&mut self, spec: &str, out: &mut HashSet<u32>) {
        match self.pin_by_path.get(spec) {
            Some(&pid) if self.endpoint_pins.contains(&pid) => {
                out.insert(pid);
            }
            Some(_) => {}
            None => self.unresolved += 1,
        }
    }

    /// A clock `-name`'s `Sdc::clocks` row — the same name-only lookup
    /// `Parser::resolve_clock`/`clock_rows` apply (measured: a clock's
    /// source-port name is not a clock handle; `-from clk1` resolves to
    /// the port object, `t2_selport`).
    fn clock_row(&self, name: &str) -> Option<usize> {
        self.sdc().clocks.iter().position(|c| c.name == name)
    }

    /// Launch keys anchored on the given clock rows (`ObjSel::Clocks` and
    /// bare clock `-name`s resolve here): a key matches when *any* of its
    /// declared anchor rows is in the set.
    fn keys_on_clocks(&self, rows: &[usize]) -> HashSet<u32> {
        self.launch_keys
            .iter()
            .copied()
            .filter(|k| {
                self.key_dom
                    .get(k)
                    .is_some_and(|rs| rs.iter().any(|r| rows.contains(r)))
            })
            .collect()
    }

    /// Endpoint pins captured on the given clock rows — any-anchor
    /// intersection like [`Self::keys_on_clocks`].
    fn eps_on_clocks(&self, rows: &[usize]) -> HashSet<u32> {
        self.endpoint_pins
            .iter()
            .copied()
            .filter(|p| {
                self.ep_cap
                    .get(p)
                    .is_some_and(|rs| rs.iter().any(|r| rows.contains(r)))
            })
            .collect()
    }

    /// `ObjSel` -> `(launch-source pin coverage, resolved_any)`. Ports match
    /// only seeded data inputs (the clock port is never a launch source);
    /// cells match launch pins owned by the resolved instances.
    /// `resolved_any` is whether the selector resolved at least one object —
    /// OpenSTA's `no valid objects specified` fires only on zero resolved
    /// objects; a resolved object that covers nothing is a silent dead rule
    /// (measured `t2_selport`: `-from clk1` resolves to the port object,
    /// covers nothing, warns nothing).
    fn resolve_from(&mut self, sel: &ObjSel) -> (HashSet<u32>, bool) {
        let prepared = self.prepared;
        let design = prepared.cx.design;
        match sel {
            ObjSel::Ports(ps) => {
                let resolved_any = design.io_pins.iter().any(|&p| {
                    ps.matches(
                        prepared.cx.port_name(p),
                        design.pin_dirs[p.0 as usize] == PinDir::Input,
                        self.sdc(),
                    )
                });
                (
                    prepared
                        .port_seeds
                        .iter()
                        .filter(|s| ps.matches(prepared.cx.port_name(s.pin), true, self.sdc()))
                        .map(|s| s.pin.0)
                        .collect(),
                    resolved_any,
                )
            }
            ObjSel::Cells(cs) => {
                let ids = self.cell_sel_ids(cs);
                let resolved_any = !ids.is_empty();
                (
                    self.launch_keys
                        .iter()
                        .copied()
                        .filter(|&k| {
                            self.design().pin_cells[k as usize].is_some_and(|c| ids.contains(&c))
                        })
                        .collect(),
                    resolved_any,
                )
            }
            ObjSel::Pins(specs) => {
                let mut out = HashSet::new();
                let mut resolved_any = false;
                for spec in specs {
                    resolved_any |= self.pin_by_path.contains_key(spec);
                    self.pin_launches(spec, &mut out);
                }
                (out, resolved_any)
            }
            ObjSel::Clocks(rows) => (self.keys_on_clocks(rows), !rows.is_empty()),
            ObjSel::Names(names) => {
                let mut out = HashSet::new();
                let mut resolved_any = false;
                for n in names {
                    // Bare `instance/pin` names are pin specs, the same
                    // objects `get_pins` returns.
                    if n.contains('/') {
                        resolved_any |= self.pin_by_path.contains_key(n);
                        self.pin_launches(n, &mut out);
                        continue;
                    }
                    // The clock namespace wins a name collision: a bare
                    // name shared by a clock and a port resolves to the
                    // clock object (measured `t2_nsfrom`: `-from clk1`
                    // with an unnamed clock on port `clk1` cuts the
                    // clock's launches). A clock's *source-port* name is
                    // not a clock handle though — `clock_row` matches
                    // `-name` only, so `-from clk1` on a `-name`d clock
                    // still resolves to the port object (`t2_selport`).
                    if let Some(row) = self.clock_row(n) {
                        out.extend(self.keys_on_clocks(&[row]));
                        resolved_any = true;
                        continue;
                    }
                    let mut hit = false;
                    for s in &prepared.port_seeds {
                        if prepared.cx.port_name(s.pin) == n {
                            out.insert(s.pin.0);
                            hit = true;
                        }
                    }
                    // A bare port name resolves to the port object whether
                    // or not it launches anything — resolved but dead when
                    // it is not a launch source (measured `t2_selport`).
                    if !hit && design.io_pins.iter().any(|&p| prepared.cx.port_name(p) == n) {
                        hit = true;
                    }
                    if let Some(&c) = self.cell_by_name.get(n) {
                        hit = true;
                        if let Some(ks) = self.keys_by_cell.get(&c) {
                            out.extend(ks.iter().copied());
                        }
                    }
                    resolved_any |= hit;
                    if !hit {
                        self.unresolved += 1;
                    }
                }
                (out, resolved_any)
            }
        }
    }

    /// One `instance/pin` spec inside a path-delay `-from`: a clock pin keeps
    /// the launch-key expansion (`pin_launches`); a pin that is itself a
    /// launch element (a Q pin) is a startpoint pin — the delay check then
    /// times the segment from it (measured `t2_mdx`). Any other pin covers
    /// nothing. `out` gets the signature-coverage keys, `pins` the
    /// startpoints.
    fn delay_pin_spec(&mut self, spec: &str, out: &mut HashSet<u32>, pins: &mut HashSet<u32>) {
        match self.pin_by_path.get(spec) {
            Some(&pid) => {
                if let Some(qs) = self.clk_launch.get(&pid) {
                    out.extend(qs.iter().copied());
                } else if self.launch_keys.contains(&pid) {
                    out.insert(pid);
                    pins.insert(pid);
                }
            }
            None => self.unresolved += 1,
        }
    }

    /// `ObjSel` -> `(launch keys, startpoint pins, resolved_any)` for a
    /// path-delay `-from`. Ports and cells resolve like the exception
    /// commands; pin specs go through [`Self::delay_pin_spec`].
    /// `resolved_any` has the same zero-resolved-objects meaning as
    /// [`Self::resolve_from`].
    fn resolve_delay_from(&mut self, sel: &ObjSel) -> (HashSet<u32>, HashSet<u32>, bool) {
        let prepared = self.prepared;
        let design = prepared.cx.design;
        match sel {
            ObjSel::Pins(specs) => {
                let mut out = HashSet::new();
                let mut pins = HashSet::new();
                let mut resolved_any = false;
                for spec in specs {
                    resolved_any |= self.pin_by_path.contains_key(spec);
                    self.delay_pin_spec(spec, &mut out, &mut pins);
                }
                (out, pins, resolved_any)
            }
            ObjSel::Names(names) => {
                let mut out = HashSet::new();
                let mut pins = HashSet::new();
                let mut resolved_any = false;
                for n in names {
                    if n.contains('/') {
                        resolved_any |= self.pin_by_path.contains_key(n);
                        self.delay_pin_spec(n, &mut out, &mut pins);
                        continue;
                    }
                    // Clock namespace wins a name collision — see
                    // `resolve_from`.
                    if let Some(row) = self.clock_row(n) {
                        out.extend(self.keys_on_clocks(&[row]));
                        resolved_any = true;
                        continue;
                    }
                    let mut hit = false;
                    for s in &prepared.port_seeds {
                        if prepared.cx.port_name(s.pin) == n {
                            out.insert(s.pin.0);
                            hit = true;
                        }
                    }
                    if !hit && design.io_pins.iter().any(|&p| prepared.cx.port_name(p) == n) {
                        hit = true;
                    }
                    if let Some(&c) = self.cell_by_name.get(n) {
                        hit = true;
                        if let Some(ks) = self.keys_by_cell.get(&c) {
                            out.extend(ks.iter().copied());
                        }
                    }
                    resolved_any |= hit;
                    if !hit {
                        self.unresolved += 1;
                    }
                }
                (out, pins, resolved_any)
            }
            _ => {
                let (out, resolved_any) = self.resolve_from(sel);
                (out, HashSet::new(), resolved_any)
            }
        }
    }

    /// `ObjSel` -> `(endpoint pin coverage, resolved_any)`. Ports match
    /// output ports only; cells match endpoint pins owned by the resolved
    /// instances (register checks and clock-gate enables alike). A resolved
    /// object that cannot be an endpoint — a non-output port, a pin that is
    /// no check target — counts `unresolved`: OpenSTA's `STA-1551 ... is
    /// not a valid endpoint` warn surface (measured `t2_toinv`, one warning
    /// per object). Cells resolve silently even when they own no endpoint.
    fn resolve_to(&mut self, sel: &ObjSel) -> (HashSet<u32>, bool) {
        let prepared = self.prepared;
        let design = prepared.cx.design;
        match sel {
            ObjSel::Ports(ps) => {
                let mut resolved_any = false;
                for &p in &design.io_pins {
                    if !ps.matches(
                        prepared.cx.port_name(p),
                        design.pin_dirs[p.0 as usize] == PinDir::Input,
                        self.sdc(),
                    ) {
                        continue;
                    }
                    resolved_any = true;
                    if design.pin_dirs[p.0 as usize] != PinDir::Output {
                        self.unresolved += 1;
                    }
                }
                (
                    self.output_ports
                        .iter()
                        .copied()
                        .filter(|&p| {
                            ps.matches(prepared.cx.port_name(PinId(p)), false, self.sdc())
                        })
                        .collect(),
                    resolved_any,
                )
            }
            ObjSel::Cells(cs) => {
                let ids = self.cell_sel_ids(cs);
                let resolved_any = !ids.is_empty();
                (
                    self.endpoint_pins
                        .iter()
                        .copied()
                        .filter(|&p| {
                            self.design().pin_cells[p as usize].is_some_and(|c| ids.contains(&c))
                        })
                        .collect(),
                    resolved_any,
                )
            }
            ObjSel::Pins(specs) => {
                let mut out = HashSet::new();
                let mut resolved_any = false;
                for spec in specs {
                    let resolved = self.pin_by_path.contains_key(spec);
                    resolved_any |= resolved;
                    let before = out.len();
                    self.pin_endpoints(spec, &mut out);
                    // Resolved but not an endpoint — a launch pin like
                    // `u_fa0/Q` warns `STA-1551` in OpenSTA (`t2_toinv`).
                    if resolved && out.len() == before {
                        self.unresolved += 1;
                    }
                }
                (out, resolved_any)
            }
            ObjSel::Clocks(rows) => (self.eps_on_clocks(rows), !rows.is_empty()),
            ObjSel::Names(names) => {
                let mut out = HashSet::new();
                let mut resolved_any = false;
                for n in names {
                    if n.contains('/') {
                        let resolved = self.pin_by_path.contains_key(n);
                        resolved_any |= resolved;
                        let before = out.len();
                        self.pin_endpoints(n, &mut out);
                        if resolved && out.len() == before {
                            self.unresolved += 1;
                        }
                        continue;
                    }
                    // Clock namespace wins a name collision — see
                    // `resolve_from`. `-to clk2` on an unnamed clock cuts
                    // the clock's captures with no warning (`t2_nsto`).
                    if let Some(row) = self.clock_row(n) {
                        out.extend(self.eps_on_clocks(&[row]));
                        resolved_any = true;
                        continue;
                    }
                    let mut hit = false;
                    for &p in &self.output_ports {
                        if prepared.cx.port_name(PinId(p)) == n {
                            out.insert(p);
                            hit = true;
                        }
                    }
                    // A resolved non-output port cannot be an endpoint —
                    // `STA-1551` warns once per object (`t2_toinv`).
                    if !hit && design.io_pins.iter().any(|&p| prepared.cx.port_name(p) == n) {
                        hit = true;
                        self.unresolved += 1;
                    }
                    if let Some(&c) = self.cell_by_name.get(n) {
                        hit = true;
                        if let Some(eps) = self.eps_by_cell.get(&c) {
                            out.extend(eps.iter().copied());
                        }
                    }
                    resolved_any |= hit;
                    if !hit {
                        self.unresolved += 1;
                    }
                }
                (out, resolved_any)
            }
        }
    }
}

/// A timing exception with its selectors resolved to concrete pin sets.
/// `from`/`to` are `None` when the flag was absent (every launch source /
/// every endpoint); `Some(empty)` means the selector resolved to nothing and
/// was diagnosed — it covers no source or endpoint.
struct ResolvedException {
    kind: ExceptionKind,
    from: Option<HashSet<u32>>,
    to: Option<HashSet<u32>>,
    setup_n: Option<u32>,
    hold_n: Option<i32>,
}

/// A `set_max_delay`/`set_min_delay` with its selectors resolved to concrete
/// pin sets — the same `from`/`to` convention as [`ResolvedException`], plus
/// `from_pins`: `get_pins inst/<non-clock-pin>` `-from` specs are startpoint
/// pins, not launch selectors — measured OpenSTA semantics (`t2_mdx`): the
/// pin itself becomes the path startpoint, so the delay check times the
/// segment from it (arrival measured from the pin, no clock anchor at all).
/// `None` when the rule has no pin-startpoint `-from`. At eval the set
/// folds last-wins with its rule: a later covering rule's `from_pins`
/// (including `None`) replaces it wholesale.
struct ResolvedPathDelay {
    kind: PathDelayKind,
    from: Option<HashSet<u32>>,
    to: Option<HashSet<u32>>,
    from_pins: Option<HashSet<u32>>,
    value_ns: f32,
}

/// One timing constraint after selector resolution: a launch source's
/// signature is the file-ordered index list of the rules in this vector whose
/// `-from` covers it, so exceptions and path delays share the signature.
enum ResolvedRule {
    Exception(ResolvedException),
    Delay(ResolvedPathDelay),
}

impl ResolvedRule {
    fn from(&self) -> &Option<HashSet<u32>> {
        match self {
            ResolvedRule::Exception(e) => &e.from,
            ResolvedRule::Delay(d) => &d.from,
        }
    }

    fn to(&self) -> &Option<HashSet<u32>> {
        match self {
            ResolvedRule::Exception(e) => &e.to,
            ResolvedRule::Delay(d) => &d.to,
        }
    }
}

/// The reason a reached endpoint still produced no report, shared by
/// `record_endpoint` and the partitioned skip pass.
fn endpoint_skip_reason(
    cx: &Context,
    levelized: &LevelizedGraph,
    state: &[PinTimingState],
    kind: EndpointKind,
    pin: PinId,
) -> (SkipReason, Option<String>) {
    let s = state[pin.0 as usize];
    // A reached check pin with no candidate means every arrived transition
    // lacked a usable NLDM constraint table; gates and ports have no such
    // table lookup, so their only failure is an unreached pin.
    if kind == EndpointKind::Check && (s.reached(RISE) || s.reached(FALL)) {
        return (SkipReason::NoConstraintTable, None);
    }
    match levelized.pin_driver[pin.0 as usize] {
        Some((_, _, drv)) => {
            // A driver cell with no Liberty mapping or no timing arcs at all
            // (constant `conb`, tap, filler) can never deliver a timed arrival;
            // name it so the skip reads as the expected untimed case.
            let untimed = cx.design.pin_cells[drv.0 as usize].is_some_and(|c| {
                match cx.design.cell_lib_ids[c.0 as usize] {
                    Some(lcid) => cx.lib.cells[lcid.0 as usize].arc_count == 0,
                    None => true,
                }
            });
            (
                if untimed {
                    SkipReason::UntimedDriver
                } else {
                    SkipReason::NoPath
                },
                Some(cx.pin_name(drv)),
            )
        }
        None => (SkipReason::NoPath, None),
    }
}

/// Fanout-cone leaves of one launch key: pins with neither net sinks nor
/// outgoing graph edges. A `set_max_delay`/`set_min_delay` whose `-from`
/// covers the key produces an "internal path endpoint" row on each leaf
/// (measured `t2_selmd`: `u_fy/Q`, a fanout-free net driver).
fn dead_end_leaves(design: &DesignDb, graph: &TimingGraph, start: PinId) -> Vec<u32> {
    let mut leaves = Vec::new();
    let mut stack = vec![start];
    let mut seen = HashSet::new();
    while let Some(pin) = stack.pop() {
        if !seen.insert(pin) {
            continue;
        }
        let mut fwd = false;
        if let Some(net) = design.pin_nets[pin.0 as usize]
            && design.net_driver(net) == Some(pin)
        {
            for &sink in design.net_pins(net).iter().skip(1) {
                if sink != pin {
                    stack.push(sink);
                    fwd = true;
                }
            }
        }
        for &e in graph.outgoing(pin) {
            stack.push(graph.edges[e as usize].dst);
            fwd = true;
        }
        if !fwd {
            leaves.push(pin.0);
        }
    }
    leaves
}

fn emit_sta_warnings(report: &StaReport) {
    for category in report.skipped.nonzero() {
        // Deferred check arcs are a documented, counted deferral shown in the report —
        // not an unrecognised gap, and `non_seq_*`/`clear` alone would warn on every
        // flop design. They stay in `nonzero()`/the summary and JSON.
        if category.starts_with("recognized_check_arcs") {
            continue;
        }
        eprintln!("warning: STA skipped {category}; the report does not model these");
    }
}

/// STA with timing exceptions applied: resolve selectors, partition launch
/// sources by exception signature, evaluate each class once, then compose
/// per-endpoint candidates — false paths drop covered classes, multicycle
/// paths shift required times by the measured OpenSTA formulas.
fn run_sta_partitioned(
    prepared: &StaPrepared,
    emit_warnings: bool,
    path_count: usize,
    event_cap: usize,
) -> Result<StaDetail> {
    let cx = &prepared.cx;
    let (design, lib, sdc) = (cx.design, cx.lib, cx.sdc);
    let graph = &prepared.graph;

    let t_ctx = crate::timing::phase("sta.partition.ctx");
    let mut cell_by_name = HashMap::new();
    for c in 0..design.num_cells() {
        cell_by_name.insert(
            design.strings.resolve(design.cell_names[c]).to_string(),
            CellId(c as u32),
        );
    }
    // Sequential cells own a register check or a launch arc; `all_registers`
    // covers exactly these — never input-port launch sources.
    let mut seq_cells = HashSet::new();
    for &(d, _) in &graph.checks {
        if let Some(c) = design.pin_cells[d as usize] {
            seq_cells.insert(c);
        }
    }
    for s in prepared.launch_seeds.iter().chain(&prepared.latch_seeds) {
        if let Some(c) = design.pin_cells[s.q.0 as usize] {
            seq_cells.insert(c);
        }
    }

    let mut launch_keys = HashSet::new();
    let mut keys_by_cell: HashMap<CellId, Vec<u32>> = HashMap::new();
    // Clock rows each launch key is anchored on: a port reads its declared
    // `-clock` (a virtual row keeps its identity for `get_clocks` matching),
    // a register output the domain row of its clock pin.
    let mut key_dom: HashMap<u32, Vec<usize>> = HashMap::new();
    for s in &prepared.port_seeds {
        launch_keys.insert(s.pin.0);
        let anchors = sdc.declared_input_clock_rows(cx.port_name(s.pin));
        let mut rows: Vec<usize> = anchors.iter().flatten().map(|&(r, _)| r).collect();
        rows.sort_unstable();
        rows.dedup();
        key_dom.insert(s.pin.0, rows);
    }
    for s in prepared.launch_seeds.iter().chain(&prepared.latch_seeds) {
        launch_keys.insert(s.q.0);
        if s.dom != u8::MAX {
            key_dom.insert(s.q.0, vec![s.dom as usize]);
        }
        if let Some(c) = design.pin_cells[s.q.0 as usize] {
            keys_by_cell.entry(c).or_default().push(s.q.0);
        }
    }

    let mut endpoint_pins = HashSet::new();
    let mut eps_by_cell: HashMap<CellId, Vec<u32>> = HashMap::new();
    let mut ep_kinds = HashMap::new();
    // Clock rows each endpoint is captured/anchored on — the `-to`
    // `[get_clocks]`/group side of the launch/capture pair.
    let mut ep_cap: HashMap<u32, Vec<usize>> = HashMap::new();
    for &(d, check) in &graph.checks {
        endpoint_pins.insert(d);
        ep_kinds.insert(d, ExceptionEndpointKind::Check { latch: check.latch });
        if let Some(clk) = check.clk {
            let row = prepared.clock_domain[clk.0 as usize];
            if row != u8::MAX {
                ep_cap.insert(d, vec![row as usize]);
            }
        }
        if let Some(c) = design.pin_cells[d as usize] {
            eps_by_cell.entry(c).or_default().push(d);
        }
    }
    for g in &graph.gating_enables {
        let e = g.enable.0;
        endpoint_pins.insert(e);
        ep_kinds
            .entry(e)
            .or_insert(ExceptionEndpointKind::ClockGate);
        let row = prepared.clock_domain[g.clk_pin.0 as usize];
        if row != u8::MAX {
            ep_cap.insert(e, vec![row as usize]);
        }
        if let Some(c) = design.pin_cells[e as usize] {
            eps_by_cell.entry(c).or_default().push(e);
        }
    }
    let mut output_ports = Vec::new();
    for &p in &design.io_pins {
        if design.pin_dirs[p.0 as usize] == PinDir::Output {
            endpoint_pins.insert(p.0);
            output_ports.push(p.0);
            ep_kinds
                .entry(p.0)
                .or_insert(ExceptionEndpointKind::OutputPort);
            let anchors = sdc.declared_output_clock_rows(cx.port_name(p));
            let mut rows: Vec<usize> = anchors.iter().flatten().map(|&(r, _)| r).collect();
            rows.sort_unstable();
            rows.dedup();
            if !rows.is_empty() {
                ep_cap.insert(p.0, rows);
            }
        }
    }

    let mut pin_by_path = HashMap::new();
    for c in 0..design.num_cells() {
        let cell = CellId(c as u32);
        let inst = design.strings.resolve(design.cell_names[c]).to_string();
        for &p in design.cell_pins(cell) {
            let pname = design.strings.resolve(design.pin_names[p.0 as usize]);
            pin_by_path.insert(format!("{inst}/{pname}"), p.0);
        }
    }
    let mut clk_launch: HashMap<u32, Vec<u32>> = HashMap::new();
    for l in &graph.launches {
        clk_launch.entry(l.clk.0).or_default().push(l.q.0);
    }
    for o in &graph.latch_opens {
        clk_launch.entry(o.enable.0).or_default().push(o.q.0);
    }

    let mut ctx = ExceptionCtx {
        prepared,
        cell_by_name,
        seq_cells,
        launch_keys,
        keys_by_cell,
        endpoint_pins,
        eps_by_cell,
        output_ports,
        ep_kinds,
        pin_by_path,
        clk_launch,
        key_dom,
        ep_cap,
        unresolved: 0,
    };
    drop(t_ctx);

    let t_rules = crate::timing::phase("sta.partition.rules");
    let mut rules = Vec::with_capacity(sdc.exceptions.len() + sdc.path_delays.len());
    // A selector side is unresolved only when it resolves zero objects —
    // OpenSTA's `no valid objects specified` form. A resolved object that
    // covers nothing is a silent dead rule, not a diagnostic.
    let mut resolve_sides = |from_sel: Option<&ObjSel>, to_sel: Option<&ObjSel>| {
        let from = from_sel.map(|sel| {
            let (keys, resolved_any) = ctx.resolve_from(sel);
            ctx.unresolved += usize::from(!resolved_any);
            keys
        });
        let to = to_sel.map(|sel| {
            let (eps, resolved_any) = ctx.resolve_to(sel);
            ctx.unresolved += usize::from(!resolved_any);
            eps
        });
        (from, to)
    };
    for ex in &sdc.exceptions {
        let (from, to) = resolve_sides(ex.from.as_ref(), ex.to.as_ref());
        rules.push(ResolvedRule::Exception(ResolvedException {
            kind: ex.kind,
            from,
            to,
            setup_n: ex.setup_n,
            hold_n: ex.hold_n,
        }));
    }
    for pd in &sdc.path_delays {
        let (from, from_pins, resolved_any) = pd
            .from
            .as_ref()
            .map(|sel| ctx.resolve_delay_from(sel))
            .unwrap_or_default();
        if pd.from.is_some() && !resolved_any {
            ctx.unresolved += 1;
        }
        let to = pd.to.as_ref().map(|sel| {
            let (eps, resolved_any) = ctx.resolve_to(sel);
            ctx.unresolved += usize::from(!resolved_any);
            eps
        });
        rules.push(ResolvedRule::Delay(ResolvedPathDelay {
            kind: pd.kind,
            from: pd.from.as_ref().map(|_| from),
            to,
            from_pins: (!from_pins.is_empty()).then_some(from_pins),
            value_ns: pd.value_ns,
        }));
    }

    // `set_clock_groups` desugars to false-path pairs on clock rows
    // (measured `t2_grp`, `t2_grp1`): each `-group` makes its members
    // exclusive against every clock not in that group — same-group pairs
    // stay synchronous, and a lone group cuts its members against all other
    // clocks. The three mode flags share this exclusion path
    // (`t2_grpl`/`t2_grpp` measured identical); `-allow_paths` stores no
    // group at all. Group coverage anchors on the same declared rows the
    // selectors use, so a group cut also voids a delay rule crossing the
    // pair (`t2_grpd`/`t2_grpd2`).
    for cg in &sdc.clock_groups {
        for grp in &cg.groups {
            // A split-anchor port is a group member when any anchor is in
            // the group — the pin-granular floor (recorded approximation).
            let keys_where = |member: bool| {
                ctx.launch_keys
                    .iter()
                    .copied()
                    .filter(|k| {
                        ctx.key_dom.get(k).is_some_and(|rs| {
                            rs.iter().any(|r| grp.contains(r)) == member
                        })
                    })
                    .collect::<HashSet<u32>>()
            };
            let eps_where = |member: bool| {
                ctx.endpoint_pins
                    .iter()
                    .copied()
                    .filter(|p| {
                        ctx.ep_cap.get(p).is_some_and(|rs| {
                            rs.iter().any(|r| grp.contains(r)) == member
                        })
                    })
                    .collect::<HashSet<u32>>()
            };
            for (from, to) in [
                (keys_where(true), eps_where(false)),
                (keys_where(false), eps_where(true)),
            ] {
                if from.is_empty() || to.is_empty() {
                    continue;
                }
                rules.push(ResolvedRule::Exception(ResolvedException {
                    kind: ExceptionKind::FalsePath,
                    from: Some(from),
                    to: Some(to),
                    setup_n: None,
                    hold_n: None,
                }));
            }
        }
    }

    // A launch source's signature is the file-ordered rule indices whose
    // `from` covers it (absent `from` = universal). Sources sharing a
    // signature see identical applicable rules at every endpoint, so one
    // eval run per signature class is sufficient. Path-delay coverage is part
    // of the signature: a covered source contributes a delay-check candidate
    // instead of a clock-check candidate, which an aggregate would lose.
    let mut class_map: HashMap<Vec<u32>, HashSet<u32>> = HashMap::new();
    for &k in &ctx.launch_keys {
        let mut sig = Vec::new();
        for (i, rule) in rules.iter().enumerate() {
            if rule.from().as_ref().is_none_or(|s| s.contains(&k)) {
                sig.push(i as u32);
            }
        }
        class_map.entry(sig).or_default().insert(k);
    }
    let mut classes: Vec<(Vec<u32>, HashSet<u32>)> = class_map.into_iter().collect();
    classes.sort_by(|a, b| a.0.cmp(&b.0));
    drop(t_rules);

    let mut class_maps = Vec::with_capacity(classes.len());
    let mut class_states = Vec::with_capacity(classes.len());
    let mut class_events = Vec::with_capacity(classes.len());
    let mut class_borrows = Vec::with_capacity(classes.len());
    for (sigma, keys) in &classes {
        // A `set_max_delay` covering a latch's D pin silences its transparent
        // `D -> Q` borrow arc for the whole signature class — downstream paths
        // of every source in the class lose the borrowed contribution,
        // whether or not their own endpoint is covered (measured:
        // `delay_from`'s `u_f2/D`). `set_min_delay` coverage does not disable.
        let mut disabled_borrow = HashSet::new();
        for &ri in sigma {
            if let ResolvedRule::Delay(d) = &rules[ri as usize]
                && d.kind == PathDelayKind::Max
            {
                for &(d_pin, q_pin) in graph.latch_borrow.keys() {
                    if d.to.as_ref().is_none_or(|t| t.contains(&d_pin)) {
                        disabled_borrow.insert((d_pin, q_pin));
                    }
                }
            }
        }
        let outcome = eval_sta(
            prepared,
            Some(keys),
            &disabled_borrow,
            SkipReport::default(),
            event_cap,
        )?;
        class_maps.push(
            outcome
                .entries
                .iter()
                .map(|(pin, _, pols)| (pin.0, *pols))
                .collect::<HashMap<u32, EndpointPolarities>>(),
        );
        class_states.push(outcome.state);
        class_events.push(outcome.events);
        // `--paths` replays the borrow window per class: the set a delay
        // rule silenced for this class, same as `eval_sta` saw it.
        class_borrows.push(disabled_borrow);
    }

    // Compose per endpoint: a class's candidates survive unless a false path
    // covers them; a surviving rule then transforms the candidate — a delay
    // constraint replaces the check on its side, a multicycle shifts required
    // times by the measured OpenSTA formulas. The worst slack across
    // surviving (class, polarity) candidates wins.
    let t_comp = crate::timing::phase("sta.partition.compose");
    let check_by_pin: HashMap<u32, RegisterCheck> = graph.checks.iter().copied().collect();
    // The polarity of the first clock edge reaching a pin (`edge0`): OpenSTA
    // anchors latch and asynchronous-pin delay checks there, not at the check
    // edge (measured: `delay_allregs`'s `u_rbp/RESET_B` anchors at RISE while
    // its recovery check edge is FALL). Decoded from `clock_parity` — a RISE
    // state on edge parity 0 means the edge-0 transition is RISE; parity 1
    // (inverted clock net) makes it FALL. Absent parity falls back to RISE;
    // contested parity was already resolved by the parity walk — earliest
    // arrival under the propagated clock, first-written source under the
    // ideal one — and can be FALL.
    let edge0_pol = |clk: PinId| -> usize {
        match prepared
            .clock_parity
            .as_deref()
            .and_then(|p| p.get(clk.0 as usize))
            .map(|e| e[RISE])
        {
            Some(1) => FALL,
            _ => RISE,
        }
    };
    let mut composed: HashMap<u32, EndpointPolarities> = HashMap::new();
    let mut fp_endpoints: HashSet<u32> = HashSet::new();
    let mut unsupported_mc: HashSet<u32> = HashSet::new();
    let mut unsupported_pd: HashSet<u32> = HashSet::new();
    for (&ep, &kind) in &ctx.ep_kinds {
        let mut best_max: [Option<Worst>; 2] = [None; 2];
        let mut best_min: [Option<Worst>; 2] = [None; 2];
        let mut had = false;
        let mut survived = false;
        for (ci, (sigma, _)) in classes.iter().enumerate() {
            let Some(pols) = class_maps[ci].get(&ep) else {
                continue;
            };
            had = true;
            let mut drop = false;
            // Applicable multicycles merge per field in file order: a later
            // command overrides only the counts it specifies (measured:
            // `-setup 2` then `-hold 1` keeps setup 2 and takes hold 1).
            // Same-kind delay rules fold last-wins in file order
            // (`md_overlap*`); the pin-startpoint set folds with the rule
            // wholesale — a later covering rule's `from_pins` replaces it,
            // and a covering rule without one clears it (`t2_mdx` overlap).
            let mut mc_setup: Option<u32> = None;
            let mut mc_hold: Option<i32> = None;
            let mut delay_max_n: Option<f32> = None;
            let mut delay_min_n: Option<f32> = None;
            let mut delay_max_pins: Option<HashSet<u32>> = None;
            let mut delay_min_pins: Option<HashSet<u32>> = None;
            // A pin-startpoint `-from` (`get_pins inst/Q`) replaces the
            // clocked launch of every source in the class with paths starting
            // at the pin (measured `t2_mdx`): an endpoint the rule's `-to`
            // does not cover loses the clocked check on that side entirely.
            let mut pin_from_sig_max = false;
            let mut pin_from_sig_min = false;
            for &ri in sigma {
                let rule = &rules[ri as usize];
                if let ResolvedRule::Delay(d) = rule
                    && d.from_pins.is_some()
                {
                    match d.kind {
                        PathDelayKind::Max => pin_from_sig_max = true,
                        PathDelayKind::Min => pin_from_sig_min = true,
                    }
                }
                if !rule.to().as_ref().is_none_or(|s| s.contains(&ep)) {
                    continue;
                }
                match rule {
                    ResolvedRule::Exception(ex) => match ex.kind {
                        ExceptionKind::FalsePath => {
                            drop = true;
                            break;
                        }
                        ExceptionKind::Multicycle => {
                            if ex.setup_n.is_some() {
                                mc_setup = ex.setup_n;
                            }
                            if ex.hold_n.is_some() {
                                mc_hold = ex.hold_n;
                            }
                        }
                    },
                    ResolvedRule::Delay(d) => match d.kind {
                        PathDelayKind::Max => {
                            delay_max_n = Some(d.value_ns);
                            delay_max_pins = d.from_pins.clone();
                        }
                        PathDelayKind::Min => {
                            delay_min_n = Some(d.value_ns);
                            delay_min_pins = d.from_pins.clone();
                        }
                    },
                }
            }
            if drop {
                continue;
            }
            survived = true;
            let mut pols = *pols;
            if pin_from_sig_max && delay_max_n.is_none() {
                pols.max = [None; 2];
            }
            if pin_from_sig_min && delay_min_n.is_none() {
                pols.min = [None; 2];
            }
            // Delay checks are modelled for every check pin carrying a check
            // arc — FF setup/hold, latch-D, and async recovery/removal — plus
            // output ports (measured `delay_*` goldens). Clock-gate enables
            // keep their clock-check values and stay counted.
            let delay_supported = match kind {
                ExceptionEndpointKind::OutputPort => true,
                ExceptionEndpointKind::Check { .. } => check_by_pin
                    .get(&ep)
                    .is_some_and(|c| c.late_arc().is_some() || c.early_arc().is_some()),
                _ => false,
            };
            if (delay_max_n.is_some() || delay_min_n.is_some()) && !delay_supported {
                unsupported_pd.insert(ep);
                delay_max_n = None;
                delay_min_n = None;
            }
            // Measured precedence per side (`md_mc*`, `md_min_mcp_*`): a delay
            // constraint replaces the clock check on its side, absorbing the
            // multicycle shift that side would otherwise take.
            if let Some(n) = delay_max_n
                && kind == ExceptionEndpointKind::OutputPort
            {
                // Measured (`mdo_max*`, `pmo_max*`): the port delay check is
                // referenced to the delay edge itself —
                // req = N - output_delay_max - setup_uncertainty in both
                // clock modes (no latency or period term; `pmo_*` shows the
                // propagated clock does not move the anchor). The reported
                // arrival is the delay arrival (identical to `arr` unless the
                // path launched through a latch open edge).
                let (_, delay_max) = sdc.output_delay_ns(cx.port_name(PinId(ep)));
                // The uncertainty lookup reads the max corner's first
                // anchored `-clock` row (a split-anchor port keeps the
                // approximation, `t2_clkcor2`).
                let out_row = sdc.output_clock_row(cx.port_name(PinId(ep)), 1);
                let s = class_states[ci][ep as usize];
                // Cross-domain launch bits anchor at the capture domain's
                // edge 0 (delay checks skip pairing); each polarity's tying
                // launch mask picks the worst matching inter-clock rule.
                for pol in [RISE, FALL] {
                    let Some(mut w) = pols.max[pol] else { continue };
                    let unc = unc_worst(sdc, s.dom_max[pol], out_row, false);
                    if let Some(pins) = &delay_max_pins {
                        let Some((fp, arr)) =
                            pin_segment_arrival(pins, &class_states[ci], w.dly, pol, false)
                        else {
                            pols.max[pol] = None;
                            continue;
                        };
                        w.arr = arr;
                        w.from_pin = fp;
                    } else {
                        w.arr = w.dly;
                    }
                    w.req = n - delay_max - unc;
                    w.slack = w.req - w.arr;
                    pols.max[pol] = Some(w);
                }
            }
            if let Some(n) = delay_max_n
                && kind != ExceptionEndpointKind::OutputPort
                && let Some(&check) = check_by_pin.get(&ep)
            {
                let s = class_states[ci][ep as usize];
                for pol in [RISE, FALL] {
                    let (Some(w), Some(late_arc), Some(clk)) =
                        (pols.max[pol], check.late_arc(), check.clk)
                    else {
                        continue;
                    };
                    let late = &lib.arcs[late_arc as usize];
                    let Some(table) = constraint_table(late, pol) else {
                        continue;
                    };
                    let clk_s = class_states[ci][clk.0 as usize];
                    // The delay check rewrites the required time on the
                    // endpoint register's own capture row.
                    let cap_row = prepared.clock_domain[clk.0 as usize] as usize;
                    let cap_clk = &sdc.clocks[cap_row];
                    let t_setup =
                        eval_nldm_constraint(table, s.slew_max[pol], clk_s.slew_max[check.edge])
                            * sdc.derate(true, DERATE_CHECK, false, check_transition(late));
                    if let Some(pins) = &delay_max_pins {
                        // Pin `-from` startpoint (measured `t2_mdx`): the
                        // check times the segment from the pin — arrival is
                        // the endpoint's delay minus the pin's own, required
                        // time `N - t_setup` with no clock anchor, latency,
                        // or uncertainty. Each reached pin yields its own
                        // constrained path; the largest segment arrival is
                        // worst, and with none reached the polarity drops.
                        let Some((fp, arr)) =
                            pin_segment_arrival(pins, &class_states[ci], w.dly, pol, false)
                        else {
                            pols.max[pol] = None;
                            continue;
                        };
                        let req = n - t_setup;
                        pols.max[pol] = Some(Worst {
                            arr,
                            req,
                            slack: req - arr,
                            from_pin: fp,
                            ..w
                        });
                        continue;
                    }
                    if check.latch && check.setup_arc.is_some() {
                        // Latch-D delay check (measured `latch_borrow`
                        // `delay_*`): the delay edge opens a borrow window of
                        // the latch's own pulse width — OpenSTA's
                        // `report_checks` decomposes it as
                        // `req = N + lat0 - unc + actual_borrow` with
                        // `actual_borrow = clamp(dly - base, 0, max_borrow)`
                        // and `max_borrow = pulse - t_setup` (the borrow cap
                        // minus the data setup, like the transparent check).
                        // `arr` reports the re-based delay arrival;
                        // `slack = req - arr_dly` rigidly.
                        let open = clk_s.arrival_min[1 - check.edge];
                        let mut close = clk_s.arrival_min[check.edge];
                        if close <= open {
                            close += cap_clk.period_ns;
                        }
                        let base = n + clk_s.arrival_min[edge0_pol(clk)]
                            - unc_worst(sdc, s.dom_max[pol], cap_row, false);
                        let req = w.dly.clamp(base, base + (close - open - t_setup).max(0.0));
                        pols.max[pol] = Some(Worst {
                            arr: w.dly,
                            req,
                            slack: req - w.dly,
                            ..w
                        });
                        continue;
                    }
                    // req = capture - uncertainty - t_setup + N,
                    // slack = req - arr_dly. The reported arrival is the
                    // covered sources' delay arrival (`dly`): identical to the
                    // ordinary arrival for flop/port launches, re-based to the
                    // delay edge through a latch's open edge (measured
                    // `delay_allregs`: `u_f0/D` reports the clock-to-Q delay).
                    // The required time is anchored to the endpoint
                    // register's own clock pin (the early capture arrival,
                    // like the setup check), not the launch source's clock:
                    // under `set_propagated_clock` with skewed clock trees
                    // the two differ. Async recovery checks anchor at the
                    // delay edge (`edge0_pol`), not the check edge — measured
                    // on the latch-cell `u_rbp/RESET_B` (check.edge FALL,
                    // anchor RISE); identical on `dfrtp` where both are RISE.
                    // The delay check takes the same CRPR credit the clock
                    // check adds (measured `pcr_max`/`pcr_min`): the tag comes
                    // from this class's data-pin extreme.
                    let anchor = if check.recovery_arc.is_some() {
                        edge0_pol(clk)
                    } else {
                        check.edge
                    };
                    let capture = clk_s.arrival_min[anchor];
                    // `clock_state` is also filled under the ideal clock for
                    // the pulse-width checks, so gate on the clock mode like
                    // `credit_for` does — the credit is zero under ideal
                    // (measured: `pcr_*` scenarios all use
                    // `set_propagated_clock`).
                    let credit = if cap_clk.propagated {
                        design.pin_nets[clk.0 as usize].map_or(0.0, |capture_net| {
                            crpr_credit(
                                design,
                                prepared.clock_state.as_deref(),
                                &prepared.crpr_tags,
                                s.crpr_max[pol],
                                capture_net,
                                anchor,
                            )
                        })
                    } else {
                        0.0
                    };
                    let req = capture - unc_worst(sdc, s.dom_max[pol], cap_row, false) - t_setup
                        + n + credit;
                    pols.max[pol] = Some(Worst {
                        arr: w.dly,
                        req,
                        slack: req - w.dly,
                        ..w
                    });
                }
            }
            if let Some(n) = delay_min_n
                && kind == ExceptionEndpointKind::OutputPort
            {
                // Measured (`mdo_min*`, `pmo_min*`): req =
                // N - output_delay_min + hold_uncertainty — the same edge-0
                // reference as the max side. `mdo_mindl`/`mdo_minhu` vary one
                // term at a time to separate delay_min from hold_uncertainty
                // (they cancel at the preamble's 0.1/0.1).
                let (delay_min, _) = sdc.output_delay_ns(cx.port_name(PinId(ep)));
                let out_row = sdc.output_clock_row(cx.port_name(PinId(ep)), 0);
                let s = class_states[ci][ep as usize];
                for pol in [RISE, FALL] {
                    let Some(mut w) = pols.min[pol] else { continue };
                    let unc = unc_worst(sdc, s.dom_min[pol], out_row, true);
                    if let Some(pins) = &delay_min_pins {
                        let Some((fp, arr)) =
                            pin_segment_arrival(pins, &class_states[ci], w.dly, pol, true)
                        else {
                            pols.min[pol] = None;
                            continue;
                        };
                        w.arr = arr;
                        w.from_pin = fp;
                    } else {
                        w.arr = w.dly;
                    }
                    w.req = n - delay_min + unc;
                    w.slack = w.arr - w.req;
                    pols.min[pol] = Some(w);
                }
            }
            if let Some(n) = delay_min_n
                && kind != ExceptionEndpointKind::OutputPort
            {
                let check = check_by_pin.get(&ep).copied();
                let s = class_states[ci][ep as usize];
                for pol in [RISE, FALL] {
                    let Some(w) = pols.min[pol] else {
                        continue;
                    };
                    if let Some(pins) = &delay_min_pins
                        && let Some(c) = check
                        && let (Some(hold_arc), Some(clk)) = (c.hold_arc, c.clk)
                        && let Some(table) = constraint_table(&lib.arcs[hold_arc as usize], pol)
                    {
                        // Pin `-from` startpoint, hold side: smallest segment
                        // arrival is worst; `req = N + t_hold` (no anchor).
                        let clk_s = class_states[ci][clk.0 as usize];
                        let t_hold =
                            eval_nldm_constraint(table, s.slew_min[pol], clk_s.slew_min[c.edge])
                                * sdc.derate(false, DERATE_CHECK, false, check_transition(
                                    &lib.arcs[hold_arc as usize],
                                ));
                        let Some((fp, arr)) =
                            pin_segment_arrival(pins, &class_states[ci], w.dly, pol, true)
                        else {
                            pols.min[pol] = None;
                            continue;
                        };
                        let req = n + t_hold;
                        pols.min[pol] = Some(Worst {
                            arr,
                            req,
                            slack: arr - req,
                            from_pin: fp,
                            ..w
                        });
                        continue;
                    }
                    if let Some(c) = check
                        && c.latch
                        && let (Some(hold_arc), Some(clk)) = (c.hold_arc, c.clk)
                        && let Some(table) = constraint_table(&lib.arcs[hold_arc as usize], pol)
                    {
                        // Latch-D min delay check (measured `delay_min` on
                        // `u_lp/D`): delay-edge anchored —
                        // `req = N + lat0 + t_hold + hold_uncertainty`,
                        // `arr = dly`, `slack = dly - req`.
                        let hold = &lib.arcs[hold_arc as usize];
                        let clk_s = class_states[ci][clk.0 as usize];
                        let t_hold =
                            eval_nldm_constraint(table, s.slew_min[pol], clk_s.slew_min[c.edge])
                                * sdc.derate(false, DERATE_CHECK, false, check_transition(hold));
                        let cap_row = prepared.clock_domain[clk.0 as usize] as usize;
                        let req = n
                            + clk_s.arrival_max[edge0_pol(clk)]
                            + t_hold
                            + unc_worst(sdc, s.dom_min[pol], cap_row, true);
                        pols.min[pol] = Some(Worst {
                            arr: w.dly,
                            req,
                            slack: w.dly - req,
                            ..w
                        });
                        continue;
                    }
                    // FF-D and async removal: the min-side delay check takes
                    // the pre-MCP hold/removal required time plus N (measured
                    // `md_min_mcp_*`, `delay_min` on `u_ff0/RESET_B`): the
                    // multicycle shift never feeds it. `arr` is the delay
                    // arrival.
                    let req = w.req + n;
                    pols.min[pol] = Some(Worst {
                        arr: w.dly,
                        req,
                        slack: w.dly - req,
                        ..w
                    });
                }
            }
            if mc_setup.is_some() || mc_hold.is_some() {
                // Measured OpenSTA semantics: setup shifts max required by
                // (N-1) periods and min required by ((N-1) - H) periods.
                // Latch-D and clock-gate endpoints have no rigid required
                // time, so they are diagnosed instead of shifted.
                if matches!(
                    kind,
                    ExceptionEndpointKind::Check { latch: false }
                        | ExceptionEndpointKind::OutputPort
                ) {
                    let ns = mc_setup.unwrap_or(1) as f32;
                    let nh = mc_hold.unwrap_or(0) as f32;
                    // The multiplier scales the endpoint's own capture period:
                    // a register reads the row its clock pin's domain reached,
                    // an output port the row its `-clock` anchored that
                    // corner on (corner 0 = min, 1 = max — a split-anchor
                    // port keeps the first-anchor approximation).
                    let period = |corner: usize| match kind {
                        ExceptionEndpointKind::OutputPort => sdc
                            .clocks
                            .get(sdc.output_clock_row(cx.port_name(PinId(ep)), corner))
                            .map_or(0.0, |c| c.period_ns),
                        _ => check_by_pin
                            .get(&ep)
                            .and_then(|c| c.clk)
                            .and_then(|clk| {
                                sdc.clocks
                                    .get(prepared.clock_domain[clk.0 as usize] as usize)
                                    .map(|c| c.period_ns)
                            })
                            .unwrap_or_else(|| sdc.period_ns()),
                    };
                    if delay_max_n.is_none() {
                        let d_max = (ns - 1.0) * period(1);
                        for w in pols.max.iter_mut().flatten() {
                            w.req += d_max;
                            w.slack = w.req - w.arr;
                        }
                    }
                    if delay_min_n.is_none() {
                        // A cross-domain hold pair lives on the min-gap
                        // grid — the setup multiplier does not carry into it
                        // (measured `t2_mcp`: `d_min = -nh·Pc`). Mixed masks
                        // take the cross-domain form, conservative.
                        let s = class_states[ci][ep as usize];
                        let cap_tag = match kind {
                            ExceptionEndpointKind::OutputPort => launch_domain(
                                sdc,
                                sdc.output_clock_row(cx.port_name(PinId(ep)), 0),
                            ),
                            _ => check_by_pin
                                .get(&ep)
                                .and_then(|c| c.clk)
                                .map_or(usize::MAX, |clk| {
                                    prepared.clock_domain[clk.0 as usize] as usize
                                }),
                        };
                        let cap_bit = dom_bit(cap_tag);
                        for (pol, w) in pols.min.iter_mut().enumerate() {
                            let Some(w) = w else { continue };
                            let d_min = if s.dom_min[pol] & !cap_bit != 0 {
                                // A cross-domain hold pair on the min-gap
                                // grid: an explicit `-hold` replaces the
                                // hold edge outright (measured `t2_mcp`:
                                // `-nh·Pc`); an absent one leaves the
                                // setup multiplier's one-cycle carry
                                // (`t2_selmc`: `(ns-1)·Pc`).
                                match mc_hold {
                                    Some(_) => -nh * period(0),
                                    None => (ns - 1.0) * period(0),
                                }
                            } else {
                                ((ns - 1.0) - nh) * period(0)
                            };
                            w.req += d_min;
                            w.slack = w.arr - w.req;
                        }
                    }
                } else {
                    unsupported_mc.insert(ep);
                }
            }
            for pol in [RISE, FALL] {
                for (cand, best) in [
                    (pols.max[pol], &mut best_max[pol]),
                    (pols.min[pol], &mut best_min[pol]),
                ] {
                    // Stamp the winning candidate's class so `--paths`
                    // traces against `class_states[ci]`, not the union.
                    if let Some(mut w) = cand
                        && best.is_none_or(|b| w.slack < b.slack)
                    {
                        w.class = ci as u16;
                        *best = Some(w);
                    }
                }
            }
        }
        if !had {
            continue;
        }
        if !survived {
            fp_endpoints.insert(ep);
            continue;
        }
        composed.insert(
            ep,
            EndpointPolarities {
                max: best_max,
                min: best_min,
            },
        );
    }

    // Deferred endpoints keep their `-to` delay check: an undeclared
    // launch drops the ordinary check (`t2_u1`) but OpenSTA still reports
    // the `set_max_delay`/`set_min_delay` row on the reached extremes
    // (measured `t2_u2` on `u_fy/D`: `req = edge-0 capture - t_setup + N`
    // max side, `+ t_hold + N` min side). The in-loop delay rewrite only
    // fires on a surviving class candidate, so endpoints deferred from
    // every class compose here — the measured FF-D/async and output-port
    // forms only; pin `-from` startpoints stay deferred (unmeasured).
    for (&ep, &kind) in &ctx.ep_kinds {
        if composed.contains_key(&ep) || fp_endpoints.contains(&ep) {
            continue;
        }
        let mut delay_max_n = None;
        let mut delay_min_n = None;
        let mut pin_from = false;
        let mut dropped = false;
        for rule in &rules {
            match rule {
                ResolvedRule::Exception(ex)
                    if ex.kind == ExceptionKind::FalsePath
                        && ex.to.as_ref().is_none_or(|t| t.contains(&ep)) =>
                {
                    dropped = true;
                }
                ResolvedRule::Delay(d)
                    if d.to.as_ref().is_none_or(|t| t.contains(&ep)) =>
                {
                    pin_from |= d.from_pins.is_some();
                    match d.kind {
                        PathDelayKind::Max => delay_max_n = Some(d.value_ns),
                        PathDelayKind::Min => delay_min_n = Some(d.value_ns),
                    }
                }
                _ => {}
            }
        }
        if dropped || pin_from || (delay_max_n.is_none() && delay_min_n.is_none()) {
            if dropped {
                fp_endpoints.insert(ep);
            }
            continue;
        }
        // Union of every class's arrival state — the same merged view the
        // skip re-diagnosis below reads.
        let mut s = PinTimingState::UNREACHED;
        for st in &class_states {
            s.merge_all(&st[ep as usize]);
        }
        let mut pols = EndpointPolarities {
            max: [None; 2],
            min: [None; 2],
        };
        match kind {
            ExceptionEndpointKind::Check { latch } => {
                let Some(&check) = check_by_pin.get(&ep) else {
                    continue;
                };
                let Some(clk) = check.clk else {
                    continue;
                };
                let mut clk_s = PinTimingState::UNREACHED;
                for st in &class_states {
                    clk_s.merge_all(&st[clk.0 as usize]);
                }
                let cap_row = prepared.clock_domain[clk.0 as usize] as usize;
                if let Some(n) = delay_max_n
                    && !latch
                    && let Some(late_arc) = check.late_arc()
                {
                    let late = &lib.arcs[late_arc as usize];
                    let anchor = if check.recovery_arc.is_some() {
                        edge0_pol(clk)
                    } else {
                        check.edge
                    };
                    // An unclocked capture pin still composes (measured
                    // `t2_u3` `u_fb0/D`): the report then anchors `req` at
                    // the delay value itself — `N - t_setup` — with no
                    // clock edge, uncertainty, or CRPR term, and the
                    // constraint table reads the pin's driver-chain slew.
                    let captured = clk_s.reached(anchor);
                    let clk_slew = if captured {
                        clk_s.slew_max[check.edge]
                    } else {
                        driver_input_slew(
                            cx,
                            &prepared.levelized,
                            design,
                            sdc,
                            clk,
                            check.edge,
                            16,
                        )
                    };
                    for pol in [RISE, FALL] {
                        if s.arrival_max[pol] <= f32::NEG_INFINITY {
                            continue;
                        }
                        let Some(table) = constraint_table(late, pol) else {
                            continue;
                        };
                        let t_setup =
                            eval_nldm_constraint(table, s.slew_max[pol], clk_slew) * sdc
                                .derate(true, DERATE_CHECK, false, check_transition(late));
                        let arr = s.dly_max[pol];
                        let req = if captured {
                            // Same anchor the in-loop `-to` rewrite uses,
                            // including the propagated-clock CRPR credit.
                            let credit = if sdc.clocks.get(cap_row).is_some_and(|c| c.propagated) {
                                design.pin_nets[clk.0 as usize].map_or(0.0, |capture_net| {
                                    crpr_credit(
                                        design,
                                        prepared.clock_state.as_deref(),
                                        &prepared.crpr_tags,
                                        s.crpr_max[pol],
                                        capture_net,
                                        anchor,
                                    )
                                })
                            } else {
                                0.0
                            };
                            clk_s.arrival_min[anchor]
                                - unc_worst(sdc, s.dom_max[pol], cap_row, false)
                                - t_setup
                                + n
                                + credit
                        } else {
                            n - t_setup
                        };
                        pols.max[pol] = Some(Worst {
                            arr,
                            dly: arr,
                            req,
                            slack: req - arr,
                            slew: s.slew_max[pol],
                            class: u16::MAX,
                            from_pin: u32::MAX,
                            // `!captured` anchors at the delay value alone.
                            dom: if captured { cap_row as u8 } else { u8::MAX },
                            ev: 0,
                        });
                    }
                }
                if let Some(n) = delay_min_n
                    && !latch
                    && let Some(early_arc) = check.early_arc()
                {
                    let early = &lib.arcs[early_arc as usize];
                    let anchor = if check.removal_arc.is_some() {
                        edge0_pol(clk)
                    } else {
                        check.edge
                    };
                    let captured = clk_s.reached(anchor);
                    let clk_slew = if captured {
                        clk_s.slew_min[check.edge]
                    } else {
                        driver_input_slew(
                            cx,
                            &prepared.levelized,
                            design,
                            sdc,
                            clk,
                            check.edge,
                            16,
                        )
                    };
                    for pol in [RISE, FALL] {
                        if s.arrival_min[pol] >= f32::INFINITY {
                            continue;
                        }
                        let Some(table) = constraint_table(early, pol) else {
                            continue;
                        };
                        let t_hold =
                            eval_nldm_constraint(table, s.slew_min[pol], clk_slew) * sdc
                                .derate(false, DERATE_CHECK, false, check_transition(early));
                        let arr = s.dly_min[pol];
                        let req = if captured {
                            clk_s.arrival_max[anchor]
                                + unc_worst(sdc, s.dom_min[pol], cap_row, true)
                                + t_hold
                                + n
                        } else {
                            n + t_hold
                        };
                        pols.min[pol] = Some(Worst {
                            arr,
                            dly: arr,
                            req,
                            slack: arr - req,
                            slew: s.slew_min[pol],
                            class: u16::MAX,
                            from_pin: u32::MAX,
                            dom: if captured { cap_row as u8 } else { u8::MAX },
                            ev: 0,
                        });
                    }
                }
            }
            ExceptionEndpointKind::OutputPort => {
                let name = cx.port_name(PinId(ep));
                let (delay_min, delay_max) = sdc.output_delay_ns(name);
                if let Some(n) = delay_max_n {
                    let out_row = sdc.output_clock_row(name, 1);
                    for pol in [RISE, FALL] {
                        if s.arrival_max[pol] <= f32::NEG_INFINITY {
                            continue;
                        }
                        let unc = unc_worst(sdc, s.dom_max[pol], out_row, false);
                        let arr = s.dly_max[pol];
                        let req = n - delay_max - unc;
                        pols.max[pol] = Some(Worst {
                            arr,
                            dly: arr,
                            req,
                            slack: req - arr,
                            slew: s.slew_max[pol],
                            class: u16::MAX,
                            from_pin: u32::MAX,
                            dom: out_row as u8,
                            ev: 0,
                        });
                    }
                }
                if let Some(n) = delay_min_n {
                    let out_row = sdc.output_clock_row(name, 0);
                    for pol in [RISE, FALL] {
                        if s.arrival_min[pol] >= f32::INFINITY {
                            continue;
                        }
                        let unc = unc_worst(sdc, s.dom_min[pol], out_row, true);
                        let arr = s.dly_min[pol];
                        let req = n - delay_min + unc;
                        pols.min[pol] = Some(Worst {
                            arr,
                            dly: arr,
                            req,
                            slack: arr - req,
                            slew: s.slew_min[pol],
                            class: u16::MAX,
                            from_pin: u32::MAX,
                            dom: out_row as u8,
                            ev: 0,
                        });
                    }
                }
            }
            _ => {}
        }
        if pols.max.iter().any(Option::is_some) || pols.min.iter().any(Option::is_some) {
            composed.insert(ep, pols);
        }
    }

    // Internal path endpoints (measured `t2_selmd`): a delay rule whose
    // `-from` covers a launch key also covers the path that ends at a
    // dead-end pin in its fanout cone — OpenSTA reports it as an
    // "internal path endpoint" row (`u_fy/Q`, a fanout-free net driver).
    // A leaf is a pin with neither net sinks nor outgoing arcs. `-to`
    // covers a leaf the same way it covers an endpoint; a resolved `-to`
    // set only ever holds declared endpoints, so a leaf is reachable only
    // through an absent `-to` (measured `t2_mdo`: no internal row).
    for (ci, (sigma, keys)) in classes.iter().enumerate() {
        // The leaf pass only ever produces a row under a delay rule — a
        // signature class without one never traverses the fanout cone.
        if !sigma
            .iter()
            .any(|&ri| matches!(rules[ri as usize], ResolvedRule::Delay(_)))
        {
            continue;
        }
        for &k in keys {
            for leaf in dead_end_leaves(design, graph, PinId(k)) {
                if ctx.endpoint_pins.contains(&leaf) {
                    continue;
                }
                // Same per-class fold as the endpoint compose: last-wins
                // per kind, a covering false path drops the leaf outright.
                let covers = |t: &Option<HashSet<u32>>| {
                    t.as_ref().is_none_or(|s| s.contains(&leaf))
                };
                let mut drop = false;
                let mut delay_max_n = None;
                let mut delay_min_n = None;
                for &ri in sigma {
                    match &rules[ri as usize] {
                        ResolvedRule::Exception(ex)
                            if ex.kind == ExceptionKind::FalsePath && covers(&ex.to) =>
                        {
                            drop = true;
                        }
                        ResolvedRule::Delay(d) if covers(&d.to) => match d.kind {
                            PathDelayKind::Max => delay_max_n = Some(d.value_ns),
                            PathDelayKind::Min => delay_min_n = Some(d.value_ns),
                        },
                        _ => {}
                    }
                }
                if drop || (delay_max_n.is_none() && delay_min_n.is_none()) {
                    continue;
                }
                let s = class_states[ci][leaf as usize];
                let pols = composed.entry(leaf).or_insert_with(|| EndpointPolarities {
                    max: [None; 2],
                    min: [None; 2],
                });
                // The check anchors at the delay edge itself: `req = N`,
                // no capture clock, uncertainty, or constraint term —
                // the arrival is the pin's own (clk->Q for a register
                // startpoint).
                for pol in [RISE, FALL] {
                    if !s.reached(pol) {
                        continue;
                    }
                    if let Some(n) = delay_max_n {
                        let cand = Worst {
                            arr: s.arrival_max[pol],
                            dly: s.dly_max[pol],
                            req: n,
                            slack: n - s.arrival_max[pol],
                            slew: s.slew_max[pol],
                            class: ci as u16,
                            from_pin: u32::MAX,
                            dom: u8::MAX,
                            ev: 0,
                        };
                        if pols.max[pol].is_none_or(|w| cand.slack < w.slack) {
                            pols.max[pol] = Some(cand);
                        }
                    }
                    if let Some(n) = delay_min_n {
                        let cand = Worst {
                            arr: s.arrival_min[pol],
                            dly: s.dly_min[pol],
                            req: n,
                            slack: s.arrival_min[pol] - n,
                            slew: s.slew_min[pol],
                            class: ci as u16,
                            from_pin: u32::MAX,
                            dom: u8::MAX,
                            ev: 0,
                        };
                        if pols.min[pol].is_none_or(|w| cand.slack < w.slack) {
                            pols.min[pol] = Some(cand);
                        }
                    }
                }
            }
        }
    }

    let mut entries = EndpointEntries::new();
    let mut reported = HashSet::new();
    for (&ep, &pols) in &composed {
        // Either corner suffices to report the endpoint — same emit rule as
        // `record_endpoint` (a surviving corner keeps its `null` sibling).
        let (max, min) = (
            pick_worst_polarity(&pols.max),
            pick_worst_polarity(&pols.min),
        );
        if max.is_some() || min.is_some() {
            entries.push((
                PinId(ep),
                endpoint_report(
                    cx.pin_name(PinId(ep)),
                    max.as_ref(),
                    min.as_ref(),
                    max.map(|w| w.slack),
                    min.map(|w| w.slack),
                    sdc,
                ),
                pols,
            ));
            reported.insert(ep);
        }
    }

    // Skip pass on the composed endpoint set: per-run skips were discarded;
    // reached-ness comes from the union of all class states.
    let mut merged = vec![PinTimingState::UNREACHED; design.num_pins()];
    for st in &class_states {
        for (i, s) in st.iter().enumerate() {
            merged[i].merge_all(s);
        }
    }
    // Event analogue of `merged`: fold every class's per-launch event lists
    // so an unclassed `Worst` can still replay its recorded event. Only
    // built when paths are traced — the fold is per-pin quadratic-ish work
    // no report consumes otherwise.
    let union_events: Vec<Vec<ArrivalEvent>> = if path_count > 0 {
        let mut u = vec![Vec::new(); design.num_pins()];
        for cev in &class_events {
            for (p, evs) in cev.iter().enumerate() {
                for &e in evs {
                    merge_event(&mut u[p], e, EVENT_CAP);
                }
            }
        }
        u
    } else {
        Vec::new()
    };
    let mut skipped = prepared.skipped.clone();
    skipped.total_endpoints =
        ctx.endpoint_pins.len() + pulse_row_count(graph, lib) + graph.min_period_checks.len();
    skipped.sdc_ignored_options = sdc.ignored_options.clone();
    skipped.sdc_ignored_commands = sdc.ignored_commands.clone();
    skipped.sdc_commands = sdc.commands;
    skipped.false_path_endpoints = fp_endpoints.len();
    skipped.unsupported_multicycle_endpoints = unsupported_mc.len();
    skipped.unsupported_path_delay_endpoints = unsupported_pd.len();
    skipped.unresolved_exception_selectors = ctx.unresolved;

    // Re-diagnosis of an unreported endpoint against the union of every
    // class's arrival state — the same pairability test `collect_endpoints`
    // applies per run: only an undeclared launch or a foreign launch domain
    // that cannot pair (non-converging LCM, no in-window capture edge)
    // lands here; pairable foreign domains reported already.
    // `cap_row` names the capture in the skip line while `cap_tag` is the
    // pairing domain (`launch_domain`-resolved, equal to `cap_row` on
    // checks/gates; distinct for a virtual output-port anchor sharing a
    // design grid — equal periods by construction, so `cap_tag`'s row also
    // supplies the pairing period).
    let parity_at = |clk: PinId, pol: usize| -> usize {
        prepared
            .clock_parity
            .as_deref()
            .and_then(|p| p.get(clk.0 as usize).map(|e| e[pol]))
            .filter(|&v| v <= 1)
            .unwrap_or(pol as u8) as usize
    };
    #[allow(clippy::too_many_arguments)]
    let xdomain_skip = |skipped: &mut SkipReport,
                        kind: EndpointKind,
                        pin: PinId,
                        s: PinTimingState,
                        cap_row: usize,
                        cap_tag: usize,
                        setup_c0: usize,
                        hold_c0: usize,
                        hold_next: bool|
     -> bool {
        let empty = Clock::default();
        let cap_clk = sdc.clocks.get(cap_tag).unwrap_or(&empty);
        let Some((launch, reason)) = xdomain_defer(
            s,
            sdc,
            dom_bit(cap_tag),
            cap_clk,
            setup_c0,
            hold_c0,
            hold_next,
        ) else {
            return false;
        };
        match reason {
            SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
            _ => skipped.cross_domain_endpoints += 1,
        }
        skipped.skipped_endpoints.push(SkippedEndpoint {
            pin: cx.pin_name(pin),
            kind,
            reason,
            related: Some(format!(
                "launch {launch} -> capture {}",
                sdc.clocks[cap_row].name
            )),
        });
        true
    };
    let skip_endpoint = |skipped: &mut SkipReport,
                         kind: EndpointKind,
                         pin: PinId,
                         reason: SkipReason,
                         related: Option<String>| {
        skipped.unreached_endpoints += 1;
        skipped.skipped_endpoints.push(SkippedEndpoint {
            pin: cx.pin_name(pin),
            kind,
            reason,
            related,
        });
    };
    for &(d, check) in &graph.checks {
        if reported.contains(&d) || fp_endpoints.contains(&d) {
            continue;
        }
        let (Some(clk), Some(_), Some(_)) = (check.clk, check.late_arc(), check.early_arc()) else {
            skipped.incomplete_checks += 1;
            let mut missing = Vec::new();
            if check.clk.is_none() {
                missing.push("clock pin");
            }
            if check.late_arc().is_none() {
                missing.push("late arc");
            }
            if check.early_arc().is_none() {
                missing.push("early arc");
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(PinId(d)),
                kind: EndpointKind::Check,
                reason: SkipReason::IncompleteCheck,
                related: Some(missing.join(", ")),
            });
            continue;
        };
        let clk_s = merged[clk.0 as usize];
        let cap = prepared.clock_domain[clk.0 as usize];
        if cap == u8::MAX
            || !clk_s.reached(check.edge)
            || (check.latch
                && sdc.clocks[cap as usize].propagated
                && !clk_s.reached(1 - check.edge))
        {
            skip_endpoint(
                &mut skipped,
                EndpointKind::Check,
                PinId(d),
                SkipReason::NoClock,
                Some(cx.pin_name(clk)),
            );
            continue;
        }
        let c0 = parity_at(clk, check.edge);
        if xdomain_skip(
            &mut skipped,
            EndpointKind::Check,
            PinId(d),
            merged[d as usize],
            cap as usize,
            cap as usize,
            c0,
            c0,
            false,
        ) {
            continue;
        }
        let (reason, related) = endpoint_skip_reason(
            cx,
            &prepared.levelized,
            &merged,
            EndpointKind::Check,
            PinId(d),
        );
        skip_endpoint(&mut skipped, EndpointKind::Check, PinId(d), reason, related);
    }
    for g in &graph.gating_enables {
        let e = g.enable.0;
        if reported.contains(&e) || fp_endpoints.contains(&e) {
            continue;
        }
        let c = merged[g.clk_pin.0 as usize];
        let cap = prepared.clock_domain[g.clk_pin.0 as usize];
        if cap == u8::MAX
            || (sdc.clocks[cap as usize].propagated
                && (!c.reached(RISE) || !c.reached(FALL)))
        {
            skip_endpoint(
                &mut skipped,
                EndpointKind::ClockGate,
                g.enable,
                SkipReason::NoClock,
                Some(cx.pin_name(g.clk_pin)),
            );
            continue;
        }
        let (setup_edge, hold_edge) = match g.kind {
            GateKind::Rising => (RISE, FALL),
            GateKind::Falling => (FALL, RISE),
        };
        if xdomain_skip(
            &mut skipped,
            EndpointKind::ClockGate,
            g.enable,
            merged[e as usize],
            cap as usize,
            cap as usize,
            parity_at(g.clk_pin, setup_edge),
            parity_at(g.clk_pin, hold_edge),
            true,
        ) {
            continue;
        }
        let (reason, related) = endpoint_skip_reason(
            cx,
            &prepared.levelized,
            &merged,
            EndpointKind::ClockGate,
            g.enable,
        );
        skip_endpoint(
            &mut skipped,
            EndpointKind::ClockGate,
            g.enable,
            reason,
            related,
        );
    }
    for &p in &ctx.output_ports {
        if reported.contains(&p) || fp_endpoints.contains(&p) {
            continue;
        }
        // Per-anchor deferral, same rule as `collect_endpoints`: a port is a
        // CrossDomain skip only when every surviving `-clock` anchor defers.
        let anchors = sdc.declared_output_clock_rows(cx.port_name(PinId(p)));
        let mut rows: Vec<usize> = anchors.iter().flatten().map(|&(r, _)| r).collect();
        rows.sort_unstable();
        rows.dedup();
        let empty_clk = Clock::default();
        let mut deferred: Option<(String, SkipReason)> = None;
        let mut all_defer = !rows.is_empty();
        for r in rows {
            let cap_tag = launch_domain(sdc, r);
            match xdomain_defer(
                merged[p as usize],
                sdc,
                dom_bit(cap_tag),
                sdc.clocks.get(cap_tag).unwrap_or(&empty_clk),
                0,
                0,
                false,
            ) {
                Some((launch, reason)) => {
                    deferred.get_or_insert_with(|| {
                        (
                            format!("launch {launch} -> capture {}", sdc.clocks[r].name),
                            reason,
                        )
                    });
                }
                None => {
                    all_defer = false;
                    break;
                }
            }
        }
        if all_defer {
            let (related, reason) = deferred.unwrap();
            match reason {
                SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
                _ => skipped.cross_domain_endpoints += 1,
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(PinId(p)),
                kind: EndpointKind::OutputPort,
                reason,
                related: Some(related),
            });
            continue;
        }
        let (reason, related) = endpoint_skip_reason(
            cx,
            &prepared.levelized,
            &merged,
            EndpointKind::OutputPort,
            PinId(p),
        );
        skip_endpoint(
            &mut skipped,
            EndpointKind::OutputPort,
            PinId(p),
            reason,
            related,
        );
    }

    drop(t_comp);

    // Pulse checks have no launch-source side, so exceptions cannot
    // partition them: evaluate once on the merged state. Min-period
    // rows are the same shape — pure Liberty bound vs the pin's
    // clock-domain period — so they evaluate once here too.
    let mut pulse_rows = Vec::new();
    {
        let _pulse = crate::timing::phase("sta.eval.endpoints.pulse");
        eval_pulse_width_checks(
            cx,
            graph,
            prepared.clock_state.as_deref(),
            &prepared.clock_domain,
            &merged,
            &mut skipped,
            &mut pulse_rows,
        );
    }
    let mut min_period_rows = Vec::new();
    {
        let _min_period = crate::timing::phase("sta.eval.endpoints.min_period");
        eval_min_period_checks(
            cx,
            graph,
            &prepared.clock_domain,
            &mut skipped,
            &mut min_period_rows,
        );
    }

    let t_asm = crate::timing::phase("sta.assemble");
    let (mut report, polarities) =
        assemble_sta_report(entries, pulse_rows, min_period_rows, skipped, sdc);
    drop(t_asm);
    if path_count > 0 {
        report.critical_paths = trace_critical_paths(
            prepared,
            &report,
            &polarities,
            &merged,
            &union_events,
            &class_states,
            &class_events,
            &class_borrows,
            path_count,
        );
    }
    if emit_warnings {
        emit_sta_warnings(&report);
    }
    Ok((report, merged, polarities))
}

#[derive(Clone, Copy, Debug)]
struct Worst {
    arr: f32,
    /// Delay-check arrival (`PinTimingState::dly_*`): equals `arr` unless the
    /// path launched through a latch open edge, in which case it is re-based
    /// to the delay edge.
    dly: f32,
    req: f32,
    slack: f32,
    slew: f32,
    /// Partitioned-run signature class whose `class_states` produced this
    /// candidate; `u16::MAX` = trace against the state handed to the tracer
    /// (single-state runs and the deferred-endpoint union compose).
    class: u16,
    /// Winning `-from get_pins` startpoint pin of a segment delay check;
    /// `u32::MAX` = none (ordinary launch).
    from_pin: u32,
    /// `Sdc::clocks` row of the check/anchor that produced this
    /// candidate; `u8::MAX` = no clock anchor. Same bookkeeping family
    /// as `class`/`from_pin` — drives `domains` via the reported
    /// candidate, never serialized.
    dom: u8,
    /// `ArrivalEvent` table index + 1 that produced this candidate on a
    /// borrow-cone endpoint; `0` = the scalar `PinTimingState` extremes.
    /// `trace_path` replays event predecessors when nonzero.
    ev: u32,
}

/// The 12 per-corner fields endpoint scoring reads, flattened off either
/// `PinTimingState` (indexed by transition) or `ArrivalEvent` (one
/// transition). `has_max`/`has_min` are the per-corner reach gates — the
/// scalar view reproduces today's single `reached(pol)` gate bit-exact;
/// the event view gates each corner on its own finiteness (borrow-born
/// events carry `arrival_min = +INF`).
#[derive(Clone, Copy)]
struct CornerView {
    arrival_max: f32,
    arrival_min: f32,
    dly_max: f32,
    dly_min: f32,
    slew_max: f32,
    slew_min: f32,
    par_max: u8,
    par_min: u8,
    crpr_max: u8,
    crpr_min: u8,
    dom_max: u8,
    dom_min: u8,
    has_max: bool,
    has_min: bool,
}

impl CornerView {
    fn from_state(s: &PinTimingState, pol: usize) -> Self {
        Self {
            arrival_max: s.arrival_max[pol],
            arrival_min: s.arrival_min[pol],
            dly_max: s.dly_max[pol],
            dly_min: s.dly_min[pol],
            slew_max: s.slew_max[pol],
            slew_min: s.slew_min[pol],
            par_max: s.par_max[pol],
            par_min: s.par_min[pol],
            crpr_max: s.crpr_max[pol],
            crpr_min: s.crpr_min[pol],
            dom_max: s.dom_max[pol],
            dom_min: s.dom_min[pol],
            has_max: s.reached(pol),
            has_min: s.reached(pol),
        }
    }

    fn from_event(e: &ArrivalEvent) -> Self {
        Self {
            arrival_max: e.arrival_max,
            arrival_min: e.arrival_min,
            dly_max: e.dly_max,
            dly_min: e.dly_min,
            slew_max: e.slew_max,
            slew_min: e.slew_min,
            par_max: e.par_max,
            par_min: e.par_min,
            crpr_max: e.crpr_max,
            crpr_min: e.crpr_min,
            dom_max: e.dom_max,
            dom_min: e.dom_min,
            has_max: e.arrival_max > f32::NEG_INFINITY,
            has_min: e.arrival_min < f32::INFINITY,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct EndpointPolarities {
    max: [Option<Worst>; 2],
    min: [Option<Worst>; 2],
}

/// `run_sta_detail`/`run_sta_partitioned` return shape: the report, the
/// timing state that produced it, and per-endpoint polarity candidates kept
/// index-aligned with `report.endpoints` for the path tracer.
type StaDetail = (
    StaReport,
    Vec<PinTimingState>,
    Vec<(PinId, EndpointPolarities)>,
);

fn pick_worst_polarity(pair: &[Option<Worst>; 2]) -> Option<Worst> {
    match (pair[RISE], pair[FALL]) {
        (Some(r), Some(f)) => Some(if f.slack < r.slack { f } else { r }),
        (Some(w), None) | (None, Some(w)) => Some(w),
        (None, None) => None,
    }
}

/// Same pick as [`pick_worst_polarity`] but keeps the polarity index — the
/// tracer needs it to read the corner state at each pin.
fn worst_polarity(pair: &[Option<Worst>; 2]) -> Option<(usize, Worst)> {
    match (pair[RISE], pair[FALL]) {
        (Some(r), Some(f)) => Some(if f.slack < r.slack {
            (FALL, f)
        } else {
            (RISE, r)
        }),
        (Some(w), None) => Some((RISE, w)),
        (None, Some(w)) => Some((FALL, w)),
        (None, None) => None,
    }
}

/// Tolerance matching a replayed predecessor arrival against the recorded
/// pin extreme: the engine sums `f32` nanoseconds, so exact equality is the
/// norm and 1e-6 ns absorbs the last-bit spread of differently ordered sums.
const TRACE_EPS_NS: f32 = 1e-6;

/// Worst-`path_count` [`CriticalPath`] traces per corner: endpoints ranked
/// by their *reported* check slack of the corner (ties keep the report's
/// name order), each traced backward through the timing state that produced
/// it. `max_slack_ns`/`min_slack_ns` — not `worst_*` — is the ranking key:
/// a multi-anchor output port's `worst_*` can name a path-group check the
/// stored `EndpointPolarities` does not carry, while the reported slack is
/// always the last-group check we can reconstruct (`t2_clkcor2`).
/// `class_states`/`disabled_borrows` carry the partitioned run's per-class
/// eval state; a `Worst` without a class tag traces against `union_state`.
#[allow(clippy::too_many_arguments)]
fn trace_critical_paths(
    prepared: &StaPrepared,
    report: &StaReport,
    endpoints: &[(PinId, EndpointPolarities)],
    union_state: &[PinTimingState],
    union_events: &[Vec<ArrivalEvent>],
    class_states: &[Vec<PinTimingState>],
    class_events: &[Vec<Vec<ArrivalEvent>>],
    disabled_borrows: &[HashSet<(u32, u32)>],
    path_count: usize,
) -> Vec<CriticalPath> {
    let empty_borrow = HashSet::new();
    let mut out = Vec::new();
    for corner in [PathCorner::Max, PathCorner::Min] {
        let slack = |e: &EndpointReport| match corner {
            PathCorner::Max => e.max_slack_ns,
            PathCorner::Min => e.min_slack_ns,
        };
        let mut ranked: Vec<usize> = (0..report.endpoints.len())
            .filter(|&i| slack(&report.endpoints[i]).is_some())
            .collect();
        ranked.sort_by(|&a, &b| {
            slack(&report.endpoints[a])
                .unwrap()
                .total_cmp(&slack(&report.endpoints[b]).unwrap())
        });
        for &i in ranked.iter().take(path_count) {
            let (pin, pols) = &endpoints[i];
            let pair = match corner {
                PathCorner::Max => &pols.max,
                PathCorner::Min => &pols.min,
            };
            let Some((pol, w)) = worst_polarity(pair) else {
                continue;
            };
            let (state, events) = if w.class == u16::MAX {
                (union_state, union_events)
            } else {
                (
                    class_states[w.class as usize].as_slice(),
                    class_events
                        .get(w.class as usize)
                        .map_or(&[][..], Vec::as_slice),
                )
            };
            let borrow = disabled_borrows
                .get(w.class as usize)
                .unwrap_or(&empty_borrow);
            out.push(trace_path(
                prepared, state, events, borrow, *pin, corner, pol, &w,
            ));
        }
    }
    out
}

/// A predecessor candidate the walk can replay: a combinational (or borrow)
/// arc, a `clk -> Q` launch seed, a latch open-edge launch, or an input-port
/// seed — each with the arrival it would contribute at the current pin.
enum TracePred {
    Arc { src: PinId, src_pol: usize },
    Launch(usize),
    Latch(usize),
    Port(usize),
}

/// Backward walk of one endpoint's winning path: at each pin the predecessor
/// whose replayed contribution matches the recorded arrival wins, with the
/// same formulas `eval_sta` merged them by. The walk stops at a launch seed
/// (clock stage emitted), a port seed, a `-from` pin, or — honestly noted —
/// at any pin whose recorded extreme no candidate reproduces.
#[allow(clippy::too_many_arguments)]
fn trace_path(
    prepared: &StaPrepared,
    state: &[PinTimingState],
    events: &[Vec<ArrivalEvent>],
    disabled_borrow: &HashSet<(u32, u32)>,
    ep: PinId,
    corner: PathCorner,
    pol: usize,
    worst: &Worst,
) -> CriticalPath {
    let cx = &prepared.cx;
    let (design, lib, sdc) = (cx.design, cx.lib, cx.sdc);
    let graph = &prepared.graph;
    let levelized = &prepared.levelized;
    let late = corner == PathCorner::Max;
    let arr_at = |s: &PinTimingState, pol: usize| {
        if late { s.arrival_max[pol] } else { s.arrival_min[pol] }
    };
    let slew_at = |s: &PinTimingState, pol: usize| {
        let v = if late { s.slew_max[pol] } else { s.slew_min[pol] };
        (v.is_finite()).then_some(v)
    };
    let stage = |pin: PinId, edge: PathEdge, pol: usize, delay: f32, arrival: f32| PathStage {
        pin: cx.pin_name(pin),
        edge,
        transition: PathTransition::of(pol),
        delay_ns: delay,
        arrival_ns: arrival,
        slew_ns: slew_at(&state[pin.0 as usize], pol),
    };
    // Replay `eval_sta`'s latch `D -> Q` borrow cap for one candidate: the
    // data arrival clamped to the closing edge's cap, `None` when the window
    // does not admit it. Max corner only — the min side never merges borrow.
    let borrow_arrival = |src: &PinTimingState, src_pol: usize, li: u32, s_in: f32| -> Option<f32> {
        let info = &graph.latch_info[li as usize];
        let en = &state[info.enable.0 as usize];
        let close_pol = 1 - info.open_pol;
        let en_dom = prepared.clock_domain[info.enable.0 as usize];
        if !en.reached(info.open_pol) || !en.reached(close_pol) || en_dom == u8::MAX {
            return None;
        }
        let en_clk = &sdc.clocks[en_dom as usize];
        let open = en.arrival_min[info.open_pol];
        let mut close = en.arrival_min[close_pol];
        if close <= open {
            close += en_clk.period_ns;
        }
        let pulse = close - open;
        let setup_table = constraint_table(&lib.arcs[info.setup_arc as usize], src_pol)?;
        let setup = eval_nldm_constraint(setup_table, s_in, en.slew_max[close_pol])
            * sdc.derate(
                true,
                DERATE_CHECK,
                false,
                check_transition(&lib.arcs[info.setup_arc as usize]),
            );
        let unc = unc_worst(sdc, src.dom_max[src_pol], en_dom as usize, false);
        if src.arrival_max[src_pol] <= open - unc {
            return None;
        }
        Some(src.arrival_max[src_pol].min(open + pulse - unc - setup))
    };
    let clock_name = |pin: PinId| {
        let d = prepared.clock_domain[pin.0 as usize];
        (d != u8::MAX).then(|| sdc.clocks[d as usize].name.clone())
    };
    let cell_name = |pin: PinId| {
        let name = cx.pin_name(pin);
        name.rsplit_once('/')
            .map_or(name.clone(), |(cell, _)| cell.to_string())
    };

    if worst.ev != 0 {
        return trace_path_event_walk(
            prepared, state, events, disabled_borrow, ep, corner, pol, worst,
        );
    }
    let mut rev: Vec<PathStage> = Vec::new();
    let mut note: Option<String> = None;
    let mut startpoint = String::new();
    let mut startpoint_clock: Option<String> = None;
    let mut visited: HashSet<(u32, usize)> = HashSet::new();
    let mut cur = ep;
    let mut cur_pol = pol;
    loop {
        if cur.0 == worst.from_pin {
            rev.push(stage(cur, PathEdge::Pin, cur_pol, 0.0, arr_at(&state[cur.0 as usize], cur_pol)));
            startpoint = cx.pin_name(cur);
            note = Some(
                "segment check: path starts at the set_*_delay -from pin".to_string(),
            );
            break;
        }
        if !visited.insert((cur.0, cur_pol)) {
            note = Some(format!("untraced at {}: pin revisited", cx.pin_name(cur)));
            break;
        }
        let p = cur.0 as usize;
        let target = arr_at(&state[p], cur_pol);
        // A sink on a data net has exactly one predecessor: the net driver
        // through the wire delay (Elmore; `ln2 * Elmore` when a port drives
        // the net; zero under the zero-wire model).
        if !design.pin_is_driver[p]
            && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
            && !graph.clock_net[net_idx as usize]
        {
            let wire = prepared
                .wire_delays_per_net
                .get(net_idx as usize)
                .and_then(|w| w.as_ref());
            let elmore = wire.map_or(0.0, |w| w[cur_pol][pin_idx as usize]);
            let raw = if design.pin_cells[drv.0 as usize].is_none() {
                std::f32::consts::LN_2 * elmore
            } else {
                elmore
            };
            let delay = raw * sdc.derate(late, DERATE_NET, false, cur_pol);
            rev.push(stage(cur, PathEdge::Net, cur_pol, delay, target));
            cur = drv;
            continue;
        }
        // Driver-side candidates, in `eval_sta`'s scan order: combinational
        // arcs first (`incoming_to` order), then the launch seeds. Every
        // candidate within `TRACE_EPS_NS` of the recorded extreme is legal;
        // the corner's best wins, first-seen on exact ties.
        let mut winner: Option<(f32, TracePred)> = None;
        let consider = |cand: f32, pred: TracePred, winner: &mut Option<(f32, TracePred)>| {
            if !cand.is_finite() || (cand - target).abs() > TRACE_EPS_NS {
                return;
            }
            let better = match winner {
                None => true,
                Some((b, _)) => {
                    if late {
                        cand > *b
                    } else {
                        cand < *b
                    }
                }
            };
            if better {
                *winner = Some((cand, pred));
            }
        };
        if let Some(out_net) = design.pin_nets[p]
            && !graph.clock_net[out_net.0 as usize]
        {
            for &(src_pin, lib_arc) in levelized.incoming_to(cur) {
                let arc = &lib.arcs[lib_arc as usize];
                let src = &state[src_pin.0 as usize];
                let borrow = graph.latch_borrow.get(&(src_pin.0, p as u32));
                // Min corner never merges a borrow leg, and a `set_max_delay`
                // covering the D pin silences it class-wide — `eval_sta`
                // applies both filters before the window check.
                if borrow.is_some()
                    && (!late || disabled_borrow.contains(&(src_pin.0, p as u32)))
                {
                    continue;
                }
                let legs: &[(usize, usize)] = if borrow.is_some() {
                    &[(RISE, RISE), (FALL, FALL)]
                } else {
                    arc_legs(arc)
                };
                for &(src_pol, dst_pol) in legs {
                    if dst_pol != cur_pol || !src.reached(src_pol) {
                        continue;
                    }
                    if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                        || (arc.timing_type == TimingType::CombinationalFall && dst_pol != FALL)
                    {
                        continue;
                    }
                    let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol)
                    else {
                        continue;
                    };
                    let s_in = if late {
                        src.slew_max[src_pol]
                    } else {
                        src.slew_min[src_pol]
                    };
                    let (delay, _) =
                        cx.driver_response(out_net, dst_pol, delay_table, slew_table, s_in);
                    let derated = delay * sdc.derate(late, DERATE_CELL, false, src_pol);
                    let Some(arr_in) = (match borrow {
                        Some(&li) => borrow_arrival(src, src_pol, li, s_in),
                        None => Some(arr_at(src, src_pol)),
                    }) else {
                        continue;
                    };
                    consider(
                        arr_in + derated,
                        TracePred::Arc { src: src_pin, src_pol },
                        &mut winner,
                    );
                }
            }
        }
        for (i, seed) in prepared.launch_seeds.iter().enumerate() {
            if seed.q == cur {
                let pair = &seed.pairs[cur_pol];
                consider(
                    if late { pair.arr_max } else { pair.arr_min },
                    TracePred::Launch(i),
                    &mut winner,
                );
            }
        }
        for (i, seed) in prepared.latch_seeds.iter().enumerate() {
            if seed.q == cur {
                let pair = &seed.pairs[cur_pol];
                consider(
                    if late { pair.arr_max } else { pair.arr_min },
                    TracePred::Latch(i),
                    &mut winner,
                );
            }
        }
        for (i, seed) in prepared.port_seeds.iter().enumerate() {
            if seed.pin == cur {
                let (arr_max, arr_min, _, _) = seed.per_pol[cur_pol];
                consider(
                    if late { arr_max } else { arr_min },
                    TracePred::Port(i),
                    &mut winner,
                );
            }
        }
        match winner {
            None => {
                let on_clock_net = design.pin_nets[p]
                    .is_some_and(|n| graph.clock_net[n.0 as usize]);
                let why = if on_clock_net {
                    "pin sits on a clock network"
                } else {
                    "no predecessor reproduces the recorded arrival"
                };
                note = Some(format!("untraced at {}: {why}", cx.pin_name(cur)));
                break;
            }
            Some((_, TracePred::Arc { src, src_pol })) => {
                // `target - src arrival` is the stage's whole contribution:
                // the derated arc delay for an ordinary leg, that delay minus
                // the borrow clamp for a latch `D -> Q` leg — the recorded
                // arrival chain stays exact either way.
                let src_arr = arr_at(&state[src.0 as usize], src_pol);
                rev.push(stage(cur, PathEdge::CellArc, cur_pol, target - src_arr, target));
                cur = src;
                cur_pol = src_pol;
            }
            Some((_, TracePred::Launch(i))) => {
                let l = &graph.launches[i];
                // Edge-0 launches of undeclared registers used a zero clock
                // state (`t2_u2`); a reached pin means the seeded clock.
                let clk_arr = if state[l.clk.0 as usize].reached(l.edge) {
                    arr_at(&state[l.clk.0 as usize], l.edge)
                } else {
                    0.0
                };
                rev.push(stage(cur, PathEdge::CellArc, cur_pol, target - clk_arr, target));
                rev.push(stage(l.clk, PathEdge::Clock, l.edge, clk_arr, clk_arr));
                startpoint = cell_name(l.clk);
                startpoint_clock = clock_name(l.clk);
                if startpoint_clock.is_none() {
                    note = Some("launch on no declared clock (edge-0 launch)".to_string());
                }
                break;
            }
            Some((_, TracePred::Latch(i))) => {
                let o = &graph.latch_opens[i];
                let en_arr = arr_at(&state[o.enable.0 as usize], o.open_pol);
                rev.push(stage(cur, PathEdge::CellArc, cur_pol, target - en_arr, target));
                rev.push(stage(o.enable, PathEdge::LatchOpen, o.open_pol, en_arr, en_arr));
                startpoint = cell_name(o.enable);
                startpoint_clock = clock_name(o.enable);
                if startpoint_clock.is_none() {
                    note = Some("latch enable on no declared clock".to_string());
                }
                break;
            }
            Some((_, TracePred::Port(i))) => {
                let seed = &prepared.port_seeds[i];
                rev.push(stage(cur, PathEdge::Port, cur_pol, target, target));
                startpoint = cx.port_name(cur).to_string();
                let (clock, port_note) =
                    resolve_port_clock(prepared, seed.pin, late, cur_pol, target);
                startpoint_clock = clock;
                note = port_note;
                break;
            }
        }
    }

    rev.reverse();
    let (capture_clock, cap_note) = capture_clock_name(prepared, ep, late);
    if note.is_none() {
        note = cap_note;
    }
    CriticalPath {
        corner,
        startpoint,
        startpoint_clock,
        endpoint: cx.pin_name(ep),
        capture_clock,
        data_arrival_ns: worst.arr,
        required_ns: worst.req,
        slack_ns: worst.slack,
        stages: rev,
        note,
    }
}

/// Event replay of [`trace_path`] for a `Worst` produced by per-launch
/// scoring (`ev > 0`): the walk carries the recorded `ArrivalEvent`
/// backward instead of the pin's scalar extremes. `origin` is invariant
/// along a path — every hop's predecessor is the unique `(origin, pol)`
/// event at the source pin — so replay is deterministic; an arrival that
/// no candidate reproduces ends the walk with an honest `note`, same as
/// the scalar path.
#[allow(clippy::too_many_arguments)]
fn trace_path_event_walk(
    prepared: &StaPrepared,
    state: &[PinTimingState],
    events: &[Vec<ArrivalEvent>],
    disabled_borrow: &HashSet<(u32, u32)>,
    ep: PinId,
    corner: PathCorner,
    pol: usize,
    worst: &Worst,
) -> CriticalPath {
    let cx = &prepared.cx;
    let (design, lib, sdc) = (cx.design, cx.lib, cx.sdc);
    let graph = &prepared.graph;
    let levelized = &prepared.levelized;
    let check_late = corner == PathCorner::Max;
    let ev_slew = |e: &ArrivalEvent, lc: bool| {
        let v = if lc { e.slew_max } else { e.slew_min };
        v.is_finite().then_some(v)
    };
    let stage = |pin: PinId,
                 edge: PathEdge,
                 tr_pol: usize,
                 delay: f32,
                 arrival: f32,
                 slew: Option<f32>| PathStage {
        pin: cx.pin_name(pin),
        edge,
        transition: PathTransition::of(tr_pol),
        delay_ns: delay,
        arrival_ns: arrival,
        slew_ns: slew,
    };
    let clock_name = |pin: PinId| {
        let d = prepared.clock_domain[pin.0 as usize];
        (d != u8::MAX).then(|| sdc.clocks[d as usize].name.clone())
    };
    let cell_name = |pin: PinId| {
        let name = cx.pin_name(pin);
        name.rsplit_once('/')
            .map_or(name.clone(), |(cell, _)| cell.to_string())
    };
    // The max slot's latch re-check records the *min* arrival; match the
    // recorded value against the endpoint event's two corners to pick the
    // one to replay. The min slot always replays the min corner — its
    // `arr` carries the hold realignment, not a raw event field.
    let evs = events.get(ep.0 as usize).map_or(&[][..], Vec::as_slice);
    let idx = worst.ev as usize;
    let mut note = if idx == 0 || idx > evs.len() {
        Some(format!(
            "untraced at {}: event {} missing from the pin's event table",
            cx.pin_name(ep),
            worst.ev
        ))
    } else {
        None
    };
    let mut cur_ev = evs.get(idx.wrapping_sub(1)).copied().unwrap_or(ArrivalEvent {
        origin: 0,
        pol: 0,
        arrival_max: f32::NEG_INFINITY,
        arrival_min: f32::INFINITY,
        dly_max: f32::NEG_INFINITY,
        dly_min: f32::INFINITY,
        slew_max: f32::NEG_INFINITY,
        slew_min: f32::INFINITY,
        par_max: 0,
        par_min: 0,
        crpr_max: 0,
        crpr_min: 0,
        dom_max: 0,
        dom_min: 0,
    });
    let mut cur_late = check_late;
    if check_late && idx != 0 && idx <= evs.len() {
        let e = &evs[idx - 1];
        if (e.arrival_min - worst.arr).abs() <= TRACE_EPS_NS
            && (e.arrival_max - worst.arr).abs() > TRACE_EPS_NS
        {
            cur_late = false;
        }
    }
    let mut rev: Vec<PathStage> = Vec::new();
    let mut startpoint = String::new();
    let mut startpoint_clock: Option<String> = None;
    let mut visited: HashSet<(u32, usize, u32)> = HashSet::new();
    let mut cur = ep;
    let mut cur_pol = pol;
    while note.is_none() {
        if cur.0 == worst.from_pin {
            let target = if cur_late {
                cur_ev.arrival_max
            } else {
                cur_ev.arrival_min
            };
            rev.push(stage(
                cur,
                PathEdge::Pin,
                cur_pol,
                0.0,
                target,
                ev_slew(&cur_ev, cur_late),
            ));
            startpoint = cx.pin_name(cur);
            note = Some(
                "segment check: path starts at the set_*_delay -from pin".to_string(),
            );
            break;
        }
        if !visited.insert((cur.0, cur_pol, cur_ev.origin)) {
            note = Some(format!(
                "untraced at {}: pin revisited",
                cx.pin_name(cur)
            ));
            break;
        }
        let p = cur.0 as usize;
        let target = if cur_late {
            cur_ev.arrival_max
        } else {
            cur_ev.arrival_min
        };
        // A `ArrivalEvent.origin` decodes to its seed once the walk reaches
        // the seed pin: dense ordinal over (port_seeds, launch_seeds,
        // latch_seeds) — `eval_seed_events` increments unconditionally.
        let n_ports = prepared.port_seeds.len() as u32;
        let n_launch = prepared.launch_seeds.len() as u32;
        let seed_pred = if cur_ev.origin < n_ports {
            (prepared.port_seeds[cur_ev.origin as usize].pin == cur)
                .then_some(TracePred::Port(cur_ev.origin as usize))
        } else if cur_ev.origin < n_ports + n_launch {
            let i = (cur_ev.origin - n_ports) as usize;
            (prepared.launch_seeds[i].q == cur).then_some(TracePred::Launch(i))
        } else {
            let i = (cur_ev.origin - n_ports - n_launch) as usize;
            (i < prepared.latch_seeds.len() && prepared.latch_seeds[i].q == cur)
                .then_some(TracePred::Latch(i))
        };
        if let Some(pred) = seed_pred {
            match pred {
                TracePred::Port(i) => {
                    let seed = &prepared.port_seeds[i];
                    rev.push(stage(
                        cur,
                        PathEdge::Port,
                        cur_pol,
                        target,
                        target,
                        ev_slew(&cur_ev, cur_late),
                    ));
                    startpoint = cx.port_name(cur).to_string();
                    let (clock, port_note) =
                        resolve_port_clock(prepared, seed.pin, cur_late, cur_pol, target);
                    startpoint_clock = clock;
                    note = port_note;
                }
                TracePred::Launch(i) => {
                    let l = &graph.launches[i];
                    let clk_arr = if state[l.clk.0 as usize].reached(l.edge) {
                        if check_late {
                            state[l.clk.0 as usize].arrival_max[l.edge]
                        } else {
                            state[l.clk.0 as usize].arrival_min[l.edge]
                        }
                    } else {
                        0.0
                    };
                    rev.push(stage(
                        cur,
                        PathEdge::CellArc,
                        cur_pol,
                        target - clk_arr,
                        target,
                        ev_slew(&cur_ev, cur_late),
                    ));
                    rev.push(stage(
                        l.clk,
                        PathEdge::Clock,
                        l.edge,
                        clk_arr,
                        clk_arr,
                        None,
                    ));
                    startpoint = cell_name(l.clk);
                    startpoint_clock = clock_name(l.clk);
                    if startpoint_clock.is_none() {
                        note = Some("launch on no declared clock (edge-0 launch)".to_string());
                    }
                }
                TracePred::Latch(i) => {
                    let o = &graph.latch_opens[i];
                    let en = &state[o.enable.0 as usize];
                    let en_arr = if check_late {
                        en.arrival_max[o.open_pol]
                    } else {
                        en.arrival_min[o.open_pol]
                    };
                    rev.push(stage(
                        cur,
                        PathEdge::CellArc,
                        cur_pol,
                        target - en_arr,
                        target,
                        ev_slew(&cur_ev, cur_late),
                    ));
                    rev.push(stage(
                        o.enable,
                        PathEdge::LatchOpen,
                        o.open_pol,
                        en_arr,
                        en_arr,
                        None,
                    ));
                    startpoint = cell_name(o.enable);
                    startpoint_clock = clock_name(o.enable);
                    if startpoint_clock.is_none() {
                        note = Some("latch enable on no declared clock".to_string());
                    }
                }
                _ => unreachable!(),
            }
            break;
        }
        // Net hop: a sink's only predecessor is the driver through the wire
        // delay; the matching driver event is the `(origin, pol)` twin.
        if !design.pin_is_driver[p]
            && let Some((net_idx, pin_idx, drv)) = levelized.pin_driver[p]
            && !graph.clock_net[net_idx as usize]
        {
            let wire = prepared
                .wire_delays_per_net
                .get(net_idx as usize)
                .and_then(|w| w.as_ref());
            let is_port = design.pin_cells[drv.0 as usize].is_none();
            let hit = events[drv.0 as usize].iter().copied().find(|de| {
                de.origin == cur_ev.origin
                    && de.pol as usize == cur_pol
                    && {
                        let mut ev = *de;
                        shift_event_wire(&mut ev, wire, pin_idx, is_port, sdc);
                        let arr = if cur_late {
                            ev.arrival_max
                        } else {
                            ev.arrival_min
                        };
                        (arr - target).abs() <= TRACE_EPS_NS
                    }
            });
            match hit {
                Some(de) => {
                    let elmore = wire.map_or(0.0, |w| w[cur_pol][pin_idx as usize]);
                    let raw = if is_port {
                        std::f32::consts::LN_2 * elmore
                    } else {
                        elmore
                    };
                    let delay = raw * sdc.derate(check_late, DERATE_NET, false, cur_pol);
                    rev.push(stage(
                        cur,
                        PathEdge::Net,
                        cur_pol,
                        delay,
                        target,
                        ev_slew(&cur_ev, cur_late),
                    ));
                    let mut ev = de;
                    shift_event_wire(&mut ev, wire, pin_idx, is_port, sdc);
                    cur = drv;
                    cur_ev = ev;
                }
                None => {
                    note = Some(format!(
                        "untraced at {}: no driver event reproduces the recorded arrival",
                        cx.pin_name(cur)
                    ));
                }
            }
            continue;
        }
        // Arc predecessors: for each incoming leg, the `(origin, src_pol)`
        // event at the source must replay to the recorded arrival. `pre` is
        // the source-side arrival the stage delay is measured against —
        // the borrow clamp for a `D -> Q` leg, the raw event corner else.
        let mut winner: Option<(f32, PinId, usize, ArrivalEvent, f32)> = None;
        if let Some(out_net) = design.pin_nets[p]
            && !graph.clock_net[out_net.0 as usize]
        {
            for &(src_pin, lib_arc) in levelized.incoming_to(cur) {
                let arc = &lib.arcs[lib_arc as usize];
                let borrow = graph.latch_borrow.get(&(src_pin.0, p as u32));
                if borrow.is_some()
                    && (!cur_late || disabled_borrow.contains(&(src_pin.0, p as u32)))
                {
                    continue;
                }
                let legs: &[(usize, usize)] = if borrow.is_some() {
                    &[(RISE, RISE), (FALL, FALL)]
                } else {
                    arc_legs(arc)
                };
                for &(src_pol, dst_pol) in legs {
                    if dst_pol != cur_pol {
                        continue;
                    }
                    if (arc.timing_type == TimingType::CombinationalRise && dst_pol != RISE)
                        || (arc.timing_type == TimingType::CombinationalFall
                            && dst_pol != FALL)
                    {
                        continue;
                    }
                    let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol)
                    else {
                        continue;
                    };
                    let Some(se) = events[src_pin.0 as usize].iter().copied().find(|e| {
                        e.origin == cur_ev.origin && e.pol as usize == src_pol
                    }) else {
                        continue;
                    };
                    let (cand, pre) = if let Some(&li) = borrow {
                        // Replay the per-event borrow launch: the D event's
                        // own domain/slew select `unc`/`setup`, then the
                        // clamp `min(arr, open + pulse - unc - setup)`.
                        let info = &graph.latch_info[li as usize];
                        let en = &state[info.enable.0 as usize];
                        let close_pol = 1 - info.open_pol;
                        let en_dom = prepared.clock_domain[info.enable.0 as usize];
                        if !en.reached(info.open_pol)
                            || !en.reached(close_pol)
                            || en_dom == u8::MAX
                        {
                            continue;
                        }
                        let en_clk = &sdc.clocks[en_dom as usize];
                        let open = en.arrival_min[info.open_pol];
                        let mut close = en.arrival_min[close_pol];
                        if close <= open {
                            close += en_clk.period_ns;
                        }
                        let setup_arc = &lib.arcs[info.setup_arc as usize];
                        let Some(setup_table) = constraint_table(setup_arc, src_pol) else {
                            continue;
                        };
                        let setup = eval_nldm_constraint(
                            setup_table,
                            se.slew_max,
                            en.slew_max[close_pol],
                        ) * sdc.derate(
                            true,
                            DERATE_CHECK,
                            false,
                            check_transition(setup_arc),
                        );
                        let unc = unc_worst(sdc, se.dom_max, en_dom as usize, false);
                        if se.arrival_max <= open - unc {
                            continue;
                        }
                        let (ld, _) = cx.driver_response(
                            out_net,
                            dst_pol,
                            delay_table,
                            slew_table,
                            se.slew_max,
                        );
                        let launch_d = ld * sdc.derate(true, DERATE_CELL, false, src_pol);
                        let clamped = se
                            .arrival_max
                            .min(open + (close - open) - unc - setup);
                        (clamped + launch_d, clamped)
                    } else {
                        let (ld, _) = cx.driver_response(
                            out_net,
                            dst_pol,
                            delay_table,
                            slew_table,
                            se.slew_max,
                        );
                        let late_d = ld * sdc.derate(true, DERATE_CELL, false, src_pol);
                        let (ed, _) = if se.slew_min == se.slew_max {
                            (ld, 0.0)
                        } else {
                            cx.driver_response(
                                out_net,
                                dst_pol,
                                delay_table,
                                slew_table,
                                se.slew_min,
                            )
                        };
                        let early_d = ed * sdc.derate(false, DERATE_CELL, false, src_pol);
                        if cur_late {
                            (se.arrival_max + late_d, se.arrival_max)
                        } else {
                            (se.arrival_min + early_d, se.arrival_min)
                        }
                    };
                    if (cand - target).abs() > TRACE_EPS_NS {
                        continue;
                    }
                    let better = match &winner {
                        None => true,
                        Some((b, _, _, _, _)) => {
                            if cur_late {
                                cand > *b
                            } else {
                                cand < *b
                            }
                        }
                    };
                    if better {
                        winner = Some((cand, src_pin, src_pol, se, pre));
                    }
                }
            }
        }
        match winner {
            None => {
                let on_clock_net = design.pin_nets[p]
                    .is_some_and(|n| graph.clock_net[n.0 as usize]);
                let why = if on_clock_net {
                    "pin sits on a clock network"
                } else {
                    "no predecessor reproduces the recorded arrival"
                };
                note = Some(format!("untraced at {}: {why}", cx.pin_name(cur)));
            }
            Some((_, src, src_pol, se, pre)) => {
                // `target - pre` is the stage's whole contribution: the
                // derated arc delay, or that delay past the borrow clamp —
                // the recorded arrival chain stays exact either way.
                rev.push(stage(
                    cur,
                    PathEdge::CellArc,
                    cur_pol,
                    target - pre,
                    target,
                    ev_slew(&cur_ev, cur_late),
                ));
                cur = src;
                cur_pol = src_pol;
                cur_ev = se;
            }
        }
    }

    rev.reverse();
    let (capture_clock, cap_note) = capture_clock_name(prepared, ep, check_late);
    if note.is_none() {
        note = cap_note;
    }
    CriticalPath {
        corner,
        startpoint,
        startpoint_clock,
        endpoint: cx.pin_name(ep),
        capture_clock,
        data_arrival_ns: worst.arr,
        required_ns: worst.req,
        slack_ns: worst.slack,
        stages: rev,
        note,
    }
}

/// `startpoint_clock` of a port launch: replay `prepare_sta`'s per-anchor
/// composition (`latency + edge 0 + input delay + driving-cell delay`) and
/// name the row reproducing the recorded seed arrival. Ambiguous or
/// unreproduced anchors name the first surviving row with a `note`, and an
/// unanchored corner has no clock at all.
fn resolve_port_clock(
    prepared: &StaPrepared,
    pin: PinId,
    late: bool,
    pol: usize,
    target: f32,
) -> (Option<String>, Option<String>) {
    let cx = &prepared.cx;
    let sdc = cx.sdc;
    let anchors = sdc.declared_input_clock_rows(cx.port_name(pin));
    let rows = &anchors[usize::from(late)];
    if rows.is_empty() {
        return (None, Some("port launch on no anchored clock row".to_string()));
    }
    let mut skipped = SkipReport::default();
    let drive = cx.port_drive(pin, &mut skipped);
    let drv = if late { drive[pol].3 } else { drive[pol].2 };
    let matching: Vec<usize> = rows
        .iter()
        .filter(|&&(row, delay)| {
            let arr =
                sdc.clock_row_latency_ns(row) + sdc.clocks[row].edge_offset(0) + delay + drv;
            (arr - target).abs() <= TRACE_EPS_NS
        })
        .map(|&(row, _)| row)
        .collect();
    let name = |row: usize| sdc.clocks[row].name.clone();
    match (matching.as_slice(), rows) {
        ([row], _) => (Some(name(*row)), None),
        ([row, ..], _) => (
            Some(name(*row)),
            Some("several input-delay anchors match; first named".to_string()),
        ),
        ([], rows) => (
            Some(name(rows[0].0)),
            Some("anchor replay diverged; first surviving anchor named".to_string()),
        ),
    }
}

/// `capture_clock` of a traced endpoint: the check's clock pin domain for a
/// register or clock gate, the output-delay anchor rows for a port (unique
/// row named plainly; a multi-anchor port names the first with a `note`),
/// nothing for a `-to` delay check on a leaf.
fn capture_clock_name(
    prepared: &StaPrepared,
    ep: PinId,
    late: bool,
) -> (Option<String>, Option<String>) {
    let cx = &prepared.cx;
    let sdc = cx.sdc;
    let design = cx.design;
    let name_of = |pin: PinId| {
        let d = prepared.clock_domain[pin.0 as usize];
        (d != u8::MAX).then(|| sdc.clocks[d as usize].name.clone())
    };
    if let Ok(i) = prepared
        .graph
        .checks
        .binary_search_by_key(&ep.0, |&(d, _)| d)
    {
        return match prepared.graph.checks[i].1.clk {
            Some(clk) => (
                name_of(clk),
                (prepared.clock_domain[clk.0 as usize] == u8::MAX)
                    .then(|| "capture clock pin on no declared clock".to_string()),
            ),
            None => (None, Some("check pin without a clock pin".to_string())),
        };
    }
    if let Some(g) = prepared
        .graph
        .gating_enables
        .iter()
        .find(|g| g.enable == ep)
    {
        return (
            name_of(g.clk_pin),
            (prepared.clock_domain[g.clk_pin.0 as usize] == u8::MAX)
                .then(|| "gate clock pin on no declared clock".to_string()),
        );
    }
    if design.pin_cells[ep.0 as usize].is_none()
        && design.pin_dirs[ep.0 as usize] == PinDir::Output
    {
        let anchors = sdc.declared_output_clock_rows(cx.port_name(ep));
        let mut rows: Vec<usize> = anchors[usize::from(late)]
            .iter()
            .map(|&(r, _)| r)
            .collect();
        rows.sort_unstable();
        rows.dedup();
        return match rows.as_slice() {
            [row] => (Some(sdc.clocks[*row].name.clone()), None),
            [row, ..] => (
                Some(sdc.clocks[*row].name.clone()),
                Some("multi-anchor output port; first anchor named".to_string()),
            ),
            [] => (None, None),
        };
    }
    (
        None,
        Some("internal path endpoint (delay check)".to_string()),
    )
}

#[allow(clippy::too_many_arguments)]
fn record_endpoint(
    cx: &Context,
    levelized: &LevelizedGraph,
    state: &[PinTimingState],
    entries: &mut EndpointEntries,
    skipped: &mut SkipReport,
    kind: EndpointKind,
    pin: PinId,
    cands: EndpointPolarities,
    worst: EndpointPolarities,
) {
    // An endpoint emits when either corner produced a check — a corner with
    // no anchor reports `null` fields rather than dropping the row
    // (measured `t2_clkcor2`). `unreached` means no candidates at all.
    // `cands` carries the reported row's candidates; `worst` folds every
    // check (they differ only on a multi-anchor output port).
    match (
        pick_worst_polarity(&cands.max),
        pick_worst_polarity(&cands.min),
    ) {
        (None, None) => {
            skipped.unreached_endpoints += 1;
            let (reason, related) = endpoint_skip_reason(cx, levelized, state, kind, pin);
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(pin),
                kind,
                reason,
                related,
            });
        }
        (max, min) => entries.push((
            pin,
            endpoint_report(
                cx.pin_name(pin),
                max.as_ref(),
                min.as_ref(),
                pick_worst_polarity(&worst.max).map(|w| w.slack),
                pick_worst_polarity(&worst.min).map(|w| w.slack),
                cx.sdc,
            ),
            cands,
        )),
    }
}

/// CRPR credit for one required-time term: the early/late spread at the shared
/// clock-net driver, granted only when `tag_mask` is a single non-sentinel
/// launch tag whose `(clock net, clock edge)` equals `(capture_net, trans)`.
/// A contested or sentinel-tagged extreme is credited nothing — the same
/// conservative answer the old all-source cone consensus gave.
fn crpr_credit(
    design: &DesignDb,
    clock_state: Option<&[PinTimingState]>,
    tags: &[(NetId, usize)],
    tag_mask: u8,
    capture_net: NetId,
    trans: usize,
) -> f32 {
    if tag_mask.count_ones() != 1 || tag_mask & 1 != 0 {
        return 0.0;
    }
    let Some(&(net, edge)) = tags.get(tag_mask.trailing_zeros() as usize) else {
        return 0.0;
    };
    if net != capture_net || edge != trans {
        return 0.0;
    }
    let (Some(clock_state), Some(driver)) = (clock_state, design.net_driver(net)) else {
        return 0.0;
    };
    let ds = clock_state[driver.0 as usize];
    if ds.reached(trans) {
        (ds.arrival_max[trans] - ds.arrival_min[trans]).max(0.0)
    } else {
        0.0
    }
}

/// `(pin, report, polarities)` per reached endpoint; `assemble_sta_report`
/// sorts by pin name and reduces to the report.
type EndpointEntries = Vec<(PinId, EndpointReport, EndpointPolarities)>;

/// Endpoint candidates the `min_pulse_width` arcs produce: one row per
/// constraint table present on each arc (OpenSTA emits no row for a missing
/// table — `dlxtn_1` carries only `fall_constraint` and reports only `(low)`).
fn pulse_row_count(graph: &TimingGraph, lib: &LibDb) -> usize {
    graph
        .pulse_width_checks
        .iter()
        .map(|c| {
            let arc = &lib.arcs[c.lib_arc as usize];
            arc.rise_constraint.is_some() as usize
                + arc.fall_constraint.is_some() as usize
        })
        .sum()
}

/// Evaluate `min_pulse_width` arcs the way `report_pulse_width_checks`
/// reports them (measured on `sta_edge/min_pulse_width`):
///
/// - `rise_constraint` bounds the high pulse (rise -> next fall),
///   `fall_constraint` the low pulse (fall -> next rise).
/// - `actual = min(early_pair, late_pair)` where each pair is
///   `arrival_<corner>[close] - arrival_<corner>[open]` of the *propagated*
///   clock state (carried under the ideal clock too), wrapped one period
///   when `<= 0` — the first-occurrence arrivals reorder behind inverting
///   clock cells.
/// - `required` is the raw constraint-table value at the check pin's own
///   `slew_max` of the opening transition — no `-cell_check` derate and no
///   clock uncertainty (both measured to not apply).
/// - `slack = actual - required` (negative = violated).
///
/// `state` supplies the slews (the clock pin's seeded or propagated check
/// slew, `set_clock_transition` under the ideal clock); `clock_state`
/// supplies the arrival pairs. Pulse checks have no launch-source side, so
/// exception partitioning calls this once on the merged state.
fn eval_pulse_width_checks(
    cx: &Context,
    graph: &TimingGraph,
    clock_state: Option<&[PinTimingState]>,
    clock_domain: &[u8],
    state: &[PinTimingState],
    skipped: &mut SkipReport,
    out: &mut Vec<PulseWidthCheckReport>,
) {
    let sdc = cx.sdc;
    for check in &graph.pulse_width_checks {
        let pin = check.pin;
        let arc = &cx.lib.arcs[check.lib_arc as usize];
        let c = clock_state.map(|s| s[pin.0 as usize]);
        // The wrap period is the check pin's own domain's.
        let period = clock_domain
            .get(pin.0 as usize)
            .filter(|&&d| d != u8::MAX)
            .map_or_else(|| sdc.period_ns(), |&d| sdc.clocks[d as usize].period_ns);
        for (edge, open, close, table) in [
            (PulseEdge::High, RISE, FALL, arc.rise_constraint.as_ref()),
            (PulseEdge::Low, FALL, RISE, arc.fall_constraint.as_ref()),
        ] {
            let Some(table) = table else {
                continue;
            };
            let reached = c.is_some_and(|s| s.reached(open) && s.reached(close));
            if !reached {
                skipped.unreached_endpoints += 1;
                // `pin` stays a bare pin name like every other skipped
                // endpoint; the pulse edge goes in `related`.
                skipped.skipped_endpoints.push(SkippedEndpoint {
                    pin: cx.pin_name(pin),
                    kind: EndpointKind::MinPulseWidth,
                    reason: SkipReason::NoClock,
                    related: Some(edge_label(edge).to_string()),
                });
                continue;
            }
            let c = c.unwrap();
            let width = |arr: &[f32; 2]| {
                let mut w = arr[close] - arr[open];
                if w <= 0.0 {
                    w += period;
                }
                w
            };
            let actual = width(&c.arrival_min).min(width(&c.arrival_max));
            let slew = state[pin.0 as usize].slew_max[open];
            let required = eval_nldm_constraint(table, slew, slew);
            out.push(PulseWidthCheckReport {
                pin: cx.pin_name(pin),
                edge,
                required_ns: required,
                actual_ns: actual,
                slack_ns: actual - required,
            });
        }
    }
}

fn edge_label(edge: PulseEdge) -> &'static str {
    match edge {
        PulseEdge::High => "high",
        PulseEdge::Low => "low",
    }
}

/// Evaluate `minimum_period` candidates. `actual` is the check pin's
/// clock-domain period (`clock_domain` → `cx.sdc.clocks[d].period_ns`);
/// pins with no domain annotation produce no row and a named
/// `NoClockDomain` skip — never the first SDC clock, and never the
/// `sdc.period_ns()` fallback `eval_pulse_width_checks` uses
/// (measured `sta_edge/min_period`). Needs no arrival state, clock
/// state, events, or slew: only `cx`, `graph`, `clock_domain`.
fn eval_min_period_checks(
    cx: &Context,
    graph: &TimingGraph,
    clock_domain: &[u8],
    skipped: &mut SkipReport,
    out: &mut Vec<MinPeriodCheckReport>,
) {
    let sdc = cx.sdc;
    for chk in &graph.min_period_checks {
        let pin = chk.pin;
        let d = clock_domain.get(pin.0 as usize).copied().unwrap_or(u8::MAX);
        if d == u8::MAX {
            skipped.unreached_endpoints += 1;
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(pin),
                kind: EndpointKind::MinPeriod,
                reason: SkipReason::NoClockDomain,
                related: None,
            });
            continue;
        }
        let actual = sdc.clocks[d as usize].period_ns;
        out.push(MinPeriodCheckReport {
            pin: cx.pin_name(pin),
            actual_ns: actual,
            required_ns: chk.required_ns,
            slack_ns: actual - chk.required_ns,
        });
    }
}

/// Comma-joined names of the clock rows set in a domain mask — the launch
/// side of a `CrossDomain` skip's `related` text.
fn clock_names(sdc: &Sdc, mask: u8) -> String {
    sdc.clocks
        .iter()
        .enumerate()
        .filter(|(d, _)| *d < 8 && mask & (1 << d) != 0)
        .map(|(_, c)| c.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Domain tag → mask bit. Tags are `Sdc::clocks` rows (so at most 8 rows
/// carry a bit — a row ≥ 8 and the `u8::MAX` unreached sentinel both map to
/// 0, the "no domain" mask, which defers at every capture instead of folding).
fn dom_bit(tag: usize) -> u8 {
    if tag < 8 { 1 << tag } else { 0 }
}

/// Launch-domain row for pairing: a port-bearing row pairs as itself; a
/// virtual row maps to the first design row whose period equals the virtual
/// clock's — same-period grids share edge times, so the pair is the
/// coincident-edge pair the same-domain evaluator already computes. A
/// virtual row matching no design grid keeps its own row: foreign to every
/// capture, deferred to mc-xdomain's LCM search.
fn launch_domain(sdc: &Sdc, row: usize) -> usize {
    let Some(clk) = sdc.clocks.get(row) else {
        return row;
    };
    if clk.port.is_some() {
        return row;
    }
    sdc.clocks
        .iter()
        .enumerate()
        .find(|(_, c)| c.port.is_some() && c.period_ns == clk.period_ns)
        .map(|(r, _)| r)
        .unwrap_or(row)
}

/// `lcm(a, b)` of two clock periods via f64 Euclid. The remainder test is
/// relative to the *input* periods (~1e-6 of the smaller one), not to the
/// running residue: `1.4f32` is `1.399999976…` in f64, so an exact-Euclid
/// gcd would sink to the f32 rounding residue (~1.19e-7) and report an
/// absurd LCM (~2.3e7) — the window must accept the f32-scale gcd `0.2`
/// instead. `None` when the residue never drops to f32 resolution within
/// the bound — periods incommensurate at our precision — or when a divisor
/// at or below `tol` would feed `x % y` (only a sub-resolution input period
/// reaches that); both defensive bails, not model cases.
fn grid_lcm(a: f32, b: f32) -> Option<f64> {
    let (mut x, mut y) = (a as f64, b as f64);
    let tol = 1e-6 * (a as f64).min(b as f64);
    for _ in 0..32 {
        if y <= tol {
            return None;
        }
        let r = x % y;
        if r <= tol {
            // `y` divides both periods at f32 resolution: lcm = a / gcd * b.
            return Some(a as f64 / y * b as f64);
        }
        x = y;
        y = r;
    }
    None
}

/// Vertex slew at a pin whose net is cell- or port-driven — used to seed
/// an unclocked register's clk->Q launch at the pin's real slew rather
/// than zero. Walks the driver chain back through cells: a port driver
/// ends the chain with its `set_input_transition` (zero when unset); a
/// cell driver evaluates `driver_response` at each incoming arc input's
/// own recursively computed slew and keeps the worst output slew.
/// `depth` bounds the walk; loops and driverless nets settle at zero.
fn driver_input_slew(
    cx: &Context,
    levelized: &LevelizedGraph,
    design: &DesignDb,
    sdc: &Sdc,
    pin: PinId,
    pol: usize,
    depth: usize,
) -> f32 {
    if depth == 0 {
        return 0.0;
    }
    let (Some(net), Some(drv)) = (
        design.pin_nets[pin.0 as usize],
        design
            .pin_nets[pin.0 as usize]
            .and_then(|n| design.net_driver(n)),
    ) else {
        return 0.0;
    };
    if drv == pin {
        return 0.0;
    }
    if design.pin_cells[drv.0 as usize].is_none() {
        return sdc.input_transition_ns(cx.port_name(drv));
    }
    let mut slew = 0.0f32;
    for &(src_pin, lib_arc) in levelized.incoming_to(drv) {
        let arc = &cx.lib.arcs[lib_arc as usize];
        for &(src_pol, dst_pol) in arc_legs(arc) {
            if dst_pol != pol {
                continue;
            }
            let (Some(delay_table), Some(slew_table)) = delay_tables(arc, dst_pol) else {
                continue;
            };
            let s_in =
                driver_input_slew(cx, levelized, design, sdc, src_pin, src_pol, depth - 1);
            let (_, s_out) = cx.driver_response(net, dst_pol, delay_table, slew_table, s_in);
            slew = slew.max(s_out);
        }
    }
    slew
}

/// Edge-pair search window shared by the pair searches (measured
/// `probe_t2_lcm*`): OpenSTA scans each clock's first ~100 edges for a
/// common period — a coincidence at f32-scale tolerance yields the period
/// LCM, and launch edges `launch0 + m·PL < lcm` then enumerate the full
/// residue pattern. With no coincidence inside the bound it warns
/// `STA-1010` but still pairs, bounding the launch scan to the first `N`
/// capture periods: `N = 100` when the launch clock is the faster one,
/// `1000` when it is the slower. The bound is directional, not symmetric —
/// `probe_t2_lcm.txt` pairs launch 112/capture 97 inside the 200 =
/// 100·2.0 capture window for the faster-launch direction and launch
/// 808/capture 933 inside ~1732 = 1000·1.732 for the slower; the
/// convergence boundary itself is bracketed by `probe_t2_lcm3.txt`
/// (2.0/1.98, LCM 198 — converges silently) and `probe_t2_lcm4.txt`
/// (2.0/1.9801 — warns).
fn pair_window(pl: f64, pc: f64) -> f64 {
    match grid_lcm(pl as f32, pc as f32) {
        Some(lcm) if lcm <= 100.0 * pl.min(pc) => lcm,
        _ => (if pl < pc { 100.0 } else { 1000.0 }) * pc,
    }
}

/// Trip bound on the launch-edge scan: the window is a multiple of the
/// *capture* period, so an extreme `PL << PC` ratio would otherwise
/// iterate orders of magnitude past every measured horizon (~100–1000
/// edges).
const MAX_PAIR_EDGES: usize = 1_000_000;

/// Launch edges `launch0 + m·PL` below the pair-search window (`launch0` is
/// the launch edge's waveform instant). The bound carries f32-scale noise
/// (`grid_lcm` tolerance), so the margin is 1e-6-relative, not edge-exact.
fn launch_window(launch0: f64, pl: f64, window: f64) -> impl Iterator<Item = (usize, f64)> {
    (0usize..)
        .map(move |m| (m, launch0 + m as f64 * pl))
        .take_while(move |&(_, tl)| tl < window * (1.0 - 1e-6))
        .take(MAX_PAIR_EDGES)
}

/// Setup pair (measured `docs/multi-clock.md` §1.2): every launch edge
/// `edge_offset(g) + m·PL` inside the pair-search window pairs with the
/// smallest capture edge `edge_offset(c0) + j·PC` strictly after it; the
/// winner minimises `capture − launch`. Returns `(m·PL, j·PC)` — additive
/// shifts on the recorded arrivals, which are referenced to each parity's
/// first edge. `None` only on a degenerate empty window. Equal gaps keep
/// the first found (smallest launch edge); OpenSTA's tie-break is
/// unmeasured.
fn setup_edge_pair(lclk: &Clock, cclk: &Clock, g: usize, c0: usize) -> Option<(f32, f32)> {
    let (pl, pc) = (lclk.period_ns as f64, cclk.period_ns as f64);
    let window = pair_window(pl, pc);
    let launch0 = lclk.edge_offset(g) as f64;
    let phase_c = cclk.edge_offset(c0) as f64;
    // A capture edge coincident with the launch edge is not strictly after;
    // the tolerance keeps f64 noise at grid points from picking it, and a
    // degenerate sub-eps gap is treated as coincidence either way.
    let eps = 1e-9 * pc.max(pl);
    let mut best: Option<(f64, f64, f64)> = None;
    for (m, tl) in launch_window(launch0, pl, window) {
        let mut j = ((tl - phase_c) / pc).floor().max(-1.0) as i64 + 1;
        j = j.max(0);
        while j > 0 && phase_c + (j - 1) as f64 * pc > tl + eps {
            j -= 1;
        }
        while phase_c + j as f64 * pc <= tl + eps {
            j += 1;
        }
        let gap = phase_c + j as f64 * pc - tl;
        if best.is_none_or(|(g0, _, _)| gap < g0 - 1e-9) {
            best = Some((gap, m as f64 * pl, j as f64 * pc));
        }
    }
    best.map(|(_, lsh, csh)| (lsh as f32, csh as f32))
}

/// Hold pair (§1.2): capture-edge-driven — each capture edge
/// `edge_offset(c0) + j·PC` inside the pair-search window pairs with the
/// smallest launch edge `edge_offset(g) + m·PL` at-or-after it, including
/// the first edge past the boundary (`t2_waverot` `u_fy/D`: capture 1.9 →
/// launch 2.0 on the LCM boundary); the winner minimises
/// `launch − capture`. Measured on `t2_wave` (ckb→cka launch 1.0 /
/// capture 0.3): a non-coincident minimum-gap pair is real, so the rule
/// is gap-minimising, not coincidence — the coincident grids of every
/// pre-waveform scenario still return the same pair (gap 0). `None` only
/// on a degenerate empty window — the search always pairs otherwise.
fn hold_edge_pair(lclk: &Clock, cclk: &Clock, g: usize, c0: usize) -> Option<(f32, f32)> {
    let (pl, pc) = (lclk.period_ns as f64, cclk.period_ns as f64);
    let window = pair_window(pl, pc);
    let launch0 = lclk.edge_offset(g) as f64;
    let phase_c = cclk.edge_offset(c0) as f64;
    let eps = 1e-9 * pc.max(pl);
    let mut best: Option<(f64, f64, f64)> = None;
    let mut j = 0i64;
    loop {
        let tc = phase_c + j as f64 * pc;
        if tc >= window * (1.0 - 1e-6) || j as usize >= MAX_PAIR_EDGES {
            break;
        }
        // Smallest m >= 0 with `launch0 + m·PL >= tc` — fp noise keeps the
        // ceil a step under/at the coincidence, then the walk settles it.
        let mut m = ((tc - launch0 - eps) / pl).ceil().max(0.0) as i64;
        while m > 0 && launch0 + (m - 1) as f64 * pl >= tc - eps {
            m -= 1;
        }
        let tl = launch0 + m as f64 * pl;
        let gap = tl - tc;
        if best.is_none_or(|(g0, _, _)| gap < g0 - 1e-9) {
            best = Some((gap, m as f64 * pl, j as f64 * pc));
        }
        j += 1;
    }
    best.map(|(_, lsh, csh)| (lsh as f32, csh as f32))
}

/// Whole-endpoint cross-domain deferral predicate, shared between
/// `collect_endpoints` and the partitioned skip pass. `Some(launch names,
/// reason)` when any reached arrival extreme cannot be evaluated against
/// `cap_bit` — a single-anchor endpoint defers outright; a multi-anchor
/// output port defers per anchor and skips only when every anchor defers
/// (`t2_clkcor2`):
///   * reached extreme, empty dom mask      -> `UndeclaredLaunch` —
///     an unclocked register's edge-0 clk->Q launch (`t2_u1`): OpenSTA
///     drops the ordinary check while a `-to` delay check still times it
///     (`t2_u2`), so the launch is seeded and the deferral names it
///   * any `(d, g)` grid with no pair in the `pair_window` horizon ->
///     `CrossDomain`, defensive — commensurate grids always pair
///
/// `None` = every tying (domain, parity) pairs — evaluate.
///
/// The min-side pairing rule is `hold_next`-selected: register checks and
/// output ports pair min-gap edges on the check/anchor grid; a gating
/// enable's hold edge *follows* the launch on the opposite-polarity grid, so
/// it uses the strictly-after rule (always pairs).
#[allow(clippy::too_many_arguments)]
fn xdomain_defer(
    s: PinTimingState,
    sdc: &Sdc,
    cap_bit: u8,
    cap_clk: &Clock,
    setup_c0: usize,
    hold_c0: usize,
    hold_next: bool,
) -> Option<(String, SkipReason)> {
    let mut foreign = 0u8;
    let mut undeclared = false;
    for pol in [RISE, FALL] {
        if s.arrival_max[pol] > f32::NEG_INFINITY {
            if s.dom_max[pol] == 0 {
                undeclared = true;
            } else {
                foreign |= s.dom_max[pol] & !cap_bit;
            }
        }
        if s.arrival_min[pol] < f32::INFINITY {
            if s.dom_min[pol] == 0 {
                undeclared = true;
            } else {
                foreign |= s.dom_min[pol] & !cap_bit;
            }
        }
    }
    if foreign == 0 && !undeclared {
        return None;
    }
    let mut names = clock_names(sdc, foreign);
    if undeclared {
        if !names.is_empty() {
            names.push_str(", ");
        }
        names.push_str("<undeclared>");
    }
    if undeclared {
        return Some((names, SkipReason::UndeclaredLaunch));
    }
    // Every foreign (domain, parity) on a reached extreme must pair.
    let pair_ok = |dom: u8, par: u8, c0: usize, min_side: bool| -> bool {
        let par = if par == 0 { 1 } else { par };
        for d in 0..8usize {
            if dom & !cap_bit & (1 << d) == 0 {
                continue;
            }
            let Some(lclk) = sdc.clocks.get(d) else {
                return false;
            };
            for g in 0..2usize {
                if par & (1 << g) == 0 {
                    continue;
                }
                let ok = if min_side && !hold_next {
                    hold_edge_pair(lclk, cap_clk, g, c0).is_some()
                } else {
                    setup_edge_pair(lclk, cap_clk, g, c0).is_some()
                };
                if !ok {
                    return false;
                }
            }
        }
        true
    };
    for pol in [RISE, FALL] {
        if s.arrival_max[pol] > f32::NEG_INFINITY
            && !pair_ok(s.dom_max[pol], s.par_max[pol], setup_c0, false)
        {
            return Some((names.clone(), SkipReason::CrossDomain));
        }
        if s.arrival_min[pol] < f32::INFINITY
            && !pair_ok(s.dom_min[pol], s.par_min[pol], hold_c0, true)
        {
            return Some((names.clone(), SkipReason::CrossDomain));
        }
    }
    None
}

/// Worst inter-clock uncertainty for a `launch-mask -> capture` read: setup
/// subtracts and hold adds the value, so the largest match across the tying
/// launch bits is the worst either way. An empty mask falls back to the
/// capture row's own value.
fn unc_worst(sdc: &Sdc, mask: u8, cap: usize, hold: bool) -> f32 {
    if mask == 0 {
        return sdc.uncertainty_ns(cap, cap, hold);
    }
    let mut worst = 0.0f32;
    for d in 0..8usize {
        if mask & (1 << d) != 0 {
            worst = worst.max(sdc.uncertainty_ns(d, cap, hold));
        }
    }
    worst
}

/// `ep_dly − pin_dly` over the `-from` pins reached in this class on
/// (pol, side): a pin whose own delay arrival is still the sentinel
/// contributes no constrained path and is skipped. `None` when no pin in
/// the set is reached — the caller drops the polarity's candidate rather
/// than report an infinite segment or fall back to the clocked `w.dly`
/// (the pin `-from` already replaced that launch).
fn pin_segment_arrival(
    pins: &HashSet<u32>,
    states: &[PinTimingState],
    ep_dly: f32,
    pol: usize,
    min_side: bool,
) -> Option<(u32, f32)> {
    let mut seg: Option<(u32, f32)> = None;
    for &fp in pins {
        let pin_dly = if min_side {
            states[fp as usize].dly_min[pol]
        } else {
            states[fp as usize].dly_max[pol]
        };
        if !pin_dly.is_finite() {
            continue;
        }
        let v = ep_dly - pin_dly;
        seg = Some(match seg {
            Some((p, a)) if (min_side && a < v) || (!min_side && a > v) => (p, a),
            _ => (fp, v),
        });
    }
    seg
}

#[allow(clippy::too_many_arguments)]
fn collect_endpoints(
    cx: &Context,
    graph: &TimingGraph,
    levelized: &LevelizedGraph,
    clock_state: Option<&[PinTimingState]>,
    state: &[PinTimingState],
    events: &[Vec<ArrivalEvent>],
    clock_parity: Option<&[[u8; 2]]>,
    clock_domain: &[u8],
    crpr_tags: &[(NetId, usize)],
    mut skipped: SkipReport,
) -> Result<(
    EndpointEntries,
    Vec<PulseWidthCheckReport>,
    Vec<MinPeriodCheckReport>,
    SkipReport,
)> {
    let (design, lib, sdc) = (cx.design, cx.lib, cx.sdc);
    skipped.total_endpoints = graph.checks.len()
        + graph.gating_enables.len()
        + design
            .io_pins
            .iter()
            .filter(|&&p| design.pin_dirs[p.0 as usize] == PinDir::Output)
            .count()
        + pulse_row_count(graph, lib)
        + graph.min_period_checks.len();
    skipped.sdc_ignored_options = sdc.ignored_options.clone();
    skipped.sdc_ignored_commands = sdc.ignored_commands.clone();
    skipped.sdc_commands = sdc.commands;
    let mut entries = Vec::new();
    // Clock-edge index parity of a pin's first arrival of `pol` (0 = even edge). Both
    // clock modes carry it: propagated clocks track it through the network, the ideal
    // clock derives it from the parity-only walk. The launch side carries its own
    // parity on each arrival extreme, so inverting launch paths are handled per endpoint.
    // Common-path pessimism removal (CRPR): when launch and capture clocks share a net,
    // the shared prefix is counted late on the launch side and early on the capture side.
    // OpenSTA credits each *path* the early/late spread at the last shared point — the
    // net driver — back to both required times. Only a propagated clock carries that
    // spread; the ideal clock seeds identical arrivals. Which launch won each arrival
    // extreme is recorded in the pin's `crpr_*` tag mask; the credit applies only when
    // the winning launch's clock net and edge match the capture's.
    let edge_parity = |pin: PinId, pol: usize| -> usize {
        clock_parity
            .and_then(|p| p.get(pin.0 as usize).map(|e| e[pol]))
            .filter(|&v| v <= 1)
            // No propagated parity (ideal clock or unreached pin): a fall edge sits on
            // clock edge 1, a rise on edge 0 — the source-port convention.
            .unwrap_or(pol as u8) as usize
    };

    for &(data_id, check) in &graph.checks {
        let data = PinId(data_id);
        let (Some(clk), Some(late_arc), Some(early_arc)) =
            (check.clk, check.late_arc(), check.early_arc())
        else {
            skipped.incomplete_checks += 1;
            let mut missing = Vec::new();
            if check.clk.is_none() {
                missing.push("clock pin");
            }
            if check.late_arc().is_none() {
                missing.push("late arc");
            }
            if check.early_arc().is_none() {
                missing.push("early arc");
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(data),
                kind: EndpointKind::Check,
                reason: SkipReason::IncompleteCheck,
                related: Some(missing.join(", ")),
            });
            continue;
        };
        let (s, clk_state) = (state[data.0 as usize], state[clk.0 as usize]);
        // The check fires on `check.edge`: RISE for `*Rising` cells, FALL for inverting-clock
        // cells (`dfrtn`). The clock pin's seeded arrival already carries the edge's phase.
        let edge = check.edge;
        // The capture domain is the clock row whose port seed reached the
        // clock pin; `u8::MAX` means none did (unreached clock — NoClock).
        let cap = clock_domain[clk.0 as usize];
        // A propagated clock can leave a clock pin unreached; the ideal seed always reaches.
        // A latch check also needs the opening edge (the opposite polarity of the
        // setup check edge): the borrow branch reads its arrival.
        if cap == u8::MAX
            || !clk_state.reached(edge)
            || (check.latch
                && sdc.clocks[cap as usize].propagated
                && !clk_state.reached(1 - edge))
        {
            skipped.unreached_endpoints += 1;
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(data),
                kind: EndpointKind::Check,
                reason: SkipReason::NoClock,
                related: Some(cx.pin_name(clk)),
            });
            continue;
        }
        let cap_clk = &sdc.clocks[cap as usize];
        // The setup capture edge is the first edge of `edge` polarity strictly after the
        // launch edge. `c0` is the clock-edge index parity of the capture pin's first edge
        // of that polarity; each arrival extreme carries the parity of the launch edge
        // that produced it. The first capture edge is used only when it already sits after
        // the launch edge, i.e. when `c0` exceeds the launch parity; otherwise the capture
        // edge is one period later. An extreme with no recorded parity falls back to edge
        // 0, the pre-tracking assumption.
        let c0 = edge_parity(clk, edge);
        // `evs` carries the borrow cone's per-launch events for this pin;
        // empty means the scalar extremes below are the whole story.
        let evs = &events[data.0 as usize];
        // Cross-domain launch/capture pairing (mc-xdomain): every reached
        // extreme's (domain, parity) must pair on the two period grids —
        // min-gap on setup and hold alike. Anything unpairable defers
        // with the domains named — never folds onto the capture lattice.
        // On event-carrying pins the defer runs per event inside the
        // scoring loop instead.
        if evs.is_empty()
            && let Some((launch, reason)) =
                xdomain_defer(s, sdc, dom_bit(cap as usize), cap_clk, c0, c0, false)
        {
            match reason {
                SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
                _ => skipped.cross_domain_endpoints += 1,
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(data),
                kind: EndpointKind::Check,
                reason,
                related: Some(format!("launch {launch} -> capture {}", cap_clk.name)),
            });
            continue;
        }
        // `trans` is the clock transition the credit is evaluated for: the check edge for
        // the closing/setup required times, the opening polarity for a latch's opening
        // edge. `tag_mask` is the launch-tag mask of the data extreme being composed
        // (`crpr_max[pol]` for closing req, `crpr_min[pol]` for hold req): it must
        // resolve to one tag matching both the capture net and the transition.
        let credit_for = |trans: usize, tag_mask: u8| -> f32 {
            if !cap_clk.propagated {
                return 0.0;
            }
            let Some(capture_net) = design.pin_nets[clk.0 as usize] else {
                return 0.0;
            };
            crpr_credit(design, clock_state, crpr_tags, tag_mask, capture_net, trans)
        };
        let (late, early) = (&lib.arcs[late_arc as usize], &lib.arcs[early_arc as usize]);
        // `eval_setup` scores one arrival candidate at every (domain,
        // parity) bit the view's masks name; it is shared verbatim by the
        // scalar extremes and each borrow-cone `ArrivalEvent` — only the
        // reach gates differ.
        let eval_setup = |arrival: f32,
                          par: u8,
                          dom: u8,
                          crpr: u8,
                          late_time: f32|
         -> Option<(f32, f32, f32)> {
            let mut pick: Option<(f32, f32, f32)> = None;
            for d in 0..8usize {
                if dom & (1 << d) == 0 {
                    continue;
                }
                for g in 0..2usize {
                    if par & (1 << g) == 0 {
                        continue;
                    }
                    let (arr, req, slack) = if d == cap as usize {
                        let capture_extra =
                            if cap_clk.edge_offset(c0) <= cap_clk.edge_offset(g) {
                                cap_clk.period_ns
                            } else {
                                0.0
                            };
                        let closing_max = capture_extra + clk_state.arrival_min[edge]
                            - late_time
                            - sdc.uncertainty_ns(d, cap as usize, false)
                            + credit_for(edge, crpr);
                        // OpenSTA latch model: data arriving in the transparent phase borrows time. The required time
                        // is reported at the opening edge and the slack is what remains before the closing edge.
                        // The opening edge is the latest opening-polarity arrival before the
                        // closing edge; edges recur every period, so align by whole periods —
                        // the first arrival alone sits one period early when the closing edge
                        // was shifted (inverting clock, parity-1 launch). Both clock modes read
                        // the same seeded/propagated arrivals here.
                        // The latch's opening edge is the opposite polarity of the setup check
                        // edge (`dlxtn`: setup at rise, opens on fall; `dlxtp`: setup at fall,
                        // opens on rise).
                        let opening_max = if !check.latch {
                            0.0 // only read on the latch branch below
                        } else {
                            let closing = clk_state.arrival_min[edge] + capture_extra;
                            let open_pol = 1 - edge;
                            let periods = ((closing - clk_state.arrival_min[open_pol])
                                / cap_clk.period_ns)
                                .floor()
                                .max(0.0);
                            clk_state.arrival_min[open_pol] + periods * cap_clk.period_ns
                                - sdc.uncertainty_ns(d, cap as usize, false)
                                + credit_for(open_pol, crpr)
                        };
                        let (req, slack) = if !check.latch {
                            (closing_max, closing_max - arrival)
                        } else if arrival <= opening_max {
                            // The data waits for the latch to open; the margin is the time until
                            // the opening edge.
                            (opening_max, opening_max - arrival)
                        } else {
                            // OpenSTA latch model: arrival inside the transparent window borrows
                            // time, so the required time equals the arrival (zero slack) until the
                            // borrow cap — the closing required time of this transition (closing
                            // edge minus uncertainty and the transition's setup constraint).
                            let req = arrival.min(closing_max);
                            (req, req - arrival)
                        };
                        (arrival, req, slack)
                    } else {
                        // Cross-domain candidate: the min-gap edge pair on the
                        // launch/capture grids shifts both sides of the check
                        // (`docs/multi-clock.md` §1.2). A foreign launch never
                        // shares the capture clock net — no CRPR credit.
                        let Some(lclk) = sdc.clocks.get(d) else {
                            continue;
                        };
                        let Some((lsh, csh)) = setup_edge_pair(lclk, cap_clk, g, c0)
                        else {
                            continue;
                        };
                        let arr = arrival + lsh;
                        // A foreign launch still borrows through the latch's
                        // own transparent window (measured `t2_xlat*`): the
                        // same-domain decomposition applies with the paired
                        // closing edge — `opening + min(arr - opening,
                        // pulse - t_setup)` is `min(arr, closing_max)` where
                        // `closing_max` is the closing required time.
                        let closing = clk_state.arrival_min[edge] + csh;
                        let closing_max = closing
                            - late_time
                            - sdc.uncertainty_ns(d, cap as usize, false);
                        let req = if !check.latch {
                            closing_max
                        } else {
                            let open_pol = 1 - edge;
                            let periods = ((closing - clk_state.arrival_min[open_pol])
                                / cap_clk.period_ns)
                                .floor()
                                .max(0.0);
                            let opening_max = clk_state.arrival_min[open_pol]
                                + periods * cap_clk.period_ns
                                - sdc.uncertainty_ns(d, cap as usize, false);
                            if arr <= opening_max {
                                opening_max
                            } else {
                                arr.min(closing_max)
                            }
                        };
                        (arr, req, req - arr)
                    };
                    if pick.is_none_or(|(_, _, sl)| slack < sl) {
                        pick = Some((arr, req, slack));
                    }
                }
            }
            pick
        };
        // `score_view` runs the full setup+hold candidate search for one
        // corner view of one transition, returning the worst setup pick
        // and hold pick. The scalar view reproduces the pre-event loop
        // bit-exact; an event view gates each corner on its own finiteness.
        #[allow(clippy::type_complexity)]
        let score_view = |view: &CornerView,
                          pol: usize|
         -> Option<(
            Option<(f32, f32, f32)>,
            Option<(f32, f32, f32)>,
        )> {
            if !view.has_max && !view.has_min {
                return None;
            }
            let (Some(late_table), Some(early_table)) =
                (constraint_table(late, pol), constraint_table(early, pol))
            else {
                return None;
            };
            // `late_time` pairs the setup constraint with the slew extreme
            // of the arrival it scores — `slew_max` for `arrival_max`,
            // `slew_min` for the latch `arrival_min` re-check — the same
            // pairing the hold side applies to `early_time`.
            let late_time_max =
                eval_nldm_constraint(late_table, view.slew_max, clk_state.slew_max[edge])
                    * sdc.derate(true, DERATE_CHECK, false, check_transition(late));
            let late_time_min =
                eval_nldm_constraint(late_table, view.slew_min, clk_state.slew_min[edge])
                    * sdc.derate(true, DERATE_CHECK, false, check_transition(late));
            // Equal arrivals from different launch-edge parities/domains tie
            // `arrival_max`; each tying (domain, parity) can shift both edges,
            // so evaluate the required time per bit pair and keep the worst
            // slack. The masks are independent unions over the tying launches,
            // so the cross product can name a combination no single launch
            // produced — conservative, and exact on single-bit masks (every
            // committed fixture). Empty masks cannot occur on a reached pin
            // post-`xdomain_defer`; parity 0 and the capture bit are the
            // fallbacks anyway.
            let max_mask = if view.par_max == 0 { 1 } else { view.par_max };
            let max_dom = if view.dom_max == 0 {
                dom_bit(cap as usize)
            } else {
                view.dom_max
            };
            let min_mask = if view.par_min == 0 { 1 } else { view.par_min };
            let min_dom = if view.dom_min == 0 {
                dom_bit(cap as usize)
            } else {
                view.dom_min
            };
            // The setup side of a latch check is not monotone in arrival:
            // a path arriving early inside the transparent window borrows to
            // slack 0, while a later one can fall in the gap before the next
            // open edge and report positive slack — OpenSTA scores every
            // path, so a latch endpoint must be checked at its earliest
            // arrival too, each extreme against the window its own launch
            // parity selects (measured `latch_parasitic`: an `en`-launched
            // arrival ~1.4 ns vs a latch-Q launch ~2.9 ns at `u_lb2/D`).
            let mut max_pick = if view.has_max {
                eval_setup(
                    view.arrival_max,
                    max_mask,
                    max_dom,
                    view.crpr_max,
                    late_time_max,
                )
            } else {
                None
            };
            if check.latch
                && view.has_min
                && let Some(c) = eval_setup(
                    view.arrival_min,
                    min_mask,
                    min_dom,
                    view.crpr_min,
                    late_time_min,
                )
                && max_pick.is_none_or(|(_, _, sl)| c.2 < sl)
            {
                max_pick = Some(c);
            }
            // The hold (early) constraint pairs with the capture clock's
            // early slew; the setup (late) constraint pairs with the slew
            // extreme of the arrival it scores. Under the ideal clock both
            // are the seeded transition and identical.
            let early_time =
                eval_nldm_constraint(early_table, view.slew_min, clk_state.slew_min[edge])
                    * sdc.derate(false, DERATE_CHECK, false, check_transition(early));
            // Same (domain, parity) candidate shape on the early side. The
            // same-domain branch holds the measured formula verbatim — the
            // hold realign on waveform instants, `+P` when the launch
            // parity's edge precedes the capture pin's first check edge
            // (`cap_clk.edge_offset(c0) > cap_clk.edge_offset(g)`); a
            // foreign bit pairs min-gap (`hold_edge_pair`) instead. The
            // `min_mask`/`min_dom` fallback pair is shared with the setup
            // side's latch-min evaluation above.
            let mut min_pick: Option<(f32, f32, f32)> = None;
            if view.has_min {
                for d in 0..8usize {
                    if min_dom & (1 << d) == 0 {
                        continue;
                    }
                    for g in 0..2usize {
                        if min_mask & (1 << g) == 0 {
                            continue;
                        }
                        let (arr, req) = if d == cap as usize {
                            let req = clk_state.arrival_max[edge] + early_time
                                + sdc.uncertainty_ns(d, cap as usize, true)
                                - credit_for(edge, view.crpr_min);
                            (
                                view.arrival_min
                                    + if cap_clk.edge_offset(c0) > cap_clk.edge_offset(g) {
                                        cap_clk.period_ns
                                    } else {
                                        0.0
                                    },
                                req,
                            )
                        } else {
                            let Some(lclk) = sdc.clocks.get(d) else {
                                continue;
                            };
                            let Some((lsh, csh)) = hold_edge_pair(lclk, cap_clk, g, c0)
                            else {
                                continue;
                            };
                            (
                                view.arrival_min + lsh,
                                clk_state.arrival_max[edge] + csh + early_time
                                    + sdc.uncertainty_ns(d, cap as usize, true),
                            )
                        };
                        let slack = arr - req;
                        if min_pick.is_none_or(|(_, _, sl)| slack < sl) {
                            min_pick = Some((arr, req, slack));
                        }
                    }
                }
            }
            Some((max_pick, min_pick))
        };
        let mut cands = EndpointPolarities {
            max: [None; 2],
            min: [None; 2],
        };
        if evs.is_empty() {
            for pol in [RISE, FALL] {
                if !s.reached(pol) {
                    continue;
                }
                let view = CornerView::from_state(&s, pol);
                let scored = score_view(&view, pol);
                let Some((max_pick, min_pick)) = scored else {
                    continue;
                };
                let (arr_max, req_max, slack_max) = max_pick.unwrap();
                let (arr_min, req_min, slack_min) = min_pick.unwrap();
                cands.max[pol] = Some(Worst {
                    arr: arr_max,
                    dly: view.dly_max,
                    req: req_max,
                    slack: slack_max,
                    slew: view.slew_max,
                    class: u16::MAX,
                    from_pin: u32::MAX,
                    dom: cap,
                    ev: 0,
                });
                cands.min[pol] = Some(Worst {
                    arr: arr_min,
                    // Delay checks report the raw delay arrival, without the
                    // launch-parity realignment the hold check applies to `arr`
                    // (measured `delay_min` on `u_lp/D`: `arr = 3.156276`, not
                    // the hold-aligned `8.156276`).
                    dly: view.dly_min,
                    req: req_min,
                    slack: slack_min,
                    slew: view.slew_min,
                    class: u16::MAX,
                    from_pin: u32::MAX,
                    dom: cap,
                    ev: 0,
                });
            }
        } else {
            // Per-launch scoring: each event is one path's arrival state, so
            // the latch borrow clamp sees the launch's own domain/slew
            // instead of the collapsed scalar extreme. `xdomain_defer` runs
            // per event; an endpoint defers only when no event pairs.
            let mut defer: Option<(String, SkipReason)> = None;
            for (idx, e) in evs.iter().enumerate() {
                let mut es = PinTimingState::UNREACHED;
                es.merge(
                    e.pol as usize,
                    e.arrival_max,
                    e.arrival_min,
                    e.dly_max,
                    e.dly_min,
                    e.slew_max,
                    e.slew_min,
                    e.par_max,
                    e.par_min,
                    e.crpr_max,
                    e.crpr_min,
                    e.dom_max,
                    e.dom_min,
                );
                if let Some((launch, reason)) = xdomain_defer(
                    es,
                    sdc,
                    dom_bit(cap as usize),
                    cap_clk,
                    c0,
                    c0,
                    false,
                ) {
                    if defer.is_none() {
                        defer = Some((launch, reason));
                    }
                    continue;
                }
                let view = CornerView::from_event(e);
                let pol = e.pol as usize;
                let scored = score_view(&view, pol);
                let Some((max_pick, min_pick)) = scored else {
                    continue;
                };
                let ev_idx = idx as u32 + 1;
                if let Some((arr, req, slack)) = max_pick {
                    let w = Worst {
                        arr,
                        dly: view.dly_max,
                        req,
                        slack,
                        slew: view.slew_max,
                        class: u16::MAX,
                        from_pin: u32::MAX,
                        dom: cap,
                        ev: ev_idx,
                    };
                    // Slack ties saturate inside the latch borrow window
                    // (req == arr): keep the latest arrival, the scalar
                    // `arrival_max` analogue — measured `u_lc0/D`, where
                    // OpenSTA reports the later of two slack-0 launches.
                    if cands.max[pol].is_none_or(|cur| {
                        slack < cur.slack || (slack == cur.slack && arr > cur.arr)
                    }) {
                        cands.max[pol] = Some(w);
                    }
                }
                if let Some((arr, req, slack)) = min_pick {
                    let w = Worst {
                        arr,
                        dly: view.dly_min,
                        req,
                        slack,
                        slew: view.slew_min,
                        class: u16::MAX,
                        from_pin: u32::MAX,
                        dom: cap,
                        ev: ev_idx,
                    };
                    if cands.min[pol].is_none_or(|cur| {
                        slack < cur.slack || (slack == cur.slack && arr < cur.arr)
                    }) {
                        cands.min[pol] = Some(w);
                    }
                }
            }
            if cands.max.iter().chain(cands.min.iter()).all(Option::is_none)
                && let Some((launch, reason)) = defer
            {
                match reason {
                    SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
                    _ => skipped.cross_domain_endpoints += 1,
                }
                skipped.skipped_endpoints.push(SkippedEndpoint {
                    pin: cx.pin_name(data),
                    kind: EndpointKind::Check,
                    reason,
                    related: Some(format!("launch {launch} -> capture {}", cap_clk.name)),
                });
                continue;
            }
        }
        record_endpoint(
            cx,
            levelized,
            state,
            &mut entries,
            &mut skipped,
            EndpointKind::Check,
            data,
            cands,
            cands,
        );
    }

    // Clock gate: the enable must settle before the propagating clock edge and hold past
    // the opposite edge of the same cycle. AND/NAND gates ("rising" check end-point) pair
    // setup against the clock rise and hold against the preceding fall; OR/NOR ("falling")
    // swap both. `pe` is the clock-edge parity of the setup edge, playing the role `c0`
    // played for the rising case: the setup capture edge is the first setup-polarity edge
    // strictly after the launch edge (a period later unless `pe` exceeds the launch
    // parity), and the min arrival shifts one period under the mirror condition.
    for g in &graph.gating_enables {
        let (enable, clk_pin) = (g.enable, g.clk_pin);
        let (setup_edge, hold_edge) = match g.kind {
            GateKind::Rising => (RISE, FALL),
            GateKind::Falling => (FALL, RISE),
        };
        let pe_s = edge_parity(clk_pin, setup_edge);
        let pe_h = edge_parity(clk_pin, hold_edge);
        let s = state[enable.0 as usize];
        let c = state[clk_pin.0 as usize];
        let cap = clock_domain[clk_pin.0 as usize];
        if cap == u8::MAX
            || (sdc.clocks[cap as usize].propagated
                && (!c.reached(RISE) || !c.reached(FALL)))
        {
            skipped.unreached_endpoints += 1;
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(enable),
                kind: EndpointKind::ClockGate,
                reason: SkipReason::NoClock,
                related: Some(cx.pin_name(clk_pin)),
            });
            continue;
        }
        let cap_clk = &sdc.clocks[cap as usize];
        // Same rule as the register checks: an enable launched on a domain
        // other than the gate clock's must pair on both grids. The gate's
        // hold edge follows the launch edge (opposite-polarity grid,
        // strictly-after), so the min side always pairs — only an
        // undeclared launch or a non-converging LCM defers.
        if let Some((launch, reason)) =
            xdomain_defer(s, sdc, dom_bit(cap as usize), cap_clk, pe_s, pe_h, true)
        {
            match reason {
                SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
                _ => skipped.cross_domain_endpoints += 1,
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(enable),
                kind: EndpointKind::ClockGate,
                reason,
                related: Some(format!(
                    "launch {launch} -> capture {}",
                    sdc.clocks[cap as usize].name
                )),
            });
            continue;
        }
        let mut cands = EndpointPolarities {
            max: [None; 2],
            min: [None; 2],
        };
        for pol in [RISE, FALL] {
            if !s.reached(pol) {
                continue;
            }
            // Tying launch (domain, parity) bits can shift the setup capture edge
            // and the hold arrival; evaluate each pair and keep the worst.
            // Both clock modes read the clock pin's seeded/propagated arrivals:
            // under the ideal clock the parity walk has already placed each
            // transition on its clock-edge parity, so `pe_s`/`pe_h` are the
            // real parities.
            let par_bits = |mask: u8| if mask == 0 { 1 } else { mask & 0b11 };
            let max_dom = if s.dom_max[pol] == 0 {
                dom_bit(cap as usize)
            } else {
                s.dom_max[pol]
            };
            let mut max_pick: Option<(f32, f32, f32)> = None;
            for d in 0..8usize {
                if max_dom & (1 << d) == 0 {
                    continue;
                }
                for g in 0..2usize {
                    if par_bits(s.par_max[pol]) & (1 << g) == 0 {
                        continue;
                    }
                    let (arr, req) = if d == cap as usize {
                        (
                            s.arrival_max[pol],
                            c.arrival_min[setup_edge]
                                + if cap_clk.edge_offset(pe_s) <= cap_clk.edge_offset(g) {
                                    cap_clk.period_ns
                                } else {
                                    0.0
                                }
                                - sdc.uncertainty_ns(d, cap as usize, false),
                        )
                    } else {
                        let Some(lclk) = sdc.clocks.get(d) else {
                            continue;
                        };
                        let Some((lsh, csh)) = setup_edge_pair(lclk, cap_clk, g, pe_s)
                        else {
                            continue;
                        };
                        (
                            s.arrival_max[pol] + lsh,
                            c.arrival_min[setup_edge] + csh
                                - sdc.uncertainty_ns(d, cap as usize, false),
                        )
                    };
                    let slack = req - arr;
                    if max_pick.is_none_or(|(_, _, sl)| slack < sl) {
                        max_pick = Some((arr, req, slack));
                    }
                }
            }
            let (arr_max, req_max, slack_max) = max_pick.unwrap();
            let min_dom = if s.dom_min[pol] == 0 {
                dom_bit(cap as usize)
            } else {
                s.dom_min[pol]
            };
            let mut min_pick: Option<(f32, f32, f32)> = None;
            for d in 0..8usize {
                if min_dom & (1 << d) == 0 {
                    continue;
                }
                for g in 0..2usize {
                    if par_bits(s.par_min[pol]) & (1 << g) == 0 {
                        continue;
                    }
                    let (arr, req) = if d == cap as usize {
                        (
                            s.arrival_min[pol]
                                + if cap_clk.edge_offset(g) < cap_clk.edge_offset(pe_s) {
                                    cap_clk.period_ns
                                } else {
                                    0.0
                                },
                            c.arrival_max[hold_edge]
                                + sdc.uncertainty_ns(d, cap as usize, true),
                        )
                    } else {
                        let Some(lclk) = sdc.clocks.get(d) else {
                            continue;
                        };
                        let Some((lsh, csh)) = setup_edge_pair(lclk, cap_clk, g, pe_h)
                        else {
                            continue;
                        };
                        (
                            s.arrival_min[pol] + lsh,
                            c.arrival_max[hold_edge] + csh
                                + sdc.uncertainty_ns(d, cap as usize, true),
                        )
                    };
                    let slack = arr - req;
                    if min_pick.is_none_or(|(_, _, sl)| slack < sl) {
                        min_pick = Some((arr, req, slack));
                    }
                }
            }
            let (arr_min, req_min, slack_min) = min_pick.unwrap();
            cands.max[pol] = Some(Worst {
                arr: arr_max,
                dly: s.dly_max[pol],
                req: req_max,
                slack: slack_max,
                slew: s.slew_max[pol],
                class: u16::MAX,
                from_pin: u32::MAX,
                dom: cap,
                ev: 0,
            });
            cands.min[pol] = Some(Worst {
                arr: arr_min,
                dly: s.dly_min[pol],
                req: req_min,
                slack: slack_min,
                slew: s.slew_min[pol],
                class: u16::MAX,
                from_pin: u32::MAX,
                dom: cap,
                ev: 0,
            });
        }
        record_endpoint(
            cx,
            levelized,
            state,
            &mut entries,
            &mut skipped,
            EndpointKind::ClockGate,
            enable,
            cands,
            cands,
        );
    }

    for &pin in &design.io_pins {
        let p = pin.0 as usize;
        if design.pin_dirs[p] != PinDir::Output {
            continue;
        }
        let s = state[p];
        let port = cx.port_name(pin);
        // Each surviving anchored `set_output_delay` entry is a check of its
        // own on the anchor row's grid — possibly a virtual clock, whose
        // period/latency still anchor it (measured `t2_clkcor2`: two `-max`
        // entries under different `-clock`s report the port once per
        // anchor). A port whose rules carry no `-clock` — or no rule at all
        // — is not an endpoint (`t2_noclk`); a corner without an anchored
        // entry keeps no candidate and the endpoint reports `null` there.
        let anchors = sdc.declared_output_clock_rows(port);
        if anchors[0].is_empty() && anchors[1].is_empty() {
            continue;
        }
        let empty_clk = Clock::default();
        // `cands` keeps the *reported* candidate — OpenSTA's endpoint table
        // holds one row per (endpoint, path group) and the last anchor's
        // check is what survives the pin-keyed fold (`t2_clkcor2` `yb`
        // reports the ckb check). `worst` folds the minimum slack across
        // every anchor for the wns/tns/violation aggregates, which span all
        // path groups.
        let mut cands = EndpointPolarities {
            max: [None; 2],
            min: [None; 2],
        };
        let mut worst = EndpointPolarities {
            max: [None; 2],
            min: [None; 2],
        };
        // `xdomain_defer` runs per anchor: a deferred check contributes
        // nothing, and the port defers as a whole only when every anchored
        // check defers — a partially-deferred port emits its surviving
        // checks uncounted.
        let mut deferred: Option<(String, SkipReason)> = None;
        for (corner, corner_anchors) in anchors.iter().enumerate() {
            for &(out_row, delay) in corner_anchors {
                let out_clk = sdc.clocks.get(out_row).unwrap_or(&empty_clk);
                // The pairing domain is the row's `launch_domain`: a virtual
                // row sharing a design grid pairs same-domain, a unique one
                // defers every launch. No clock pin anchors a port check;
                // the anchor grid's edge-0 rise lattice (`c0 = 0`) is the
                // capture phase.
                let cap_tag = launch_domain(sdc, out_row);
                if let Some((launch, reason)) =
                    xdomain_defer(s, sdc, dom_bit(cap_tag), out_clk, 0, 0, false)
                {
                    deferred.get_or_insert_with(|| {
                        (format!("{launch} -> capture {}", out_clk.name), reason)
                    });
                    continue;
                }
                let latency = sdc.clock_row_latency_ns(out_row);
                for pol in [RISE, FALL] {
                    if !s.reached(pol) {
                        continue;
                    }
                    // OpenSTA applies clock uncertainty to output-port required times too (setup
                    // subtracts, hold adds), the same terms the register checks carry. Port delays
                    // are not derated. Foreign launch bits pair on the anchor's rise-edge grid.
                    let (dom, par) = if corner == 1 {
                        (
                            if s.dom_max[pol] == 0 {
                                dom_bit(cap_tag)
                            } else {
                                s.dom_max[pol]
                            },
                            if s.par_max[pol] == 0 {
                                1
                            } else {
                                s.par_max[pol]
                            },
                        )
                    } else {
                        (
                            if s.dom_min[pol] == 0 {
                                dom_bit(cap_tag)
                            } else {
                                s.dom_min[pol]
                            },
                            if s.par_min[pol] == 0 {
                                1
                            } else {
                                s.par_min[pol]
                            },
                        )
                    };
                    let mut pick: Option<(f32, f32, f32)> = None;
                    for d in 0..8usize {
                        if dom & (1 << d) == 0 {
                            continue;
                        }
                        for g in 0..2usize {
                            if par & (1 << g) == 0 {
                                continue;
                            }
                            let (arr, req) = if corner == 1 {
                                if d == cap_tag {
                                    (
                                        s.arrival_max[pol],
                                        latency + out_clk.edge_offset(0) + out_clk.period_ns
                                            - delay
                                            - sdc.uncertainty_ns(d, out_row, false),
                                    )
                                } else {
                                    let Some(lclk) = sdc.clocks.get(d) else {
                                        continue;
                                    };
                                    let Some((lsh, csh)) =
                                        setup_edge_pair(lclk, out_clk, g, 0)
                                    else {
                                        continue;
                                    };
                                    (
                                        s.arrival_max[pol] + lsh,
                                        latency + out_clk.edge_offset(0) + csh
                                            - delay
                                            - sdc.uncertainty_ns(d, out_row, false),
                                    )
                                }
                            } else if d == cap_tag {
                                (
                                    s.arrival_min[pol],
                                    latency + out_clk.edge_offset(0) - delay
                                        + sdc.uncertainty_ns(d, out_row, true),
                                )
                            } else {
                                let Some(lclk) = sdc.clocks.get(d) else {
                                    continue;
                                };
                                let Some((lsh, csh)) = hold_edge_pair(lclk, out_clk, g, 0)
                                else {
                                    continue;
                                };
                                (
                                    s.arrival_min[pol] + lsh,
                                    latency + out_clk.edge_offset(0) + csh
                                        - delay
                                        + sdc.uncertainty_ns(d, out_row, true),
                                )
                            };
                            let slack = if corner == 1 { req - arr } else { arr - req };
                            if pick.is_none_or(|(_, _, sl)| slack < sl) {
                                pick = Some((arr, req, slack));
                            }
                        }
                    }
                    // Reported row: last surviving entry wins. Aggregates:
                    // worst slack across anchored entries — OpenSTA reports
                    // one row per anchor while `worst_slack` spans them
                    // (`t2_clkcor2`'s `yb`: row slack +0.013, wns -0.287).
                    if let Some((arr, req, slack)) = pick {
                        let w = Worst {
                            arr,
                            dly: if corner == 1 {
                                s.dly_max[pol]
                            } else {
                                s.dly_min[pol]
                            },
                            req,
                            slack,
                            slew: if corner == 1 {
                                s.slew_max[pol]
                            } else {
                                s.slew_min[pol]
                            },
                            class: u16::MAX,
                            from_pin: u32::MAX,
                            dom: out_row as u8,
                            ev: 0,
                        };
                        let (slot, wslot) = if corner == 1 {
                            (&mut cands.max[pol], &mut worst.max[pol])
                        } else {
                            (&mut cands.min[pol], &mut worst.min[pol])
                        };
                        *slot = Some(w);
                        if wslot.is_none_or(|v: Worst| slack < v.slack) {
                            *wslot = Some(w);
                        }
                    }
                }
            }
        }
        if cands.max.iter().all(Option::is_none)
            && cands.min.iter().all(Option::is_none)
            && let Some((deferred, reason)) = deferred
        {
            match reason {
                SkipReason::UndeclaredLaunch => skipped.undeclared_endpoints += 1,
                _ => skipped.cross_domain_endpoints += 1,
            }
            skipped.skipped_endpoints.push(SkippedEndpoint {
                pin: cx.pin_name(pin),
                kind: EndpointKind::OutputPort,
                reason,
                related: Some(format!("launch {deferred}")),
            });
            continue;
        }
        record_endpoint(
            cx,
            levelized,
            state,
            &mut entries,
            &mut skipped,
            EndpointKind::OutputPort,
            pin,
            cands,
            worst,
        );
    }

    let mut pulse_rows = Vec::new();
    {
        let _pulse = crate::timing::phase("sta.eval.endpoints.pulse");
        eval_pulse_width_checks(
            cx,
            graph,
            clock_state,
            clock_domain,
            state,
            &mut skipped,
            &mut pulse_rows,
        );
    }
    let mut min_period_rows = Vec::new();
    {
        let _min_period = crate::timing::phase("sta.eval.endpoints.min_period");
        eval_min_period_checks(cx, graph, clock_domain, &mut skipped, &mut min_period_rows);
    }

    Ok((entries, pulse_rows, min_period_rows, skipped))
}

/// `max`/`min` are the *reported* corner candidates (the row OpenSTA's
/// endpoint table shows); `worst_*` carries the corner's minimum slack
/// across all checks for the wns/tns/violation aggregates — identical to
/// the reported slacks on every single-anchor endpoint.
fn endpoint_report(
    pin: String,
    max: Option<&Worst>,
    min: Option<&Worst>,
    worst_max: Option<f32>,
    worst_min: Option<f32>,
    sdc: &Sdc,
) -> EndpointReport {
    // The endpoint lands in the domain of its *reported* check — the
    // max side's candidate when one exists, else the min side's.
    let domain_row = max
        .or(min)
        .and_then(|w| (w.dom != u8::MAX).then_some(w.dom as usize));
    let domain_period_ns = domain_row
        .and_then(|r| sdc.clocks.get(r))
        .map(|c| c.period_ns);
    EndpointReport {
        pin,
        max_arr_ns: max.map(|w| w.arr),
        max_req_ns: max.map(|w| w.req),
        max_slack_ns: max.map(|w| w.slack),
        max_slew_ns: max.map(|w| w.slew),
        min_arr_ns: min.map(|w| w.arr),
        min_req_ns: min.map(|w| w.req),
        min_slack_ns: min.map(|w| w.slack),
        min_slew_ns: min.map(|w| w.slew),
        worst_max_slack_ns: worst_max,
        worst_min_slack_ns: worst_min,
        domain_row,
        domain_period_ns,
    }
}

/// Merges a setup-corner and a hold-corner [`StaReport`] into one worst-case
/// report: `max_*` fields and setup violations come from `setup`, `min_*`
/// fields and hold violations from `hold`. Endpoint sets must match —
/// different Liberty coverage would silently drop checks.
pub fn merge_corner_reports(setup: StaReport, hold: StaReport) -> Result<StaReport> {
    let setup_pins: HashSet<&str> = setup.endpoints.iter().map(|e| e.pin.as_str()).collect();
    let hold_pins: HashSet<&str> = hold.endpoints.iter().map(|e| e.pin.as_str()).collect();
    if setup_pins != hold_pins {
        let only_setup: Vec<_> = setup_pins.difference(&hold_pins).collect();
        let only_hold: Vec<_> = hold_pins.difference(&setup_pins).collect();
        bail!(
            "corner libraries produced different endpoint sets: {} only in setup, {} only in hold",
            only_setup.len(),
            only_hold.len()
        );
    }
    let hold_by_pin: HashMap<&str, &EndpointReport> =
        hold.endpoints.iter().map(|e| (e.pin.as_str(), e)).collect();
    let endpoints: Vec<EndpointReport> = setup
        .endpoints
        .iter()
        .map(|e| {
            let h = hold_by_pin[e.pin.as_str()];
            // The merged max side *is* setup's reported check and keeps its
            // anchor; a min-only endpoint reports hold's check, falling back
            // to setup's row when hold's check carries no anchor either.
            let (domain_row, domain_period_ns) = if e.max_slack_ns.is_some() {
                (e.domain_row, e.domain_period_ns)
            } else {
                h.domain_row.map_or((e.domain_row, e.domain_period_ns), |r| {
                    (Some(r), h.domain_period_ns)
                })
            };
            EndpointReport {
                pin: e.pin.clone(),
                max_arr_ns: e.max_arr_ns,
                max_req_ns: e.max_req_ns,
                max_slack_ns: e.max_slack_ns,
                max_slew_ns: e.max_slew_ns,
                min_arr_ns: h.min_arr_ns,
                min_req_ns: h.min_req_ns,
                min_slack_ns: h.min_slack_ns,
                min_slew_ns: h.min_slew_ns,
                worst_max_slack_ns: e.worst_max_slack_ns,
                worst_min_slack_ns: h.worst_min_slack_ns,
                domain_row,
                domain_period_ns,
            }
        })
        .collect();
    let wns = |f: fn(&EndpointReport) -> Option<f32>| {
        endpoints.iter().filter_map(f).fold(f32::INFINITY, f32::min)
    };
    let tns = |f: fn(&EndpointReport) -> Option<f32>| {
        endpoints
            .iter()
            .filter_map(f)
            .map(|s| s.min(0.0))
            .sum::<f32>()
    };
    // `setup.domains` emits every `sdc.clocks` row in SDC order with the
    // unattributed row last, so its `clock` column is the same name list
    // `assemble_sta_report` built — the merge needs no `Sdc`.
    let clock_names: Vec<String> = setup
        .domains
        .iter()
        .filter_map(|d| d.clock.clone())
        .collect();
    let (domains, slack_histogram) = summarize_domains(&endpoints, &clock_names);
    Ok(StaReport {
        wns_max_ns: wns(|e| e.worst_max_slack_ns),
        tns_max_ns: tns(|e| e.worst_max_slack_ns),
        wns_min_ns: wns(|e| e.worst_min_slack_ns),
        tns_min_ns: tns(|e| e.worst_min_slack_ns),
        setup_violations: endpoints
            .iter()
            .filter(|e| e.worst_max_slack_ns.is_some_and(|s| s < 0.0))
            .count() as u32,
        hold_violations: endpoints
            .iter()
            .filter(|e| e.worst_min_slack_ns.is_some_and(|s| s < 0.0))
            .count() as u32,
        endpoints,
        pulse_width_checks: merge_pulse_rows(
            setup.pulse_width_checks,
            hold.pulse_width_checks,
        )?,
        min_period_checks: merge_min_period_rows(
            setup.min_period_checks,
            hold.min_period_checks,
        )?,
        domains,
        slack_histogram,
        // Each corner run traces both sides of its own state; the merged
        // report keeps setup's `max` paths and hold's `min` paths, matching
        // the slack fields' source rule.
        critical_paths: setup
            .critical_paths
            .into_iter()
            .filter(|p| p.corner == PathCorner::Max)
            .chain(
                hold.critical_paths
                    .into_iter()
                    .filter(|p| p.corner == PathCorner::Min),
            )
            .collect(),
        skipped: merge_skip_reports(setup.skipped, hold.skipped),
    })
}

/// Merge the two corners' `min_pulse_width` rows on `(pin, edge)`: the
/// merged row keeps the corner with the smaller slack, its required/actual
/// pair and edge. Row sets must match like the endpoint sets do.
fn merge_pulse_rows(
    a: Vec<PulseWidthCheckReport>,
    b: Vec<PulseWidthCheckReport>,
) -> Result<Vec<PulseWidthCheckReport>> {
    let key = |r: &PulseWidthCheckReport| (r.pin.clone(), r.edge);
    let a_keys: HashSet<_> = a.iter().map(key).collect();
    let b_keys: HashSet<_> = b.iter().map(key).collect();
    if a_keys != b_keys {
        bail!(
            "corner libraries produced different pulse-width check sets: {} vs {} rows",
            a.len(),
            b.len()
        );
    }
    let b_by_key: HashMap<_, _> = b.iter().map(|r| (key(r), r)).collect();
    Ok(a
        .into_iter()
        .map(|r| {
            let h = b_by_key[&key(&r)];
            if h.slack_ns < r.slack_ns { h.clone() } else { r }
        })
        .collect())
}

/// Merge the two corners' `minimum_period` rows on `pin` alone (no edge or
/// transition dimension): the merged row keeps the corner with the smaller
/// slack. Row sets must match like the endpoint sets do.
fn merge_min_period_rows(
    a: Vec<MinPeriodCheckReport>,
    b: Vec<MinPeriodCheckReport>,
) -> Result<Vec<MinPeriodCheckReport>> {
    let a_keys: HashSet<&str> = a.iter().map(|r| r.pin.as_str()).collect();
    let b_keys: HashSet<&str> = b.iter().map(|r| r.pin.as_str()).collect();
    if a_keys != b_keys {
        bail!(
            "corner libraries produced different min-period check sets: {} vs {} rows",
            a.len(),
            b.len()
        );
    }
    let b_by_pin: HashMap<&str, &MinPeriodCheckReport> =
        b.iter().map(|r| (r.pin.as_str(), r)).collect();
    Ok(a
        .into_iter()
        .map(|r| {
            let h = b_by_pin[r.pin.as_str()];
            if h.slack_ns < r.slack_ns { h.clone() } else { r }
        })
        .collect())
}

/// Element-wise max of two [`SkipReport`]s: either corner may skip an input
/// the other models, so the merged report keeps the larger count per category.
fn merge_skip_reports(a: SkipReport, b: SkipReport) -> SkipReport {
    fn merge_map(
        a: BTreeMap<String, usize>,
        b: BTreeMap<String, usize>,
    ) -> BTreeMap<String, usize> {
        let mut out = a;
        for (k, v) in b {
            out.entry(k).and_modify(|e| *e = (*e).max(v)).or_insert(v);
        }
        out
    }
    let mut skipped_endpoints = a.skipped_endpoints;
    for e in b.skipped_endpoints {
        if !skipped_endpoints.iter().any(|x| {
            x.pin == e.pin && x.kind == e.kind && x.reason == e.reason && x.related == e.related
        }) {
            skipped_endpoints.push(e);
        }
    }
    SkipReport {
        unmapped_cells: a.unmapped_cells.max(b.unmapped_cells),
        unmodelled_latch_cells: a.unmodelled_latch_cells.max(b.unmodelled_latch_cells),
        unsupported_arcs: merge_map(a.unsupported_arcs, b.unsupported_arcs),
        recognized_check_arcs: merge_map(a.recognized_check_arcs, b.recognized_check_arcs),
        latch_arcs_dropped: merge_map(a.latch_arcs_dropped, b.latch_arcs_dropped),
        min_period_unsupported: merge_map(a.min_period_unsupported, b.min_period_unsupported),
        unresolved_arcs: a.unresolved_arcs.max(b.unresolved_arcs),
        incomplete_checks: a.incomplete_checks.max(b.incomplete_checks),
        unreached_endpoints: a.unreached_endpoints.max(b.unreached_endpoints),
        cross_domain_endpoints: a.cross_domain_endpoints.max(b.cross_domain_endpoints),
        undeclared_endpoints: a.undeclared_endpoints.max(b.undeclared_endpoints),
        skipped_endpoints,
        cell_driven_clock_nets: a.cell_driven_clock_nets.max(b.cell_driven_clock_nets),
        unresolved_driving_cells: a.unresolved_driving_cells.max(b.unresolved_driving_cells),
        total_arcs: a.total_arcs.max(b.total_arcs),
        total_endpoints: a.total_endpoints.max(b.total_endpoints),
        sdc_ignored_options: merge_map(a.sdc_ignored_options, b.sdc_ignored_options),
        sdc_ignored_commands: merge_map(a.sdc_ignored_commands, b.sdc_ignored_commands),
        sdc_commands: a.sdc_commands.max(b.sdc_commands),
        false_path_endpoints: a.false_path_endpoints.max(b.false_path_endpoints),
        unsupported_multicycle_endpoints: a
            .unsupported_multicycle_endpoints
            .max(b.unsupported_multicycle_endpoints),
        unsupported_path_delay_endpoints: a
            .unsupported_path_delay_endpoints
            .max(b.unsupported_path_delay_endpoints),
        unresolved_exception_selectors: a
            .unresolved_exception_selectors
            .max(b.unresolved_exception_selectors),
        unresolved_load_selectors: a
            .unresolved_load_selectors
            .max(b.unresolved_load_selectors),
    }
}

#[cfg(test)]
mod tests;
