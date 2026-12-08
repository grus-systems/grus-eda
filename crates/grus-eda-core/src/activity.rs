//! Per-net switching-activity resolution: turns annotation (VCD/SAIF), SDC
//! clocks, and the measured OpenSTA seed defaults into one resolved
//! `{density, prob}` record per net.
//!
//! The fill order is the measured precedence (docs/results.md 2026-11-21 N7,
//! refined 2026-12-08 n7-residual-sweep OR-6): constant cone → clock →
//! `-global` override → annotation → `-pins` → `-input_ports` →
//! input/undriven → leftover `Default` — then the unified
//! propagation pass (seq Q=D copy plus combinational evaluation: a
//! Kahn-ordered pass, then a cyclic fixed point over the leftover
//! sequential-feedback cones) overwrites `Default` entries it can derive
//! (`Propagated`), ungrounded or non-converged cones land `unknown`
//! `{0, 0}` (the measured semantics), and every remaining `Default`
//! becomes `unknown` `{0, 0}`.
//!
//! Annotation matches in the pin namespace (the dump's `$scope`/`INSTANCE`
//! paths): a dump entry resolves a design pin, and a pin annotates its net
//! iff it is the net's driver. Flat internal net names in a dump are dead
//! entries — OpenSTA annotates pins, and a net's annotated value is its
//! driver pin's (docs/results.md N7 P4).
//!
//! Counts, not rates: `ResolvedActivity::eff_toggles` is the number of
//! effective transitions over the report window (`window_s`), so the power
//! arithmetic downstream (`switching_w`, `pin_internal_power`) is identical
//! for annotated and seeded nets. The defined conversion is
//! `count = rate × window_s`; `window_s` is `vcd.duration_s` when a dump is
//! loaded and positive, else `1.0` (absolute-density mode — counts then equal
//! rates numerically and the window cancels in `switching_w` regardless).

use crate::bool_expr;
use crate::design_db::DesignDb;
use crate::interner::{CellId, NetId, PinId, SymbolId};
use crate::lib_db::LibDb;
use crate::readers::vcd::{SignalActivity, VcdActivity};
use crate::sta::sdc::Sdc;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

/// Where a net's resolved activity came from. Labels mirror OpenSTA's
/// `get_property <pin> activity` source column; `Sequential` is declared
/// for a possible measured source and never emitted (OpenSTA prints
/// `propagated` for the Q=D copy).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ActivityOrigin {
    /// VCD/SAIF dump entry resolving to the net's driver pin.
    Annotated,
    /// Net driven by an SDC `create_clock` source port.
    Clock,
    /// `-global` override.
    Global,
    /// `set_power_activity -pins` / `-input_ports` — an explicit user
    /// set, measured source label `user` (P0b). Sits below
    /// `global`/`clock`/`constant`/`annotation`; `-pins` entries sit
    /// above `-input_ports` entries (n7-residual-sweep OR-6
    /// measurements — OpenSTA resolves the two user forms and the
    /// dump in one temporal last-wins slot, so the dump wins under
    /// the canonical defaults-then-annotate flow).
    User,
    /// Input-port-driven or undriven net.
    Input,
    /// Combinational propagation: gate-function evaluation over resolved
    /// inputs, level-ordered over the net graph.
    Propagated,
    /// Sequential rules (AP3) — declared, never emitted.
    Sequential,
    /// `function : "0"/"1"` cone.
    Constant,
    /// Unresolvable cone — the post-pass fill for every net the seeds
    /// and propagation left `Default` (`{0, 0}`, measured).
    Unknown,
    /// Interim fill during resolution: converted to `Unknown` after the
    /// propagation pass, so `Default` never appears in a finished
    /// `ActivityResolution`.
    Default,
}

impl ActivityOrigin {
    /// The source column label, as OpenSTA's activity accessor prints it
    /// (`annotated` stands in for its per-mechanism `vcd`/`saif`).
    pub fn label(self) -> &'static str {
        match self {
            Self::Annotated => "annotated",
            Self::Clock => "clock",
            Self::Global => "global",
            Self::User => "user",
            Self::Input => "input",
            Self::Propagated => "propagated",
            Self::Sequential => "sequential",
            Self::Constant => "constant",
            Self::Unknown => "unknown",
            Self::Default => "default",
        }
    }
}

