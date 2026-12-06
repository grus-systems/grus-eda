use anyhow::Context as _;
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Loads the tech DB and reports skipped top-level LEF statements on stderr.
fn load_lef_tech_db(
    tlef: &Path,
    lef: &Path,
    interner: &mut grus_eda_core::interner::StringInterner,
) -> anyhow::Result<grus_eda_core::tech_db::TechDb> {
    let (tech_db, report) = grus_eda_core::readers::load_tech_db(tlef, lef, interner)?;
    print_lef_skip_summary(&report);
    Ok(tech_db)
}

fn print_lef_skip_summary(report: &grus_eda_core::readers::LefSkipReport) {
    if report.skipped.is_empty() {
        return;
    }
    let total = report.total();
    // Count descending, keyword ascending for determinism.
    let mut parts: Vec<_> = report.skipped.iter().collect();
    parts.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    let detail = parts
        .iter()
        .map(|(k, v)| format!("{k} x{v}"))
        .collect::<Vec<_>>()
        .join(", ");
    eprintln!("lef: skipped {total} statements ({detail})");
}

#[derive(Parser, Debug)]
#[command(
    name = "grus-eda",
    author = "Grus Systems",
    version,
    about = "Physical-design research toolkit for sky130hd"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// E0: Verify Liberty, LEF, DEF, and Netlist counts against OpenSTA/OpenROAD
    #[command(name = "check-e0")]
    CheckE0(CheckE0Args),

    /// Generate a floorplan DEF from a gate-level netlist (Yosys JSON or Verilog)
    #[command(name = "floorplan")]
    Floorplan(FloorplanArgs),

    /// E1: Estimate global-routing congestion directly from placed DEF
    Congestion(CongestionArgs),

    /// E4: Global routing — committed edge paths emitted as an OpenROAD-format route guide
    #[command(name = "route")]
    Route(RouteArgs),

    /// E2: Global placement + Abacus legalization, emitting placed DEF
    Place(PlaceArgs),

    /// E3: Static timing analysis (zero-wire, placement-based RC, or SPEF)
    Sta(StaArgs),

    /// E3: Multi-corner STA sweep — per-corner WNS/TNS aggregation over a corner table
    #[command(name = "sta-sweep")]
    StaSweep(StaSweepArgs),

    /// N7: Power estimation from VCD or SAIF switching activity (leakage + switching + internal)
    #[command(name = "power")]
    Power(PowerArgs),

    /// E5: Clock-tree synthesis — balanced buffer tree + legalized CTS DEF
    #[command(name = "cts")]
    Cts(CtsArgs),

    /// E8: Sparse DC IR-drop solve on extracted PDN meshes
    #[command(name = "irdrop")]
    Irdrop(IrdropArgs),

    /// E7: LEF+DEF DRC subset checker — the 50 lef_expressible rules of the Magic deck
    #[command(name = "drc")]
    Drc(DrcArgs),

    /// E6: Detailed routing — guide-bounded maze router + routed DEF emission
    #[command(name = "drt")]
    Drt(DrtArgs),
}

#[derive(Args, Debug)]
struct CheckE0Args {
    #[arg(long, help = "Path to Liberty (.lib) file")]
    lib: PathBuf,

    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: Option<PathBuf>,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: Option<PathBuf>,

    #[arg(long, help = "Path to DEF (.def) file")]
    def: Option<PathBuf>,

    #[arg(long, help = "Path to Yosys netlist JSON (.json) file")]
    json: Option<PathBuf>,

    #[arg(long, help = "Path to gate-level Verilog (.v) file")]
    verilog: Option<PathBuf>,

    #[arg(
        long,
        help = "Top-level design name (exact name or final hierarchy segment after `\\`; omit to auto-select)"
    )]
    top: Option<String>,
}

// NaN fails the range check too, since `contains` is false for NaN.
fn parse_unit_interval(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|e| format!("not a number: {e}"))?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err(format!("{v} is outside 0.0..=1.0"))
    }
}

fn parse_target_density(s: &str) -> Result<f32, String> {
    let v: f32 = s.parse().map_err(|e| format!("not a number: {e}"))?;
    if v > 0.0 && v <= 1.0 {
        Ok(v)
    } else {
        Err(format!("{v} must be in (0.0, 1.0]"))
    }
}

#[derive(Args, Debug)]
struct CongestionArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(long, value_parser = clap::value_parser!(u32).range(1..), help = "GCell grid track supply (default: from the DEF GCELLGRID)")]
    gcell_tracks: Option<u32>,

    #[arg(
        long,
        value_parser = parse_unit_interval,
        help = "Uniform layer adjustment factor (0.0 to 1.0)"
    )]
    layer_adjust: Option<f32>,

    #[arg(long, help = "Print ASCII routing congestion heatmap")]
    heatmap: bool,
}

#[derive(Args, Debug)]
struct RouteArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(long, value_parser = clap::value_parser!(u32).range(1..), help = "GCell grid track supply (default: from the DEF GCELLGRID)")]
    gcell_tracks: Option<u32>,

    #[arg(
        long,
        value_parser = parse_unit_interval,
        help = "Uniform layer adjustment factor (0.0 to 1.0)"
    )]
    layer_adjust: Option<f32>,

    #[arg(long, help = "Path to output route guide file (OpenROAD global_route -guide_file format)")]
    guide_out: PathBuf,
}

#[derive(Args, Debug)]
struct FloorplanArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(
        long,
        help = "Path to Liberty (.lib) file (optional; fills cell library ids)"
    )]
    lib: Option<PathBuf>,

    #[arg(long, help = "Path to Yosys netlist JSON (.json) file")]
    json: Option<PathBuf>,

    #[arg(long, help = "Path to gate-level Verilog (.v) file")]
    verilog: Option<PathBuf>,

    #[arg(
        long,
        help = "Top-level design name (exact name or final hierarchy segment after `\\`; omit to auto-select)"
    )]
    top: Option<String>,

    #[arg(long, help = "Path to output floorplan DEF (.def) file")]
    out: PathBuf,

    #[arg(
        long,
        help = "Explicit die area `xl,yl,xh,yh` in microns (overrides --utilization)"
    )]
    die_area: Option<String>,

    #[arg(
        long,
        help = "Target standard-cell utilization for auto die sizing (default 0.60)"
    )]
    utilization: Option<f64>,

    #[arg(
        long,
        default_value_t = 10.0,
        help = "Core-to-die margin in microns (default 10.0)"
    )]
    margin_um: f64,

    #[arg(long, help = "Row site name (default: the tech LEF site)")]
    site: Option<String>,
}

#[derive(Args, Debug)]
struct PlaceArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to input floorplan DEF (.def) file")]
    def: PathBuf,

    #[arg(long, help = "Path to output placed DEF (.def) file")]
    out_def: PathBuf,

    #[arg(
        long,
        default_value_t = 0.60,
        value_parser = parse_target_density,
        help = "Target placement density in (0.0, 1.0]"
    )]
    target_density: f32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
enum ParasiticsMode {
    None,
    Placement,
    Spef,
    Guide,
}

#[derive(Args, Debug)]
struct StaArgs {
    #[arg(long, help = "Path to Liberty (.lib) file (setup corner)")]
    lib: PathBuf,

    #[arg(
        long,
        help = "Path to Liberty (.lib) file for hold checks (default: same as --lib)"
    )]
    lib_hold: Option<PathBuf>,

    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(long, help = "Path to SDC (.sdc) timing constraints file")]
    sdc: PathBuf,

    #[arg(
        long,
        value_enum,
        help = "Parasitic interconnect model (default: zero wire unless --spef is given)"
    )]
    parasitics: Option<ParasiticsMode>,

    #[arg(
        long,
        default_value = "met2",
        help = "Routing layer whose RC is used for --parasitics placement"
    )]
    wire_layer: String,

    #[arg(long, help = "Path to extracted SPEF (.spef) file")]
    spef: Option<PathBuf>,

    #[arg(
        long,
        requires = "parasitics",
        help = "Path to a route guide file (OpenROAD global_route -guide_file format) \
                for --parasitics guide. Default: derive guides internally via route_design"
    )]
    guide: Option<PathBuf>,

    #[arg(
        long,
        help = "Write the parasitics used by this run (placement RC or the loaded SPEF) as SPEF to this path"
    )]
    spef_out: Option<PathBuf>,

    #[arg(
        long,
        help = "Write the full STA report (endpoints and skip summary) as JSON to this path"
    )]
    json: Option<PathBuf>,

    #[arg(
        long,
        default_value_t = 0,
        help = "Trace the N worst-slack paths per corner (0 = off); printed on \
                stdout and serialized as `critical_paths` in --json"
    )]
    paths: usize,

    #[arg(
        long,
        help = "Exit non-zero when any cell, arc, endpoint or SDC option was skipped"
    )]
    strict: bool,
}

/// `sta-sweep` declares its flags explicitly rather than flattening
/// `StaArgs`: the sweep's `--json` is the aggregate table, while `sta
/// --json` is the per-run endpoint dump. `--paths` and `--spef-out` have
/// nowhere to go in an aggregate and are deliberately absent.
#[derive(Args, Debug)]
struct StaSweepArgs {
    #[arg(long, help = "Path to the corner table JSON file")]
    corners: PathBuf,

    #[arg(
        long,
        help = "Path to Liberty (.lib) file (setup corner; corners may override)"
    )]
    lib: PathBuf,

    #[arg(
        long,
        help = "Path to Liberty (.lib) file for hold checks (default: same as --lib; corners may override)"
    )]
    lib_hold: Option<PathBuf>,

    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(
        long,
        help = "Path to SDC (.sdc) timing constraints file (corners may override)"
    )]
    sdc: PathBuf,

    #[arg(
        long,
        value_enum,
        help = "Parasitic interconnect model (default: zero wire unless --spef is given)"
    )]
    parasitics: Option<ParasiticsMode>,

    #[arg(
        long,
        default_value = "met2",
        help = "Routing layer whose RC is used for --parasitics placement"
    )]
    wire_layer: String,

    #[arg(long, help = "Path to extracted SPEF (.spef) file (corners may override)")]
    spef: Option<PathBuf>,

    #[arg(
        long,
        requires = "parasitics",
        help = "Path to a route guide file (OpenROAD global_route -guide_file format) \
                for --parasitics guide. Default: derive guides internally via route_design"
    )]
    guide: Option<PathBuf>,

    #[arg(
        long,
        help = "Write the aggregate sweep report (per-corner WNS/TNS table) as JSON to this path"
    )]
    json: Option<PathBuf>,

    #[arg(
        long,
        help = "Exit non-zero when any corner's run skipped inputs (same rule as sta --strict)"
    )]
    strict: bool,
}

#[derive(Args, Debug)]
struct PowerArgs {
    #[arg(long, help = "Path to Liberty (.lib) file")]
    lib: PathBuf,

    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(
        long,
        help = "Path to SDC (.sdc) timing constraints file (seeds pin slews)"
    )]
    sdc: PathBuf,

    #[arg(
        long,
        help = "Path to VCD (.vcd) switching-activity dump",
        conflicts_with = "saif"
    )]
    vcd: Option<PathBuf>,

    #[arg(long, help = "Path to SAIF (.saif) switching-activity file")]
    saif: Option<PathBuf>,

    #[arg(
        long,
        requires = "saif",
        help = "SAIF instance scope path (e.g. tb/dut); default: outermost scope containing signal groups"
    )]
    saif_scope: Option<String>,

    #[arg(
        long,
        value_enum,
        help = "Parasitic interconnect model (default: zero wire unless --spef is given)"
    )]
    parasitics: Option<ParasiticsMode>,

    #[arg(
        long,
        default_value = "met2",
        help = "Routing layer whose RC is used for --parasitics placement"
    )]
    wire_layer: String,

    #[arg(long, help = "Path to extracted SPEF (.spef) file")]
    spef: Option<PathBuf>,

    #[arg(long, help = "Write the power report as JSON to this path")]
    json: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct IrdropArgs {
    #[arg(long, help = "Path to Liberty (.lib) file")]
    lib: PathBuf,

    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(
        long,
        help = "Path to SDC (.sdc) timing constraints file (seeds pin slews)"
    )]
    sdc: PathBuf,

    #[arg(
        long,
        help = "Path to VCD (.vcd) switching-activity dump",
        conflicts_with = "saif"
    )]
    vcd: Option<PathBuf>,

    #[arg(long, help = "Path to SAIF (.saif) switching-activity file")]
    saif: Option<PathBuf>,

    #[arg(
        long,
        requires = "saif",
        help = "SAIF instance scope path (e.g. tb/dut); default: outermost scope containing signal groups"
    )]
    saif_scope: Option<String>,

    #[arg(
        long,
        value_enum,
        help = "Parasitic interconnect model (default: zero wire unless --spef is given)"
    )]
    parasitics: Option<ParasiticsMode>,

    #[arg(
        long,
        default_value = "met2",
        help = "Routing layer whose RC is used for --parasitics placement"
    )]
    wire_layer: String,

    #[arg(long, help = "Path to extracted SPEF (.spef) file")]
    spef: Option<PathBuf>,

    #[arg(
        long,
        help = "<design>.irdrop.reference.json; supplies source clamps and golden deltas"
    )]
    reference: PathBuf,

    #[arg(
        long,
        help = "Directory receiving voltage CSVs and the summary JSON"
    )]
    out_dir: PathBuf,
}

#[derive(Args, Debug)]
struct CtsArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to Liberty (.lib) file")]
    lib: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file")]
    def: PathBuf,

    #[arg(long, help = "Path to SDC (.sdc) timing constraints file")]
    sdc: PathBuf,

    #[arg(long, help = "Path to output CTS DEF (.def) file")]
    def_out: PathBuf,

    #[arg(long, help = "Write the buffer census report as JSON to this path")]
    report: Option<PathBuf>,
}

/// The deck split the claim-boundary line states — pinned constants
/// without `--reference`, measured from the loaded golden with it.
#[derive(serde::Serialize)]
struct DrcClaim {
    implemented_rules: usize,
    implemented_statements: usize,
    deck_statements: usize,
    deck_unique_names: usize,
    magic_only_statements: usize,
}

impl DrcClaim {
    fn pinned() -> Self {
        Self {
            implemented_rules: grus_eda_core::drc::report::IMPLEMENTED_RULES,
            implemented_statements: grus_eda_core::drc::report::IMPLEMENTED_STATEMENTS,
            deck_statements: grus_eda_core::drc::report::DECK_STATEMENTS,
            deck_unique_names: grus_eda_core::drc::report::DECK_UNIQUE_NAMES,
            magic_only_statements: grus_eda_core::drc::report::MAGIC_ONLY_STATEMENTS,
        }
    }
}

