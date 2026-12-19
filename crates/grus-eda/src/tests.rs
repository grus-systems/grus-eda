use super::*;
use std::path::Path;

fn sky130_hd() -> PathBuf {
    if let Some(root) = std::env::var_os("PDK_ROOT") {
        return PathBuf::from(root).join("sky130A/libs.ref/sky130_fd_sc_hd");
    }
    let home = std::env::var_os("HOME").expect("HOME or PDK_ROOT must be set");
    PathBuf::from(home).join(".ciel/sky130A/libs.ref/sky130_fd_sc_hd")
}

fn require(p: PathBuf) -> PathBuf {
    assert!(p.exists(), "required test input missing: {}", p.display());
    p
}

#[test]
fn cli_parsers_reject_out_of_range_and_nan() {
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "congestion",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--layer-adjust",
            "1.5"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "congestion",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--layer-adjust",
            "NaN"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "congestion",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--gcell-tracks",
            "0"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "place",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--out-def",
            "d",
            "--target-density",
            "0"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "place",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--out-def",
            "d",
            "--target-density",
            "1.1"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "place",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--out-def",
            "d",
            "--target-density",
            "NaN"
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "place",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--out-def",
            "d",
            "--target-density",
            "0.60"
        ])
        .is_ok()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda",
            "place",
            "--tlef",
            "a",
            "--lef",
            "b",
            "--def",
            "c",
            "--out-def",
            "d",
            "--diag-json",
            "/tmp/x.json"
        ])
        .is_ok()
    );
    // `power` runs on defaults alone; --vcd and --saif stay exclusive.
    assert!(
        Cli::try_parse_from([
            "grus-eda", "power", "--lib", "a", "--tlef", "b", "--lef", "c", "--def", "d",
            "--sdc", "e"
        ])
        .is_ok()
    );
    assert!(
        Cli::try_parse_from([
            "grus-eda", "power", "--lib", "a", "--tlef", "b", "--lef", "c", "--def", "d",
            "--sdc", "e", "--vcd", "v", "--saif", "s"
        ])
        .is_err()
    );
}

#[test]
fn cli_drt_parses() {
    let cli = Cli::try_parse_from([
        "grus-eda",
        "drt",
        "--tlef",
        "a",
        "--lef",
        "b",
        "--def",
        "c",
        "--guide",
        "g",
        "--out-def",
        "o",
        "--self-drc",
        "--preemit-check",
        "--occ",
        "disabled",
        "--reference",
        "r.json",
        "--max-iters",
        "3",
    ])
    .expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert_eq!(args.out_def, PathBuf::from("o"));
    assert!(args.self_drc);
    assert!(!args.no_self_drc);
    assert_eq!(args.self_drc_tolerance, 0);
    assert!(args.preemit_check);
    assert!(matches!(args.occ, OccArg::Disabled));
    assert!(matches!(args.ripup, RipupArg::BothParties));
    assert_eq!(args.reference, Some(PathBuf::from("r.json")));
    assert_eq!(args.max_iters, 3);

    assert!(
        Cli::try_parse_from(["grus-eda", "drt", "--tlef", "a", "--lef", "b", "--def", "c"])
            .is_err(),
        "drt without --guide/--out-def must fail"
    );

    // The self-DRC flag pair: last one wins; a budget on a skipped
    // check is a parse error, not a silent no-op.
    let base = [
        "grus-eda", "drt", "--tlef", "a", "--lef", "b", "--def", "c", "--guide", "g",
        "--out-def", "o",
    ];
    let cli = Cli::try_parse_from(
        base.iter()
            .chain(["--no-self-drc", "--self-drc"].iter())
            .copied()
            .collect::<Vec<_>>(),
    )
    .expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert!(args.self_drc && !args.no_self_drc);
    let cli = Cli::try_parse_from(
        base.iter()
            .chain(["--self-drc", "--no-self-drc"].iter())
            .copied()
            .collect::<Vec<_>>(),
    )
    .expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert!(!args.self_drc && args.no_self_drc);

    let cli = Cli::try_parse_from(
        base.iter()
            .chain(["--self-drc-tolerance", "3"].iter())
            .copied()
            .collect::<Vec<_>>(),
    )
    .expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert_eq!(args.self_drc_tolerance, 3);

    assert!(
        Cli::try_parse_from(
            base.iter()
                .chain(["--no-self-drc", "--self-drc-tolerance", "3"].iter())
                .copied()
                .collect::<Vec<_>>(),
        )
        .is_err(),
        "--self-drc-tolerance on a skipped check must fail at parse"
    );

    // `--ripup-mode`: every posture parses; an unknown value is a
    // parse error, not a silent default.
    for (value, want) in [
        ("both-parties", RipupArg::BothParties),
        ("displacer", RipupArg::Displacer),
        ("res-hist", RipupArg::ResHist),
    ] {
        let cli = Cli::try_parse_from(
            base.iter()
                .chain(["--ripup-mode", value].iter())
                .copied()
                .collect::<Vec<_>>(),
        )
        .expect("drt argv parses");
        let Commands::Drt(args) = cli.command else {
            panic!("expected Commands::Drt");
        };
        assert_eq!(args.ripup, want, "--ripup-mode {value}");
    }
    assert!(
        Cli::try_parse_from(
            base.iter()
                .chain(["--ripup-mode", "bogus"].iter())
                .copied()
                .collect::<Vec<_>>(),
        )
        .is_err(),
        "--ripup-mode bogus must fail at parse"
    );

    // The wave-steer flag pair: last one wins; a bare argv leaves
    // both false — steering-on is the `MazeConfig` resolution
    // (`wave_steer || !no_wave_steer`), not a parse state.
    let cli = Cli::try_parse_from(base.to_vec()).expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert!(!args.wave_steer && !args.no_wave_steer);

    for (flags, want_on, want_off) in [
        (vec!["--wave-steer"], true, false),
        (vec!["--no-wave-steer"], false, true),
        (vec!["--no-wave-steer", "--wave-steer"], true, false),
        (vec!["--wave-steer", "--no-wave-steer"], false, true),
    ] {
        let cli = Cli::try_parse_from(
            base.iter()
                .chain(flags.iter())
                .copied()
                .collect::<Vec<_>>(),
        )
        .expect("drt argv parses");
        let Commands::Drt(args) = cli.command else {
            panic!("expected Commands::Drt");
        };
        assert_eq!(
            (args.wave_steer, args.no_wave_steer),
            (want_on, want_off),
            "{flags:?}"
        );
    }

    // `--preset quality` is sugar for the measured s4+displacer
    // argv: the knobs stay at their defaults (the preset does not
    // ride on explicit-knob state) and the expansion table is
    // pinned literally.
    assert_eq!(PresetArg::Quality.posture(), (4, RipupArg::Displacer));

    let cli = Cli::try_parse_from(
        base.iter()
            .chain(["--preset", "quality"].iter())
            .copied()
            .collect::<Vec<_>>(),
    )
    .expect("drt argv parses");
    let Commands::Drt(args) = cli.command else {
        panic!("expected Commands::Drt");
    };
    assert_eq!(args.preset, Some(PresetArg::Quality));
    assert_eq!(args.res_hist_step, 0);
    assert_eq!(args.ripup, RipupArg::BothParties);

    // The preset IS those flags: combining it with either
    // constituent is a parse error — even at the default value —
    // while every other knob stays free.
    for conflict in [
        vec!["--preset", "quality", "--res-hist-step", "4"],
        vec!["--preset", "quality", "--res-hist-step", "0"],
        vec!["--preset", "quality", "--ripup-mode", "displacer"],
        vec!["--preset", "quality", "--ripup-mode", "both-parties"],
        vec!["--preset", "quality", "--preset", "quality"],
    ] {
        assert!(
            Cli::try_parse_from(
                base.iter()
                    .chain(conflict.iter())
                    .copied()
                    .collect::<Vec<_>>(),
            )
            .is_err(),
            "{conflict:?} must fail at parse"
        );
    }
    assert!(
        Cli::try_parse_from(
            base.iter()
                .chain(["--preset", "bogus"].iter())
                .copied()
                .collect::<Vec<_>>(),
        )
        .is_err(),
        "--preset bogus must fail at parse"
    );

    for extra in [
        vec!["--preset", "quality", "--max-iters", "2"],
        vec!["--preset", "quality", "--occ", "disabled"],
    ] {
        assert!(
            Cli::try_parse_from(
                base.iter()
                    .chain(extra.iter())
                    .copied()
                    .collect::<Vec<_>>(),
            )
            .is_ok(),
            "{extra:?} must parse"
        );
    }
}

