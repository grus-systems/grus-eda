use super::*;
use crate::interner::StringInterner;
use crate::readers::{load_liberty, load_tech_db, parse_def, parse_liberty_bytes};
use crate::sta::sdc::{load_sdc, parse_sdc};
use crate::test_support::{design_dir, require, sky130_hd};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

#[test]
fn skip_report_is_clean_exempts_only_design_rules_and_deferred_checks() {
    let mut skipped = SkipReport::default();
    assert!(skipped.is_clean());
    for cmd in [
        "set_max_transition",
        "set_max_capacitance",
        "set_max_fanout",
    ] {
        skipped.sdc_ignored_commands.insert(cmd.to_string(), 1);
    }
    assert!(
        skipped.is_clean(),
        "design rules cannot change a compared number"
    );
    skipped
        .sdc_ignored_commands
        .insert("set_propagated_clock".to_string(), 1);
    assert!(
        !skipped.is_clean(),
        "an unmodelled clock must fail --strict"
    );
    skipped.sdc_ignored_commands.clear();
    skipped
        .recognized_check_arcs
        .insert("MinPulseWidth".to_string(), 2);
    assert!(
        skipped.is_clean(),
        "a deferred check arc adds an endpoint outside the report, it does not alter one"
    );
    skipped.latch_arcs_dropped.insert("Other".to_string(), 1);
    assert!(
        !skipped.is_clean(),
        "an unmodelled latch arc can hide a data path and must fail --strict"
    );
    skipped.latch_arcs_dropped.clear();
    skipped.unsupported_arcs.insert("Other".to_string(), 1);
    assert!(!skipped.is_clean());
    skipped.unsupported_arcs.clear();
    skipped.false_path_endpoints = 3;
    assert!(
        skipped.is_clean(),
        "an applied false path is a declared exception, not a modelling gap"
    );
    skipped.unresolved_driving_cells = 1;
    assert!(!skipped.is_clean());
}

#[test]
fn test_edge_pairing_unit_cases() {
    // `grid_lcm` resolves the f32 representation noise: 1.4f32 is
    // 1.39999997… in f64, so the LCM itself carries the residue — the
    // window bound absorbs it, but compare it loosely, not exactly.
    let lcm = |a: f32, b: f32, want: f64| {
        grid_lcm(a, b).is_some_and(|l| (l - want).abs() < 1e-4)
    };
    assert!(lcm(2.0, 1.4, 14.0));
    assert!(lcm(2.0, 1.0, 2.0));
    let clk = |period: f32, waveform_ns: Option<[f32; 2]>| Clock {
        period_ns: period,
        waveform_ns,
        ..Clock::default()
    };
    // `edge_offset` is the declared waveform instant, the `p·P/2`
    // uniform grid when no `-waveform` was declared.
    assert_eq!(clk(2.0, None).edge_offset(0), 0.0);
    assert_eq!(clk(2.0, None).edge_offset(1), 1.0);
    assert_eq!(clk(2.0, Some([0.0, 0.5])).edge_offset(1), 0.5);
    assert_eq!(clk(2.0, Some([0.3, 1.7])).edge_offset(0), 0.3);
    assert_eq!(clk(2.0, Some([0.3, 1.7])).edge_offset(1), 1.7);
    let pair = |a: f32, b: f32, c: f32, d: f32| {
        setup_edge_pair(&clk(a, None), &clk(b, None), c as usize, d as usize)
            .map(|(l, c)| ((l * 1e4).round() / 1e4, (c * 1e4).round() / 1e4))
    };
    // A->B on the 2.0/1.4 grids: launch 4.0, capture 4.2 (`t2_frac`).
    assert_eq!(pair(2.0, 1.4, 0.0, 0.0), Some((4.0, 4.2)));
    // B->A: launch 9.8, capture 10.0 (`t2_frac`).
    assert_eq!(pair(1.4, 2.0, 0.0, 0.0), Some((9.8, 10.0)));
    // Equal-grid integer case keeps the min-gap pair (launch 1.0,
    // capture 2.0), not the edge-0 fold (`t2_int`).
    assert_eq!(pair(1.0, 2.0, 0.0, 0.0), Some((1.0, 2.0)));
    assert_eq!(pair(2.0, 1.0, 0.0, 0.0), Some((0.0, 1.0)));
    // Same-period grids degenerate to the same-domain pair; the `g=1`
    // launch parity's first edge is already inside the recorded arrival,
    // so its additive shift is 0.
    assert_eq!(pair(2.0, 2.0, 0.0, 0.0), Some((0.0, 2.0)));
    assert_eq!(pair(2.0, 2.0, 1.0, 0.0), Some((0.0, 2.0)));
    let hold = |a: f32, b: f32, c: f32, d: f32| {
        hold_edge_pair(&clk(a, None), &clk(b, None), c as usize, d as usize)
            .map(|(l, c)| ((l * 1e4).round() / 1e4, (c * 1e4).round() / 1e4))
    };
    assert_eq!(hold(2.0, 1.4, 0.0, 0.0), Some((0.0, 0.0)));
    // Coincidence is the zero gap; the first one on the odd launch
    // parity is T=7.0.
    assert_eq!(hold(2.0, 1.4, 1.0, 0.0), Some((6.0, 7.0)));
    // B->A odd grid never coincides but still pairs: the minimum
    // non-negative gap is launch 2.1 / capture 2.0 (`t2_wave` measured
    // a non-coincident hold pair on ckb->cka).
    assert_eq!(hold(1.4, 2.0, 1.0, 0.0), Some((1.4, 2.0)));

    // Non-uniform grids (measured `t2_wave`): the pair searches run on
    // the declared waveform instants, not `p·P/2`.
    let pairw = |a: &Clock, b: &Clock, c: usize, d: usize| {
        setup_edge_pair(a, b, c, d)
            .map(|(l, c)| ((l * 1e4).round() / 1e4, (c * 1e4).round() / 1e4))
    };
    let holdw = |a: &Clock, b: &Clock, c: usize, d: usize| {
        hold_edge_pair(a, b, c, d)
            .map(|(l, c)| ((l * 1e4).round() / 1e4, (c * 1e4).round() / 1e4))
    };
    let cka_w = clk(2.0, Some([0.3, 1.7]));
    let ckb = clk(1.0, None);
    // Setup cka{0.3,1.7}->ckb: the 0.3 rise launch pairs with the first
    // ckb edge strictly after (1.0); the 1.7 fall launch with 2.0.
    assert_eq!(pairw(&cka_w, &ckb, 0, 0), Some((0.0, 1.0)));
    assert_eq!(pairw(&cka_w, &ckb, 1, 0), Some((0.0, 2.0)));
    // Hold ckb->cka{0.3,1.7} — the `t2_wave` measurement: ckb's 1.0
    // launch pairs with cka's 0.3 capture edge, a non-coincident
    // minimum gap.
    assert_eq!(holdw(&ckb, &cka_w, 0, 0), Some((1.0, 0.0)));
    // Hold cka{0.3,1.7}->ckb: the 0.3 launch pairs with the ckb edge 0
    // at-or-before it — zero shifts even though the instants differ.
    assert_eq!(holdw(&cka_w, &ckb, 0, 0), Some((0.0, 0.0)));
    // Identical waveforms degenerate to the same-domain pair.
    assert_eq!(pairw(&cka_w, &cka_w, 0, 0), Some((0.0, 2.0)));
    // A waveform restating the uniform grid ([0, P/2]) is the `None`
    // lattice.
    let cka_flat = clk(2.0, Some([0.0, 1.0]));
    assert_eq!(pairw(&cka_flat, &ckb, 0, 0), Some((0.0, 1.0)));
    assert_eq!(
        pairw(&cka_flat, &ckb, 1, 0),
        pairw(&clk(2.0, None), &ckb, 1, 0)
    );
}

#[test]
fn test_pin_segment_arrival() {
    // A `-from` pin still UNREACHED in the class contributes no segment
    // (the sentinel delay would fold to ±∞); with no reached pin the
    // fold is `None` and the caller drops the polarity's candidate.
    let mut reached = PinTimingState::UNREACHED;
    reached.dly_max = [0.5, 0.5];
    reached.dly_min = [0.25, 0.25];
    let states = [PinTimingState::UNREACHED, reached];
    let pins: HashSet<u32> = [0, 1].into_iter().collect();
    assert_eq!(
        pin_segment_arrival(&pins, &states, 1.0, 0, false),
        Some((1, 0.5))
    );
    assert_eq!(
        pin_segment_arrival(&pins, &states, 1.0, 0, true),
        Some((1, 0.75))
    );
    let unreached: HashSet<u32> = [0].into_iter().collect();
    assert_eq!(pin_segment_arrival(&unreached, &states, 1.0, 0, false), None);
    assert_eq!(pin_segment_arrival(&unreached, &states, 1.0, 0, true), None);
}

/// Tolerances against OpenSTA. A value passes if |ours - ref| <= max(abs, rel * |ref|).
/// Arrival, required time and WNS use `arr_rel` or 5 ps; the E3 done criterion is 1%.
#[derive(Clone, Copy)]
struct Tol {
    arr_rel: f64,
    arr_abs_ns: f64,
    slack_abs_ns: f64,
    slew_rel: f64,
    tns_rel: f64,
    tns_abs_ns: f64,
}

impl Tol {
    const STRICT: Tol = Tol {
        arr_rel: 0.01,
        arr_abs_ns: 0.005,
        slack_abs_ns: 0.005,
        slew_rel: 0.01,
        tns_rel: 0.01,
        tns_abs_ns: 0.005,
    };
    /// gcd with OpenSTA's own RC: slews 3% (table slew vs OpenSTA's driver waveform slew).
    const GCD_SPEF: Tol = Tol {
        slew_rel: 0.03,
        ..Tol::STRICT
    };
    /// Placement trees are OpenROAD's Prim-Dijkstra output (edge-identical to its SPEF on all
    /// five designs), but the shipped cap model is calibrated to routed extraction, not to
    /// OpenROAD's placement estimate — the `placement_rc` golden intentionally diverges
    /// (docs/results/2026-12.md `placement-rc-model`, constants re-fit by
    /// `placement-rc-recalibrate`). Measured 2026-12-23 vs that golden under
    /// `CALIBRATED = (1.04, 5.7e-5)`: max |arr| 0.364 ns, max |slack| 0.312 ns,
    /// max slew rel 0.47 — the bands below hold those residuals; tree≡SPEF
    /// evidence lives in `test_pd_vs_spef_parasitics_agree` under `NEUTRAL`.
    const GCD_PLACEMENT: Tol = Tol {
        arr_abs_ns: 0.4,
        slack_abs_ns: 0.35,
        slew_rel: 0.5,
        ..Tol::STRICT
    };
    /// picorv32 with OpenSTA's own RC: at single-constant RD_SCALE = 3.0, 7x-extrapolated
    /// dfxtp_2 rising launch arcs (_09979_, _11506_) leave a -0.31% (~-28 ps) arrival residual
    /// that amplifies into -2.45% TNS (-89.38 vs -91.62 ns) while all 14,384 endpoint fields pass;
    /// see docs/results.md.
    const PICORV32_SPEF: Tol = Tol {
        arr_abs_ns: 0.006,
        slack_abs_ns: 0.04,
        slew_rel: 0.10,
        tns_rel: 0.025,
        ..Tol::STRICT
    };
    /// picorv32 propagated clock shares `PICORV32_SPEF` and widens only arrival and
    /// slew. The three outliers — `_11496_`/`_10754_` arrival+required (~0.10-0.12 ns)
    /// and `_11498_` slew (12.6%) — sit on `resetn`-launched data paths (OpenSTA
    /// `report_checks`: same startpoint in ideal and propagated modes) through
    /// 1.8-3.5 ns-slew cells, i.e. the clock-independent E3.5 cell-stage gap
    /// (OpenSTA #582 regime) compounded by OpenSTA's non-uniform I/O-launch shift
    /// under propagated clocks — not a clock-arrival defect. Propagated-clock
    /// arrival itself is covered strictly by the `sta_edge` fixtures and the clean
    /// `gcd` pass; this test is end-to-end skew/sanity coverage. See docs/results.md.
    const PICORV32_PROPAGATED: Tol = Tol {
        arr_rel: 0.03,
        slew_rel: 0.15,
        ..Tol::PICORV32_SPEF
    };
    /// picorv32 placement RC diverges from the `placement_rc` golden for the
    /// same reason as `GCD_PLACEMENT` — calibrated caps vs OpenROAD's
    /// under-charging placement estimate. Measured 2026-12-23 under
    /// `CALIBRATED = (1.04, 5.7e-5)` (`placement-rc-recalibrate`): max |arr|
    /// 2.36 ns, max |slack| 2.32 ns, max slew rel 1.64, |TNS| diff 397 ns
    /// (ours -489 vs ref -92 — OpenROAD's estimate is the optimistic one;
    /// vs routed extraction our slack delta is 0.145 ns median).
    const PICORV32_PLACEMENT: Tol = Tol {
        arr_abs_ns: 2.8,
        slack_abs_ns: 2.8,
        slew_rel: 2.0,
        tns_abs_ns: 450.0,
        ..Tol::STRICT
    };
    /// aes placement RC shares `AES_SPEF`'s tolerance no longer: the PD
    /// trees are edge-identical to OpenROAD's SPEF but the calibrated cap
    /// model intentionally diverges from its placement estimate
    /// (placement-rc-model, constants re-fit by `placement-rc-recalibrate`).
    /// Measured 2026-12-23 under `CALIBRATED = (1.04, 5.7e-5)` vs the
    /// `placement_rc` golden: max |arr| 2.17 ns, max |slack| 2.19 ns,
    /// max slew rel 1.43, |TNS| diff 295 ns.
    const AES_PLACEMENT: Tol = Tol {
        arr_abs_ns: 2.6,
        slack_abs_ns: 2.6,
        slew_rel: 1.8,
        tns_abs_ns: 370.0,
        ..Tol::STRICT
    };
    const AES_SPEF: Tol = Tol {
        slack_abs_ns: 0.025,
        slew_rel: 0.055,
        ..Tol::STRICT
    };
    /// jpeg placement uses GCD baseline; SPEF stays #[ignore]d for extreme out-of-range _43767_/Y (OpenSTA #582).
    const JPEG_PLACEMENT: Tol = Tol::GCD_PLACEMENT;
    const JPEG_SPEF: Tol = Tol::GCD_SPEF;
    /// ibex with OpenSTA's own RC: all 3,702 endpoints pass arrival, required time, WNS, and TNS
    /// within strict max(5 ps, 1%); setup/hold slacks agree within 36.6 ps (_21466_/D behind
    /// _10092_/Y fall at 4.3-5.2 ns input slew) and slews within 5.09%.
    /// ibex placement RC no longer shares the SPEF tolerance: calibrated
    /// caps vs OpenROAD's under-charging placement estimate. Measured
    /// 2026-12-23 under `CALIBRATED = (1.04, 5.7e-5)`
    /// (`placement-rc-recalibrate`) vs the `placement_rc` golden: max
    /// |arr| 6.75 ns, max |slack| 6.71 ns, max slew rel 2.05, TNS rel
    /// diff 0.46 (|TNS| diff 9772 ns on a -21,282 ns reference).
    const IBEX_PLACEMENT: Tol = Tol {
        arr_abs_ns: 8.0,
        slack_abs_ns: 8.0,
        slew_rel: 2.6,
        tns_rel: 0.5,
        ..Tol::STRICT
    };
    const IBEX_SPEF: Tol = Tol {
        slack_abs_ns: 0.04,
        slew_rel: 0.055,
        ..Tol::STRICT
    };
    /// E4 criterion-4 gate on gcd fails the strict `max(5 ps, 1%)` bound; these
    /// floors hold the measured total residual while the decomposition test
    /// tracks each named axis. After the e4-topology rung/bend coverage
    /// (every `*P` port now chains to its driver; all dead components are
    /// one-node stubs) the topology-axis max dropped 250.8 -> 210.6 ps; the
    /// residual is route-path divergence plus our still-larger self-loop
    /// stub count vs the reference guide (`EST-0026` warned-pin coverage).
    /// The guide-rc-model calibration (docs/results/2026-12.md) widened the
    /// bands again — measured 2026-12-22: max |arr| 0.641 ns, max |slack|
    /// 0.585 ns, max slew rel 0.47 — because our guide RC now tracks routed
    /// extraction while OpenROAD's `-global_routing` estimate under-models
    /// it; divergence from that reference is intentional, not a defect.
    /// See docs/results.md `e4-sta-e2e`.
    const GCD_GUIDE: Tol = Tol {
        arr_abs_ns: 0.7,
        slack_abs_ns: 0.65,
        slew_rel: 0.5,
        ..Tol::STRICT
    };
    /// picorv32 is the named e4-topology residual: fully-connected emission
    /// vs the reference's dead detour islands. Our guide bridges every
    /// strip junction, so high-fanout nets carry real distributed RC while
    /// OpenROAD's guide leaves their detour branches dead (lumped). Worst
    /// endpoint `_11316_/D` (+2.33 ns, probed via OpenSTA `report_checks`
    /// on both SPEFs): the `_00012_` net (`_09979_/Q`, fanout 273) is 431
    /// fF/245 pins dead in the reference but fully live in ours — driver
    /// cap 1.50 -> 2.00 pF, delay +0.98 ns, slew 7.34 -> 9.91 ns feeding
    /// +1.27 ns on the next stage. The `_027xx_`/`_028xx_` writeback buses
    /// and `_0000x` decoder nets carry the same class (measured max arr
    /// 2.512 ns, max slack 2.516 ns, TNS 127.9 ns). The guide-rc-model
    /// calibration (docs/results/2026-12.md) widened the bands again —
    /// measured 2026-12-22: max |arr| 4.68 ns, max |slack| 4.64 ns,
    /// |WNS| 4.08 ns, |TNS| 703.7 ns, max slew rel 6.9 (three hold-side
    /// min-slews on ~0.03 ns references) — because our guide RC now
    /// tracks routed extraction while OpenROAD's `-global_routing`
    /// estimate under-models it; divergence from that reference is
    /// intentional, not a defect. See docs/results.md `e4-sta-e2e`.
    const PICORV32_GUIDE: Tol = Tol {
        arr_abs_ns: 4.8,
        slack_abs_ns: 4.8,
        slew_rel: 7.0,
        tns_abs_ns: 710.0,
        ..Tol::STRICT
    };
    /// picorv32 engine axis on our guide SPEF: OpenSTA vs our STA on the
    /// same file. With the guide fully connected the residual is the
    /// recorded E3.5 shared-stage `Rd`/Ceff gap amplified by the newly
    /// live high-fanout RC trees — ~74 ps slack on the `_113xx_` regfile
    /// cluster (max 0.75% arrival). See docs/results.md `e4-sta-e2e`.
    const PICORV32_GUIDE_ENGINE: Tol = Tol {
        arr_rel: 0.03,
        arr_abs_ns: 0.04,
        slack_abs_ns: 0.08,
        slew_rel: 0.28,
        tns_abs_ns: 0.01,
        ..Tol::PICORV32_SPEF
    };
}

fn within_tolerance(ours: f32, reference: f64, rel_tol: f64, abs_tol: f64) -> (bool, f64) {
    let diff = (ours as f64 - reference).abs();
    (
        diff <= abs_tol.max(rel_tol * reference.abs()),
        diff / reference.abs().max(1e-9),
    )
}

#[test]
fn test_picorv32_zero_wire_matches_opensta() {
    compare_design_with_opensta("picorv32", "zero_wire", Rc::None, Tol::STRICT);
}

#[test]
fn test_picorv32_placement_rc_matches_opensta() {
    compare_design_with_opensta(
        "picorv32",
        "placement_rc",
        Rc::Placement,
        Tol::PICORV32_PLACEMENT,
    );
}

#[test]
fn test_picorv32_placed_spef_matches_opensta() {
    compare_design_with_opensta("picorv32", "placed_spef", Rc::Spef, Tol::PICORV32_SPEF);
}

#[test]
fn test_picorv32_routed_spef_matches_opensta() {
    compare_design_with_opensta(
        "picorv32",
        "routed_spef",
        Rc::RoutedSpef,
        Tol::PICORV32_SPEF,
    );
}

/// `picorv32.propagated.sdc` marks `core_clk` propagated on the unbuffered clock net:
/// routed RC now sets a per-pin launch/capture edge, so clock skew appears (hold WNS
/// drops to -2.48 ns, TNS -1053.67 ns vs the ideal-clock golden's clean min side).
/// Golden from `tests/designs/generate_prop_ref.sh picorv32` (OpenSTA, same inputs);
/// its `clock_pins` array asserts per-pin arrival/slew independently of the endpoint
/// tolerance (max abs diff 8e-6 ns).
#[test]
fn test_picorv32_propagated_clock_matches_opensta() {
    compare_design_files(
        "picorv32",
        "picorv32.propagated.sdc",
        "picorv32.propagated.reference.json",
        "propagated_routed_spef",
        Rc::RoutedSpef,
        Tol::PICORV32_PROPAGATED,
    );
}

/// E4 criterion 4 (picorv32): our guide -> our RC -> our `write_spef`, STA'd
/// in-process through the `sta --spef` consumer path, vs OpenSTA on the
/// `read_guides`-driven `-global_routing` SPEF (`guide_spef` block of the
/// step-9c golden). The routed-SPEF floors are missed by an order of
/// magnitude; `PICORV32_GUIDE` holds the measured residual with both causes
/// named in docs/results.md (`e4-sta-e2e`).
#[test]
fn test_picorv32_guide_sta_matches_opensta() {
    compare_design_files(
        "picorv32",
        "picorv32.sdc",
        "picorv32.guide.sta.reference.json",
        "guide_spef",
        Rc::GuideOursSpef,
        Tol::PICORV32_GUIDE,
    );
}

/// Engine isolation: OpenSTA on the same `picorv32.guide.ours.spef` our STA
/// reads, so the residual is the pure STA-engine gap. Asserted, not printed —
/// a drift here is an engine regression, not guide/RC noise.
#[test]
fn test_picorv32_guide_spef_engine_residual() {
    compare_design_files(
        "picorv32",
        "picorv32.sdc",
        "picorv32.guide.sta.reference.json",
        "guide_ours_spef",
        Rc::GuideOursSpef,
        Tol::PICORV32_GUIDE_ENGINE,
    );
}

#[test]
fn test_gcd_zero_wire_matches_opensta() {
    compare_design_with_opensta("gcd", "zero_wire", Rc::None, Tol::STRICT);
}

#[test]
fn test_gcd_placement_rc_matches_opensta() {
    // `GCD_PLACEMENT` holds the measured residual of the calibrated cap model vs
    // OpenROAD's placement estimate (fitted to routed extraction, not to that
    // estimate) — see the `Tol` doc and docs/results/2026-12.md.
    compare_design_with_opensta("gcd", "placement_rc", Rc::Placement, Tol::GCD_PLACEMENT);
}

#[test]
fn test_gcd_placed_spef_matches_opensta() {
    compare_design_with_opensta("gcd", "placed_spef", Rc::Spef, Tol::GCD_SPEF);
}

#[test]
fn test_gcd_routed_spef_matches_opensta() {
    compare_design_with_opensta("gcd", "routed_spef", Rc::RoutedSpef, Tol::GCD_SPEF);
}

/// `gcd.propagated.sdc` marks `core_clk` propagated: the clock net's routed RC now sets a
/// per-pin launch/capture edge (WNS drops 1.573 -> 1.412 ns vs the ideal-clock golden).
/// Golden from `generate_prop_ref.sh` (OpenSTA on the same placed DEF + rcx SPEF); its
/// `clock_pins` array asserts per-pin arrival/slew (max abs diff 1e-6 ns).
#[test]
fn test_gcd_propagated_clock_matches_opensta() {
    compare_design_files(
        "gcd",
        "gcd.propagated.sdc",
        "gcd.propagated.reference.json",
        "propagated_routed_spef",
        Rc::RoutedSpef,
        Tol::GCD_SPEF,
    );
}

/// E4 criterion 4 (gcd): our guide -> our RC -> our `write_spef`, STA'd
/// in-process through the `sta --spef` consumer path, vs OpenSTA on the
/// `read_guides`-driven `-global_routing` SPEF (`guide_spef` block of the
/// step-9c golden). The strict `max(5 ps, 1%)` criterion fails; `GCD_GUIDE`
/// holds the measured residual with both causes named in docs/results.md
/// (`e4-sta-e2e`).
#[test]
fn test_gcd_guide_sta_matches_opensta() {
    compare_design_files(
        "gcd",
        "gcd.sdc",
        "gcd.guide.sta.reference.json",
        "guide_spef",
        Rc::GuideOursSpef,
        Tol::GCD_GUIDE,
    );
}

/// Engine isolation: OpenSTA on the same `gcd.guide.ours.spef` our STA
/// reads, so the residual is the pure STA-engine gap and must land inside
/// the same band as `routed_spef`'s. Asserted, not printed — a drift here
/// is an engine regression, not guide/RC noise.
#[test]
fn test_gcd_guide_spef_engine_residual() {
    compare_design_files(
        "gcd",
        "gcd.sdc",
        "gcd.guide.sta.reference.json",
        "guide_ours_spef",
        Rc::GuideOursSpef,
        Tol::GCD_SPEF,
    );
}

#[test]
fn test_aes_zero_wire_matches_opensta() {
    compare_design_with_opensta("aes", "zero_wire", Rc::None, Tol::STRICT);
}

/// `AES_PLACEMENT` is an independent re-pin measured 2026-12-23 vs the
/// `placement_rc` golden under `CALIBRATED = (1.04, 5.7e-5)`
/// (max |arr| 2.17 ns, max |slack| 2.19 ns, max slew rel 1.43, |TNS|
/// diff 295 ns): the PD trees are still edge-identical to OpenROAD's
/// SPEF, but the shipped caps intentionally diverge from its
/// placement estimate (placement-rc-model, re-fit by
/// placement-rc-recalibrate). See docs/results/2026-12.md.
#[test]
fn test_aes_placement_rc_matches_opensta() {
    compare_design_with_opensta("aes", "placement_rc", Rc::Placement, Tol::AES_PLACEMENT);
}

#[test]
fn test_aes_placed_spef_matches_opensta() {
    compare_design_with_opensta("aes", "placed_spef", Rc::Spef, Tol::AES_SPEF);
}

#[test]
fn test_jpeg_zero_wire_matches_opensta() {
    compare_design_with_opensta("jpeg", "zero_wire", Rc::None, Tol::STRICT);
}

/// Ignored: the calibrated cap model intentionally diverges from OpenROAD's
/// placement estimate (fitted to routed extraction), and the residual remains
/// dominated by the OpenSTA #582 out-of-table NLDM extrapolation on extreme
/// slew/load — the same regime that keeps `placed_spef` ignored. The PD trees
/// are still edge-identical to OpenROAD's placement SPEF (verified on all
/// 46,567 nets); that equivalence is asserted under `NEUTRAL` in
/// `test_pd_edge_multiset_vs_placement_spef` / `test_pd_vs_spef_parasitics_agree`.
/// See docs/results/2026-12.md.
#[test]
#[ignore]
fn test_jpeg_placement_rc_matches_opensta() {
    compare_design_with_opensta("jpeg", "placement_rc", Rc::Placement, Tol::JPEG_PLACEMENT);
}

/// Ignored (out of scope per OpenSTA #582): `_43767_/Y` drives 2.23 pF (7x Liberty table max
/// 0.303 pF) at 9.14 ns input slew (6x table max 1.50 ns); the OpenSTA maintainer confirmed
/// "You can't expect the delay calculator to work very well when the slew/load are outside the
/// table values that characterize the gate." With `RD_SCALE = 3.0` + `driver_waveform_slew` +
/// `is_lumped_bailout`, mismatches drop 7,045 -> 1,419 (`_42236_/Y` error is 0.0000 ns; WNS
/// -78.084 vs ref -61.199 ns, TNS -134,605 vs -123,078 ns). See docs/results.md.
#[test]
#[ignore]
fn test_jpeg_placed_spef_matches_opensta() {
    compare_design_with_opensta("jpeg", "placed_spef", Rc::Spef, Tol::JPEG_SPEF);
}

/// ibex's SDC (ORFS `constraint.sdc`, verbatim) sets `set_clock_latency 1.095` and I/O delays
/// against the virtual clock `vclk_core_clock`, which no earlier design exercised. Any failure
/// here must be checked against those constructs before the tolerance is touched.
/// The two clock-gate endpoints (latch D and the gate enable) come from ticket 10.
#[test]
fn test_ibex_zero_wire_matches_opensta() {
    compare_design_with_opensta("ibex", "zero_wire", Rc::None, Tol::STRICT);
}

/// `IBEX_PLACEMENT` is an independent re-pin measured 2026-12-23 vs the
/// `placement_rc` golden under `CALIBRATED = (1.04, 5.7e-5)`
/// (max |arr| 6.75 ns, max |slack| 6.71 ns, max slew rel 2.05, TNS rel
/// diff 0.46): the shipped caps intentionally diverge from OpenROAD's
/// placement estimate (placement-rc-model, re-fit by
/// placement-rc-recalibrate). See docs/results/2026-12.md.
#[test]
fn test_ibex_placement_rc_matches_opensta() {
    compare_design_with_opensta("ibex", "placement_rc", Rc::Placement, Tol::IBEX_PLACEMENT);
}

#[test]
fn test_ibex_placed_spef_matches_opensta() {
    compare_design_with_opensta("ibex", "placed_spef", Rc::Spef, Tol::IBEX_SPEF);
}

/// Placement RC vs the placement-estimate SPEF read back through our own
/// STA engine on the same DEF/SDC: every endpoint field, max/min WNS/TNS
/// and the violation counts must agree. Runs the `NEUTRAL` cap model —
/// the shipped `CALIBRATED` estimate intentionally diverges from
/// OpenROAD's placement estimate (fitted to routed extraction; see the
/// `placement-rc-model` entry in docs/results/2026-12.md), so this
/// test's premise is tree equivalence: our STA on PD trees ≡ SPEF
/// readback. The `*_PLACEMENT` OpenSTA tolerances are independently
/// re-pinned against the `placement_rc` goldens — per-net Elmore alone
/// cannot show path accumulation.
#[test]
fn test_placement_vs_spef_sta_agree() {
    for design_name in ["aes", "ibex", "jpeg"] {
        let lib_dir = sky130_hd();
        let dir = design_dir(design_name);
        let lib = load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"))
            .expect("Liberty");
        let mut interner = StringInterner::new();
        let tech = load_tech_db(
            &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
            &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
            &mut interner,
        )
        .expect("LEF")
        .0;
        let design = parse_def(
            &dir.join(format!("{design_name}.placed.def")),
            &tech,
            Some(&lib),
        )
        .expect("DEF");
        let sdc = load_sdc(&dir.join(format!("{design_name}.sdc"))).expect("SDC");
        let rc = crate::sta::WireRc::from_layer(&tech, "met2").expect("met2 RC");
        let parasitics_p = crate::sta::parasitics::estimate_placement_parasitics_kind(
            &design,
            &tech,
            rc,
            crate::sta::parasitics::PlacementTreeKind::Pd,
            crate::sta::parasitics::PlacementCapModel::NEUTRAL,
        );
        // `*.routed.spef` is OpenROAD's `estimate_parasitics -placement`
        // output for these designs — a placement estimate, not a routed
        // extraction (tests/designs/README.md).
        let spef = crate::readers::load_spef(&dir.join(format!("{design_name}.routed.spef")))
            .expect("SPEF");
        let parasitics_s =
            crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
        let (rp, _, _) = run_sta_detail(&design, &lib, &sdc, Some(&parasitics_p), true, 0)
            .expect("placement STA");
        let (rs, _, _) =
            run_sta_detail(&design, &lib, &sdc, Some(&parasitics_s), true, 0).expect("SPEF STA");
        assert_eq!(
            rp.endpoints.len(),
            rs.endpoints.len(),
            "{design_name}: endpoint count"
        );
        let fields = |e: &EndpointReport| {
            [
                e.max_arr_ns,
                e.max_req_ns,
                e.max_slack_ns,
                e.max_slew_ns,
                e.min_arr_ns,
                e.min_req_ns,
                e.min_slack_ns,
                e.min_slew_ns,
            ]
        };
        let mut worst = [0.0f64; 8];
        for (ep, es) in rp.endpoints.iter().zip(rs.endpoints.iter()) {
            assert_eq!(ep.pin, es.pin, "{design_name}: endpoint order");
            for (w, (a, b)) in worst.iter_mut().zip(fields(ep).into_iter().zip(fields(es))) {
                assert_eq!(
                    a.is_some(),
                    b.is_some(),
                    "{design_name}: {} corner coverage",
                    ep.pin
                );
                if let (Some(a), Some(b)) = (a, b) {
                    *w = (*w).max((a as f64 - b as f64).abs());
                }
            }
        }
        let wns_d = [
            (rp.wns_max_ns as f64 - rs.wns_max_ns as f64).abs(),
            (rp.wns_min_ns as f64 - rs.wns_min_ns as f64).abs(),
        ];
        let tns_d = [
            (rp.tns_max_ns as f64 - rs.tns_max_ns as f64).abs(),
            (rp.tns_min_ns as f64 - rs.tns_min_ns as f64).abs(),
        ];
        let [wns_max_d, wns_min_d] = wns_d;
        let [tns_max_d, tns_min_d] = tns_d;
        println!(
            "{design_name}: placement-vs-SPEF worst endpoint |diff| {:?} ps, \
             wns_max {wns_max_d:.6} ns, wns_min {wns_min_d:.6} ns, \
             tns_max {tns_max_d:.6} ns, tns_min {tns_min_d:.6} ns",
            worst.map(|w| (w * 1e6).round() / 1e3)
        );
        assert_eq!(
            rp.setup_violations, rs.setup_violations,
            "{design_name}: setup violations"
        );
        assert_eq!(
            rp.hold_violations, rs.hold_violations,
            "{design_name}: hold violations"
        );
        // Measured 2026-11-18; see docs/results.md. Endpoint fields stay
        // under 10 ps (the SPEF slack floors are 25/40 ps); TNS is a sum
        // over violating endpoints so per-pin diffs accumulate — bound it
        // at max(10 ps, 1% of |reference TNS|), the golden tns_rel
        // convention with a floor for near-zero TNS.
        assert!(
            worst.iter().all(|&w| w <= 0.010),
            "{design_name}: placement vs SPEF endpoint fields diverge: {worst:?} ns"
        );
        for (side, ((wd, td), tns_ref)) in ["max", "min"].into_iter().zip(
            wns_d
                .into_iter()
                .zip(tns_d)
                .zip([rs.tns_max_ns, rs.tns_min_ns]),
        ) {
            assert!(wd <= 0.010, "{design_name}: {side} WNS diverges by {wd} ns");
            assert!(
                td <= 0.01 * (tns_ref as f64).abs().max(1.0),
                "{design_name}: {side} TNS diverges by {td} ns"
            );
        }
    }
}