/// The claim split measured from a loaded `*.drc.reference.json`:
/// `magic_rules_checked.names` counted through `classification`, so a
/// `--reference` run states the split it measured, not the pinned one.
fn drc_claim_from_golden(golden: &serde_json::Value) -> anyhow::Result<DrcClaim> {
    let checked = &golden["magic_rules_checked"];
    let names = checked["names"].as_array().ok_or_else(|| {
        anyhow::anyhow!("reference magic_rules_checked.names missing or not an array")
    })?;
    let cls = checked["classification"].as_object().ok_or_else(|| {
        anyhow::anyhow!("reference magic_rules_checked.classification missing or not an object")
    })?;
    let class_of =
        |n: &serde_json::Value| n.as_str().and_then(|s| cls.get(s)).and_then(|v| v.as_str());
    let (mut le_stmts, mut magic_only) = (0, 0);
    for n in names {
        match class_of(n) {
            Some("lef_expressible") => le_stmts += 1,
            Some("magic_only") => magic_only += 1,
            _ => {}
        }
    }
    Ok(DrcClaim {
        implemented_rules: cls
            .values()
            .filter(|v| v.as_str() == Some("lef_expressible"))
            .count(),
        implemented_statements: le_stmts,
        deck_statements: names.len(),
        deck_unique_names: cls.len(),
        magic_only_statements: magic_only,
    })
}

/// CLI report artifact — a wrapper over `drc::report::SubsetReport`.
#[derive(serde::Serialize)]
struct DrcJsonReport<'a> {
    design: &'a str,
    input_def: String,
    claim_boundary: String,
    claim: DrcClaim,
    rules: &'a [grus_eda_core::drc::report::RuleOutcome],
    reference: Option<DrcJsonReference>,
    /// Additive sibling surface: the `check_antennas`-equivalent
    /// PAR/PSR/CAR/CSR report. `None` only if the check could not run.
    antenna: Option<AntennaJsonReport>,
    /// Refusal reason when `antenna` is `None`; absent on success so
    /// the success schema is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    antenna_error: Option<String>,
    runtime_ms: DrcRuntime,
}

/// `drc.antenna::AntennaReport` resolved to names — violating nets
/// only, mirroring the reference `check_antennas -verbose` surface.
#[derive(serde::Serialize)]
struct AntennaJsonReport {
    violating_nets: usize,
    violating_pins: usize,
    nets: Vec<AntennaJsonNet>,
}

#[derive(serde::Serialize)]
struct AntennaJsonNet {
    net: String,
    pins: Vec<AntennaJsonPin>,
}

#[derive(serde::Serialize)]
struct AntennaJsonPin {
    pin: String,
    violated: bool,
    layers: Vec<AntennaJsonLayer>,
}

#[derive(serde::Serialize)]
struct AntennaJsonLayer {
    layer: String,
    has_rule: bool,
    par: AntennaJsonRatio,
    car: AntennaJsonRatio,
    #[serde(skip_serializing_if = "Option::is_none")]
    psr: Option<AntennaJsonRatio>,
    #[serde(skip_serializing_if = "Option::is_none")]
    csr: Option<AntennaJsonRatio>,
}

#[derive(serde::Serialize)]
struct AntennaJsonRatio {
    actual: f64,
    required: f64,
    violated: bool,
}

#[derive(serde::Serialize)]
struct DrcJsonReference {
    path: String,
    magic_total: u64,
    deltas: Vec<grus_eda_core::drc::report::RuleDelta>,
    unclaimed: Vec<DrcUnclaimed>,
}

#[derive(serde::Serialize)]
struct DrcUnclaimed {
    key: String,
    magic: u64,
}

#[derive(serde::Serialize)]
struct DrcRuntime {
    load: f64,
    assemble: f64,
    check: f64,
    antenna: f64,
}

fn drc_family_name(f: grus_eda_core::drc::report::Family) -> &'static str {
    match f {
        grus_eda_core::drc::report::Family::Width => "width",
        grus_eda_core::drc::report::Family::Spacing => "spacing",
        grus_eda_core::drc::report::Family::Enclosure => "enclosure",
        grus_eda_core::drc::report::Family::Area => "area",
        grus_eda_core::drc::report::Family::Hole => "hole",
    }
}

/// One finding line: the offending `[xl,yl,xh,yh]` DBU bboxes plus the
/// measured quantity — the per-shape list a later `drc listall`
/// comparison consumes.
fn drc_finding_line(rule: &str, f: &grus_eda_core::drc::report::Finding) -> String {
    use grus_eda_core::drc::report::Measured;
    let rect =
        |r: &grus_eda_core::tech_db::RectDbu| format!("[{},{},{},{}]", r.xl, r.yl, r.xh, r.yh);
    let nets = if f.nets.is_empty() {
        "-".to_string()
    } else {
        f.nets.join(",")
    };
    let b = &f.bboxes;
    match f.measured {
        Measured::Width { min_side_dbu } => {
            format!("{rule} {} min_side={min_side_dbu} bound={} nets={nets}", rect(&b[0]), f.bound)
        }
        Measured::Spacing {
            gap_x_dbu,
            gap_y_dbu,
        } => format!(
            "{rule} {} x {} gap=({gap_x_dbu},{gap_y_dbu}) bound={} nets={nets}",
            rect(&b[0]),
            rect(&b[1]),
            f.bound
        ),
        Measured::Enclosure {
            enc_x_dbu,
            enc_y_dbu,
            failed,
        } => format!(
            "{rule} {} enc=({enc_x_dbu},{enc_y_dbu}) clause={failed:?} bound={} nets={nets}",
            rect(&b[0]),
            f.bound
        ),
        Measured::Area { area_dbu2 } => {
            format!("{rule} {} area={area_dbu2} bound={} nets={nets}", rect(&b[0]), f.bound)
        }
    }
}

fn antenna_layer_name(
    l: &grus_eda_core::tech_db::AntennaLayer,
    tech: &grus_eda_core::tech_db::TechDb,
) -> String {
    use grus_eda_core::tech_db::AntennaLayer;
    let sym = match l {
        AntennaLayer::Routing(id) => tech.routing_layers[id.0 as usize].name,
        AntennaLayer::Cut(c) => tech.cut_layers[*c as usize].name,
    };
    tech.strings.resolve(sym).to_string()
}

fn antenna_ratio_json(r: grus_eda_core::drc::antenna::RatioCheck) -> AntennaJsonRatio {
    AntennaJsonRatio {
        actual: r.actual,
        required: r.required,
        violated: r.violated,
    }
}

/// Violating nets only — the same surface `check_antennas -verbose`
/// prints (one block per violating net).
fn antenna_json(
    report: &grus_eda_core::drc::antenna::AntennaReport,
    db: &grus_eda_core::design_db::DesignDb,
    tech: &grus_eda_core::tech_db::TechDb,
) -> AntennaJsonReport {
    let nets = report
        .nets
        .iter()
        .filter(|n| n.violated)
        .map(|n| AntennaJsonNet {
            net: db.strings.resolve(db.net_names[n.net.0 as usize]).to_string(),
            pins: n
                .pins
                .iter()
                .filter(|p| !p.layers.is_empty())
                .map(|p| AntennaJsonPin {
                    pin: p.label.clone(),
                    violated: p.violated,
                    layers: p
                        .layers
                        .iter()
                        .map(|l| AntennaJsonLayer {
                            layer: antenna_layer_name(&l.layer, tech),
                            has_rule: l.has_rule,
                            par: antenna_ratio_json(l.par),
                            car: antenna_ratio_json(l.car),
                            psr: l.psr.map(antenna_ratio_json),
                            csr: l.csr.map(antenna_ratio_json),
                        })
                        .collect(),
                })
                .collect(),
        })
        .collect();
    AntennaJsonReport {
        violating_nets: report.violating_nets,
        violating_pins: report.violating_pins,
        nets,
    }
}

/// Compact text form: one line per violating pin with its violated
/// layers — the actionable subset of the reference `-verbose` dump.
/// A refusal degrades the section to `unavailable` and never aborts
/// the 50-rule report.
fn print_antenna(
    antenna: Option<&grus_eda_core::drc::antenna::AntennaReport>,
    antenna_error: Option<&str>,
    db: &grus_eda_core::design_db::DesignDb,
    tech: &grus_eda_core::tech_db::TechDb,
) {
    let Some(report) = antenna else {
        println!(
            "antenna {}: unavailable — {}",
            db.design_name,
            antenna_error.unwrap_or("unknown")
        );
        return;
    };
    println!(
        "antenna {}: {} net violations, {} pin violations",
        db.design_name, report.violating_nets, report.violating_pins
    );
    for net in report.nets.iter().filter(|n| n.violated) {
        println!(
            "  Net: {}",
            db.strings.resolve(db.net_names[net.net.0 as usize])
        );
        for pin in &net.pins {
            if !pin.violated {
                continue;
            }
            let mut layers: Vec<String> = pin
                .layers
                .iter()
                .filter(|l| {
                    l.par.violated
                        || l.car.violated
                        || l.psr.as_ref().is_some_and(|r| r.violated)
                        || l.csr.as_ref().is_some_and(|r| r.violated)
                })
                .map(|l| antenna_layer_name(&l.layer, tech))
                .collect();
            layers.sort();
            layers.dedup();
            println!("    Pin: {} violated=[{}]", pin.label, layers.join(","));
        }
    }
}

/// The per-rule findings block both `drt` subset checks print through —
/// identical rule names and finding lines for `preemit_check` and
/// `self_drc`.
fn print_subset_findings(tag: &str, subset: &grus_eda_core::drc::report::SubsetReport) {
    let findings_total: usize = subset.rules.iter().map(|o| o.findings.len()).sum();
    println!("{tag} findings_total={findings_total}");
    for o in &subset.rules {
        if o.findings.is_empty() {
            continue;
        }
        println!(
            "  rule={} family={} layer={} findings={}",
            o.rule,
            drc_family_name(o.family),
            o.layer.as_deref().unwrap_or("-"),
            o.findings.len(),
        );
        for f in &o.findings {
            println!("    {}", drc_finding_line(o.rule, f));
        }
    }
}

#[derive(Args, Debug)]
struct DrcArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to routed DEF (.def) file")]
    def: PathBuf,

    #[arg(
        long,
        help = "<design>.drc.reference.json; prints per-rule deltas vs magic_per_rule"
    )]
    reference: Option<PathBuf>,

    #[arg(
        long,
        help = "Write the full DRC report (per-rule findings + bboxes) as JSON to this path"
    )]
    json: Option<PathBuf>,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug)]
enum OccArg {
    Enabled,
    Disabled,
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum RipupArg {
    /// Current behavior: failed ∪ both parties of `prov` ∪ `a` of
    /// `prov_pins` (the shipped default).
    BothParties,
    /// §2.4 option 2: re-queues only committers that recorded a hit.
    Displacer,
    /// Displacer iff --res-hist-step > 0, else both-parties.
    ResHist,
}

#[derive(Clone, Copy, Debug, Default, clap::ValueEnum)]
enum SteerSurchargeArg {
    /// Shipped unbounded semantics: raw attach_w, no normalization.
    Absolute,
    /// Per-round minimum offer subtracted before charging — the
    /// bounded steered mode (`drt-wave-steer-bounded`).
    #[default]
    #[value(name = "relative-min")]
    RelativeMin,
}

impl From<SteerSurchargeArg> for grus_eda_core::drt::SteerSurcharge {
    fn from(arg: SteerSurchargeArg) -> Self {
        match arg {
            SteerSurchargeArg::Absolute => Self::Absolute,
            SteerSurchargeArg::RelativeMin => Self::RelativeMin,
        }
    }
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum PresetArg {
    /// `--res-hist-step 4 --ripup-mode displacer` — the measured
    /// s4+displacer posture (`docs/results.md` 2026-12-06).
    Quality,
}

impl PresetArg {
    /// The exact argv the preset stands for. `4` is a literal, not
    /// `maze::RES_HIST_STEP` — the preset is bound to the measured
    /// posture and must not silently track a re-measured K2 pick
    /// (same rule as `s4_leg_for`, tests/drt.rs).
    fn posture(self) -> (u32, RipupArg) {
        match self {
            PresetArg::Quality => (4, RipupArg::Displacer),
        }
    }
}

/// `drt` stderr progress cadence — every N completed nets or T
/// seconds since the last line, whichever fires first; the last
/// net of each iteration always prints.
const DRT_PROGRESS_NETS: u32 = 500;
const DRT_PROGRESS_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

#[derive(Args, Debug)]
struct DrtArgs {
    #[arg(long, help = "Path to technology LEF (.tlef) file")]
    tlef: PathBuf,

    #[arg(long, help = "Path to standard cell LEF (.lef) file")]
    lef: PathBuf,

    #[arg(long, help = "Path to placed DEF (.def) file — also the emit template")]
    def: PathBuf,

    #[arg(long, help = "Path to OpenROAD-format guide file")]
    guide: PathBuf,

    #[arg(long, help = "Path to routed DEF output")]
    out_def: PathBuf,

    #[arg(
        long,
        help = "<design>.drt.reference.json; prints delegated/baseline deltas"
    )]
    reference: Option<PathBuf>,