/// The emitted-DEF subset check is default-on and its findings
/// gate the exit code. `--occ disabled` is the injected violation —
/// real wires committed at real sub-bound gaps by the real router,
/// scored on the real emitted text (`test_emit_fail_proof` Arm B),
/// not a mocked report.
#[test]
fn cli_drt_selfdrc_gates_exit() {
    let hd = sky130_hd();
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let placed = gcd.join("gcd.placed.def");
    let guide = gcd.join("gcd.guide");

    let drt_argv = |out: &Path, extra: &[&str]| {
        let mut argv = vec![
            "grus-eda",
            "drt",
            "--tlef",
            tlef.to_str().unwrap(),
            "--lef",
            lef.to_str().unwrap(),
            "--def",
            placed.to_str().unwrap(),
            "--guide",
            guide.to_str().unwrap(),
            "--out-def",
            out.to_str().unwrap(),
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv).unwrap()
    };

    // Clean arm: gcd's pinned self-DRC is findings_total=0 — and
    // the steered unrouted=70 connectivity census must not trip
    // the gate.
    let clean_def = std::env::temp_dir().join("grus_cli_test_drt_clean.def");
    run(drt_argv(&clean_def, &[])).expect("clean emit must exit 0");

    // Injected arm: occupancy off commits wires across sub-bound
    // gaps; the checker must see them on the emitted text and the
    // run must fail while the DEF artifact stays written.
    let viol_def = std::env::temp_dir().join("grus_cli_test_drt_viol.def");
    let err = run(drt_argv(&viol_def, &["--occ", "disabled"]))
        .expect_err("self-DRC findings must fail the run");
    let msg = err.to_string();
    let findings: usize = msg
        .strip_prefix("self_drc findings_total=")
        .unwrap_or_else(|| panic!("error must name findings_total, got: {msg}"))
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .expect("findings_total parses");
    assert!(
        findings > 0,
        "injected violation must report findings, got: {msg}"
    );
    assert!(
        viol_def.exists(),
        "the routed DEF is still written on a failing verdict"
    );

    // Tolerated arm: a budget absorbs the same findings.
    let tol_def = std::env::temp_dir().join("grus_cli_test_drt_tol.def");
    run(drt_argv(
        &tol_def,
        &["--occ", "disabled", "--self-drc-tolerance", "1000000"],
    ))
    .expect("findings within --self-drc-tolerance must exit 0");

    // Skipped arm: the opt-out keeps exit 0.
    let skip_def = std::env::temp_dir().join("grus_cli_test_drt_skip.def");
    run(drt_argv(&skip_def, &["--occ", "disabled", "--no-self-drc"]))
        .expect("--no-self-drc must exit 0");

    for p in [&clean_def, &viol_def, &tol_def, &skip_def] {
        let _ = std::fs::remove_file(p);
    }
}