/// A resolved {density, prob} override, density in transitions/second.
/// `-activity a` is clock-normalized (`a × f_clk`), `-density d` is per
/// library time unit — the conversion happens at the call site (no CLI
/// flag in AP1); the API always carries absolute rates.
#[derive(Clone, Copy, Debug)]
pub struct ActivitySetting {
    pub density_per_s: f64,
    pub prob_one: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ActivityOverrides {
    /// `-global`: hits every non-clock non-constant net — beats annotation,
    /// input, and the leftover fill (measured).
    pub global: Option<ActivitySetting>,
    /// `-input`: replaces the input default; also the leftover fill value.
    pub input: Option<ActivitySetting>,
    /// `-input_ports`: user annotation on input-port-driven nets —
    /// `{density, P}` absolute, origin `user`. Port drivers only;
    /// undriven nets keep `input` (measured: `s_input_ports`'s `n_float`
    /// reads `input` `5e6/0.5`). Shares OpenSTA's temporal last-wins
    /// slot with dump annotation — the dump wins under the canonical
    /// defaults-then-annotate flow (n7-residual-sweep OR-6
    /// `prec_ud`/`prec_ud_rev`); loses to `-global`, `clock`,
    /// `constant`, and `-pins`.
    pub input_ports: Option<ActivitySetting>,
    /// `-pins <list>`: per-pin user overrides, origin `user`. The call
    /// site resolves pin names to `PinId`s (name resolution is a caller
    /// concern, same as the `-activity` rate normalization). An entry
    /// annotates its net iff the pin is the net's driver — identical to
    /// the dump-annotation rule (`annotation_net_of`): input ports and
    /// instance output pins drive; sink pins and output ports are dead
    /// `user` entries, counted in `dead_user_entries` (OpenSTA instead
    /// honors `-pins` on non-driver pins as live per-pin activity —
    /// the named per-pin-vs-per-net residual, n7-residual-sweep OR-6
    /// `prec_pud`/`mbw_pinport`). Last entry wins on a duplicate pin
    /// (measured: OpenSTA's repeated `set_power_activity -pins` is
    /// last-wins, n7-residual-sweep OR-6 `prec_dup`/`mbw_dup`). Shares
    /// the dump's temporal last-wins slot — the dump wins under the
    /// canonical defaults-then-annotate flow (OR-6 `mbw_pud`/
    /// `mbw_pud_rev`), so annotation sits above; `-pins` vs
    /// `-input_ports` precedence is a recorded choice — OpenSTA
    /// cannot express the overlap (`-pins` rejects port objects,
    /// STA-0332).
    pub pins: Vec<(PinId, ActivitySetting)>,
}

/// One net's resolved activity.
#[derive(Clone, Copy, Debug)]
pub struct ResolvedActivity {
    /// `P(net = 1)`; `None` only for an `Annotated` net whose dump never
    /// defined the state (matches the old `prob_one() == None` semantics:
    /// a `when` literal on it is inexpressible).
    pub prob_one: Option<f64>,
    /// Effective transitions over `window_s`: exact `eff_toggles()` for
    /// `Annotated`, `density_per_s × window_s` for every seeded origin —
    /// counts, not rates (the recorded representation choice).
    pub eff_toggles: f64,
    pub origin: ActivityOrigin,
}

pub struct ActivityResolution {
    /// One entry per net, indexed by `NetId`.
    pub nets: Vec<ResolvedActivity>,
    /// The report window: `vcd.duration_s` when `> 0`, else `1.0` so
    /// absolute densities pass through (counts == rates numerically).
    pub window_s: f64,
    /// Nets per origin — the `report_activity_annotation` split shape,
    /// per net (OpenSTA's split is per pin; recorded difference).
    pub origin_counts: BTreeMap<String, usize>,
    /// Nets ending `Unknown` because the driver pin's `function` was
    /// unparseable, over a parse/eval bound, or named variables matching
    /// no input pin of the cell (AP2 diagnostic — counted at
    /// `comb_funcs` build for every origin, plus eval-side failures).
    pub unresolvable_functions: usize,
    /// Dump entries matching no driver pin — flat internal net names,
    /// sink pins, unknown names. Diagnostic only.
    pub dead_annotation_entries: usize,
    /// `pins` entries whose pin is not a net driver (a sink pin, an
    /// output port, or a pin with no net) — dead `user` entries, the
    /// `dead_annotation_entries` analogue for the `-pins` arm.
    /// Diagnostic only; a driver entry is never dead even when a
    /// higher-precedence arm claims its net first — the pin *was*
    /// resolved (matching `annotation_net_of`'s contract). OpenSTA
    /// honors non-driver `-pins` entries as live per-pin activity —
    /// watt-visible (n7-residual-sweep OR-6 `prec_pud`/`mbw_pinport`);
    /// ours drops them — the named per-pin-vs-per-net residual.
    pub dead_user_entries: usize,
    /// Cyclic-fixed-point candidates still changing when
    /// `CYCLIC_MAX_SWEEPS` hit — their `Propagated` values are
    /// unconverged iterates (picorv32's deep cones converge
    /// geometrically too slowly for the cap; docs/results.md N7).
    /// Zero on gcd/mbs; nonzero is a named residual, not an error.
    pub cyclic_unconverged: usize,
}

/// A combinational driver pin's parsed `function` with its
/// function-referenced input nets, in variable order.
struct CombFunc {
    expr: bool_expr::BoolExpr,
    input_nets: Vec<NetId>,
    /// Precompiled Shannon evaluators for `expr`, shared across every
    /// net driven by the same interned `function` string; `None` when
    /// any tree exceeds the `MAX_OPS` budget — `eval_producer` then
    /// runs the runtime `bool_expr` calls, whose `None` surface is
    /// identical by construction.
    compiled: Option<Rc<CompiledFunc>>,
}

/// Arena-compiled `prob`/`sensitivity` evaluators for one gate
/// `function`, shared by all nets on that function.
struct CompiledFunc {
    prob: bool_expr::CompiledExpr,
    /// `sens[i]` is input `i`'s sensitization — `input_nets`/`p_in`
    /// are built in `parse` var order, so index `i` is var `i`.
    sens: Vec<bool_expr::CompiledExpr>,
}

/// Compiles `prob` plus every input's `sensitivity` for one parsed gate
/// function. All-or-nothing: a single over-budget tree makes the whole
/// function take the runtime path, reproducing exactly the
/// `Unresolvable`/`Ok` mix the uncompiled calls would produce.
fn compile_func(expr: &bool_expr::BoolExpr, nvars: usize) -> Option<Rc<CompiledFunc>> {
    let prob = bool_expr::CompiledExpr::of_prob(expr)?;
    let mut sens = Vec::with_capacity(nvars);
    for i in 0..nvars {
        sens.push(bool_expr::CompiledExpr::of_sensitivity(expr, i)?);
    }
    Some(Rc::new(CompiledFunc { prob, sens }))
}

/// One parse per `function`, built once before the seed pass and shared
/// by `constant_cone` (3-valued marking) and `propagate_combinational`.
/// Indexed by `NetId`: `Some` for every net whose driver pin sits on a
/// `!is_sequential && !is_latch` cell and whose `LibPin.function` parsed
/// and resolved all vars to nets. `function: None` is not a failure and
/// produces `None` uncounted; a parse `None` or a var matching no pin /
/// a pin with no net counts `unresolvable` — at build, for any origin
/// (PG forms like `!VPWR+VGND` parse fine but their vars match no
/// design pin and land here).
fn comb_function_table(
    design: &DesignDb,
    lib: &LibDb,
    unresolvable: &mut usize,
) -> Vec<Option<CombFunc>> {
    let mut table: Vec<Option<CombFunc>> =
        (0..design.num_nets()).map(|_| None).collect();
    // Thousands of instances share a handful of `function` strings
    // (`and2_1`, `mux2_1`, ...): compile each interned function once.
    let mut compiled_cache: HashMap<SymbolId, Option<Rc<CompiledFunc>>> = HashMap::new();
    for (n, slot) in table.iter_mut().enumerate() {
        let Some(drv) = design.net_driver(NetId(n as u32)) else {
            continue;
        };
        let Some(cell) = design.pin_cells[drv.0 as usize] else {
            continue;
        };
        let Some(lib_cell) = design.cell_lib_ids[cell.0 as usize]
            .map(|lc| &lib.cells[lc.0 as usize])
        else {
            continue;
        };
        if lib_cell.is_sequential || lib_cell.is_latch {
            continue;
        }
        let Some(func) = design.pin_lib_pins[drv.0 as usize]
            .and_then(|lp| lib.pins[lp.0 as usize].function)
        else {
            continue; // no function to evaluate — not counted
        };
        let Some((expr, vars)) = bool_expr::parse(lib.strings.resolve(func)) else {
            *unresolvable += 1;
            continue;
        };
        let mut input_nets = Vec::with_capacity(vars.len());
        let mut ok = true;
        for v in &vars {
            // A var matching no pin, or a pin with no net, makes the
            // function unresolvable.
            let pin = lib
                .strings
                .get(v)
                .and_then(|sym| design.pin_by_lib_name(lib, cell, sym));
            match pin.and_then(|p| design.pin_nets[p.0 as usize]) {
                Some(dep) => input_nets.push(dep),
                None => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            let compiled = compiled_cache
                .entry(func)
                .or_insert_with(|| compile_func(&expr, vars.len()))
                .clone();
            *slot = Some(CombFunc {
                expr,
                input_nets,
                compiled,
            });
        } else {
            *unresolvable += 1;
        }
    }
    table
}

/// A sequential output pin's copy rule: the net takes the resolved
/// activity of the cell's data-pin net — verbatim, or `1−P` on the
/// inverted state output.
struct SeqCopy {
    data_net: NetId,
    /// `true` when the driver pin's `function` names `state_var_n`
    /// (`"IQ_N"` — `Q_N` outputs on `*bp`/`*bn` cells).
    inverted: bool,
    /// `ff` outputs clip the copied density at `f_clk` (a registered
    /// output cannot toggle faster than the clock — measured on the
    /// `mbs` fixture, docs/results.md N7); `latch` outputs copy
    /// verbatim (a transparent latch legitimately exceeds `f_clk`;
    /// unmeasured either way — named residual).
    clip: bool,
}

/// The sequential producer table, parallel to `comb_funcs` and indexed
/// by `NetId`: `Some` for every net whose driver pin sits on an
/// `ff`/`latch` cell (the `seq` block), whose `LibCell::seq::data_pin`
/// is a bare name resolvable to a connected design pin, and whose driver
/// pin `function` names a state variable (`state_var` → verbatim,
/// `state_var_n` → `1−P`). Expression-form `next_state`/`data_in`
/// (`data_pin: None`) is never a candidate — its output nets fall to
/// `Default` → `Unknown`, the named seq-expression residual
/// (docs/results.md census); it is *not* counted in
/// `unresolvable_functions` — that counter is combinational-`function`
/// failures only. A driver function naming neither var is
/// unclassifiable (sky130 has none — every seq output pin's function is
/// `IQ` or `IQ_N`).
fn seq_function_table(design: &DesignDb, lib: &LibDb) -> Vec<Option<SeqCopy>> {
    let mut table: Vec<Option<SeqCopy>> = (0..design.num_nets()).map(|_| None).collect();
    for (n, slot) in table.iter_mut().enumerate() {
        let Some(drv) = design.net_driver(NetId(n as u32)) else {
            continue;
        };
        let Some(cell) = design.pin_cells[drv.0 as usize] else {
            continue;
        };
        let Some(lib_cell) = design.cell_lib_ids[cell.0 as usize]
            .map(|lc| &lib.cells[lc.0 as usize])
        else {
            continue;
        };
        let Some(seq) = &lib_cell.seq else { continue };
        let Some(data_sym) = seq.data_pin else { continue };
        let func = design.pin_lib_pins[drv.0 as usize]
            .and_then(|lp| lib.pins[lp.0 as usize].function);
        let inverted = if func == Some(seq.state_var) {
            false
        } else if seq.state_var_n.is_some() && func == seq.state_var_n {
            true
        } else {
            continue;
        };
        let Some(data_net) = design
            .pin_by_lib_name(lib, cell, data_sym)
            .and_then(|p| design.pin_nets[p.0 as usize])
        else {
            continue;
        };
        *slot = Some(SeqCopy {
            data_net,
            inverted,
            clip: lib_cell.is_sequential && !lib_cell.is_latch,
        });
    }
    table
}

/// Marks a net `Constant` when its driver function has a definite value
/// under 3-valued (Kleene) evaluation over the `comb_funcs` table — the
/// measured marking rule (docs/results.md 2026-11-21 N7 cp.def probe):
/// `or(1,X)=1` and `and(0,X)=0` mark even with a toggling other input
/// (absorption), while `and(1,X)`/`or(0,X)`/`xor(c,X)` do not. The
/// literal `conb` case folds in as `Const` exprs. Only
/// function-referenced inputs gate marking (an unreferenced floating
/// pin cannot block a mark — the same rule propagation taint uses);
/// sequential/latch drivers never enter the table and never mark.
/// Monotone in the information ordering, so the sweep's fixed point is
/// order-independent. Returns the marked set; the stored marginal is
/// `{0.0, 0.0}` on both polarities (the measured internal value — the
/// true constant value is only used by this marking logic).
fn constant_cone(design: &DesignDb, comb_funcs: &[Option<CombFunc>]) -> Vec<bool> {
    let mut vals: Vec<Option<bool>> = vec![None; design.num_nets()];
    // Seed: literal `function : "0"/"1"` drivers parse to `Const` exprs.
    for (n, f) in comb_funcs.iter().enumerate() {
        if let Some(CombFunc {
            expr: bool_expr::BoolExpr::Const(c),
            ..
        }) = f
        {
            vals[n] = Some(*c);
        }
    }
    // Two-phase sweep to a fixed point: newly-definite outputs are
    // collected on an immutable pass, then applied.
    loop {
        let mut newly = Vec::new();
        for (n, f) in comb_funcs.iter().enumerate() {
            if vals[n].is_some() {
                continue;
            }
            let Some(f) = f else { continue };
            let input_vals: Vec<Option<bool>> = f
                .input_nets
                .iter()
                .map(|&d| vals[d.0 as usize])
                .collect();
            if let Some(v) = bool_expr::const_eval(&f.expr, &input_vals) {
                newly.push((n, v));
            }
        }
        if newly.is_empty() {
            return vals.iter().map(|v| v.is_some()).collect();
        }
        for (n, v) in newly {
            vals[n] = Some(v);
        }
    }
}

/// Dump path → candidate driver pin: the last two `/`-components are
/// `inst`/`leaf` → cell `inst`'s pin `leaf`; otherwise the last component
/// → the io pin `leaf`. A pin annotates its net iff `pin_is_driver` —
/// input ports and instance output pins drive; output ports and instance
/// input pins do not (their dump entries are dead for net resolution).
/// Once a `cell`/`pin` pair resolves, the entry is decided here — a
/// non-driver cell pin never falls through to an io-pin name match.
fn annotation_net_of(
    design: &DesignDb,
    cell_of: &HashMap<&str, CellId>,
    io_pin_of: &HashMap<&str, PinId>,
    path: &str,
) -> Option<(PinId, NetId)> {
    let driver_net = |pin: PinId| -> Option<(PinId, NetId)> {
        design.pin_is_driver[pin.0 as usize]
            .then(|| design.pin_nets[pin.0 as usize].map(|n| (pin, n)))
            .flatten()
    };
    let mut parts = path.rsplit('/');
    let leaf = parts.next()?;
    if let Some(inst) = parts.next()
        && let Some(&cell) = cell_of.get(inst)
        && let Some(pin) = design.cell_pins(cell).iter().copied().find(|&p| {
            design.strings.resolve(design.pin_names[p.0 as usize]) == leaf
        })
    {
        return driver_net(pin);
    }
    driver_net(*io_pin_of.get(leaf)?)
}

/// The result of one candidate-producer evaluation.
enum CandEval {
    /// Store `{prob_one, eff_toggles}` — `eff_toggles` already
    /// window-scaled and `f_clk`-clipped for `ff` seq copies.
    Ok { prob_one: f64, eff_toggles: f64 },
    /// An input cannot supply a value — permanent taint (the same rule
    /// in both phases; never counted in `unresolvable_functions`).
    Blocked,
    /// `prob`/`sensitivity` returned `None` — a broken `function`,
    /// counted once per candidate across both phases.
    Unresolvable,
}

/// Sweep cap for the cyclic fixed point. Convergent cones finish in
/// tens of sweeps (gcd: 34). picorv32's giant SCC does not converge —
/// its iterates rise past OpenSTA's per-pin values — but the
/// `n7-cyclic-iterate` trajectory census (docs/results.md 2026-12-08)
/// found OpenSTA's golden `{density, P(1)}` lying *on* our iterate
/// trajectories: 31/32 still-moving in-SCC pins classify
/// on-trajectory, the closest-approach sweep `k*` clustering at 96
/// (20/31 pins). Cap 96 is the OpenSTA-equivalent truncation point:
/// picorv32 `inst_feed_total_w` moves from +17.4 % to −0.11 % of
/// OpenSTA (s ≈ 1.01 vs the pre-registered 0.20 bar) while gcd
/// (34-sweep convergence, cap never binds) is bit-identical.
/// Candidates still moving at the cap keep their last iterate
/// labelled `Propagated` and are counted in `cyclic_unconverged` —
/// truncated iterates, not `unknown` cones (OpenSTA resolves these
/// cones; zeroing them would discard real activity — measured).
const CYCLIC_MAX_SWEEPS: usize = 96;

/// One producer evaluation shared by the Kahn pass and the cyclic fixed
/// point. `relaxed_inputs` is `Some((is_candidate, failed))` in the cyclic
/// phase: a `Default`-origin input then supplies its stored iterate iff it
/// is itself a candidate that has not permanently failed — the measured
/// "live iterate" rule (docs/results.md N7 `mbs` fixture). `None` is the
/// strict Kahn rule: only resolved non-`Default` origins supply.
/// `Unknown` supplies its stored `{0,0}` in both phases — OpenSTA
/// propagates through unresolvable cones as zero-activity (measured:
/// picorv32 `_08242_/X` reads `cpuregs[0]`-unknown `A0` yet reports
/// `propagated`); only `prob_one: None` and non-viable `Default`
/// inputs block.
#[allow(clippy::too_many_arguments)]
fn eval_producer(
    n: usize,
    comb_funcs: &[Option<CombFunc>],
    seq_funcs: &[Option<SeqCopy>],
    nets: &[ResolvedActivity],
    window_s: f64,
    seq_clip_eff: f64,
    relaxed_inputs: Option<(&[bool], &[bool])>,
) -> CandEval {
    let input_live = |r: &ResolvedActivity, dep: NetId| -> bool {
        // `Unknown` supplies its stored `{0,0}` — OpenSTA propagates
        // through unresolvable cones treating them as zero-activity
        // (measured: picorv32 `_08242_/X` reads `cpuregs[0]`-unknown
        // `A0` yet reports `propagated`), it does not taint the gate.
        if r.origin != ActivityOrigin::Default {
            return true;
        }
        match relaxed_inputs {
            Some((is_candidate, failed)) => {
                is_candidate[dep.0 as usize] && !failed[dep.0 as usize]
            }
            None => false,
        }
    };
    if let Some(cand) = &comb_funcs[n] {
        let mut p_in = Vec::with_capacity(cand.input_nets.len());
        for &dep in &cand.input_nets {
            let r = &nets[dep.0 as usize];
            match r.prob_one {
                Some(p) if input_live(r, dep) => {
                    p_in.push((p, r.eff_toggles / window_s));
                }
                _ => return CandEval::Blocked,
            }
        }
        let p: Vec<f64> = p_in.iter().map(|&(p, _)| p).collect();
        // The compiled evaluators are bit-identical to the runtime
        // calls; `compiled: None` (over-budget function) falls back to
        // them unchanged.
        let compiled = cand.compiled.as_deref();
        let p_out = match compiled {
            Some(cf) => cf.prob.eval(&p),
            None => bool_expr::prob(&cand.expr, &p),
        };
        let Some(p_out) = p_out else {
            return CandEval::Unresolvable;
        };
        let mut d_out = 0.0;
        for (i, &(_, d_i)) in p_in.iter().enumerate() {
            let s = match compiled {
                Some(cf) => cf.sens[i].eval(&p),
                None => bool_expr::sensitivity(&cand.expr, i, &p),
            };
            match s {
                Some(s) => d_out += d_i * s,
                None => return CandEval::Unresolvable,
            }
        }
        CandEval::Ok {
            prob_one: p_out,
            eff_toggles: d_out * window_s,
        }
    } else if let Some(copy) = &seq_funcs[n] {
        // Q = D: the data net's record copies (`1−P` on the inverted
        // state output); `ff` outputs clip the density at `f_clk`.
        // Origin stays the caller's choice — `Propagated` in the Kahn
        // pass, `Default` while iterating (OpenSTA prints `propagated`
        // for the copy either way; only the final sweep labels).
        let data = &nets[copy.data_net.0 as usize];
        match data.prob_one {
            Some(p) if input_live(data, copy.data_net) => CandEval::Ok {
                prob_one: if copy.inverted { 1.0 - p } else { p },
                eff_toggles: if copy.clip {
                    data.eff_toggles.min(seq_clip_eff)
                } else {
                    data.eff_toggles
                },
            },
            _ => CandEval::Blocked,
        }
    } else {
        CandEval::Blocked
    }
}

/// Phase 2 of propagation: the cyclic fixed point over `Default`
/// candidates the Kahn pass could not resolve — members of and
/// downstream of sequential feedback loops. Returns the number of
/// candidates still changing when `CYCLIC_MAX_SWEEPS` hit
/// (`cyclic_unconverged`).
///
/// a. `grounded[n]`: some dependency path from `n` reaches a net whose
///    origin is not `Default` (a seed or a Kahn-`Propagated` net),
///    continuing only through leftover candidates — `Default` deps that
///    are not candidates (unresolvable/`function: None` producers, doomed
///    to `Unknown`) are neither exits nor continuations.
/// b. Ungrounded leftovers become `Unknown {0,0}` immediately: grounded
///    cones read them as zero-activity inputs (the measured
///    unknown-supplies-`{0,0}` rule), matching OpenSTA's
///    unknown-cone semantics (autonomous toggle/`Q→D` loops).
/// c. Grounded leftovers restart at `{0,0}` — "state starts unknown";
///    converged fixed points of the contracting maps involved are
///    init-independent (measured on `mbs`).
/// d. Gauss-Seidel sweeps to a fixed point or `CYCLIC_MAX_SWEEPS`;
///    every iterating candidate keeps `origin: Default` so a cone
///    touched by a late `Unknown` can never keep a stale label —
///    `Propagated` is assigned only in the final labeling pass.
/// e. Final labeling iterated to a fixed point: candidates whose
///    producer can never supply a value (broken function or a
///    `prob_none`/doomed `Default` input) stay `Default` for the
///    post-pass `Unknown` fill; every survivor takes `Propagated`.
///    Candidates still moving at the sweep cap keep their last
///    iterate — counted in `cyclic_unconverged`.
#[allow(clippy::too_many_arguments)]
fn cyclic_fixed_point(
    comb_funcs: &[Option<CombFunc>],
    seq_funcs: &[Option<SeqCopy>],
    nets: &mut [ResolvedActivity],
    is_candidate: &[bool],
    dependents: &[Vec<NetId>],
    window_s: f64,
    seq_clip_eff: f64,
    unresolvable_functions: &mut usize,
    unresolvable_counted: &mut [bool],
) -> usize {
    let _t_cyclic = crate::timing::phase("power.activity.cyclic");
    let num_nets = comb_funcs.len();
    // Leftover candidates: still `Default` after the Kahn pass.
    let leftover: Vec<bool> = (0..num_nets)
        .map(|n| {
            is_candidate[n] && nets[n].origin == ActivityOrigin::Default
        })
        .collect();
    if !leftover.iter().any(|&l| l) {
        return 0;
    }

    // Groundedness: `n` is grounded iff some dep path reaches a
    // non-`Default` origin. Seed on direct non-`Default` deps, then
    // propagate along the same candidate→candidate edges Kahn used —
    // every dependent of a leftover is itself a leftover (a resolved
    // dependent would have drained in Kahn).
    let mut grounded = vec![false; num_nets];
    let mut gstack: Vec<usize> = Vec::new();
    for n in 0..num_nets {
        if !leftover[n] {
            continue;
        }
        let has_exit = if let Some(cand) = &comb_funcs[n] {
            cand.input_nets
                .iter()
                .any(|&d| nets[d.0 as usize].origin != ActivityOrigin::Default)
        } else if let Some(copy) = &seq_funcs[n] {
            nets[copy.data_net.0 as usize].origin != ActivityOrigin::Default
        } else {
            false
        };
        if has_exit {
            grounded[n] = true;
            gstack.push(n);
        }
    }
    while let Some(n) = gstack.pop() {
        for &m in &dependents[n] {
            let mi = m.0 as usize;
            if leftover[mi] && !grounded[mi] {
                grounded[mi] = true;
                gstack.push(mi);
            }
        }
    }

    // Ungrounded → `Unknown` now (taints downstream); grounded → reset
    // the interim input-seed fill to the "state starts unknown" {0,0}.
    for n in 0..num_nets {
        if !leftover[n] {
            continue;
        }
        nets[n] = ResolvedActivity {
            prob_one: Some(0.0),
            eff_toggles: 0.0,
            origin: if grounded[n] {
                ActivityOrigin::Default
            } else {
                ActivityOrigin::Unknown
            },
        };
    }

    let mut failed = vec![false; num_nets];
    // Gauss-Seidel sweeps over the grounded leftovers: in-place updates in
    // sweep order, one eval per candidate per sweep, repeated until a
    // full sweep makes no change. A worklist that re-evaluates on every
    // input change does O(changes) evals per candidate on large cyclic
    // cones (measured >262k on gcd); sweeps bound that at one eval per
    // candidate per lap.
    // Sweep order: comb candidates in comb→comb dependency-topological
    // order first, then everything else in `NetId` order. Comb logic is
    // a DAG (DEF levelization rejects comb loops), so within one sweep
    // every comb net evaluates after its comb inputs — the sweep solves
    // comb logic exactly given the current sequential iterates and only
    // the sequential outputs iterate (the flop-cut fixed point).
    // `NetId` order instead diffuses information ~one hop per sweep on
    // long cones — measured on picorv32: |Δd|/d ~ 6e-6 per sweep for
    // 800+ sweeps with no visible decay.
    let in_set = |n: usize| leftover[n] && grounded[n];
    let mut order: Vec<usize> = Vec::new();
    {
        let mut placed = vec![false; num_nets];
        let mut cindeg = vec![0usize; num_nets];
        for n in 0..num_nets {
            if !(in_set(n) && comb_funcs[n].is_some()) {
                continue;
            }
            let mut seen = std::collections::BTreeSet::new();
            for &d in &comb_funcs[n].as_ref().unwrap().input_nets {
                let di = d.0 as usize;
                if in_set(di)
                    && comb_funcs[di].is_some()
                    && seen.insert(di)
                {
                    cindeg[n] += 1;
                }
            }
        }
        let mut ready: BTreeSet<usize> = (0..num_nets)
            .filter(|&n| in_set(n) && comb_funcs[n].is_some() && cindeg[n] == 0)
            .collect();
        while let Some(&n) = ready.iter().next() {
            ready.remove(&n);
            order.push(n);
            placed[n] = true;
            for &m in &dependents[n] {
                let mi = m.0 as usize;
                if in_set(mi) && comb_funcs[mi].is_some() {
                    cindeg[mi] -= 1;
                    if cindeg[mi] == 0 {
                        ready.insert(mi);
                    }
                }
            }
        }
        // Comb deps are acyclic, so every comb candidate was emitted;
        // append stragglers defensively, then the non-comb rest.
        for (n, &p) in placed.iter().enumerate() {
            if in_set(n) && !p {
                order.push(n);
            }
        }
    }
    let mut sweep = 0usize;
    let mut unconverged = 0usize;
    loop {
        sweep += 1;
        let mut changes_this = 0usize;
        for &n in &order {
            if nets[n].origin != ActivityOrigin::Default || failed[n] {
                continue;
            }
            match eval_producer(
                n,
                comb_funcs,
                seq_funcs,
                nets,
                window_s,
                seq_clip_eff,
                Some((is_candidate, failed.as_slice())),
            ) {
                CandEval::Ok {
                    prob_one,
                    eff_toggles,
                } => {
                    // Change test in density units so `window_s` stays out
                    // of the eps (docs/results.md N7): |ΔP| > 1e-12 or
                    // |Δd| > 1e-9·max(1, d_new).
                    let cur = nets[n];
                    let d_new = eff_toggles / window_s;
                    let changed = match cur.prob_one {
                        Some(p) => {
                            (p - prob_one).abs() > 1e-12
                                || (d_new - cur.eff_toggles / window_s).abs()
                                    > 1e-9 * d_new.abs().max(1.0)
                        }
                        None => true,
                    };
                    if changed {
                        nets[n] = ResolvedActivity {
                            prob_one: Some(prob_one),
                            eff_toggles,
                            origin: ActivityOrigin::Default,
                        };
                        changes_this += 1;
                    }
                }
                res @ (CandEval::Blocked | CandEval::Unresolvable) => {
                    // Permanent: blockers (`prob_none`, doomed
                    // `Default` non-candidates, `failed` candidates) and
                    // broken functions are static, so the candidate never
                    // re-evaluates. It stays `Default` — excluded from
                    // `input_live` via `failed` — and lands `Unknown` in
                    // the post-pass.
                    failed[n] = true;
                    if matches!(res, CandEval::Unresolvable) && !unresolvable_counted[n] {
                        unresolvable_counted[n] = true;
                        *unresolvable_functions += 1;
                    }
                }
            }
        }
        if changes_this == 0 {
            break;
        }
        if sweep >= CYCLIC_MAX_SWEEPS {
            // Cap hit with live iterates: `changes_this` candidates were
            // still moving — their stored values are unconverged
            // iterates, counted for the diagnostic.
            unconverged = changes_this;
            break;
        }
    }

    // Final labeling, iterated to a fixed point so no `Propagated` label
    // survives on a cone that lands `Unknown`. A candidate is doomed iff
    // its producer can never supply a value — a broken function, or an
    // input that is `prob_one: None` or `Default`-and-(non-candidate or
    // doomed). `failed` (sweep-loop permanent failures) seeds the set;
    // `dependents` propagates the taint until stable. Doomed candidates
    // keep `origin: Default` for the post-pass `Unknown` fill; every
    // survivor evaluates once more and takes `Propagated`.
    let mut doomed = failed.clone();
    let mut dstack: Vec<usize> = Vec::new();
    for n in 0..num_nets {
        if is_candidate[n]
            && nets[n].origin == ActivityOrigin::Default
            && !doomed[n]
            && matches!(
                eval_producer(
                    n,
                    comb_funcs,
                    seq_funcs,
                    nets,
                    window_s,
                    seq_clip_eff,
                    Some((is_candidate, doomed.as_slice())),
                ),
                CandEval::Blocked | CandEval::Unresolvable
            )
        {
            doomed[n] = true;
            dstack.push(n);
        }
    }
    while let Some(n) = dstack.pop() {
        for &m in &dependents[n] {
            let mi = m.0 as usize;
            if is_candidate[mi]
                && nets[mi].origin == ActivityOrigin::Default
                && !doomed[mi]
            {
                doomed[mi] = true;
                dstack.push(mi);
            }
        }
    }
    for n in 0..num_nets {
        if !(is_candidate[n] && nets[n].origin == ActivityOrigin::Default) {
            continue;
        }
        if doomed[n] {
            continue;
        }
        if let CandEval::Ok {
            prob_one,
            eff_toggles,
        } = eval_producer(
            n,
            comb_funcs,
            seq_funcs,
            nets,
            window_s,
            seq_clip_eff,
            Some((is_candidate, doomed.as_slice())),
        ) {
            nets[n] = ResolvedActivity {
                prob_one: Some(prob_one),
                eff_toggles,
                origin: ActivityOrigin::Propagated,
            };
        }
    }
    unconverged
}

/// Unified propagation, two phases. Phase 1 is the Kahn pass over
/// candidate-net dependency graph — seq-copy nodes join as
/// single-dependency nodes, so a resolved Q unblocks downstream
/// combinational candidates in the same pass. Phase 2
/// (`cyclic_fixed_point`) iterates the leftover cyclic candidates to a
/// fixed point. Returns `cyclic_unconverged`.
#[allow(clippy::too_many_arguments)]
fn propagate(
    comb_funcs: &[Option<CombFunc>],
    seq_funcs: &[Option<SeqCopy>],
    nets: &mut [ResolvedActivity],
    window_s: f64,
    f_clk: f64,
    unresolvable_functions: &mut usize,
) -> usize {
    let num_nets = comb_funcs.len();
    // `ff` seq outputs clip copied density at `f_clk` (counts: `f_clk ×
    // window_s`). `INFINITY` with no SDC clock — an unclocked design's
    // flops are unmeasured either way, and zeroing them would fabricate
    // a result.
    let seq_clip_eff = if f_clk > 0.0 {
        f_clk * window_s
    } else {
        f64::INFINITY
    };
    // Candidates: `Default` nets with a resolved producer.
    let is_candidate: Vec<bool> = (0..num_nets)
        .map(|n| {
            nets[n].origin == ActivityOrigin::Default
                && (comb_funcs[n].is_some() || seq_funcs[n].is_some())
        })
        .collect();

    // `indeg(m)` counts `deps(m)` that are themselves candidates — the
    // only edges that can block. Queue pops in `NetId` order for
    // deterministic output. `dependents` is reused by phase 2.
    let mut indeg = vec![0usize; num_nets];
    let mut dependents: Vec<Vec<NetId>> = (0..num_nets).map(|_| Vec::new()).collect();
    for n in 0..num_nets {
        if !is_candidate[n] {
            continue;
        }
        let deps = if let Some(cand) = &comb_funcs[n] {
            let mut deps = cand.input_nets.clone();
            deps.sort_unstable();
            deps.dedup();
            deps
        } else {
            vec![seq_funcs[n].as_ref().unwrap().data_net]
        };
        for d in deps {
            if is_candidate[d.0 as usize] {
                indeg[n] += 1;
                dependents[d.0 as usize].push(NetId(n as u32));
            }
        }
    }
    let mut queue: BTreeSet<NetId> = (0..num_nets)
        .filter(|&n| is_candidate[n] && indeg[n] == 0)
        .map(|n| NetId(n as u32))
        .collect();
    // The shared table stays immutable — `pending` carries the
    // enqueue-once invariant the `Option::take` slot used to.
    let mut pending = is_candidate.clone();
    // Eval-failure accounting shared across both phases: a candidate's
    // broken `function` counts once, at its first failure.
    let mut unresolvable_counted = vec![false; num_nets];
    while let Some(m) = queue.iter().next().copied() {
        queue.remove(&m);
        // A candidate enqueues once — its `indeg` reaches 0 exactly once.
        debug_assert!(pending[m.0 as usize], "candidate dequeued twice");
        pending[m.0 as usize] = false;
        match eval_producer(
            m.0 as usize,
            comb_funcs,
            seq_funcs,
            nets,
            window_s,
            seq_clip_eff,
            None,
        ) {
            CandEval::Ok {
                prob_one,
                eff_toggles,
            } => {
                nets[m.0 as usize] = ResolvedActivity {
                    prob_one: Some(prob_one),
                    eff_toggles,
                    origin: ActivityOrigin::Propagated,
                };
            }
            CandEval::Unresolvable => {
                if !unresolvable_counted[m.0 as usize] {
                    unresolvable_counted[m.0 as usize] = true;
                    *unresolvable_functions += 1;
                }
            }
            CandEval::Blocked => {}
        }
        // Visit order is scheduling only: a dependent whose input stayed
        // `Default` taints on its own evaluation.
        for &dep_m in &dependents[m.0 as usize] {
            indeg[dep_m.0 as usize] -= 1;
            if indeg[dep_m.0 as usize] == 0 {
                queue.insert(dep_m);
            }
        }
    }

    cyclic_fixed_point(
        comb_funcs,
        seq_funcs,
        nets,
        &is_candidate,
        &dependents,
        window_s,
        seq_clip_eff,
        unresolvable_functions,
        &mut unresolvable_counted,
    )
}

/// Resolves every net's activity in the measured seed order.
pub fn resolve_activity(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    vcd: &VcdActivity,
    overrides: &ActivityOverrides,
) -> ActivityResolution {
    let window_s = if vcd.duration_s > 0.0 {
        vcd.duration_s
    } else {
        1.0
    };
    // First port-bearing clock row, per `Sdc::period_ns` — single-domain,
    // matching the probe.
    let period_ns = sdc.period_ns();
    let f_clk = if period_ns > 0.0 {
        1e9 / period_ns as f64
    } else {
        0.0
    };
    // `f_clk / 10.0`, not `0.1 * f_clk`, keeps `5e7 → 5e6` bit-exact.
    let input_seed = overrides.input.unwrap_or(ActivitySetting {
        density_per_s: f_clk / 10.0,
        prob_one: 0.5,
    });

    // One parse per driver `function`, shared by the constant marking
    // and the propagation pass; counted at build for any origin, so an
    // annotated net's broken function counts too. `seq_funcs` carries
    // the sequential producer table (Q=D copy) alongside.
    let mut unresolvable_functions = 0usize;
    let comb_funcs = comb_function_table(design, lib, &mut unresolvable_functions);
    let seq_funcs = seq_function_table(design, lib);
    let constant = constant_cone(design, &comb_funcs);

    // The pin-namespaced annotation map: one `SignalActivity` per net,
    // resolved from the dump paths that name the net's driver pin. Sorted
    // paths keep emission deterministic; entries naming nothing a driver
    // pin can claim are dead.
    let cell_of: HashMap<&str, CellId> = design
        .cell_names
        .iter()
        .enumerate()
        .map(|(i, &s)| (design.strings.resolve(s), CellId(i as u32)))
        .collect();
    let io_pin_of: HashMap<&str, PinId> = design
        .io_pins
        .iter()
        .map(|&p| (design.strings.resolve(design.pin_names[p.0 as usize]), p))
        .collect();
    let mut annotation: HashMap<NetId, SignalActivity> = HashMap::new();
    let mut dead_annotation_entries = 0usize;
    let mut dump_paths: Vec<(&String, &SignalActivity)> = vcd.pin_signals.iter().collect();
    dump_paths.sort_unstable_by(|a, b| a.0.cmp(b.0));
    for (path, sa) in dump_paths {
        match annotation_net_of(design, &cell_of, &io_pin_of, path) {
            Some((_pin, net)) => {
                // First path wins: distinct dump paths can collapse onto
                // the same driver pin (hierarchy deeper than the flat
                // cell namespace). Sorted iteration makes the choice
                // deterministic; on consistent dumps the colliding
                // streams are VCD aliases of one identifier code and
                // hold identical activity, so the rule only bites on
                // pathological dumps.
                annotation.entry(net).or_insert(*sa);
            }
            None => dead_annotation_entries += 1,
        }
    }

    // `-pins` per-pin user overrides keyed by `PinId` — `collect` keeps
    // the last entry on a duplicate pin (measured: OpenSTA's repeated
    // `set_power_activity -pins` is last-wins, n7-residual-sweep OR-6
    // `prec_dup`/`mbw_dup`). Entries whose pin is not a net driver are
    // dead `user` entries, counted once up front — the same rule
    // `annotation_net_of` applies to dump paths (OpenSTA honors them as
    // live per-pin activity instead — the named per-pin-vs-per-net
    // residual).
    let pin_overrides: HashMap<PinId, ActivitySetting> =
        overrides.pins.iter().copied().collect();
    let dead_user_entries = overrides
        .pins
        .iter()
        .filter(|&&(p, _)| {
            !design.pin_is_driver[p.0 as usize]
                || design.pin_nets[p.0 as usize].is_none()
        })
        .count();

    let mut nets = Vec::with_capacity(design.num_nets());
    for (n, &is_constant) in constant.iter().enumerate() {
        let net = NetId(n as u32);
        let resolved = if is_constant {
            // The stored marginal is {d=0, P=0} on both polarities —
            // the measured internal value, not a display artifact:
            // `xor(HI, a)` propagates `a`'s 0.55 (computed with
            // `P(HI)=0`), not `¬a`'s 0.45 (cp.def probe, 2026-11-21).
            // Only `constant_cone`'s marking uses the true polarity.
            ResolvedActivity {
                prob_one: Some(0.0),
                eff_toggles: 0.0,
                origin: ActivityOrigin::Constant,
            }
        } else {
            let driver: Option<PinId> = design.net_driver(net);
            let clock = driver
                .filter(|&d| design.pin_cells[d.0 as usize].is_none())
                .and_then(|d| {
                    let port = design.strings.resolve(design.pin_names[d.0 as usize]);
                    sdc.clocks.iter().find(|c| c.port.as_deref() == Some(port))
                });
            if let Some(clk) = clock {
                // `2/period` on the own clock row — multi-clock ready.
                // Cell-driven downstream clock nets are not `Clock`; they
                // fall to the propagation pass (named residual, unmeasured).
                ResolvedActivity {
                    prob_one: Some(0.5),
                    eff_toggles: 2.0e9 / clk.period_ns as f64 * window_s,
                    origin: ActivityOrigin::Clock,
                }
            } else if let Some(g) = overrides.global {
                ResolvedActivity {
                    prob_one: Some(g.prob_one),
                    eff_toggles: g.density_per_s * window_s,
                    origin: ActivityOrigin::Global,
                }
            } else if let Some(sa) = annotation.get(&net) {
                // Pin-namespace match: the net's driver pin was dumped.
                // Above both user forms: OpenSTA resolves `-pins`,
                // `-input_ports`, and the dump in one temporal
                // last-wins slot, so under the canonical
                // defaults-then-annotate flow the dump wins
                // (n7-residual-sweep OR-6 `prec_ud`/`prec_ud_rev`/
                // `mbw_pud`/`mbw_pud_rev`).
                ResolvedActivity {
                    prob_one: sa.prob_one(),
                    eff_toggles: sa.eff_toggles(),
                    origin: ActivityOrigin::Annotated,
                }
            } else if let Some(&u) = driver.and_then(|d| pin_overrides.get(&d)) {
                // `-pins <list>`: the net's driver pin was named —
                // per-pin user override, below the annotation arm
                // (canonical flow: the dump is applied last and wins
                // the shared slot) and above `-input_ports` (recorded
                // choice — OpenSTA cannot express the overlap:
                // `-pins` rejects port objects).
                ResolvedActivity {
                    prob_one: Some(u.prob_one),
                    eff_toggles: u.density_per_s * window_s,
                    origin: ActivityOrigin::User,
                }
            } else if let Some(ip) = overrides.input_ports.filter(|_| {
                driver.is_some_and(|d| design.pin_cells[d.0 as usize].is_none())
            }) {
                // `-input_ports` annotates only nets driven by an io pin —
                // undriven nets (`driver.is_none()`) keep the `input`
                // default below (measured: `s_input_ports`'s `n_float`
                // reads `input 5e6/0.5`). Origin `user` — the measured
                // source label.
                ResolvedActivity {
                    prob_one: Some(ip.prob_one),
                    eff_toggles: ip.density_per_s * window_s,
                    origin: ActivityOrigin::User,
                }
            } else if driver.is_none()
                || design.pin_cells[driver.unwrap().0 as usize].is_none()
            {
                ResolvedActivity {
                    prob_one: Some(input_seed.prob_one),
                    eff_toggles: input_seed.density_per_s * window_s,
                    origin: ActivityOrigin::Input,
                }
            } else {
                // Interim fill for nets nothing resolved: the effective
                // input seed (api.md: unannotated nets get the P1-measured
                // default {P, d} instead of zero). The propagation pass
                // overwrites entries it can derive; the conversion below
                // turns the leftovers `unknown`.
                ResolvedActivity {
                    prob_one: Some(input_seed.prob_one),
                    eff_toggles: input_seed.density_per_s * window_s,
                    origin: ActivityOrigin::Default,
                }
            }
        };
        nets.push(resolved);
    }

    let cyclic_unconverged = propagate(
        &comb_funcs,
        &seq_funcs,
        &mut nets,
        window_s,
        f_clk,
        &mut unresolvable_functions,
    );

    // Every leftover `Default` — sequential feedback cycles, comb nets
    // tainted by them, seq outputs whose data pin is an expression form
    // or unclassifiable, comb eval failures — lands `unknown` {0,0},
    // the measured P3 semantics — and the `Some(0.0)` (not `None`)
    // prob keeps `when` literals on unknown nets expressible at
    // weight 0, measured identical to OpenSTA's `when` weight on
    // `unknown` nets (n7-residual-sweep OR-5 `mbwu`, bit-identical
    // `report_power`). Post-resolution
    // `Default` is an impossible origin.
    for r in &mut nets {
        if r.origin == ActivityOrigin::Default {
            *r = ResolvedActivity {
                prob_one: Some(0.0),
                eff_toggles: 0.0,
                origin: ActivityOrigin::Unknown,
            };
        }
    }

    let mut origin_counts: BTreeMap<String, usize> = BTreeMap::new();
    for r in &nets {
        *origin_counts.entry(r.origin.label().to_string()).or_insert(0) += 1;
    }
    ActivityResolution {
        nets,
        window_s,
        origin_counts,
        unresolvable_functions,
        dead_annotation_entries,
        dead_user_entries,
        cyclic_unconverged,
    }
}