    #[arg(
        long,
        overrides_with = "no_self_drc",
        help = "(default) Re-parse the emitted DEF, assemble, and run the \
                50-rule lef_expressible subset checker"
    )]
    self_drc: bool,

    #[arg(
        long,
        overrides_with = "self_drc",
        help = "Skip the emitted-DEF subset check — the census prints \
                `self_drc_verdict SKIPPED` and the exit code stays 0"
    )]
    no_self_drc: bool,

    #[arg(
        long,
        default_value_t = 0,
        conflicts_with = "no_self_drc",
        help = "Findings budget for the named residual class — exit stays \
                0 while findings_total <= N"
    )]
    self_drc_tolerance: usize,

    #[arg(
        long,
        help = "Assemble the post-`apply_routes` shape set and run the \
                50-rule subset checker before the routed DEF is written"
    )]
    preemit_check: bool,

    #[arg(
        long,
        value_enum,
        default_value_t = OccArg::Enabled,
        help = "Occupancy mode — `disabled` is the fail-proof knob, not a real route mode"
    )]
    occ: OccArg,

    #[arg(
        long,
        default_value_t = 8,
        help = "Maze rip-up iteration cap — a displacer posture may add \
                bounded blocker rip-up extension windows \
                (ATTACH_EXT_MAX_WINDOWS · (ATTACH_EXT_SOFT_ITERS + 1) \
                iterations) on top"
    )]
    max_iters: u32,

    #[arg(
        long,
        default_value_t = grus_eda_core::drt::maze::RES_HIST_STEP_DEFAULT,
        help = "Per-resource congestion-history price per demanded cell \
                (0 disables — the shipped default; the K2 sweep pick is \
                RES_HIST_STEP = 4, docs/results.md) — bundled with \
                --ripup-mode displacer as --preset quality"
    )]
    res_hist_step: u32,

    #[arg(
        long,
        overrides_with = "no_wave_steer",
        help = "(default) Attach-cost-aware wave steering — price \
                attach-node entry inside the maze wave \
                (docs/e6-negotiation.md §3.4)"
    )]
    wave_steer: bool,

    #[arg(
        long,
        overrides_with = "wave_steer",
        help = "Opt out of wave steering — reproduces the pre-default \
                OFF route byte-identically (docs/e6-negotiation.md §3.4)"
    )]
    no_wave_steer: bool,

    #[arg(
        long,
        default_value_t = grus_eda_core::drt::maze::ATTACH_BLOCK_PRICE,
        help = "Last-resort attach-entry price for wave-steer offer \
                pricing (docs/e6-negotiation.md §3.4; sweep knob — \
                dead config under --no-wave-steer)"
    )]
    attach_block_price: u32,

    #[arg(
        long,
        value_enum,
        default_value_t = SteerSurchargeArg::RelativeMin,
        help = "Attach-surcharge normalization for wave steering — \
                `relative-min` (default) subtracts the round's minimum \
                offer so uniform rounds carry no surcharge; `absolute` \
                reproduces the unbounded steered route; dead config \
                under --no-wave-steer"
    )]
    steer_surcharge: SteerSurchargeArg,

    #[arg(
        long = "ripup-mode",
        value_enum,
        default_value_t = RipupArg::BothParties,
        help = "Rip-up bad-set rule — `displacer` re-queues only nets whose \
                commit probes recorded a foreign hit (docs/e6-negotiation.md \
                §2.4); `res-hist` applies it only when --res-hist-step > 0 — \
                bundled with --res-hist-step 4 as --preset quality"
    )]
    ripup: RipupArg,

    #[arg(
        long,
        value_enum,
        conflicts_with_all = ["res_hist_step", "ripup"],
        help = "Named routing posture — `quality` is exactly \
                `--res-hist-step 4 --ripup-mode displacer`, the measured \
                s4+displacer posture (docs/results.md 2026-12-06: \
                unrouted nets -35%..-83% at 3.6-7.3x route_ms; DRC/antenna \
                regresses on aes/jpeg-scale designs — keep opt-in there). \
                The preset IS those flags: combining it with \
                --res-hist-step/--ripup-mode is a parse error."
    )]
    preset: Option<PresetArg>,
}

/// Shared load path of the `congestion` and `route` arms: tech + placed DEF
/// plus the `--layer-adjust`/`--gcell-tracks` mapping.
struct CongestionInputs {
    tech_db: grus_eda_core::tech_db::TechDb,
    design_db: grus_eda_core::design_db::DesignDb,
    layer_adjustments: Option<Vec<f32>>,
    gcell_tracks_override: Option<i32>,
    elapsed_load_ms: f64,
}

fn load_congestion_inputs(
    tlef: &Path,
    lef: &Path,
    def: &Path,
    layer_adjust: Option<f32>,
    gcell_tracks: Option<u32>,
) -> anyhow::Result<CongestionInputs> {
    println!("Loading technology from {:?} and {:?}", tlef, lef);
    let mut interner = grus_eda_core::interner::StringInterner::new();
    let t_load = std::time::Instant::now();
    let (tech_db, design_db) = {
        let _p = grus_eda_core::timing::phase("cong.load");
        let tech_db = load_lef_tech_db(tlef, lef, &mut interner)?;
        let design_db = grus_eda_core::readers::parse_def(def, &tech_db, None)?;
        (tech_db, design_db)
    };
    let elapsed_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;

    let layer_adjustments = layer_adjust.map(|alpha| {
        (0..tech_db.routing_layers.len())
            .map(|i| if i == 0 { 0.0f32 } else { alpha })
            .collect::<Vec<f32>>()
    });

    Ok(CongestionInputs {
        tech_db,
        design_db,
        layer_adjustments,
        gcell_tracks_override: gcell_tracks.map(|t| t as i32),
        elapsed_load_ms,
    })
}

fn print_congestion_summary(
    loaded: &CongestionInputs,
    grid: &grus_eda_core::congestion::GCellGrid,
    report: &grus_eda_core::congestion::CongestionReport,
    elapsed_route_ms: f64,
) {
    let total_cap: f32 = grid.h_cap.iter().sum::<f32>() + grid.v_cap.iter().sum::<f32>();
    let total_demand: f32 = grid.h_demand.iter().sum::<f32>() + grid.v_demand.iter().sum::<f32>();
    println!(
        "Congestion Estimation: design={}, grid={}x{}, tile_w={} dbu, tile_h={} dbu",
        loaded.design_db.design_name, grid.nx, grid.ny, grid.gcell_w_dbu, grid.gcell_h_dbu
    );
    println!(
        "Routing Resources: total_capacity={:.0}, total_demand={:.0}, total_overflow={:.1}",
        total_cap, total_demand, report.total_overflow
    );
    println!(
        "Congestion Metrics: max_edge_overflow={:.1}, top_05pct_overflow={:.2}, overflow_gcells={}/{}",
        report.max_edge_overflow,
        report.top_05pct_overflow,
        report.overflow_gcells,
        grid.nx * grid.ny
    );
    println!(
        "Runtime: load={:.2}ms, estimation={:.2}ms",
        loaded.elapsed_load_ms, elapsed_route_ms
    );
}

/// `cell/pin` for instance pins, the bare port name for io pins —
/// the label the emit census prints (`fail`, `stub_outside_cover`).
fn pin_label(
    db: &grus_eda_core::design_db::DesignDb,
    pin: grus_eda_core::interner::PinId,
) -> String {
    let i = pin.0 as usize;
    let pname = db.strings.resolve(db.pin_names[i]);
    match db.pin_cells[i] {
        Some(c) => format!(
            "{}/{pname}",
            db.strings.resolve(db.cell_names[c.0 as usize])
        ),
        None => pname.to_string(),
    }
}

fn top_name_matches(requested: &str, actual: &str) -> bool {
    !requested.is_empty()
        && (requested == actual || actual.rsplit('\\').next() == Some(requested))
}

fn check_top_name(expected: Option<&str>, kind: &str, actual: &str) -> anyhow::Result<()> {
    if let Some(top) = expected
        && !top_name_matches(top, actual)
    {
        anyhow::bail!("{kind} design name {actual:?} does not match --top {top:?}");
    }
    Ok(())
}

/// One `sta` computation's result: the merged report, the parasitic-mode
/// label printed on stdout, and the analysis-phase time (parasitics + STA
/// runs; loads are excluded, matching what `sta` has always printed).
struct StaComputation {
    report: grus_eda_core::sta::StaReport,
    mode: &'static str,
    elapsed_ms: f64,
}

/// The compute half of `Commands::Sta`: everything from the parasitics-mode
/// check through the setup+hold merge. Extracted so `sta-sweep` runs the
/// identical computation once per corner; printing and `--json`/`--strict`
/// stay in the `sta` arm.
fn sta_compute(args: &StaArgs) -> anyhow::Result<StaComputation> {
    let mode = match (args.parasitics, &args.spef, &args.guide) {
        (None | Some(ParasiticsMode::None), None, None) => "zero wire",
        (Some(ParasiticsMode::Placement), None, None) => "placement RC",
        (None | Some(ParasiticsMode::Spef), Some(_), None) => "SPEF",
        (Some(ParasiticsMode::Guide), None, _) => "guide RC",
        (parasitics, spef, _) => anyhow::bail!(
            "unsupported --parasitics {:?} with --spef {:?} and --guide {:?}",
            parasitics,
            spef,
            args.guide
        ),
    };
    let lib_db = {
        let _p = grus_eda_core::timing::phase("sta.load.liberty");
        grus_eda_core::readers::load_liberty(&args.lib)?
    };
    let lib_hold_db = match &args.lib_hold {
        Some(path) => {
            let _p = grus_eda_core::timing::phase("sta.load.liberty");
            Some(grus_eda_core::readers::load_liberty(path)?)
        }
        None => None,
    };
    let mut interner = grus_eda_core::interner::StringInterner::new();
    let tech_db = {
        let _p = grus_eda_core::timing::phase("sta.load.lef");
        load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?
    };
    let design = {
        let _p = grus_eda_core::timing::phase("sta.load.def");
        grus_eda_core::readers::parse_def(&args.def, &tech_db, Some(&lib_db))?
    };
    let design_hold = match &lib_hold_db {
        Some(lib) => {
            let _p = grus_eda_core::timing::phase("sta.load.def");
            Some(grus_eda_core::readers::parse_def(
                &args.def,
                &tech_db,
                Some(lib),
            )?)
        }
        None => None,
    };
    let sdc = {
        let _p = grus_eda_core::timing::phase("sta.load.sdc");
        grus_eda_core::sta::load_sdc(&args.sdc)?
    };
    let t0 = std::time::Instant::now();
    let compute_parasitics = |d: &grus_eda_core::design_db::DesignDb| -> anyhow::Result<
        Option<grus_eda_core::sta::NetParasitics>,
    > {
        match (mode, &args.spef) {
            ("placement RC", _) => {
                let _p = grus_eda_core::timing::phase("sta.parasitics");
                let rc = grus_eda_core::sta::WireRc::from_layer(&tech_db, &args.wire_layer)?;
                Ok(Some(grus_eda_core::sta::estimate_placement_parasitics(
                    d, &tech_db, rc,
                )))
            }
            ("guide RC", _) => {
                let _p = grus_eda_core::timing::phase("sta.parasitics");
                match &args.guide {
                    Some(guide_path) => {
                        let grid = grus_eda_core::congestion::GCellGrid::build(
                            d, &tech_db, None, None,
                        );
                        let parsed = grus_eda_core::congestion::parse_guides(
                            &std::fs::read_to_string(guide_path)?,
                            &tech_db,
                        )?;
                        let net_boxes =
                            grus_eda_core::congestion::resolve_guide_nets(d, &parsed)?;
                        Ok(Some(grus_eda_core::sta::estimate_guide_parasitics(
                            d, &tech_db, &grid, &net_boxes,
                        )))
                    }
                    None => {
                        // Our guide -> our RC: route internally and feed
                        // build_guides' boxes through the same builder.
                        let routed = grus_eda_core::congestion::route_design(
                            d, &tech_db, None, None,
                        );
                        let guides =
                            grus_eda_core::congestion::build_guides(d, &tech_db, &routed);
                        let net_boxes: Vec<_> = guides
                            .iter()
                            .map(|g| (g.net, g.boxes.clone()))
                            .collect();
                        Ok(Some(grus_eda_core::sta::estimate_guide_parasitics(
                            d, &tech_db, &routed.grid, &net_boxes,
                        )))
                    }
                }
            }
            (_, Some(spef_path)) => {
                let spef = {
                    let _p = grus_eda_core::timing::phase("sta.spef.read");
                    grus_eda_core::readers::load_spef(spef_path)?
                };
                let _p = grus_eda_core::timing::phase("sta.parasitics");
                Ok(Some(grus_eda_core::sta::spef_parasitics(d, &spef)?))
            }
            _ => Ok(None),
        }
    };
    let parasitics = compute_parasitics(&design)?;
    let parasitics_hold = match &design_hold {
        Some(d) => compute_parasitics(d)?,
        None => None,
    };
    if let Some(p) = &parasitics
        && p.pd_check_failed_nets > 0
    {
        eprintln!(
            "warning: {} nets failed the placement tree check; OpenROAD would use FLUTE there, we keep the PD tree",
            p.pd_check_failed_nets
        );
    }
    if let Some(path) = &args.spef_out {
        let Some(p) = &parasitics else {
            anyhow::bail!(
                "--spef-out needs parasitics: pass --parasitics placement or --spef"
            );
        };
        let _p = grus_eda_core::timing::phase("sta.spef.write");
        let spef_text = grus_eda_core::sta::write_spef(&design, &lib_db, p)?;
        std::fs::write(path, spef_text)?;
        println!("Wrote SPEF to {:?}", path);
    }
    let report = match (&lib_hold_db, &design_hold, &parasitics_hold) {
        (Some(hold_lib), Some(hold_design), Some(hold_parasitics)) => {
            let setup = grus_eda_core::sta::run_sta_with_paths(
                &design,
                &lib_db,
                &sdc,
                parasitics.as_ref(),
                args.paths,
            )?;
            let hold = grus_eda_core::sta::run_sta_quiet_with_paths(
                hold_design,
                hold_lib,
                &sdc,
                Some(hold_parasitics),
                args.paths,
            )?;
            grus_eda_core::sta::merge_corner_reports(setup, hold)?
        }
        _ => grus_eda_core::sta::run_sta_with_paths(
            &design,
            &lib_db,
            &sdc,
            parasitics.as_ref(),
            args.paths,
        )?,
    };
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(StaComputation {
        report,
        mode,
        elapsed_ms,
    })
}

/// Corner table input for `sta-sweep`: `{"corners": [{"name": ..., ...}]}`.
/// Every field except `name` overrides the corresponding base flag; an
/// absent field inherits the base value.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CornerTable {
    corners: Vec<CornerSpec>,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
struct CornerSpec {
    name: String,
    lib: Option<PathBuf>,
    lib_hold: Option<PathBuf>,
    spef: Option<PathBuf>,
    sdc: Option<PathBuf>,
}

/// Reads and validates the corner table. Paths inside are used verbatim —
/// relative to the process CWD, exactly like CLI arguments (not rebased to
/// the table file's directory).
fn load_corner_table(path: &Path) -> anyhow::Result<CornerTable> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read corner table {}", path.display()))?;
    let table: CornerTable = serde_json::from_str(&text)
        .with_context(|| format!("invalid corner table {}", path.display()))?;
    if table.corners.is_empty() {
        anyhow::bail!("corner table {} has no corners", path.display());
    }
    let mut seen = std::collections::HashSet::new();
    for c in &table.corners {
        if c.name.trim().is_empty() {
            anyhow::bail!(
                "corner table {} has a corner with an empty name",
                path.display()
            );
        }
        if !seen.insert(c.name.as_str()) {
            anyhow::bail!(
                "corner table {} has duplicate corner name {:?}",
                path.display(),
                c.name
            );
        }
    }
    Ok(table)
}