/// `--preset quality` must emit the byte-identical DEF of the
/// explicit `--res-hist-step 4 --ripup-mode displacer` argv it
/// stands for — the preset is sugar, not a new posture. Self-DRC
/// stays default-on: gcd's s4 posture emits 0 findings, so both
/// legs exit 0 through the real verdict path.
#[test]
fn cli_drt_preset_quality_byte_identical() {
    let hd = sky130_hd();
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let placed = gcd.join("gcd.placed.def");
    let guide = gcd.join("gcd.guide");

    let drt_argv = |out: &Path, extra: &[&str]| {
        let mut argv = vec![
            "grus-eda",
            "drt",
            "--tlef",
            tlef.to_str().unwrap(),
            "--lef",
            lef.to_str().unwrap(),
            "--def",
            placed.to_str().unwrap(),
            "--guide",
            guide.to_str().unwrap(),
            "--out-def",
            out.to_str().unwrap(),
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv).unwrap()
    };

    let preset_def = std::env::temp_dir().join("grus_cli_test_drt_preset.def");
    let explicit_def = std::env::temp_dir().join("grus_cli_test_drt_explicit.def");
    run(drt_argv(&preset_def, &["--preset", "quality"]))
        .expect("preset leg must exit 0");
    run(drt_argv(
        &explicit_def,
        &["--res-hist-step", "4", "--ripup-mode", "displacer"],
    ))
    .expect("explicit-flag leg must exit 0");

    let preset_bytes = std::fs::read(&preset_def).unwrap();
    let explicit_bytes = std::fs::read(&explicit_def).unwrap();
    println!(
        "preset bytes={} explicit bytes={}",
        preset_bytes.len(),
        explicit_bytes.len()
    );
    assert_eq!(
        preset_bytes, explicit_bytes,
        "--preset quality must emit the byte-identical DEF of \
         --res-hist-step 4 --ripup-mode displacer"
    );

    for p in [&preset_def, &explicit_def] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn check_top_name_matching_rules() {
    let actual = "$paramod$abc\\sub\\picorv32";

    assert!(check_top_name(Some(actual), "netlist", actual).is_ok());
    assert!(check_top_name(Some("picorv32"), "netlist", actual).is_ok());
    assert!(check_top_name(None, "netlist", actual).is_ok());

    for top in ["sub", "$paramod$abc", "corv32", "picorv", "picorv32x", ""] {
        let err = check_top_name(Some(top), "netlist", actual).unwrap_err();
        assert!(err.to_string().contains("does not match --top"));
    }
}

#[test]
fn sdc_examples_parse() {
    let doc = include_str!("../../../docs/sdc-examples.md");
    let blocks: Vec<&str> = doc
        .split("```sdc")
        .skip(1)
        .map(|rest| rest.split("```").next().unwrap())
        .collect();
    assert_eq!(blocks.len(), 3);
    for block in blocks {
        grus_eda_core::sta::parse_sdc(block).expect("documented SDC example must parse");
    }
}

#[test]
fn cli_end_to_end_gcd_flow_and_validation() {
    let hd = sky130_hd();
    let lib = require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let out_def = std::env::temp_dir().join("grus_cli_test_gcd_placed.def");

    // 1. --top mismatches and missing --tlef/--lef must fail loudly
    let err_missing_lef = run(Cli::try_parse_from([
        "grus-eda",
        "check-e0",
        "--lib",
        lib.to_str().unwrap(),
        "--def",
        gcd.join("gcd.placed.def").to_str().unwrap(),
    ])
    .unwrap());
    assert!(
        err_missing_lef.is_err(),
        "check-e0 with --def but no --tlef/--lef must fail"
    );

    let err_top = run(Cli::try_parse_from([
        "grus-eda",
        "check-e0",
        "--lib",
        lib.to_str().unwrap(),
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--json",
        gcd.join("gcd.synth.json").to_str().unwrap(),
        "--top",
        "wrong_module",
    ])
    .unwrap());
    assert!(err_top.is_err(), "mismatched --top must fail");

    // 2. E0: check-e0 across Liberty, LEF, JSON, Verilog, DEF. `--top` is
    // omitted: single-top inputs auto-select through all three readers.
    run(Cli::try_parse_from([
        "grus-eda",
        "check-e0",
        "--lib",
        lib.to_str().unwrap(),
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--json",
        gcd.join("gcd.synth.json").to_str().unwrap(),
        "--verilog",
        gcd.join("gcd.synth.v").to_str().unwrap(),
        "--def",
        gcd.join("gcd.placed.def").to_str().unwrap(),
    ])
    .unwrap())
    .expect("check-e0 must succeed");

    // floorplan auto-selects the single module the same way.
    let fp_def = std::env::temp_dir().join("grus_cli_test_gcd_floorplan.def");
    run(Cli::try_parse_from([
        "grus-eda",
        "floorplan",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--json",
        gcd.join("gcd.synth.json").to_str().unwrap(),
        "--out",
        fp_def.to_str().unwrap(),
    ])
    .unwrap())
    .expect("floorplan without --top must succeed");
    let _ = std::fs::remove_file(&fp_def);

    // 3. E2: place -> out_def
    run(Cli::try_parse_from([
        "grus-eda",
        "place",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--def",
        gcd.join("gcd.floorplan.def").to_str().unwrap(),
        "--out-def",
        out_def.to_str().unwrap(),
    ])
    .unwrap())
    .expect("place must succeed");

    // 4. E1: congestion on newly placed DEF with --heatmap and --layer-adjust
    run(Cli::try_parse_from([
        "grus-eda",
        "congestion",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--def",
        out_def.to_str().unwrap(),
        "--layer-adjust",
        "0.2",
        "--heatmap",
    ])
    .unwrap())
    .expect("congestion must succeed");

    // 5. E3: zero-wire, placement RC on placed out_def, and routed SPEF
    let sdc_p = gcd.join("gcd.sdc");
    let spef_p = gcd.join("gcd.routed.spef");
    for extra in [
        vec![],
        vec!["--parasitics", "placement"],
        vec!["--parasitics", "spef", "--spef", spef_p.to_str().unwrap()],
    ] {
        let mut argv = vec![
            "grus-eda",
            "sta",
            "--lib",
            lib.to_str().unwrap(),
            "--tlef",
            tlef.to_str().unwrap(),
            "--lef",
            lef.to_str().unwrap(),
            "--def",
            out_def.to_str().unwrap(),
            "--sdc",
            sdc_p.to_str().unwrap(),
        ];
        argv.extend(extra);
        run(Cli::try_parse_from(argv).unwrap()).expect("sta must succeed");
    }

    // Reject contradictory --parasitics placement --spef
    let err_sta = run(Cli::try_parse_from([
        "grus-eda",
        "sta",
        "--lib",
        lib.to_str().unwrap(),
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--def",
        out_def.to_str().unwrap(),
        "--sdc",
        sdc_p.to_str().unwrap(),
        "--parasitics",
        "placement",
        "--spef",
        spef_p.to_str().unwrap(),
    ])
    .unwrap());
    assert!(
        err_sta.is_err(),
        "contradictory --parasitics placement --spef must fail"
    );

    let _ = std::fs::remove_file(&out_def);
}

/// `place --diag-json` is opt-in instrumentation: the placed DEF must be
/// byte-identical with and without the flag, and the JSON carries the
/// per-net HPWL schema (schema_version 1) at both GP boundaries.
#[test]
fn cli_place_diag_json() {
    let hd = sky130_hd();
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let floorplan = gcd.join("gcd.floorplan.def");
    let tag = format!("{}_{:?}", std::process::id(), std::thread::current().id());
    let out_plain = std::env::temp_dir().join(format!("grus_cli_place_plain_{tag}.def"));
    let out_diag = std::env::temp_dir().join(format!("grus_cli_place_diag_{tag}.def"));
    let diag_json = std::env::temp_dir().join(format!("grus_cli_place_diag_{tag}.json"));

    let place_argv = |out: &Path, extra: &[&str]| {
        let mut argv = vec![
            "grus-eda",
            "place",
            "--tlef",
            tlef.to_str().unwrap(),
            "--lef",
            lef.to_str().unwrap(),
            "--def",
            floorplan.to_str().unwrap(),
            "--out-def",
            out.to_str().unwrap(),
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv).unwrap()
    };

    run(place_argv(&out_plain, &[])).expect("place without --diag-json must succeed");
    run(place_argv(
        &out_diag,
        &[
            "--diag-json",
            diag_json.to_str().unwrap(),
        ],
    ))
    .expect("place with --diag-json must succeed");

    let plain_bytes = std::fs::read(&out_plain).expect("plain DEF reads");
    let diag_bytes = std::fs::read(&out_diag).expect("diag DEF reads");
    assert_eq!(
        plain_bytes, diag_bytes,
        "--diag-json must not change the placed DEF"
    );

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&diag_json).expect("diag JSON reads"))
            .expect("diag JSON parses");

    assert_eq!(report["schema_version"].as_u64().unwrap(), 1);
    assert_eq!(report["wirelength_unit"].as_str().unwrap(), "um");
    assert_eq!(report["design"].as_str().unwrap(), "gcd");
    assert_eq!(report["dbu_per_micron"].as_u64().unwrap(), 1000);
    assert!(report["position_basis"].as_str().unwrap().contains("microns"));

    let solver = &report["solver"];
    assert!(solver["iterations"].as_u64().unwrap() > 0);
    assert!(solver["final_overflow"].as_f64().unwrap().is_finite());
    assert!(solver["final_hpwl_um"].as_f64().unwrap().is_finite());

    let phases = &report["phases"];
    let cg = &phases["cg_initial_place"];
    let gp = &phases["global_placement"];
    let cg_count = cg["net_count"].as_u64().unwrap() as usize;
    let gp_count = gp["net_count"].as_u64().unwrap() as usize;
    assert_eq!(cg_count, gp_count);
    assert_eq!(cg["nets"].as_array().unwrap().len(), cg_count);
    assert_eq!(gp["nets"].as_array().unwrap().len(), gp_count);
    assert!(cg_count > 0);

    assert!(cg["total_hpwl_um"].as_f64().unwrap().is_finite());
    let gp_total = gp["total_hpwl_um"].as_f64().unwrap();
    let final_hpwl = solver["final_hpwl_um"].as_f64().unwrap();
    assert!(
        (gp_total - final_hpwl).abs() < 1e-6,
        "global_placement.total_hpwl_um ({gp_total}) must equal solver.final_hpwl_um ({final_hpwl})"
    );

    for phase in [cg, gp] {
        for (i, net) in phase["nets"].as_array().unwrap().iter().enumerate() {
            assert_eq!(net["net_id"].as_u64().unwrap(), i as u64);
            assert!(!net["name"].as_str().unwrap().is_empty());
            assert!(net["pin_count"].as_u64().is_some());
            assert!(net["hpwl_um"].as_f64().unwrap().is_finite());
        }
    }

    for p in [&out_plain, &out_diag, &diag_json] {
        let _ = std::fs::remove_file(p);
    }
}