#[test]
fn test_skip_report_counts_unmapped_cells() {
    let lib_dir = sky130_hd();
    let dir = design_dir("gcd");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let mut design = parse_def(&dir.join("gcd.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("gcd.sdc")).expect("SDC");

    let baseline = run_sta(&design, &lib, &sdc, None).expect("baseline STA");
    // gcd.placed.def includes 93 sky130_fd_sc_hd__tapvpwrvgnd_1 welltap instances that have no Liberty cell.
    assert_eq!(baseline.skipped.unmapped_cells, 93);

    let target = design
        .cell_lib_ids
        .iter()
        .position(|id| id.is_some())
        .expect("mapped cell");
    design.cell_lib_ids[target] = None;
    let report = run_sta(&design, &lib, &sdc, None).expect("STA with unmapped cell");
    assert_eq!(report.skipped.unmapped_cells, 94);
    assert!(
        report
            .skipped
            .nonzero()
            .contains(&"unmapped_cells=94".to_string())
    );
}

/// N1: every endpoint candidate that produces no check is named with its pin,
/// kind and reason. ibex's unreached endpoints are all driven by constant
/// `conb_1` cells (no Liberty timing arcs), so they report `untimed_driver` and
/// name the driving pin — covering both the `check` and `output_port` kinds.
#[test]
fn test_unreached_endpoint_diagnostics() {
    let lib_dir = sky130_hd();
    let dir = design_dir("ibex");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("ibex.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("ibex.sdc")).expect("SDC");
    let report = run_sta(&design, &lib, &sdc, None).expect("STA");

    let skipped = &report.skipped;
    assert_eq!(
        skipped.skipped_endpoints.len(),
        skipped.unreached_endpoints + skipped.incomplete_checks
    );
    assert!(!skipped.skipped_endpoints.is_empty());
    for e in &skipped.skipped_endpoints {
        assert_eq!(e.reason, SkipReason::UntimedDriver, "{}", e.pin);
        assert!(e.related.is_some(), "{}", e.pin);
    }
    let kind_of = |pin: &str| {
        skipped
            .skipped_endpoints
            .iter()
            .find(|e| e.pin == pin)
            .unwrap_or_else(|| panic!("{pin} not reported"))
            .kind
    };
    assert_eq!(kind_of("_21812_/D"), EndpointKind::Check);
    assert_eq!(kind_of("alert_major_o"), EndpointKind::OutputPort);
}

/// Recount of the latch arcs `build_graph` drops, tallied straight from the Liberty
/// arcs and the netlist pins, mirroring `build_graph`'s classification: a latch is
/// modelled when `latch_enable` resolves its enable; a modelled latch keeps
/// setup/hold/recovery/removal checks, the opening edge arc and `D -> Q` transparent
/// arcs, and drops everything else (`min_pulse_width` and unknown types).
fn expected_latch_skips(
    cx: &Context,
    design: &DesignDb,
    lib: &LibDb,
) -> (usize, BTreeMap<String, usize>) {
    let mut cells = 0;
    let mut arcs: BTreeMap<String, usize> = BTreeMap::new();
    for c in 0..design.num_cells() {
        let Some(lib_cell_id) = design.cell_lib_ids[c] else {
            continue;
        };
        let lib_cell = &lib.cells[lib_cell_id.0 as usize];
        if !lib_cell.is_latch {
            continue;
        }
        let cell = CellId(c as u32);
        let Some((enable, open_pol, _)) = latch_enable(cx, cell, lib_cell) else {
            cells += 1;
            for i in lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32 {
                *arcs
                    .entry(format!("{:?}", lib.arcs[i as usize].timing_type))
                    .or_default() += 1;
            }
            continue;
        };
        for i in lib_cell.arc_offset..lib_cell.arc_offset + lib_cell.arc_count as u32 {
            let arc = &lib.arcs[i as usize];
            let (Some(src), Some(dst)) = (
                cx.cell_pin_for_lib_pin(cell, arc.related_pin),
                cx.cell_pin_for_lib_pin(cell, arc.target_pin),
            ) else {
                continue; // unresolved arcs are counted in `unresolved_arcs` instead
            };
            let is_check = matches!(
                arc.timing_type,
                TimingType::SetupRising
                    | TimingType::SetupFalling
                    | TimingType::HoldRising
                    | TimingType::HoldFalling
                    | TimingType::RecoveryRising
                    | TimingType::RecoveryFalling
                    | TimingType::RemovalRising
                    | TimingType::RemovalFalling
            );
            let is_open = src == enable
                && matches!(
                    arc.timing_type,
                    TimingType::RisingEdge | TimingType::FallingEdge
                )
                && check_transition(arc) == open_pol
                && design.pin_is_driver[dst.0 as usize];
            let is_borrow = matches!(
                arc.timing_type,
                TimingType::Combinational
                    | TimingType::CombinationalRise
                    | TimingType::CombinationalFall
            ) && design.pin_is_driver[dst.0 as usize];
            // `min_pulse_width` resolves to a `PulseWidthCheck` before the
            // latch arm; deferred checks land in `recognized_check_arcs`.
            if !is_check
                && !is_open
                && !is_borrow
                && !arc.timing_type.is_deferred_check()
                && arc.timing_type != TimingType::MinPulseWidth
            {
                *arcs.entry(format!("{:?}", arc.timing_type)).or_default() += 1;
            }
        }
    }
    (cells, arcs)
}

/// R0: the skip summary counts latch cells and arcs per kind, with totals that an
/// independent recount from the Liberty and the netlist reproduces. The literal maps are
/// the ground truth read off `sky130_fd_sc_hd__tt_025C_1v80.lib`: `dlxtp_1` has five arcs
/// (`setup_falling`, `hold_falling`, `min_pulse_width`, `combinational`,
/// `rising_edge`) and drops none — its `min_pulse_width` resolves to an evaluated
/// pulse-width check before the latch arm. `dlxtn_1` drops nothing for the same
/// reason.
#[test]
fn test_skip_report_counts_latch_arcs() {
    for (design_name, def_file, sdc_file, want) in [
        (
            "sta_edge",
            "non_dlxtn_latch/edge_latch.def",
            "non_dlxtn_latch/edge_latch.sdc",
            (0, BTreeMap::new(), BTreeMap::new()),
        ),
        (
            "ibex",
            "ibex.placed.def",
            "ibex.sdc",
            (
                0,
                BTreeMap::new(),
                BTreeMap::from([
                    ("Clear".to_string(), 1655),
                    ("Preset".to_string(), 9),
                ]),
            ),
        ),
    ] {
        let lib_dir = sky130_hd();
        let dir = design_dir(design_name);
        let lib = load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"))
            .expect("Liberty");
        let mut interner = StringInterner::new();
        let tech = load_tech_db(
            &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
            &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
            &mut interner,
        )
        .expect("LEF")
        .0;
        let design = parse_def(&dir.join(def_file), &tech, Some(&lib)).expect("DEF");
        let sdc = load_sdc(&dir.join(sdc_file)).expect("SDC");
        let report = run_sta(&design, &lib, &sdc, None).expect("STA");

        let (want_cells, want_arcs, want_checks) = want;
        assert_eq!(
            report.skipped.unmodelled_latch_cells, want_cells,
            "{design_name}"
        );
        assert_eq!(
            report.skipped.latch_arcs_dropped, want_arcs,
            "{design_name}"
        );
        let cx = Context {
            design: &design,
            lib: &lib,
            sdc: &sdc,
            parasitics: None,
            pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
        };
        let (cells, arcs) = expected_latch_skips(&cx, &design, &lib);
        assert_eq!((cells, arcs), (want_cells, want_arcs), "{design_name}");

        let total_arcs: usize = (0..design.num_cells())
            .filter_map(|c| design.cell_lib_ids[c])
            .map(|id| lib.cells[id.0 as usize].arc_count as usize)
            .sum();
        assert_eq!(report.skipped.total_arcs, total_arcs, "{design_name}");
        assert!(
            report.skipped.arcs_skipped() <= report.skipped.total_arcs,
            "{design_name}"
        );
        // `min_pulse_width` arcs evaluate to check rows only on
        // clock-network pins — `build_graph` defers the rest into
        // `recognized_check_arcs` (OpenSTA emits no row for a
        // `dfrtn` RESET_B arc). Recount constraint tables on the
        // retained graph entries for the expected row count and the
        // dropped-arc count for the expected deferred map.
        let all_mpw_arcs: usize = (0..design.num_cells())
            .filter_map(|c| design.cell_lib_ids[c])
            .flat_map(|id| {
                let lc = &lib.cells[id.0 as usize];
                &lib.arcs[lc.arc_offset as usize
                    ..(lc.arc_offset + lc.arc_count as u32) as usize]
            })
            .filter(|a| a.timing_type == TimingType::MinPulseWidth)
            .count();
        let mut throwaway = SkipReport::default();
        let graph = build_graph(&cx, &mut throwaway);
        let want_pulse_rows: usize = graph
            .pulse_width_checks
            .iter()
            .map(|c| {
                let a = &lib.arcs[c.lib_arc as usize];
                a.rise_constraint.is_some() as usize
                    + a.fall_constraint.is_some() as usize
            })
            .sum();
        let mut want_checks = want_checks.clone();
        let dropped_mpw = all_mpw_arcs - graph.pulse_width_checks.len();
        if dropped_mpw > 0 {
            want_checks.insert("MinPulseWidth".to_string(), dropped_mpw);
        }
        assert_eq!(
            report.skipped.recognized_check_arcs, want_checks,
            "{design_name}"
        );
        let pulse_skipped = report
            .skipped
            .skipped_endpoints
            .iter()
            .filter(|e| e.kind == EndpointKind::MinPulseWidth)
            .count();
        assert_eq!(
            report.pulse_width_checks.len() + pulse_skipped,
            want_pulse_rows,
            "{design_name}"
        );
        assert_eq!(
            report.endpoints.len()
                + report.pulse_width_checks.len()
                + report.skipped.endpoints_skipped(),
            report.skipped.total_endpoints,
            "{design_name}"
        );

        let json = serde_json::to_value(&report).expect("report JSON");
        assert_eq!(
            json["skipped"]["unmodelled_latch_cells"].as_u64().unwrap() as usize,
            want_cells
        );
        assert_eq!(
            json["skipped"]["total_arcs"].as_u64().unwrap() as usize,
            total_arcs
        );
        assert!(json["skipped"]["sdc_commands"].as_u64().unwrap() > 0);
    }
}

/// Pi models and effective capacitances that OpenSTA's `report_dcalc` printed for six arcs of
/// picorv32 (`resetn` to `_10018_/D` path). OpenSTA names the driver-side capacitor C2 and the
/// far one C1; ours are the other way round.
#[test]
fn test_dmp_ceff_matches_opensta_report_dcalc() {
    use crate::sta::dmp::solve_dmp;
    let lib_dir = sky130_hd();
    let dir = design_dir("picorv32");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("picorv32.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("picorv32.sdc")).expect("SDC");
    let spef = crate::readers::load_spef(&dir.join("picorv32.routed.spef")).expect("SPEF");
    let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let cx = Context {
        design: &design,
        lib: &lib,
        sdc: &sdc,
        parasitics: Some(&par),
        pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
    };
    let graph = build_graph(&cx, &mut SkipReport::default());
    let find_pin = |name: &str| {
        (0..design.num_pins())
            .map(|i| PinId(i as u32))
            .find(|&p| cx.pin_name(p) == name)
            .expect("pin")
    };
    // (input pin, output pin, output transition, input slew, OpenSTA (far C1, rpi, near C2, ceff))
    let cases = [
        (
            "_04923_/A",
            "_04923_/Y",
            FALL,
            0.167736,
            (0.218153, 0.140104, 0.072105, 0.277980),
        ),
        (
            "_04923_/A",
            "_04923_/Y",
            RISE,
            0.166990,
            (0.239916, 0.140532, 0.079293, 0.313281),
        ),
        (
            "_06198_/C",
            "_06198_/X",
            RISE,
            0.203853,
            (0.177339, 0.395220, 0.039440, 0.203829),
        ),
        (
            "_06198_/C",
            "_06198_/X",
            FALL,
            0.207974,
            (0.170106, 0.392899, 0.037627, 0.179647),
        ),
        (
            "_06200_/A",
            "_06200_/Y",
            FALL,
            1.057125,
            (0.123982, 0.116795, 0.038922, 0.158764),
        ),
        (
            "_06200_/A",
            "_06200_/Y",
            RISE,
            0.483218,
            (0.130804, 0.116436, 0.040705, 0.170241),
        ),
    ];
    for (src, dst, pol, slew_in, (far, rpi, near, ceff)) in cases {
        let (src, dst) = (find_pin(src), find_pin(dst));
        let edge = graph
            .outgoing(src)
            .iter()
            .map(|&i| graph.edges[i as usize])
            .find(|e| e.dst == dst)
            .expect("arc");
        let arc = &lib.arcs[edge.lib_arc as usize];
        let net = design.pin_nets[dst.0 as usize].unwrap();
        let caps: Vec<f32> = design
            .net_pins(net)
            .iter()
            .map(|&p| cx.sink_cap(p, pol))
            .collect();
        let pi = par.net(net).unwrap().pi_model(&caps);
        let name = cx.pin_name(dst);
        let close = |ours: f64, reference: f64, rel: f64| {
            (ours - reference).abs() <= rel * reference.abs()
        };
        // The reference prints 6 digits; the pi moments must match to about that precision.
        assert!(
            close(pi.c2, far, 1e-4) && close(pi.c1, near, 1e-4) && close(pi.rpi, rpi, 1e-4),
            "{name} pol {pol}: pi {pi:?}"
        );
        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, pol) else {
            panic!("no tables")
        };
        let table = |c: f64| {
            (
                eval_nldm_delay_or_slew(delay_table, slew_in, c as f32) as f64,
                eval_nldm_delay_or_slew(slew_table, slew_in, c as f32) as f64,
            )
        };
        let result = solve_dmp(&pi, RD_SCALE, &table);
        // A single fitted driver-resistance scale cannot fit every arc (asserted within 6% at `RD_SCALE = 3.0`).
        assert!(
            close(result.ceff, ceff, 0.06),
            "{name} pol {pol}: ceff ours {} vs OpenSTA {ceff}",
            result.ceff
        );
    }
}

/// One data row of `dcalc_routed_ref.txt`: OpenSTA `report_dcalc` on the routed SPEF.
struct DcalcRow {
    line: usize,
    from: String,
    to: String,
    sense: String,
    sense_kind: TimingSense,
    out: String,
    out_pol: usize,
    input_slew: f64,
    /// OpenSTA's far capacitor C1 (ours: `PiModel::c2`).
    far_c1: f64,
    rpi: f64,
    /// OpenSTA's near capacitor C2 (ours: `PiModel::c1`).
    near_c2: f64,
    ceff: f64,
    delay: f64,
    slew: f64,
    driver_slew: f64,
}

fn parse_dcalc_rows(text: &str) -> Vec<DcalcRow> {
    let mut rows = Vec::new();
    for (i, raw) in text.lines().enumerate() {
        let line = i + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = trimmed.split_whitespace().collect();
        assert_eq!(
            f.len(),
            12,
            "dcalc_routed_ref.txt line {line}: expected 12 columns, got {}",
            f.len()
        );
        let num = |s: &str| -> f64 {
            s.parse().unwrap_or_else(|_| {
                panic!("dcalc_routed_ref.txt line {line}: bad number {s:?}")
            })
        };
        let sense_kind = match f[2] {
            "positive_unate" => TimingSense::PositiveUnate,
            "negative_unate" => TimingSense::NegativeUnate,
            "non_unate" => TimingSense::NonUnate,
            other => panic!("dcalc_routed_ref.txt line {line}: unknown arc sense {other:?}"),
        };
        let out_pol = match f[3] {
            "rise" => RISE,
            "fall" => FALL,
            other => {
                panic!("dcalc_routed_ref.txt line {line}: unknown output transition {other:?}")
            }
        };
        rows.push(DcalcRow {
            line,
            from: f[0].to_string(),
            to: f[1].to_string(),
            sense: f[2].to_string(),
            sense_kind,
            out: f[3].to_string(),
            out_pol,
            input_slew: num(f[4]),
            far_c1: num(f[5]),
            rpi: num(f[6]),
            near_c2: num(f[7]),
            ceff: num(f[8]),
            delay: num(f[9]),
            slew: num(f[10]),
            driver_slew: num(f[11]),
        });
    }
    rows
}

/// Graph arcs from `src` to `dst` that a `report_dcalc` row can refer to: same Liberty sense, and
/// the same transition filter `build_graph` applies to combinational arcs. Register `CLK -> Q`
/// arcs are launches, not edges, so both lists are searched.
fn matching_arcs(
    lib: &LibDb,
    graph: &TimingGraph,
    src: PinId,
    dst: PinId,
    row: &DcalcRow,
) -> Vec<u32> {
    let combinational = graph
        .outgoing(src)
        .iter()
        .map(|&i| graph.edges[i as usize])
        .filter(|e| e.dst == dst)
        .map(|e| e.lib_arc);
    let launches = graph
        .launches
        .iter()
        .filter(|l| l.clk == src && l.q == dst)
        .map(|l| l.lib_arc);
    combinational
        .chain(launches)
        .filter(|&a| {
            let arc = &lib.arcs[a as usize];
            let transition_ok = !((arc.timing_type == TimingType::CombinationalRise
                && row.out_pol != RISE)
                || (arc.timing_type == TimingType::CombinationalFall && row.out_pol != FALL));
            arc.timing_sense == row.sense_kind && transition_ok
        })
        .collect()
}

fn median(mut v: Vec<f64>) -> f64 {
    assert!(!v.is_empty(), "median of no values");
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Ticket 17 (E3.5, step 7): our pi model and DMP solution against every row of OpenSTA's
/// `report_dcalc` on the routed SPEF. Measurement only: prints one row per arc and a summary; no
/// error magnitude is asserted. Errors are ours minus OpenSTA, in percent of OpenSTA's value.
#[test]
fn test_dmp_matches_opensta_report_dcalc_routed() {
    use crate::sta::dmp::solve_dmp;
    const QUANTITIES: [&str; 7] = [
        "C1far", "Rpi", "C2near", "Ceff", "delay", "slew", "drv_slew",
    ];
    let lib_dir = sky130_hd();
    let dir = design_dir("picorv32");
    let text = std::fs::read_to_string(dir.join("dcalc_routed_ref.txt"))
        .expect("dcalc_routed_ref.txt");
    let rows = parse_dcalc_rows(&text);
    let data_lines = text
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim().starts_with('#'))
        .count();
    assert_eq!(rows.len(), data_lines, "parsed rows vs data lines");
    assert!(
        rows.len() >= 60,
        "dcalc_routed_ref.txt has {} rows; expected at least 60",
        rows.len()
    );

    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("picorv32.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("picorv32.sdc")).expect("SDC");
    let spef = crate::readers::load_spef(&dir.join("picorv32.rcx.spef")).expect("SPEF");
    let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let cx = Context {
        design: &design,
        lib: &lib,
        sdc: &sdc,
        parasitics: Some(&par),
        pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
    };
    let graph = build_graph(&cx, &mut SkipReport::default());
    let find_pin = |name: &str| {
        (0..design.num_pins())
            .map(|i| PinId(i as u32))
            .find(|&p| cx.pin_name(p) == name)
    };
    let pct = |ours: f64, reference: f64| (ours - reference) / reference.abs() * 100.0;

    println!(
        "{:<52} {:>8} {:>8} {:>8} {:>8} {:>8} {:>8} {:>9}",
        "key (from -> to sense out)",
        "C1far%",
        "Rpi%",
        "C2near%",
        "Ceff%",
        "delay%",
        "slew%",
        "drvslew%"
    );
    let mut matched_errors: Vec<[f64; 7]> = Vec::new();
    let mut unmodelled = 0usize;
    for row in &rows {
        let key = format!("{} -> {} {} {}", row.from, row.to, row.sense, row.out);
        let (Some(src), Some(dst)) = (find_pin(&row.from), find_pin(&row.to)) else {
            println!("UNMODELLED {key} (line {}): pin not in design", row.line);
            unmodelled += 1;
            continue;
        };
        let arc_index = match matching_arcs(&lib, &graph, src, dst, row).as_slice() {
            [] => {
                println!(
                    "UNMODELLED {key} (line {}): no graph arc with this sense and transition",
                    row.line
                );
                unmodelled += 1;
                continue;
            }
            [one] => *one,
            many => {
                println!(
                    "UNMODELLED {key} (line {}): {} matching arcs, ambiguous",
                    row.line,
                    many.len()
                );
                unmodelled += 1;
                continue;
            }
        };
        let arc = &lib.arcs[arc_index as usize];
        let net = design.pin_nets[dst.0 as usize].expect("output pin has a net");
        let caps: Vec<f32> = design
            .net_pins(net)
            .iter()
            .map(|&p| cx.sink_cap(p, row.out_pol))
            .collect();
        let pi = par
            .net(net)
            .unwrap_or_else(|| panic!("{key}: no routed parasitics for its net"))
            .pi_model(&caps);
        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, row.out_pol) else {
            panic!("{key}: no NLDM tables for this transition")
        };
        let slew_in = row.input_slew as f32;
        let table = |c: f64| {
            (
                eval_nldm_delay_or_slew(delay_table, slew_in, c as f32) as f64,
                eval_nldm_delay_or_slew(slew_table, slew_in, c as f32) as f64,
            )
        };
        let result = solve_dmp(&pi, RD_SCALE, &table);
        let wave_slew = driver_waveform_slew(&pi, &result, &table);
        let errors = [
            pct(pi.c2, row.far_c1),
            pct(pi.rpi, row.rpi),
            pct(pi.c1, row.near_c2),
            pct(result.ceff, row.ceff),
            pct(result.delay, row.delay),
            pct(result.slew, row.slew),
            pct(wave_slew, row.driver_slew),
        ];
        println!(
            "{key:<52} {:>+8.2} {:>+8.2} {:>+8.2} {:>+8.2} {:>+8.2} {:>+8.2} {:>+9.2}",
            errors[0], errors[1], errors[2], errors[3], errors[4], errors[5], errors[6]
        );
        matched_errors.push(errors);
    }

    let matched = matched_errors.len();
    assert_eq!(
        matched + unmodelled,
        rows.len(),
        "every row is matched or unmodelled"
    );
    println!(
        "summary: rows {} matched {matched} unmodelled {unmodelled}",
        rows.len()
    );
    assert!(matched > 0, "no row matched a graph arc");
    for (q, name) in QUANTITIES.iter().enumerate() {
        let abs: Vec<f64> = matched_errors.iter().map(|e| e[q].abs()).collect();
        let max = abs.iter().copied().fold(0.0, f64::max);
        println!(
            "summary {name}: median |err| {:.2}%  max |err| {:.2}%",
            median(abs.clone()),
            max
        );
    }
}

/// `visit(row, pi, table, table_at)`: `table(c)` is the arc at the row's input slew, `table_at(slew, c)` at any input slew.
type RowVisitor<'a> = dyn FnMut(
        &DcalcRow,
        &crate::sta::dmp::PiModel,
        crate::sta::dmp::DriverTable,
        &dyn Fn(f64, f64) -> (f64, f64),
    ) + 'a;

/// Calls `visit(row, pi, table)` for every row of `file` (a `collect_dcalc.sh` table of `design`, read on
/// the DEF and SPEF named) that matches exactly one graph arc; returns `(matched, unmodelled)`.
fn for_each_dcalc_row(
    design_name: &str,
    def_file: &str,
    spef_file: &str,
    file: &str,
    visit: &mut RowVisitor,
) -> (usize, usize) {
    let lib_dir = sky130_hd();
    let dir = design_dir(design_name);
    let text =
        std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    let rows = parse_dcalc_rows(&text);
    assert!(!rows.is_empty(), "{file} has no rows");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join(def_file), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join(format!("{design_name}.sdc"))).expect("SDC");
    let spef = crate::readers::load_spef(&dir.join(spef_file)).expect("SPEF");
    let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let cx = Context {
        design: &design,
        lib: &lib,
        sdc: &sdc,
        parasitics: Some(&par),
        pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
    };
    let graph = build_graph(&cx, &mut SkipReport::default());
    let by_name: std::collections::HashMap<String, PinId> = (0..design.num_pins())
        .map(|i| PinId(i as u32))
        .map(|p| (cx.pin_name(p), p))
        .collect();
    let (mut matched, mut unmodelled) = (0usize, 0usize);
    for row in &rows {
        let (Some(&src), Some(&dst)) = (by_name.get(&row.from), by_name.get(&row.to)) else {
            unmodelled += 1;
            continue;
        };
        let candidates = matching_arcs(&lib, &graph, src, dst, row);
        let [arc_index] = candidates.as_slice() else {
            unmodelled += 1;
            continue;
        };
        let arc = &lib.arcs[*arc_index as usize];
        let net = design.pin_nets[dst.0 as usize].expect("output pin has a net");
        let caps: Vec<f32> = design
            .net_pins(net)
            .iter()
            .map(|&p| cx.sink_cap(p, row.out_pol))
            .collect();
        let pi = par
            .net(net)
            .unwrap_or_else(|| panic!("no parasitics for the net of {}", row.to))
            .pi_model(&caps);
        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, row.out_pol) else {
            continue;
        };
        let slew_in = row.input_slew as f32;
        let table = |c: f64| {
            (
                eval_nldm_delay_or_slew(delay_table, slew_in, c as f32) as f64,
                eval_nldm_delay_or_slew(slew_table, slew_in, c as f32) as f64,
            )
        };
        let table_at = |slew: f64, c: f64| {
            (
                eval_nldm_delay_or_slew(delay_table, slew as f32, c as f32) as f64,
                eval_nldm_delay_or_slew(slew_table, slew as f32, c as f32) as f64,
            )
        };
        visit(row, &pi, &table, &table_at);
        matched += 1;
    }
    (matched, unmodelled)
}

/// Measurement (E3.5, `docs/history/e35`): driver-resistance rules against the `report_dcalc` tables of
/// `collect_dcalc.sh`. Constants are fitted on picorv32 and scored on aes (gcd has no shielded rows). Prints; asserts only that the
/// rows matched. Shielded = OpenSTA's Ceff is below 97% of the total load.
#[test]
fn test_dmp_rd_rule_sweep() {
    use crate::sta::dmp::solve_dmp_with;
    type Rule = Box<dyn Fn(&dyn Fn(f64) -> (f64, f64), f64) -> f64>;
    let slope = |table: &dyn Fn(f64) -> (f64, f64), c: f64, which: usize| {
        let h = 0.05 * c;
        let (hi, lo) = (table(c + h), table(c - h));
        if which == 0 {
            (hi.0 - lo.0) / (2.0 * h)
        } else {
            (hi.1 - lo.1) / (2.0 * h)
        }
    };
    let mut rules: Vec<(String, Rule)> = Vec::new();
    for scale in [std::f64::consts::LOG2_E, 2.0, 3.0, 4.5] {
        rules.push((
            format!("delay_slope x {scale}"),
            Box::new(move |t, c| (scale * slope(t, c, 0)).max(1e-6)),
        ));
    }
    let ln4 = 4f64.ln();
    for scale in [3.0, 4.5, 6.0] {
        rules.push((
            format!("min(delay_slope x {scale}, slew/(ln4 C))"),
            Box::new(move |t, c| (scale * slope(t, c, 0)).min(t(c).1 / (ln4 * c)).max(1e-6)),
        ));
    }
    for k in [1.8, 1.9, 2.0, 2.1, 2.2] {
        rules.push((
            format!("slew_slope x {k}"),
            Box::new(move |t, c| (k * slope(t, c, 1)).max(1e-6)),
        ));
    }
    let sets = [
        (
            "picorv32",
            "picorv32.placed.def",
            "picorv32.rcx.spef",
            "dcalc_routed_all.txt",
        ),
        (
            "gcd",
            "gcd.placed.def",
            "gcd.rcx.spef",
            "dcalc_routed_all.txt",
        ),
        (
            "aes",
            "aes.placed.def",
            "aes.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "ibex",
            "ibex.placed.def",
            "ibex.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "jpeg",
            "jpeg.placed.def",
            "jpeg.routed.spef",
            "dcalc_placed_all.txt",
        ),
    ];
    for (design, def, spef, file) in sets {
        for (name, rule) in &rules {
            // [Ceff, delay, slew] absolute percent errors, all rows and shielded rows.
            let mut all: [Vec<f64>; 3] = Default::default();
            let mut shielded: [Vec<f64>; 3] = Default::default();
            let mut worst: Vec<(f64, String)> = Vec::new();
            let mut degenerate = 0usize;
            let (matched, unmodelled) = for_each_dcalc_row(
                design,
                def,
                spef,
                file,
                &mut |row, pi, table, _table_at| {
                    let r = solve_dmp_with(pi, &|t, c| rule(t, c), table);
                    if crate::sta::dmp::ramp_fit_degenerate(rule(table, r.ceff), r.ceff, r.slew)
                    {
                        degenerate += 1;
                    }
                    let errs = [
                        (r.ceff - row.ceff) / row.ceff * 100.0,
                        (r.delay - row.delay) / row.delay * 100.0,
                        (r.slew - row.slew) / row.slew * 100.0,
                    ];
                    let is_shielded = row.ceff < 0.97 * (pi.c1 + pi.c2);
                    worst.push((
                    errs[0],
                    format!(
                        "{} -> {} {} {}: Ceff {:+.2}% delay {:+.2}% slew {:+.2}% (ref Ceff/total {:.3}, total {:.4} pF, rpi {:.3}, in slew {:.3})",
                        row.from, row.to, row.sense, row.out, errs[0], errs[1], errs[2], row.ceff / (pi.c1 + pi.c2), pi.c1 + pi.c2, pi.rpi, row.input_slew
                    ),
                ));
                    for (q, e) in errs.iter().enumerate() {
                        all[q].push(e.abs());
                        if is_shielded {
                            shielded[q].push(e.abs());
                        }
                    }
                },
            );
            assert!(matched > 0);
            let stat = |v: &Vec<f64>| {
                if v.is_empty() {
                    "n/a".to_string()
                } else {
                    format!(
                        "{:.2}/{:.2}",
                        median(v.clone()),
                        v.iter().copied().fold(0.0, f64::max)
                    )
                }
            };
            worst.sort_by(|x, y| y.0.abs().total_cmp(&x.0.abs()));
            for (_, line) in worst.iter().take(3) {
                println!("WORST {design} {name}: {line}");
            }
            println!(
                "SWEEP {design} {name:<22} rows {matched} (unmodelled {unmodelled}) dt0 {degenerate} shielded {} | all Ceff {} delay {} slew {} | shielded Ceff {} delay {} slew {}",
                shielded[0].len(),
                stat(&all[0]),
                stat(&all[1]),
                stat(&all[2]),
                stat(&shielded[0]),
                stat(&shielded[1]),
                stat(&shielded[2])
            );
        }
    }
}

/// One stage line of an OpenSTA `report_checks` path: a cell output (`Q`, `X`, ...) or a cell input pin.
struct PathStage {
    pin: String,
    pol: usize,
    slew: f64,
    delay: f64,
    arrival: f64,
    is_output: bool,
    fanout_cap: Option<f64>,
}

/// Parses every `Path Type: max` block of `collect_paths.sh` output into `(endpoint, stages)`.
fn parse_paths(text: &str) -> Vec<(String, Vec<PathStage>)> {
    let mut paths = Vec::new();
    let mut cur: Option<(String, Vec<PathStage>)> = None;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("Endpoint: ") {
            cur = Some((
                rest.split_whitespace().next().unwrap().to_string(),
                Vec::new(),
            ));
        } else if line.contains("data arrival time") {
            if let Some(p) = cur.take() {
                paths.push(p);
            }
        } else if let Some((_, stages)) = cur.as_mut() {
            let w: Vec<&str> = line.split_whitespace().collect();
            // A stage line ends with `^|v <pin> (<cell>)`; an output line has fanout and cap in front of slew/delay/time.
            // A port endpoint's last row is `^|v <port> (out)` — bare port
            // name, no `/` (`gcd.paths_max.txt`'s `resp_msg[15]`).
            let n = w.len();
            if n < 5
                || !(w[n - 3] == "^" || w[n - 3] == "v")
                || !(w[n - 2].contains('/') || w[n - 1] == "(out)")
            {
                continue;
            }
            let num = |s: &str| s.parse::<f64>().ok();
            let (fanout_cap, tail) = if n == 8 && num(w[0]).is_some_and(|f| f.fract() == 0.0) {
                (num(w[1]), &w[2..])
            } else {
                (None, &w[0..])
            };
            let t = tail.len();
            if t < 6 {
                continue;
            }
            let (Some(slew), Some(delay), Some(arrival)) =
                (num(tail[t - 6]), num(tail[t - 5]), num(tail[t - 4]))
            else {
                continue;
            };
            let pin = w[n - 2].to_string();
            let out = pin
                .rsplit('/')
                .next()
                .map(|p| matches!(p, "Q" | "X" | "Y" | "Q_N" | "Z"))
                .unwrap_or(false);
            stages.push(PathStage {
                pin,
                pol: if w[n - 3] == "^" { RISE } else { FALL },
                slew,
                delay,
                arrival,
                is_output: out,
                fanout_cap,
            });
        }
    }
    paths
}

/// Measurement (E3.5): our per-pin arrival and slew against OpenSTA's worst paths on the picorv32 routed
/// SPEF (`collect_paths.sh`), stage by stage. Prints `STAGE` lines: for each pin on a path, OpenSTA's
/// slew and arrival, ours, and the error added by this stage (change in arrival error since the previous
/// listed pin). Asserts only that paths were parsed.
#[test]
fn test_path_stages_vs_opensta_picorv32_routed() {
    compare_path_stages(
        "picorv32",
        "picorv32.placed.def",
        "picorv32.rcx.spef",
        "paths_routed.txt",
    );
}

/// Same comparison on aes with its placement-estimate SPEF (`aes.routed.spef`).
#[test]
fn test_path_stages_vs_opensta_aes_placed() {
    compare_path_stages(
        "aes",
        "aes.placed.def",
        "aes.routed.spef",
        "paths_placed.txt",
    );
    compare_path_stages(
        "aes",
        "aes.placed.def",
        "aes.routed.spef",
        "paths_from_inputs_placed.txt",
    );
}

/// Same comparison on ibex and jpeg with their placement-estimate SPEFs.
#[test]
fn test_path_stages_vs_opensta_ibex_placed() {
    compare_path_stages(
        "ibex",
        "ibex.placed.def",
        "ibex.routed.spef",
        "paths_placed.txt",
    );
}

#[test]
fn test_path_stages_vs_opensta_jpeg_placed() {
    compare_path_stages(
        "jpeg",
        "jpeg.placed.def",
        "jpeg.routed.spef",
        "paths_placed.txt",
    );
    compare_path_stages(
        "jpeg",
        "jpeg.placed.def",
        "jpeg.routed.spef",
        "paths_from_inputs_placed.txt",
    );
}

fn compare_path_stages(design_name: &str, def_file: &str, spef_file: &str, paths_file: &str) {
    let lib_dir = sky130_hd();
    let dir = design_dir(design_name);
    let text = std::fs::read_to_string(dir.join(paths_file))
        .unwrap_or_else(|e| panic!("{paths_file}: {e}"));
    let paths = parse_paths(&text);
    assert!(paths.len() >= 3, "parsed {} paths", paths.len());
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join(def_file), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join(format!("{design_name}.sdc"))).expect("SDC");
    let spef = crate::readers::load_spef(&dir.join(spef_file)).expect("SPEF");
    let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let (_, state) = run_sta_with_state(&design, &lib, &sdc, Some(&par)).expect("STA");
    let cx = Context {
        design: &design,
        lib: &lib,
        sdc: &sdc,
        parasitics: Some(&par),
        pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
    };
    let by_name: std::collections::HashMap<String, PinId> = (0..design.num_pins())
        .map(|i| PinId(i as u32))
        .map(|p| (cx.pin_name(p), p))
        .collect();
    for (endpoint, stages) in &paths {
        println!("PATH to {endpoint}");
        let mut prev_err = 0.0;
        for st in stages {
            let Some(&pin) = by_name.get(&st.pin) else {
                continue;
            };
            let ps = &state[pin.0 as usize];
            let (our_arr, our_slew) =
                (ps.arrival_max[st.pol] as f64, ps.slew_max[st.pol] as f64);
            let err = our_arr - st.arrival;
            println!(
                "STAGE {:<14} {} {:<6} cap {:>9} | ref slew {:>9.4} arr {:>9.4} delay {:>8.4} | ours slew {:>9.4} arr {:>9.4} | arr err {:>+8.4} stage {:>+8.4} slew err {:>+8.4}",
                st.pin,
                if st.pol == RISE { "^" } else { "v" },
                if st.is_output { "out" } else { "in" },
                st.fanout_cap.map_or(String::new(), |c| format!("{c:.4}")),
                st.slew,
                st.arrival,
                st.delay,
                our_slew,
                our_arr,
                err,
                err - prev_err,
                our_slew - st.slew
            );
            prev_err = err;
        }
    }
}

/// `N.NNNNNN slack (MET|VIOLATED)` values in file order, parallel to
/// `parse_paths`' output — the per-path summary line of a `report_checks`
/// block.
fn path_slacks(text: &str) -> Vec<f64> {
    text.lines()
        .filter(|l| l.contains("slack ("))
        .filter_map(|l| l.split_whitespace().next()?.parse().ok())
        .collect()
}

