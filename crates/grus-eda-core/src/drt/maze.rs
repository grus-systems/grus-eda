//! Sequential maze routing over the guide-bounded track graph: per
//! guided net, pathfinder-style tree extension under a rasterized
//! interval-occupancy model, in `join.nets` (guide-file) order, with
//! rip-up-and-retry on congestion and a named per-pin unrouted report.
//! See `docs/e6-drt.md` §7 for the model, the cost constants, and the
//! claim boundary.

use crate::design_db::{DesignDb, PlacementStatus};
use crate::drc::area::is_drawn;
use crate::drc::geom::expand_via;
use crate::drc::union;
use crate::drc::union::{rect_covered, rect_minus};
use crate::drc::{DrcLayer, LayerShapes, ShapeRect, ShapeSrc};
use crate::drt::access::pin_shapes;
use crate::drt::graph::{
    EscapeRecord, GraphOpts, GuideJoin, HullMask, NetGraph, PinCover, RegionEscape, RouteGraphs,
    ZeroCoverage, build_net_graph, cell_hull_rect, net_graph_bytes, pin_rects,
};
use crate::drt::pool::drt_pool;
use crate::drt::tracks::{Axis, LayerTracks};
use crate::drt::via::ViaTable;
use crate::interner::{LayerId, NetId, PinId};
use crate::tech_db::{LayerDir, RectDbu, TechDb};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap, VecDeque};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use xxhash_rust::xxh3::xxh3_64;

// Recorded cost constants (docs/e6-drt.md §7).
pub const PREF_COST: u32 = 1;
pub const OFF_AXIS_COST: u32 = 2;
pub const VIA_COST: u32 = 4;
pub const OCC_PENALTY: u32 = 8;
pub const HIST_STEP: u32 = 8;
pub const MAX_ITERS: u32 = 8;
/// Soft rip-up iterations granted once, on top of `max_iters`, when
/// the hard iteration still refuses attachable pins whose wall-capable
/// offer nodes named committed `Net` blockers
/// (`drt-neg-attach-stub`, scoped by `drt-attach-blocker-scope`)
/// or whose wave-death postmortem named committed `Net` owners
/// (`drt-neg-wave-blockers`): the failed nets re-queue together with
/// every blocker net so the foreign marks walling their regions get
/// one bounded negotiation window to move. Bounded — at most
/// `ATTACH_EXT_MAX_WINDOWS` windows per run
/// (`drt-neg-wave-residual` Phase B iterated the Phase-A window:
/// each further window keeps negotiating the walls the previous
/// ones moved but could not finish placing, until the failure
/// census stops re-arming).
/// Displacer postures only: under `BothParties` the attach-side
/// blockers already re-queue through `prov` collisions every soft
/// iteration (the wave-death owners get no `prov` edge — the gate
/// is a scope decision there, not a coverage claim), so the extra
/// windows would be redundant on the shipped default.
pub const ATTACH_EXT_SOFT_ITERS: u32 = 3;
/// Extension windows per run — each fire grants
/// `ATTACH_EXT_SOFT_ITERS` soft iterations plus one new hard one,
/// so `iterations ≤ max_iters + MAX_WINDOWS · (SOFT_ITERS + 1)`.
pub const ATTACH_EXT_MAX_WINDOWS: u32 = 4;
/// Per-resource congestion-history price: `edge_cost` adds
/// `step · Σ res_hist[cell]` over an edge's committed cells on every
/// non-blocked candidate in soft `OccMode::Enabled` iterations
/// (`docs/e6-negotiation.md` §2). The K2 sweep pick
/// (`docs/results.md` 2026-11-30) — opt-in via
/// `MazeConfig::res_hist_step` / `--res-hist-step`, not the shipped
/// default.
pub const RES_HIST_STEP: u32 = 4;
/// Shipped default for `MazeConfig::res_hist_step` and
/// `--res-hist-step`: the mechanism stays implemented but off — the
/// picorv32 step-4 leg was infeasible (iteration-2 search >55 min vs
/// 255 s base; `docs/results.md` 2026-11-30), so a default-on step
/// would regress picorv32 routing from feasible to infeasible.
pub const RES_HIST_STEP_DEFAULT: u32 = 0;
/// Stored-value cap per `ResKey` — saturating, never wraps.
pub const RES_HIST_CAP: u32 = 1 << 20;
/// Attach-entry surcharge for a node offering no admissible
/// candidate — last-resort, never unreachable
/// (`docs/e6-negotiation.md` §3.4 wave steering).
pub const ATTACH_BLOCK_PRICE: u32 = 1 << 16;

/// Whether committed foreign-net intervals price/block candidate
/// edges. `Disabled` is the fail-proof knob (`docs/e6-drt.md` §7):
/// foreign-net checks are skipped entirely (a fixed `Obs` blockage is
/// not "occupancy" and keeps blocking) and collision recording is
/// skipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OccMode {
    Enabled,
    Disabled,
}

/// `bad`-set construction rule (`docs/e6-negotiation.md` §2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RipupMode {
    /// Current behavior: failed ∪ both parties of `prov` ∪ `a` of
    /// `prov_pins`. The shipped default — this ticket does not move
    /// default routing.
    BothParties,
    /// §2.4 option 2: failed ∪ committers with ≥1 recorded
    /// `probe_collisions` hit. The foreign party keeps its route.
    Displacer,
    /// `Displacer` iff `res_hist_step > 0`, else `BothParties` —
    /// the res-hist-only posture: step-0 output stays
    /// both-parties-identical, opt-in res-hist gets the displacer
    /// rule.
    ResHistOnly,
}

/// How `extend_once` normalizes the per-round attach surcharge
/// (`docs/e6-negotiation.md` §3.4, `drt-wave-steer-bounded`). Dead
/// config unless `wave_steer == true` — the offer-table gate is
/// unchanged.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SteerSurcharge {
    /// Shipped unbounded semantics: the raw per-node `attach_w`
    /// (`m_r = 0` — no normalization).
    Absolute,
    /// Per-round minimum attach offer subtracted before charging:
    /// uniform offer rounds carry zero surcharge and degenerate to
    /// the unsteered frontier. The shipped steered mode.
    #[default]
    RelativeMin,
}

#[derive(Clone, Copy, Debug)]
pub struct MazeConfig {
    pub occ: OccMode,
    /// Iteration cap; the last iteration runs in hard mode (foreign
    /// hits are blocks, not costs). On `displacer` postures the
    /// blocker rip-up extension can raise the effective cap by
    /// `ATTACH_EXT_MAX_WINDOWS · (ATTACH_EXT_SOFT_ITERS + 1)` when a
    /// hard iteration still refuses pins walled by committed `Net`
    /// routes — via attach-offer blockers (`drt-neg-attach-stub`)
    /// or wave-death blocker owners (`drt-neg-wave-blockers`).
    pub max_iters: u32,
    /// Rayon pool size for the streamed attach pass and the rip-up
    /// search; `0` keeps rayon's default parallelism.
    pub threads: usize,
    /// `ResHist` price per unit of stored per-cell demand
    /// (`docs/e6-negotiation.md` §2); `0` disables the history
    /// read/write entirely — the shipped default
    /// (`RES_HIST_STEP_DEFAULT`); `RES_HIST_STEP` is the opt-in K2
    /// sweep pick.
    pub res_hist_step: u32,
    /// Attach-cost-aware wave steering (`docs/e6-negotiation.md`
    /// §3.4): price each attach node's entry by its cheapest
    /// §3.2 attach offer inside `extend_once`. `true` is the shipped
    /// default — the bounded `RelativeMin` steered mode
    /// (`drt-wave-steer-default`); `false` — reachable via
    /// `--no-wave-steer` or explicit config — reproduces the pre-flip
    /// OFF route byte-identically (`0xb5e6912dae8f0634` gcd /
    /// `0x1fd7693db8b786c4` picorv32).
    pub wave_steer: bool,
    /// Last-resort attach-entry price inside the `wave_steer`
    /// offer table — the value `attach_offer` returns when a node
    /// offers no admissible §3.2 candidate, and the threshold
    /// `extend_once` counts as `steer_blocked`. `ATTACH_BLOCK_PRICE`
    /// is the shipped value; `--attach-block-price` overrides for
    /// sweeps (`docs/results.md` pick).
    pub attach_block_price: u32,
    /// Attach-surcharge normalization inside the `wave_steer` offer
    /// path (`SteerSurcharge`); dead config unless `wave_steer`.
    pub steer_surcharge: SteerSurcharge,
    /// `bad`-set construction rule — see `RipupMode`. Default
    /// `BothParties`: the displacer rule is opt-in until the card's
    /// ship-posture decision lands.
    pub ripup: RipupMode,
}

impl Default for MazeConfig {
    fn default() -> Self {
        Self {
            occ: OccMode::Enabled,
            max_iters: MAX_ITERS,
            threads: 0,
            res_hist_step: RES_HIST_STEP_DEFAULT,
            wave_steer: true,
            attach_block_price: ATTACH_BLOCK_PRICE,
            steer_surcharge: SteerSurcharge::default(),
            ripup: RipupMode::BothParties,
        }
    }
}

impl MazeConfig {
    /// Resolved `RipupMode` displacer rule — `ResHistOnly` keys on
    /// the configured step, not `res_hist.enabled()` (same truth
    /// today, but the resolution stays a pure config function).
    /// Gates the B1 clean-miss tree extension
    /// (`drt-neg-attach-residual`) and the rip-up machinery.
    pub fn displacer(&self) -> bool {
        match self.ripup {
            RipupMode::BothParties => false,
            RipupMode::Displacer => true,
            RipupMode::ResHistOnly => self.res_hist_step > 0,
        }
    }
}

/// One committed wire segment in track coordinates — axis-aligned,
/// `x1 == x2` or `y1 == y2`, and `(x1,y1) <= (x2,y2)` so the order is
/// canonical. Width lives at emit time; occupancy rasterizes `± w/2`
/// itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WireSeg {
    pub layer: LayerId,
    pub x1: i32,
    pub y1: i32,
    pub x2: i32,
    pub y2: i32,
}

/// One placed transition: the default via candidate of pair
/// `lower..lower+1` dropped at `(x, y)` (a shared crossing — the
/// position is a node on both layers by `ViaEdge` construction).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ViaPlace {
    pub lower: LayerId,
    pub x: i32,
    pub y: i32,
}

/// A fully connected net's committed geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct NetRoute {
    pub net: NetId,
    /// Merged per `(layer, line)` intervals, sorted canonically.
    pub wires: Vec<WireSeg>,
    /// Used via edges, sorted `(lower, x, y)`.
    pub vias: Vec<ViaPlace>,
    /// Member pins reached (`net_pins` order).
    pub connected: Vec<PinId>,
    /// Subset of `connected` attached via the projection fallback —
    /// named so the loosening is visible (`docs/e6-drt.md` §7).
    pub projected: Vec<PinId>,
    /// Self-spacing repair rects (`self-spacing.md` Rule B): notch
    /// fills committed by the extraction closure pass, emitted as
    /// `RECT` path records — absolute DBU geometry, rasterized into
    /// occupancy like wires and plates.
    pub fills: Vec<(LayerId, RectDbu)>,
}

/// Why a member pin did not connect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailKind {
    /// No strict or projected attach node (carryover of
    /// `region_escape`/`off_track`).
    Unattachable,
    /// Attachable, but unreachable from the tree this round.
    NoPath,
}

/// Wave-death blocker record (`drt-neg-wave-blockers`):
/// `(layer, kind)` plus the occupying mark's owner net.
/// `kind`: 0=`Obs` 1=`ObsPin` 2=`Net` 3=`Pin` (unchanged).
/// `owner`: `Some(NetId)` for kinds 1–3 — the mark's owning net
/// (`ObsPin`/`Pin` carry their pin's net, `Net` the committed
/// route's); `None` for `Obs` (cell blockage, no net owner).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveBlocker {
    pub layer: u8,
    pub kind: u8,
    pub owner: Option<NetId>,
}

/// Per-`NoPath`-pin wave-death attribution detail
/// (`drt-neg-wave-residual` Phase A): why a failed pin did or
/// did not produce a `blockers` record. `wave_pins[k]`
/// describes the k-th `FailKind::NoPath` entry of `failed` —
/// populated only by the wave-death postmortem, so
/// `wave_pins.len() == 0 || wave_pins.len() == #NoPath(u)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavePinDiag {
    /// The pin this record describes — `g.pin_nodes[pi].0`.
    /// Alignment is by `NoPath`-subsequence order; the field
    /// makes misalignment assertable.
    pub pin: PinId,
    /// `topo.attach[pin]`'s candidate-node count.
    pub attach_nodes: u32,
    /// Of those, nodes `v` with `seen[v]` — inside the tree's
    /// occupancy-blind graph pocket at death. For attributed
    /// pins this counts only the examined prefix (the scan
    /// `break`s on first hit).
    pub attach_seen: u32,
    /// Arcs `(v→to)` whose `edge_cost` was invoked
    /// (`seen[v] && seen[to]`). Prefix-truncated for
    /// attributed pins, complete for unattributed ones.
    pub arcs_eval: u32,
    /// Of `arcs_eval`, arcs `edge_cost` priced `None`.
    pub arcs_blocked: u32,
    /// A qualifying `WaveBlocker` hit was found — this pin
    /// contributed a `blockers` record. Count of `true` equals
    /// `blockers.len()`; probe `paired` holds iff all are true.
    pub attributed: bool,
    /// Attach nodes inside the wave-settled set `R`
    /// (`dstamp == stamp` at death) — `drt-neg-wave-frontier-clean`
    /// Phase A. Expected 0 on every `NoPath` pin: a reached attach
    /// node would have been popped and `member_pin`-matched (or
    /// `in_tree`-absorbed), so nonzero is a member-CSR anomaly.
    /// `u32::MAX`-class sentinel unused — counts are always real.
    pub attach_reached: u32,
    /// Attach nodes inside the unreached pocket `U = seen \ R`.
    /// `attach_reached + attach_unreached` counts the pin's *seen*
    /// attach nodes completely (not the examined prefix) — it can
    /// exceed `attach_seen` on attributed pins.
    pub attach_unreached: u32,
    /// Unreached attach nodes sitting on the pocket boundary
    /// (`pocket_dist == 0`, adjacent to `R`). Expected 0 on
    /// `pocket_clean` pins — their wall sits `wall_hops ≥ 2`
    /// arcs upstream; `> 0` on an unattributed
    /// `arcs_blocked == 0` pin is the redefined `frontier_clean`
    /// class (itself expected ≈0): frontier adjacency is a
    /// `seen→seen` arc the scan must have priced `None`
    /// (`arcs_blocked > 0`).
    pub attach_frontier: u32,
    /// `min(pocket_dist + 1)` over the pin's unreached attach
    /// nodes — arcs from the attach set to the wave frontier `R`.
    /// `u32::MAX` when the pin has no unreached attach node (or the
    /// death was not `Exhausted` — the partition is skipped there).
    pub wall_hops: u32,
    /// `component` id of the `wall_hops` argmin node (`BFS` order,
    /// ties → first in `topo.attach[pi]` order); `u32::MAX` when
    /// `wall_hops` is.
    pub pocket: u32,
}

/// How the final `extend_once` round of a wave death ended
/// (`drt-neg-wave-frontier-clean` Phase A): `Exhausted` is the PQ
/// draining with targets left — every `R→U` boundary arc priced
/// `None`; `BacktrackOverflow` is the parent-chain invariant
/// guard tripping after a `found` — the tree may have grown
/// mid-backtrack, so `R` is a touched set, not a settled
/// frontier, and the partition records stay empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveDeathKind {
    Exhausted,
    BacktrackOverflow,
}

/// Per-pocket wall record (`drt-neg-wave-frontier-clean` Phase A):
/// what actually blocks one unreached `U`-component's boundary —
/// the `R→U` cut the pin-centric postmortem cannot see. One entry
/// per pocket component touched by ≥1 failed pin, in component
/// order; the arc scan is capped (`POCKET_WALL_ARC_CAP`) so
/// owner attribution stays bounded on pathological pockets.
#[derive(Clone, Debug, PartialEq)]
pub struct PocketWall {
    /// `U`-component id (BFS first-touch order over node ids).
    pub component: u32,
    /// Distinct failed pins whose `wall_hops` argmin landed in
    /// this component.
    pub attach_pins: u32,
    /// Boundary nodes of the component (`in_u` nodes adjacent to
    /// `R`) — the scan's source set.
    pub boundary_nodes: u32,
    /// Boundary arcs `edge_cost` priced, in boundary-node then adj
    /// order, up to the first qualifying hit or the arc cap.
    pub arcs_eval: u32,
    /// Of `arcs_eval`, arcs priced `None`. On `Exhausted` deaths
    /// every `R→U` boundary arc priced `None` during the wave, so
    /// `arcs_blocked == arcs_eval` is expected (the scan re-prices
    /// the same direction-independent `eidx` the wave saw).
    pub arcs_blocked: u32,
    /// The per-component arc cap fired — the wall exists but
    /// owner attribution may be incomplete.
    pub truncated: bool,
    /// First `None`-priced boundary arc carrying a qualifying hit
    /// (same predicate as the pin scan: `Obs`, foreign `ObsPin`,
    /// or hard-mode foreign `Net`/`Pin`). `None` when no examined
    /// arc produced a qualifying hit.
    pub wall: Option<WaveBlocker>,
}

/// Net-level wave-death record (`drt-neg-wave-frontier-clean`
/// Phase A) — `Some` iff the wave-death postmortem ran (⇔
/// `!wave_pins.is_empty()`). Carries the final round's live-wave
/// counters plus the death-time `R`/`seen`/`U` partition: the
/// evidence that names *why* the wave stopped despite clean
/// pin-centric frontier arcs. Observational only — no routing
/// decision reads it and `route_digest` does not hash it.
#[derive(Clone, Debug, PartialEq)]
pub struct WaveDeath {
    pub kind: WaveDeathKind,
    // — live-wave counters (copied from the round's `RoundDiag`) —
    /// PQ pops including stale-skipped entries.
    pub pq_pops: u64,
    /// Pops skipped on the `dist + hop < f` staleness check.
    pub stale_pops: u64,
    /// Non-stale pops processed — expected to equal
    /// `reached_nodes` on `Exhausted` deaths.
    pub settled: u64,
    /// `edge_cost` evaluations (memo hit + miss).
    pub cost_calls: u64,
    /// Of `cost_calls`, arcs priced `None`.
    pub cost_blocked: u64,
    /// Of `cost_calls`, arcs priced `Some`.
    pub cost_clean: u64,
    /// `nd < cur` relaxations pushed.
    pub relaxed: u64,
    /// Arcs skipped because the target sits `in_tree`.
    pub skipped_tree: u64,
    /// `tree_nodes.len()` at round start.
    pub seed_nodes: u64,
    /// `pq.len()` when the round ended — `0` on `Exhausted`.
    pub pq_remaining: u32,
    /// `BacktrackOverflow`'s `found` node; `u32::MAX` on
    /// `Exhausted` (no target was ever found).
    pub found_node: u32,
    /// `BacktrackOverflow`'s `found` pin index; `u32::MAX` on
    /// `Exhausted`.
    pub found_pin: u32,
    /// Backtrack iterations executed — `g.nodes.len()` exactly on
    /// `BacktrackOverflow` (the guard tripped), the successful
    /// step count on `Connected`, `0` on `Exhausted`.
    pub backtrack_steps: u32,
    // — death-time partition —
    /// `|R|` — nodes with `dstamp == stamp` at death. Counted on
    /// both kinds (cheap; on `BacktrackOverflow` `R` is the
    /// mid-search touched set, not a settled frontier).
    pub reached_nodes: u32,
    /// `|seen|` — the occupancy-blind graph component.
    pub seen_nodes: u32,
    /// `|U| = |seen \ R|` — the unreached pocket. `Exhausted`
    /// only; `0` on `BacktrackOverflow`.
    pub unreached_seen: u32,
    /// `in_u` nodes adjacent to `R` — the wave's true frontier
    /// width. `Exhausted` only.
    pub boundary_nodes: u32,
    /// Reached nodes outside `seen` — the `reached ⇒ seen`
    /// invariant's violation count (expected 0; nonzero is the
    /// partition-model anomaly `decision.md` C0 names).
    pub reached_unseen: u32,
    /// Per-pocket wall census — `Exhausted` only, component order.
    pub pocket_walls: Vec<PocketWall>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnroutedNet {
    pub net: NetId,
    pub connected: Vec<PinId>,
    /// Final hard-iteration classification in `pin_nodes` order —
    /// `route_db.unrouted` is written once on the last iteration, so
    /// this is the emitted DEF's connectivity truth. The ever-failed
    /// census (every pin that saw no legal paint on any iteration,
    /// including pins that later re-attached) is
    /// `RouteDb::stub_outside_cover`, not this field.
    pub failed: Vec<(PinId, FailKind)>,
    /// Wave-death postmortem — the first blocking mark found on each
    /// failed pin's pocket-reachable attach arcs, where `kind` is
    /// 0=`Obs` 1=`ObsPin` 2=`Net` 3=`Pin` and `owner` names the
    /// occupying mark's net (`drt-neg-wave-blockers`). Empty for
    /// failures that never ran a wave (unattachable / empty region)
    /// or when no blocking mark attributed.
    pub blockers: Vec<WaveBlocker>,
    /// Per-`NoPath`-pin postmortem detail (`WavePinDiag`) — the
    /// unpaired-gap layer `blockers` cannot express: pins whose
    /// attach scan found no seen node, no seen-seen arc, or only
    /// clean-priced arcs carry zero `blockers` records but still
    /// explain *why* (`drt-neg-wave-residual` Phase A). Empty on
    /// every non-wave-death failure path.
    pub wave_pins: Vec<WavePinDiag>,
    /// Net-level wave-death record (`WaveDeath`) — `Some` iff the
    /// wave-death postmortem ran, i.e. iff `wave_pins` is nonempty
    /// (`drt-neg-wave-frontier-clean` Phase A). Carries the final
    /// round's live counters and the `R`/`seen`/`U` partition the
    /// pin-centric scan cannot see. `None` on every
    /// non-wave-death failure path.
    pub wave_death: Option<WaveDeath>,
}

/// One recorded spacing collision between committed routes — a
/// same-line interval pair inside the `w/2 + s` band. `line` is the
/// line's coordinate on the perpendicular axis; `[lo, hi]` is the
/// overlap of the two shape extents along the line (`lo > hi` encodes
/// a gap of `lo - hi` between them).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Collision {
    pub a: NetId,
    pub b: NetId,
    pub layer: LayerId,
    pub line: i32,
    pub lo: i32,
    pub hi: i32,
}

/// A connected component that stayed under its layer's `AREA`
/// bound after the patch pass — the named-residual record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AreaResidual {
    pub net: NetId,
    pub layer: LayerId,
    /// Sub-bound component's bbox.
    pub region: RectDbu,
    pub area_dbu2: i64,
    pub bound_dbu2: i64,
}

/// A same-net sub-spacing pair the closure pass could not repair —
/// every candidate fill was inadmissible and neither prong was a
/// droppable access/stub element (tree-only paint). Recorded, never
/// hidden: Magic's `drc(full)` flags the site.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NotchResidual {
    pub net: NetId,
    pub layer: LayerId,
    pub a: RectDbu,
    pub b: RectDbu,
}

/// An enclosed void under the layer's `MINENCLOSEDAREA` bound that
/// the void-closure pass could not legally fill — the named-residual
/// record for the `*.7` hole rules (`residuals.md` §3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoleResidual {
    pub net: NetId,
    pub layer: LayerId,
    /// Enclosed void's bbox.
    pub region: RectDbu,
    pub area_dbu2: i64,
    pub bound_dbu2: i64,
}

/// The closure pass's named residual records for one routed net —
/// reported, never hidden (`residuals.md` §5).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClosureResiduals {
    /// Same-net sub-spacing notches (`self-spacing.md`).
    pub notches: Vec<NotchResidual>,
    /// Unfillable under-bound enclosed voids (`residuals.md` §3).
    pub holes: Vec<HoleResidual>,
}

/// Per-iteration wave-death census (`drt-neg-wave-frontier-clean`
/// Phase A) — accumulated from each failed attempt's `wave_death`/
/// `wave_pins` records. Evidence only: `route_digest` hashes the
/// same three convergence fields as before and excludes `wave`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaveIterStat {
    /// Failed attempts that ran the wave-death postmortem
    /// (`wave_death.is_some()`).
    pub deaths: u32,
    /// Of `deaths`, `WaveDeathKind::Exhausted` — PQ drained.
    pub exhausted: u32,
    /// Of `deaths`, `WaveDeathKind::BacktrackOverflow` — the
    /// parent-chain guard tripped (expected 0; nonzero is the
    /// "other" mechanism `decision.md` C0 names).
    pub backtrack: u32,
    /// Σ `wave_pins.len()` over the iteration's failed nets —
    /// `NoPath` pins on wave-death nets.
    pub nopath_pins: u32,
    /// Pins with `attach_frontier > 0` — an unreached attach node
    /// on the pocket boundary (`pocket_dist == 0`). Informational:
    /// the pin's pocket touches the wave frontier directly, and the
    /// frontier arc priced `None` during the wave (else the node
    /// would be in `R`). Nonzero is expected on pocket-adjacent
    /// pins; the anomaly class is `frontier_true_pins` below.
    pub attach_frontier_pins: u32,
    /// Pins with `attach_reached > 0` — the wave reached an attach
    /// node yet the pin stayed `NoPath`. Expected 0; nonzero is a
    /// member-CSR/target-check anomaly.
    pub reached_attach_pins: u32,
    /// Pins meeting the `pocket_clean` class condition:
    /// `arcs_eval > 0 && arcs_blocked == 0 && attach_frontier == 0
    /// && wall_hops >= 2 && wall_hops != u32::MAX` — attach set
    /// strictly inside an unreached pocket, wall `wall_hops` arcs
    /// upstream.
    pub pocket_pins: u32,
    /// Pins meeting the redefined `frontier_clean` class
    /// condition: `arcs_eval > 0 && arcs_blocked == 0 &&
    /// attach_frontier > 0` — expected ≈0.
    pub frontier_true_pins: u32,
}

/// One iteration of the `route_nets` rip-up loop — the convergence
/// record behind the census `iter_progress`/`iter_prov` lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IterStat {
    /// Nets queued into the iteration — `bad.len()` at entry;
    /// entry 0 is always `graphs.nets.len()` (every net attempts
    /// once before any rip-up exists).
    pub attempted: u32,
    /// Nets that committed a route this iteration — counts
    /// attempts, not distinct nets (a re-queued net that routes
    /// again counts again). `attempted - routed` is the
    /// iteration's failure count.
    pub routed: u32,
    /// Deduped provisional `Collision`s recorded by this
    /// iteration's committed routes — the re-queue trigger: the
    /// canonical net×net set plus the directed wire→pin set (whose
    /// `a` side alone is re-queued). The scan covers every committed
    /// paint class: tree edges, relaxed-via stubs/plates, attach
    /// stubs and access vias, and closure fills. Always 0 on the
    /// hard (last) iteration, where foreign hits block instead of
    /// reporting, and on every iteration under `OccMode::Disabled`,
    /// where recording is skipped.
    pub prov_collisions: u32,
    /// Wave-death census for this iteration's failed attempts
    /// (`drt-neg-wave-frontier-clean` Phase A) — evidence record,
    /// excluded from `route_digest` like `blockers`.
    pub wave: WaveIterStat,
}

/// Attach-pool census — observational only: counted per
/// `route_one_net` attempt, emitted under `GRUS_DRT_TIMING`, never
/// read by a routing decision and never serialized into `RouteDb`.
/// Answers whether Mechanism B's provisional pool ever forms:
/// `iter_prov`/`route_digest` identity bounds only the commit
/// side, while pool-then-`Reject` leaves no trace without these
/// counters. Counts *events* — a candidate re-pooled on a `Reject`
/// retry counts again — not distinct candidates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AttachStats {
    /// Pooled candidates with `k_foreign > 0`, summed over every
    /// `try_pin_paint` call (gate-open iterations only — foreign
    /// verdicts under `hard`/`Disabled` never reach the pool).
    pub foreign_pooled: u64,
    /// `try_pin_paint` calls whose sorted winner had
    /// `k_foreign > 0` — provisional paints attempted, whether the
    /// paint later `Reject`s or commits.
    pub prov_painted: u64,
    /// Provisional paints consumed by `ClosureResult::Reject`.
    pub prov_rejected: u64,
    /// Provisional attach elements on `NetOutcome::Routed` — these
    /// commit and each must record ≥1 `prov`/`prov_pins` collision
    /// (`iter_prov` moving is the cross-check; `prov_committed > 0`
    /// with flat `iter_prov` is an invariant violation, not noise).
    pub prov_committed: u64,
    /// Σ `attach_w` of each successful `extend_once` round's winning
    /// node — how much attach price the steered wave actually paid
    /// (`wave_steer` on only; 0 otherwise).
    pub steer_paid: u64,
    /// Rounds whose winning node carried `ATTACH_BLOCK_PRICE` —
    /// the wave settled for a no-admissible-candidate attach.
    pub steer_blocked: u64,
    /// Candidates pushed into `cands` across `try_pin_paint`
    /// calls (projected + access arms) — attach-enumeration volume.
    pub cand_evals: u64,
    /// `scan_stub` calls across `try_pin_paint` calls.
    pub stub_scans: u64,
    /// `attach_verdict` calls across `try_pin_paint` calls.
    pub verdict_calls: u64,
}

impl std::ops::AddAssign for AttachStats {
    fn add_assign(&mut self, o: Self) {
        self.foreign_pooled += o.foreign_pooled;
        self.prov_painted += o.prov_painted;
        self.prov_rejected += o.prov_rejected;
        self.prov_committed += o.prov_committed;
        self.steer_paid += o.steer_paid;
        self.steer_blocked += o.steer_blocked;
        self.cand_evals += o.cand_evals;
        self.stub_scans += o.stub_scans;
        self.verdict_calls += o.verdict_calls;
    }
}

/// Per-pin attach census — the per-pin counterpart of
/// `AttachStats`: each member pin's terminal `try_pin_paint`
/// outcome of its LAST `route_one_net` attempt, last attempt
/// wins. `pins` is observational only, never serialized into
/// `RouteDb`; `blockers` is read by the hard-iteration
/// attach-blocker rip-up extension (`drt-neg-attach-stub`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachCensus {
    /// `PinId` → record. A DEF pin belongs to exactly one net
    /// (`db.pin_nets` is single-valued), so `PinId` is a unique
    /// join key for the probe's `(net, pin)` iteration.
    pub pins: BTreeMap<PinId, AttachPinRecord>,
    /// `PinId` → foreign `Net` owners (`NetId.0`) seen on the pin's
    /// `Foreign` attach offers in its last attempt — last attempt
    /// wins like `pins`, scoped to in-tree non-`OFFER_CLEAN` offer
    /// nodes (`drt-attach-blocker-scope`). Read by the hard-iteration
    /// attach-blocker rip-up extension (`drt-neg-attach-stub`): the
    /// committed routes that wall refused pins' attach regions.
    pub blockers: BTreeMap<PinId, BTreeSet<u32>>,
}

/// One pin's attach outcome in its last route attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachPinRecord {
    pub outcome: AttachPinOutcome,
    /// `ClosureResult::Reject` tried-set consumes in that attempt.
    pub consumed_reject: u32,
    /// `AttachVerdict::Immovable` tried-set consumes in that attempt.
    pub consumed_immovable: u32,
    /// The attempt was the hard (last) rip-up iteration.
    pub hard: bool,
    /// `prov_enabled` of that attempt (`!hard && OccMode::Enabled`)
    /// — distinguishes hard-iter gate-off skips from soft-iter
    /// `Disabled` gate-off skips.
    pub prov_enabled: bool,
    /// Rip-up iteration index (1-based) of the last attempt.
    pub iter: u32,
    /// Attach nodes whose offer carried a `Clean` verdict
    /// (`drt-neg-attach-stub` Phase A) — last attempt wins; 0 means
    /// no offer table (steering off / `Disabled` / wave death) or an
    /// empty attach set, disambiguated by `outcome`/`hard`.
    pub offer_clean: u32,
    /// `offer_clean` nodes in `run.in_tree` at extraction.
    pub offer_clean_tree: u32,
    /// `offer_clean` nodes never grown into the tree — the
    /// retryable-ordering population.
    pub offer_clean_miss: u32,
    /// `!offer_clean` nodes partitioned by verdict flags, precedence
    /// foreign > immovable > none: nodes with a `Foreign` verdict,
    /// else `Immovable`-only, else nothing admissible.
    pub offer_foreign: u32,
    pub offer_immovable: u32,
    pub offer_none: u32,
    /// Distinct foreign `Net`/`Pin` owners seen across the pin's
    /// `Foreign` verdicts in the last attempt, scoped to in-tree
    /// non-`OFFER_CLEAN` offer nodes (`drt-attach-blocker-scope`) —
    /// who walls the attach region (`Net` = committed route,
    /// rip-up-movable; `Pin` = fixed premark).
    pub blk_net: u32,
    pub blk_pin: u32,
    /// Outcome-kind trajectory counters — **sum-merged** across the
    /// pin's attempts (the only merge-semantics change vs the
    /// last-wins fields): clean attaches, provisional attaches,
    /// refusals, never-reached-extraction.
    pub n_clean: u32,
    pub n_prov: u32,
    pub n_refused: u32,
    pub n_notatt: u32,
    /// Rip-up iteration of the pin's first `Attached`/`Refused`
    /// outcome — `0` = never reached extraction
    /// (`drt-neg-attach-residual` Phase A). Set once, first-wins;
    /// folds arrive in iteration order.
    pub first_attach_iter: u32,
    /// `NotAttempted(PreAttachFailure)` folds before
    /// `first_attach_iter` was set — wave deaths the pin suffered
    /// while still attach-invisible. `NoAttachWindow` never counts:
    /// that attempt genuinely had no attach candidates.
    pub n_pre_attach_fail: u32,
    /// Rip-up iterations the pin's net attempted — bit `iter - 1`
    /// set on every `fold_attach_census` fold
    /// (`drt-neg-wave-postb1` Phase A). `u64` covers `iter <= 64`;
    /// wider postures trip the wave census's `iterations <= 64`
    /// guard rather than silently truncating.
    pub attempt_iters: u64,
    /// `NotAttempted(PreAttachFailure)` folds' iteration bits —
    /// same layout as `attempt_iters`, set on every such fold
    /// (unlike `n_pre_attach_fail` there is no `first_attach_iter`
    /// guard: the mask records *which* iterations died before
    /// extraction, including ones after a mid-episode attach).
    /// `NoAttachWindow` never sets a bit.
    pub pre_attach_fail_iters: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachPinOutcome {
    /// Last call returned `Some` — the painted element survived to
    /// the attempt's end (or the attempt routed). `provisional`:
    /// the winner's `k_foreign > 0`.
    Attached { kind: AttachElemKind, provisional: bool },
    /// Last call returned `None` — `cands` empty; `kind` splits
    /// Reject-driven exhaustion from candidate-empty.
    Refused(AttachRefusal),
    /// The last attempt never reached extraction — no
    /// `try_pin_paint` call ran for this pin there.
    NotAttempted(AttachAbsent),
}

impl AttachPinOutcome {
    /// Stable crosstab token (`RootCause::name()` precedent).
    pub fn name(&self) -> &'static str {
        match self {
            Self::Attached {
                kind: AttachElemKind::Strict,
                ..
            } => "attached_strict",
            Self::Attached {
                kind: AttachElemKind::Proj,
                provisional: false,
            } => "attached_proj",
            Self::Attached {
                kind: AttachElemKind::Proj,
                provisional: true,
            } => "attached_proj_prov",
            Self::Attached {
                kind: AttachElemKind::Access,
                provisional: false,
            } => "attached_access",
            Self::Attached {
                kind: AttachElemKind::Access,
                provisional: true,
            } => "attached_access_prov",
            Self::Refused(AttachRefusal::RejectExhausted { .. }) => "reject_exhausted",
            Self::Refused(AttachRefusal::Empty { .. }) => "empty",
            Self::NotAttempted(AttachAbsent::NoAttachWindow) => "not_attempted_no_window",
            Self::NotAttempted(AttachAbsent::PreAttachFailure) => "not_attempted_pre_attach",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachElemKind {
    Strict,
    Proj,
    Access,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachRefusal {
    /// Every pooled candidate was painted then consumed by
    /// `ClosureResult::Reject` — derived as `consumed_reject > 0
    /// && consumed_immovable == 0` at the absorbing `None`.
    /// `skips` is the last call's histogram (the never-pooled
    /// remainder).
    RejectExhausted { skips: AttachSkips },
    /// `cands` empty otherwise — at least one immovable consume or
    /// no reject consumes.
    Empty { skips: AttachSkips },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachAbsent {
    /// `topo.attachable[pi]` false — no strict/projection/access
    /// candidate exists (the `project_attach` empty-window case).
    NoAttachWindow,
    /// `attachable`, but the attempt died before extraction
    /// (wave `NoPath`, empty region, seed failure, unconnectable
    /// leftover).
    PreAttachFailure,
}

/// Last-call skip histogram — per-candidate skip reasons counted
/// during the terminal `try_pin_paint` call's enumeration, plus
/// two pin-level absence markers (0 or 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttachSkips {
    /// `tried_proj`/`tried_arc` hit — equals the attempt's total
    /// tried-set size at call time.
    pub tried: u32,
    /// Fresh `AttachVerdict::Immovable` this call (consumes).
    pub immovable: u32,
    /// `AttachVerdict::Foreign` under `!prov_enabled`.
    pub foreign_gate_off: u32,
    /// `mask.seg_allowed` fail (Proj candidates only).
    pub mask_skip: u32,
    /// Proj node fails `x == cx || y == cy`.
    pub nonadjacent: u32,
    /// Attach node / access landing not in `run.in_tree`.
    pub not_in_tree: u32,
    /// Proj `(si, v)` pair: `g.nodes[v].layer != shape layer`.
    pub layer_mismatch: u32,
    /// Access arc: `vias.pairs[av.lower].default` is `None`.
    pub no_arc: u32,
    /// Pin-level: non-strict pin whose `project_attach` window was
    /// empty (`strict.is_empty() && !topo.projected[pi]`).
    pub no_proj_window: u32,
    /// Pin-level: `topo.access[pi]` empty.
    pub no_access: u32,
}

impl AttachSkips {
    /// `(field token, count)` for every field, fixed order —
    /// `"tried"`, `"immovable"`, `"foreign_gate_off"`, `"mask_skip"`,
    /// `"nonadjacent"`, `"not_in_tree"`, `"layer_mismatch"`,
    /// `"no_arc"`, `"no_proj_window"`, `"no_access"`.
    pub fn counts(&self) -> impl Iterator<Item = (&'static str, u32)> {
        [
            ("tried", self.tried),
            ("immovable", self.immovable),
            ("foreign_gate_off", self.foreign_gate_off),
            ("mask_skip", self.mask_skip),
            ("nonadjacent", self.nonadjacent),
            ("not_in_tree", self.not_in_tree),
            ("layer_mismatch", self.layer_mismatch),
            ("no_arc", self.no_arc),
            ("no_proj_window", self.no_proj_window),
            ("no_access", self.no_access),
        ]
        .into_iter()
    }
}

/// Attempt-local per-pin tally — one `route_one_net` call's working
/// copy; `route_prepared` folds it into `AttachCensus` in `bad`
/// order. Fresh per attempt by contract.
pub(crate) type AttachAttemptCensus = BTreeMap<PinId, AttachPinTally>;

#[derive(Clone, Debug, Default)]
pub(crate) struct AttachPinTally {
    /// `ClosureResult::Reject` consumes this attempt.
    pub reject: u32,
    /// `AttachVerdict::Immovable` consumes this attempt.
    pub immovable: u32,
    /// Last `try_pin_paint` call's outcome — `Some` after the eager
    /// `NotAttempted` mark or any paint call.
    pub outcome: Option<AttachPinOutcome>,
    /// Offer-class node counts over `attach_offers` (post-wave,
    /// `in_tree`-split) — see `AttachPinRecord`.
    pub offer_clean: u32,
    pub offer_clean_tree: u32,
    pub offer_clean_miss: u32,
    pub offer_foreign: u32,
    pub offer_immovable: u32,
    pub offer_none: u32,
    /// Distinct foreign `Net`/`Pin` owners across this attempt's
    /// wall-capable `Foreign` verdicts — in-tree, non-`OFFER_CLEAN`
    /// offer nodes only (`drt-attach-blocker-scope`; set sizes at
    /// flush).
    pub blk_net: u32,
    pub blk_pin: u32,
    /// The `blk_net` owners themselves (`NetId.0`) — moved into
    /// `AttachCensus.blockers` at fold; empty when the attempt built
    /// no offer table.
    pub blk_nets: BTreeSet<u32>,
}

/// Fold one attempt's tally map into the run census — outcome and
/// offer/blocker fields are last-attempt-wins; the `n_*` trajectory
/// counters accumulate one per attempt (deterministic: fold order is
/// `bad` order per iteration, iterations sequential).
fn fold_attach_census(
    census: &mut AttachCensus,
    attempt: AttachAttemptCensus,
    hard: bool,
    prov_enabled: bool,
    iter: u32,
) {
    for (pin, mut t) in attempt {
        let outcome = t
            .outcome
            .expect("route_one_net marks every member pin");
        let mut rec = census.pins.remove(&pin).unwrap_or(AttachPinRecord {
            outcome,
            consumed_reject: 0,
            consumed_immovable: 0,
            hard: false,
            prov_enabled: false,
            iter: 0,
            offer_clean: 0,
            offer_clean_tree: 0,
            offer_clean_miss: 0,
            offer_foreign: 0,
            offer_immovable: 0,
            offer_none: 0,
            blk_net: 0,
            blk_pin: 0,
            n_clean: 0,
            n_prov: 0,
            n_refused: 0,
            n_notatt: 0,
            first_attach_iter: 0,
            n_pre_attach_fail: 0,
            attempt_iters: 0,
            pre_attach_fail_iters: 0,
        });
        rec.outcome = outcome;
        rec.consumed_reject = t.reject;
        rec.consumed_immovable = t.immovable;
        rec.hard = hard;
        rec.prov_enabled = prov_enabled;
        rec.iter = iter;
        // Attempt-iteration bitmasks (`drt-neg-wave-postb1` Phase A)
        // — pure functions of `(outcome, iter)`, so nothing on the
        // routing path can observe them. `iter` is 1-based; bits
        // past 64 cannot be represented (the census guards
        // `iterations <= 64` instead of truncating).
        if (1..=64).contains(&iter) {
            rec.attempt_iters |= 1u64 << (iter - 1);
            if matches!(
                outcome,
                AttachPinOutcome::NotAttempted(AttachAbsent::PreAttachFailure)
            ) {
                rec.pre_attach_fail_iters |= 1u64 << (iter - 1);
            }
        }
        rec.offer_clean = t.offer_clean;
        rec.offer_clean_tree = t.offer_clean_tree;
        rec.offer_clean_miss = t.offer_clean_miss;
        rec.offer_foreign = t.offer_foreign;
        rec.offer_immovable = t.offer_immovable;
        rec.offer_none = t.offer_none;
        rec.blk_net = t.blk_net;
        rec.blk_pin = t.blk_pin;
        match outcome {
            AttachPinOutcome::Attached {
                provisional: true, ..
            } => rec.n_prov += 1,
            AttachPinOutcome::Attached { .. } => rec.n_clean += 1,
            AttachPinOutcome::Refused(..) => rec.n_refused += 1,
            AttachPinOutcome::NotAttempted(..) => rec.n_notatt += 1,
        }
        match outcome {
            AttachPinOutcome::Attached { .. } | AttachPinOutcome::Refused(..) => {
                if rec.first_attach_iter == 0 {
                    rec.first_attach_iter = iter;
                }
            }
            AttachPinOutcome::NotAttempted(AttachAbsent::PreAttachFailure)
                if rec.first_attach_iter == 0 =>
            {
                rec.n_pre_attach_fail += 1;
            }
            _ => {}
        }
        census.pins.insert(pin, rec);
        census.blockers.insert(pin, std::mem::take(&mut t.blk_nets));
    }
}

/// Per-attempt phase timing + work counters — observational only,
/// the `AttachStats` precedent: written by `route_one_net` (inner
/// fields) and the arm loops (`graph`/`adj`/`route`/`commit_*`),
/// printed under `GRUS_DRT_TIMING`, never read by a routing
/// decision and never serialized into `RouteDb`. `route` is the
/// `route_one_net` wall measured by the caller — it cross-checks
/// the sum of the inner fields (seed/`absorb_taps`/fail exits are
/// the uninstrumented remainder).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RoutePhases {
    /// `mk_graph`/`build_net_graph` — caller-side.
    pub graph: std::time::Duration,
    /// `NetAdj::new` — caller-side.
    pub adj: std::time::Duration,
    /// `route_one_net` wall — caller-side.
    pub route: std::time::Duration,
    /// `probe_collisions` replay — soft-arm commit only (never
    /// runs under `hard`: foreign hits block during search).
    pub commit_probe: std::time::Duration,
    /// `commit_route` rasterize.
    pub commit_route: std::time::Duration,
    /// `extend_once` goal-direction `hop` fill + BFS.
    pub hop_bfs: std::time::Duration,
    /// `extend_once` weighted PQ + `edge_cost` wave.
    pub wave: std::time::Duration,
    /// `extend_clean_miss` post-wave extension (`drt-neg-attach-residual`
    /// B1) — displacer postures only.
    pub extend: std::time::Duration,
    /// Wave-death reachability BFS + blocker attribution.
    pub death: std::time::Duration,
    /// `used_edges` → hlines/vlines/vplaced extraction.
    pub extract: std::time::Duration,
    /// `try_pin_paint` calls across `'outer` passes.
    pub attach: std::time::Duration,
    /// `close_self_spacing` fixpoint calls (`close_voids` runs inside).
    pub closure: std::time::Duration,
    /// Wire/via/fill assembly + probe build → `NetOutcome::Routed`.
    pub geom: std::time::Duration,
    /// `attach_offers` price-table build — once per attempt
    /// (`perf-drt-jpeg-2` S3 attribution).
    pub offers: std::time::Duration,
    /// Per-round `attach_surcharge_table` rebuilds inside
    /// `extend_once` (`perf-drt-jpeg-2` S4 attribution).
    pub surcharge: std::time::Duration,
    /// `extend_once` seed phase — dist/dstamp writes + PQ seed
    /// entries (`perf-drt-jpeg-2` S6 attribution).
    pub seeds: std::time::Duration,
    /// `extend_once` calls — wave rounds attempted.
    pub rounds: u64,
    /// PQ pops inside `extend_once`.
    pub pq_pops: u64,
    /// Wave-death postmortems run.
    pub deaths: u64,
    /// `try_pin_paint` calls.
    pub paint_calls: u64,
    /// `close_self_spacing` calls.
    pub closure_calls: u64,
    /// Largest `tree_nodes` size seen at a wave seed — the O(tree)
    /// per-round seed volume's upper bound (`perf-drt-jpeg-2` S6).
    pub seeds_max: u64,
    /// `edge_cost` memo hits inside `extend_once` waves — repeat
    /// evaluations of an `eidx` already priced this attempt.
    pub ec_memo_hit: u64,
    /// `edge_cost` memo misses — unique edge evaluations actually
    /// run (the memo's engagement proof: `hit ≫ miss` on dense
    /// graphs).
    pub ec_memo_miss: u64,
    /// `close_self_spacing` paint-line entries visited ((l,t) keys
    /// across `hlines`+`vlines`).
    pub cl_lines: u64,
    /// Σ `ivs.len()` over those paint lines — clone/sort input
    /// volume of the piece build.
    pub cl_intervals: u64,
    /// Piece-set volume: `pieces.entry` pushes during build plus
    /// the per-layer `ps.len()` sum at fixpoint entry.
    pub cl_pieces: u64,
    /// Piece-build wall inside `closure` (interval merge →
    /// `pieces`, via plates, pin shapes).
    pub cl_build_ns: std::time::Duration,
    /// `'fix` fixpoint iterations (one per admitted notch fill +
    /// the closing drain pass, per layer).
    pub cl_fix_rounds: u64,
    /// `'fp` fixpoint iterations (one per `close_voids` pass +
    /// the closing pass, per layer).
    pub cl_fp_rounds: u64,
    /// Candidate pops — unadjudicated notch pairs adjudicated.
    /// (`drt-closure-cost`: was the O(rounds × pairs) rescan volume.)
    pub cl_pair_evals: u64,
    /// Distinct notch pairs discovered — candidate insertions.
    pub cl_notch_pairs: u64,
    /// Pops skipped by the `seen` adjudication mark — rect-key
    /// collisions between distinct piece pairs.
    pub cl_seen_skips: u64,
    /// `try_fill` calls.
    pub cl_try_fills: u64,
    /// `try_fill` → `Some` — notch fills committed.
    pub cl_fills: u64,
    /// `ClosureResult::Reject` returns — `'outer` repaint
    /// multiplier.
    pub cl_rejects: u64,
    /// `residuals.notches` pushes — named notch residuals.
    pub cl_res_notch: u64,
    /// `residuals.holes` pushes — named void residuals.
    pub cl_res_hole: u64,
    /// `close_voids` invocations.
    pub cl_void_calls: u64,
    /// `close_voids` → `true` — void fills committed, `'fix`
    /// re-triggered.
    pub cl_void_progress: u64,
    /// Drawn components evaluated inside `close_voids`.
    pub cl_components: u64,
    /// `solid.len()` summed over evaluated components — the
    /// `enclosed_voids` input volume.
    pub cl_solid: u64,
    /// `enclosed_voids` output count — void candidates.
    pub cl_holes: u64,
    /// Void-fill rects committed inside `close_voids`.
    pub cl_void_fills: u64,
    /// `close_voids` wall summed over calls.
    pub cl_void_ns: std::time::Duration,
    /// `try_fill` wall summed over calls.
    pub cl_fill_ns: std::time::Duration,
    /// `occ.scan_rect` calls inside `try_fill`, `fill_admitted`,
    /// and the `close_voids` window scan — occupancy-query volume.
    pub cl_scan_rects: u64,
    /// `notch_axis` evaluations inside `LayerPieces::new`/`add` —
    /// the pair-test volume the piece scan actually runs
    /// (`perf-drt-closure-pairs` attribution).
    pub cl_pair_tests: u64,
    /// Largest per-layer `map.len()` reached at a `LayerPieces`
    /// build/`add` — piece volume per fixpoint. A maximum, folded
    /// like `seeds_max`, not a volume.
    pub cl_map_max: u64,
    /// Largest `cand.len()` after a `new`/`add` enumeration —
    /// frontier breadth upper bound. A maximum like `cl_map_max`.
    pub cl_cand_max: u64,
    /// `LayerPieces::add` entries — committed fills (notch and
    /// void) that ran pair enumeration.
    pub cl_add_calls: u64,
}

impl std::ops::AddAssign for RoutePhases {
    fn add_assign(&mut self, o: Self) {
        self.graph += o.graph;
        self.adj += o.adj;
        self.route += o.route;
        self.commit_probe += o.commit_probe;
        self.commit_route += o.commit_route;
        self.hop_bfs += o.hop_bfs;
        self.wave += o.wave;
        self.extend += o.extend;
        self.death += o.death;
        self.extract += o.extract;
        self.attach += o.attach;
        self.closure += o.closure;
        self.geom += o.geom;
        self.offers += o.offers;
        self.surcharge += o.surcharge;
        self.seeds += o.seeds;
        self.rounds += o.rounds;
        self.pq_pops += o.pq_pops;
        self.deaths += o.deaths;
        self.paint_calls += o.paint_calls;
        self.closure_calls += o.closure_calls;
        // `seeds_max` is a per-attempt maximum, not a volume — the
        // iteration fold keeps the largest tree any attempt seeded.
        self.seeds_max = self.seeds_max.max(o.seeds_max);
        self.ec_memo_hit += o.ec_memo_hit;
        self.ec_memo_miss += o.ec_memo_miss;
        self.cl_lines += o.cl_lines;
        self.cl_intervals += o.cl_intervals;
        self.cl_pieces += o.cl_pieces;
        self.cl_build_ns += o.cl_build_ns;
        self.cl_fix_rounds += o.cl_fix_rounds;
        self.cl_fp_rounds += o.cl_fp_rounds;
        self.cl_pair_evals += o.cl_pair_evals;
        self.cl_notch_pairs += o.cl_notch_pairs;
        self.cl_seen_skips += o.cl_seen_skips;
        self.cl_try_fills += o.cl_try_fills;
        self.cl_fills += o.cl_fills;
        self.cl_rejects += o.cl_rejects;
        self.cl_res_notch += o.cl_res_notch;
        self.cl_res_hole += o.cl_res_hole;
        self.cl_void_calls += o.cl_void_calls;
        self.cl_void_progress += o.cl_void_progress;
        self.cl_components += o.cl_components;
        self.cl_solid += o.cl_solid;
        self.cl_holes += o.cl_holes;
        self.cl_void_fills += o.cl_void_fills;
        self.cl_void_ns += o.cl_void_ns;
        self.cl_fill_ns += o.cl_fill_ns;
        self.cl_scan_rects += o.cl_scan_rects;
        self.cl_pair_tests += o.cl_pair_tests;
        self.cl_map_max = self.cl_map_max.max(o.cl_map_max);
        self.cl_cand_max = self.cl_cand_max.max(o.cl_cand_max);
        self.cl_add_calls += o.cl_add_calls;
    }
}

/// One attempted net's completion snapshot — the router's only
/// live-progress channel, emitted once per `bad`-loop attempt to
/// the `route_nets_with_progress` sink. `elapsed` is observational
/// and never feeds a routing decision.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteProgress {
    /// 1-based rip-up iteration (the `IterStat` index).
    pub iteration: u32,
    /// Attempts finished so far this iteration, `1..=queued`, in
    /// `bad` order — routed or failed alike.
    pub done: u32,
    /// Nets queued into this iteration (`IterStat.attempted`).
    pub queued: u32,
    /// Failed attempts so far this iteration — the "unrouted so
    /// far" count. Resets each iteration: re-queued failures count
    /// again in the iteration where they re-fail.
    pub unrouted: u32,
    /// Wall time since `route_nets` entry.
    pub elapsed: std::time::Duration,
}

/// Blocker rip-up extension outcome
/// (`drt-neg-wave-residual` Phase A, generalized to bounded windows
/// by Phase B): per fired window its re-queued owner nets' window
/// outcomes, plus the surviving wave-wall census classified against
/// the whole extension episode. Written once at rip-up-loop exit,
/// before the min-area patch — observational only, never read by a
/// routing decision, never hashed into `route_digest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockerExtReport {
    /// One entry per fired window, in fire order — at most
    /// `ATTACH_EXT_MAX_WINDOWS`.
    pub windows: Vec<ExtWindowReport>,
    /// Kind-2 (`Net`) owners named by the FINAL unrouted
    /// iteration's blocker records, classified against the
    /// extension episode (first fire → loop exit) — `NetId`-keyed,
    /// deduplicated (one class per owner; pin/net multiplicity
    /// stays with the records).
    pub surviving_walls: BTreeMap<NetId, WallClass>,
}

/// One extension window's fire record and owner outcomes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtWindowReport {
    /// Rip-up iteration (1-based `it`) the window fired on —
    /// the hard iteration whose failure census fed `ext`.
    pub fired_iter: u32,
    /// Soft iterations granted — `ATTACH_EXT_SOFT_ITERS`.
    pub soft_iters: u32,
    /// Per re-queued owner, `ext` (BTreeSet → join-index)
    /// order — deterministic. An owner named by multiple windows
    /// appears once per window with that window's fire-time
    /// `pre_hash`, but `outcome` is evaluated at loop exit —
    /// episode-final semantics: a route that recommitted during
    /// this window but moved in a later one reports `Moved`
    /// here. `surviving_walls` (last-window membership) is the
    /// per-owner classification that stays exact.
    pub owners: Vec<ExtOwnerOutcome>,
}

/// One extension-input owner net's window outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtOwnerOutcome {
    /// Owner net — `join.nets[i].0` for re-queued index `i`.
    pub net: NetId,
    /// Named by the attach-census refused-pin blocker union.
    pub attach_src: bool,
    /// Named by a wave-death kind-2 (`Net`-owner) record.
    pub wave_src: bool,
    /// `xxh3_64` of the committed `NetRoute` at fire time —
    /// the wall as the failed nets saw it (`0` impossible:
    /// `ext.retain` kept only committed routes).
    pub pre_hash: u64,
    /// Rip-up iteration of the net's last commit before loop
    /// exit — for `FailedReroute` this is its last *successful*
    /// commit (usually pre-window, but a mid-window commit that
    /// later failed again still shows its own iter).
    pub commit_iter: u32,
    /// Outcome vs this window's fire-time route, evaluated at
    /// loop exit (episode-final — see `ExtWindowReport::owners`).
    pub outcome: ExtOutcome,
}

/// How an ext owner's committed route fared across the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtOutcome {
    /// Final committed route's hash differs from fire-time —
    /// the wall moved at some point in the remaining episode.
    Moved,
    /// Final route hash equals fire-time — the wall stood
    /// despite the rip-up. (A move-and-return anywhere in the
    /// remaining episode — up to `ATTACH_EXT_MAX_WINDOWS` windows
    /// plus interleaved commits — is indistinguishable;
    /// documented limitation.)
    Recommitted,
    /// `routes[i]` is `None` at loop exit — the owner itself
    /// failed to re-route and now sits in `unrouted`.
    FailedReroute,
}

/// How a surviving kind-2 wall owner's standing route relates
/// to the extension episode (first fire → loop exit).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WallClass {
    /// Ext input in its last fired window; outcome `Moved`.
    ExtMoved,
    /// Ext input in its last fired window; outcome `Recommitted`.
    ExtRecommitted,
    /// Ext input in its last fired window; outcome `FailedReroute`
    /// — defensive: a failed owner holds no marks and cannot wall
    /// anything.
    ExtFailed,
    /// Not ext input in any window; committed during the episode
    /// (`last_commit > first fired_iter`) and its route differs
    /// from episode-start — a wall that formed or moved during
    /// negotiation.
    WindowNew,
    /// Not ext input in any window; ripped during the episode but
    /// recommitted the identical route — displaced, yet the wall
    /// stood.
    WindowRecommit,
    /// Not ext input in any window; `last_commit <= first
    /// fired_iter` — untouched since before the episode; its
    /// `NetRoute` is literally the same object, so the wall never
    /// moved.
    Standing,
}

/// The router's complete deterministic output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RouteDb {
    /// Connected nets, `join.nets` order.
    pub nets: Vec<NetRoute>,
    /// Nets that never fully connected inside the cap — named per pin,
    /// never a panic or hang.
    pub unrouted: Vec<UnroutedNet>,
    /// Post-hoc census on the final committed routes.
    pub collisions: Vec<Collision>,
    /// Committed routes' wire×foreign-pin overlaps (`Enabled` only) —
    /// directed: `a` is the wire's net, `b` the pin's owning net (the
    /// wire is the only movable party). Expected empty after the
    /// `Pin` verdict change; an entry is a named residual, never
    /// hidden.
    pub pin_collisions: Vec<Collision>,
    /// Iterations actually run — `max_iters`, extended by
    /// `ATTACH_EXT_MAX_WINDOWS · (ATTACH_EXT_SOFT_ITERS + 1)` at
    /// most when the blocker rip-up extension keeps firing on a
    /// `displacer` posture.
    pub iterations: u32,
    /// Per-iteration convergence record — `iter_stats[i]` describes
    /// iteration `i + 1` (1-based like `iterations`); `len() ==
    /// iterations`, bounded by `max_iters` plus the same bounded
    /// blocker rip-up extension windows.
    pub iter_stats: Vec<IterStat>,
    /// Components the min-area patch brought to bound.
    pub area_patches: usize,
    /// Components it could not — named with layer/bbox/area/bound;
    /// every residual maps to a `*.6` self-DRC finding if the gate
    /// fires, and every `*.6` finding must map back to one of these.
    pub area_residuals: Vec<AreaResidual>,
    /// Same-net notches the closure pass could not fill or reject —
    /// expected empty; each maps to a `*.2`-family Magic finding on
    /// the routed DEF (`self-spacing.md`).
    pub notch_residuals: Vec<NotchResidual>,
    /// Under-bound enclosed voids the void-closure pass could not
    /// fill — expected empty; each maps to a `*.7` Magic hole
    /// finding on the routed DEF (`residuals.md` §3).
    pub hole_residuals: Vec<HoleResidual>,
    /// Pins that got no legal paint — the `Unattachable` census
    /// (`pin-access.md` r3 semantics: projected stubs suppressed by
    /// hull confinement plus access arcs blocked by live occupancy).
    /// Collected across all iterations: every `Unattachable` pin of
    /// an `unrouted` net appears here, alongside pins of nets that
    /// re-attached on a later pass.
    pub stub_outside_cover: Vec<(NetId, PinId)>,
    /// Blocker rip-up extension outcome
    /// (`drt-neg-wave-residual` Phase A/B) — `Some` iff at least
    /// one window fired (displacer posture + non-empty owner
    /// input). Written once at rip-up-loop exit; observational
    /// only — no routing decision reads it and `route_digest`
    /// does not hash it.
    pub blocker_ext: Option<BlockerExtReport>,
}

// ---------------------------------------------------------------------------
// Occupancy
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Occupant {
    /// Macro OBS outside the host cell's pin rects — a wall for every
    /// net, the host's included. `u32::MAX` marks blockage with no
    /// owning cell: metal of pins that own no net.
    Obs(u32),
    /// A committed route's painted metal — the sequential router's
    /// true occupancy: cost in soft iterations, a hard block on the
    /// last.
    Net(u32), // NetId.0
    /// An io-port's placed metal — free to its own net, a soft
    /// penalty to foreign nets in soft iterations, a hard block on
    /// the last. A pin does not move under rip-up, so the *wire* is
    /// the movable party: a foreign hit is recorded as a directed
    /// provisional `Collision` (wire net → pin net) that re-queues
    /// the wire side only, and a survivor is named in
    /// `RouteDb.pin_collisions` (`docs/e6-drt.md` §7).
    Pin(u32), // NetId.0
    /// An instance pin's placed metal — free to its own net, a hard
    /// block to every other net. Unlike a `Pin` mark (io-port rects,
    /// outside every hull) instance-pin metal sits inside a cell
    /// hull where Magic reports any foreign landing as a subcell
    /// overlap — soft-pricing cannot move a pin, so it must wall.
    ObsPin(u32), // NetId.0
}

/// A committed shape's extent along one track line, tagged with its
/// occupant. `perp_*` is the shape's extent on the line's
/// perpendicular axis — needed so rect candidates (via footprints) and
/// the post-hoc census can run the exact `R' ∩ S` test, not just the
/// band approximation a wire candidate gets for free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Interval {
    pub(crate) lo: i32,
    pub(crate) hi: i32,
    pub(crate) perp_lo: i32,
    pub(crate) perp_hi: i32,
    pub(crate) who: Occupant,
}

/// One rasterized insertion — the rip-up log. `x_axis` selects
/// `lines_x` (vertical lines) vs `lines_y` (horizontal); `line_idx`
/// indexes that layer's coordinate list (`coords_x`/`coords_y`).
#[derive(Clone, Copy, Debug)]
struct Mark {
    x_axis: bool,
    layer: u8,
    line_idx: u32,
    iv: Interval,
}

/// Intervals on one track line, kept `lo`-sorted with a chunked
/// `max_hi` skip index (rebuilt eagerly on mutation) so a scan touches
/// only the query window: a chunk with `max_hi ≤ qlo` is skipped, and
/// `lo`-order lets the scan stop at `lo ≥ qhi`. The hit *set* is
/// unchanged vs a linear scan; hit order may differ and both consumers
/// are order-insensitive.
const SKIP_CHUNK: usize = 16;

#[derive(Clone, Debug, Default)]
struct Line {
    ivs: Vec<Interval>,
    /// `max(hi)` per `SKIP_CHUNK` chunk of `ivs` — parallel to
    /// `ivs.chunks(SKIP_CHUNK)`.
    max_hi: Vec<i32>,
}

/// Per-layer committed geometry rasterized onto track lines so an
/// edge's conflict check is a single-line interval query. `lines_x[l]`
/// holds y-intervals on vertical lines indexed by track position into
/// `coords_x[l]`; `lines_y[l]` likewise on horizontal lines. Marks
/// only ever live on track lines (`rasterize` windows are
/// `partition_point`s over `tracks`), so the key domain is dense —
/// a direct slot index replaces a keyed lookup, and `coords_*` resolve
/// a slot back to its line coordinate for `Hit.line` and the
/// `scan_rect`/`rasterize` windows.
pub(crate) struct Occupancy {
    lines_x: Vec<Vec<Line>>,
    lines_y: Vec<Vec<Line>>,
    /// Sorted line coordinates per axis — the `LayerTracks` lists,
    /// owned so windows and `Hit.line` resolution need no `tracks`
    /// parameter.
    coords_x: Vec<Vec<i32>>,
    coords_y: Vec<Vec<i32>>,
    /// `width_dbu / 2` per routing layer (integer division — sky130
    /// widths are even).
    halfw: Vec<i32>,
    /// `min_spacing_dbu()` per routing layer.
    spc: Vec<i32>,
    /// Query census (`GRUS_DRT_TIMING` emission in
    /// `route_nets_with_progress`) — slotted atomics so `&self`
    /// scans count from the parallel search workers without
    /// contending on a shared word; totals stay exact because the
    /// query stream is a pure function of the occupancy state.
    stats: ScanStats,
}

/// Census slots — one per worker ticket, cache-line padded so
/// counter updates from parallel searches never share a word
/// (a shared `AtomicU64` here serialized the inner scan loops to
/// ~7× slower than serial).
const STAT_SLOTS: usize = 64;
static STAT_TICKET: AtomicUsize = AtomicUsize::new(0);
thread_local! {
    /// This thread's census slot — one atomic ticket on first use,
    /// then a TLS read per scan call. Slot reuse after `STAT_SLOTS`
    /// workers is safe (atomics), just mildly contended.
    static STAT_SLOT: usize = STAT_TICKET.fetch_add(1, Ordering::Relaxed);
}

#[repr(align(64))]
#[derive(Default)]
struct ScanStatsSlot {
    wire_calls: AtomicU64,
    rect_calls: AtomicU64,
    /// Lines iterated across both axes inside `scan_rect`.
    rect_lines_visited: AtomicU64,
    /// `ivs` elements inspected across all scans (pre-predicate).
    ivs_visited: AtomicU64,
    hits_pushed: AtomicU64,
    marks_inserted: AtomicU64,
    marks_removed: AtomicU64,
}

/// Scan/mark counters — the query-shape record behind the occupancy
/// structure pick (`docs/results.md` occupancy-ds entry). Counting is
/// unconditional (a handful of slot-local adds per query, below timer
/// noise against the interval work being measured); only the emission
/// is `GRUS_DRT_TIMING`-gated.
struct ScanStats {
    slots: [ScanStatsSlot; STAT_SLOTS],
}

impl Default for ScanStats {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| ScanStatsSlot::default()),
        }
    }
}

impl ScanStats {
    fn slot(&self) -> &ScanStatsSlot {
        STAT_SLOT.with(|&s| &self.slots[s % STAT_SLOTS])
    }
    fn get(&self, f: impl Fn(&ScanStatsSlot) -> &AtomicU64) -> u64 {
        self.slots.iter().map(|s| f(s).load(Ordering::Relaxed)).sum()
    }
}

/// One interval hit by a candidate edge: the rasterized mark (`iv`),
/// the line it was found on, and the overlap of the two shape extents
/// along the line (`lo > hi` encodes a gap). `x_axis` says which map
/// the hit came from — `lines_x` marks are vertical-line intervals
/// (`lo..hi` on y), `lines_y` marks horizontal (`lo..hi` on x) — so a
/// blocking shape's full bbox can be reconstructed for repair
/// decomposition.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hit {
    pub(crate) iv: Interval,
    pub(crate) line: i32,
    pub(crate) layer: u8,
    pub(crate) x_axis: bool,
    pub(crate) lo: i32,
    pub(crate) hi: i32,
}

/// The blocking shape's absolute bbox behind `h` — `iv` stores the
/// mark's extent along its line plus the perpendicular extent.
fn hit_bbox(h: &Hit) -> RectDbu {
    if h.x_axis {
        RectDbu::new(h.iv.perp_lo, h.iv.lo, h.iv.perp_hi, h.iv.hi)
    } else {
        RectDbu::new(h.iv.lo, h.iv.perp_lo, h.iv.hi, h.iv.perp_hi)
    }
}

impl Occupancy {
    pub(crate) fn new(tech: &TechDb, tracks: &[LayerTracks]) -> Self {
        Self {
            lines_x: tracks
                .iter()
                .map(|t| vec![Line::default(); t.tracks_x.len()])
                .collect(),
            lines_y: tracks
                .iter()
                .map(|t| vec![Line::default(); t.tracks_y.len()])
                .collect(),
            coords_x: tracks.iter().map(|t| t.tracks_x.clone()).collect(),
            coords_y: tracks.iter().map(|t| t.tracks_y.clone()).collect(),
            halfw: tech
                .routing_layers
                .iter()
                .map(|l| l.width_dbu / 2)
                .collect(),
            spc: tech
                .routing_layers
                .iter()
                .map(|l| l.min_spacing_dbu())
                .collect(),
            stats: ScanStats::default(),
        }
    }

    /// Inserts rect `r`'s shape extents into every track line inside
    /// the strict `w/2 + s` band on both axes: `[r.yl, r.yh]` onto
    /// `lines_x[l][x]` for `x ∈ (r.xl − w/2 − s, r.xh + w/2 + s)`, and
    /// `[r.xl, r.xh]` onto `lines_y[l][y]` for `y ∈ (r.yl − w/2 − s,
    /// r.yh + w/2 + s)`. A rect covering no track line inside a band
    /// contributes nothing on that axis — correct, since wire
    /// candidates only exist on lines.
    fn rasterize(
        &mut self,
        layer: u8,
        r: &RectDbu,
        who: Occupant,
        mut log: Option<&mut Vec<Mark>>,
    ) {
        let l = layer as usize;
        let (w2, s) = (self.halfw[l], self.spc[l]);
        let a = self.coords_x[l].partition_point(|&t| t <= r.xl - w2 - s);
        let b = self.coords_x[l].partition_point(|&t| t < r.xh + w2 + s);
        for i in a..b {
            let iv = Interval {
                lo: r.yl,
                hi: r.yh,
                perp_lo: r.xl,
                perp_hi: r.xh,
                who,
            };
            Self::insert(&mut self.lines_x[l][i], iv);
            self.stats.slot().marks_inserted.fetch_add(1, Ordering::Relaxed);
            if let Some(m) = log.as_deref_mut() {
                m.push(Mark {
                    x_axis: true,
                    layer,
                    line_idx: i as u32,
                    iv,
                });
            }
        }
        let a = self.coords_y[l].partition_point(|&t| t <= r.yl - w2 - s);
        let b = self.coords_y[l].partition_point(|&t| t < r.yh + w2 + s);
        for i in a..b {
            let iv = Interval {
                lo: r.xl,
                hi: r.xh,
                perp_lo: r.yl,
                perp_hi: r.yh,
                who,
            };
            Self::insert(&mut self.lines_y[l][i], iv);
            self.stats.slot().marks_inserted.fetch_add(1, Ordering::Relaxed);
            if let Some(m) = log.as_deref_mut() {
                m.push(Mark {
                    x_axis: false,
                    layer,
                    line_idx: i as u32,
                    iv,
                });
            }
        }
    }

    /// `lo`-sorted insert — after existing equal-`lo` entries, so
    /// insertion order stays deterministic — plus the skip-index
    /// rebuild.
    fn insert(line: &mut Line, iv: Interval) {
        let pos = line.ivs.partition_point(|e| e.lo <= iv.lo);
        line.ivs.insert(pos, iv);
        Self::rebuild_from(line, pos / SKIP_CHUNK);
    }

    /// Recomputes the chunk `max_hi` index from chunk `from` onward —
    /// an insert/remove at position `p` can only dirty chunks at
    /// `p / SKIP_CHUNK` and later.
    fn rebuild_from(line: &mut Line, from: usize) {
        line.max_hi.truncate(from);
        line.max_hi.extend(
            line.ivs[from * SKIP_CHUNK..]
                .chunks(SKIP_CHUNK)
                .map(|c| c.iter().map(|iv| iv.hi).max().unwrap_or(i32::MIN)),
        );
    }

    /// Frees one recorded insertion (rip-up). A logged mark always
    /// points at a live slot — indices never move.
    fn unmark(&mut self, m: &Mark) {
        let lines = if m.x_axis {
            &mut self.lines_x[m.layer as usize]
        } else {
            &mut self.lines_y[m.layer as usize]
        };
        let line = &mut lines[m.line_idx as usize];
        if let Some(pos) = line.ivs.iter().position(|iv| *iv == m.iv) {
            line.ivs.remove(pos);
            Self::rebuild_from(line, pos / SKIP_CHUNK);
            self.stats.slot().marks_removed.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Wire-candidate check on track index `ti` of layer `l`: the
    /// candidate shape spans track coords `[c, d]`, so its extent is
    /// `[c − w/2, d + w/2]` and hits are the line's intervals
    /// overlapping `[c − w/2 − s, d + w/2 + s]` — shape edge-distance
    /// `< s` along the line; the perpendicular `< s` is already
    /// guaranteed because the committed shape rasterized the line
    /// only inside its `w/2 + s` band.
    fn scan_wire(
        &self,
        axis: Axis,
        layer: u8,
        ti: u32,
        c: i32,
        d: i32,
        out: &mut Vec<Hit>,
    ) {
        let l = layer as usize;
        let (w2, s) = (self.halfw[l], self.spc[l]);
        // Census is bulk-added once per call — a per-element store
        // into the worker's slot costs more than the predicate it
        // measures under parallel search.
        let st = self.stats.slot();
        st.wire_calls.fetch_add(1, Ordering::Relaxed);
        let (mut ivs_seen, mut hits_pushed) = (0u64, 0u64);
        let (lines, coords) = match axis {
            Axis::X => (&self.lines_y[l], &self.coords_y[l]),
            Axis::Y => (&self.lines_x[l], &self.coords_x[l]),
        };
        let line = &lines[ti as usize];
        let t = coords[ti as usize];
        let (qlo, qhi) = (c - w2 - s, d + w2 + s);
        let (slo, shi) = (c - w2, d + w2);
        'scan: for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
            if line.max_hi[ci] <= qlo {
                continue;
            }
            for iv in chunk {
                ivs_seen += 1;
                if iv.lo >= qhi {
                    break 'scan; // `lo`-sorted: no later interval can overlap
                }
                if iv.hi > qlo {
                    hits_pushed += 1;
                    out.push(Hit {
                        iv: *iv,
                        line: t,
                        layer,
                        x_axis: matches!(axis, Axis::Y),
                        lo: iv.lo.max(slo),
                        hi: iv.hi.min(shi),
                    });
                }
            }
        }
        st.ivs_visited.fetch_add(ivs_seen, Ordering::Relaxed);
        st.hits_pushed.fetch_add(hits_pushed, Ordering::Relaxed);
    }

    /// Rect-candidate check (via footprints): hits iff the shape
    /// expanded by `s` intersects a committed shape — the
    /// rect-expand-by-`s`-and-intersect rule. Buckets by the marks
    /// within the `w/2 + s` band on both axes and filters each with
    /// the full 2D test on the stored perpendicular extent; a
    /// collision sliver containing no track line on either axis is the
    /// recorded miss class (spacing-lite).
    fn scan_rect(&self, layer: u8, r: &RectDbu, out: &mut Vec<Hit>) {
        let l = layer as usize;
        let (w2, s) = (self.halfw[l], self.spc[l]);
        let st = self.stats.slot();
        st.rect_calls.fetch_add(1, Ordering::Relaxed);
        let (mut lines_seen, mut ivs_seen, mut hits_pushed) = (0u64, 0u64, 0u64);
        let re = RectDbu::new(r.xl - s, r.yl - s, r.xh + s, r.yh + s);
        let ay = self.coords_y[l].partition_point(|&t| t < re.yl - w2 - s);
        let by = self.coords_y[l].partition_point(|&t| t <= re.yh + w2 + s);
        for ti in ay..by {
            lines_seen += 1;
            let t = self.coords_y[l][ti];
            let line = &self.lines_y[l][ti];
            for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
                if line.max_hi[ci] <= re.xl {
                    continue;
                }
                for iv in chunk {
                    ivs_seen += 1;
                    if iv.lo >= re.xh {
                        break;
                    }
                    if iv.hi > re.xl && iv.perp_lo < re.yh && iv.perp_hi > re.yl {
                        hits_pushed += 1;
                        out.push(Hit {
                            iv: *iv,
                            line: t,
                            layer,
                            x_axis: false,
                            lo: iv.lo.max(r.xl),
                            hi: iv.hi.min(r.xh),
                        });
                    }
                }
            }
        }
        let ax = self.coords_x[l].partition_point(|&t| t < re.xl - w2 - s);
        let bx = self.coords_x[l].partition_point(|&t| t <= re.xh + w2 + s);
        for ti in ax..bx {
            lines_seen += 1;
            let t = self.coords_x[l][ti];
            let line = &self.lines_x[l][ti];
            for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
                if line.max_hi[ci] <= re.yl {
                    continue;
                }
                for iv in chunk {
                    ivs_seen += 1;
                    if iv.lo >= re.yh {
                        break;
                    }
                    if iv.hi > re.yl && iv.perp_lo < re.xh && iv.perp_hi > re.xl {
                        hits_pushed += 1;
                        out.push(Hit {
                            iv: *iv,
                            line: t,
                            layer,
                            x_axis: true,
                            lo: iv.lo.max(r.yl),
                            hi: iv.hi.min(r.yh),
                        });
                    }
                }
            }
        }
        st.rect_lines_visited
            .fetch_add(lines_seen, Ordering::Relaxed);
        st.ivs_visited.fetch_add(ivs_seen, Ordering::Relaxed);
        st.hits_pushed.fetch_add(hits_pushed, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Res-hist read/write census — the `ScanStats` pattern applied to the
// res-hist volume (`docs/e6-negotiation.md` §2). Counting is
// unconditional where cheap; only the `GRUS_DRT_TIMING` emission is
// gated, so a step-0 run still yields the `pops`/`ecalls`/`fhits`
// baseline for free.
// ---------------------------------------------------------------------------

/// Which `ResHist::cells` call site emitted a batch — the census
/// attributes enumeration volume to the wave read (`edge_cost`), the
/// attach read (`try_pin_paint`), or the commit write
/// (`cells_sorted`/`record_hits`).
#[derive(Clone, Copy)]
enum CellSite {
    Edge,
    Attach,
    Write,
}

#[repr(align(64))]
#[derive(Default)]
struct ResStatsSlot {
    /// `extend_once` PQ pops — wave expansion volume per iteration.
    pops: AtomicU64,
    /// `edge_cost` entries.
    ecalls: AtomicU64,
    /// `edge_cost` entries evaluated under `res_active`.
    ecalls_res: AtomicU64,
    /// `edge_cost` calls reaching the dedup+sum block (non-blocked
    /// under `res_active`) — the edges that actually pay `get()`s.
    edges_priced: AtomicU64,
    /// `ResHist::cells` calls per site.
    cells_edge: AtomicU64,
    cells_attach: AtomicU64,
    cells_write: AtomicU64,
    /// `ResKey`s emitted by `cells`, per site (pre-dedup).
    keys_edge: AtomicU64,
    keys_attach: AtomicU64,
    keys_write: AtomicU64,
    /// `ResHist::get` calls — bulk-counted once per priced key set.
    gets: AtomicU64,
    /// `try_pin_paint` candidates priced under `res_active`.
    attach_cands: AtomicU64,
    /// Foreign `Net`/`Pin` hits seen by `record_hits`.
    fhits: AtomicU64,
    /// `ResKey`s applied per `ResHist::apply`.
    demand_keys: AtomicU64,
    /// Reserved for the per-attempt `edge_cost` memo — bumped only
    /// if that lands; printed from the start so the columns exist.
    cost_calls: AtomicU64,
    cost_hits: AtomicU64,
}

/// Res-hist census — lives inside `ResHist` so every hot site counts
/// through the `&ResHist` it already holds (no signature churn).
/// Shares the `STAT_SLOTS`/`STAT_SLOT` TLS machinery with
/// `ScanStats`: a thread's slot index is the same for both censuses,
/// the slot arrays are per-census so there is no cross-talk.
struct ResStats {
    slots: [ResStatsSlot; STAT_SLOTS],
}

impl Default for ResStats {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| ResStatsSlot::default()),
        }
    }
}

impl ResStats {
    fn slot(&self) -> &ResStatsSlot {
        STAT_SLOT.with(|&s| &self.slots[s % STAT_SLOTS])
    }
    fn bump(&self, f: impl Fn(&ResStatsSlot) -> &AtomicU64, n: u64) {
        f(self.slot()).fetch_add(n, Ordering::Relaxed);
    }
    fn get(&self, f: impl Fn(&ResStatsSlot) -> &AtomicU64) -> u64 {
        self.slots.iter().map(|s| f(s).load(Ordering::Relaxed)).sum()
    }
    fn totals(&self) -> ResTotals {
        ResTotals {
            pops: self.get(|s| &s.pops),
            ecalls: self.get(|s| &s.ecalls),
            ecalls_res: self.get(|s| &s.ecalls_res),
            edges_priced: self.get(|s| &s.edges_priced),
            cells_edge: self.get(|s| &s.cells_edge),
            cells_attach: self.get(|s| &s.cells_attach),
            cells_write: self.get(|s| &s.cells_write),
            keys_edge: self.get(|s| &s.keys_edge),
            keys_attach: self.get(|s| &s.keys_attach),
            keys_write: self.get(|s| &s.keys_write),
            gets: self.get(|s| &s.gets),
            attach_cands: self.get(|s| &s.attach_cands),
            fhits: self.get(|s| &s.fhits),
            demand_keys: self.get(|s| &s.demand_keys),
            cost_calls: self.get(|s| &s.cost_calls),
            cost_hits: self.get(|s| &s.cost_hits),
        }
    }
}

/// Plain-`u64` mirror of the census for per-iteration delta prints.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct ResTotals {
    pops: u64,
    ecalls: u64,
    ecalls_res: u64,
    edges_priced: u64,
    cells_edge: u64,
    cells_attach: u64,
    cells_write: u64,
    keys_edge: u64,
    keys_attach: u64,
    keys_write: u64,
    gets: u64,
    attach_cands: u64,
    fhits: u64,
    demand_keys: u64,
    cost_calls: u64,
    cost_hits: u64,
}

/// Which `route_one_net` phase a nanosecond add attributes to — the
/// wall-clock split the res-hist read-cost profile needs. `Wave` is
/// the `extend_once`/Dijkstra+`edge_cost` loop, `Extract` the
/// tree→`PaintLines` rasterization, `Attach` the `try_pin_paint`
/// candidate pass, `Close` the `close_self_spacing`/`close_voids`
/// fixpoint (accumulated per `'outer` pass), `Tail` the wire/via
/// emit + probe + `NetRoute` assembly. Early `fail` returns before a
/// phase starts attribute nothing to it.
#[derive(Clone, Copy)]
enum Phase {
    Wave,
    Extract,
    Attach,
    Close,
    Tail,
}

#[repr(align(64))]
#[derive(Default)]
struct PhaseSlot {
    wave_ns: AtomicU64,
    extract_ns: AtomicU64,
    attach_ns: AtomicU64,
    close_ns: AtomicU64,
    tail_ns: AtomicU64,
}

/// Route-phase wall census — CPU nanoseconds summed across worker
/// threads (compare against `search=` wall only as a share, never a
/// difference). Lives beside `ResStats` inside `ResHist`: fresh per
/// `route_prepared`, read through the `&ResHist` every site already
/// holds.
struct PhaseStats {
    slots: [PhaseSlot; STAT_SLOTS],
}

impl Default for PhaseStats {
    fn default() -> Self {
        Self {
            slots: std::array::from_fn(|_| PhaseSlot::default()),
        }
    }
}

/// Plain-`u64` mirror for per-iteration delta prints.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PhaseTotals {
    wave_ns: u64,
    extract_ns: u64,
    attach_ns: u64,
    close_ns: u64,
    tail_ns: u64,
}

impl PhaseStats {
    fn slot(&self) -> &PhaseSlot {
        STAT_SLOT.with(|&s| &self.slots[s % STAT_SLOTS])
    }
    fn add(&self, phase: Phase, ns: u64) {
        let slot = self.slot();
        let f = match phase {
            Phase::Wave => &slot.wave_ns,
            Phase::Extract => &slot.extract_ns,
            Phase::Attach => &slot.attach_ns,
            Phase::Close => &slot.close_ns,
            Phase::Tail => &slot.tail_ns,
        };
        f.fetch_add(ns, Ordering::Relaxed);
    }
    fn get(&self, f: impl Fn(&PhaseSlot) -> &AtomicU64) -> u64 {
        self.slots.iter().map(|s| f(s).load(Ordering::Relaxed)).sum()
    }
    fn totals(&self) -> PhaseTotals {
        PhaseTotals {
            wave_ns: self.get(|s| &s.wave_ns),
            extract_ns: self.get(|s| &s.extract_ns),
            attach_ns: self.get(|s| &s.attach_ns),
            close_ns: self.get(|s| &s.close_ns),
            tail_ns: self.get(|s| &s.tail_ns),
        }
    }
}

// ---------------------------------------------------------------------------
// Per-resource congestion history (docs/e6-negotiation.md §2)
// ---------------------------------------------------------------------------

/// One occupancy-grid cell: a track line on `layer` — `x_axis` selects
/// `lines_x`/`coords_x` (vertical lines), the same convention as
/// `Mark`/`Hit` — plus the along-line `seg` bucket at
/// `ResHist::quantum[layer]`. `seg` is `coord.div_euclid(q)` over
/// half-open buckets `[b·q, (b+1)·q)`, so shapes merely abutting at a
/// bucket boundary share no cell — `Occupancy`'s strict-overlap rule
/// mirrored. `i32` throughout: sky130 offsets put track coordinates
/// below 0 and `u32` would wrap them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ResKey {
    layer: u8,
    x_axis: bool,
    /// Dense slot into `coords_x[layer]`/`coords_y[layer]` — never a
    /// coordinate (`Hit.line` is resolved through `partition_point`
    /// only for the demand fallback).
    line_idx: u32,
    seg: i32,
}

/// Pathfinder-style per-resource demand store
/// (`docs/e6-negotiation.md` §2, Mechanism A). `edge_cost` adds
/// `step · Σ res_hist[cell]` over an edge's committed cells on every
/// non-blocked candidate in soft `OccMode::Enabled` iterations; the
/// serial commit phase bumps each contested cell once per soft
/// iteration. Shared read-only `&` across the parallel snapshot
/// search and mutated only by `route_prepared`'s serial tail — plain
/// data, `Sync` like `&Occupancy`.
#[derive(Default)]
pub(crate) struct ResHist {
    /// `BTreeMap`, not `HashMap`: the read path (`cells_nonzero`)
    /// range-scans the nonzero entries inside a rect's band×bucket
    /// window instead of hashing every enumerated cell — the
    /// `ResKey` field order (`layer`, `x_axis`, `line_idx`, `seg`)
    /// is exactly the range order that scan needs. Every stored
    /// value is ≥1 (`apply` only ever increments), so "present in
    /// the map" is "nonzero".
    map: BTreeMap<ResKey, u32>,
    /// Along-line bucket width per routing layer, per axis:
    /// `quantum[l][0]` is the minimum positive consecutive gap of
    /// `tracks_x[l]` (the grid the router actually walks — DEF
    /// `TRACKS` can override the LEF `PITCH` fields), `quantum[l][1]`
    /// the same over `tracks_y[l]`. Per-axis, not merged: diffing the
    /// interleaved x+y lists on split-pitch layers quantizes far
    /// below either pitch and multiplies cells per rect. Tech pitch
    /// is the per-axis fallback, floor 1 DBU.
    quantum: Vec<[i32; 2]>,
    /// Price per unit of stored demand; `0` disables both sides.
    step: u32,
    /// Read/write census — observational only, never read by a
    /// routing decision.
    stats: ResStats,
    /// `route_one_net` phase wall census — observational only.
    phase: PhaseStats,
}

impl ResHist {
    pub(crate) fn new(tech: &TechDb, tracks: &[LayerTracks], step: u32) -> Self {
        let quantum = tech
            .routing_layers
            .iter()
            .enumerate()
            .map(|(l, rl)| {
                // `tracks_*` are sorted-unique, so consecutive diffs
                // are the grid gaps; <2 coordinates leaves no
                // measurable gap → the axis's tech pitch.
                let gap = |coords: &[i32]| -> Option<i32> {
                    coords.windows(2).map(|w| w[1] - w[0]).min()
                };
                let t = tracks.get(l);
                let qx = t
                    .and_then(|t| gap(&t.tracks_x))
                    .unwrap_or(rl.pitch_x_dbu)
                    .max(1);
                let qy = t
                    .and_then(|t| gap(&t.tracks_y))
                    .unwrap_or(rl.pitch_y_dbu)
                    .max(1);
                [qx, qy]
            })
            .collect();
        Self {
            map: BTreeMap::new(),
            quantum,
            step,
            stats: ResStats::default(),
            phase: PhaseStats::default(),
        }
    }

    /// Write-side gate: demand is collected from iteration 1 even
    /// while the map is still empty.
    fn enabled(&self) -> bool {
        self.step > 0
    }

    /// Read-side gate: iteration 1 (empty map) and every `step = 0`
    /// run skip cell enumeration and map lookups entirely.
    fn pricing(&self) -> bool {
        self.enabled() && !self.map.is_empty()
    }

    fn get(&self, k: &ResKey) -> u32 {
        self.map.get(k).copied().unwrap_or(0)
    }

    /// +1 per demanded key per soft iteration, capped at
    /// `RES_HIST_CAP` — dedup lives in the caller's `BTreeSet`, not
    /// here.
    fn apply(&mut self, demand: &BTreeSet<ResKey>) {
        self.stats
            .bump(|s| &s.demand_keys, demand.len() as u64);
        for k in demand {
            let e = self.map.entry(*k).or_insert(0);
            *e = (*e).saturating_add(1).min(RES_HIST_CAP);
        }
    }

    /// The read-only mirror of `Occupancy::rasterize`: every `ResKey`
    /// the committed rect `r` on `layer` projects onto — track lines
    /// inside the strict `w/2 + s` band on both axes × half-open
    /// along-line buckets of `[r.yl, r.yh]` (`x_axis`) / `[r.xl,
    /// r.xh]` (`!x_axis`). One call emits no duplicates (line ×
    /// bucket grid is unique by construction); callers dedup across
    /// rects and hits. Committed rects only — wires/stubs with `±
    /// w/2` square endcaps (`span_rect`), via rects as placed; never
    /// the un-endcapped `exempt_obs` paint. `site` attributes the
    /// emitted volume to the wave read, the attach read, or the
    /// commit write in the `ResStats` census.
    fn cells(
        &self,
        occ: &Occupancy,
        layer: u8,
        r: &RectDbu,
        out: &mut Vec<ResKey>,
        site: CellSite,
    ) {
        self.stats.bump(
            |s| match site {
                CellSite::Edge => &s.cells_edge,
                CellSite::Attach => &s.cells_attach,
                CellSite::Write => &s.cells_write,
            },
            1,
        );
        let emitted_from = out.len();
        let l = layer as usize;
        if l >= self.quantum.len() || l >= occ.coords_x.len() {
            return;
        }
        let (w2, s) = (occ.halfw[l], occ.spc[l]);
        // The emission count is known before the loops — reserve it so
        // the write path's per-rect `Vec` does not pay ~log2(n)
        // growth reallocs (capacity-only; contents unchanged).
        let x_lines = occ.coords_x[l]
            .partition_point(|&t| t < r.xh + w2 + s)
            .saturating_sub(occ.coords_x[l].partition_point(|&t| t <= r.xl - w2 - s));
        let x_segs = ((r.yh - 1).max(r.yl).div_euclid(self.quantum[l][1])
            - r.yl.div_euclid(self.quantum[l][1])
            + 1) as usize;
        let y_lines = occ.coords_y[l]
            .partition_point(|&t| t < r.yh + w2 + s)
            .saturating_sub(occ.coords_y[l].partition_point(|&t| t <= r.yl - w2 - s));
        let y_segs = ((r.xh - 1).max(r.xl).div_euclid(self.quantum[l][0])
            - r.xl.div_euclid(self.quantum[l][0])
            + 1) as usize;
        out.reserve(
            x_lines
                .saturating_mul(x_segs)
                .saturating_add(y_lines.saturating_mul(y_segs)),
        );
        // x_axis = true: vertical lines (`lines_x`/`coords_x`), the
        // band predicate on x, buckets over the y extent at the
        // tracks_y-derived quantum — `rasterize`'s first arm verbatim
        // minus the `Interval`.
        let a = occ.coords_x[l].partition_point(|&t| t <= r.xl - w2 - s);
        let b = occ.coords_x[l].partition_point(|&t| t < r.xh + w2 + s);
        let q = self.quantum[l][1];
        let (lo, hi) = (r.yl.div_euclid(q), (r.yh - 1).max(r.yl).div_euclid(q));
        for i in a..b {
            for seg in lo..=hi {
                out.push(ResKey {
                    layer,
                    x_axis: true,
                    line_idx: i as u32,
                    seg,
                });
            }
        }
        // x_axis = false: horizontal lines, band on y, buckets over x
        // at the tracks_x-derived quantum.
        let a = occ.coords_y[l].partition_point(|&t| t <= r.yl - w2 - s);
        let b = occ.coords_y[l].partition_point(|&t| t < r.yh + w2 + s);
        let q = self.quantum[l][0];
        let (lo, hi) = (r.xl.div_euclid(q), (r.xh - 1).max(r.xl).div_euclid(q));
        for i in a..b {
            for seg in lo..=hi {
                out.push(ResKey {
                    layer,
                    x_axis: false,
                    line_idx: i as u32,
                    seg,
                });
            }
        }
        self.stats.bump(
            |s| match site {
                CellSite::Edge => &s.keys_edge,
                CellSite::Attach => &s.keys_attach,
                CellSite::Write => &s.keys_write,
            },
            (out.len() - emitted_from) as u64,
        );
    }

    /// Read-side mirror of `cells`: emits only the *stored* cells —
    /// the `map` entries inside the same band×bucket window — so
    /// `res_term` pays one `get` per contested cell instead of one
    /// per enumerated cell. Value-identical: every stored value is
    /// ≥1 and absent cells sum to 0, so the deduped `get()` sum is
    /// unchanged. Same `site` census attribution; `keys_*` now
    /// counts nonzero emissions, not grid cells. Never used by the
    /// write path — `cells_sorted`/`demand` must keep enumerating
    /// the full grid or demand could never discover a cell that is
    /// currently empty.
    fn cells_nonzero(
        &self,
        occ: &Occupancy,
        layer: u8,
        r: &RectDbu,
        out: &mut Vec<ResKey>,
        site: CellSite,
    ) {
        self.stats.bump(
            |s| match site {
                CellSite::Edge => &s.cells_edge,
                CellSite::Attach => &s.cells_attach,
                CellSite::Write => &s.cells_write,
            },
            1,
        );
        let emitted_from = out.len();
        let l = layer as usize;
        if l >= self.quantum.len() || l >= occ.coords_x.len() {
            return;
        }
        let (w2, s) = (occ.halfw[l], occ.spc[l]);
        // Per band line, one inclusive `map.range` over the seg
        // window — the (layer, x_axis, line_idx, seg) key order makes
        // each line's bucket span contiguous.
        let scan = |x_axis: bool,
                    coords: &[i32],
                    band_lo: i32,
                    band_hi: i32,
                    q: i32,
                    extent_lo: i32,
                    extent_hi: i32,
                    out: &mut Vec<ResKey>| {
            let a = coords.partition_point(|&t| t <= band_lo - w2 - s);
            let b = coords.partition_point(|&t| t < band_hi + w2 + s);
            let (lo, hi) = (extent_lo.div_euclid(q), (extent_hi - 1).max(extent_lo).div_euclid(q));
            for i in a..b {
                let k0 = ResKey {
                    layer,
                    x_axis,
                    line_idx: i as u32,
                    seg: lo,
                };
                let k1 = ResKey {
                    seg: hi,
                    ..k0
                };
                out.extend(self.map.range(k0..=k1).map(|(k, _)| *k));
            }
        };
        scan(
            true,
            &occ.coords_x[l],
            r.xl,
            r.xh,
            self.quantum[l][1],
            r.yl,
            r.yh,
            out,
        );
        scan(
            false,
            &occ.coords_y[l],
            r.yl,
            r.yh,
            self.quantum[l][0],
            r.xl,
            r.xh,
            out,
        );
        self.stats.bump(
            |s| match site {
                CellSite::Edge => &s.keys_edge,
                CellSite::Attach => &s.keys_attach,
                CellSite::Write => &s.keys_write,
            },
            (out.len() - emitted_from) as u64,
        );
    }

    /// `step · Σ res_hist[cell]` over a deduped key set — the
    /// read-side price term shared by `edge_cost` and
    /// `try_pin_paint`; counts one `get` per key in the census.
    fn res_term(&self, keys: &[ResKey]) -> u32 {
        self.stats.bump(|s| &s.gets, keys.len() as u64);
        let sum = keys
            .iter()
            .fold(0u32, |a, k| a.saturating_add(self.get(k)));
        self.step.saturating_mul(sum)
    }

    /// Accumulate `ns` into the `route_one_net` phase census —
    /// observational only, never read by a routing decision.
    fn phase_add(&self, phase: Phase, ns: u64) {
        self.phase.add(phase, ns);
    }
}

/// Pre-marks every placed cell's macro `obs_rects` as `Obs` (the
/// `drc::geom` source-4 convention: `{Placed, Fixed, Cover}` gate +
/// `orient_rect` + translate, replicated for OBS only), every pin's
/// shapes via `rasterize_pin_marks` — instance pins `ObsPin(own)`
/// (own-free, foreign hard block), io-port rects `Pin(own)` (own
/// free, foreign soft-priced and recorded, hard-blocked on the last
/// iteration) — and every PDN `SPECIALNETS` wire rect and via stack
/// metal as `Obs(u32::MAX)`. Pins without a net and PDN metal get
/// `Obs(u32::MAX)` — immovable blockage with no exempting host:
/// signal routes must hold the `w/2 + s` band off the power grid.
/// io-port rects mark `Pin(own_net)` — a foreign wire inside a
/// port's spacing band is a real emit-time finding (the gcd `met3.2`
/// `req_msg`/`resp_msg` class), so the band is priced, recorded
/// wire-side, and finally walled.
fn premark_obs(db: &DesignDb, tech: &TechDb, occ: &mut Occupancy) {
    premark_marks(db, tech, occ, true);
}

/// `premark_obs` with the io-port `Pin` arm gated by `io_pin_marks`:
/// `false` drops every io-port mark while keeping the fixed walls
/// (`Obs`, `ObsPin`, net-less `Obs(u32::MAX)`, PDN) — the probe
/// occupancy `drt::probe` re-attempts unrouted nets against. A fresh
/// occupancy carries no `Net` marks, and an own `Pin` mark is free to
/// its own net under every verdict, so dropping *all* `Pin` marks is
/// behaviour-identical to dropping only foreign ones.
pub(crate) fn premark_marks(db: &DesignDb, tech: &TechDb, occ: &mut Occupancy, io_pin_marks: bool) {
    // Cell → its instance pins' placed shapes per layer — OBS paint
    // clipped against them keeps a wall only where it is not pin.
    let mut cell_pins: BTreeMap<u32, Vec<(u8, RectDbu)>> = BTreeMap::new();
    for p in 0..db.pin_names.len() {
        let Some(c) = db.pin_cells[p] else {
            continue;
        };
        for (lid, r) in pin_shapes(db, tech, PinId(p as u32)) {
            cell_pins.entry(c.0).or_default().push((lid.0, r));
        }
    }
    for c in 0..db.num_cells() {
        if !matches!(
            db.cell_status[c],
            PlacementStatus::Placed | PlacementStatus::Fixed | PlacementStatus::Cover
        ) {
            continue;
        }
        let mac = &tech.macros[db.cell_macros[c].0 as usize];
        let (cx, cy, orient) = (db.cell_x_dbu[c], db.cell_y_dbu[c], db.cell_orient[c]);
        let place = |r: RectDbu| {
            let r = DesignDb::orient_rect(r, mac.width_dbu, mac.height_dbu, orient);
            RectDbu::new(cx + r.xl, cy + r.yl, cx + r.xh, cy + r.yh)
        };
        let pins = cell_pins.get(&(c as u32));
        for &(lid, r) in mac
            .obs_rects_raw
            .iter()
            .chain(mac.pin_obs_rects.iter())
        {
            if (lid.0 as usize) >= occ.lines_x.len() {
                continue;
            }
            let pr = place(r);
            // OBS clipped against the cell's own pin rects: the
            // pin-area part is already an `ObsPin` mark (own-free to
            // the pin's net), the residual slabs are walls for *every*
            // net, the host's included — real access keeps full
            // `w/2 + s` clearance to non-pin OBS like the delegated
            // routes do. The old whole-cell carve let host wires sit
            // inside the band (the `drc(full)` li-class residual).
            let subs: Vec<RectDbu> = pins
                .map(|ps| {
                    ps.iter()
                        .filter(|&&(pl, _)| pl == lid.0)
                        .map(|&(_, p)| p)
                        .collect()
                })
                .unwrap_or_default();
            for slab in rect_minus(vec![pr], &subs) {
                occ.rasterize(lid.0, &slab, Occupant::Obs(c as u32), None);
            }
        }
    }
    rasterize_pin_marks(db, tech, occ, io_pin_marks);
    // PDN stripes and via stacks: fixed metal every signal net must
    // clear — the emit-time self-DRC measures spacing against these
    // shapes, so the router has to price them.
    for pdn in &db.pdn_nets {
        for &(lid, r) in &pdn.wire_rects {
            if (lid.0 as usize) < occ.lines_x.len() {
                occ.rasterize(lid.0, &r, Occupant::Obs(u32::MAX), None);
            }
        }
        for via in &pdn.vias {
            for (dl, r) in expand_via(via, tech).expect("pdn via resolved at parse") {
                if let DrcLayer::Routing(lid) = dl
                    && (lid.0 as usize) < occ.lines_x.len()
                {
                    occ.rasterize(lid.0, &r, Occupant::Obs(u32::MAX), None);
                }
            }
        }
    }
}

/// Rasterizes every pin's placed shapes with the `premark_obs` mark
/// rule — instance pins `ObsPin(net)`, io-port rects `Pin(net)`,
/// net-less pins `Obs(u32::MAX)`; pins on non-`{Placed, Fixed,
/// Cover}` hosts are skipped. Shared by the router's premark and
/// `pin_overlap_census`'s rebuild so the census measures against
/// exactly the marks the router saw. `io_pin_marks == false` drops
/// the io-port `Pin` arm entirely — the `drt::probe` occupancy.
fn rasterize_pin_marks(db: &DesignDb, tech: &TechDb, occ: &mut Occupancy, io_pin_marks: bool) {
    for p in 0..db.pin_names.len() {
        if let Some(c) = db.pin_cells[p]
            && !matches!(
                db.cell_status[c.0 as usize],
                PlacementStatus::Placed | PlacementStatus::Fixed | PlacementStatus::Cover
            )
        {
            continue;
        }
        let pin = PinId(p as u32);
        let who = match db.pin_nets[p] {
            None => Occupant::Obs(u32::MAX),
            // Instance-pin metal sits inside a hull — foreign wires
            // must wall off it, not soft-price past it; io-port rects
            // live outside hulls and keep the soft `Pin` price (the
            // met3.2 port-band finding class).
            Some(n) if db.pin_cells[p].is_some() => Occupant::ObsPin(n.0),
            Some(n) if io_pin_marks => Occupant::Pin(n.0),
            Some(_) => continue,
        };
        for (lid, r) in pin_shapes(db, tech, pin) {
            if (lid.0 as usize) < occ.lines_x.len() {
                occ.rasterize(lid.0, &r, who, None);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Attach sets
// ---------------------------------------------------------------------------

/// Index range `[a, b)` of `list` entries inside `[lo, hi]` — the
/// `drt::graph` convention, replicated for the projection fallback.
pub(crate) fn covered_range(list: &[i32], lo: i32, hi: i32) -> (usize, usize) {
    (
        list.partition_point(|&t| t < lo),
        list.partition_point(|&t| t <= hi),
    )
}

/// The projection fallback (`docs/e6-drt.md` §7): for each candidate
/// rect `(l, r)` of an escaped pin, the in-region nodes on `l` in the
/// rect's track neighborhood — `ix` and `iy` each within one line of
/// the covered ranges, on at least one covered line. A met2 io-port
/// square holds an x-track but no y-track; the wire that taps it runs
/// along that x-track, so the adjacent-line nodes on it are the
/// connection points. The one-line margin matters: far nodes on a
/// covered line can coincide with *another* pin's attach node, which
/// `absorb_taps` would then claim as a zero-edge connection.
/// Computed on the sorted node order — deterministic, no re-sort.
///
/// Hull confinement: the stub a projected node implies — node → pin
/// rect clamp — is committed metal, so a candidate whose stub would
/// cross an uncovered hull is never admitted (the emit-side check in
/// `route_one_net` is the matching guard). The stub is also scanned
/// against `occ` — premarks only at topo time (`Net` marks cannot
/// exist yet; the live-occupancy recheck is `try_pin_paint`'s) — so
/// a candidate whose only stub crosses a foreign pin/OBS band is
/// rejected here instead of being claimed and dropped at extraction.
fn project_attach(
    g: &NetGraph,
    shapes: &[(LayerId, RectDbu)],
    tracks: &[LayerTracks],
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
    own: u32,
) -> Vec<u32> {
    let mut out = BTreeSet::new();
    for &(lid, r) in shapes {
        let l = lid.0 as usize;
        let Some(lt) = tracks.get(l) else {
            continue;
        };
        let (x0, x1) = covered_range(&lt.tracks_x, r.xl, r.xh);
        let (y0, y1) = covered_range(&lt.tracks_y, r.yl, r.yh);
        if x0 >= x1 && y0 >= y1 {
            continue;
        }
        let xs = x0.saturating_sub(1)..(x1 + 1).min(lt.tracks_x.len());
        let ys = y0.saturating_sub(1)..(y1 + 1).min(lt.tracks_y.len());
        let lo = g.nodes.partition_point(|n| n.layer.0 < lid.0);
        let hi = g.nodes.partition_point(|n| n.layer.0 <= lid.0);
        for (i, n) in g.nodes[lo..hi].iter().enumerate() {
            let covered = (x0..x1).contains(&(n.ix as usize))
                || (y0..y1).contains(&(n.iy as usize));
            if !covered || !xs.contains(&(n.ix as usize)) || !ys.contains(&(n.iy as usize)) {
                continue;
            }
            let (x, y) = (lt.tracks_x[n.ix as usize], lt.tracks_y[n.iy as usize]);
            let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
            if !mask.seg_allowed(cover, lid.0, x, y, cx, cy) {
                continue;
            }
            let v = (lo + i) as u32;
            let mut hits = Vec::new();
            scan_stub(g, tracks, occ, cover, v, lid.0, cx, cy, &mut hits);
            if hits.iter().any(|h| fill_blocked(h, own)) {
                continue;
            }
            out.insert(v);
        }
    }
    out.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Search
// ---------------------------------------------------------------------------

/// A node's absolute coordinates.
fn node_xy(g: &NetGraph, tracks: &[LayerTracks], id: u32) -> (i32, i32) {
    let n = &g.nodes[id as usize];
    let lt = &tracks[n.layer.0 as usize];
    (lt.tracks_x[n.ix as usize], lt.tracks_y[n.iy as usize])
}

/// The preferred axis of `dir` — the direction-to-axis flip: a
/// `Horizontal` layer's preferred edges move along `Axis::X` (riding a
/// `tracks_y` line between consecutive `ix`).
fn pref_axis(dir: LayerDir) -> Axis {
    match dir {
        LayerDir::Horizontal => Axis::X,
        LayerDir::Vertical => Axis::Y,
    }
}

/// Classifies one candidate edge's occupancy hits: `None` = blocked
/// (`Obs` always; foreign `Net` in hard mode), `Some(extra)` = extra
/// cost — `(OCC_PENALTY + hist·HIST_STEP)` per distinct foreign net
/// hit, `Net` and `Pin` pooling into the same set.
///
/// `Obs(cell)` marks block every net, the host's included — access
/// metal must keep full `w/2 + s` clearance to non-pin OBS like the
/// delegated routes do. The old host-cell carve (own-host `Obs`
/// invisible on `mask.carve` layers) is what let own wires sit inside
/// the OBS spacing band; `premark_obs` now scopes the exemption
/// instead: OBS paint inside a pin rect is marked `ObsPin(pin_net)`
/// up front, so what remains as `Obs` never needs carving.
/// `Obs(u32::MAX)` (net-less pin metal, PDN) always blocks.
///
/// `Pin` marks (io-port rects): own free, foreign soft-priced like
/// `Net` — including the hard block on the last iteration. Rip-up
/// cannot move a pin, so the record side is asymmetric instead:
/// `edge_collisions` logs the hit as a *directed* provisional
/// collision and `route_nets` re-queues only the wire net.
/// `ObsPin` marks (instance-pin metal inside hulls): own free,
/// foreign hard-blocked — a soft price there is a Magic
/// subcell-overlap finding the maze cannot otherwise see.
fn hit_verdict(hits: &[Hit], own: u32, hist: u32, hard: bool, mode: OccMode) -> Option<u32> {
    for h in hits {
        match h.iv.who {
            Occupant::Obs(_) => {
                return None;
            }
            Occupant::ObsPin(m) if m != own => {
                return None;
            }
            _ => {}
        }
    }
    if mode == OccMode::Disabled {
        return Some(0);
    }
    let mut foreign: Vec<u32> = Vec::new();
    let mut blocked = false;
    for h in hits {
        let m = match h.iv.who {
            Occupant::Net(m) | Occupant::Pin(m) => {
                blocked |= m != own;
                m
            }
            _ => continue,
        };
        if m != own && !foreign.contains(&m) {
            foreign.push(m);
        }
    }
    if hard && blocked {
        return None;
    }
    Some((OCC_PENALTY + hist * HIST_STEP) * foreign.len() as u32)
}

/// Total traversal cost of one edge in the unified index space
/// (`< E` in-plane, `≥ E` via), or `None` when the edge is blocked.
/// `res_hist`/`keys` carry the per-resource congestion history
/// (`docs/e6-negotiation.md` §2): under `!hard &&
/// OccMode::Enabled && res_hist.pricing()` every non-blocked
/// candidate pays `step · Σ res_hist[cell]` over its committed
/// cells — occupied or not — while iteration 1 (empty map), `step =
/// 0`, `Disabled`, and hard mode skip enumeration entirely, and a
/// `hit_verdict` block returns `None` before any map read.
#[allow(clippy::too_many_arguments)]
fn edge_cost(
    g: &NetGraph,
    tracks: &[LayerTracks],
    tech: &TechDb,
    vias: &ViaTable,
    occ: &Occupancy,
    relax: &[RelaxedVia],
    cover: &PinCover,
    eidx: u32,
    own: u32,
    hist: u32,
    hard: bool,
    mode: OccMode,
    hits: &mut Vec<Hit>,
    res_hist: &ResHist,
    keys: &mut Vec<ResKey>,
) -> Option<u32> {
    hits.clear();
    keys.clear();
    res_hist.stats.bump(|s| &s.ecalls, 1);
    let res_active = !hard && mode == OccMode::Enabled && res_hist.pricing();
    if res_active {
        res_hist.stats.bump(|s| &s.ecalls_res, 1);
    }
    let e_plane = g.edges.len() as u32;
    let v_plane = e_plane + g.via_edges.len() as u32;
    let base;
    if eidx < e_plane {
        let e = &g.edges[eidx as usize];
        let (na, nb) = (&g.nodes[e.a as usize], &g.nodes[e.b as usize]);
        let l = na.layer.0;
        let lt = &tracks[l as usize];
        let (ti, line, c, d) = match e.axis {
            Axis::X => (
                na.iy,
                lt.tracks_y[na.iy as usize],
                lt.tracks_x[na.ix as usize].min(lt.tracks_x[nb.ix as usize]),
                lt.tracks_x[na.ix as usize].max(lt.tracks_x[nb.ix as usize]),
            ),
            Axis::Y => (
                na.ix,
                lt.tracks_x[na.ix as usize],
                lt.tracks_y[na.iy as usize].min(lt.tracks_y[nb.iy as usize]),
                lt.tracks_y[na.iy as usize].max(lt.tracks_y[nb.iy as usize]),
            ),
        };
        base = if e.axis == pref_axis(tech.routing_layers[l as usize].dir) {
            PREF_COST
        } else {
            OFF_AXIS_COST
        };
        let from = hits.len();
        occ.scan_wire(e.axis, l, ti, c, d, hits);
        let w2 = occ.halfw[l as usize];
        let paint = match e.axis {
            Axis::X => RectDbu::new(c, line - w2, d, line + w2),
            Axis::Y => RectDbu::new(line - w2, c, line + w2, d),
        };
        exempt_obs(cover, &paint, hits, from);
        if res_active {
            // The committed rect — `span_rect`, the `± w/2` square
            // endcap `commit_route` rasterizes — never `paint`.
            res_hist.cells_nonzero(
                occ,
                l,
                &span_rect(e.axis, w2, line, c, d),
                keys,
                CellSite::Edge,
            );
        }
    } else {
        let (k, x, y) = if eidx < v_plane {
            let ve = &g.via_edges[(eidx - e_plane) as usize];
            let (x, y) = node_xy(g, tracks, ve.lower);
            (g.nodes[ve.lower as usize].layer.0, x, y)
        } else {
            let rv = &relax[(eidx - v_plane) as usize];
            // The implied stubs are committed metal — scan them like
            // wires; the footprint check below only covers the via's
            // own rect, so an unscanned stub could price/block
            // nothing while colliding for real.
            scan_stub(g, tracks, occ, cover, rv.a, rv.lower, rv.x, rv.y, hits);
            scan_stub(g, tracks, occ, cover, rv.b, rv.lower + 1, rv.x, rv.y, hits);
            if res_active {
                // …and price their committed cells the same way.
                for (n, l) in [(rv.a, rv.lower), (rv.b, rv.lower + 1)] {
                    if let Some(r) = stub_committed_rect(g, tracks, occ, n, l, rv.x, rv.y) {
                        res_hist.cells_nonzero(occ, l, &r, keys, CellSite::Edge);
                    }
                }
            }
            (rv.lower, rv.x, rv.y)
        };
        let pair = &vias.pairs[k as usize];
        let Some(di) = pair.default else {
            return None; // gated at adjacency build — defensive
        };
        let vcand = &vias.candidates[pair.candidates[di as usize] as usize];
        base = VIA_COST;
        for (dl, r) in &vcand.rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            let abs = RectDbu::new(x + r.xl, y + r.yl, x + r.xh, y + r.yh);
            let from = hits.len();
            occ.scan_rect(lid.0, &abs, hits);
            exempt_obs(cover, &abs, hits, from);
            if res_active {
                res_hist.cells_nonzero(occ, lid.0, &abs, keys, CellSite::Edge);
            }
        }
    }
    let mut extra = hit_verdict(hits, own, hist, hard, mode)?;
    if res_active {
        res_hist.stats.bump(|s| &s.edges_priced, 1);
        // Distinct keys across the edge's committed rects — a
        // relaxed via's stub and footprint can share cells.
        keys.sort_unstable();
        keys.dedup();
        extra = extra.saturating_add(res_hist.res_term(keys));
    }
    Some(base.saturating_add(extra))
}

/// Drops the hits added since `from` whose `Obs(c)` spacing does not
/// apply: paint fully inside cell `c`'s own-pin cover *union* merges
/// with the pin on connect (the delegated access stacks sit flush
/// inside the pin rect and Magic reports nothing — the
/// subcell-internal abutment is the cell's own geometry), while any
/// paint outside the pin rects keeps the full `w/2 + s` wall.
/// Union-exact (`rect_covered`): paint spanning joined same-pin
/// sub-rects of one pin exempts just like paint inside a single rect.
fn exempt_obs(cover: &PinCover, paint: &RectDbu, hits: &mut Vec<Hit>, from: usize) {
    let kept: Vec<Hit> = hits[from..]
        .iter()
        .copied()
        .filter(|h| {
            !matches!(h.iv.who, Occupant::Obs(c) if cover.get(&c).is_some_and(|rs| {
                rect_covered(rs, paint)
            }))
        })
        .collect();
    hits.truncate(from);
    hits.extend(kept);
}

/// Scans the wire stub a relaxed via implies between node `n`'s
/// position and the via position `(x, y)` on layer `l` — the
/// transition's real metal outside the via footprint. Each endpoint
/// shares one coordinate with `(x, y)` by construction, so the stub
/// is a single-axis interval (or absent when `n` sits on the via).
#[allow(clippy::too_many_arguments)]
pub(crate) fn scan_stub(
    g: &NetGraph,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    cover: &PinCover,
    n: u32,
    l: u8,
    x: i32,
    y: i32,
    out: &mut Vec<Hit>,
) {
    let (nx, ny) = node_xy(g, tracks, n);
    let node = &g.nodes[n as usize];
    let w2 = occ.halfw[l as usize];
    if nx == x {
        if ny != y {
            let from = out.len();
            occ.scan_wire(Axis::Y, l, node.ix, ny.min(y), ny.max(y), out);
            let paint = RectDbu::new(nx - w2, ny.min(y), nx + w2, ny.max(y));
            exempt_obs(cover, &paint, out, from);
        }
    } else if ny == y {
        let from = out.len();
        occ.scan_wire(Axis::X, l, node.iy, nx.min(x), nx.max(x), out);
        let paint = RectDbu::new(nx.min(x), ny - w2, nx.max(x), ny + w2);
        exempt_obs(cover, &paint, out, from);
    }
}

/// The committed rect of one `RelaxedVia` implied stub leg — node `n`
/// on layer `l` connecting toward the via placement `(x, y)`. Returns
/// the `± w/2` endcapped span `commit_route` rasterizes for the merged
/// stub `WireSeg` — the same rect `span_rect` produces from the leg's
/// `(axis, line, lo, hi)` — or `None` when no leg is drawn: the node
/// sits on the via, or (defensively, `scan_stub` agrees) both
/// coordinates differ.
fn stub_committed_rect(
    g: &NetGraph,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    n: u32,
    l: u8,
    x: i32,
    y: i32,
) -> Option<RectDbu> {
    let (nx, ny) = node_xy(g, tracks, n);
    if (nx == x) == (ny == y) {
        return None;
    }
    let w2 = occ.halfw[l as usize];
    Some(RectDbu::new(
        nx.min(x) - w2,
        ny.min(y) - w2,
        nx.max(x) + w2,
        ny.max(y) + w2,
    ))
}

/// `ResHist::cells` collected into a sorted, deduped `Vec` — the set
/// semantics `demand(h)`'s intersections need, without the per-call
/// `BTreeSet` node churn: the M1 census measured ~140–250 M
/// `ResKey` pushes/iter through this path on picorv32 s4, which is
/// what ratcheted the malloc footprint to 53 GB. `sort_unstable` +
/// `dedup` yields the identical key sequence a `BTreeSet` collect
/// would iterate.
fn cells_sorted(hist: &ResHist, occ: &Occupancy, layer: u8, r: &RectDbu) -> Vec<ResKey> {
    let mut v = Vec::new();
    hist.cells(occ, layer, r, &mut v, CellSite::Write);
    v.sort_unstable();
    v.dedup();
    v
}

/// Sorted-merge intersection of two deduped `ResKey` slices appended
/// to `out` — the `BTreeSet::intersection` + `extend` replacement on
/// the `record_hits` demand path. Cross-stream duplicates are left
/// for the `BTreeSet` demand out-set to dedup, exactly as the old
/// per-hit `d` set's contents were deduped by `demand.extend`.
fn intersect_sorted(out: &mut Vec<ResKey>, a: &[ResKey], b: &[ResKey]) {
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
}

/// `r` expanded by the layer spacing `s` on all four sides — the
/// `⊕ s` of `docs/e6-negotiation.md` §2.2 (`cells` adds the `w/2 + s`
/// band itself; this is *not* `w/2 + s`).
fn rect_expand_s(r: &RectDbu, s: i32) -> RectDbu {
    RectDbu::new(r.xl - s, r.yl - s, r.xh + s, r.yh + s)
}

/// The demand fallback (`docs/e6-negotiation.md` §2.2's boundary
/// case): `scan_rect`/`scan_wire` query lines with inclusive bounds
/// while `rasterize`/`cells` use strict ones, so a hit on a track
/// exactly at the window edge can empty both `demand(h)`
/// intersections. Emits the hit's own scanned line — resolved through
/// `partition_point` on `coords_*` — bucketed over the clamped
/// `[min(lo,hi), max(lo,hi)]` extent (`lo > hi` gap hits included), so
/// every foreign hit records ≥1 key. `Hit.x_axis`/`Hit.line` are used
/// only here; keys otherwise come from shape geometry.
fn fallback_line_keys(hist: &ResHist, occ: &Occupancy, h: &Hit) -> Vec<ResKey> {
    let l = h.layer as usize;
    if l >= hist.quantum.len() || l >= occ.coords_x.len() {
        return Vec::new();
    }
    let coords = if h.x_axis {
        &occ.coords_x[l]
    } else {
        &occ.coords_y[l]
    };
    let line_idx = coords.partition_point(|&t| t < h.line);
    let q = hist.quantum[l][h.x_axis as usize];
    let (a, b) = (h.lo.min(h.hi), h.lo.max(h.hi));
    (a.div_euclid(q)..=(b - 1).max(a).div_euclid(q))
        .map(|seg| ResKey {
            layer: h.layer,
            x_axis: h.x_axis,
            line_idx: line_idx as u32,
            seg,
        })
        .collect()
}

/// A committed rect's projected cell set — plain and `⊕ s` expanded,
/// the two terms `demand(h)` intersects on each side. Sorted, deduped
/// `Vec`s (`cells_sorted`) — merge-intersected, never `BTreeSet`.
type CellPair = (Vec<ResKey>, Vec<ResKey>);

/// `(layer, xl, yl, xh, yh)` of a foreign committed rect → its
/// `CellPair` — the `record_hits` foreign-bbox cache (`measurement.md`
/// §5 fallback a).
type CellPairCache = HashMap<(u8, i32, i32, i32, i32), CellPair>;

/// The write-side context `record_hits` needs beyond its collision
/// outputs: the occupancy (per-layer geometry + spacing for `⊕ s`),
/// the history store (the `enabled()` gate and `cells`), and the
/// iteration's demand out-set — bundled so `record_hits` does not
/// grow three parameters.
struct ResCtx<'a> {
    occ: &'a Occupancy,
    hist: &'a ResHist,
    demand: &'a mut BTreeSet<ResKey>,
}

/// Records every foreign spacing hit of one committed-edge scan as a
/// provisional `Collision`, and — under `OccMode::Enabled` with a live
/// `ResHist` — accumulates the hit's `demand(h)` cells into
/// `rctx.demand` (`docs/e6-negotiation.md` §2.2). `Net` hits go to
/// `out` deduped on `(a, b, layer, line, lo, hi)` — `a < b`
/// canonically. `Pin` hits go to `out_pins` *directed* — `a` is
/// always the committing (wire) net, `b` the pin's owning net: the
/// wire is the only movable party, so `route_nets` re-queues `a`
/// alone. `ObsPin` stays unrecorded (already a hard block — a hit
/// means the edge was never committed, or a bug). `own_rect` is the
/// committing probe's committed rect on `layer` — the `span_rect` of
/// a wire/stub probe, the placed via rect of a `ViaFp` arm. Returns
/// `true` iff ≥1 foreign `Net`/`Pin` hit was seen — the commit-loop
/// displacer signal (`docs/e6-negotiation.md` §2.4).
#[allow(clippy::too_many_arguments)]
fn record_hits(
    layer: LayerId,
    hits: &[Hit],
    own: NetId,
    own_rect: RectDbu,
    out: &mut BTreeSet<Collision>,
    out_pins: &mut BTreeSet<Collision>,
    rctx: &mut ResCtx<'_>,
) -> bool {
    // The committing probe's cell sets, computed lazily on the first
    // foreign hit — most probes record none.
    let mut own_cells: Option<CellPair> = None;
    // Foreign committed rects recur across the hits of one scan (the
    // same wire is met on several lines) — cache their cell sets for
    // the call (`measurement.md` §5 fallback a: picorv32 `commit=`
    // measured >2× base without it).
    let mut fcache: CellPairCache = HashMap::new();
    // Per-hit `demand(h)` scratch — reused across the hits of this
    // call (`clear` keeps capacity); the old per-hit `BTreeSet` was
    // ~400 K transient allocs/iter on picorv32 s4.
    let mut d: Vec<ResKey> = Vec::new();
    let mut saw = false;
    for h in hits {
        let m = match h.iv.who {
            Occupant::Net(m) | Occupant::Pin(m) if m != own.0 => m,
            _ => continue,
        };
        rctx.hist.stats.bump(|s| &s.fhits, 1);
        saw = true;
        match h.iv.who {
            Occupant::Net(_) => {
                out.insert(Collision {
                    a: NetId(own.0.min(m)),
                    b: NetId(own.0.max(m)),
                    layer,
                    line: h.line,
                    lo: h.lo,
                    hi: h.hi,
                });
            }
            _ => {
                out_pins.insert(Collision {
                    a: own,
                    b: NetId(m),
                    layer,
                    line: h.line,
                    lo: h.lo,
                    hi: h.hi,
                });
            }
        }
        if !rctx.hist.enabled() {
            continue;
        }
        let s = rctx.occ.spc[h.layer as usize];
        let (own_plain, own_spc) = own_cells.get_or_insert_with(|| {
            (
                cells_sorted(rctx.hist, rctx.occ, layer.0, &own_rect),
                cells_sorted(rctx.hist, rctx.occ, layer.0, &rect_expand_s(&own_rect, s)),
            )
        });
        let foreign = hit_bbox(h);
        let f = fcache
            .entry((h.layer, foreign.xl, foreign.yl, foreign.xh, foreign.yh))
            .or_insert_with(|| {
                (
                    cells_sorted(rctx.hist, rctx.occ, h.layer, &foreign),
                    cells_sorted(rctx.hist, rctx.occ, h.layer, &rect_expand_s(&foreign, s)),
                )
            });
        let (f_plain, f_spc) = (&f.0, &f.1);
        // demand(h) = (own ⊕ s ∩ foreign) ∪ (own ∩ foreign ⊕ s) —
        // symmetric pressure so a re-routed foreign net pays history
        // on its own track cells too; the fallback covers hits whose
        // line sits exactly at the strict window edge.
        d.clear();
        intersect_sorted(&mut d, own_spc, f_plain);
        intersect_sorted(&mut d, own_plain, f_spc);
        if d.is_empty() {
            rctx.demand.extend(fallback_line_keys(rctx.hist, rctx.occ, h));
        } else {
            rctx.demand.extend(d.drain(..));
        }
    }
    saw
}

/// One committed paint's commit-time collision scan, its parameters
/// resolved at extraction (`edge_probe`/`attach_probes`) while the
/// attempt's rebuilt `NetGraph`/`NetAdj` are still live — the commit
/// pass replays these against live occupancy with no graph
/// reference. Order mirrors the per-edge `record` sequence
/// `edge_collisions` produced exactly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum EdgeProbe {
    /// `scan_wire(axis, l, ti, c, d)` then `record(l)` — the in-plane
    /// `g.edges` arm.
    Wire {
        axis: Axis,
        l: u8,
        ti: u32,
        c: i32,
        d: i32,
    },
    /// `scan_wire` + `exempt_obs(paint)` then `record(l)` — one
    /// `scan_stub` leg of a relaxed via or an attach stub (committed
    /// metal on the endpoint's layer).
    Stub {
        axis: Axis,
        l: u8,
        ti: u32,
        c: i32,
        d: i32,
        paint: RectDbu,
    },
    /// `scan_rect` per routing rect of the pair default then
    /// `record(lid)` — a strict via edge, a relaxed via's head, or an
    /// attach arc's via plate.
    ViaFp { k: u8, x: i32, y: i32 },
    /// `scan_rect` + `exempt_obs(paint)` then `record(l)` — an
    /// arbitrary committed rect: a `close_self_spacing`/`close_voids`
    /// fill. Mirrors `fill_admitted`'s occupancy sequence verbatim —
    /// `rect_allowed` is a mask question probes never re-ask (the
    /// fill already passed it at commit).
    Rect { l: u8, r: RectDbu },
}

/// Resolves one used edge's commit-time collision scan into
/// `EdgeProbe`s — the parameter computation of the old
/// `edge_collisions`, moved to extraction.
fn edge_probe(
    g: &NetGraph,
    tracks: &[LayerTracks],
    relax: &[RelaxedVia],
    occ: &Occupancy,
    eidx: u32,
    out: &mut Vec<EdgeProbe>,
) {
    let e_plane = g.edges.len() as u32;
    let v_plane = e_plane + g.via_edges.len() as u32;
    if eidx < e_plane {
        let e = &g.edges[eidx as usize];
        let (na, nb) = (&g.nodes[e.a as usize], &g.nodes[e.b as usize]);
        let l = na.layer.0;
        let lt = &tracks[l as usize];
        let (ti, c, d) = match e.axis {
            Axis::X => (
                na.iy,
                lt.tracks_x[na.ix as usize].min(lt.tracks_x[nb.ix as usize]),
                lt.tracks_x[na.ix as usize].max(lt.tracks_x[nb.ix as usize]),
            ),
            Axis::Y => (
                na.ix,
                lt.tracks_y[na.iy as usize].min(lt.tracks_y[nb.iy as usize]),
                lt.tracks_y[na.iy as usize].max(lt.tracks_y[nb.iy as usize]),
            ),
        };
        out.push(EdgeProbe::Wire {
            axis: e.axis,
            l,
            ti,
            c,
            d,
        });
    } else if eidx < v_plane {
        let ve = &g.via_edges[(eidx - e_plane) as usize];
        let (x, y) = node_xy(g, tracks, ve.lower);
        out.push(EdgeProbe::ViaFp {
            k: g.nodes[ve.lower as usize].layer.0,
            x,
            y,
        });
    } else {
        let rv = &relax[(eidx - v_plane) as usize];
        // Stubs are committed metal — same miss class as in
        // `edge_cost`. `scan_stub`'s geometry is resolved per
        // endpoint leg, in the same (lower, upper) record order.
        for n in [rv.a, rv.b] {
            stub_probe(g, tracks, occ, n, rv.x, rv.y, out);
        }
        out.push(EdgeProbe::ViaFp {
            k: rv.lower,
            x: rv.x,
            y: rv.y,
        });
    }
}

/// Resolves one node→point stub leg into an `EdgeProbe::Stub` —
/// `scan_stub`'s geometry verbatim, without the occupancy touch:
/// node `n`'s position must share one coordinate with `(x, y)` (the
/// relaxed-via position or an attach clamp point), and the stub is
/// the single-axis interval between them on `n`'s own layer.
fn stub_probe(
    g: &NetGraph,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    n: u32,
    x: i32,
    y: i32,
    out: &mut Vec<EdgeProbe>,
) {
    let (nx, ny) = node_xy(g, tracks, n);
    let node = &g.nodes[n as usize];
    let l = node.layer.0;
    let w2 = occ.halfw[l as usize];
    if nx == x {
        if ny != y {
            out.push(EdgeProbe::Stub {
                axis: Axis::Y,
                l,
                ti: node.ix,
                c: ny.min(y),
                d: ny.max(y),
                paint: RectDbu::new(nx - w2, ny.min(y), nx + w2, ny.max(y)),
            });
        }
    } else if ny == y {
        out.push(EdgeProbe::Stub {
            axis: Axis::X,
            l,
            ti: node.iy,
            c: nx.min(x),
            d: nx.max(x),
            paint: RectDbu::new(nx.min(x), ny - w2, nx.max(x), ny + w2),
        });
    }
}

/// Resolves the attach/closure paint committed after
/// `ClosureResult::Done` into `EdgeProbe`s — `Proj` stubs through
/// `stub_probe` at the same clamp point `try_pin_paint` hard-checked,
/// `Access` arcs as `ViaFp` + upper stub (the via plate and stub
/// scans `try_pin_paint` ran), and each accepted fill as `Rect`.
/// Reads only surviving `elem` entries and `fills`: a `Reject` clears
/// `elem[pin]` before this runs, so a rejected candidate leaves zero
/// probes — and `stub_blocked` nets never reach here (`Failed`
/// returns first).
#[allow(clippy::too_many_arguments)]
fn attach_probes(
    db: &DesignDb,
    tech: &TechDb,
    g: &NetGraph,
    topo: &NetTopo,
    tracks: &[LayerTracks],
    occ: &Occupancy,
    elem: &[Option<AttachElem>],
    fills: &[(LayerId, RectDbu)],
    out: &mut Vec<EdgeProbe>,
) {
    for (pi, e) in elem.iter().enumerate() {
        match *e {
            Some(AttachElem::Proj(si, v)) => {
                let pin = g.pin_nodes[pi].0;
                let shapes = pin_shapes(db, tech, pin);
                let &(_, r) = &shapes[si];
                let (x, y) = node_xy(g, tracks, v);
                let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
                stub_probe(g, tracks, occ, v, cx, cy, out);
            }
            Some(AttachElem::Access(ai)) => {
                let av = &topo.access[pi][ai];
                out.push(EdgeProbe::ViaFp {
                    k: av.lower,
                    x: av.x,
                    y: av.y,
                });
                stub_probe(g, tracks, occ, av.b, av.x, av.y, out);
            }
            _ => {}
        }
    }
    for &(lid, r) in fills {
        out.push(EdgeProbe::Rect { l: lid.0, r });
    }
}

/// Replays resolved `EdgeProbe`s against live occupancy at commit —
/// the same scans `edge_collisions` ran, in the same order, so the
/// provisional-collision sets are byte-identical. Each probe's
/// committed rect (`span_rect` for wire/stub arms — resolved through
/// `coords_*`, never the un-endcapped `paint`; the placed via rect
/// for `ViaFp`) feeds `record_hits`' `demand(h)` accumulation into
/// `demand` — empty under `res.step == 0` or `OccMode::Disabled`
/// (the caller never invokes this then). Returns `true` iff `own`
/// recorded ≥1 foreign `Net`/`Pin` hit across all probes — the
/// commit-loop displacer signal (`docs/e6-negotiation.md` §2.4).
#[allow(clippy::too_many_arguments)]
fn probe_collisions(
    occ: &Occupancy,
    vias: &ViaTable,
    cover: &PinCover,
    probes: &[EdgeProbe],
    own: NetId,
    out: &mut BTreeSet<Collision>,
    out_pins: &mut BTreeSet<Collision>,
    hits: &mut Vec<Hit>,
    res: &ResHist,
    demand: &mut BTreeSet<ResKey>,
) -> bool {
    let mut hit = false;
    let mut rctx = ResCtx {
        occ,
        hist: res,
        demand,
    };
    // The probe's line coordinate — `ti` indexes `coords_*` exactly
    // like `scan_wire`'s window (`Axis::X` rides `coords_y`,
    // `Axis::Y` `coords_x`).
    let line_coord = |axis: Axis, l: u8, ti: u32| -> i32 {
        let (coords, l) = match axis {
            Axis::X => (&occ.coords_y, l),
            Axis::Y => (&occ.coords_x, l),
        };
        coords[l as usize][ti as usize]
    };
    for p in probes {
        match *p {
            EdgeProbe::Wire { axis, l, ti, c, d } => {
                hits.clear();
                occ.scan_wire(axis, l, ti, c, d, hits);
                let own_rect = span_rect(axis, occ.halfw[l as usize], line_coord(axis, l, ti), c, d);
                hit |= record_hits(LayerId(l), hits, own, own_rect, out, out_pins, &mut rctx);
            }
            EdgeProbe::Stub {
                axis,
                l,
                ti,
                c,
                d,
                paint,
            } => {
                hits.clear();
                occ.scan_wire(axis, l, ti, c, d, hits);
                exempt_obs(cover, &paint, hits, 0);
                let own_rect = span_rect(axis, occ.halfw[l as usize], line_coord(axis, l, ti), c, d);
                hit |= record_hits(LayerId(l), hits, own, own_rect, out, out_pins, &mut rctx);
            }
            EdgeProbe::ViaFp { k, x, y } => {
                let pair = &vias.pairs[k as usize];
                let Some(di) = pair.default else {
                    continue;
                };
                let cand = &vias.candidates[pair.candidates[di as usize] as usize];
                for (dl, r) in &cand.rects {
                    let DrcLayer::Routing(lid) = dl else {
                        continue;
                    };
                    let shift = RectDbu::new(x + r.xl, y + r.yl, x + r.xh, y + r.yh);
                    hits.clear();
                    occ.scan_rect(lid.0, &shift, hits);
                    hit |= record_hits(*lid, hits, own, shift, out, out_pins, &mut rctx);
                }
            }
            EdgeProbe::Rect { l, r } => {
                hits.clear();
                occ.scan_rect(l, &r, hits);
                exempt_obs(cover, &r, hits, 0);
                // The fill rect *is* the committed shape — fills commit
                // `r` verbatim, so `cells` prices it directly with no
                // endcap transform.
                hit |= record_hits(LayerId(l), hits, own, r, out, out_pins, &mut rctx);
            }
        }
    }
    hit
}

/// A via transition synthesized by the maze outside the strict
/// shared-crossing rule: a real via only needs a *preferred*-track
/// crossing — the vertical layer's x-track and the horizontal layer's
/// y-track — but graph nodes live on same-layer crossings, which for
/// li1–met1 coincide only every 7820 DBU and leave whole pin areas
/// with no via edge at all. `a` is the lower node the edge hangs on;
/// `b` the nearest in-region upper node on the chosen track line;
/// `(x, y)` the true via position used for the footprint scan
/// (`docs/e6-drt.md` §7 records the model change).
#[derive(Clone, Copy, Debug)]
struct RelaxedVia {
    a: u32,
    b: u32,
    x: i32,
    y: i32,
    lower: u8,
}

/// Up to `n` elements of `xs` (key-sorted ascending) nearest `v`,
/// nearest first — a bounded candidate list for the relaxed-via
/// confinement probe.
fn nearest_k<T: Copy>(xs: &[T], key: impl Fn(T) -> i32, v: i32, n: usize) -> Vec<T> {
    let p = xs.partition_point(|&x| key(x) < v);
    let (mut a, mut b) = (p, p);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let la = a.checked_sub(1).map_or(i32::MAX, |i| v - key(xs[i]));
        let lb = xs.get(b).map_or(i32::MAX, |&x| key(x) - v);
        if la == i32::MAX && lb == i32::MAX {
            break;
        }
        if la <= lb {
            a -= 1;
            out.push(xs[a]);
        } else {
            out.push(xs[b]);
            b += 1;
        }
    }
    out
}

/// Up to `n` indices into sorted `list` nearest `v`, nearest first.
fn nearest_idx(list: &[i32], v: i32, n: usize) -> Vec<u32> {
    let p = list.partition_point(|&t| t < v);
    let (mut a, mut b) = (p, p);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let la = a.checked_sub(1).map_or(i32::MAX, |i| v - list[i]);
        let lb = list.get(b).map_or(i32::MAX, |&t| t - v);
        if la == i32::MAX && lb == i32::MAX {
            break;
        }
        if la <= lb {
            a -= 1;
            out.push(a as u32);
        } else {
            out.push(b as u32);
            b += 1;
        }
    }
    out
}

/// layer → line → sorted in-region node indices (`layer_line_maps`'s
/// pair).
type LineNodes = Vec<BTreeMap<u32, Vec<u32>>>;

/// layer → line → sorted in-region node indices: `iy → [ix]` for
/// horizontal landings, `ix → [iy]` for vertical.
fn layer_line_maps(g: &NetGraph, nl: usize) -> (LineNodes, LineNodes) {
    let mut lines_h: LineNodes = vec![BTreeMap::new(); nl];
    let mut lines_v: LineNodes = vec![BTreeMap::new(); nl];
    for n in &g.nodes {
        let l = n.layer.0 as usize;
        lines_h[l].entry(n.iy).or_default().push(n.ix);
        lines_v[l].entry(n.ix).or_default().push(n.iy);
    }
    (lines_h, lines_v)
}

/// Per-net relaxed via edges: for every node `v` on routing layer `k`
/// (with `k + 1` still a routing layer and `pairs[k].default` set —
/// a `ViaGap` pair emits none), up to `RELAX_K` confined edges to
/// layer `k + 1`.
///
/// Upper `Horizontal` ⇒ the via sits at `(v.x, upper.ty[jy])` with
/// `jy` the upper y-track nearest `v.y`, and `b` is the in-region
/// upper node on that line nearest `v.x`. Upper `Vertical` mirrors it:
/// `(upper.tx[jx], v.y)`, `b` on that x-line nearest `v.y`. The true
/// position is always on both layers' preferred wires; the hang node
/// is the same wire a track step away at most. Emitted in node order —
/// deterministic; parallel strict/relaxed edges are left alone (the
/// search takes the cheaper, extraction dedupes the placement).
///
/// Hull confinement: a strict `ViaEdge` sits on two surviving nodes,
/// but a relaxed position/stubs can paint metal a strict node could
/// not — the position must be legal on both layers, each implied stub
/// must stay inside the net's own pin rects on masked layers, and
/// every via rect on a masked layer must fit inside one pin rect.
fn relaxed_vias(
    g: &NetGraph,
    tech: &TechDb,
    tracks: &[LayerTracks],
    vias: &ViaTable,
    mask: &HullMask,
    cover: &PinCover,
) -> Vec<RelaxedVia> {
    let nl = tracks.len();
    let (lines_h, lines_v) = layer_line_maps(g, nl);
    // Pairs arrive sorted — nodes enumerate (layer, ix, iy) ascending.
    let node_id = |l: u8, ix: u32, iy: u32| -> u32 {
        let lo = g
            .nodes
            .partition_point(|n| (n.layer.0, n.ix, n.iy) < (l, ix, iy));
        debug_assert!(
            lo < g.nodes.len() && {
                let n = &g.nodes[lo];
                n.layer.0 == l && n.ix == ix && n.iy == iy
            }
        );
        lo as u32
    };
    let mut out = Vec::new();
    let mut scratch = Vec::new();
    for (i, n) in g.nodes.iter().enumerate() {
        let k = n.layer.0 as usize;
        if k + 1 >= nl {
            continue;
        }
        let Some(di) = vias.pairs[k].default else {
            continue;
        };
        let lt = &tracks[k];
        let up = &tracks[k + 1];
        let (x, y) = (lt.tracks_x[n.ix as usize], lt.tracks_y[n.iy as usize]);
        let lower = n.layer.0;
        let vcand = &vias.candidates[vias.pairs[k].candidates[di as usize] as usize];
        // Candidate (via position, b) pairs nearest-first, bounded —
        // on a masked layer the nearest track can sit outside a
        // narrow pin corridor while the next one over lands inside
        // it, so the first *confined* candidates win rather than the
        // unconditionally nearest. Up to `RELAX_K` are kept as
        // separate arcs: a pocket whose sole escape position fails
        // `w/2 + s` against sibling `ObsPin` metal stays `NoPath`
        // under a singleton, while another confined position clears
        // (the `_300_/A2` class). Unmasked layers answer `true` at
        // once, so the enumeration cost only appears where the mask
        // actually filters.
        let confined = |scratch: &mut Vec<u32>, vx: i32, vy: i32, bx: i32, by: i32| {
            mask.point_allowed(cover, scratch, lower, vx, vy)
                && mask.point_allowed(cover, scratch, lower + 1, vx, vy)
                && mask.seg_allowed(cover, lower, x, y, vx, vy)
                && mask.seg_allowed(cover, lower + 1, vx, vy, bx, by)
                && vcand.rects.iter().all(|(dl, r)| {
                    let DrcLayer::Routing(lid) = dl else {
                        return true;
                    };
                    mask.rect_allowed(
                        cover,
                        lid.0,
                        &RectDbu::new(vx + r.xl, vy + r.yl, vx + r.xh, vy + r.yh),
                    )
                })
        };
        const RELAX_K: usize = 3;
        let mut found: Vec<(i32, i32, u32, u32)> = Vec::new();
        match tech.routing_layers[k + 1].dir {
            LayerDir::Horizontal => 'enough: {
                for jy in nearest_idx(&up.tracks_y, y, 4) {
                    let Some(ixs) = lines_h[k + 1].get(&jy) else {
                        continue;
                    };
                    let vy = up.tracks_y[jy as usize];
                    for jx in nearest_k(ixs, |jx| up.tracks_x[jx as usize], x, 3) {
                        let bx = up.tracks_x[jx as usize];
                        if confined(&mut scratch, x, vy, bx, vy) {
                            found.push((x, vy, jx, jy));
                            if found.len() >= RELAX_K {
                                break 'enough;
                            }
                        }
                    }
                }
            }
            LayerDir::Vertical => 'enough: {
                for jx in nearest_idx(&up.tracks_x, x, 4) {
                    let Some(iys) = lines_v[k + 1].get(&jx) else {
                        continue;
                    };
                    let vx = up.tracks_x[jx as usize];
                    for jy in nearest_k(iys, |jy| up.tracks_y[jy as usize], y, 3) {
                        let by = up.tracks_y[jy as usize];
                        if confined(&mut scratch, vx, y, vx, by) {
                            found.push((vx, y, jx, jy));
                            if found.len() >= RELAX_K {
                                break 'enough;
                            }
                        }
                    }
                }
            }
        }
        for (vx, vy, bix, biy) in found {
            out.push(RelaxedVia {
                a: i as u32,
                b: node_id((k + 1) as u8, bix, biy),
                x: vx,
                y: vy,
                lower,
            });
        }
    }
    out
}

/// One pin-anchored access candidate — the delegated router's model
/// (`design/pin-access.md`): a `lower→lower+1` via at `(x, y)` whose
/// plate on the pin shape's own layer sits fully inside the pin rect
/// (connectivity to the pin's metal, plus the subcell-boundary rule),
/// reached from node `b` by the single-axis stub `b ↔ (x, y)` on
/// `lower + 1` — `b` shares the position's line by construction.
/// `b` joins the pin's attach set so the wave can claim it; the paint
/// — via + upper stub — is committed at extraction after a live
/// occupancy check, and only when the pin has no already-painted
/// entry.
struct AccessVia {
    x: i32,
    y: i32,
    lower: u8,
    b: u32,
}

/// Per member pin (`pin_nodes` order): confined pin-anchored access
/// candidates on the pin's masked-layer shapes. A pin rect that holds
/// no via-capable track crossing is otherwise a graph island — the
/// grown cover used to bridge it by letting masked-layer paint
/// overrun the rect, which is exactly the `drc(full)` residual; the
/// off-track candidate lands the whole access stack inside the raw
/// rect instead (all 884 delegated mcons sit inside their pin rects).
///
/// Probe space per shape: up to `ACCESS_K` positions — on a
/// `Horizontal` upper, the position shares an upper y-track and its
/// x runs free inside the plate-fit range (edge fits first, matching
/// the delegated right-edge choice); `Vertical` mirrors. Each
/// candidate's `b` is the nearest surviving upper node on that line;
/// positions are confinement-checked (point, stub, every masked via
/// rect) at generation and occupancy-checked at extraction.
#[allow(clippy::too_many_arguments)]
fn access_vias(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
) -> Vec<Vec<AccessVia>> {
    const ACCESS_K: usize = 8;
    /// A4: upper-line fan-out — index steps past the block of lines
    /// inside the pin's projection (the `relaxed_vias` L-corridor
    /// reach); the stub stays axis-aligned.
    const B_EXT: u32 = 2;
    let nl = tracks.len();
    let (lines_h, lines_v) = layer_line_maps(g, nl);
    let node_id = |l: u8, ix: u32, iy: u32| -> u32 {
        g.nodes.partition_point(|n| (n.layer.0, n.ix, n.iy) < (l, ix, iy)) as u32
    };
    let mut out: Vec<Vec<AccessVia>> = (0..g.pin_nodes.len()).map(|_| Vec::new()).collect();
    let mut scratch = Vec::new();
    for (pi, &(pin, _)) in g.pin_nodes.iter().enumerate() {
        if db.pin_cells[pin.0 as usize].is_none() {
            continue; // io-port rects live outside every hull
        }
        // Per-layer pin shapes merged into overlap-connected
        // components (A1: the plate-fit test is against a component's
        // union, not one sub-rect — a plate spanning joined same-pin
        // rects is the delegated 65-partial class).
        let mut by_layer: BTreeMap<u8, Vec<RectDbu>> = BTreeMap::new();
        for (lid, r) in pin_shapes(db, tech, pin) {
            by_layer.entry(lid.0).or_default().push(r);
        }
        let mut seen: BTreeSet<(u8, i32, i32, u32)> = BTreeSet::new();
        for (l8, rects) in by_layer {
            let k = l8 as usize;
            let lid = LayerId(l8);
            if k + 1 >= nl || !mask.masked(l8) {
                continue;
            }
            let Some(di) = vias.pairs[k].default else {
                continue;
            };
            // The emitted footprint (A2): candidates widen the *probe*
            // enumeration, but placement always drops `default` —
            // confined() prices exactly what emit paints.
            let vcand = &vias.candidates[vias.pairs[k].candidates[di as usize] as usize];
            let Some(dvr) = vcand.rects.iter().find_map(|(dl, vr)| {
                matches!(dl, DrcLayer::Routing(l2) if *l2 == lid).then_some(vr)
            }) else {
                continue;
            };
            let up = &tracks[k + 1];
            let pitch = tech.routing_layers[k].pitch_dbu.max(1);
            for comp in rect_components(&rects) {
                let cb = comp_bbox(&comp);
                // Contact range: the plate at (x,y) touches pin metal —
                // strict-superset of the per-candidate fit ranges.
                let (cx0, cx1) = (cb.xl - dvr.xh, cb.xh - dvr.xl);
                let (cy0, cy1) = (cb.yl - dvr.yh, cb.yh - dvr.yl);
                if cx0 > cx1 || cy0 > cy1 {
                    continue;
                }
                // Free-axis probes (A2 + A3): every candidate's
                // per-sub-rect edge fits, contact-range midpoints and
                // in-range upper tracks, plus a half-pitch raster —
                // DBU-fine where the range is smaller.
                let mut xs: BTreeSet<i32> = BTreeSet::new();
                let mut ys: BTreeSet<i32> = BTreeSet::new();
                for &ci in &vias.pairs[k].candidates {
                    let cand = &vias.candidates[ci as usize];
                    let Some(vr) = cand.rects.iter().find_map(|(dl, vr)| {
                        matches!(dl, DrcLayer::Routing(l2) if *l2 == lid).then_some(vr)
                    }) else {
                        continue;
                    };
                    let (x0, x1) = (cb.xl - vr.xh, cb.xh - vr.xl);
                    let (y0, y1) = (cb.yl - vr.yh, cb.yh - vr.yl);
                    if x0 > x1 || y0 > y1 {
                        continue;
                    }
                    for r in &comp {
                        xs.extend([r.xl - vr.xl, r.xh - vr.xh]);
                        ys.extend([r.yl - vr.yl, r.yh - vr.yh]);
                    }
                    xs.insert((x0 + x1) / 2);
                    ys.insert((y0 + y1) / 2);
                    xs.extend(up.tracks_x.iter().copied().filter(|&t| t >= x0 && t <= x1));
                    ys.extend(up.tracks_y.iter().copied().filter(|&t| t >= y0 && t <= y1));
                    for (lo, hi, set) in [(x0, x1, &mut xs), (y0, y1, &mut ys)] {
                        let span = hi - lo;
                        if span <= 0 {
                            continue;
                        }
                        let step = (pitch / 2).min(span).max(1);
                        let mut t = lo;
                        while t <= hi {
                            set.insert(t);
                            t += step;
                        }
                        set.insert(hi);
                    }
                }
                let (mx, my) = ((cx0 + cx1) / 2, (cy0 + cy1) / 2);
                let mut xprobes: Vec<i32> = xs.into_iter().collect();
                let mut yprobes: Vec<i32> = ys.into_iter().collect();
                xprobes.sort_by_key(|&t| ((t - mx).abs(), t));
                yprobes.sort_by_key(|&t| ((t - my).abs(), t));
                // Connectivity: the emitted (default) lower plate must
                // touch the component's pin metal — confinement alone
                // does not imply it once probes range past the strict
                // fit range.
                let touches_pin = |vx: i32, vy: i32| {
                    let pl = RectDbu::new(vx + dvr.xl, vy + dvr.yl, vx + dvr.xh, vy + dvr.yh);
                    comp.iter().any(|r| overlaps_closed(&pl, r))
                };
                // Confinement (mask) + first-iteration occupancy: a
                // candidate whose paint already collides is never an
                // attach point — that would be a false-claim waiting
                // for extraction. `Net`/`Pin` marks can't exist yet
                // (topo build predates commits) but the check stays
                // uniform with the extraction guard.
                let own = g.net.0;
                let confined = |scratch: &mut Vec<u32>, vx: i32, vy: i32, b: u32| {
                    if !(touches_pin(vx, vy)
                        && mask.point_allowed(cover, scratch, l8, vx, vy)
                        && mask.point_allowed(cover, scratch, l8 + 1, vx, vy)
                        && vcand.rects.iter().all(|(dl, vr)| {
                            let DrcLayer::Routing(l2) = dl else {
                                return true;
                            };
                            mask.rect_allowed(
                                cover,
                                l2.0,
                                &RectDbu::new(vx + vr.xl, vy + vr.yl, vx + vr.xh, vy + vr.yh),
                            )
                        }))
                    {
                        return false;
                    }
                    let mut hits = Vec::new();
                    for (dl, vr) in &vcand.rects {
                        let DrcLayer::Routing(l2) = dl else {
                            continue;
                        };
                        let paint = RectDbu::new(vx + vr.xl, vy + vr.yl, vx + vr.xh, vy + vr.yh);
                        let from = hits.len();
                        occ.scan_rect(l2.0, &paint, &mut hits);
                        exempt_obs(cover, &paint, &mut hits, from);
                    }
                    scan_stub(g, tracks, occ, cover, b, l8 + 1, vx, vy, &mut hits);
                    !hits.iter().any(|h| match h.iv.who {
                        Occupant::Obs(_) => true,
                        Occupant::ObsPin(m) | Occupant::Net(m) | Occupant::Pin(m) => m != own,
                    })
                };
                // Upper lines inside the contact range, extended ±B_EXT
                // index steps (A4): ordered by distance to the range
                // midpoint, in-range lines first by construction.
                let line_ixs = |trks: &[i32], lo: i32, hi: i32| -> Vec<u32> {
                    let n = trks.len() as u32;
                    let ja = trks.partition_point(|&t| t < lo) as u32;
                    let jb = trks.partition_point(|&t| t <= hi) as u32;
                    (ja.saturating_sub(B_EXT)..(jb + B_EXT).min(n)).collect()
                };
                match tech.routing_layers[k + 1].dir {
                    LayerDir::Horizontal => {
                        let mut jys = line_ixs(&up.tracks_y, cy0, cy1);
                        jys.sort_by_key(|&jy| {
                            (
                                (up.tracks_y[jy as usize] - my).abs(),
                                up.tracks_y[jy as usize],
                            )
                        });
                        'enough: for jy in jys {
                            let vy = up.tracks_y[jy as usize];
                            let Some(ixs) = lines_h[k + 1].get(&jy) else {
                                continue;
                            };
                            for &vx in &xprobes {
                                if vx < cx0 || vx > cx1 {
                                    continue;
                                }
                                for jx in
                                    nearest_k(ixs, |jx| up.tracks_x[jx as usize], vx, 4)
                                {
                                    let bx = up.tracks_x[jx as usize];
                                    if !mask
                                        .seg_allowed(cover, l8 + 1, vx, vy, bx, vy)
                                    {
                                        continue;
                                    }
                                    let b = node_id(l8 + 1, jx, jy);
                                    if confined(&mut scratch, vx, vy, b)
                                        && seen.insert((l8, vx, vy, b))
                                    {
                                        out[pi].push(AccessVia {
                                            x: vx,
                                            y: vy,
                                            lower: l8,
                                            b,
                                        });
                                        if out[pi].len() >= ACCESS_K {
                                            break 'enough;
                                        }
                                    }
                                }
                            }
                        }
                    }
                    LayerDir::Vertical => {
                        let mut jxs = line_ixs(&up.tracks_x, cx0, cx1);
                        jxs.sort_by_key(|&jx| {
                            (
                                (up.tracks_x[jx as usize] - mx).abs(),
                                up.tracks_x[jx as usize],
                            )
                        });
                        'enough: for jx in jxs {
                            let vx = up.tracks_x[jx as usize];
                            let Some(iys) = lines_v[k + 1].get(&jx) else {
                                continue;
                            };
                            for &vy in &yprobes {
                                if vy < cy0 || vy > cy1 {
                                    continue;
                                }
                                for jy in
                                    nearest_k(iys, |jy| up.tracks_y[jy as usize], vy, 4)
                                {
                                    let by = up.tracks_y[jy as usize];
                                    if !mask
                                        .seg_allowed(cover, l8 + 1, vx, vy, vx, by)
                                    {
                                        continue;
                                    }
                                    let b = node_id(l8 + 1, jx, jy);
                                    if confined(&mut scratch, vx, vy, b)
                                        && seen.insert((l8, vx, vy, b))
                                    {
                                        out[pi].push(AccessVia {
                                            x: vx,
                                            y: vy,
                                            lower: l8,
                                            b,
                                        });
                                        if out[pi].len() >= ACCESS_K {
                                            break 'enough;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// Overlap-connected components of `rects` — boundary contact counts
/// (the Magic merge rule). Component order is canonical (by bbox).
fn rect_components(rects: &[RectDbu]) -> Vec<Vec<RectDbu>> {
    let mut comps: Vec<Vec<RectDbu>> = Vec::new();
    for &r in rects {
        let mut merged = vec![r];
        let mut rest = Vec::with_capacity(comps.len() + 1);
        for c in comps {
            if c.iter().any(|s| overlaps_closed(s, &r)) {
                merged.extend(c);
            } else {
                rest.push(c);
            }
        }
        rest.push(merged);
        comps = rest;
    }
    comps.sort_by_key(|c| comp_bbox(c));
    comps
}

/// The component's bounding box.
fn comp_bbox(comp: &[RectDbu]) -> RectDbu {
    comp.iter().fold(comp[0], |b, r| {
        RectDbu::new(
            b.xl.min(r.xl),
            b.yl.min(r.yl),
            b.xh.max(r.xh),
            b.yh.max(r.yh),
        )
    })
}

/// The other endpoint of edge `eidx` seen from `v`.
fn other_end(g: &NetGraph, relax: &[RelaxedVia], eidx: u32, v: u32) -> u32 {
    let e_plane = g.edges.len() as u32;
    let v_plane = e_plane + g.via_edges.len() as u32;
    if eidx < e_plane {
        let e = &g.edges[eidx as usize];
        if e.a == v { e.b } else { e.a }
    } else if eidx < v_plane {
        let ve = &g.via_edges[(eidx - e_plane) as usize];
        if ve.lower == v { ve.upper } else { ve.lower }
    } else {
        let rv = &relax[(eidx - v_plane) as usize];
        if rv.a == v { rv.b } else { rv.a }
    }
}

/// One routed net's outcome.
pub(crate) enum NetOutcome {
    /// Route, the commit-time collision `EdgeProbe`s, and the closure
    /// pass's named residuals (`self-spacing.md`, `residuals.md`).
    /// The probes cover every committed paint class — `used_edges`
    /// plus the surviving attach elements (`Proj` stubs, `Access`
    /// via plates + upper stubs) and accepted closure fills — resolved
    /// after `ClosureResult::Done` so a rejected candidate leaves
    /// none. The provisional-collision scan runs at commit time
    /// against live occupancy (`route_nets_with_progress`), not at
    /// extraction — under parallel search the extraction-time
    /// occupancy is the iteration-start snapshot, which cannot see
    /// same-iteration stale conflicts. The probes carry the scan
    /// parameters, so the commit needs no `NetGraph`/`NetAdj`
    /// reference (both are per-attempt transients).
    Routed(NetRoute, Vec<EdgeProbe>, ClosureResiduals),
    Failed {
        unrouted: UnroutedNet,
        /// Pins that got no legal paint — the `Unattachable`
        /// diagnostic (`pin-access.md` r3): projected stubs
        /// suppressed by hull confinement plus access arcs blocked
        /// by live occupancy. `route_nets` collects them into
        /// `RouteDb::stub_outside_cover` across all iterations, so a
        /// net that re-attaches on a later pass keeps its record —
        /// every final `Unattachable` pin appears there, but not
        /// every recorded pin belongs to an `unrouted` net.
        stub_blocked: Vec<PinId>,
    },
}

/// Per-net topology: the half of `route_one_net`'s fixed inputs that
/// *reads occupancy* — `project_attach`/`access_vias` probe the
/// post-`premark_obs` marks, so it is built once per net at the
/// attach pass and can never be rebuilt later (a rebuild would see
/// committed routes and change the output). The occupancy-free half
/// — member lookup, relaxed edge domain, CSR adjacency — lives in
/// `NetAdj` and is rebuilt per attempt.
pub(crate) struct NetTopo {
    /// Per member pin (`pin_nodes` order): strict `pin_nodes`, else the
    /// projection fallback.
    attach: Vec<Vec<u32>>,
    projected: Vec<bool>,
    attachable: Vec<bool>,
    /// Per member pin (`pin_nodes` order): pin-anchored access
    /// candidates — their `b` nodes also join `attach`.
    access: Vec<Vec<AccessVia>>,
    /// Own-pin rects for the hull mask — the confinement checks in
    /// `relaxed_vias`/`project_attach` and the stub guard in
    /// `route_one_net`.
    pub(crate) cover: PinCover,
}

impl NetTopo {
    pub(crate) fn new(
        db: &DesignDb,
        tech: &TechDb,
        tracks: &[LayerTracks],
        g: &NetGraph,
        vias: &ViaTable,
        occ: &Occupancy,
        mask: &HullMask,
    ) -> Self {
        // Own-pin rects for the hull mask — every member pin's shape
        // XY unioned per host cell (all member pins, not only those
        // that survived masking into `g.pin_nodes`).
        let cover = pin_rects(db, tech, g.net);
        // Attach sets: strict `pin_nodes`, else the projection
        // fallback.
        let m = g.pin_nodes.len();
        let mut attach: Vec<Vec<u32>> = Vec::with_capacity(m);
        let mut projected = vec![false; m];
        let mut attachable = vec![true; m];
        for (pi, &(pin, ref strict)) in g.pin_nodes.iter().enumerate() {
            if !strict.is_empty() {
                attach.push(strict.clone());
                continue;
            }
            let shapes = pin_shapes(db, tech, pin);
            let nodes = project_attach(g, &shapes, tracks, occ, mask, &cover, g.net.0);
            projected[pi] = !nodes.is_empty();
            attachable[pi] = !nodes.is_empty();
            attach.push(nodes);
        }
        // Pin-anchored access arcs: each candidate's landing node is
        // an extra attach point — the wave claims the pin through it
        // and extraction paints the via + stub.
        let access = access_vias(db, tech, tracks, g, vias, occ, mask, &cover);
        if std::env::var_os("DRT_DEBUG_NET").is_some_and(|v| {
            v.to_string_lossy() == db.strings.resolve(db.net_names[g.net.0 as usize])
        }) {
            for (pi, (&(pin, ref strict), arcs)) in
                g.pin_nodes.iter().zip(access.iter()).enumerate()
            {
                let pname = db.strings.resolve(db.pin_names[pin.0 as usize]);
                eprintln!(
                    "DBG attach pin#{pi} {pname} strict={} access={} total={}",
                    strict.len(),
                    arcs.len(),
                    attach[pi].len()
                );
                for av in arcs {
                    eprintln!(
                        "DBG   access l={} via=({},{}) b={}",
                        av.lower, av.x, av.y, av.b
                    );
                }
            }
        }
        for (pi, arcs) in access.iter().enumerate() {
            for av in arcs {
                if !attach[pi].contains(&av.b) {
                    attach[pi].push(av.b);
                    attachable[pi] = true;
                }
            }
        }
        Self {
            attach,
            projected,
            attachable,
            access,
            cover,
        }
    }
}

/// The occupancy-free half of a net's search context — member-pin
/// lookup, relaxed edge domain, CSR adjacency — a pure function of
/// the kept `NetTopo`, the net's `NetGraph`, and the shared router
/// inputs (`relaxed_vias` and the mask/cover legality checks never
/// read `occ`). Rebuilt per attempt so the rip-up loop holds at most
/// `threads` copies in flight instead of all nets' for the whole
/// run. The unified edge index space `[0,E) | [E,E+V) | [E+V,E+V+R)`
/// and the arc order (in-plane, then strict, then relaxed) are
/// identical to the old once-built fields — byte-identical search.
pub(crate) struct NetAdj {
    /// Attach node → member pin indices, CSR by node id — each node's
    /// pin list in `attach` scan order, the same order the old
    /// `BTreeMap` pushed them.
    member_start: Vec<u32>,
    member_pin: Vec<u32>,
    /// Per-net relaxed via edges (`relaxed_vias` output).
    relax: Vec<RelaxedVia>,
    adj_start: Vec<u32>,
    adj_to: Vec<u32>,
    adj_eidx: Vec<u32>,
}

impl NetAdj {
    /// CSR adjacency over the unified edge index space: each in-plane
    /// edge contributes both directions, then each legal via edge
    /// (`pairs[k].default.is_some()` — a `ViaGap` pair forbids the
    /// transition) contributes both directions, then each relaxed via
    /// edge (pre-gated by `relaxed_vias`). Strict arcs come before
    /// relaxed arcs so an equal-`VIA_COST` tie relaxes toward the
    /// strict placement.
    pub(crate) fn new(
        g: &NetGraph,
        topo: &NetTopo,
        tech: &TechDb,
        tracks: &[LayerTracks],
        vias: &ViaTable,
        mask: &HullMask,
    ) -> Self {
        let n = g.nodes.len();
        // Member-pin CSR — the old `BTreeMap<u32, Vec<u32>>` keyed by
        // attach node, flattened; each node's pin list keeps `attach`
        // scan order.
        let mut member_start = vec![0u32; n + 1];
        for ids in &topo.attach {
            for &v in ids {
                member_start[v as usize + 1] += 1;
            }
        }
        for i in 0..n {
            member_start[i + 1] += member_start[i];
        }
        let mut member_pin = vec![0u32; member_start[n] as usize];
        let mut fill = member_start.clone();
        for (pi, ids) in topo.attach.iter().enumerate() {
            for &v in ids {
                member_pin[fill[v as usize] as usize] = pi as u32;
                fill[v as usize] += 1;
            }
        }

        let relax = relaxed_vias(g, tech, tracks, vias, mask, &topo.cover);
        let e_plane = g.edges.len() as u32;
        let mut deg = vec![0u32; n + 1];
        let mut arcs: Vec<(u32, u32, u32)> = Vec::new();
        for (ei, e) in g.edges.iter().enumerate() {
            deg[e.a as usize + 1] += 1;
            deg[e.b as usize + 1] += 1;
            arcs.push((e.a, e.b, ei as u32));
            arcs.push((e.b, e.a, ei as u32));
        }
        for (vi, ve) in g.via_edges.iter().enumerate() {
            let k = g.nodes[ve.lower as usize].layer.0 as usize;
            let Some(di) = vias.pairs.get(k).and_then(|p| p.default) else {
                continue;
            };
            // Via-plate footprint on masked layers: inside a hull the
            // plate must land inside an own-pin rect, like the relaxed
            // candidates — an on-track plate poking past the pin edge
            // is a subcell-boundary violation.
            let vcand = &vias.candidates[vias.pairs[k].candidates[di as usize] as usize];
            let (x, y) = node_xy(g, tracks, ve.lower);
            if vcand.rects.iter().any(|(dl, r)| {
                let DrcLayer::Routing(lid) = dl else {
                    return false;
                };
                !mask.rect_allowed(
                    &topo.cover,
                    lid.0,
                    &RectDbu::new(x + r.xl, y + r.yl, x + r.xh, y + r.yh),
                )
            }) {
                continue;
            }
            let ei = e_plane + vi as u32;
            deg[ve.lower as usize + 1] += 1;
            deg[ve.upper as usize + 1] += 1;
            arcs.push((ve.lower, ve.upper, ei));
            arcs.push((ve.upper, ve.lower, ei));
        }
        let v_plane = e_plane + g.via_edges.len() as u32;
        for (ri, rv) in relax.iter().enumerate() {
            let ei = v_plane + ri as u32;
            deg[rv.a as usize + 1] += 1;
            deg[rv.b as usize + 1] += 1;
            arcs.push((rv.a, rv.b, ei));
            arcs.push((rv.b, rv.a, ei));
        }
        for i in 0..n {
            deg[i + 1] += deg[i];
        }
        let mut adj_to = vec![0u32; arcs.len()];
        let mut adj_eidx = vec![0u32; arcs.len()];
        let mut fill = deg.clone();
        for (a, b, ei) in arcs {
            let pos = fill[a as usize] as usize;
            adj_to[pos] = b;
            adj_eidx[pos] = ei;
            fill[a as usize] += 1;
        }
        Self {
            member_start,
            member_pin,
            relax,
            adj_start: deg,
            adj_to,
            adj_eidx,
        }
    }
}

/// Exact heap bytes of one `NetAdj` — the `drt: mem` per-attempt
/// transient census (`drt/mem.rs`).
fn net_adj_bytes(adj: &NetAdj) -> usize {
    use crate::drt::mem::vec_bytes;
    vec_bytes(&adj.member_start)
        + vec_bytes(&adj.member_pin)
        + vec_bytes(&adj.relax)
        + vec_bytes(&adj.adj_start)
        + vec_bytes(&adj.adj_to)
        + vec_bytes(&adj.adj_eidx)
}

// ---------------------------------------------------------------------------
// `GRUS_DRT_MEM` capacity census (drt/mem.rs)
// ---------------------------------------------------------------------------

/// Per-field heap census of one `NetTopo` — the `drt: mem post_topos`
/// split rows (the kept, occupancy-snapshot half — the rebuilt
/// `NetAdj` reports as `attempt_hi` on the `iter` row). `cover` is a
/// `BTreeMap`: entry count and inner-vec bytes are exact, but node
/// overhead has no capacity API — it reports separately as `~est`
/// (`entries × mem::BTREE_NODE_EST`) and is never folded into
/// `exact`.
#[derive(Default)]
struct TopoMem {
    /// `attach` outer + inner lists + `projected`/`attachable` flags.
    attach: usize,
    access: usize,
    cover_entries: usize,
    cover_inner: usize,
}

impl TopoMem {
    fn add(&mut self, f: &TopoMem) {
        self.attach += f.attach;
        self.access += f.access;
        self.cover_entries += f.cover_entries;
        self.cover_inner += f.cover_inner;
    }

    /// Exact bytes — everything but the `~` BTreeMap node estimate.
    fn exact(&self) -> usize {
        self.attach + self.access + self.cover_inner
    }
}

fn net_topo_mem(t: &NetTopo) -> TopoMem {
    use crate::drt::mem::vec_bytes;
    let mut m = TopoMem {
        attach: vec_bytes(&t.attach) + vec_bytes(&t.projected) + vec_bytes(&t.attachable),
        access: vec_bytes(&t.access),
        cover_entries: t.cover.len(),
        ..Default::default()
    };
    for ids in &t.attach {
        m.attach += vec_bytes(ids);
    }
    for av in &t.access {
        m.access += vec_bytes(av);
    }
    for rects in t.cover.values() {
        m.cover_inner += vec_bytes(rects);
    }
    m
}

/// Exact heap bytes of one `NetTopo` (no BTreeMap node estimate).
fn net_topo_bytes(t: &NetTopo) -> usize {
    net_topo_mem(t).exact()
}

/// The rip-up loop's per-net resident pair, measured: builds the
/// pre-route `Occupancy` (`premark_obs`) and every guided net's
/// `NetTopo` exactly as `route_nets` does, then returns the summed
/// capacity-walk bytes. `NetTopo` stays private — this is the
/// census's public handle for tests.
pub fn topos_footprint_bytes(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    graphs: &RouteGraphs,
    vias: &ViaTable,
) -> usize {
    let hull = HullMask::new(db, tech);
    let mut occ = Occupancy::new(tech, tracks);
    premark_obs(db, tech, &mut occ);
    graphs
        .nets
        .iter()
        .map(|g| net_topo_bytes(&NetTopo::new(db, tech, tracks, g, vias, &occ, &hull)))
        .sum()
}

/// `Occupancy`'s heap census: dense `Vec<Line>` per axis per layer
/// (each `Line`'s `ivs` + `max_hi` inner Vecs walked), the line
/// coordinate lists, and the per-layer scalars.
fn occupancy_bytes(o: &Occupancy) -> usize {
    use crate::drt::mem::vec_bytes;
    let mut b = std::mem::size_of::<Occupancy>();
    for lines in o.lines_x.iter().chain(&o.lines_y) {
        b += vec_bytes(lines);
        for l in lines {
            b += vec_bytes(&l.ivs) + vec_bytes(&l.max_hi);
        }
    }
    for c in o.coords_x.iter().chain(&o.coords_y) {
        b += vec_bytes(c);
    }
    b + vec_bytes(&o.halfw) + vec_bytes(&o.spc)
}

/// The rip-up mark log: outer `Vec` slots plus each net's `Mark`s.
fn marks_bytes(m: &[Vec<Mark>]) -> usize {
    use crate::drt::mem::vec_bytes;
    std::mem::size_of_val(m) + m.iter().map(vec_bytes).sum::<usize>()
}

fn net_route_bytes(r: &NetRoute) -> usize {
    use crate::drt::mem::vec_bytes;
    std::mem::size_of::<NetRoute>()
        + vec_bytes(&r.wires)
        + vec_bytes(&r.vias)
        + vec_bytes(&r.connected)
        + vec_bytes(&r.projected)
        + vec_bytes(&r.fills)
}

/// Routes committed so far (`routes[i] = Some`) plus the `Option`
/// slots — the `drt: mem` "routes" row.
fn routes_bytes(r: &[Option<NetRoute>]) -> usize {
    std::mem::size_of_val(r) + r.iter().flatten().map(net_route_bytes).sum::<usize>()
}

fn residuals_bytes(r: &[ClosureResiduals]) -> usize {
    use crate::drt::mem::vec_bytes;
    r.iter()
        .map(|c| {
            std::mem::size_of::<ClosureResiduals>() + vec_bytes(&c.notches) + vec_bytes(&c.holes)
        })
        .sum()
}

/// One `WaveDeath` record's live bytes — the struct plus its
/// `pocket_walls` vec (`drt-neg-wave-frontier-clean` Phase A).
fn wave_death_bytes(w: &WaveDeath) -> usize {
    use crate::drt::mem::vec_bytes;
    std::mem::size_of::<WaveDeath>() + vec_bytes(&w.pocket_walls)
}

/// One `UnroutedNet`'s inner-vec bytes — shared by
/// `net_outcome_bytes`'s `Failed` arm and `unrouted_bytes`.
fn unrouted_net_bytes(u: &UnroutedNet) -> usize {
    use crate::drt::mem::vec_bytes;
    vec_bytes(&u.connected)
        + vec_bytes(&u.failed)
        + vec_bytes(&u.blockers)
        + vec_bytes(&u.wave_pins)
        + u.wave_death.as_ref().map_or(0, wave_death_bytes)
}

/// One outcome's live bytes — the `drt: mem` "outcomes" hi-water row.
fn net_outcome_bytes(o: &NetOutcome) -> usize {
    use crate::drt::mem::vec_bytes;
    std::mem::size_of::<NetOutcome>()
        + match o {
            NetOutcome::Routed(route, used, res) => {
                net_route_bytes(route)
                    + vec_bytes(used)
                    + vec_bytes(&res.notches)
                    + vec_bytes(&res.holes)
            }
            NetOutcome::Failed {
                unrouted,
                stub_blocked,
            } => unrouted_net_bytes(unrouted) + vec_bytes(stub_blocked),
        }
}

/// `ResHist.map`'s inline entry bytes — `ResKey` plus its `u32`
/// value — for the `btreemap_est`-style `resmap=`/`map_est=` census.
fn reskey_est() -> usize {
    std::mem::size_of::<ResKey>() + std::mem::size_of::<u32>()
}

/// `UnroutedNet` vec contents across the hard iteration's failure
/// list — `len × size_of` outer slots (the census's len-based drift
/// convention) plus each record's inner vecs.
fn unrouted_bytes(u: &[UnroutedNet]) -> usize {
    std::mem::size_of_val(u) + u.iter().map(unrouted_net_bytes).sum::<usize>()
}

/// `AttachCensus` — `pins`/`blockers` are `BTreeMap`s, so each gets
/// a node estimate over its `(key, value)` pair bytes; `blockers`'s
/// inner `BTreeSet<u32>` heap nodes are estimated per set (the
/// summed inner bytes must not ride inside the outer `elem`, which
/// `btree_est` would multiply by the pin count).
fn attach_census_bytes(c: &AttachCensus) -> usize {
    std::mem::size_of_val(c)
        + crate::drt::mem::btree_est(
            c.pins.len(),
            std::mem::size_of::<(PinId, AttachPinRecord)>(),
        )
        + crate::drt::mem::btree_est(
            c.blockers.len(),
            std::mem::size_of::<(PinId, BTreeSet<u32>)>(),
        )
        + c.blockers
            .values()
            .map(|s| crate::drt::mem::btree_est(s.len(), std::mem::size_of::<u32>()))
            .sum::<usize>()
}

/// The `attach_offers` table `route_one_net` builds when
/// `wave_steer && mode == Enabled` — the `(Vec<Vec<AttachOffer>>,
/// Vec<Vec<AttachBlockers>>)` pair: outer vec headers plus one
/// `AttachOffer` per `topo.attach` entry, the paired per-(pin, node)
/// `AttachBlockers` rows (`with_capacity` exact), and each node
/// blocker's two `BTreeSet<u32>`s estimated at the pin's
/// attach-entry count — the sets' contents are occupancy-dependent,
/// so this is a `~` proxy like `netrun_bytes`, not an exact walk
/// (the per-node set estimates make it an acknowledged O(n²) worst
/// case per pin). `0` under the gate-off postures (nothing is
/// allocated there).
fn attach_offers_bytes(topo: &NetTopo, wave_steer: bool, mode: OccMode) -> usize {
    if !(wave_steer && mode == OccMode::Enabled) {
        return 0;
    }
    topo.attach.len()
        * (std::mem::size_of::<Vec<AttachOffer>>()
            + std::mem::size_of::<Vec<AttachBlockers>>())
        + topo
            .attach
            .iter()
            .map(|ids| {
                ids.len()
                    * (std::mem::size_of::<AttachOffer>()
                        + std::mem::size_of::<AttachBlockers>()
                        + 2 * crate::drt::mem::btree_est(ids.len(), std::mem::size_of::<u32>()))
            })
            .sum::<usize>()
}

/// `drt: mem` per-attempt transient estimate — `NetRun`'s analytic
/// bound plus the `attach_offers` table (offers + paired blocker
/// sets), computed from the same arguments `NetRun::new`/the offers
/// build see. The `attempt_hi_run`
/// census column's per-attempt value (S6).
fn attempt_run_bytes(
    g: &NetGraph,
    adj: &NetAdj,
    topo: &NetTopo,
    wave_steer: bool,
    mode: OccMode,
) -> usize {
    crate::drt::mem::netrun_bytes(
        g.nodes.len(),
        g.pin_nodes.len(),
        g.edges.len() + g.via_edges.len() + adj.relax.len(),
    ) + attach_offers_bytes(topo, wave_steer, mode)
}

/// `drt: mem` outcomes split — `(routed_n, routed_b, failed_n,
/// failed_b)` over the pre-commit `ArmOutcome`s. Bytes are
/// `net_outcome_bytes` per outcome, so `routed_b + failed_b`
/// equals the `outcomes=` column exactly.
fn outcomes_split(outcomes: &[ArmOutcome]) -> (usize, usize, usize, usize) {
    let (mut rn, mut rb, mut fn_, mut fb) = (0usize, 0usize, 0usize, 0usize);
    for o in outcomes {
        let b = net_outcome_bytes(&o.outcome);
        match o.outcome {
            NetOutcome::Routed(..) => {
                rn += 1;
                rb += b;
            }
            NetOutcome::Failed { .. } => {
                fn_ += 1;
                fb += b;
            }
        }
    }
    (rn, rb, fn_, fb)
}

/// How the most recent `extend_once` round ended
/// (`drt-neg-wave-frontier-clean` Phase A). `Exhausted` is the
/// default only because `RoundDiag::default()` must name some
/// variant — `last_round` is written on every `extend_once`
/// return path and read only after a `None` return, so the
/// initial value is never observed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RoundOutcome {
    /// `found` target's parent chain reached `in_tree`.
    Connected,
    /// PQ drained with targets left — the wave-settled frontier.
    #[default]
    Exhausted,
    /// The parent-chain invariant guard exhausted its
    /// `g.nodes.len()` bound — the tree may have grown
    /// mid-backtrack, so `R` is not a settled frontier.
    BacktrackOverflow,
}

/// Per-`extend_once`-round diagnostic (`drt-neg-wave-frontier-clean`
/// Phase A) — written by `extend_once` on every return path into
/// `NetRun::last_round`, read only by the wave-death postmortem on
/// the `None` branch. Observational: no routing decision reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RoundDiag {
    outcome: RoundOutcome,
    /// PQ pops including stale-skipped entries.
    pops: u64,
    /// Pops skipped on the `dist + hop < f` staleness check.
    stale: u64,
    /// Non-stale pops processed (member-pin check included).
    settled: u64,
    /// `edge_cost` evaluations — memo hit + miss.
    cost_calls: u64,
    /// Of `cost_calls`, arcs priced `None`.
    cost_blocked: u64,
    /// Of `cost_calls`, arcs priced `Some`.
    cost_clean: u64,
    /// `nd < cur` relaxations pushed.
    relaxed: u64,
    /// Arcs skipped because the target sits `in_tree`.
    skipped_tree: u64,
    /// `tree_nodes.len()` at round start.
    seed_nodes: u64,
    /// `pq.len()` when the round ended.
    pq_remaining: u32,
    /// `found` node (`u32::MAX` when the wave exhausted).
    found_node: u32,
    /// `found` pin index (`u32::MAX` when the wave exhausted).
    found_pin: u32,
    /// Backtrack iterations executed.
    backtrack_steps: u32,
}

/// Per-attempt routing state over a cached `NetTopo`/`NetAdj` pair:
/// the grown tree, the committed edge list, and the wave scratch.
struct NetRun<'t> {
    topo: &'t NetTopo,
    adj: &'t NetAdj,
    connected: Vec<bool>,
    in_tree: Vec<bool>,
    tree_nodes: Vec<u32>,
    used_edges: Vec<u32>,
    dist: Vec<u32>,
    dstamp: Vec<u32>,
    parent: Vec<u32>,
    pstamp: Vec<u32>,
    /// Unweighted hop distance to the nearest still-unconnected
    /// attach node — the goal-direction heuristic (`extend_once`).
    /// `AtomicU32` so the size-gated parallel BFS can claim entries
    /// (`perf-drt-jpeg-2` S1); wave reads are `Relaxed` loads.
    hop: Vec<AtomicU32>,
    /// Per-attempt `edge_cost` memo over the unified `adj_eidx`
    /// space (`g.edges` + `g.via_edges` + `adj.relax` entries):
    /// `u64::MAX` unevaluated, `u64::MAX - 1` blocked (`None`), else
    /// the `u32` cost. `edge_cost` is pure over inputs fixed for the
    /// whole attempt — `occ` is `&Occupancy` until the post-search
    /// commit, `hist`/`hard`/`mode`/`res_hist` are per-attempt
    /// constants — so a hit returns the bit-identical `Option<u32>`
    /// the recomputation would. The wave re-prices the same `eidx`
    /// on every `extend_once` round and PQ re-pop; the memo is what
    /// makes that repeat evaluation O(1). Scoped to `NetRun`, never
    /// shared across attempts: `occ`/`res_hist` change between them.
    ecost: Vec<u64>,
    stamp: u32,
    /// Diagnostics of the most recent `extend_once` round —
    /// written on every return path, read only by the wave-death
    /// postmortem (`drt-neg-wave-frontier-clean` Phase A).
    last_round: RoundDiag,
}

/// Per-round attach surcharge table (`drt-wave-steer-bounded`,
/// `docs/e6-negotiation.md` §3.4): `raw[v]` is the cheapest offer
/// over this round's unconnected attachable member pins whose
/// `topo.attach[pi]` contains `v` (`u32::MAX` on non-targets — the
/// BFS `hop == 0` set is exactly the written entries). `Absolute`
/// returns the raw table with non-targets mapped to 0 and `base =
/// 0`; `RelativeMin` subtracts the round's minimum target offer so
/// a uniform offer round charges zero surcharge and its settled A*
/// frontier degenerates to the unsteered one — the subtraction is
/// a per-round constant, so `argmin(path + offer)` and every
/// non-target `dist`/`parent` are unchanged. Returns `(attach_w,
/// base)`; `extend_once` recovers the raw charge for the
/// found-node census as `w[v] + base`.
fn attach_surcharge_table(
    topo: &NetTopo,
    connected: &[bool],
    offers: &[Vec<AttachOffer>],
    n_nodes: usize,
    mode: SteerSurcharge,
) -> (Vec<u32>, u32) {
    let mut w = vec![u32::MAX; n_nodes];
    for (pi, ids) in topo.attach.iter().enumerate() {
        if connected[pi] || !topo.attachable[pi] {
            continue;
        }
        for (k, &v) in ids.iter().enumerate() {
            w[v as usize] = w[v as usize].min(offers[pi][k].price);
        }
    }
    let raw_min = w.iter().copied().min().unwrap_or(u32::MAX);
    let base = match mode {
        SteerSurcharge::Absolute => 0,
        SteerSurcharge::RelativeMin if raw_min != u32::MAX => raw_min,
        SteerSurcharge::RelativeMin => 0,
    };
    for x in &mut w {
        *x = if *x == u32::MAX {
            0
        } else {
            x.saturating_sub(base)
        };
    }
    (w, base)
}

/// `perf-drt-jpeg-2` S1 gates: nets at/above either bound run the
/// level-synchronous parallel hop BFS; below, the serial expansion
/// (per-level rayon dispatch would be pure overhead). Frontiers
/// smaller than `PAR_BFS_LEVEL_MIN` expand serially inside a
/// parallel run for the same reason.
const PAR_BFS_MIN_NODES: usize = 300_000;
const PAR_BFS_MIN_ARCS: usize = 1_000_000;
const PAR_BFS_LEVEL_MIN: usize = 512;

/// One node's arc sweep for the hop BFS: every out-arc claims
/// `hop[to] = level` iff still `u32::MAX`. The CAS keeps the claim
/// single-writer under `par_iter` and is a plain uncontended RMW
/// serially; BFS distances are unique, so claim order never changes
/// the resulting `hop[]`.
fn bfs_claim_node(adj: &NetAdj, hop: &[AtomicU32], v: u32, level: u32, out: &mut Vec<u32>) {
    let r = adj.adj_start[v as usize] as usize..adj.adj_start[v as usize + 1] as usize;
    for &to in &adj.adj_to[r] {
        if hop[to as usize]
            .compare_exchange(u32::MAX, level, Ordering::Relaxed, Ordering::Relaxed)
            .is_ok()
        {
            out.push(to);
        }
    }
}

/// `extend_once`'s hop field: unweighted BFS distance to the nearest
/// still-unconnected attachable pin's attach set over every arc
/// class (occupancy-blind). `parallel` selects the level-synchronous
/// `par_iter` expansion — identical `hop[]` either way (BFS levels
/// are unique; each distance is claimed exactly once).
fn compute_hop(
    topo: &NetTopo,
    adj: &NetAdj,
    connected: &[bool],
    hop: &[AtomicU32],
    parallel: bool,
) {
    // Seeds: every unconnected attachable pin's attach set claims 0.
    let mut frontier: Vec<u32> = Vec::new();
    for (pi, ids) in topo.attach.iter().enumerate() {
        if connected[pi] || !topo.attachable[pi] {
            continue;
        }
        for &v in ids {
            if hop[v as usize]
                .compare_exchange(u32::MAX, 0, Ordering::Relaxed, Ordering::Relaxed)
                .is_ok()
            {
                frontier.push(v);
            }
        }
    }
    let mut level = 0u32;
    while !frontier.is_empty() {
        level += 1;
        frontier = if parallel && frontier.len() >= PAR_BFS_LEVEL_MIN {
            frontier
                .par_iter()
                .fold(Vec::new, |mut acc, &v| {
                    bfs_claim_node(adj, hop, v, level, &mut acc);
                    acc
                })
                .reduce(Vec::new, |mut a, mut b| {
                    a.append(&mut b);
                    a
                })
        } else {
            let mut next = Vec::new();
            for &v in &frontier {
                bfs_claim_node(adj, hop, v, level, &mut next);
            }
            next
        };
    }
}

impl<'t> NetRun<'t> {
    fn new(
        topo: &'t NetTopo,
        adj: &'t NetAdj,
        n_nodes: usize,
        n_pins: usize,
        edge_space: usize,
    ) -> Self {
        Self {
            topo,
            adj,
            connected: vec![false; n_pins],
            in_tree: vec![false; n_nodes],
            tree_nodes: Vec::new(),
            used_edges: Vec::new(),
            dist: vec![u32::MAX; n_nodes],
            dstamp: vec![0; n_nodes],
            parent: vec![u32::MAX; n_nodes],
            pstamp: vec![0; n_nodes],
            hop: (0..n_nodes).map(|_| AtomicU32::new(u32::MAX)).collect(),
            ecost: vec![u64::MAX; edge_space],
            stamp: 0,
            last_round: RoundDiag::default(),
        }
    }

    /// Marks still-unconnected pins whose attach set already touches
    /// the tree — shared attach nodes connect for free.
    fn absorb_taps(&mut self) {
        for pi in 0..self.connected.len() {
            if !self.connected[pi]
                && self.topo.attachable[pi]
                && self.topo.attach[pi].iter().any(|&v| self.in_tree[v as usize])
            {
                self.connected[pi] = true;
            }
        }
    }

    /// One goal-directed multi-source round from the tree to the
    /// nearest unattached pin. `hop` is the unweighted hop distance
    /// to the nearest still-unconnected attach node, recomputed per
    /// round by BFS over every arc class (occupancy-blind, so it
    /// undercounts — with every edge costing ≥1 hop it is a
    /// consistent heuristic: the `(g + hop, node)` PQ pops the same
    /// minimum-g target a plain Dijkstra would, just without
    /// flooding the whole graph. `u32::MAX` = no target reachable
    /// in the unweighted sense; such nodes sort last and the wave
    /// still exhausts before reporting `None`, so the `NoPath`
    /// verdict is unchanged). On a hit, backtracks the `parent`
    /// chain to the tree and appends the simple path. Returns the
    /// connected pin index, or `None` when the wave exhausted with
    /// targets left.
    #[allow(clippy::too_many_arguments)]
    fn extend_once(
        &mut self,
        g: &NetGraph,
        tracks: &[LayerTracks],
        tech: &TechDb,
        vias: &ViaTable,
        occ: &Occupancy,
        own: u32,
        hist: u32,
        hard: bool,
        mode: OccMode,
        res_hist: &ResHist,
        attach_offers: Option<&[Vec<AttachOffer>]>,
        stats: &mut AttachStats,
        attach_block_price: u32,
        steer_surcharge: SteerSurcharge,
        phases: &mut RoutePhases,
    ) -> Option<usize> {
        let topo = self.topo;
        let adj = self.adj;
        // Hop field: BFS from every unconnected attachable pin's
        // attach set, all arcs unit weight — size-gated parallel
        // (`perf-drt-jpeg-2` S1); `compute_hop` yields the identical
        // `hop[]` on either path.
        let th = std::time::Instant::now();
        let parallel_bfs =
            g.nodes.len() >= PAR_BFS_MIN_NODES || adj.adj_to.len() >= PAR_BFS_MIN_ARCS;
        if parallel_bfs {
            self.hop
                .par_iter()
                .for_each(|h| h.store(u32::MAX, Ordering::Relaxed));
        } else {
            for h in &self.hop {
                h.store(u32::MAX, Ordering::Relaxed);
            }
        }
        compute_hop(topo, adj, &self.connected, &self.hop, parallel_bfs);
        phases.hop_bfs += th.elapsed();
        phases.rounds += 1;

        // Attach-entry surcharge (`docs/e6-negotiation.md` §3.4):
        // per target node, the cheapest attach offer over this
        // round's unconnected attachable member pins — `0` on
        // non-targets — normalized per `steer_surcharge`.
        // `None` offers (steering off) allocates nothing and prices
        // every relaxation identically to the unsteered wave.
        let ts = std::time::Instant::now();
        let attach_table = attach_offers.map(|offers| {
            attach_surcharge_table(
                topo,
                &self.connected,
                offers,
                g.nodes.len(),
                steer_surcharge,
            )
        });
        phases.surcharge += ts.elapsed();

        self.stamp += 1;
        let stamp = self.stamp;
        // `RoundDiag` inputs (`drt-neg-wave-frontier-clean` Phase A) —
        // observational only; `tree_nodes` cannot grow before the
        // backtrack, so this is also the seed count.
        let seed_nodes = self.tree_nodes.len() as u64;
        // Seed phase (`perf-drt-jpeg-2` S6a): heapify the seed set in
        // O(tree) instead of n·log(n) pushes — `(f, v)` keys are
        // unique, so the pop sequence is identical. MAX-hop seeds
        // are NOT skipped: on wave-death they drain and their pops +
        // `edge_cost` calls feed `res_hist.stats`, whose totals must
        // stay bit-identical (C4) — the drain is semantics, not
        // waste.
        let ts = std::time::Instant::now();
        let mut seeds: Vec<Reverse<(u32, u32)>> = Vec::with_capacity(self.tree_nodes.len());
        for &v in &self.tree_nodes {
            self.dist[v as usize] = 0;
            self.dstamp[v as usize] = stamp;
            seeds.push(Reverse((self.hop[v as usize].load(Ordering::Relaxed), v)));
        }
        let mut pq: BinaryHeap<Reverse<(u32, u32)>> = BinaryHeap::from(seeds);
        phases.seeds += ts.elapsed();
        phases.seeds_max = phases.seeds_max.max(self.tree_nodes.len() as u64);
        let mut hits: Vec<Hit> = Vec::new();
        let mut keys: Vec<ResKey> = Vec::new();
        let mut found = None;
        // `perf-drt-jpeg-2` S2: the three hot census bumps accumulate
        // in plain locals and fold into `res_hist.stats` once per
        // round — the ~70 G locked RMWs/iter collapse to 3. Colder
        // `edge_cost`/attach-site bumps stay direct (commit-side and
        // res-active paths are low volume). Mid-iteration readers of
        // `res_hist.stats.totals()` can under-report these three
        // fields by up to one in-flight wave per worker (the `drt:
        // net[…]` debug prints take pre-fold values); no routing
        // decision reads stats mid-attempt, and every iteration-end
        // `drt: res` print runs after all folds → exact.
        let mut pops = 0u64;
        let mut cost_calls = 0u64;
        let mut cost_hits = 0u64;
        // `RoundDiag` counters — plain locals folded into
        // `last_round` once per round, same discipline as the
        // `res_hist.stats` bumps below.
        let mut stale = 0u64;
        let mut settled = 0u64;
        let mut cost_blocked = 0u64;
        let mut cost_clean = 0u64;
        let mut relaxed = 0u64;
        let mut skipped_tree = 0u64;
        let tw = std::time::Instant::now();
        while let Some(Reverse((f, v))) = pq.pop() {
            pops += 1;
            phases.pq_pops += 1;
            let vi = v as usize;
            if self.dstamp[vi] == stamp
                && self.dist[vi].saturating_add(self.hop[vi].load(Ordering::Relaxed)) < f
            {
                stale += 1;
                continue; // a better `g + hop` was pushed after this entry
            }
            settled += 1;
            let mrange = adj.member_start[vi] as usize..adj.member_start[vi + 1] as usize;
            if let Some(&pi) = adj.member_pin[mrange]
                .iter()
                .find(|&&p| !self.connected[p as usize] && topo.attachable[p as usize])
            {
                found = Some((v, pi as usize));
                break;
            }
            let d = self.dist[vi];
            for pos in adj.adj_start[vi] as usize..adj.adj_start[vi + 1] as usize {
                let to = adj.adj_to[pos];
                if self.in_tree[to as usize] {
                    skipped_tree += 1;
                    continue; // tree nodes sit at dist 0 and cannot improve
                }
                let eidx = adj.adj_eidx[pos];
                cost_calls += 1;
                // Per-attempt memo: the same `eidx` is re-priced on
                // every `extend_once` round and PQ re-pop, and
                // `edge_cost` cannot observe any state that changes
                // until the post-search commit — a stored result is
                // the bit-identical `Option<u32>` a recompute gives.
                // `hits`/`keys` are `edge_cost` out-params the wave
                // never reads post-call, so a memo hit leaves them
                // stale harmlessly.
                let cached = self.ecost[eidx as usize];
                let ec = if cached == u64::MAX {
                    phases.ec_memo_miss += 1;
                    let v = edge_cost(
                        g,
                        tracks,
                        tech,
                        vias,
                        occ,
                        &adj.relax,
                        &topo.cover,
                        eidx,
                        own,
                        hist,
                        hard,
                        mode,
                        &mut hits,
                        res_hist,
                        &mut keys,
                    );
                    self.ecost[eidx as usize] = v.map_or(u64::MAX - 1, u64::from);
                    v
                } else {
                    phases.ec_memo_hit += 1;
                    cost_hits += 1;
                    if cached == u64::MAX - 1 {
                        None
                    } else {
                        Some(cached as u32)
                    }
                };
                let Some(ec) = ec else {
                    cost_blocked += 1;
                    continue;
                };
                cost_clean += 1;
                let surcharge = attach_table
                    .as_ref()
                    .map_or(0, |(w, _)| w[to as usize]);
                let nd = d.saturating_add(ec).saturating_add(surcharge);
                let ti = to as usize;
                let cur = if self.dstamp[ti] == stamp {
                    self.dist[ti]
                } else {
                    u32::MAX
                };
                if nd < cur {
                    relaxed += 1;
                    self.dist[ti] = nd;
                    self.dstamp[ti] = stamp;
                    self.parent[ti] = eidx;
                    self.pstamp[ti] = stamp;
                    pq.push(Reverse((
                        nd.saturating_add(self.hop[ti].load(Ordering::Relaxed)),
                        to,
                    )));
                }
            }
        }
        res_hist.stats.bump(|s| &s.pops, pops);
        res_hist.stats.bump(|s| &s.cost_calls, cost_calls);
        res_hist.stats.bump(|s| &s.cost_hits, cost_hits);
        phases.wave += tw.elapsed();
        // `RoundDiag` snapshot — outcome is finalized at each exit
        // below; `pq_remaining` is read while `pq` still holds the
        // round's leftovers (`0` on `Exhausted` by construction).
        let mut rd = RoundDiag {
            outcome: RoundOutcome::Exhausted,
            pops,
            stale,
            settled,
            cost_calls,
            cost_blocked,
            cost_clean,
            relaxed,
            skipped_tree,
            seed_nodes,
            pq_remaining: pq.len() as u32,
            found_node: found.map_or(u32::MAX, |(v, _)| v),
            found_pin: found.map_or(u32::MAX, |(_, pi)| pi as u32),
            backtrack_steps: 0,
        };
        let Some((mut v, pi)) = found else {
            debug_assert_eq!(rd.pq_remaining, 0);
            self.last_round = rd;
            return None;
        };
        rd.outcome = RoundOutcome::Connected;
        if let Some((w, base)) = &attach_table {
            // `w[v] + base` is exactly the raw charge `dist[v]`
            // carried — the wave's actual attach spend this round,
            // identical under either `SteerSurcharge` for the same
            // winner.
            let paid = w[v as usize].saturating_add(*base);
            stats.steer_paid += paid as u64;
            if paid == attach_block_price {
                stats.steer_blocked += 1;
            }
        }
        // Backtracked path is simple: parents record the arriving edge
        // of a strictly decreasing `dist` chain and terminate on the
        // tree; the tree only grows (nodes are added, never removed).
        // The bound is an invariant guard, not a heuristic — a broken
        // parent chain must surface as a named `NoPath`, never a hang.
        for step in 0..g.nodes.len() {
            rd.backtrack_steps = step as u32 + 1;
            if self.in_tree[v as usize] {
                self.connected[pi] = true;
                self.last_round = rd;
                return Some(pi);
            }
            self.in_tree[v as usize] = true;
            self.tree_nodes.push(v);
            let e = self.parent[v as usize];
            self.used_edges.push(e);
            v = other_end(g, &adj.relax, e, v);
        }
        rd.outcome = RoundOutcome::BacktrackOverflow;
        self.last_round = rd;
        None
    }

    /// `drt-neg-attach-residual` Phase B (B1) — bounded post-wave
    /// tree extension toward clean-miss attach nodes. Runs after
    /// the wave loop connects every attachable pin and before
    /// extraction/`try_pin_paint`: for each connected pin whose
    /// offer table shows `OFFER_CLEAN` nodes outside the tree and
    /// none inside (`offer_clean_miss > 0 && offer_clean_tree ==
    /// 0`, evaluated live — earlier pins' extensions can retire a
    /// later pin's eligibility), a best-first `edge_cost` search
    /// from the current `tree_nodes` settles the cheapest path to
    /// any of the pin's clean-miss nodes; the backtracked path
    /// joins `in_tree`/`tree_nodes`/`used_edges` so extraction
    /// paints it and `try_pin_paint` finds a `Clean` candidate
    /// in-tree. One shared `budget` of PQ pops covers the whole
    /// attempt (`g.nodes.len()`, the `backtrack` guard precedent —
    /// graph-bounded, no arbitrary constant); pins process in
    /// `pin_nodes` order. `ecost` memo entries stay valid —
    /// `edge_cost` cannot observe attempt-mutating state. No
    /// attach surcharge: the wave's `attach_w` prices pin-entry
    /// for *unconnected* targets; here every pin is already
    /// connected and the search only grows the tree. Displacer
    /// gate lives at the call site — `BothParties` never reaches
    /// this.
    #[allow(clippy::too_many_arguments)]
    fn extend_clean_miss(
        &mut self,
        g: &NetGraph,
        tracks: &[LayerTracks],
        tech: &TechDb,
        vias: &ViaTable,
        occ: &Occupancy,
        own: u32,
        hist: u32,
        hard: bool,
        mode: OccMode,
        res_hist: &ResHist,
        offers: &[Vec<AttachOffer>],
        budget: &mut u64,
    ) {
        let topo = self.topo;
        let adj = self.adj;
        let mut pops = 0u64;
        let mut cost_calls = 0u64;
        let mut cost_hits = 0u64;
        let mut hits: Vec<Hit> = Vec::new();
        let mut keys: Vec<ResKey> = Vec::new();
        for pi in 0..self.connected.len() {
            if *budget == 0 {
                break;
            }
            if !self.connected[pi] || !topo.attachable[pi] {
                continue;
            }
            let mut tree_clean = false;
            let mut targets: BTreeSet<u32> = BTreeSet::new();
            for (k, &v) in topo.attach[pi].iter().enumerate() {
                if offers[pi][k].cls != OFFER_CLEAN {
                    continue;
                }
                if self.in_tree[v as usize] {
                    tree_clean = true;
                } else {
                    targets.insert(v);
                }
            }
            if targets.is_empty() || tree_clean {
                continue;
            }
            self.stamp += 1;
            let stamp = self.stamp;
            let mut pq: BinaryHeap<Reverse<(u32, u32)>> =
                BinaryHeap::with_capacity(self.tree_nodes.len());
            for &v in &self.tree_nodes {
                self.dist[v as usize] = 0;
                self.dstamp[v as usize] = stamp;
                pq.push(Reverse((0, v)));
            }
            let mut found = None;
            while *budget > 0 {
                let Some(Reverse((d, v))) = pq.pop() else {
                    break;
                };
                *budget -= 1;
                pops += 1;
                let vi = v as usize;
                if self.dstamp[vi] != stamp || self.dist[vi] < d {
                    continue; // stale entry — a better `dist` was pushed later
                }
                if targets.contains(&v) {
                    found = Some(v);
                    break;
                }
                for pos in adj.adj_start[vi] as usize..adj.adj_start[vi + 1] as usize {
                    let to = adj.adj_to[pos];
                    if self.in_tree[to as usize] {
                        continue;
                    }
                    let eidx = adj.adj_eidx[pos];
                    cost_calls += 1;
                    let cached = self.ecost[eidx as usize];
                    let ec = if cached == u64::MAX {
                        let val = edge_cost(
                            g,
                            tracks,
                            tech,
                            vias,
                            occ,
                            &adj.relax,
                            &topo.cover,
                            eidx,
                            own,
                            hist,
                            hard,
                            mode,
                            &mut hits,
                            res_hist,
                            &mut keys,
                        );
                        self.ecost[eidx as usize] = val.map_or(u64::MAX - 1, u64::from);
                        val
                    } else {
                        cost_hits += 1;
                        if cached == u64::MAX - 1 {
                            None
                        } else {
                            Some(cached as u32)
                        }
                    };
                    let Some(ec) = ec else {
                        continue;
                    };
                    let nd = d.saturating_add(ec);
                    let ti = to as usize;
                    let cur = if self.dstamp[ti] == stamp {
                        self.dist[ti]
                    } else {
                        u32::MAX
                    };
                    if nd < cur {
                        self.dist[ti] = nd;
                        self.dstamp[ti] = stamp;
                        self.parent[ti] = eidx;
                        self.pstamp[ti] = stamp;
                        pq.push(Reverse((nd, to)));
                    }
                }
            }
            let Some(v) = found else {
                continue;
            };
            // Two-pass backtrack: collect the parent chain first and
            // only mark when it provably terminates on the tree —
            // a broken chain must leave `in_tree` untouched, never
            // half-mark a path that reaches no seed.
            let mut path: Vec<(u32, u32)> = Vec::new();
            let mut x = v;
            let mut ok = false;
            for _ in 0..g.nodes.len() {
                if self.in_tree[x as usize] {
                    ok = true;
                    break;
                }
                let e = self.parent[x as usize];
                path.push((x, e));
                x = other_end(g, &adj.relax, e, x);
            }
            if ok {
                for &(n, e) in &path {
                    self.in_tree[n as usize] = true;
                    self.tree_nodes.push(n);
                    self.used_edges.push(e);
                }
            }
        }
        res_hist.stats.bump(|s| &s.pops, pops);
        res_hist.stats.bump(|s| &s.cost_calls, cost_calls);
        res_hist.stats.bump(|s| &s.cost_hits, cost_hits);
    }
}

/// Routes one `NetGraph` over its cached `NetTopo`: seed at the
/// driver's attach set (else the first attachable member in
/// `pin_nodes` order), extend the tree one pin at a time, and either
/// return the committed `NetRoute` plus the provisional collisions its
/// edges took, or the per-pin named failure.
#[allow(clippy::too_many_arguments)]
pub(crate) fn route_one_net(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    topo: &NetTopo,
    adj: &NetAdj,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    hist: u32,
    hard: bool,
    mode: OccMode,
    res_hist: &ResHist,
    stats: &mut AttachStats,
    census: &mut AttachAttemptCensus,
    wave_steer: bool,
    attach_block_price: u32,
    steer_surcharge: SteerSurcharge,
    // Resolved `RipupMode` displacer rule — gates the B1
    // clean-miss tree extension (`drt-neg-attach-residual`).
    // `BothParties` callers pass `false`.
    displacer: bool,
    phases: &mut RoutePhases,
) -> NetOutcome {
    let m = g.pin_nodes.len();
    // Eager `NotAttempted` mark: every pre-extraction `fail` return
    // leaves these standing — `try_pin_paint` provably never ran
    // (extraction is its first caller), and the mark is the default
    // the extraction pass overwrites per pin.
    for (pi, &(pin, _)) in g.pin_nodes.iter().enumerate() {
        census.insert(
            pin,
            AttachPinTally {
                outcome: Some(AttachPinOutcome::NotAttempted(
                    if topo.attachable[pi] {
                        AttachAbsent::PreAttachFailure
                    } else {
                        AttachAbsent::NoAttachWindow
                    },
                )),
                ..Default::default()
            },
        );
    }
    let debug = std::env::var_os("DRT_DEBUG_NET")
        .is_some_and(|v| v.to_string_lossy() == db.strings.resolve(db.net_names[g.net.0 as usize]));
    let fail = |connected: Vec<PinId>,
                failed: Vec<(PinId, FailKind)>,
                blockers: Vec<WaveBlocker>,
                wave_pins: Vec<WavePinDiag>,
                wave_death: Option<WaveDeath>| {
        NetOutcome::Failed {
            unrouted: UnroutedNet {
                net: g.net,
                connected,
                failed,
                blockers,
                wave_pins,
                wave_death,
            },
            stub_blocked: Vec::new(),
        }
    };
    if g.nodes.is_empty() || m == 0 {
        // Defensive — `join.nets` only holds guided ≥2-pin nets with
        // nonzero coverage, but an empty region is `NoPath`, never a
        // panic.
        return fail(
            Vec::new(),
            g.pin_nodes
                .iter()
                .map(|&(p, _)| (p, FailKind::NoPath))
                .collect(),
            Vec::new(),
            Vec::new(),
            None,
        );
    }

    let ordered_pins = |connected: &[bool]| -> Vec<PinId> {
        g.pin_nodes
            .iter()
            .enumerate()
            .filter(|(pi, _)| connected[*pi])
            .map(|(_, &(p, _))| p)
            .collect()
    };
    let ordered_failed = |connected: &[bool], attachable: &[bool]| -> Vec<(PinId, FailKind)> {
        g.pin_nodes
            .iter()
            .enumerate()
            .filter(|(pi, _)| !connected[*pi])
            .map(|(pi, &(p, _))| {
                (
                    p,
                    if attachable[pi] {
                        FailKind::NoPath
                    } else {
                        FailKind::Unattachable
                    },
                )
            })
            .collect()
    };

    if !topo.attachable.iter().any(|&a| a) {
        return fail(
            Vec::new(),
            ordered_failed(&vec![false; m], &topo.attachable),
            Vec::new(),
            Vec::new(),
            None,
        );
    }

    let mut run = NetRun::new(
        topo,
        adj,
        g.nodes.len(),
        m,
        g.edges.len() + g.via_edges.len() + adj.relax.len(),
    );

    // Seed: the driver pin's attach set (`net_driver`, else the first
    // attachable member in `net_pins` order).
    let drv = db.net_driver(g.net);
    let seed = g
        .pin_nodes
        .iter()
        .position(|&(p, _)| Some(p) == drv)
        .filter(|&pi| topo.attachable[pi])
        .or_else(|| (0..m).find(|&pi| topo.attachable[pi]));
    let Some(seed) = seed else {
        return fail(
            Vec::new(),
            ordered_failed(&run.connected, &topo.attachable),
            Vec::new(),
            Vec::new(),
            None,
        );
    };
    for &v in &topo.attach[seed] {
        run.in_tree[v as usize] = true;
        run.tree_nodes.push(v);
    }
    run.connected[seed] = true;
    run.absorb_taps();

    // Attach-offer price table (`docs/e6-negotiation.md` §3.4):
    // computed once per attempt — occupancy, `hist`, `hard`, `mode`,
    // `res_hist`, and `mask` are all immutable for the attempt's
    // duration, so prices cannot go stale across `extend_once`
    // rounds; only `connected[]` varies, handled by the per-round
    // `attach_w` rebuild. `attach_offers[pi][k]` is parallel to
    // `topo.attach[pi][k]`; the `mode == Enabled` conjunct is the
    // single gate keeping `OccMode::Disabled` byte-identical — under
    // `Disabled` the table stays empty and `extend_once` sees `None`.
    // The paired per-(pin, node) `AttachBlockers` rows feed the
    // post-wave census attribution (`drt-neg-attach-stub`, scoped by
    // `drt-attach-blocker-scope`); `extend_once` reads only `.price`.
    let to = std::time::Instant::now();
    let attach_offers: Option<AttachOffers> =
        (wave_steer && mode == OccMode::Enabled).then(|| {
            let mut hits = Vec::new();
            let mut keys = Vec::new();
            let mut blk = Vec::with_capacity(topo.attach.len());
            let offers = topo
                .attach
                .iter()
                .enumerate()
                .map(|(pi, ids)| {
                    let (row, blk_row): (Vec<AttachOffer>, Vec<AttachBlockers>) = ids
                        .iter()
                        .map(|&v| {
                            let mut b = AttachBlockers::default();
                            let offer = attach_offer(
                                db,
                                tech,
                                tracks,
                                g,
                                topo,
                                vias,
                                occ,
                                mask,
                                pi,
                                v,
                                hist,
                                hard,
                                mode,
                                res_hist,
                                &mut hits,
                                &mut keys,
                                attach_block_price,
                                &mut b,
                            );
                            (offer, b)
                        })
                        .unzip();
                    blk.push(blk_row);
                    row
                })
                .collect();
            (offers, blk)
        });
    phases.offers += to.elapsed();

    let tw = std::time::Instant::now();
    while run
        .connected
        .iter()
        .enumerate()
        .any(|(pi, &c)| !c && topo.attachable[pi])
    {
        if run
            .extend_once(
                g,
                tracks,
                tech,
                vias,
                occ,
                g.net.0,
                hist,
                hard,
                mode,
                res_hist,
                attach_offers.as_ref().map(|(offers, _)| offers.as_slice()),
                stats,
                attach_block_price,
                steer_surcharge,
                phases,
            )
            .is_none()
        {
            let td = std::time::Instant::now();
            // Graph-only reachability from the tree — separates a
            // disconnected pocket from occupancy-blocked search. Also
            // feeds the blocker census below, so it runs on every
            // wave-death, not only under `DRT_DEBUG_NET`.
            let mut seen = vec![false; g.nodes.len()];
            let mut q: VecDeque<u32> = run.tree_nodes.iter().copied().collect();
            for &v in &q {
                seen[v as usize] = true;
            }
            while let Some(v) = q.pop_front() {
                let r = adj.adj_start[v as usize] as usize..adj.adj_start[v as usize + 1] as usize;
                for &to in &adj.adj_to[r] {
                    if !seen[to as usize] {
                        seen[to as usize] = true;
                        q.push_back(to);
                    }
                }
            }
            // `drt-neg-wave-frontier-clean` Phase A — the
            // wave-settled / graph-seen partition. On an
            // `Exhausted` death `R = {v : dstamp[v] == stamp}` is
            // exactly the set the final round settled and `U =
            // seen \ R` is the unreached pocket behind the wave's
            // true frontier — the `R→U` cut whose arcs all priced
            // `None`, which the pin-centric 1-hop scan below
            // cannot see. `BacktrackOverflow` skips the partition
            // (`R` is a mid-search touched set, not a settled
            // frontier). Observational only: the records feed
            // `wave_death`/`WavePinDiag` and no routing decision
            // reads them.
            let last = run.last_round;
            let exhausted = last.outcome == RoundOutcome::Exhausted;
            let n_nodes = g.nodes.len();
            let mut reached_nodes = 0u32;
            let mut seen_nodes = 0u32;
            let mut reached_unseen = 0u32;
            for v in 0..n_nodes {
                if run.dstamp[v] == run.stamp {
                    reached_nodes += 1;
                    if !seen[v] {
                        reached_unseen += 1;
                    }
                }
                if seen[v] {
                    seen_nodes += 1;
                }
            }
            // `comp`/`pocket_dist` are `u32::MAX` off `U` — the
            // per-pin pre-pass and the wall scan read them only
            // for `in_u` nodes, and stay empty on
            // `BacktrackOverflow`.
            let mut comp: Vec<u32> = Vec::new();
            let mut pocket_dist: Vec<u32> = Vec::new();
            let mut unreached_seen = 0u32;
            let mut boundary_nodes = 0u32;
            // comp id → its boundary nodes in node-id order — the
            // wall scan's per-pocket source set.
            let mut comp_boundary: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
            if exhausted {
                comp = vec![u32::MAX; n_nodes];
                pocket_dist = vec![u32::MAX; n_nodes];
                // Component labelling over the `in_u`-induced
                // subgraph (`seen && !reached`): node-id order
                // seeds components, BFS order inside — every `in_u`
                // node's component contains a boundary node (the
                // last `R→U` crossing on any tree path), so
                // `pocket_dist` below is finite on all of `U`.
                let mut ncomp = 0u32;
                let mut bfs: Vec<u32> = Vec::new();
                for v in 0..n_nodes {
                    if !seen[v] || run.dstamp[v] == run.stamp || comp[v] != u32::MAX {
                        continue;
                    }
                    comp[v] = ncomp;
                    unreached_seen += 1;
                    bfs.clear();
                    bfs.push(v as u32);
                    let mut head = 0;
                    while head < bfs.len() {
                        let x = bfs[head];
                        head += 1;
                        let r = adj.adj_start[x as usize] as usize
                            ..adj.adj_start[x as usize + 1] as usize;
                        for &to in &adj.adj_to[r] {
                            let ti = to as usize;
                            if seen[ti]
                                && run.dstamp[ti] != run.stamp
                                && comp[ti] == u32::MAX
                            {
                                comp[ti] = ncomp;
                                unreached_seen += 1;
                                bfs.push(to);
                            }
                        }
                    }
                    ncomp += 1;
                }
                // Boundary = `in_u` node with an arc to `R`
                // (`pocket_dist == 0`); the multi-source BFS over
                // `in_u` arcs then assigns each pocket node its
                // in-pocket distance to the nearest boundary —
                // `wall_hops`'s upstream measure.
                let mut queue: Vec<u32> = Vec::new();
                for v in 0..n_nodes {
                    if comp[v] == u32::MAX {
                        continue;
                    }
                    let r = adj.adj_start[v] as usize..adj.adj_start[v + 1] as usize;
                    if adj.adj_to[r]
                        .iter()
                        .any(|&to| run.dstamp[to as usize] == run.stamp)
                    {
                        pocket_dist[v] = 0;
                        queue.push(v as u32);
                        comp_boundary.entry(comp[v]).or_default().push(v as u32);
                        boundary_nodes += 1;
                    }
                }
                let mut head = 0;
                while head < queue.len() {
                    let x = queue[head];
                    head += 1;
                    let d = pocket_dist[x as usize] + 1;
                    let r = adj.adj_start[x as usize] as usize
                        ..adj.adj_start[x as usize + 1] as usize;
                    for &to in &adj.adj_to[r] {
                        let ti = to as usize;
                        if comp[ti] != u32::MAX && pocket_dist[ti] == u32::MAX {
                            pocket_dist[ti] = d;
                            queue.push(to);
                        }
                    }
                }
            }
            if debug {
                let e_plane = g.edges.len() as u32;
                let v_plane = e_plane + g.via_edges.len() as u32;
                for (pi, ids) in topo.attach.iter().enumerate() {
                    if !topo.attachable[pi] {
                        continue;
                    }
                    let reach = ids.iter().filter(|&&v| seen[v as usize]).count();
                    eprintln!(
                        "DBG pin#{pi} attach={} reachable={reach} connected={}",
                        ids.len(),
                        run.connected[pi]
                    );
                    for &v in ids {
                        let n = &g.nodes[v as usize];
                        let (x, y) = node_xy(g, tracks, v);
                        let r = adj.adj_start[v as usize] as usize
                            ..adj.adj_start[v as usize + 1] as usize;
                        let mut cls = [0usize; 3];
                        for &e in &adj.adj_eidx[r.clone()] {
                            let c = if e < e_plane {
                                0
                            } else if e < v_plane {
                                1
                            } else {
                                2
                            };
                            cls[c] += 1;
                        }
                        eprintln!(
                            "DBG   node l={} ({x},{y}) edges={} via={} relax={} seen={}",
                            n.layer.0, cls[0], cls[1], cls[2], seen[v as usize]
                        );
                        for pos in r {
                            let e = adj.adj_eidx[pos];
                            if e < v_plane {
                                continue;
                            }
                            let to = adj.adj_to[pos];
                            let tn = &g.nodes[to as usize];
                            let (tx, ty) = node_xy(g, tracks, to);
                            let rv = &adj.relax[(e - v_plane) as usize];
                            eprintln!(
                                "DBG     relax to l={} ({tx},{ty}) via ({},{}) seen={}",
                                tn.layer.0, rv.x, rv.y, seen[to as usize]
                            );
                            let tr = adj.adj_start[to as usize] as usize
                                ..adj.adj_start[to as usize + 1] as usize;
                            let mut tc = [0usize; 3];
                            for &e2 in &adj.adj_eidx[tr.clone()] {
                                tc[if e2 < e_plane {
                                    0
                                } else if e2 < v_plane {
                                    1
                                } else {
                                    2
                                }] += 1;
                            }
                            eprintln!(
                                "DBG       target edges={} via={} relax={}",
                                tc[0], tc[1], tc[2]
                            );
                            for pos2 in tr {
                                let e2 = adj.adj_eidx[pos2];
                                let t2 = adj.adj_to[pos2];
                                let n2 = &g.nodes[t2 as usize];
                                let (x2, y2) = node_xy(g, tracks, t2);
                                eprintln!(
                                    "DBG       arc cls={} to l={} ({x2},{y2}) seen={}",
                                    if e2 < e_plane {
                                        0
                                    } else if e2 < v_plane {
                                        1
                                    } else {
                                        2
                                    },
                                    n2.layer.0,
                                    seen[t2 as usize]
                                );
                            }
                        }
                    }
                }
            }
            // Blocker attribution: every pocket-reachable attach
            // node's arc toward another reachable node is a wave
            // entry that died — re-price it and name the first
            // blocking hit (Obs / foreign ObsPin / foreign Net in
            // hard mode). Runs for every wave-death, not just
            // `DRT_DEBUG_NET`, so `unrouted_blockers` can census the
            // failure modes. `drt-neg-wave-residual` Phase A adds a
            // per-pin `WavePinDiag` alongside: the counters record
            // what the scan *examined* (attributed pins keep only
            // the prefix that produced their record), which is what
            // explains the `NoPath` pins that yield zero `blockers`
            // rows — the unpaired-gap layer.
            let mut blockers = Vec::new();
            let mut wave_pins: Vec<WavePinDiag> = Vec::new();
            // comp id → failed pins whose `wall_hops` argmin landed
            // in it — the pocket-wall census's per-component pin set.
            let mut pocket_pins: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
            for (pi, ids) in topo.attach.iter().enumerate() {
                if run.connected[pi] || !topo.attachable[pi] {
                    continue;
                }
                let mut diag = WavePinDiag {
                    pin: g.pin_nodes[pi].0,
                    attach_nodes: ids.len() as u32,
                    attach_seen: 0,
                    arcs_eval: 0,
                    arcs_blocked: 0,
                    attributed: false,
                    attach_reached: 0,
                    attach_unreached: 0,
                    attach_frontier: 0,
                    wall_hops: u32::MAX,
                    pocket: u32::MAX,
                };
                // Reachability pre-pass (`drt-neg-wave-frontier-clean`
                // Phase A) — complete over the attach set, unlike the
                // examined-prefix `'nodes` scan below: classifies
                // each attach node into `R` (`dstamp == stamp`), `U`
                // (`comp` assigned), or outside `seen`. `wall_hops`
                // is the min `pocket_dist + 1` over unreached
                // attach nodes — arcs from the attach set to the
                // wave frontier `R`; `pocket` names its component.
                if exhausted {
                    for &v in ids {
                        let vi = v as usize;
                        if run.dstamp[vi] == run.stamp {
                            diag.attach_reached += 1;
                        } else if comp[vi] != u32::MAX {
                            diag.attach_unreached += 1;
                            if pocket_dist[vi] == 0 {
                                diag.attach_frontier += 1;
                            }
                            let hops = pocket_dist[vi].saturating_add(1);
                            if hops < diag.wall_hops {
                                diag.wall_hops = hops;
                                diag.pocket = comp[vi];
                            }
                        }
                    }
                    if diag.pocket != u32::MAX {
                        pocket_pins.entry(diag.pocket).or_default().insert(pi);
                    }
                }
                'nodes: for &v in ids {
                    if !seen[v as usize] {
                        continue;
                    }
                    diag.attach_seen += 1;
                    let r =
                        adj.adj_start[v as usize] as usize..adj.adj_start[v as usize + 1] as usize;
                    for pos in r {
                        let to = adj.adj_to[pos];
                        if !seen[to as usize] {
                            continue;
                        }
                        diag.arcs_eval += 1;
                        let eidx = adj.adj_eidx[pos];
                        let mut hits = Vec::new();
                        let mut keys = Vec::new();
                        if edge_cost(
                            g,
                            tracks,
                            tech,
                            vias,
                            occ,
                            &adj.relax,
                            &topo.cover,
                            eidx,
                            g.net.0,
                            hist,
                            hard,
                            mode,
                            &mut hits,
                            res_hist,
                            &mut keys,
                        )
                        .is_some()
                        {
                            continue;
                        }
                        diag.arcs_blocked += 1;
                        let h = hits
                            .iter()
                            .find(|h| match h.iv.who {
                                Occupant::Obs(_) => true,
                                Occupant::ObsPin(m) => m != g.net.0,
                                _ => false,
                            })
                            .or_else(|| {
                                hits.iter().find(|h| {
                                    hard && matches!(
                                        h.iv.who,
                                        Occupant::Net(m) | Occupant::Pin(m) if m != g.net.0
                                    )
                                })
                            });
                        let Some(h) = h else {
                            continue;
                        };
                        if debug {
                            let who = match h.iv.who {
                                Occupant::Obs(c) => format!("Obs(cell#{c})"),
                                Occupant::ObsPin(m) => format!("ObsPin(net#{m})"),
                                Occupant::Net(m) => format!("Net(net#{m})"),
                                Occupant::Pin(m) => format!("Pin(net#{m})"),
                            };
                            eprintln!(
                                "DBG block pin#{pi} node={v} eidx={eidx} l={} \
                                 line={} iv=[{},{}] who={who}",
                                h.layer, h.line, h.lo, h.hi
                            );
                        }
                        blockers.push(WaveBlocker {
                            layer: h.layer,
                            kind: match h.iv.who {
                                Occupant::Obs(_) => 0,
                                Occupant::ObsPin(_) => 1,
                                Occupant::Net(_) => 2,
                                Occupant::Pin(_) => 3,
                            },
                            owner: match h.iv.who {
                                Occupant::Obs(_) => None,
                                Occupant::ObsPin(m)
                                | Occupant::Net(m)
                                | Occupant::Pin(m) => Some(NetId(m)),
                            },
                        });
                        diag.attributed = true;
                        break 'nodes;
                    }
                }
                wave_pins.push(diag);
            }
            // Pocket-wall census (`drt-neg-wave-frontier-clean`
            // Phase A): for each `U`-component a failed pin's
            // `wall_hops` argmin landed in, scan the component's
            // boundary arcs toward `R` — the reverse direction of
            // the wave-frontier arcs, priced through the same
            // direction-independent `edge_cost` — until the first
            // qualifying hit or the per-component arc cap. This
            // names what walls the pocket the pin-centric scan
            // cannot see; bounded by `POCKET_WALL_ARC_CAP`.
            let mut pocket_walls: Vec<PocketWall> = Vec::new();
            if exhausted {
                const POCKET_WALL_ARC_CAP: u32 = 4096;
                // Throwaway `ResHist` (`step = 0`): `edge_cost`'s
                // `None`/`Some` verdict and `hits` are independent
                // of the resource map — `res_term` only scales the
                // returned cost, which the wall scan discards — so
                // a step-0 history prices identically while its
                // `stats` bumps land here, not on the real
                // `res_hist` whose `drt: res` totals must stay
                // bit-identical.
                let wall_res_hist = ResHist::new(tech, tracks, 0);
                let mut hits = Vec::new();
                let mut keys = Vec::new();
                for (&cid, pins) in &pocket_pins {
                    let boundary = comp_boundary.get(&cid).map_or(&[][..], Vec::as_slice);
                    let mut arcs_eval = 0u32;
                    let mut arcs_blocked = 0u32;
                    let mut truncated = false;
                    let mut wall = None;
                    'wall: for &b in boundary {
                        let r = adj.adj_start[b as usize] as usize
                            ..adj.adj_start[b as usize + 1] as usize;
                        for pos in r {
                            let to = adj.adj_to[pos];
                            if run.dstamp[to as usize] != run.stamp {
                                continue; // only `R` targets are frontier arcs
                            }
                            if arcs_eval >= POCKET_WALL_ARC_CAP {
                                truncated = true;
                                break 'wall;
                            }
                            arcs_eval += 1;
                            let eidx = adj.adj_eidx[pos];
                            if edge_cost(
                                g,
                                tracks,
                                tech,
                                vias,
                                occ,
                                &adj.relax,
                                &topo.cover,
                                eidx,
                                g.net.0,
                                hist,
                                hard,
                                mode,
                                &mut hits,
                                &wall_res_hist,
                                &mut keys,
                            )
                            .is_some()
                            {
                                continue;
                            }
                            arcs_blocked += 1;
                            // Same qualifying-hit predicate as the
                            // pin scan above.
                            let h = hits
                                .iter()
                                .find(|h| match h.iv.who {
                                    Occupant::Obs(_) => true,
                                    Occupant::ObsPin(m) => m != g.net.0,
                                    _ => false,
                                })
                                .or_else(|| {
                                    hits.iter().find(|h| {
                                        hard
                                            && matches!(
                                                h.iv.who,
                                                Occupant::Net(m) | Occupant::Pin(m)
                                                    if m != g.net.0
                                            )
                                    })
                                });
                            let Some(h) = h else {
                                continue;
                            };
                            wall = Some(WaveBlocker {
                                layer: h.layer,
                                kind: match h.iv.who {
                                    Occupant::Obs(_) => 0,
                                    Occupant::ObsPin(_) => 1,
                                    Occupant::Net(_) => 2,
                                    Occupant::Pin(_) => 3,
                                },
                                owner: match h.iv.who {
                                    Occupant::Obs(_) => None,
                                    Occupant::ObsPin(m)
                                    | Occupant::Net(m)
                                    | Occupant::Pin(m) => Some(NetId(m)),
                                },
                            });
                            break 'wall;
                        }
                    }
                    pocket_walls.push(PocketWall {
                        component: cid,
                        attach_pins: pins.len() as u32,
                        boundary_nodes: boundary.len() as u32,
                        arcs_eval,
                        arcs_blocked,
                        truncated,
                        wall,
                    });
                }
            }
            let wave_death = Some(WaveDeath {
                kind: if exhausted {
                    WaveDeathKind::Exhausted
                } else {
                    WaveDeathKind::BacktrackOverflow
                },
                pq_pops: last.pops,
                stale_pops: last.stale,
                settled: last.settled,
                cost_calls: last.cost_calls,
                cost_blocked: last.cost_blocked,
                cost_clean: last.cost_clean,
                relaxed: last.relaxed,
                skipped_tree: last.skipped_tree,
                seed_nodes: last.seed_nodes,
                pq_remaining: last.pq_remaining,
                found_node: last.found_node,
                found_pin: last.found_pin,
                backtrack_steps: last.backtrack_steps,
                reached_nodes,
                seen_nodes,
                unreached_seen,
                boundary_nodes,
                reached_unseen,
                pocket_walls,
            });
            phases.death += td.elapsed();
            phases.deaths += 1;
            res_hist.phase_add(Phase::Wave, tw.elapsed().as_nanos() as u64);
            return fail(
                ordered_pins(&run.connected),
                ordered_failed(&run.connected, &topo.attachable),
                blockers,
                wave_pins,
                wave_death,
            );
        }
        run.absorb_taps();
    }
    res_hist.phase_add(Phase::Wave, tw.elapsed().as_nanos() as u64);

    // The loop only sweeps attachable pins — a leftover `Unattachable`
    // member still lands the net in the named report.
    if !run.connected.iter().all(|&c| c) {
        return fail(
            ordered_pins(&run.connected),
            ordered_failed(&run.connected, &topo.attachable),
            Vec::new(),
            Vec::new(),
            None,
        );
    }

    // `drt-neg-attach-residual` Phase B (B1) — displacer-gated bounded
    // post-wave extension toward clean-miss attach nodes (the
    // `neg_attach_stub` residual's dominant class: clean offers the
    // wave never grew to). `attach_offers` is `Some` only under
    // `wave_steer && Enabled`, so `Disabled`/unsteered attempts skip
    // it even on displacer postures; `BothParties` never reaches it.
    if displacer
        && let Some((offers, _)) = &attach_offers
    {
        let t = std::time::Instant::now();
        let mut budget = g.nodes.len() as u64;
        run.extend_clean_miss(
            g, tracks, tech, vias, occ, g.net.0, hist, hard, mode, res_hist, offers,
            &mut budget,
        );
        phases.extend += t.elapsed();
    }

    // Attach-offer attribution (`drt-neg-attach-stub` Phase A): with
    // `in_tree` final, split each pin's offer classes into the census
    // fields `fold_attach_census` carries — `clean_miss` is the
    // retryable-ordering population (clean offers on nodes the wave
    // never grew to), `foreign` the gate/wall population, `none` the
    // never-reachable remainder. `attach_offers` is `None` under the
    // gate-off postures, leaving every field 0.
    //
    // The blocker sets are scoped to the wall-capable nodes
    // (`drt-attach-blocker-scope`): a foreign owner enters the pin's
    // `blk_*` fields only when it was recorded on an in-tree node
    // whose offer is not `OFFER_CLEAN`. Out-of-tree nodes are skipped
    // `not_in_tree` by `try_pin_paint` before any occupancy scan, and
    // an `OFFER_CLEAN` node always pools a clean candidate ahead of
    // its foreign ones — neither can wall a refused pin, so their
    // owners must not reach `AttachCensus.blockers` (the
    // attach-blocker rip-up extension's re-queue set).
    if let Some((offers, blk)) = &attach_offers {
        for (pi, ids) in topo.attach.iter().enumerate() {
            let (mut clean, mut clean_tree, mut clean_miss) = (0u32, 0u32, 0u32);
            let (mut foreign, mut immovable, mut none) = (0u32, 0u32, 0u32);
            let mut kept_net = BTreeSet::new();
            let mut kept_pin = BTreeSet::new();
            for (k, &v) in ids.iter().enumerate() {
                match offers[pi][k].cls {
                    OFFER_CLEAN => {
                        clean += 1;
                        if run.in_tree[v as usize] {
                            clean_tree += 1;
                        } else {
                            clean_miss += 1;
                        }
                    }
                    OFFER_FOREIGN => foreign += 1,
                    OFFER_IMMOVABLE => immovable += 1,
                    _ => none += 1,
                }
                if run.in_tree[v as usize] && offers[pi][k].cls != OFFER_CLEAN {
                    kept_net.extend(blk[pi][k].net.iter().copied());
                    kept_pin.extend(blk[pi][k].pin.iter().copied());
                }
            }
            if let Some(t) = census.get_mut(&g.pin_nodes[pi].0) {
                t.offer_clean = clean;
                t.offer_clean_tree = clean_tree;
                t.offer_clean_miss = clean_miss;
                t.offer_foreign = foreign;
                t.offer_immovable = immovable;
                t.offer_none = none;
                t.blk_net = kept_net.len() as u32;
                t.blk_pin = kept_pin.len() as u32;
                t.blk_nets = kept_net;
            }
        }
    }

    // Extraction: merge unit edge spans per (layer, line) into
    // canonical wire intervals; dedupe via placements. Every interval
    // and via placement carries its `PaintSrc` so the self-spacing
    // closure can reject the access element that painted a notch
    // prong (`self-spacing.md`).
    let te = std::time::Instant::now();
    let mut hlines: PaintLines = BTreeMap::new();
    let mut vlines: PaintLines = BTreeMap::new();
    let mut vplaced: BTreeMap<(u8, i32, i32), PaintSrc> = BTreeMap::new();
    let e_plane = g.edges.len() as u32;
    let v_plane = e_plane + g.via_edges.len() as u32;
    for &eidx in &run.used_edges {
        if eidx < e_plane {
            let e = &g.edges[eidx as usize];
            let (ax, ay) = node_xy(g, tracks, e.a);
            let (bx, by) = node_xy(g, tracks, e.b);
            let l = g.nodes[e.a as usize].layer.0;
            match e.axis {
                Axis::X => hlines.entry((l, ay)).or_default().push((
                    ax.min(bx),
                    ax.max(bx),
                    PaintSrc::Tree,
                )),
                Axis::Y => vlines.entry((l, ax)).or_default().push((
                    ay.min(by),
                    ay.max(by),
                    PaintSrc::Tree,
                )),
            }
        } else if eidx < v_plane {
            let ve = &g.via_edges[(eidx - e_plane) as usize];
            let n = &g.nodes[ve.lower as usize];
            let (x, y) = node_xy(g, tracks, ve.lower);
            vplaced.insert((n.layer.0, x, y), PaintSrc::Tree);
        } else {
            // Relaxed transition: the via sits on both layers'
            // preferred wires; its implied stubs — `a.xy → (x,y)` on
            // the lower layer, `(x,y) → b.xy` on the upper — are real
            // metal the committed geometry must carry (each shares
            // one coordinate, so each is a single-axis interval).
            let rv = &adj.relax[(eidx - v_plane) as usize];
            vplaced.insert((rv.lower, rv.x, rv.y), PaintSrc::Tree);
            let (ax, ay) = node_xy(g, tracks, rv.a);
            let (bx, by) = node_xy(g, tracks, rv.b);
            if ax == rv.x {
                if ay != rv.y {
                    vlines.entry((rv.lower, ax)).or_default().push((
                        ay.min(rv.y),
                        ay.max(rv.y),
                        PaintSrc::Tree,
                    ));
                }
            } else if ay == rv.y {
                hlines.entry((rv.lower, ay)).or_default().push((
                    ax.min(rv.x),
                    ax.max(rv.x),
                    PaintSrc::Tree,
                ));
            }
            if bx == rv.x {
                if by != rv.y {
                    vlines.entry((rv.lower + 1, bx)).or_default().push((
                        by.min(rv.y),
                        by.max(rv.y),
                        PaintSrc::Tree,
                    ));
                }
            } else if by == rv.y {
                hlines.entry((rv.lower + 1, by)).or_default().push((
                    bx.min(rv.x),
                    bx.max(rv.x),
                    PaintSrc::Tree,
                ));
            }
        }
    }
    phases.extract += te.elapsed();
    res_hist.phase_add(Phase::Extract, te.elapsed().as_nanos() as u64);
    // Painted-connection check per connected pin: a strict attach
    // node in the tree means committed metal inside the pin rect
    // already; a projected pin needs its access stub painted; a pin
    // reached only through an access landing needs the pin-anchored
    // via + stub. Anything left is unattachable-in-fact.
    //
    // The attach pass and the self-spacing closure iterate: a notch
    // whose only droppable prong is pin-attach paint rejects that
    // element (it lands in the pin's tried-set), the pin re-attaches
    // on its next candidate, and the closure reruns.
    let mut stub_blocked: Vec<u32> = Vec::new();
    let mut tried_proj: Vec<BTreeSet<(usize, u32)>> =
        (0..g.pin_nodes.len()).map(|_| BTreeSet::new()).collect();
    let mut tried_arc: Vec<BTreeSet<usize>> =
        (0..g.pin_nodes.len()).map(|_| BTreeSet::new()).collect();
    let mut elem: Vec<Option<AttachElem>> = vec![None; g.pin_nodes.len()];
    // Parallel to `elem`: the painted candidate's `k_foreign` — `> 0`
    // marks a live provisional attach so the `Reject` arm and the
    // `Routed` commit can count them (`AttachStats`).
    let mut elem_foreign: Vec<u32> = vec![0; g.pin_nodes.len()];
    let mut fills: Vec<(LayerId, RectDbu)>;
    let residuals: ClosureResiduals;
    'outer: loop {
        let ta = std::time::Instant::now();
        for pi in 0..g.pin_nodes.len() {
            if !run.connected[pi] || elem[pi].is_some() {
                continue;
            }
            let mut foreign = 0u32;
            let ta = std::time::Instant::now();
            let painted = try_pin_paint(
                db,
                tech,
                tracks,
                g,
                topo,
                vias,
                occ,
                mask,
                &run,
                debug,
                pi,
                hist,
                hard,
                mode,
                res_hist,
                &mut hlines,
                &mut vlines,
                &mut vplaced,
                &mut tried_proj[pi],
                &mut tried_arc[pi],
                stats,
                &mut foreign,
                census,
            );
            phases.attach += ta.elapsed();
            phases.paint_calls += 1;
            match painted {
                Some(e) => {
                    elem[pi] = Some(e);
                    elem_foreign[pi] = foreign;
                }
                None => stub_blocked.push(pi as u32),
            }
        }
        res_hist.phase_add(Phase::Attach, ta.elapsed().as_nanos() as u64);
        let tcl = std::time::Instant::now();
        let closure = close_self_spacing(
            db, tech, g, occ, mask, &topo.cover, vias, &hlines, &vlines, &vplaced, phases,
        );
        phases.closure += tcl.elapsed();
        phases.closure_calls += 1;
        res_hist.phase_add(Phase::Close, tcl.elapsed().as_nanos() as u64);
        match closure {
            ClosureResult::Done {
                fills: f,
                residuals: res,
            } => {
                fills = f;
                residuals = res;
                break 'outer;
            }
            ClosureResult::Reject { pin, src } => {
                if elem_foreign[pin] > 0 {
                    stats.prov_rejected += 1;
                }
                elem_foreign[pin] = 0;
                match elem[pin].take() {
                    Some(AttachElem::Proj(si, v)) => {
                        tried_proj[pin].insert((si, v));
                        census
                            .get_mut(&g.pin_nodes[pin].0)
                            .expect("attach census entry")
                            .reject += 1;
                    }
                    Some(AttachElem::Access(ai)) => {
                        tried_arc[pin].insert(ai);
                        census
                            .get_mut(&g.pin_nodes[pin].0)
                            .expect("attach census entry")
                            .reject += 1;
                    }
                    _ => {}
                }
                remove_paint(src, &mut hlines, &mut vlines, &mut vplaced);
            }
        }
    }
    // A connected pin with no legal paint — every access stub across
    // an uncovered hull, every access via blocked — is
    // unattachable-in-fact: the net lands in the unrouted report with
    // the pin named, and `route_nets` records it in
    // `stub_outside_cover`.
    if !stub_blocked.is_empty() {
        let mut attachable = topo.attachable.clone();
        for &pi in &stub_blocked {
            run.connected[pi as usize] = false;
            attachable[pi as usize] = false;
        }
        return NetOutcome::Failed {
            unrouted: UnroutedNet {
                net: g.net,
                connected: ordered_pins(&run.connected),
                failed: ordered_failed(&run.connected, &attachable),
                blockers: Vec::new(),
                wave_pins: Vec::new(),
                wave_death: None,
            },
            stub_blocked: stub_blocked
                .iter()
                .map(|&pi| g.pin_nodes[pi as usize].0)
                .collect(),
        };
    }
    let tg = std::time::Instant::now();
    let mut wires: Vec<WireSeg> = Vec::new();
    let mut emit = |l: u8, t: i32, mut ivs: Vec<(i32, i32, PaintSrc)>, vertical: bool| {
        ivs.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for (lo, hi, _src) in ivs {
            match merged.last_mut() {
                // Touching counts: a wire passing through a node is one
                // continuous segment.
                Some(e) if lo <= e.1 => e.1 = e.1.max(hi),
                _ => merged.push((lo, hi)),
            }
        }
        for (a, b) in merged {
            wires.push(if vertical {
                WireSeg {
                    layer: LayerId(l),
                    x1: t,
                    y1: a,
                    x2: t,
                    y2: b,
                }
            } else {
                WireSeg {
                    layer: LayerId(l),
                    x1: a,
                    y1: t,
                    x2: b,
                    y2: t,
                }
            });
        }
    };
    for ((l, t), ivs) in hlines {
        emit(l, t, ivs, false);
    }
    for ((l, t), ivs) in vlines {
        emit(l, t, ivs, true);
    }
    wires.sort_unstable();
    fills.sort_unstable();
    let vias_out: Vec<ViaPlace> = vplaced
        .into_keys()
        .map(|(l, x, y)| ViaPlace {
            lower: LayerId(l),
            x,
            y,
        })
        .collect();

    // Provisional collisions are recorded at commit time
    // (`route_nets_with_progress`), not here: under snapshot search
    // the scan must see live occupancy — prior-iteration marks plus
    // every earlier same-iteration commit. The scan's per-edge
    // parameters are resolved now, while this attempt's rebuilt
    // `g`/`adj` still live — the commit pass replays `EdgeProbe`s,
    // which hold no graph references.
    let mut probes = Vec::new();
    for &eidx in &run.used_edges {
        edge_probe(g, tracks, &adj.relax, occ, eidx, &mut probes);
    }
    attach_probes(db, tech, g, topo, tracks, occ, &elem, &fills, &mut probes);
    // Counted here, on the `Routed` path only — a net that
    // provisional-attached pins then died `stub_blocked` committed
    // nothing, so the census name stays honest.
    stats.prov_committed += elem
        .iter()
        .zip(&elem_foreign)
        .filter(|(e, f)| e.is_some() && **f > 0)
        .count() as u64;
    phases.geom += tg.elapsed();
    res_hist.phase_add(Phase::Tail, tg.elapsed().as_nanos() as u64);
    NetOutcome::Routed(
        NetRoute {
            net: g.net,
            wires,
            vias: vias_out,
            connected: ordered_pins(&run.connected),
            projected: g
                .pin_nodes
                .iter()
                .enumerate()
                .filter(|(pi, _)| run.connected[*pi] && topo.projected[*pi])
                .map(|(_, &(p, _))| p)
                .collect(),
            fills,
        },
        probes,
        residuals,
    )
}

// ---------------------------------------------------------------------------
// Self-spacing closure (self-spacing.md Rule B)
// ---------------------------------------------------------------------------

/// Which committed element painted a piece — the closure pass's
/// rejection provenance. `Tree`/`PinShape` are immovable (rip-up
/// territory, never a notch rejection); `ProjStub`/`Access` are
/// pin-attach paint that can be dropped so the pin retries its next
/// candidate. `Ord` prefers `ProjStub` over `Access` when a prong
/// holds both — the stub is the smaller blast radius.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum PaintSrc {
    /// Tree paint: edges, strict/relaxed vias, their stubs, fills.
    Tree,
    /// Member pin metal (immovable) — the `pin_nodes` index rides
    /// along so the void pass can tell a cell pin (`MacroPin`) from
    /// an io port (`IoPort`) for the checker's drawn gate.
    PinShape(u32),
    /// Projected access stub of member pin `u32` (`pin_nodes` index).
    ProjStub(u32),
    /// Access-arc via + upper stub of member pin `u32`.
    Access(u32),
}

impl PaintSrc {
    /// The pin-attach paints — the only droppable sources.
    fn droppable(&self) -> bool {
        matches!(self, PaintSrc::ProjStub(_) | PaintSrc::Access(_))
    }
    /// `pin_nodes` index of the pin this paint attaches.
    fn pin(&self) -> usize {
        match self {
            PaintSrc::ProjStub(pi) | PaintSrc::Access(pi) => *pi as usize,
            _ => unreachable!(),
        }
    }
}

/// The extraction ledger: `(layer, line index) → sorted
/// `(lo, hi, src)` intervals on that line — every committed wire
/// segment, stub, fill and via plate carries its `PaintSrc` so the
/// closure can name (and reject) the element that painted a prong.
type PaintLines = BTreeMap<(u8, i32), Vec<(i32, i32, PaintSrc)>>;

/// The attach element a pin's legal paint came from — recorded so a
/// rejected element lands in that pin's tried-set. `Proj`/`Access`
/// elements may be *provisional* (`docs/e6-negotiation.md` §3.2
/// Mechanism B): painted over foreign `Net`/`Pin` marks in soft
/// `OccMode::Enabled` iterations, then recorded as `prov`/
/// `prov_pins` collisions at commit so both parties re-queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttachElem {
    /// A strict attach node in the tree — no extra paint committed.
    Strict,
    /// Projected attach: `(pin_shapes index, attach node)`.
    Proj(usize, u32),
    /// Access arc: `topo.access[pin]` index.
    Access(usize),
}

/// The attach-stage verdict — `hit_verdict`'s three-way split
/// specialized for extraction: `Obs`/foreign `ObsPin` are
/// immovable; foreign `Net`/`Pin` are negotiable *only* under the
/// soft-enabled gate; everything else is clean. Own-net marks of
/// every kind are free, matching `fill_blocked`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttachVerdict {
    Immovable,
    /// `k_foreign` — distinct foreign `Net`|`Pin` nets hit.
    Foreign(u32),
    Clean,
}

fn attach_verdict(hits: &[Hit], own: u32) -> AttachVerdict {
    for h in hits {
        match h.iv.who {
            Occupant::Obs(_) => return AttachVerdict::Immovable,
            Occupant::ObsPin(m) if m != own => {
                return AttachVerdict::Immovable;
            }
            _ => {}
        }
    }
    let mut foreign: Vec<u32> = Vec::new();
    for h in hits {
        let m = match h.iv.who {
            Occupant::Net(m) | Occupant::Pin(m) if m != own => m,
            _ => continue,
        };
        if !foreign.contains(&m) {
            foreign.push(m);
        }
    }
    if foreign.is_empty() {
        AttachVerdict::Clean
    } else {
        AttachVerdict::Foreign(foreign.len() as u32)
    }
}

/// One pooled attach candidate: `elem` is the identity the `Reject`
/// arm and `attach_probes` already understand; `foreign` is
/// `k_foreign` (0 = clean); `score` the §3.2 formula; `seq` the
/// gather counter — assigned Proj-loop-first then Access-loop, so
/// it folds the spec's `Proj-before-Access` + `original order` tail
/// keys into one monotone value.
struct AttachCand {
    elem: AttachElem,
    foreign: u32,
    score: u32,
    seq: u32,
    /// 0 = `Proj`, 1 = `Access` — kept explicit for the sort key.
    class: u8,
}

/// One closure outcome: `Done` carries the pass's admitted fills and
/// named residuals; `Reject` asks the caller to drop `pin`'s
/// committed attach element (`src`-tagged paint) and re-attach it on
/// the next candidate.
#[derive(Debug)]
enum ClosureResult {
    Done {
        fills: Vec<(LayerId, RectDbu)>,
        residuals: ClosureResiduals,
    },
    Reject {
        pin: usize,
        src: PaintSrc,
    },
}

/// The per-attempt attach-offer table `route_one_net` builds under
/// `wave_steer && mode == Enabled`: `offers[pi][k]` parallel to
/// `topo.attach[pi][k]`, plus the paired per-(pin, node)
/// `AttachBlockers` rows the post-wave census fold scopes into the
/// pin's `blk_*` fields (`drt-attach-blocker-scope`).
type AttachOffers = (Vec<Vec<AttachOffer>>, Vec<Vec<AttachBlockers>>);

/// Wave-steering offer plus its refusal class (`drt-neg-attach-stub`
/// Phase A): `price` is the §3.2 charge `extend_once` consumes;
/// `cls` records which verdict class produced it so the post-wave
/// census can attribute `neg_attach_stub` pins — observational only,
/// never read by routing decisions.
#[derive(Clone, Copy, Debug)]
struct AttachOffer {
    price: u32,
    cls: u8,
}

/// `AttachOffer::cls` values. Precedence clean, then foreign, then
/// immovable, then none mirrors the pin-level dominant-class read:
/// a node offering both a clean and a foreign candidate classifies
/// clean, since the clean attach is available if the node enters
/// the tree.
const OFFER_CLEAN: u8 = 0;
const OFFER_FOREIGN: u8 = 1;
const OFFER_IMMOVABLE: u8 = 2;
const OFFER_NONE: u8 = 3;

/// Distinct foreign `Net`/`Pin` owners seen across one offer node's
/// evaluation — `Net` marks are committed routes (rip-up-movable),
/// `Pin` marks are fixed io-port premarks. One instance per
/// `(pin, node)` pair in the offer table; the post-wave census fold
/// unions only the wall-capable nodes' sets into the pin's blocker
/// record (`drt-attach-blocker-scope`).
#[derive(Default)]
struct AttachBlockers {
    net: BTreeSet<u32>,
    pin: BTreeSet<u32>,
}

/// Records the foreign `Net`/`Pin` owners on `hits` — called only on
/// a `Foreign` verdict, where `attach_verdict` has already proven
/// the set nonempty.
fn collect_foreign_owners(hits: &[Hit], own: u32, blk: &mut AttachBlockers) {
    for h in hits {
        match h.iv.who {
            Occupant::Net(m) if m != own => {
                blk.net.insert(m);
            }
            Occupant::Pin(m) if m != own => {
                blk.pin.insert(m);
            }
            _ => {}
        }
    }
}

/// Cheapest §3.2 attach score `v` alone could commit for pin `pi`,
/// or `block_price` when `v` offers no admissible candidate
/// (`docs/e6-negotiation.md` §3.4 wave steering; the shipped value
/// is `ATTACH_BLOCK_PRICE`, `MazeConfig::attach_block_price`
/// overrides it for sweeps). Pure/read-only:
/// no paint, no tried-set mutation, no stats — the wave-side
/// projection of `try_pin_paint`'s candidate evaluation restricted
/// to one node, with `v` treated as the in-tree node. `hits`/`keys`
/// are caller-supplied scratch (the `edge_cost` discipline) so the
/// per-attempt table build allocates them once. `blk` accumulates
/// this offer node's foreign `Net`/`Pin` owners for the census —
/// the fold unions the wall-capable nodes' sets per pin; pass a
/// throwaway in contexts that do not attribute.
#[allow(clippy::too_many_arguments)]
fn attach_offer(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    topo: &NetTopo,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    pi: usize,
    v: u32,
    hist: u32,
    hard: bool,
    mode: OccMode,
    res_hist: &ResHist,
    hits: &mut Vec<Hit>,
    keys: &mut Vec<ResKey>,
    block_price: u32,
    blk: &mut AttachBlockers,
) -> AttachOffer {
    let (pin, ref strict) = g.pin_nodes[pi];
    if strict.contains(&v) {
        // A strict node in the tree means committed metal inside
        // the pin rect already — `try_pin_paint`'s early return.
        return AttachOffer {
            price: 0,
            cls: OFFER_CLEAN,
        };
    }
    // The provisional gate, identical to `try_pin_paint`: `Disabled`
    // runs soft iterations but skips `probe_collisions` at commit,
    // and the hard iteration blocks outright.
    let prov_enabled = !hard && mode == OccMode::Enabled;
    let res_active = prov_enabled && res_hist.pricing();
    let mut best = u32::MAX;
    let mut admissible = false;
    // Offer-class flags for the census (`drt-neg-attach-stub`): a
    // clean verdict counts only once the candidate survives the
    // mask gate (paintable); a foreign verdict counts at scan time
    // — the wall exists whether or not the provisional gate admits
    // it, which is exactly the `foreign_gate_off` population.
    let mut saw_clean = false;
    let mut saw_foreign = false;
    let mut saw_immovable = false;
    // Projected-pin access stubs — the `try_pin_paint` Proj arm
    // restricted to `v`: every `(shape, node)` pair on `v`'s layer.
    if topo.projected[pi] {
        for &(lid, r) in &pin_shapes(db, tech, pin) {
            if g.nodes[v as usize].layer != lid {
                continue;
            }
            let (x, y) = node_xy(g, tracks, v);
            let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
            // Adjacency first: `scan_stub` emits nothing for a
            // non-adjacent node — same skip as `try_pin_paint`.
            if x != cx && y != cy {
                continue;
            }
            hits.clear();
            scan_stub(g, tracks, occ, &topo.cover, v, lid.0, cx, cy, hits);
            let foreign = match attach_verdict(hits, g.net.0) {
                AttachVerdict::Immovable => {
                    saw_immovable = true;
                    continue;
                }
                AttachVerdict::Foreign(k) => {
                    saw_foreign = true;
                    collect_foreign_owners(hits, g.net.0, blk);
                    if !prov_enabled {
                        continue;
                    }
                    k
                }
                AttachVerdict::Clean => 0,
            };
            if (x != cx || y != cy) && !mask.seg_allowed(&topo.cover, lid.0, x, y, cx, cy) {
                continue;
            }
            saw_clean |= foreign == 0;
            keys.clear();
            if res_active
                && let Some(r) = stub_committed_rect(g, tracks, occ, v, lid.0, cx, cy)
            {
                res_hist.cells(occ, lid.0, &r, keys, CellSite::Attach);
            }
            if res_active {
                keys.sort_unstable();
                keys.dedup();
                let sum = keys
                    .iter()
                    .fold(0u32, |a, k| a.saturating_add(res_hist.get(k)));
                best = best.min(
                    (OCC_PENALTY + hist * HIST_STEP)
                        .saturating_mul(foreign)
                        .saturating_add(res_hist.step.saturating_mul(sum)),
                );
            } else {
                best = best.min((OCC_PENALTY + hist * HIST_STEP).saturating_mul(foreign));
            }
            admissible = true;
        }
    }
    // Pin-anchored access arcs landing at `v` — the `try_pin_paint`
    // Access arm restricted to `av.b == v`: default-pair via-rect
    // scans plus the upper-layer stub, same verdict/res_term path.
    for av in &topo.access[pi] {
        if av.b != v {
            continue;
        }
        let pair = &vias.pairs[av.lower as usize];
        let Some(di) = pair.default else {
            continue;
        };
        let vcand = &vias.candidates[pair.candidates[di as usize] as usize];
        hits.clear();
        for (dl, r) in &vcand.rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            let paint = RectDbu::new(av.x + r.xl, av.y + r.yl, av.x + r.xh, av.y + r.yh);
            let from = hits.len();
            occ.scan_rect(lid.0, &paint, hits);
            exempt_obs(&topo.cover, &paint, hits, from);
        }
        scan_stub(
            g,
            tracks,
            occ,
            &topo.cover,
            av.b,
            av.lower + 1,
            av.x,
            av.y,
            hits,
        );
        let foreign = match attach_verdict(hits, g.net.0) {
            AttachVerdict::Immovable => {
                saw_immovable = true;
                continue;
            }
            AttachVerdict::Foreign(k) => {
                saw_foreign = true;
                collect_foreign_owners(hits, g.net.0, blk);
                if !prov_enabled {
                    continue;
                }
                k
            }
            AttachVerdict::Clean => 0,
        };
        saw_clean |= foreign == 0;
        keys.clear();
        if res_active {
            for (dl, r) in &vcand.rects {
                let DrcLayer::Routing(lid) = dl else {
                    continue;
                };
                res_hist.cells(
                    occ,
                    lid.0,
                    &RectDbu::new(av.x + r.xl, av.y + r.yl, av.x + r.xh, av.y + r.yh),
                    keys,
                    CellSite::Attach,
                );
            }
            if let Some(r) = stub_committed_rect(g, tracks, occ, av.b, av.lower + 1, av.x, av.y)
            {
                res_hist.cells(occ, av.lower + 1, &r, keys, CellSite::Attach);
            }
            keys.sort_unstable();
            keys.dedup();
            let sum = keys
                .iter()
                .fold(0u32, |a, k| a.saturating_add(res_hist.get(k)));
            best = best.min(
                (OCC_PENALTY + hist * HIST_STEP)
                    .saturating_mul(foreign)
                    .saturating_add(res_hist.step.saturating_mul(sum)),
            );
        } else {
            best = best.min((OCC_PENALTY + hist * HIST_STEP).saturating_mul(foreign));
        }
        admissible = true;
    }
    let cls = if saw_clean {
        OFFER_CLEAN
    } else if saw_foreign {
        OFFER_FOREIGN
    } else if saw_immovable {
        OFFER_IMMOVABLE
    } else {
        OFFER_NONE
    };
    AttachOffer {
        price: if admissible { best } else { block_price },
        cls,
    }
}

/// Paints pin `pi`'s best legal attach element — the extraction-time
/// version of `hit_verdict`'s `legal`, pooled per
/// `docs/e6-negotiation.md` §3.2 (Mechanism B): every admissible
/// untried `Proj` (shape × in-tree attach node, `x == cx || y == cy`,
/// `mask.seg_allowed`) and `Access` (in-tree landing, default via
/// pair, untried arc) candidate gathers into one list ordered by
/// `(k_foreign > 0, score, Proj-before-Access, original order)` —
/// clean strictly precedes provisional regardless of score. The
/// first candidate painted is the one `close_self_spacing` judges; a
/// `ClosureResult::Reject` consumes its try and the retry advances.
///
/// Provisional attach exists only under `!hard &&
/// OccMode::Enabled`: a candidate refused *only* by foreign
/// `Net`/`Pin` hits pools provisionally — painted, probed, and
/// recorded as `prov`/`prov_pins` collisions at commit so the
/// attaching net re-queues (`drt-attach-probes` machinery). `Obs`/
/// foreign `ObsPin` refusals stay immovable hard skips, and only
/// they consume `tried_proj`/`tried_arc` — foreign-hit evaluation
/// alone consumes none, so `hard` and `OccMode::Disabled` keep
/// today's unconditional foreign-mark block byte-identically.
///
/// `stats` accumulates the observational `AttachStats` census;
/// `foreign` is an out-param carrying the winning candidate's
/// `k_foreign` (`0` for `Strict`/clean/`None`) so the caller's
/// parallel `elem_foreign` vec can mark live provisional paints for
/// the `Reject` arm and the `Routed` commit count.
#[allow(clippy::too_many_arguments)]
fn try_pin_paint(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    topo: &NetTopo,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    run: &NetRun,
    debug: bool,
    pi: usize,
    hist: u32,
    hard: bool,
    mode: OccMode,
    res_hist: &ResHist,
    hlines: &mut PaintLines,
    vlines: &mut PaintLines,
    vplaced: &mut BTreeMap<(u8, i32, i32), PaintSrc>,
    tried_proj: &mut BTreeSet<(usize, u32)>,
    tried_arc: &mut BTreeSet<usize>,
    stats: &mut AttachStats,
    foreign: &mut u32,
    census: &mut AttachAttemptCensus,
) -> Option<AttachElem> {
    *foreign = 0;
    let (pin, ref strict) = g.pin_nodes[pi];
    let tally = census.entry(pin).or_default();
    if strict.iter().any(|&v| run.in_tree[v as usize]) {
        tally.outcome = Some(AttachPinOutcome::Attached {
            kind: AttachElemKind::Strict,
            provisional: false,
        });
        return Some(AttachElem::Strict);
    }
    // The provisional gate: `Disabled` runs soft iterations but
    // skips `probe_collisions` at commit, so a provisional attach
    // there would commit unrecorded violations — it keeps the
    // unconditional foreign-mark block. The hard iteration blocks
    // outright.
    let prov_enabled = !hard && mode == OccMode::Enabled;
    // Same read-side gate as `edge_cost`: the res-history term only
    // prices once the store is live.
    let res_active = prov_enabled && res_hist.pricing();
    let mut cands: Vec<AttachCand> = Vec::new();
    let mut seq = 0u32;
    let mut keys: Vec<ResKey> = Vec::new();
    // Last-call skip histogram for the attach census — accumulated
    // on every call, stored only by the absorbing `None` below.
    let mut skips = AttachSkips::default();
    if strict.is_empty() && !topo.projected[pi] {
        skips.no_proj_window = 1;
    }
    if topo.access[pi].is_empty() {
        skips.no_access = 1;
    }
    // Projected-pin access stubs: `project_attach` attaches at an
    // in-region node within one track of the pin rect, but the pin's
    // metal may not reach the shape committed at that node — paint
    // the single-axis stub closing the gap (the node's x or y lies
    // inside the rect's covered range by `project_attach`
    // construction, so the stub is always axis-aligned).
    if topo.projected[pi] {
        for (si, &(lid, r)) in pin_shapes(db, tech, pin).iter().enumerate() {
            for &v in &topo.attach[pi] {
                // The combined filter is split into one `if` per
                // skip reason — identical short-circuit semantics,
                // the census histogram needs the attribution.
                if g.nodes[v as usize].layer != lid {
                    skips.layer_mismatch += 1;
                    continue;
                }
                if !run.in_tree[v as usize] {
                    skips.not_in_tree += 1;
                    continue;
                }
                if tried_proj.contains(&(si, v)) {
                    skips.tried += 1;
                    continue;
                }
                let (x, y) = node_xy(g, tracks, v);
                let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
                // Adjacency first: `scan_stub` provably emits nothing
                // for a non-adjacent node (both `nx == x`/`ny == y`
                // arms fail), so this reproduces the old fall-through
                // `continue` exactly — and cheaper.
                if x != cx && y != cy {
                    skips.nonadjacent += 1;
                    continue;
                }
                let mut hits = Vec::new();
                stats.stub_scans += 1;
                scan_stub(g, tracks, occ, &topo.cover, v, lid.0, cx, cy, &mut hits);
                stats.verdict_calls += 1;
                let foreign = match attach_verdict(&hits, g.net.0) {
                    AttachVerdict::Immovable => {
                        tried_proj.insert((si, v));
                        skips.immovable += 1;
                        tally.immovable += 1;
                        continue;
                    }
                    AttachVerdict::Foreign(k) => {
                        if !prov_enabled {
                            skips.foreign_gate_off += 1;
                            continue;
                        }
                        k
                    }
                    AttachVerdict::Clean => 0,
                };
                // The access stub is committed metal: on a masked layer
                // it must stay inside this net's own pin rect union —
                // a stub through uncovered hull is the exact class the
                // mask exists to kill, so the candidate is skipped
                // rather than emitted. `seg_allowed` failure consumes
                // nothing: occupancy is immutable across `'outer`
                // passes, so re-evaluating next pass is free. A
                // degenerate (node-inside-rect) stub paints nothing
                // and needs no check.
                if (x != cx || y != cy) && !mask.seg_allowed(&topo.cover, lid.0, x, y, cx, cy) {
                    skips.mask_skip += 1;
                    continue;
                }
                keys.clear();
                if res_active
                    && let Some(r) = stub_committed_rect(g, tracks, occ, v, lid.0, cx, cy)
                {
                    res_hist.cells_nonzero(occ, lid.0, &r, &mut keys, CellSite::Attach);
                }
                if res_active {
                    keys.sort_unstable();
                    keys.dedup();
                }
                let res_term = if res_active {
                    res_hist.stats.bump(|s| &s.attach_cands, 1);
                    res_hist.res_term(&keys)
                } else {
                    0
                };
                let score = (OCC_PENALTY + hist * HIST_STEP)
                    .saturating_mul(foreign)
                    .saturating_add(res_term);
                stats.cand_evals += 1;
                cands.push(AttachCand {
                    elem: AttachElem::Proj(si, v),
                    foreign,
                    score,
                    seq,
                    class: 0,
                });
                seq += 1;
            }
        }
    }
    // Pin-anchored access arcs: the via plate + upper stub is
    // committed metal — under the provisional gate a candidate
    // refused only by foreign `Net`/`Pin` marks pools like a `Proj`
    // stub; `Obs`/foreign `ObsPin` consume the arc's try.
    for (ai, av) in topo.access[pi].iter().enumerate() {
        if !run.in_tree[av.b as usize] {
            skips.not_in_tree += 1;
            continue;
        }
        if tried_arc.contains(&ai) {
            skips.tried += 1;
            continue;
        }
        let pair = &vias.pairs[av.lower as usize];
        let Some(di) = pair.default else {
            skips.no_arc += 1;
            continue;
        };
        let vcand = &vias.candidates[pair.candidates[di as usize] as usize];
        let mut hits = Vec::new();
        for (dl, r) in &vcand.rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            let paint = RectDbu::new(av.x + r.xl, av.y + r.yl, av.x + r.xh, av.y + r.yh);
            let from = hits.len();
            occ.scan_rect(lid.0, &paint, &mut hits);
            exempt_obs(&topo.cover, &paint, &mut hits, from);
        }
        stats.stub_scans += 1;
        scan_stub(
            g,
            tracks,
            occ,
            &topo.cover,
            av.b,
            av.lower + 1,
            av.x,
            av.y,
            &mut hits,
        );
        stats.verdict_calls += 1;
        let foreign = match attach_verdict(&hits, g.net.0) {
            AttachVerdict::Immovable => {
                tried_arc.insert(ai);
                skips.immovable += 1;
                tally.immovable += 1;
                if debug
                    && let Some(h) = hits.iter().find(|h| match h.iv.who {
                        Occupant::Obs(_) => true,
                        Occupant::ObsPin(m) => m != g.net.0,
                        _ => false,
                    })
                {
                    let who = match h.iv.who {
                        Occupant::Obs(c) => format!("Obs(cell#{c})"),
                        Occupant::ObsPin(m) => format!("ObsPin(net#{m})"),
                        Occupant::Net(m) => format!("Net(net#{m})"),
                        Occupant::Pin(m) => format!("Pin(net#{m})"),
                    };
                    eprintln!(
                        "DBG   access-block pin#{pi} via=({},{}) l={} b={} who={who} \
                         iv=[{},{}]@{}",
                        av.x, av.y, av.lower, av.b, h.lo, h.hi, h.line
                    );
                }
                continue;
            }
            AttachVerdict::Foreign(k) => {
                if !prov_enabled {
                    skips.foreign_gate_off += 1;
                    continue;
                }
                k
            }
            AttachVerdict::Clean => 0,
        };
        keys.clear();
        if res_active {
            for (dl, r) in &vcand.rects {
                let DrcLayer::Routing(lid) = dl else {
                    continue;
                };
                res_hist.cells_nonzero(
                    occ,
                    lid.0,
                    &RectDbu::new(av.x + r.xl, av.y + r.yl, av.x + r.xh, av.y + r.yh),
                    &mut keys,
                    CellSite::Attach,
                );
            }
            if let Some(r) = stub_committed_rect(g, tracks, occ, av.b, av.lower + 1, av.x, av.y) {
                res_hist.cells_nonzero(occ, av.lower + 1, &r, &mut keys, CellSite::Attach);
            }
            keys.sort_unstable();
            keys.dedup();
        }
        let res_term = if res_active {
            res_hist.stats.bump(|s| &s.attach_cands, 1);
            res_hist.res_term(&keys)
        } else {
            0
        };
        let score = (OCC_PENALTY + hist * HIST_STEP)
            .saturating_mul(foreign)
            .saturating_add(res_term);
        stats.cand_evals += 1;
        cands.push(AttachCand {
            elem: AttachElem::Access(ai),
            foreign,
            score,
            seq,
            class: 1,
        });
        seq += 1;
    }
    // `(k_foreign > 0)` carries the clean-first guarantee — a clean
    // candidate spanning history-priced buckets can outscore a
    // provisional one numerically, so the flag, not the score,
    // orders the classes. `class` keeps `Proj` ahead of `Access` on
    // score ties (today's preference); `seq` is the within-class
    // enumeration order.
    cands.sort_by_key(|c| (c.foreign > 0, c.score, c.class, c.seq));
    stats.foreign_pooled += cands.iter().filter(|c| c.foreign > 0).count() as u64;
    // `None` is absorbing within an attempt — candidate admissibility
    // only shrinks (`tried_*` inserts are permanent; `in_tree`,
    // `topo.*`, `occ`, `prov_enabled` are attempt-static) — so the
    // stored `Refused` is necessarily the terminal call's.
    let Some(w) = cands.first() else {
        // `RejectExhausted` iff every pooled candidate was painted
        // then consumed by `ClosureResult::Reject`: reject consumes
        // are fixed during this call while `tally.immovable` already
        // carries this call's fresh immovable consumes. Static skips
        // may coexist — they never pooled.
        let kind = if tally.reject > 0 && tally.immovable == 0 {
            AttachRefusal::RejectExhausted { skips }
        } else {
            AttachRefusal::Empty { skips }
        };
        tally.outcome = Some(AttachPinOutcome::Refused(kind));
        return None;
    };
    if w.foreign > 0 {
        stats.prov_painted += 1;
    }
    *foreign = w.foreign;
    match w.elem {
        AttachElem::Proj(si, v) => {
            let &(lid, r) = &pin_shapes(db, tech, pin)[si];
            let (x, y) = node_xy(g, tracks, v);
            let (cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh));
            if x == cx {
                if y != cy {
                    vlines.entry((lid.0, x)).or_default().push((
                        cy.min(y),
                        cy.max(y),
                        PaintSrc::ProjStub(pi as u32),
                    ));
                }
            } else {
                hlines.entry((lid.0, y)).or_default().push((
                    cx.min(x),
                    cx.max(x),
                    PaintSrc::ProjStub(pi as u32),
                ));
            }
        }
        AttachElem::Access(ai) => {
            let av = &topo.access[pi][ai];
            vplaced.insert((av.lower, av.x, av.y), PaintSrc::Access(pi as u32));
            let (bx, by) = node_xy(g, tracks, av.b);
            if bx == av.x {
                if by != av.y {
                    vlines.entry((av.lower + 1, bx)).or_default().push((
                        by.min(av.y),
                        by.max(av.y),
                        PaintSrc::Access(pi as u32),
                    ));
                }
            } else {
                hlines.entry((av.lower + 1, by)).or_default().push((
                    bx.min(av.x),
                    bx.max(av.x),
                    PaintSrc::Access(pi as u32),
                ));
            }
        }
        AttachElem::Strict => unreachable!(),
    }
    tally.outcome = Some(AttachPinOutcome::Attached {
        kind: match w.elem {
            AttachElem::Proj(..) => AttachElemKind::Proj,
            AttachElem::Access(..) => AttachElemKind::Access,
            AttachElem::Strict => unreachable!(),
        },
        provisional: w.foreign > 0,
    });
    Some(w.elem)
}

/// Drops every interval / via placement tagged `src` — the rejected
/// attach element's paint, so the rebuilt piece set no longer holds
/// it.
fn remove_paint(
    src: PaintSrc,
    hlines: &mut PaintLines,
    vlines: &mut PaintLines,
    vplaced: &mut BTreeMap<(u8, i32, i32), PaintSrc>,
) {
    for ivs in hlines.values_mut() {
        ivs.retain(|&(_, _, s)| s != src);
    }
    for ivs in vlines.values_mut() {
        ivs.retain(|&(_, _, s)| s != src);
    }
    vplaced.retain(|_, s| *s != src);
}

/// Sort-stable piece key for the notch fixpoint: rect context plus a
/// birth sequence. Iterating pieces by this key reproduces the stable
/// `sort_by_key` order the pairwise scan used — equal rects order by
/// insertion, matching the append-then-stable-sort the old loop did.
type PieceKey = (i32, i32, i32, i32, u64);

/// One layer's notch-fixpoint state. `notch_axis`/`try_fill` verdicts
/// are pure in the two piece rects — occupancy, masks and cover are
/// read-only for the whole `close_self_spacing` call — so a pair's
/// outcome never changes; only a newly committed fill can raise new
/// pairs. `cand` therefore holds exactly the unadjudicated notch
/// pairs in pair order, and draining it reproduces the
/// rescan-per-fill loop's `try_fill` call order without the
/// O(fills × pieces²) re-walk (`drt-closure-cost`).
///
/// `cand` holds one pair per distinct rect pair — the `PieceKey`
/// minimum — not one per piece pair (`perf-drt-closure-pairs`). All
/// pieces sharing a rect raise pairs with identical rect-keys, and
/// the `seen` adjudication mark keys on rects, so among the
/// `|A|×|B|` piece pairs over rects `A`/`B` only the minimum
/// `PieceKey` pair can ever pass `seen.insert`; every other pair was
/// guaranteed a `continue` at pop. Enumerating just the
/// `PieceKey`-minimum piece of each rect (`rect_min`, first
/// committed — equal rects order by `next`) therefore preserves the
/// adjudication-relevant pop stream exactly while removing the
/// duplicate-rect pop churn the picorv32 s4 iter-6 leg measured at
/// 2.8 G `cl_pairs`. Literal `cand` contents differ from the
/// all-pairs frontier by exactly those guaranteed skips.
struct LayerPieces {
    /// Pieces keyed by `PieceKey`; iteration order is pair-scan order.
    map: BTreeMap<PieceKey, (RectDbu, BTreeSet<PaintSrc>)>,
    /// `PieceKey`-minimum piece per distinct rect — the first
    /// committed, since equal rects order by `next`. Only these
    /// representatives enumerate notch candidates.
    rect_min: BTreeMap<RectDbu, PieceKey>,
    /// Unadjudicated notch pairs, `(earlier, later)` in `PieceKey`
    /// order — the order the pairwise scan reached them. One entry
    /// per distinct rect pair.
    cand: BTreeSet<(PieceKey, PieceKey)>,
    /// Adjudicated notch pairs by rect (`Ord`-min/max canonical
    /// order). `add` skips re-inserting pairs already here: without
    /// the gate every committed fill re-generated *all* historical
    /// pairs into `cand`, which then popped only to `seen`-skip —
    /// the `_40362_`-class closure churn the picorv32 s4 leg
    /// measured at 50–169 M `cl_pairs`/iter. Skipping is
    /// output-invariant: a seen pair's pop outcome was always
    /// `continue`, and piece rects are immutable so the verdict
    /// can never change.
    seen: BTreeSet<(RectDbu, RectDbu)>,
    next: u64,
    s: i32,
}

impl LayerPieces {
    fn new(
        ps: Vec<(RectDbu, BTreeSet<PaintSrc>)>,
        s: i32,
        phases: &mut RoutePhases,
    ) -> Self {
        let mut lp = Self {
            map: BTreeMap::new(),
            rect_min: BTreeMap::new(),
            cand: BTreeSet::new(),
            seen: BTreeSet::new(),
            next: 0,
            s,
        };
        for (r, srcs) in ps {
            let k = (r.xl, r.yl, r.xh, r.yh, lp.next);
            lp.next += 1;
            lp.map.insert(k, (r, srcs));
            lp.rect_min.entry(r).or_insert(k);
        }
        // Every notch pair satisfies the scan's x-break window
        // (`q.xl < p.xh + s`), so `notch_axis` alone enumerates the
        // candidate set — over the rect-min representatives, which
        // already cover every distinct rect pair once.
        let mut items: Vec<(PieceKey, RectDbu)> = lp
            .rect_min
            .iter()
            .map(|(&r, &k)| (k, r))
            .collect();
        items.sort_by_key(|&(k, _)| k);
        for a in 0..items.len() {
            for b in a + 1..items.len() {
                let (ka, ra) = items[a];
                let (kb, rb) = items[b];
                if rb.xl >= ra.xh + s {
                    break;
                }
                phases.cl_pair_tests += 1;
                if notch_axis(&ra, &rb, s).is_some() {
                    phases.cl_notch_pairs += 1;
                    lp.cand.insert((ka, kb));
                }
            }
        }
        phases.cl_map_max = phases.cl_map_max.max(lp.map.len() as u64);
        phases.cl_cand_max = phases.cl_cand_max.max(lp.cand.len() as u64);
        lp
    }

    /// Commit piece `r`: register it and, when it is the rect's
    /// `PieceKey` minimum, enumerate its notch pairs against every
    /// existing rect-min piece — the only pairs an addition can
    /// raise that are not guaranteed `seen`-skips.
    fn add(&mut self, r: RectDbu, srcs: BTreeSet<PaintSrc>, phases: &mut RoutePhases) {
        phases.cl_add_calls += 1;
        let k = (r.xl, r.yl, r.xh, r.yh, self.next);
        self.next += 1;
        self.map.insert(k, (r, srcs));
        phases.cl_map_max = phases.cl_map_max.max(self.map.len() as u64);
        if self.rect_min.contains_key(&r) {
            return;
        }
        self.rect_min.insert(r, k);
        // Same x-break window as `new`: `rr.xl >= r.xh + s` puts the
        // partner a full spacing past `r`'s right edge, and `RectDbu`
        // order is xl-primary so every later entry is past it too.
        for (&rr, &rk) in &self.rect_min {
            if rr == r {
                continue;
            }
            if rr.xl >= r.xh + self.s {
                break;
            }
            phases.cl_pair_tests += 1;
            if notch_axis(&r, &rr, self.s).is_some() {
                phases.cl_notch_pairs += 1;
                // Same canonical key the pop loop builds from the
                // pair's rects — `Ord::min`/`max` is symmetric, so
                // the PieceKey order of `p`/`q` does not matter.
                if self.seen.contains(&(r.min(rr), r.max(rr))) {
                    continue;
                }
                self.cand
                    .insert(if k < rk { (k, rk) } else { (rk, k) });
            }
        }
        phases.cl_cand_max = phases.cl_cand_max.max(self.cand.len() as u64);
    }
}

/// Same-net self-spacing closure (self-spacing.md Rule B). Builds the
/// committed piece set per routing layer — merged wire rects, via
/// plates, member pin metal — and scans each layer's pieces pairwise
/// for facing-edge disjointness under `s_l`. Each notch is closed
/// with a fill rect admitted under the same mask/occupancy scans as
/// every committed shape, iterated to fixpoint; an inadmissible notch
/// rejects a droppable attach element (`Reject`) or — when both
/// prongs are tree/pin paint — lands in `residuals`, named and
/// visible.
#[allow(clippy::too_many_arguments)]
fn close_self_spacing(
    db: &DesignDb,
    tech: &TechDb,
    g: &NetGraph,
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
    vias: &ViaTable,
    hlines: &PaintLines,
    vlines: &PaintLines,
    vplaced: &BTreeMap<(u8, i32, i32), PaintSrc>,
    phases: &mut RoutePhases,
) -> ClosureResult {
    let tbuild = std::time::Instant::now();
    let mut pieces: BTreeMap<u8, Vec<(RectDbu, BTreeSet<PaintSrc>)>> = BTreeMap::new();
    for (vertical, lines) in [(false, hlines), (true, vlines)] {
        for (&(l, t), ivs) in lines {
            phases.cl_lines += 1;
            phases.cl_intervals += ivs.len() as u64;
            let w2 = occ.halfw[l as usize];
            let mut sorted = ivs.clone();
            sorted.sort_unstable();
            let mut cur: Option<(i32, i32, BTreeSet<PaintSrc>)> = None;
            for &(a, b, src) in &sorted {
                match &mut cur {
                    Some((_, chi, cs)) if a <= *chi => {
                        *chi = (*chi).max(b);
                        cs.insert(src);
                    }
                    _ => {
                        if let Some((clo, chi, cs)) = cur.take() {
                            phases.cl_pieces += 1;
                            pieces.entry(l).or_default().push((
                                if vertical {
                                    RectDbu::new(t - w2, clo, t + w2, chi)
                                } else {
                                    RectDbu::new(clo, t - w2, chi, t + w2)
                                },
                                cs,
                            ));
                        }
                        cur = Some((a, b, BTreeSet::from([src])));
                    }
                }
            }
            if let Some((clo, chi, cs)) = cur {
                phases.cl_pieces += 1;
                pieces.entry(l).or_default().push((
                    if vertical {
                        RectDbu::new(t - w2, clo, t + w2, chi)
                    } else {
                        RectDbu::new(clo, t - w2, chi, t + w2)
                    },
                    cs,
                ));
            }
        }
    }
    for (&(l, x, y), &src) in vplaced {
        let pair = &vias.pairs[l as usize];
        let Some(di) = pair.default else {
            continue;
        };
        for (dl, r) in &vias.candidates[pair.candidates[di as usize] as usize].rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            phases.cl_pieces += 1;
            pieces.entry(lid.0).or_default().push((
                RectDbu::new(x + r.xl, y + r.yl, x + r.xh, y + r.yh),
                BTreeSet::from([src]),
            ));
        }
    }
    for &(pin, _) in &g.pin_nodes {
        for (lid, r) in pin_shapes(db, tech, pin) {
            phases.cl_pieces += 1;
            pieces
                .entry(lid.0)
                .or_default()
                .push((r, BTreeSet::from([PaintSrc::PinShape(pin.0)])));
        }
    }
    phases.cl_build_ns += tbuild.elapsed();

    let mut fills: Vec<(LayerId, RectDbu)> = Vec::new();
    let mut residuals = ClosureResiduals::default();
    for (l, ps) in pieces {
        phases.cl_pieces += ps.len() as u64;
        let s = occ.spc[l as usize];
        // A prong pair is adjudicated once: an admitted fill bridges
        // it (the prongs stay disjoint pieces, so without this mark
        // the same pair re-fires every fixpoint pass) and a failed one
        // is either a named residual or a Reject. Pair verdicts are
        // pure in the piece rects, so `LayerPieces::cand` holds the
        // unadjudicated notch pairs in scan order — draining it visits
        // each pair once, in the same order the rescan reached it.
        let mut lp = LayerPieces::new(ps, s, phases);
        let mut seen_holes: BTreeSet<RectDbu> = BTreeSet::new();
        'fp: loop {
            phases.cl_fp_rounds += 1;
            while let Some((ka, kb)) = lp.cand.pop_first() {
                phases.cl_pair_evals += 1;
                let (p, q) = (lp.map[&ka].0, lp.map[&kb].0);
                let Some(axis) = notch_axis(&p, &q, s) else {
                    continue;
                };
                let key = (p.min(q), p.max(q));
                if !lp.seen.insert(key) {
                    phases.cl_seen_skips += 1;
                    continue;
                }
                phases.cl_try_fills += 1;
                let tfill = std::time::Instant::now();
                let tf = try_fill(
                    db, tech, occ, mask, cover, g.net, l, &p, &q, axis, phases,
                );
                phases.cl_fill_ns += tfill.elapsed();
                match tf {
                    Some(f) => {
                        phases.cl_fills += 1;
                        phases.cl_fix_rounds += 1;
                        fills.push((LayerId(l), f));
                        lp.add(f, BTreeSet::from([PaintSrc::Tree]), phases);
                    }
                    None => {
                        // Smallest droppable src (Ord: ProjStub
                        // before Access — the smaller blast radius).
                        let mut srcs: BTreeSet<PaintSrc> = lp.map[&ka]
                            .1
                            .iter()
                            .chain(&lp.map[&kb].1)
                            .copied()
                            .filter(PaintSrc::droppable)
                            .collect();
                        if let Some(src) = srcs.pop_first() {
                            phases.cl_rejects += 1;
                            return ClosureResult::Reject {
                                pin: src.pin(),
                                src,
                            };
                        }
                        phases.cl_res_notch += 1;
                        residuals.notches.push(NotchResidual {
                            net: g.net,
                            layer: LayerId(l),
                            a: p,
                            b: q,
                        });
                    }
                }
            }
            phases.cl_fix_rounds += 1;
            // Void-closure (`residuals.md` §3): a void-fill merges
            // into its enclosing walls — it cannot open a new notch —
            // but it can stitch components into a fresh enclosure, so
            // the fixpoint reruns while fills still commit.
            phases.cl_void_calls += 1;
            let tvoid = std::time::Instant::now();
            let void_progress = close_voids(
                db,
                tech,
                g,
                occ,
                mask,
                cover,
                l,
                &mut lp,
                &mut fills,
                &mut seen_holes,
                &mut residuals.holes,
                phases,
            );
            phases.cl_void_ns += tvoid.elapsed();
            if void_progress {
                phases.cl_void_progress += 1;
            } else {
                break 'fp;
            }
        }
    }
    // `residuals.md` §1: identical fill rects — separate prong pairs
    // facing one gap — collapse to one committed `RECT`; overlapping
    // but distinct fills stay.
    fills.sort_unstable();
    fills.dedup();
    ClosureResult::Done { fills, residuals }
}

/// The `MINENCLOSEDAREA` bound the deck applies on layer `l` — only
/// layers carrying a `*.7` hole rule (the checker's `HOLE_RULES`
/// layer set) get the void pass; the bound is the LEF value, else the
/// same deck-pinned fallback `check_hole_report` uses.
fn hole_bound(tech: &TechDb, l: u8) -> Option<i64> {
    let rl = &tech.routing_layers[l as usize];
    let ruled = crate::drc::area::HOLE_RULES
        .iter()
        .any(|r| r.layer == tech.strings.resolve(rl.name));
    if !ruled {
        return None;
    }
    Some(if rl.min_enclosed_area_dbu2 > 0 {
        rl.min_enclosed_area_dbu2
    } else {
        crate::drc::area::HOLE_FALLBACK_DBU2
    })
}

/// Void-closure pass (`residuals.md` §3): enclosed voids under the
/// layer's `MINENCLOSEDAREA` bound get their free-rect decomposition
/// committed as same-net fills iff every covering rect passes
/// `fill_admitted` (all-or-nothing per void); an unfillable
/// under-bound void lands named in `hole_residuals`. The component /
/// solid / obs model mirrors `check_hole_report` exactly: drawn
/// components only (`MacroPin`-only islands are not evaluated),
/// `solid` is every member rect overlapping the component window —
/// foreign committed marks included, `Obs(u32::MAX)` PDN/netless
/// metal counts as real paint — and a void touching an `Obs`
/// abstract is real content: discarded, never filled, never a
/// residual. Returns true when any fill committed, so the caller can
/// re-run the notch fixpoint.
#[allow(clippy::too_many_arguments)]
fn close_voids(
    db: &DesignDb,
    tech: &TechDb,
    g: &NetGraph,
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
    l: u8,
    lp: &mut LayerPieces,
    fills: &mut Vec<(LayerId, RectDbu)>,
    seen_holes: &mut BTreeSet<RectDbu>,
    hole_residuals: &mut Vec<HoleResidual>,
    phases: &mut RoutePhases,
) -> bool {
    let Some(bound) = hole_bound(tech, l) else {
        return false;
    };
    let own = g.net.0;
    let sh = |r: &RectDbu, srcs: &BTreeSet<PaintSrc>| ShapeRect {
        rect: *r,
        src: match srcs.iter().next() {
            Some(&PaintSrc::PinShape(pi)) if srcs.len() == 1 => {
                if db.pin_cells[pi as usize].is_some() {
                    ShapeSrc::MacroPin
                } else {
                    ShapeSrc::IoPort
                }
            }
            _ => ShapeSrc::SignalWire,
        },
        net: None,
        group: 0,
    };
    let ls = LayerShapes::from_rects(lp.map.values().map(|(r, s)| sh(r, s)).collect());
    let comps = union::components(&ls);
    let mut progress = false;
    let mut hits = Vec::new();
    for members in &comps.members {
        if !members
            .iter()
            .any(|&i| is_drawn(ls.rects[i as usize].src))
        {
            continue;
        }
        phases.cl_components += 1;
        let mrects = comp_rects(&ls, members);
        let window = rect_bbox(&mrects);
        let mut solid: Vec<RectDbu> = lp
            .map
            .values()
            .map(|(r, _)| *r)
            .filter(|r| {
                r.xl < window.xh && r.xh > window.xl && r.yl < window.yh && r.yh > window.yl
            })
            .collect();
        let mut obs: Vec<RectDbu> = Vec::new();
        hits.clear();
        phases.cl_scan_rects += 1;
        occ.scan_rect(l, &window, &mut hits);
        for h in hits.drain(..) {
            match h.iv.who {
                Occupant::Obs(u32::MAX) => solid.push(hit_bbox(&h)),
                Occupant::Obs(_) => obs.push(hit_bbox(&h)),
                Occupant::ObsPin(m) | Occupant::Net(m) | Occupant::Pin(m) if m != own => {
                    solid.push(hit_bbox(&h))
                }
                _ => {}
            }
        }
        phases.cl_solid += solid.len() as u64;
        for hole in union::enclosed_voids(&solid, window) {
            phases.cl_holes += 1;
            if hole.area_dbu2 >= bound {
                continue;
            }
            let obs_hit = hole
                .rects
                .iter()
                .any(|f| obs.iter().any(|o| overlaps_closed(f, o)));
            if obs_hit || !seen_holes.insert(hole.bbox) {
                continue;
            }
            let admitted = hole
                .rects
                .iter()
                .all(|f| fill_admitted(occ, mask, cover, own, l, f, phases));
            if admitted {
                for f in &hole.rects {
                    phases.cl_void_fills += 1;
                    fills.push((LayerId(l), *f));
                    lp.add(*f, BTreeSet::from([PaintSrc::Tree]), phases);
                }
                progress = true;
            } else {
                phases.cl_res_hole += 1;
                hole_residuals.push(HoleResidual {
                    net: g.net,
                    layer: LayerId(l),
                    region: hole.bbox,
                    area_dbu2: hole.area_dbu2,
                    bound_dbu2: bound,
                });
            }
        }
    }
    progress
}

/// The notch signature (`self-spacing.md`): `p`/`q` disjoint, facing
/// edges overlapping or line-touching on the other axis, gap in
/// `(0, s)`. Returns the gap axis.
fn notch_axis(p: &RectDbu, q: &RectDbu, s: i32) -> Option<Axis> {
    let ov_x = p.xh.min(q.xh) - p.xl.max(q.xl);
    let ov_y = p.yh.min(q.yh) - p.yl.max(q.yl);
    if ov_x > 0 && ov_y > 0 {
        return None;
    }
    if ov_x < 0 && ov_x > -s && ov_y >= 0 {
        return Some(Axis::X);
    }
    if ov_y < 0 && ov_y > -s && ov_x >= 0 {
        return Some(Axis::Y);
    }
    None
}

/// The open gap between the facing edges of a `notch_axis` pair —
/// the region `try_fill` paints, minus its ±1 grow into the prongs.
/// Degenerate (line-width) gaps are exact too: `rect_covered` treats
/// them as interval coverage.
fn notch_gap(p: &RectDbu, q: &RectDbu, axis: Axis) -> RectDbu {
    match axis {
        Axis::X => {
            let (lo, hi) = if p.xh <= q.xl { (p.xh, q.xl) } else { (q.xh, p.xl) };
            RectDbu::new(lo, p.yl.max(q.yl), hi, p.yh.min(q.yh))
        }
        Axis::Y => {
            let (lo, hi) = if p.yh <= q.yl { (p.yh, q.yl) } else { (q.yh, p.yl) };
            RectDbu::new(p.xl.max(q.xl), lo, p.xh.min(q.xh), hi)
        }
    }
}

/// Closed-overlap (boundary touch counts — Magic merges on contact).
fn overlaps_closed(a: &RectDbu, b: &RectDbu) -> bool {
    a.xl <= b.xh && a.xh >= b.xl && a.yl <= b.yh && a.yh >= b.yl
}

/// Does `h` block committed paint for `own` net — the emit-time
/// verdict (same predicate as `try_pin_paint`'s arc scan).
pub(crate) fn fill_blocked(h: &Hit, own: u32) -> bool {
    match h.iv.who {
        Occupant::Obs(_) => true,
        Occupant::ObsPin(m) | Occupant::Net(m) | Occupant::Pin(m) => m != own,
    }
}

/// Fill legality — the same scans every committed shape faces:
/// `rect_allowed` (union-exact cover confinement) plus live occupancy
/// with the own-pin OBS exemption.
fn fill_admitted(
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
    own: u32,
    l: u8,
    f: &RectDbu,
    phases: &mut RoutePhases,
) -> bool {
    if !mask.rect_allowed(cover, l, f) {
        return false;
    }
    let mut hits = Vec::new();
    phases.cl_scan_rects += 1;
    occ.scan_rect(l, f, &mut hits);
    exempt_obs(cover, f, &mut hits, 0);
    !hits.iter().any(|h| fill_blocked(h, own))
}

/// Tries to close the `(p, q)` notch on layer `l` (`axis` = the gap
/// axis): the gap-spanning fill rect — grown ±1 into both prongs so
/// the merge is unconditional, pruned to the facing-edge overlap —
/// admitted iff `fill_admitted`. On failure the fill is decomposed
/// against mask blockers (foreign hulls, uncovered member-hull parts)
/// and occupancy blockers; any residual slab still touching both
/// prongs is retried (the shrink-retry of self-spacing.md).
#[allow(clippy::too_many_arguments)]
fn try_fill(
    db: &DesignDb,
    tech: &TechDb,
    occ: &Occupancy,
    mask: &HullMask,
    cover: &PinCover,
    own: NetId,
    l: u8,
    p: &RectDbu,
    q: &RectDbu,
    axis: Axis,
    phases: &mut RoutePhases,
) -> Option<RectDbu> {
    let gap = match axis {
        Axis::X => {
            let (lo, hi) = if p.xh <= q.xl { (p.xh, q.xl) } else { (q.xh, p.xl) };
            let (ylo, yhi) = (p.yl.max(q.yl), p.yh.min(q.yh));
            let e = i32::from(ylo == yhi);
            RectDbu::new(lo - 1, ylo - e, hi + 1, yhi + e)
        }
        Axis::Y => {
            let (lo, hi) = if p.yh <= q.yl { (p.yh, q.yl) } else { (q.yh, p.yl) };
            let (xlo, xhi) = (p.xl.max(q.xl), p.xh.min(q.xh));
            let e = i32::from(xlo == xhi);
            RectDbu::new(xlo - e, lo - 1, xhi + e, hi + 1)
        }
    };
    let mut slabs = vec![gap];
    if mask.masked(l) {
        let mut cells = Vec::new();
        mask.hulls_overlapping(&gap, &mut cells);
        let mut blockers: Vec<RectDbu> = Vec::new();
        for &c in &cells {
            let hull = cell_hull_rect(db, tech, c);
            match cover.get(&c) {
                // Inside a foreign hull: never legal.
                None => blockers.push(hull),
                Some(rs) => {
                    // Host-open layers (`hull_host_open_layer`) leave the
                    // whole member-hull interior legal — the legality rule
                    // `rect_allowed` applies here too, so the uncovered-part
                    // carve is li1-strict only. Carving it on met1 produced
                    // fills that stopped short of the prongs' facing band —
                    // exactly the residual notch Magic then flags.
                    if mask.host_open(l) {
                        continue;
                    }
                    let fin = RectDbu::new(
                        gap.xl.max(hull.xl),
                        gap.yl.max(hull.yl),
                        gap.xh.min(hull.xh),
                        gap.yh.min(hull.yh),
                    );
                    if fin.xl < fin.xh && fin.yl < fin.yh {
                        blockers.extend(rect_minus(vec![fin], rs));
                    }
                }
            }
        }
        slabs = rect_minus(slabs, &blockers);
    }
    let mut hits = Vec::new();
    phases.cl_scan_rects += 1;
    occ.scan_rect(l, &gap, &mut hits);
    exempt_obs(cover, &gap, &mut hits, 0);
    let blockers: Vec<RectDbu> = hits
        .iter()
        .filter(|h| fill_blocked(h, own.0))
        .map(hit_bbox)
        .collect();
    slabs = rect_minus(slabs, &blockers);
    for f in slabs {
        if !(overlaps_closed(&f, p) && overlaps_closed(&f, q)) {
            continue;
        }
        if fill_admitted(occ, mask, cover, own.0, l, &f, phases) {
            return Some(f);
        }
    }
    None
}

/// Rasterizes one committed route's shapes (merged wire rects + via
/// footprints) as `Net(net)` marks, logging each insertion for rip-up.
fn commit_route(occ: &mut Occupancy, vias: &ViaTable, route: &NetRoute, marks: &mut Vec<Mark>) {
    for w in &route.wires {
        let hw = occ.halfw[w.layer.0 as usize];
        let r = RectDbu::new(w.x1 - hw, w.y1 - hw, w.x2 + hw, w.y2 + hw);
        occ.rasterize(w.layer.0, &r, Occupant::Net(route.net.0), Some(marks));
    }
    for v in &route.vias {
        let pair = &vias.pairs[v.lower.0 as usize];
        let Some(di) = pair.default else {
            continue;
        };
        let cand = &vias.candidates[pair.candidates[di as usize] as usize];
        for (dl, r) in &cand.rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            if (lid.0 as usize) >= occ.lines_x.len() {
                continue;
            }
            let shift = RectDbu::new(v.x + r.xl, v.y + r.yl, v.x + r.xh, v.y + r.yh);
            occ.rasterize(lid.0, &shift, Occupant::Net(route.net.0), Some(marks));
        }
    }
    for (lid, r) in &route.fills {
        occ.rasterize(lid.0, r, Occupant::Net(route.net.0), Some(marks));
    }
}

// ---------------------------------------------------------------------------
// Post-route min-area patch
// ---------------------------------------------------------------------------

/// This net's member metal on routing layer `l`, tagged the way
/// `drc::geom` would — wires `± w/2` as `SignalWire`, pair-default
/// via metal as `Via`, member-pin shapes as `MacroPin`/`IoPort` — so
/// `union::components` + `is_drawn` reproduce `check_area_report`'s
/// component model restricted to one net. That tagging matters: a
/// `MacroPin`-only island is never evaluated by the checker, so it
/// must never become a residual here either.
fn net_layer_shapes(
    db: &DesignDb,
    tech: &TechDb,
    g: &NetGraph,
    vias: &ViaTable,
    route: &NetRoute,
    l: u8,
    w2: i32,
) -> Vec<ShapeRect> {
    let sh = |rect: RectDbu, src: ShapeSrc| ShapeRect {
        rect,
        src,
        net: None,
        group: 0,
    };
    let mut out = Vec::new();
    for w in &route.wires {
        if w.layer.0 != l {
            continue;
        }
        out.push(sh(
            RectDbu::new(
                w.x1.min(w.x2) - w2,
                w.y1.min(w.y2) - w2,
                w.x1.max(w.x2) + w2,
                w.y1.max(w.y2) + w2,
            ),
            ShapeSrc::SignalWire,
        ));
    }
    for vp in &route.vias {
        let pair = &vias.pairs[vp.lower.0 as usize];
        let Some(di) = pair.default else {
            continue;
        };
        let cand = &vias.candidates[pair.candidates[di as usize] as usize];
        for (dl, r) in &cand.rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            if lid.0 != l {
                continue;
            }
            out.push(sh(
                RectDbu::new(vp.x + r.xl, vp.y + r.yl, vp.x + r.xh, vp.y + r.yh),
                ShapeSrc::Via,
            ));
        }
    }
    for &(pin, _) in &g.pin_nodes {
        let src = if db.pin_cells[pin.0 as usize].is_some() {
            ShapeSrc::MacroPin
        } else {
            ShapeSrc::IoPort
        };
        for (lid, r) in pin_shapes(db, tech, pin) {
            if lid.0 == l {
                out.push(sh(r, src));
            }
        }
    }
    for (lid, r) in &route.fills {
        if lid.0 == l {
            out.push(sh(*r, ShapeSrc::SignalWire));
        }
    }
    out
}

/// One component's member rects (index list → geometry) — the
/// `union_area`/`bbox` input shared by the probe and the residual.
fn comp_rects(ls: &LayerShapes, members: &[u32]) -> Vec<RectDbu> {
    members.iter().map(|&i| ls.rects[i as usize].rect).collect()
}

fn rect_bbox(rects: &[RectDbu]) -> RectDbu {
    let mut b = rects[0];
    for r in &rects[1..] {
        b = RectDbu::new(
            b.xl.min(r.xl),
            b.yl.min(r.yl),
            b.xh.max(r.xh),
            b.yh.max(r.yh),
        );
    }
    b
}

/// A wire/stub span `± w/2` — the square-cap expansion
/// `commit_route` rasterizes for a `WireSeg` on `line_t` spanning
/// `[lo, hi]`. This is the single committed-rect formula the
/// congestion-history read (`edge_cost`) and write
/// (`probe_collisions`/`record_hits`) sides share, so `shape_cells`
/// sees identical geometry on both — never the un-endcapped
/// `exempt_obs` paint.
fn span_rect(axis: Axis, w2: i32, line_t: i32, lo: i32, hi: i32) -> RectDbu {
    match axis {
        Axis::X => RectDbu::new(lo - w2, line_t - w2, hi + w2, line_t + w2),
        Axis::Y => RectDbu::new(line_t - w2, lo - w2, line_t + w2, hi + w2),
    }
}

/// Try to lift one sub-bound component to `bound`: per candidate node
/// inside the component's member rects (g order), walk `+pref` then
/// `−pref` over adjacent covered nodes on its line — every step is one
/// in-plane `g.edges` span, so patch metal stays inside the guide
/// region and on-track by construction. A step commits only when
/// `scan_wire` reports own-net `Net`/`Pin` hits exclusively: the
/// patch is occupancy-strict — any `Obs` (the host-cell carve is not
/// inherited; patch metal is optional) or foreign `Net`/`Pin` hit
/// stops that direction. Once the accumulated span reaches `bound` it
/// must also clear the same-net guard (`residuals.md` §2): it may
/// merge into the net's other components (touch ⇒ merge ⇒ free) but
/// may not stop `< s` short of any own rect it stays disjoint from —
/// the closure's notch signature applied to post-closure paint; a
/// violating reach does not end the walk, a later step can still
/// merge through. The first bound-reaching legal span commits as a
/// single `WireSeg` rasterized as `Net(own)`; returns whether it
/// committed.
#[allow(clippy::too_many_arguments)]
fn patch_component(
    tracks: &[LayerTracks],
    g: &NetGraph,
    occ: &mut Occupancy,
    route: &mut NetRoute,
    l: u8,
    pref: Axis,
    lines: &BTreeMap<u32, BTreeSet<u32>>,
    mrects: &[RectDbu],
    net_rects: &[RectDbu],
    bound: i64,
    w2: i32,
) -> bool {
    let lt = &tracks[l as usize];
    let own = route.net.0;
    let s = occ.spc[l as usize];
    let coord = |pos: u32| -> i32 {
        match pref {
            Axis::X => lt.tracks_x[pos as usize],
            Axis::Y => lt.tracks_y[pos as usize],
        }
    };
    let line_at = |line: u32| -> i32 {
        match pref {
            Axis::X => lt.tracks_y[line as usize],
            Axis::Y => lt.tracks_x[line as usize],
        }
    };
    let mut hits = Vec::new();
    for (ni, n) in g.nodes.iter().enumerate() {
        if n.layer.0 != l {
            continue;
        }
        let (x, y) = node_xy(g, tracks, ni as u32);
        let inside = mrects
            .iter()
            .any(|r| x >= r.xl && x <= r.xh && y >= r.yl && y <= r.yh);
        if !inside {
            continue;
        }
        let (line, pos) = match pref {
            Axis::X => (n.iy, n.ix),
            Axis::Y => (n.ix, n.iy),
        };
        let Some(set) = lines.get(&line) else {
            continue;
        };
        let (mut lo, mut hi) = (pos, pos);
        let mut reached = false;
        for forward in [true, false] {
            loop {
                let (c, d, next) = if forward {
                    let Some(&next) = set.range(hi + 1..).next() else {
                        break;
                    };
                    // An index gap is a corridor the guide does not
                    // cover — not an edge span, so the walk stops.
                    if next != hi + 1 {
                        break;
                    }
                    (coord(hi), coord(next), next)
                } else {
                    let Some(&prev) = set.range(..lo).next_back() else {
                        break;
                    };
                    if prev + 1 != lo {
                        break;
                    }
                    (coord(prev), coord(lo), prev)
                };
                hits.clear();
                occ.scan_wire(pref, l, line, c, d, &mut hits);
                if !hits
                    .iter()
                    .all(|h| {
                        matches!(
                            h.iv.who,
                            Occupant::Net(m) | Occupant::Pin(m) | Occupant::ObsPin(m) if m == own
                        )
                    })
                {
                    break;
                }
                if forward {
                    hi = next;
                } else {
                    lo = next;
                }
                let span = span_rect(pref, w2, line_at(line), coord(lo), coord(hi));
                let mut grown = mrects.to_vec();
                grown.push(span);
                if union::union_area(&grown) >= bound
                    && net_rects.iter().all(|q| {
                        notch_axis(&span, q, s)
                            .is_none_or(|ax| rect_covered(net_rects, &notch_gap(&span, q, ax)))
                    })
                {
                    reached = true;
                    break;
                }
            }
            if reached {
                break;
            }
        }
        if !reached {
            continue;
        }
        let seg = match pref {
            Axis::X => WireSeg {
                layer: LayerId(l),
                x1: coord(lo),
                y1: line_at(line),
                x2: coord(hi),
                y2: line_at(line),
            },
            Axis::Y => WireSeg {
                layer: LayerId(l),
                x1: line_at(line),
                y1: coord(lo),
                x2: line_at(line),
                y2: coord(hi),
            },
        };
        route.wires.push(seg);
        let r = span_rect(pref, w2, line_at(line), coord(lo), coord(hi));
        occ.rasterize(l, &r, Occupant::Net(own), None);
        return true;
    }
    false
}

/// Patch one committed net's sub-bound components toward its layers'
/// `AREA` bounds; returns the number of components fixed. Mirrors
/// `check_area_report`: per layer with `AREA` declared, member rects
/// merge via the checker's own `union::components` and a component is
/// evaluated only when it holds a drawn member — conservative in the
/// checker's direction (`area_ours ≤ area_checker`: foreign metal
/// touching ours can only help, never hide a real violation). The
/// extension walk is preferred-axis, in-region, and occupancy-strict;
/// a component it cannot fix lands in `residuals` with its final
/// geometry — a `*.6` gate finding without one is a model
/// divergence, i.e. a bug, not a tolerance.
#[allow(clippy::too_many_arguments)]
fn patch_net_min_area(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    vias: &ViaTable,
    occ: &mut Occupancy,
    route: &mut NetRoute,
    residuals: &mut Vec<AreaResidual>,
) -> usize {
    let mut patches = 0;
    for l in 0..tech.routing_layers.len() {
        let bound = tech.routing_layers[l].area_dbu2;
        if bound <= 0 {
            continue;
        }
        let l = l as u8;
        let w2 = tech.routing_layers[l as usize].width_dbu / 2;
        let pref = pref_axis(tech.routing_layers[l as usize].dir);
        // Step domain along the preferred axis: line index → sorted
        // covered track indices. Adjacent-index entries are exactly
        // the in-plane `g.edges` spans (built once per call).
        let mut lines: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for n in &g.nodes {
            if n.layer.0 != l {
                continue;
            }
            let (line, pos) = match pref {
                Axis::X => (n.iy, n.ix),
                Axis::Y => (n.ix, n.iy),
            };
            lines.entry(line).or_default().insert(pos);
        }
        'layer: loop {
            let ls = LayerShapes::from_rects(net_layer_shapes(db, tech, g, vias, route, l, w2));
            if ls.rects.is_empty() {
                break;
            }
            let comps = union::components(&ls);
            // The §2 same-net guard's rect set: every member rect of
            // the net on this layer, all components — a span that
            // merges is free, one that stops `< s` short is a notch.
            let net_rects: Vec<RectDbu> = ls.rects.iter().map(|s| s.rect).collect();
            let mut committed = false;
            for members in &comps.members {
                if !members
                    .iter()
                    .any(|&i| is_drawn(ls.rects[i as usize].src))
                {
                    continue;
                }
                let mrects = comp_rects(&ls, members);
                if union::union_area(&mrects) >= bound {
                    continue;
                }
                if patch_component(
                    tracks, g, occ, route, l, pref, &lines, &mrects, &net_rects, bound, w2,
                ) {
                    patches += 1;
                    // Re-derive: the patch can merge two sub-bound
                    // components into one that already clears.
                    committed = true;
                    break;
                }
            }
            if committed {
                continue 'layer;
            }
            // A full sweep accepted nothing — the residuals describe
            // final geometry, so a component a later patch rescued is
            // never stale-recorded.
            for members in &comps.members {
                if !members
                    .iter()
                    .any(|&i| is_drawn(ls.rects[i as usize].src))
                {
                    continue;
                }
                let mrects = comp_rects(&ls, members);
                let area = union::union_area(&mrects);
                if area < bound {
                    residuals.push(AreaResidual {
                        net: route.net,
                        layer: LayerId(l),
                        region: rect_bbox(&mrects),
                        area_dbu2: area,
                        bound_dbu2: bound,
                    });
                }
            }
            break 'layer;
        }
    }
    // Restore canonical `WireSeg` order for emit and `route_digest`.
    route.wires.sort_unstable();
    patches
}

/// Sequential maze routing over streamed per-net graphs: per net,
/// pathfinder-style tree extension under the interval-occupancy
/// model, ordered per `join.nets` (guide-file order). `vias` prices
/// transitions (`pairs[k].default`) and supplies footprints; a
/// `ViaGap` pair's edges are forbidden. Soft iterations price
/// foreign hits (`OCC_PENALTY + hist·HIST_STEP` per net); the last
/// iteration is hard — foreign hits block. `Obs` always blocks. Use
/// `route_nets_with_progress` to observe per-net progress or recover
/// the `RouteGraphs` census.
pub fn route_nets(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    join: &GuideJoin,
    opts: GraphOpts,
    vias: &ViaTable,
    cfg: &MazeConfig,
) -> RouteDb {
    route_nets_with_progress(db, tech, tracks, join, opts, vias, cfg, None).1
}

/// `route_nets` plus an opt-in progress sink: `progress`, when
/// `Some`, receives a `RouteProgress` copy after every attempted
/// net of every rip-up iteration. The sink holds no router-state
/// references — it cannot perturb the route. Returns the
/// `RouteGraphs` census beside the `RouteDb` (its `nets` vec stays
/// empty — the streamed build drops each graph after its `NetTopo`
/// is captured) and the per-pin `AttachCensus` — observational
/// only, never read by a routing decision, never serialized.
#[allow(clippy::too_many_arguments)]
pub fn route_nets_with_progress(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    join: &GuideJoin,
    opts: GraphOpts,
    vias: &ViaTable,
    cfg: &MazeConfig,
    progress: Option<&mut dyn FnMut(RouteProgress)>,
) -> (RouteGraphs, RouteDb, AttachCensus) {
    let timing = std::env::var_os("GRUS_DRT_TIMING").is_some();
    let mem_on = crate::drt::mem::enabled();
    let t0 = std::time::Instant::now();
    let n = join.nets.len();
    let hull = HullMask::new(db, tech);
    let mut occ = Occupancy::new(tech, tracks);
    premark_obs(db, tech, &mut occ);
    if timing {
        eprintln!("drt: premark_obs {:?}", t0.elapsed());
    }
    if mem_on {
        eprintln!(
            "drt: mem post_premark rss={} occ={}",
            crate::drt::mem::peak_rss_bytes(),
            occupancy_bytes(&occ)
        );
    }
    // The attach pass is streamed per net: each guided net's
    // `NetGraph` is built, its occupancy-snapshot `NetTopo`
    // extracted, then the graph is dropped. The rip-up loop rebuilds
    // the graph — and the occupancy-free `NetAdj` half of the old
    // once-built topology — per attempt: both are pure functions of
    // the kept `NetTopo` and the shared inputs, so the loop holds at
    // most `threads` copies in flight instead of every net's graph +
    // topology for the whole run (the dominant resident set on
    // large designs).
    // All drt parallel sections run inside a per-call pool sized by
    // `cfg.threads` — the pool size is a call input, so tests force
    // per-call counts in one process without touching shared state.
    let pool = drt_pool(cfg.threads);
    let nthreads = pool.current_num_threads();
    let t1 = std::time::Instant::now();
    // Per-net census partials minus the graph itself — the same
    // records `NetBuild` carries, folded in `join.nets` order below.
    struct NetCensusPart {
        zero_coverage: Vec<ZeroCoverage>,
        region_escape: Vec<RegionEscape>,
        escapes: Vec<EscapeRecord>,
        via_edges_per_pair: Vec<usize>,
        hull_masked: Vec<usize>,
        total_nodes: usize,
        total_edges: usize,
        total_via_edges: usize,
        graph_bytes: usize,
    }
    let built: Vec<(NetTopo, NetCensusPart)> = pool.install(|| {
        join.nets
            .par_iter()
            .map_init(Vec::new, |hull_scratch, &(net, ref boxes)| {
                let nb = build_net_graph(db, tech, tracks, &hull, net, boxes, opts, hull_scratch);
                let topo = NetTopo::new(db, tech, tracks, &nb.graph, vias, &occ, &hull);
                (
                    topo,
                    NetCensusPart {
                        zero_coverage: nb.zero_coverage,
                        region_escape: nb.region_escape,
                        escapes: nb.escapes,
                        via_edges_per_pair: nb.via_edges_per_pair,
                        hull_masked: nb.hull_masked,
                        total_nodes: nb.graph.nodes.len(),
                        total_edges: nb.graph.edges.len(),
                        total_via_edges: nb.graph.via_edges.len(),
                        graph_bytes: net_graph_bytes(&nb.graph),
                    },
                )
            })
            .collect()
    });
    // Serial fold in `join.nets` order — the same append order the
    // bulk builder produced, so the census is byte-identical
    // (`graphs.nets` stays empty by construction).
    let mut graphs = RouteGraphs {
        via_edges_per_pair: vec![0; tech.routing_layers.len().saturating_sub(1)],
        hull_masked: vec![0; tech.routing_layers.len()],
        ..Default::default()
    };
    let mut topos: Vec<NetTopo> = Vec::with_capacity(n);
    let mut graphs_b = 0usize;
    for (topo, part) in built {
        graphs.zero_coverage.extend(part.zero_coverage);
        graphs.region_escape.extend(part.region_escape);
        graphs.escapes.extend(part.escapes);
        for (d, s) in graphs
            .via_edges_per_pair
            .iter_mut()
            .zip(&part.via_edges_per_pair)
        {
            *d += s;
        }
        for (d, s) in graphs.hull_masked.iter_mut().zip(&part.hull_masked) {
            *d += s;
        }
        graphs.total_nodes += part.total_nodes;
        graphs.total_edges += part.total_edges;
        graphs.total_via_edges += part.total_via_edges;
        graphs_b += part.graph_bytes;
        topos.push(topo);
    }
    if timing {
        eprintln!("drt: topos {:?} threads={nthreads}", t1.elapsed());
    }
    if mem_on {
        // `graphs` reports the summed capacity walk of every graph
        // the stream allocated — the same quantity as the old bulk
        // materialization, transiently resident ≤ threads at a time.
        eprintln!(
            "drt: mem post_graphs rss={} graphs={graphs_b}",
            crate::drt::mem::peak_rss_bytes(),
        );
        let mut tm = TopoMem::default();
        for t in &topos {
            tm.add(&net_topo_mem(t));
        }
        let occ_b = occupancy_bytes(&occ);
        let rss = crate::drt::mem::peak_rss_bytes();
        let measured = tm.exact() + occ_b;
        eprintln!(
            "drt: mem post_topos rss={rss} graphs={graphs_b} topos={} \
             attach={} access={} cover_entries={} cover_inner={} cover_est={} \
             occ={occ_b} rest={}",
            tm.exact(),
            tm.attach,
            tm.access,
            tm.cover_entries,
            tm.cover_inner,
            tm.cover_entries * crate::drt::mem::BTREE_NODE_EST,
            rss.saturating_sub(measured as u64),
        );
    }
    let mk_graph = |i: usize, hull_scratch: &mut Vec<u32>| {
        let &(net, ref boxes) = &join.nets[i];
        build_net_graph(db, tech, tracks, &hull, net, boxes, opts, hull_scratch).graph
    };
    let (route_db, attach) = route_prepared(
        db, tech, tracks, join, &topos, occ, &hull, &mk_graph, vias, cfg, progress, t0,
    );
    (graphs, route_db, attach)
}

/// One hard-iteration attempt's slow-net record — the `drt: hard
/// top` table's row. Kept only for the 24 slowest attempts (the
/// `note_slow` heap), so the per-net name stays unresolved until
/// print time.
struct SlowNet {
    /// Position in the iteration's `bad` list.
    bi: usize,
    /// `join.nets` index — resolves the net name at print time.
    i: usize,
    pins: usize,
    nodes: usize,
    edges: usize,
    /// graph + adj + route_one_net + commit wall for the attempt.
    elapsed: std::time::Duration,
    /// `mk_graph`/`build_net_graph` wall — the attempt's graph-build
    /// share of `elapsed` (`perf-drt-jpeg-2` S5 attribution; ~0 on an
    /// attempt-cache hit).
    graph: std::time::Duration,
    /// `NetAdj::new` wall — same split (`perf-drt-jpeg-2` S5).
    adj: std::time::Duration,
    /// `extend_once` PQ pops for the attempt — the per-net settle
    /// count the bounded-surcharge measurement reads
    /// (`drt-wave-steer-bounded`).
    pops: u64,
    hop: std::time::Duration,
    wave: std::time::Duration,
    death: std::time::Duration,
    attach: std::time::Duration,
    closure: std::time::Duration,
    /// `close_self_spacing` calls this attempt — the closure-cost
    /// attribution columns (`drt-closure-cost`).
    closure_calls: u64,
    /// Notch fills committed across those calls.
    cl_fills: u64,
    /// `ClosureResult::Reject` returns across those calls.
    cl_rejects: u64,
    /// `(i,j)` pair-loop evaluations across those calls.
    cl_pair_evals: u64,
    /// Pops skipped by the `seen` adjudication mark.
    cl_seen_skips: u64,
    /// Pops that reached `try_fill`.
    cl_try_fills: u64,
}

/// One parallel-arm attempt's carried result: the outcome plus the
/// per-attempt phase record, attach census, mem footprint, and graph
/// dimensions the serial commit fold and the hard-probe top-24 table
/// consume (the graph itself is dropped after the search).
struct ArmOutcome {
    outcome: NetOutcome,
    attempt_b: usize,
    /// `attempt_run_bytes` estimate for this attempt — the
    /// `attempt_hi_run` hi-water input (`0` when `GRUS_DRT_MEM` is
    /// unset, like `attempt_b`'s non-gated arm).
    run_b: usize,
    stats: AttachStats,
    census: AttachAttemptCensus,
    phases: RoutePhases,
    nodes: usize,
    edges: usize,
    pins: usize,
}

/// Bounded top-`K` slowest-attempt table: `heap` is a min-heap of
/// `(elapsed, slow-index)` pairs — the common case (elapsed below
/// the current minimum) allocates nothing.
fn note_slow(
    slow: &mut Vec<SlowNet>,
    heap: &mut BinaryHeap<Reverse<(std::time::Duration, usize)>>,
    rec: SlowNet,
) {
    const K: usize = 24;
    if slow.len() < K {
        heap.push(Reverse((rec.elapsed, slow.len())));
        slow.push(rec);
        return;
    }
    let Some(&Reverse((min_el, idx))) = heap.peek() else {
        return;
    };
    if rec.elapsed <= min_el {
        return;
    }
    let elapsed = rec.elapsed;
    heap.pop();
    slow[idx] = rec;
    heap.push(Reverse((elapsed, idx)));
}

/// `perf-drt-jpeg-2` S5b gates: only attempts whose rebuilt
/// `(NetGraph, NetAdj)` pair is both node-heavy and byte-heavy are
/// cached — test fixtures are KB-scale and never engage. The byte
/// cap bounds the resident set; first-come wins (no eviction — a
/// later giant simply rebuilds).
const ATTEMPT_CACHE_MIN_NODES: usize = 250_000;
const ATTEMPT_CACHE_MIN_BYTES: usize = 32 * 1024 * 1024;
const ATTEMPT_CACHE_CAP_BYTES: usize = 1536 * 1024 * 1024;

/// One cached attempt pair — `NetGraph` + `NetAdj` are pure functions
/// of (net index, kept `NetTopo`, shared inputs): identical across
/// attempts *and* iterations, so a hit returns the bit-identical
/// structures a rebuild would (`route_prepared`'s rebuild is a memory
/// trade, not a semantic one). `bytes` is the `net_graph_bytes +
/// net_adj_bytes` census measured at build time — `0` when the pair
/// was built under neither `GRUS_DRT_MEM` nor the node gate.
struct AttemptPair {
    g: NetGraph,
    adj: NetAdj,
    bytes: usize,
}

/// Size-gated cross-iteration `(NetGraph, NetAdj)` cache. Lookups and
/// inserts take the mutex briefly; the build itself always happens
/// outside it (a miss never blocks another net's build, and `bad`
/// indices are unique per iteration so no two workers race one key).
struct AttemptCache {
    inner: Mutex<AttemptCacheInner>,
}

#[derive(Default)]
struct AttemptCacheInner {
    map: HashMap<usize, Arc<AttemptPair>>,
    bytes: usize,
}

impl AttemptCache {
    fn new() -> Self {
        Self {
            inner: Mutex::new(AttemptCacheInner::default()),
        }
    }

    fn get(&self, i: usize) -> Option<Arc<AttemptPair>> {
        self.inner.lock().expect("attempt cache").map.get(&i).cloned()
    }

    /// First-come insert under the node/byte/cap gates; returns
    /// whether the pair was cached (informational only — the caller
    /// keeps its `Arc` either way).
    fn insert(&self, i: usize, pair: Arc<AttemptPair>) -> bool {
        let mut inner = self.inner.lock().expect("attempt cache");
        if pair.g.nodes.len() < ATTEMPT_CACHE_MIN_NODES
            || pair.bytes < ATTEMPT_CACHE_MIN_BYTES
            || inner.bytes + pair.bytes > ATTEMPT_CACHE_CAP_BYTES
        {
            return false;
        }
        inner.bytes += pair.bytes;
        inner.map.insert(i, pair);
        true
    }

    /// Resident cache bytes — the `drt: mem iter=` census column.
    fn bytes(&self) -> usize {
        self.inner.lock().expect("attempt cache").bytes
    }
}

/// Fire-time snapshot of one blocker rip-up extension window
/// (`drt-neg-wave-residual` Phase A records, generalized to the
/// bounded multi-window Phase B fix) — everything the exit-time
/// `BlockerExtReport` classification needs, captured inside the
/// extension arm before `unrouted` clears and the re-queue
/// unmarks the owner routes. Transient: never leaves
/// `route_prepared`.
struct ExtFire {
    /// `it` at fire — the hard iteration whose failure census fed
    /// `ext`.
    iter: u32,
    /// Post-retain `ext` (join-index `BTreeSet` order).
    owners: BTreeSet<usize>,
    /// Attach-census-only owner set — `ext` before the wave
    /// union, pre-retain.
    attach: BTreeSet<usize>,
    /// Wave-death kind-2 owner set — pre-union, pre-retain.
    wave: BTreeSet<usize>,
    /// `net_route_hash` of every committed `routes[i]` at fire
    /// (`0` = unrouted) — the wall identity the window compares
    /// against.
    pre_hash: Vec<u64>,
}

/// `route_nets_with_progress` minus the streamed attach pass: drives
/// the rip-up loop over caller-prepared `topos` against the
/// pre-premarked `occ`, rebuilding each attempt's graph through
/// `mk_graph` (tests feed synthetic fixtures; production replays
/// `build_net_graph` per attempt).
#[allow(clippy::too_many_arguments)]
fn route_prepared(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    join: &GuideJoin,
    topos: &[NetTopo],
    mut occ: Occupancy,
    hull: &HullMask,
    mk_graph: &(dyn Fn(usize, &mut Vec<u32>) -> NetGraph + Sync),
    vias: &ViaTable,
    cfg: &MazeConfig,
    mut progress: Option<&mut dyn FnMut(RouteProgress)>,
    t0: std::time::Instant,
) -> (RouteDb, AttachCensus) {
    let timing = std::env::var_os("GRUS_DRT_TIMING").is_some();
    // `GRUS_DRT_HARD_PROBE` (any value): the hard iteration runs the
    // parallel arm's structure with `hard=true` pricing — snapshot
    // search + serial commit — instead of the live-occupancy serial
    // interleave. A measurement artifact only: searches cannot see
    // same-iteration commits, so contested nets may overlap; the
    // emitted DEF is deterministic but never a golden. Unset ⇒ the
    // serial arm runs bit-identically.
    let hard_probe = std::env::var_os("GRUS_DRT_HARD_PROBE").is_some();
    if hard_probe {
        eprintln!(
            "drt: HARD-PROBE — hard iteration runs snapshot-parallel hard-priced \
             search + serial commit; output is a measurement artifact"
        );
    }
    let mem_on = crate::drt::mem::enabled();
    let n = join.nets.len();
    let pool = drt_pool(cfg.threads);
    let nthreads = pool.current_num_threads();
    let net_idx: BTreeMap<u32, usize> = join
        .nets
        .iter()
        .enumerate()
        .map(|(i, (net, _))| (net.0, i))
        .collect();
    let mut routes: Vec<Option<NetRoute>> = vec![None; n];
    let mut res_of: Vec<ClosureResiduals> = (0..n).map(|_| ClosureResiduals::default()).collect();
    let mut marks: Vec<Vec<Mark>> = vec![Vec::new(); n];
    let mut hist = vec![0u32; n];
    // Per-resource congestion history (`docs/e6-negotiation.md` §2):
    // read-only `&` inside the parallel snapshot search, mutated only
    // by the serial commit tail below — accumulates across soft
    // iterations like `hist`, never reset.
    let mut res_hist = ResHist::new(tech, tracks, cfg.res_hist_step);
    // `RipupMode` resolved once — `ResHistOnly` keys on the configured
    // step, not `res_hist.enabled()` (same truth today, but the
    // resolution stays a pure config function).
    let displacer = cfg.displacer();
    let mut bad: Vec<usize> = (0..n).collect();
    // `perf-drt-jpeg-2` S5b: size-gated `(NetGraph, NetAdj)` reuse
    // across attempts and iterations — a pure-function cache, so a
    // hit returns the bit-identical pair a rebuild would.
    let attempt_cache = AttemptCache::new();
    let mut unrouted: Vec<UnroutedNet> = Vec::new();
    // Per-pin attach census (`AttachCensus`) — observational only,
    // folded from each attempt's tally map in `bad` order; last
    // attempt wins, so unrouted nets' pins carry the hard
    // iteration's records.
    let mut attach_census = AttachCensus::default();
    let mut iterations = 0u32;
    let mut iter_stats: Vec<IterStat> = Vec::new();
    // Previous iteration's res-hist census snapshot — the per-iter
    // `drt: res` line prints deltas against it.
    let mut prev_res = ResTotals::default();
    // Same for the `route_one_net` phase wall census (`drt: phase`).
    let mut prev_phase = PhaseTotals::default();

    let mut cap = cfg.max_iters.max(1);
    // Blocker rip-up extension window count — each fired window
    // converts the hard iteration's failure census into
    // `ATTACH_EXT_SOFT_ITERS` soft iterations plus a new hard one;
    // capped at `ATTACH_EXT_MAX_WINDOWS` (`drt-neg-wave-residual`
    // Phase B — each window keeps negotiating the walls the
    // previous ones moved but could not finish placing).
    let mut ext_windows = 0u32;
    // `drt-neg-wave-residual` Phase A — write-only census state:
    // `last_commit[i]` is the rip-up iteration of net `i`'s most
    // recent commit (0 = never committed); `ext_fires` snapshots
    // each window's input at fire time. Neither is read by any
    // routing decision.
    let mut last_commit = vec![0u32; n];
    let mut ext_fires: Vec<ExtFire> = Vec::new();
    let mut it = 0u32;
    let mut stub_outside_cover: Vec<(NetId, PinId)> = Vec::new();
    // `topos` is built once before the loop and never mutated — its
    // census is a constant column on the per-iter `drt: mem` line,
    // walked once here rather than per iteration (same quantity as
    // `post_topos`' `topos=` + `cover_est=`).
    let topos_b = if mem_on {
        let mut tm = TopoMem::default();
        for t in topos {
            tm.add(&net_topo_mem(t));
        }
        tm.exact() + tm.cover_entries * crate::drt::mem::BTREE_NODE_EST
    } else {
        0
    };
    while it < cap && !bad.is_empty() {
        it += 1;
        iterations = it;
        let attempted = bad.len() as u32;
        let hard = it == cap;
        let ti = std::time::Instant::now();
        let mut prov: BTreeSet<Collision> = BTreeSet::new();
        let mut prov_pins: BTreeSet<Collision> = BTreeSet::new();
        // Committers that recorded ≥1 foreign hit this soft iteration —
        // the §2.4 displacer set. Consumed only when `displacer` is true;
        // collected unconditionally under `OccMode::Enabled` so the A/B
        // surface sees identical probe work in both modes.
        let mut displacers: BTreeSet<NetId> = BTreeSet::new();
        // This iteration's attach-pool census (`AttachStats`) —
        // observational only, folded from per-attempt counts in both
        // arms and printed under `GRUS_DRT_TIMING` below.
        let mut attach_iter = AttachStats::default();
        // This soft iteration's contested `ResKey`s — collected by
        // `probe_collisions` at commit, applied to `res_hist` once at
        // iteration end. Stays empty under `OccMode::Disabled`
        // (the commit loop never calls `probe_collisions`) and under
        // `res_hist_step = 0` (`enabled()` false), so `apply` needs
        // no extra gate.
        let mut res_demand: BTreeSet<ResKey> = BTreeSet::new();
        let mut failed: Vec<(usize, UnroutedNet)> = Vec::new();
        let mut routed = 0u32;
        let mut search_el = std::time::Duration::ZERO;
        // This iteration's summed `RoutePhases` — the `drt: phases`
        // line's row; observational only.
        let mut phases_iter = RoutePhases::default();
        // Hard-iteration slow-net table state (fed under `hard` in
        // either arm shape; empty on soft iterations).
        let mut slow: Vec<SlowNet> = Vec::new();
        let mut slow_heap: BinaryHeap<Reverse<(std::time::Duration, usize)>> =
            BinaryHeap::new();
        // `drt: mem` "outcomes" row — the transient all-nets buffer
        // exists only in the snapshot arm; the hard arm commits inline
        // (outcomes stays 0). `attempt_hi` is measured in both arms.
        let mut outcomes_b = 0usize;
        // `drt: mem` outcomes split — `(routed_n, routed_b)` /
        // `(failed_n, failed_b)` snapshotted before the commit loop
        // consumes `outcomes`; the byte halves sum to `outcomes_b`
        // exactly (`net_outcome_bytes` per outcome).
        let mut outcomes_r = (0usize, 0usize);
        let mut outcomes_f = (0usize, 0usize);
        // `drt: mem` per-attempt hi-water — the biggest rebuilt
        // (NetGraph, NetAdj) pair this iteration; the transient bound
        // is `threads × attempt_hi`, not `nets × graphs+topos`.
        let mut attempt_hi = 0usize;
        // Same hi-water for the `NetRun` + `attach_offers` transient
        // (`attempt_run_bytes`) — the S6 bound beside `attempt_hi`.
        let mut attempt_hi_run = 0usize;
        // `drt: mem iter=` census line — printed twice per soft
        // iteration: `phase=search_end` right after the parallel
        // search collects `outcomes` (every transient input is live
        // there), and `phase=commit_end` after the serial commit
        // loop (`res_demand`/`prov`/`prov_pins`/`displacers` are
        // populated by then; `outcomes` is consumed, so its split
        // rides the `outcomes_r`/`outcomes_f` snapshot). The rss
        // delta across the two phases is the commit path's own
        // ratchet. Set/map fields are `btreemap_est`-style estimates
        // (`BTREE_NODE_EST` + inline elem bytes); `outcomes_r/f` are
        // `<count>/<bytes>`.
        macro_rules! mem_iter {
            ($phase:expr) => {
                eprintln!(
                    "drt: mem iter={it} phase={} rss={} occ={} marks={} routed={} \
                     outcomes={outcomes_b} outcomes_r={}/{} outcomes_f={}/{} \
                     attempt_hi={attempt_hi} attempt_hi_run={attempt_hi_run} \
                     cache={} bad={} resmap={} demand={} prov={} prov_pins={} \
                     displacers={} res_of={} hist={} unrouted={} topos={} \
                     attach_census={} iter_stats={}",
                    $phase,
                    crate::drt::mem::peak_rss_bytes(),
                    occupancy_bytes(&occ),
                    marks_bytes(&marks),
                    routes_bytes(&routes),
                    outcomes_r.0,
                    outcomes_r.1,
                    outcomes_f.0,
                    outcomes_f.1,
                    attempt_cache.bytes(),
                    bad.len(),
                    crate::drt::mem::btree_est(res_hist.map.len(), reskey_est()),
                    crate::drt::mem::btree_est(
                        res_demand.len(),
                        std::mem::size_of::<ResKey>()
                    ),
                    crate::drt::mem::btree_est(
                        prov.len(),
                        std::mem::size_of::<Collision>()
                    ),
                    crate::drt::mem::btree_est(
                        prov_pins.len(),
                        std::mem::size_of::<Collision>()
                    ),
                    crate::drt::mem::btree_est(
                        displacers.len(),
                        std::mem::size_of::<NetId>()
                    ),
                    residuals_bytes(&res_of),
                    crate::drt::mem::vec_bytes(&hist),
                    unrouted_bytes(&unrouted),
                    topos_b,
                    attach_census_bytes(&attach_census),
                    crate::drt::mem::vec_bytes(&iter_stats),
                )
            };
        }
        let commit_el = if hard && !hard_probe {
            // The hard iteration keeps the serial interleave: foreign
            // hits are blocks *during* search, which requires live
            // occupancy — this iteration does not snapshot, and its
            // provisional scan would have no legal disposition.
            // `GRUS_DRT_HARD_PROBE` swaps this arm for the snapshot
            // shape below (measurement artifact — see the env read).
            for (bi, &i) in bad.iter().enumerate() {
                let &(net, _) = &join.nets[i];
                let tn = std::time::Instant::now();
                let mut ph = RoutePhases::default();
                // Attempt-pair cache (`perf-drt-jpeg-2` S5b): a hit
                // skips the rebuild — `ph.graph`/`ph.adj` stay ~0 and
                // `attempt_b` reports the cached pair's bytes.
                let arc = match attempt_cache.get(i) {
                    Some(a) => a,
                    None => {
                        // Per-attempt rebuild — the serial arm holds
                        // one (graph, adjacency) pair at a time.
                        let mut scratch = Vec::new();
                        let tg = std::time::Instant::now();
                        let g = mk_graph(i, &mut scratch);
                        ph.graph = tg.elapsed();
                        let ta = std::time::Instant::now();
                        let adj = NetAdj::new(&g, &topos[i], tech, tracks, vias, hull);
                        ph.adj = ta.elapsed();
                        let bytes = if mem_on || g.nodes.len() >= ATTEMPT_CACHE_MIN_NODES {
                            net_graph_bytes(&g) + net_adj_bytes(&adj)
                        } else {
                            0
                        };
                        let pair = Arc::new(AttemptPair { g, adj, bytes });
                        attempt_cache.insert(i, pair.clone());
                        pair
                    }
                };
                let g = &arc.g;
                let adj = &arc.adj;
                if mem_on {
                    attempt_hi = attempt_hi.max(arc.bytes);
                    attempt_hi_run = attempt_hi_run.max(attempt_run_bytes(
                        g,
                        adj,
                        &topos[i],
                        cfg.wave_steer,
                        cfg.occ,
                    ));
                }
                let mut ac = AttachAttemptCensus::new();
                let tr = std::time::Instant::now();
                // `pool.install` puts the attempt's intra-net parallel
                // sections (the gated hop BFS) on the configured pool
                // — the serial arm otherwise runs on the caller thread
                // where `par_iter` would join the global pool and
                // ignore `cfg.threads`.
                let outcome = pool.install(|| {
                    route_one_net(
                        db, tech, tracks, g, &topos[i], adj, vias, &occ, hull, hist[i], true,
                        cfg.occ, &res_hist, &mut attach_iter, &mut ac, cfg.wave_steer,
                        cfg.attach_block_price, cfg.steer_surcharge, displacer, &mut ph,
                    )
                });
                ph.route = tr.elapsed();
                match outcome {
                    NetOutcome::Routed(route, _probes, res) => {
                        routed += 1;
                        let tc = std::time::Instant::now();
                        commit_route(&mut occ, vias, &route, &mut marks[i]);
                        ph.commit_route = tc.elapsed();
                        res_of[i] = res;
                        routes[i] = Some(route);
                        last_commit[i] = it;
                    }
                    NetOutcome::Failed {
                        unrouted,
                        stub_blocked,
                    } => {
                        for &p in &stub_blocked {
                            stub_outside_cover.push((net, p));
                        }
                        res_of[i] = ClosureResiduals::default();
                        failed.push((i, unrouted));
                    }
                }
                // The hard iteration's `prov_enabled` is false by
                // construction (`!hard` fails first).
                fold_attach_census(&mut attach_census, ac, true, false, it);
                phases_iter += ph;
                note_slow(
                    &mut slow,
                    &mut slow_heap,
                    SlowNet {
                        bi,
                        i,
                        pins: g.pin_nodes.len(),
                        nodes: g.nodes.len(),
                        edges: g.edges.len(),
                        elapsed: ph.graph
                            + ph.adj
                            + ph.route
                            + ph.commit_probe
                            + ph.commit_route,
                        graph: ph.graph,
                        adj: ph.adj,
                        pops: ph.pq_pops,
                        hop: ph.hop_bfs,
                        wave: ph.wave,
                        death: ph.death,
                        attach: ph.attach,
                        closure: ph.closure,
                        closure_calls: ph.closure_calls,
                        cl_fills: ph.cl_fills,
                        cl_rejects: ph.cl_rejects,
                        cl_pair_evals: ph.cl_pair_evals,
                        cl_seen_skips: ph.cl_seen_skips,
                        cl_try_fills: ph.cl_try_fills,
                    },
                );
                if let Some(sink) = progress.as_deref_mut() {
                    sink(RouteProgress {
                        iteration: it,
                        done: bi as u32 + 1,
                        queued: attempted,
                        unrouted: failed.len() as u32,
                        elapsed: t0.elapsed(),
                    });
                }
                if timing {
                    let el = tn.elapsed();
                    if (bi + 1) % 1000 == 0 {
                        eprintln!(
                            "drt: hard {}/{} graph={:?} adj={:?} route={:?} commit={:?} \
                             elapsed={:?}",
                            bi + 1,
                            bad.len(),
                            phases_iter.graph,
                            phases_iter.adj,
                            phases_iter.route,
                            phases_iter.commit_route,
                            ti.elapsed(),
                        );
                    }
                    if el.as_millis() > 500 || bi % 500 == 0 {
                        let rt = res_hist.stats.totals();
                        let pt = res_hist.phase.totals();
                        eprintln!(
                            "drt:   net[{bi}/{}] nodes={} edges={} pins={} {:?} \
                             res pops={} ecalls={} gets={} att={} \
                             phase w={}ms x={}ms a={}ms c={}ms t={}ms \
                             closure={:?} closure_calls={} cl_fills={} cl_rejects={}",
                            bad.len(),
                            g.nodes.len(),
                            g.edges.len(),
                            g.pin_nodes.len(),
                            el,
                            rt.pops,
                            rt.ecalls,
                            rt.gets,
                            rt.attach_cands,
                            pt.wave_ns / 1_000_000,
                            pt.extract_ns / 1_000_000,
                            pt.attach_ns / 1_000_000,
                            pt.close_ns / 1_000_000,
                            pt.tail_ns / 1_000_000,
                            ph.closure,
                            ph.closure_calls,
                            ph.cl_fills,
                            ph.cl_rejects,
                        );
                    }
                }
            }
            ti.elapsed()
        } else {
            // Snapshot-search / ordered-commit: every net in `bad`
            // searches against the iteration-start occupancy (shared
            // as `&Occupancy` — the borrow checker forbids writers),
            // then outcomes commit one at a time in `bad` order.
            // `collect` on an indexed parallel iterator preserves
            // `bad` order, so the committed stream is a pure function
            // of the inputs for any thread count. Each attempt
            // rebuilds its `NetGraph`/`NetAdj` inside the map — at
            // most `threads` pairs are in flight — and the carried
            // `EdgeProbe`s let the commit scan run with no graph
            // reference. Under `hard` (`GRUS_DRT_HARD_PROBE` only —
            // soft iterations pass `false`) the same shape serves the
            // hard-priced snapshot probe: `probe_collisions` is
            // skipped (`!hard` guard below), `prov`/`res_demand`
            // stay empty, and the commit pass is the serial tail.
            let outcomes: Vec<ArmOutcome> = pool.install(|| {
                bad.par_iter()
                    .map_init(Vec::new, |hull_scratch, &i| {
                        let tn = std::time::Instant::now();
                        let mut ph = RoutePhases::default();
                        // Attempt-pair cache (`perf-drt-jpeg-2` S5b) —
                        // same gates as the serial arm; `bad` indices
                        // are unique per iteration so no two workers
                        // race one key.
                        let arc = match attempt_cache.get(i) {
                            Some(a) => a,
                            None => {
                                let tg = std::time::Instant::now();
                                let g = mk_graph(i, hull_scratch);
                                ph.graph = tg.elapsed();
                                let ta = std::time::Instant::now();
                                let adj = NetAdj::new(&g, &topos[i], tech, tracks, vias, hull);
                                ph.adj = ta.elapsed();
                                let bytes = if mem_on || g.nodes.len() >= ATTEMPT_CACHE_MIN_NODES
                                {
                                    net_graph_bytes(&g) + net_adj_bytes(&adj)
                                } else {
                                    0
                                };
                                let pair = Arc::new(AttemptPair { g, adj, bytes });
                                attempt_cache.insert(i, pair.clone());
                                pair
                            }
                        };
                        let g = &arc.g;
                        let adj = &arc.adj;
                        let mut st = AttachStats::default();
                        let mut ac = AttachAttemptCensus::new();
                        let tr = std::time::Instant::now();
                        let out = route_one_net(
                            db, tech, tracks, g, &topos[i], adj, vias, &occ, hull, hist[i],
                            hard, cfg.occ, &res_hist, &mut st, &mut ac, cfg.wave_steer,
                            cfg.attach_block_price, cfg.steer_surcharge, displacer, &mut ph,
                        );
                        ph.route = tr.elapsed();
                        if timing {
                            let el = tn.elapsed();
                            if el.as_millis() > 500 || i % 500 == 0 {
                                let rt = res_hist.stats.totals();
                                let pt = res_hist.phase.totals();
                                eprintln!(
                                    "drt:   net[{i}/{}] nodes={} edges={} pins={} {:?} \
                                     (interleaved) res pops={} ecalls={} gets={} att={} \
                                     phase w={}ms x={}ms a={}ms c={}ms t={}ms \
                                     closure={:?} closure_calls={} cl_fills={} cl_rejects={}",
                                    bad.len(),
                                    g.nodes.len(),
                                    g.edges.len(),
                                    g.pin_nodes.len(),
                                    el,
                                    rt.pops,
                                    rt.ecalls,
                                    rt.gets,
                                    rt.attach_cands,
                                    pt.wave_ns / 1_000_000,
                                    pt.extract_ns / 1_000_000,
                                    pt.attach_ns / 1_000_000,
                                    pt.close_ns / 1_000_000,
                                    pt.tail_ns / 1_000_000,
                                    ph.closure,
                                    ph.closure_calls,
                                    ph.cl_fills,
                                    ph.cl_rejects,
                                );
                            }
                        }
                        let attempt_b = if mem_on { arc.bytes } else { 0 };
                        let run_b = if mem_on {
                            attempt_run_bytes(
                                g,
                                adj,
                                &topos[i],
                                cfg.wave_steer,
                                cfg.occ,
                            )
                        } else {
                            0
                        };
                        ArmOutcome {
                            outcome: out,
                            attempt_b,
                            run_b,
                            stats: st,
                            census: ac,
                            phases: ph,
                            nodes: g.nodes.len(),
                            edges: g.edges.len(),
                            pins: g.pin_nodes.len(),
                        }
                    })
                    .collect()
            });
            if mem_on {
                outcomes_b = outcomes.iter().map(|o| net_outcome_bytes(&o.outcome)).sum();
                attempt_hi = outcomes.iter().map(|o| o.attempt_b).max().unwrap_or(0);
                attempt_hi_run = outcomes.iter().map(|o| o.run_b).max().unwrap_or(0);
                let (rn, rb, fn_, fb) = outcomes_split(&outcomes);
                outcomes_r = (rn, rb);
                outcomes_f = (fn_, fb);
                mem_iter!("search_end");
            }
            search_el = ti.elapsed();
            let tc = std::time::Instant::now();
            // `drt: mem commit i/N` — throttled within-commit
            // rss/set-lens samples (~bad.len()/16 lines): the
            // commit path's own growth curve, separating retained
            // churn from live-set growth on the serial tail.
            let commit_every = (bad.len() / 16).max(1);
            let mut hits = Vec::new();
            for (bi, (ao, &i)) in outcomes.into_iter().zip(&bad).enumerate() {
                if mem_on && bi % commit_every == 0 {
                    eprintln!(
                        "drt: mem commit {bi}/{} rss={} prov={} prov_pins={} \
                         demand={} displacers={}",
                        bad.len(),
                        crate::drt::mem::peak_rss_bytes(),
                        crate::drt::mem::btree_est(
                            prov.len(),
                            std::mem::size_of::<Collision>()
                        ),
                        crate::drt::mem::btree_est(
                            prov_pins.len(),
                            std::mem::size_of::<Collision>()
                        ),
                        crate::drt::mem::btree_est(
                            res_demand.len(),
                            std::mem::size_of::<ResKey>()
                        ),
                        crate::drt::mem::btree_est(
                            displacers.len(),
                            std::mem::size_of::<NetId>()
                        ),
                    );
                }
                attach_iter += ao.stats;
                // Soft attempts fold with their own `prov_enabled`
                // (`mode == Enabled` — `hard` is false on this arm;
                // under HARD_PROBE no provisionals exist either, so
                // `prov_enabled` is false there too).
                fold_attach_census(
                    &mut attach_census,
                    ao.census,
                    false,
                    cfg.occ == OccMode::Enabled && !hard,
                    it,
                );
                let mut ph = ao.phases;
                match ao.outcome {
                    NetOutcome::Routed(route, probes, res) => {
                        routed += 1;
                        // Stale-collision detection: parallel searches
                        // may claim the same resource — replay the
                        // resolved probes against live `occ` (prior
                        // marks plus earlier same-iteration commits)
                        // before rasterizing, recording canonical
                        // net×net plus directed wire→pin. Hard mode
                        // records no provisionals — foreign hits
                        // blocked during search — so the replay has
                        // no legal disposition and is skipped.
                        if cfg.occ == OccMode::Enabled && !hard {
                            let tp = std::time::Instant::now();
                            if probe_collisions(
                                &occ,
                                vias,
                                &topos[i].cover,
                                &probes,
                                join.nets[i].0,
                                &mut prov,
                                &mut prov_pins,
                                &mut hits,
                                &res_hist,
                                &mut res_demand,
                            ) {
                                displacers.insert(join.nets[i].0);
                            }
                            ph.commit_probe = tp.elapsed();
                        }
                        let tr = std::time::Instant::now();
                        commit_route(&mut occ, vias, &route, &mut marks[i]);
                        ph.commit_route = tr.elapsed();
                        res_of[i] = res;
                        routes[i] = Some(route);
                        last_commit[i] = it;
                    }
                    NetOutcome::Failed {
                        unrouted,
                        stub_blocked,
                    } => {
                        for &p in &stub_blocked {
                            stub_outside_cover.push((join.nets[i].0, p));
                        }
                        res_of[i] = ClosureResiduals::default();
                        failed.push((i, unrouted));
                    }
                }
                phases_iter += ph;
                if hard {
                    note_slow(
                        &mut slow,
                        &mut slow_heap,
                        SlowNet {
                            bi,
                            i,
                            pins: ao.pins,
                            nodes: ao.nodes,
                            edges: ao.edges,
                            elapsed: ph.graph
                                + ph.adj
                                + ph.route
                                + ph.commit_probe
                                + ph.commit_route,
                            graph: ph.graph,
                            adj: ph.adj,
                            pops: ph.pq_pops,
                            hop: ph.hop_bfs,
                            wave: ph.wave,
                            death: ph.death,
                            attach: ph.attach,
                            closure: ph.closure,
                            closure_calls: ph.closure_calls,
                            cl_fills: ph.cl_fills,
                            cl_rejects: ph.cl_rejects,
                            cl_pair_evals: ph.cl_pair_evals,
                            cl_seen_skips: ph.cl_seen_skips,
                            cl_try_fills: ph.cl_try_fills,
                        },
                    );
                }
                // The per-attempt progress point is the commit — the
                // only moment an attempt's disposition exists in
                // `bad` order under parallel search.
                if let Some(sink) = progress.as_deref_mut() {
                    sink(RouteProgress {
                        iteration: it,
                        done: bi as u32 + 1,
                        queued: attempted,
                        unrouted: failed.len() as u32,
                        elapsed: t0.elapsed(),
                    });
                }
            }
            tc.elapsed()
        };
        if timing {
            let p = &phases_iter;
            eprintln!(
                "drt: phases iter={it} graph={:?} adj={:?} hop={:?} wave={:?} death={:?} \
                 extract={:?} attach={:?} closure={:?} geom={:?} route={:?} \
                 commit_probe={:?} commit_route={:?} rounds={} pq_pops={} deaths={} \
                 paint={} closure_calls={} ec_memo_hit={} ec_memo_miss={} threads={nthreads} \
                 cl_build={:?} cl_fill={:?} cl_void={:?} cl_pairs={} cl_fills={} \
                 cl_rejects={} cl_fixr={} cl_fpr={} cl_voids={} cl_solid={} \
                 cl_tests={} cl_notch={} cl_skips={} cl_trys={} cl_mapmax={} \
                 cl_candmax={} offers={:?} surcharge={:?} seeds={:?} seeds_max={} \
                 extend={:?}",
                p.graph,
                p.adj,
                p.hop_bfs,
                p.wave,
                p.death,
                p.extract,
                p.attach,
                p.closure,
                p.geom,
                p.route,
                p.commit_probe,
                p.commit_route,
                p.rounds,
                p.pq_pops,
                p.deaths,
                p.paint_calls,
                p.closure_calls,
                p.ec_memo_hit,
                p.ec_memo_miss,
                p.cl_build_ns,
                p.cl_fill_ns,
                p.cl_void_ns,
                p.cl_pair_evals,
                p.cl_fills,
                p.cl_rejects,
                p.cl_fix_rounds,
                p.cl_fp_rounds,
                p.cl_void_calls,
                p.cl_solid,
                p.cl_pair_tests,
                p.cl_notch_pairs,
                p.cl_seen_skips,
                p.cl_try_fills,
                p.cl_map_max,
                p.cl_cand_max,
                p.offers,
                p.surcharge,
                p.seeds,
                p.seeds_max,
                p.extend,
            );
        }
        // Wave-death census (`drt-neg-wave-frontier-clean` Phase A)
        // — folded from this iteration's failed attempts' records;
        // evidence only, excluded from `route_digest` like
        // `blockers`.
        let mut wave = WaveIterStat::default();
        for (_, u) in &failed {
            let Some(d) = &u.wave_death else {
                continue;
            };
            wave.deaths += 1;
            match d.kind {
                WaveDeathKind::Exhausted => wave.exhausted += 1,
                WaveDeathKind::BacktrackOverflow => wave.backtrack += 1,
            }
            wave.nopath_pins += u.wave_pins.len() as u32;
            for p in &u.wave_pins {
                if p.attach_frontier > 0 {
                    wave.attach_frontier_pins += 1;
                }
                if p.attach_reached > 0 {
                    wave.reached_attach_pins += 1;
                }
                if p.arcs_eval > 0
                    && p.arcs_blocked == 0
                    && p.attach_frontier == 0
                    && p.wall_hops >= 2
                    && p.wall_hops != u32::MAX
                {
                    wave.pocket_pins += 1;
                }
                if p.arcs_eval > 0 && p.arcs_blocked == 0 && p.attach_frontier > 0 {
                    wave.frontier_true_pins += 1;
                }
            }
        }
        iter_stats.push(IterStat {
            attempted,
            routed,
            prov_collisions: (prov.len() + prov_pins.len()) as u32,
            wave,
        });
        if mem_on {
            mem_iter!("commit_end");
        }
        if hard {
            if timing {
                let p = &phases_iter;
                eprintln!(
                    "drt: hard done bad={} graph={:?} adj={:?} route={:?} commit={:?} \
                     hop={:?} wave={:?} death={:?} extract={:?} attach={:?} closure={:?} \
                     geom={:?} rounds={} pq_pops={} deaths={} paint={} closure_calls={} \
                     cl_build={:?} cl_fill={:?} cl_void={:?} cl_pairs={} cl_fills={} \
                     cl_rejects={} cl_fixr={} cl_fpr={} cl_voids={} cl_solid={} \
                     cl_tests={} cl_notch={} cl_skips={} cl_trys={} cl_mapmax={} \
                     cl_candmax={} offers={:?} surcharge={:?} seeds={:?} seeds_max={} \
                     extend={:?} elapsed={:?}",
                    bad.len(),
                    p.graph,
                    p.adj,
                    p.route,
                    p.commit_probe + p.commit_route,
                    p.hop_bfs,
                    p.wave,
                    p.death,
                    p.extract,
                    p.attach,
                    p.closure,
                    p.geom,
                    p.rounds,
                    p.pq_pops,
                    p.deaths,
                    p.paint_calls,
                    p.closure_calls,
                    p.cl_build_ns,
                    p.cl_fill_ns,
                    p.cl_void_ns,
                    p.cl_pair_evals,
                    p.cl_fills,
                    p.cl_rejects,
                    p.cl_fix_rounds,
                    p.cl_fp_rounds,
                    p.cl_void_calls,
                    p.cl_solid,
                    p.cl_pair_tests,
                    p.cl_notch_pairs,
                    p.cl_seen_skips,
                    p.cl_try_fills,
                    p.cl_map_max,
                    p.cl_cand_max,
                    p.offers,
                    p.surcharge,
                    p.seeds,
                    p.seeds_max,
                    p.extend,
                    ti.elapsed(),
                );
                let mut order: Vec<&SlowNet> = slow.iter().collect();
                order.sort_by(|a, b| b.elapsed.cmp(&a.elapsed).then_with(|| a.bi.cmp(&b.bi)));
                for rec in order {
                    let (net, _) = &join.nets[rec.i];
                    eprintln!(
                        "drt: hard top bi={} net={} pins={} nodes={} edges={} \
                         elapsed={:?} graph={:?} adj={:?} pops={} hop={:?} wave={:?} death={:?} \
                         attach={:?} closure={:?} closure_calls={} cl_fills={} \
                         cl_rejects={} cl_pair_evals={} cl_skips={} cl_trys={}",
                        rec.bi,
                        db.strings.resolve(db.net_names[net.0 as usize]),
                        rec.pins,
                        rec.nodes,
                        rec.edges,
                        rec.elapsed,
                        rec.graph,
                        rec.adj,
                        rec.pops,
                        rec.hop,
                        rec.wave,
                        rec.death,
                        rec.attach,
                        rec.closure,
                        rec.closure_calls,
                        rec.cl_fills,
                        rec.cl_rejects,
                        rec.cl_pair_evals,
                        rec.cl_seen_skips,
                        rec.cl_try_fills,
                    );
                }
            }
            let failed_idx: BTreeSet<usize> =
                failed.iter().map(|(i, _)| *i).collect();
            unrouted = failed.into_iter().map(|(_, u)| u).collect();
            if timing {
                // The hard iteration breaks before the shared timing
                // block — print its attach census here so the steer
                // counters cover every iteration, not just soft ones.
                eprintln!(
                    "drt: attach iter={it} foreign_pooled={} prov_painted={} \
                     prov_rejected={} prov_committed={} steer_paid={} \
                     steer_blocked={} cand_evals={} stub_scans={} verdicts={}",
                    attach_iter.foreign_pooled,
                    attach_iter.prov_painted,
                    attach_iter.prov_rejected,
                    attach_iter.prov_committed,
                    attach_iter.steer_paid,
                    attach_iter.steer_blocked,
                    attach_iter.cand_evals,
                    attach_iter.stub_scans,
                    attach_iter.verdict_calls,
                );
            }
            // Blocker rip-up extension (`drt-neg-attach-stub`,
            // generalized by `drt-neg-wave-blockers`): the hard
            // iteration's refused pins name the committed `Net`
            // routes walling their attach offers — the census
            // blocker sets are already scoped to in-tree
            // `OFFER_FOREIGN`-class offer nodes
            // (`drt-attach-blocker-scope`), so every named owner can
            // wall a candidate `try_pin_paint` actually evaluated.
            // The wave-death postmortem names a second wall set:
            // `unrouted[*].blockers` records the first blocking mark
            // on each failed pin's pocket-reachable attach arcs, and
            // its kind-2 (`Net`) owners are the committed routes
            // that killed wave expansion — mostly owners the attach
            // census never sees (wave-dead pins die before the
            // post-wave offer fold). Under `Displacer` a
            // cleanly-committed blocker is immortal — it never
            // fails, never becomes a displacer, so its marks stand
            // for the whole run while the failed nets re-queue into
            // the same wall every soft iteration.
            // Re-queue the blockers with the failed nets for a bounded
            // soft window — the prior probe showed the pins route once
            // the foreign marks move, so this is negotiation headroom,
            // not a new mechanism. `BothParties` needs none of this:
            // every `Net`-side attach collision already lands in `prov`
            // and both parties re-queue, so the gate keeps the shipped
            // default byte-identical. The wave-death owners get no
            // `prov` edge (the dead net never commits), so the gate is
            // a scope decision there, not a coverage claim — a
            // BothParties wave extension is a named follow-up. Only
            // kind-2 owners are actionable: `Pin`/`ObsPin` marks are
            // fixed premarks — the port cannot move, so re-queueing
            // the owner net cannot remove the wall (the
            // `prov_pins` wire-side-only rule encodes the same
            // asymmetry). `unrouted` clears because a later hard
            // iteration rewrites it; an early `bad`-empty exit then
            // correctly reports zero unrouted.
            if ext_windows < ATTACH_EXT_MAX_WINDOWS && displacer {
                let mut ext: BTreeSet<usize> = BTreeSet::new();
                for (pin, rec) in &attach_census.pins {
                    if rec.iter == it
                        && rec.hard
                        && matches!(rec.outcome, AttachPinOutcome::Refused(_))
                        && let Some(bs) = attach_census.blockers.get(pin)
                    {
                        ext.extend(bs.iter().filter_map(|&m| net_idx.get(&m).copied()));
                    }
                }
                let attach_blk = ext.len();
                // Wave-death `Net` owners on this hard iteration's
                // unrouted nets — paired or not, `u.blockers` is the
                // net-level record; the owner set is what re-queues.
                let mut wave: BTreeSet<usize> = BTreeSet::new();
                for u in &unrouted {
                    for b in &u.blockers {
                        if b.kind == 2
                            && let Some(owner) = b.owner
                            && let Some(&i) = net_idx.get(&owner.0)
                        {
                            wave.insert(i);
                        }
                    }
                }
                let wave_blk = wave.len();
                // Phase-A census snapshot: the attach-only owner set
                // before the wave union (`attach_src` on the outcome
                // records); `wave` stays owned for `ExtFire`.
                let attach_set = ext.clone();
                ext.extend(wave.iter().copied());
                // Only committed routes can be ripped — a blocker that
                // already failed this iteration rides `failed_idx`.
                ext.retain(|&i| routes[i].is_some());
                if !ext.is_empty() {
                    ext_windows += 1;
                    cap = cap.saturating_add(ATTACH_EXT_SOFT_ITERS + 1);
                    // Phase-A fire record — hash every committed
                    // route BEFORE the re-queue below clears the
                    // owner marks; the window's moved/recommitted
                    // split compares against these identities.
                    ext_fires.push(ExtFire {
                        iter: it,
                        owners: ext.clone(),
                        attach: attach_set,
                        wave,
                        pre_hash: routes
                            .iter()
                            .map(|r| r.as_ref().map_or(0, net_route_hash))
                            .collect(),
                    });
                    if timing {
                        eprintln!(
                            "drt: blocker-ext window={} iter={it} attach_blk={attach_blk} \
                             wave_blk={wave_blk} failed={} \
                             soft_iters={ATTACH_EXT_SOFT_ITERS}",
                            ext_windows,
                            failed_idx.len(),
                        );
                    }
                    unrouted.clear();
                    let mut next = failed_idx;
                    next.extend(ext);
                    for &i in &next {
                        for m in std::mem::take(&mut marks[i]) {
                            occ.unmark(&m);
                        }
                        routes[i] = None;
                        hist[i] = hist[i].saturating_add(1);
                    }
                    bad = next.into_iter().collect();
                    continue;
                }
            }
            break;
        }
        // Soft iterations only: the hard iteration neither reads nor
        // updates `res_hist` (its foreign hits block instead of
        // reporting, so no demand exists to apply anyway).
        res_hist.apply(&res_demand);
        // bad = unrouted ∪ both parties of every net×net provisional
        // collision ∪ the wire side only of every wire×pin one — a
        // pin's net is never re-queued on its own port being hit: the
        // port cannot move, so re-queuing it would only waste a route
        // attempt and escalate `hist[b]` unfairly. Under the §2.4
        // displacer rule (`RipupMode::Displacer`, or `ResHistOnly`
        // resolved) `bad` is instead failed ∪ the committers that
        // recorded ≥1 hit: the later committer re-queues, the
        // already-committed foreign party keeps its route, so every
        // contested resource retains ≥1 claimant in `occ`.
        let mut next: BTreeSet<usize> = failed.iter().map(|(i, _)| *i).collect();
        if displacer {
            // `prov_pins.a == own` already lands here — the directed
            // wire→pin re-queue is preserved by construction, no
            // special case needed. The foreign party is never
            // inserted, so its marks stay in `occ` (≥1 claimant per
            // contested resource).
            for &net in &displacers {
                if let Some(&i) = net_idx.get(&net.0) {
                    next.insert(i);
                }
            }
        } else {
            for c in &prov {
                if let Some(&i) = net_idx.get(&c.a.0) {
                    next.insert(i);
                }
                if let Some(&i) = net_idx.get(&c.b.0) {
                    next.insert(i);
                }
            }
            for c in &prov_pins {
                if let Some(&i) = net_idx.get(&c.a.0) {
                    next.insert(i);
                }
            }
        }
        bad = next.into_iter().collect();
        // Rip up every re-queued net (free its occupancy) and escalate
        // per-net history — deterministic, and it breaks the
        // ping-pong cycle where two nets keep colliding on one line.
        for &i in &bad {
            for m in std::mem::take(&mut marks[i]) {
                occ.unmark(&m);
            }
            routes[i] = None;
            hist[i] = hist[i].saturating_add(1);
        }
        if timing {
            let st = &occ.stats;
            eprintln!(
                "drt: iter {it} bad={} failed={} prov={} search={:?} commit={:?} threads={} \
                 occ wire={} rect={} rect_lines={} ivs={} hits={} marks+={} marks-={}",
                bad.len(),
                failed.len(),
                prov.len(),
                search_el,
                commit_el,
                nthreads,
                st.get(|s| &s.wire_calls),
                st.get(|s| &s.rect_calls),
                st.get(|s| &s.rect_lines_visited),
                st.get(|s| &s.ivs_visited),
                st.get(|s| &s.hits_pushed),
                st.get(|s| &s.marks_inserted),
                st.get(|s| &s.marks_removed),
            );
            eprintln!(
                "drt: attach iter={it} foreign_pooled={} prov_painted={} \
                 prov_rejected={} prov_committed={} steer_paid={} \
                 steer_blocked={} cand_evals={} stub_scans={} verdicts={}",
                attach_iter.foreign_pooled,
                attach_iter.prov_painted,
                attach_iter.prov_rejected,
                attach_iter.prov_committed,
                attach_iter.steer_paid,
                attach_iter.steer_blocked,
                attach_iter.cand_evals,
                attach_iter.stub_scans,
                attach_iter.verdict_calls,
            );
            let rt = res_hist.stats.totals();
            eprintln!(
                "drt: res iter={it} pops={} ecalls={} ecalls_res={} \
                 edges_priced={} cells_edge={} keys_edge={} gets={} \
                 cells_attach={} keys_attach={} attach_cands={} \
                 cells_write={} keys_write={} fhits={} demand_keys={} \
                 cost_calls={} cost_hits={} map_len={} map_est={}",
                rt.pops - prev_res.pops,
                rt.ecalls - prev_res.ecalls,
                rt.ecalls_res - prev_res.ecalls_res,
                rt.edges_priced - prev_res.edges_priced,
                rt.cells_edge - prev_res.cells_edge,
                rt.keys_edge - prev_res.keys_edge,
                rt.gets - prev_res.gets,
                rt.cells_attach - prev_res.cells_attach,
                rt.keys_attach - prev_res.keys_attach,
                rt.attach_cands - prev_res.attach_cands,
                rt.cells_write - prev_res.cells_write,
                rt.keys_write - prev_res.keys_write,
                rt.fhits - prev_res.fhits,
                rt.demand_keys - prev_res.demand_keys,
                rt.cost_calls - prev_res.cost_calls,
                rt.cost_hits - prev_res.cost_hits,
                res_hist.map.len(),
                crate::drt::mem::btree_est(res_hist.map.len(), reskey_est()),
            );
            prev_res = rt;
            let pt = res_hist.phase.totals();
            eprintln!(
                "drt: phase iter={it} wave={:?} extract={:?} attach={:?} \
                 close={:?} tail={:?} (cpu sums across workers)",
                std::time::Duration::from_nanos(pt.wave_ns - prev_phase.wave_ns),
                std::time::Duration::from_nanos(pt.extract_ns - prev_phase.extract_ns),
                std::time::Duration::from_nanos(pt.attach_ns - prev_phase.attach_ns),
                std::time::Duration::from_nanos(pt.close_ns - prev_phase.close_ns),
                std::time::Duration::from_nanos(pt.tail_ns - prev_phase.tail_ns),
            );
            prev_phase = pt;
        }
    }
    if timing {
        let mut attached = 0usize;
        let mut refused = 0usize;
        let mut not_attempted = 0usize;
        for rec in attach_census.pins.values() {
            match rec.outcome {
                AttachPinOutcome::Attached { .. } => attached += 1,
                AttachPinOutcome::Refused(..) => refused += 1,
                AttachPinOutcome::NotAttempted(..) => not_attempted += 1,
            }
        }
        eprintln!(
            "drt: attach-census pins={} attached={attached} refused={refused} \
             not_attempted={not_attempted}",
            attach_census.pins.len()
        );
    }

    // `drt-neg-wave-residual` Phase A/B — extension-episode census.
    // Runs before the min-area patch, which mutates `route.wires`:
    // `net_route_hash` here is pre-patch route identity. Written
    // once, observational only — no routing decision reads it and
    // `route_digest` does not hash it.
    let blocker_ext = (!ext_fires.is_empty()).then(|| {
        // Per-window owner side: every ext member's outcome vs
        // that window's fire-time route, in `ext` (BTreeSet →
        // join-index) order. `last_ext`/`last_outcome` track each
        // net's LAST window membership for the wall census.
        let mut windows = Vec::with_capacity(ext_fires.len());
        let mut last_ext: Vec<Option<ExtOutcome>> = vec![None; n];
        for f in &ext_fires {
            let mut owner_out = Vec::with_capacity(f.owners.len());
            for &i in &f.owners {
                let outcome = match &routes[i] {
                    None => ExtOutcome::FailedReroute,
                    Some(r) => {
                        if net_route_hash(r) == f.pre_hash[i] {
                            ExtOutcome::Recommitted
                        } else {
                            ExtOutcome::Moved
                        }
                    }
                };
                last_ext[i] = Some(outcome);
                owner_out.push(ExtOwnerOutcome {
                    net: join.nets[i].0,
                    attach_src: f.attach.contains(&i),
                    wave_src: f.wave.contains(&i),
                    pre_hash: f.pre_hash[i],
                    commit_iter: last_commit[i],
                    outcome,
                });
            }
            windows.push(ExtWindowReport {
                fired_iter: f.iter,
                soft_iters: ATTACH_EXT_SOFT_ITERS,
                owners: owner_out,
            });
        }
        // Output side: kind-2 (`Net`) owners still walling the
        // FINAL unrouted iteration's records — the walls that
        // actually killed the last hard iteration. Kind-3 `Pin`
        // owners are fixed premarks and cannot move; they pad
        // nothing here (same cut the ext input makes). Ext
        // members classify by their LAST fired window's outcome;
        // everyone else against the episode boundary (first
        // fire).
        let first = &ext_fires[0];
        let mut walls: BTreeMap<NetId, WallClass> = BTreeMap::new();
        for u in &unrouted {
            for b in &u.blockers {
                if b.kind != 2 {
                    continue;
                }
                let Some(owner) = b.owner else {
                    continue;
                };
                let Some(&i) = net_idx.get(&owner.0) else {
                    continue;
                };
                let class = if let Some(o) = last_ext[i] {
                    match o {
                        ExtOutcome::Moved => WallClass::ExtMoved,
                        ExtOutcome::Recommitted => WallClass::ExtRecommitted,
                        ExtOutcome::FailedReroute => WallClass::ExtFailed,
                    }
                } else {
                    let Some(r) = &routes[i] else {
                        continue;
                    };
                    if last_commit[i] <= first.iter {
                        // Committed at or before the first fire
                        // and never re-committed since —
                        // `routes[i]` is the same `NetRoute`
                        // object the fire-time hash saw.
                        debug_assert_eq!(net_route_hash(r), first.pre_hash[i]);
                        WallClass::Standing
                    } else if net_route_hash(r) == first.pre_hash[i] {
                        WallClass::WindowRecommit
                    } else {
                        WallClass::WindowNew
                    }
                };
                match walls.entry(owner) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(class);
                    }
                    std::collections::btree_map::Entry::Occupied(e) => {
                        debug_assert_eq!(*e.get(), class);
                    }
                }
            }
        }
        BlockerExtReport {
            windows,
            surviving_walls: walls,
        }
    });

    // Post-route min-area patch: `occ` at loop exit holds exactly the
    // committed set (premarks plus `Net(own)` marks of every
    // `routes[i] = Some` net — re-queued nets were unmarked, hard-mode
    // failures never committed), so patches see the final foreign
    // picture, run once per net, and rasterize straight into `occ` so
    // later nets' patches respect earlier patches. Runs here, not in
    // `route_one_net`: the `join.nets[i]` ↔ `routes[i]` pairing is
    // still live and each net is patched once, not once per rip-up.
    let tp = std::time::Instant::now();
    let mut area_residuals = Vec::new();
    let mut area_patches = 0;
    // Patch order stays `join.nets` order (the old `graphs.nets`
    // enumerate); each patched net's graph is rebuilt here — serial
    // per net, bounded — since the loop needs only `g`'s nodes.
    let mut patch_scratch = Vec::new();
    let mut patch_graph = std::time::Duration::ZERO;
    let mut patch_net = std::time::Duration::ZERO;
    for (i, route) in routes.iter_mut().enumerate() {
        let Some(route) = route else {
            continue;
        };
        let tg = std::time::Instant::now();
        let g = mk_graph(i, &mut patch_scratch);
        patch_graph += tg.elapsed();
        let tn = std::time::Instant::now();
        area_patches += patch_net_min_area(
            db,
            tech,
            tracks,
            &g,
            vias,
            &mut occ,
            route,
            &mut area_residuals,
        );
        patch_net += tn.elapsed();
    }
    if timing {
        eprintln!(
            "drt: min-area patch patches={area_patches} residuals={} graph={patch_graph:?} \
             net={patch_net:?} {:?}",
            area_residuals.len(),
            tp.elapsed()
        );
        let st = &occ.stats;
        let (wc, rc) = (st.get(|s| &s.wire_calls), st.get(|s| &s.rect_calls));
        let (rl, ivs, hits) = (
            st.get(|s| &s.rect_lines_visited),
            st.get(|s| &s.ivs_visited),
            st.get(|s| &s.hits_pushed),
        );
        eprintln!(
            "drt: occ-scan totals wire={wc} rect={rc} rect_lines={rl} ivs={ivs} \
             hits={hits} marks+={} marks-={} | ivs/wire_call={:.1} \
             lines/rect_call={:.1} hits/scan={:.2}",
            st.get(|s| &s.marks_inserted),
            st.get(|s| &s.marks_removed),
            ivs as f64 / wc.max(1) as f64,
            rl as f64 / rc.max(1) as f64,
            hits as f64 / (wc + rc).max(1) as f64,
        );
        let rt = res_hist.stats.totals();
        eprintln!(
            "drt: res totals pops={} ecalls={} ecalls_res={} \
             edges_priced={} cells_edge={} keys_edge={} gets={} \
             cells_attach={} keys_attach={} attach_cands={} \
             cells_write={} keys_write={} fhits={} demand_keys={} \
             cost_calls={} cost_hits={} map_len={}",
            rt.pops,
            rt.ecalls,
            rt.ecalls_res,
            rt.edges_priced,
            rt.cells_edge,
            rt.keys_edge,
            rt.gets,
            rt.cells_attach,
            rt.keys_attach,
            rt.attach_cands,
            rt.cells_write,
            rt.keys_write,
            rt.fhits,
            rt.demand_keys,
            rt.cost_calls,
            rt.cost_hits,
            res_hist.map.len(),
        );
        let pt = res_hist.phase.totals();
        eprintln!(
            "drt: phase totals wave={:?} extract={:?} attach={:?} \
             close={:?} tail={:?} (cpu sums across workers)",
            std::time::Duration::from_nanos(pt.wave_ns),
            std::time::Duration::from_nanos(pt.extract_ns),
            std::time::Duration::from_nanos(pt.attach_ns),
            std::time::Duration::from_nanos(pt.close_ns),
            std::time::Duration::from_nanos(pt.tail_ns),
        );
    }
    if mem_on {
        eprintln!(
            "drt: mem post_route rss={} occ={} marks={} routes={} residuals={}",
            crate::drt::mem::peak_rss_bytes(),
            occupancy_bytes(&occ),
            marks_bytes(&marks),
            routes_bytes(&routes),
            residuals_bytes(&res_of),
        );
    }

    // One entry per (net, pin) — a net re-queued across iterations
    // can re-report the same blocked pin.
    stub_outside_cover.sort_unstable();
    stub_outside_cover.dedup();

    let nets: Vec<NetRoute> = routes.into_iter().flatten().collect();
    let (collisions, census_overlap) = if cfg.occ == OccMode::Enabled {
        let t = std::time::Instant::now();
        let c = overlap_census(&nets, tech, tracks, vias);
        (c, t.elapsed())
    } else {
        (Vec::new(), std::time::Duration::ZERO)
    };
    let (pin_collisions, census_pin) = if cfg.occ == OccMode::Enabled {
        let t = std::time::Instant::now();
        let c = pin_overlap_census(db, tech, tracks, vias, &nets);
        (c, t.elapsed())
    } else {
        (Vec::new(), std::time::Duration::ZERO)
    };
    if timing {
        eprintln!("drt: census overlap={census_overlap:?} pin={census_pin:?}");
    }
    let route_db = RouteDb {
        collisions,
        pin_collisions,
        nets,
        unrouted,
        iterations,
        iter_stats,
        area_patches,
        area_residuals,
        notch_residuals: res_of
            .iter()
            .flat_map(|r| r.notches.iter().copied())
            .collect(),
        hole_residuals: res_of
            .iter()
            .flat_map(|r| r.holes.iter().copied())
            .collect(),
        stub_outside_cover,
        blocker_ext,
    };
    (route_db, attach_census)
}

/// Exact cross-net spacing violations among committed routes — the
/// reported collision list and the fail-proof's measuring stick.
/// Rebuilds every route's wire-shape intervals and via footprints into
/// the same per-line model (routes only, no OBS), sweeps each line's
/// sorted intervals, and reports each cross-net pair whose
/// `R + s`-intersect rule violates.
pub fn overlap_census(
    routes: &[NetRoute],
    tech: &TechDb,
    tracks: &[LayerTracks],
    vias: &ViaTable,
) -> Vec<Collision> {
    let mut occ = Occupancy::new(tech, tracks);
    for r in routes {
        let mut sink = Vec::new();
        commit_route(&mut occ, vias, r, &mut sink);
    }
    let mut out = BTreeSet::new();
    for l in 0..occ.lines_x.len() {
        let s = occ.spc[l];
        for (coords, lines) in [
            (&occ.coords_x[l], &occ.lines_x[l]),
            (&occ.coords_y[l], &occ.lines_y[l]),
        ] {
            for (&t, line) in coords.iter().zip(lines) {
                let sorted = &line.ivs;
                for i in 0..sorted.len() {
                    for b in sorted.iter().skip(i + 1) {
                        let a = &sorted[i];
                        if b.lo >= a.hi + s {
                            break;
                        }
                        let pgap = (a.perp_lo - b.perp_hi).max(b.perp_lo - a.perp_hi).max(0);
                        if pgap >= s {
                            continue;
                        }
                        if let (Occupant::Net(m1), Occupant::Net(m2)) = (a.who, b.who)
                            && m1 != m2
                        {
                            out.insert(Collision {
                                a: NetId(m1.min(m2)),
                                b: NetId(m1.max(m2)),
                                layer: LayerId(l as u8),
                                line: t,
                                lo: a.lo.max(b.lo),
                                hi: a.hi.min(b.hi),
                            });
                        }
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

/// Committed-wire × foreign-pin overlaps — the named residual for
/// the `Occupant::Pin`/`ObsPin` classes `overlap_census` cannot see
/// (it rasterizes only `Net` marks). Rebuilds the router's pin marks
/// (`rasterize_pin_marks` — io ports `Pin`, instance pins `ObsPin`)
/// plus every route's `Net` marks into a fresh occupancy, then runs
/// the same per-line `R + s` sweep. Reports are *directed*
/// `Collision`s: `a` is the wire's net, `b` the pin's owning net —
/// the wire is the only movable party, so the direction is the
/// rip-up payload.
pub fn pin_overlap_census(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    vias: &ViaTable,
    routes: &[NetRoute],
) -> Vec<Collision> {
    let mut occ = Occupancy::new(tech, tracks);
    rasterize_pin_marks(db, tech, &mut occ, true);
    for r in routes {
        let mut sink = Vec::new();
        commit_route(&mut occ, vias, r, &mut sink);
    }
    let mut out = BTreeSet::new();
    for l in 0..occ.lines_x.len() {
        let s = occ.spc[l];
        for (coords, lines) in [
            (&occ.coords_x[l], &occ.lines_x[l]),
            (&occ.coords_y[l], &occ.lines_y[l]),
        ] {
            for (&t, line) in coords.iter().zip(lines) {
                let sorted = &line.ivs;
                for i in 0..sorted.len() {
                    for b in sorted.iter().skip(i + 1) {
                        let a = &sorted[i];
                        if b.lo >= a.hi + s {
                            break;
                        }
                        let pgap = (a.perp_lo - b.perp_hi).max(b.perp_lo - a.perp_hi).max(0);
                        if pgap >= s {
                            continue;
                        }
                        let pair = match (a.who, b.who) {
                            (Occupant::Net(w), Occupant::Pin(p) | Occupant::ObsPin(p))
                            | (Occupant::Pin(p) | Occupant::ObsPin(p), Occupant::Net(w)) => (w, p),
                            _ => continue,
                        };
                        if pair.0 == pair.1 {
                            continue;
                        }
                        out.insert(Collision {
                            a: NetId(pair.0),
                            b: NetId(pair.1),
                            layer: LayerId(l as u8),
                            line: t,
                            lo: a.lo.max(b.lo),
                            hi: a.hi.min(b.hi),
                        });
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The per-net block of `route_digest`'s encoding — field order
/// and `to_le_bytes` width are the digest's own, so `route_digest`
/// and `net_route_hash` can never drift apart
/// (`drt-neg-wave-residual` Phase A).
fn put_net_route(buf: &mut Vec<u8>, r: &NetRoute) {
    let mut put = |v: u32| buf.extend_from_slice(&v.to_le_bytes());
    put(r.net.0);
    put(r.wires.len() as u32);
    for w in &r.wires {
        put(w.layer.0 as u32);
        put(w.x1 as u32);
        put(w.y1 as u32);
        put(w.x2 as u32);
        put(w.y2 as u32);
    }
    put(r.vias.len() as u32);
    for v in &r.vias {
        put(v.lower.0 as u32);
        put(v.x as u32);
        put(v.y as u32);
    }
    put(r.fills.len() as u32);
    for (lid, f) in &r.fills {
        put(lid.0 as u32);
        put(f.xl as u32);
        put(f.yl as u32);
        put(f.xh as u32);
        put(f.yh as u32);
    }
    put(r.connected.len() as u32);
    for p in &r.connected {
        put(p.0);
    }
    put(r.projected.len() as u32);
    for p in &r.projected {
        put(p.0);
    }
}

/// `xxh3_64` over a committed `NetRoute`'s digest encoding — the
/// route-identity compare the extension-window census uses
/// (`drt-neg-wave-residual` Phase A). Collision across ~1k
/// compared routes is negligible; a false `Recommitted` would
/// mislabel a census bucket, never corrupt routing.
fn net_route_hash(r: &NetRoute) -> u64 {
    let mut buf = Vec::new();
    put_net_route(&mut buf, r);
    xxh3_64(&buf)
}

/// `xxh3` digest over the canonical `RouteDb` — nonzero-evidence
/// determinism checking.
pub fn route_digest(routed: &RouteDb) -> u64 {
    let mut buf = Vec::new();
    for r in &routed.nets {
        put_net_route(&mut buf, r);
    }
    let mut put = |v: u32| buf.extend_from_slice(&v.to_le_bytes());
    put(routed.unrouted.len() as u32);
    for u in &routed.unrouted {
        put(u.net.0);
        put(u.connected.len() as u32);
        for p in &u.connected {
            put(p.0);
        }
        put(u.failed.len() as u32);
        for (p, k) in &u.failed {
            put(p.0);
            put(match k {
                FailKind::Unattachable => 0,
                FailKind::NoPath => 1,
            });
        }
    }
    put(routed.collisions.len() as u32);
    for c in &routed.collisions {
        put(c.a.0);
        put(c.b.0);
        put(c.layer.0 as u32);
        put(c.line as u32);
        put(c.lo as u32);
        put(c.hi as u32);
    }
    put(routed.pin_collisions.len() as u32);
    for c in &routed.pin_collisions {
        put(c.a.0);
        put(c.b.0);
        put(c.layer.0 as u32);
        put(c.line as u32);
        put(c.lo as u32);
        put(c.hi as u32);
    }
    put(routed.notch_residuals.len() as u32);
    for nr in &routed.notch_residuals {
        put(nr.net.0);
        put(nr.layer.0 as u32);
        put(nr.a.xl as u32);
        put(nr.a.yl as u32);
        put(nr.a.xh as u32);
        put(nr.a.yh as u32);
        put(nr.b.xl as u32);
        put(nr.b.yl as u32);
        put(nr.b.xh as u32);
        put(nr.b.yh as u32);
    }
    put(routed.hole_residuals.len() as u32);
    for hr in &routed.hole_residuals {
        put(hr.net.0);
        put(hr.layer.0 as u32);
        put(hr.region.xl as u32);
        put(hr.region.yl as u32);
        put(hr.region.xh as u32);
        put(hr.region.yh as u32);
        put(hr.area_dbu2 as u64 as u32);
        put((hr.area_dbu2 as u64 >> 32) as u32);
        put(hr.bound_dbu2 as u64 as u32);
        put((hr.bound_dbu2 as u64 >> 32) as u32);
    }
    put(routed.stub_outside_cover.len() as u32);
    for (n, p) in &routed.stub_outside_cover {
        put(n.0);
        put(p.0);
    }
    put(routed.iterations);
    put(routed.iter_stats.len() as u32);
    for s in &routed.iter_stats {
        put(s.attempted);
        put(s.routed);
        put(s.prov_collisions);
    }
    xxh3_64(&buf)
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drt::graph::{NetGraph, RouteNode};
    use crate::drt::tracks::LayerTracks;
    use crate::drt::via::{ViaCandidate, ViaPair, ViaTable};
    use crate::interner::SymbolId;
    use crate::tech_db::RoutingLayer;

    /// Parallel search shares `&Occupancy`, `&NetTopo`, `&ViaTable`,
    /// `&HullMask`, and `&NetGraph` across workers and returns
    /// `NetOutcome`s — the `Sync`/`Send` bounds are the scheme's
    /// stated foundation; a regression to non-atomic interior
    /// mutability fails here at compile time.
    #[test]
    fn drt_search_inputs_are_sync_send() {
        fn assert_sync_send<T: Sync + Send>() {}
        assert_sync_send::<Occupancy>();
        assert_sync_send::<ResHist>();
        assert_sync_send::<NetTopo>();
        assert_sync_send::<ViaTable>();
        assert_sync_send::<HullMask>();
        assert_sync_send::<NetGraph>();
        assert_sync_send::<NetOutcome>();
    }

    fn toy_tech_area(area_dbu2: i64) -> TechDb {
        let mut tech = TechDb::new();
        let name = tech.strings.intern("li1");
        tech.routing_layers.push(RoutingLayer {
            name,
            dir: LayerDir::Horizontal,
            pitch_dbu: 340,
            width_dbu: 140,
            offset_dbu: 0,
            pitch_x_dbu: 340,
            pitch_y_dbu: 340,
            offset_x_dbu: 0,
            offset_y_dbu: 0,
            tracks_x: vec![],
            tracks_y: vec![],
            res_per_sq: 0.0,
            cap_per_sq_um: 0.0,
            edge_cap_per_um: 0.0,
            spacing_dbu: 140,
            spacing_table: vec![],
            area_dbu2,
            min_enclosed_area_dbu2: 0,
            thickness_dbu: 0,
            antenna: None,
        });
        tech
    }

    fn toy_tech() -> TechDb {
        toy_tech_area(0)
    }

    /// Two io pins `a` (driver) / `b` on net 0 — the square_graph
    /// fixture's design side.
    fn toy_db() -> DesignDb {
        let mut db = DesignDb::new();
        db.pin_names.push(db.strings.intern("a"));
        db.pin_names.push(db.strings.intern("b"));
        db.pin_dirs.push(crate::interner::PinDir::Output);
        db.pin_dirs.push(crate::interner::PinDir::Input);
        db.pin_cells.push(None);
        db.pin_cells.push(None);
        db.pin_macro_pins.push(None);
        db.pin_macro_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_nets.push(Some(NetId(0)));
        db.pin_nets.push(Some(NetId(0)));
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_io_layer.push(None);
        db.pin_io_layer.push(None);
        db.pin_io_rects.push(vec![]);
        db.pin_io_rects.push(vec![]);
        db.pin_is_driver.push(true);
        db.pin_is_driver.push(false);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 2];
        db.net_pin_ids = vec![PinId(0), PinId(1)];
        db
    }

    fn toy_tracks() -> Vec<LayerTracks> {
        vec![LayerTracks {
            tracks_x: vec![0, 1000, 2000, 3000],
            tracks_y: vec![0, 1000, 2000, 3000],
        }]
    }

    fn toy_occ(tech: &TechDb) -> Occupancy {
        Occupancy::new(tech, &toy_tracks())
    }

    fn commit_wire(occ: &mut Occupancy, lo: i32, hi: i32, t: i32) {
        // Horizontal wire of net 7 on line t, span [lo,hi] — shape
        // [lo-70, t-70, hi+70, t+70] with w=140.
        let r = RectDbu::new(lo - 70, t - 70, hi + 70, t + 70);
        occ.rasterize(0, &r, Occupant::Net(7), None);
    }

    #[test]
    fn test_band_math() {
        let tech = toy_tech();
        let mut occ = toy_occ(&tech);
        commit_wire(&mut occ, 1000, 2000, 1000);
        // Committed shape [930,2070] on y=1000. w2=70, s=140.
        let mut hits = Vec::new();
        // Near: candidate span [2210,3000] → shape lo 2140, gap 70 < s → hit.
        occ.scan_wire(Axis::X, 0, 1, 2210, 3000, &mut hits);
        assert!(!hits.is_empty(), "edge distance 70 < s must conflict");
        // Abut-at-s: span [2280,3000] → shape lo 2210, gap == s → legal.
        hits.clear();
        occ.scan_wire(Axis::X, 0, 1, 2280, 3000, &mut hits);
        assert!(hits.is_empty(), "edge distance == s is legal (strict <)");
        // Far: different line entirely.
        hits.clear();
        occ.scan_wire(Axis::X, 0, 2, 1000, 2000, &mut hits);
        assert!(hits.is_empty());
    }

    #[test]
    fn test_perpendicular_crossing() {
        let tech = toy_tech();
        let mut occ = toy_occ(&tech);
        commit_wire(&mut occ, 1000, 2000, 1000);
        // The committed wire's shape [930,930,2070,1070] marks vertical
        // lines x ∈ (720, 3280) → x = 1000, 2000, 3000 with y-interval
        // [930,1070].
        let mut hits = Vec::new();
        // Vertical candidate through the footprint: x=2000, y [0,1500].
        occ.scan_wire(Axis::Y, 0, 2, 0, 1500, &mut hits);
        assert_eq!(hits.len(), 1, "crossing the footprint must hit");
        // Beside it: x=0 holds no mark.
        hits.clear();
        occ.scan_wire(Axis::Y, 0, 0, 0, 1500, &mut hits);
        assert!(hits.is_empty());
        // Boundary: y span [1210,2000] → shape lo 1140, gap to 1070 = 70 → hit.
        hits.clear();
        occ.scan_wire(Axis::Y, 0, 2, 1210, 2000, &mut hits);
        assert_eq!(hits.len(), 1);
        // Span [1280,2000] → shape lo 1210, gap 140 == s → free.
        hits.clear();
        occ.scan_wire(Axis::Y, 0, 2, 1280, 2000, &mut hits);
        assert!(hits.is_empty());
    }

    #[test]
    fn test_projection_fallback() {
        let tracks = toy_tracks();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 2,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 3,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 2,
                    iy: 3,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 3,
                    iy: 3,
                },
            ],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        // Escaped pin: rect covers x-tracks 2000..3000 but no y-track
        // (y range 3100..3400 holds no line) → nodes on the covered
        // x-lines at the adjacent y-line; the same x-lines two rows
        // away are out of the pin's neighborhood.
        let shapes = vec![(LayerId(0), RectDbu::new(1900, 3100, 3100, 3400))];
        let db = DesignDb::new();
        let tech = toy_tech();
        let mask = HullMask::new(&db, &tech);
        let cover = PinCover::new();
        let occ = Occupancy::new(&tech, &tracks);
        let got = project_attach(&g, &shapes, &tracks, &occ, &mask, &cover, 0);
        assert_eq!(got, vec![3, 4], "nodes adjacent to the pin on covered lines");
        // No covered track at all → Unattachable (empty set).
        let shapes = vec![(LayerId(0), RectDbu::new(150, 3100, 250, 3400))];
        assert!(project_attach(&g, &shapes, &tracks, &occ, &mask, &cover, 0).is_empty());
    }

    #[test]
    fn test_pq_tie_order() {
        let mut pq: BinaryHeap<Reverse<(u32, u32)>> = BinaryHeap::new();
        for (c, v) in [(1, 9), (1, 3), (0, 7), (1, 3), (2, 0)] {
            pq.push(Reverse((c, v)));
        }
        let order: Vec<u32> = std::iter::from_fn(|| pq.pop().map(|r| (r.0).1)).collect();
        assert_eq!(order, vec![7, 3, 3, 9, 0]);
    }

    fn square_graph() -> NetGraph {
        // 2×2 met1 grid; driver at (0,0), sink at (1,1).
        NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 0,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 0,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 1,
                },
            ],
            edges: vec![
                crate::drt::graph::RouteEdge {
                    a: 0,
                    b: 1,
                    axis: Axis::X,
                },
                crate::drt::graph::RouteEdge {
                    a: 2,
                    b: 3,
                    axis: Axis::X,
                },
                crate::drt::graph::RouteEdge {
                    a: 0,
                    b: 2,
                    axis: Axis::Y,
                },
                crate::drt::graph::RouteEdge {
                    a: 1,
                    b: 3,
                    axis: Axis::Y,
                },
            ],
            via_edges: vec![],
            pin_nodes: vec![(PinId(0), vec![0]), (PinId(1), vec![3])],
        }
    }

    #[test]
    fn test_tree_extension_simple_path() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let g = square_graph();
        let vias = ViaTable {
            candidates: Vec::<ViaCandidate>::new(),
            pairs: vec![ViaPair {
                lower: LayerId(0),
                upper: LayerId(1),
                cut: None,
                candidates: vec![],
                default: None,
            }],
            gaps: vec![],
            unmatched: vec![],
        };
        let mut db = DesignDb::new();
        db.pin_names.push(db.strings.intern("a"));
        db.pin_names.push(db.strings.intern("b"));
        db.pin_dirs
            .push(crate::interner::PinDir::Output);
        db.pin_dirs.push(crate::interner::PinDir::Input);
        db.pin_cells.push(None);
        db.pin_cells.push(None);
        db.pin_macro_pins.push(None);
        db.pin_macro_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_nets.push(Some(NetId(0)));
        db.pin_nets.push(Some(NetId(0)));
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_io_layer.push(None);
        db.pin_io_layer.push(None);
        db.pin_io_rects.push(vec![]);
        db.pin_io_rects.push(vec![]);
        db.pin_is_driver.push(true);
        db.pin_is_driver.push(false);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 2];
        db.net_pin_ids = vec![PinId(0), PinId(1)];

        let occ = Occupancy::new(&tech, &tracks);
        let cfg = MazeConfig::default();
        let mask = HullMask::new(&db, &tech);
        let topo = NetTopo::new(&db, &tech, &tracks, &g, &vias, &occ, &mask);
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        let outcome = route_one_net(
            &db, &tech, &tracks, &g, &topo, &adj, &vias, &occ, &mask, 0, false, cfg.occ,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut AttachAttemptCensus::new(),
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        let NetOutcome::Routed(route, _, _) = outcome else {
            panic!("square must route");
        };
        // Deterministic tie: node 1 reached before node 2, so the path
        // is (0,0)→(1,0)→(1,1) — horizontal then vertical.
        assert_eq!(
            route.wires,
            vec![
                WireSeg {
                    layer: LayerId(0),
                    x1: 0,
                    y1: 0,
                    x2: 1000,
                    y2: 0
                },
                WireSeg {
                    layer: LayerId(0),
                    x1: 1000,
                    y1: 0,
                    x2: 1000,
                    y2: 1000
                },
            ]
        );
        assert_eq!(route.connected, vec![PinId(0), PinId(1)]);
    }

    /// Nodes `(0,0)..(3,0)` on the single toy layer — the patch
    /// fixtures' line graph (x-track grid 0/1000/2000/3000).
    fn line_graph() -> NetGraph {
        NetGraph {
            net: NetId(0),
            nodes: (0..4)
                .map(|ix| RouteNode {
                    layer: LayerId(0),
                    ix,
                    iy: 0,
                })
                .collect(),
            edges: vec![
                crate::drt::graph::RouteEdge {
                    a: 0,
                    b: 1,
                    axis: Axis::X,
                },
                crate::drt::graph::RouteEdge {
                    a: 1,
                    b: 2,
                    axis: Axis::X,
                },
                crate::drt::graph::RouteEdge {
                    a: 2,
                    b: 3,
                    axis: Axis::X,
                },
            ],
            via_edges: vec![],
            pin_nodes: vec![],
        }
    }

    fn one_wire_route(x1: i32, x2: i32) -> NetRoute {
        NetRoute {
            net: NetId(0),
            wires: vec![WireSeg {
                layer: LayerId(0),
                x1,
                y1: 0,
                x2,
                y2: 0,
            }],
            vias: vec![],
            connected: vec![],
            projected: vec![],
            fills: vec![],
        }
    }

    /// The component area `patch_net_min_area` would measure on
    /// `route`'s layer 0 — the fixtures' non-vacuity probe (§7.7).
    fn component_area(
        db: &DesignDb,
        tech: &TechDb,
        g: &NetGraph,
        vias: &ViaTable,
        route: &NetRoute,
    ) -> i64 {
        let ls =
            LayerShapes::from_rects(net_layer_shapes(db, tech, g, vias, route, 0, 70));
        union::union_area(&ls.rects.iter().map(|s| s.rect).collect::<Vec<_>>())
    }

    /// Sub-bound stub (wire `[0,1000] @ y=0`, area 159,600 < bound
    /// 250,000): the +x walk from node (0,0) accumulates to (2,0) and
    /// commits one `WireSeg` `(0,0)–(2000,0)` → union 299,600 ≥ bound.
    #[test]
    fn test_min_area_patch_fills() {
        let tech = toy_tech_area(250_000);
        let tracks = toy_tracks();
        let g = line_graph();
        let vias = ViaTable::default();
        let db = DesignDb::new();
        let mut route = one_wire_route(0, 1000);
        assert_eq!(component_area(&db, &tech, &g, &vias, &route), 159_600);
        let mut occ = toy_occ(&tech);
        occ.rasterize(0, &RectDbu::new(-70, -70, 1070, 70), Occupant::Net(0), None);
        let mut residuals = Vec::new();
        let patches = patch_net_min_area(
            &db,
            &tech,
            &tracks,
            &g,
            &vias,
            &mut occ,
            &mut route,
            &mut residuals,
        );
        assert_eq!(patches, 1);
        assert!(residuals.is_empty(), "{residuals:?}");
        assert_eq!(
            route.wires,
            vec![
                WireSeg {
                    layer: LayerId(0),
                    x1: 0,
                    y1: 0,
                    x2: 1000,
                    y2: 0
                },
                WireSeg {
                    layer: LayerId(0),
                    x1: 0,
                    y1: 0,
                    x2: 2000,
                    y2: 0
                },
            ]
        );
        // The patch metal is committed: own-net hits on the extension.
        let mut hits = Vec::new();
        occ.scan_wire(Axis::X, 0, 0, 1500, 1800, &mut hits);
        assert!(!hits.is_empty());
        assert!(
            hits.iter()
                .all(|h| matches!(h.iv.who, Occupant::Net(0)))
        );
    }

    /// A member pin's io-port rect merges into the component like the
    /// checker's plane merge: bound 230,000 sits under `wire + pin`
    /// (233,800) but over wire alone (159,600) — the patch fires only
    /// when the bound clears the pin-inclusive area.
    #[test]
    fn test_min_area_patch_pin_merges() {
        let tracks = toy_tracks();
        let mut g = line_graph();
        g.pin_nodes = vec![(PinId(0), vec![0])];
        let vias = ViaTable::default();
        let mut db = DesignDb::new();
        db.pin_names.push(db.strings.intern("p0"));
        db.pin_dirs.push(crate::interner::PinDir::Input);
        db.pin_cells.push(None);
        db.pin_macro_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_nets.push(Some(NetId(0)));
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_io_layer.push(None);
        db.pin_io_rects
            .push(vec![(LayerId(0), RectDbu::new(1070, -70, 1600, 70))]);
        db.pin_is_driver.push(true);
        let route = one_wire_route(0, 1000);
        // wire [-70,1070] + pin [1070,1600] → [-70,1600]×140 = 233,800.
        assert_eq!(component_area(&db, &toy_tech(), &g, &vias, &route), 233_800);

        let run = |area_dbu2: i64, route: &mut NetRoute| {
            let tech = toy_tech_area(area_dbu2);
            let mut occ = toy_occ(&tech);
            occ.rasterize(0, &RectDbu::new(-70, -70, 1070, 70), Occupant::Net(0), None);
            let mut residuals = Vec::new();
            let n = patch_net_min_area(
                &db,
                &tech,
                &tracks,
                &g,
                &vias,
                &mut occ,
                route,
                &mut residuals,
            );
            (n, residuals)
        };

        // Under pin-inclusive area → already at bound, patch is a
        // no-op (without the pin it would have patched).
        let mut route = route.clone();
        let (patches, residuals) = run(230_000, &mut route);
        assert_eq!((patches, residuals.len()), (0, 0));
        assert_eq!(route.wires.len(), 1);
        // Just over → the same two-step extension commits.
        let mut route = one_wire_route(0, 1000);
        let (patches, residuals) = run(240_000, &mut route);
        assert_eq!(patches, 1);
        assert!(residuals.is_empty(), "{residuals:?}");
        assert!(route.wires.contains(&WireSeg {
            layer: LayerId(0),
            x1: 0,
            y1: 0,
            x2: 2000,
            y2: 0
        }));
    }

    /// Occupancy-strict (decision 8): foreign `Net` marks on the +x
    /// span and an `Obs(u32::MAX)` mark covering −x reject every
    /// candidate walk → exactly one named residual, wires untouched.
    #[test]
    fn test_min_area_patch_occupancy_blocked() {
        let tech = toy_tech_area(250_000);
        let tracks = toy_tracks();
        let g = line_graph();
        let vias = ViaTable::default();
        let db = DesignDb::new();
        let mut route = one_wire_route(1000, 2000);
        assert_eq!(component_area(&db, &tech, &g, &vias, &route), 159_600);
        let mut occ = toy_occ(&tech);
        occ.rasterize(0, &RectDbu::new(930, -70, 2070, 70), Occupant::Net(0), None);
        // Foreign metal inside the [2000,3000] step's band; an Obs
        // mark inside every −x step's band.
        occ.rasterize(
            0,
            &RectDbu::new(2280, -70, 3000, 70),
            Occupant::Net(42),
            None,
        );
        occ.rasterize(
            0,
            &RectDbu::new(-500, -70, -100, 70),
            Occupant::Obs(u32::MAX),
            None,
        );
        let mut residuals = Vec::new();
        let patches = patch_net_min_area(
            &db,
            &tech,
            &tracks,
            &g,
            &vias,
            &mut occ,
            &mut route,
            &mut residuals,
        );
        assert_eq!(patches, 0);
        assert_eq!(route.wires.len(), 1, "blocked patch must not emit");
        assert_eq!(
            residuals,
            vec![AreaResidual {
                net: NetId(0),
                layer: LayerId(0),
                region: RectDbu::new(930, -70, 2070, 70),
                area_dbu2: 159_600,
                bound_dbu2: 250_000,
            }]
        );
    }

    /// The patch never leaves the guide region (decision 9): the wire
    /// ends at the last covered node on its line — no in-region step
    /// exists → named residual, wires unchanged.
    #[test]
    fn test_min_area_patch_region_bound() {
        let tech = toy_tech_area(250_000);
        let tracks = toy_tracks();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 0,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 0,
                },
            ],
            edges: vec![crate::drt::graph::RouteEdge {
                a: 0,
                b: 1,
                axis: Axis::X,
            }],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let vias = ViaTable::default();
        let db = DesignDb::new();
        let mut route = one_wire_route(0, 1000);
        assert_eq!(component_area(&db, &tech, &g, &vias, &route), 159_600);
        let mut occ = toy_occ(&tech);
        let mut residuals = Vec::new();
        let patches = patch_net_min_area(
            &db,
            &tech,
            &tracks,
            &g,
            &vias,
            &mut occ,
            &mut route,
            &mut residuals,
        );
        assert_eq!(patches, 0);
        assert_eq!(route.wires.len(), 1);
        assert_eq!(residuals.len(), 1);
        assert_eq!(residuals[0].region, RectDbu::new(-70, -70, 1070, 70));
    }

    /// The post-loop hook, not just the function: `route_prepared` on
    /// the square fixture with a bound the routed L (union 299,600)
    /// cannot meet alone → one patch closes the square's top edge.
    /// `route_nets` itself rebuilds graphs from guides, so the test
    /// enters at the prepared seam with the synthetic square.
    #[test]
    fn test_min_area_patch_in_route_nets() {
        let tech = toy_tech_area(400_000);
        let tracks = toy_tracks();
        let db = toy_db();
        let g = square_graph();
        let join = GuideJoin {
            nets: vec![(NetId(0), Vec::new())],
            ..Default::default()
        };
        let vias = ViaTable {
            candidates: Vec::<ViaCandidate>::new(),
            pairs: vec![ViaPair {
                lower: LayerId(0),
                upper: LayerId(1),
                cut: None,
                candidates: vec![],
                default: None,
            }],
            gaps: vec![],
            unmatched: vec![],
        };
        let mask = HullMask::new(&db, &tech);
        let occ = Occupancy::new(&tech, &tracks);
        let topos = vec![NetTopo::new(&db, &tech, &tracks, &g, &vias, &occ, &mask)];
        let (route_db, _attach) = route_prepared(
            &db,
            &tech,
            &tracks,
            &join,
            &topos,
            occ,
            &mask,
            &|_, _| square_graph(),
            &vias,
            &MazeConfig::default(),
            None,
            std::time::Instant::now(),
        );
        assert_eq!(route_db.area_patches, 1, "{:?}", route_db.area_residuals);
        assert!(route_db.area_residuals.is_empty());
        let route = &route_db.nets[0];
        assert!(route.wires.contains(&WireSeg {
            layer: LayerId(0),
            x1: 0,
            y1: 1000,
            x2: 1000,
            y2: 1000
        }));
    }

    /// `residuals.md` §1 — identical fills collapse: a wire piece and
    /// a via plate sharing their facing edge with a third piece each
    /// admit the same gap rect (`(A,B)` and `(A,C)` pairs), so
    /// `fills` dedups to one committed `RECT`, not two.
    #[test]
    fn test_closure_fill_dedup() {
        let tech = toy_tech();
        let db = DesignDb::new();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let occ = toy_occ(&tech);
        let mask = HullMask::new(&db, &tech);
        let cover = PinCover::new();
        let vias = ViaTable {
            candidates: vec![ViaCandidate {
                name: SymbolId(0),
                lower: LayerId(0),
                upper: LayerId(1),
                cut: SymbolId(0),
                cut_count: 1,
                geom: crate::design_db::ViaGeom::Lef(0),
                rects: vec![(DrcLayer::Routing(LayerId(0)), RectDbu::new(0, -70, 100, 70))],
                area_dbu2: 0,
            }],
            pairs: vec![ViaPair {
                lower: LayerId(0),
                upper: LayerId(1),
                cut: Some(SymbolId(0)),
                candidates: vec![0],
                default: Some(0),
            }],
            gaps: vec![],
            unmatched: vec![],
        };
        // Pieces: A [0,930,500,1070], B [600,930,1100,1070] on the
        // t=1000 line; the via at (600,1000) plates
        // C [600,930,700,1070] — C faces A across the identical
        // [500,600]×[930,1070] gap B does (gap 100 < s=140).
        let mut hlines: PaintLines =
            BTreeMap::new();
        hlines.insert(
            (0, 1000),
            vec![(0, 500, PaintSrc::Tree), (600, 1100, PaintSrc::Tree)],
        );
        let vlines = BTreeMap::new();
        let mut vplaced = BTreeMap::new();
        vplaced.insert((0u8, 600, 1000), PaintSrc::Tree);
        let mut phases = RoutePhases::default();
        let t = std::time::Instant::now();
        let res = close_self_spacing(
            &db,
            &tech,
            &g,
            &occ,
            &mask,
            &cover,
            &vias,
            &hlines,
            &vlines,
            &vplaced,
            &mut phases,
        );
        let wall = t.elapsed();
        let ClosureResult::Done { fills, .. } = res else {
            panic!("no droppable prong exists — must be Done");
        };
        assert_eq!(
            fills,
            vec![(LayerId(0), RectDbu::new(499, 930, 601, 1070))],
        );
        // `drt-closure-cost` counter sanity: every `'fix` session
        // ends on one empty rescan, so rounds = fills + `'fp` rounds
        // (`cl_fills` counts pre-dedup `try_fill` successes — the A–C
        // and A–B pairs admit the same gap rect twice);
        // the timed sub-blocks can never exceed the call's wall.
        assert!(phases.cl_fills >= 1);
        assert_eq!(phases.cl_fix_rounds, phases.cl_fills + phases.cl_fp_rounds);
        assert!(phases.cl_pair_evals > 0);
        assert!(phases.cl_void_calls >= 1);
        assert!(
            phases.cl_build_ns + phases.cl_fill_ns + phases.cl_void_ns <= wall,
            "{:?} > {wall:?}",
            phases.cl_build_ns + phases.cl_fill_ns + phases.cl_void_ns
        );
    }

    /// Pre-`perf-drt-closure-pairs` `LayerPieces`: every piece pair
    /// enumerated into `cand`. The rect-min frontier must reproduce
    /// this implementation's *adjudication* stream — the pops that
    /// pass `seen.insert` — exactly, while skipping the duplicate-rect
    /// pairs that could only ever `seen`-skip.
    struct OldPieces {
        map: BTreeMap<PieceKey, (RectDbu, BTreeSet<PaintSrc>)>,
        cand: BTreeSet<(PieceKey, PieceKey)>,
        seen: BTreeSet<(RectDbu, RectDbu)>,
        next: u64,
        s: i32,
    }

    impl OldPieces {
        fn new(ps: Vec<(RectDbu, BTreeSet<PaintSrc>)>, s: i32, phases: &mut RoutePhases) -> Self {
            let mut lp = Self {
                map: BTreeMap::new(),
                cand: BTreeSet::new(),
                seen: BTreeSet::new(),
                next: 0,
                s,
            };
            let mut items: Vec<(PieceKey, RectDbu)> = Vec::with_capacity(ps.len());
            for (r, srcs) in ps {
                let k = (r.xl, r.yl, r.xh, r.yh, lp.next);
                lp.next += 1;
                items.push((k, r));
                lp.map.insert(k, (r, srcs));
            }
            items.sort_by_key(|&(k, _)| k);
            for a in 0..items.len() {
                for b in a + 1..items.len() {
                    let (ka, ra) = items[a];
                    let (kb, rb) = items[b];
                    if rb.xl >= ra.xh + s {
                        break;
                    }
                    phases.cl_pair_tests += 1;
                    if notch_axis(&ra, &rb, s).is_some() {
                        phases.cl_notch_pairs += 1;
                        lp.cand.insert((ka, kb));
                    }
                }
            }
            lp
        }

        fn add(&mut self, r: RectDbu, srcs: BTreeSet<PaintSrc>, phases: &mut RoutePhases) {
            phases.cl_add_calls += 1;
            let k = (r.xl, r.yl, r.xh, r.yh, self.next);
            self.next += 1;
            self.map.insert(k, (r, srcs));
            for (&rk, &(rr, _)) in &self.map {
                if rk == k {
                    continue;
                }
                phases.cl_pair_tests += 1;
                if notch_axis(&r, &rr, self.s).is_some() {
                    phases.cl_notch_pairs += 1;
                    if self.seen.contains(&(r.min(rr), r.max(rr))) {
                        continue;
                    }
                    self.cand
                        .insert(if k < rk { (k, rk) } else { (rk, k) });
                }
            }
        }
    }

    /// The pop-loop surface both piece-set implementations expose —
    /// `LayerPieces` forwards its fields, `OldPieces` its own.
    trait PieceSet {
        fn pop_cand(&mut self) -> Option<(PieceKey, PieceKey)>;
        fn piece_rect(&self, k: PieceKey) -> RectDbu;
        fn mark_seen(&mut self, key: (RectDbu, RectDbu)) -> bool;
        fn add_piece(&mut self, r: RectDbu, srcs: BTreeSet<PaintSrc>, phases: &mut RoutePhases);
    }

    impl PieceSet for LayerPieces {
        fn pop_cand(&mut self) -> Option<(PieceKey, PieceKey)> {
            self.cand.pop_first()
        }
        fn piece_rect(&self, k: PieceKey) -> RectDbu {
            self.map[&k].0
        }
        fn mark_seen(&mut self, key: (RectDbu, RectDbu)) -> bool {
            self.seen.insert(key)
        }
        fn add_piece(&mut self, r: RectDbu, srcs: BTreeSet<PaintSrc>, phases: &mut RoutePhases) {
            self.add(r, srcs, phases);
        }
    }

    impl PieceSet for OldPieces {
        fn pop_cand(&mut self) -> Option<(PieceKey, PieceKey)> {
            self.cand.pop_first()
        }
        fn piece_rect(&self, k: PieceKey) -> RectDbu {
            self.map[&k].0
        }
        fn mark_seen(&mut self, key: (RectDbu, RectDbu)) -> bool {
            self.seen.insert(key)
        }
        fn add_piece(&mut self, r: RectDbu, srcs: BTreeSet<PaintSrc>, phases: &mut RoutePhases) {
            self.add(r, srcs, phases);
        }
    }

    /// Drives the production pop-loop skeleton — pop, `notch_axis`
    /// recheck, `seen` adjudication mark, deterministic fill
    /// (`notch_gap` of the pair), `add` — and returns the adjudicated
    /// rect-keys plus committed fills: the stream `close_self_spacing`
    /// turns into DEF output.
    fn adjudicate<P: PieceSet>(p: &mut P, s: i32, phases: &mut RoutePhases) -> (Vec<(RectDbu, RectDbu)>, Vec<RectDbu>) {
        let mut keys = Vec::new();
        let mut fills = Vec::new();
        let mut pops = 0u64;
        while let Some((ka, kb)) = p.pop_cand() {
            pops += 1;
            assert!(pops < 100_000, "scripted fixpoint did not converge");
            phases.cl_pair_evals += 1;
            let (pr, qr) = (p.piece_rect(ka), p.piece_rect(kb));
            let Some(axis) = notch_axis(&pr, &qr, s) else {
                continue;
            };
            let key = (pr.min(qr), pr.max(qr));
            if !p.mark_seen(key) {
                phases.cl_seen_skips += 1;
                continue;
            }
            phases.cl_try_fills += 1;
            phases.cl_fills += 1;
            keys.push(key);
            let f = notch_gap(&pr, &qr, axis);
            fills.push(f);
            p.add_piece(f, BTreeSet::from([PaintSrc::Tree]), phases);
        }
        (keys, fills)
    }

    /// `perf-drt-closure-pairs` — the rect-min frontier must reproduce
    /// the all-pairs frontier's adjudication stream exactly while
    /// removing the duplicate-rect pops. The fixture carries duplicate
    /// rects (same `RectDbu`, distinct `next`), X- and Y-axis notches,
    /// an isolated piece, and mid-stream `add`s of both fresh and
    /// duplicate rects.
    #[test]
    fn test_layerpieces_rectmin_adjudication_identity() {
        let s = 100i32;
        let tree = || BTreeSet::from([PaintSrc::Tree]);
        let rect_a = RectDbu::new(0, 0, 100, 100);
        let rect_b = RectDbu::new(190, 0, 290, 100);
        let rect_c = RectDbu::new(0, 190, 100, 290);
        let ps = vec![
            (rect_a, tree()),
            (rect_a, tree()), // duplicate rect — non-min piece
            (rect_b, tree()),
            (rect_c, tree()),
            (RectDbu::new(500, 500, 600, 600), tree()), // isolated
        ];
        let mut ph_new = RoutePhases::default();
        let mut lp = LayerPieces::new(ps.clone(), s, &mut ph_new);
        // `new` keeps one candidate per distinct rect pair: (A,B) X-notch
        // and (A,C) Y-notch; the duplicate A contributes nothing.
        assert_eq!(lp.cand.len(), 2, "{:?}", lp.cand);
        assert_eq!(ph_new.cl_pair_tests, 3);
        assert_eq!(ph_new.cl_notch_pairs, 2);

        let mut ph_old = RoutePhases::default();
        let mut old = OldPieces::new(ps, s, &mut ph_old);
        assert_eq!(old.cand.len(), 4, "{:?}", old.cand);
        assert_eq!(ph_old.cl_pair_tests, 6);
        assert_eq!(ph_old.cl_notch_pairs, 4);

        // Mid-stream adds before the drain: a duplicate rect (non-min,
        // must not enumerate), a fresh rect notching B, another
        // duplicate, and an isolated fresh rect.
        let adds = [
            rect_a,
            RectDbu::new(300, 0, 400, 100),
            rect_b,
            RectDbu::new(1000, 0, 1100, 100),
        ];
        for r in adds {
            lp.add(r, tree(), &mut ph_new);
            old.add(r, tree(), &mut ph_old);
        }

        let (keys_new, fills_new) = adjudicate(&mut lp, s, &mut ph_new);
        let (keys_old, fills_old) = adjudicate(&mut old, s, &mut ph_old);
        assert_eq!(keys_new, keys_old, "adjudicated seen-key stream diverged");
        assert_eq!(fills_new, fills_old, "committed fill stream diverged");
        assert!(
            ph_new.cl_pair_evals < ph_old.cl_pair_evals,
            "dedup did not engage: {} vs {}",
            ph_new.cl_pair_evals,
            ph_old.cl_pair_evals
        );
        assert_eq!(ph_new.cl_seen_skips, 0, "rect-min cand keys are unique");
        assert!(ph_old.cl_seen_skips > 0, "fixture must exercise seen-skips");
        assert!(ph_new.cl_pair_tests <= ph_old.cl_pair_tests);
        assert!(ph_new.cl_try_fills == ph_new.cl_pair_evals);
    }

    /// `self-spacing.md`'s Reject arm: an unfillable notch on a prong
    /// carrying droppable attach paint rejects that element (smallest
    /// `Ord` first — `ProjStub` before `Access`) so the pin retries
    /// its next candidate, instead of naming a residual.
    #[test]
    fn test_closure_reject_droppable() {
        let tech = toy_tech();
        let db = DesignDb::new();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let mut occ = toy_occ(&tech);
        // Foreign committed metal walls the [500,600]×[930,1070] gap —
        // every `try_fill` slab loses it to `fill_blocked`.
        occ.rasterize(
            0,
            &RectDbu::new(500, 930, 600, 1070),
            Occupant::Net(9),
            None,
        );
        let mask = HullMask::new(&db, &tech);
        let cover = PinCover::new();
        let vias = ViaTable::default();
        let mut hlines: PaintLines = BTreeMap::new();
        hlines.insert(
            (0, 1000),
            vec![
                (0, 500, PaintSrc::ProjStub(0)),
                (600, 1100, PaintSrc::Access(1)),
            ],
        );
        let res = close_self_spacing(
            &db,
            &tech,
            &g,
            &occ,
            &mask,
            &cover,
            &vias,
            &hlines,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &mut RoutePhases::default(),
        );
        let ClosureResult::Reject { pin, src } = res else {
            panic!("a droppable prong on a blocked notch must Reject: {res:?}");
        };
        assert_eq!(
            (pin, src),
            (0, PaintSrc::ProjStub(0)),
            "the smaller blast radius goes back first"
        );
    }

    /// The undroppable arm: `Tree`/`PinShape` prongs over a walled
    /// gap cannot reject — the site lands named in
    /// `residuals.notches`, the census a Magic `*.2` finding maps
    /// back to (`self-spacing.md`, `residuals.md` §5).
    #[test]
    fn test_closure_notch_residual() {
        let tech = toy_tech();
        let db = DesignDb::new();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let mut occ = toy_occ(&tech);
        occ.rasterize(
            0,
            &RectDbu::new(500, 930, 600, 1070),
            Occupant::Net(9),
            None,
        );
        let mask = HullMask::new(&db, &tech);
        let cover = PinCover::new();
        let vias = ViaTable::default();
        let mut hlines: PaintLines =
            BTreeMap::new();
        hlines.insert(
            (0, 1000),
            vec![(0, 500, PaintSrc::Tree), (600, 1100, PaintSrc::PinShape(0))],
        );
        let res = close_self_spacing(
            &db,
            &tech,
            &g,
            &occ,
            &mask,
            &cover,
            &vias,
            &hlines,
            &BTreeMap::new(),
            &BTreeMap::new(),
            &mut RoutePhases::default(),
        );
        let ClosureResult::Done { fills, residuals } = res else {
            panic!("no droppable prong exists — must be Done");
        };
        assert!(fills.is_empty(), "a walled gap must not fill: {fills:?}");
        assert_eq!(
            residuals.notches,
            vec![NotchResidual {
                net: NetId(0),
                layer: LayerId(0),
                a: RectDbu::new(0, 930, 500, 1070),
                b: RectDbu::new(600, 930, 1100, 1070),
            }]
        );
    }

    /// `residuals.md` §2 — the same-net guard admits a merge-through:
    /// the reaching span at hi=2 would stop 60 < s=140 short of the
    /// second own component, so the walk must continue to the hi=3
    /// span that merges it instead of painting the notch.
    #[test]
    fn test_min_area_patch_same_net_guard() {
        let tech = toy_tech_area(250_000);
        let tracks = toy_tracks();
        let g = line_graph();
        let vias = ViaTable::default();
        let db = DesignDb::new();
        let mut route = one_wire_route(0, 1000);
        // Second own component at gap 60 past the hi=2 reach — an
        // unguarded walk commits (0,0)–(2000,0) and leaves a notch.
        route.fills = vec![(LayerId(0), RectDbu::new(2130, -70, 2470, 70))];
        let mut occ = toy_occ(&tech);
        occ.rasterize(0, &RectDbu::new(-70, -70, 1070, 70), Occupant::Net(0), None);
        let mut residuals = Vec::new();
        let patches = patch_net_min_area(
            &db,
            &tech,
            &tracks,
            &g,
            &vias,
            &mut occ,
            &mut route,
            &mut residuals,
        );
        assert_eq!(patches, 1, "{residuals:?}");
        assert!(residuals.is_empty(), "{residuals:?}");
        assert!(
            route.wires.contains(&WireSeg {
                layer: LayerId(0),
                x1: 0,
                y1: 0,
                x2: 3000,
                y2: 0
            }),
            "the commit must merge the facing component, not notch it: {:?}",
            route.wires
        );
    }

    /// The guard's residual arm: flanking own components sit `< s`
    /// off every legal stop, so no span commits — the wire component
    /// lands named in `residuals` rather than painting a notch.
    #[test]
    fn test_min_area_patch_same_net_residual() {
        let tech = toy_tech_area(250_000);
        let tracks = toy_tracks();
        let g = line_graph();
        let vias = ViaTable::default();
        let db = DesignDb::new();
        let mut route = one_wire_route(0, 1000);
        route.fills = vec![
            (LayerId(0), RectDbu::new(2130, -70, 2470, 70)),
            (LayerId(0), RectDbu::new(3130, -70, 3570, 70)),
        ];
        let mut occ = toy_occ(&tech);
        occ.rasterize(0, &RectDbu::new(-70, -70, 1070, 70), Occupant::Net(0), None);
        let mut residuals = Vec::new();
        let patches = patch_net_min_area(
            &db,
            &tech,
            &tracks,
            &g,
            &vias,
            &mut occ,
            &mut route,
            &mut residuals,
        );
        assert_eq!(patches, 0);
        assert_eq!(route.wires.len(), 1, "rejected patch must not emit");
        assert!(
            residuals.contains(&AreaResidual {
                net: NetId(0),
                layer: LayerId(0),
                region: RectDbu::new(-70, -70, 1070, 70),
                area_dbu2: 159_600,
                bound_dbu2: 250_000,
            }),
            "{residuals:?}"
        );
    }

    /// `residuals.md` §3 — void closure: a committed donut's
    /// under-bound enclosed void is decomposed and committed as
    /// same-net fills; a foreign instance hull over the void makes it
    /// unfillable → a named `hole_residuals` entry, not silent paint.
    #[test]
    fn test_close_voids_fill_and_residual() {
        // Wall pieces ± w2 = 70: void (140,140)-(860,860) =
        // 518,400 < bound 600,000.
        let donut = || {
            let mut hlines: PaintLines =
                BTreeMap::new();
            hlines.insert((0, 70), vec![(0, 1000, PaintSrc::Tree)]);
            hlines.insert((0, 930), vec![(0, 1000, PaintSrc::Tree)]);
            let mut vlines: PaintLines =
                BTreeMap::new();
            vlines.insert((0, 70), vec![(0, 1000, PaintSrc::Tree)]);
            vlines.insert((0, 930), vec![(0, 1000, PaintSrc::Tree)]);
            (hlines, vlines)
        };
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };

        // Filled arm: no hulls, no marks — the void's decomposition
        // commits in full.
        let tech = {
            let mut tech = TechDb::new();
            let name = tech.strings.intern("met1");
            tech.routing_layers.push(RoutingLayer {
                name,
                dir: LayerDir::Horizontal,
                pitch_dbu: 340,
                width_dbu: 140,
                offset_dbu: 0,
                pitch_x_dbu: 340,
                pitch_y_dbu: 340,
                offset_x_dbu: 0,
                offset_y_dbu: 0,
                tracks_x: vec![],
                tracks_y: vec![],
                res_per_sq: 0.0,
                cap_per_sq_um: 0.0,
                edge_cap_per_um: 0.0,
                spacing_dbu: 140,
                spacing_table: vec![],
                area_dbu2: 0,
                min_enclosed_area_dbu2: 600_000,
                thickness_dbu: 0,
                antenna: None,
            });
            tech
        };
        let db = DesignDb::new();
        let occ = toy_occ(&tech);
        let mask = HullMask::new(&db, &tech);
        let cover = PinCover::new();
        let vias = ViaTable::default();
        let (hlines, vlines) = donut();
        let res = close_self_spacing(
            &db,
            &tech,
            &g,
            &occ,
            &mask,
            &cover,
            &vias,
            &hlines,
            &vlines,
            &BTreeMap::new(),
            &mut RoutePhases::default(),
        );
        let ClosureResult::Done { fills, residuals } = res else {
            panic!("no droppable prong exists — must be Done");
        };
        assert!(residuals.holes.is_empty(), "{:?}", residuals.holes);
        assert_eq!(
            union::union_area(
                &fills.iter().map(|(_, r)| *r).collect::<Vec<_>>()
            ),
            518_400,
            "the void's decomposition must commit completely: {fills:?}"
        );

        // Residual arm: a foreign cell hull covers the void — every
        // covering rect fails `fill_admitted`'s mask clause.
        let mut db2 = DesignDb::new();
        db2.cell_names.push(db2.strings.intern("c0"));
        db2.cell_macros.push(crate::interner::MacroId(0));
        db2.cell_lib_ids.push(None);
        db2.cell_status.push(PlacementStatus::Placed);
        db2.cell_x_dbu.push(0);
        db2.cell_y_dbu.push(0);
        db2.cell_orient.push(crate::design_db::Orient::N);
        db2.cell_pin_offsets = vec![0, 0];
        let mut tech2 = tech.clone();
        tech2.macros.push(crate::tech_db::MacroDef {
            name: tech2.strings.intern("BIG"),
            class: crate::tech_db::MacroClass::Block,
            width_dbu: 5000,
            height_dbu: 5000,
            pin_offset: 0,
            pin_count: 0,
            obs_rects: vec![],
            obs_rects_raw: vec![],
            pin_obs_rects: vec![],
        });
        let mask2 = HullMask::new(&db2, &tech2);
        let (hlines, vlines) = donut();
        let res = close_self_spacing(
            &db2,
            &tech2,
            &g,
            &occ,
            &mask2,
            &cover,
            &vias,
            &hlines,
            &vlines,
            &BTreeMap::new(),
            &mut RoutePhases::default(),
        );
        let ClosureResult::Done { fills, residuals } = res else {
            panic!("no droppable prong exists — must be Done");
        };
        assert!(fills.is_empty(), "hull-covered void must not fill");
        assert_eq!(
            residuals.holes,
            vec![HoleResidual {
                net: NetId(0),
                layer: LayerId(0),
                region: RectDbu::new(140, 140, 860, 860),
                area_dbu2: 518_400,
                bound_dbu2: 600_000,
            }]
        );
    }

    // --- Attach/closure probes (`drt-attach-probes`) --------------------

    /// `stub_probe` resolves the same single-axis leg `scan_stub`
    /// scans: node→point on one shared coordinate emits `Stub` with
    /// the exact `(axis, l, ti, c, d, paint)`; a node sitting on the
    /// point emits nothing.
    #[test]
    fn test_stub_probe() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = toy_occ(&tech);
        // node0 = (ix 1, iy 1) → (1000, 1000); node1 = (2, 2) → (2000, 2000)
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 2,
                    iy: 2,
                },
            ],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let mut out = Vec::new();
        // Vertical leg: shared x, y differs → Axis::Y on the x-track.
        stub_probe(&g, &tracks, &occ, 0, 1000, 2000, &mut out);
        assert_eq!(
            out,
            vec![EdgeProbe::Stub {
                axis: Axis::Y,
                l: 0,
                ti: 1,
                c: 1000,
                d: 2000,
                paint: RectDbu::new(930, 1000, 1070, 2000),
            }]
        );
        // Horizontal leg on node1 → (1000, 2000): shared y.
        out.clear();
        stub_probe(&g, &tracks, &occ, 1, 1000, 2000, &mut out);
        assert_eq!(
            out,
            vec![EdgeProbe::Stub {
                axis: Axis::X,
                l: 0,
                ti: 2,
                c: 1000,
                d: 2000,
                paint: RectDbu::new(1000, 1930, 2000, 2070),
            }]
        );
        // Node on the point → no leg at all.
        out.clear();
        stub_probe(&g, &tracks, &occ, 0, 1000, 1000, &mut out);
        assert!(out.is_empty());
    }

    /// `attach_probes` maps a surviving `Proj` element to the stub leg
    /// `try_pin_paint` hard-checked — the clamp point of the node
    /// position onto the shape rect — including the
    /// node-inside-rect → zero-probe case; `Strict`/`None` emit
    /// nothing.
    #[test]
    fn test_attach_probes_proj() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = toy_occ(&tech);
        // node0 = (1000, 2000).
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![RouteNode {
                layer: LayerId(0),
                ix: 1,
                iy: 2,
            }],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![(PinId(0), vec![]), (PinId(0), vec![]), (PinId(0), vec![])],
        };
        let mut db = DesignDb::new();
        db.pin_names.push(db.strings.intern("p"));
        db.pin_dirs.push(crate::interner::PinDir::Input);
        db.pin_cells.push(None);
        db.pin_macro_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_nets.push(Some(NetId(0)));
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_io_layer.push(None);
        // si=0 clamps y to 1500 (stub leg); si=1 contains the node
        // position (zero-length → no probe).
        db.pin_io_rects.push(vec![
            (LayerId(0), RectDbu::new(900, 500, 1100, 1500)),
            (LayerId(0), RectDbu::new(900, 1900, 1100, 2100)),
        ]);
        db.pin_is_driver.push(false);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 1];
        db.net_pin_ids = vec![PinId(0)];
        let topo = NetTopo {
            attach: vec![],
            projected: vec![],
            attachable: vec![],
            access: vec![],
            cover: PinCover::new(),
        };
        let elem = vec![
            Some(AttachElem::Proj(0, 0)),
            Some(AttachElem::Proj(1, 0)),
            Some(AttachElem::Strict),
            None,
        ];
        let mut out = Vec::new();
        attach_probes(
            &db, &tech, &g, &topo, &tracks, &occ, &elem, &[], &mut out,
        );
        assert_eq!(
            out,
            vec![EdgeProbe::Stub {
                axis: Axis::Y,
                l: 0,
                ti: 1,
                c: 1500,
                d: 2000,
                paint: RectDbu::new(930, 1500, 1070, 2000),
            }],
            "only the clamped-leg candidate probes; the contained node \
             and Strict/None emit nothing"
        );
    }

    /// `attach_probes` maps a surviving `Access` element to the via
    /// plate (`ViaFp` on `av.lower`) plus the upper stub on
    /// `av.lower + 1` from node `av.b` — `b` sitting on the via
    /// point leaves the plate alone.
    #[test]
    fn test_attach_probes_access() {
        // Two layers so `av.lower + 1` resolves a real `halfw` slot.
        let mut tech = TechDb::new();
        for name in ["l0", "l1"] {
            let sym = tech.strings.intern(name);
            tech.routing_layers.push(RoutingLayer {
                name: sym,
                dir: LayerDir::Horizontal,
                pitch_dbu: 340,
                width_dbu: 140,
                offset_dbu: 0,
                pitch_x_dbu: 340,
                pitch_y_dbu: 340,
                offset_x_dbu: 0,
                offset_y_dbu: 0,
                tracks_x: vec![],
                tracks_y: vec![],
                res_per_sq: 0.0,
                cap_per_sq_um: 0.0,
                edge_cap_per_um: 0.0,
                spacing_dbu: 140,
                spacing_table: vec![],
                area_dbu2: 0,
                min_enclosed_area_dbu2: 0,
                thickness_dbu: 0,
                antenna: None,
            });
        }
        let tracks = vec![toy_tracks()[0].clone(), toy_tracks()[0].clone()];
        let occ = Occupancy::new(&tech, &tracks);
        // b = node on layer 1 at (ix 2, iy 1) → (2000, 1000).
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 0,
                },
                RouteNode {
                    layer: LayerId(1),
                    ix: 2,
                    iy: 1,
                },
            ],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![(PinId(0), vec![]), (PinId(0), vec![])],
        };
        let topo = NetTopo {
            attach: vec![],
            projected: vec![],
            attachable: vec![],
            access: vec![
                vec![AccessVia {
                    x: 2000,
                    y: 1500,
                    lower: 0,
                    b: 1,
                }],
                vec![AccessVia {
                    x: 2000,
                    y: 1000,
                    lower: 0,
                    b: 1,
                }],
            ],
            cover: PinCover::new(),
        };
        let db = DesignDb::new();
        let elem = vec![Some(AttachElem::Access(0)), Some(AttachElem::Access(0))];
        let mut out = Vec::new();
        attach_probes(
            &db, &tech, &g, &topo, &tracks, &occ, &elem, &[], &mut out,
        );
        assert_eq!(
            out,
            vec![
                EdgeProbe::ViaFp {
                    k: 0,
                    x: 2000,
                    y: 1500,
                },
                EdgeProbe::Stub {
                    axis: Axis::Y,
                    l: 1,
                    ti: 2,
                    c: 1000,
                    d: 1500,
                    paint: RectDbu::new(1930, 1000, 2070, 1500),
                },
                EdgeProbe::ViaFp {
                    k: 0,
                    x: 2000,
                    y: 1000,
                },
            ],
            "via plate then upper stub; the coincident-b case is ViaFp only"
        );
    }

    /// `attach_probes` maps each accepted closure fill to `Rect` in
    /// order; `Strict`/`None` elements emit nothing.
    #[test]
    fn test_attach_probes_fills_and_strict() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = toy_occ(&tech);
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let topo = NetTopo {
            attach: vec![],
            projected: vec![],
            attachable: vec![],
            access: vec![],
            cover: PinCover::new(),
        };
        let db = DesignDb::new();
        let elem = vec![Some(AttachElem::Strict), None];
        let fills = vec![
            (LayerId(0), RectDbu::new(499, 930, 601, 1070)),
            (LayerId(0), RectDbu::new(10, 20, 30, 40)),
        ];
        let mut out = Vec::new();
        attach_probes(
            &db, &tech, &g, &topo, &tracks, &occ, &elem, &fills, &mut out,
        );
        assert_eq!(
            out,
            vec![
                EdgeProbe::Rect {
                    l: 0,
                    r: RectDbu::new(499, 930, 601, 1070),
                },
                EdgeProbe::Rect {
                    l: 0,
                    r: RectDbu::new(10, 20, 30, 40),
                },
            ]
        );
    }

    /// Shared `route_one_net` self-spacing fixture — the
    /// `test_route_one_net_attach_probe_reject` geometry with pin1's
    /// shape list and extra layer-0 occupancy marks parameterized
    /// (the attach-census `RejectExhausted`/mixed-`Empty` pins share
    /// it). Nodes sorted (layer, ix, iy): the y=1000 chain 0-1-2-4
    /// plus the y=2000 spur 2-3. Pins: drv (strict node0), p
    /// (projected, `pin1_rects`), f (strict node4), p3 (projected
    /// node3). Foreign `Net(9)` fills the tree↔facing notch so every
    /// `try_fill` slab loses it — pin1's bad stub is the only
    /// droppable prong.
    struct RejectFx {
        tech: TechDb,
        tracks: Vec<LayerTracks>,
        db: DesignDb,
        g: NetGraph,
        topo: NetTopo,
        vias: ViaTable,
        occ: Occupancy,
        mask: HullMask,
        adj: NetAdj,
    }

    fn reject_fx(pin1_rects: Vec<(LayerId, RectDbu)>, extra: &[(RectDbu, Occupant)]) -> RejectFx {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode { layer: LayerId(0), ix: 0, iy: 1 },
                RouteNode { layer: LayerId(0), ix: 1, iy: 1 },
                RouteNode { layer: LayerId(0), ix: 2, iy: 1 },
                RouteNode { layer: LayerId(0), ix: 2, iy: 2 },
                RouteNode { layer: LayerId(0), ix: 3, iy: 1 },
            ],
            edges: vec![
                crate::drt::graph::RouteEdge { a: 0, b: 1, axis: Axis::X },
                crate::drt::graph::RouteEdge { a: 1, b: 2, axis: Axis::X },
                crate::drt::graph::RouteEdge { a: 2, b: 4, axis: Axis::X },
                crate::drt::graph::RouteEdge { a: 2, b: 3, axis: Axis::Y },
            ],
            via_edges: vec![],
            pin_nodes: vec![
                (PinId(0), vec![0]),
                (PinId(1), vec![]),
                (PinId(2), vec![4]),
                (PinId(3), vec![]),
            ],
        };
        let mut db = DesignDb::new();
        for (name, driver) in [("drv", true), ("p", false), ("f", false), ("p3", false)] {
            db.pin_names.push(db.strings.intern(name));
            db.pin_dirs.push(crate::interner::PinDir::Input);
            db.pin_cells.push(None);
            db.pin_macro_pins.push(None);
            db.pin_lib_pins.push(None);
            db.pin_nets.push(Some(NetId(0)));
            db.pin_offset_x_dbu.push(0);
            db.pin_offset_y_dbu.push(0);
            db.pin_io_layer.push(None);
            db.pin_is_driver.push(driver);
        }
        db.pin_io_rects.push(pin1_rects);
        // pin2 (strict at node4): the facing rect plus a fillable
        // same-net pair far to the right.
        db.pin_io_rects.push(vec![
            (LayerId(0), RectDbu::new(3100, 900, 3600, 1100)),
            (LayerId(0), RectDbu::new(4000, 900, 4100, 1100)),
            (LayerId(0), RectDbu::new(4200, 900, 4300, 1100)),
        ]);
        // pin3 (projected at node3 = (2000,2000)): one rect whose
        // clamp gives the surviving horizontal stub [1800,2000].
        db.pin_io_rects.push(vec![(
            LayerId(0),
            RectDbu::new(1700, 1900, 1800, 2100),
        )]);
        // driver pin: no shapes needed.
        db.pin_io_rects.insert(0, vec![]);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 4];
        db.net_pin_ids = vec![PinId(0), PinId(1), PinId(2), PinId(3)];

        let vias = ViaTable::default();
        let mut occ = toy_occ(&tech);
        // Foreign committed metal exactly filling the tree↔facing
        // notch — every `try_fill` slab loses it to `fill_blocked`,
        // and it sits beyond every stub's ±(w2+s) scan range.
        occ.rasterize(
            0,
            &RectDbu::new(2999, 930, 3101, 1070),
            Occupant::Net(9),
            None,
        );
        for &(r, who) in extra {
            occ.rasterize(0, &r, who, None);
        }
        let mask = HullMask::new(&db, &tech);
        let topo = NetTopo {
            attach: vec![vec![0], vec![0], vec![4], vec![3]],
            projected: vec![false, true, false, true],
            attachable: vec![true, true, true, true],
            access: vec![vec![], vec![], vec![], vec![]],
            cover: PinCover::new(),
        };
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        RejectFx {
            tech,
            tracks,
            db,
            g,
            topo,
            vias,
            occ,
            mask,
            adj,
        }
    }

    /// pin1's bad stub rect — clamps node0's stub to [-500,0],
    /// merging into the tree piece and facing pin2's [3100,3600]
    /// rect across the foreign-blocked 100 DBU gap; the `Reject`
    /// driver every census pin shares.
    fn reject_bad_stub() -> (LayerId, RectDbu) {
        (LayerId(0), RectDbu::new(-800, 900, -500, 1100))
    }

    /// Prove-it-red for the Reject arm: a projected pin's first
    /// candidate paints a stub that merges into the tree piece and
    /// faces a foreign-blocked notch — `close_self_spacing` Rejects
    /// it, the pin retries a zero-length second shape, and the
    /// committed `EdgeProbe`s carry only surviving paint: the other
    /// projected pin's stub and the accepted fills, never the
    /// rejected candidate's geometry.
    #[test]
    fn test_route_one_net_attach_probe_reject() {
        // pin1 (projected): si=0's rect clamps node0's stub to
        // [-500,0] — merges into the tree piece and faces pin2's
        // [3100,3600] rect across a foreign-blocked 100 DBU gap;
        // si=1 contains node0 → the clean retry paints nothing.
        let fx = reject_fx(
            vec![
                reject_bad_stub(),
                (LayerId(0), RectDbu::new(-100, 900, 100, 1100)),
            ],
            &[],
        );
        let mut census = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.adj,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut census,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        let NetOutcome::Routed(route, probes, res) = outcome else {
            panic!("fixture must route");
        };
        // The surviving projected stub (pin3) probes; the rejected
        // candidate's [-500,0] leg and every phantom of it do not.
        let survivor = EdgeProbe::Stub {
            axis: Axis::X,
            l: 0,
            ti: 2,
            c: 1800,
            d: 2000,
            paint: RectDbu::new(1800, 1930, 2000, 2070),
        };
        let rejected = EdgeProbe::Stub {
            axis: Axis::X,
            l: 0,
            ti: 1,
            c: -500,
            d: 0,
            paint: RectDbu::new(-500, 930, 0, 1070),
        };
        assert!(probes.contains(&survivor), "{probes:?}");
        assert!(!probes.contains(&rejected), "{probes:?}");
        assert_eq!(
            probes.iter().filter(|p| matches!(p, EdgeProbe::Stub { .. })).count(),
            1,
            "exactly one attach stub survives: {probes:?}"
        );
        // Accepted fills replay as `Rect` probes.
        for &(l, r) in &route.fills {
            assert!(
                probes.contains(&EdgeProbe::Rect { l: l.0, r }),
                "fill {r:?} has no Rect probe: {probes:?}"
            );
        }
        assert!(!route.fills.is_empty(), "fixture must commit fills");
        // The emitted wires carry the survivor's stub, not the
        // rejected one's — `remove_paint` really ran.
        assert!(route.wires.contains(&WireSeg {
            layer: LayerId(0),
            x1: 1800,
            y1: 2000,
            x2: 2000,
            y2: 2000,
        }));
        assert!(!route
            .wires
            .iter()
            .any(|w| w.y1 == 1000 && w.y2 == 1000 && w.x1 < 0));
        // The blocked tree↔facing notch is named, not silent.
        assert_eq!(res.notches.len(), 1, "{:?}", res.notches);
    }

    // --- Attach census (`drt-attach-refusal-census`) -------------------

    /// Reads pin 0's attempt tally out of the `fx_paint` census map.
    fn fx_tally(census: &AttachAttemptCensus) -> &AttachPinTally {
        census.get(&PinId(0)).expect("pin 0 census entry")
    }

    /// The happy path: a clean winner records `Attached` with its
    /// element kind — `attach_fx(true)`'s score-tie winner is `Proj`
    /// (class order), `provisional: false`, zero consumes.
    #[test]
    fn test_try_pin_paint_census_attached() {
        let fx = attach_fx(true);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let mut census = AttachAttemptCensus::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut census,
        );
        assert_eq!(elem, Some(AttachElem::Proj(0, 0)));
        let t = fx_tally(&census);
        assert_eq!(
            t.outcome,
            Some(AttachPinOutcome::Attached {
                kind: AttachElemKind::Proj,
                provisional: false,
            })
        );
        assert_eq!(t.reject, 0);
        assert_eq!(t.immovable, 0);
    }

    /// Candidate-empty with an immovable consume: `Obs` across the
    /// Proj stub's scan window → `Refused(Empty)` whose histogram
    /// names `immovable`; the tally's consume count feeds the §4
    /// invariant `skips.tried + skips.immovable == reject +
    /// immovable`.
    #[test]
    fn test_try_pin_paint_census_empty_immovable() {
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let mut census = AttachAttemptCensus::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut census,
        );
        assert_eq!(elem, None);
        let t = fx_tally(&census);
        let Some(AttachPinOutcome::Refused(AttachRefusal::Empty { skips })) = t.outcome else {
            panic!("expected Refused(Empty): {:?}", t.outcome);
        };
        assert_eq!(skips.immovable, 1);
        assert_eq!(skips.tried, 0);
        assert_eq!(t.immovable, 1);
        assert_eq!(t.reject, 0);
        assert_eq!(skips.tried + skips.immovable, t.reject + t.immovable);
    }

    /// The gate-off population: a foreign-`Net`-only refusal under
    /// `!prov_enabled` (the hard iteration or `Disabled`) skips
    /// `foreign_gate_off` and consumes nothing → `Refused(Empty)`;
    /// the same fixture under soft `Enabled` pools provisionally →
    /// `Attached { provisional: true }`.
    #[test]
    fn test_try_pin_paint_census_gate_off() {
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        for (hard, mode) in [(true, OccMode::Enabled), (false, OccMode::Disabled)] {
            let mut tp = BTreeSet::new();
            let mut ta = BTreeSet::new();
            let mut census = AttachAttemptCensus::new();
            let (elem, ..) = fx_paint(
                &fx,
                0,
                hard,
                mode,
                &ResHist::default(),
                &mut tp,
                &mut ta,
                &mut census,
            );
            assert_eq!(elem, None, "hard={hard} mode={mode:?}");
            let t = fx_tally(&census);
            let Some(AttachPinOutcome::Refused(AttachRefusal::Empty { skips })) = t.outcome
            else {
                panic!("expected Refused(Empty): {:?}", t.outcome);
            };
            assert_eq!(skips.foreign_gate_off, 1, "hard={hard} mode={mode:?}");
            assert_eq!(skips.immovable, 0);
            assert_eq!(t.reject + t.immovable, 0);
        }
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let mut census = AttachAttemptCensus::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut census,
        );
        assert_eq!(elem, Some(AttachElem::Proj(0, 0)));
        let t = fx_tally(&census);
        assert_eq!(
            t.outcome,
            Some(AttachPinOutcome::Attached {
                kind: AttachElemKind::Proj,
                provisional: true,
            })
        );
    }

    /// The `tried` bucket: an immovable consume on call 1 leaves the
    /// candidate in `tried_proj`; call 2 (same attempt's tried sets,
    /// same census map) re-encounters it as a `tried` skip —
    /// `skips.immovable` is per-call while `tally.immovable`
    /// accumulates.
    #[test]
    fn test_try_pin_paint_census_tried() {
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let mut census = AttachAttemptCensus::new();
        for _ in 0..2 {
            let (elem, ..) = fx_paint(
                &fx,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                &mut tp,
                &mut ta,
                &mut census,
            );
            assert_eq!(elem, None);
        }
        let t = fx_tally(&census);
        let Some(AttachPinOutcome::Refused(AttachRefusal::Empty { skips })) = t.outcome else {
            panic!("expected Refused(Empty): {:?}", t.outcome);
        };
        assert_eq!(skips.tried, 1, "the consumed candidate re-encounters as tried");
        assert_eq!(skips.immovable, 0, "immovable is per-call — the consume was call 1's");
        assert_eq!(t.immovable, 1, "the tally accumulates across the attempt's calls");
        assert_eq!(t.reject, 0);
        assert_eq!(skips.tried + skips.immovable, t.reject + t.immovable);
    }

    /// Pre-extraction failure: the eager `NotAttempted` marks stand
    /// — `NoAttachWindow` where `topo.attachable` is false,
    /// `PreAttachFailure` where the attempt died after attachability
    /// was established (here an unattachable leftover keeps
    /// `connected` incomplete → the pre-extraction fail return).
    #[test]
    fn test_route_one_net_census_not_attempted() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let g = square_graph();
        let db = toy_db();
        let vias = ViaTable::default();
        let occ = toy_occ(&tech);
        let mask = HullMask::new(&db, &tech);
        // pin0 attachable (strict node0 seeds the tree); pin1 has no
        // attach window → `connected` never completes → the attempt
        // fails before extraction and every pin keeps its mark.
        let topo = NetTopo {
            attach: vec![vec![0], vec![]],
            projected: vec![false, false],
            attachable: vec![true, false],
            access: vec![vec![], vec![]],
            cover: PinCover::new(),
        };
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        let mut census = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &db,
            &tech,
            &tracks,
            &g,
            &topo,
            &adj,
            &vias,
            &occ,
            &mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut census,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        assert!(matches!(outcome, NetOutcome::Failed { .. }));
        assert_eq!(census.len(), 2);
        assert_eq!(
            census[&PinId(0)].outcome,
            Some(AttachPinOutcome::NotAttempted(AttachAbsent::PreAttachFailure))
        );
        assert_eq!(
            census[&PinId(1)].outcome,
            Some(AttachPinOutcome::NotAttempted(AttachAbsent::NoAttachWindow))
        );
        assert!(census.values().all(|t| t.reject == 0 && t.immovable == 0));
    }

    /// `RejectExhausted`: pin1 keeps only the Reject-driving stub —
    /// every pooled candidate paints then dies in
    /// `close_self_spacing`, the tried set exhausts it, and the net
    /// lands `Failed`/`stub_blocked`. The census records
    /// `consumed_reject == 1`, `consumed_immovable == 0`; the
    /// surviving pins keep their `Attached` records.
    #[test]
    fn test_route_one_net_census_reject_exhausted() {
        let fx = reject_fx(vec![reject_bad_stub()], &[]);
        let mut census = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.adj,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut census,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        let NetOutcome::Failed { stub_blocked, .. } = outcome else {
            panic!("fixture must fail stub_blocked");
        };
        assert_eq!(stub_blocked, vec![PinId(1)]);
        let t = &census[&PinId(1)];
        assert_eq!(t.reject, 1);
        assert_eq!(t.immovable, 0);
        let Some(AttachPinOutcome::Refused(AttachRefusal::RejectExhausted { skips })) = t.outcome
        else {
            panic!("expected RejectExhausted: {:?}", t.outcome);
        };
        assert_eq!(skips.tried, 1);
        assert_eq!(skips.tried + skips.immovable, t.reject + t.immovable);
        assert_eq!(
            census[&PinId(0)].outcome,
            Some(AttachPinOutcome::Attached {
                kind: AttachElemKind::Strict,
                provisional: false,
            })
        );
        assert!(matches!(
            census[&PinId(3)].outcome,
            Some(AttachPinOutcome::Attached {
                kind: AttachElemKind::Proj,
                ..
            })
        ));
    }

    /// The prove-it-red partner: pin1 carries one immovable-consumed
    /// candidate AND one reject-consumed candidate → `Refused(
    /// Empty)`, never `RejectExhausted` — the `immovable == 0`
    /// conjunct. si=0 is the Reject-driving bad stub; si=1's stub
    /// runs vertical into an `Obs` seal placed clear of every wave
    /// edge and the y=1000 tree line.
    #[test]
    fn test_route_one_net_census_mixed_stays_empty() {
        let fx = reject_fx(
            vec![
                reject_bad_stub(),
                // si=1: node0 (0,1000) clamps to cx=0, cy=1400 — a
                // vertical stub into the Obs seal at y[1250,1350].
                (LayerId(0), RectDbu::new(-100, 1400, 100, 1600)),
            ],
            &[(RectDbu::new(-70, 1250, 70, 1350), Occupant::Obs(3))],
        );
        let mut census = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.adj,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut census,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        assert!(matches!(outcome, NetOutcome::Failed { .. }));
        let t = &census[&PinId(1)];
        assert_eq!(t.reject, 1);
        assert_eq!(t.immovable, 1);
        let Some(AttachPinOutcome::Refused(AttachRefusal::Empty { skips })) = t.outcome else {
            panic!("expected Refused(Empty): {:?}", t.outcome);
        };
        assert_eq!(skips.tried, 2, "both consumed candidates re-encounter as tried");
        assert_eq!(skips.tried + skips.immovable, t.reject + t.immovable);
    }

    /// Last-call-wins on a surviving pin: pin1's first candidate
    /// `Reject`s (consume), the clean retry attaches — the record
    /// is `Attached` with `consumed_reject == 1` provenance intact.
    #[test]
    fn test_route_one_net_census_last_wins() {
        let fx = reject_fx(
            vec![
                reject_bad_stub(),
                (LayerId(0), RectDbu::new(-100, 900, 100, 1100)),
            ],
            &[],
        );
        let mut census = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.adj,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut AttachStats::default(),
            &mut census,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        assert!(matches!(outcome, NetOutcome::Routed(..)));
        let t = &census[&PinId(1)];
        assert_eq!(t.reject, 1);
        assert_eq!(t.immovable, 0);
        assert_eq!(
            t.outcome,
            Some(AttachPinOutcome::Attached {
                kind: AttachElemKind::Proj,
                provisional: false,
            })
        );
    }

    /// `route_prepared` fold: the square fixture routes on the soft
    /// first iteration — every member pin's record is `Attached`
    /// with `iter == 1`, `hard == false`, `prov_enabled == true`
    /// (`MazeConfig::default()`: `occ = Enabled`, `max_iters = 8`).
    #[test]
    fn test_route_prepared_attach_census() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let db = toy_db();
        let g = square_graph();
        let join = GuideJoin {
            nets: vec![(NetId(0), Vec::new())],
            ..Default::default()
        };
        let vias = ViaTable::default();
        let occ = Occupancy::new(&tech, &tracks);
        let mask = HullMask::new(&db, &tech);
        let topos = vec![NetTopo::new(&db, &tech, &tracks, &g, &vias, &occ, &mask)];
        let (_route_db, census) = route_prepared(
            &db,
            &tech,
            &tracks,
            &join,
            &topos,
            occ,
            &mask,
            &|_, _| square_graph(),
            &vias,
            &MazeConfig::default(),
            None,
            std::time::Instant::now(),
        );
        assert_eq!(census.pins.len(), 2);
        for (pin, rec) in &census.pins {
            assert_eq!(
                rec.outcome,
                AttachPinOutcome::Attached {
                    kind: AttachElemKind::Strict,
                    provisional: false,
                },
                "{pin:?}"
            );
            assert!(!rec.hard, "{pin:?}");
            assert!(rec.prov_enabled, "{pin:?}");
            assert_eq!(rec.iter, 1, "{pin:?}");
            assert_eq!(rec.consumed_reject, 0, "{pin:?}");
            assert_eq!(rec.consumed_immovable, 0, "{pin:?}");
        }
    }

    // --- Provisional attach (`drt-provisional-attach`, e6 §3.2) ---------

    /// Shared `try_pin_paint` fixture: one projected pin (net 0)
    /// whose `Proj` stub — node0 = (1000,1000) clamped into the pin
    /// rect to (1000,900), a vertical leg y∈[900,1000] on x=1000 —
    /// competes with one `Access` arc (via plate at (2000,2000)
    /// onto layer-1 node1, degenerate upper stub) when
    /// `with_access`. `g.net` is `NetId(0)`, so foreign marks use
    /// net 7 / pin 9 / obs-pin 8 / obs cell 3.
    struct AttachFx {
        tech: TechDb,
        tracks: Vec<LayerTracks>,
        db: DesignDb,
        g: NetGraph,
        topo: NetTopo,
        vias: ViaTable,
        occ: Occupancy,
        mask: HullMask,
        adj: NetAdj,
    }

    fn attach_fx(with_access: bool) -> AttachFx {
        // Two layers so `av.lower + 1` resolves a real `halfw` slot;
        // non-masked names keep `HullMask` inert (no placed cells
        // anyway).
        let mut tech = TechDb::new();
        for name in ["l0", "l1"] {
            let sym = tech.strings.intern(name);
            tech.routing_layers.push(RoutingLayer {
                name: sym,
                dir: LayerDir::Horizontal,
                pitch_dbu: 340,
                width_dbu: 140,
                offset_dbu: 0,
                pitch_x_dbu: 340,
                pitch_y_dbu: 340,
                offset_x_dbu: 0,
                offset_y_dbu: 0,
                tracks_x: vec![],
                tracks_y: vec![],
                res_per_sq: 0.0,
                cap_per_sq_um: 0.0,
                edge_cap_per_um: 0.0,
                spacing_dbu: 140,
                spacing_table: vec![],
                area_dbu2: 0,
                min_enclosed_area_dbu2: 0,
                thickness_dbu: 0,
                antenna: None,
            });
        }
        let tracks = vec![toy_tracks()[0].clone(), toy_tracks()[0].clone()];
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(1),
                    ix: 2,
                    iy: 2,
                },
            ],
            edges: vec![],
            via_edges: vec![],
            pin_nodes: vec![(PinId(0), vec![])],
        };
        let mut db = DesignDb::new();
        db.pin_names.push(db.strings.intern("p"));
        db.pin_dirs.push(crate::interner::PinDir::Input);
        db.pin_cells.push(None);
        db.pin_macro_pins.push(None);
        db.pin_lib_pins.push(None);
        db.pin_nets.push(Some(NetId(0)));
        db.pin_offset_x_dbu.push(0);
        db.pin_offset_y_dbu.push(0);
        db.pin_io_layer.push(None);
        db.pin_io_rects.push(vec![(
            LayerId(0),
            RectDbu::new(900, 500, 1100, 900),
        )]);
        db.pin_is_driver.push(false);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 1];
        db.net_pin_ids = vec![PinId(0)];
        let topo = NetTopo {
            attach: vec![vec![0]],
            projected: vec![true],
            attachable: vec![true],
            access: vec![if with_access {
                vec![AccessVia {
                    x: 2000,
                    y: 2000,
                    lower: 0,
                    b: 1,
                }]
            } else {
                vec![]
            }],
            cover: PinCover::new(),
        };
        let vias = ViaTable {
            candidates: vec![ViaCandidate {
                name: db.strings.intern("v01"),
                lower: LayerId(0),
                upper: LayerId(1),
                cut: db.strings.intern("cut"),
                cut_count: 1,
                geom: crate::design_db::ViaGeom::Lef(0),
                rects: vec![
                    (DrcLayer::Routing(LayerId(0)), RectDbu::new(-100, -100, 100, 100)),
                    (DrcLayer::Routing(LayerId(1)), RectDbu::new(-100, -100, 100, 100)),
                ],
                area_dbu2: 40_000,
            }],
            pairs: vec![ViaPair {
                lower: LayerId(0),
                upper: LayerId(1),
                cut: None,
                candidates: vec![0],
                default: Some(0),
            }],
            gaps: vec![],
            unmatched: vec![],
        };
        let occ = Occupancy::new(&tech, &tracks);
        let mask = HullMask::new(&db, &tech);
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        AttachFx {
            tech,
            tracks,
            db,
            g,
            topo,
            vias,
            occ,
            mask,
            adj,
        }
    }

    /// One `try_pin_paint` pass over pin 0 with both attach nodes
    /// in-tree. Returns the chosen element plus the tried-sets and
    /// paint maps so tests can inspect consumption and emission.
    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn fx_paint(
        fx: &AttachFx,
        hist: u32,
        hard: bool,
        mode: OccMode,
        res_hist: &ResHist,
        tried_proj: &mut BTreeSet<(usize, u32)>,
        tried_arc: &mut BTreeSet<usize>,
        census: &mut AttachAttemptCensus,
    ) -> (
        Option<AttachElem>,
        PaintLines,
        PaintLines,
        BTreeMap<(u8, i32, i32), PaintSrc>,
    ) {
        let mut run = NetRun::new(
            &fx.topo,
            &fx.adj,
            fx.g.nodes.len(),
            fx.g.pin_nodes.len(),
            fx.g.edges.len() + fx.g.via_edges.len() + fx.adj.relax.len(),
        );
        run.in_tree[0] = true;
        run.in_tree[1] = true;
        let mut hlines = PaintLines::new();
        let mut vlines = PaintLines::new();
        let mut vplaced = BTreeMap::new();
        let mut stats = AttachStats::default();
        let mut foreign = 0u32;
        let elem = try_pin_paint(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            &run,
            false,
            0,
            hist,
            hard,
            mode,
            res_hist,
            &mut hlines,
            &mut vlines,
            &mut vplaced,
            tried_proj,
            tried_arc,
            &mut stats,
            &mut foreign,
            census,
        );
        (elem, hlines, vlines, vplaced)
    }

    /// `attach_verdict` splits hits like `fill_blocked` plus the
    /// negotiable class: `Obs`/foreign `ObsPin` are immovable even
    /// alongside foreign nets; own-net marks of every kind are free;
    /// distinct foreign `Net`/`Pin` nets count once each.
    #[test]
    fn test_attach_verdict() {
        let hit = |who: Occupant| Hit {
            iv: Interval {
                lo: 0,
                hi: 10,
                perp_lo: 0,
                perp_hi: 10,
                who,
            },
            line: 0,
            layer: 0,
            x_axis: true,
            lo: 0,
            hi: 10,
        };
        assert_eq!(attach_verdict(&[], 0), AttachVerdict::Clean);
        assert_eq!(
            attach_verdict(
                &[hit(Occupant::Net(0)), hit(Occupant::Pin(0)), hit(Occupant::ObsPin(0))],
                0
            ),
            AttachVerdict::Clean,
            "own-net marks of every kind are free"
        );
        assert_eq!(
            attach_verdict(&[hit(Occupant::Net(7))], 0),
            AttachVerdict::Foreign(1)
        );
        assert_eq!(
            attach_verdict(
                &[
                    hit(Occupant::Net(7)),
                    hit(Occupant::Pin(9)),
                    hit(Occupant::Net(7)),
                ],
                0
            ),
            AttachVerdict::Foreign(2),
            "k_foreign dedups per net across Net and Pin marks"
        );
        assert_eq!(
            attach_verdict(&[hit(Occupant::Obs(3))], 0),
            AttachVerdict::Immovable
        );
        assert_eq!(
            attach_verdict(&[hit(Occupant::ObsPin(8))], 0),
            AttachVerdict::Immovable
        );
        assert_eq!(
            attach_verdict(&[hit(Occupant::Net(7)), hit(Occupant::Obs(3))], 0),
            AttachVerdict::Immovable,
            "an immovable hit dominates negotiable foreign hits"
        );
        assert_eq!(
            attach_verdict(&[hit(Occupant::ObsPin(0)), hit(Occupant::Net(7))], 0),
            AttachVerdict::Foreign(1),
            "own ObsPin is free — only foreign ObsPin is immovable"
        );
    }

    /// Mechanism B ordering: a clean `Access` arc strictly precedes
    /// a provisional `Proj` stub regardless of score — the
    /// `(k_foreign > 0)` flag, not the numeric score, separates the
    /// classes. Inflating the clean candidate's res-history price
    /// past the provisional score must not change the winner
    /// (prove-it-red: score-first ordering picks `Proj`).
    #[test]
    fn test_try_pin_paint_clean_beats_provisional() {
        let mut fx = attach_fx(true);
        // Foreign Net(7) sliver across the Proj stub only: marks
        // x=1000 with y-extent [700,790] — inside the stub's
        // [690,1210] scan window; its y-band (490,1000) excludes
        // y=1000 so the Access via plate and upper stub stay clean.
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(
            elem,
            Some(AttachElem::Access(0)),
            "clean strictly precedes provisional regardless of score"
        );

        // Heat every cell the clean Access arc commits to
        // RES_HIST_CAP: its via-plate rects on both layers (the upper
        // stub is degenerate). The clean score becomes astronomically
        // larger than the provisional `(OCC_PENALTY)·1` — the flag
        // must still decide.
        let mut res_hist = ResHist::new(&fx.tech, &fx.tracks, RES_HIST_STEP);
        let mut keys = Vec::new();
        for (dl, r) in &fx.vias.candidates[0].rects {
            let DrcLayer::Routing(lid) = dl else {
                continue;
            };
            res_hist.cells(
                &fx.occ,
                lid.0,
                &RectDbu::new(2000 + r.xl, 2000 + r.yl, 2000 + r.xh, 2000 + r.yh),
                &mut keys,
                CellSite::Write,
            );
        }
        for k in &keys {
            res_hist.map.insert(*k, RES_HIST_CAP);
        }
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &res_hist,
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(
            elem,
            Some(AttachElem::Access(0)),
            "score inflation must not let a provisional candidate \
             outrank a clean one"
        );
    }

    /// Score ties keep today's Proj-before-Access preference: with no
    /// foreign marks and no live res history every candidate scores
    /// 0, so the class key decides — `Proj` first (prove-it-red:
    /// Access-first ordering picks `Access`).
    #[test]
    fn test_try_pin_paint_proj_wins_score_tie() {
        let fx = attach_fx(true);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, Some(AttachElem::Proj(0, 0)));
    }

    /// Provisional-vs-provisional ordering: `score` carries
    /// `k_foreign`, so inside the foreign-blocked class the candidate
    /// hitting fewer distinct foreign nets wins — `Access` (k=1,
    /// score 8) beats `Proj` (k=2, score 16) even though `Proj`
    /// wins class ties (prove-it-red: a sort key dropping `score`
    /// among provisionals picks `Proj`).
    #[test]
    fn test_try_pin_paint_provisional_k_foreign_ordering() {
        let mut fx = attach_fx(true);
        // Proj stub window: two foreign nets across the x=1000 stub
        // scan — the proven window the other pins use, distinct
        // occupants so `k_foreign` dedups to 2.
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        fx.occ
            .rasterize(0, &RectDbu::new(960, 710, 1040, 780), Occupant::Net(8), None);
        // Access via plate: one foreign net inside the layer-1 plate
        // rect — `k_foreign` dedups per candidate, so Access sees
        // only {7} → k=1.
        fx.occ.rasterize(
            1,
            &RectDbu::new(1950, 1950, 2050, 2050),
            Occupant::Net(7),
            None,
        );
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(
            elem,
            Some(AttachElem::Access(0)),
            "k_foreign=1 (score 8) beats k_foreign=2 (score 16) \
             inside the provisional class"
        );
    }

    /// The provisional gate is exactly `!hard && OccMode::Enabled`:
    /// the same foreign-blocked-only fixture attaches under the soft
    /// enabled pass and refuses identically under the hard iteration
    /// and `OccMode::Disabled` — whose commit never records
    /// collisions, so a provisional attach there would emit
    /// unresolved violations.
    #[test]
    fn test_try_pin_paint_provisional_gate() {
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(
            elem,
            Some(AttachElem::Proj(0, 0)),
            "foreign-only refusal pools provisionally under the gate"
        );
        let (elem, ..) = fx_paint(
            &fx,
            0,
            true,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, None, "the hard iteration keeps the hard block");
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Disabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(
            elem, None,
            "Disabled keeps the unconditional foreign-mark block"
        );
    }

    /// Tried-set discipline: `Obs` refusals consume the candidate's
    /// try; foreign `Net`-only refusals consume nothing — the
    /// provisional pick paints and leaves both sets empty, and only
    /// a `Reject`-driven insert (simulated here) exhausts it.
    #[test]
    fn test_try_pin_paint_tried_set_discipline() {
        // (a) Obs-blocked Proj: immovable, consumes tried_proj.
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, None);
        assert!(tp.contains(&(0, 0)), "{tp:?}");
        assert!(ta.is_empty());

        // (b) Foreign-blocked Proj under the gate: provisional paint,
        // no try consumed; the Reject-path insert then exhausts it.
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, Some(AttachElem::Proj(0, 0)));
        assert!(tp.is_empty(), "foreign evaluation consumes no try: {tp:?}");
        assert!(ta.is_empty());
        tp.insert((0, 0)); // the ClosureResult::Reject arm's write
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, None, "a tried provisional candidate is skipped");

        // (c) Mixed: Obs-blocked Proj + foreign-blocked Access — the
        // immovable refusal consumes its Proj try while the
        // provisional Access paints with tried_arc untouched.
        let mut fx = attach_fx(true);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        fx.occ.rasterize(
            1,
            &RectDbu::new(1950, 1950, 2050, 2050),
            Occupant::Net(7),
            None,
        );
        let mut tp = BTreeSet::new();
        let mut ta = BTreeSet::new();
        let (elem, ..) = fx_paint(
            &fx,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut tp,
            &mut ta,
            &mut AttachAttemptCensus::new(),
        );
        assert_eq!(elem, Some(AttachElem::Access(0)));
        assert!(tp.contains(&(0, 0)), "{tp:?}");
        assert!(ta.is_empty(), "foreign evaluation consumes no try: {ta:?}");
    }

    /// End-to-end safety invariant: a net whose only attach path
    /// crosses committed foreign `Net` metal attaches provisionally
    /// in the soft enabled pass — `Routed`, its stub probe replaying
    /// to a `prov` collision naming both nets — while the hard
    /// iteration and `OccMode::Disabled` refuse it `Failed`, the
    /// pre-change disposition.
    #[test]
    fn test_provisional_attach_records_collision() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        // node0 = (0,1000) strict driver attach; node1 = (1000,1000)
        // projected attach; one X edge between them.
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 1,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 1,
                },
            ],
            edges: vec![crate::drt::graph::RouteEdge {
                a: 0,
                b: 1,
                axis: Axis::X,
            }],
            via_edges: vec![],
            pin_nodes: vec![(PinId(0), vec![0]), (PinId(1), vec![])],
        };
        let mut db = DesignDb::new();
        for (name, driver) in [("drv", true), ("p", false)] {
            db.pin_names.push(db.strings.intern(name));
            db.pin_dirs.push(crate::interner::PinDir::Input);
            db.pin_cells.push(None);
            db.pin_macro_pins.push(None);
            db.pin_lib_pins.push(None);
            db.pin_nets.push(Some(NetId(0)));
            db.pin_offset_x_dbu.push(0);
            db.pin_offset_y_dbu.push(0);
            db.pin_io_layer.push(None);
            db.pin_is_driver.push(driver);
        }
        db.pin_io_rects.push(vec![]);
        db.pin_io_rects.push(vec![(
            LayerId(0),
            RectDbu::new(900, 500, 1100, 900),
        )]);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 2];
        db.net_pin_ids = vec![PinId(0), PinId(1)];
        let vias = ViaTable::default();
        let mut occ = toy_occ(&tech);
        // Foreign Net(7) sliver across the attach stub only: marks
        // x=1000 with y-extent [700,790] — inside the stub's scan
        // window; the y-band (490,1000) excludes y=1000, so the wave
        // edge stays clean and the ONLY provisional collision is the
        // attach stub's.
        occ.rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        let mask = HullMask::new(&db, &tech);
        let topo = NetTopo {
            attach: vec![vec![0], vec![1]],
            projected: vec![false, true],
            attachable: vec![true, true],
            access: vec![vec![], vec![]],
            cover: PinCover::new(),
        };
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        let mut astats = AttachStats::default();
        let mut acensus = AttachAttemptCensus::new();
        let outcome = route_one_net(
            &db,
            &tech,
            &tracks,
            &g,
            &topo,
            &adj,
            &vias,
            &occ,
            &mask,
            0,
            false,
            OccMode::Enabled,
            &ResHist::default(),
            &mut astats,
            &mut acensus,
            false,
            ATTACH_BLOCK_PRICE,
            SteerSurcharge::default(),
            false,
            &mut RoutePhases::default(),
        );
        let NetOutcome::Routed(route, probes, _res) = outcome else {
            panic!("provisional attach must route");
        };
        // The census agrees with the collision replay below: exactly
        // one provisional pool/paint/commit on this fixture.
        assert_eq!(astats.prov_committed, 1);
        assert_eq!(astats.prov_painted, 1);
        assert_eq!(astats.prov_rejected, 0);
        assert!(astats.foreign_pooled >= 1);
        // The attach stub committed as metal: vertical x=1000
        // y∈[900,1000] joining node1 to the pin rect.
        assert!(
            route.wires.contains(&WireSeg {
                layer: LayerId(0),
                x1: 1000,
                y1: 900,
                x2: 1000,
                y2: 1000,
            }),
            "{:?}",
            route.wires
        );
        // Commit-time replay: the stub's probe records the prov
        // collision naming both nets — the attaching net re-queues.
        let mut prov = BTreeSet::new();
        let mut prov_pins = BTreeSet::new();
        let mut hits = Vec::new();
        let mut demand = BTreeSet::new();
        probe_collisions(
            &occ,
            &vias,
            &topo.cover,
            &probes,
            NetId(0),
            &mut prov,
            &mut prov_pins,
            &mut hits,
            &ResHist::default(),
            &mut demand,
        );
        assert!(prov_pins.is_empty(), "{prov_pins:?}");
        assert!(
            prov.iter().any(|c| c.a == NetId(0) && c.b == NetId(7)),
            "the attach stub must record a net×net prov collision: {prov:?}"
        );
        // The hard iteration and Disabled keep the pre-change
        // refusal: unattachable, never a silent violation.
        for (hard, mode) in [(true, OccMode::Enabled), (false, OccMode::Disabled)] {
            let mut st = AttachStats::default();
            let mut ac = AttachAttemptCensus::new();
            let out = route_one_net(
                &db,
                &tech,
                &tracks,
                &g,
                &topo,
                &adj,
                &vias,
                &occ,
                &mask,
                0,
                hard,
                mode,
                &ResHist::default(),
                &mut st,
                &mut ac,
                false,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::default(),
                false,
                &mut RoutePhases::default(),
            );
            assert!(
                matches!(out, NetOutcome::Failed { .. }),
                "hard={hard} mode={mode:?} must refuse"
            );
            // The observational counters (`cand_evals`/`stub_scans`/
            // `verdict_calls`) count refused work too — the gate
            // assertion covers the decision fields only.
            assert_eq!(st.foreign_pooled, 0, "hard={hard} mode={mode:?}");
            assert_eq!(
                st.prov_painted + st.prov_rejected + st.prov_committed,
                0,
                "hard={hard} mode={mode:?}"
            );
            assert_eq!(st.steer_paid + st.steer_blocked, 0, "hard={hard} mode={mode:?}");
        }
    }

    // --- Attach-cost-aware wave steering (`drt-wave-steer`, e6 §3.4) --

    /// One `attach_offer` evaluation over the `attach_fx` fixture —
    /// returns the price; `cls`/`blk` attribution is covered by the
    /// census-path tests, not this price mirror.
    fn fx_offer(fx: &AttachFx, v: u32, hist: u32, hard: bool, mode: OccMode) -> u32 {
        let mut hits = Vec::new();
        let mut keys = Vec::new();
        attach_offer(
            &fx.db,
            &fx.tech,
            &fx.tracks,
            &fx.g,
            &fx.topo,
            &fx.vias,
            &fx.occ,
            &fx.mask,
            0,
            v,
            hist,
            hard,
            mode,
            &ResHist::default(),
            &mut hits,
            &mut keys,
            ATTACH_BLOCK_PRICE,
            &mut AttachBlockers::default(),
        )
        .price
    }

    /// The §3.2 score mirror: strict → 0, clean → 0, foreign →
    /// `(OCC_PENALTY + hist·HIST_STEP)·k_foreign`, immovable-only or
    /// gate-closed foreign → `ATTACH_BLOCK_PRICE`.
    #[test]
    fn test_attach_offer_scoring() {
        // Strict node: committed metal inside the pin rect already —
        // offer 0 regardless of marks.
        let mut fx = attach_fx(false);
        fx.g.pin_nodes[0].1 = vec![0];
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        assert_eq!(fx_offer(&fx, 0, 0, false, OccMode::Enabled), 0);

        // Clean Proj stub → 0; one foreign net → OCC_PENALTY; two
        // distinct foreign nets → 2×; hist scales the multiplier.
        let mut fx = attach_fx(false);
        assert_eq!(fx_offer(&fx, 0, 0, false, OccMode::Enabled), 0);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        assert_eq!(fx_offer(&fx, 0, 0, false, OccMode::Enabled), OCC_PENALTY);
        assert_eq!(
            fx_offer(&fx, 0, 2, false, OccMode::Enabled),
            OCC_PENALTY + 2 * HIST_STEP,
            "hist feeds the foreign term like try_pin_paint"
        );
        fx.occ
            .rasterize(0, &RectDbu::new(960, 710, 1040, 780), Occupant::Net(8), None);
        assert_eq!(
            fx_offer(&fx, 0, 0, false, OccMode::Enabled),
            2 * OCC_PENALTY,
            "k_foreign dedups per net"
        );
        // Own-net marks are free.
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(0), None);
        assert_eq!(fx_offer(&fx, 0, 0, false, OccMode::Enabled), 0);

        // Immovable refusals and the closed gate → ATTACH_BLOCK_PRICE:
        // Obs always; foreign Net under hard or Disabled never
        // reaches the provisional pool.
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        assert_eq!(
            fx_offer(&fx, 0, 0, false, OccMode::Enabled),
            ATTACH_BLOCK_PRICE
        );
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        assert_eq!(
            fx_offer(&fx, 0, 0, true, OccMode::Enabled),
            ATTACH_BLOCK_PRICE,
            "the hard iteration has no provisional attach"
        );
        assert_eq!(
            fx_offer(&fx, 0, 0, false, OccMode::Disabled),
            ATTACH_BLOCK_PRICE,
            "Disabled keeps the unconditional foreign-mark block"
        );
    }

    /// The Access arm prices `av.b == v` through the same
    /// verdict/score path — a foreign mark on the via plate alone
    /// moves only the access node's offer, and an arc landing
    /// elsewhere contributes nothing.
    #[test]
    fn test_attach_offer_access_arm() {
        let mut fx = attach_fx(true);
        // Foreign Net(7) inside the layer-1 via plate only: the Proj
        // stub on layer 0 stays clean, the Access candidate at
        // node1 (av.b == 1) sees k_foreign = 1.
        fx.occ.rasterize(
            1,
            &RectDbu::new(1950, 1950, 2050, 2050),
            Occupant::Net(7),
            None,
        );
        assert_eq!(fx_offer(&fx, 0, 0, false, OccMode::Enabled), 0);
        assert_eq!(
            fx_offer(&fx, 1, 0, false, OccMode::Enabled),
            OCC_PENALTY,
            "the access arc anchored at v prices its via+stub hits"
        );
        assert_eq!(
            fx_offer(&fx, 1, 0, true, OccMode::Enabled),
            ATTACH_BLOCK_PRICE,
            "foreign-only refusal is inadmissible under the closed gate"
        );
        // `topo.projected == false` closes the Proj arm entirely —
        // with no access arcs the node offers nothing.
        let mut fx = attach_fx(false);
        fx.topo.projected[0] = false;
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Net(7), None);
        assert_eq!(
            fx_offer(&fx, 0, 0, false, OccMode::Enabled),
            ATTACH_BLOCK_PRICE,
            "projected=false skips the Proj arm; no arcs → no candidate"
        );
    }

    /// `MazeConfig::attach_block_price` plumbing: an inadmissible
    /// `(pi, v)` returns the *configured* last-resort price, not the
    /// `ATTACH_BLOCK_PRICE` const — the sweep knob must reach the
    /// offer table's block value (`docs/results.md` pick).
    #[test]
    fn test_attach_offer_block_price_passthrough() {
        // Obs-sealed stub → no admissible candidate (same fixture
        // arm as `test_attach_offer_scoring`'s immovable case).
        let mut fx = attach_fx(false);
        fx.occ
            .rasterize(0, &RectDbu::new(950, 700, 1050, 790), Occupant::Obs(3), None);
        let mut hits = Vec::new();
        let mut keys = Vec::new();
        let mut offer = |block_price: u32| {
            attach_offer(
                &fx.db,
                &fx.tech,
                &fx.tracks,
                &fx.g,
                &fx.topo,
                &fx.vias,
                &fx.occ,
                &fx.mask,
                0,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                &mut hits,
                &mut keys,
                block_price,
                &mut AttachBlockers::default(),
            )
            .price
        };
        assert_eq!(offer(ATTACH_BLOCK_PRICE), ATTACH_BLOCK_PRICE);
        assert_eq!(offer(7), 7, "inadmissible offer must return the configured price");
    }

    /// Wave-steering fixture: node0 = (0,1000) strict driver attach;
    /// nodes 1/2 = (1000,1000)/(2000,1000) are the two projected
    /// attach nodes of the sink pins. pin1's stub at node1 crosses a
    /// foreign Net(7) sliver (offer 8); every other attach stub is
    /// clean (offer 0). `attach` is the per-pin attach set under
    /// test.
    struct SteerFx {
        tech: TechDb,
        tracks: Vec<LayerTracks>,
        db: DesignDb,
        g: NetGraph,
        topo: NetTopo,
        vias: ViaTable,
        occ: Occupancy,
        mask: HullMask,
        adj: NetAdj,
    }

    fn steer_fx(attach: Vec<Vec<u32>>) -> SteerFx {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let g = NetGraph {
            net: NetId(0),
            nodes: (0..3)
                .map(|ix| RouteNode {
                    layer: LayerId(0),
                    ix,
                    iy: 1,
                })
                .collect(),
            edges: vec![
                crate::drt::graph::RouteEdge {
                    a: 0,
                    b: 1,
                    axis: Axis::X,
                },
                crate::drt::graph::RouteEdge {
                    a: 0,
                    b: 2,
                    axis: Axis::X,
                },
            ],
            via_edges: vec![],
            pin_nodes: vec![
                (PinId(0), vec![0]),
                (PinId(1), vec![]),
                (PinId(2), vec![]),
            ],
        };
        let mut db = DesignDb::new();
        for (name, driver) in [("drv", true), ("p1", false), ("p2", false)] {
            db.pin_names.push(db.strings.intern(name));
            db.pin_dirs.push(crate::interner::PinDir::Input);
            db.pin_cells.push(None);
            db.pin_macro_pins.push(None);
            db.pin_lib_pins.push(None);
            db.pin_nets.push(Some(NetId(0)));
            db.pin_offset_x_dbu.push(0);
            db.pin_offset_y_dbu.push(0);
            db.pin_io_layer.push(None);
            db.pin_is_driver.push(driver);
        }
        // p1's rect sits above the nodes (stubs run up to y=900);
        // p2's below (stubs run down to y=1100) — the foreign sliver
        // hits only p1's node1 stub.
        db.pin_io_rects.push(vec![]);
        db.pin_io_rects
            .push(vec![(LayerId(0), RectDbu::new(500, 500, 2500, 900))]);
        db.pin_io_rects
            .push(vec![(LayerId(0), RectDbu::new(500, 1100, 2500, 1500))]);
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 3];
        db.net_pin_ids = vec![PinId(0), PinId(1), PinId(2)];
        let mut occ = toy_occ(&tech);
        occ.rasterize(0, &RectDbu::new(950, 600, 1050, 700), Occupant::Net(7), None);
        let mask = HullMask::new(&db, &tech);
        let vias = ViaTable::default();
        let topo = NetTopo {
            attach,
            projected: vec![false, true, true],
            attachable: vec![true, true, true],
            access: vec![vec![], vec![], vec![]],
            cover: PinCover::new(),
        };
        let adj = NetAdj::new(&g, &topo, &tech, &tracks, &vias, &mask);
        SteerFx {
            tech,
            tracks,
            db,
            g,
            topo,
            vias,
            occ,
            mask,
            adj,
        }
    }

    /// The attempt-constant offer table `route_one_net` builds —
    /// recomputed here so the wave tests exercise `attach_offer`,
    /// not hand-written prices. Blocker sets are per-node like
    /// production; the tests read prices only, so each node gets a
    /// throwaway.
    fn steer_offers(fx: &SteerFx) -> Vec<Vec<AttachOffer>> {
        let mut hits = Vec::new();
        let mut keys = Vec::new();
        fx.topo
            .attach
            .iter()
            .enumerate()
            .map(|(pi, ids)| {
                ids.iter()
                    .map(|&v| {
                        attach_offer(
                            &fx.db,
                            &fx.tech,
                            &fx.tracks,
                            &fx.g,
                            &fx.topo,
                            &fx.vias,
                            &fx.occ,
                            &fx.mask,
                            pi,
                            v,
                            0,
                            false,
                            OccMode::Enabled,
                            &ResHist::default(),
                            &mut hits,
                            &mut keys,
                            ATTACH_BLOCK_PRICE,
                            &mut AttachBlockers::default(),
                        )
                    })
                    .collect()
            })
            .collect()
    }

    /// Price view of an offer row for the wave tests' `u32` asserts.
    fn offer_prices(row: &[AttachOffer]) -> Vec<u32> {
        row.iter().map(|o| o.price).collect()
    }

    /// `AttachOffer` rows from bare prices — `cls` is irrelevant to
    /// the wave-pricing tests (they exercise `.price` only).
    fn offer_rows(rows: &[Vec<u32>]) -> Vec<Vec<AttachOffer>> {
        rows.iter()
            .map(|r| {
                r.iter()
                    .map(|&p| AttachOffer {
                        price: p,
                        cls: OFFER_CLEAN,
                    })
                    .collect()
            })
            .collect()
    }

    /// A `NetRun` seeded at the driver attach node, ready for one
    /// `extend_once` round.
    fn steer_run<'t>(fx: &'t SteerFx) -> NetRun<'t> {
        let mut run = NetRun::new(
            &fx.topo,
            &fx.adj,
            fx.g.nodes.len(),
            fx.g.pin_nodes.len(),
            fx.g.edges.len() + fx.g.via_edges.len() + fx.adj.relax.len(),
        );
        run.in_tree[0] = true;
        run.tree_nodes.push(0);
        run.connected[0] = true;
        run
    }

    /// The prove-it-red core: pin1's nearest attach node (1) carries
    /// a foreign-contested stub (offer 8), the farther node (2) is
    /// clean (offer 0). Unsteered, the `(dist, node)` tie at cost 1
    /// pops node1; steered, `attach_w` prices node1 at +8 and the
    /// wave reaches the clean corridor instead.
    #[test]
    fn test_extend_once_steer_prefers_clean_attach() {
        let fx = steer_fx(vec![vec![0], vec![1, 2], vec![2]]);
        let offers = steer_offers(&fx);
        assert_eq!(offer_prices(&offers[1]), vec![OCC_PENALTY, 0], "{offers:?}");

        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                None,
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::default(),
                &mut RoutePhases::default(),
            )
            .expect("unsteered wave must connect");
        assert_eq!(pi, 1);
        assert!(run.in_tree[1] && !run.in_tree[2], "unsteered picks node1");
        assert_eq!(stats.steer_paid, 0);

        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                Some(&offers),
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::RelativeMin,
                &mut RoutePhases::default(),
            )
            .expect("steered wave must connect");
        assert_eq!(pi, 1, "the same pin connects — via the clean node");
        assert!(
            !run.in_tree[1] && run.in_tree[2],
            "steered wave must reach node2, not the contested node1"
        );
        assert_eq!(stats.steer_paid, 0, "the winning offer was clean");
        assert_eq!(stats.steer_blocked, 0);
    }

    /// `attach_w` aggregates `min` over unconnected attachable member
    /// pins: pin2's clean offer at the shared node1 zeroes pin1's
    /// contested one, so the surcharge stays uniform and the wave
    /// keeps today's cheapest-path choice (prove-it-red: `max` or
    /// first-pin aggregation prices node1 at +8 and diverts to
    /// node2).
    #[test]
    fn test_extend_once_steer_min_aggregation() {
        let fx = steer_fx(vec![vec![0], vec![1], vec![1, 2]]);
        let offers = steer_offers(&fx);
        assert_eq!(offer_prices(&offers[1]), vec![OCC_PENALTY], "{offers:?}");
        assert_eq!(offer_prices(&offers[2]), vec![0, 0], "{offers:?}");

        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                Some(&offers),
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::RelativeMin,
                &mut RoutePhases::default(),
            )
            .expect("steered wave must connect");
        assert_eq!(pi, 1);
        assert!(
            run.in_tree[1] && !run.in_tree[2],
            "min aggregation: node1 stays free for pin2 — node1 wins"
        );
    }

    /// Steering can change *which* pin the wave serves first: with
    /// pin1 reachable only through the contested node1 and pin2 only
    /// through the clean node2, the steered wave connects pin2 —
    /// the contested corridor is left for a later round.
    #[test]
    fn test_extend_once_steer_redirects_pin() {
        let fx = steer_fx(vec![vec![0], vec![1], vec![2]]);
        let offers = steer_offers(&fx);

        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                None,
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::default(),
                &mut RoutePhases::default(),
            )
            .expect("unsteered wave must connect");
        assert_eq!(pi, 1, "unsteered: the contested node1 wins the tie");
        assert!(run.in_tree[1] && !run.in_tree[2]);

        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                Some(&offers),
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::RelativeMin,
                &mut RoutePhases::default(),
            )
            .expect("steered wave must connect");
        assert_eq!(pi, 2, "steered: the clean node2 serves pin2 first");
        assert!(!run.in_tree[1] && run.in_tree[2]);
        assert!(run.connected[2] && !run.connected[1]);
    }

    /// `steer_blocked` counts against the *configured*
    /// `attach_block_price`, not the const: pin1's only attach node
    /// carries a blocked offer of 7, so the second `extend_once`
    /// round's winning node prices `attach_w[v] == 7` — counted as
    /// blocked iff the configured price is 7, paid either way.
    #[test]
    fn test_extend_once_steer_blocked_custom_price() {
        let fx = steer_fx(vec![vec![0], vec![1], vec![2]]);
        // pin1's attach node blocked at the custom price; pin2's clean.
        let offers = offer_rows(&[vec![0], vec![7], vec![0]]);
        let round = |stats: &mut AttachStats, block_price: u32| {
            let mut run = steer_run(&fx);
            // Round 1 serves pin2 through the clean node2 (w = 0).
            run.extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                Some(&offers),
                stats,
                block_price,
                SteerSurcharge::RelativeMin,
                &mut RoutePhases::default(),
            )
            .expect("steered wave must connect pin2");
            // Round 2 is forced through pin1's blocked node1 (w = 7).
            run.extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &ResHist::default(),
                Some(&offers),
                stats,
                block_price,
                SteerSurcharge::RelativeMin,
                &mut RoutePhases::default(),
            )
            .expect("steered wave must connect pin1");
        };

        let mut stats = AttachStats::default();
        round(&mut stats, 7);
        assert_eq!(stats.steer_paid, 7, "the blocked offer is still paid");
        assert_eq!(stats.steer_blocked, 1, "w == configured price counts blocked");

        let mut stats = AttachStats::default();
        round(&mut stats, ATTACH_BLOCK_PRICE);
        assert_eq!(stats.steer_paid, 7);
        assert_eq!(
            stats.steer_blocked, 0,
            "the shipped const no longer matches a swept price"
        );
    }

    // --- Bounded attach surcharge (`drt-wave-steer-bounded`) ---------

    /// `attach_surcharge_table` pins (tests.md §1): the pure per-round
    /// normalization. Fixture topology: pin0→{0} (connected in every
    /// case — excluded), pin1→{1,2}, pin2→{2}; node 3 is never an
    /// attach target. `offers` is parallel to `topo.attach`.
    #[test]
    fn test_attach_surcharge_table() {
        let topo = || NetTopo {
            attach: vec![vec![0], vec![1, 2], vec![2]],
            projected: vec![false; 3],
            attachable: vec![true; 3],
            access: vec![vec![], vec![], vec![]],
            cover: PinCover::new(),
        };
        let connected = [true, false, false];
        let table = |offers: &[Vec<AttachOffer>], mode: SteerSurcharge| {
            attach_surcharge_table(&topo(), &connected, offers, 4, mode)
        };

        // Mixed offers with a clean target: `base == 0`, so
        // `RelativeMin` degenerates to the raw table — identical to
        // `Absolute`.
        let offers = offer_rows(&[vec![0], vec![8, 4], vec![0]]);
        let (w_rel, b_rel) = table(&offers, SteerSurcharge::RelativeMin);
        let (w_abs, b_abs) = table(&offers, SteerSurcharge::Absolute);
        assert_eq!(b_rel, 0);
        assert_eq!(b_abs, 0);
        assert_eq!(w_rel, w_abs);
        assert_eq!(
            w_rel,
            vec![0, 8, 0, 0],
            "node3 is a non-target; node2's min offer is the clean 0"
        );

        // Uniform positive offers: `RelativeMin` zeroes every target
        // and returns the round minimum as `base`; `Absolute` keeps
        // the raw prices.
        let offers = offer_rows(&[vec![0], vec![7, 7], vec![7]]);
        let (w_rel, b_rel) = table(&offers, SteerSurcharge::RelativeMin);
        let (w_abs, b_abs) = table(&offers, SteerSurcharge::Absolute);
        assert_eq!(b_rel, 7);
        assert_eq!(w_rel, vec![0, 0, 0, 0]);
        assert_eq!(b_abs, 0);
        assert_eq!(w_abs, vec![0, 7, 7, 0]);

        // Non-target exclusion: pin2 unattachable → its offer never
        // reaches the table or `base`; only pin1's offers count.
        let mut topo = topo();
        topo.attachable[2] = false;
        let offers = offer_rows(&[vec![0], vec![8, 4], vec![9]]);
        let (w_rel, b_rel) =
            attach_surcharge_table(&topo, &connected, &offers, 4, SteerSurcharge::RelativeMin);
        let (w_abs, b_abs) =
            attach_surcharge_table(&topo, &connected, &offers, 4, SteerSurcharge::Absolute);
        assert_eq!(b_rel, 4, "base is pin1's min offer — pin2's 9 is excluded");
        assert_eq!(w_rel, vec![0, 4, 0, 0]);
        assert_eq!(w_abs, vec![0, 8, 4, 0]);
        assert_eq!(b_abs, 0);

        // Empty target set: every pin connected → `base == 0`, all-zero
        // table under both modes.
        let connected_all = [true, true, true];
        for mode in [SteerSurcharge::Absolute, SteerSurcharge::RelativeMin] {
            let (w, b) =
                attach_surcharge_table(&topo, &connected_all, &offers, 4, mode);
            assert_eq!(b, 0, "{mode:?}: no targets → no base");
            assert_eq!(w, vec![0; 4], "{mode:?}: no targets → zero table");
        }
    }

    /// Uniform-offer degeneration (tests.md §1): every unconnected
    /// attachable pin offers the same positive price — the
    /// all-`ATTACH_BLOCK_PRICE` hard-iteration frontier the bounded
    /// variant exists to defuse. All three waves must connect the
    /// same pins through the same attach nodes; `RelativeMin` must
    /// also match the unsteered settle count (`pq_pops`) — uniform
    /// offers normalize to a zero surcharge, i.e. the unsteered
    /// frontier. The steered census still reports the raw charge —
    /// `steer_paid == attach_block_price` per round via `w[v] + base`
    /// recovery, `steer_blocked` counted against the raw price.
    /// (`Absolute` may settle strictly more: its inflated target `f`
    /// lets stale tree seeds interleave — the bloat being bounded.)
    #[test]
    fn test_extend_once_steer_uniform_offers_degenerate() {
        let fx = steer_fx(vec![vec![0], vec![1], vec![2]]);
        let offers = offer_rows(&[vec![0], vec![ATTACH_BLOCK_PRICE], vec![ATTACH_BLOCK_PRICE]]);
        let mut route_shape = Vec::new();
        let mut pops = Vec::new();
        let mut paid = Vec::new();
        for (offers_arg, surcharge) in [
            (None, SteerSurcharge::default()),
            (Some(&offers[..]), SteerSurcharge::Absolute),
            (Some(&offers[..]), SteerSurcharge::RelativeMin),
        ] {
            let mut stats = AttachStats::default();
            let mut phases = RoutePhases::default();
            let mut run = steer_run(&fx);
            let mut pis = Vec::new();
            for _ in 0..2 {
                pis.push(
                    run.extend_once(
                        &fx.g,
                        &fx.tracks,
                        &fx.tech,
                        &fx.vias,
                        &fx.occ,
                        0,
                        0,
                        false,
                        OccMode::Enabled,
                        &ResHist::default(),
                        offers_arg,
                        &mut stats,
                        ATTACH_BLOCK_PRICE,
                        surcharge,
                        &mut phases,
                    )
                    .expect("wave must connect"),
                );
            }
            route_shape.push((pis, run.in_tree.clone()));
            pops.push(phases.pq_pops);
            paid.push((stats.steer_paid, stats.steer_blocked));
        }
        for mode in 1..3 {
            assert_eq!(
                route_shape[0], route_shape[mode],
                "every mode must pick the same pins/nodes on uniform offers"
            );
        }
        assert_eq!(
            pops[0], pops[2],
            "RelativeMin must settle exactly the unsteered frontier \
             when every offer is uniform"
        );
        assert_eq!(paid[0], (0, 0), "unsteered pays no attach price");
        assert_eq!(
            paid[1],
            (2 * ATTACH_BLOCK_PRICE as u64, 2),
            "Absolute reports the raw charge per round"
        );
        assert_eq!(
            paid[2], paid[1],
            "RelativeMin's `w[v] + base` recovery reports the same raw charge"
        );
    }

    // --- Occupancy differential oracle ---------------------------------
    //
    // `RefOccupancy` is the pre-swap per-layer `BTreeMap<i32, Line>`
    // occupancy, verbatim from before the dense track-indexed rewrite
    // (sharing `Line`, `Interval`, `Occupant`, `Hit`, `SKIP_CHUNK`,
    // `insert`, `rebuild_from`). The seeded op stream below must
    // produce identical `Hit` sequences — order included — on both
    // structures; `RefMark` keeps the old coordinate payload while
    // `Mark` keeps the slot index, with `coords_*`/`tracks` resolving
    // between them.

    #[derive(Clone, Copy, Debug)]
    struct RefMark {
        x_axis: bool,
        layer: u8,
        line: i32,
        iv: Interval,
    }

    struct RefOccupancy {
        lines_x: Vec<BTreeMap<i32, Line>>,
        lines_y: Vec<BTreeMap<i32, Line>>,
        halfw: Vec<i32>,
        spc: Vec<i32>,
    }

    impl RefOccupancy {
        fn new(tech: &TechDb) -> Self {
            let n = tech.routing_layers.len();
            Self {
                lines_x: vec![BTreeMap::new(); n],
                lines_y: vec![BTreeMap::new(); n],
                halfw: tech
                    .routing_layers
                    .iter()
                    .map(|l| l.width_dbu / 2)
                    .collect(),
                spc: tech
                    .routing_layers
                    .iter()
                    .map(|l| l.min_spacing_dbu())
                    .collect(),
            }
        }

        fn rasterize(
            &mut self,
            tracks: &[LayerTracks],
            layer: u8,
            r: &RectDbu,
            who: Occupant,
            mut log: Option<&mut Vec<RefMark>>,
        ) {
            let l = layer as usize;
            let (w2, s) = (self.halfw[l], self.spc[l]);
            let tx = &tracks[l].tracks_x;
            let a = tx.partition_point(|&t| t <= r.xl - w2 - s);
            let b = tx.partition_point(|&t| t < r.xh + w2 + s);
            for &t in &tx[a..b] {
                let iv = Interval {
                    lo: r.yl,
                    hi: r.yh,
                    perp_lo: r.xl,
                    perp_hi: r.xh,
                    who,
                };
                Occupancy::insert(self.lines_x[l].entry(t).or_default(), iv);
                if let Some(m) = log.as_deref_mut() {
                    m.push(RefMark {
                        x_axis: true,
                        layer,
                        line: t,
                        iv,
                    });
                }
            }
            let ty = &tracks[l].tracks_y;
            let a = ty.partition_point(|&t| t <= r.yl - w2 - s);
            let b = ty.partition_point(|&t| t < r.yh + w2 + s);
            for &t in &ty[a..b] {
                let iv = Interval {
                    lo: r.xl,
                    hi: r.xh,
                    perp_lo: r.yl,
                    perp_hi: r.yh,
                    who,
                };
                Occupancy::insert(self.lines_y[l].entry(t).or_default(), iv);
                if let Some(m) = log.as_deref_mut() {
                    m.push(RefMark {
                        x_axis: false,
                        layer,
                        line: t,
                        iv,
                    });
                }
            }
        }

        fn unmark(&mut self, m: &RefMark) {
            let map = if m.x_axis {
                &mut self.lines_x[m.layer as usize]
            } else {
                &mut self.lines_y[m.layer as usize]
            };
            if let Some(line) = map.get_mut(&m.line)
                && let Some(pos) = line.ivs.iter().position(|iv| *iv == m.iv)
            {
                line.ivs.remove(pos);
                Occupancy::rebuild_from(line, pos / SKIP_CHUNK);
            }
        }

        fn scan_wire(&self, axis: Axis, layer: u8, t: i32, c: i32, d: i32, out: &mut Vec<Hit>) {
            let l = layer as usize;
            let (w2, s) = (self.halfw[l], self.spc[l]);
            let map = match axis {
                Axis::X => &self.lines_y[l],
                Axis::Y => &self.lines_x[l],
            };
            let Some(line) = map.get(&t) else {
                return;
            };
            let (qlo, qhi) = (c - w2 - s, d + w2 + s);
            let (slo, shi) = (c - w2, d + w2);
            for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
                if line.max_hi[ci] <= qlo {
                    continue;
                }
                for iv in chunk {
                    if iv.lo >= qhi {
                        return;
                    }
                    if iv.hi > qlo {
                        out.push(Hit {
                            iv: *iv,
                            line: t,
                            layer,
                            x_axis: matches!(axis, Axis::Y),
                            lo: iv.lo.max(slo),
                            hi: iv.hi.min(shi),
                        });
                    }
                }
            }
        }

        fn scan_rect(&self, layer: u8, r: &RectDbu, out: &mut Vec<Hit>) {
            let l = layer as usize;
            let (w2, s) = (self.halfw[l], self.spc[l]);
            let re = RectDbu::new(r.xl - s, r.yl - s, r.xh + s, r.yh + s);
            for (&t, line) in self.lines_y[l].range(re.yl - w2 - s..=re.yh + w2 + s) {
                for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
                    if line.max_hi[ci] <= re.xl {
                        continue;
                    }
                    for iv in chunk {
                        if iv.lo >= re.xh {
                            break;
                        }
                        if iv.hi > re.xl && iv.perp_lo < re.yh && iv.perp_hi > re.yl {
                            out.push(Hit {
                                iv: *iv,
                                line: t,
                                layer,
                                x_axis: false,
                                lo: iv.lo.max(r.xl),
                                hi: iv.hi.min(r.xh),
                            });
                        }
                    }
                }
            }
            for (&t, line) in self.lines_x[l].range(re.xl - w2 - s..=re.xh + w2 + s) {
                for (ci, chunk) in line.ivs.chunks(SKIP_CHUNK).enumerate() {
                    if line.max_hi[ci] <= re.yl {
                        continue;
                    }
                    for iv in chunk {
                        if iv.lo >= re.yh {
                            break;
                        }
                        if iv.hi > re.yl && iv.perp_lo < re.xh && iv.perp_hi > re.xl {
                            out.push(Hit {
                                iv: *iv,
                                line: t,
                                layer,
                                x_axis: true,
                                lo: iv.lo.max(r.yl),
                                hi: iv.hi.min(r.yh),
                            });
                        }
                    }
                }
            }
        }
    }

    /// xorshift64* — deterministic op stream for the differential
    /// test (no external RNG dependency).
    struct Xor64(u64);

    impl Xor64 {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }
        fn span(&mut self) -> i32 {
            // Rect/query coordinate: covers every track list's extent
            // plus off-edge space so empty-band windows occur.
            -1500 + self.below(7500) as i32
        }
    }

    /// Four routing layers with distinct width/spacing pairs so the
    /// band arithmetic differs per layer.
    fn diff_tech() -> TechDb {
        let mut tech = TechDb::new();
        for (i, (w, s)) in [(140, 140), (160, 160), (170, 130), (150, 150)]
            .into_iter()
            .enumerate()
        {
            let name = tech.strings.intern(&format!("l{i}"));
            tech.routing_layers.push(RoutingLayer {
                name,
                dir: LayerDir::Horizontal,
                pitch_dbu: 340,
                width_dbu: w,
                offset_dbu: 0,
                pitch_x_dbu: 340,
                pitch_y_dbu: 340,
                offset_x_dbu: 0,
                offset_y_dbu: 0,
                tracks_x: vec![],
                tracks_y: vec![],
                res_per_sq: 0.0,
                cap_per_sq_um: 0.0,
                edge_cap_per_um: 0.0,
                spacing_dbu: s,
                spacing_table: vec![],
                area_dbu2: 0,
                min_enclosed_area_dbu2: 0,
                thickness_dbu: 0,
                antenna: None,
            });
        }
        tech
    }

    /// Mixed track lists: uniform, irregular-spaced, and one layer
    /// with an empty axis each way — the no-line-window arm.
    fn diff_tracks() -> Vec<LayerTracks> {
        vec![
            LayerTracks {
                tracks_x: vec![0, 1000, 2000, 3000],
                tracks_y: vec![0, 1000, 2000, 3000],
            },
            LayerTracks {
                tracks_x: vec![-320, 150, 930, 2155, 3900, 5150],
                tracks_y: vec![10, 480, 2990],
            },
            LayerTracks {
                tracks_x: vec![],
                tracks_y: vec![0, 170, 340, 510],
            },
            LayerTracks {
                tracks_x: vec![100, 300, 500],
                tracks_y: vec![],
            },
        ]
    }

    fn rand_rect(rng: &mut Xor64) -> RectDbu {
        // Shape classes: degenerate (xl==xh), long-thin both ways,
        // and large — small rects still band-mark lines while off-
        // edge and empty-window rects exercise the zero-line arms.
        let (xl, yl) = (rng.span(), rng.span());
        let (w, h) = match rng.below(4) {
            0 => (0, rng.below(3000) as i32),
            1 => (rng.below(300) as i32, 3000 + rng.below(4000) as i32),
            2 => (3000 + rng.below(4000) as i32, rng.below(300) as i32),
            _ => (rng.below(2000) as i32, rng.below(2000) as i32),
        };
        RectDbu::new(xl, yl, xl + w, yl + h)
    }

    fn rand_who(rng: &mut Xor64) -> Occupant {
        let n = rng.below(64) as u32;
        match rng.below(4) {
            0 => Occupant::Obs(if rng.below(16) == 0 { u32::MAX } else { n }),
            1 => Occupant::Net(n),
            2 => Occupant::Pin(n),
            _ => Occupant::ObsPin(n),
        }
    }

    fn who_key(w: Occupant) -> (u8, u32) {
        match w {
            Occupant::Obs(n) => (0, n),
            Occupant::Net(n) => (1, n),
            Occupant::Pin(n) => (2, n),
            Occupant::ObsPin(n) => (3, n),
        }
    }

    /// Every `Hit` field as a sortable key.
    type HitKey = (i32, u8, bool, i32, i32, i32, i32, i32, i32, (u8, u32));

    /// Ordering the emitted `Vec`s must be identical — a sorted
    /// multiset check would hide a permutation the raw comparison
    /// catches.
    fn hit_key(h: &Hit) -> HitKey {
        (
            h.line,
            h.layer,
            h.x_axis,
            h.lo,
            h.hi,
            h.iv.lo,
            h.iv.hi,
            h.iv.perp_lo,
            h.iv.perp_hi,
            who_key(h.iv.who),
        )
    }

    fn assert_hits_eq(new: &[Hit], oracle: &[Hit], ctx: &str) {
        let a: Vec<_> = new.iter().map(hit_key).collect();
        let b: Vec<_> = oracle.iter().map(hit_key).collect();
        assert_eq!(a, b, "{ctx}: hit sequence differs ({a:?} vs {b:?})");
    }

    /// Differential test: the dense `Occupancy` must reproduce the
    /// BTreeMap oracle's `Hit` sequences exactly — window endpoints,
    /// mark/unmark churn, duplicate intervals, empty axes, and
    /// off-grid rects included.
    #[test]
    fn test_occupancy_differential() {
        let tech = diff_tech();
        let tracks = diff_tracks();
        for &seed in &[0x9E37_79B9_7F4A_7C15u64, 0xDEAD_BEEF_CAFE_F00D] {
            let mut rng = Xor64(seed);
            let mut occ = Occupancy::new(&tech, &tracks);
            let mut oracle = RefOccupancy::new(&tech);
            // Parallel rip-up logs: `marks[i]` and `marks_ref[i]` name
            // the same insertion (slot index vs coordinate).
            let mut marks: Vec<Mark> = Vec::new();
            let mut marks_ref: Vec<RefMark> = Vec::new();
            let mut dead: Vec<(Mark, RefMark)> = Vec::new();
            let (mut ha, mut hb) = (Vec::new(), Vec::new());

            for op in 0..5000u64 {
                let ctx = format!("seed {seed:#x} op {op}");
                match rng.below(20) {
                    // ~40%: rasterize a random rect; ~1 in 8 repeats
                    // the insert so equal `iv`s stack up on a line.
                    0..=7 => {
                        let layer = rng.below(4) as u8;
                        let (r, who) = (rand_rect(&mut rng), rand_who(&mut rng));
                        let reps = 1 + (rng.below(8) == 0) as usize;
                        for _ in 0..reps {
                            occ.rasterize(layer, &r, who, Some(&mut marks));
                            oracle.rasterize(&tracks, layer, &r, who, Some(&mut marks_ref));
                        }
                    }
                    // ~15%: rip up a random live mark; a fifth of the
                    // time re-unmark a dead one (no-op unless a
                    // duplicate `iv` is still live — exercised by the
                    // duplicate-insert arm above).
                    8..=10 => {
                        if !dead.is_empty() && (marks.is_empty() || rng.below(5) == 0) {
                            let i = rng.below(dead.len() as u64) as usize;
                            occ.unmark(&dead[i].0);
                            oracle.unmark(&dead[i].1);
                        } else if !marks.is_empty() {
                            let i = rng.below(marks.len() as u64) as usize;
                            occ.unmark(&marks[i]);
                            oracle.unmark(&marks_ref[i]);
                            dead.push((marks[i], marks_ref[i]));
                            marks.swap_remove(i);
                            marks_ref.swap_remove(i);
                        }
                    }
                    // ~20%: `scan_wire` on a random live track index —
                    // the oracle gets the resolved coordinate.
                    11..=14 => {
                        let layer = rng.below(4) as u8;
                        let axis = [Axis::X, Axis::Y][rng.below(2) as usize];
                        let coords = match axis {
                            Axis::X => &tracks[layer as usize].tracks_y,
                            Axis::Y => &tracks[layer as usize].tracks_x,
                        };
                        // An empty axis can never host a wire
                        // candidate — out of contract, so re-roll as
                        // a rect query on that layer instead.
                        if coords.is_empty() {
                            let r = rand_rect(&mut rng);
                            ha.clear();
                            hb.clear();
                            occ.scan_rect(layer, &r, &mut ha);
                            oracle.scan_rect(layer, &r, &mut hb);
                            assert_hits_eq(&ha, &hb, &format!("{ctx} rect (empty-axis fallback)"));
                            continue;
                        }
                        let ti = rng.below(coords.len() as u64) as usize;
                        let c = rng.span();
                        let d = c + rng.below(4000) as i32;
                        ha.clear();
                        hb.clear();
                        occ.scan_wire(axis, layer, ti as u32, c, d, &mut ha);
                        oracle.scan_wire(axis, layer, coords[ti], c, d, &mut hb);
                        assert_hits_eq(&ha, &hb, &format!("{ctx} wire"));
                    }
                    // ~25%: `scan_rect` on a random rect.
                    _ => {
                        let layer = rng.below(4) as u8;
                        let r = rand_rect(&mut rng);
                        ha.clear();
                        hb.clear();
                        occ.scan_rect(layer, &r, &mut ha);
                        oracle.scan_rect(layer, &r, &mut hb);
                        assert_hits_eq(&ha, &hb, &format!("{ctx} rect"));
                    }
                }
                assert_eq!(marks.len(), marks_ref.len(), "{ctx}: mark logs diverged");
            }

            // Deliberate arms the stream may under-hit.
            // A rect whose bands cover no track line marks nothing.
            let before = marks.len();
            occ.rasterize(
                0,
                &RectDbu::new(-60_000, -60_000, -59_000, -59_000),
                Occupant::Obs(0),
                Some(&mut marks),
            );
            oracle.rasterize(
                &tracks,
                0,
                &RectDbu::new(-60_000, -60_000, -59_000, -59_000),
                Occupant::Obs(0),
                Some(&mut marks_ref),
            );
            assert_eq!(marks.len(), before, "no-line rect must mark nothing");
            assert_eq!(marks_ref.len(), before, "oracle: no-line rect");
            // Unmark-all then reinsert — empty lines must carry no
            // tombstones and reinserted intervals behave identically.
            while let Some(m) = marks.pop() {
                let mr = marks_ref.pop().unwrap();
                occ.unmark(&m);
                oracle.unmark(&mr);
            }
            let dup = RectDbu::new(-500, -500, 500, 500);
            for _ in 0..2 {
                occ.rasterize(0, &dup, Occupant::Net(5), Some(&mut marks));
                oracle.rasterize(&tracks, 0, &dup, Occupant::Net(5), Some(&mut marks_ref));
            }
            // Full sweep: every track index on both axes, plus a
            // whole-space rect per layer.
            for layer in 0..tech.routing_layers.len() as u8 {
                let lt = &tracks[layer as usize];
                for (i, &t) in lt.tracks_y.iter().enumerate() {
                    ha.clear();
                    hb.clear();
                    occ.scan_wire(Axis::X, layer, i as u32, -10_000, 10_000, &mut ha);
                    oracle.scan_wire(Axis::X, layer, t, -10_000, 10_000, &mut hb);
                    assert_hits_eq(
                        &ha,
                        &hb,
                        &format!("seed {seed:#x} sweep wire-x l{layer} i{i}"),
                    );
                }
                for (i, &t) in lt.tracks_x.iter().enumerate() {
                    ha.clear();
                    hb.clear();
                    occ.scan_wire(Axis::Y, layer, i as u32, -10_000, 10_000, &mut ha);
                    oracle.scan_wire(Axis::Y, layer, t, -10_000, 10_000, &mut hb);
                    assert_hits_eq(
                        &ha,
                        &hb,
                        &format!("seed {seed:#x} sweep wire-y l{layer} i{i}"),
                    );
                }
                let all = RectDbu::new(-10_000, -10_000, 10_000, 10_000);
                ha.clear();
                hb.clear();
                occ.scan_rect(layer, &all, &mut ha);
                oracle.scan_rect(layer, &all, &mut hb);
                assert_hits_eq(&ha, &hb, &format!("seed {seed:#x} sweep rect l{layer}"));
            }
        }
    }

    // -----------------------------------------------------------------
    // ResHist / shape_cells pins (drt-res-hist, tests.md §1)
    // -----------------------------------------------------------------

    /// `cells` must project a committed rect onto exactly the
    /// `(x_axis, line_idx)` slots `rasterize` marks — the read and
    /// write sides see the same grid by construction.
    #[test]
    fn test_shape_cells_buckets() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let mut occ = Occupancy::new(&tech, &tracks);
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        // Per-axis quanta: both axes' coords {0,1000,2000,3000}
        // → [1000, 1000].
        assert_eq!(hist.quantum, vec![[1000, 1000]]);

        let r = RectDbu::new(-500, -300, 2500, 1700);
        let mut cells = Vec::new();
        hist.cells(&occ, 0, &r, &mut cells, CellSite::Edge);
        assert!(!cells.is_empty());
        // Line-window parity with rasterize, layer included.
        let mut marks = Vec::new();
        occ.rasterize(0, &r, Occupant::Net(7), Some(&mut marks));
        let cell_lines: BTreeSet<(u8, bool, u32)> =
            cells.iter().map(|k| (k.layer, k.x_axis, k.line_idx)).collect();
        let mark_lines: BTreeSet<(u8, bool, u32)> =
            marks.iter().map(|m| (m.layer, m.x_axis, m.line_idx)).collect();
        assert_eq!(cell_lines, mark_lines, "cells/rasterize window parity");

        // Half-open buckets at q = 1000: rects abutting at a bucket
        // multiple share no seg; overlapping interiors share it.
        // Same y band → identical !x_axis line sets, so the seg sets
        // compare directly.
        let segs_of = |xl: i32, xh: i32| -> BTreeSet<i32> {
            let rr = RectDbu::new(xl, -300, xh, 1700);
            let mut v = Vec::new();
            hist.cells(&occ, 0, &rr, &mut v, CellSite::Edge);
            v.iter()
                .filter(|k| !k.x_axis)
                .map(|k| k.seg)
                .collect::<BTreeSet<_>>()
        };
        let (a, b, c) = (segs_of(1000, 2000), segs_of(2000, 3000), segs_of(1500, 2500));
        assert_eq!(a, BTreeSet::from([1]));
        assert_eq!(b, BTreeSet::from([2]));
        assert!(a.is_disjoint(&b), "abutting rects share no seg");
        assert_eq!(a.intersection(&c).copied().collect::<Vec<_>>(), vec![1]);
        assert_eq!(b.intersection(&c).copied().collect::<Vec<_>>(), vec![2]);

        // Negative coordinates bucket via div_euclid: -1 → -1, not 0.
        let neg = segs_of(-1, 500);
        assert!(neg.contains(&-1), "negative coord must floor-bucket");
        assert!(neg.contains(&0));

        // Degenerate lo == hi extent still emits one seg per line.
        let degen = segs_of(1500, 1500);
        assert_eq!(degen, BTreeSet::from([1]));

        // Non-routing layer index emits nothing.
        let mut out = Vec::new();
        hist.cells(&occ, 1, &r, &mut out, CellSite::Edge);
        assert!(out.is_empty(), "layer 1 is out of bounds on a 1-layer fixture");
    }

    /// Per-axis quantum (model.md §2): split-pitch tracks must keep
    /// each axis's own gap — the merged x+y diff would interleave the
    /// two grids into buckets far below either pitch.
    #[test]
    fn test_res_hist_quantum_per_axis() {
        let tech = toy_tech();
        let tracks = vec![LayerTracks {
            tracks_x: vec![0, 460, 920, 1380],
            tracks_y: vec![0, 340, 680, 1020],
        }];
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        assert_eq!(hist.quantum, vec![[460, 340]]);
    }

    /// The committed-rect discipline: `cells` on the `± w/2`
    /// endcapped `span_rect` yields 7 keys; the un-endcapped
    /// `exempt_obs` paint drops the two endcap buckets — callers must
    /// pass committed rects.
    #[test]
    fn test_shape_cells_endcap() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = Occupancy::new(&tech, &tracks);
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        let key = |x_axis: bool, line_idx: u32, seg: i32| ResKey {
            layer: 0,
            x_axis,
            line_idx,
            seg,
        };
        let cells_of = |r: &RectDbu| -> BTreeSet<ResKey> {
            let mut v = Vec::new();
            hist.cells(&occ, 0, r, &mut v, CellSite::Edge);
            v.into_iter().collect()
        };
        // span_rect(Axis::X, w2=70, line=1000, lo=1000, hi=2000).
        let committed = span_rect(Axis::X, 70, 1000, 1000, 2000);
        assert_eq!(committed, RectDbu::new(930, 930, 2070, 1070));
        assert_eq!(
            cells_of(&committed),
            BTreeSet::from([
                key(true, 1, 0),
                key(true, 1, 1),
                key(true, 2, 0),
                key(true, 2, 1),
                key(false, 1, 0),
                key(false, 1, 1),
                key(false, 1, 2),
            ])
        );
        // The paint rect [1000,930,2000,1070] loses the endcap cells
        // (false,1,0) and (false,1,2).
        assert_eq!(
            cells_of(&RectDbu::new(1000, 930, 2000, 1070)),
            BTreeSet::from([
                key(true, 1, 0),
                key(true, 1, 1),
                key(true, 2, 0),
                key(true, 2, 1),
                key(false, 1, 1),
            ])
        );
    }

    /// Write side: foreign hits accumulate `demand(h)` into a
    /// deduplicated `BTreeSet`; `apply` bumps each key once per call
    /// and saturates at `RES_HIST_CAP`.
    #[test]
    fn test_res_hist_demand_and_apply() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let mut occ = Occupancy::new(&tech, &tracks);
        let mut hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        // Two foreign wires on the probe's line inside its spacing
        // band — overlapping demand sets.
        commit_wire(&mut occ, 2200, 2400, 1000);
        commit_wire(&mut occ, 2150, 2350, 1000);
        let own_rect = span_rect(Axis::X, 70, 1000, 1000, 2000);
        let mut hits = Vec::new();
        occ.scan_wire(Axis::X, 0, 1, 1000, 2000, &mut hits);
        assert_eq!(hits.len(), 2, "both foreign wires must hit");
        let mut out = BTreeSet::new();
        let mut out_pins = BTreeSet::new();
        let mut demand = BTreeSet::new();
        {
            let mut rctx = ResCtx {
                occ: &occ,
                hist: &hist,
                demand: &mut demand,
            };
            record_hits(
                LayerId(0),
                &hits,
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            );
            // A second identical probe demands nothing new — dedup
            // across hits, probes, and iterations.
            record_hits(
                LayerId(0),
                &hits,
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            );
        }
        assert_eq!(out.len(), 2, "two distinct foreign collisions");
        assert!(!demand.is_empty(), "foreign hits must demand cells");
        let n = demand.len();
        hist.apply(&demand);
        assert!(demand.iter().all(|k| hist.get(k) == 1));
        hist.apply(&demand);
        assert!(demand.iter().all(|k| hist.get(k) == 2));
        // Cap: at CAP stays; above CAP clamps down to it.
        let k = *demand.iter().next().unwrap();
        hist.map.insert(k, RES_HIST_CAP);
        hist.apply(&demand);
        assert_eq!(hist.get(&k), RES_HIST_CAP);
        hist.map.insert(k, u32::MAX);
        hist.apply(&demand);
        assert_eq!(hist.get(&k), RES_HIST_CAP);
        assert_eq!(demand.len(), n);
    }

    /// The window-edge fallback: hits whose cell intersections are
    /// both empty still record their scanned line's bucketed keys —
    /// including a `lo > hi` gap hit.
    #[test]
    fn test_res_hist_fallback() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = Occupancy::new(&tech, &tracks);
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        let key = |x_axis: bool, line_idx: u32, seg: i32| ResKey {
            layer: 0,
            x_axis,
            line_idx,
            seg,
        };
        let iv = |lo: i32, hi: i32, plo: i32, phi: i32| Interval {
            lo,
            hi,
            perp_lo: plo,
            perp_hi: phi,
            who: Occupant::Net(7),
        };
        // Far-away foreign shapes: no cell intersection with the own
        // rect [930,930,2070,1070] (or its ⊕s expansion) is possible.
        let hits = vec![
            // x_axis hit on vertical line x=2000 (idx 2), extent
            // y ∈ [5000,6000] → seg 5.
            Hit {
                iv: iv(5000, 6000, 1900, 2100),
                line: 2000,
                layer: 0,
                x_axis: true,
                lo: 5000,
                hi: 6000,
            },
            // y_axis gap hit on horizontal line y=1000 (idx 1):
            // lo > hi encodes the empty overlap; the foreign bbox is
            // x ∈ [8000,9000] → seg 8.
            Hit {
                iv: iv(8000, 9000, 1900, 2100),
                line: 1000,
                layer: 0,
                x_axis: false,
                lo: 9000,
                hi: 8000,
            },
        ];
        let own_rect = span_rect(Axis::X, 70, 1000, 1000, 2000);
        let mut out = BTreeSet::new();
        let mut out_pins = BTreeSet::new();
        let mut demand = BTreeSet::new();
        let mut rctx = ResCtx {
            occ: &occ,
            hist: &hist,
            demand: &mut demand,
        };
        record_hits(
            LayerId(0),
            &hits,
            NetId(9),
            own_rect,
            &mut out,
            &mut out_pins,
            &mut rctx,
        );
        assert_eq!(
            demand,
            BTreeSet::from([key(true, 2, 5), key(false, 1, 8)]),
            "fallback must emit exactly the scanned-line bucketed keys"
        );
    }

    /// `perf-drt-res-hist-mem` closeout pin: the write path's
    /// `cells_sorted`/`intersect_sorted` must reproduce the
    /// `BTreeSet` semantics they replaced — sorted-deduped cell
    /// enumeration and merge-join intersection — end to end through
    /// `record_hits`' `demand(h)` accumulation.
    #[test]
    fn test_cells_sorted_intersect_demand_equality() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = Occupancy::new(&tech, &tracks);
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        let s = occ.spc[0];

        // `cells_sorted` ≡ `cells` collected into a `BTreeSet` — same
        // membership, sorted and deduped — over span rects, their `⊕ s`
        // expansions, the other axis, and degenerate/off-grid rects.
        let own = span_rect(Axis::X, 70, 1000, 1000, 2000);
        for r in [
            own,
            rect_expand_s(&own, s),
            span_rect(Axis::X, 70, 3000, 0, 500),
            span_rect(Axis::Y, 70, 2000, 500, 1500),
            RectDbu::new(1000, 1000, 1000, 1000),
            RectDbu::new(1234, 2345, 1234, 2345),
            RectDbu::new(-500, -300, 2500, 1700),
        ] {
            let mut v = Vec::new();
            hist.cells(&occ, 0, &r, &mut v, CellSite::Write);
            let expect: Vec<ResKey> =
                v.into_iter().collect::<BTreeSet<_>>().into_iter().collect();
            let got = cells_sorted(&hist, &occ, 0, &r);
            assert_eq!(got, expect, "cells_sorted divergence on {r:?}");
            assert!(
                got.windows(2).all(|w| w[0] < w[1]),
                "cells_sorted must stay sorted+deduped on {r:?}"
            );
        }

        // `intersect_sorted` ≡ `BTreeSet::intersection` — empty,
        // disjoint, partial, equal, and nested inputs; every common
        // key emitted exactly once, output in merge order.
        let k = |layer: u8, x_axis: bool, line_idx: u32, seg: i32| ResKey {
            layer,
            x_axis,
            line_idx,
            seg,
        };
        let a = vec![
            k(0, false, 0, 0),
            k(0, false, 1, 0),
            k(0, true, 0, 0),
            k(0, true, 0, 1),
            k(1, false, 0, 0),
        ];
        let cases: Vec<(Vec<ResKey>, Vec<ResKey>)> = vec![
            (vec![], vec![]),
            (vec![], a.clone()),
            (a.clone(), vec![]),
            (
                vec![k(0, false, 0, 0), k(0, false, 0, 1)],
                vec![k(0, true, 0, 0), k(1, false, 0, 0)],
            ),
            (
                a.clone(),
                vec![
                    k(0, false, 0, 1),
                    k(0, false, 1, 0),
                    k(0, true, 0, 0),
                    k(0, true, 1, 0),
                    k(1, false, 0, 0),
                ],
            ),
            (a.clone(), a.clone()),
            (a.clone(), a[1..3].to_vec()),
            (
                vec![k(0, false, 0, 0), k(0, false, 0, 2)],
                vec![k(0, false, 0, 1), k(0, false, 0, 3)],
            ),
        ];
        for (x, y) in cases {
            let xs: BTreeSet<ResKey> = x.iter().copied().collect();
            let ys: BTreeSet<ResKey> = y.iter().copied().collect();
            let expect: BTreeSet<ResKey> = xs.intersection(&ys).copied().collect();
            let mut out = Vec::new();
            intersect_sorted(&mut out, &x, &y);
            let got: BTreeSet<ResKey> = out.iter().copied().collect();
            assert_eq!(
                got, expect,
                "intersect_sorted divergence on {x:?} ∩ {y:?}"
            );
            assert_eq!(out.len(), expect.len(), "each common key once");
            assert!(
                out.windows(2).all(|w| w[0] < w[1]),
                "merge output must stay sorted"
            );
        }

        // `record_hits` end-to-end: `rctx.demand` must equal the
        // `BTreeSet` formulation `demand(h)` had before the merge-join
        // — `(own ⊕ s ∩ foreign) ∪ (own ∩ foreign ⊕ s)` per foreign
        // hit, `fallback_line_keys` when both intersections are empty.
        // The fixture is single-layer, so `occ.spc[h.layer]` is `s`
        // for every hit and the lazily-cached own pair is exact.
        let mut occ2 = Occupancy::new(&tech, &tracks);
        commit_wire(&mut occ2, 2200, 2400, 1000);
        commit_wire(&mut occ2, 2150, 2350, 1000);
        let own_rect = span_rect(Axis::X, 70, 1000, 1000, 2000);
        let mut hits = Vec::new();
        occ2.scan_wire(Axis::X, 0, 1, 1000, 2000, &mut hits);
        assert_eq!(hits.len(), 2, "both foreign wires must hit");
        let mut out = BTreeSet::new();
        let mut out_pins = BTreeSet::new();
        let mut demand = BTreeSet::new();
        {
            let mut rctx = ResCtx {
                occ: &occ2,
                hist: &hist,
                demand: &mut demand,
            };
            record_hits(
                LayerId(0),
                &hits,
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            );
        }
        let own_plain: BTreeSet<ResKey> =
            cells_sorted(&hist, &occ2, 0, &own_rect).into_iter().collect();
        let own_spc: BTreeSet<ResKey> = cells_sorted(
            &hist,
            &occ2,
            0,
            &rect_expand_s(&own_rect, s),
        )
        .into_iter()
        .collect();
        let mut expect = BTreeSet::new();
        for h in &hits {
            if !matches!(h.iv.who, Occupant::Net(m) | Occupant::Pin(m) if m != 9) {
                continue;
            }
            let foreign = hit_bbox(h);
            let f_plain: BTreeSet<ResKey> =
                cells_sorted(&hist, &occ2, h.layer, &foreign).into_iter().collect();
            let f_spc: BTreeSet<ResKey> = cells_sorted(
                &hist,
                &occ2,
                h.layer,
                &rect_expand_s(&foreign, s),
            )
            .into_iter()
            .collect();
            let mut d: BTreeSet<ResKey> =
                own_spc.intersection(&f_plain).copied().collect();
            d.extend(own_plain.intersection(&f_spc).copied());
            if d.is_empty() {
                expect.extend(fallback_line_keys(&hist, &occ2, h));
            } else {
                expect.extend(d);
            }
        }
        assert!(!demand.is_empty(), "foreign hits must demand cells");
        assert_eq!(
            demand, expect,
            "record_hits demand must match the BTreeSet reference"
        );
    }

    /// Read side, prove-it-red: an edge whose committed cells carry
    /// history pays `step · Σ hist` on top of the verdict extra —
    /// clean and occupied edges alike — while `hard`, `Disabled`,
    /// and `step = 0` skip the term, and a blocked edge returns
    /// `None` before any map read.
    #[test]
    fn test_edge_cost_res_hist() {
        let (tech, tracks, g, vias, cover, occ, demand) = res_hist_fixture();
        let cost = |occ: &Occupancy, res_hist: &ResHist, hard: bool, mode: OccMode| {
            let mut hits = Vec::new();
            let mut keys = Vec::new();
            edge_cost(
                &g, &tracks, &tech, &vias, occ, &[], &cover, 0, 0, 0, hard, mode, &mut hits,
                res_hist, &mut keys,
            )
        };
        // Seed: every cell the edge's committed rect covers, demand 1
        // — 7 keys (see test_shape_cells_endcap's arithmetic).
        assert_eq!(demand.len(), 7);
        let mut res_hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        res_hist.apply(&demand);
        // Clean edge: PREF_COST + step·Σhist = 1 + 4·7 = 29.
        assert_eq!(cost(&occ, &res_hist, false, OccMode::Enabled), Some(29));
        assert_eq!(
            cost(&occ, &ResHist::default(), false, OccMode::Enabled),
            Some(1)
        );
        // Hard mode and Disabled never read the store.
        assert_eq!(cost(&occ, &res_hist, true, OccMode::Enabled), Some(1));
        assert_eq!(cost(&occ, &res_hist, false, OccMode::Disabled), Some(1));
        // Occupied edge: the foreign hit still prices OCC_PENALTY and
        // the identical res term rides on top — 1 + 8 + 28 = 37.
        let mut occ_hit = Occupancy::new(&tech, &tracks);
        commit_wire(&mut occ_hit, 500, 600, 0);
        assert_eq!(
            cost(&occ_hit, &res_hist, false, OccMode::Enabled),
            Some(37)
        );
        assert_eq!(
            cost(&occ_hit, &ResHist::default(), false, OccMode::Enabled),
            Some(9)
        );
        // Obs-blocked edge: `hit_verdict` returns None first — no
        // cells are even consulted.
        let mut occ_obs = Occupancy::new(&tech, &tracks);
        occ_obs.rasterize(
            0,
            &RectDbu::new(400, -70, 600, 70),
            Occupant::Obs(0),
            None,
        );
        assert_eq!(cost(&occ_obs, &res_hist, false, OccMode::Enabled), None);
    }

    /// `step = 0` is inert on the read side even with a populated
    /// map — `pricing()` gates enumeration, so the store's contents
    /// cannot leak into costs.
    #[test]
    fn test_res_hist_step_zero_inert() {
        let (tech, tracks, g, vias, cover, occ, demand) = res_hist_fixture();
        let cost = |res_hist: &ResHist| {
            let mut hits = Vec::new();
            let mut keys = Vec::new();
            edge_cost(
                &g, &tracks, &tech, &vias, &occ, &[], &cover, 0, 0, 0, false, OccMode::Enabled,
                &mut hits, res_hist, &mut keys,
            )
        };
        let mut zero = ResHist::new(&tech, &tracks, 0);
        assert!(!zero.enabled() && !zero.pricing());
        zero.apply(&demand); // write side does not gate on step
        assert!(!zero.pricing());
        assert_eq!(cost(&zero), Some(1));
        // Same demand at the real step prices — the gate is
        // `pricing()`, not an empty map.
        let mut live = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        live.apply(&demand);
        assert_eq!(cost(&live), Some(29));
    }

    /// Read/write agreement for `cells_nonzero` (tests.md §3, R2b):
    /// on a sparse store it must emit exactly the stored cells inside
    /// the `cells` window — never a zero — while `cells` keeps
    /// enumerating the full grid for the write side. A window with
    /// no stored cells emits nothing on the read path.
    #[test]
    fn test_cells_nonzero_read_write_agreement() {
        let (tech, tracks, _g, _vias, _cover, occ, demand) = res_hist_fixture();
        let mut hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        // Sparse + dense mix: one cell at demand 3, the rest at 1.
        let dense = demand.iter().next().copied().unwrap();
        hist.apply(&demand);
        hist.apply(&BTreeSet::from([dense]));
        hist.apply(&BTreeSet::from([dense]));

        // A window strictly wider than the demand rect: the 7 stored
        // cells plus grid cells that were never demanded.
        let r = RectDbu::new(-500, -300, 2500, 1700);
        let mut full = Vec::new();
        hist.cells(&occ, 0, &r, &mut full, CellSite::Write);
        let mut nz = Vec::new();
        hist.cells_nonzero(&occ, 0, &r, &mut nz, CellSite::Edge);
        assert!(full.len() > nz.len(), "fixture must have empty cells");
        let full_set: BTreeSet<ResKey> = full.iter().copied().collect();
        let nz_set: BTreeSet<ResKey> = nz.iter().copied().collect();
        // Every emitted key is stored and inside the full window.
        assert!(nz_set.iter().all(|k| hist.map.contains_key(k)));
        assert!(nz_set.is_subset(&full_set));
        // …and it is *all* of them: nonzero == stored ∩ window.
        let stored_in_window: BTreeSet<ResKey> = full_set
            .iter()
            .copied()
            .filter(|k| hist.map.contains_key(k))
            .collect();
        assert_eq!(nz_set, stored_in_window);
        // The deduped `res_term` sum is identical either way.
        let mut f = full;
        f.sort_unstable();
        f.dedup();
        let mut n = nz;
        n.sort_unstable();
        n.dedup();
        assert_eq!(hist.res_term(&f), hist.res_term(&n));
        assert_eq!(hist.res_term(&n), RES_HIST_STEP * (demand.len() as u32 + 2));

        // Zero-demand window on live track lines: read path emits
        // nothing, write path still enumerates — the R2c asymmetry,
        // pinned.
        let empty = RectDbu::new(2000, 2000, 3000, 3000);
        let mut f2 = Vec::new();
        hist.cells(&occ, 0, &empty, &mut f2, CellSite::Write);
        let mut n2 = Vec::new();
        hist.cells_nonzero(&occ, 0, &empty, &mut n2, CellSite::Edge);
        assert!(!f2.is_empty(), "write enumeration must not gate");
        assert!(n2.is_empty(), "read path emits only stored cells");
    }

    /// Shared fixture for the `edge_cost` pins: a two-node graph whose
    /// single `Axis::X` edge spans tracks x 0→1000 on the y=0 line —
    /// committed rect `[-70,-70,1070,70]`, 7 cells at quantum 1000.
    fn res_hist_fixture() -> (
        TechDb,
        Vec<LayerTracks>,
        NetGraph,
        ViaTable,
        PinCover,
        Occupancy,
        BTreeSet<ResKey>,
    ) {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = Occupancy::new(&tech, &tracks);
        let g = NetGraph {
            net: NetId(0),
            nodes: vec![
                RouteNode {
                    layer: LayerId(0),
                    ix: 0,
                    iy: 0,
                },
                RouteNode {
                    layer: LayerId(0),
                    ix: 1,
                    iy: 0,
                },
            ],
            edges: vec![crate::drt::graph::RouteEdge {
                a: 0,
                b: 1,
                axis: Axis::X,
            }],
            via_edges: vec![],
            pin_nodes: vec![],
        };
        let vias = ViaTable {
            candidates: Vec::new(),
            pairs: vec![],
            gaps: vec![],
            unmatched: vec![],
        };
        let cover = PinCover::new();
        let hist = ResHist::new(&tech, &tracks, RES_HIST_STEP);
        let mut cells = Vec::new();
        hist.cells(
            &occ,
            0,
            &span_rect(Axis::X, 70, 0, 0, 1000),
            &mut cells,
            CellSite::Edge,
        );
        (tech, tracks, g, vias, cover, occ, cells.into_iter().collect())
    }

    // -----------------------------------------------------------------
    // Displacer rip-up pins (drt-displacer-ripup, tests.md §1–§2)
    // -----------------------------------------------------------------

    /// `record_hits`' return is the commit-loop displacer signal
    /// (`docs/e6-negotiation.md` §2.4): `true` iff ≥1 foreign
    /// `Net`/`Pin` hit was seen. `Obs`, `ObsPin`, and own-net
    /// occupants report `false`; `Pin` hits count (they land in
    /// `out_pins`, and `saw` is set before the `Net`/`_` split);
    /// duplicate hits still report `true` — the flag means "hits
    /// seen", not "set grew".
    #[test]
    fn test_record_hits_reports_foreign() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let occ = Occupancy::new(&tech, &tracks);
        let hist = ResHist::default();
        let own_rect = span_rect(Axis::X, 70, 1000, 1000, 2000);
        let mk = |who: Occupant| Hit {
            iv: Interval {
                lo: 0,
                hi: 0,
                perp_lo: 0,
                perp_hi: 0,
                who,
            },
            line: 1000,
            layer: 0,
            x_axis: true,
            lo: 0,
            hi: 0,
        };
        let mut out = BTreeSet::new();
        let mut out_pins = BTreeSet::new();
        let mut demand = BTreeSet::new();
        // Fixed walls, own-net marks — no foreign `Net`/`Pin`.
        {
            let mut rctx = ResCtx {
                occ: &occ,
                hist: &hist,
                demand: &mut demand,
            };
            assert!(!record_hits(
                LayerId(0),
                &[mk(Occupant::Obs(0)), mk(Occupant::ObsPin(3)), mk(Occupant::Net(9))],
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            ));
        }
        assert!(out.is_empty() && out_pins.is_empty());
        // Foreign `Net` hits → true; two identical hits still report
        // true (hits seen, not deduped-set growth).
        {
            let mut rctx = ResCtx {
                occ: &occ,
                hist: &hist,
                demand: &mut demand,
            };
            assert!(record_hits(
                LayerId(0),
                &[mk(Occupant::Net(7)), mk(Occupant::Net(7))],
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            ));
        }
        assert_eq!(out.len(), 1);
        out.clear();
        // Foreign `Pin` hits → true through `out_pins` — `saw` must be
        // set before the `Net`/`_` split.
        {
            let mut rctx = ResCtx {
                occ: &occ,
                hist: &hist,
                demand: &mut demand,
            };
            assert!(record_hits(
                LayerId(0),
                &[mk(Occupant::Pin(7))],
                NetId(9),
                own_rect,
                &mut out,
                &mut out_pins,
                &mut rctx,
            ));
        }
        assert!(out.is_empty());
        assert_eq!(out_pins.len(), 1);
    }

    /// `probe_collisions` ORs the per-arm `record_hits` flags: `true`
    /// iff `own` recorded ≥1 foreign hit across all probes — the
    /// `Wire` and `Rect` arms are covered here; `ViaFp`/`Stub` share
    /// the same `hit |=` accumulation.
    #[test]
    fn test_probe_collisions_reports_hit() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let mut occ = Occupancy::new(&tech, &tracks);
        commit_wire(&mut occ, 1500, 1600, 1000);
        let vias = ViaTable::default();
        let cover = PinCover::new();
        let res = ResHist::default();
        let run = |probes: &[EdgeProbe]| {
            let mut prov = BTreeSet::new();
            let mut prov_pins = BTreeSet::new();
            let mut hits = Vec::new();
            let mut demand = BTreeSet::new();
            let hit = probe_collisions(
                &occ,
                &vias,
                &cover,
                probes,
                NetId(9),
                &mut prov,
                &mut prov_pins,
                &mut hits,
                &res,
                &mut demand,
            );
            (hit, prov, prov_pins)
        };
        // Clean probes — an empty line and a far rect — report false.
        let (hit, prov, prov_pins) = run(&[
            EdgeProbe::Wire {
                axis: Axis::X,
                l: 0,
                ti: 2,
                c: 0,
                d: 500,
            },
            EdgeProbe::Rect {
                l: 0,
                r: RectDbu::new(0, 2500, 500, 2600),
            },
        ]);
        assert!(!hit && prov.is_empty() && prov_pins.is_empty());
        // The `Wire` arm hits the committed foreign wire on y=1000.
        let (hit, prov, _) = run(&[EdgeProbe::Wire {
            axis: Axis::X,
            l: 0,
            ti: 1,
            c: 1000,
            d: 2000,
        }]);
        assert!(hit);
        assert!(prov.iter().any(|c| c.a == NetId(7) && c.b == NetId(9)));
        // The `Rect` arm hits the same mark through `scan_rect`.
        let (hit, prov, _) = run(&[EdgeProbe::Rect {
            l: 0,
            r: RectDbu::new(1400, 900, 1700, 1100),
        }]);
        assert!(hit);
        assert!(!prov.is_empty());
        // A duplicated probe still reports true.
        let (hit, _, _) = run(&[
            EdgeProbe::Wire {
                axis: Axis::X,
                l: 0,
                ti: 1,
                c: 1000,
                d: 2000,
            },
            EdgeProbe::Wire {
                axis: Axis::X,
                l: 0,
                ti: 1,
                c: 1000,
                d: 2000,
            },
        ]);
        assert!(hit);
    }

    /// Two guided nets forced through the same single-track corridor:
    /// both snapshot-searches pick the identical path, the first
    /// committer's marks are live when the second's `probe_collisions`
    /// runs, and `prov` records the (net0, net1) collision. The
    /// `RipupMode` branch then decides `bad`: `BothParties` re-queues
    /// both parties (attempted 2 next iteration), `Displacer`
    /// re-queues only the hitting committer (attempted 1) — the
    /// direct bad-set membership proof (`docs/e6-negotiation.md`
    /// §2.4).
    #[test]
    fn test_displacer_ripup_bad_set() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        // Net k's graph: four nodes on the y=1000 line at x = 0..3000,
        // driver pin at node 0, sink pin at node 3.
        let corridor = |net: NetId, p0: PinId, p1: PinId| NetGraph {
            net,
            nodes: (0..4)
                .map(|ix| RouteNode {
                    layer: LayerId(0),
                    ix,
                    iy: 1,
                })
                .collect(),
            edges: (0..3)
                .map(|a| crate::drt::graph::RouteEdge {
                    a,
                    b: a + 1,
                    axis: Axis::X,
                })
                .collect(),
            via_edges: vec![],
            pin_nodes: vec![(p0, vec![0]), (p1, vec![3])],
        };
        let graphs = [
            corridor(NetId(0), PinId(0), PinId(1)),
            corridor(NetId(1), PinId(2), PinId(3)),
        ];
        let mut db = DesignDb::new();
        for i in 0..4u32 {
            db.pin_names.push(db.strings.intern(&format!("p{i}")));
            db.pin_dirs.push(crate::interner::PinDir::Input);
            db.pin_cells.push(None);
            db.pin_macro_pins.push(None);
            db.pin_lib_pins.push(None);
            db.pin_nets.push(Some(NetId(i / 2)));
            db.pin_offset_x_dbu.push(0);
            db.pin_offset_y_dbu.push(0);
            db.pin_io_layer.push(None);
            db.pin_io_rects.push(vec![]);
            db.pin_is_driver.push(i % 2 == 0);
        }
        db.net_names.push(db.strings.intern("n0"));
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 2, 4];
        db.net_pin_ids = vec![PinId(0), PinId(1), PinId(2), PinId(3)];
        let join = GuideJoin {
            nets: vec![(NetId(0), Vec::new()), (NetId(1), Vec::new())],
            ..Default::default()
        };
        let topo = || NetTopo {
            attach: vec![vec![0], vec![3]],
            projected: vec![false, false],
            attachable: vec![true, true],
            access: vec![vec![], vec![]],
            cover: PinCover::new(),
        };
        let topos = vec![topo(), topo()];
        let vias = ViaTable::default();
        let mask = HullMask::new(&db, &tech);
        let max_iters = 3;
        let run = |ripup: RipupMode| {
            route_prepared(
                &db,
                &tech,
                &tracks,
                &join,
                &topos,
                Occupancy::new(&tech, &tracks),
                &mask,
                &|i, _| graphs[i].clone(),
                &vias,
                &MazeConfig {
                    ripup,
                    max_iters,
                    threads: 1,
                    ..MazeConfig::default()
                },
                None,
                std::time::Instant::now(),
            )
            .0
        };
        let both = run(RipupMode::BothParties);
        let disp = run(RipupMode::Displacer);
        // The fixture really produced a provisional collision —
        // without it the bad-set difference proves nothing.
        assert!(both.iter_stats[0].prov_collisions > 0);
        assert!(disp.iter_stats[0].prov_collisions > 0);
        // bad-set membership: BothParties re-queues both parties of
        // the prov collision (attempted 2); Displacer re-queues only
        // the hitting committer net1 (attempted 1) — net0's marks
        // were never cleared, so its route survives untouched.
        assert_eq!(both.iter_stats[1].attempted, 2);
        assert_eq!(disp.iter_stats[1].attempted, 1);
        // `bad[i+1] ⊆ bad[i]` under Displacer — a kept net can never
        // be pulled back in. The exceptions are the blocker rip-up
        // extension's grant boundaries (`drt-neg-attach-stub`,
        // generalized by `drt-neg-wave-blockers`, iterated by
        // `drt-neg-wave-residual` Phase B): each window re-queues
        // committed blocker-owner nets next to the failed set, so
        // `attempted` may grow once per window boundary — at
        // iteration `max_iters + j · (SOFT_ITERS + 1)` for each
        // fired window j — here when wave-dead net1's kind-2
        // blocker owner net0 joined the re-queue.
        let grant = ATTACH_EXT_SOFT_ITERS as usize + 1;
        let base = max_iters as usize;
        assert!(
            disp
                .iter_stats
                .windows(2)
                .enumerate()
                .all(|(k, w)| {
                    let it = k + 1;
                    let window_boundary = it >= base
                        && (it - base).is_multiple_of(grant)
                        && (it - base) / grant < ATTACH_EXT_MAX_WINDOWS as usize;
                    window_boundary || w[0].attempted >= w[1].attempted
                }),
            "{:?}",
            disp.iter_stats
        );
        // Every extension window really fired — `max_iters` base
        // iterations plus `ATTACH_EXT_MAX_WINDOWS` grants of
        // `ATTACH_EXT_SOFT_ITERS` soft + one new hard each.
        assert_eq!(
            disp.iter_stats.len(),
            max_iters as usize
                + ATTACH_EXT_MAX_WINDOWS as usize * (ATTACH_EXT_SOFT_ITERS as usize + 1)
        );
        // Same end state: net0 keeps its route, net1 cannot coexist
        // on the corridor and lands unrouted; the final occ is clean.
        for r in [&both, &disp] {
            assert_eq!(r.nets.len(), 1);
            assert_eq!(r.nets[0].net, NetId(0));
            assert_eq!(r.unrouted.len(), 1);
            assert_eq!(r.unrouted[0].net, NetId(1));
            assert!(r.collisions.is_empty());
            assert!(r.pin_collisions.is_empty());
            // `drt-neg-wave-frontier-clean` Phase A records: the
            // death record and pin detail are presence-paired,
            // every measured death drains the PQ (`Exhausted`),
            // and no `NoPath` pin's attach set reached `R`.
            let u = &r.unrouted[0];
            assert_eq!(u.wave_death.is_some(), !u.wave_pins.is_empty());
            if let Some(d) = &u.wave_death {
                assert_eq!(d.kind, WaveDeathKind::Exhausted);
                assert_eq!(d.pq_remaining, 0);
                for p in &u.wave_pins {
                    assert_eq!(p.attach_reached, 0);
                }
            }
        }
        assert_ne!(route_digest(&both), route_digest(&disp));
    }

    /// `RipupMode::ResHistOnly` resolves on the configured
    /// `res_hist_step`: step 0 must produce the both-parties route
    /// byte-identically — the "res-hist-only keeps step-0 identical"
    /// proof — while a nonzero step takes the displacer rule.
    #[test]
    fn test_ripup_res_hist_only_resolution() {
        let tech = toy_tech();
        let tracks = toy_tracks();
        let corridor = |net: NetId, p0: PinId, p1: PinId| NetGraph {
            net,
            nodes: (0..4)
                .map(|ix| RouteNode {
                    layer: LayerId(0),
                    ix,
                    iy: 1,
                })
                .collect(),
            edges: (0..3)
                .map(|a| crate::drt::graph::RouteEdge {
                    a,
                    b: a + 1,
                    axis: Axis::X,
                })
                .collect(),
            via_edges: vec![],
            pin_nodes: vec![(p0, vec![0]), (p1, vec![3])],
        };
        let graphs = [
            corridor(NetId(0), PinId(0), PinId(1)),
            corridor(NetId(1), PinId(2), PinId(3)),
        ];
        let mut db = DesignDb::new();
        for i in 0..4u32 {
            db.pin_names.push(db.strings.intern(&format!("p{i}")));
            db.pin_dirs.push(crate::interner::PinDir::Input);
            db.pin_cells.push(None);
            db.pin_macro_pins.push(None);
            db.pin_lib_pins.push(None);
            db.pin_nets.push(Some(NetId(i / 2)));
            db.pin_offset_x_dbu.push(0);
            db.pin_offset_y_dbu.push(0);
            db.pin_io_layer.push(None);
            db.pin_io_rects.push(vec![]);
            db.pin_is_driver.push(i % 2 == 0);
        }
        db.net_names.push(db.strings.intern("n0"));
        db.net_names.push(db.strings.intern("n1"));
        db.net_pin_offsets = vec![0, 2, 4];
        db.net_pin_ids = vec![PinId(0), PinId(1), PinId(2), PinId(3)];
        let join = GuideJoin {
            nets: vec![(NetId(0), Vec::new()), (NetId(1), Vec::new())],
            ..Default::default()
        };
        let topo = || NetTopo {
            attach: vec![vec![0], vec![3]],
            projected: vec![false, false],
            attachable: vec![true, true],
            access: vec![vec![], vec![]],
            cover: PinCover::new(),
        };
        let topos = vec![topo(), topo()];
        let vias = ViaTable::default();
        let mask = HullMask::new(&db, &tech);
        let run = |ripup: RipupMode, res_hist_step: u32| {
            route_prepared(
                &db,
                &tech,
                &tracks,
                &join,
                &topos,
                Occupancy::new(&tech, &tracks),
                &mask,
                &|i, _| graphs[i].clone(),
                &vias,
                &MazeConfig {
                    ripup,
                    res_hist_step,
                    max_iters: 3,
                    threads: 1,
                    ..MazeConfig::default()
                },
                None,
                std::time::Instant::now(),
            )
            .0
        };
        // step 0 → both-parties: identical `iter_stats` to the
        // explicit `BothParties` run (digest equality covers the
        // whole `RouteDb`).
        let rh0 = run(RipupMode::ResHistOnly, 0);
        let bp = run(RipupMode::BothParties, 0);
        assert_eq!(route_digest(&rh0), route_digest(&bp));
        // step > 0 → displacer: identical to the explicit `Displacer`
        // run at the same step.
        let rh4 = run(RipupMode::ResHistOnly, RES_HIST_STEP);
        let dp = run(RipupMode::Displacer, RES_HIST_STEP);
        assert_eq!(route_digest(&rh4), route_digest(&dp));
        assert_eq!(rh4.iter_stats[1].attempted, 1);
    }

    /// Undirected CSR `NetAdj` over `n` nodes — `member_*`/`relax`
    /// empty; the hop BFS reads only `adj_start`/`adj_to`.
    fn csr_adj(n: usize, edges: &[(u32, u32)]) -> NetAdj {
        let mut start = vec![0u32; n + 1];
        for &(a, b) in edges {
            start[a as usize + 1] += 1;
            start[b as usize + 1] += 1;
        }
        for i in 0..n {
            start[i + 1] += start[i];
        }
        let mut adj_to = vec![0u32; start[n] as usize];
        let mut adj_eidx = vec![0u32; start[n] as usize];
        let mut fill = start.clone();
        for (ei, &(a, b)) in edges.iter().enumerate() {
            for (x, y) in [(a, b), (b, a)] {
                let p = fill[x as usize] as usize;
                adj_to[p] = y;
                adj_eidx[p] = ei as u32;
                fill[x as usize] += 1;
            }
        }
        NetAdj {
            member_start: vec![0; n + 1],
            member_pin: Vec::new(),
            relax: Vec::new(),
            adj_start: start,
            adj_to,
            adj_eidx,
        }
    }

    /// `perf-drt-jpeg-2` S1: the level-synchronous parallel hop BFS
    /// must produce the identical `hop[]` the serial expansion does —
    /// pinned on a graph wide enough to engage the `par_iter` level
    /// path (frontier ≥ `PAR_BFS_LEVEL_MIN`).
    #[test]
    fn test_compute_hop_serial_parallel_identical() {
        // node 0 = sole attach target; nodes 1..=600 hang off it
        // (level-1 frontier 600); nodes 601..=1200 hang off those
        // (level-2 frontier 600 → parallel expansion); node 1201 is
        // isolated → `u32::MAX`.
        let n = 1202usize;
        let mut edges = Vec::new();
        for i in 1..=600u32 {
            edges.push((0, i));
            edges.push((i, 600 + i));
        }
        let adj = csr_adj(n, &edges);
        let topo = NetTopo {
            attach: vec![vec![0]],
            projected: vec![false],
            attachable: vec![true],
            access: vec![vec![]],
            cover: PinCover::new(),
        };
        let connected = vec![false];
        let run = |parallel: bool| {
            let hop: Vec<AtomicU32> =
                (0..n).map(|_| AtomicU32::new(u32::MAX)).collect();
            compute_hop(&topo, &adj, &connected, &hop, parallel);
            hop.iter()
                .map(|h| h.load(Ordering::Relaxed))
                .collect::<Vec<_>>()
        };
        let serial = run(false);
        let parallel = run(true);
        assert_eq!(serial, parallel);
        assert_eq!(serial[0], 0);
        assert_eq!(serial[1], 1);
        assert_eq!(serial[600], 1);
        assert_eq!(serial[601], 2);
        assert_eq!(serial[1200], 2);
        assert_eq!(serial[1201], u32::MAX);
    }

    /// `perf-drt-jpeg-2` S1 contended shape: a level-1 frontier ≥
    /// `PAR_BFS_LEVEL_MIN` whose members share out-neighbors — the
    /// diamond/shared-sink case where same-level claimants race the
    /// CAS. `hop[]` values are CAS-independent (every claimant
    /// writes the same `level`), so the pin guards the fold/reduce
    /// frontier collection and level correctness under contention,
    /// not CAS dedup itself.
    #[test]
    fn test_compute_hop_parallel_shared_sink() {
        // node 0 = sole attach target; nodes 1..=600 are the level-1
        // frontier (parallel expansion engages at ≥512); node 600+i
        // is i's private level-2 child; nodes 2000..=2003 are
        // out-neighbors of ALL 600 frontier nodes — 600 same-level
        // claimants race each sink's CAS; node 3000 is isolated.
        let n = 3001usize;
        let mut edges = Vec::new();
        for i in 1..=600u32 {
            edges.push((0, i));
            edges.push((i, 600 + i));
            for s in 2000..=2003u32 {
                edges.push((i, s));
            }
        }
        let adj = csr_adj(n, &edges);
        let topo = NetTopo {
            attach: vec![vec![0]],
            projected: vec![false],
            attachable: vec![true],
            access: vec![vec![]],
            cover: PinCover::new(),
        };
        let connected = vec![false];
        let run = |parallel: bool| {
            let hop: Vec<AtomicU32> =
                (0..n).map(|_| AtomicU32::new(u32::MAX)).collect();
            compute_hop(&topo, &adj, &connected, &hop, parallel);
            hop.iter()
                .map(|h| h.load(Ordering::Relaxed))
                .collect::<Vec<_>>()
        };
        let serial = run(false);
        let parallel = run(true);
        assert_eq!(serial, parallel);
        assert_eq!(serial[0], 0);
        assert_eq!(serial[1], 1);
        assert_eq!(serial[600], 1);
        // Private children and shared sinks are both level 2.
        assert_eq!(serial[601], 2);
        assert_eq!(serial[1200], 2);
        assert!(serial[2000..=2003].iter().all(|&h| h == 2));
        assert_eq!(serial[3000], u32::MAX);
    }

    /// `perf-drt-jpeg-2` S2: the wave's hot census bumps fold into
    /// `res_hist.stats` once per round — the totals must equal the
    /// per-pop/per-arc counts exactly (bit-identical to the old
    /// per-event bumps).
    #[test]
    fn test_extend_once_stats_fold_totals() {
        let fx = steer_fx(vec![vec![0], vec![1, 2], vec![2]]);
        let res_hist = ResHist::default();
        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        let mut ph = RoutePhases::default();
        let pi = run
            .extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &res_hist,
                None,
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::default(),
                &mut ph,
            )
            .expect("wave must connect");
        assert_eq!(pi, 1);
        let rt = res_hist.stats.totals();
        // One seed pop + the first target pop; two arcs priced on
        // the seed's expansion; no memo hits on a cold `ecost`.
        assert_eq!(rt.pops, ph.pq_pops);
        assert_eq!(rt.pops, 2);
        assert_eq!(rt.cost_calls, 2);
        assert_eq!(rt.cost_hits, 0);
    }

    /// `perf-drt-jpeg-2` S6a: `BinaryHeap::from` heapify produces the
    /// identical pop sequence as n pushes — pinned by running the
    /// same seed multiset both ways. MAX-hop seeds still drain on
    /// wave-death (their pops/`edge_cost` calls are `res_hist.stats`
    /// semantics — C4), so an all-connected run pops the MAX seed
    /// and reports `None`.
    #[test]
    fn test_extend_once_all_max_hop_returns_none() {
        let fx = steer_fx(vec![vec![0], vec![1, 2], vec![2]]);
        let res_hist = ResHist::default();
        let mut stats = AttachStats::default();
        let mut run = steer_run(&fx);
        run.connected[1] = true;
        run.connected[2] = true;
        let mut ph = RoutePhases::default();
        assert!(
            run.extend_once(
                &fx.g,
                &fx.tracks,
                &fx.tech,
                &fx.vias,
                &fx.occ,
                0,
                0,
                false,
                OccMode::Enabled,
                &res_hist,
                None,
                &mut stats,
                ATTACH_BLOCK_PRICE,
                SteerSurcharge::default(),
                &mut ph,
            )
            .is_none()
        );
        // Seed (MAX,0) pops, expands to (MAX,1)/(MAX,2), both pop
        // and drain — the counters record the full dead-wave work.
        let rt = res_hist.stats.totals();
        assert_eq!(rt.pops, 3);
        assert_eq!(rt.cost_calls, 2);
        assert_eq!(ph.pq_pops, 3);
    }

    /// `perf-drt-jpeg-2` S5b: the attempt-pair cache engages only
    /// above the node/byte gates — small fixtures always miss, and
    /// the byte cap rejects overflow inserts.
    #[test]
    fn test_attempt_cache_gates() {
        let cache = AttemptCache::new();
        // Below the node gate → rejected even with a qualifying byte
        // count.
        let small = Arc::new(AttemptPair {
            g: square_graph(),
            adj: csr_adj(4, &[(0, 1), (1, 2), (2, 3)]),
            bytes: ATTEMPT_CACHE_MIN_BYTES,
        });
        assert!(!cache.insert(0, small));
        assert!(cache.get(0).is_none());
        assert_eq!(cache.bytes(), 0);

        let big = |bytes: usize| {
            Arc::new(AttemptPair {
                g: NetGraph {
                    net: NetId(0),
                    nodes: vec![
                        RouteNode {
                            layer: LayerId(0),
                            ix: 0,
                            iy: 0,
                        };
                        ATTEMPT_CACHE_MIN_NODES
                    ],
                    edges: Vec::new(),
                    via_edges: Vec::new(),
                    pin_nodes: Vec::new(),
                },
                adj: csr_adj(1, &[]),
                bytes,
            })
        };
        let half = ATTEMPT_CACHE_CAP_BYTES / 2 + 1;
        let p1 = big(half);
        assert!(cache.insert(1, p1.clone()));
        assert!(Arc::ptr_eq(&cache.get(1).unwrap(), &p1));
        assert_eq!(cache.bytes(), half);
        // `inner.bytes + p2.bytes > CAP` → rejected.
        let p2 = big(half);
        assert!(!cache.insert(2, p2));
        assert!(cache.get(2).is_none());
    }
}