/// E7 antenna boundary: an `antenna::check` refusal (here an
/// injected macro-scope `ANTENNACUMROUTINGPLUSCUT`, counted as
/// unmodeled LEF antenna data) must degrade the antenna section
/// to "unavailable" — the 50-rule report, the JSON artifact, and
/// the Ok exit are produced exactly as without it. The stderr
/// `warning:` line is verified manually once (stderr is not
/// captured in-process).
#[test]
fn cli_drc_antenna_refusal_still_reports() {
    let hd = sky130_hd();
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let routed = require(gcd.join("gcd.routed.def"));

    // Inject `ANTENNACUMROUTINGPLUSCUT 1.0 ;` immediately after the
    // first `MACRO <name>` line: macro scope routes it to
    // `count_unmodeled_antenna`, which `antenna::check` refuses on.
    let lef_text = std::fs::read_to_string(&lef).expect("cell LEF reads");
    let mut injected = String::with_capacity(lef_text.len() + 64);
    let mut done = false;
    for line in lef_text.lines() {
        injected.push_str(line);
        injected.push('\n');
        if !done && line.starts_with("MACRO ") {
            injected.push_str("  ANTENNACUMROUTINGPLUSCUT 1.0 ;\n");
            done = true;
        }
    }
    assert!(done, "fixture LEF carries a MACRO line");
    let lef_path = std::env::temp_dir().join("grus_cli_test_drc_antennarefuse.lef");
    std::fs::write(&lef_path, injected).expect("temp LEF writes");
    let json_path = std::env::temp_dir().join("grus_cli_test_drc_antennarefuse.json");

    run(Cli::try_parse_from([
        "grus-eda",
        "drc",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef_path.to_str().unwrap(),
        "--def",
        routed.to_str().unwrap(),
        "--json",
        json_path.to_str().unwrap(),
    ])
    .unwrap())
    .expect("antenna refusal must not fail the drc command");

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&json_path).expect("report JSON"))
            .expect("report JSON parses");
    assert!(
        report.get("antenna").is_some_and(|v| v.is_null()),
        "refused antenna reports null: {report}"
    );
    let reason = report["antenna_error"]
        .as_str()
        .expect("antenna_error names the refusal");
    assert!(
        reason.contains("ANTENNACUMROUTINGPLUSCUT"),
        "antenna_error names the keyword: {reason}"
    );
    assert_eq!(
        report["rules"].as_array().expect("rules array").len(),
        grus_eda_core::drc::report::IMPLEMENTED_RULES,
        "the 50-rule report is produced in full"
    );

    let _ = std::fs::remove_file(&lef_path);
    let _ = std::fs::remove_file(&json_path);
}