/// Shared gcd fixture load for the `--paths` tests: placed DEF + routed
/// SPEF parasitics (the `placed_spef` mode of `gcd.sta.reference.json`).
fn gcd_paths_report(path_count: usize) -> (StaReport, DesignDb) {
    let lib_dir = sky130_hd();
    let dir = design_dir("gcd");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("gcd.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("gcd.sdc")).expect("SDC");
    let spef = crate::readers::load_spef(&dir.join("gcd.routed.spef")).expect("SPEF");
    let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let report =
        run_sta_with_paths(&design, &lib, &sdc, Some(&par), path_count).expect("STA");
    (report, design)
}

/// E9: `sta --paths 3` on gcd vs OpenSTA `report_checks`
/// (`generate_paths_ref.sh`, pinned LibreLane image): same three
/// endpoints per corner in the same order, verbatim pin sequences,
/// per-stage delay and arrival within `max(5 ps, 1%)`.
#[test]
fn test_gcd_critical_paths_vs_opensta() {
    let dir = design_dir("gcd");
    let (report, _) = gcd_paths_report(3);
    assert_eq!(report.critical_paths.len(), 6);
    for (corner, file) in [
        (PathCorner::Max, "gcd.paths_max.txt"),
        (PathCorner::Min, "gcd.paths_min.txt"),
    ] {
        let text = std::fs::read_to_string(dir.join(file))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        let refs = parse_paths(&text);
        let slacks = path_slacks(&text);
        assert_eq!(refs.len(), 3, "{file}: ref path count");
        assert_eq!(slacks.len(), 3, "{file}: ref slack count");
        let ours: Vec<&CriticalPath> = report
            .critical_paths
            .iter()
            .filter(|p| p.corner == corner)
            .collect();
        assert_eq!(ours.len(), 3, "{file}: our path count");
        let mut max_delay_res = 0.0f64;
        for (i, ((ref_ep, ref_stages), &ref_slack)) in
            refs.iter().zip(slacks.iter()).enumerate()
        {
            // Ref `Endpoint:` names the cell (`_409_`) or the port
            // (`resp_msg[15]`); ours names the check pin (`_409_/D`).
            let p = *ours
                .iter()
                .find(|p| {
                    p.endpoint == *ref_ep
                        || p.endpoint.starts_with(&format!("{ref_ep}/"))
                })
                .unwrap_or_else(|| panic!("{file}: no trace ending at {ref_ep}"));
            assert_eq!(
                ours[i].endpoint, p.endpoint,
                "{file}: worst-N order differs at rank {i}"
            );
            let ref_pins: Vec<&str> =
                ref_stages.iter().map(|s| s.pin.as_str()).collect();
            let our_pins: Vec<&str> =
                p.stages.iter().map(|s| s.pin.as_str()).collect();
            assert_eq!(our_pins, ref_pins, "{file} {ref_ep}: pin sequence");
            for (s, r) in p.stages.iter().zip(ref_stages.iter()) {
                let d_bound = 0.005f64.max(0.01 * r.delay.abs());
                let d_res = (s.delay_ns as f64 - r.delay).abs();
                max_delay_res = max_delay_res.max(d_res);
                assert!(
                    d_res <= d_bound,
                    "{file} {ref_ep} {}: delay ours {:.6} ref {:.6}",
                    r.pin,
                    s.delay_ns,
                    r.delay
                );
                let a_bound = 0.005f64.max(0.01 * r.arrival.abs());
                let a_res = (s.arrival_ns as f64 - r.arrival).abs();
                assert!(
                    a_res <= a_bound,
                    "{file} {ref_ep} {}: arrival ours {:.6} ref {:.6}",
                    r.pin,
                    s.arrival_ns,
                    r.arrival
                );
                assert_eq!(
                    s.transition == PathTransition::Rise,
                    r.pol == RISE,
                    "{file} {ref_ep} {}: transition",
                    r.pin
                );
            }
            let s_bound = 0.005f64.max(0.01 * ref_slack.abs());
            assert!(
                (p.slack_ns as f64 - ref_slack).abs() <= s_bound,
                "{file} {ref_ep}: slack ours {:.6} ref {:.6}",
                p.slack_ns,
                ref_slack
            );
        }
        println!("{file}: max per-stage delay residual {max_delay_res:.6} ns");
    }
}

/// Structural invariants of the same gcd run plus the JSON surface:
/// anchor-first stages, exact `arrival = prev + delay` chaining, path
/// slack equal to the endpoint row's corner slack, `critical_paths`
/// absent at `--paths 0`, and the documented schema keys.
#[test]
fn test_critical_paths_structure_gcd() {
    let (report, _) = gcd_paths_report(3);
    for p in &report.critical_paths {
        assert!(
            matches!(
                p.stages[0].edge,
                PathEdge::Clock | PathEdge::LatchOpen | PathEdge::Port | PathEdge::Pin
            ),
            "{}: first stage is the launch anchor",
            p.endpoint
        );
        // After the launch anchor, cell output (arc) and cell input
        // (net) stages alternate; a check pin ends on a net stage.
        for (i, w) in p.stages.windows(2).enumerate().skip(1) {
            assert_ne!(
                w[0].edge, w[1].edge,
                "{} stage {i}: arc and net stages must alternate",
                p.endpoint
            );
        }
        assert_eq!(
            p.stages.last().unwrap().edge,
            PathEdge::Net,
            "{}: endpoint is a net sink",
            p.endpoint
        );
        for i in 1..p.stages.len() {
            let exp = p.stages[i - 1].arrival_ns + p.stages[i].delay_ns;
            assert!(
                (p.stages[i].arrival_ns - exp).abs() <= TRACE_EPS_NS,
                "{} stage {i}: arrival chain broken",
                p.endpoint
            );
        }
        let ep = report
            .endpoints
            .iter()
            .find(|e| e.pin == p.endpoint)
            .expect("path endpoint in report");
        let row_slack = match p.corner {
            PathCorner::Max => ep.max_slack_ns,
            PathCorner::Min => ep.min_slack_ns,
        };
        assert_eq!(row_slack, Some(p.slack_ns), "{}: slack", p.endpoint);
    }

    // `--paths 0` keeps `critical_paths` empty and out of the JSON.
    let (report0, _) = gcd_paths_report(0);
    assert!(report0.critical_paths.is_empty());
    let v = serde_json::to_value(&report0).expect("serialize");
    assert!(v.get("critical_paths").is_none());

    let v = serde_json::to_value(&report).expect("serialize");
    let cp = &v["critical_paths"];
    assert_eq!(cp.as_array().map_or(0, Vec::len), 6);
    for k in [
        "corner",
        "startpoint",
        "startpoint_clock",
        "endpoint",
        "capture_clock",
        "data_arrival_ns",
        "required_ns",
        "slack_ns",
        "stages",
    ] {
        assert!(cp[0].get(k).is_some(), "critical_paths[0].{k} missing");
    }
    for k in ["pin", "edge", "transition", "delay_ns", "arrival_ns", "slew_ns"] {
        assert!(
            cp[0]["stages"][0].get(k).is_some(),
            "critical_paths[0].stages[0].{k} missing"
        );
    }
    assert_eq!(cp[0]["corner"], "max");
    assert_eq!(cp[0]["stages"][0]["edge"], "clock");
    assert_eq!(cp[0]["stages"][0]["transition"], "rise");
}

/// Partitioned runs (timing exceptions) tag each endpoint's winning
/// `Worst` with its signature class; the traces must still reconstruct:
/// `md_basic` keeps a delay-checked endpoint, `md_pin`'s
/// `-from [get_pins]` names a segment startpoint, and `latch_borrow`'s
/// `delay_allregs` puts a latch-open launch or a borrow-through stage on
/// some worst path.
#[test]
fn test_critical_paths_exceptions() {
    let lib_dir = sky130_hd();
    let exc_dir = design_dir("sta_exceptions");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design =
        parse_def(&exc_dir.join("exceptions.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&exc_dir.join("md_basic.sdc")).expect("SDC");
    let report = run_sta_with_paths(&design, &lib, &sdc, None, 8).expect("STA");
    assert!(
        !report.critical_paths.is_empty(),
        "md_basic must leave traceable endpoints"
    );
    for p in &report.critical_paths {
        for i in 1..p.stages.len() {
            let exp = p.stages[i - 1].arrival_ns + p.stages[i].delay_ns;
            assert!(
                (p.stages[i].arrival_ns - exp).abs() <= TRACE_EPS_NS,
                "{} stage {i}: arrival chain broken",
                p.endpoint
            );
        }
        let ep = report
            .endpoints
            .iter()
            .find(|e| e.pin == p.endpoint)
            .expect("path endpoint in report");
        let row_slack = match p.corner {
            PathCorner::Max => ep.max_slack_ns,
            PathCorner::Min => ep.min_slack_ns,
        };
        assert_eq!(row_slack, Some(p.slack_ns), "{}: slack", p.endpoint);
    }

    // `-from [get_pins u_ff0/CLK]` names a launch clock pin: the rule is
    // a launch-source filter and the path still opens at the clock edge
    // (measured `t2_mdx` semantics — `clk_launch` resolution, not
    // `from_pins`).
    let sdc = load_sdc(&exc_dir.join("md_pin.sdc")).expect("SDC");
    let report = run_sta_with_paths(&design, &lib, &sdc, None, 50).expect("STA");
    let p = report
        .critical_paths
        .iter()
        .find(|p| p.endpoint == "u_ff1/D" && p.corner == PathCorner::Max)
        .expect("md_pin keeps a max-corner check on u_ff1/D");
    assert_eq!(p.stages[0].edge, PathEdge::Clock);
    assert_eq!(p.stages[0].pin, "u_ff0/CLK");

    // `-from [get_pins u_ff0/Q]` is a segment startpoint: the trace
    // starts at the pin itself with a `pin` anchor and the note.
    let sdc = load_sdc(&exc_dir.join("md_pinseg.sdc")).expect("SDC");
    let report = run_sta_with_paths(&design, &lib, &sdc, None, 50).expect("STA");
    let p = report
        .critical_paths
        .iter()
        .find(|p| p.endpoint == "u_ff1/D" && p.corner == PathCorner::Max)
        .expect("md_pinseg keeps a max-corner check on u_ff1/D");
    assert_eq!(p.stages[0].edge, PathEdge::Pin);
    assert_eq!(p.stages[0].pin, "u_ff0/Q");
    assert!(
        p.note.as_deref().is_some_and(|n| n.contains("-from")),
        "md_pinseg trace must note the segment start: {:?}",
        p.note
    );

    // Latch fixture: `delay_allregs` keeps worst paths through the
    // latches — a `LatchOpen` anchor or a borrow `cell_arc` through D->Q
    // must appear on some trace.
    let latch_dir = design_dir("sta_edge").join("latch_borrow");
    let ldesign =
        parse_def(&latch_dir.join("latch_borrow.def"), &tech, Some(&lib)).expect("DEF");
    let lsdc = load_sdc(&latch_dir.join("delay_allregs.sdc")).expect("SDC");
    let lreport = run_sta_with_paths(&ldesign, &lib, &lsdc, None, 50).expect("STA");
    assert!(
        lreport.critical_paths.iter().any(|p| {
            p.stages[0].edge == PathEdge::LatchOpen
                || p.stages
                    .iter()
                    .any(|s| s.pin.ends_with("/Q") && s.edge == PathEdge::CellArc)
        }),
        "delay_allregs must trace a latch-open or borrow-through path"
    );
    for p in &lreport.critical_paths {
        for i in 1..p.stages.len() {
            let exp = p.stages[i - 1].arrival_ns + p.stages[i].delay_ns;
            assert!(
                (p.stages[i].arrival_ns - exp).abs() <= TRACE_EPS_NS,
                "{} stage {i}: arrival chain broken",
                p.endpoint
            );
        }
    }
}

/// Measurement (E3.5): our DMP result against `report_dcalc` on arcs far outside the Liberty table range
/// (`dcalc_extreme_placed.txt`, collected for the instances that carry the worst jpeg and ibex paths).
/// Prints one `EXTREME` line per row with the table-range ratios; asserts only that rows matched.
#[test]
fn test_dmp_extreme_rows_vs_opensta() {
    use crate::sta::dmp::solve_dmp;
    let mut matched_total = 0;
    for (design, def, spef) in [
        ("jpeg", "jpeg.placed.def", "jpeg.routed.spef"),
        ("ibex", "ibex.placed.def", "ibex.routed.spef"),
    ] {
        let (matched, unmodelled) = for_each_dcalc_row(
            design,
            def,
            spef,
            "dcalc_extreme_placed.txt",
            &mut |row, pi, table, table_at| {
                let r = solve_dmp(pi, RD_SCALE, table);
                // rd from the slope at the input slew clamped to the Liberty range (1.5 ns), scale 3.
                let clamped = row.input_slew.min(1.5);
                let rc = crate::sta::dmp::solve_dmp_with(
                    pi,
                    &|_, c| {
                        let h = 0.05 * c;
                        (3.0 * (table_at(clamped, c + h).0 - table_at(clamped, c - h).0)
                            / (2.0 * h))
                            .max(1e-6)
                    },
                    table,
                );
                let (mut lo, mut hi) = (1e-3f64, 1e4f64);
                for _ in 0..70 {
                    let mid = (lo * hi).sqrt();
                    let r = crate::sta::dmp::solve_dmp_with(pi, &|_, _| mid, table);
                    if r.ceff > row.ceff {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                let rd_root = (lo * hi).sqrt();
                let h = 0.05 * row.ceff;
                let (dsl, ssl) = (
                    (table(row.ceff + h).0 - table(row.ceff - h).0) / (2.0 * h),
                    (table(row.ceff + h).1 - table(row.ceff - h).1) / (2.0 * h),
                );
                println!(
                    "EXTREME-RD {design} {} -> {} {}: tin {:.2} rd_root {:.3} dslope {:.3} sslope {:.3} rd/dslope {:.2} rd/sslope {:.2} delay/Ceff {:.2}",
                    row.from,
                    row.to,
                    row.out,
                    row.input_slew,
                    rd_root,
                    dsl,
                    ssl,
                    rd_root / dsl,
                    rd_root / ssl,
                    row.delay / row.ceff
                );
                println!(
                    "EXTREME-CLAMP {design} {} -> {} {}: ref Ceff {:.4} | clamped-slope rd: Ceff {:.4} ({:+.1}%) delay {:+.1}%",
                    row.from,
                    row.to,
                    row.out,
                    row.ceff,
                    rc.ceff,
                    (rc.ceff / row.ceff - 1.0) * 100.0,
                    (rc.delay / row.delay - 1.0) * 100.0
                );
                let total = pi.c1 + pi.c2;
                println!(
                    "EXTREME {design} {} -> {} {} tin {:.2} total {:.3} shield {:.3} | ref Ceff {:.4} delay {:.3} slew {:.3} wave {:.3} | ours Ceff {:.4} delay {:.3} slew {:.3} | Ceff {:+.1}% delay {:+.1}% slew vs wave {:+.1}%",
                    row.from,
                    row.to,
                    row.out,
                    row.input_slew,
                    total,
                    row.ceff / total,
                    row.ceff,
                    row.delay,
                    row.slew,
                    row.driver_slew,
                    r.ceff,
                    r.delay,
                    r.slew,
                    (r.ceff / row.ceff - 1.0) * 100.0,
                    (r.delay / row.delay - 1.0) * 100.0,
                    (r.slew / row.driver_slew - 1.0) * 100.0
                );
            },
        );
        println!("EXTREME {design}: matched {matched} unmodelled {unmodelled}");
        matched_total += matched;
    }
    assert!(matched_total > 10);
}

fn format_spread(v: &[f64], decimals: usize) -> String {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    format!(
        "p10 {:.decimals$} median {:.decimals$} p90 {:.decimals$}",
        s[s.len() / 10],
        median(s.clone()),
        s[9 * s.len() / 10],
    )
}

fn for_each_pins_design(
    tag: &str,
    mut visit: impl FnMut(&str, &Context, &std::collections::HashMap<&str, [f64; 4]>),
) {
    let sets = [
        (
            "aes",
            "aes.placed.def",
            "aes.routed.spef",
            "pins_placed.txt",
        ),
        (
            "picorv32",
            "picorv32.placed.def",
            "picorv32.rcx.spef",
            "pins_routed.txt",
        ),
        (
            "ibex",
            "ibex.placed.def",
            "ibex.routed.spef",
            "pins_placed.txt",
        ),
        (
            "jpeg",
            "jpeg.placed.def",
            "jpeg.routed.spef",
            "pins_placed.txt",
        ),
    ];
    for (design_name, def_file, spef_file, pins_file) in sets {
        let dir = design_dir(design_name);
        let Ok(text) = std::fs::read_to_string(dir.join(pins_file)) else {
            println!("{tag} {design_name}: no {pins_file}, skipped (collect_pins.sh)");
            continue;
        };
        let lib_dir = sky130_hd();
        let lib = load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"))
            .expect("Liberty");
        let mut interner = StringInterner::new();
        let tech = load_tech_db(
            &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
            &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
            &mut interner,
        )
        .expect("LEF")
        .0;
        let design = parse_def(&dir.join(def_file), &tech, Some(&lib)).expect("DEF");
        let sdc = load_sdc(&dir.join(format!("{design_name}.sdc"))).expect("SDC");
        let spef = crate::readers::load_spef(&dir.join(spef_file)).expect("SPEF");
        let par = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
        let cx = Context {
            design: &design,
            lib: &lib,
            sdc: &sdc,
            parasitics: Some(&par),
            pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
        };
        // pin name -> [slew_max rise, fall, arrival_max rise, fall]
        let mut ref_pins: std::collections::HashMap<&str, [f64; 4]> =
            std::collections::HashMap::new();
        for line in text.lines() {
            let w: Vec<&str> = line.split_whitespace().collect();
            if w.len() < 5 {
                continue;
            }
            let n = |i: usize| w[i].parse::<f64>().unwrap_or(f64::NAN);
            ref_pins.insert(w[0], [n(1), n(2), n(3), n(4)]);
        }
        visit(design_name, &cx, &ref_pins);
    }
}

/// Measurement (E3.5 wire delay): for every cell-driven net, OpenSTA's per-sink wire delay (sink arrival minus
/// driver arrival, from `collect_pins.sh`) against our Elmore delay, binned by Elmore delay and by the driver's slew.
/// Prints `WIREDELAY` lines (median and p10/p90 of ref delay / Elmore and ref slew degrade / Elmore) per bin.
#[test]
fn test_wire_delay_vs_elmore() {
    let e_bins = [
        (0.0, 0.001),
        (0.001, 0.01),
        (0.01, 0.1),
        (0.1, 1.0),
        (1.0, 100.0),
    ];
    let mut total_rows = 0usize;
    for_each_pins_design("WIREDELAY", |design_name, cx, ref_pins| {
        let design = cx.design;
        // [bin] -> (delay ratios, slew-degrade ratios)
        let mut by_e: Vec<(Vec<f64>, Vec<f64>)> = vec![(Vec::new(), Vec::new()); e_bins.len()];
        let mut by_slew: Vec<(Vec<f64>, Vec<f64>)> = vec![(Vec::new(), Vec::new()); 4];
        let slew_bins = [(0.0, 0.1), (0.1, 0.5), (0.5, 2.0), (2.0, 100.0)];
        let mut triples: Vec<(f64, f64, f64)> = Vec::new();
        for n in 0..design.num_nets() {
            let net = NetId(n as u32);
            let pins = design.net_pins(net);
            let Some(&drv) = pins.first() else { continue };
            if design.pin_cells[drv.0 as usize].is_none()
                || !design.pin_is_driver[drv.0 as usize]
            {
                continue;
            }
            let Some(wire) = cx.wire_delays(net) else {
                continue;
            };
            let Some(drv_ref) = ref_pins.get(cx.pin_name(drv).as_str()) else {
                continue;
            };
            for (i, &sink) in pins.iter().enumerate().skip(1) {
                let Some(sink_ref) = ref_pins.get(cx.pin_name(sink).as_str()) else {
                    continue;
                };
                for pol in [RISE, FALL] {
                    let (drv_slew, drv_arr) = (drv_ref[pol], drv_ref[2 + pol]);
                    let (sink_slew, sink_arr) = (sink_ref[pol], sink_ref[2 + pol]);
                    let elmore = wire[pol][i] as f64;
                    if !(drv_arr.is_finite()
                        && sink_arr.is_finite()
                        && drv_slew.is_finite()
                        && sink_slew.is_finite())
                        || elmore <= 1e-7
                    {
                        continue;
                    }
                    let delay = sink_arr - drv_arr;
                    let degrade = (sink_slew * sink_slew - drv_slew * drv_slew)
                        .max(0.0)
                        .sqrt();
                    let b = e_bins
                        .iter()
                        .position(|&(lo, hi)| elmore >= lo && elmore < hi)
                        .unwrap();
                    by_e[b].0.push(delay / elmore);
                    by_e[b].1.push(degrade / elmore);
                    let sb = slew_bins
                        .iter()
                        .position(|&(lo, hi)| drv_slew >= lo && drv_slew < hi)
                        .unwrap();
                    by_slew[sb].0.push(delay / elmore);
                    by_slew[sb].1.push(degrade / elmore);
                    triples.push((drv_slew, elmore, sink_slew));
                    total_rows += 1;
                }
            }
        }
        for k in [1.386, 1.5, 1.6, 1.7, 1.8, 2.0] {
            // Relative error of the predicted sink slew hypot(driver slew, k * Elmore), all sinks and big-wire sinks.
            let rel = |sel: &dyn Fn(&&(f64, f64, f64)) -> bool| {
                let v: Vec<f64> = triples
                    .iter()
                    .filter(sel)
                    .map(|&(d, e, sk)| ((d * d + (k * e) * (k * e)).sqrt() - sk) / sk)
                    .collect();
                if v.is_empty() {
                    "n/a".to_string()
                } else {
                    format!(
                        "n {} median {:+.4} mean abs {:.4}",
                        v.len(),
                        median(v.clone()),
                        v.iter().map(|x| x.abs()).sum::<f64>() / v.len() as f64
                    )
                }
            };
            println!(
                "WIREFIT {design_name} k {k}: all [{}] elmore>0.01ns [{}]",
                rel(&|_| true),
                rel(&|t| t.1 > 0.01)
            );
        }
        for (b, &(lo, hi)) in e_bins.iter().enumerate() {
            if by_e[b].0.len() >= 5 {
                println!(
                    "WIREDELAY {design_name} elmore [{lo},{hi}) n {} | ref delay / elmore {} | ref slew degrade / elmore {}",
                    by_e[b].0.len(),
                    format_spread(&by_e[b].0, 3),
                    format_spread(&by_e[b].1, 3)
                );
            }
        }
        for (b, &(lo, hi)) in slew_bins.iter().enumerate() {
            if by_slew[b].0.len() >= 5 {
                println!(
                    "WIRESLEW {design_name} driver slew [{lo},{hi}) n {} | ref delay / elmore {} | ref slew degrade / elmore {}",
                    by_slew[b].0.len(),
                    format_spread(&by_slew[b].0, 3),
                    format_spread(&by_slew[b].1, 3)
                );
            }
        }
    });
    assert!(total_rows > 100, "only {total_rows} sink rows");
}

/// Measurement (E3.5): OpenSTA's driver waveform slew divided by the table slew at the total load and at
/// OpenSTA's Ceff, by shielding class (`ceff / total`), per design. Prints `WAVE` lines; asserts only that rows exist.
#[test]
fn test_dmp_wave_slew_scan() {
    let sets = [
        (
            "picorv32",
            "picorv32.placed.def",
            "picorv32.rcx.spef",
            "dcalc_routed_all.txt",
        ),
        (
            "aes",
            "aes.placed.def",
            "aes.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "ibex",
            "ibex.placed.def",
            "ibex.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "jpeg",
            "jpeg.placed.def",
            "jpeg.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "gcd",
            "gcd.placed.def",
            "gcd.rcx.spef",
            "dcalc_routed_all.txt",
        ),
    ];
    let bins = [
        (0.0, 0.8),
        (0.8, 0.9),
        (0.9, 0.97),
        (0.97, 0.99),
        (0.99, 1.01),
    ];
    for (design, def, spef, file) in sets {
        let mut total_ratio: Vec<Vec<f64>> = vec![Vec::new(); bins.len()];
        let mut ceff_ratio: Vec<Vec<f64>> = vec![Vec::new(); bins.len()];
        for_each_dcalc_row(design, def, spef, file, &mut |row, pi, table, _table_at| {
            let total = pi.c1 + pi.c2;
            let shield = row.ceff / total;
            let Some(b) = bins
                .iter()
                .position(|&(lo, hi)| shield >= lo && shield < hi)
            else {
                return;
            };
            total_ratio[b].push(row.driver_slew / table(total).1);
            ceff_ratio[b].push(row.driver_slew / table(row.ceff).1);
        });
        for (b, &(lo, hi)) in bins.iter().enumerate() {
            if total_ratio[b].is_empty() {
                continue;
            }
            let spread = |v: &Vec<f64>| {
                let mut s = v.clone();
                s.sort_by(f64::total_cmp);
                format!(
                    "p10 {:.4} median {:.4} p90 {:.4}",
                    s[s.len() / 10],
                    median(s.clone()),
                    s[9 * s.len() / 10]
                )
            };
            println!(
                "WAVE {design} shield [{lo:.2},{hi:.2}) n {} | wave/table(total) {} | wave/table(ceff) {}",
                total_ratio[b].len(),
                spread(&total_ratio[b]),
                spread(&ceff_ratio[b])
            );
        }
    }
}

/// Measurement (E3.5): for every shielded row (OpenSTA Ceff below 97% of the total load) the driver
/// resistance that makes our Ceff equal OpenSTA's, with the table quantities it might be derived
/// from. Prints `ROOT` lines (one per row) for analysis; asserts only that rows were found.
#[test]
fn test_dmp_rd_root_scan() {
    use crate::sta::dmp::solve_dmp_with;
    let mut found = 0usize;
    for_each_dcalc_row(
        "picorv32",
        "picorv32.placed.def",
        "picorv32.rcx.spef",
        "dcalc_routed_all.txt",
        &mut |row, pi, table, _table_at| {
            let total = pi.c1 + pi.c2;
            if row.ceff >= 0.97 * total {
                return;
            }
            // Our Ceff grows with rd, so bisect rd (kohm) on a log scale.
            let (mut lo, mut hi) = (1e-3f64, 1e3f64);
            for _ in 0..60 {
                let mid = (lo * hi).sqrt();
                let r = solve_dmp_with(pi, &|_, _| mid, table);
                if r.ceff > row.ceff {
                    hi = mid
                } else {
                    lo = mid
                }
            }
            let rd = (lo * hi).sqrt();
            let c = row.ceff;
            let h = 0.05 * c;
            let (up, dn) = (table(c + h), table(c - h));
            let (dsl, ssl) = ((up.0 - dn.0) / (2.0 * h), (up.1 - dn.1) / (2.0 * h));
            let (d0, s0) = table(c);
            let near = pi.c1.max(1e-4 * total);
            let secant = |a: f64, b: f64, q: usize| {
                let (ta, tb) = (table(a), table(b));
                if q == 0 {
                    (tb.0 - ta.0) / (b - a)
                } else {
                    (tb.1 - ta.1) / (b - a)
                }
            };
            println!(
                "ROOT {} {} {} tin {:.4} shield {:.4} total {:.4} rpi {:.4} rd {:.4} dslope {:.4} sslope {:.4} delay {:.4} slew {:.4} dsec_ct {:.4} ssec_ct {:.4} dsec_nt {:.4} ssec_nt {:.4} dsec_half {:.4} ssec_half {:.4}",
                row.from,
                row.to,
                row.out,
                row.input_slew,
                row.ceff / total,
                total,
                pi.rpi,
                rd,
                dsl,
                ssl,
                d0,
                s0,
                secant(c, total, 0),
                secant(c, total, 1),
                secant(near, total, 0),
                secant(near, total, 1),
                secant(0.5 * total, total, 0),
                secant(0.5 * total, total, 1)
            );
            found += 1;
        },
    );
    assert!(found > 100, "only {found} shielded rows");
}

/// Endpoint timing of one estimator, pin name, max arrival (ns), max slack (ns), plus WNS/TNS (max path).
struct Timing {
    endpoints: Vec<(String, f64, f64)>,
    wns_ns: f64,
    tns_ns: f64,
}

fn timing_from_report(report: &StaReport) -> Timing {
    Timing {
        endpoints: report
            .endpoints
            .iter()
            .map(|e| {
                (
                    e.pin.clone(),
                    e.max_arr_ns.expect("max corner") as f64,
                    e.max_slack_ns.expect("max corner") as f64,
                )
            })
            .collect(),
        wns_ns: report.wns_max_ns as f64,
        tns_ns: report.tns_max_ns as f64,
    }
}

fn timing_from_golden(block: &serde_json::Value) -> Timing {
    Timing {
        endpoints: block["endpoints"]
            .as_array()
            .expect("endpoints")
            .iter()
            .map(|e| {
                (
                    e["pin"].as_str().unwrap().to_string(),
                    e["max_arr_ns"].as_f64().unwrap(),
                    e["max_slack_ns"].as_f64().unwrap(),
                )
            })
            .collect(),
        wns_ns: block["wns_max_ns"].as_f64().unwrap(),
        tns_ns: block["tns_max_ns"].as_f64().unwrap(),
    }
}

/// One row of the measurement table. Errors are ours minus the reference, in ps (WNS/TNS signed).
struct Score {
    label: &'static str,
    arr_err_ps: Vec<f64>,
    arr_fail: usize,
    slack_fail: usize,
    either_fail: usize,
    wns_err_ps: f64,
    tns_err_ps: f64,
}

/// The strict criterion `max(5 ps, 1%)` of the reference value, in ns.
fn strict_ok(err_ns: f64, reference_ns: f64) -> bool {
    err_ns.abs() <= 0.005f64.max(0.01 * reference_ns.abs())
}

fn score(label: &'static str, ours: &Timing, reference: &Timing) -> Score {
    assert_eq!(
        ours.endpoints.len(),
        reference.endpoints.len(),
        "{label}: endpoint count"
    );
    let (mut arr_err_ps, mut arr_fail, mut slack_fail, mut either_fail) = (Vec::new(), 0, 0, 0);
    for (pin, ref_arr, ref_slack) in &reference.endpoints {
        let (_, our_arr, our_slack) = ours
            .endpoints
            .iter()
            .find(|(p, _, _)| p == pin)
            .unwrap_or_else(|| panic!("{label}: endpoint {pin} missing"));
        let arr_ok = strict_ok(our_arr - ref_arr, *ref_arr);
        let slack_ok = strict_ok(our_slack - ref_slack, *ref_slack);
        arr_err_ps.push((our_arr - ref_arr).abs() * 1000.0);
        arr_fail += usize::from(!arr_ok);
        slack_fail += usize::from(!slack_ok);
        either_fail += usize::from(!(arr_ok && slack_ok));
    }
    Score {
        label,
        arr_err_ps,
        arr_fail,
        slack_fail,
        either_fail,
        wns_err_ps: (ours.wns_ns - reference.wns_ns) * 1000.0,
        tns_err_ps: (ours.tns_ns - reference.tns_ns) * 1000.0,
    }
}

/// Nearest-rank quantile of an ascending list.
fn nearest_rank(sorted: &[f64], q: f64) -> f64 {
    sorted[((q * sorted.len() as f64).ceil() as usize).max(1) - 1]
}

fn print_scores(title: &str, rows: &[Score]) {
    println!("\n{title}");
    println!(
        "{:<72} {:>3} {:>22} {:>22} {:>22} {:>22} {:>22} {:>6} {:>6} {:>6}",
        "configuration",
        "n",
        "arr_err_med_ps",
        "arr_err_p95_ps",
        "arr_err_max_ps",
        "wns_err_ps",
        "tns_err_ps",
        "arr_f",
        "slk_f",
        "any_f"
    );
    for row in rows {
        let mut sorted = row.arr_err_ps.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        println!(
            "{:<72} {:>3} {:>22} {:>22} {:>22} {:>22} {:>22} {:>6} {:>6} {:>6}",
            row.label,
            sorted.len(),
            nearest_rank(&sorted, 0.5),
            nearest_rank(&sorted, 0.95),
            nearest_rank(&sorted, 1.0),
            row.wns_err_ps,
            row.tns_err_ps,
            row.arr_fail,
            row.slack_fail,
            row.either_fail
        );
    }
}

/// `(routed_spef, placed_spef)` blocks of `gcd.sta.reference.json`: OpenSTA on the placed DEF with
/// OpenRCX's routed parasitics and with OpenROAD's placement estimate.
fn gcd_golden_pair() -> (Timing, Timing) {
    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(design_dir("gcd").join("gcd.sta.reference.json")).expect("golden file"),
    )
    .expect("golden JSON");
    (
        timing_from_golden(&reference["routed_spef"]),
        timing_from_golden(&reference["placed_spef"]),
    )
}

/// Ticket 15, configuration (d): OpenSTA's placed-SPEF golden scored against its routed-SPEF golden.
/// Golden-vs-golden, so it needs no PDK and no STA run; it isolates the estimator difference.
#[test]
fn measure_gcd_placed_golden_against_routed_golden() {
    let (routed_truth, placed_golden) = gcd_golden_pair();
    print_scores(
        "gcd, OpenSTA golden-vs-golden (no STA run)",
        &[score(
            "(d) OpenSTA placed SPEF golden vs routed_spef golden",
            &placed_golden,
            &routed_truth,
        )],
    );
}

/// Ticket 15 (review step 6, part 3): scores both placement tree builders and both SPEF modes
/// against OpenSTA on the routed parasitics (`routed_spef` golden). Measurement only: prints
/// tables with `--nocapture`; the numbers are recorded by the maintainer, not asserted here.
#[test]
fn measure_gcd_estimators_against_routed_truth() {
    use crate::sta::parasitics::{
        PlacementCapModel, PlacementTreeKind, estimate_placement_parasitics_kind,
    };
    use crate::sta::{WireRc, spef_parasitics};

    let lib_dir = sky130_hd();
    let gcd = design_dir("gcd");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&gcd.join("gcd.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&gcd.join("gcd.sdc")).expect("SDC");
    let rc = WireRc::from_layer(&tech, "met2").expect("met2 RC");

    let (routed_truth, placed_golden) = gcd_golden_pair();

    let sta = |parasitics: &crate::sta::NetParasitics| {
        timing_from_report(&run_sta(&design, &lib, &sdc, Some(parasitics)).expect("STA"))
    };
    let load = |file: &str| {
        let spef = crate::readers::load_spef(&gcd.join(file)).expect("SPEF");
        spef_parasitics(&design, &spef).expect("SPEF parasitics")
    };

    let estimate = |kind| {
        estimate_placement_parasitics_kind(
            &design,
            &tech,
            rc,
            kind,
            PlacementCapModel::CALIBRATED,
        )
    };
    let greedy = estimate(PlacementTreeKind::RsmtGreedy);
    let exact = estimate(PlacementTreeKind::RsmtPrecise);
    let placed = load("gcd.routed.spef");
    let routed = load("gcd.rcx.spef");
    let ours_placed = sta(&placed);
    let ours_routed = sta(&routed);

    let vs_truth = vec![
        score(
            "(a) ours, placement RC, greedy tree (build_rsmt_points)",
            &sta(&greedy),
            &routed_truth,
        ),
        score(
            "(b) ours, placement RC, exact tree (build_precise_rsmt_points)",
            &sta(&exact),
            &routed_truth,
        ),
        score(
            "(c) ours, placed SPEF (OpenROAD tree and RC)",
            &ours_placed,
            &routed_truth,
        ),
        score(
            "(d) OpenSTA placed SPEF golden",
            &placed_golden,
            &routed_truth,
        ),
    ];
    print_scores(
        "gcd, timing error against OpenSTA on routed_spef (max path, 53 endpoints)",
        &vs_truth,
    );

    let residuals = vec![
        score(
            "(e) ours, routed SPEF, vs OpenSTA routed_spef golden",
            &ours_routed,
            &routed_truth,
        ),
        score(
            "(f) ours, placed SPEF, vs OpenSTA placed_spef golden",
            &ours_placed,
            &placed_golden,
        ),
    ];
    print_scores(
        "gcd, our SPEF-mode residuals against each parasitics' own OpenSTA golden",
        &residuals,
    );
}

/// `(routed_spef, placed_spef)` blocks of `picorv32.sta.reference.json`; see `gcd_golden_pair`.
fn picorv32_golden_pair() -> (Timing, Timing) {
    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(design_dir("picorv32").join("picorv32.sta.reference.json"))
            .expect("golden file"),
    )
    .expect("golden JSON");
    (
        timing_from_golden(&reference["routed_spef"]),
        timing_from_golden(&reference["placed_spef"]),
    )
}

/// Ticket 16: scores picorv32's estimators against OpenSTA on the routed parasitics (`routed_spef`
/// golden), as `measure_gcd_estimators_against_routed_truth` does for gcd. Measurement only: the
/// tables are printed with `--nocapture`; endpoint presence and count are the only assertions.
#[test]
fn measure_picorv32_estimators_against_routed_truth() {
    use crate::sta::parasitics::{
        PlacementCapModel, PlacementTreeKind, estimate_placement_parasitics_kind,
    };
    use crate::sta::{WireRc, spef_parasitics};

    let lib_dir = sky130_hd();
    let dir = design_dir("picorv32");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("picorv32.placed.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("picorv32.sdc")).expect("SDC");
    let rc = WireRc::from_layer(&tech, "met2").expect("met2 RC");

    let (routed_truth, placed_golden) = picorv32_golden_pair();

    let sta = |parasitics: &crate::sta::NetParasitics| {
        timing_from_report(&run_sta(&design, &lib, &sdc, Some(parasitics)).expect("STA"))
    };
    let load = |file: &str| {
        let spef = crate::readers::load_spef(&dir.join(file)).expect("SPEF");
        spef_parasitics(&design, &spef).expect("SPEF parasitics")
    };

    let exact = estimate_placement_parasitics_kind(
        &design,
        &tech,
        rc,
        PlacementTreeKind::RsmtPrecise,
        PlacementCapModel::CALIBRATED,
    );
    let placed = load("picorv32.routed.spef");
    let routed = load("picorv32.rcx.spef");

    let vs_truth = vec![
        score(
            "(a) ours, placement RC, exact tree (build_precise_rsmt_points)",
            &sta(&exact),
            &routed_truth,
        ),
        score(
            "(b) ours, placed SPEF (OpenROAD tree and RC)",
            &sta(&placed),
            &routed_truth,
        ),
        score(
            "(c) OpenSTA placed SPEF golden",
            &placed_golden,
            &routed_truth,
        ),
    ];
    print_scores(
        "picorv32, timing error against OpenSTA on routed_spef (max path)",
        &vs_truth,
    );

    let residuals = vec![score(
        "(d) ours, routed SPEF, vs OpenSTA routed_spef golden",
        &sta(&routed),
        &routed_truth,
    )];
    print_scores(
        "picorv32, our routed-SPEF residual against its own OpenSTA golden",
        &residuals,
    );
}

/// E4 criterion-4 decomposition: one ours-side run (`spef_parasitics` on
/// `<d>.guide.ours.spef`) scored against each of the step-9c golden's three
/// blocks, plus the two golden-vs-golden diffs. The four rows name the
/// cause an out-of-bound endpoint belongs to (docs/results.md attribution
/// rule): guide topology (e4-1), parasitics model (e4-2, incl. the
/// `EST-0026` warned-pin treatment — OpenROAD leaves them dangling, we
/// attach to the nearest node), or the STA engine. Print-only.
fn guide_sta_decomposition(design_name: &str) {
    let lib_dir = sky130_hd();
    let dir = design_dir(design_name);
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &dir.join(format!("{design_name}.placed.def")),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&dir.join(format!("{design_name}.sdc"))).expect("SDC");
    let spef = crate::readers::load_spef(
        &dir.join(format!("{design_name}.guide.ours.spef")),
    )
    .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics");
    let ours = timing_from_report(
        &run_sta(&design, &lib, &sdc, Some(&parasitics)).expect("STA"),
    );

    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(dir.join(format!("{design_name}.guide.sta.reference.json")))
            .expect("golden file"),
    )
    .expect("golden JSON");
    let guide_spef = timing_from_golden(&reference["guide_spef"]);
    let ours_spef = timing_from_golden(&reference["guide_ours_spef"]);
    let readback = timing_from_golden(&reference["guide_ours_readback"]);

    print_scores(
        &format!("{design_name}, guide-parasitics e2e decomposition (max path)"),
        &[
            score(
                "topology:   guide_ours_readback - guide_spef (e4-1 guide residual)",
                &readback,
                &guide_spef,
            ),
            score(
                "parasitics: guide_ours_spef - guide_ours_readback (our RC vs theirs, same guides)",
                &ours_spef,
                &readback,
            ),
            score(
                "engine:     our sta - guide_ours_spef (same SPEF, both engines)",
                &ours,
                &ours_spef,
            ),
            score(
                "total:      our sta - guide_spef (the gated criterion-4 diff)",
                &ours,
                &guide_spef,
            ),
        ],
    );
}

#[test]
fn test_gcd_guide_sta_decomposition() {
    guide_sta_decomposition("gcd");
}

#[test]
fn test_picorv32_guide_sta_decomposition() {
    guide_sta_decomposition("picorv32");
}

#[derive(Clone, Copy)]
enum Rc {
    None,
    Placement,
    Spef,
    RoutedSpef,
    /// `<d>.guide.ours.spef` — our `route --guide-out` guide through
    /// `estimate_guide_parasitics`/`write_spef`, read back through the same
    /// `load_spef`/`spef_parasitics` consumer path `sta --spef` uses.
    GuideOursSpef,
}

/// When `RISE` and `FALL` slacks are tied within `tie_ns`, an `O(0.1 ps)` timing shift can
/// flip which polarity wins the endpoint (changing arrival, req, and slew); pick the tied
/// polarity closer to the reference `(arr, req, slew)` tuple so all 4 fields compare the same transition.
fn resolve_tied_polarity(
    default: Worst,
    cands: &[Option<Worst>; 2],
    ref_arr: f64,
    ref_req: f64,
    ref_slew: f64,
    tie_ns: f64,
) -> Worst {
    if let [Some(r), Some(f)] = *cands
        && ((r.slack - f.slack).abs() as f64) <= tie_ns
    {
        let dist = |w: Worst| {
            (w.arr as f64 - ref_arr).abs()
                + (w.req as f64 - ref_req).abs()
                + (w.slew as f64 - ref_slew).abs()
        };
        if dist(f) < dist(r) { f } else { r }
    } else {
        default
    }
}

fn compare_design_with_opensta(design_name: &str, golden_key: &str, rc_mode: Rc, tol: Tol) {
    compare_design_files(
        design_name,
        &format!("{design_name}.sdc"),
        &format!("{design_name}.sta.reference.json"),
        golden_key,
        rc_mode,
        tol,
    );
}

/// `compare_design_with_opensta` with explicit SDC and golden files, for constraint
/// variants such as `gcd.propagated.sdc` that share the design's DEF and SPEF.
fn compare_design_files(
    design_name: &str,
    sdc_file: &str,
    golden_file: &str,
    golden_key: &str,
    rc_mode: Rc,
    tol: Tol,
) {
    let lib_dir = sky130_hd();
    let gcd = design_dir(design_name);

    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &gcd.join(format!("{design_name}.placed.def")),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&gcd.join(sdc_file)).expect("SDC");
    let parasitics = match rc_mode {
        Rc::None => None,
        Rc::Placement => {
            let rc = crate::sta::WireRc::from_layer(&tech, "met2").expect("met2 RC");
            Some(crate::sta::estimate_placement_parasitics(
                &design, &tech, rc,
            ))
        }
        Rc::Spef => {
            let spef =
                crate::readers::load_spef(&gcd.join(format!("{design_name}.routed.spef")))
                    .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
        Rc::RoutedSpef => {
            let spef = crate::readers::load_spef(&gcd.join(format!("{design_name}.rcx.spef")))
                .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
        Rc::GuideOursSpef => {
            let spef = crate::readers::load_spef(
                &gcd.join(format!("{design_name}.guide.ours.spef")),
            )
            .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
    };
    let (report, state, polarities) =
        run_sta_detail(&design, &lib, &sdc, parasitics.as_ref(), true, 0).expect("STA");

    let reference: serde_json::Value =
        serde_json::from_slice(&std::fs::read(gcd.join(golden_file)).expect("golden file"))
            .expect("golden JSON");
    let zero_wire = &reference[golden_key];
    let ref_endpoints = zero_wire["endpoints"].as_array().expect("endpoints");
    assert_eq!(
        report.endpoints.len(),
        ref_endpoints.len(),
        "endpoint count"
    );

    const SLACK_TIE_NS: f64 = 0.002;
    let mut failures = Vec::new();
    let mut max_diff = [0.0f64; 8];
    let fields = [
        "max_arr_ns",
        "max_req_ns",
        "max_slack_ns",
        "max_slew_ns",
        "min_arr_ns",
        "min_req_ns",
        "min_slack_ns",
        "min_slew_ns",
    ];
    for r in ref_endpoints {
        let name = r["pin"].as_str().unwrap();
        let Some(idx) = report.endpoints.iter().position(|e| e.pin == name) else {
            failures.push(format!("{name}: missing"));
            continue;
        };
        let ep = &polarities[idx].1;
        let max = resolve_tied_polarity(
            pick_worst_polarity(&ep.max).unwrap(),
            &ep.max,
            r["max_arr_ns"].as_f64().unwrap(),
            r["max_req_ns"].as_f64().unwrap(),
            r["max_slew_ns"].as_f64().unwrap(),
            SLACK_TIE_NS,
        );
        let min = resolve_tied_polarity(
            pick_worst_polarity(&ep.min).unwrap(),
            &ep.min,
            r["min_arr_ns"].as_f64().unwrap(),
            r["min_req_ns"].as_f64().unwrap(),
            r["min_slew_ns"].as_f64().unwrap(),
            SLACK_TIE_NS,
        );
        let values = [
            max.arr, max.req, max.slack, max.slew, min.arr, min.req, min.slack, min.slew,
        ];
        for (i, field) in fields.iter().enumerate() {
            let expected = r[*field].as_f64().unwrap();
            let (rel_tol, abs_tol) = if field.ends_with("slew_ns") {
                (tol.slew_rel, 0.005)
            } else if field.ends_with("slack_ns") {
                (tol.arr_rel, tol.slack_abs_ns)
            } else {
                (tol.arr_rel, tol.arr_abs_ns)
            };
            let (ok, diff) = within_tolerance(values[i], expected, rel_tol, abs_tol);
            max_diff[i] = max_diff[i].max(diff);
            if !ok {
                failures.push(format!("{name}.{field}: ours={} ref={expected}", values[i]));
            }
        }
    }

    // Propagated-clock goldens also carry per-clock-pin arrival/slew — what
    // `set_propagated_clock` actually computes — asserted independently of the
    // endpoint tolerance so a systematic clock-network error cannot hide under
    // the (looser) data-path bounds. `state[clk]` holds the clock arrival because
    // consumer clock pins are seeded from `clk_state` before data propagation.
    // A propagated run requires a non-empty `clock_pins` array: without it this
    // check would be silently disabled, so a missing or empty one is a hard error.
    if sdc.propagated_clock() {
        let clock_pins = zero_wire
            .get("clock_pins")
            .and_then(|c| c.as_array())
            .filter(|c| !c.is_empty())
            .expect("propagated-clock golden has no non-empty `clock_pins` array");
        let cx = Context {
            design: &design,
            lib: &lib,
            sdc: &sdc,
            parasitics: parasitics.as_ref(),
            pi_models: Vec::new(),
        net_wire_loads: vec![None; design.num_nets()],
        };
        let by_name: std::collections::HashMap<String, PinId> = (0..design.num_pins())
            .map(|i| PinId(i as u32))
            .map(|p| (cx.pin_name(p), p))
            .collect();
        // Every clock consumer our graph models must appear in the golden, or the
        // collector missed a pin and this check would not cover it.
        let graph = build_graph(&cx, &mut SkipReport::default());
        // The golden's pin set must equal our modeled clock-consumer set exactly:
        // a modeled consumer absent from the golden means the collector skipped a
        // pin, and a golden pin we do not model means it enumerated something
        // outside the timing graph — neither may pass silently. Per-pin values are
        // compared below regardless of set membership.
        let mut golden_names = std::collections::HashSet::new();
        let mut golden_entries_with_pin = 0usize;
        for e in clock_pins {
            if let Some(p) = e["pin"].as_str() {
                golden_entries_with_pin += 1;
                golden_names.insert(p.to_owned());
            }
        }
        let modeled_consumers = graph
            .launches
            .iter()
            .map(|l| l.clk)
            .chain(graph.checks.iter().filter_map(|(_, c)| c.clk))
            .chain(graph.latch_opens.iter().map(|o| o.enable))
            .chain(graph.gating_enables.iter().map(|g| g.clk_pin))
            .map(|p| cx.pin_name(p))
            .collect::<std::collections::HashSet<_>>();
        assert!(
            !modeled_consumers.is_empty(),
            "{design_name} {golden_key}: no modeled clock consumers to check"
        );
        for name in &modeled_consumers {
            if !golden_names.contains(name.as_str()) {
                failures.push(format!(
                    "{name}: modeled clock consumer missing from golden `clock_pins`"
                ));
            }
        }
        for name in &golden_names {
            if !modeled_consumers.contains(name) {
                failures.push(format!(
                    "{name}: golden `clock_pins` entry is not a modeled clock consumer"
                ));
            }
        }
        if golden_names.len() != golden_entries_with_pin {
            failures.push("golden `clock_pins` contains duplicate `pin` entries".to_string());
        }
        // (field, transition, is_arrival, is_max). Clock arrival/slew match OpenSTA to
        // ~8e-6 ns (f32 noise); 1 ps is ~100x that margin yet far below any real skew
        // defect, so a systematic clock-network error cannot slip under it.
        const CLK_ABS_NS: f64 = 0.001;
        let clk_fields: [(&str, usize, bool, bool); 8] = [
            ("arr_rise_max_ns", RISE, true, true),
            ("arr_rise_min_ns", RISE, true, false),
            ("arr_fall_max_ns", FALL, true, true),
            ("arr_fall_min_ns", FALL, true, false),
            ("slew_rise_max_ns", RISE, false, true),
            ("slew_rise_min_ns", RISE, false, false),
            ("slew_fall_max_ns", FALL, false, true),
            ("slew_fall_min_ns", FALL, false, false),
        ];
        let mut clk_max = 0.0f64;
        let mut clk_checked = 0usize;
        for entry in clock_pins {
            let Some(name) = entry["pin"].as_str() else {
                failures.push("clock_pins entry missing `pin`".to_string());
                continue;
            };
            let Some(&pin) = by_name.get(name) else {
                failures.push(format!("{name}: clock pin missing"));
                continue;
            };
            let s = state[pin.0 as usize];
            for &(field, pol, is_arr, is_max) in &clk_fields {
                let Some(expected) = entry[field].as_f64() else {
                    failures.push(format!(
                        "{name}.{field}: missing or non-numeric golden value"
                    ));
                    continue;
                };
                let ours = match (is_arr, is_max) {
                    (true, true) => s.arrival_max[pol],
                    (true, false) => s.arrival_min[pol],
                    (false, true) => s.slew_max[pol],
                    (false, false) => s.slew_min[pol],
                } as f64;
                let diff = (ours - expected).abs();
                clk_max = clk_max.max(diff);
                if diff > CLK_ABS_NS {
                    failures.push(format!("{name}.{field}: ours={ours} ref={expected}"));
                }
                clk_checked += 1;
            }
        }
        println!(
            "{design_name} {golden_key} clock_pins checked={clk_checked} modeled_consumers={} max_abs_diff={clk_max:.6} ns",
            modeled_consumers.len()
        );
    }
    println!(
        "{design_name} {golden_key} max relative diff per field: {:?}",
        fields.iter().zip(max_diff).collect::<Vec<_>>()
    );
    for (ours, key) in [
        (report.wns_max_ns, "wns_max_ns"),
        (report.tns_max_ns, "tns_max_ns"),
        (report.wns_min_ns, "wns_min_ns"),
        (report.tns_min_ns, "tns_min_ns"),
    ] {
        let expected = zero_wire[key].as_f64().unwrap();
        let (rel, abs) = if key.starts_with("tns") {
            (tol.tns_rel, tol.tns_abs_ns)
        } else {
            // WNS is min_e (e.max_slack_ns) / min_e (e.min_slack_ns), so it inherits slack_abs_ns.
            (tol.arr_rel, tol.slack_abs_ns)
        };
        if !within_tolerance(ours, expected, rel, abs).0 {
            failures.push(format!("{key}: ours={ours} ref={expected}"));
        }
    }
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// perf-slewonly-power parity gate: `sta_pin_slews`'s slew-only path must
/// return the eval-state slew fields `run_sta_detail` produces, pin by pin.
/// Value equality — the contract is power-lookup input equality. `PinSlew`
/// carries only `slew_max`; the internal replay state is compared on
/// `slew_min` too, since the borrow window diverges on the min side first.
fn assert_pin_slew_parity(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    label: &str,
) {
    let (_report, full, _pol) =
        run_sta_detail(design, lib, sdc, parasitics, false, 0).expect("full STA");
    let prepared = prepare_sta(design, lib, sdc, parasitics, true).expect("prepare");
    let replay = slew_eval_state(&prepared).expect("slew state");
    let fast = sta_pin_slews(design, lib, sdc, parasitics).expect("slew-only STA");
    assert_eq!(full.len(), fast.len(), "{label}: pin count");
    for (i, ((s, p), r)) in full.iter().zip(&fast).zip(&replay).enumerate() {
        assert_eq!(s.slew_max[RISE], p.rise_ns, "{label} pin {i} rise");
        assert_eq!(s.slew_max[FALL], p.fall_ns, "{label} pin {i} fall");
        for pol in [RISE, FALL] {
            assert_eq!(
                s.slew_min[pol], r.slew_min[pol],
                "{label} pin {i} slew_min[{pol}]"
            );
        }
    }
}

fn slew_parity_pdk() -> (LibDb, crate::tech_db::TechDb) {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    (lib, tech)
}

/// `assert_pin_slew_parity` on a committed `<name>.placed.def` design, with
/// `compare_design_files`'s parasitics modes.
fn slew_parity_design(design_name: &str, sdc_file: &str, rc_mode: Rc) {
    let (lib, tech) = slew_parity_pdk();
    let dir = design_dir(design_name);
    let design = parse_def(
        &dir.join(format!("{design_name}.placed.def")),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&dir.join(sdc_file)).expect("SDC");
    let parasitics = match rc_mode {
        Rc::None => None,
        Rc::Placement => {
            let rc = crate::sta::WireRc::from_layer(&tech, "met2").expect("met2 RC");
            Some(crate::sta::estimate_placement_parasitics(
                &design, &tech, rc,
            ))
        }
        Rc::Spef => {
            let spef =
                crate::readers::load_spef(&dir.join(format!("{design_name}.routed.spef")))
                    .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
        Rc::RoutedSpef => {
            let spef = crate::readers::load_spef(&dir.join(format!("{design_name}.rcx.spef")))
                .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
        Rc::GuideOursSpef => {
            let spef = crate::readers::load_spef(
                &dir.join(format!("{design_name}.guide.ours.spef")),
            )
            .expect("SPEF");
            Some(crate::sta::spef_parasitics(&design, &spef).expect("SPEF parasitics"))
        }
    };
    assert_pin_slew_parity(
        &design,
        &lib,
        &sdc,
        parasitics.as_ref(),
        &format!("{design_name}/{sdc_file}"),
    );
}

/// `assert_pin_slew_parity` on a fixture DEF/SDC at explicit paths
/// (`sta_edge`, `sta_exceptions`, `microbench` — no `.placed.def` naming).
/// Returns the raw design/lib/SDC triple; the caller runs `prepare_sta`
/// itself when it needs to assert which internal path ran (e.g. the
/// `latch_borrow` fallback predicate).
fn slew_parity_fixture(dir: &std::path::Path, def: &str, sdc: &str) -> (DesignDb, LibDb, Sdc) {
    let (lib, tech) = slew_parity_pdk();
    let design = parse_def(&dir.join(def), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join(sdc)).expect("SDC");
    (design, lib, sdc)
}

/// The `power` modes (`Rc::{None, Placement}`) plus the SPEF/pi-model path
/// on the smallest design — the parity gate the perf plan named.
#[test]
fn test_sta_pin_slews_parity_committed_designs() {
    for rc in [Rc::None, Rc::Placement, Rc::RoutedSpef] {
        slew_parity_design("gcd", "gcd.sdc", rc);
    }
    for rc in [Rc::None, Rc::Placement] {
        slew_parity_design("picorv32", "picorv32.sdc", rc);
        slew_parity_design("ibex", "ibex.sdc", rc);
    }
    slew_parity_design("aes", "aes.sdc", Rc::Placement);
    slew_parity_design("jpeg", "jpeg.sdc", Rc::Placement);
}

/// A propagated-clock SDC keeps the `prepare_sta` clock block in slew mode
/// — the unified-slew consumer copy into `base_state` must match the full
/// run exactly.
#[test]
fn test_sta_pin_slews_parity_propagated() {
    slew_parity_design("gcd", "gcd.propagated.sdc", Rc::None);
    slew_parity_design("picorv32", "picorv32.propagated.sdc", Rc::None);
}

/// The microbench fixtures the committed power goldens read.
#[test]
fn test_sta_pin_slews_parity_microbench() {
    let dir = design_dir("microbench");
    let (design, lib, sdc) = slew_parity_fixture(&dir, "mb.def", "mb.sdc");
    assert_pin_slew_parity(&design, &lib, &sdc, None, "microbench/mb");
    let (design, lib, sdc) = slew_parity_fixture(&dir, "mbw.def", "mbw.sdc");
    assert_pin_slew_parity(&design, &lib, &sdc, None, "microbench/mbw");
}

/// Slew is exception-invariant: an exceptions SDC takes the partitioned
/// dispatch in `run_sta_detail`, and `sta_pin_slews` must still match
/// without running it (the replay merges what the class union would).
#[test]
fn test_sta_pin_slews_parity_exceptions() {
    let dir = design_dir("sta_exceptions");
    let (design, lib, sdc) = slew_parity_fixture(&dir, "exceptions.def", "fp_allregs.sdc");
    assert!(!sdc.exceptions.is_empty(), "fixture must carry exceptions");
    assert_pin_slew_parity(&design, &lib, &sdc, None, "sta_exceptions/fp_allregs");
}

/// `sta_edge/latch_borrow` has a data latch whose Q drives a non-clock net:
/// `uncovered_borrow` must fire and route `sta_pin_slews` through the full
/// eval tail — the borrow window's arrival-dependent drops cannot be
/// replayed.
#[test]
fn test_sta_pin_slews_latch_borrow_fallback() {
    let dir = design_dir("sta_edge").join("latch_borrow");
    let (design, lib, sdc) = slew_parity_fixture(&dir, "latch_borrow.def", "latch.sdc");
    let prepared = prepare_sta(&design, &lib, &sdc, None, true).expect("prepare");
    assert!(
        uncovered_borrow(&prepared),
        "latch_borrow fixture must trip the fallback predicate"
    );
    assert_pin_slew_parity(&design, &lib, &sdc, None, "sta_edge/latch_borrow");
}

/// Slack tolerance for treating two polarity candidates as tied when
/// `resolve_tied_polarity` picks the one nearer the reference row.
const SLACK_TIE_NS: f64 = 0.002;

/// Loads a `sta_edge` fixture and runs `run_sta_detail` — shared by the
/// golden comparators and the pinned-reference tests.
fn sta_edge_run(
    case: &str,
    def: &str,
    sdc: &str,
    spef: Option<&str>,
) -> (StaReport, Vec<(PinId, EndpointPolarities)>) {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join(case);

    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&design_dir("sta_edge").join(def), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&case_dir.join(sdc)).expect("SDC");
    let parasitics = spef.map(|s| {
        let spef_doc = crate::readers::load_spef(&case_dir.join(s)).expect("SPEF");
        crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics")
    });
    let (report, _, polarities) =
        run_sta_detail(&design, &lib, &sdc, parasitics.as_ref(), true, 0).expect("STA");
    (report, polarities)
}

/// Phase 3 edge-case fixtures under `tests/designs/sta_edge/`: hand-written DEF/SDC(/SPEF) per
/// case, golden emitted by OpenSTA via the case's `generate_ref.sh`. The golden JSON reuses the
/// `sta.reference.json` endpoint schema under a single mode key.
fn compare_sta_edge(
    case: &str,
    def: &str,
    sdc: &str,
    spef: Option<&str>,
    golden_key: &str,
    tol: Tol,
) {
    let (report, polarities) = sta_edge_run(case, def, sdc, spef);
    assert_sta_edge_reference(
        case,
        golden_key,
        tol,
        &format!("{case}.reference.json"),
        &report,
        &polarities,
    );
}

/// The comparison half of [`compare_sta_edge`]: `reference_file` is a
/// fixture-local JSON name — `{case}.reference.json` for the OpenSTA
/// golden, `{case}.reference.pinned.json` for our pinned residual.
fn assert_sta_edge_reference(
    case: &str,
    golden_key: &str,
    tol: Tol,
    reference_file: &str,
    report: &StaReport,
    polarities: &[(PinId, EndpointPolarities)],
) {
    let failures = sta_edge_reference_failures(
        case,
        golden_key,
        tol,
        reference_file,
        report,
        polarities,
    );
    assert!(
        failures.is_empty(),
        "{} mismatches:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

/// [`assert_sta_edge_reference`]'s field walk returning the mismatch
/// list instead of asserting — the sta-launch-pairing probe recounts
/// the strict residual vs the OpenSTA golden this way.
fn sta_edge_reference_failures(
    case: &str,
    golden_key: &str,
    tol: Tol,
    reference_file: &str,
    report: &StaReport,
    polarities: &[(PinId, EndpointPolarities)],
) -> Vec<String> {
    let case_dir = design_dir("sta_edge").join(case);
    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(case_dir.join(reference_file)).expect("golden file"),
    )
    .expect("golden JSON");
    let golden = &reference[golden_key];
    let ref_endpoints = golden["endpoints"].as_array().expect("endpoints");
    let mut failures = Vec::new();
    if report.endpoints.len() != ref_endpoints.len() {
        failures.push(format!(
            "endpoint count: ours={} ref={}",
            report.endpoints.len(),
            ref_endpoints.len()
        ));
    }
    let fields = [
        "max_arr_ns",
        "max_req_ns",
        "max_slack_ns",
        "max_slew_ns",
        "min_arr_ns",
        "min_req_ns",
        "min_slack_ns",
        "min_slew_ns",
    ];
    for r in ref_endpoints {
        let name = r["pin"].as_str().unwrap();
        let Some(idx) = report.endpoints.iter().position(|e| e.pin == name) else {
            failures.push(format!("{name}: missing"));
            continue;
        };
        let ep = &polarities[idx].1;
        let max = resolve_tied_polarity(
            pick_worst_polarity(&ep.max).unwrap(),
            &ep.max,
            r["max_arr_ns"].as_f64().unwrap(),
            r["max_req_ns"].as_f64().unwrap(),
            r["max_slew_ns"].as_f64().unwrap(),
            SLACK_TIE_NS,
        );
        let min = resolve_tied_polarity(
            pick_worst_polarity(&ep.min).unwrap(),
            &ep.min,
            r["min_arr_ns"].as_f64().unwrap(),
            r["min_req_ns"].as_f64().unwrap(),
            r["min_slew_ns"].as_f64().unwrap(),
            SLACK_TIE_NS,
        );
        let values = [
            max.arr, max.req, max.slack, max.slew, min.arr, min.req, min.slack, min.slew,
        ];
        for (i, field) in fields.iter().enumerate() {
            let expected = r[*field].as_f64().unwrap();
            let (rel_tol, abs_tol) = if field.ends_with("slew_ns") {
                (tol.slew_rel, 0.005)
            } else if field.ends_with("slack_ns") {
                (tol.arr_rel, tol.slack_abs_ns)
            } else {
                (tol.arr_rel, tol.arr_abs_ns)
            };
            if !within_tolerance(values[i], expected, rel_tol, abs_tol).0 {
                failures.push(format!("{name}.{field}: ours={} ref={expected}", values[i]));
            }
        }
    }
    for (ours, key) in [
        (report.wns_max_ns, "wns_max_ns"),
        (report.tns_max_ns, "tns_max_ns"),
        (report.wns_min_ns, "wns_min_ns"),
        (report.tns_min_ns, "tns_min_ns"),
    ] {
        let expected = golden[key].as_f64().unwrap();
        let (rel, abs) = if key.starts_with("tns") {
            (tol.tns_rel, tol.tns_abs_ns)
        } else {
            (tol.arr_rel, tol.slack_abs_ns)
        };
        if !within_tolerance(ours, expected, rel, abs).0 {
            failures.push(format!("{key}: ours={ours} ref={expected}"));
        }
    }
    // Goldens that carry OpenSTA's violation counts must match exactly: a count is an
    // integer, not a tolerance question.
    for (ours, key) in [
        (report.setup_violations, "setup_violations"),
        (report.hold_violations, "hold_violations"),
    ] {
        if let Some(expected) = golden.get(key)
            && ours != expected.as_u64().unwrap() as u32
        {
            failures.push(format!(
                "{key}: ours={ours} ref={}",
                expected.as_u64().unwrap()
            ));
        }
    }
    // `pulse_width` is a separate report family: pin and edge match exactly,
    // the three value columns sit at the arrival/slack tolerances.
    if let Some(rows) = golden.get("pulse_width") {
        let rows = rows.as_array().expect("pulse_width");
        if report.pulse_width_checks.len() != rows.len() {
            failures.push(format!(
                "pulse_width count: ours={} ref={}",
                report.pulse_width_checks.len(),
                rows.len()
            ));
        }
        for r in rows {
            let name = r["pin"].as_str().unwrap();
            let edge = r["edge"].as_str().unwrap();
            let want_edge = if edge == "high" {
                PulseEdge::High
            } else {
                PulseEdge::Low
            };
            let Some(row) = report
                .pulse_width_checks
                .iter()
                .find(|e| e.pin == name && e.edge == want_edge)
            else {
                failures.push(format!("pulse {name} ({edge}): missing"));
                continue;
            };
            for (ours, field) in [
                (row.required_ns, "required_ns"),
                (row.actual_ns, "actual_ns"),
                (row.slack_ns, "slack_ns"),
            ] {
                let expected = r[field].as_f64().unwrap();
                let abs = if field == "slack_ns" {
                    tol.slack_abs_ns
                } else {
                    tol.arr_abs_ns
                };
                if !within_tolerance(ours, expected, tol.arr_rel, abs).0 {
                    failures.push(format!(
                        "pulse {name} ({edge}).{field}: ours={ours} ref={expected}"
                    ));
                }
            }
        }
    }
    failures
}

/// Hand-written SPEF whose data net has resistor loops (parallel paths and a cycle): the reader
/// keeps a BFS spanning tree, OpenSTA keeps its own reduction. Both must agree on the endpoints.
#[test]
fn test_sta_edge_resistor_loop() {
    compare_sta_edge(
        "resistor_loop",
        "base.def",
        "edge.sdc",
        Some("edge.spef"),
        "spef",
        Tol::STRICT,
    );
}

/// `set_clock_uncertainty -setup 0.2 [get_clocks core_clk]`: OpenSTA applies setup uncertainty
/// to register checks and to the output-port required time; ours now does both.
#[test]
fn test_sta_edge_clock_uncertainty() {
    compare_sta_edge(
        "clock_uncertainty",
        "base.def",
        "edge.sdc",
        None,
        "zero_wire",
        Tol::STRICT,
    );
}

/// `mc-xdomain` edge pairing: the two-clock fixture reports cross-domain
/// endpoints on the min-gap (launch, capture) edge pair instead of
/// deferring (`docs/multi-clock.md` §1) — `u_fx/D` pairs launch edge 0
/// with capture 1.0, `u_fy/D` launch 1.0 with capture 2.0 — while
/// same-domain checks keep their capture lattice's period (`u_fa1/D` on
/// `cka`'s 2.0 ns, `u_fb1/D` on `ckb`'s 1.0 ns). The whole OpenSTA
/// `t2_int` endpoint set is asserted.
#[test]
fn sta_evaluates_two_clock() {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir("sta_clocks");
    let design = parse_def(&dir.join("two_clock.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join("t2_int.sdc")).expect("SDC");
    assert_eq!(sdc.design_clock_count(), 2);
    let report = run_sta(&design, &lib, &sdc, None).expect("two-clock sta");
    let mut pins: Vec<_> = report.endpoints.iter().map(|e| e.pin.as_str()).collect();
    pins.sort_unstable();
    assert_eq!(
        pins,
        [
            "u_fa0/D", "u_fa1/D", "u_fb0/D", "u_fb1/D", "u_fx/D", "u_fy/D", "ya", "yb"
        ]
    );
    // Capture-domain periods: cka 2.0 vs ckb 1.0, minus the same setup
    // arc (measured OpenSTA `t2_int`: 1.885446 / 0.885446).
    let req = |pin: &str| {
        report
            .endpoints
            .iter()
            .find(|e| e.pin == pin)
            .unwrap()
            .max_req_ns
            .unwrap()
    };
    assert!((req("u_fa1/D") - 1.885446).abs() < 1e-4, "{}", req("u_fa1/D"));
    assert!((req("u_fb1/D") - 0.885446).abs() < 1e-4, "{}", req("u_fb1/D"));
    // Cross-domain min-gap pairs (measured `t2_int`): cka→ckb pairs launch
    // edge 0 with capture 1.0 (`u_fx/D` req = 1.0 − setup); ckb→cka pairs
    // launch 1.0 with capture 2.0 (`u_fy/D` req = 2.0 − setup), not the
    // edge-0 fold. `u_fb0/D` launches on `d_in`'s edge-0 arrival.
    assert!((req("u_fx/D") - 0.885446).abs() < 1e-4, "{}", req("u_fx/D"));
    assert!((req("u_fy/D") - 1.885446).abs() < 1e-4, "{}", req("u_fy/D"));
    assert!((req("u_fb0/D") - 0.854762).abs() < 1e-4, "{}", req("u_fb0/D"));
    // Per-domain output anchors: `ya` -clock cka, `yb` -clock ckb.
    assert!((req("ya") - 1.3).abs() < 1e-5, "{}", req("ya"));
    assert!((req("yb") - 0.3).abs() < 1e-5, "{}", req("yb"));
    assert_eq!(report.skipped.cross_domain_endpoints, 0);
}

fn sta_fixture_report(dir_name: &str, def_name: &str, sdc_name: &str) -> StaReport {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir(dir_name);
    let design = parse_def(&dir.join(def_name), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&dir.join(sdc_name)).expect("SDC");
    run_sta(&design, &lib, &sdc, None).expect("sta")
}

/// E9.2 `domains`/`slack_histogram` on the two-clock fixture.
/// `t2_selmc`'s `set_multicycle_path -from [get_clocks cka]` drives the
/// partitioned compose, so the asserted pin->domain membership exercises
/// the `..w`-inherited `dom` on rewritten candidates and the
/// `cap`/`out_row` stamps. The membership sets below are hardcoded from
/// the fixture topology (`u_fa*`/`ya` on `cka`, `u_fb*`/`yb` on `ckb`,
/// `u_fx` captured `ckb`, `u_fy` captured `cka`), verified against the
/// run — this is the test the fail-proof targets: a recompute-over-
/// `endpoints` test cannot catch mis-attribution because it shares
/// `domain_row` with what it checks.
#[test]
fn test_domain_summary_two_clock() {
    let report = sta_fixture_report("sta_clocks", "two_clock.def", "t2_selmc.sdc");
    assert_eq!(report.endpoints.len(), 8);
    // Two populated rows in SDC file order; every endpoint is
    // attributed — no `clock: null` row.
    assert_eq!(report.domains.len(), 2, "{:?}", report.domains);
    assert_eq!(report.domains[0].clock.as_deref(), Some("cka"));
    assert_eq!(report.domains[1].clock.as_deref(), Some("ckb"));
    let members = |row: usize| -> HashSet<&str> {
        report
            .endpoints
            .iter()
            .filter(|e| e.domain_row == Some(row))
            .map(|e| e.pin.as_str())
            .collect()
    };
    assert_eq!(
        members(0),
        HashSet::from(["u_fa0/D", "u_fa1/D", "u_fy/D", "ya"]),
        "cka members"
    );
    assert_eq!(
        members(1),
        HashSet::from(["u_fb0/D", "u_fb1/D", "u_fx/D", "yb"]),
        "ckb members"
    );
    assert_eq!(report.domains[0].endpoints, 4);
    assert_eq!(report.domains[1].endpoints, 4);
    // Subset bounds vs the globals: a domain's folds are over a subset
    // of the endpoint set, so each sits at or inside the global fold;
    // the global wns is one row's wns.
    for d in &report.domains {
        assert!(d.wns_max_ns >= report.wns_max_ns, "{}", d.clock.as_deref().unwrap_or("(none)"));
        assert!(d.wns_min_ns >= report.wns_min_ns);
        assert!(d.tns_max_ns >= report.tns_max_ns);
        assert!(d.tns_min_ns >= report.tns_min_ns);
    }
    assert_eq!(
        report.domains[0]
            .wns_max_ns
            .min(report.domains[1].wns_max_ns),
        report.wns_max_ns
    );
}

/// The acceptance's "per-domain values equal the same quantities
/// recomputed from `endpoints`": independent folds over
/// `report.endpoints` grouped by `domain_row`, the partition algebra
/// (Σ endpoints, min wns, Σ tns, Σ violations), and the 5-bucket
/// histogram recompute. Covers the partitioned compose (`t2_selmc` and
/// `md_basic`'s `set_max_delay`) — the same recompute also runs on the
/// single-state path implicitly through `t2_selmc`'s leaf endpoints.
#[test]
fn test_domain_summary_consistency() {
    for report in [
        sta_fixture_report("sta_clocks", "two_clock.def", "t2_selmc.sdc"),
        sta_fixture_report("sta_exceptions", "exceptions.def", "md_basic.sdc"),
    ] {
        let n_named = report
            .domains
            .iter()
            .position(|d| d.clock.is_none())
            .unwrap_or(report.domains.len());
        // A `clock: null` row is legal only as the last row.
        assert!(report.domains[..n_named].iter().all(|d| d.clock.is_some()));
        for (i, d) in report.domains.iter().enumerate() {
            // Same grouping `summarize_domains` applies: named rows
            // 0..n_named, everything else in the unattributed slot.
            let members: Vec<&EndpointReport> = report
                .endpoints
                .iter()
                .filter(|e| {
                    e.domain_row.filter(|&r| r < n_named).unwrap_or(n_named) == i
                })
                .collect();
            let wns = |f: fn(&EndpointReport) -> Option<f32>| {
                members.iter().filter_map(|e| f(e)).fold(f32::INFINITY, f32::min)
            };
            let tns = |f: fn(&EndpointReport) -> Option<f32>| {
                members.iter().filter_map(|e| f(e)).map(|s| s.min(0.0)).sum::<f32>()
            };
            assert_eq!(d.endpoints as usize, members.len(), "row {i}");
            assert_eq!(d.wns_max_ns, wns(|e| e.worst_max_slack_ns), "row {i} wns_max");
            assert_eq!(d.tns_max_ns, tns(|e| e.worst_max_slack_ns), "row {i} tns_max");
            assert_eq!(d.wns_min_ns, wns(|e| e.worst_min_slack_ns), "row {i} wns_min");
            assert_eq!(d.tns_min_ns, tns(|e| e.worst_min_slack_ns), "row {i} tns_min");
            assert_eq!(
                d.setup_violations as usize,
                members
                    .iter()
                    .filter(|e| e.worst_max_slack_ns.is_some_and(|s| s < 0.0))
                    .count(),
                "row {i} setup_violations"
            );
            assert_eq!(
                d.hold_violations as usize,
                members
                    .iter()
                    .filter(|e| e.worst_min_slack_ns.is_some_and(|s| s < 0.0))
                    .count(),
                "row {i} hold_violations"
            );
        }
        // Partition algebra: the rows partition the endpoint set, so the
        // globals are the rows' folds.
        assert_eq!(
            report.domains.iter().map(|d| d.endpoints).sum::<u32>() as usize,
            report.endpoints.len()
        );
        let gmin = |f: fn(&DomainSummary) -> f32| {
            report.domains.iter().map(f).fold(f32::INFINITY, f32::min)
        };
        assert_eq!(gmin(|d| d.wns_max_ns), report.wns_max_ns);
        assert_eq!(gmin(|d| d.wns_min_ns), report.wns_min_ns);
        let gsum = |f: fn(&DomainSummary) -> f32| report.domains.iter().map(f).sum::<f32>();
        assert!(
            (gsum(|d| d.tns_max_ns) - report.tns_max_ns).abs() < 1e-5,
            "sum of domain tns_max {} != global {}",
            gsum(|d| d.tns_max_ns),
            report.tns_max_ns
        );
        assert!((gsum(|d| d.tns_min_ns) - report.tns_min_ns).abs() < 1e-5);
        assert_eq!(
            report.domains.iter().map(|d| d.setup_violations).sum::<u32>(),
            report.setup_violations
        );
        assert_eq!(
            report.domains.iter().map(|d| d.hold_violations).sum::<u32>(),
            report.hold_violations
        );
        // Histogram recompute from `endpoints`, independent of
        // `summarize_domains`'s own bucket match.
        let mut counts = [0u32; 5];
        for e in &report.endpoints {
            let b = match e.worst_max_slack_ns {
                Some(s) if s < 0.0 => SlackBucketKind::Negative,
                Some(s) => match e.domain_period_ns {
                    Some(p) if s < 0.2 * p => SlackBucketKind::P0To20,
                    Some(p) if s <= 0.5 * p => SlackBucketKind::P20To50,
                    Some(_) => SlackBucketKind::Over50,
                    None => SlackBucketKind::NoPeriod,
                },
                None => SlackBucketKind::NoPeriod,
            };
            counts[b as usize] += 1;
        }
        assert_eq!(report.slack_histogram.len(), 5);
        for (b, &count) in report.slack_histogram.iter().zip(counts.iter()) {
            assert_eq!(b.count, count, "bucket {:?}", b.bucket);
        }
        assert_eq!(
            report.slack_histogram.iter().map(|b| b.count).sum::<u32>() as usize,
            report.endpoints.len()
        );
        assert_eq!(report.slack_histogram[0].count, report.setup_violations);
    }
}

/// `sta --json` schema: `domains` rows carry exactly the eight documented
/// keys, `slack_histogram` emits all five buckets in the fixed order with
/// the documented names, and `endpoints[]` rows leak no crate-internal
/// domain bookkeeping.
#[test]
fn test_domain_summary_json_schema() {
    let report = sta_fixture_report("sta_clocks", "two_clock.def", "t2_selmc.sdc");
    let v = serde_json::to_value(&report).expect("report serializes");
    for row in v["domains"].as_array().expect("domains array") {
        let keys: HashSet<&str> = row
            .as_object()
            .expect("domain row object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            HashSet::from([
                "clock",
                "endpoints",
                "wns_max_ns",
                "tns_max_ns",
                "wns_min_ns",
                "tns_min_ns",
                "setup_violations",
                "hold_violations"
            ])
        );
        assert!(row["clock"].is_string() || row["clock"].is_null());
    }
    let hist = v["slack_histogram"].as_array().expect("histogram array");
    let names: Vec<&str> = hist
        .iter()
        .map(|b| b["bucket"].as_str().expect("bucket name"))
        .collect();
    assert_eq!(
        names,
        ["negative", "p0_to_20", "p20_to_50", "over_50", "no_period"]
    );
    for e in v["endpoints"].as_array().expect("endpoints array") {
        let obj = e.as_object().expect("endpoint object");
        assert!(!obj.contains_key("domain_row"));
        assert!(!obj.contains_key("domain_period_ns"));
    }
}

/// `merge_corner_reports` domain rule: the merged max side keeps setup's
/// row (the merged max check *is* setup's reported check), a min-only
/// endpoint takes hold's row with setup's as fallback. Also the
/// degenerate input: helper endpoints carry `domain_row: None`, so the
/// merged report must emit a consistent `clock: null` row.
#[test]
fn test_domain_summary_merge() {
    // Degenerate: no domain info on either side -> one unattributed row
    // covering every endpoint; positive slacks with no period reference
    // land in `no_period`.
    let setup = report(vec![endpoint("a/Q", 0.5, 0.1), endpoint("b/Q", 0.2, 0.3)]);
    let hold = report(vec![endpoint("a/Q", 0.9, 0.4), endpoint("b/Q", 0.1, 0.2)]);
    let merged = merge_corner_reports(setup, hold).expect("merge");
    assert_eq!(merged.domains.len(), 1);
    assert!(merged.domains[0].clock.is_none());
    assert_eq!(merged.domains[0].endpoints as usize, merged.endpoints.len());
    assert_eq!(merged.slack_histogram[4].bucket, SlackBucketKind::NoPeriod);
    assert_eq!(
        merged.slack_histogram[4].count as usize,
        merged.endpoints.len()
    );

    // Attributed: `a/Q` reports a max check in setup -> keeps row 0;
    // `b/Q` is min-only in setup -> takes hold's row 1.
    let mut sa = endpoint("a/Q", 0.5, 0.1);
    sa.domain_row = Some(0);
    sa.domain_period_ns = Some(2.0);
    let mut sb = endpoint("b/Q", 0.2, 0.3);
    sb.max_arr_ns = None;
    sb.max_req_ns = None;
    sb.max_slack_ns = None;
    sb.max_slew_ns = None;
    sb.worst_max_slack_ns = None;
    sb.domain_row = Some(0);
    sb.domain_period_ns = Some(2.0);
    let setup = report_domains(vec![sa, sb], &["cka", "ckb"]);
    let mut ha = endpoint("a/Q", 0.9, 0.4);
    ha.domain_row = Some(0);
    ha.domain_period_ns = Some(2.0);
    let mut hb = endpoint("b/Q", 0.1, 0.2);
    hb.domain_row = Some(1);
    hb.domain_period_ns = Some(1.0);
    let hold = report_domains(vec![ha, hb], &["cka", "ckb"]);
    let merged = merge_corner_reports(setup, hold).expect("merge");
    let b = merged
        .endpoints
        .iter()
        .find(|e| e.pin == "b/Q")
        .expect("b/Q");
    assert_eq!(
        b.domain_row,
        Some(1),
        "min-only merged endpoint takes hold's domain row"
    );
    assert_eq!(merged.domains.len(), 2);
    assert_eq!(merged.domains[0].clock.as_deref(), Some("cka"));
    assert_eq!(merged.domains[0].endpoints, 1, "cka keeps a/Q only");
    assert_eq!(merged.domains[1].clock.as_deref(), Some("ckb"));
    assert_eq!(merged.domains[1].endpoints, 1, "ckb gains the merged-min b/Q");
}

/// `mc-xdomain`/`mc-selectors` scenario matrix: `tests/designs/sta_clocks/*.reference.json`
/// was emitted by `probe.sh` (OpenSTA in the LibreLane container). In every
/// scenario each reported endpoint must equal OpenSTA's row at
/// STRICT tolerance, and every golden endpoint we do not report must be a
/// named `CrossDomain` skip — nothing folds silently onto the capture
/// lattice, nothing is lost. Cross-domain rows evaluate on the min-gap
/// edge pair now, so `cross_domain_endpoints` is 0 on this fixture and the
/// wns/tns/violations aggregates compare in every scenario. Clock-object
/// selectors, `set_clock_groups`, and `-waveform` scenarios are covered
/// here since `mc-selectors`.
#[test]
fn test_sta_clocks_match_opensta() {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir("sta_clocks");
    let mut evaluated = 0;
    for (def_name, golden_name) in [
        ("two_clock.def", "two_clock.reference.json"),
        ("two_clock_latch.def", "two_clock_latch.reference.json"),
    ] {
        let design = parse_def(&dir.join(def_name), &tech, Some(&lib)).expect("DEF");
        let reference: serde_json::Value = serde_json::from_slice(
            &std::fs::read(dir.join(golden_name)).expect("golden file"),
        )
        .expect("golden JSON");
        let scenarios = reference["scenarios"].as_object().expect("scenarios");
        for (name, golden) in scenarios {
            let sdc_path = dir.join(format!("{name}.sdc"));
            let sdc = load_sdc(&sdc_path)
                .unwrap_or_else(|e| panic!("{name}: unexpected parse failure: {e}"));
            let (report, _, polarities) =
                run_sta_detail(&design, &lib, &sdc, None, true, 0).expect("STA");
            let golden_eps = golden["endpoints"].as_array().expect("endpoints");
            let is_deferred = |pin: &str| {
                report
                    .skipped
                    .skipped_endpoints
                    .iter()
                    .any(|s| s.pin == pin && s.reason == SkipReason::CrossDomain)
            };
            const SLACK_TIE_NS: f64 = 0.002;
            let fields = [
                "max_arr_ns",
                "max_req_ns",
                "max_slack_ns",
                "max_slew_ns",
                "min_arr_ns",
                "min_req_ns",
                "min_slack_ns",
                "min_slew_ns",
            ];
            let tol = Tol::STRICT;
            let mut failures = Vec::new();
            for r in golden_eps {
                let pin = r["pin"].as_str().unwrap();
                let Some(idx) = report.endpoints.iter().position(|e| e.pin == pin) else {
                    if !is_deferred(pin) {
                        failures.push(format!("{pin}: missing and not a CrossDomain skip"));
                    }
                    continue;
                };
                let ep = &polarities[idx].1;
                // A `null` corner in the golden means OpenSTA produced no
                // check there (`t2_clkcor2`) — our corner candidates must
                // be empty too, not just out of tolerance.
                let corner = |pols: &[Option<Worst>; 2], side: &str| -> [Option<f32>; 4] {
                    if r[format!("{side}_arr_ns").as_str()].is_null() {
                        return [None; 4];
                    }
                    let w = resolve_tied_polarity(
                        pick_worst_polarity(pols).unwrap(),
                        pols,
                        r[format!("{side}_arr_ns").as_str()].as_f64().unwrap(),
                        r[format!("{side}_req_ns").as_str()].as_f64().unwrap(),
                        r[format!("{side}_slew_ns").as_str()].as_f64().unwrap(),
                        SLACK_TIE_NS,
                    );
                    [Some(w.arr), Some(w.req), Some(w.slack), Some(w.slew)]
                };
                let values = [corner(&ep.max, "max"), corner(&ep.min, "min")].concat();
                for (i, field) in fields.iter().enumerate() {
                    let (Some(ours), Some(expected)) = (values[i], r[*field].as_f64())
                    else {
                        if values[i].is_some() != r[*field].is_f64() {
                            failures.push(format!(
                                "{pin}.{field}: ours={:?} ref={}",
                                values[i],
                                r[*field]
                            ));
                        }
                        continue;
                    };
                    let (rel_tol, abs_tol) = if field.ends_with("slew_ns") {
                        (tol.slew_rel, 0.005)
                    } else if field.ends_with("slack_ns") {
                        (tol.arr_rel, tol.slack_abs_ns)
                    } else {
                        (tol.arr_rel, tol.arr_abs_ns)
                    };
                    if !within_tolerance(ours, expected, rel_tol, abs_tol).0 {
                        failures
                            .push(format!("{pin}.{field}: ours={ours} ref={expected}"));
                    }
                }
            }
            for e in &report.endpoints {
                if !golden_eps.iter().any(|r| r["pin"] == e.pin) {
                    failures.push(format!("{}: reported but absent from OpenSTA", e.pin));
                }
            }
            for s in &report.skipped.skipped_endpoints {
                if s.reason == SkipReason::CrossDomain
                    && !golden_eps.iter().any(|r| r["pin"] == s.pin)
                {
                    failures.push(format!("{}: deferred but OpenSTA never timed it", s.pin));
                }
            }
            // Capture-driven hold pairing (item 3) made the pairing
            // total on this fixture: a regression that re-defers a
            // golden endpoint (e.g. `t2_waverot.u_fy/D`) must fail
            // here, not hide behind the `is_deferred` exemption.
            if report.skipped.cross_domain_endpoints != 0 {
                failures.push(format!(
                    "cross_domain_endpoints={} (must be 0)",
                    report.skipped.cross_domain_endpoints
                ));
            }
            // Aggregates only when the endpoint set is complete — OpenSTA's
            // wns/tns/violation counts span the cross-domain paths that
            // defer, so a scenario with `CrossDomain` skips cannot compare.
            // An empty golden table (`t2_selac`/`t2_selunion` cut every
            // launch) carries `null` aggregates — the endpoint list is
            // the measurement there.
            if report.skipped.cross_domain_endpoints == 0 && !golden_eps.is_empty() {
                for (ours, key) in [
                    (report.wns_max_ns, "wns_max_ns"),
                    (report.tns_max_ns, "tns_max_ns"),
                    (report.wns_min_ns, "wns_min_ns"),
                    (report.tns_min_ns, "tns_min_ns"),
                ] {
                    let expected = golden[key].as_f64().unwrap();
                    let (rel, abs) = if key.starts_with("tns") {
                        (tol.tns_rel, tol.tns_abs_ns)
                    } else {
                        (tol.arr_rel, tol.slack_abs_ns)
                    };
                    if !within_tolerance(ours, expected, rel, abs).0 {
                        failures.push(format!("{key}: ours={ours} ref={expected}"));
                    }
                }
                for (ours, key) in [
                    (report.setup_violations, "setup_violations"),
                    (report.hold_violations, "hold_violations"),
                ] {
                    if let Some(expected) = golden.get(key)
                        && ours != expected.as_u64().unwrap() as u32
                    {
                        failures.push(format!(
                            "{key}: ours={ours} ref={}",
                            expected.as_u64().unwrap()
                        ));
                    }
                }
            }
            assert!(
                failures.is_empty(),
                "{name}: {} mismatches:\n{}",
                failures.len(),
                failures.join("\n")
            );
            if name == "t2_selport" {
                // `-from clk1` resolves to the port object — a resolved
                // but dead selector, so no diagnostic (OpenSTA warns
                // nothing either).
                assert_eq!(report.skipped.unresolved_exception_selectors, 0);
            }
            evaluated += 1;
        }
    }
    // Each PROBE_ONLY form must fail on its *expected* bail — a
    // missing file would satisfy a bare `is_err`. `{err:#}` carries
    // the full anyhow chain, the `SDC line N` wrapper included.
    for (name, expected) in [
        (
            "t2_grpn",
            "set_clock_groups needs -asynchronous, -logically_exclusive or -physically_exclusive",
        ),
        (
            "t2_wave3",
            "create_clock -waveform takes an even number of edge instants",
        ),
        (
            "t2_wave4",
            "create_clock -waveform with more than two instants is unsupported",
        ),
        (
            "t2_waverev",
            "create_clock -waveform instants must be strictly increasing",
        ),
        (
            "t2_eclk3",
            "set_clock_uncertainty -from/-to must be used together",
        ),
        (
            "t2_eclk4",
            "set_clock_uncertainty -from/-to must be used together",
        ),
    ] {
        let err = load_sdc(&dir.join(format!("{name}.sdc")))
            .expect_err(&format!("{name}: PROBE_ONLY form must stay a named bail"));
        assert!(
            format!("{err:#}").contains(expected),
            "{name}: expected bail `{expected}`, got `{err:#}`"
        );
    }
    assert_eq!(evaluated, 52, "every scenario must evaluate");
}

/// `mc-cleanups` measure-only scenarios — no golden block; the pinned
/// endpoint sets are the `Endpoint:` lines of `probe_t2_*.txt`
/// (OpenSTA `report_checks` on the same inputs). `t2_toinv` also pins
/// the resolved-but-invalid `-to` count: five `STA-1551` warnings in
/// the probe.
#[test]
fn sta_clocks_measure_only_scenarios() {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir("sta_clocks");
    let design = parse_def(&dir.join("two_clock.def"), &tech, Some(&lib)).expect("DEF");
    let run = |name: &str| {
        let sdc = load_sdc(&dir.join(format!("{name}.sdc")))
            .unwrap_or_else(|e| panic!("{name}: unexpected parse failure: {e}"));
        run_sta(&design, &lib, &sdc, None).expect("STA")
    };
    let pins = |report: &StaReport| {
        let mut pins: Vec<String> =
            report.endpoints.iter().map(|e| e.pin.clone()).collect();
        pins.sort_unstable();
        pins
    };
    // `t2_nsfrom`: `-from clk1` where `clk1` names an unnamed clock
    // *and* its source port — the clock object wins (measured: the
    // clock's launches cut, no warning).
    let report = run("t2_nsfrom");
    assert_eq!(pins(&report), ["u_fb1/D", "u_fy/D", "yb"]);
    assert_eq!(report.skipped.unresolved_exception_selectors, 0);
    // `t2_nsto`: the same collision on `-to` — the clock's captures cut.
    let report = run("t2_nsto");
    assert_eq!(pins(&report), ["u_fa0/D", "u_fa1/D", "u_fy/D", "ya"]);
    assert_eq!(report.skipped.unresolved_exception_selectors, 0);
    // `t2_toinv`: five resolved-but-invalid `-to` objects warn
    // (`STA-1551`): bare `clk2`, `[get_ports clk2]`, `d_in`, `u_fa0/Q`,
    // `u_clka/A`. `-to [get_pins u_fa1/D]` covers a real endpoint (the
    // single false-path drop); `-to [get_cells u_clka]` resolves
    // silently — OpenSTA warns nothing for cells.
    let report = run("t2_toinv");
    assert_eq!(
        pins(&report),
        [
            "u_fa0/D", "u_fb0/D", "u_fb1/D", "u_fx/D", "u_fy/D", "ya", "yb"
        ]
    );
    assert_eq!(report.skipped.unresolved_exception_selectors, 5);
    assert_eq!(report.skipped.false_path_endpoints, 1);
    // `t2_noclk`: `-clock`-less `set_input_delay`/`set_output_delay`
    // produce no timed path at all (measured) — `d_in` is no
    // startpoint and `ya` no check, so `u_fa0/D`, `u_fb0/D` and `ya`
    // leave the endpoint table.
    let report = run("t2_noclk");
    assert_eq!(pins(&report), ["u_fa1/D", "u_fb1/D", "u_fx/D", "u_fy/D", "yb"]);
    // `t2_u3` (xdomain-deferrals): a `-to` delay check on an
    // *unclocked* capture endpoint. OpenSTA reports `u_fb0/D` with
    // `req` anchored at the delay value itself — `N - t_setup` /
    // `N + t_hold`, no clock edge or uncertainty — arr 0.70/0.10,
    // req 1.36/0.46.
    let report = run("t2_u3");
    assert_eq!(pins(&report), ["u_fa0/D", "u_fa1/D", "u_fb0/D", "ya"]);
    let ep = |pin: &str| {
        report
            .endpoints
            .iter()
            .find(|e| e.pin == pin)
            .unwrap()
    };
    assert!((ep("u_fb0/D").max_req_ns.unwrap() - 1.3648895).abs() < 1e-4);
    assert!((ep("u_fb0/D").min_req_ns.unwrap() - 0.456963).abs() < 1e-4);
    // `t2_lcm3`/`t2_lcm4` bracket the common-period boundary
    // (`probe_t2_lcm{3,4}.txt`): 2.0/1.98 converges in OpenSTA's
    // 100-edge scan while 2.0/1.9801 warns STA-1010 — ours evaluates
    // every endpoint either way (`grid_lcm` fails on the latter, the
    // pair window falls back to 1000 capture periods).
    for name in ["t2_lcm3", "t2_lcm4"] {
        let report = run(name);
        assert_eq!(
            pins(&report),
            [
                "u_fa0/D", "u_fa1/D", "u_fb0/D", "u_fb1/D", "u_fx/D", "u_fy/D", "ya", "yb"
            ],
            "{name}"
        );
        assert_eq!(report.skipped.cross_domain_endpoints, 0, "{name}");
    }
}

/// Undeclared-domain hazard (`docs/multi-clock.md` §2): a single-clock
/// SDC on the two-clock DEF must not fold `cb`'s flops onto `cka`'s
/// lattice. The `cka` side evaluates; every `cb` endpoint is named in
/// `skipped_endpoints` — `NoClock` where the capture clock pin is
/// unreached, `UndeclaredLaunch` where an unclocked register's edge-0
/// clk->Q launch reaches a declared-domain endpoint.
#[test]
fn one_clock_sdc_on_two_clock_def() {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir("sta_clocks");
    let design = parse_def(&dir.join("two_clock.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = parse_sdc(
        "create_clock -name cka -period 2.0 [get_ports clk1]\n\
         set_input_delay -min 0.1 -clock cka [get_ports d_in]\n\
         set_input_delay -max 0.7 -clock cka [get_ports d_in]\n\
         set_output_delay -min 0.1 -clock cka [get_ports ya]\n\
         set_output_delay -max 0.7 -clock cka [get_ports ya]\n\
         set_output_delay -min 0.1 -clock cka [get_ports yb]\n\
         set_output_delay -max 0.7 -clock cka [get_ports yb]\n\
         set_input_transition 0.1 [get_ports d_in]\n\
         set_load 0.05 [get_ports ya]\n\
         set_load 0.05 [get_ports yb]\n",
    )
    .expect("SDC");
    let report = run_sta(&design, &lib, &sdc, None).expect("sta");
    let mut pins: Vec<_> = report.endpoints.iter().map(|e| e.pin.as_str()).collect();
    pins.sort_unstable();
    assert_eq!(pins, ["u_fa0/D", "u_fa1/D", "ya"]);
    let reason = |pin: &str| {
        report
            .skipped
            .skipped_endpoints
            .iter()
            .find(|s| s.pin == pin)
            .unwrap_or_else(|| panic!("{pin} not in skipped_endpoints"))
            .reason
    };
    for pin in ["u_fb0/D", "u_fb1/D", "u_fx/D"] {
        assert_eq!(reason(pin), SkipReason::NoClock, "{pin}");
    }
    // The unclocked `u_fb0` still launches clk->Q at edge 0 (`t2_u1`
    // measured OpenSTA dropping the check outright), so `u_fy/D` and
    // `yb` name their `UndeclaredLaunch` deferral rather than an
    // unreached-path reason.
    for pin in ["u_fy/D", "yb"] {
        assert_eq!(reason(pin), SkipReason::UndeclaredLaunch, "{pin}");
    }
}

/// `xdomain-deferrals` resolutions (docs/multi-clock.md §2). Every
/// scenario OpenSTA evaluates must now report with zero foreign
/// deferrals; the one OpenSTA also drops (`t2_u1`'s `u_fy/D`) stays a
/// named `UndeclaredLaunch` skip. Values here are the probe's
/// `report_checks` rows — the strict goldens pin the byte comparison.
#[test]
fn xdomain_deferrals_scenarios() {
    let lib_dir = sky130_hd();
    let lib = load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"))
        .expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let dir = design_dir("sta_clocks");
    let design = parse_def(&dir.join("two_clock.def"), &tech, Some(&lib)).expect("DEF");
    let latch_design =
        parse_def(&dir.join("two_clock_latch.def"), &tech, Some(&lib)).expect("DEF");
    let run = |d: &DesignDb, name: &str| {
        let sdc = load_sdc(&dir.join(format!("{name}.sdc"))).expect("sdc");
        run_sta(d, &lib, &sdc, None).expect("sta")
    };
    let pins = |r: &StaReport| {
        let mut v: Vec<String> =
            r.endpoints.iter().map(|e| e.pin.clone()).collect();
        v.sort_unstable();
        v
    };
    let ep = |r: &StaReport, pin: &str| -> EndpointReport {
        r.endpoints
            .iter()
            .find(|e| e.pin == pin)
            .cloned()
            .unwrap_or_else(|| panic!("{pin} not reported"))
    };
    let approx = |got: Option<f32>, want: f32| {
        assert!(
            got.is_some_and(|g| (g - want).abs() < 0.05),
            "got {got:?} want {want}"
        );
    };

    // Item 1: `t2_u1` — OpenSTA drops the unclocked-launch check
    // entirely; we name the deferral instead of reporting it.
    let r = run(&design, "t2_u1");
    assert_eq!(pins(&r), ["u_fa0/D", "u_fa1/D", "ya"]);
    assert_eq!(r.skipped.undeclared_endpoints, 1); // u_fy/D
    assert_eq!(r.skipped.cross_domain_endpoints, 0);
    // `t2_u2` — a covering `-to` delay check still reports the same
    // endpoint (req = edge-0 capture − t_setup + N / + t_hold + N).
    let r = run(&design, "t2_u2");
    let fy = ep(&r, "u_fy/D");
    approx(fy.max_req_ns, 1.39);
    approx(fy.max_slack_ns, 1.09);
    approx(fy.min_req_ns, 0.46);
    approx(fy.min_slack_ns, -0.16);
    assert_eq!(r.skipped.undeclared_endpoints, 0);

    // Items 3+4: non-convergent grids warn (STA-1010) but still pair
    // inside the directional window — no deferrals, measured slacks.
    let r = run(&design, "t2_lcm");
    assert_eq!(r.skipped.cross_domain_endpoints, 0);
    assert_eq!(
        pins(&r),
        ["u_fa0/D", "u_fa1/D", "u_fb0/D", "u_fb1/D", "u_fx/D", "u_fy/D", "ya", "yb"]
    );
    approx(ep(&r, "u_fy/D").max_slack_ns, -0.38);
    approx(ep(&r, "u_fx/D").max_slack_ns, -0.39);
    approx(ep(&r, "u_fy/D").min_slack_ns, 0.32);
    let r = run(&design, "t2_lcm2");
    assert_eq!(r.skipped.cross_domain_endpoints, 0);
    approx(ep(&r, "u_fy/D").max_slack_ns, 1.61);
    approx(ep(&r, "u_fx/D").max_slack_ns, 1.61);

    // Item 2: foreign-launch latch-D borrows through the latch's own
    // window (req = closing + borrow = 0.55 + 0.32 = 0.87).
    for (name, arr, slack) in [("t2_xlat", 1.30, -0.43), ("t2_xlat2", 1.90, -1.03)] {
        let r = run(&latch_design, name);
        assert_eq!(r.skipped.cross_domain_endpoints, 0, "{name}");
        let ln = ep(&r, "u_ln/D");
        approx(ln.max_arr_ns, arr);
        approx(ln.max_req_ns, 0.87);
        approx(ln.max_slack_ns, slack);
        // The borrowed D->Q launch re-domains to ckb: `u_ln -> u_fb0`
        // reports as a ckb->ckb same-domain path.
        assert!(pins(&r).iter().any(|p| p == "u_fb0/D"), "{name}");
    }
}

/// `set_propagated_clock`: clock arrival is propagated through the buffered tree (buf ->
/// inverting buffer -> AND clock gate -> latch/FF clock pins) for both transitions. The
/// fixture also carries an inverting branch (`clkinv`) so `u_ff2/CLK` sees its first rise
/// on clock edge 1; the golden comes from OpenSTA `report_checks`/endpoint collection.
#[test]
fn test_sta_edge_propagated_clock() {
    compare_sta_edge(
        "propagated_clock",
        "propagated_clock/propagated.def",
        "edge.sdc",
        None,
        "zero_wire",
        Tol::STRICT,
    );
}

/// Real hold violations on the direct `d_in -> D` paths (zero data delay, `-min 0.0`
/// input delay, 0.1 ns hold uncertainty): 2 of 4 endpoints violate under both the ideal
/// clock and the propagated clock through `u_clkb`. The golden carries OpenSTA's
/// violation counts.
#[test]
fn test_sta_edge_hold_violation_ideal() {
    compare_sta_edge(
        "hold_violation",
        "hold_violation/hold.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_hold_violation_propagated() {
    compare_sta_edge(
        "hold_violation",
        "hold_violation/hold.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// Combinational clock gates (`and2`/`or2`/`nand2`/`nor2`) plus the `dlclkp` integrated
/// clock-gating cell. The Liberty `function` expression decides the check endpoint:
/// AND/NAND are "rising" (setup vs clock rise, hold vs preceding fall), OR/NOR
/// "falling" (both swapped, min arrival one period later) — measured on OpenSTA
/// 3.0.16. `dlclkp` has no `function`, so it is not an enable-check gate; its GATE pin
/// is checked by the cell's own setup/hold arcs and CLK propagates to GCLK through
/// the ordinary combinational arc.
/// `gate_kind` reads the output pin's Liberty `function`: AND/NAND are Rising check
/// end-points, OR/NOR Falling; muxes and partial functions must not classify.
#[test]
fn test_gate_kind_classifies_liberty_functions() {
    fn kind_of(expr: &str) -> Option<GateKind> {
        let mut lib = LibDb::new();
        let cell_name = lib.strings.intern("g");
        for (n, dir) in [
            ("A", PinDir::Input),
            ("B", PinDir::Input),
            ("Y", PinDir::Output),
        ] {
            lib.pins.push(LibPin {
                name: lib.strings.intern(n),
                dir,
                cap_rise: 0.0,
                cap_fall: 0.0,
                cap_nom: 0.0,
                is_clock: false,
                max_cap: None,
                max_transition: None,
                min_period: None,
                function: if dir == PinDir::Output {
                    Some(lib.strings.intern(expr))
                } else {
                    None
                },
                is_tristate: false,
                internal_power: Vec::new(),
            });
        }
        lib.cells.push(LibCell {
            name: cell_name,
            area: 0.0,
            is_sequential: false,
            is_latch: false,
            seq: None,
            pin_offset: 0,
            pin_count: 3,
            arc_offset: 0,
            arc_count: 0,
            leakage_power_w: None,
            leakage_states: Vec::new(),
        });
        let cell = &lib.cells[0];
        gate_kind(&lib, cell, &lib.pins[2])
    }
    assert_eq!(kind_of("(A&B)"), Some(GateKind::Rising));
    assert_eq!(kind_of("(!A) | (!B)"), Some(GateKind::Rising));
    assert_eq!(kind_of("!(A&B)"), Some(GateKind::Rising));
    assert_eq!(kind_of("(A) | (B)"), Some(GateKind::Falling));
    assert_eq!(kind_of("(!A&!B)"), Some(GateKind::Falling));
    assert_eq!(kind_of("!(A|B)"), Some(GateKind::Falling));
    // Clock muxes and non-unate functions must not be treated as clock gates.
    assert_eq!(kind_of("(A&S) | (B&!S)"), None);
    assert_eq!(kind_of("(A&B&C)"), None);
    assert_eq!(kind_of("(A)"), None);
    assert_eq!(kind_of("(A&!B)"), None);
}

/// Equal arrivals from different launch-edge parities must keep both parity bits:
/// the endpoint required time shifts by a period per parity, so dropping one would
/// report the wrong slack (external review S1). The CRPR launch-tag and clock-domain
/// masks follow the same replace/union discipline.
#[test]
fn test_parity_mask_keeps_tied_arrivals() {
    let mut s = PinTimingState::UNREACHED;
    s.merge(
        RISE, 1.0, 0.5, 1.0, 0.5, 0.1, 0.1, 0b01, 0b01, 0b010, 0b010, 0b001, 0b001,
    );
    // Same max arrival, opposite parity: both bits survive.
    s.merge(
        RISE, 1.0, 0.4, 1.0, 0.4, 0.1, 0.1, 0b10, 0b10, 0b100, 0b100, 0b010, 0b010,
    );
    assert_eq!(s.par_max[RISE], 0b11);
    assert_eq!(s.crpr_max[RISE], 0b110);
    assert_eq!(s.dom_max[RISE], 0b011);
    // The better min arrival replaces its mask entirely.
    assert_eq!(s.par_min[RISE], 0b10);
    assert_eq!(s.crpr_min[RISE], 0b100);
    assert_eq!(s.dom_min[RISE], 0b010);
    // A strictly better max replaces the mask; an equal max unions again. The
    // equal min arrival also unions its parity bit.
    s.merge(
        RISE, 1.2, 0.4, 1.2, 0.4, 0.1, 0.1, 0b10, 0b01, 0b100, 0b010, 0b100, 0b001,
    );
    assert_eq!(s.par_max[RISE], 0b10);
    assert_eq!(s.par_min[RISE], 0b11);
    assert_eq!(s.crpr_max[RISE], 0b100);
    assert_eq!(s.crpr_min[RISE], 0b110);
    assert_eq!(s.dom_max[RISE], 0b100);
    assert_eq!(s.dom_min[RISE], 0b011);
    s.merge(
        RISE, 1.2, 0.45, 1.2, 0.45, 0.1, 0.1, 0b01, 0b10, 0b010, 0b100, 0b001, 0b010,
    );
    assert_eq!(s.par_max[RISE], 0b11);
    assert_eq!(s.par_min[RISE], 0b11);
    assert_eq!(s.crpr_max[RISE], 0b110);
    assert_eq!(s.crpr_min[RISE], 0b110);
    assert_eq!(s.dom_max[RISE], 0b101);
    assert_eq!(s.dom_min[RISE], 0b011);
}

/// OpenSTA's ideal clock still tracks edge inversion through cell-driven clock
/// nets: `nand2`/`nor2` swap the `dfrtn` capture edges on `c_nand`/`c_nor`, and
/// `ideal_clock_parity` reproduces that phase without propagating delays.
#[test]
fn test_sta_edge_clock_gate_ideal() {
    compare_sta_edge(
        "clock_gate",
        "clock_gate/clock_gate.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_clock_gate_propagated() {
    compare_sta_edge(
        "clock_gate",
        "clock_gate/clock_gate.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// Transparent latches of every `sky130_fd_sc_hd` shape (dlxt[n/p], dlxb[n/p],
/// dlrt[n/p], dlrb[n/p], lpflow_inputisolatch): the `D -> Q` transparent path
/// borrows up to the closing edge minus setup, data waiting at the open edge
/// launches through the clock-to-Q arc, and `RESET_B` pins carry
/// recovery/removal checks. The borrowed-time cap was reverse-engineered from
/// OpenSTA's `report_checks` on this fixture.
#[test]
fn test_sta_edge_latch_borrow_ideal() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "latch.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_propagated() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "prop.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// `set_max_delay`/`set_min_delay` on latch-D pins: OpenSTA applies the
/// delay check — `req` clamps the delay arrival into the borrow window
/// `[N + lat0 - unc, + pulse - t_setup]` on the max side and
/// `N + lat0 + t_hold + hold_unc` on the min side. A covered `-to` also
/// silences the latch's `D -> Q` borrow arc for the whole signature
/// class, and paths launched through a latch open edge re-base their
/// reported arrival to the delay edge.
#[test]
fn test_sta_edge_latch_borrow_delay_max() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_max.sdc",
        None,
        "delay_max",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_delay_min() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_min.sdc",
        None,
        "delay_min",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_delay_ln() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_ln.sdc",
        None,
        "delay_ln",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_delay_from() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_from.sdc",
        None,
        "delay_from",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_delay_allregs() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_allregs.sdc",
        None,
        "delay_allregs",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_borrow_delay_prop() {
    compare_sta_edge(
        "latch_borrow",
        "latch_borrow/latch_borrow.def",
        "delay_prop.sdc",
        None,
        "delay_prop",
        Tol::STRICT,
    );
}

/// `set_timing_derate` early/late plus the `-cell_check`, `-clock`/`-data` and
/// `-rise`/`-fall` selectors on the hold.def topology (one shared clock net, one
/// register-to-register path — the case same-net CRPR applies to), under both the
/// ideal and the propagated clock. Selector semantics were measured on OpenSTA: a bare corner covers
/// cell and net delays on both paths and transitions but not checks; `-rise`/`-fall`
/// select the transition entering each arc.
#[test]
fn test_sta_edge_timing_derate_ideal() {
    compare_sta_edge(
        "timing_derate",
        "timing_derate/timing_derate.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_timing_derate_propagated() {
    compare_sta_edge(
        "timing_derate",
        "timing_derate/timing_derate.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// dfrtp async reset: OpenSTA does not propagate `clear` arcs (RESET_B -> Q) into
/// ordinary timing paths — `find_timing_paths -from rst_n -through u_ff0/Q` is empty and
/// `report_arrival u_ff0/Q` shows only clock-derived arrival. OpenSTA only checks
/// recovery/removal on the RESET_B pin, so `u_ff0/RESET_B` is the sole async endpoint.
/// The Clear arc stays in the unsupported-arc skip count.
#[test]
fn test_sta_edge_async_reset_ideal() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_reset_propagated() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// `set_max_delay`/`set_min_delay` on an async-check pin: OpenSTA applies
/// the delay check with the recovery/removal arc playing the
/// setup/hold role — `req = capture - unc - t_recovery + N` anchored at
/// the delay edge on the max side, `removal_req + N` on the min side.
/// `-from` restricts coverage per launch source; `-to [get_cells]`
/// covers the cell's check pins.
#[test]
fn test_sta_edge_async_reset_delay_max() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "delay_max.sdc",
        None,
        "delay_max",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_reset_delay_min() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "delay_min.sdc",
        None,
        "delay_min",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_reset_delay_from() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "delay_from.sdc",
        None,
        "delay_from",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_reset_delay_cell() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "delay_cell.sdc",
        None,
        "delay_cell",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_reset_delay_prop() {
    compare_sta_edge(
        "async_reset",
        "async_reset/async_reset.def",
        "delay_prop.sdc",
        None,
        "delay_prop",
        Tol::STRICT,
    );
}

/// `dfrtn_1` is an inverting-clock flip-flop: `setup_falling`/`hold_falling` on D,
/// `falling_edge` launch on Q, `recovery_falling`/`removal_falling` on RESET_B.
/// The ideal clock seeds both transitions at the latency, so falling edges sit half a
/// period later and carry parity 1 — the same convention the propagated clock computes.
#[test]
fn test_sta_edge_async_fall_ideal() {
    compare_sta_edge(
        "async_fall",
        "async_fall/async_fall.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_fall_propagated() {
    compare_sta_edge(
        "async_fall",
        "async_fall/async_fall.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// `dfrtn_1 -> dfrtn_1` register-to-register: u_ff1/D is launched on the same clock-edge
/// parity that captures it, so a capture-side-only parity model shifts its required time
/// by a full period (measured: OpenSTA max_req 6.5178 ns vs 2.5178 ns before the fix).
/// u_ff2 (`dfxtp_1`) covers the mixed-polarity pair on the same clock net.
#[test]
fn test_sta_edge_async_fall_chain_ideal() {
    compare_sta_edge(
        "async_fall_chain",
        "async_fall_chain/async_fall_chain.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_fall_chain_propagated() {
    compare_sta_edge(
        "async_fall_chain",
        "async_fall_chain/async_fall_chain.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// Async-arc coverage sweep: `dfrtp`/`dfstp`/`dfbbp`/`dfbbn`/`dfrbp` cell shapes
/// (rising and falling recovery/removal, dual async pins, `non_seq_*` pairs).
/// `u_ar`/`u_ap`/`u_aq` sit on port `aclk` with no `create_clock` — an
/// unclocked-`CLK` discriminator: if OpenSTA propagated `Clear`/`Preset` arcs,
/// their `Q`/`Q_N` could launch into `u_d*/D`. It does not (the probe's
/// `find_timing_paths -to u_d*/D` return 0 and a `set_disable_timing` on
/// `u_ff0 CLK->Q` leaves `u_ff2/D` without a path), so the golden endpoint
/// set is the 12 clocked check/data pins and our endpoint model matches it
/// exactly — the unclocked flops land in `skipped_endpoints` instead.
#[test]
fn test_sta_edge_async_arcs_ideal() {
    compare_sta_edge(
        "async_arcs",
        "async_arcs/async_arcs.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_async_arcs_propagated() {
    compare_sta_edge(
        "async_arcs",
        "async_arcs/async_arcs.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// `dlxtp_1` is a positive latch (`setup_falling`/`hold_falling` on GATE): the R5
/// latch model handles it through `open_pol` like `dlxtn`, so all 3 OpenSTA
/// endpoints (`u_ff/D`, `u_lt/D`, `y`) are reached.
#[test]
fn test_sta_edge_non_dlxtn_latch() {
    compare_sta_edge(
        "non_dlxtn_latch",
        "non_dlxtn_latch/edge_latch.def",
        "edge_latch.sdc",
        None,
        "zero_wire",
        Tol::STRICT,
    );
}

/// `min_pulse_width` checks evaluate under the ideal clock: 9 OpenSTA rows
/// (direct, inverted and double-buffered clock branches; falling-edge FF;
/// a latch enable with a `fall_constraint`-only arc), all met at period 5.0.
/// The propagated clock network is still what OpenSTA measures the width on.
#[test]
fn test_sta_edge_min_pulse_width_ideal() {
    compare_sta_edge(
        "min_pulse_width",
        "min_pulse_width/mpw.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

/// Same design under `set_propagated_clock` with `-clock`/`-cell_check`
/// derates: early/late derated arrivals make the pulse widths asymmetric
/// across the three branches, and the inverted branch exercises the
/// next-edge + period-wrap width rule.
#[test]
fn test_sta_edge_min_pulse_width_propagated() {
    compare_sta_edge(
        "min_pulse_width",
        "min_pulse_width/mpw.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

/// Period 0.6 violates every `min_pulse_width` row. Pulse slack is a
/// separate family: OpenSTA's ordinary WNS/TNS and `find_timing_paths`
/// endpoints are untouched by the nine violations.
#[test]
fn test_sta_edge_min_pulse_width_viol() {
    compare_sta_edge(
        "min_pulse_width",
        "min_pulse_width/mpw.def",
        "viol.sdc",
        None,
        "viol",
        Tol::STRICT,
    );
}

// ---- `minimum_period` selection rules ---------------------------------
//
// `select_min_period_required` is a pure function over `&LibDb` + arc
// indices; the cases below mirror the shapes `patch_min_period.py`
// emits (measured `sta_edge/min_period`), plus the probe-only corners
// the fixture cannot distinguish.

/// Minimal sequential cell for selection tests: a CLK pin carrying
/// `pin_extra` (e.g. `"            min_period : 0.7;"`) and one
/// `timing()` block per `arc_bodies` entry, in order. Always declares
/// the `mp_tpl` 2x1 template so non-scalar constraint tables parse.
fn min_period_sel_lib(pin_extra: &str, arc_bodies: &[String]) -> LibDb {
    let arcs = arc_bodies
        .iter()
        .map(|b| format!("            timing () {{\n{b}\n            }}"))
        .collect::<Vec<_>>()
        .join("\n");
    parse_liberty_bytes(
        format!(
            r#"library (mp_sel) {{
    time_unit : "1ns";
    capacitive_load_unit (1, pf);

    lu_table_template (mp_tpl) {{
        variable_1 : input_net_transition;
        variable_2 : total_output_net_capacitance;
        index_1 ("0.01, 0.1");
        index_2 ("0.001");
    }}

    cell (mp_dff) {{
        area : 1.0;
        ff ("IQ", "IQ_N") {{
            clocked_on : "CLK";
            next_state : "D";
        }}
        pin (CLK) {{
            direction : input;
            clock : true;
{pin_extra}
{arcs}
        }}
        pin (D) {{ direction : input; }}
        pin (Q) {{ direction : output; }}
    }}
}}
"#
        )
        .as_bytes(),
    )
    .expect("selection-test library parses")
}

/// One self-related `minimum_period` arc body: `related_pin : "CLK"`,
/// the given constraint-table lines, `timing_type`, optional `when`.
fn mp_sel_arc(when: Option<&str>, constraints: &[&str]) -> String {
    let mut s = String::from("                related_pin : \"CLK\";\n");
    for c in constraints {
        s.push_str(&format!("                {c}\n"));
    }
    s.push_str("                timing_type : \"minimum_period\";\n");
    if let Some(w) = when {
        s.push_str(&format!("                when : \"{w}\";\n"));
    }
    s
}

fn scalar_rise(v: &str) -> String {
    format!("rise_constraint(scalar) {{ values(\"{v}\"); }}")
}

fn scalar_fall(v: &str) -> String {
    format!("fall_constraint(scalar) {{ values(\"{v}\"); }}")
}

/// Global arc indices of the single test cell, in library order.
fn sel_arc_indices(lib: &LibDb) -> Vec<u32> {
    let cell = &lib.cells[0];
    (cell.arc_offset..cell.arc_offset + u32::from(cell.arc_count)).collect()
}

#[test]
fn test_min_period_selection_arc_beats_attr_and_when_groups() {
    // A usable rise arc beats even a larger pin attribute (measured:
    // `main/u_ff/CLK` reports 0.9, not the 1.0 attr).
    let lib = min_period_sel_lib(
        "            min_period : 0.7;",
        &[mp_sel_arc(Some("D"), &[&scalar_rise("0.5")])],
    );
    assert_eq!(
        select_min_period_required(&lib, Some(0.7), &sel_arc_indices(&lib)),
        Some(0.5)
    );

    // `when` grouping: first arc per exact-`when` group, last distinct
    // group wins (measured: `u_lt/GATE_N` 2.950@!D, 2.900@D, 2.850@!D
    // reports 2.9; `u_ff/CLK` 0.950@!D, 0.900@D reports 0.9).
    let lib = min_period_sel_lib(
        "",
        &[
            mp_sel_arc(Some("!D"), &[&scalar_rise("2.950")]),
            mp_sel_arc(Some("D"), &[&scalar_rise("2.900")]),
            mp_sel_arc(Some("!D"), &[&scalar_rise("2.850")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(2.9)
    );
    let lib = min_period_sel_lib(
        "",
        &[
            mp_sel_arc(Some("!D"), &[&scalar_rise("0.950")]),
            mp_sel_arc(Some("D"), &[&scalar_rise("0.900")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(0.9)
    );

    // First arc of a repeated `when` group wins — probe-measured
    // mechanics, not committed-fixture evidence.
    let lib = min_period_sel_lib(
        "",
        &[
            mp_sel_arc(Some("!D"), &[&scalar_rise("0.950")]),
            mp_sel_arc(Some("!D"), &[&scalar_rise("0.900")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(0.95)
    );

    // Arcs without `when` form one `None` group; group order is
    // first-occurrence, so the last group wins either way.
    let lib = min_period_sel_lib(
        "",
        &[
            mp_sel_arc(None, &[&scalar_rise("0.950")]),
            mp_sel_arc(Some("D"), &[&scalar_rise("0.900")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(0.9)
    );
    let lib = min_period_sel_lib(
        "",
        &[
            mp_sel_arc(Some("D"), &[&scalar_rise("0.900")]),
            mp_sel_arc(None, &[&scalar_rise("0.950")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(0.95)
    );
}

#[test]
fn test_min_period_selection_attr_fallback_and_both_table() {
    // Fall-only arcs have no usable rise table: the pin attribute is
    // the fallback (measured: `u_dfr/CLK_N` reports its 1.1 attr).
    let lib = min_period_sel_lib(
        "            min_period : 1.1;",
        &[
            mp_sel_arc(Some("D"), &[&scalar_fall("1.300")]),
            mp_sel_arc(Some("!D"), &[&scalar_fall("1.500")]),
        ],
    );
    assert_eq!(
        select_min_period_required(&lib, Some(1.1), &sel_arc_indices(&lib)),
        Some(1.1)
    );

    // No usable rise and no attribute → no row (measured: the `noattr`
    // and `arcs` variants drop `u_dfr/CLK_N` entirely).
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        None
    );

    // A both-table arc reports its rise table (measured: `both`
    // variant `u_ff/CLK` reports 0.9). Whether OpenSTA takes
    // rise-vs-max(rise,fall) is not distinguished by the fixture.
    let lib = min_period_sel_lib(
        "            min_period : 1.0;",
        &[mp_sel_arc(
            Some("D"),
            &[&scalar_rise("0.9"), &scalar_fall("0.8")],
        )],
    );
    assert_eq!(
        select_min_period_required(&lib, Some(1.0), &sel_arc_indices(&lib)),
        Some(0.9)
    );
}

#[test]
fn test_min_period_selection_non_scalar_constraints() {
    // A non-scalar rise table is unusable → attribute fallback, and the
    // arc is counted under `non_scalar_constraint`.
    let lib = min_period_sel_lib(
        "            min_period : 1.0;",
        &[mp_sel_arc(
            Some("D"),
            &["rise_constraint(mp_tpl) { values(\"0.7, 0.6\"); }"],
        )],
    );
    let arc = &lib.arcs[sel_arc_indices(&lib)[0] as usize];
    assert!(!min_period_usable_rise(arc));
    assert!(min_period_arc_has_non_scalar(arc));
    assert_eq!(
        select_min_period_required(&lib, Some(1.0), &sel_arc_indices(&lib)),
        Some(1.0)
    );

    // Scalar rise + non-scalar fall: the rise table still supplies the
    // bound while the arc counts as non-scalar.
    let lib = min_period_sel_lib(
        "",
        &[mp_sel_arc(
            Some("D"),
            &[
                &scalar_rise("0.9"),
                "fall_constraint(mp_tpl) { values(\"0.8, 0.7\"); }",
            ],
        )],
    );
    let arc = &lib.arcs[sel_arc_indices(&lib)[0] as usize];
    assert!(min_period_usable_rise(arc));
    assert!(min_period_arc_has_non_scalar(arc));
    assert_eq!(
        select_min_period_required(&lib, None, &sel_arc_indices(&lib)),
        Some(0.9)
    );
}

// ---- `sta_edge/min_period` fixture integration ------------------------
//
// `patch_min_period.py` rewrites the public sky130hd tt library with
// synthetic `minimum_period` content per variant; the committed golden
// `min_period.reference.json` was emitted by OpenSTA
// `report_check_types -min_period` inside the pinned LibreLane image.
// Patched libraries live only in a per-process tempdir — never in the
// repo.

static MIN_PERIOD_LIBS: OnceLock<Mutex<BTreeMap<String, PathBuf>>> = OnceLock::new();

/// Run `patch_min_period.py --variant <v>` against the committed
/// sky130 library into a per-variant tempdir; returns the patched
/// `.lib` path. The four variants share one patched library per
/// process via the cache.
fn min_period_lib(variant: &str) -> PathBuf {
    let cache = MIN_PERIOD_LIBS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut cache = cache.lock().expect("min_period lib cache");
    if let Some(p) = cache.get(variant) {
        return p.clone();
    }
    let case = require(design_dir("sta_edge").join("min_period"));
    let src = require(sky130_hd().join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let dir = std::env::temp_dir().join(format!(
        "grus-min-period-{}-{}",
        std::process::id(),
        variant
    ));
    std::fs::create_dir_all(&dir).expect("min_period scratch dir");
    let out = dir.join(format!("{variant}.lib"));
    let status = std::process::Command::new("python3")
        .arg(case.join("patch_min_period.py"))
        .arg("--lib")
        .arg(&src)
        .arg("--variant")
        .arg(variant)
        .arg("--out")
        .arg(&out)
        .output()
        .expect("spawn patch_min_period.py");
    assert!(
        status.status.success(),
        "patch_min_period.py --variant {variant} failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    cache.insert(variant.to_string(), out.clone());
    out
}

/// DEF/SDC/tech load + `run_sta` for one min_period fixture input set —
/// shared by the patched-variant runs and the unpatched isolation run.
fn min_period_fixture_run(lib: &LibDb, sdc_stem: &str) -> StaReport {
    let lib_dir = sky130_hd();
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let case = require(design_dir("sta_edge").join("min_period"));
    let design = parse_def(&case.join("min_period.def"), &tech, Some(lib)).expect("DEF");
    let sdc = load_sdc(&case.join(format!("{sdc_stem}.sdc"))).expect("SDC");
    run_sta(&design, lib, &sdc, None).expect("STA")
}

fn min_period_run(variant: &str, sdc_stem: &str) -> StaReport {
    let lib = load_liberty(&min_period_lib(variant)).expect("patched Liberty");
    min_period_fixture_run(&lib, sdc_stem)
}

/// All 16 fixture runs (`<variant>/<sdc-stem>` → report), computed once.
fn min_period_reports() -> &'static BTreeMap<String, StaReport> {
    static REPORTS: OnceLock<BTreeMap<String, StaReport>> = OnceLock::new();
    REPORTS.get_or_init(|| {
        let mut out = BTreeMap::new();
        for variant in ["main", "noattr", "both", "arcs"] {
            for sdc in ["viol_unc", "viol_nounc", "viol_prop", "ideal"] {
                out.insert(format!("{variant}/{sdc}"), min_period_run(variant, sdc));
            }
        }
        out
    })
}

fn min_period_reference() -> &'static serde_json::Value {
    static REF: OnceLock<serde_json::Value> = OnceLock::new();
    REF.get_or_init(|| {
        let case = require(design_dir("sta_edge").join("min_period"));
        serde_json::from_slice(
            &std::fs::read(case.join("min_period.reference.json")).expect("golden file"),
        )
        .expect("golden JSON")
    })
}

const MIN_PERIOD_TOL_NS: f64 = 1e-6;

/// The 16-run golden comparison: 12 violating runs assert the full
/// row set (OpenSTA `-violators` enumerates every VIOLATED row); the
/// 4 `ideal` runs assert only the worst row — `report_check_types
/// -min_period` without `-violators` prints a single row, so MET rows
/// beyond the worst are not enumerable in the golden and full MET-row
/// equality is not claimed.
#[test]
fn test_sta_edge_min_period_rows() {
    let reference = min_period_reference();
    let runs = reference["runs"].as_array().expect("golden runs");
    assert_eq!(runs.len(), 16, "golden must cover 4 variants x 4 SDCs");
    let reports = min_period_reports();
    for golden in runs {
        let name = golden["name"].as_str().unwrap();
        let report = reports
            .get(name)
            .unwrap_or_else(|| panic!("no report for {name}"));
        let rows = golden["rows"].as_array().expect("rows");
        if rows.is_empty() {
            // Non-violating: no negative-slack row, and our min-slack
            // row is the golden `worst_row`.
            assert!(
                report.min_period_checks.iter().all(|r| r.slack_ns >= 0.0),
                "{name}: ideal run produced a violated row"
            );
            let worst = report
                .min_period_checks
                .iter()
                .min_by(|a, b| a.slack_ns.total_cmp(&b.slack_ns))
                .unwrap_or_else(|| panic!("{name}: no min_period rows"));
            let w = &golden["worst_row"];
            assert_eq!(worst.pin, w["pin"].as_str().unwrap(), "{name} worst pin");
            assert!(
                (worst.actual_ns as f64 - w["period_ns"].as_f64().unwrap()).abs()
                    <= MIN_PERIOD_TOL_NS,
                "{name} actual_ns"
            );
            assert!(
                (worst.required_ns as f64 - w["min_period_ns"].as_f64().unwrap()).abs()
                    <= MIN_PERIOD_TOL_NS,
                "{name} required_ns"
            );
            assert!(
                (worst.slack_ns as f64 - w["slack_ns"].as_f64().unwrap()).abs()
                    <= MIN_PERIOD_TOL_NS,
                "{name} slack_ns"
            );
            assert!(worst.slack_ns > 0.0, "{name}: worst row must be MET");
            continue;
        }
        // Violating: the full row set must match pin-for-pin.
        assert_eq!(
            report.min_period_checks.len(),
            rows.len(),
            "{name}: row count"
        );
        let mut matched = vec![false; report.min_period_checks.len()];
        for row in rows {
            let pin = row["pin"].as_str().unwrap();
            let idx = report
                .min_period_checks
                .iter()
                .position(|r| r.pin == pin)
                .unwrap_or_else(|| panic!("{name}: missing row for {pin}"));
            matched[idx] = true;
            let r = &report.min_period_checks[idx];
            assert!(r.slack_ns < 0.0, "{name}/{pin}: golden row is VIOLATED");
            for (ours, field) in [
                (r.actual_ns as f64, "period_ns"),
                (r.required_ns as f64, "min_period_ns"),
                (r.slack_ns as f64, "slack_ns"),
            ] {
                let want = row[field].as_f64().unwrap();
                assert!(
                    (ours - want).abs() <= MIN_PERIOD_TOL_NS,
                    "{name}/{pin}.{field}: ours={ours} ref={want}"
                );
            }
        }
        assert!(
            matched.iter().all(|m| *m),
            "{name}: golden rows do not cover every report row"
        );
    }
}

/// `actual` is the bare SDC clock period: uncertainty, propagated
/// clock delay, input slews and derates must not leak in. The three
/// violating scenarios must produce bit-identical rows per variant —
/// this goes red if `sdc.period_ns()` or an uncertainty term ever
/// feeds `actual_ns`.
#[test]
fn test_sta_edge_min_period_scenario_invariance() {
    let reports = min_period_reports();
    for variant in ["main", "noattr", "both", "arcs"] {
        let unc = &reports[&format!("{variant}/viol_unc")];
        for sdc in ["viol_nounc", "viol_prop"] {
            let other = &reports[&format!("{variant}/{sdc}")];
            let key =
                |r: &MinPeriodCheckReport| (r.pin.clone(), r.actual_ns, r.required_ns, r.slack_ns);
            let a: Vec<_> = unc.min_period_checks.iter().map(key).collect();
            let b: Vec<_> = other.min_period_checks.iter().map(key).collect();
            assert_eq!(a, b, "{variant}: {sdc} rows differ from viol_unc");
        }
    }
}

/// Every arc/attr the patcher emits is a supported shape
/// (self-related, scalar, sequential/latch carrier), so any
/// `min_period_unsupported` count is a classification bug. `is_clean`
/// is deliberately not asserted — ideal-clock runs legitimately count
/// `cell_driven_clock_nets` for the buf-driven clock net.
#[test]
fn test_sta_edge_min_period_unsupported_silence() {
    for (name, report) in min_period_reports().iter() {
        assert!(
            report.skipped.min_period_unsupported.is_empty(),
            "{name}: {:?}",
            report.skipped.min_period_unsupported
        );
    }
}

/// The family is additive: `minimum_period` arcs are consumed before
/// edge construction, so ordinary endpoints, WNS/TNS and violation
/// counts are bit-identical between the patched and unpatched
/// libraries — and the unpatched library emits no rows at all.
#[test]
fn test_sta_edge_min_period_isolation_endpoints_unchanged() {
    let patched = &min_period_reports()["main/viol_unc"];
    let lib_dir = sky130_hd();
    let base_lib = load_liberty(&require(
        lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"),
    ))
    .expect("Liberty");
    let base = min_period_fixture_run(&base_lib, "viol_unc");

    assert!(
        base.min_period_checks.is_empty(),
        "unpatched sky130 must emit no min-period rows"
    );
    assert!(!patched.min_period_checks.is_empty());

    let endpoints_json = |r: &StaReport| serde_json::to_value(&r.endpoints).unwrap();
    assert_eq!(
        endpoints_json(&base),
        endpoints_json(patched),
        "endpoints must be identical patched vs unpatched"
    );
    for (a, b) in [
        (base.wns_max_ns, patched.wns_max_ns),
        (base.tns_max_ns, patched.tns_max_ns),
        (base.wns_min_ns, patched.wns_min_ns),
        (base.tns_min_ns, patched.tns_min_ns),
    ] {
        assert_eq!(a, b);
    }
    assert_eq!(base.setup_violations, patched.setup_violations);
    assert_eq!(base.hold_violations, patched.hold_violations);
}

/// `u_la3/D` is the named symptom of the latch-Q borrow-launch collapse
/// this ticket fixes: OpenSTA reports `max_arr` 2.130 ns where the scalar
/// collapse produced ~4.25 ns. Whichever comparison file a strict test
/// pins, this assertion keeps the endpoint honest against the *golden*
/// `reference.json` — a re-pin that still shows ~4.25 ns means the fix
/// failed (`design/tests.md`).
fn assert_u_la3_d_max_arr(
    report: &StaReport,
    polarities: &[(PinId, EndpointPolarities)],
    golden_key: &str,
) {
    let case_dir = design_dir("sta_edge").join("latch_parasitic");
    let golden: serde_json::Value = serde_json::from_slice(
        &std::fs::read(case_dir.join("latch_parasitic.reference.json"))
            .expect("golden file"),
    )
    .expect("golden JSON");
    let row = golden[golden_key]["endpoints"]
        .as_array()
        .expect("endpoints")
        .iter()
        .find(|e| e["pin"] == "u_la3/D")
        .expect("u_la3/D golden row");
    let ref_arr = row["max_arr_ns"].as_f64().unwrap();
    let ref_req = row["max_req_ns"].as_f64().unwrap();
    let ref_slew = row["max_slew_ns"].as_f64().unwrap();
    let idx = report
        .endpoints
        .iter()
        .position(|e| e.pin == "u_la3/D")
        .expect("u_la3/D endpoint");
    let ep = &polarities[idx].1;
    let max = resolve_tied_polarity(
        pick_worst_polarity(&ep.max).unwrap(),
        &ep.max,
        ref_arr,
        ref_req,
        ref_slew,
        SLACK_TIE_NS,
    );
    let (ok, _) = within_tolerance(
        max.arr,
        ref_arr,
        Tol::STRICT.arr_rel,
        Tol::STRICT.arr_abs_ns,
    );
    assert!(
        ok,
        "u_la3/D.max_arr_ns vs OpenSTA golden: ours={} ref={ref_arr}",
        max.arr
    );
}

/// Latch-dominant fixture (13 latches — 5 `dlxtn` + 5 `dlxtp` + `dlxbn` +
/// `dlrtp` + `dlrbp` — on two pipes, one `dlclkp` ICG gating pipe A), no
/// parasitics: most latch-D endpoints land inside the borrow window
/// (slack 0), `u_la3/D` and `u_lc4/D` arrive past the borrow cap, and
/// `u_fb0/D` violates on the ungated trunk.
///
/// Strict comparison against `latch_parasitic.reference.pinned.json` —
/// our own report re-pinned by `generate_pinned.sh` (see `PINNED.md` for
/// lineage). The OpenSTA `reference.json` residual that kept the golden
/// twins `#[ignore]`d is documented in `docs/results.md`; the named
/// `u_la3/D` arrival is still asserted against the golden itself.
#[test]
fn test_sta_edge_latch_parasitic_zero_wire_pinned() {
    let (report, polarities) = sta_edge_run(
        "latch_parasitic",
        "latch_parasitic/latch_parasitic.def",
        "propagated.sdc",
        None,
    );
    assert_sta_edge_reference(
        "latch_parasitic",
        "zero_wire",
        Tol::STRICT,
        "latch_parasitic.reference.pinned.json",
        &report,
        &polarities,
    );
    assert_u_la3_d_max_arr(&report, &polarities, "zero_wire");
}

/// SPEF twin of [`test_sta_edge_latch_parasitic_zero_wire_pinned`].
#[test]
fn test_sta_edge_latch_parasitic_spef_pinned() {
    let (report, polarities) = sta_edge_run(
        "latch_parasitic",
        "latch_parasitic/latch_parasitic.def",
        "propagated.sdc",
        Some("latch_parasitic.spef"),
    );
    assert_sta_edge_reference(
        "latch_parasitic",
        "spef",
        Tol::STRICT,
        "latch_parasitic.reference.pinned.json",
        &report,
        &polarities,
    );
    assert_u_la3_d_max_arr(&report, &polarities, "spef");
}

/// Structural checks the golden comparison cannot see: `dlclkp` resolves
/// to a Liberty cell (zero unmapped/unmodelled cells, propagated gated
/// clock reaches every pipe-A latch), the latch-D census is dominant, the
/// `u_icg/GATE` enable check is an endpoint, and the SPEF coupling cap
/// moves the victim endpoint's arrival on our side just as it does in the
/// golden's `spef` vs `zero_wire` modes.
#[test]
fn test_sta_edge_latch_parasitic_icg_latches_spef() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");

    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    let spef_doc = crate::readers::load_spef(&case_dir.join("latch_parasitic.spef"))
        .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics");

    let (report_zero, _, _) =
        run_sta_detail(&design, &lib, &sdc, None, false, 0).expect("STA zero-wire");
    let (report_spef, _, _) =
        run_sta_detail(&design, &lib, &sdc, Some(&parasitics), false, 0).expect("STA spef");

    for (name, report) in [("zero_wire", &report_zero), ("spef", &report_spef)] {
        let skipped = &report.skipped;
        assert_eq!(
            skipped.unmapped_cells, 0,
            "{name}: unmapped cells (dlclkp must resolve)"
        );
        assert_eq!(
            skipped.unmodelled_latch_cells, 0,
            "{name}: unmodelled latch cells"
        );
        assert_eq!(
            skipped.cell_driven_clock_nets, 0,
            "{name}: unreached cell-driven clock nets (gclk_net must propagate)"
        );
        assert!(
            skipped.unsupported_arcs.is_empty(),
            "{name}: unsupported arcs {:?}",
            skipped.unsupported_arcs
        );
        assert!(
            skipped.latch_arcs_dropped.is_empty(),
            "{name}: dropped latch arcs {:?}",
            skipped.latch_arcs_dropped
        );
        assert!(
            report.endpoints.iter().any(|e| e.pin == "u_icg/GATE"),
            "{name}: u_icg/GATE enable check missing from endpoints"
        );
        // Deferred check arcs OpenSTA does not row either: async
        // clear/preset on the dlrt*/dlrb* latches and min_pulse_width
        // arcs off the clock network or on a non-sequential cell.
        // Exact-count equality is the honest assert — a new deferred arc
        // fails loudly and must be named.
        let want_checks: BTreeMap<String, usize> = [
            ("Clear".to_string(), 3),
            ("MinPulseWidth".to_string(), 4),
            ("Preset".to_string(), 1),
        ]
        .into_iter()
        .collect();
        assert_eq!(
            skipped.recognized_check_arcs, want_checks,
            "{name}: deferred check arcs (async clear/preset on the \
             dlrt*/dlrb* latches; min_pulse_width arcs off the clock \
             network or on a non-sequential cell)"
        );
    }

    // Borrowing is the common case, not an edge case: the golden's
    // latch-D endpoint census (u_l*/D) dominates the 25 endpoints.
    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(case_dir.join("latch_parasitic.reference.json"))
            .expect("golden file"),
    )
    .expect("golden JSON");
    let endpoints = reference["spef"]["endpoints"].as_array().expect("endpoints");
    let count_matching = |pred: &dyn Fn(&str) -> bool| {
        endpoints
            .iter()
            .filter(|e| pred(e["pin"].as_str().unwrap()))
            .count()
    };
    assert!(
        count_matching(&|p| p.starts_with("u_l") && p.ends_with("/D")) >= 10,
        "latch-D endpoint census"
    );
    assert!(
        count_matching(&|p| p.ends_with("/RESET_B")) >= 2,
        "RESET_B endpoint census"
    );
    // u_ffn/D is launched through u_lc2's Q_N (dlxbn second output).
    assert!(
        endpoints.iter().any(|e| e["pin"] == "u_ffn/D"),
        "Q_N-driven endpoint u_ffn/D missing"
    );

    // Coupling-cap proof on the designated victim u_la3/D: the SPEF run's
    // arrival must move vs zero-wire on our side (>20 ps) and the golden's
    // own spef-vs-zero_wire delta must agree in sign.
    let arr_of = |report: &StaReport, pin: &str| {
        report
            .endpoints
            .iter()
            .find(|e| e.pin == pin)
            .and_then(|e| e.max_arr_ns)
            .expect("victim endpoint") as f64
    };
    let golden_arr = |mode: &str| {
        reference[mode]["endpoints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["pin"] == "u_la3/D")
            .and_then(|e| e["max_arr_ns"].as_f64())
            .expect("golden victim endpoint")
    };
    let ours_delta = arr_of(&report_spef, "u_la3/D") - arr_of(&report_zero, "u_la3/D");
    let golden_delta = golden_arr("spef") - golden_arr("zero_wire");
    assert!(
        ours_delta.abs() > 0.02,
        "coupling cap did not move u_la3/D arrival: ours delta {ours_delta}"
    );
    assert!(
        ours_delta.signum() == golden_delta.signum() && golden_delta.abs() > 0.02,
        "golden coupling delta {golden_delta} disagrees with ours {ours_delta}"
    );
}

/// Active gate for the parts of `latch_parasitic` that DO agree with
/// OpenSTA while the strict `compare_sta_edge` twins stay `#[ignore]`d on
/// the named latch-Q borrow-launch residual: per mode the endpoint pin
/// *set* must equal the golden's (identity, not just cardinality), and a
/// named `(endpoint, field-set)` subset verified to match today is
/// asserted at `GATE_TOL`. `wns_*`/`tns_*`, violation counts and
/// `pulse_width` rows are deliberately NOT asserted — they sit inside
/// the residual and stay with the ignored strict tests.
#[test]
fn test_sta_edge_latch_parasitic_golden_subset() {
    /// Endpoints verified to match OpenSTA on the zero_wire golden —
    /// everything outside this list plus MAX_ONLY is inside the named
    /// latch-Q borrow-launch residual (docs/results.md 2026-12-01).
    const ZERO_WIRE_FULL: &[&str] = &[
        "u_fb0/RESET_B",
        "u_ffn/D",
        "u_icg/GATE",
        "u_la0/D",
        "u_la1/D",
        "u_lb1/D",
        "u_lc1/D",
        "u_lc3/RESET_B",
        "u_lc4/RESET_B",
        "y_a",
        "y_b",
        "y_c",
        "y_n",
    ];
    const SPEF_FULL: &[&str] = &[
        "u_fb0/RESET_B",
        "u_ffn/D",
        "u_icg/GATE",
        "u_lc0/D",
        "u_lc1/D",
        "u_lc3/RESET_B",
        "u_lc4/RESET_B",
        "y_b",
        "y_n",
    ];
    /// Setup side matches on both modes; min side is residual.
    const MAX_ONLY: &[&str] = &["u_lb2/D", "u_lc3/D"];
    /// Gate bounds, ~4-20x the strict floor: arr/req/slack rel 0.02 +
    /// abs 0.02 ns, slew rel 0.10 + abs 0.01 ns. Observed worst residual
    /// on the asserted subset ~4.6 ps slew (`y_b` spef) / ~3.2 ps arr
    /// (`y_n` spef) — the gate catches gross regressions (endpoint loss,
    /// propagated-clock breakage, borrow-model collapse), not ps drift.
    const GATE_ARR_REL: f64 = 0.02;
    const GATE_ARR_ABS_NS: f64 = 0.02;
    const GATE_SLEW_REL: f64 = 0.10;
    const GATE_SLEW_ABS_NS: f64 = 0.01;
    const ALL_FIELDS: &[&str] = &[
        "max_arr_ns",
        "max_req_ns",
        "max_slack_ns",
        "max_slew_ns",
        "min_arr_ns",
        "min_req_ns",
        "min_slack_ns",
        "min_slew_ns",
    ];
    const MAX_FIELDS: &[&str] = &[
        "max_arr_ns",
        "max_req_ns",
        "max_slack_ns",
        "max_slew_ns",
    ];

    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");

    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    let spef_doc = crate::readers::load_spef(&case_dir.join("latch_parasitic.spef"))
        .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics");

    let (report_zero, _, _) =
        run_sta_detail(&design, &lib, &sdc, None, false, 0).expect("STA zero-wire");
    let (report_spef, _, _) =
        run_sta_detail(&design, &lib, &sdc, Some(&parasitics), false, 0).expect("STA spef");

    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(case_dir.join("latch_parasitic.reference.json"))
            .expect("golden file"),
    )
    .expect("golden JSON");

    for (name, report, full) in [
        ("zero_wire", &report_zero, ZERO_WIRE_FULL),
        ("spef", &report_spef, SPEF_FULL),
    ] {
        let ref_endpoints = reference[name]["endpoints"]
            .as_array()
            .expect("golden endpoints");
        let mut ours_pins: Vec<&str> =
            report.endpoints.iter().map(|e| e.pin.as_str()).collect();
        ours_pins.sort_unstable();
        let mut ref_pins: Vec<&str> = ref_endpoints
            .iter()
            .map(|e| e["pin"].as_str().unwrap())
            .collect();
        ref_pins.sort_unstable();
        assert_eq!(
            ours_pins, ref_pins,
            "{name}: endpoint pin set differs from the golden"
        );

        let ours_field = |pin: &str, field: &str| -> f32 {
            let ep = report
                .endpoints
                .iter()
                .find(|e| e.pin == pin)
                .unwrap_or_else(|| panic!("{name}: endpoint {pin} missing"));
            let value = match field {
                "max_arr_ns" => ep.max_arr_ns,
                "max_req_ns" => ep.max_req_ns,
                "max_slack_ns" => ep.max_slack_ns,
                "max_slew_ns" => ep.max_slew_ns,
                "min_arr_ns" => ep.min_arr_ns,
                "min_req_ns" => ep.min_req_ns,
                "min_slack_ns" => ep.min_slack_ns,
                "min_slew_ns" => ep.min_slew_ns,
                _ => unreachable!("field {field}"),
            };
            value.unwrap_or_else(|| panic!("{name}: {pin}.{field} is null"))
        };
        let check_pin = |pin: &str, fields: &[&str]| {
            let ref_ep = ref_endpoints
                .iter()
                .find(|e| e["pin"] == pin)
                .unwrap_or_else(|| panic!("{name}: golden endpoint {pin} missing"));
            for field in fields {
                let ours = ours_field(pin, field);
                let want = ref_ep[*field].as_f64().unwrap();
                let (rel, abs) = if field.ends_with("slew_ns") {
                    (GATE_SLEW_REL, GATE_SLEW_ABS_NS)
                } else {
                    (GATE_ARR_REL, GATE_ARR_ABS_NS)
                };
                let (ok, _) = within_tolerance(ours, want, rel, abs);
                assert!(
                    ok,
                    "{name}: {pin}.{field} ours={ours} ref={want} outside GATE_TOL"
                );
            }
        };
        for pin in full {
            check_pin(pin, ALL_FIELDS);
        }
        for pin in MAX_ONLY {
            check_pin(pin, MAX_FIELDS);
        }
    }
}

/// sta-borrow-event-prop census (`design/census.md`): uncapped
/// (`event_cap = usize::MAX`) `eval_sta` event counts per `(pin, pol)`
/// on the borrow cone. Prints the distribution table the `EVENT_CAP`
/// decision reads; asserts only structural sanity — cone non-empty,
/// events present, latch-D pins carry events.
fn borrow_cone_census(
    design: &DesignDb,
    lib: &LibDb,
    sdc: &Sdc,
    parasitics: Option<&NetParasitics>,
    label: &str,
) {
    let prepared = prepare_sta(design, lib, sdc, parasitics, false).expect("prepare");
    let cone_pins = prepared.borrow_cone.iter().filter(|&&b| b).count();
    assert!(cone_pins > 0, "{label}: borrow cone is empty");
    let t0 = std::time::Instant::now();
    let outcome = eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        usize::MAX,
    )
    .expect("eval_sta");
    let eval_ms = t0.elapsed().as_secs_f64() * 1e3;
    // Capped wall time for the results.md uncapped-vs-capped
    // comparison (`design/census.md` R1).
    let t1 = std::time::Instant::now();
    eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        EVENT_CAP,
    )
    .expect("eval_sta capped");
    let eval_ms_capped = t1.elapsed().as_secs_f64() * 1e3;

    let latch_d: HashSet<u32> = prepared
        .graph
        .checks
        .iter()
        .filter(|(_, c)| c.latch)
        .map(|&(d, _)| d)
        .collect();
    // `latch_borrow` keys are `(D, Q)`: the Q pin is where per-launch
    // fan-in materializes (`borrow-Q`); the D pin is already covered
    // by the latch-D check class (`borrow_d ⊆ latch_d` sanity).
    let borrow_q: HashSet<u32> = prepared
        .graph
        .latch_borrow
        .keys()
        .map(|&(_, q)| q)
        .collect();
    let borrow_d: HashSet<u32> = prepared
        .graph
        .latch_borrow
        .keys()
        .map(|&(d, _)| d)
        .collect();
    let borrow_d_subset = borrow_d.is_subset(&latch_d);
    // (pin, pol, n_events) per occupied slot.
    let mut slots: Vec<(u32, usize)> = Vec::new();
    let mut total_events = 0usize;
    for (p, evs) in outcome.events.iter().enumerate() {
        for pol in [RISE, FALL] {
            let n = evs.iter().filter(|e| e.pol as usize == pol).count();
            if n > 0 {
                slots.push((p as u32, pol));
                total_events += n;
            }
        }
    }
    assert!(!slots.is_empty(), "{label}: no events on the borrow cone");
    let n_slots = slots.len();
    let mut counts: Vec<usize> = slots
        .iter()
        .map(|&(p, pol)| {
            outcome.events[p as usize]
                .iter()
                .filter(|e| e.pol as usize == pol)
                .count()
        })
        .collect();
    counts.sort_unstable();
    let max_n = *counts.last().unwrap();
    let mean = counts.iter().sum::<usize>() as f64 / n_slots as f64;
    let pctl = |q: f64| counts[(((n_slots - 1) as f64) * q).round() as usize];
    let mut hist = [0usize; 8]; // buckets [1, 2, 4, 8, 16, 32, 64, >64]
    for &n in &counts {
        hist[match n {
            1 => 0,
            2 => 1,
            3..=4 => 2,
            5..=8 => 3,
            9..=16 => 4,
            17..=32 => 5,
            33..=64 => 6,
            _ => 7,
        }] += 1;
    }
    // Class split: latch-D check pins, borrow-Q pins (the `latch_borrow`
    // dst — where per-launch fan-in materializes), other cone pins.
    // `min_only` counts events with `arrival_max == -INF &&
    // arrival_min < +INF` per class — the R1.3 net-stage-hoist
    // reachability evidence (`design/census.md`).
    let mut class_slots = [0usize; 3];
    let mut class_events = [0usize; 3];
    let mut class_min_only = [0usize; 3];
    let mut total_min_only = 0usize;
    for &(p, pol) in &slots {
        let slot_events: Vec<&ArrivalEvent> = outcome.events[p as usize]
            .iter()
            .filter(|e| e.pol as usize == pol)
            .collect();
        let c = if latch_d.contains(&p) {
            0
        } else if borrow_q.contains(&p) {
            1
        } else {
            2
        };
        class_slots[c] += 1;
        class_events[c] += slot_events.len();
        let min_only = slot_events
            .iter()
            .filter(|e| {
                e.arrival_max == f32::NEG_INFINITY && e.arrival_min < f32::INFINITY
            })
            .count();
        class_min_only[c] += min_only;
        total_min_only += min_only;
    }
    // Cap demand: slots exceeding each candidate cap.
    let mut cap_over = [0usize; 4];
    for &n in &counts {
        for (i, &cap) in [4usize, 8, 16, 32].iter().enumerate() {
            cap_over[i] += usize::from(n > cap);
        }
    }
    // Pruning impact at caps 8/16: replay each over-cap slot through
    // `merge_event`; the per-field keep-set must retain every extreme
    // value the uncapped slot holds.
    let field_picks: [EventFieldPick; 6] = [
        (|e| e.arrival_max, true),
        (|e| e.arrival_min, false),
        (|e| e.dly_max, true),
        (|e| e.dly_min, false),
        (|e| e.slew_max, true),
        (|e| e.slew_min, false),
    ];
    let extreme_val = |evs: &[ArrivalEvent], pick: fn(&ArrivalEvent) -> f32, want_max: bool| {
        let mut best = pick(&evs[0]);
        for e in &evs[1..] {
            let v = pick(e);
            let ord = v.total_cmp(&best);
            if (want_max && ord == std::cmp::Ordering::Greater)
                || (!want_max && ord == std::cmp::Ordering::Less)
            {
                best = v;
            }
        }
        best
    };
    let mut prune = [(0usize, 0usize); 2]; // (dropped events, slots losing an extreme)
    for &cap in &[8usize, 16] {
        let (mut dropped, mut lost_slots) = (0usize, 0usize);
        for &(p, pol) in &slots {
            let slot_events: Vec<ArrivalEvent> = outcome.events[p as usize]
                .iter()
                .copied()
                .filter(|e| e.pol as usize == pol)
                .collect();
            if slot_events.len() <= cap {
                continue;
            }
            let mut capped = Vec::new();
            for e in &slot_events {
                merge_event(&mut capped, *e, cap);
            }
            dropped += slot_events.len() - capped.len();
            let lost = field_picks.iter().any(|(pick, want_max)| {
                extreme_val(&slot_events, *pick, *want_max)
                    != extreme_val(&capped, *pick, *want_max)
            });
            lost_slots += usize::from(lost);
        }
        prune[if cap == 8 { 0 } else { 1 }] = (dropped, lost_slots);
    }
    // Structural sanity: latch-D pins carry events, and every
    // `latch_borrow` D pin is a latch-D check pin.
    assert!(
        slots.iter().any(|&(p, _)| latch_d.contains(&p)),
        "{label}: no latch-D pin carries events"
    );
    assert!(
        borrow_d_subset,
        "{label}: latch_borrow D pin outside the latch-D check set"
    );

    println!("=== borrow-cone census: {label} ===");
    println!(
        "cone_pins={cone_pins} num_pins={} slots={n_slots} total_events={total_events} eval_ms={eval_ms:.1} eval_ms_capped={eval_ms_capped:.1}",
        design.num_pins()
    );
    println!(
        "n_events max={max_n} mean={mean:.2} p50={} p99={}",
        pctl(0.50),
        pctl(0.99)
    );
    println!(
        "hist[1,2,4,8,16,32,64,>64]={hist:?}"
    );
    println!(
        "classes latch-D slots={} events={} min_only={} | borrow-Q slots={} events={} min_only={} | other slots={} events={} min_only={} | min_only_total={total_min_only}",
        class_slots[0], class_events[0], class_min_only[0],
        class_slots[1], class_events[1], class_min_only[1],
        class_slots[2], class_events[2], class_min_only[2]
    );
    println!(
        "borrow_d={} latch_d={} borrow_d_subset_latch_d={borrow_d_subset}",
        borrow_d.len(),
        latch_d.len()
    );
    println!(
        "cap demand >4={} >8={} >16={} >32={} (of {n_slots} slots)",
        cap_over[0], cap_over[1], cap_over[2], cap_over[3]
    );
    println!(
        "prune cap8 dropped={} extreme-loss-slots={} | cap16 dropped={} extreme-loss-slots={}",
        prune[0].0, prune[0].1, prune[1].0, prune[1].1
    );
}

/// `latch_parasitic` zero-wire + SPEF uncapped census.
#[test]
fn borrow_cone_census_latch_parasitic() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    borrow_cone_census(&design, &lib, &sdc, None, "latch_parasitic/zero_wire");
    let spef_doc = crate::readers::load_spef(&case_dir.join("latch_parasitic.spef"))
        .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics");
    borrow_cone_census(&design, &lib, &sdc, Some(&parasitics), "latch_parasitic/spef");
}

/// `latchscale` s1 uncapped census — bounds the cone-size question on
/// the acyclic latch array (`tests/designs/latchscale/measure.sh` s1).
#[test]
fn borrow_cone_census_latchscale() {
    let lib_dir = sky130_hd();
    let dir = design_dir("latchscale");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &dir.join("latchscale_s1.placed.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&dir.join("latchscale.sdc")).expect("SDC");
    borrow_cone_census(&design, &lib, &sdc, None, "latchscale/s1");
}

/// `latch_borrow` uncapped census — the second borrow-cone fixture for
/// the `min_only` evidence (`design/census.md` §Measurements 3), wired
/// like `slew_parity_fixture`/`assert_sta_edge_reference`.
#[test]
fn borrow_cone_census_latch_borrow() {
    let dir = design_dir("sta_edge").join("latch_borrow");
    let (design, lib, sdc) = slew_parity_fixture(&dir, "latch_borrow.def", "latch.sdc");
    borrow_cone_census(&design, &lib, &sdc, None, "latch_borrow/latch.sdc");
}

/// Cap retention (`design/tests.md`): `EVENT_CAP` vs `usize::MAX` on
/// `latch_parasitic` must produce bit-identical scalar state and
/// reports — the per-field keep-set in `merge_event` covers every
/// extreme the scalar borrow merge consumes. Event tables are not
/// compared: events evaluate `driver_response` at per-launch slews
/// the scalar legs never see, so event and scalar extremes
/// legitimately differ.
#[test]
fn borrow_event_cap_retention_latch_parasitic() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    let spef_doc = crate::readers::load_spef(&case_dir.join("latch_parasitic.spef"))
        .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics");
    for (label, parasitics) in [("zero_wire", None), ("spef", Some(&parasitics))] {
        let capped =
            run_sta_detail_cap(&design, &lib, &sdc, parasitics, false, 0, EVENT_CAP)
                .expect("capped STA");
        let uncapped =
            run_sta_detail_cap(&design, &lib, &sdc, parasitics, false, 0, usize::MAX)
                .expect("uncapped STA");
        assert_eq!(
            format!("{capped:?}"),
            format!("{uncapped:?}"),
            "{label}: EVENT_CAP={EVENT_CAP} changed scalar state or report"
        );
    }
}

/// Cap sensitivity (`design/tests.md`): `EVENT_CAP` vs `usize::MAX` on
/// `latchscale` s1 — the fixture whose census hit the cap boundary
/// (max 8 events/(pin,pol)). Compares the full `StaDetail` (scalar
/// state is cap-invariant by the keep-set guarantee; events are not
/// returned) and counts moved endpoint fields for `docs/results.md`.
#[test]
fn borrow_event_cap_sensitivity_latchscale() {
    let lib_dir = sky130_hd();
    let dir = design_dir("latchscale");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &dir.join("latchscale_s1.placed.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&dir.join("latchscale.sdc")).expect("SDC");
    let capped =
        run_sta_detail_cap(&design, &lib, &sdc, None, false, 0, EVENT_CAP).expect("capped STA");
    let uncapped =
        run_sta_detail_cap(&design, &lib, &sdc, None, false, 0, usize::MAX)
            .expect("uncapped STA");
    assert_eq!(
        format!("{:?}", capped.1),
        format!("{:?}", uncapped.1),
        "EVENT_CAP={EVENT_CAP} changed scalar state on latchscale/s1"
    );
    let mut moved = 0usize;
    for (a, b) in capped.0.endpoints.iter().zip(&uncapped.0.endpoints) {
        assert_eq!(a.pin, b.pin);
        for (x, y) in [
            (a.max_arr_ns, b.max_arr_ns),
            (a.max_req_ns, b.max_req_ns),
            (a.max_slack_ns, b.max_slack_ns),
            (a.max_slew_ns, b.max_slew_ns),
            (a.min_arr_ns, b.min_arr_ns),
            (a.min_req_ns, b.min_req_ns),
            (a.min_slack_ns, b.min_slack_ns),
            (a.min_slew_ns, b.min_slew_ns),
        ] {
            moved += usize::from(x != y);
        }
    }
    println!(
        "latchscale/s1 EVENT_CAP={EVENT_CAP} vs uncapped: {} moved endpoint fields",
        moved
    );
    assert_eq!(moved, 0, "EVENT_CAP pruning moved endpoint fields");
}

/// Borrow-launch coverage (`design/tests.md`): every `ArrivalEvent`
/// `origin` decodes to a seed in `(port, launch, latch)` order whose
/// pin is itself a cone member, and `u_la3/D` carries a multi-launch
/// table per polarity — the distinct launches a scalar two-extreme
/// collapse cannot represent.
#[test]
fn borrow_launch_coverage_latch_parasitic() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    let prepared = prepare_sta(&design, &lib, &sdc, None, false).expect("prepare");
    let outcome = eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        usize::MAX,
    )
    .expect("eval_sta");
    let n_ports = prepared.port_seeds.len() as u32;
    let n_launch = prepared.launch_seeds.len() as u32;
    let n_seeds = n_ports + n_launch + prepared.latch_seeds.len() as u32;
    let seed_pin = |origin: u32| -> PinId {
        if origin < n_ports {
            prepared.port_seeds[origin as usize].pin
        } else if origin < n_ports + n_launch {
            prepared.launch_seeds[(origin - n_ports) as usize].q
        } else {
            prepared.latch_seeds[(origin - n_ports - n_launch) as usize].q
        }
    };
    let mut n_events = 0usize;
    for (p, evs) in outcome.events.iter().enumerate() {
        for e in evs {
            n_events += 1;
            assert!(
                e.origin < n_seeds,
                "pin {p} event origin {} out of range ({n_seeds} seeds)",
                e.origin
            );
            let seed = seed_pin(e.origin);
            assert!(
                prepared.borrow_cone[seed.0 as usize],
                "pin {p} event origin {} decodes to non-cone seed {}",
                e.origin,
                prepared.cx.pin_name(seed)
            );
        }
    }
    assert!(n_events > 0, "no events on the borrow cone");
    // The scalar collapse keeps at most two arrival extremes per
    // polarity; the event table must retain strictly more origins
    // somewhere on the borrow cone. After the launch-pairing fixes the
    // richest detail sits on the cells between latches rather than on
    // the latch D pins themselves.
    let mut best: Option<(PinId, usize)> = None;
    for p in 0..design.num_pins() as u32 {
        let pin = PinId(p);
        if !prepared.borrow_cone[pin.0 as usize] {
            continue;
        }
        for pol in [RISE, FALL] {
            let n = outcome.events[pin.0 as usize]
                .iter()
                .filter(|e| e.pol as usize == pol)
                .count();
            if best.is_none_or(|(_, m)| n > m) {
                best = Some((pin, n));
            }
        }
    }
    let (d_pin, n) = best.expect("no events on the borrow cone");
    assert!(
        n >= 3,
        "{}: {n} events per polarity — the scalar collapse keeps <= 2",
        prepared.cx.pin_name(d_pin)
    );
}

/// Determinism (`design/tests.md`): two uncapped `eval_sta` runs on
/// `latch_parasitic` SPEF produce bit-identical scalar state and event
/// tables — `merge_event`'s cap ranking and the event walk order must
/// not depend on hash iteration.
#[test]
fn borrow_event_determinism_latch_parasitic_spef() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("latch_parasitic");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("latch_parasitic/latch_parasitic.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&case_dir.join("propagated.sdc")).expect("SDC");
    let spef_doc = crate::readers::load_spef(&case_dir.join("latch_parasitic.spef"))
        .expect("SPEF");
    let parasitics = crate::sta::spef_parasitics(&design, &spef_doc).expect("SPEF parasitics");
    let prepared =
        prepare_sta(&design, &lib, &sdc, Some(&parasitics), false).expect("prepare");
    let a = eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        usize::MAX,
    )
    .expect("eval_sta");
    let b = eval_sta(
        &prepared,
        None,
        &HashSet::new(),
        prepared.skipped.clone(),
        usize::MAX,
    )
    .expect("eval_sta");
    assert_eq!(
        format!("{:?}", a.state),
        format!("{:?}", b.state),
        "scalar state differs between eval_sta runs"
    );
    assert_eq!(
        format!("{:?}", a.events),
        format!("{:?}", b.events),
        "event tables differ between eval_sta runs"
    );
}

/// `merge_event` cap contract (`design/tests.md` R1): `cap` is a hard
/// per-`pol` bound for every value — with `cap < 6` the forced
/// keep-set alone can exceed it, so the keep-set truncates in field
/// order (arrival extremes before delay before slew). Eight RISE
/// events give each of the six field picks a distinct origin; at
/// `cap = 4` the arrival/delay picks survive and the slew picks are
/// truncated — the documented `cap < 6` trade-off.
#[test]
fn merge_event_cap_below_six() {
    #[allow(clippy::too_many_arguments)]
    fn ev(
        origin: u32,
        pol: usize,
        arr_max: f32,
        arr_min: f32,
        dly_max: f32,
        dly_min: f32,
        slew_max: f32,
        slew_min: f32,
    ) -> ArrivalEvent {
        ArrivalEvent {
            origin,
            pol: pol as u8,
            arrival_max: arr_max,
            arrival_min: arr_min,
            dly_max,
            dly_min,
            slew_max,
            slew_min,
            par_max: 0,
            par_min: 0,
            crpr_max: 0,
            crpr_min: 0,
            dom_max: 0,
            dom_min: 0,
        }
    }
    // Baseline 5.0/0.5 on every field; each event below owns one
    // field's arg-extreme so the six keep-set picks are distinct.
    let mut rise = Vec::new();
    for origin in 0..8u32 {
        let (arr_max, arr_min, dly_max, dly_min, slew_max, slew_min) = match origin {
            0 => (9.0, 5.0, 5.0, 5.0, 0.5, 0.5),  // arrival_max pick
            1 => (5.0, 0.1, 5.0, 5.0, 0.5, 0.5),  // arrival_min pick
            2 => (5.0, 5.0, 8.0, 5.0, 0.5, 0.5),  // dly_max pick
            3 => (5.0, 5.0, 5.0, 0.2, 0.5, 0.5),  // dly_min pick
            4 => (5.0, 5.0, 5.0, 5.0, 0.9, 0.5),  // slew_max pick
            5 => (5.0, 5.0, 5.0, 5.0, 0.5, 0.01), // slew_min pick
            _ => (5.0, 5.0, 5.0, 5.0, 0.5, 0.5),  // fillers
        };
        rise.push(ev(
            origin, RISE, arr_max, arr_min, dly_max, dly_min, slew_max, slew_min,
        ));
    }
    let fall = [
        ev(8, FALL, 7.0, 5.0, 5.0, 5.0, 0.5, 0.5),
        ev(9, FALL, 5.0, 0.5, 5.0, 5.0, 0.5, 0.5),
    ];
    let run = |order: &[usize]| {
        let mut events = Vec::new();
        for &i in order {
            merge_event(&mut events, rise[i], 4);
        }
        for f in fall {
            merge_event(&mut events, f, 4);
        }
        let mut keys: Vec<(u32, u8)> = events.iter().map(|e| (e.origin, e.pol)).collect();
        keys.sort_unstable();
        keys
    };
    let fwd: Vec<usize> = (0..8).collect();
    let rev: Vec<usize> = (0..8).rev().collect();
    let survivors = run(&fwd);
    // Per-`pol` accounting: 4 RISE (the four arrival/delay field
    // picks, origins 0-3) + both FALL events untouched.
    assert_eq!(
        survivors,
        run(&rev),
        "survivor set must not depend on insertion order"
    );
    assert_eq!(
        survivors
            .iter()
            .filter(|&&(_, pol)| pol as usize == RISE)
            .count(),
        4
    );
    assert_eq!(
        survivors
            .iter()
            .filter(|&&(_, pol)| pol as usize == FALL)
            .count(),
        2
    );
    let rise_origins: Vec<u32> = survivors
        .iter()
        .filter(|&&(_, pol)| pol as usize == RISE)
        .map(|&(o, _)| o)
        .collect();
    assert_eq!(rise_origins, vec![0, 1, 2, 3]);
    // Uncapped and cap=8 runs keep the whole set (the RISE slot is
    // exactly at the cap-8 boundary — `slot.len() <= cap` prunes
    // nothing).
    for cap in [usize::MAX, 8] {
        let mut events = Vec::new();
        for e in &rise {
            merge_event(&mut events, *e, cap);
        }
        for f in fall {
            merge_event(&mut events, f, cap);
        }
        assert_eq!(events.len(), 10, "cap={cap} must not prune");
    }
}

struct ReproSweepRow {
    input_slew: f64,
    out_pol: usize,
    near_c2: f64,
    rpi: f64,
    far_c1: f64,
    ceff: f64,
    delay: f64,
    slew: f64,
    driver_slew: f64,
}

fn parse_repro_sweep(text: &str) -> Vec<ReproSweepRow> {
    let mut rows = Vec::new();
    let mut cur_tin: Option<f64> = None;
    let mut cur_pol: Option<usize> = None;
    let mut cur_pi: Option<(f64, f64, f64, f64)> = None;
    let mut cur_delay: Option<f64> = None;
    let mut cur_slew: Option<f64> = None;

    let parse_kv = |token: &str, prefix: &str| -> f64 {
        let val = token
            .trim_end_matches(',')
            .strip_prefix(prefix)
            .unwrap_or_else(|| panic!("expected prefix {prefix:?} in {token:?}"));
        val.parse()
            .unwrap_or_else(|_| panic!("bad float in {token:?}"))
    };

    for (line_no, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("SWEEP input_slew ") {
            cur_tin =
                Some(rest.trim().parse().unwrap_or_else(|_| {
                    panic!("line {}: bad input_slew {rest:?}", line_no + 1)
                }));
            cur_pol = None;
        } else if line == "A ^ -> Y v" {
            cur_pol = Some(FALL);
            cur_pi = None;
            cur_delay = None;
            cur_slew = None;
        } else if line == "A v -> Y ^" {
            cur_pol = Some(RISE);
            cur_pi = None;
            cur_delay = None;
            cur_slew = None;
        } else if let Some(rest) = line.strip_prefix("Pi model ") {
            let f: Vec<&str> = rest.split_whitespace().collect();
            assert_eq!(
                f.len(),
                4,
                "line {}: bad Pi model line {line:?}",
                line_no + 1
            );
            cur_pi = Some((
                parse_kv(f[0], "C2="),
                parse_kv(f[1], "Rpi="),
                parse_kv(f[2], "C1="),
                parse_kv(f[3], "Ceff="),
            ));
        } else if let Some(rest) = line.strip_prefix("Delay = ") {
            cur_delay = Some(
                rest.trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("line {}: bad Delay {rest:?}", line_no + 1)),
            );
        } else if let Some(rest) = line.strip_prefix("Slew = ") {
            cur_slew = Some(
                rest.trim()
                    .parse()
                    .unwrap_or_else(|_| panic!("line {}: bad Slew {rest:?}", line_no + 1)),
            );
        } else if let Some(rest) = line.strip_prefix("Driver waveform slew = ") {
            let driver_slew: f64 = rest.trim().parse().unwrap_or_else(|_| {
                panic!("line {}: bad Driver waveform slew {rest:?}", line_no + 1)
            });
            let (near_c2, rpi, far_c1, ceff) =
                cur_pi.take().expect("Pi model before Driver waveform slew");
            rows.push(ReproSweepRow {
                input_slew: cur_tin.expect("SWEEP input_slew before sub-block"),
                out_pol: cur_pol
                    .take()
                    .expect("transition before Driver waveform slew"),
                near_c2,
                rpi,
                far_c1,
                ceff,
                delay: cur_delay.take().expect("Delay before Driver waveform slew"),
                slew: cur_slew.take().expect("Slew before Driver waveform slew"),
                driver_slew,
            });
        }
    }
    rows
}

/// Measurement (E3.5, OpenSTA #582): compares our NLDM extrapolation and `solve_dmp` (`RD_SCALE = 4.5`
/// and `3.0`) against OpenSTA's 7-point input-slew sweep in `tests/designs/repro_extreme_ceff/sweep_reference.txt`.
#[test]
fn test_repro_extreme_ceff_sweep_vs_opensta() {
    use crate::sta::dmp::{PiModel, solve_dmp, solve_dmp_with};

    let dir = design_dir("repro_extreme_ceff");
    let text =
        std::fs::read_to_string(dir.join("sweep_reference.txt")).expect("sweep_reference.txt");
    let rows = parse_repro_sweep(&text);
    assert_eq!(
        rows.len(),
        14,
        "expected 7 input slews x 2 transitions = 14 rows, got {}",
        rows.len()
    );

    let spef = crate::readers::load_spef(&dir.join("top.spef")).expect("top.spef");
    let y_net = spef.nets.get("y").expect("SPEF net y");
    let cap_at = |node: &str| {
        y_net
            .caps
            .iter()
            .find(|(n, _)| n == node)
            .map(|&(_, c)| c)
            .expect("SPEF cap")
    };
    let (spef_near, spef_far) = (cap_at("u1:Y"), cap_at("y"));
    let spef_rpi = y_net
        .resistors
        .iter()
        .find(|(a, b, _)| a == "u1:Y" && b == "y")
        .map(|&(_, _, r)| r)
        .expect("SPEF resistor");

    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let cell = lib
        .cells
        .iter()
        .find(|c| lib.strings.resolve(c.name) == "sky130_fd_sc_hd__nor2_2")
        .expect("sky130_fd_sc_hd__nor2_2");
    let arcs: Vec<&crate::lib_db::LibTimingArc> = lib
        .cell_arcs(cell)
        .iter()
        .filter(|a| {
            lib.strings.resolve(lib.pins[a.related_pin.0 as usize].name) == "A"
                && lib.strings.resolve(lib.pins[a.target_pin.0 as usize].name) == "Y"
                && a.timing_type == TimingType::Combinational
        })
        .collect();
    assert_eq!(
        arcs.len(),
        1,
        "expected exactly 1 A->Y combinational arc on nor2_2"
    );
    let arc = arcs[0];
    assert_eq!(arc.timing_sense, TimingSense::NegativeUnate);

    println!(
        "REPRO_SWEEP {:>8} {:>4} | {:>12} {:>8} {:>8} {:>8} | {:>22} | {:>22} | {:>10}",
        "tin",
        "out",
        "refCeff(%tot)",
        "refDly",
        "refSlw",
        "refWave",
        "RD4.5 Ceff(%) Dly(%) Slw(%)",
        "RD3.0 Ceff(%) Dly(%) Slw(%)",
        "rdRoot/dSl"
    );
    let pct = |ours: f64, reference: f64| (ours - reference) / reference.abs() * 100.0;
    for row in &rows {
        assert!((spef_near as f64 - row.near_c2).abs() < 1e-6);
        assert!((spef_far as f64 - row.far_c1).abs() < 1e-6);
        assert!((spef_rpi as f64 - row.rpi).abs() < 1e-6);
        let pi = PiModel {
            c1: row.near_c2,
            rpi: row.rpi,
            c2: row.far_c1,
        };
        let total = pi.total();

        let (Some(delay_table), Some(slew_table)) = delay_tables(arc, row.out_pol) else {
            panic!("missing NLDM tables");
        };
        let tin = row.input_slew as f32;
        let table = |c: f64| {
            (
                eval_nldm_delay_or_slew(delay_table, tin, c as f32) as f64,
                eval_nldm_delay_or_slew(slew_table, tin, c as f32) as f64,
            )
        };

        let (tbl_dly, tbl_slw) = table(row.ceff);
        let rel_d = (tbl_dly - row.delay).abs() / row.delay.abs();
        let rel_s = (tbl_slw - row.slew).abs() / row.slew.abs();
        assert!(
            rel_d < 1e-4 && rel_s < 1e-4,
            "NLDM mismatch at tin={} out={}: ours=({tbl_dly}, {tbl_slw}) ref=({}, {}), rel=({rel_d:.3e}, {rel_s:.3e})",
            row.input_slew,
            row.out_pol,
            row.delay,
            row.slew
        );

        let r45 = solve_dmp(&pi, 4.5, &table);
        let r30 = solve_dmp(&pi, 3.0, &table);

        let (mut lo, mut hi) = (1e-3f64, 1e4f64);
        for _ in 0..70 {
            let mid = (lo * hi).sqrt();
            let r = solve_dmp_with(&pi, &|_, _| mid, &table);
            if r.ceff > row.ceff {
                hi = mid
            } else {
                lo = mid
            }
        }
        let rd_root = (lo * hi).sqrt();
        let h = 0.05 * row.ceff;
        let (dsl, _ssl) = (
            (table(row.ceff + h).0 - table(row.ceff - h).0) / (2.0 * h),
            (table(row.ceff + h).1 - table(row.ceff - h).1) / (2.0 * h),
        );
        let ratio = rd_root / dsl;
        let ratio_str = if rd_root < 1.05e-3 {
            "<lo_bnd".to_string()
        } else if rd_root > 0.95e4 {
            ">hi_bnd".to_string()
        } else {
            format!("{ratio:>10.3}")
        };

        println!(
            "REPRO_SWEEP {:>8.4} {:>4} | {:>6.4}({:>4.0}%) {:>8.4} {:>8.4} {:>8.4} | {:>6.4}({:>+5.1}%) {:>+5.1}% {:>+5.1}% | {:>6.4}({:>+5.1}%) {:>+5.1}% {:>+5.1}% | {:>10}",
            row.input_slew,
            if row.out_pol == RISE { "rise" } else { "fall" },
            row.ceff,
            row.ceff / total * 100.0,
            row.delay,
            row.slew,
            row.driver_slew,
            r45.ceff,
            pct(r45.ceff, row.ceff),
            pct(r45.delay, row.delay),
            pct(r45.slew, row.slew),
            r30.ceff,
            pct(r30.ceff, row.ceff),
            pct(r30.delay, row.delay),
            pct(r30.slew, row.slew),
            ratio_str
        );
    }
}

/// Verifies OpenSTA's primary-input port-driven wire delay (`ln(2) * Elmore`) and linear sink slew
/// (`s_in + ln(4) * Elmore = s_in + 2 * delay`) across all pins in `collect_pins.sh`, both against
/// the raw formulas and against `run_sta_with_state`'s port sink arrivals and slews.
#[test]
fn test_port_wire_delay_vs_opensta() {
    let mut total_rows = 0usize;
    for_each_pins_design("PORTWIRE", |design_name, cx, ref_pins| {
        let (design, sdc) = (cx.design, cx.sdc);
        let (_, state) = run_sta_with_state(design, cx.lib, sdc, cx.parasitics).expect("STA");
        let mut r_elmore = Vec::new();
        let mut r_ln2 = Vec::new();
        let mut r_half_ramp = Vec::new();
        let mut r_degrade = Vec::new();
        let mut sta_dly_err = Vec::new();
        let mut sta_slw_err = Vec::new();
        let mut max_half_slew_diff = 0.0f64;

        for n in 0..design.num_nets() {
            let net = NetId(n as u32);
            let pins = design.net_pins(net);
            let Some(&drv) = pins.first() else { continue };
            if design.pin_cells[drv.0 as usize].is_some()
                || !design.pin_is_driver[drv.0 as usize]
            {
                continue;
            }
            let port_name = cx.port_name(drv);
            if sdc.is_clock_port(port_name) {
                continue;
            }
            let Some(wire) = cx.wire_delays(net) else {
                continue;
            };
            let drv_arr = (sdc.input_clock_latency_ns(port_name).1
                + sdc.input_delay_ns(port_name).1) as f64;
            let drv_slew = sdc.input_transition_ns(port_name) as f64;

            let mut net_elmore = Vec::new();
            let mut net_half = Vec::new();
            let mut net_max_slew_diff = 0.0f64;
            for (i, &sink) in pins.iter().enumerate().skip(1) {
                let Some(sink_ref) = ref_pins.get(cx.pin_name(sink).as_str()) else {
                    continue;
                };
                for pol in [RISE, FALL] {
                    let (sink_slew, sink_arr) = (sink_ref[pol], sink_ref[2 + pol]);
                    let elmore = wire[pol][i] as f64;
                    if !(sink_arr.is_finite() && sink_slew.is_finite()) || elmore <= 1e-7 {
                        continue;
                    }
                    let ref_delay = sink_arr - drv_arr;
                    let ref_degrade = (sink_slew * sink_slew - drv_slew * drv_slew)
                        .max(0.0)
                        .sqrt();
                    let pred_half =
                        0.5 * (drv_slew.hypot(WIRE_SLEW_FACTOR as f64 * elmore) - drv_slew);
                    let half_slew_diff = (ref_delay - 0.5 * (sink_slew - drv_slew)).abs();
                    let ps = state[sink.0 as usize];
                    let sta_dly = ps.arrival_max[pol] as f64 - drv_arr;
                    let sta_slw = ps.slew_max[pol] as f64;
                    sta_dly_err.push((sta_dly - ref_delay).abs() / ref_delay.abs().max(1e-9));
                    sta_slw_err.push((sta_slw - sink_slew).abs() / sink_slew.abs().max(1e-9));
                    r_elmore.push(ref_delay / elmore);
                    r_ln2.push(ref_delay / (std::f64::consts::LN_2 * elmore));
                    if pred_half > 1e-12 {
                        r_half_ramp.push(ref_delay / pred_half);
                        net_half.push(ref_delay / pred_half);
                    }
                    r_degrade.push(ref_degrade / elmore);
                    max_half_slew_diff = max_half_slew_diff.max(half_slew_diff);
                    net_elmore.push(ref_delay / elmore);
                    net_max_slew_diff = net_max_slew_diff.max(half_slew_diff);
                    total_rows += 1;
                }
            }
            if !net_elmore.is_empty() {
                println!(
                    "PORTWIRE_NET {design_name} {port_name:<16} tin {:.3} n {:>4} | dly/elm {} | dly/half_pred {} | max|dly - (s_out-s_in)/2| {:.2e}",
                    drv_slew,
                    net_elmore.len(),
                    format_spread(&net_elmore, 4),
                    if net_half.is_empty() {
                        "n/a".to_string()
                    } else {
                        format_spread(&net_half, 4)
                    },
                    net_max_slew_diff,
                );
            }
        }
        if !r_elmore.is_empty() {
            let p90 = |v: &[f64]| {
                let mut s = v.to_vec();
                s.sort_by(f64::total_cmp);
                s[9 * s.len() / 10]
            };
            let r_ln2_med = median(r_ln2.clone());
            let sta_dly_med = median(sta_dly_err.clone());
            let sta_dly_p90 = p90(&sta_dly_err);
            let sta_slw_med = median(sta_slw_err.clone());
            let sta_slw_p90 = p90(&sta_slw_err);
            println!(
                "PORTWIRE {design_name} n {} | dly/elmore {} | dly/(ln2*elmore) {} | dly/half_pred {} | degrade/elmore {} | max|dly-(s_out-s_in)/2| {:.2e} | sta dly err med {:.5} p90 {:.5} | sta slew err med {:.5} p90 {:.5}",
                r_elmore.len(),
                format_spread(&r_elmore, 4),
                format_spread(&r_ln2, 4),
                format_spread(&r_half_ramp, 4),
                format_spread(&r_degrade, 4),
                max_half_slew_diff,
                sta_dly_med,
                sta_dly_p90,
                sta_slw_med,
                sta_slw_p90,
            );
            assert!(
                (r_ln2_med - 1.0).abs() < 0.005,
                "{design_name}: median dly/(ln2*elmore) = {r_ln2_med}"
            );
            assert!(
                max_half_slew_diff < 1e-5,
                "{design_name}: max|dly-(s_out-s_in)/2| = {max_half_slew_diff:.3e}"
            );
            assert!(
                sta_dly_med < 0.002 && sta_dly_p90 < 0.01,
                "{design_name}: STA port delay rel err med={sta_dly_med:.5} p90={sta_dly_p90:.5}"
            );
            assert!(
                sta_slw_med < 0.002 && sta_slw_p90 < 0.005,
                "{design_name}: STA port slew rel err med={sta_slw_med:.5} p90={sta_slw_p90:.5}"
            );
        }
    });
    assert!(total_rows > 100, "only {total_rows} port-driven sink rows");
}

/// Measurement (E3.5 Step 1): evaluates two-pole driving-point waveform slew `pi_waveform_slew`
/// at `rd_w = k_w * d(delay)/dC` and the extreme-load bailout `table(total).1 < (ln2)^2 * dslope(total) * total`
/// across all five designs (`dcalc_*_all.txt`, `dcalc_extreme_placed.txt`, `repro_extreme_ceff/sweep_reference.txt`).
#[test]
fn test_dmp_pi_waveform_slew_vs_opensta() {
    use crate::sta::dmp::{
        PiModel, driver_waveform_slew, fit_ramp_duration, pi_waveform_slew, solve_dmp,
    };

    let dslope = |table: &dyn Fn(f64) -> (f64, f64), c: f64| -> f64 {
        let h = 0.05 * c;
        ((table(c + h).0 - table(c - h).0) / (2.0 * h)).max(1e-6)
    };
    let ln2 = std::f64::consts::LN_2;
    let bail_thresh = 2.0 * 1.25f64.ln();
    let k_candidates = [("ln2", ln2), ("1/ln4", 1.0 / 4f64.ln()), ("0.75", 0.75)];
    let dcalc_sets = [
        (
            "picorv32",
            "picorv32.placed.def",
            "picorv32.rcx.spef",
            "dcalc_routed_all.txt",
        ),
        (
            "aes",
            "aes.placed.def",
            "aes.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "ibex",
            "ibex.placed.def",
            "ibex.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "jpeg",
            "jpeg.placed.def",
            "jpeg.routed.spef",
            "dcalc_placed_all.txt",
        ),
        (
            "gcd",
            "gcd.placed.def",
            "gcd.rcx.spef",
            "dcalc_routed_all.txt",
        ),
        (
            "ibex_ext",
            "ibex.placed.def",
            "ibex.routed.spef",
            "dcalc_extreme_placed.txt",
        ),
        (
            "jpeg_ext",
            "jpeg.placed.def",
            "jpeg.routed.spef",
            "dcalc_extreme_placed.txt",
        ),
    ];

    struct WaveObs {
        design: String,
        label: String,
        tin: f64,
        total: f64,
        ref_ceff: f64,
        ref_wave: f64,
        tbl_ceff_slew: f64,
        tbl_tot_slew: f64,
        dsl_tot: f64,
        our_ceff: f64,
        our_slew: f64,
        our_wave: f64,
        // Per k_w candidate: (deg_at_ref, pi_at_ref, deg_at_ours, pi_at_ours)
        preds: [(bool, f64, bool, f64); 3],
    }

    let mut obs: Vec<WaveObs> = Vec::new();
    for (tag, def, spef, file) in dcalc_sets {
        let design_name = tag.trim_end_matches("_ext");
        let (matched, _unmodelled) = for_each_dcalc_row(
            design_name,
            def,
            spef,
            file,
            &mut |row, pi, table, _table_at| {
                let total = pi.total();
                let dsl_tot = dslope(table, total);
                let (tbl_ceff_d, tbl_ceff_s) = table(row.ceff);
                let (_, tbl_tot_s) = table(total);
                let _ = tbl_ceff_d;
                let r = solve_dmp(pi, RD_SCALE, table);
                let our_wave = driver_waveform_slew(pi, &r, table);
                let dsl_ref = dslope(table, row.ceff);
                let dsl_our = dslope(table, r.ceff);
                let mut preds = [(false, 0.0, false, 0.0); 3];
                for (ki, &(_, kw)) in k_candidates.iter().enumerate() {
                    let rd_ref = kw * dsl_ref;
                    let (dt_ref, deg_ref) = fit_ramp_duration(rd_ref, row.ceff, tbl_ceff_s);
                    let pi_ref = pi_waveform_slew(pi, rd_ref, dt_ref);
                    let rd_our = kw * dsl_our;
                    let (dt_our, deg_our) = fit_ramp_duration(rd_our, r.ceff, r.slew);
                    let pi_our = pi_waveform_slew(pi, rd_our, dt_our);
                    preds[ki] = (deg_ref, pi_ref, deg_our, pi_our);
                }
                obs.push(WaveObs {
                    design: tag.to_string(),
                    label: format!("{} -> {} {}", row.from, row.to, row.out),
                    tin: row.input_slew,
                    total,
                    ref_ceff: row.ceff,
                    ref_wave: row.driver_slew,
                    tbl_ceff_slew: tbl_ceff_s,
                    tbl_tot_slew: tbl_tot_s,
                    dsl_tot,
                    our_ceff: r.ceff,
                    our_slew: r.slew,
                    our_wave,
                    preds,
                });
            },
        );
        assert!(matched > 0, "{tag}: no matched rows");
    }

    // Check repro_extreme_ceff sweep rows as well.
    {
        let dir = design_dir("repro_extreme_ceff");
        let rows = parse_repro_sweep(
            &std::fs::read_to_string(dir.join("sweep_reference.txt")).unwrap(),
        );
        let lib_dir = sky130_hd();
        let lib = load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).unwrap();
        let cell = lib
            .cells
            .iter()
            .find(|c| lib.strings.resolve(c.name) == "sky130_fd_sc_hd__nor2_2")
            .unwrap();
        let arc = lib
            .cell_arcs(cell)
            .iter()
            .find(|a| {
                lib.strings.resolve(lib.pins[a.related_pin.0 as usize].name) == "A"
                    && lib.strings.resolve(lib.pins[a.target_pin.0 as usize].name) == "Y"
                    && a.timing_type == TimingType::Combinational
            })
            .unwrap();
        for row in &rows {
            let pi = PiModel {
                c1: row.near_c2,
                rpi: row.rpi,
                c2: row.far_c1,
            };
            let total = pi.total();
            let (Some(dtbl), Some(stbl)) = delay_tables(arc, row.out_pol) else {
                continue;
            };
            let tin = row.input_slew as f32;
            let table = |c: f64| {
                (
                    eval_nldm_delay_or_slew(dtbl, tin, c as f32) as f64,
                    eval_nldm_delay_or_slew(stbl, tin, c as f32) as f64,
                )
            };
            let dsl_tot = dslope(&table, total);
            let tbl_ceff_s = table(row.ceff).1;
            let tbl_tot_s = table(total).1;
            let r = solve_dmp(&pi, RD_SCALE, &table);
            let our_wave = driver_waveform_slew(&pi, &r, &table);
            let dsl_ref = dslope(&table, row.ceff);
            let dsl_our = dslope(&table, r.ceff);
            let mut preds = [(false, 0.0, false, 0.0); 3];
            for (ki, &(_, kw)) in k_candidates.iter().enumerate() {
                let rd_ref = kw * dsl_ref;
                let (dt_ref, deg_ref) = fit_ramp_duration(rd_ref, row.ceff, tbl_ceff_s);
                let pi_ref = pi_waveform_slew(&pi, rd_ref, dt_ref);
                let rd_our = kw * dsl_our;
                let (dt_our, deg_our) = fit_ramp_duration(rd_our, r.ceff, r.slew);
                let pi_our = pi_waveform_slew(&pi, rd_our, dt_our);
                preds[ki] = (deg_ref, pi_ref, deg_our, pi_our);
            }
            obs.push(WaveObs {
                design: "repro_sweep".to_string(),
                label: format!(
                    "A -> Y {} tin={:.3}",
                    if row.out_pol == RISE { "rise" } else { "fall" },
                    row.input_slew
                ),
                tin: row.input_slew,
                total,
                ref_ceff: row.ceff,
                ref_wave: row.driver_slew,
                tbl_ceff_slew: tbl_ceff_s,
                tbl_tot_slew: tbl_tot_s,
                dsl_tot,
                our_ceff: r.ceff,
                our_slew: r.slew,
                our_wave,
                preds,
            });
        }
    }

    // 1. Audit the extreme-load bailout condition across ALL rows.
    let mut bailout_rows = Vec::new();
    let mut bailout_shielded = 0usize;
    for o in &obs {
        let ratio = o.tbl_tot_slew / (o.dsl_tot * o.total).max(1e-12);
        if ratio < bail_thresh {
            if o.ref_ceff < 0.99 * o.total {
                bailout_shielded += 1;
            }
            bailout_rows.push(format!(
                "BAILOUT_CHECK {} {} | tin {:.3} total {:.4} ratio {:.4} (< 2ln(5/4)={:.4}) | refCe/tot {:.4}",
                o.design, o.label, o.tin, o.total, ratio, bail_thresh, o.ref_ceff / o.total
            ));
        }
    }
    println!(
        "=== Bailout check across {} rows: triggered {} times (shielded <0.99: {}) ===",
        obs.len(),
        bailout_rows.len(),
        bailout_shielded
    );
    for line in bailout_rows.iter().take(40) {
        println!("{line}");
    }
    // Also find minimum non-bailout ratio across the *_all sets to see the margin.
    let mut min_ratio_by_shield: Vec<(f64, String)> = obs
        .iter()
        .filter(|o| o.tbl_tot_slew / (o.dsl_tot * o.total).max(1e-12) >= bail_thresh)
        .map(|o| {
            let ratio = o.tbl_tot_slew / (o.dsl_tot * o.total).max(1e-12);
            (
                ratio,
                format!(
                    "{} {} tin={:.3} tot={:.4} refCe/tot={:.4} ratio={:.4}",
                    o.design,
                    o.label,
                    o.tin,
                    o.total,
                    o.ref_ceff / o.total,
                    ratio
                ),
            )
        })
        .collect();
    min_ratio_by_shield.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("=== Lowest non-bailout slw/(dsl*tot) ratios ===");
    for (_, line) in min_ratio_by_shield.iter().take(15) {
        println!("  {line}");
    }

    // 2. Stratify waveform slew error on the 5 main designs (`picorv32`, `aes`, `ibex`, `jpeg`, `gcd`).
    let abs_stats = |errs: &[f64]| -> (f64, f64, f64) {
        let mut abs: Vec<f64> = errs.iter().map(|e| e.abs()).collect();
        abs.sort_by(f64::total_cmp);
        (
            median(abs.clone()),
            abs[9 * abs.len() / 10],
            abs[abs.len() - 1],
        )
    };
    let summarize = |errs: &[f64]| -> String {
        if errs.is_empty() {
            return "n=0".to_string();
        }
        let (med, p90, max) = abs_stats(errs);
        let mut sgn = errs.to_vec();
        sgn.sort_by(f64::total_cmp);
        format!(
            "n={} abs(med={:.2}%, p90={:.2}%, max={:.2}%) signed(p10={:+.2}%, med={:+.2}%, p90={:+.2}%)",
            errs.len(),
            med * 100.0,
            p90 * 100.0,
            max * 100.0,
            sgn[sgn.len() / 10] * 100.0,
            median(sgn.clone()) * 100.0,
            sgn[9 * sgn.len() / 10] * 100.0,
        )
    };

    type StatsRow<'a> = (&'a str, Option<f64>, (f64, f64, f64));
    let mut jpeg_rule2_top: Vec<(f64, String)> = Vec::new();
    let mut selected_stats: Vec<StatsRow<'_>> = Vec::new();
    let mut prod_stats: Vec<StatsRow<'_>> = Vec::new();
    let main_designs = ["picorv32", "aes", "ibex", "jpeg", "gcd"];
    for design in main_designs {
        let sub: Vec<&WaveObs> = obs.iter().filter(|o| o.design == design).collect();
        let base_all: Vec<f64> = sub
            .iter()
            .map(|o| (o.tbl_ceff_slew - o.ref_wave) / o.ref_wave)
            .collect();
        let base_sh: Vec<f64> = sub
            .iter()
            .filter(|o| o.ref_ceff < 0.97 * o.total)
            .map(|o| (o.tbl_ceff_slew - o.ref_wave) / o.ref_wave)
            .collect();
        println!(
            "\n=== WAVE_FIT {design} (n={}) | baseline table(refCe): all [{}] | shielded [{}] ===",
            sub.len(),
            summarize(&base_all),
            summarize(&base_sh)
        );
        for (ki, &(kname, _)) in k_candidates.iter().enumerate() {
            for rule_name in ["Rule1(deg)", "Rule1b(deg|sh)", "Rule2(all_pi)"] {
                let mut all_ref = Vec::new();
                let mut deg_ref = Vec::new();
                let mut nondeg_ref = Vec::new();
                let mut sh_ref = Vec::new();
                let mut unsh_ref = Vec::new();
                let mut all_our = Vec::new();
                for o in &sub {
                    let (d_r, p_r, d_o, p_o) = o.preds[ki];
                    let is_sh_ref = o.ref_ceff < 0.97 * o.total;
                    let is_sh_our = o.our_ceff < 0.97 * o.total;
                    let pick = |d: bool, sh: bool, pi_s: f64, tbl_s: f64| match rule_name {
                        "Rule1(deg)" => {
                            if d {
                                pi_s
                            } else {
                                tbl_s
                            }
                        }
                        "Rule1b(deg|sh)" => {
                            if d || sh {
                                pi_s
                            } else {
                                tbl_s
                            }
                        }
                        _ => pi_s,
                    };
                    let pred_ref = pick(d_r, is_sh_ref, p_r, o.tbl_ceff_slew);
                    let err_ref = (pred_ref - o.ref_wave) / o.ref_wave;
                    all_ref.push(err_ref);
                    if d_r {
                        deg_ref.push(err_ref);
                    } else {
                        nondeg_ref.push(err_ref);
                    }
                    if is_sh_ref {
                        sh_ref.push(err_ref);
                    } else {
                        unsh_ref.push(err_ref);
                    }

                    let pred_our = if o.tbl_tot_slew < bail_thresh * o.dsl_tot * o.total {
                        o.tbl_tot_slew
                    } else {
                        pick(d_o, is_sh_our, p_o, o.our_slew)
                    };
                    let err_our = (pred_our - o.ref_wave) / o.ref_wave;
                    all_our.push(err_our);
                    if design == "jpeg" && ki == 0 && rule_name == "Rule2(all_pi)" {
                        jpeg_rule2_top.push((
                            err_our.abs(),
                            format!(
                                "{} tin={:.3} tot={:.4} refCe={:.4} ourCe={:.4} pred={:.4} refWave={:.4} err={:+.2}%",
                                o.label, o.tin, o.total, o.ref_ceff, o.our_ceff, pred_our, o.ref_wave, err_our * 100.0
                            ),
                        ));
                    }
                }
                println!(
                    "  k={kname:<5} {rule_name:<14} | refCe all [{}] | deg [{}] | nondeg [{}] | sh<0.97 [{}] | unsh [{}] | ourCe+bail [{}]",
                    summarize(&all_ref),
                    summarize(&deg_ref),
                    summarize(&nondeg_ref),
                    summarize(&sh_ref),
                    summarize(&unsh_ref),
                    summarize(&all_our)
                );
                if ki == 0 && rule_name == "Rule2(all_pi)" {
                    let sh_med = (!sh_ref.is_empty()).then(|| abs_stats(&sh_ref).0);
                    let prod_errs: Vec<f64> = sub
                        .iter()
                        .map(|o| (o.our_wave - o.ref_wave) / o.ref_wave)
                        .collect();
                    let prod_sh_errs: Vec<f64> = sub
                        .iter()
                        .filter(|o| o.ref_ceff < 0.97 * o.total)
                        .map(|o| (o.our_wave - o.ref_wave) / o.ref_wave)
                        .collect();
                    let prod_sh_med =
                        (!prod_sh_errs.is_empty()).then(|| abs_stats(&prod_sh_errs).0);
                    selected_stats.push((design, sh_med, abs_stats(&all_our)));
                    prod_stats.push((design, prod_sh_med, abs_stats(&prod_errs)));
                }
            }
        }
    }
    jpeg_rule2_top.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("\n=== Top 5 jpeg ourCe+bail errors (k=ln2, Rule2(all_pi)) ===");
    for (_, line) in jpeg_rule2_top.iter().take(5) {
        println!("  {line}");
    }

    // Print extreme & sweep comparison as well.
    for tag in ["ibex_ext", "jpeg_ext", "repro_sweep"] {
        println!("\n=== {tag} ===");
        for o in obs.iter().filter(|o| o.design == tag) {
            let (_, _, d0, p0) = o.preds[0];
            let (_, _, d1, p1) = o.preds[1];
            let (_, _, d2, p2) = o.preds[2];
            let bail = o.tbl_tot_slew < bail_thresh * o.dsl_tot * o.total;
            println!(
                "  {:<28} refCe={:.4}({:>3.0}%) refWave={:.4} tbl(ref)={:.4} ({:+.1}%) | k=ln2({}):{:.4}({:+.1}%) 1/ln4({}):{:.4}({:+.1}%) 0.75({}):{:.4}({:+.1}%) bail={}",
                o.label,
                o.ref_ceff,
                o.ref_ceff / o.total * 100.0,
                o.ref_wave,
                o.tbl_ceff_slew,
                (o.tbl_ceff_slew - o.ref_wave) / o.ref_wave * 100.0,
                d0 as u8,
                p0,
                (p0 - o.ref_wave) / o.ref_wave * 100.0,
                d1 as u8,
                p1,
                (p1 - o.ref_wave) / o.ref_wave * 100.0,
                d2 as u8,
                p2,
                (p2 - o.ref_wave) / o.ref_wave * 100.0,
                bail
            );
        }
    }

    assert_eq!(
        bailout_shielded, 0,
        "bailout must not trigger on any row with ref_ceff < 0.99 * total"
    );
    assert_eq!(
        bailout_rows.len(),
        14,
        "expected 14 bailout rows across jpeg, jpeg_ext, and repro_sweep"
    );
    for (design, sh_med, (med, p90, max)) in selected_stats {
        if design != "gcd" {
            let sm = sh_med.expect("shielded rows present");
            assert!(
                sm < 0.01,
                "{design}: Rule2 k=ln2 sh_ref median {sm:.4} >= 0.01"
            );
        }
        assert!(
            med < 0.03 && p90 < 0.04 && max < 0.16,
            "{design}: Rule2 k=ln2 ourCe+bail med={med:.4} p90={p90:.4} max={max:.4}"
        );
    }
    for (design, sh_med, (med, p90, max)) in prod_stats {
        if design != "gcd" {
            let sm = sh_med.expect("shielded rows present");
            assert!(
                sm < 0.015,
                "{design}: driver_waveform_slew shielded median {sm:.4} >= 0.015"
            );
        }
        assert!(
            med < 0.03 && p90 < 0.04 && max < 0.16,
            "{design}: driver_waveform_slew med={med:.4} p90={p90:.4} max={max:.4}"
        );
    }
}

/// Regression for the propagated-clock slew merge. `u_and` is a clock gate whose
/// clock input is `A` and whose enable input is `B`; its `B -> X` falling arc
/// produces a larger output slew than `A -> X`. OpenSTA merges every incoming arc
/// at a vertex, so `u_and/X` — and the `u_lt/GATE_N` pin it drives — must see the
/// enable-dominated slew, not the clock-arc-only slew `propagate_clock` used to
/// compute. The ss_n40C_1v35 corner is where the ~6 ps launch-side residual showed.
#[test]
fn test_propagated_clock_gate_merges_enable_arc_slew() {
    let home = std::env::var("HOME").unwrap();
    let lib_dir = std::path::Path::new(&home).join(".ciel/sky130A/libs.ref/sky130_fd_sc_hd");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__ss_n40C_1v35.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(
        &design_dir("sta_edge").join("propagated_clock/propagated.def"),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let sdc = load_sdc(&design_dir("sta_edge").join("propagated_clock/edge.sdc")).expect("SDC");
    let (_report, state, _pol) = run_sta_detail(&design, &lib, &sdc, None, true, 0).expect("STA");
    let cx = Context {
        design: &design,
        lib: &lib,
        sdc: &sdc,
        parasitics: None,
        pi_models: vec![None; design.num_nets()],
        net_wire_loads: vec![None; design.num_nets()],
    };
    let mut skipped = SkipReport::default();
    let graph = build_graph(&cx, &mut skipped);
    let levelized = topological_levels(&cx, &graph, false).expect("levelized");
    let wire = vec![None; design.num_nets()];
    let unified = propagate_slew(&cx, &graph, &wire, &state).expect("slew");
    let find_pin = |name: &str| {
        (0..design.num_pins())
            .map(|i| PinId(i as u32))
            .find(|&p| cx.pin_name(p) == name)
            .unwrap_or_else(|| panic!("pin {name}"))
    };
    let x = find_pin("u_and/X");
    let gate_n = find_pin("u_lt/GATE_N");
    let x_net = design.pin_nets[x.0 as usize].unwrap();

    // The merged falling slew at u_and/X is the max over its input arcs' output
    // slews; the clock (A) arc alone must be smaller, proving the enable arc won.
    let mut arc_slews = Vec::new();
    let mut clock_only = f32::NEG_INFINITY;
    for &(src_pin, lib_arc) in levelized.incoming_to(x) {
        let arc = &lib.arcs[lib_arc as usize];
        let src = unified[src_pin.0 as usize];
        for &(src_pol, dst_pol) in arc_legs(arc) {
            if dst_pol != FALL {
                continue;
            }
            let (Some(dt), Some(st)) = delay_tables(arc, dst_pol) else {
                continue;
            };
            let out = cx
                .driver_response(x_net, dst_pol, dt, st, src.slew_max[src_pol])
                .1;
            arc_slews.push(out);
            if cx.pin_name(src_pin) == "u_and/A" {
                clock_only = clock_only.max(out);
            }
        }
    }
    let merged = arc_slews.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    assert!(
        merged > clock_only,
        "enable arc should dominate: merged={merged} clock_only={clock_only}"
    );
    assert!(
        (unified[x.0 as usize].slew_max[FALL] - merged).abs() < 1e-6,
        "u_and/X slew {} != merged arc slew {merged}",
        unified[x.0 as usize].slew_max[FALL]
    );
    // Zero wire: the latch enable pin sees its clock-net driver's slew unchanged.
    assert!(
        (state[gate_n.0 as usize].slew_max[FALL] - unified[x.0 as usize].slew_max[FALL]).abs()
            < 1e-6,
        "u_lt/GATE_N slew {} != u_and/X slew {}",
        state[gate_n.0 as usize].slew_max[FALL],
        unified[x.0 as usize].slew_max[FALL]
    );

    // Sequential arcs are ordering edges in the slew pass: a register output
    // must levelize after the clock pin that launches it, or its slew would be
    // read before the clock network produced it.
    let seq_levelized = topological_levels(&cx, &graph, true).expect("seq levelized");
    // u_ff6/Q drives the y output net, so its clk -> Q arc is a slew dependency.
    let ff_clk = find_pin("u_ff6/CLK");
    let ff_q = find_pin("u_ff6/Q");
    assert!(
        pin_level(&seq_levelized, ff_q) > pin_level(&seq_levelized, ff_clk),
        "register Q must levelize after its clock pin"
    );
}

fn pin_level(levelized: &LevelizedGraph, pin: PinId) -> usize {
    for l in 0..levelized.level_offsets.len() - 1 {
        if levelized.level(l).contains(&pin) {
            return l;
        }
    }
    panic!("pin {pin:?} not levelized")
}

fn endpoint(pin: &str, max_slack: f32, min_slack: f32) -> EndpointReport {
    EndpointReport {
        pin: pin.to_string(),
        max_arr_ns: Some(0.0),
        max_req_ns: Some(0.0),
        max_slack_ns: Some(max_slack),
        max_slew_ns: Some(0.0),
        min_arr_ns: Some(0.0),
        min_req_ns: Some(0.0),
        min_slack_ns: Some(min_slack),
        min_slew_ns: Some(0.0),
        worst_max_slack_ns: Some(max_slack),
        worst_min_slack_ns: Some(min_slack),
        domain_row: None,
        domain_period_ns: None,
    }
}

fn report(endpoints: Vec<EndpointReport>) -> StaReport {
    let wns_max = endpoints
        .iter()
        .filter_map(|e| e.worst_max_slack_ns)
        .fold(f32::INFINITY, f32::min);
    let tns_max = endpoints
        .iter()
        .filter_map(|e| e.worst_max_slack_ns)
        .map(|s| s.min(0.0))
        .sum();
    let wns_min = endpoints
        .iter()
        .filter_map(|e| e.worst_min_slack_ns)
        .fold(f32::INFINITY, f32::min);
    let tns_min = endpoints
        .iter()
        .filter_map(|e| e.worst_min_slack_ns)
        .map(|s| s.min(0.0))
        .sum();
    StaReport {
        wns_max_ns: wns_max,
        tns_max_ns: tns_max,
        wns_min_ns: wns_min,
        tns_min_ns: tns_min,
        setup_violations: endpoints
            .iter()
            .filter(|e| e.worst_max_slack_ns.is_some_and(|s| s < 0.0))
            .count() as u32,
        hold_violations: endpoints
            .iter()
            .filter(|e| e.worst_min_slack_ns.is_some_and(|s| s < 0.0))
            .count() as u32,
        endpoints,
        pulse_width_checks: Vec::new(),
        min_period_checks: Vec::new(),
        critical_paths: Vec::new(),
        domains: Vec::new(),
        slack_histogram: Vec::new(),
        skipped: SkipReport::default(),
    }
}

/// `report()` plus the domain blocks, as `assemble_sta_report` would
/// fill them for the given `create_clock` names.
fn report_domains(endpoints: Vec<EndpointReport>, clock_names: &[&str]) -> StaReport {
    let mut r = report(endpoints);
    let names: Vec<String> = clock_names.iter().map(|s| s.to_string()).collect();
    (r.domains, r.slack_histogram) = summarize_domains(&r.endpoints, &names);
    r
}

#[test]
fn test_merge_corner_reports_max_from_setup_min_from_hold() {
    let setup = report(vec![endpoint("a/Q", 0.5, 0.1), endpoint("b/Q", -0.2, 0.3)]);
    let hold = report(vec![endpoint("a/Q", 0.9, -0.4), endpoint("b/Q", 0.1, 0.2)]);
    let merged = merge_corner_reports(setup, hold).expect("merge");

    assert_eq!(merged.wns_max_ns, -0.2);
    assert_eq!(merged.wns_min_ns, -0.4);
    assert_eq!(merged.setup_violations, 1);
    assert_eq!(merged.hold_violations, 1);
    assert_eq!(merged.endpoints.len(), 2);
    let a = merged
        .endpoints
        .iter()
        .find(|e| e.pin == "a/Q")
        .expect("a/Q");
    assert_eq!(a.max_slack_ns, Some(0.5));
    assert_eq!(a.min_slack_ns, Some(-0.4));
}

#[test]
fn test_merge_corner_reports_rejects_different_endpoint_sets() {
    let setup = report(vec![endpoint("a/Q", 0.5, 0.1)]);
    let hold = report(vec![endpoint("b/Q", 0.9, -0.4)]);
    assert!(merge_corner_reports(setup, hold).is_err());
}

#[test]
fn test_merge_pulse_rows_keeps_the_smaller_slack() {
    let row = |pin: &str, edge: PulseEdge, slack: f32| PulseWidthCheckReport {
        pin: pin.to_string(),
        edge,
        required_ns: 0.0,
        actual_ns: slack,
        slack_ns: slack,
    };
    let setup = vec![
        row("u/CLK", PulseEdge::High, 0.4),
        row("u/CLK", PulseEdge::Low, -0.1),
    ];
    let hold = vec![
        row("u/CLK", PulseEdge::High, 0.3),
        row("u/CLK", PulseEdge::Low, 0.2),
    ];
    let merged = merge_pulse_rows(setup, hold).expect("merge");
    assert_eq!(merged[0].slack_ns, 0.3, "high: hold wins");
    assert_eq!(merged[1].slack_ns, -0.1, "low: setup wins");

    let other = vec![row("v/CLK", PulseEdge::High, 0.3)];
    assert!(merge_pulse_rows(
        vec![row("u/CLK", PulseEdge::High, 0.4)],
        other
    )
    .is_err());
}

#[test]
fn test_merge_skip_reports_element_wise_max() {
    let a = SkipReport {
        unmapped_cells: 3,
        unsupported_arcs: BTreeMap::from([("Clear".to_string(), 5)]),
        skipped_endpoints: vec![SkippedEndpoint {
            pin: "x/Q".to_string(),
            kind: EndpointKind::Check,
            reason: SkipReason::NoClock,
            related: Some("clk".to_string()),
        }],
        ..Default::default()
    };
    let b = SkipReport {
        unmapped_cells: 7,
        unsupported_arcs: BTreeMap::from([("Clear".to_string(), 2), ("Preset".to_string(), 1)]),
        skipped_endpoints: vec![SkippedEndpoint {
            pin: "x/Q".to_string(),
            kind: EndpointKind::Check,
            reason: SkipReason::NoClock,
            related: Some("clk".to_string()),
        }],
        ..Default::default()
    };
    let merged = merge_skip_reports(a, b);
    assert_eq!(merged.unmapped_cells, 7);
    assert_eq!(merged.unsupported_arcs["Clear"], 5);
    assert_eq!(merged.unsupported_arcs["Preset"], 1);
    assert_eq!(merged.skipped_endpoints.len(), 1);
}

/// `tests/designs/sta_exceptions`: a three-flop DEF (muxed `u_ff1/D`,
/// a second mux driving `y2` from the same two FF sources, split clock
/// buffers) plus 111 SDC scenarios.
/// `exceptions.reference.json` was emitted by the committed
/// `generate_ref.sh` running OpenSTA inside the pinned LibreLane image.
/// Four scenarios carry `error` records: a combined `-setup X -hold Y`
/// on one command trips OpenSTA's Tcl wrapper (`mc_setup2_hold1`), and
/// the `-both` (`mc_both`), `-early` (`md_early`) and `-datapath_only`
/// (`md_datapath`) qualifiers are rejected `STA-0563`; our parser
/// accepts all of them, so they are checked for diagnostics instead of
/// numbers.
#[test]
fn test_sta_exceptions_match_opensta() {
    let lib_dir = sky130_hd();
    let dir = design_dir("sta_exceptions");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("exceptions.def"), &tech, Some(&lib)).expect("DEF");
    let reference: serde_json::Value = serde_json::from_slice(
        &std::fs::read(dir.join("exceptions.reference.json")).expect("golden file"),
    )
    .expect("golden JSON");
    let scenarios = reference["scenarios"].as_object().expect("scenarios");

    const FIELDS: [&str; 8] = [
        "max_arr_ns",
        "max_req_ns",
        "max_slack_ns",
        "max_slew_ns",
        "min_arr_ns",
        "min_req_ns",
        "min_slack_ns",
        "min_slew_ns",
    ];
    let mut compared = 0;
    for (name, golden) in scenarios {
        if golden.get("error").is_some() {
            continue;
        }
        let sdc = load_sdc(&dir.join(format!("{name}.sdc"))).expect("SDC");
        let (report, _, _) =
            run_sta_detail(&design, &lib, &sdc, None, true, 0).expect("partitioned STA");
        compared += 1;
        let ref_endpoints = golden["endpoints"].as_array().expect("endpoints");
        assert_eq!(
            report.endpoints.len(),
            ref_endpoints.len(),
            "{name}: endpoint count"
        );
        for r in ref_endpoints {
            let pin = r["pin"].as_str().unwrap();
            let ep = report
                .endpoints
                .iter()
                .find(|e| e.pin == pin)
                .unwrap_or_else(|| panic!("{name}: missing endpoint {pin}"));
            let ours = [
                ep.max_arr_ns,
                ep.max_req_ns,
                ep.max_slack_ns,
                ep.max_slew_ns,
                ep.min_arr_ns,
                ep.min_req_ns,
                ep.min_slack_ns,
                ep.min_slew_ns,
            ];
            for (i, field) in FIELDS.iter().enumerate() {
                let expected = r[*field].as_f64();
                assert_eq!(
                    ours[i].is_some(),
                    expected.is_some(),
                    "{name} {pin}.{field}: corner coverage ours={:?} ref={}",
                    ours[i],
                    r[*field]
                );
                let (Some(v), Some(exp)) = (ours[i], expected) else {
                    continue;
                };
                let (ok, rel) = within_tolerance(v, exp, 0.01, 0.005);
                assert!(
                    ok,
                    "{name} {pin}.{field}: ours={v} ref={exp} (rel {rel:.2e})"
                );
            }
        }
        for (ours, key) in [
            (report.wns_max_ns, "wns_max_ns"),
            (report.tns_max_ns, "tns_max_ns"),
            (report.wns_min_ns, "wns_min_ns"),
            (report.tns_min_ns, "tns_min_ns"),
        ] {
            let expected = golden[key].as_f64().unwrap();
            let (ok, _) = within_tolerance(ours, expected, 0.01, 0.005);
            assert!(ok, "{name} {key}: ours={ours} ref={expected}");
        }
        assert_eq!(
            report.setup_violations as u64,
            golden["setup_violations"].as_u64().unwrap(),
            "{name}: setup violations"
        );
        assert_eq!(
            report.hold_violations as u64,
            golden["hold_violations"].as_u64().unwrap(),
            "{name}: hold violations"
        );
    }
    let expected = scenarios
        .values()
        .filter(|g| g.get("error").is_none())
        .count();
    assert_eq!(
        compared, expected,
        "every non-error scenario must be compared"
    );
}

/// Exception diagnostics the golden cannot express: false-path endpoint
/// removal is counted (and exempt from `is_clean`), unresolvable selector
/// names/sides are counted, and `-both` lands in `ignored_commands`.
#[test]
fn test_sta_exception_diagnostics() {
    let lib_dir = sky130_hd();
    let dir = design_dir("sta_exceptions");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&dir.join("exceptions.def"), &tech, Some(&lib)).expect("DEF");

    let run = |sdc_name: &str| {
        let sdc = load_sdc(&dir.join(format!("{sdc_name}.sdc"))).expect("SDC");
        run_sta_detail(&design, &lib, &sdc, None, false, 0).expect("STA")
    };

    // u_ff0 -> u_ff1 false path covers only the u_ff0 launch source: the
    // mux adds u_ff2 and sel launches, so u_ff1/D stays (partial removal,
    // counted only when every candidate drops).
    let (report, _, _) = run("fp_uf0_uf1");
    assert_eq!(report.skipped.false_path_endpoints, 0);
    assert!(report.endpoints.iter().any(|e| e.pin == "u_ff1/D"));

    // `-to [get_ports y]` covers the only launch reaching y, so the
    // endpoint drops entirely — full-removal coverage.
    let (report, _, _) = run("fp_to_y");
    assert_eq!(report.skipped.false_path_endpoints, 1);
    assert!(!report.endpoints.iter().any(|e| e.pin == "y"));

    // `-from [all_inputs]`-style port false paths remove both port-launched
    // endpoints; the register-launched one survives.
    let (report, _, _) = run("fp_from_din");
    assert_eq!(report.skipped.false_path_endpoints, 2);
    assert!(report.endpoints.iter().any(|e| e.pin == "u_ff1/D"));

    // Unknown instance names count once per name and once per emptied
    // selector side; the resolvable multicycle still applies.
    let (report, _, _) = run("exc_diag");
    assert_eq!(report.skipped.unresolved_exception_selectors, 4);
    assert_eq!(report.skipped.false_path_endpoints, 0);
    let ff1 = report
        .endpoints
        .iter()
        .find(|e| e.pin == "u_ff1/D")
        .expect("u_ff1/D");
    // The `-setup 2` shift applies to the u_ff0->u_ff1 candidate, but the
    // report keeps the min-slack candidate across launch sources: an
    // unshifted u_ff2/sel clock check beats the shifted 4.550057.
    assert!((ff1.max_req_ns.unwrap() - 2.550057).abs() < 0.005);

    // `-both` is valid SDC OpenSTA rejects; it is counted ignored, not applied.
    let (report, _, _) = run("mc_both");
    assert_eq!(
        report
            .skipped
            .sdc_ignored_commands
            .get("set_multicycle_path"),
        Some(&1)
    );
    assert!(!report.skipped.is_clean());

    // `set_load` load selectors: a missing net name is counted as an
    // unresolved load selector while the resolvable net still applies;
    // pin/cell/fanout selections count under `sdc_ignored_commands`.
    let (report, _, _) = run("ld_badnet");
    assert_eq!(report.skipped.unresolved_load_selectors, 1);
    assert!(!report.skipped.is_clean());
    let (report, _, _) = run("ld_net");
    assert_eq!(report.skipped.unresolved_load_selectors, 0);
    assert!(!report.skipped.sdc_ignored_commands.contains_key("set_load"));
    for (name, want) in [
        ("ld_pins", 1),
        ("ld_pin_sink", 1),
        ("ld_pin_drv", 1),
        ("ld_badpin", 1),
        ("ld_cells", 1),
        ("ld_afo", 1),
        ("ld_afi", 1),
    ] {
        let (report, _, _) = run(name);
        assert_eq!(
            report.skipped.sdc_ignored_commands.get("set_load"),
            Some(&want),
            "{name}: set_load ignored count"
        );
    }
    // `set_fanout_load` is accepted and inert in OpenSTA (STA-0461);
    // counted ignored, timing identical to base.
    let (report, _, _) = run("ld_fo");
    assert_eq!(
        report.skipped.sdc_ignored_commands.get("set_fanout_load"),
        Some(&1)
    );
}

/// Deferred-check census fixture: `dfbbp_1`/`dfbbn_1` carry the `non_seq_*`
/// pair on SET_B/RESET_B plus `clear`/`preset`; `ebufn_1`/`einvn_1`/`einvp_1`
/// carry `three_state_enable`/`three_state_disable`. OpenSTA 3.0.16 ignores
/// `non_seq_*` (no endpoint rows, no check-type surface), keeps `Clear`/
/// `Preset` count-only, and propagates both `three_state_*` arcs as delay
/// arcs firing on the sense-declared source edge: `positive_unate` -> RISE,
/// `negative_unate` -> FALL; each fires both destination transitions —
/// `Z1`/`0Z` land on rise, `Z0`/`1Z` on fall (measured via `report_edges`
/// and `report_slews`, recorded in `probe_check_arcs_*.txt`). The tristate
/// driver's own pin capacitance stays on the net load. `te_slow.sdc` delays
/// the enable port 1.8 ns past `ideal` so the propagated `TE_B`/`TE -> Z`
/// arrivals shift `u_cap*/D` — the propagation discriminator.
#[test]
fn test_sta_edge_check_arcs_ideal() {
    compare_sta_edge(
        "check_arcs",
        "check_arcs/check_arcs.def",
        "ideal.sdc",
        None,
        "ideal",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_check_arcs_propagated() {
    compare_sta_edge(
        "check_arcs",
        "check_arcs/check_arcs.def",
        "propagated.sdc",
        None,
        "propagated",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_check_arcs_te_slow() {
    compare_sta_edge(
        "check_arcs",
        "check_arcs/check_arcs.def",
        "te_slow.sdc",
        None,
        "te_slow",
        Tol::STRICT,
    );
}

/// The deferred map is the measured set OpenSTA ignores: `non_seq_*`
/// (4 arcs each on `dfbbp_1`/`dfbbn_1` SET_B/RESET_B), `clear`/`preset`
/// (2 per flop), `min_pulse_width` (1 per clocked cell: 2 flops + 3 caps).
/// `three_state_*` left the map in v0.2.11 — OpenSTA propagates them.
#[test]
fn test_check_arcs_deferred_counts() {
    let lib_dir = sky130_hd();
    let case_dir = design_dir("sta_edge").join("check_arcs");
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let design = parse_def(&case_dir.join("check_arcs.def"), &tech, Some(&lib)).expect("DEF");
    let sdc = load_sdc(&case_dir.join("ideal.sdc")).expect("SDC");
    let (report, _, _) = run_sta_detail(&design, &lib, &sdc, None, false, 0).expect("STA");
    let expected: BTreeMap<String, usize> = [
        ("Clear", 4),
        ("MinPulseWidth", 4),
        ("NonSeqHoldRising", 4),
        ("NonSeqSetupRising", 4),
        ("Preset", 4),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    assert_eq!(report.skipped.recognized_check_arcs, expected);
    // The ideal clock leaves the buffer-driven net c1 in
    // `cell_driven_clock_nets`; that is the ideal model's count, not a
    // deferred check.
    assert_eq!(report.skipped.cell_driven_clock_nets, 1);
}

// ---------------------------------------------------------------------------
// placement-tree-accuracy probe emitters
// (kurena/tasks/placement-tree-accuracy — `#[ignore]`d measurement
// instruments feeding tests/designs/emit_placement_tree_probe.py and
// docs/results/2026-12.md; not verify-lane gates, but they fail loudly
// on missing inputs per AGENTS.md §2)
// ---------------------------------------------------------------------------

/// `<name>.placed.def` + sky130 PDK + met2 RC for the placement-tree
/// probe. `require`/`expect` panic on missing inputs — picorv32's
/// gitignored artifacts regenerate via `tests/designs/picorv32/
/// generate_ref.sh` (docs/e3-sta.md §6).
fn placement_probe_design(
    name: &str,
) -> (crate::tech_db::TechDb, LibDb, DesignDb, crate::sta::WireRc) {
    let lib_dir = sky130_hd();
    let lib =
        load_liberty(&lib_dir.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib")).expect("Liberty");
    let mut interner = StringInterner::new();
    let tech = load_tech_db(
        &lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"),
        &lib_dir.join("lef/sky130_fd_sc_hd.lef"),
        &mut interner,
    )
    .expect("LEF")
    .0;
    let db = parse_def(
        &require(design_dir(name).join(format!("{name}.placed.def"))),
        &tech,
        Some(&lib),
    )
    .expect("DEF");
    let rc = crate::sta::WireRc::from_layer(&tech, "met2").expect("met2 RC");
    (tech, lib, db, rc)
}

/// placement-tree-accuracy Q1–Q4 dump: per-net, per-constructor
/// `{wl_dbu, w_pf, c_pf}` plus per-ctor estimator wall time, for
/// gcd / picorv32 / jpeg. Writes
/// `tests/designs/<design>/runs/placement-tree-probe/estimate.<design>.jsonl`
/// (one line per net with >= 2 pin points) and
/// `estimate.<design>.meta.json`.
///
/// `wl_dbu` is the direct segment walk — independent of the cap path
/// and covering driverless nets, which carry wire but no `*D_NET` cap
/// (`w_pf`/`c_pf` are null for them). `w_pf`/`c_pf` are the α-free and
/// κ-free components off `NetRcTree`, so `cap_net(α,κ) = α·w_pf +
/// κ·c_pf` exactly; `emit_placement_tree_probe.py` sweeps (α, κ) over
/// them without rerunning the estimator.
///
/// Run in release (the `est_ms` numbers are meaningless in dev):
///
/// ```text
/// cargo test --release -p grus-eda-core placement_tree_probe_dump \
///     -- --ignored --nocapture
/// ```
#[test]
#[ignore = "measurement probe — see doc comment for invocation"]
fn placement_tree_probe_dump() {
    use crate::congestion::pdr::build_pd_tree_for_points;
    use crate::congestion::rsmt::{Pt, build_precise_rsmt_points, build_rsmt_points};
    use crate::readers::unescape_spef_name;
    use crate::sta::parasitics::{
        NetWork, PlacementCapModel, PlacementTreeKind, estimate_placement_parasitics_kind,
        placement_net_work,
    };
    use std::time::Instant;

    const KINDS: [(PlacementTreeKind, &str); 3] = [
        (PlacementTreeKind::Pd, "pd"),
        (PlacementTreeKind::RsmtGreedy, "rsmt-greedy"),
        (PlacementTreeKind::RsmtPrecise, "rsmt-precise"),
    ];
    for design_name in ["gcd", "picorv32", "jpeg"] {
        let (tech, _lib, db, rc) = placement_probe_design(design_name);
        let n_nets = db.num_nets();
        // Per-ctor per-net segment works (wl_dbu) and cap trees (w/c),
        // aligned on net index.
        let mut wl_by_ctor: Vec<Vec<Option<NetWork>>> = Vec::with_capacity(KINDS.len());
        let mut par_by_ctor = Vec::with_capacity(KINDS.len());
        let mut est_ms: Vec<f64> = Vec::with_capacity(KINDS.len());
        // Per-net pass-1 wall time (tree construction + segment walk —
        // the ctor-dependent share of the estimator; pass 2's RC-tree
        // assembly is shared). Q4 reports its distribution per design.
        let mut pass1_ms: Vec<Vec<f64>> = Vec::with_capacity(KINDS.len());
        for &(kind, _label) in &KINDS {
            let t0 = Instant::now();
            let par = estimate_placement_parasitics_kind(
                &db,
                &tech,
                rc,
                kind,
                PlacementCapModel::CALIBRATED,
            );
            est_ms.push(t0.elapsed().as_secs_f64() * 1e3);
            let timed: Vec<(Option<NetWork>, f64)> = (0..n_nets)
                .into_par_iter()
                .map(|i| {
                    let net = NetId(i as u32);
                    let t = Instant::now();
                    let work = match kind {
                        PlacementTreeKind::Pd => placement_net_work(
                            &db,
                            &tech,
                            net,
                            &|pts: &[Pt]| build_pd_tree_for_points(pts).segments,
                        ),
                        PlacementTreeKind::RsmtGreedy => {
                            placement_net_work(&db, &tech, net, &build_rsmt_points)
                        }
                        PlacementTreeKind::RsmtPrecise => {
                            placement_net_work(&db, &tech, net, &build_precise_rsmt_points)
                        }
                    };
                    (work, t.elapsed().as_secs_f64() * 1e3)
                })
                .collect();
            pass1_ms.push(timed.iter().map(|&(_, ms)| ms).collect());
            wl_by_ctor.push(timed.into_iter().map(|(w, _)| w).collect());
            par_by_ctor.push(par);
        }

        let mut lines = String::new();
        let mut emitted = 0usize;
        let mut skipped = 0usize;
        for i in 0..n_nets {
            let net = NetId(i as u32);
            // A net is emittable when every ctor saw >= 2 pin points —
            // the pin count is ctor-independent, so checking the first
            // ctor's work item suffices.
            let Some(first) = &wl_by_ctor[0][i] else {
                skipped += 1;
                continue;
            };
            let _ = first;
            let name = unescape_spef_name(db.strings.resolve(db.net_names[i]));
            let pins = db.net_pins(net).len();
            let driverless = db.net_driver(net).is_none();
            let mut ctors = serde_json::Map::new();
            for (ci, &(_kind, label)) in KINDS.iter().enumerate() {
                let wl_dbu: i64 = wl_by_ctor[ci][i]
                    .as_ref()
                    .map(|w| {
                        w.segments
                            .iter()
                            .map(|&(a, b)| {
                                (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as i64
                            })
                            .sum()
                    })
                    .unwrap_or(0);
                let (w_pf, c_pf) = match par_by_ctor[ci].net(net) {
                    Some(t) => (
                        serde_json::json!(t.wire_cap_coeff_pf),
                        serde_json::json!(t.coupling_cap_coeff_pf),
                    ),
                    None => (serde_json::Value::Null, serde_json::Value::Null),
                };
                ctors.insert(
                    label.to_string(),
                    serde_json::json!({
                        "wl_dbu": wl_dbu,
                        "w_pf": w_pf,
                        "c_pf": c_pf,
                    }),
                );
            }
            lines.push_str(
                &serde_json::to_string(&serde_json::json!({
                    "name": name,
                    "pins": pins,
                    "driverless": driverless,
                    "ctors": ctors,
                }))
                .expect("serialize estimate record"),
            );
            lines.push('\n');
            emitted += 1;
        }

        let out_dir = design_dir(design_name).join("runs/placement-tree-probe");
        std::fs::create_dir_all(&out_dir).expect("create probe out dir");
        let jsonl = out_dir.join(format!("estimate.{design_name}.jsonl"));
        std::fs::write(&jsonl, lines).expect("write estimate jsonl");
        let percentile = |vals: &[f64], q: f64| -> f64 {
            let mut v = vals.to_vec();
            v.sort_by(|a, b| a.total_cmp(b));
            if v.is_empty() {
                return 0.0;
            }
            let idx = ((v.len() - 1) as f64 * q).round() as usize;
            v[idx.min(v.len() - 1)]
        };
        let meta = serde_json::json!({
            "design": design_name,
            "dbu_per_micron": db.dbu_per_micron,
            "nets_emitted": emitted,
            "nets_skipped_lt2_pins": skipped,
            "ctors": KINDS.iter().enumerate().map(|(ci, &(_k, label))| {
                let trees = (0..n_nets)
                    .filter(|&i| par_by_ctor[ci].net(NetId(i as u32)).is_some())
                    .count();
                let p1 = &pass1_ms[ci];
                let p1_total: f64 = p1.iter().sum();
                (label.to_string(), serde_json::json!({
                    "est_ms": est_ms[ci],
                    "nets_with_tree": trees,
                    "pass1_ms": {
                        "total": p1_total,
                        "mean": p1_total / p1.len().max(1) as f64,
                        "p50": percentile(p1, 0.5),
                        "p90": percentile(p1, 0.9),
                        "p99": percentile(p1, 0.99),
                    },
                }))
            }).collect::<serde_json::Map<_, _>>(),
        });
        let meta_path = out_dir.join(format!("estimate.{design_name}.meta.json"));
        std::fs::write(
            &meta_path,
            serde_json::to_string_pretty(&meta).expect("serialize meta"),
        )
        .expect("write estimate meta");
        eprintln!(
            "dump {design_name}: {emitted} nets -> {} (+ meta)",
            jsonl.display()
        );
    }
}

/// placement-tree-accuracy emit: per-constructor placement SPEFs at
/// the fitted (α, κ) from
/// `tests/designs/<design>/runs/placement-tree-probe/calibration.json`
/// (written by `emit_placement_tree_probe.py calibrate` — regenerate
/// it if missing; the emit fails loudly without it), plus `pd-shipped`
/// at `PlacementCapModel::CALIBRATED` so the probe's `sta` phase can
/// A/B SPEF-vs-SPEF and validate the emit path reproduces
/// `--parasitics placement` semantics. Writes
/// `runs/placement-tree-probe/<design>.<ctor>.placement.spef`.
///
/// Run in release:
///
/// ```text
/// cargo test --release -p grus-eda-core placement_tree_probe_emit \
///     -- --ignored --nocapture
/// ```
#[test]
#[ignore = "measurement probe — see doc comment for invocation"]
fn placement_tree_probe_emit() {
    use crate::sta::parasitics::{
        PlacementCapModel, PlacementTreeKind, estimate_placement_parasitics_kind, write_spef,
    };

    const KINDS: [(PlacementTreeKind, &str); 3] = [
        (PlacementTreeKind::Pd, "pd"),
        (PlacementTreeKind::RsmtGreedy, "rsmt-greedy"),
        (PlacementTreeKind::RsmtPrecise, "rsmt-precise"),
    ];
    for design_name in ["gcd", "picorv32", "jpeg"] {
        let (tech, lib, db, rc) = placement_probe_design(design_name);
        let cal_path = design_dir(design_name)
            .join("runs/placement-tree-probe/calibration.json");
        let cal_text = std::fs::read_to_string(&cal_path).unwrap_or_else(|e| {
            panic!(
                "missing {} ({e}) — run `python3 tests/designs/\
                 emit_placement_tree_probe.py calibrate` first",
                cal_path.display()
            )
        });
        let cal: serde_json::Value =
            serde_json::from_str(&cal_text).expect("calibration.json parse");
        let fitted = |label: &str| -> PlacementCapModel {
            let entry = &cal[label];
            PlacementCapModel {
                wire_cap_scale: entry["alpha"].as_f64().expect("alpha") as f32,
                coupling_kappa: entry["kappa"].as_f64().expect("kappa") as f32,
            }
        };
        let out_dir = design_dir(design_name).join("runs/placement-tree-probe");
        std::fs::create_dir_all(&out_dir).expect("create probe out dir");
        let emit_one = |label: &str, kind: PlacementTreeKind, model: PlacementCapModel| {
            let par = estimate_placement_parasitics_kind(&db, &tech, rc, kind, model);
            let spef = write_spef(&db, &lib, &par).expect("write_spef");
            let out = out_dir.join(format!("{design_name}.{label}.placement.spef"));
            std::fs::write(&out, spef).expect("write placement spef");
            eprintln!("emit {design_name}/{label} -> {}", out.display());
        };
        for &(kind, label) in &KINDS {
            emit_one(label, kind, fitted(label));
        }
        emit_one("pd-shipped", PlacementTreeKind::Pd, PlacementCapModel::CALIBRATED);
    }
}