/// The `sta` arguments one corner actually runs with: every table field is
/// an override of the base flag, absent = inherit. `strict` is evaluated by
/// the sweep per row, not per run, so the effective args always carry
/// `false`.
fn effective_sta_args(base: &StaSweepArgs, corner: &CornerSpec) -> StaArgs {
    StaArgs {
        lib: corner.lib.clone().unwrap_or_else(|| base.lib.clone()),
        lib_hold: corner
            .lib_hold
            .clone()
            .or_else(|| base.lib_hold.clone()),
        tlef: base.tlef.clone(),
        lef: base.lef.clone(),
        def: base.def.clone(),
        sdc: corner.sdc.clone().unwrap_or_else(|| base.sdc.clone()),
        parasitics: base.parasitics,
        wire_layer: base.wire_layer.clone(),
        spef: corner.spef.clone().or_else(|| base.spef.clone()),
        guide: base.guide.clone(),
        spef_out: None,
        json: None,
        paths: 0,
        strict: false,
    }
}

/// `sta` reports `INFINITY` slack on a side with no checks; the sweep
/// schema serializes that as `null` rather than failing `serde_json`.
fn finite_or_none(v: f32) -> Option<f32> {
    v.is_finite().then_some(v)
}

/// One corner's aggregate row. Slack metrics are `None` on error rows and
/// for non-finite values; violation/endpoint counts are `None` only on
/// error rows.
#[derive(Serialize)]
struct CornerRow {
    name: String,
    /// Effective paths actually used; known even when the run failed.
    lib: PathBuf,
    lib_hold: Option<PathBuf>,
    spef: Option<PathBuf>,
    sdc: PathBuf,
    /// The parasitic-mode string `sta_compute` returns; `None` when the run
    /// failed (the mode check itself can be the failure).
    parasitics: Option<&'static str>,
    wns_max_ns: Option<f32>,
    tns_max_ns: Option<f32>,
    wns_min_ns: Option<f32>,
    tns_min_ns: Option<f32>,
    setup_violations: Option<u32>,
    hold_violations: Option<u32>,
    endpoints: Option<usize>,
    /// Wall time of the whole `sta_compute` call — loads + parasitics +
    /// analysis, i.e. what N manual `sta` invocations would cost.
    wall_ms: f64,
    /// `report.skipped.is_clean()`; `true` on error rows (vacuous — there is
    /// no run to judge), so `--strict` only evaluates successful corners.
    skipped_clean: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl CornerRow {
    fn from_result(
        corner: &CornerSpec,
        eff: &StaArgs,
        comp: &StaComputation,
        wall: std::time::Duration,
    ) -> Self {
        let r = &comp.report;
        Self {
            name: corner.name.clone(),
            lib: eff.lib.clone(),
            lib_hold: eff.lib_hold.clone(),
            spef: eff.spef.clone(),
            sdc: eff.sdc.clone(),
            parasitics: Some(comp.mode),
            wns_max_ns: finite_or_none(r.wns_max_ns),
            tns_max_ns: finite_or_none(r.tns_max_ns),
            wns_min_ns: finite_or_none(r.wns_min_ns),
            tns_min_ns: finite_or_none(r.tns_min_ns),
            setup_violations: Some(r.setup_violations),
            hold_violations: Some(r.hold_violations),
            endpoints: Some(r.endpoints.len()),
            wall_ms: wall.as_secs_f64() * 1000.0,
            skipped_clean: r.skipped.is_clean(),
            error: None,
        }
    }

    fn from_error(
        corner: &CornerSpec,
        eff: &StaArgs,
        err: &anyhow::Error,
        wall: std::time::Duration,
    ) -> Self {
        Self {
            name: corner.name.clone(),
            lib: eff.lib.clone(),
            lib_hold: eff.lib_hold.clone(),
            spef: eff.spef.clone(),
            sdc: eff.sdc.clone(),
            parasitics: None,
            wns_max_ns: None,
            tns_max_ns: None,
            wns_min_ns: None,
            tns_min_ns: None,
            setup_violations: None,
            hold_violations: None,
            endpoints: None,
            wall_ms: wall.as_secs_f64() * 1000.0,
            skipped_clean: true,
            error: Some(format!("{err:#}")),
        }
    }
}

/// Per-metric argmin corner name over successful rows; `None` when no row
/// has a finite value for that metric. Ties resolve to the earliest row in
/// table order (`min_by` keeps the first of equal minima).
#[derive(Serialize)]
struct WorstCorners {
    wns_max_ns: Option<String>,
    tns_max_ns: Option<String>,
    wns_min_ns: Option<String>,
    tns_min_ns: Option<String>,
}

fn worst_corners(rows: &[CornerRow]) -> WorstCorners {
    fn argmin(rows: &[CornerRow], f: impl Fn(&CornerRow) -> Option<f32>) -> Option<String> {
        rows.iter()
            .filter(|r| r.error.is_none())
            .filter_map(|r| f(r).map(|v| (v, r.name.as_str())))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, n)| n.to_string())
    }
    WorstCorners {
        wns_max_ns: argmin(rows, |r| r.wns_max_ns),
        tns_max_ns: argmin(rows, |r| r.tns_max_ns),
        wns_min_ns: argmin(rows, |r| r.wns_min_ns),
        tns_min_ns: argmin(rows, |r| r.tns_min_ns),
    }
}

/// The aggregate `--json` document: shared base inputs, per-corner rows in
/// table order, and the worst-corner summary.
#[derive(Serialize)]
struct SweepReport<'a> {
    inputs: SweepInputs<'a>,
    corners: &'a [CornerRow],
    worst: &'a WorstCorners,
}

#[derive(Serialize)]
struct SweepInputs<'a> {
    tlef: &'a Path,
    lef: &'a Path,
    def: &'a Path,
    /// The *base* SDC; a corner's `sdc` override is recorded per row.
    sdc: &'a Path,
    wire_layer: &'a str,
    guide: Option<&'a Path>,
}

/// Markdown pipe table for stdout (paste-ready into `docs/results.md`)
/// followed by the worst-corner summary line.
fn format_sweep_table(rows: &[CornerRow], worst: &WorstCorners) -> String {
    let mut out = String::new();
    out.push_str(
        "| corner | parasitics | wns_max | tns_max | wns_min | tns_min | v_setup | v_hold | endpoints | wall_ms |\n",
    );
    out.push_str("|---|---|---|---|---|---|---|---|---|---|\n");
    for r in rows {
        let wall = format!("{:.1}", r.wall_ms);
        match &r.error {
            Some(e) => {
                // One `error:` cell stands in for the metric columns; `|`
                // and newlines are escaped so the row stays a single line.
                let msg = e.replace('|', "\\|").replace('\n', " ");
                out.push_str(&format!(
                    "| {} | - | error: {} | - | - | - | - | - | - | {} |\n",
                    r.name, msg, wall
                ));
            }
            None => {
                let slack = |v: Option<f32>| match v {
                    Some(x) => format!("{x:+.6}"),
                    None => "-".to_string(),
                };
                let count = |v: Option<u32>| v.map(|n| n.to_string()).unwrap_or_else(|| "-".into());
                let endpoints = r
                    .endpoints
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "-".into());
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                    r.name,
                    r.parasitics.unwrap_or("-"),
                    slack(r.wns_max_ns),
                    slack(r.tns_max_ns),
                    slack(r.wns_min_ns),
                    slack(r.tns_min_ns),
                    count(r.setup_violations),
                    count(r.hold_violations),
                    endpoints,
                    wall,
                ));
            }
        }
    }
    out.push_str(&worst_line(rows, worst));
    out
}

/// The `worst:` summary: per-side argmin corner for each of the four slack
/// metrics, with the slack value shown, then the sweep's violation status.
fn worst_line(rows: &[CornerRow], worst: &WorstCorners) -> String {
    fn entry(
        rows: &[CornerRow],
        corner: Option<&str>,
        metric: impl Fn(&CornerRow) -> Option<f32>,
    ) -> String {
        let Some(name) = corner else {
            return "-".to_string();
        };
        match rows.iter().find(|r| r.name == name).and_then(metric) {
            Some(v) => format!("{name} ({v:+.6} ns)"),
            None => name.to_string(),
        }
    }
    let line = format!(
        "worst: setup wns={}, hold wns={}, setup tns={}, hold tns={}",
        entry(rows, worst.wns_max_ns.as_deref(), |r| r.wns_max_ns),
        entry(rows, worst.wns_min_ns.as_deref(), |r| r.wns_min_ns),
        entry(rows, worst.tns_max_ns.as_deref(), |r| r.tns_max_ns),
        entry(rows, worst.tns_min_ns.as_deref(), |r| r.tns_min_ns),
    );
    let succeeded = rows.iter().filter(|r| r.error.is_none()).count();
    if succeeded == 0 {
        return format!("{line} (no successful corners)\n");
    }
    let violating = rows
        .iter()
        .filter(|r| {
            r.error.is_none()
                && (r.setup_violations.unwrap_or(0) > 0 || r.hold_violations.unwrap_or(0) > 0)
        })
        .count();
    if violating == 0 {
        format!("{line} (all MET)\n")
    } else {
        format!("{line} ({violating} corner(s) with violations)\n")
    }
}