#[test]
fn cli_sta_json_and_strict() {
    let hd = sky130_hd();
    let lib = require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let def = gcd.join("gcd.placed.def");
    let sdc = gcd.join("gcd.sdc");
    let sta_argv = |extra: &[&str]| {
        let mut argv = vec![
            "grus-eda",
            "sta",
            "--lib",
            lib.to_str().unwrap(),
            "--tlef",
            tlef.to_str().unwrap(),
            "--lef",
            lef.to_str().unwrap(),
            "--def",
            def.to_str().unwrap(),
            "--sdc",
            sdc.to_str().unwrap(),
        ];
        argv.extend_from_slice(extra);
        Cli::try_parse_from(argv).unwrap()
    };

    // gcd.placed.def has 93 unmapped welltap cells, so --strict must fail.
    let json_path = std::env::temp_dir().join("grus_cli_test_sta.json");
    run(sta_argv(&["--json", json_path.to_str().unwrap()])).expect("sta must succeed");
    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&json_path).expect("report JSON"))
            .expect("JSON parses");
    assert_eq!(report["skipped"]["unmapped_cells"].as_u64().unwrap(), 93);
    assert!(report["skipped"]["total_arcs"].as_u64().unwrap() > 0);

    let err = run(sta_argv(&["--strict"]));
    assert!(err.is_err(), "--strict must fail when cells were skipped");

    let _ = std::fs::remove_file(&json_path);
}

/// E5: `cts` parses, runs on gcd.placed.def, and the emitted DEF
/// re-parses and legalizes; `--report` JSON carries the census.
#[test]
fn cli_cts_parse_and_gcd_e2e() {
    let full = [
        "grus-eda",
        "cts",
        "--tlef",
        "a",
        "--lef",
        "b",
        "--lib",
        "c",
        "--def",
        "d",
        "--sdc",
        "e",
        "--def-out",
        "f",
    ];
    assert!(Cli::try_parse_from(full).is_ok());
    for drop in ["--tlef", "--lef", "--lib", "--def", "--sdc", "--def-out"] {
        let argv: Vec<&str> = full
            .chunks(2)
            .skip(1)
            .flat_map(|kv| {
                if kv[0] == drop {
                    Vec::new()
                } else {
                    kv.to_vec()
                }
            })
            .collect();
        let mut argv = argv;
        argv.insert(0, "grus-eda");
        argv.insert(1, "cts");
        assert!(
            Cli::try_parse_from(argv).is_err(),
            "cts without {drop} must fail"
        );
    }

    let hd = sky130_hd();
    let lib = require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let out_def = std::env::temp_dir().join("grus_cli_test_cts_gcd.def");
    let report_path = std::env::temp_dir().join("grus_cli_test_cts_gcd.json");

    run(Cli::try_parse_from([
        "grus-eda",
        "cts",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--lib",
        lib.to_str().unwrap(),
        "--def",
        gcd.join("gcd.placed.def").to_str().unwrap(),
        "--sdc",
        gcd.join("gcd.cts.sdc").to_str().unwrap(),
        "--def-out",
        out_def.to_str().unwrap(),
        "--report",
        report_path.to_str().unwrap(),
    ])
    .unwrap())
    .expect("cts must succeed");

    // The emitted DEF re-parses and passes legality.
    let mut interner = grus_eda_core::interner::StringInterner::new();
    let (tech_db, _) =
        grus_eda_core::readers::load_tech_db(&tlef, &lef, &mut interner).expect("tech DB reload");
    let db2 =
        grus_eda_core::readers::parse_def(&out_def, &tech_db, None).expect("re-parse CTS DEF");
    grus_eda_core::placement::verify_legality(&db2, &tech_db).expect("CTS DEF passes legality");

    let report: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report_path).expect("report JSON"))
            .expect("report JSON parses");
    assert_eq!(report["design"].as_str().unwrap(), "gcd");
    assert_eq!(report["sinks"].as_u64().unwrap(), 35);
    assert_eq!(report["tree_depth"].as_u64().unwrap(), 2);
    assert!(report["inserted_instances"].as_u64().unwrap() > 0);
    assert!(report["clock_net_wirelength_um"].as_f64().unwrap() > 0.0);

    let _ = std::fs::remove_file(&out_def);
    let _ = std::fs::remove_file(&report_path);
}

fn cts_base_argv() -> Vec<&'static str> {
    vec![
        "grus-eda", "cts", "--tlef", "a", "--lef", "b", "--lib", "c", "--def", "d", "--sdc", "e",
        "--def-out", "f",
    ]
}

fn cts_args(argv: &[&str]) -> CtsArgs {
    let cli = Cli::try_parse_from(argv).expect("cts argv parses");
    let Commands::Cts(args) = cli.command else {
        panic!("expected Commands::Cts");
    };
    args
}

#[test]
fn cli_cts_config_flags() {
    // No flags: cts_config() is field-for-field CtsConfig::default().
    let default = grus_eda_core::cts::CtsConfig::default();
    let config = cts_args(&cts_base_argv()).cts_config();
    assert_eq!(config.buf_list, default.buf_list);
    assert_eq!(config.root_buf, default.root_buf);
    assert_eq!(config.max_loads, default.max_loads);
    assert_eq!(config.wire_layer, default.wire_layer);
    assert_eq!(config.dummy_cells, default.dummy_cells);

    // Flags override: comma + whitespace split, order preserved.
    let mut argv = cts_base_argv();
    argv.extend([
        "--buf-list",
        "foo, bar   baz",
        "--root-buf",
        "root_x",
        "--wire-layer",
        "Metal2",
        "--max-loads",
        "4",
        "--dummy-cells",
        "d1, d2   d3",
    ]);
    let args = cts_args(&argv);
    let Some(CtsBufList(names)) = &args.buf_list else {
        panic!("--buf-list must parse into Some(CtsBufList)");
    };
    assert_eq!(
        names.iter().map(String::as_str).collect::<Vec<_>>(),
        ["foo", "bar", "baz"]
    );
    let Some(CtsDummyCells(dnames)) = &args.dummy_cells else {
        panic!("--dummy-cells must parse into Some(CtsDummyCells)");
    };
    assert_eq!(
        dnames.iter().map(String::as_str).collect::<Vec<_>>(),
        ["d1", "d2", "d3"]
    );
    let config = args.cts_config();
    assert_eq!(config.buf_list, ["foo", "bar", "baz"]);
    assert_eq!(config.root_buf, "root_x");
    assert_eq!(config.wire_layer, "Metal2");
    assert_eq!(config.max_loads, 4);
    assert_eq!(config.dummy_cells, ["d1", "d2", "d3"]);

    // Empty --buf-list / --dummy-cells are clap usage errors before
    // any file load.
    for empty in ["", "   ", " , ", ",,"] {
        let mut argv = cts_base_argv();
        argv.extend(["--buf-list", empty]);
        assert!(
            Cli::try_parse_from(argv).is_err(),
            "--buf-list {empty:?} must be a parse error"
        );
        let mut argv = cts_base_argv();
        argv.extend(["--dummy-cells", empty]);
        assert!(
            Cli::try_parse_from(argv).is_err(),
            "--dummy-cells {empty:?} must be a parse error"
        );
    }

    // --help documents the five flags, their defaults, and the ordering.
    let err = Cli::try_parse_from(["grus-eda", "cts", "--help"])
        .expect_err("cts --help exits via DisplayHelp");
    assert_eq!(err.kind(), clap::error::ErrorKind::DisplayHelp);
    let help = err.to_string();
    for needle in [
        "--buf-list",
        "--root-buf",
        "--wire-layer",
        "--max-loads",
        "--dummy-cells",
        "strongest",
        "tie-break",
        "sky130_fd_sc_hd__clkbuf_8",
        "sky130_fd_sc_hd__clkbuf_4",
        "sky130_fd_sc_hd__clkbuf_2",
        "sky130_fd_sc_hd__clkbuf_1 sky130_fd_sc_hd__clkbuf_2",
        "sky130_fd_sc_hd__clkbuf_16",
        "sky130_fd_sc_hd__clkinv_2",
        "sky130_fd_sc_hd__inv_6",
        "met2",
        "(default: 8)",
    ] {
        assert!(help.contains(needle), "cts --help missing {needle:?}");
    }
}

/// A non-default `--buf-list` must reach `run_cts`: a bogus macro in
/// the list fails inside `run_cts` naming that macro, before any
/// output is written.
#[test]
fn cli_cts_nondefault_buf_list_reaches_run_cts() {
    let hd = sky130_hd();
    let lib = require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let tag = format!("{}_{:?}", std::process::id(), std::thread::current().id());
    let out_def = std::env::temp_dir().join(format!("grus_cli_cts_flags_{tag}.def"));
    let report_path = std::env::temp_dir().join(format!("grus_cli_cts_flags_{tag}.json"));

    let err = run(Cli::try_parse_from([
        "grus-eda",
        "cts",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--lib",
        lib.to_str().unwrap(),
        "--def",
        gcd.join("gcd.placed.def").to_str().unwrap(),
        "--sdc",
        gcd.join("gcd.cts.sdc").to_str().unwrap(),
        "--def-out",
        out_def.to_str().unwrap(),
        "--report",
        report_path.to_str().unwrap(),
        "--buf-list",
        "sky130_fd_sc_hd__clkbuf_8,cts_probe_missing_buf",
    ])
    .unwrap())
    .expect_err("bogus buf_list macro must fail inside run_cts");
    assert!(
        format!("{err:#}").contains("cts_probe_missing_buf"),
        "run_cts error must name the non-default macro: {err:#}"
    );
    assert!(!out_def.exists(), "no DEF may be written on cts failure");
    assert!(!report_path.exists(), "no report may be written on cts failure");
}