fn main() -> anyhow::Result<()> {
    run(Cli::parse())
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Commands::CheckE0(args) => {
            println!("Loading Liberty from {:?}", args.lib);
            let t0 = std::time::Instant::now();
            let lib_db = grus_eda_core::readers::load_liberty(&args.lib)?;
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let ff_count = lib_db.cells.iter().filter(|c| c.is_sequential).count();
            let latch_count = lib_db.cells.iter().filter(|c| c.is_latch).count();
            let seq_count = ff_count + latch_count;
            println!(
                "Loaded Liberty: library={}, cells={}, pins={}, seq_cells={} (ff={}, latch={}), arcs={}, elapsed={:.2}ms",
                lib_db.library_name,
                lib_db.cells.len(),
                lib_db.pins.len(),
                seq_count,
                ff_count,
                latch_count,
                lib_db.arcs.len(),
                elapsed_ms
            );

            let has_design = args.json.is_some() || args.verilog.is_some() || args.def.is_some();
            if has_design && (args.tlef.is_none() || args.lef.is_none()) {
                anyhow::bail!("--json, --verilog, and --def require both --tlef and --lef");
            }

            if let (Some(tlef_path), Some(lef_path)) = (&args.tlef, &args.lef) {
                println!("Loading LEF from {:?} and {:?}", tlef_path, lef_path);
                let t_lef = std::time::Instant::now();
                let mut interner = grus_eda_core::interner::StringInterner::new();
                let tech_db = load_lef_tech_db(tlef_path, lef_path, &mut interner)?;
                let elapsed_lef_ms = t_lef.elapsed().as_secs_f64() * 1000.0;
                println!(
                    "Loaded LEF: dbu/um={}, site={} ({}x{} dbu), routing_layers={}, macros={}, macro_pins={}, elapsed={:.2}ms",
                    tech_db.dbu_per_micron,
                    tech_db.site_name,
                    tech_db.site_width_dbu,
                    tech_db.site_height_dbu,
                    tech_db.routing_layers.len(),
                    tech_db.macros.len(),
                    tech_db.macro_pins.len(),
                    elapsed_lef_ms
                );

                if let Some(json_path) = &args.json {
                    println!("Loading Yosys JSON netlist from {:?}", json_path);
                    let t_json = std::time::Instant::now();
                    let db_json = grus_eda_core::readers::parse_yosys_json(
                        json_path,
                        &tech_db,
                        Some(&lib_db),
                    )?;
                    check_top_name(args.top.as_deref(), "Yosys JSON", &db_json.design_name)?;
                    let elapsed_json_ms = t_json.elapsed().as_secs_f64() * 1000.0;
                    println!(
                        "Loaded Yosys JSON: design={}, cells={}, nets={}, io_pins={}, elapsed={:.2}ms",
                        db_json.design_name,
                        db_json.num_cells(),
                        db_json.num_nets(),
                        db_json.io_pins.len(),
                        elapsed_json_ms
                    );
                }

                if let Some(v_path) = &args.verilog {
                    println!("Loading Verilog netlist from {:?}", v_path);
                    let t_v = std::time::Instant::now();
                    let db_v = grus_eda_core::readers::parse_verilog(v_path, &tech_db, Some(&lib_db))?;
                    check_top_name(args.top.as_deref(), "Verilog", &db_v.design_name)?;
                    let elapsed_v_ms = t_v.elapsed().as_secs_f64() * 1000.0;
                    println!(
                        "Loaded Verilog: design={}, cells={}, nets={}, io_pins={}, elapsed={:.2}ms",
                        db_v.design_name,
                        db_v.num_cells(),
                        db_v.num_nets(),
                        db_v.io_pins.len(),
                        elapsed_v_ms
                    );
                }

                if let Some(def_path) = &args.def {
                    println!("Loading DEF from {:?}", def_path);
                    let t_def = std::time::Instant::now();
                    let db_def = grus_eda_core::readers::parse_def(def_path, &tech_db, Some(&lib_db))?;
                    check_top_name(args.top.as_deref(), "DEF", &db_def.design_name)?;
                    let hpwl_dbu = db_def.compute_hpwl_dbu(&tech_db);
                    let elapsed_def_ms = t_def.elapsed().as_secs_f64() * 1000.0;
                    println!(
                        "Loaded DEF: design={}, cells={}, rows={}, tracks={}, nets={}, io_pins={}, hpwl={:.1}um ({} dbu), elapsed={:.2}ms",
                        db_def.design_name,
                        db_def.num_cells(),
                        db_def.num_rows(),
                        db_def.tracks.len(),
                        db_def.num_nets(),
                        db_def.io_pins.len(),
                        hpwl_dbu as f64 / tech_db.dbu_per_micron.max(1) as f64,
                        hpwl_dbu,
                        elapsed_def_ms
                    );
                }
            }
        }
        Commands::Congestion(args) => {
            let loaded = load_congestion_inputs(
                &args.tlef,
                &args.lef,
                &args.def,
                args.layer_adjust,
                args.gcell_tracks,
            )?;
            let t_route = std::time::Instant::now();
            let (grid, report) = grus_eda_core::congestion::estimate_congestion(
                &loaded.design_db,
                &loaded.tech_db,
                loaded.layer_adjustments.as_deref(),
                loaded.gcell_tracks_override,
            );
            let elapsed_route = t_route.elapsed().as_secs_f64() * 1000.0;

            print_congestion_summary(&loaded, &grid, &report, elapsed_route);

            if args.heatmap {
                print_heatmap(grid.nx, grid.ny, &report.gcell_usage_ratio);
            }
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Route(args) => {
            let loaded = load_congestion_inputs(
                &args.tlef,
                &args.lef,
                &args.def,
                args.layer_adjust,
                args.gcell_tracks,
            )?;
            let t_route = std::time::Instant::now();
            let routed = grus_eda_core::congestion::route_design(
                &loaded.design_db,
                &loaded.tech_db,
                loaded.layer_adjustments.as_deref(),
                loaded.gcell_tracks_override,
            );
            let guides = grus_eda_core::congestion::build_guides(
                &loaded.design_db,
                &loaded.tech_db,
                &routed,
            );
            let box_count: usize = guides.iter().map(|g| g.boxes.len()).sum();
            let mut out = std::io::BufWriter::new(std::fs::File::create(&args.guide_out)?);
            grus_eda_core::congestion::write_guides(
                &mut out,
                &loaded.design_db,
                &loaded.tech_db,
                &guides,
            )?;
            use std::io::Write as _;
            out.flush()?;
            let elapsed_route = t_route.elapsed().as_secs_f64() * 1000.0;

            print_congestion_summary(&loaded, &routed.grid, &routed.report, elapsed_route);
            println!(
                "Guide: nets={} boxes={} wrote {:?}",
                guides.len(),
                box_count,
                args.guide_out
            );
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Floorplan(args) => {
            if args.json.is_some() == args.verilog.is_some() {
                anyhow::bail!("floorplan needs exactly one of --json or --verilog");
            }
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let tech_db = load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?;
            let lib_db = match &args.lib {
                Some(path) => Some(grus_eda_core::readers::load_liberty(path)?),
                None => None,
            };
            let mut db = if let Some(json_path) = &args.json {
                grus_eda_core::readers::parse_yosys_json(json_path, &tech_db, lib_db.as_ref())?
            } else {
                grus_eda_core::readers::parse_verilog(
                    args.verilog.as_ref().unwrap(),
                    &tech_db,
                    lib_db.as_ref(),
                )?
            };
            check_top_name(args.top.as_deref(), "netlist", &db.design_name)?;

            let dbu = tech_db.dbu_per_micron.max(1) as f64;
            let to_dbu = |um: f64, what: &str| -> anyhow::Result<i32> {
                let v = (um * dbu).round();
                if !v.is_finite() || v < i32::MIN as f64 || v > i32::MAX as f64 {
                    anyhow::bail!("{what} value {um} microns is out of DBU range");
                }
                Ok(v as i32)
            };
            let die_area = match &args.die_area {
                Some(spec) => {
                    let parts: Vec<&str> = spec.split(',').collect();
                    if parts.len() != 4 {
                        anyhow::bail!("--die-area must be `xl,yl,xh,yh` in microns, got {spec:?}");
                    }
                    let mut v = [0i32; 4];
                    for (i, p) in parts.iter().enumerate() {
                        let um: f64 = p
                            .trim()
                            .parse()
                            .map_err(|e| anyhow::anyhow!("--die-area: bad number {p:?}: {e}"))?;
                        v[i] = to_dbu(um, "--die-area")?;
                    }
                    Some(grus_eda_core::tech_db::RectDbu::new(v[0], v[1], v[2], v[3]))
                }
                None => None,
            };
            let spec = grus_eda_core::floorplan::FloorplanSpec {
                die_area,
                utilization: args.utilization.unwrap_or(0.60),
                margin_dbu: to_dbu(args.margin_um, "--margin")?,
                site_name: args
                    .site
                    .clone()
                    .unwrap_or_else(|| tech_db.site_name.clone()),
            };
            grus_eda_core::floorplan::generate_floorplan(&mut db, &tech_db, &spec)?;
            grus_eda_core::readers::write_def_full(&db, &tech_db, &args.out)?;
            println!(
                "Floorplan: design={}, cells={}, nets={}, io_pins={}, die={}x{} dbu, rows={}, site={}, wrote {:?}",
                db.design_name,
                db.num_cells(),
                db.num_nets(),
                db.io_pins.len(),
                db.die_area.width(),
                db.die_area.height(),
                db.num_rows(),
                spec.site_name,
                args.out
            );
        }
        Commands::Place(args) => {
            println!("Loading technology from {:?} and {:?}", args.tlef, args.lef);
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let t_load = std::time::Instant::now();
            let tech_db = load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?;
            let mut design_db = grus_eda_core::readers::parse_def(&args.def, &tech_db, None)?;
            let elapsed_load = t_load.elapsed().as_secs_f64() * 1000.0;
            let movable_count = design_db
                .cell_status
                .iter()
                .zip(design_db.cell_macros.iter())
                .filter(|&(&status, &macro_id)| {
                    matches!(
                        status,
                        grus_eda_core::design_db::PlacementStatus::Unplaced
                            | grus_eda_core::design_db::PlacementStatus::Placed
                    ) && matches!(
                        tech_db.macros[macro_id.0 as usize].class,
                        grus_eda_core::tech_db::MacroClass::Core
                            | grus_eda_core::tech_db::MacroClass::CoreTie
                    )
                })
                .count();
            println!(
                "Loaded design {}: {} cells ({} movable), {} nets, {} rows, elapsed={:.2}ms",
                design_db.design_name,
                design_db.num_cells(),
                movable_count,
                design_db.num_nets(),
                design_db.num_rows(),
                elapsed_load
            );

            // Global Placement (Nesterov Accelerated Gradient)
            println!(
                "Running global placement (target density: {:.2})...",
                args.target_density
            );
            let config = grus_eda_core::placement::NesterovConfig {
                target_density: args.target_density,
                ..Default::default()
            };
            let t_gp = std::time::Instant::now();
            let gp_res =
                grus_eda_core::placement::run_nesterov_placement(&design_db, &tech_db, &config);
            let elapsed_gp = t_gp.elapsed().as_secs_f64() * 1000.0;
            if gp_res.converged {
                println!(
                    "Global placement: converged in {} iters, final_overflow={:.4}, final_hpwl={:.1}um, elapsed={:.2}ms ({:.1}us/iter)",
                    gp_res.iterations,
                    gp_res.final_overflow,
                    gp_res.final_hpwl_um,
                    elapsed_gp,
                    (elapsed_gp * 1000.0) / gp_res.iterations.max(1) as f64
                );
            } else {
                println!(
                    "Global placement: did not converge (iteration limit reached) in {} iters, final_overflow={:.4}, final_hpwl={:.1}um, elapsed={:.2}ms ({:.1}us/iter)",
                    gp_res.iterations,
                    gp_res.final_overflow,
                    gp_res.final_hpwl_um,
                    elapsed_gp,
                    (elapsed_gp * 1000.0) / gp_res.iterations.max(1) as f64
                );
                eprintln!(
                    "warning: global placement did not converge (final_overflow={:.4}); the placed DEF is an estimate",
                    gp_res.final_overflow
                );
            }

            // Detailed Placement (Abacus Legalization + Local Refinement)
            println!("Running legalization and detailed placement refinement...");
            let t_leg = std::time::Instant::now();
            let leg_res = grus_eda_core::placement::legalize_placement(
                &mut design_db,
                &tech_db,
                &gp_res.cell_x_um,
                &gp_res.cell_y_um,
            )?;
            let elapsed_leg = t_leg.elapsed().as_secs_f64() * 1000.0;
            println!(
                "Legalization: pre_legal_hpwl={} dbu, post_abacus_hpwl={} dbu, final_hpwl={} dbu ({:.1}um), avg_disp={:.2}um, max_disp={:.2}um, elapsed={:.2}ms",
                leg_res.pre_legal_hpwl_dbu,
                leg_res.post_abacus_hpwl_dbu,
                leg_res.final_hpwl_dbu,
                leg_res.final_hpwl_dbu as f64 / tech_db.dbu_per_micron as f64,
                leg_res.avg_displacement_um,
                leg_res.max_displacement_um,
                elapsed_leg
            );

            // Write placed DEF
            println!("Writing placed DEF to {:?}", args.out_def);
            let t_write = std::time::Instant::now();
            {
                let _p = grus_eda_core::timing::phase("place.write");
                grus_eda_core::readers::write_def(&design_db, &tech_db, &args.def, &args.out_def)?;
            }
            let elapsed_write = t_write.elapsed().as_secs_f64() * 1000.0;
            println!(
                "Wrote placed DEF successfully in {:.2}ms (total placement runtime: {:.2}ms)",
                elapsed_write,
                elapsed_gp + elapsed_leg
            );
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Sta(args) => {
            let StaComputation {
                report,
                mode,
                elapsed_ms,
            } = sta_compute(&args)?;
            println!(
                "STA ({}): endpoints={}, setup wns={:.6} tns={:.6} viol={}, hold wns={:.6} tns={:.6} viol={}, elapsed={:.2}ms",
                mode,
                report.endpoints.len(),
                report.wns_max_ns,
                report.tns_max_ns,
                report.setup_violations,
                report.wns_min_ns,
                report.tns_min_ns,
                report.hold_violations,
                elapsed_ms,
            );
            if !report.pulse_width_checks.is_empty() {
                let violating = report
                    .pulse_width_checks
                    .iter()
                    .filter(|r| r.slack_ns < 0.0)
                    .count();
                println!(
                    "pulse-width checks: {} ({} violating)",
                    report.pulse_width_checks.len(),
                    violating,
                );
            }
            if !report.domains.is_empty() {
                println!("domains:");
                println!(
                    "  {:<12} {:>9} {:>10} {:>10} {:>10} {:>10} {:>8} {:>7}",
                    "clock", "endpoints", "wns_max", "tns_max", "wns_min", "tns_min",
                    "v_setup", "v_hold",
                );
                for d in &report.domains {
                    println!(
                        "  {:<12} {:>9} {:>+10.6} {:>+10.6} {:>+10.6} {:>+10.6} {:>8} {:>7}",
                        d.clock.as_deref().unwrap_or("(none)"),
                        d.endpoints,
                        d.wns_max_ns,
                        d.tns_max_ns,
                        d.wns_min_ns,
                        d.tns_min_ns,
                        d.setup_violations,
                        d.hold_violations,
                    );
                }
            }
            if !report.slack_histogram.is_empty() {
                let label = |b: grus_eda_core::sta::SlackBucketKind| match b {
                    grus_eda_core::sta::SlackBucketKind::Negative => "<0",
                    grus_eda_core::sta::SlackBucketKind::P0To20 => "0-20%",
                    grus_eda_core::sta::SlackBucketKind::P20To50 => "20-50%",
                    grus_eda_core::sta::SlackBucketKind::Over50 => ">50%",
                    grus_eda_core::sta::SlackBucketKind::NoPeriod => "no_period",
                };
                let parts: Vec<String> = report
                    .slack_histogram
                    .iter()
                    .map(|b| format!("{}: {}", label(b.bucket), b.count))
                    .collect();
                println!(
                    "slack histogram (share of capture period): {}",
                    parts.join("   ")
                );
            }
            print_skip_summary(&report);
            if !report.critical_paths.is_empty() {
                println!("paths (worst {} per corner):", args.paths);
                for (i, p) in report.critical_paths.iter().enumerate() {
                    let corner = match p.corner {
                        grus_eda_core::sta::PathCorner::Max => "max",
                        grus_eda_core::sta::PathCorner::Min => "min",
                    };
                    let launch = p.startpoint_clock.as_deref().unwrap_or("-");
                    let capture = p.capture_clock.as_deref().unwrap_or("-");
                    println!(
                        "  [{corner}] {}. {} -> {}   slack {:+.6}  ({launch} -> {capture})",
                        i + 1,
                        p.startpoint,
                        p.endpoint,
                        p.slack_ns,
                    );
                    for s in &p.stages {
                        let edge = match s.edge {
                            grus_eda_core::sta::PathEdge::Clock => "clock",
                            grus_eda_core::sta::PathEdge::LatchOpen => "latch_open",
                            grus_eda_core::sta::PathEdge::Port => "port",
                            grus_eda_core::sta::PathEdge::Pin => "pin",
                            grus_eda_core::sta::PathEdge::CellArc => "cell_arc",
                            grus_eda_core::sta::PathEdge::Net => "net",
                        };
                        let t = match s.transition {
                            grus_eda_core::sta::PathTransition::Rise => "^",
                            grus_eda_core::sta::PathTransition::Fall => "v",
                        };
                        println!(
                            "           {:.6} {:+.6} {:<9} {} {}",
                            s.arrival_ns, s.delay_ns, edge, s.pin, t
                        );
                    }
                    if let Some(note) = &p.note {
                        println!("           note: {note}");
                    }
                }
            }
            if let Some(path) = &args.json {
                let _p = grus_eda_core::timing::phase("sta.report.json");
                let json = serde_json::to_string_pretty(&report)?;
                std::fs::write(path, json)?;
                println!("Wrote STA report JSON to {:?}", path);
            }
            if args.strict && !report.skipped.is_clean() {
                anyhow::bail!("strict: the run skipped inputs; see the summary above");
            }
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::StaSweep(args) => {
            let table = load_corner_table(&args.corners)?;
            // A corner whose inputs are bad records an `error` row and the
            // sweep keeps going, so one typo'd path doesn't hide the other
            // corners' numbers; the command exits non-zero afterwards.
            let mut rows = Vec::with_capacity(table.corners.len());
            for corner in &table.corners {
                let eff = effective_sta_args(&args, corner);
                let t = std::time::Instant::now();
                let row = match sta_compute(&eff) {
                    Ok(comp) => CornerRow::from_result(corner, &eff, &comp, t.elapsed()),
                    Err(e) => CornerRow::from_error(corner, &eff, &e, t.elapsed()),
                };
                rows.push(row);
            }
            let worst = worst_corners(&rows);
            print!("{}", format_sweep_table(&rows, &worst));
            if let Some(path) = &args.json {
                let report = SweepReport {
                    inputs: SweepInputs {
                        tlef: args.tlef.as_path(),
                        lef: args.lef.as_path(),
                        def: args.def.as_path(),
                        sdc: args.sdc.as_path(),
                        wire_layer: args.wire_layer.as_str(),
                        guide: args.guide.as_deref(),
                    },
                    corners: &rows,
                    worst: &worst,
                };
                let json = serde_json::to_string_pretty(&report)?;
                std::fs::write(path, json)?;
                println!("Wrote sweep report JSON to {:?}", path);
            }
            if args.strict && rows.iter().any(|r| !r.skipped_clean) {
                anyhow::bail!(
                    "strict: one or more corners skipped inputs; see skipped_clean in the table"
                );
            }
            let failed: Vec<&str> = rows
                .iter()
                .filter(|r| r.error.is_some())
                .map(|r| r.name.as_str())
                .collect();
            if !failed.is_empty() {
                anyhow::bail!(
                    "{} corner(s) failed: {}",
                    failed.len(),
                    failed.join(", ")
                );
            }
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Power(args) => {
            let mode = match (args.parasitics, &args.spef) {
                (None | Some(ParasiticsMode::None), None) => "zero wire",
                (Some(ParasiticsMode::Placement), None) => "placement RC",
                (None | Some(ParasiticsMode::Spef), Some(_)) => "SPEF",
                (parasitics, spef) => anyhow::bail!(
                    "unsupported --parasitics {:?} with --spef {:?}",
                    parasitics,
                    spef
                ),
            };
            let lib_db = {
                let _p = grus_eda_core::timing::phase("power.load.liberty");
                grus_eda_core::readers::load_liberty(&args.lib)?
            };
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let tech_db = {
                let _p = grus_eda_core::timing::phase("power.load.lef");
                load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?
            };
            let design = {
                let _p = grus_eda_core::timing::phase("power.load.def");
                grus_eda_core::readers::parse_def(&args.def, &tech_db, Some(&lib_db))?
            };
            let sdc = {
                let _p = grus_eda_core::timing::phase("power.load.sdc");
                grus_eda_core::sta::load_sdc(&args.sdc)?
            };
            let parasitics = match (mode, &args.spef) {
                ("placement RC", _) => {
                    let _p = grus_eda_core::timing::phase("power.parasitics");
                    let rc = grus_eda_core::sta::WireRc::from_layer(&tech_db, &args.wire_layer)?;
                    Some(grus_eda_core::sta::estimate_placement_parasitics(
                        &design, &tech_db, rc,
                    ))
                }
                (_, Some(spef_path)) => {
                    let spef = {
                        let _p = grus_eda_core::timing::phase("power.spef.read");
                        grus_eda_core::readers::load_spef(spef_path)?
                    };
                    let _p = grus_eda_core::timing::phase("power.parasitics");
                    Some(grus_eda_core::sta::spef_parasitics(&design, &spef)?)
                }
                _ => None,
            };
            let t0 = std::time::Instant::now();
            let pin_slews = {
                let _p = grus_eda_core::timing::phase("power.slews");
                grus_eda_core::sta::sta_pin_slews(&design, &lib_db, &sdc, parasitics.as_ref())?
            };
            let annotated = args.vcd.is_some() || args.saif.is_some();
            let (activity, saif_diag) = match (&args.vcd, &args.saif) {
                (Some(vcd_path), _) => {
                    let _p = grus_eda_core::timing::phase("power.activity.load");
                    (grus_eda_core::readers::load_vcd(vcd_path)?, None)
                }
                (None, Some(saif_path)) => {
                    let _p = grus_eda_core::timing::phase("power.activity.load");
                    let saif = grus_eda_core::readers::load_saif(saif_path)?;
                    let (activity, diag) =
                        saif.resolve(&design, args.saif_scope.as_deref())?;
                    (activity, Some(diag))
                }
                (None, None) => (grus_eda_core::readers::VcdActivity::default(), None),
            };
            let mut report = grus_eda_core::power::estimate_power(
                &design,
                &lib_db,
                &sdc,
                parasitics.as_ref(),
                &activity,
                &pin_slews,
                &grus_eda_core::activity::ActivityOverrides::default(),
            );
            if let Some(d) = saif_diag {
                report.diagnostics.saif_unmatched_scopes = d.unmatched_scopes;
                report.diagnostics.saif_unmatched_signals = d.unmatched_signals;
            }
            let activity_desc = if annotated {
                format!("activity window {:.3e} s", report.duration_s)
            } else {
                "activity: defaults (no annotation file)".to_string()
            };
            println!(
                "Power ({} parasitics, {}): internal={:.6e} W, switching={:.6e} W, leakage={:.6e} W, total={:.6e} W ({:.2} ms)",
                mode,
                activity_desc,
                report.internal_w,
                report.switching_w,
                report.leakage_w,
                report.total_w,
                t0.elapsed().as_secs_f64() * 1000.0,
            );
            for g in &report.groups {
                println!(
                    "  {:<14} internal={:.6e} switching={:.6e} leakage={:.6e} total={:.6e} W",
                    g.name,
                    g.internal_w,
                    g.switching_w,
                    g.leakage_w,
                    g.internal_w + g.switching_w + g.leakage_w
                );
            }
            // The `report_activity_annotation` split analogue: nets per origin
            // in the measured label order, zero counts skipped. The dead-override
            // counters append unconditionally — diagnostics, not origin buckets,
            // so a nonzero count must never hide behind the zero-skip.
            const ORIGIN_ORDER: [&str; 10] = [
                "annotated",
                "clock",
                "global",
                "user",
                "input",
                "propagated",
                "sequential",
                "constant",
                "unknown",
                "default",
            ];
            let split = ORIGIN_ORDER
                .iter()
                .filter_map(|l| {
                    report
                        .diagnostics
                        .activity_origin_counts
                        .get(*l)
                        .map(|n| format!("{l}={n}"))
                })
                .collect::<Vec<_>>()
                .join(" ");
            println!(
                "activity: {split} dead_annotation={} dead_user={}",
                report.diagnostics.dead_annotation_entries,
                report.diagnostics.dead_user_entries
            );
            let d = &report.diagnostics;
            if d.cells_without_lib_cell > 0
                || d.driven_nets_without_activity > 0
                || d.active_nets_without_cell_driver > 0
                || d.internal_power_without_slew > 0
                || d.unresolved_related_pin > 0
                || d.conditional_power_blocks > 0
                || d.saif_unmatched_scopes > 0
                || d.saif_unmatched_signals > 0
                || d.cyclic_unconverged > 0
            {
                eprintln!(
                    "power: {} cells without lib cell, {} driven nets unresolved by activity seeds, {} active nets without cell driver, {} internal-power lookups missing slew, {} unresolved related pins, {} conditional power blocks, {} unmatched SAIF scopes, {} unmatched SAIF signals, {} cyclic activity candidates unconverged at the sweep cap",
                    d.cells_without_lib_cell,
                    d.driven_nets_without_activity,
                    d.active_nets_without_cell_driver,
                    d.internal_power_without_slew,
                    d.unresolved_related_pin,
                    d.conditional_power_blocks,
                    d.saif_unmatched_scopes,
                    d.saif_unmatched_signals,
                    d.cyclic_unconverged,
                );
            }
            if let Some(path) = &args.json {
                let json = serde_json::to_string_pretty(&report)?;
                std::fs::write(path, json)?;
                println!("Wrote power report JSON to {:?}", path);
            }
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Irdrop(args) => {
            let mode = match (args.parasitics, &args.spef) {
                (None | Some(ParasiticsMode::None), None) => "zero wire",
                (Some(ParasiticsMode::Placement), None) => "placement RC",
                (None | Some(ParasiticsMode::Spef), Some(_)) => "SPEF",
                (parasitics, spef) => anyhow::bail!(
                    "unsupported --parasitics {:?} with --spef {:?}",
                    parasitics,
                    spef
                ),
            };
            let lib_db = {
                let _p = grus_eda_core::timing::phase("irdrop.load.liberty");
                grus_eda_core::readers::load_liberty(&args.lib)?
            };
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let tech_db = {
                let _p = grus_eda_core::timing::phase("irdrop.load.lef");
                load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?
            };
            let design = {
                let _p = grus_eda_core::timing::phase("irdrop.load.def");
                grus_eda_core::readers::parse_def(&args.def, &tech_db, Some(&lib_db))?
            };
            let sdc = {
                let _p = grus_eda_core::timing::phase("irdrop.load.sdc");
                grus_eda_core::sta::load_sdc(&args.sdc)?
            };
            let parasitics = match (mode, &args.spef) {
                ("placement RC", _) => {
                    let _p = grus_eda_core::timing::phase("irdrop.parasitics");
                    let rc = grus_eda_core::sta::WireRc::from_layer(&tech_db, &args.wire_layer)?;
                    Some(grus_eda_core::sta::estimate_placement_parasitics(
                        &design, &tech_db, rc,
                    ))
                }
                (_, Some(spef_path)) => {
                    let spef = {
                        let _p = grus_eda_core::timing::phase("irdrop.spef.read");
                        grus_eda_core::readers::load_spef(spef_path)?
                    };
                    let _p = grus_eda_core::timing::phase("irdrop.parasitics");
                    Some(grus_eda_core::sta::spef_parasitics(&design, &spef)?)
                }
                _ => None,
            };
            let pin_slews = {
                let _p = grus_eda_core::timing::phase("irdrop.slews");
                grus_eda_core::sta::sta_pin_slews(&design, &lib_db, &sdc, parasitics.as_ref())?
            };
            let (activity, saif_diag) = match (&args.vcd, &args.saif) {
                (Some(vcd_path), _) => {
                    let _p = grus_eda_core::timing::phase("irdrop.activity.load");
                    (grus_eda_core::readers::load_vcd(vcd_path)?, None)
                }
                (None, Some(saif_path)) => {
                    let _p = grus_eda_core::timing::phase("irdrop.activity.load");
                    let saif = grus_eda_core::readers::load_saif(saif_path)?;
                    let (activity, diag) =
                        saif.resolve(&design, args.saif_scope.as_deref())?;
                    (activity, Some(diag))
                }
                (None, None) => (grus_eda_core::readers::VcdActivity::default(), None),
            };
            let mut report = grus_eda_core::power::estimate_power(
                &design,
                &lib_db,
                &sdc,
                parasitics.as_ref(),
                &activity,
                &pin_slews,
                &grus_eda_core::activity::ActivityOverrides::default(),
            );
            if let Some(d) = saif_diag {
                report.diagnostics.saif_unmatched_scopes = d.unmatched_scopes;
                report.diagnostics.saif_unmatched_signals = d.unmatched_signals;
            }
            let negative_power = report
                .instances
                .iter()
                .filter(|ip| ip.total_w < 0.0)
                .count();
            if negative_power > 0 {
                eprintln!(
                    "irdrop: {negative_power} instances carry negative total power \
                     (Liberty internal-power artifact); injected as signed current"
                );
            }
            let cell_power_w: Vec<f64> =
                report.instances.iter().map(|ip| ip.total_w).collect();

            let ref_json: serde_json::Value = serde_json::from_slice(
                &std::fs::read(&args.reference)
                    .map_err(|e| anyhow::anyhow!("read {:?}: {e}", args.reference))?,
            )
            .map_err(|e| anyhow::anyhow!("parse {:?}: {e}", args.reference))?;

            let targets: Vec<&grus_eda_core::design_db::PdnNet> = design
                .pdn_nets
                .iter()
                .filter(|n| {
                    matches!(
                        n.use_kind,
                        Some(grus_eda_core::design_db::PdnUse::Power)
                            | Some(grus_eda_core::design_db::PdnUse::Ground)
                    )
                })
                .collect();
            let embedded = |name: &str| -> anyhow::Result<&serde_json::Value> {
                let block = &ref_json["nets"][name]["conventions"]["embedded"];
                if block.is_null() {
                    anyhow::bail!(
                        "reference {:?} misses nets.{name}.conventions.embedded",
                        args.reference
                    );
                }
                Ok(block)
            };
            let field = |block: &serde_json::Value, net: &str, f: &str| -> anyhow::Result<f64> {
                block[f].as_f64().ok_or_else(|| {
                    anyhow::anyhow!(
                        "reference nets.{net}.conventions.embedded.{f} missing or non-numeric"
                    )
                })
            };
            let mut vpwr_supply = None;
            let mut vgnd_supply = None;
            for net in &targets {
                let name = design.strings.resolve(net.name).to_string();
                let supply = field(embedded(&name)?, &name, "supply_voltage_v")?;
                match net.use_kind {
                    Some(grus_eda_core::design_db::PdnUse::Power) => vpwr_supply = Some(supply),
                    Some(grus_eda_core::design_db::PdnUse::Ground) => vgnd_supply = Some(supply),
                    _ => {}
                }
            }
            let current_scale_v = match (vpwr_supply, vgnd_supply) {
                (Some(p), Some(g)) => (p - g).abs(),
                _ => f64::from(report.voltage_v).abs(),
            };
            if !(current_scale_v.is_finite() && current_scale_v > 0.0) {
                anyhow::bail!(
                    "current scale from reference supplies is {current_scale_v}; need finite and positive"
                );
            }

            std::fs::create_dir_all(&args.out_dir)?;
            let mut net_reports = Vec::with_capacity(targets.len());
            for net in &targets {
                let name = design.strings.resolve(net.name).to_string();
                let block = embedded(&name)?;
                let supply = field(block, &name, "supply_voltage_v")?;
                let mesh = grus_eda_core::pdn::build_mesh(&design, &tech_db, net)?;
                let t_solve = std::time::Instant::now();
                let solve = grus_eda_core::pdn::solve_pdn_net(
                    &design,
                    net,
                    &mesh,
                    &grus_eda_core::pdn::SolveOptions {
                        source_voltage_v: supply,
                        current_scale_v,
                    },
                    &cell_power_w,
                )?;
                let rows = grus_eda_core::pdn::voltage_rows(&design, &tech_db, &mesh, &solve)?;
                let csv_name = format!(
                    "{}.irdrop.voltage.ours.{}.csv",
                    design.design_name,
                    name.to_lowercase()
                );
                let csv_path = args.out_dir.join(&csv_name);
                {
                    let mut out = std::io::BufWriter::new(
                        std::fs::File::create(&csv_path)
                            .map_err(|e| anyhow::anyhow!("create {:?}: {e}", csv_path))?,
                    );
                    grus_eda_core::pdn::write_voltage_csv(&rows, &mut out)?;
                }
                let elapsed_ms = t_solve.elapsed().as_secs_f64() * 1000.0;

                let reference = grus_eda_core::pdn::IrDropReference {
                    total_power_w: field(block, &name, "total_power_w")?,
                    supply_voltage_v: supply,
                    average_voltage_v: field(block, &name, "average_voltage_v")?,
                    worstcase_voltage_v: field(block, &name, "worstcase_voltage_v")?,
                    average_drop_v: field(block, &name, "average_drop_v")?,
                    worst_drop_v: field(block, &name, "worst_drop_v")?,
                    total_current_a: field(block, &name, "total_power_w")? / current_scale_v,
                    csv_rows: block["csv_rows"].as_u64().ok_or_else(|| {
                        anyhow::anyhow!(
                            "reference nets.{name}.conventions.embedded.csv_rows missing"
                        )
                    })? as u32,
                };
                let s = &solve.summary;
                let deltas = grus_eda_core::pdn::IrDropDeltas {
                    total_power_w: s.injected_power_w - reference.total_power_w,
                    total_current_a: s.total_current_a - reference.total_current_a,
                    average_voltage_v: s.average_voltage_v - reference.average_voltage_v,
                    worstcase_voltage_v: s.worstcase_voltage_v - reference.worstcase_voltage_v,
                    average_drop_v: s.average_drop_v - reference.average_drop_v,
                    worst_drop_v: s.worst_drop_v - reference.worst_drop_v,
                };
                let dev_label = s.drop_semantics.as_str();
                println!(
                    "irdrop {name}: nodes={} sources={} sinks={} current={:.6e} A \
                     ref_current={:.6e} A delta={:.3e} A avg_{dev_label}={:.6e} V \
                     worst_{dev_label}={:.6e} V residual={:.3e} A \
                     method=nalgebra-sparse-CscCholesky iterations={} \
                     source_max_error={:.3e} V elapsed={:.2} ms",
                    s.nodes,
                    s.source_nodes,
                    s.sinks,
                    s.total_current_a,
                    reference.total_current_a,
                    deltas.total_current_a,
                    s.average_drop_v,
                    s.worst_drop_v,
                    s.residual_inf,
                    s.iterations,
                    s.max_source_error_v,
                    elapsed_ms,
                );
                net_reports.push(grus_eda_core::pdn::IrDropNetReport {
                    csv_file: csv_name,
                    csv_rows: rows.len() as u32,
                    elapsed_ms,
                    summary: solve.summary.clone(),
                    reference: Some(reference),
                    deltas: Some(deltas),
                });
            }
            let summary = grus_eda_core::pdn::IrDropReport {
                design: design.design_name.clone(),
                current_scale_v,
                estimator_total_power_w: report.total_w,
                nets: net_reports,
            };
            let summary_path = args
                .out_dir
                .join(format!("{}.irdrop.summary.ours.json", design.design_name));
            std::fs::write(&summary_path, serde_json::to_string_pretty(&summary)?)?;
            println!("Wrote IR-drop summary JSON to {:?}", summary_path);
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Cts(args) => {
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let tech_db = {
                let _p = grus_eda_core::timing::phase("cts.load.lef");
                load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?
            };
            let lib_db = {
                let _p = grus_eda_core::timing::phase("cts.load.liberty");
                grus_eda_core::readers::load_liberty(&args.lib)?
            };
            let mut design = {
                let _p = grus_eda_core::timing::phase("cts.load.def");
                grus_eda_core::readers::parse_def(&args.def, &tech_db, Some(&lib_db))?
            };
            let sdc = {
                let _p = grus_eda_core::timing::phase("cts.load.sdc");
                grus_eda_core::sta::load_sdc(&args.sdc)?
            };
            let t0 = std::time::Instant::now();
            let report = {
                let _p = grus_eda_core::timing::phase("cts.tree");
                grus_eda_core::cts::run_cts(
                    &mut design,
                    &tech_db,
                    &lib_db,
                    &sdc,
                    &grus_eda_core::cts::CtsConfig::default(),
                )?
            };
            let elapsed_cts = t0.elapsed().as_secs_f64() * 1000.0;
            {
                let _p = grus_eda_core::timing::phase("cts.write.def");
                grus_eda_core::readers::write_def_full(&design, &tech_db, &args.def_out)?;
            }
            println!(
                "CTS: design={}, clock={}, buffers={}, depth={}, sinks={}, clock-net HPWL={:.3} um, wrote {:?} ({:.2} ms)",
                report.design,
                report.clock,
                report.inserted_instances,
                report.tree_depth,
                report.sinks,
                report.clock_net_wirelength_um,
                args.def_out,
                elapsed_cts,
            );
            if let Some(path) = &args.report {
                let json = serde_json::to_string_pretty(&report)?;
                std::fs::write(path, json)?;
                println!("Wrote CTS report JSON to {:?}", path);
            }
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Drc(args) => {
            println!("Loading technology from {:?} and {:?}", args.tlef, args.lef);
            let mut interner = grus_eda_core::interner::StringInterner::new();
            let t_load = std::time::Instant::now();
            let tech_db = {
                let _p = grus_eda_core::timing::phase("drc.load.lef");
                load_lef_tech_db(&args.tlef, &args.lef, &mut interner)?
            };
            println!("Loading DEF from {:?}", args.def);
            let design_db = {
                let _p = grus_eda_core::timing::phase("drc.load.def");
                grus_eda_core::readers::parse_def(&args.def, &tech_db, None)?
            };
            let elapsed_load_ms = t_load.elapsed().as_secs_f64() * 1000.0;
            let t_asm = std::time::Instant::now();
            let drc_design = {
                let _p = grus_eda_core::timing::phase("drc.assemble");
                grus_eda_core::drc::geom::assemble(&design_db, &tech_db)?
            };
            let elapsed_assemble_ms = t_asm.elapsed().as_secs_f64() * 1000.0;
            let t_check = std::time::Instant::now();
            let report = {
                let _p = grus_eda_core::timing::phase("drc.check");
                grus_eda_core::drc::report::run_all(&drc_design, &tech_db, &design_db.strings)
            };
            let elapsed_check_ms = t_check.elapsed().as_secs_f64() * 1000.0;
            let t_ant = std::time::Instant::now();
            // A refusal (unmodeled LEF antenna data, invalid derived
            // stack) degrades this section only — the 50-rule report,
            // JSON, and exit code are produced exactly as without it.
            let (antenna, antenna_error) = {
                let _p = grus_eda_core::timing::phase("drc.antenna");
                match grus_eda_core::drc::antenna::check(&design_db, &tech_db) {
                    Ok(report) => (Some(report), None),
                    Err(e) => {
                        let reason = format!("{e:#}");
                        eprintln!("warning: antenna check unavailable: {reason}");
                        (None, Some(reason))
                    }
                }
            };
            let elapsed_antenna_ms = t_ant.elapsed().as_secs_f64() * 1000.0;

            let golden: Option<serde_json::Value> = args
                .reference
                .as_ref()
                .map(|path| -> anyhow::Result<serde_json::Value> {
                    let bytes = std::fs::read(path)
                        .map_err(|e| anyhow::anyhow!("read {:?}: {e}", path))?;
                    serde_json::from_slice(&bytes)
                        .map_err(|e| anyhow::anyhow!("parse {:?}: {e}", path))
                })
                .transpose()?;
            let delta = golden
                .as_ref()
                .map(|g| grus_eda_core::drc::report::magic_deltas(&report, g))
                .transpose()?;
            let claim = match &golden {
                Some(g) => drc_claim_from_golden(g)?,
                None => DrcClaim::pinned(),
            };
            let boundary = grus_eda_core::drc::report::claim_boundary_from(
                claim.deck_statements,
                claim.implemented_statements,
                claim.implemented_rules,
                claim.magic_only_statements,
            );

            let findings_total: usize = report.rules.iter().map(|o| o.findings.len()).sum();
            println!(
                "DRC {}: {} rules, {} findings (assemble={:.2}ms, check={:.2}ms)",
                design_db.design_name,
                report.rules.len(),
                findings_total,
                elapsed_assemble_ms,
                elapsed_check_ms
            );
            println!(
                "  {:8} {:9} {:5} {:5} {:>10} {:>8}",
                "rule", "family", "layer", "bound", "candidates", "findings"
            );
            for o in &report.rules {
                println!(
                    "  {:8} {:9} {:5} {:5} {:>10} {:>8}",
                    o.rule,
                    drc_family_name(o.family),
                    o.layer.as_deref().unwrap_or("-"),
                    o.bound.map(|b| b.to_string()).unwrap_or_else(|| "-".into()),
                    o.candidates,
                    o.findings.len(),
                );
                for f in &o.findings {
                    println!("    {}", drc_finding_line(o.rule, f));
                }
            }
            println!(
                "claim boundary: {} — {} findings is not a full-deck clean result",
                boundary, findings_total
            );
            print_antenna(
                antenna.as_ref(),
                antenna_error.as_deref(),
                &design_db,
                &tech_db,
            );
            if let (Some(path), Some(d)) = (&args.reference, &delta) {
                println!("deltas vs {:?}:", path);
                println!("  {:8} {:>5} {:>5}", "rule", "ours", "magic");
                for d in &d.deltas {
                    println!("  {:8} {:>5} {:>5}", d.rule, d.ours, d.magic);
                }
                println!("unclaimed (magic_only / unmodeled, ours not consulted):");
                for (k, c) in &d.unclaimed {
                    println!("  {}: {}", k, c);
                }
                println!(
                    "magic_total={} (includes unclaimed master-internal findings; not comparable)",
                    d.magic_total
                );
            }
            if let Some(path) = &args.json {
                let out = DrcJsonReport {
                    design: &design_db.design_name,
                    input_def: args.def.display().to_string(),
                    claim_boundary: boundary,
                    claim,
                    rules: &report.rules,
                    reference: delta.map(|d| DrcJsonReference {
                        path: args
                            .reference
                            .as_ref()
                            .expect("delta implies --reference")
                            .display()
                            .to_string(),
                        magic_total: d.magic_total,
                        deltas: d.deltas,
                        unclaimed: d
                            .unclaimed
                            .into_iter()
                            .map(|(key, magic)| DrcUnclaimed { key, magic })
                            .collect(),
                    }),
                    antenna: antenna
                        .as_ref()
                        .map(|r| antenna_json(r, &design_db, &tech_db)),
                    antenna_error,
                    runtime_ms: DrcRuntime {
                        load: elapsed_load_ms,
                        assemble: elapsed_assemble_ms,
                        check: elapsed_check_ms,
                        antenna: elapsed_antenna_ms,
                    },
                };
                std::fs::write(path, serde_json::to_string_pretty(&out)?)?;
                println!("Wrote DRC report JSON to {:?}", path);
            }
            println!(
                "Runtime: load={:.2}ms assemble={:.2}ms check={:.2}ms antenna={:.2}ms",
                elapsed_load_ms, elapsed_assemble_ms, elapsed_check_ms, elapsed_antenna_ms
            );
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
        }
        Commands::Drt(args) => {
            let timing = std::env::var_os("GRUS_DRT_TIMING").is_some();
            // `RAYON_NUM_THREADS` is the CLI's thread knob — read once
            // at the boundary; the library takes the count as an
            // explicit input (`0` = rayon default).
            let threads = std::env::var("RAYON_NUM_THREADS")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let t_total = std::time::Instant::now();
            let loaded = load_congestion_inputs(&args.tlef, &args.lef, &args.def, None, None)?;
            let mut design_db = loaded.design_db;
            let tech_db = &loaded.tech_db;

            let guide_text = std::fs::read_to_string(&args.guide)
                .map_err(|e| anyhow::anyhow!("read {:?}: {e}", args.guide))?;
            let parsed = grus_eda_core::congestion::guide::parse_guides(&guide_text, tech_db)?;
            let join = grus_eda_core::drt::graph::join_guides(&design_db, tech_db, &parsed)?;
            let tracks = grus_eda_core::drt::tracks::layer_tracks(&design_db, tech_db);
            // One spare layer above each net's topmost guided layer —
            // the OBS-sealed pin-pocket escape (`docs/e6-drt.md` §7) —
            // plus the bounded pin-halo escape for pins whose metal
            // lies outside the guide region (`docs/e6-drt.md` §5).
            // Graphs are built inside `route_nets` and dropped per
            // net (see `docs/e6-drt.md` §7 "Resident footprint").
            let opts = grus_eda_core::drt::graph::GraphOpts {
                spare_above: 1,
                escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
            };
            let vias = grus_eda_core::drt::via::via_table(tech_db, &design_db)?;

            let occ = match args.occ {
                OccArg::Enabled => grus_eda_core::drt::OccMode::Enabled,
                OccArg::Disabled => grus_eda_core::drt::OccMode::Disabled,
            };
            // `--preset` is sugar for an exact measured argv; clap's
            // conflicts_with_all guarantees the explicit knobs carry only
            // their defaults whenever it is set, so the preset values
            // replace them wholesale.
            let (res_hist_step, ripup_arg) = match args.preset {
                Some(preset) => preset.posture(),
                None => (args.res_hist_step, args.ripup),
            };
            let ripup = match ripup_arg {
                RipupArg::BothParties => grus_eda_core::drt::RipupMode::BothParties,
                RipupArg::Displacer => grus_eda_core::drt::RipupMode::Displacer,
                RipupArg::ResHist => grus_eda_core::drt::RipupMode::ResHistOnly,
            };
            let t_route = std::time::Instant::now();
            let mut last = std::time::Instant::now();
            let mut sink = move |p: grus_eda_core::drt::RouteProgress| {
                if p.done.is_multiple_of(DRT_PROGRESS_NETS)
                    || p.done == p.queued
                    || last.elapsed() >= DRT_PROGRESS_INTERVAL
                {
                    eprintln!(
                        "drt: iter {} nets {}/{} unrouted={} elapsed={}s",
                        p.iteration,
                        p.done,
                        p.queued,
                        p.unrouted,
                        p.elapsed.as_secs(),
                    );
                    last = std::time::Instant::now();
                }
            };
            let (graphs, route_db, _attach) = grus_eda_core::drt::maze::route_nets_with_progress(
                &design_db,
                tech_db,
                &tracks,
                &join,
                opts,
                &vias,
                &grus_eda_core::drt::MazeConfig {
                    occ,
                    max_iters: args.max_iters,
                    threads,
                    res_hist_step,
                    wave_steer: args.wave_steer || !args.no_wave_steer,
                    attach_block_price: args.attach_block_price,
                    steer_surcharge: args.steer_surcharge.into(),
                    ripup,
                },
                Some(&mut sink),
            );
            let elapsed_route_ms = t_route.elapsed().as_secs_f64() * 1000.0;

            let t_emit = std::time::Instant::now();
            let guided: Vec<grus_eda_core::interner::NetId> =
                join.nets.iter().map(|&(net, _)| net).collect();
            let report = grus_eda_core::drt::emit::apply_routes(
                &mut design_db,
                tech_db,
                &guided,
                &route_db,
                &vias,
                threads,
            )?;
            // Detection precedes the write: the check runs on the
            // committed `net_geoms`, not the emitted text.
            let preemit = args
                .preemit_check
                .then(|| grus_eda_core::drt::emit::preemit_check(&design_db, tech_db))
                .transpose()?;
            if timing {
                eprintln!("drt: emit_apply {:?}", t_emit.elapsed());
            }
            let t_write = std::time::Instant::now();
            grus_eda_core::drt::emit::write_routed_def(
                &design_db,
                tech_db,
                &args.def,
                &args.out_def,
                threads,
            )?;
            // The verdict is a property of the emitted text: the subset
            // checker scores a re-parse of what was just written, and its
            // findings_total gates the exit code at the end of the arm.
            let self_drc: Option<grus_eda_core::drc::report::SubsetReport> = if args.no_self_drc {
                None
            } else {
                let reparsed = grus_eda_core::readers::parse_def(&args.out_def, tech_db, None)?;
                let drc_design = grus_eda_core::drc::geom::assemble(&reparsed, tech_db)?;
                Some(grus_eda_core::drc::report::run_all(
                    &drc_design,
                    tech_db,
                    &reparsed.strings,
                ))
            };
            let self_drc_findings: Option<usize> = self_drc
                .as_ref()
                .map(|s| s.rules.iter().map(|o| o.findings.len()).sum());
            if timing {
                eprintln!("drt: emit_write {:?}", t_write.elapsed());
            }
            if grus_eda_core::drt::mem::enabled() {
                eprintln!(
                    "drt: mem post_emit rss={} net_geoms={}",
                    grus_eda_core::drt::mem::peak_rss_bytes(),
                    grus_eda_core::drt::emit::net_geoms_bytes(&design_db),
                );
            }

            let projected: usize = route_db.nets.iter().map(|n| n.projected.len()).sum();
            let notch_fills: usize = route_db.nets.iter().map(|n| n.fills.len()).sum();
            println!("== drt emit: {} ==", design_db.design_name);
            println!(
                "guided={} routed={} unrouted={} projected={projected} collisions={} \
                 area_patches={} area_residuals={} iterations={} route_ms={:.0} hull_masked={} \
                 notch_fills={notch_fills} notch_residuals={} hole_residuals={}",
                join.nets.len(),
                report.routed,
                report.unrouted.len(),
                route_db.collisions.len(),
                route_db.area_patches,
                route_db.area_residuals.len(),
                route_db.iterations,
                elapsed_route_ms,
                graphs.hull_masked.iter().sum::<usize>(),
                route_db.notch_residuals.len(),
                route_db.hole_residuals.len(),
            );
            // The DRC verdict prints adjacent to `routed=` — a
            // connectivity count — so a census can never read as clean
            // while the emitted text carries findings (`docs/e6-drt.md`
            // §8).
            match self_drc_findings {
                None => println!(
                    "self_drc_verdict SKIPPED (--no-self-drc; routed= counts connectivity, not DRC)"
                ),
                Some(0) => println!("self_drc_verdict CLEAN"),
                Some(n) => println!(
                    "self_drc_verdict {} findings={n} tolerance={}",
                    if n > args.self_drc_tolerance {
                        "VIOLATIONS"
                    } else {
                        "TOLERATED"
                    },
                    args.self_drc_tolerance,
                ),
            }
            if let Some(subset) = &self_drc {
                print_subset_findings("self_drc", subset);
                println!(
                    "self_drc scope: 50-rule lef_expressible subset on our emitted DEF — \
                     the full Magic deck check on our DEF belongs to e6-drt-e2e"
                );
            }
            if let Some(subset) = &preemit {
                print_subset_findings("preemit_check", subset);
                println!(
                    "preemit_check scope: report-only — 50-rule lef_expressible subset on the \
                     in-memory emit shape set (same input --self-drc re-parses); the exit \
                     gate is self_drc on the emitted text"
                );
            }
            // Per-iteration convergence series: bad-set size entering
            // each iteration, and the provisional collision count at
            // its end (`docs/e6-drt.md` §7–§8).
            println!(
                "iter_progress={}",
                route_db
                    .iter_stats
                    .iter()
                    .map(|s| s.attempted.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            );
            println!(
                "iter_prov={}",
                route_db
                    .iter_stats
                    .iter()
                    .map(|s| s.prov_collisions.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            );
            // Wire×foreign-pin survivors — the named residual. Printed
            // per entry only when non-empty so a clean census stays
            // byte-identical.
            for c in &route_db.pin_collisions {
                println!(
                    "pin_collision {} {} {} line={} iv=[{},{}]",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, c.a),
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, c.b),
                    tech_db
                        .strings
                        .resolve(tech_db.routing_layers[c.layer.0 as usize].name),
                    c.line,
                    c.lo,
                    c.hi,
                );
            }
            let (mut nopath, mut unatt) = (0usize, 0usize);
            for u in &route_db.unrouted {
                for &(_, k) in &u.failed {
                    match k {
                        grus_eda_core::drt::maze::FailKind::NoPath => nopath += 1,
                        grus_eda_core::drt::maze::FailKind::Unattachable => unatt += 1,
                    }
                }
            }
            println!("unrouted_kinds NoPath={nopath} Unattachable={unatt}");
            {
                let kind = ["Obs", "ObsPin", "Net", "Pin"];
                let mut blk: std::collections::BTreeMap<(u8, u8), usize> =
                    std::collections::BTreeMap::new();
                for u in &route_db.unrouted {
                    for b in &u.blockers {
                        *blk.entry((b.layer, b.kind)).or_default() += 1;
                    }
                }
                if !blk.is_empty() {
                    let s = blk
                        .iter()
                        .map(|(&(l, k), &n)| format!("l{l}{}={n}", kind[k as usize]))
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!("unrouted_blockers {s}");
                }
            }
            // `(net, pin)` pairs whose shapes held no in-region strict
            // node at graph build — provenance for a `fail` line, not a
            // `FailKind` (`docs/e6-drt.md` §8).
            let escapes: std::collections::BTreeSet<(u32, u32)> = graphs
                .region_escape
                .iter()
                .map(|e| (e.net.0, e.pin.0))
                .collect();
            // What the pin-halo escape did per strict-escape pin —
            // joined onto the `fail` line as `escape=<token>`.
            let esc_records: std::collections::BTreeMap<
                (u32, u32),
                &grus_eda_core::drt::graph::EscapeRecord,
            > = graphs
                .escapes
                .iter()
                .map(|e| ((e.net.0, e.pin.0), e))
                .collect();
            for u in &route_db.unrouted {
                println!(
                    "  unrouted {}",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, u.net)
                );
                for &(p, k) in &u.failed {
                    let esc = if escapes.contains(&(u.net.0, p.0)) {
                        " region_escape"
                    } else {
                        ""
                    };
                    let tok = match esc_records.get(&(u.net.0, p.0)) {
                        Some(r) => format!(" escape={}", r.token()),
                        None => String::new(),
                    };
                    println!("    fail {} {k:?}{esc}{tok}", pin_label(&design_db, p));
                }
            }
            for &(net, pin) in &route_db.stub_outside_cover {
                println!(
                    "  stub_outside_cover {} {}",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, net),
                    pin_label(&design_db, pin),
                );
            }
            for r in &route_db.area_residuals {
                println!(
                    "  area_residual {} {} area={} bound={} region={:?}",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, r.net),
                    tech_db
                        .strings
                        .resolve(tech_db.routing_layers[r.layer.0 as usize].name),
                    r.area_dbu2,
                    r.bound_dbu2,
                    r.region,
                );
            }
            for r in &route_db.notch_residuals {
                println!(
                    "  notch_residual {} {} a={:?} b={:?}",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, r.net),
                    tech_db
                        .strings
                        .resolve(tech_db.routing_layers[r.layer.0 as usize].name),
                    r.a,
                    r.b,
                );
            }
            for r in &route_db.hole_residuals {
                println!(
                    "  hole_residual {} {} area={} bound={} region={:?}",
                    grus_eda_core::congestion::guide::guide_net_name(&design_db, r.net),
                    tech_db
                        .strings
                        .resolve(tech_db.routing_layers[r.layer.0 as usize].name),
                    r.area_dbu2,
                    r.bound_dbu2,
                    r.region,
                );
            }

            let reference: Option<serde_json::Value> = args
                .reference
                .as_ref()
                .map(|path| -> anyhow::Result<serde_json::Value> {
                    let bytes = std::fs::read(path)
                        .map_err(|e| anyhow::anyhow!("read {:?}: {e}", path))?;
                    serde_json::from_slice(&bytes)
                        .map_err(|e| anyhow::anyhow!("parse {:?}: {e}", path))
                })
                .transpose()?;
            let variant = |key: &str| -> Option<&serde_json::Value> {
                reference.as_ref().map(|r| &r["variants"][key])
            };
            let ref_um =
                |v: Option<&serde_json::Value>| v.and_then(|v| v["total_wirelength_um"].as_f64());
            let ours_um = report.wire_length_dbu as f64 / design_db.dbu_per_micron.max(1) as f64;
            let delegated_um = ref_um(variant("delegated"));
            let baseline_um = ref_um(variant("baseline"));
            println!(
                "wirelength_um ours={ours_um:.3} delegated={} delta={} baseline={}",
                delegated_um
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_else(|| "-".into()),
                delegated_um
                    .map(|v| format!("{:+.3}", ours_um - v))
                    .unwrap_or_else(|| "-".into()),
                baseline_um
                    .map(|v| format!("{v:.3}"))
                    .unwrap_or_else(|| "-".into()),
            );

            // The reference census keys via counts by via-def name;
            // `via_names_meaning` re-buckets them under cut layers to
            // join our `vias_per_cut` key space.
            let ref_by_cut = |v: Option<&serde_json::Value>| {
                let mut out: std::collections::BTreeMap<String, u64> =
                    std::collections::BTreeMap::new();
                if let Some(v) = v
                    && let (Some(census), Some(meaning)) = (
                        v["vias_per_cut_layer"].as_object(),
                        v["via_names_meaning"].as_object(),
                    )
                {
                    for (via_name, count) in census {
                        let cut = meaning
                            .get(via_name)
                            .and_then(|m| m.as_str())
                            .unwrap_or("<unknown>");
                        *out.entry(cut.to_string()).or_default() +=
                            count.as_u64().unwrap_or(0);
                    }
                }
                out
            };
            let delegated_cut = ref_by_cut(variant("delegated"));
            let baseline_cut = ref_by_cut(variant("baseline"));
            let mut cuts: std::collections::BTreeSet<String> =
                report.vias_per_cut.keys().cloned().collect();
            cuts.extend(delegated_cut.keys().cloned());
            cuts.extend(baseline_cut.keys().cloned());
            for cut in &cuts {
                let ours = report.vias_per_cut.get(cut).copied().unwrap_or(0) as i64;
                let del = delegated_cut.get(cut).copied();
                let base = baseline_cut.get(cut).copied();
                println!(
                    "via.{cut:<6} ours={ours} delegated={} delta={} baseline={}",
                    del.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                    del.map(|v| format!("{:+}", ours - v as i64))
                        .unwrap_or_else(|| "-".into()),
                    base.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                );
            }

            println!("wrote routed DEF to {:?}", args.out_def);
            if grus_eda_core::timing::enabled() {
                grus_eda_core::timing::print_report();
            }
            // Fail loud after the artifact is written: a `routed=N`
            // census is connectivity-only, so findings on the emitted
            // text beyond the budget are a nonzero exit, not a report.
            if let Some(n) = self_drc_findings
                && n > args.self_drc_tolerance
            {
                anyhow::bail!(
                    "self_drc findings_total={n} exceeds --self-drc-tolerance {} — \
                     emitted DEF is not DRC-clean (routed= counts connectivity only; \
                     see docs/e6-drt.md §8)",
                    args.self_drc_tolerance
                );
            }
            if timing {
                eprintln!("drt: total {:?}", t_total.elapsed());
            }
        }
    }
    Ok(())
}

/// Per-kind counts of everything the STA run left out, as a share of the design's arcs and
/// endpoints plus the ignored SDC options. Printed at the end of every `sta` run.
fn print_skip_summary(report: &grus_eda_core::sta::StaReport) {
    let s = &report.skipped;
    if s.is_clean() {
        // `is_clean` exempts deferred check arcs and SDC design rules; they still
        // count in `nonzero()`, so a clean run lists them instead of hiding them.
        let deferred = s.nonzero();
        if deferred.is_empty() {
            println!("skipped: none");
        } else {
            println!("skipped: none affecting reported timing");
            for category in deferred {
                println!("  {category}");
            }
        }
        return;
    }
    let share = |n: usize, total: usize| {
        if total == 0 {
            "n/a".to_string()
        } else {
            format!("{:.2}%", 100.0 * n as f64 / total as f64)
        }
    };
    println!(
        "skipped: {}/{} arcs ({}), {}/{} endpoints ({})",
        s.arcs_skipped(),
        s.total_arcs,
        share(s.arcs_skipped(), s.total_arcs),
        s.endpoints_skipped(),
        s.total_endpoints,
        share(s.endpoints_skipped(), s.total_endpoints),
    );
    if s.sdc_commands > 0 {
        let ignored: usize = s.sdc_ignored_options.values().sum();
        if ignored > 0 {
            println!(
                "  sdc: {} ignored option(s) of {} commands ({:.2}%)",
                ignored,
                s.sdc_commands,
                100.0 * ignored as f64 / s.sdc_commands as f64
            );
        }
    }
    for category in s.nonzero() {
        println!("  {category}");
    }
    for e in &s.skipped_endpoints {
        let related = e
            .related
            .as_deref()
            .map(|r| format!(" ({r})"))
            .unwrap_or_default();
        println!(
            "    endpoint {} {:?}: {:?}{}",
            e.pin, e.kind, e.reason, related
        );
    }
}

fn print_heatmap(grid_w: usize, grid_h: usize, ratios: &[f32]) {
    println!("Routing Congestion Heatmap ({}x{}):", grid_w, grid_h);
    println!("Legend: '.' < 50%, '-' < 80%, '+' < 100%, '*' 100-120%, '#' > 120%");
    for y in (0..grid_h).rev() {
        print!("{:2} | ", y);
        for x in 0..grid_w {
            let r = ratios[y * grid_w + x];
            let ch = if r < 0.50 {
                '.'
            } else if r < 0.80 {
                '-'
            } else if r <= 1.00 {
                '+'
            } else if r <= 1.20 {
                '*'
            } else {
                '#'
            };
            print!("{}", ch);
        }
        println!();
    }
    print!("     ");
    for x in 0..grid_w {
        print!("{}", x % 10);
    }
    println!();
}

#[cfg(test)]
mod tests {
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
}