/// A non-default `--dummy-cells` must reach `repair_clock_levels`'s
/// `dummy_candidates`: a bogus macro in the list fails inside
/// `run_cts` naming that macro, before any output is written.
#[test]
fn cli_cts_nondefault_dummy_cells_reaches_run_cts() {
    let hd = sky130_hd();
    let lib = require(hd.join("lib/sky130_fd_sc_hd__tt_025C_1v80.lib"));
    let tlef = require(hd.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(hd.join("lef/sky130_fd_sc_hd.lef"));
    let gcd = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs/gcd");
    let tag = format!("{}_{:?}", std::process::id(), std::thread::current().id());
    let out_def = std::env::temp_dir().join(format!("grus_cli_cts_dummy_{tag}.def"));
    let report_path = std::env::temp_dir().join(format!("grus_cli_cts_dummy_{tag}.json"));

    let err = run(Cli::try_parse_from([
        "grus-eda",
        "cts",
        "--tlef",
        tlef.to_str().unwrap(),
        "--lef",
        lef.to_str().unwrap(),
        "--lib",
        lib.to_str().unwrap(),
        "--def",
        gcd.join("gcd.placed.def").to_str().unwrap(),
        "--sdc",
        gcd.join("gcd.cts.sdc").to_str().unwrap(),
        "--def-out",
        out_def.to_str().unwrap(),
        "--report",
        report_path.to_str().unwrap(),
        "--dummy-cells",
        "sky130_fd_sc_hd__clkbuf_1,cts_probe_missing_dummy",
    ])
    .unwrap())
    .expect_err("bogus dummy_cells macro must fail inside run_cts");
    assert!(
        format!("{err:#}").contains("cts_probe_missing_dummy"),
        "run_cts error must name the non-default macro: {err:#}"
    );
    assert!(!out_def.exists(), "no DEF may be written on cts failure");
    assert!(!report_path.exists(), "no report may be written on cts failure");
}

#[test]
fn cli_sta_sweep_parses() {
    let full = [
        "grus-eda",
        "sta-sweep",
        "--corners",
        "c.json",
        "--lib",
        "l.lib",
        "--tlef",
        "t.tlef",
        "--lef",
        "le.lef",
        "--def",
        "d.def",
        "--sdc",
        "s.sdc",
        "--json",
        "out.json",
        "--strict",
    ];
    let cli = Cli::try_parse_from(full).expect("sta-sweep argv parses");
    let Commands::StaSweep(args) = cli.command else {
        panic!("expected Commands::StaSweep");
    };
    assert_eq!(args.corners, PathBuf::from("c.json"));
    assert_eq!(args.lib, PathBuf::from("l.lib"));
    assert_eq!(args.json, Some(PathBuf::from("out.json")));
    assert!(args.strict);
    assert_eq!(args.wire_layer, "met2");

    for drop in ["--corners", "--lib", "--tlef", "--lef", "--def", "--sdc"] {
        // Rebuild argv without the flag/value pair.
        let mut argv: Vec<&str> = vec!["grus-eda", "sta-sweep"];
        let mut skip = false;
        for s in &full[2..] {
            if skip {
                skip = false;
                continue;
            }
            if *s == drop {
                skip = true;
                continue;
            }
            argv.push(s);
        }
        assert!(
            Cli::try_parse_from(argv).is_err(),
            "sta-sweep without {drop} must fail"
        );
    }
}

fn sweep_base_args() -> StaSweepArgs {
    let cli = Cli::try_parse_from([
        "grus-eda",
        "sta-sweep",
        "--corners",
        "c.json",
        "--lib",
        "base.lib",
        "--lib-hold",
        "base_hold.lib",
        "--tlef",
        "t.tlef",
        "--lef",
        "le.lef",
        "--def",
        "d.def",
        "--sdc",
        "base.sdc",
        "--spef",
        "base.spef",
    ])
    .expect("sta-sweep argv parses");
    let Commands::StaSweep(args) = cli.command else {
        panic!("expected Commands::StaSweep");
    };
    args
}

#[test]
fn sta_sweep_effective_args_inherit_and_override() {
    let base = sweep_base_args();

    // A bare corner inherits every base value.
    let c: CornerSpec = serde_json::from_str(r#"{"name":"a"}"#).unwrap();
    let eff = effective_sta_args(&base, &c);
    assert_eq!(eff.lib, PathBuf::from("base.lib"));
    assert_eq!(eff.lib_hold, Some(PathBuf::from("base_hold.lib")));
    assert_eq!(eff.sdc, PathBuf::from("base.sdc"));
    assert_eq!(eff.spef, Some(PathBuf::from("base.spef")));
    assert_eq!(eff.tlef, PathBuf::from("t.tlef"));
    assert_eq!(eff.def, PathBuf::from("d.def"));
    assert_eq!(eff.wire_layer, "met2");
    // Per-run-only fields are neutralized for the sweep.
    assert!(eff.spef_out.is_none() && eff.json.is_none());
    assert_eq!(eff.paths, 0);
    assert!(!eff.strict);

    // Overrides win per field; absent fields still inherit.
    let c: CornerSpec = serde_json::from_str(
        r#"{"name":"b","lib":"b.lib","spef":"b.spef","sdc":"b.sdc"}"#,
    )
    .unwrap();
    let eff = effective_sta_args(&base, &c);
    assert_eq!(eff.lib, PathBuf::from("b.lib"));
    assert_eq!(eff.spef, Some(PathBuf::from("b.spef")));
    assert_eq!(eff.sdc, PathBuf::from("b.sdc"));
    assert_eq!(eff.lib_hold, Some(PathBuf::from("base_hold.lib")));
}

#[test]
fn sta_sweep_load_corner_table_validation() {
    let dir = std::env::temp_dir().join("grus_cli_test_sta_sweep");
    std::fs::create_dir_all(&dir).unwrap();
    let write = |name: &str, body: &str| {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        p
    };

    let ok = write("ok.json", r#"{"corners":[{"name":"a"},{"name":"b","lib":"x.lib"}]}"#);
    let table = load_corner_table(&ok).expect("minimal table loads");
    assert_eq!(table.corners.len(), 2);
    assert_eq!(table.corners[1].lib, Some(PathBuf::from("x.lib")));

    // Unknown fields are rejected (typo guard, e.g. `libhold`).
    let bad = write("bad.json", r#"{"corners":[{"name":"a","libhold":"x"}]}"#);
    assert!(load_corner_table(&bad).is_err());

    for (name, body) in [
        ("empty.json", r#"{"corners":[]}"#),
        ("blank.json", r#"{"corners":[{"name":"   "}]}"#),
        (
            "dup.json",
            r#"{"corners":[{"name":"a"},{"name":"a"}]}"#,
        ),
        ("notjson.json", "this is not json"),
    ] {
        let p = write(name, body);
        assert!(
            load_corner_table(&p).is_err(),
            "{name} must be rejected"
        );
    }
    assert!(load_corner_table(&dir.join("missing.json")).is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

fn sweep_row(name: &str, wns_max: f32, wns_min: f32) -> CornerRow {
    CornerRow {
        name: name.to_string(),
        lib: PathBuf::from("l.lib"),
        lib_hold: None,
        spef: None,
        sdc: PathBuf::from("s.sdc"),
        parasitics: Some("zero wire"),
        wns_max_ns: finite_or_none(wns_max),
        tns_max_ns: Some(0.0),
        wns_min_ns: finite_or_none(wns_min),
        tns_min_ns: Some(0.0),
        setup_violations: Some(0),
        hold_violations: Some(0),
        endpoints: Some(53),
        wall_ms: 1.0,
        skipped_clean: true,
        error: None,
    }
}

#[test]
fn sta_sweep_worst_corners_argmin_and_exclusions() {
    let mut rows = vec![
        sweep_row("tt", 1.5, 0.4),
        sweep_row("ss", -0.5, 0.9),
        sweep_row("ff", 0.2, -0.1),
    ];
    let worst = worst_corners(&rows);
    assert_eq!(worst.wns_max_ns.as_deref(), Some("ss"));
    assert_eq!(worst.wns_min_ns.as_deref(), Some("ff"));
    assert_eq!(worst.tns_max_ns.as_deref(), Some("tt")); // all tns = 0.0, first wins

    // Ties resolve to the earliest row in file order.
    let tied = vec![sweep_row("a", -0.5, 0.0), sweep_row("b", -0.5, 0.0)];
    assert_eq!(worst_corners(&tied).wns_max_ns.as_deref(), Some("a"));

    // Error rows and null metrics are excluded; a metric with no
    // eligible row reports None.
    let mut err = sweep_row("bad", 1.0, 1.0);
    err.error = Some("boom".to_string());
    err.wns_max_ns = None;
    err.wns_min_ns = None;
    let mut inf = sweep_row("inf", f32::INFINITY, f32::NEG_INFINITY);
    inf.tns_max_ns = None;
    inf.tns_min_ns = None;
    rows.push(err);
    rows.push(inf);
    let worst = worst_corners(&rows);
    assert_eq!(worst.wns_max_ns.as_deref(), Some("ss"));
    assert_eq!(worst.wns_min_ns.as_deref(), Some("ff"));
    // "inf" has finite wns? INFINITY -> finite_or_none -> None, so its
    // metrics never compete; tns_max_ns is None on it too.
    assert_eq!(worst.tns_max_ns.as_deref(), Some("tt"));

    let all_err = vec![CornerRow {
        error: Some("x".into()),
        ..sweep_row("e", 1.0, 1.0)
    }];
    let worst = worst_corners(&all_err);
    assert!(worst.wns_max_ns.is_none() && worst.tns_min_ns.is_none());
}

#[test]
fn sta_sweep_format_table_and_json() {
    let rows = vec![
        sweep_row("tt", 1.5, 0.4),
        {
            let mut r = sweep_row("bad", 0.0, 0.0);
            r.error = Some("failed to load lib |with| pipe\nsecond line".to_string());
            r.parasitics = None;
            r.wns_max_ns = None;
            r.setup_violations = None;
            r.endpoints = None;
            r
        },
    ];
    let worst = worst_corners(&rows);
    let table = format_sweep_table(&rows, &worst);
    assert!(table.contains("| corner | parasitics |"));
    assert!(table.contains("| tt | zero wire |"));
    assert!(table.contains("| bad | - | error: failed to load lib \\|with\\| pipe second line |"));
    assert!(table.contains("worst: setup wns=tt"));
    assert!(table.contains("(all MET)"));

    // The aggregate JSON round-trips with null metrics on the error row.
    let report = SweepReport {
        inputs: SweepInputs {
            tlef: Path::new("t.tlef"),
            lef: Path::new("l.lef"),
            def: Path::new("d.def"),
            sdc: Path::new("s.sdc"),
            wire_layer: "met2",
            guide: None,
        },
        corners: &rows,
        worst: &worst,
    };
    let json = serde_json::to_string_pretty(&report).unwrap();
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["corners"][1]["error"].as_str().unwrap(), "failed to load lib |with| pipe\nsecond line");
    assert!(v["corners"][1]["wns_max_ns"].is_null());
    assert!(v["corners"][1]["setup_violations"].is_null());
    assert_eq!(v["worst"]["wns_max_ns"].as_str().unwrap(), "tt");
    assert_eq!(v["corners"][0]["endpoints"].as_u64().unwrap(), 53);
}
