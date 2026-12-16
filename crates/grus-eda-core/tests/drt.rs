//! E6 DRT substrate gate: the merged LEF∪DEF track grid, the
//! candidate access-point census, the guide-bounded track graph, and
//! the via candidate table + layer-transition edge census over the
//! committed placed DEFs of gcd and picorv32.
//!
//! What this proves:
//! - Every routing layer carries nonempty track lists on both axes and
//!   no preferred-axis `TrackGap` — the grid the maze router needs.
//! - Every signal-net member pin (instance pins and io `BTERM`s) has at
//!   least one access point; `off_track`/`no_shapes` findings are empty
//!   on both designs and would name their pins if not.
//! - Every adjacent routing-layer pair has ≥1 via candidate and a named
//!   default, joined to the committed `<d>.drt.reference.json`
//!   `vias_per_cut_layer` census.
//! - Via edges exist only at real shared track crossings; met2–met3
//!   yields exactly 0 on both designs — the named edge-domain tech gap.
//! - Output is deterministic (double-run asserts on nonempty data).
//! - Synthetic fixtures prove the gate can fail: an off-track pin, a
//!   shrunk guide region, a dropped coverage box, and a gap pair are
//!   all named findings.
//!
//! Tests fail loudly on missing inputs — no silent skips.

use grus_eda_core::congestion::guide::{GuideBox, guide_net_name, parse_guides};
use grus_eda_core::design_db::DesignDb;
use grus_eda_core::drt::access::{AccessReport, access_points, pin_shapes};
use grus_eda_core::drt::graph::{
    EscapeKind, GraphOpts, GuideJoin, GuideUnion, HullMask, build_route_graphs, cell_hull_rect,
    guide_union_connected, join_guides, pin_rects,
};
use grus_eda_core::drt::tracks::{Axis, LayerTracks, layer_tracks, track_gaps};
use grus_eda_core::drt::via::{ViaPair, ViaTable, via_table};
use grus_eda_core::interner::{LayerId, NetId, PinId, StringInterner};
use grus_eda_core::readers::{load_tech_db, parse_def, parse_def_bytes, parse_lef_bytes};
use grus_eda_core::tech_db::{LayerDir, RectDbu, TechDb};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use xxhash_rust::xxh3::xxh3_64;

/// `build_route_graphs`'s options (`spare_above: 0`, pin-halo escape
/// on) — `route_nets` rebuilds per-net graphs internally, so callers
/// spell out the same `GraphOpts` the graph build used.
const GRAPHS_OPTS: GraphOpts = GraphOpts {
    spare_above: 0,
    escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
};
/// `load_routed_inputs`'s options (`spare_above: 1` — the OBS-sealed
/// pin-pocket escape).
const LOADED_OPTS: GraphOpts = GraphOpts {
    spare_above: 1,
    escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
};

// ---------------------------------------------------------------------------
// Inputs (same convention as tests/drc.rs)
// ---------------------------------------------------------------------------

fn pdk_root() -> PathBuf {
    if let Some(root) = std::env::var_os("PDK_ROOT") {
        return PathBuf::from(root);
    }
    match std::env::var_os("HOME") {
        Some(home) => PathBuf::from(home).join(".ciel"),
        None => panic!("neither PDK_ROOT nor HOME is set; cannot locate the PDK (set PDK_ROOT)"),
    }
}

fn sky130_hd() -> PathBuf {
    pdk_root().join("sky130A/libs.ref/sky130_fd_sc_hd")
}

fn design_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/designs")
        .join(name)
}

fn require(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if !path.exists() {
        panic!("required test input missing: {}", path.display());
    }
    path.to_path_buf()
}

fn load(name: &str) -> (TechDb, DesignDb, Vec<LayerTracks>, AccessReport) {
    let lib_dir = sky130_hd();
    let tlef = require(lib_dir.join("techlef/sky130_fd_sc_hd__nom.tlef"));
    let lef = require(lib_dir.join("lef/sky130_fd_sc_hd.lef"));
    let def = require(design_dir(name).join(format!("{name}.placed.def")));

    let mut interner = StringInterner::new();
    let tech = load_tech_db(&tlef, &lef, &mut interner)
        .expect("load_tech_db")
        .0;
    let design = parse_def(&def, &tech, None).expect("parse_def");
    let tracks = layer_tracks(&design, &tech);
    let report = access_points(&design, &tech, &tracks);
    (tech, design, tracks, report)
}

/// `cell/pin` for instance pins, the port name for io `BTERM`s — the
/// name a finding prints.
fn pin_label(db: &DesignDb, pin: PinId) -> String {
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

/// Reads the committed `<d>.guide` reference (OpenROAD
/// `global_route -guide_file` output), parses it, and joins the
/// blocks to design nets. A missing or unparseable file is a loud
/// failure — never a skip.
fn load_guide(
    db: &DesignDb,
    tech: &TechDb,
    name: &str,
) -> (Vec<(String, Vec<GuideBox>)>, GuideJoin) {
    let path = require(design_dir(name).join(format!("{name}.guide")));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let parsed = parse_guides(&text, tech)
        .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()));
    let join = join_guides(db, tech, &parsed).expect("guide join failed");
    (parsed, join)
}

fn net_name(db: &DesignDb, net: NetId) -> String {
    db.strings.resolve(db.net_names[net.0 as usize]).to_string()
}

fn print_findings(db: &DesignDb, report: &AccessReport) {
    for f in &report.off_track {
        let net = f
            .net
            .map(|n| db.strings.resolve(db.net_names[n.0 as usize]))
            .unwrap_or("<none>");
        println!(
            "  off_track {} net={net} rects={:?}",
            pin_label(db, f.pin),
            f.rects
        );
    }
    for &p in &report.no_shapes {
        println!("  no_shapes {}", pin_label(db, p));
    }
}

// ---------------------------------------------------------------------------
// Track census
// ---------------------------------------------------------------------------

/// Per-layer, per-axis track counts on the merged grid; the preferred
/// axis is covered on every routing layer, and the sky130 techlef's
/// LEF-side lists are empty — the whole grid is DEF-sourced.
#[test]
fn test_track_census() {
    for name in ["gcd", "picorv32"] {
        let (tech, _, tracks, _) = load(name);
        println!("== {name} track census (layer dir tracks_x tracks_y) ==");
        for (i, layer) in tech.routing_layers.iter().enumerate() {
            println!(
                "  {:5} {:?} {:6} {:6}",
                tech.strings.resolve(layer.name),
                layer.dir,
                tracks[i].tracks_x.len(),
                tracks[i].tracks_y.len(),
            );
            // Both placed DEFs declare both axes on all six routing layers.
            assert!(
                !tracks[i].tracks_x.is_empty() && !tracks[i].tracks_y.is_empty(),
                "{name}: {} has an empty track axis",
                tech.strings.resolve(layer.name)
            );
        }
        let gaps = track_gaps(&tech, &tracks);
        for g in &gaps {
            println!(
                "  gap: {} axis {:?}",
                tech.strings
                    .resolve(tech.routing_layers[g.layer.0 as usize].name),
                g.axis
            );
        }
        assert!(gaps.is_empty(), "{name}: preferred-axis track gaps");

        // sky130 honesty: the techlef carries zero `TRACKS` records, so
        // every count above is DEF-sourced — the LEF lists are empty.
        let lef_total: usize = tech
            .routing_layers
            .iter()
            .map(|l| l.tracks_x.len() + l.tracks_y.len())
            .sum();
        println!("{name}: LEF-source track coords total = {lef_total} (grid is DEF-sourced)");
    }
}

// ---------------------------------------------------------------------------
// Access census
// ---------------------------------------------------------------------------

/// Every member pin of every signal net has ≥1 access point on at least
/// one layer — checked per element (per pin), not only via `off_track`
/// emptiness. Per-layer counts are the real-coverage evidence.
#[test]
fn test_access_census() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, tracks, report) = load(name);

        println!("== {name} access census ==");
        let member_pins: usize = (0..db.num_nets())
            .map(|n| db.net_pins(grus_eda_core::interner::NetId(n as u32)).len())
            .sum();
        println!(
            "{name}: member_pins={member_pins} points={} off_track={} no_shapes={}",
            report.points.len(),
            report.off_track.len(),
            report.no_shapes.len()
        );
        print_findings(&db, &report);
        assert!(
            report.off_track.is_empty() && report.no_shapes.is_empty(),
            "{name}: access findings (see printed names)"
        );

        // §7.5 per-element check: every iterated member pin produced at
        // least one point.
        let mut covered: std::collections::BTreeSet<PinId> = std::collections::BTreeSet::new();
        for ap in &report.points {
            covered.insert(ap.pin);
        }
        for n in 0..db.num_nets() {
            for &p in db.net_pins(grus_eda_core::interner::NetId(n as u32)) {
                assert!(
                    covered.contains(&p),
                    "{name}: member pin {} has no access point",
                    pin_label(&db, p)
                );
            }
        }

        println!("{name}: per-layer access points");
        let li1 = tech.layer_by_name[&tech.strings.get("li1").unwrap()].0 as usize;
        let met1 = tech.layer_by_name[&tech.strings.get("met1").unwrap()].0 as usize;
        for (i, layer) in tech.routing_layers.iter().enumerate() {
            println!(
                "  {:5} {:6}",
                tech.strings.resolve(layer.name),
                report.per_layer[i]
            );
        }
        assert!(!report.points.is_empty());
        // Pin-bearing layers: instance pins live on li1 (+ some met1),
        // io ports on met2+.
        assert!(report.per_layer[li1] > 0, "{name}: li1 access points");
        assert!(report.per_layer[met1] > 0, "{name}: met1 access points");

        // Determinism with nonzero evidence (§7.7): a second run on the
        // same grid emits the identical point list.
        let r2 = access_points(&db, &tech, &tracks);
        assert_eq!(report.points, r2.points, "{name}: nondeterministic APs");
    }
}

// ---------------------------------------------------------------------------
// Off-track fixture
// ---------------------------------------------------------------------------

/// The macro pin rect `[100,300]×[100,300]` sits strictly between the
/// 1000-DBU-period met1 tracks — every axis misses. The io port covers
/// the (1000, 1000) crossing, so the report is a named finding on one
/// pin, not "everything failed".
const OFFTRACK_LEF: &str = r#"
UNITS
  DATABASE MICRONS 1000 ;
END UNITS
SITE unithd
  CLASS CORE ;
  SIZE 0.46 BY 2.72 ;
END unithd
LAYER met1
  TYPE ROUTING ;
  DIRECTION HORIZONTAL ;
  PITCH 0.34 ;
  WIDTH 0.14 ;
END met1
TRACKS X 0.0 DO 3 STEP 1.0 LAYER met1 ;
TRACKS Y 0.0 DO 3 STEP 1.0 LAYER met1 ;
MACRO CELL
  CLASS CORE ;
  SIZE 1.0 BY 1.0 ;
  PIN A
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.1 0.1 0.3 0.3 ;
    END
  END A
END CELL
END LIBRARY
"#;

const OFFTRACK_DEF: &str = r#"VERSION 5.8 ;
DIVIDERCHAR "/" ;
BUSBITCHARS "[]" ;
DESIGN d ;
UNITS DISTANCE MICRONS 1000 ;
DIEAREA ( 0 0 ) ( 4000 4000 ) ;
ROW ROW_0 unithd 0 0 N DO 4 BY 1 STEP 460 2720 ;
TRACKS X 0 DO 5 STEP 1000 LAYER met1 ;
TRACKS Y 0 DO 5 STEP 1000 LAYER met1 ;
COMPONENTS 1 ;
- u0 CELL + PLACED ( 0 0 ) N ;
END COMPONENTS
PINS 1 ;
- io + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -70 -70 ) ( 70 70 ) + PLACED ( 1000 1000 ) N ;
END PINS
NETS 1 ;
- n1 ( PIN io ) ( u0 A ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

#[test]
fn test_access_off_track_fixture() {
    let mut interner = StringInterner::new();
    let mut tech = TechDb::new();
    parse_lef_bytes(OFFTRACK_LEF.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
    tech.strings = interner.clone();
    tech.rebuild_maps();
    let db = parse_def_bytes(OFFTRACK_DEF.as_bytes(), &tech, None).expect("fixture DEF parses");

    let tracks = layer_tracks(&db, &tech);
    let report = access_points(&db, &tech, &tracks);

    // u0/A rect [100,300]×[100,300] misses every met1 track on both
    // axes — exactly one named off-track finding.
    assert_eq!(report.off_track.len(), 1, "{:?}", report.off_track);
    let f = &report.off_track[0];
    let label = pin_label(&db, f.pin);
    println!("off_track finding: {label} rects={:?}", f.rects);
    assert_eq!(label, "u0/A");
    assert!(report.no_shapes.is_empty(), "{:?}", report.no_shapes);

    // The io port covers the (1000,1000) track crossing — its points
    // keep `points` nonempty so the finding is a named pin, not a void.
    assert!(!report.points.is_empty());
    assert!(report.points.iter().all(|ap| ap.pin != f.pin));
}

// ---------------------------------------------------------------------------
// Fail-proof (AGENTS §7.7)
// ---------------------------------------------------------------------------

/// Green → red → green: clearing every layer's preferred-axis list must
/// turn the census red, and rebuilding the grid restores green.
#[test]
fn test_access_failproof() {
    let (tech, db, tracks, report) = load("gcd");
    assert!(
        report.off_track.is_empty(),
        "gcd control must start clean: {:?}",
        report.off_track
    );

    let mut degraded = tracks.clone();
    for (i, layer) in tech.routing_layers.iter().enumerate() {
        match layer.dir {
            LayerDir::Horizontal => degraded[i].tracks_y.clear(),
            LayerDir::Vertical => degraded[i].tracks_x.clear(),
        }
    }
    let red = access_points(&db, &tech, &degraded);
    println!(
        "gcd with preferred axes dropped: off_track={} (first few: {})",
        red.off_track.len(),
        red.off_track
            .iter()
            .take(5)
            .map(|f| pin_label(&db, f.pin))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(
        !red.off_track.is_empty(),
        "dropping preferred-axis tracks must turn the census red"
    );

    let restored = access_points(&db, &tech, &layer_tracks(&db, &tech));
    assert!(
        restored.off_track.is_empty(),
        "rebuilt grid must restore green"
    );

    // The axis enum is also exercised: gaps report the preferred axis.
    let gaps = track_gaps(&tech, &degraded);
    assert_eq!(gaps.len(), tech.routing_layers.len());
    assert!(
        gaps.iter()
            .all(|g| match tech.routing_layers[g.layer.0 as usize].dir {
                LayerDir::Horizontal => g.axis == Axis::Y,
                LayerDir::Vertical => g.axis == Axis::X,
            })
    );
}

// ---------------------------------------------------------------------------
// Guide join
// ---------------------------------------------------------------------------

/// Every guide block resolves to a design net in file order (an extra
/// name would bail inside `resolve_guide_nets`); the absent `net_names`
/// nets classify into `missing_signal` (a gap — empty on both designs)
/// and `absent_expected` (<2-pin or non-signal, named not silent).
#[test]
fn test_guide_join() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, _, _) = load(name);
        let (parsed, join) = load_guide(&db, &tech, name);

        assert_eq!(
            join.nets.len(),
            parsed.len(),
            "{name}: unresolved guide blocks"
        );
        for ((net, _), (pname, _)) in join.nets.iter().zip(&parsed) {
            assert_eq!(guide_net_name(&db, *net), *pname, "{name}: order drift");
        }

        let missing: Vec<String> = join
            .missing_signal
            .iter()
            .map(|&n| net_name(&db, n))
            .collect();
        let mut absent: Vec<String> = join
            .absent_expected
            .iter()
            .map(|&n| net_name(&db, n))
            .collect();
        absent.sort();
        println!(
            "{name}: guide_blocks={} joined={} missing_signal={:?} absent_expected={} {:?}",
            parsed.len(),
            join.nets.len(),
            missing,
            absent.len(),
            absent
        );
        assert!(
            join.missing_signal.is_empty(),
            "{name}: missing_signal {missing:?}"
        );
        if name == "gcd" {
            // VGND/VPWR live in SPECIALNETS (`pdn_nets`), not `NETS`
            // — every `net_names` net has a guide block on gcd.
            assert!(absent.is_empty(), "{name}: absent_expected");
        }
    }
}

// ---------------------------------------------------------------------------
// Graph census
// ---------------------------------------------------------------------------

/// Per-guided-net region/node/edge census: nonzero totals, no
/// zero-coverage (net,layer) pairs, nodes sorted and deduped, and the
/// union bound `nodes <= Σ_box |covered ix|·|covered iy|` — the
/// O(boxes × tracks) sizing, never O(die).
#[test]
fn test_graph_census() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, tracks, _) = load(name);
        let (_, join) = load_guide(&db, &tech, name);
        let graphs = build_route_graphs(&db, &tech, &tracks, &join);

        assert!(
            graphs.total_nodes > 0 && graphs.total_edges > 0,
            "{name}: empty graph"
        );
        let zc: Vec<String> = graphs
            .zero_coverage
            .iter()
            .map(|z| format!("({},{})", net_name(&db, z.net), z.layer.0))
            .collect();
        assert!(
            graphs.zero_coverage.is_empty(),
            "{name}: zero_coverage {zc:?}"
        );

        let hull = HullMask::new(&db, &tech);
        let transit_l = (0..tech.routing_layers.len())
            .find(|&l| !hull.masked(l as u8))
            .map(|l| l as u8);
        let grid = |r: &grus_eda_core::tech_db::RectDbu, lt: &LayerTracks| -> usize {
            let nx = lt.tracks_x.partition_point(|&t| t <= r.xh)
                - lt.tracks_x.partition_point(|&t| t < r.xl);
            let ny = lt.tracks_y.partition_point(|&t| t <= r.yh)
                - lt.tracks_y.partition_point(|&t| t < r.yl);
            nx * ny
        };
        let union =
            |a: grus_eda_core::tech_db::RectDbu, b: grus_eda_core::tech_db::RectDbu| {
                grus_eda_core::tech_db::RectDbu::new(
                    a.xl.min(b.xl),
                    a.yl.min(b.yl),
                    a.xh.max(b.xh),
                    a.yh.max(b.yh),
                )
            };
        for (g, (net, boxes)) in graphs.nets.iter().zip(&join.nets) {
            assert!(
                g.nodes.windows(2).all(|w| w[0] < w[1]),
                "{name}: nodes unsorted or duplicated"
            );
            // Per-layer union bound: guide boxes contribute their
            // covered crossings (the mask only removes). On the
            // lowest unmasked layer `transit_extend` adds each member
            // host hull's track grid plus an index-adjacent
            // L-corridor to the nearest box pair — the corridor lies
            // inside the index bbox spanning the hull and the net's
            // box union on that layer, so per host hull the grid of
            // that bbox bounds the extension.
            let mut bounds: BTreeMap<u8, usize> = BTreeMap::new();
            for b in boxes {
                *bounds.entry(b.layer.0).or_default() +=
                    grid(&b.rect, &tracks[b.layer.0 as usize]);
            }
            let cover = pin_rects(&db, &tech, *net);
            if let Some(l) = transit_l
                && !cover.is_empty()
            {
                let mut span: Option<grus_eda_core::tech_db::RectDbu> = None;
                for b in boxes.iter().filter(|b| b.layer.0 == l) {
                    span = Some(match span {
                        None => b.rect,
                        Some(r) => union(r, b.rect),
                    });
                }
                for &c in cover.keys() {
                    let h = cell_hull_rect(&db, &tech, c);
                    // Hull grid alone when no box covers the layer
                    // (`base.is_empty()` skips only the corridor).
                    let ext = span.map_or(h, |s| union(h, s));
                    *bounds.entry(l).or_default() += grid(&ext, &tracks[l as usize]);
                }
            }
            // Escape pairs: the halo ⊆ the pin shape-bbox's covered
            // range inflated `halo_lines` index steps per axis, and a
            // corridor stays within `corridor_lines` steps of the halo
            // (its far end is a pre-existing pair already bounded
            // above) — so halo+corridor ⊆ the range inflated by both.
            let esc = grus_eda_core::drt::graph::EscapeCfg::DEFAULT;
            let h = (esc.halo_lines + esc.corridor_lines).max(0) as usize;
            for rec in &graphs.escapes {
                if rec.net != *net || rec.pairs_added == 0 {
                    continue;
                }
                let shapes = pin_shapes(&db, &tech, rec.pin);
                let Some(bbox) = shapes.iter().map(|s| s.1).reduce(union) else {
                    continue;
                };
                let lo = shapes.iter().map(|s| s.0.0).min().unwrap_or(0);
                let hi = shapes
                    .iter()
                    .map(|s| s.0.0)
                    .max()
                    .unwrap_or(0)
                    .max(transit_l.unwrap_or(0));
                for l in lo.min(hi)..=hi {
                    let lt = &tracks[l as usize];
                    let xa = lt
                        .tracks_x
                        .partition_point(|&t| t < bbox.xl)
                        .saturating_sub(h);
                    let xb = (lt.tracks_x.partition_point(|&t| t <= bbox.xh) + h)
                        .min(lt.tracks_x.len());
                    let ya = lt
                        .tracks_y
                        .partition_point(|&t| t < bbox.yl)
                        .saturating_sub(h);
                    let yb = (lt.tracks_y.partition_point(|&t| t <= bbox.yh) + h)
                        .min(lt.tracks_y.len());
                    *bounds.entry(l).or_default() += (xb - xa) * (yb - ya);
                }
            }
            let mut per_layer: BTreeMap<u8, usize> = BTreeMap::new();
            for n in &g.nodes {
                *per_layer.entry(n.layer.0).or_default() += 1;
            }
            for (l, cnt) in &per_layer {
                let bound = bounds.get(l).copied().unwrap_or(0);
                assert!(
                    *cnt <= bound,
                    "{name}: net {} layer {l} nodes {cnt} > union bound {bound}",
                    net_name(&db, g.net),
                );
            }
        }

        println!(
            "{name}: guide_nets={} missing_signal={} absent_expected={} zero_cov={} nodes={} edges={} escapes={}",
            join.nets.len(),
            join.missing_signal.len(),
            join.absent_expected.len(),
            graphs.zero_coverage.len(),
            graphs.total_nodes,
            graphs.total_edges,
            graphs.region_escape.len()
        );
    }
}

/// The attachment partition, checked per element (§7.5): every member
/// pin of every guided net has ≥1 attached node or appears in
/// `region_escape` — the pre-halo escape set, recorded even when the
/// pin-halo escape later re-attached the pin. `escapes` parallels
/// `region_escape` exactly: refused escapes (`CorridorBound`,
/// `NoAnchor`, `HaloEmpty`) added no pairs and still hold an empty `pin_nodes`
/// list, while a pin with attached nodes must carry a `Halo` or
/// `CorridorMasked` record. Escape names print per design; the gcd
/// set is pinned.
#[test]
fn test_pin_attachment() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, tracks, _) = load(name);
        let (_, join) = load_guide(&db, &tech, name);
        let graphs = build_route_graphs(&db, &tech, &tracks, &join);
        let escapes: std::collections::BTreeSet<PinId> =
            graphs.region_escape.iter().map(|e| e.pin).collect();
        let records: std::collections::BTreeMap<PinId, &grus_eda_core::drt::graph::EscapeRecord> =
            graphs.escapes.iter().map(|e| (e.pin, e)).collect();
        assert_eq!(
            records.len(),
            escapes.len(),
            "{name}: escapes does not parallel region_escape"
        );
        let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
        for e in &graphs.escapes {
            let tok = e.token();
            *kinds
                .entry(tok.split('(').next().unwrap().to_string())
                .or_default() += 1;
        }
        println!("{name}: escape kinds {kinds:?}");

        let mut members_total = 0usize;
        for g in &graphs.nets {
            let members = db.net_pins(g.net);
            members_total += members.len();
            assert_eq!(
                g.pin_nodes.len(),
                members.len(),
                "{name}: pin_nodes does not cover every member pin"
            );
            for (i, &(pin, ref ids)) in g.pin_nodes.iter().enumerate() {
                assert_eq!(pin, members[i], "{name}: pin order");
                assert!(ids.windows(2).all(|w| w[0] < w[1]));
                match (escapes.contains(&pin), records.get(&pin)) {
                    (true, Some(rec)) => {
                        match rec.kind {
                            // Refused escapes added nothing — the pin
                            // stays unattached.
                            EscapeKind::CorridorBound
                            | EscapeKind::NoAnchor
                            | EscapeKind::HaloEmpty => {
                                assert!(
                                    ids.is_empty(),
                                    "{name}: refused escape {} has nodes",
                                    pin_label(&db, pin)
                                );
                            }
                            // A landed halo/corridor puts its pairs in
                            // region; attach is non-structural (a pin
                            // rect covering no track crossing on its
                            // own layers stays empty).
                            EscapeKind::Halo | EscapeKind::CorridorMasked => {}
                        }
                        if !ids.is_empty() {
                            assert!(
                                matches!(
                                    rec.kind,
                                    EscapeKind::Halo | EscapeKind::CorridorMasked
                                ),
                                "{name}: re-attached escape {} records {:?}",
                                pin_label(&db, pin),
                                rec.kind
                            );
                        }
                    }
                    (false, None) => {
                        assert!(
                            !ids.is_empty(),
                            "{name}: pin {} of net {} attached nothing and is not named",
                            pin_label(&db, pin),
                            net_name(&db, g.net)
                        );
                    }
                    _ => panic!(
                        "{name}: pin {} region_escape/escapes mismatch",
                        pin_label(&db, pin)
                    ),
                }
            }
        }

        let labels: Vec<String> = graphs
            .region_escape
            .iter()
            .map(|e| format!("{} (net {})", pin_label(&db, e.pin), net_name(&db, e.net)))
            .collect();
        let io_escapes = graphs
            .region_escape
            .iter()
            .filter(|e| db.pin_cells[e.pin.0 as usize].is_none())
            .count();
        println!(
            "{name}: member_pins={members_total} region_escape={} (io={io_escapes} inst={}) {labels:?}",
            labels.len(),
            labels.len() - io_escapes
        );
        let mut names: Vec<String> = graphs
            .region_escape
            .iter()
            .map(|e| pin_label(&db, e.pin))
            .collect();
        names.sort();
        if name == "gcd" {
            // 3 instance pins of the guide-stops-at-GCell-boundary
            // class plus 14 io ports whose ±140 met2 square holds an
            // x-track but no y-track — no in-region crossing exists
            // inside the pin shape. Recorded in docs/results.md.
            assert_eq!(
                names,
                [
                    "_301_/B1",
                    "_307_/B1",
                    "_313_/X",
                    "req_msg[0]",
                    "req_msg[16]",
                    "req_msg[17]",
                    "req_msg[18]",
                    "req_msg[1]",
                    "req_msg[25]",
                    "req_msg[26]",
                    "req_msg[2]",
                    "req_msg[3]",
                    "req_msg[9]",
                    "resp_msg[0]",
                    "resp_msg[10]",
                    "resp_msg[1]",
                    "resp_msg[9]",
                ]
            );
        } else {
            // Picorv32: same two classes — 355 instance pins at
            // guide-region boundaries and 237 io ports whose ±140
            // met2 square holds no in-region track crossing. Pin the
            // split so silent drift in either class trips the gate.
            assert_eq!(names.len(), 592, "{name}: region_escape drift");
            assert_eq!(io_escapes, 237, "{name}: io escape drift");
        }
    }
}

/// Determinism with nonzero evidence (§7.7): two runs produce
/// identical nodes, edges, and pin attachments on both designs.
#[test]
fn test_graph_determinism() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, tracks, _) = load(name);
        let (_, join) = load_guide(&db, &tech, name);
        let g1 = build_route_graphs(&db, &tech, &tracks, &join);
        let g2 = build_route_graphs(&db, &tech, &tracks, &join);
        assert!(
            g1.total_nodes > 0 && g1.total_edges > 0,
            "{name}: empty graph proves nothing"
        );
        assert_eq!(g1.nets, g2.nets, "{name}: nondeterministic graphs");
        assert_eq!(g1.zero_coverage, g2.zero_coverage);
        assert_eq!(g1.region_escape, g2.region_escape);
        assert_eq!(g1.escapes, g2.escapes);
        assert_eq!(g1.total_nodes, g2.total_nodes);
        assert_eq!(g1.total_edges, g2.total_edges);
        assert_eq!(g1.total_via_edges, g2.total_via_edges);
        assert_eq!(g1.via_edges_per_pair, g2.via_edges_per_pair);
    }
}

// ---------------------------------------------------------------------------
// Region-escape fixture
// ---------------------------------------------------------------------------

/// A met1 5×5 grid (tracks at 0..4000 step 1000); `u0/A` is a macro
/// pin rect `[900,1100]²` centered on crossing (1000,1000), io port a
/// `[2900,3100]²` rect on crossing (3000,3000). Net `n1` joins them.
const REGION_LEF: &str = r#"
UNITS
  DATABASE MICRONS 1000 ;
END UNITS
SITE unithd
  CLASS CORE ;
  SIZE 0.46 BY 2.72 ;
END unithd
LAYER met1
  TYPE ROUTING ;
  DIRECTION HORIZONTAL ;
  PITCH 0.34 ;
  WIDTH 0.14 ;
END met1
MACRO CELL
  CLASS CORE ;
  SIZE 2.0 BY 2.0 ;
  PIN A
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.9 0.9 1.1 1.1 ;
    END
  END A
END CELL
END LIBRARY
"#;

const REGION_DEF: &str = r#"VERSION 5.8 ;
DIVIDERCHAR "/" ;
BUSBITCHARS "[]" ;
DESIGN d ;
UNITS DISTANCE MICRONS 1000 ;
DIEAREA ( 0 0 ) ( 4000 4000 ) ;
ROW ROW_0 unithd 0 0 N DO 8 BY 1 STEP 460 2720 ;
TRACKS X 0 DO 5 STEP 1000 LAYER met1 ;
TRACKS Y 0 DO 5 STEP 1000 LAYER met1 ;
COMPONENTS 1 ;
- u0 CELL + PLACED ( 0 0 ) N ;
END COMPONENTS
PINS 1 ;
- io + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 3000 3000 ) N ;
END PINS
NETS 1 ;
- n1 ( PIN io ) ( u0 A ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

/// Green → red → green: the full guide attaches both pins; shrinking
/// u0/A's box below its pin rect's y-tracks escapes exactly `u0/A`;
/// shrinking both boxes under the grid escapes every member pin and
/// names `(n1, met1)` a zero-coverage pair; restoring goes green.
#[test]
fn test_region_escape_fixture() {
    let mut interner = StringInterner::new();
    let mut tech = TechDb::new();
    parse_lef_bytes(REGION_LEF.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
    tech.strings = interner.clone();
    tech.rebuild_maps();
    let db = parse_def_bytes(REGION_DEF.as_bytes(), &tech, None).expect("fixture DEF parses");
    let tracks = layer_tracks(&db, &tech);

    let guide = |text: &str| {
        let parsed = parse_guides(text, &tech).expect("fixture guide parses");
        join_guides(&db, &tech, &parsed).expect("fixture join")
    };

    // Control: each pin's crossing sits inside its own guide box.
    let full = "n1\n(\n0 0 2000 2000 met1\n2500 2500 3500 3500 met1\n)\n";
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(full));
    assert_eq!(graphs.nets.len(), 1);
    assert!(graphs.total_nodes > 0 && graphs.total_edges > 0);
    assert!(
        graphs.region_escape.is_empty(),
        "{:?}",
        graphs.region_escape
    );
    assert!(graphs.zero_coverage.is_empty());
    assert!(
        graphs.nets[0]
            .pin_nodes
            .iter()
            .all(|(_, ids)| !ids.is_empty())
    );

    // The shrunk box covers x-track 1000 but no y-track inside u0/A's
    // rect — exactly u0/A escapes; io stays attached; met1 still has
    // covered crossings so the census stays clean of zero_coverage.
    let shrunk = "n1\n(\n500 200 1500 800 met1\n2500 2500 3500 3500 met1\n)\n";
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(shrunk));
    assert!(
        graphs.zero_coverage.is_empty(),
        "{:?}",
        graphs.zero_coverage
    );
    assert_eq!(graphs.region_escape.len(), 1, "{:?}", graphs.region_escape);
    let e = &graphs.region_escape[0];
    assert_eq!(pin_label(&db, e.pin), "u0/A");
    assert_eq!(net_name(&db, e.net), "n1");
    // The halo reaches index-adjacent pairs of the io box's region —
    // a span-1 merge, no corridor.
    assert_eq!(graphs.escapes.len(), 1);
    let rec = graphs.escapes[0];
    assert_eq!(rec.kind, EscapeKind::Halo);
    assert_eq!(rec.corridor_span, 0);
    assert_eq!(rec.token(), "halo");

    // Fail-proof: both boxes under the grid — every member pin escapes
    // and (n1, met1) is a named zero-coverage pair, then restoring the
    // full guide returns green.
    let empty = "n1\n(\n500 200 1500 800 met1\n500 200 1500 800 met1\n)\n";
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(empty));
    assert_eq!(graphs.total_nodes, 0);
    assert_eq!(graphs.region_escape.len(), 2, "{:?}", graphs.region_escape);
    // With no region pairs to anchor to, every escape is refused as
    // `NoAnchor` — nothing enters the graph.
    assert_eq!(graphs.escapes.len(), 2);
    assert!(
        graphs.escapes.iter().all(|e| e.kind == EscapeKind::NoAnchor
            && e.pairs_added == 0
            && e.corridor_span == 0
            && e.token() == "no_anchor"),
        "{:?}",
        graphs.escapes
    );
    assert_eq!(graphs.zero_coverage.len(), 1);
    let z = &graphs.zero_coverage[0];
    assert_eq!(net_name(&db, z.net), "n1");
    assert_eq!(z.layer.0, 0);

    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(full));
    assert!(graphs.region_escape.is_empty() && graphs.zero_coverage.is_empty());
}

// ---------------------------------------------------------------------------
// Via candidates + layer-transition edges
// ---------------------------------------------------------------------------

/// `variants.baseline.vias_per_cut_layer` (+ `via_names_meaning`) of
/// the committed `<d>.drt.reference.json` — `require`'d so a missing
/// file is a loud failure.
fn load_drt_ref(name: &str) -> serde_json::Value {
    let path = require(design_dir(name).join(format!("{name}.drt.reference.json")));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()))
}

/// The routed-DEF via census grouped by cut layer: `vias_per_cut_layer`
/// (name → instance count) bucketed by `via_names_meaning`'s cut name —
/// per cut layer `(majority name, total instances, used names)`.
/// `def_viarule:`-prefixed DEF names carry no `via_names_meaning`
/// entry and land under `<unknown>`, matching no real cut layer.
fn ref_via_census(r: &serde_json::Value) -> BTreeMap<String, (String, u64, Vec<String>)> {
    let census = r["variants"]["baseline"]["vias_per_cut_layer"]
        .as_object()
        .expect("vias_per_cut_layer missing");
    let meaning = r["variants"]["baseline"]["via_names_meaning"]
        .as_object()
        .expect("via_names_meaning missing");
    let mut by_cut: BTreeMap<String, Vec<(String, u64)>> = BTreeMap::new();
    for (via, count) in census {
        let cut = meaning
            .get(via)
            .and_then(|v| v.as_str())
            .unwrap_or("<unknown>");
        by_cut
            .entry(cut.to_string())
            .or_default()
            .push((via.clone(), count.as_u64().unwrap()));
    }
    by_cut
        .into_iter()
        .map(|(cut, mut used)| {
            used.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            let names: Vec<String> = used.iter().map(|(n, _)| n.clone()).collect();
            let total: u64 = used.iter().map(|(_, c)| c).sum();
            (cut, (used[0].0.clone(), total, names))
        })
        .collect()
}

/// The pair's policy pick, resolved to its interned name. `db.strings`
/// — not `tech.strings` — resolves every candidate name: it clones the
/// tech interner at parse start and additionally carries the DEF `VIAS`
/// names.
fn default_name<'a>(db: &'a DesignDb, table: &'a ViaTable, p: &ViaPair) -> &'a str {
    let c = &table.candidates[p.candidates[p.default.unwrap() as usize] as usize];
    db.strings.resolve(c.name)
}

fn routing_name(tech: &TechDb, l: LayerId) -> &str {
    tech.strings.resolve(tech.routing_layers[l.0 as usize].name)
}

/// The candidate table on both designs: every adjacent pair has ≥1
/// candidate (`gaps`/`unmatched` empty), counts pinned `{5,6,6,6,6}`
/// (five LEF defs per pair plus the four DEF `VIAS` generated records
/// on pairs 1–4 — `def_vias` retention exercised end to end), and the
/// per-pair default joins to the reference `vias_per_cut_layer`
/// census — matched on via/via2/via3, a name-only divergence on mcon
/// (`L1M1_PR` ≡ `L1M1_PR_MR` rect-for-rect, asserted per element), and
/// via4 unobserved.
#[test]
fn test_via_candidate_table() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, _, _) = load(name);
        let table = via_table(&tech, &db).expect("via_table");
        let ref_census = ref_via_census(&load_drt_ref(name));

        let gaps: Vec<String> = table
            .gaps
            .iter()
            .map(|g| {
                format!(
                    "({},{})",
                    routing_name(&tech, g.lower),
                    routing_name(&tech, g.upper)
                )
            })
            .collect();
        assert!(table.gaps.is_empty(), "{name}: via gaps {gaps:?}");
        let unmatched: Vec<String> = table
            .unmatched
            .iter()
            .map(|u| db.strings.resolve(u.name).to_string())
            .collect();
        assert!(
            table.unmatched.is_empty(),
            "{name}: unmatched via defs {unmatched:?}"
        );

        let counts: Vec<usize> = table.pairs.iter().map(|p| p.candidates.len()).collect();
        assert_eq!(counts, [5, 6, 6, 6, 6], "{name}: candidate counts");
        assert_eq!(table.candidates.len(), 29, "{name}: 25 LEF + 4 DEF vias");
        for p in &table.pairs {
            assert!(p.cut.is_some(), "{name}: pair {p:?} has no cut layer");
        }

        let defaults: Vec<&str> = table
            .pairs
            .iter()
            .map(|p| default_name(&db, &table, p))
            .collect();
        assert_eq!(
            defaults,
            ["L1M1_PR", "M1M2_PR", "M2M3_PR", "M3M4_PR", "M4M5_PR"],
            "{name}: default picks"
        );

        println!("== {name} via candidate table ==");
        for p in &table.pairs {
            let cut_name = tech.strings.resolve(p.cut.unwrap());
            let (majority, total, used) = ref_census
                .get(cut_name)
                .map(|(m, t, u)| (m.as_str(), *t, u.clone()))
                .unwrap_or(("<unobserved>", 0, Vec::new()));
            let our = default_name(&db, &table, p).to_string();
            println!(
                "  {}–{} cut={cut_name} candidates={} default={our} ref_majority={majority} ref_total={total} ref_used={used:?}",
                routing_name(&tech, p.lower),
                routing_name(&tech, p.upper),
                p.candidates.len(),
            );
            match cut_name {
                "via" | "via2" | "via3" => {
                    assert_eq!(
                        our, majority,
                        "{name}: default diverges from reference on {cut_name}"
                    );
                }
                "mcon" => {
                    assert_eq!(majority, "L1M1_PR_MR", "{name}: mcon majority drift");
                    assert_eq!(our, "L1M1_PR");
                    // Name-only divergence: the two defs must stay
                    // rect-for-rect identical — a future deck change
                    // that differentiates them fails loudly here.
                    let rects_of = |n: &str| {
                        table
                            .candidates
                            .iter()
                            .find(|c| db.strings.resolve(c.name) == n)
                            .unwrap()
                            .rects
                            .clone()
                    };
                    assert_eq!(rects_of("L1M1_PR"), rects_of("L1M1_PR_MR"));
                }
                "via4" => {
                    // Zero M4M5 instances in either routed DEF — a
                    // policy pick with no reference evidence.
                    assert!(
                        !ref_census.contains_key("via4"),
                        "{name}: via4 unexpectedly observed"
                    );
                }
                other => panic!("{name}: unexpected cut layer {other}"),
            }
        }
    }
}

/// The layer-transition edge census: `total_via_edges` nonzero on both
/// designs; `via_edges_per_pair` printed and joined to the reference
/// census; met2–met3 pinned at 0 — the named edge-domain tech gap
/// (met2 coords ≡10 mod 20, met3 ≡0 mod 20, the grids never coincide);
/// every edge endpoint checked per element for adjacent layers at an
/// identical (x,y); deterministic double-run.
#[test]
fn test_via_edge_census() {
    for name in ["gcd", "picorv32"] {
        let (tech, db, tracks, _) = load(name);
        let (_, join) = load_guide(&db, &tech, name);
        let graphs = build_route_graphs(&db, &tech, &tracks, &join);
        let table = via_table(&tech, &db).expect("via_table");
        let ref_census = ref_via_census(&load_drt_ref(name));

        assert!(
            graphs.total_via_edges > 0,
            "{name}: zero via edges — the census is vacuous"
        );
        assert_eq!(
            graphs.via_edges_per_pair.len(),
            tech.routing_layers.len() - 1
        );
        // met2–met3 is pinned at 0 — the named edge-domain tech gap
        // (met2 coords ≡10 mod 20, met3 ≡0 mod 20, the grids never
        // coincide; docs/e6-drt.md §6). met4–met5's shared crossings
        // (1 gcd / 36 picorv32 pre-coverage) admit no guide-covered
        // node pair on either design. The full row is pinned so
        // silent drift trips the gate.
        // The hull mask's node filter removes shared crossings inside
        // foreign instance hulls on masked layers (li1/met1) — the
        // census drop vs the pre-mask pins is the mask working, not
        // lost connectivity (masked nodes are unreachable by
        // definition).
        let expected: Vec<usize> = if name == "gcd" {
            vec![6_636, 322, 0, 2, 0]
        } else {
            vec![180_427, 11_148, 0, 47, 0]
        };
        assert_eq!(
            graphs.via_edges_per_pair, expected,
            "{name}: via-edge census drift"
        );
        assert_eq!(graphs.total_via_edges, expected.iter().sum::<usize>());

        // §7.5 per-element check: every via edge connects adjacent
        // layers at the same (x,y).
        for g in &graphs.nets {
            for e in &g.via_edges {
                let lo = g.nodes[e.lower as usize];
                let hi = g.nodes[e.upper as usize];
                assert!(e.lower < e.upper, "{name}: via edge order");
                assert_eq!(lo.layer.0 + 1, hi.layer.0, "{name}: non-adjacent via");
                let lt = &tracks[lo.layer.0 as usize];
                let ut = &tracks[hi.layer.0 as usize];
                assert_eq!(lt.tracks_x[lo.ix as usize], ut.tracks_x[hi.ix as usize]);
                assert_eq!(lt.tracks_y[lo.iy as usize], ut.tracks_y[hi.iy as usize]);
            }
        }

        assert!(table.gaps.is_empty(), "{name}: via gaps");
        assert!(
            graphs.via_edges_per_pair[0] > 0
                && graphs.via_edges_per_pair[1] > 0
                && graphs.via_edges_per_pair[3] > 0,
            "{name}: pairs the reference transitions have no edges"
        );

        println!("== {name} via edge census ==");
        for (k, p) in table.pairs.iter().enumerate() {
            let cut_name = tech.strings.resolve(p.cut.unwrap());
            let (majority, used) = ref_census
                .get(cut_name)
                .map(|(m, _, u)| (m.as_str(), u.clone()))
                .unwrap_or(("<unobserved>", Vec::new()));
            let our = p
                .default
                .map(|_| default_name(&db, &table, p))
                .unwrap_or("<none>");
            println!(
                "  {}–{} cut={cut_name} candidates={} via_edges={} default={our} ref_majority={majority} ref_used={used:?}",
                routing_name(&tech, p.lower),
                routing_name(&tech, p.upper),
                p.candidates.len(),
                graphs.via_edges_per_pair[k],
            );
        }
        println!("{name}: total_via_edges={}", graphs.total_via_edges);

        // Determinism: a second run yields identical per-net via edges
        // and pair counts.
        let g2 = build_route_graphs(&db, &tech, &tracks, &join);
        for (a, b) in graphs.nets.iter().zip(&g2.nets) {
            assert_eq!(a.via_edges, b.via_edges, "{name}: nondeterministic via edges");
        }
        assert_eq!(graphs.via_edges_per_pair, g2.via_edges_per_pair);
    }
}

// ---------------------------------------------------------------------------
// Via-edge fixture
// ---------------------------------------------------------------------------

/// Two-layer stack with `mv12` last so truncating at `"VIA mv12"`
/// yields the no-via variant. met1 tracks land on {0,1000,2000}, met2
/// on {0,1500} — (0,0) is the only shared crossing.
const VIA_FIXTURE_LEF: &str = r#"
UNITS
  DATABASE MICRONS 1000 ;
END UNITS
SITE unithd
  CLASS CORE ;
  SIZE 0.46 BY 2.72 ;
END unithd
LAYER met1
  TYPE ROUTING ;
  DIRECTION HORIZONTAL ;
  PITCH 0.34 ;
  WIDTH 0.14 ;
END met1
LAYER via12
  TYPE CUT ;
  WIDTH 0.15 ;
END via12
LAYER met2
  TYPE ROUTING ;
  DIRECTION VERTICAL ;
  PITCH 0.46 ;
  WIDTH 0.14 ;
END met2
MACRO CELL
  CLASS CORE ;
  SIZE 2.0 BY 2.0 ;
  PIN A
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.9 0.9 1.1 1.1 ;
    END
  END A
END CELL
VIA mv12
  LAYER via12 ;
    RECT -0.075 -0.075 0.075 0.075 ;
  LAYER met1 ;
    RECT -0.16 -0.13 0.16 0.13 ;
  LAYER met2 ;
    RECT -0.13 -0.16 0.13 0.16 ;
END mv12
"#;

const VIA_FIXTURE_DEF_HEAD: &str = r#"VERSION 5.8 ;
DIVIDERCHAR "/" ;
BUSBITCHARS "[]" ;
DESIGN d ;
UNITS DISTANCE MICRONS 1000 ;
DIEAREA ( 0 0 ) ( 4000 4000 ) ;
ROW ROW_0 unithd 0 0 N DO 8 BY 1 STEP 460 2720 ;
TRACKS X 0 DO 3 STEP 1000 LAYER met1 ;
TRACKS Y 0 DO 3 STEP 1000 LAYER met1 ;
TRACKS X 0 DO 2 STEP 1500 LAYER met2 ;
TRACKS Y 0 DO 2 STEP 1500 LAYER met2 ;
"#;

/// `+ VIARULE` generated record — exercises `def_vias` retention
/// end-to-end through `parse_def_bytes`.
const VIA_FIXTURE_VIAS: &str = r#"VIAS 1 ;
- gen + VIARULE r + CUTSIZE 100 100 + LAYERS met1 via12 met2 + CUTSPACING 0 0 + ENCLOSURE 10 10 10 10 ;
END VIAS
"#;

const VIA_FIXTURE_DEF_TAIL: &str = r#"COMPONENTS 1 ;
- u0 CELL + PLACED ( 0 0 ) N ;
END COMPONENTS
PINS 1 ;
- io + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 0 0 ) N ;
END PINS
NETS 1 ;
- n1 ( PIN io ) ( u0 A ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

/// Shared-crossing via edges on a synthetic grid: exactly one edge at
/// (0,0); off-crossing nodes touch none; dropping the met2 guide box
/// turns the count red; and a LEF with no via def makes (met1, met2)
/// a named `ViaGap`.
#[test]
fn test_via_edge_fixture() {
    let lef = |with_via: bool| {
        let text = if with_via {
            VIA_FIXTURE_LEF
        } else {
            &VIA_FIXTURE_LEF[..VIA_FIXTURE_LEF.find("VIA mv12").unwrap()]
        };
        let mut interner = StringInterner::new();
        let mut tech = TechDb::new();
        parse_lef_bytes(text.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
        tech.strings = interner.clone();
        tech.rebuild_maps();
        tech
    };
    let def_text = |with_vias: bool| {
        format!(
            "{}{}{}",
            VIA_FIXTURE_DEF_HEAD,
            if with_vias { VIA_FIXTURE_VIAS } else { "" },
            VIA_FIXTURE_DEF_TAIL
        )
    };

    let tech = lef(true);
    let db = parse_def_bytes(def_text(true).as_bytes(), &tech, None).expect("fixture DEF parses");
    assert_eq!(db.def_vias.len(), 1, "DEF VIAS record not retained");

    let tracks = layer_tracks(&db, &tech);
    let guide = |text: &str| {
        let parsed = parse_guides(text, &tech).expect("fixture guide parses");
        join_guides(&db, &tech, &parsed).expect("fixture join")
    };
    let node_xy = |g: &grus_eda_core::drt::graph::NetGraph, id: u32| {
        let n = g.nodes[id as usize];
        let lt = &tracks[n.layer.0 as usize];
        (lt.tracks_x[n.ix as usize], lt.tracks_y[n.iy as usize])
    };

    // Full guide: exactly one via edge, between the (0,0) nodes.
    let full = "n1\n(\n0 0 2000 2000 met1\n0 0 2000 2000 met2\n)\n";
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(full));
    assert_eq!(graphs.via_edges_per_pair, vec![1]);
    assert_eq!(graphs.total_via_edges, 1);
    let g = &graphs.nets[0];
    assert_eq!(g.nodes.len(), 9 + 4, "9 met1 + 4 met2 crossings");
    let e = g.via_edges[0];
    assert_eq!(node_xy(g, e.lower), (0, 0));
    assert_eq!(node_xy(g, e.upper), (0, 0));

    // Off-crossing nodes touch no via edge: (met1,1000,1000) is a met1
    // crossing off every met2 grid line; (met2,1500,1500) vice versa.
    for &id in &[4usize, 12usize] {
        assert_eq!(node_xy(g, id as u32), if id == 4 { (1000, 1000) } else { (1500, 1500) });
        assert!(
            g.via_edges
                .iter()
                .all(|e| e.lower != id as u32 && e.upper != id as u32),
            "off-crossing node {id} touches a via edge"
        );
    }

    // Coverage gate: dropping the met1 box leaves the transit-layer
    // grid (guide + `transit_extend`'s host-hull met2 fill) but no
    // lower node → 0 edges; restoring returns 1. (met2 coverage is
    // partially hull-derived for a net with member pins, so the
    // met2-drop arm no longer isolates the guide-coverage rule.)
    let no_met1 = "n1\n(\n0 0 2000 2000 met2\n)\n";
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(no_met1));
    assert_eq!(graphs.total_via_edges, 0, "met1 box dropped must go red");
    let graphs = build_route_graphs(&db, &tech, &tracks, &guide(full));
    assert_eq!(graphs.total_via_edges, 1, "restored guide must go green");

    // Table side on the fixture: `mv12` (LEF) + `gen` (DEF VIAS) both
    // match (met1, met2); dropping `mv12` leaves `gen` the lone
    // candidate; no defs at all makes the pair a named ViaGap.
    let table = via_table(&tech, &db).unwrap();
    assert_eq!(table.pairs[0].candidates.len(), 2);
    let names: Vec<&str> = table.pairs[0]
        .candidates
        .iter()
        .map(|&i| db.strings.resolve(table.candidates[i as usize].name))
        .collect();
    assert_eq!(names, ["mv12", "gen"]);

    let tech_novia = lef(false);
    let db_bare = parse_def_bytes(def_text(false).as_bytes(), &tech_novia, None)
        .expect("fixture DEF parses");
    let table = via_table(&tech_novia, &db_bare).unwrap();
    assert_eq!(
        table.gaps,
        vec![grus_eda_core::drt::via::ViaGap {
            lower: LayerId(0),
            upper: LayerId(1)
        }]
    );
    assert!(table.pairs[0].default.is_none());
}

// ---------------------------------------------------------------------------
// Maze router
// ---------------------------------------------------------------------------

use grus_eda_core::drt::maze::{
    ATTACH_BLOCK_PRICE, ATTACH_EXT_MAX_WINDOWS, ATTACH_EXT_SOFT_ITERS, AttachAbsent, AttachCensus,
    AttachPinOutcome, AttachRefusal, AttachSkips, ExtOutcome, FailKind, IterStat, MazeConfig,
    OccMode, PocketWall, RES_HIST_STEP, RipupMode, RouteDb, RouteProgress, SteerSurcharge,
    WallClass,
    WaveBlocker, WaveDeathKind, WavePinDiag, overlap_census, route_digest, route_nets,
    route_nets_with_progress,
};
use grus_eda_core::drt::probe::{
    AttachCrosstab, ProbeNet, ProbePin, ProbeReport, RootCause, attach_crosstab,
    offer_dominant_class, probe_unrouted,
};
use grus_eda_core::drt::graph::RouteGraphs;

/// `load` + `load_guide` + `build_route_graphs` + `via_table` — the
/// full router input bundle for one placed design.
fn load_routed_inputs(
    name: &str,
) -> (
    TechDb,
    DesignDb,
    Vec<LayerTracks>,
    GuideJoin,
    RouteGraphs,
    ViaTable,
) {
    let (tech, db, tracks, _) = load(name);
    let (_, join) = load_guide(&db, &tech, name);
    // The maze gets one spare layer above each net's topmost guided
    // layer — OBS-sealed pin pockets need it (OpenROAD's routed DEF
    // escapes on the next layer inside the same guide XY) — plus the
    // bounded pin-halo escape.
    let graphs = grus_eda_core::drt::graph::build_route_graphs_ext(
        &db,
        &tech,
        &tracks,
        &join,
        grus_eda_core::drt::graph::GraphOpts {
            spare_above: 1,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
        },
        0,
    );
    let vias = via_table(&tech, &db).expect("via_table");
    (tech, db, tracks, join, graphs, vias)
}

/// One `(fixture, config)` pair's shared route: the immutable input
/// bundle plus its `RouteDb`, resolved once per test process. Tests
/// that only read the route borrow `&'static RoutedLeg`; tests that
/// mutate emit geometry clone `leg.db` (the `&'static` borrow can
/// never yield `&mut`). `route_ms` is measured inside the
/// initializer — it is the single real execution's time, whatever
/// `Instant` would read in the resolving thread.
struct RoutedLeg {
    name: &'static str,
    tech: TechDb,
    db: DesignDb,
    tracks: Vec<LayerTracks>,
    join: GuideJoin,
    vias: ViaTable,
    cfg: MazeConfig,
    route: RouteDb,
    /// The same execution's per-pin attach census
    /// (`drt-attach-refusal-census`) — observational, folded in `bad`
    /// order; the probe legs join it against `u.failed` pins.
    attach: AttachCensus,
    route_ms: u128,
}

static GCD_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static GCD_OCC_OFF_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static PICORV32_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static GCD_S4_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static PICORV32_S4_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static AES_S4_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static JPEG_DEFAULT_I2_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();
static JPEG_S4_I2_LEG: std::sync::OnceLock<RoutedLeg> = std::sync::OnceLock::new();

/// Resolves `cell` once per process. The init deliberately skips
/// `build_route_graphs_ext`: `route_nets` rebuilds per-net graphs
/// internally (the `opts` argument only documents the build options)
/// and no shared consumer needs the `RouteGraphs` — the two that do
/// (`test_mem_census_sanity`, `test_net_graph_rebuild_identity`)
/// keep `load_routed_inputs` / explicit builds.
fn shared_leg_cfg(
    name: &'static str,
    cfg: MazeConfig,
    cell: &'static std::sync::OnceLock<RoutedLeg>,
) -> &'static RoutedLeg {
    cell.get_or_init(|| {
        let (tech, db, tracks, _) = load(name);
        let (_, join) = load_guide(&db, &tech, name);
        let vias = via_table(&tech, &db).expect("via_table");
        let t0 = std::time::Instant::now();
        let (_graphs, route, attach) =
            route_nets_with_progress(&db, &tech, &tracks, &join, LOADED_OPTS, &vias, &cfg, None);
        RoutedLeg {
            name,
            tech,
            db,
            tracks,
            join,
            vias,
            cfg,
            route,
            attach,
            route_ms: t0.elapsed().as_millis(),
        }
    })
}

fn shared_leg(
    name: &'static str,
    occ: OccMode,
    cell: &'static std::sync::OnceLock<RoutedLeg>,
) -> &'static RoutedLeg {
    shared_leg_cfg(
        name,
        MazeConfig {
            occ,
            ..MazeConfig::default()
        },
        cell,
    )
}

/// The shared legs are read across test threads — a `Cell`/`RefCell`
/// regression inside any field fails here naming the type.
const _: fn() = || {
    fn need<T: Sync + Send>() {}
    need::<RoutedLeg>();
};

fn gcd_leg() -> &'static RoutedLeg {
    shared_leg("gcd", OccMode::Enabled, &GCD_LEG)
}

fn gcd_occ_off_leg() -> &'static RoutedLeg {
    shared_leg("gcd", OccMode::Disabled, &GCD_OCC_OFF_LEG)
}

fn leg_for(name: &str) -> &'static RoutedLeg {
    match name {
        "gcd" => gcd_leg(),
        "picorv32" => shared_leg("picorv32", OccMode::Enabled, &PICORV32_LEG),
        _ => panic!("no shared leg for {name}"),
    }
}

/// The wave-steered shared legs (`drt-wave-steer-picorv32`,
/// bounded by `drt-wave-steer-bounded`): one `route_nets_with_progress`
/// execution per design serves the steered census, probe, and
/// crosstab — at picorv32 scale a second route is unaffordable, so
/// census/probe tests that need the same steered route MUST run in
/// one `cargo test` invocation (the `OnceLock` shares it; separate
/// invocations route twice). `drt-wave-steer-default` flipped
/// `MazeConfig::default().wave_steer` to `true` with the `RelativeMin`
/// surcharge — the steered config IS the default, so this delegates
/// to `leg_for` rather than routing the identical config a second
/// time. The `_steer` test names stay for `docs/results.md`
/// lineage.
fn steer_leg_for(name: &str) -> &'static RoutedLeg {
    leg_for(name)
}

/// The s4+displacer shared legs (`drt-unrouted-analysis-s4`):
/// `--res-hist-step 4 --ripup-mode displacer`, the quality-frontier
/// posture from `docs/results.md` 2026-12-04. `res_hist_step` is a
/// literal — the leg name says s4 and must not silently track
/// `RES_HIST_STEP` if the K2 pick is ever re-measured. Everything
/// else stays `MazeConfig::default()` — the shipped steered-default
/// values the probe consumes (`wave_steer`/`attach_block_price`/
/// `steer_surcharge`) are identical on both postures.
fn s4_leg_for(name: &str) -> &'static RoutedLeg {
    let (name, cell) = match name {
        "gcd" => ("gcd", &GCD_S4_LEG),
        "picorv32" => ("picorv32", &PICORV32_S4_LEG),
        "aes" => ("aes", &AES_S4_LEG),
        _ => panic!("no s4 leg for {name}"),
    };
    shared_leg_cfg(
        name,
        MazeConfig {
            res_hist_step: 4,
            ripup: RipupMode::Displacer,
            ..MazeConfig::default()
        },
        cell,
    )
}

/// The jpeg `--max-iters 2` legs (`drt-jpeg-residual-census`): the
/// `drt-s4-posture-eval-head` CLI pair reproduced in-process so the
/// probe census can run on the same `RouteDb`. `max_iters: 2` is a
/// literal bound to the CLI `--max-iters 2` cap — the leg names
/// carry `i2` for the same reason `s4_leg_for` carries a literal
/// `res_hist_step: 4`; they must not silently track a future
/// default change. Dedicated accessors rather than `leg_for` /
/// `s4_leg_for` arms: their cfg literals cannot express the i2 cap,
/// and a `"jpeg"` arm there would silently route uncapped.
fn jpeg_default_i2_leg() -> &'static RoutedLeg {
    shared_leg_cfg(
        "jpeg",
        MazeConfig {
            max_iters: 2,
            ..MazeConfig::default()
        },
        &JPEG_DEFAULT_I2_LEG,
    )
}

fn jpeg_s4_i2_leg() -> &'static RoutedLeg {
    shared_leg_cfg(
        "jpeg",
        MazeConfig {
            max_iters: 2,
            res_hist_step: 4,
            ripup: RipupMode::Displacer,
            ..MazeConfig::default()
        },
        &JPEG_S4_I2_LEG,
    )
}

/// One fresh `route_nets_with_progress` execution on a shared leg's
/// inputs — the independent second run every determinism check
/// compares against (`leg.route` vs `leg.route` proves nothing).
/// Returns the `AttachCensus` beside the `RouteDb` so the census
/// gets the same double-run pin.
fn route_fresh(leg: &'static RoutedLeg) -> (RouteDb, AttachCensus) {
    let (_graphs, route, attach) = route_nets_with_progress(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.cfg,
        None,
    );
    (route, attach)
}

/// The maze fixture: met1 `HORIZONTAL` + met2 `VERTICAL` on one 6×6
/// shared-crossing grid, `mv12` between them. `u0/A` is a met1 pin
/// rect on crossing (1000,1000), `u1/B` a met2 pin on (4000,3000),
/// `u2/C` a met1 rect holding no track at all (the `Unattachable`
/// class), and `blk`'s macro `OBS` covers the direct met1 line at
/// y=1000 between x 1500..2500. Each macro's `SIZE` tightly covers
/// its own pin/OBS rect so instance hulls stay inside the pin
/// neighborhoods — a die-spanning hull would mask every met1 node
/// and edge as subcell-internal geometry.
const MAZE_LEF: &str = r#"
UNITS
  DATABASE MICRONS 1000 ;
END UNITS
SITE unithd
  CLASS CORE ;
  SIZE 0.46 BY 2.72 ;
END unithd
LAYER met1
  TYPE ROUTING ;
  DIRECTION HORIZONTAL ;
  PITCH 0.34 ;
  WIDTH 0.14 ;
  SPACING 0.14 ;
END met1
LAYER via12
  TYPE CUT ;
  WIDTH 0.15 ;
END via12
LAYER met2
  TYPE ROUTING ;
  DIRECTION VERTICAL ;
  PITCH 0.46 ;
  WIDTH 0.14 ;
  SPACING 0.14 ;
END met2
MACRO CELL
  CLASS CORE ;
  SIZE 0.4 BY 0.4 ;
  PIN A
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.0 0.2 0.2 ;
    END
  END A
END CELL
MACRO CELLB
  CLASS CORE ;
  SIZE 0.4 BY 0.4 ;
  PIN B
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met2 ;
        RECT 0.0 0.0 0.2 0.2 ;
    END
  END B
END CELLB
MACRO CELLC
  CLASS CORE ;
  SIZE 0.4 BY 0.4 ;
  PIN C
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.0 0.2 0.2 ;
    END
  END C
END CELLC
MACRO BLK
  CLASS CORE ;
  SIZE 1.2 BY 0.4 ;
  OBS
    LAYER met1 ;
      RECT 0.0 0.0 1.0 0.2 ;
  END
END BLK
VIA mv12
  LAYER via12 ;
    RECT -0.075 -0.075 0.075 0.075 ;
  LAYER met1 ;
    RECT -0.16 -0.13 0.16 0.13 ;
  LAYER met2 ;
    RECT -0.13 -0.16 0.13 0.16 ;
END mv12
END LIBRARY
"#;

const MAZE_DEF_HEAD: &str = r#"VERSION 5.8 ;
DIVIDERCHAR "/" ;
BUSBITCHARS "[]" ;
DESIGN d ;
UNITS DISTANCE MICRONS 1000 ;
DIEAREA ( 0 0 ) ( 5000 5000 ) ;
ROW ROW_0 unithd 0 0 N DO 10 BY 1 STEP 460 2720 ;
TRACKS X 0 DO 6 STEP 1000 LAYER met1 ;
TRACKS Y 0 DO 6 STEP 1000 LAYER met1 ;
TRACKS X 0 DO 6 STEP 1000 LAYER met2 ;
TRACKS Y 0 DO 6 STEP 1000 LAYER met2 ;
"#;

const MAZE_DEF_TAIL: &str = r#"PINS 3 ;
- io1 + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 4000 1000 ) N ;
- io2 + NET n2 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 1000 3000 ) N ;
- io3 + NET n3 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 4000 4000 ) N ;
END PINS
NETS 3 ;
- n1 ( PIN io1 ) ( u0 A ) + USE SIGNAL ;
- n2 ( PIN io2 ) ( u1 B ) + USE SIGNAL ;
- n3 ( PIN io3 ) ( u2 C ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

/// The `geom_obs_sealed` arm's injected fixture (`probe.md` §4, arm
/// C): `CELLD` is `CELLC` grown to 0.4×0.6 so the pin rect keeps one
/// covered met1 line (y=1000 at the (1400,800) placement) while
/// macro OBS walls off the hull interior above and below it — the
/// pin's strict set is empty (escaped), every `project_attach`
/// candidate's stub and every access-via plate hits a fixed `Obs`
/// mark inside the host hull (host-open confinement admits the
/// candidates to the wall; `Obs` then blocks them). `CELLE` is the
/// identical outline without the OBS — the baseline arm.
const SEAL_LEF: &str = r#"MACRO CELLD
  CLASS CORE ;
  SIZE 0.4 BY 0.6 ;
  PIN C
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.2 0.4 0.4 ;
    END
  END C
  OBS
    LAYER met1 ;
      RECT 0.0 0.0 0.4 0.2 ;
      RECT 0.0 0.4 0.4 0.6 ;
  END
END CELLD
MACRO CELLE
  CLASS CORE ;
  SIZE 0.4 BY 0.6 ;
  PIN C
    DIRECTION INPUT ;
    USE SIGNAL ;
    PORT
      LAYER met1 ;
        RECT 0.0 0.2 0.4 0.4 ;
    END
  END C
END CELLE
"#;

/// `maze_tech` plus the arm-C seal macros.
fn maze_tech_seal() -> TechDb {
    let mut interner = StringInterner::new();
    let mut tech = TechDb::new();
    parse_lef_bytes(MAZE_LEF.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
    parse_lef_bytes(SEAL_LEF.as_bytes(), &mut tech, &mut interner).expect("seal LEF parses");
    tech.strings = interner.clone();
    tech.rebuild_maps();
    tech
}

/// The pin-collision fixture's tail: io2's met1 port rect sits
/// mid-row between io1 and u0/A, so n1's direct y=1000 path crosses
/// a foreign `Pin` mark band. io2 is placed at x=2000 — its mark
/// interval [1900,2100] then sits on u0/A's very first attach arc
/// (1000,1000)→(2000,1000), which is what lets the hard-mode
/// postmortem attribute `(met1, Pin)` in the named failure (an
/// x=2500 port leaves every attach-node arc free and `blockers`
/// comes out empty).
const MAZE_PIN_TAIL: &str = r#"PINS 2 ;
- io1 + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 4000 1000 ) N ;
- io2 + NET n2 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 2000 1000 ) N ;
END PINS
NETS 2 ;
- n1 ( PIN io1 ) ( u0 A ) + USE SIGNAL ;
- n2 ( PIN io2 ) ( u1 B ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

fn maze_tech() -> TechDb {
    let mut interner = StringInterner::new();
    let mut tech = TechDb::new();
    parse_lef_bytes(MAZE_LEF.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
    tech.strings = interner.clone();
    tech.rebuild_maps();
    tech
}

fn maze_db(tech: &TechDb, with_blk: bool) -> DesignDb {
    // The placements put each macro-local rect at the absolute
    // geometry the case asserts (pin crossings, the OBS band) while
    // the tight outlines keep every instance hull inside its own pin
    // neighborhood — the hull mask (`HullMask`) treats a hull
    // covering the routing area as subcell-internal geometry.
    let comps = if with_blk {
        "COMPONENTS 4 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\n- u2 CELLC + PLACED ( 1400 1400 ) N ;\n- blk BLK + PLACED ( 1500 900 ) N ;\nEND COMPONENTS\n"
    } else {
        "COMPONENTS 3 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\n- u2 CELLC + PLACED ( 1400 1400 ) N ;\nEND COMPONENTS\n"
    };
    maze_db_custom(tech, comps, MAZE_DEF_TAIL)
}

fn maze_db_custom(tech: &TechDb, comps: &str, tail: &str) -> DesignDb {
    let text = format!("{MAZE_DEF_HEAD}{comps}{tail}");
    parse_def_bytes(text.as_bytes(), tech, None).expect("fixture DEF parses")
}

fn maze_guide(db: &DesignDb, tech: &TechDb, text: &str) -> GuideJoin {
    let parsed = parse_guides(text, tech).expect("fixture guide parses");
    join_guides(db, tech, &parsed).expect("fixture join")
}

/// The four acceptance cases on the hand-built design: straight met1
/// route, forced met1→met2 via, detour around a macro `OBS` interval
/// (control vs blocked), and named unroutable pins — `NoPath` from a
/// disconnected region and `Unattachable` from a track-less rect —
/// all returning inside the iteration cap.
#[test]
fn test_maze_cases() {
    let tech = maze_tech();
    // Mechanism fixture — expectations were measured unsteered;
    // steer moves the attach/wave death boundary.
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };

    // Case 1 — straight route on one track.
    let db = maze_db(&tech, false);
    let tracks = layer_tracks(&db, &tech);
    let join = maze_guide(&db, &tech, "n1\n(\n0 0 5000 2000 met1\n)\n");
    let vias = via_table(&tech, &db).unwrap();
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    assert_eq!(r.nets.len(), 1);
    let n1 = &r.nets[0];
    assert_eq!(
        n1.wires,
        vec![grus_eda_core::drt::maze::WireSeg {
            layer: LayerId(0),
            x1: 1000,
            y1: 1000,
            x2: 4000,
            y2: 1000
        }],
        "straight route must be a single merged met1 segment"
    );
    assert!(n1.vias.is_empty());
    assert_eq!(n1.connected.len(), 2);
    assert!(r.collisions.is_empty());
    let control_wires = n1.wires.len();

    // Case 2 — forced via transition: met1 io pin to a met2-only pin.
    let join = maze_guide(
        &db,
        &tech,
        "n2\n(\n0 0 5000 5000 met1\n0 0 5000 5000 met2\n)\n",
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    let n2 = &r.nets[0];
    assert_eq!(n2.connected.len(), 2);
    assert_eq!(
        n2.vias,
        vec![grus_eda_core::drt::maze::ViaPlace {
            lower: LayerId(0),
            x: 4000,
            y: 3000
        }],
        "single cheapest via at the met2 pin's shared crossing"
    );

    // Case 3 — detour around the blocked interval: same n1 geometry
    // as case 1 but the `blk` macro's OBS rect sits on the direct
    // met1 line.
    let db_blk = maze_db(&tech, true);
    let tracks_blk = layer_tracks(&db_blk, &tech);
    let join = maze_guide(&db_blk, &tech, "n1\n(\n0 0 5000 2000 met1\n)\n");
    let vias_blk = via_table(&tech, &db_blk).unwrap();
    let r = route_nets(
        &db_blk,
        &tech,
        &tracks_blk,
        &join,
        GRAPHS_OPTS,
        &vias_blk,
        &cfg,
    );
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    let n1 = &r.nets[0];
    assert_eq!(n1.connected.len(), 2);
    assert!(
        n1.wires.len() > control_wires,
        "the OBS detour must jog ({control_wires} control vs {} routed)",
        n1.wires.len()
    );
    // The emitted intervals — not trust — prove the detour: no met1
    // wire may enter the OBS rect inflated by w/2 + s = 210.
    let inflated = grus_eda_core::tech_db::RectDbu::new(1500 - 210, 900 - 210, 2500 + 210, 1100 + 210);
    for w in &n1.wires {
        let hit = w.x1 < inflated.xh && w.x2 > inflated.xl && w.y1 < inflated.yh && w.y2 > inflated.yl;
        assert!(!hit, "wire {w:?} enters the OBS spacing band");
    }

    // Case 4 — provably unroutable, both classes: n1's guide splits
    // into two components (io reachable, u0/A `NoPath`), and u2/C's
    // rect covers no track at all (`Unattachable`). Bounded by
    // `max_iters` — the harness completing is the no-hang evidence.
    let join = maze_guide(
        &db,
        &tech,
        "n1\n(\n0 0 2000 2000 met1\n3500 500 4500 1500 met1\n)\nn3\n(\n0 0 5000 5000 met1\n)\n",
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.nets.is_empty(), "{:?}", r.nets);
    assert_eq!(r.unrouted.len(), 2, "{:?}", r.unrouted);
    let labels = |u: &grus_eda_core::drt::maze::UnroutedNet| -> Vec<(String, FailKind)> {
        u.failed
            .iter()
            .map(|&(p, k)| (pin_label(&db, p), k))
            .collect()
    };
    assert_eq!(net_name(&db, r.unrouted[0].net), "n1");
    assert_eq!(
        labels(&r.unrouted[0]),
        vec![("u0/A".to_string(), FailKind::NoPath)]
    );
    assert_eq!(net_name(&db, r.unrouted[1].net), "n3");
    assert_eq!(
        labels(&r.unrouted[1]),
        vec![("u2/C".to_string(), FailKind::Unattachable)]
    );
}

/// The progress hook sees one `RouteProgress` per attempted net in
/// `bad` order, `done` walks `1..=queued` per iteration, and an
/// iteration's last event carries the `IterStat` failure count.
/// Hooked and unhooked runs return identical `RouteDb`s — the sink
/// cannot perturb routing (it holds a `Copy` snapshot, no state
/// references).
#[test]
fn test_route_nets_progress_hook() {
    let tech = maze_tech();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let db = maze_db(&tech, false);
    let tracks = layer_tracks(&db, &tech);
    // n1 routes straight, n2 routes through a via, n3's u2/C pin is
    // `Unattachable` — iteration 1 attempts 3 nets, iterations 2..
    // retry n3 alone until the hard cap.
    let join = maze_guide(
        &db,
        &tech,
        "n1\n(\n0 0 5000 2000 met1\n)\n\
         n2\n(\n0 0 5000 5000 met1\n0 0 5000 5000 met2\n)\n\
         n3\n(\n0 0 5000 5000 met1\n)\n",
    );
    let vias = via_table(&tech, &db).unwrap();

    let mut events = Vec::new();
    let (_census, hooked, _attach) = route_nets_with_progress(
        &db,
        &tech,
        &tracks,
        &join,
        GRAPHS_OPTS,
        &vias,
        &cfg,
        Some(&mut |p: RouteProgress| events.push(p)),
    );

    // One event per attempt, across all iterations.
    let total: u32 = hooked.iter_stats.iter().map(|s| s.attempted).sum();
    assert_eq!(events.len() as u32, total);
    assert!(
        hooked.iterations > 1,
        "fixture must exercise rip-up iterations"
    );

    let mut cursor = 0usize;
    for (it, stat) in hooked.iter_stats.iter().enumerate() {
        let group = &events[cursor..cursor + stat.attempted as usize];
        for (k, ev) in group.iter().enumerate() {
            assert_eq!(ev.iteration, it as u32 + 1);
            assert_eq!(ev.done, k as u32 + 1);
            assert_eq!(ev.queued, stat.attempted);
        }
        let last = group.last().unwrap();
        assert_eq!(last.done, last.queued);
        assert_eq!(last.unrouted, stat.attempted - stat.routed);
        cursor += stat.attempted as usize;
    }

    let plain = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert_eq!(hooked, plain);
}

/// `MAZE_LEF` plus a foreign-hull wall: `w0`'s `SIZE 1.1×5.0` hull
/// sits at x∈[1400,2500] across the whole grid height, so every
/// met1 segment from the guide region to u0's neighborhood crosses
/// a foreign hull and dies at `seg_allowed` (the `relaxed_vias`
/// confinement check) — u0's met2 transit island stays unreachable
/// and the pin is `NoPath` before the escape. met2 is unmasked, so
/// the escape halo bridges the wall there and the merged graph
/// routes.
const ESC_LEF_WALL: &str = "MACRO WALL\n  CLASS CORE ;\n  SIZE 1.1 BY 5.0 ;\nEND WALL\n";

const ESC_DEF_TAIL: &str = r#"PINS 1 ;
- io1 + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 4000 1000 ) N ;
END PINS
NETS 1 ;
- n1 ( PIN io1 ) ( u0 A ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

/// Arm F's occupancy band: io4's met2 port rect lands at absolute
/// `x∈[1900,2100] × y∈[-2100,5100]`, rasterizing `Pin(n2)` on the
/// met2 `x = 2000` line over every y-track — every met2 edge on the
/// `ix = 2` escape column or crossing the band hits the mark, while
/// `ix = 1`/`ix = 3` stay clear (edge-to-track ≥ 800 > w/2 + s ≈ 210).
/// A foreign `Pin` is the one light-weight mark that contrasts:
/// `hit_verdict` hard-blocks `Obs` and foreign `ObsPin` before the
/// `OccMode::Disabled` check, so OBS rects and instance-pin marks
/// block in both modes.
const ESC_DEF_TAIL_OCC: &str = r#"PINS 2 ;
- io1 + NET n1 + DIRECTION INPUT + USE SIGNAL + LAYER met1 ( -100 -100 ) ( 100 100 ) + PLACED ( 4000 1000 ) N ;
- io4 + NET n2 + DIRECTION INPUT + USE SIGNAL + LAYER met2 ( -100 -3600 ) ( 100 3600 ) + PLACED ( 2000 1500 ) N ;
END PINS
NETS 2 ;
- n1 ( PIN io1 ) ( u0 A ) + USE SIGNAL ;
- n2 ( PIN io4 ) + USE SIGNAL ;
END NETS
END DESIGN
"#;

/// The bounded pin-halo escape (`docs/e6-drt.md` §5): u0/A's met1
/// rect sits at crossing (1000,1000) but the guide covers only the
/// io side, and the `w0` wall walls off every met1 stub the
/// route-time fallbacks could project — `NoPath` before the escape,
/// routed once the halo merges. `region_escape` names u0/A either
/// way (the flag is the pre-halo statement); `escapes` records what
/// the mechanism did. Arms: off / merged halo / `CorridorBound`
/// under a zero bound / `CorridorMasked` when the corridor dies at
/// the wall. The corridor-landing arm runs on the open fixture,
/// where a clean L-path records `halo(span=3)`. The last arm is the
/// occupancy contrast: a foreign io-port `Pin` band covering only
/// escaped pairs fails `Enabled` and routes `Disabled` — escaped
/// metal is occupancy-checked like any other.
#[test]
fn test_maze_guide_escape() {
    let mut interner = StringInterner::new();
    let mut tech = TechDb::new();
    let lef = MAZE_LEF.replace("END LIBRARY", &format!("{ESC_LEF_WALL}END LIBRARY"));
    parse_lef_bytes(lef.as_bytes(), &mut tech, &mut interner).expect("fixture LEF parses");
    tech.strings = interner.clone();
    tech.rebuild_maps();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let comps = "COMPONENTS 2 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- w0 WALL + PLACED ( 1400 0 ) N ;\nEND COMPONENTS\n";
    let db = maze_db_custom(&tech, comps, ESC_DEF_TAIL);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    let build = |join: &GuideJoin, escape| {
        grus_eda_core::drt::graph::build_route_graphs_ext(
            &db,
            &tech,
            &tracks,
            join,
            grus_eda_core::drt::graph::GraphOpts {
                spare_above: 0,
                escape,
            },
            0,
        )
    };
    let u0a = |graphs: &RouteGraphs| -> PinId {
        graphs.nets[0]
            .pin_nodes
            .iter()
            .find(|&&(p, _)| pin_label(&db, p) == "u0/A")
            .map(|&(p, _)| p)
            .unwrap()
    };
    let pin_ids = |graphs: &RouteGraphs, pin: PinId| -> usize {
        graphs.nets[0]
            .pin_nodes
            .iter()
            .find(|&&(p, _)| p == pin)
            .map(|(_, ids)| ids.len())
            .unwrap()
    };
    let failed = |r: &grus_eda_core::drt::maze::RouteDb, pin: PinId| -> Vec<FailKind> {
        r.unrouted
            .iter()
            .flat_map(|u| u.failed.iter())
            .filter(|&&(p, _)| p == pin)
            .map(|&(_, k)| k)
            .collect()
    };

    // Arm A — mechanism off: bit-identical to the pre-escape build.
    // The strict-escape pin holds no nodes; the wall kills every
    // fallback stub, so the net fails `NoPath` (the pin still
    // attaches to its met2 transit island).
    let join = maze_guide(&db, &tech, "n1\n(\n3000 0 5000 2000 met1\n)\n");
    let graphs = build(&join, None);
    let pin = u0a(&graphs);
    assert!(graphs.escapes.is_empty());
    assert_eq!(graphs.region_escape.len(), 1);
    assert_eq!(graphs.region_escape[0].pin, pin);
    assert_eq!(pin_ids(&graphs, pin), 0, "escape pin must hold no nodes");
    let r = route_nets(
        &db,
        &tech,
        &tracks,
        &join,
        GraphOpts {
            spare_above: 0,
            escape: None,
        },
        &vias,
        &cfg,
    );
    assert_eq!(failed(&r, pin), vec![FailKind::NoPath], "{:?}", r.unrouted);

    // Arm B — mechanism on: the halo merges (met1 pairs adjacent to
    // the guide region, met2 pairs adjacent to the transit island),
    // u0/A attaches at its own crossing, and the met2 halo bridges
    // the wall — the net routes. `region_escape` still names u0/A.
    let graphs = build(&join, Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT));
    assert_eq!(graphs.region_escape.len(), 1, "{:?}", graphs.region_escape);
    assert_eq!(graphs.escapes.len(), 1);
    let rec = graphs.escapes[0];
    assert_eq!(rec.pin, pin);
    assert_eq!(rec.kind, EscapeKind::Halo, "{:?}", rec);
    assert_eq!(rec.corridor_span, 0, "{:?}", rec);
    assert_eq!(rec.token(), "halo");
    assert!(rec.pairs_added > 0);
    assert!(pin_ids(&graphs, pin) > 0, "halo pairs inside the pin rect");
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    assert_eq!(r.nets.len(), 1);
    assert_eq!(r.nets[0].connected.len(), 2);

    // Arm C — refusal is honest: under a zero corridor bound the
    // same escape set records `CorridorBound`, no pairs are added,
    // and the pin stays unreachable.
    let join = maze_guide(&db, &tech, "n1\n(\n4000 0 5000 2000 met1\n)\n");
    let graphs = build(
        &join,
        Some(grus_eda_core::drt::graph::EscapeCfg {
            halo_lines: 0,
            corridor_lines: 0,
        }),
    );
    assert_eq!(graphs.escapes.len(), 1);
    let rec = graphs.escapes[0];
    assert_eq!(rec.kind, EscapeKind::CorridorBound, "{:?}", rec);
    assert_eq!(rec.pairs_added, 0);
    assert_eq!(rec.corridor_span, 3);
    assert_eq!(rec.token(), "corridor_bound(span=3)");
    assert_eq!(pin_ids(&graphs, pin), 0);
    let r = route_nets(
        &db,
        &tech,
        &tracks,
        &join,
        GraphOpts {
            spare_above: 0,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg {
                halo_lines: 0,
                corridor_lines: 0,
            }),
        },
        &vias,
        &cfg,
    );
    assert_eq!(failed(&r, pin), vec![FailKind::NoPath], "{:?}", r.unrouted);

    // Arm D — the corridor dies at the mask: halo_lines=0 puts the
    // pin's own crossing in the halo, the bound admits the 3-step
    // corridor, but the L-path crosses the wall — `CorridorMasked`
    // keeps the legal halo pair (u0/A attaches to it) while the
    // net still fails `NoPath`.
    let graphs = build(
        &join,
        Some(grus_eda_core::drt::graph::EscapeCfg {
            halo_lines: 0,
            corridor_lines: 8,
        }),
    );
    assert_eq!(graphs.escapes.len(), 1);
    let rec = graphs.escapes[0];
    assert_eq!(rec.kind, EscapeKind::CorridorMasked, "{:?}", rec);
    assert_eq!(rec.corridor_span, 3, "{:?}", rec);
    assert_eq!(rec.token(), "corridor_masked");
    assert_eq!(rec.pairs_added, 1, "{:?}", rec);
    assert!(pin_ids(&graphs, pin) > 0);
    let r = route_nets(
        &db,
        &tech,
        &tracks,
        &join,
        GraphOpts {
            spare_above: 0,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg {
                halo_lines: 0,
                corridor_lines: 8,
            }),
        },
        &vias,
        &cfg,
    );
    assert_eq!(failed(&r, pin), vec![FailKind::NoPath], "{:?}", r.unrouted);

    // Corridor landing, open fixture: no wall, halo_lines=0 —
    // met1's halo is just the pin crossing, the guide starts three
    // index steps away, and the L-corridor lands on every pair. The
    // record names `halo(span=3)`; here the route-time fallbacks
    // would have rescued the pin anyway (no wall), so the arm pins
    // corridor geometry and the token, not necessity.
    let db_open = maze_db(&tech, false);
    let tracks_open = layer_tracks(&db_open, &tech);
    let vias_open = via_table(&tech, &db_open).unwrap();
    let join = maze_guide(&db_open, &tech, "n1\n(\n4000 0 5000 2000 met1\n)\n");
    let graphs = grus_eda_core::drt::graph::build_route_graphs_ext(
        &db_open,
        &tech,
        &tracks_open,
        &join,
        grus_eda_core::drt::graph::GraphOpts {
            spare_above: 0,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg {
                halo_lines: 0,
                corridor_lines: 8,
            }),
        },
        0,
    );
    assert_eq!(graphs.escapes.len(), 1);
    let rec = graphs.escapes[0];
    assert_eq!(rec.kind, EscapeKind::Halo, "{:?}", rec);
    assert_eq!(rec.corridor_span, 3, "{:?}", rec);
    assert_eq!(rec.token(), "halo(span=3)");
    // The union-count pin: met1 halo {(1,1)} + corridor path
    // {(2,1),(3,1)} = 3 distinct pairs; met2's halo {(1,1)} is
    // already `region` (the transit island) and adds nothing — the
    // retired `halo_total + extra.len()` arithmetic reported 4.
    assert_eq!(rec.pairs_added, 3, "{:?}", rec);
    let r = route_nets(
        &db_open,
        &tech,
        &tracks_open,
        &join,
        GraphOpts {
            spare_above: 0,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg {
                halo_lines: 0,
                corridor_lines: 8,
            }),
        },
        &vias_open,
        &cfg,
    );
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);

    // Arm F — the occupancy contrast (`docs/e6-drt.md` §5): every
    // met2 pair io4's `Pin` band can hit is an escaped pair
    // (non-escape met2 `region` is exactly the (1,1) transit
    // island; the guide covers no met2 at all), so the block is
    // attributable to escape metal by construction, not by
    // argument. `Enabled` fails `NoPath` — soft-priced crossings
    // escalate until the hard iteration blocks them — while
    // `Disabled` routes the identical graph. The `escapes` record
    // is `Halo` either way: the graph build is occupancy-
    // independent, the check is route-time.
    let db_occ = maze_db_custom(&tech, comps, ESC_DEF_TAIL_OCC);
    let tracks_occ = layer_tracks(&db_occ, &tech);
    let vias_occ = via_table(&tech, &db_occ).unwrap();
    let join_occ = maze_guide(&db_occ, &tech, "n1\n(\n3000 0 5000 2000 met1\n)\n");
    let graphs_occ = grus_eda_core::drt::graph::build_route_graphs_ext(
        &db_occ,
        &tech,
        &tracks_occ,
        &join_occ,
        grus_eda_core::drt::graph::GraphOpts {
            spare_above: 0,
            escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
        },
        0,
    );
    assert_eq!(graphs_occ.escapes.len(), 1);
    assert_eq!(
        graphs_occ.escapes[0].kind,
        EscapeKind::Halo,
        "{:?}",
        graphs_occ.escapes
    );
    let pin_occ = graphs_occ.nets[0]
        .pin_nodes
        .iter()
        .find(|&&(p, _)| pin_label(&db_occ, p) == "u0/A")
        .map(|&(p, _)| p)
        .unwrap();
    let r = route_nets(
        &db_occ,
        &tech,
        &tracks_occ,
        &join_occ,
        GRAPHS_OPTS,
        &vias_occ,
        &cfg,
    );
    assert_eq!(
        failed(&r, pin_occ),
        vec![FailKind::NoPath],
        "{:?}",
        r.unrouted
    );
    let r = route_nets(
        &db_occ,
        &tech,
        &tracks_occ,
        &join_occ,
        GRAPHS_OPTS,
        &vias_occ,
        &MazeConfig {
            occ: OccMode::Disabled,
            ..cfg
        },
    );
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    assert_eq!(r.nets.len(), 1);
    assert_eq!(r.nets[0].connected.len(), 2);
}

/// The foreign-pin collision contract (`docs/e6-drt.md` §7): a wire
/// crossing a foreign io-port `Pin` mark band is soft-priced and
/// *recorded* in soft iterations (rip-up re-queues the wire side
/// only) and hard-blocked on the last iteration — never committed
/// silently. io2's met1 port sits mid-row between io1 and u0/A.
/// Arm A's open guide must detour; arm B's met1-row-only guide has
/// no legal path and must fail named with `(met1, Pin)` blockers.
/// Proven red on the unfixed verdict: arm B committed the overlap
/// (`pin_collisions = 1`) and routed instead of failing.
#[test]
fn test_maze_pin_collision() {
    let tech = maze_tech();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let comps = "COMPONENTS 2 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\nEND COMPONENTS\n";
    let db = maze_db_custom(&tech, comps, MAZE_PIN_TAIL);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    // io2's met1 port rect [1900,2100]×[900,1100] inflated by
    // w/2 + s = 210 — the foreign band no committed n1 wire may enter.
    let band = grus_eda_core::tech_db::RectDbu::new(1690, 690, 2310, 1310);
    let n2_guide = "n2\n(\n0 0 5000 5000 met1\n0 0 5000 5000 met2\n)\n";

    // Arm A — open guide: the router must find a clean detour (an
    // off-axis jog to y=0/2000 or a met2 leg), never the silent
    // overlap.
    let join = maze_guide(
        &db,
        &tech,
        &format!("n1\n(\n0 0 5000 2000 met1\n0 0 5000 5000 met2\n)\n{n2_guide}"),
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);
    assert_eq!(r.nets.len(), 2);
    let n1 = r
        .nets
        .iter()
        .find(|n| net_name(&db, n.net) == "n1")
        .unwrap();
    assert_eq!(n1.connected.len(), 2);
    assert!(
        r.pin_collisions.is_empty(),
        "committed pin overlap must not survive: {:?}",
        r.pin_collisions
    );
    for w in &n1.wires {
        let hit = w.x1 < band.xh && w.x2 > band.xl && w.y1 < band.yh && w.y2 > band.yl;
        assert!(!hit, "wire {w:?} enters the foreign port spacing band");
    }

    // Arm B — the only wave path crosses the port band: soft
    // iterations commit and record the overlap (re-queuing n1); the
    // hard iteration blocks it and the net must fail named — a
    // `NoPath` unrouted entry attributing `(met1, Pin)`, never a
    // silent overlap and never a hang (the cap bounds the loop).
    let join = maze_guide(
        &db,
        &tech,
        &format!("n1\n(\n0 800 5000 1200 met1\n)\n{n2_guide}"),
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert_eq!(r.unrouted.len(), 1, "{:?}", r.unrouted);
    let u = &r.unrouted[0];
    assert_eq!(net_name(&db, u.net), "n1");
    assert!(
        u.failed.iter().all(|&(_, k)| k == FailKind::NoPath),
        "{:?}",
        u.failed
    );
    // io2's port band is the `Pin` mark — its owner is n2 (`MAZE_PIN_TAIL`).
    let n2 = (0..db.net_names.len() as u32)
        .map(NetId)
        .find(|&n| net_name(&db, n) == "n2")
        .expect("fixture net n2");
    assert!(
        u.blockers.contains(&WaveBlocker {
            layer: 0,
            kind: 3,
            owner: Some(n2),
        }),
        "expected (met1, Pin) blocker attribution owned by n2, got {:?}",
        u.blockers
    );
    assert!(
        r.iter_stats[..r.iter_stats.len() - 1]
            .iter()
            .any(|s| s.prov_collisions > 0),
        "the wire×pin record must fire before the hard iteration: {:?}",
        r.iter_stats
    );
    assert!(
        r.pin_collisions.is_empty(),
        "the overlap must not survive to emit: {:?}",
        r.pin_collisions
    );
    assert!(
        r.nets.iter().any(|n| net_name(&db, n.net) == "n2"),
        "n2 must still route"
    );
}

/// Recorded gcd route digest (`docs/results.md` `drt-rayon` entry):
/// a `route_digest` drift means the routed geometry, the
/// connectivity record, or the iteration stats changed — the pin for
/// any router/occupancy data-structure rewrite. Re-pinned from
/// `0x8a4768ab15bd4bd5` at drt-rayon: soft-iteration searches now
/// see the iteration-start snapshot rather than serial-interleave
/// occupancy, so committed routes legitimately differ — identical
/// across thread counts by the ordered-commit contract
/// (`test_rayon_route_determinism`). Re-pinned again at
/// drt-attach-probes: attach/closure paints now emit
/// `EdgeProbe`s, so `prov_collisions` counts attach-stub/via/fill
/// hits and the rip-up queue moves — routed geometry legitimately
/// differs (`_141_`/`a_lt_b$in1[13]` route, `a_lt_b$in0[4]`/
/// `req_msg[15]` drop out; the 80-net/93-pin unrouted census is
/// unchanged). drt-res-hist ships disabled by default
/// (`RES_HIST_STEP_DEFAULT = 0`), so the step-0 route is
/// bit-identical to this baseline; the opt-in `RES_HIST_STEP`
/// divergence is pinned by `test_res_hist_step_divergence`.
/// drt-wave-steer-default: `wave_steer` ships `true` with
/// `RelativeMin`; the pinned route is the steered one — the OFF
/// value moved to `GCD_ROUTE_DIGEST_OFF`.
const GCD_ROUTE_DIGEST: u64 = 0x9e55ce1b47630d34;

/// The explicit `wave_steer: false` reproduction of the pre-flip
/// route — `--no-wave-steer`'s byte-identical contract
/// (`drt-wave-steer-default`). Pinned by the inertness tests and
/// the divergence test's OFF arm.
const GCD_ROUTE_DIGEST_OFF: u64 = 0xb5e6912dae8f0634;

/// The `OccMode::Disabled` leg's digest, captured on the pre-change
/// tree (`drt-res-hist` tests.md §2): with occupancy off there are no
/// foreign hits, the demand set stays empty, and `ResHist` is a no-op
/// — so the Disabled route must remain byte-identical to the
/// pre-mechanism build. A drift here means the write side leaked
/// demand under `Disabled` or the read side priced a store it should
/// never populate.
const GCD_OCC_OFF_DIGEST: u64 = 0xb774792adf87d13e;

/// The s4+displacer legs' route digests and emitted-DEF xxh3 pins
/// (`drt-unrouted-analysis-s4`): `MazeConfig { res_hist_step: 4,
/// ripup: RipupMode::Displacer }` — the `--res-hist-step 4
/// --ripup-mode displacer` quality-frontier posture. The DEF xxh3
/// guards byte-identity against the CLI s4 legs' `--out-def`
/// (DEF sha256 `2d5b0088…` gcd / `9306eea7…` picorv32 verified
/// once by `shasum`, recorded in `docs/results.md`).
const GCD_S4_ROUTE_DIGEST: u64 = 0x85ac2f39ccdef8b8;
const GCD_S4_DEF_XXH3: u64 = 0xd8e88abc9f07d2a6;
const PICORV32_S4_ROUTE_DIGEST: u64 = 0x3d563ebdfa3a9637;
const PICORV32_S4_DEF_XXH3: u64 = 0x36a34e976aafe4e7;

/// The connectivity census: every guided signal net either routes all
/// member pins or lands in the unrouted report with every failed pin
/// named (`FailKind`). Prints the counts `docs/results.md` records —
/// guided, routed, pins connected, projection-attachment count,
/// unrouted by name, collisions, iterations, wall-clock ms.
#[test]
fn test_maze_census() {
    maze_census("gcd");
}

/// Ignored (runtime): the picorv32 route is real work for a sequential
/// single-threaded router — a release run measures ~135 min wall
/// (recorded in docs/results.md), well over the test-suite budget. The
/// census runs identically under `--ignored`; the measured counts are
/// pinned there. Run: `cargo test --release -p grus-eda-core --test drt
/// test_maze_census_picorv32 -- --ignored --nocapture`.
#[test]
#[ignore]
fn test_maze_census_picorv32() {
    maze_census("picorv32");
}

fn maze_census(name: &str) {
    {
        let leg = leg_for(name);
        let (db, join, r, ms) = (&leg.db, &leg.join, &leg.route, leg.route_ms);

        let pins_connected: usize = r.nets.iter().map(|n| n.connected.len()).sum();
        let projected: usize = r.nets.iter().map(|n| n.projected.len()).sum();
        println!("== {name} maze census ==");
        println!(
            "{name}: guided={} routed={} pins_connected={pins_connected} projected={projected} unrouted={} collisions={} iterations={} ms={ms} digest={:#x}",
            join.nets.len(),
            r.nets.len(),
            r.unrouted.len(),
            r.collisions.len(),
            r.iterations,
            route_digest(r),
        );
        println!(
            "{name}: iter_progress={} iter_prov={}",
            r.iter_stats
                .iter()
                .map(|s| s.attempted.to_string())
                .collect::<Vec<_>>()
                .join(","),
            r.iter_stats
                .iter()
                .map(|s| s.prov_collisions.to_string())
                .collect::<Vec<_>>()
                .join(","),
        );
        println!(
            "{name}: iter_progress_monotonic={}",
            r.iter_stats
                .windows(2)
                .all(|w| w[0].attempted >= w[1].attempted)
        );
        for u in &r.unrouted {
            let kinds: Vec<String> = u
                .failed
                .iter()
                .map(|&(p, k)| format!("{}:{k:?}", pin_label(db, p)))
                .collect();
            println!("  unrouted {} pins={kinds:?}", net_name(db, u.net));
        }

        // Occupancy data-structure pin: the route output must be
        // byte-identical across the `BTreeMap` → `Vec<Line>` swap.
        if leg.name == "gcd" {
            assert_eq!(
                route_digest(r),
                GCD_ROUTE_DIGEST,
                "gcd route digest drifted"
            );
        }

        // Total accounting — no silent drops.
        assert_eq!(
            r.nets.len() + r.unrouted.len(),
            join.nets.len(),
            "{name}: nets + unrouted != guided"
        );
        // Every failure is a named pin with a kind.
        for u in &r.unrouted {
            assert!(!u.failed.is_empty(), "{name}: unnamed failure");
        }
        // Nonzero evidence.
        assert!(!r.nets.is_empty(), "{name}: nothing routed");
        assert!(
            r.nets.iter().all(|n| !n.wires.is_empty()),
            "{name}: routed net with no wires"
        );

        // Convergence record (`IterStat` semantics, `docs/e6-drt.md`
        // §7): one entry per iteration; entry 0 attempts every guided
        // net; `bad[i+1] = failed ∪ both parties of every provisional
        // collision`, and a collision's foreign party may be a kept
        // net outside `bad[i]`, so `attempted` can rise — observed
        // non-increasing on the recorded designs, reported above, not
        // asserted. The last entry always has `prov_collisions == 0`
        // (hard mode reports no provisionals; early convergence has
        // none) and its failure count is the unrouted census.
        assert_eq!(
            r.iter_stats.len(),
            r.iterations as usize,
            "{name}: iter_stats len != iterations"
        );
        if !r.iter_stats.is_empty() {
            assert_eq!(
                r.iter_stats[0].attempted as usize,
                join.nets.len(),
                "{name}: iter_stats[0].attempted != guided"
            );
            let last = r.iter_stats.last().unwrap();
            assert_eq!(
                last.prov_collisions, 0,
                "{name}: last-iteration prov_collisions != 0"
            );
            assert_eq!(
                (last.attempted - last.routed) as usize,
                r.unrouted.len(),
                "{name}: last-iteration failures != unrouted"
            );
        }
        for s in &r.iter_stats {
            assert!(s.routed <= s.attempted, "{name}: routed > attempted");
        }

        // Classify `NoPath` nets: `met3_bridge` has a disconnected
        // {li1,met1,met2} box union that only the met3+ boxes rejoin
        // (the recorded met2–met3 crossing gap); `met2_connected`
        // already has a connected ≤met2 union — the failure is inside
        // the connected region (pin-pocket walls, OBS seals, or
        // occupancy in the final hard-mode pass, `docs/e6-drt.md` §7).
        // Anything else means a fully-disjoint guide set — not
        // possible on real GRT output — so it must never appear.
        let mut unclassified = Vec::new();
        let (mut n_bridge, mut n_met2) = (0usize, 0usize);
        for u in &r.unrouted {
            let (_, boxes) = join
                .nets
                .iter()
                .find(|(n, _)| *n == u.net)
                .expect("unrouted net must be guided");
            let bridged =
                !guide_union_connected(boxes, 2) && guide_union_connected(boxes, u8::MAX);
            let pocket = guide_union_connected(boxes, 2);
            if !bridged && pocket {
                n_met2 += 1;
            }
            n_bridge += bridged as usize;
            for (_, k) in &u.failed {
                if *k == FailKind::NoPath && !bridged && !pocket {
                    unclassified.push(net_name(db, u.net));
                }
            }
            println!("  {} met3_bridge={bridged} met2_connected={pocket}", net_name(db, u.net));
        }
        if !r.unrouted.is_empty() {
            println!(
                "{name}: unrouted class counts met3_bridge={n_bridge} met2_connected={n_met2}"
            );
        }
        assert!(
            unclassified.is_empty(),
            "{name}: NoPath nets with fully-disjoint guides: {unclassified:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Root-cause probe (kurena/tasks/drt-unrouted-analysis)
// ---------------------------------------------------------------------------

/// The per-pin decomposition table `docs/results.md` transcribes,
/// plus the anchor block: the met3-bridge union split and the
/// `region_escape ∩ u.failed` per-class split.
fn probe_report_lines(name: &str, rep: &ProbeReport, db: &DesignDb) {
    let pins: usize = rep.nets.iter().map(|n| n.pins.len()).sum();
    println!("== {name} unrouted probe ==");
    println!(
        "{name}: unrouted_nets={} unrouted_pins={pins} unguided_io_only={} probe_ms={}",
        rep.nets.len(),
        rep.unguided.len(),
        rep.elapsed.as_millis(),
    );
    let class_counts = rep.class_counts();
    let net_counts = rep.net_counts();
    for (k, v) in &class_counts {
        println!("{name}: {k}={v} nets={}", net_counts[k]);
    }
    for pn in &rep.nets {
        let kinds: Vec<String> = pn
            .pins
            .iter()
            .map(|p| format!("{}:{}", pin_label(db, p.pin), p.cause.name()))
            .collect();
        println!("  {} pins={kinds:?}", net_name(db, pn.net));
    }
    // Anchor: bridged-union nets split into `geom_met3_bridge` vs
    // probe-rescued (every pin landing non-`geom_met3_bridge` is a
    // rescue by definition — the bridge was not the blocker).
    let bridged: Vec<&ProbeNet> =
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).collect();
    let m3b: usize = bridged
        .iter()
        .map(|n| n.pins.iter().filter(|p| p.cause == RootCause::GeomMet3Bridge).count())
        .sum();
    let rescued: usize = bridged.iter().map(|n| n.pins.len()).sum::<usize>() - m3b;
    println!(
        "{name}: bridged_union_nets={} geom_met3_bridge_pins={m3b} rescued_pins={rescued}",
        bridged.len()
    );
    // Anchor: `region_escape ∩ u.failed` split by class — the flag is
    // provenance, not a class.
    let mut escape_split: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    for pn in &rep.nets {
        for pp in pn.pins.iter().filter(|p| p.region_escape) {
            escape_split
                .entry(pp.cause.name())
                .or_default()
                .push(format!("{}/{}", net_name(db, pn.net), pin_label(db, pp.pin)));
        }
    }
    for (k, v) in &escape_split {
        println!("{name}: region_escape {k}={} {v:?}", v.len());
    }
}

/// The invariant bundle every probe leg asserts: nets/pins mirror
/// `r.unrouted` positionally, every pin lands in exactly one class,
/// `geom_met3_bridge` nets stay inside the bridged-union set, and the
/// residual buckets stay empty (they are assertable because
/// `class_counts` always carries the keys).
fn assert_probe_coverage(rep: &ProbeReport, db: &DesignDb, r: &RouteDb) {
    assert_eq!(rep.nets.len(), r.unrouted.len(), "probe nets != unrouted");
    for (pn, u) in rep.nets.iter().zip(&r.unrouted) {
        assert_eq!(pn.net, u.net, "probe net order diverged from unrouted");
        assert_eq!(pn.pins.len(), u.failed.len());
        for (pp, &(pin, kind)) in pn.pins.iter().zip(&u.failed) {
            assert_eq!(pp.pin, pin);
            assert_eq!(pp.real_kind, kind);
        }
    }
    let class_counts = rep.class_counts();
    let failed_total: usize = r.unrouted.iter().map(|u| u.failed.len()).sum();
    assert_eq!(
        class_counts.values().sum::<usize>(),
        failed_total,
        "root-cause classes must sum to the unrouted pin census"
    );
    assert_eq!(
        class_counts["residual_missing_pin"], 0,
        "{:?}",
        rep.nets
            .iter()
            .filter(|n| n
                .pins
                .iter()
                .any(|p| p.cause == RootCause::ResidualMissingPin))
            .map(|n| net_name(db, n.net))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        class_counts["residual_attach_inconsistent"], 0,
        "{:?}",
        rep.nets
            .iter()
            .filter(|n| n
                .pins
                .iter()
                .any(|p| p.cause == RootCause::ResidualAttachInconsistent))
            .map(|n| net_name(db, n.net))
            .collect::<Vec<_>>()
    );
    // met3-bridge anchor: `geom_met3_bridge`-carrying nets ⊆ the
    // bridged-union set, and a bridged net's pins are met3_bridge or
    // rescued (negotiation/residual) — never another `geom` class.
    let bridged: BTreeSet<NetId> = rep
        .nets
        .iter()
        .filter(|n| n.union == GuideUnion::Bridged)
        .map(|n| n.net)
        .collect();
    let m3b_nets: BTreeSet<NetId> = rep
        .nets
        .iter()
        .filter(|n| n.pins.iter().any(|p| p.cause == RootCause::GeomMet3Bridge))
        .map(|n| n.net)
        .collect();
    assert!(
        m3b_nets.is_subset(&bridged),
        "geom_met3_bridge nets outside the bridged-union set: {:?}",
        m3b_nets.difference(&bridged).collect::<Vec<_>>()
    );
    for pn in rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged) {
        for pp in &pn.pins {
            assert!(
                pp.cause == RootCause::GeomMet3Bridge || !pp.cause.is_geometric(),
                "{}: {} landed {} on a bridged-union net",
                net_name(db, pn.net),
                pin_label(db, pp.pin),
                pp.cause.name()
            );
        }
    }
}

/// Prints the `RootCause` × attach-outcome cross-tab
/// (`drt-attach-refusal-census`) and asserts its coverage
/// invariants: every `u.failed` pin resolves a census record and
/// the cells sum to the failed-pin census. Returns the tab so the
/// caller can pin cells; the per-cell counts transcribe into
/// `docs/results.md`.
fn attach_crosstab_lines(name: &str, rep: &ProbeReport, census: &AttachCensus) -> AttachCrosstab {
    let xt = attach_crosstab(rep, census);
    println!("== {name} attach crosstab ==");
    println!("{name}: census_missing={}", xt.census_missing);
    for ((cause, outcome), n) in &xt.cells {
        println!("{name}: {cause} × {outcome} = {n}");
    }
    for ((cause, token), n) in &xt.refusal_skips {
        println!("{name}: {cause} refusal-skip {token} = {n}");
    }
    for ((cause, token), n) in &xt.refusal_pin_skips {
        println!("{name}: {cause} refusal-pin-skip {token} = {n}");
    }
    for ((cause, class), n) in &xt.offer_dominant {
        println!("{name}: {cause} offer-dominant {class} = {n}");
    }
    for ((cause, token), n) in &xt.offer_node_counts {
        println!("{name}: {cause} offer-nodes {token} = {n}");
    }
    for ((cause, token), n) in &xt.offer_blk {
        println!("{name}: {cause} offer-blk {token} = {n}");
    }
    for ((cause, token), n) in &xt.traj {
        println!("{name}: {cause} traj {token} = {n}");
    }
    assert_eq!(
        xt.census_missing, 0,
        "{name}: unrouted pins missing attach census records"
    );
    let failed: usize = rep.nets.iter().map(|n| n.pins.len()).sum();
    assert_eq!(
        xt.cells.values().sum::<usize>(),
        failed,
        "{name}: crosstab cells must sum to the unrouted pin census"
    );
    // Every `u.failed` pin's last attempt is the hard iteration —
    // unrouted nets are always re-attempted there, so their records
    // must carry `hard == true`.
    for pn in &rep.nets {
        for pp in &pn.pins {
            let rec = census
                .pins
                .get(&pp.pin)
                .unwrap_or_else(|| panic!("{name}: {} missing census record", pp.pin.0));
            assert!(rec.hard, "{name}: {} last attempt was not the hard iter", pp.pin.0);
        }
    }
    xt
}

/// Wave-death blocker owner census (`drt-neg-wave-blockers` Phase A):
/// joins each unrouted net's `u.blockers` records with the probe's
/// per-pin `wave_evidence` and the attach census's blocker-owner
/// universe — the attribution the ticket's acceptance names
/// (owner-net identity of the wave-killing marks, committed-vs-soft
/// split, overlap with the attach-blocker owner sets). Prints `WB|`
/// lines and returns the aggregates the s4 legs pin as literals.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WaveCensus {
    /// Unrouted nets whose `blockers` paired 1:1 with their `NoPath`
    /// pins vs those falling back to the net-level set.
    paired_nets: usize,
    unpaired_nets: usize,
    /// `(cause, kind)` → pin count over PAIRED per-pin evidence only.
    pin_kind: BTreeMap<(&'static str, u8), usize>,
    /// `kind` → record count across every `u.blockers` entry.
    rec_kind: [usize; 4],
    rec_entries: usize,
    /// The Phase-B extension's full input: distinct kind-2 (`Net`)
    /// owners across all records, total kind-2 entries, how many
    /// owners are committed routes (`r.nets`), and overlap with the
    /// attach-census owner universe.
    ext_owners: usize,
    ext_entries: usize,
    ext_committed: usize,
    ext_overlap: usize,
    /// Distinct kind-2 owners among paired `neg_wave` pin evidence +
    /// attach-universe overlap; `attach_universe` is the census's
    /// total foreign-`Net` owner count for scale.
    nw_kind2_owners: usize,
    nw_overlap: usize,
    attach_universe: usize,
    /// Paired `neg_wave` pins (per-pin evidence present) — the
    /// unpaired remainder is `neg_wave` class count minus this.
    nw_paired: usize,
    /// Top kind-2 `neg_wave` owners by pinned-pin count, names
    /// resolved — the heavy-hitter table.
    top_owners: Vec<(String, usize)>,
}

fn wave_blocker_census(
    name: &str,
    db: &DesignDb,
    rep: &ProbeReport,
    r: &RouteDb,
    census: &AttachCensus,
) -> WaveCensus {
    let attach_universe: BTreeSet<u32> = census
        .blockers
        .values()
        .flat_map(|s| s.iter().copied())
        .collect();
    let routed: BTreeSet<u32> = r.nets.iter().map(|n| n.net.0).collect();
    let mut cx = WaveCensus {
        attach_universe: attach_universe.len(),
        ..Default::default()
    };
    let mut ext_owners = BTreeSet::new();
    let mut nw_owners = BTreeMap::<u32, usize>::new();
    for (pn, u) in rep.nets.iter().zip(&r.unrouted) {
        let nopath = u
            .failed
            .iter()
            .filter(|(_, k)| *k == FailKind::NoPath)
            .count();
        if nopath > 0 && u.blockers.len() == nopath {
            cx.paired_nets += 1;
        } else {
            cx.unpaired_nets += 1;
        }
        for b in &u.blockers {
            cx.rec_kind[b.kind as usize] += 1;
            cx.rec_entries += 1;
            if b.kind == 2 {
                cx.ext_entries += 1;
                if let Some(o) = b.owner {
                    ext_owners.insert(o.0);
                }
            }
        }
        for p in &pn.pins {
            let Some(ev) = p.wave_evidence else {
                continue;
            };
            *cx.pin_kind.entry((p.cause.name(), ev.kind)).or_default() += 1;
            if p.cause == RootCause::NegWave {
                cx.nw_paired += 1;
                if ev.kind == 2 && let Some(o) = ev.owner {
                    *nw_owners.entry(o.0).or_default() += 1;
                }
            }
        }
    }
    cx.ext_owners = ext_owners.len();
    cx.ext_committed = ext_owners.iter().filter(|o| routed.contains(o)).count();
    cx.ext_overlap = ext_owners.iter().filter(|o| attach_universe.contains(o)).count();
    cx.nw_kind2_owners = nw_owners.len();
    cx.nw_overlap = nw_owners.keys().filter(|o| attach_universe.contains(o)).count();
    let mut top: Vec<(u32, usize)> = nw_owners.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    cx.top_owners = top
        .into_iter()
        .take(8)
        .map(|(o, n)| (net_name(db, NetId(o)), n))
        .collect();

    println!(
        "{name}: WB| nets paired={} unpaired={}",
        cx.paired_nets, cx.unpaired_nets
    );
    for ((cause, kind), n) in &cx.pin_kind {
        println!("{name}: WB| pin {cause} k{kind}={n}");
    }
    println!(
        "{name}: WB| records entries={} k0={} k1={} k2={} k3={}",
        cx.rec_entries, cx.rec_kind[0], cx.rec_kind[1], cx.rec_kind[2], cx.rec_kind[3]
    );
    println!(
        "{name}: WB| ext owners={} entries={} committed={} attach_overlap={} attach_universe={}",
        cx.ext_owners, cx.ext_entries, cx.ext_committed, cx.ext_overlap, cx.attach_universe
    );
    println!(
        "{name}: WB| neg_wave paired={} kind2_owners={} attach_overlap={}",
        cx.nw_paired, cx.nw_kind2_owners, cx.nw_overlap
    );
    for (owner, n) in &cx.top_owners {
        println!("{name}: WB| top {owner}={n}");
    }
    cx
}

/// `wave_pins` bucket indices — the `model.md` §8 taxonomy
/// (`drt-neg-wave-frontier-clean`): Attributed / AttachUnseen /
/// ReachedAttach / NoFrontierArc / FrontierClean (redefined) /
/// PocketClean / BlockedNoHit / OtherClean. Anomaly buckets
/// precede the clean/blocked split so a reached attach node is
/// never hidden inside `no_frontier_arc`.
const WP_BUCKETS: [&str; 8] = [
    "attributed",
    "attach_unseen",
    "reached_attach",
    "no_frontier_arc",
    "frontier_clean",
    "pocket_clean",
    "blocked_nohit",
    "other_clean",
];

fn wave_pin_bucket(d: &WavePinDiag) -> usize {
    if d.attributed {
        0
    } else if d.attach_seen == 0 {
        1
    } else if d.attach_reached > 0 {
        2
    } else if d.arcs_eval == 0 {
        3
    } else if d.arcs_blocked == 0 {
        if d.attach_frontier > 0 {
            4
        } else if d.wall_hops >= 2 && d.wall_hops != u32::MAX {
            5
        } else {
            7
        }
    } else {
        6
    }
}

/// `surviving_walls` class indices, `WallClass` declaration order.
const WALL_CLASSES: [&str; 6] = [
    "ext_moved",
    "ext_recommitted",
    "ext_failed",
    "window_new",
    "window_recommit",
    "standing",
];

fn wall_class_idx(c: WallClass) -> usize {
    match c {
        WallClass::ExtMoved => 0,
        WallClass::ExtRecommitted => 1,
        WallClass::ExtFailed => 2,
        WallClass::WindowNew => 3,
        WallClass::WindowRecommit => 4,
        WallClass::Standing => 5,
    }
}

/// Wave-residual census (`drt-neg-wave-residual` Phase A): joins
/// each unrouted net's `wave_pins` postmortem detail with the
/// probe's per-pin `RootCause` and the `blocker_ext` window
/// report — the attribution the ticket names (why `NoPath` pins
/// yield zero `blockers` rows on unpaired nets, and what the
/// bounded extension windows did to their owner walls). Prints
/// `WX|`/`WE|` lines; the `WB|` census is unchanged. The
/// structural invariants assert on every leg; the aggregate
/// literals are pinned by the s4 tests after measurement.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WaveResidual {
    /// Unpaired-net decomposition (`blockers.len() != nopath`):
    /// nets with zero `NoPath` pins, nets where every `NoPath`
    /// pin went unattributed, and partial mixes.
    nopath0_nets: usize,
    all_unattributed_nets: usize,
    partial_nets: usize,
    /// `NoPath` pins on unpaired nets that produced no record.
    unattributed_pins: usize,
    /// `wave_pins` bucket histogram overall and per probe
    /// `RootCause`.
    buckets: [usize; 8],
    cause_buckets: BTreeMap<&'static str, [usize; 8]>,
    /// `blocker_ext` presence + fired-window count.
    ext_present: bool,
    ext_windows: usize,
    /// Owner window outcomes aggregated across all fired windows
    /// (an owner named twice counts twice — once per window).
    ext_owners: usize,
    ext_moved: usize,
    ext_recommitted: usize,
    ext_failed: usize,
    ext_commit_lo: u32,
    ext_commit_hi: u32,
    /// `surviving_walls` class counts overall and restricted to
    /// owners paired `neg_wave` evidence names (kind-2).
    wall_classes: [usize; 6],
    wall_nw: [usize; 6],
    /// `model.md` §9 invariant violations collected (not asserted
    /// inline) so one leg run reports every anomaly at once — the
    /// caller asserts the list empty after `WD|`/`WI|` print.
    violations: Vec<String>,
}

fn wave_residual_census(
    name: &str,
    rep: &ProbeReport,
    r: &RouteDb,
    expect_ext: bool,
) -> WaveResidual {
    let mut cx = WaveResidual::default();
    // `model.md` §9 invariant violations are collected, not
    // asserted inline, so a single leg run surfaces every anomaly
    // after the census lines print (the caller asserts the list
    // empty once `WD|`/`WI|` have run).
    macro_rules! viol {
        ($cx:ident, $($arg:tt)*) => {{
            let m = format!($($arg)*);
            println!("{name}: WX| VIOLATION {m}");
            $cx.violations.push(m);
        }};
    }
    // Owners paired `neg_wave` evidence names (kind-2) — the
    // `surviving_walls` restriction set, recomputed here so the
    // census stays self-contained (`model.md` §3).
    let mut nw_owners = BTreeSet::new();
    for (pn, u) in rep.nets.iter().zip(&r.unrouted) {
        let nopath = u
            .failed
            .iter()
            .filter(|(_, k)| *k == FailKind::NoPath)
            .count();
        // Structural invariants (`model.md` §2): `wave_pins` is
        // either absent (non-wave-death failures) or one record
        // per `NoPath` pin, aligned by `NoPath`-subsequence order,
        // with `attributed` count equal to `blockers.len()`.
        assert!(
            u.wave_pins.is_empty() || u.wave_pins.len() == nopath,
            "{name}: net {} wave_pins={} nopath={nopath}",
            u.net.0,
            u.wave_pins.len()
        );
        let mut rank = 0usize;
        for (pin, kind) in &u.failed {
            if *kind != FailKind::NoPath {
                continue;
            }
            if !u.wave_pins.is_empty() {
                assert_eq!(
                    u.wave_pins[rank].pin, *pin,
                    "{name}: net {} wave_pins misaligned at NoPath rank {rank}",
                    u.net.0
                );
            }
            rank += 1;
        }
        assert_eq!(rank, nopath, "{name}: net {} NoPath recount", u.net.0);
        let attributed = u.wave_pins.iter().filter(|d| d.attributed).count();
        assert_eq!(
            attributed,
            u.blockers.len(),
            "{name}: net {} attributed={attributed} blockers={}",
            u.net.0,
            u.blockers.len()
        );
        for d in &u.wave_pins {
            if d.attributed {
                assert!(
                    d.attach_seen >= 1 && d.arcs_eval >= 1 && d.arcs_blocked >= 1,
                    "{name}: net {} attributed pin {} with empty counters",
                    u.net.0,
                    d.pin.0
                );
            }
        }
        // `drt-neg-wave-frontier-clean` Phase A invariants
        // (`model.md` §9).
        if u.wave_death.is_some() != !u.wave_pins.is_empty() {
            viol!(cx,
                "net {} wave_death/wave_pins presence mismatch",
                u.net.0
            );
        }
        if let Some(d) = &u.wave_death {
            if d.kind != WaveDeathKind::Exhausted {
                viol!(cx,
                    "net {} wave death {:?} — BacktrackOverflow is the named anomaly",
                    u.net.0,
                    d.kind
                );
            }
            if d.pq_remaining != 0 {
                viol!(cx,
                    "net {} Exhausted death with pq_remaining={}",
                    u.net.0, d.pq_remaining
                );
            }
            // `settled` counts non-stale pop-*events*,
            // `reached_nodes` distinct `dstamp == stamp` nodes — an
            // inconsistent `hop` heuristic re-expands settled nodes
            // (picorv32 s4 net 1545: 9,053 pops over 1,499 reached),
            // so the bound is `>=`, not `==`. Both stay pinned in
            // the `WD| wave` line.
            if d.settled < u64::from(d.reached_nodes) {
                viol!(cx,
                    "net {} settled={} reached_nodes={}",
                    u.net.0, d.settled, d.reached_nodes
                );
            }
            if d.reached_unseen != 0 {
                viol!(cx, "net {} reached_unseen={}", u.net.0, d.reached_unseen);
            }
            if d.unreached_seen == 0 {
                viol!(cx,
                    "net {} Exhausted death with unreached_seen=0",
                    u.net.0
                );
            }
        }
        for p in &u.wave_pins {
            // A reached attach node would have been popped and
            // `member_pin`-matched — `attach_reached > 0` on a
            // `NoPath` pin is a member-CSR anomaly.
            if p.attach_reached != 0 {
                viol!(cx,
                    "net {} pin {} attach_reached={}",
                    u.net.0, p.pin.0, p.attach_reached
                );
            }
            // Frontier adjacency is a `seen→seen` arc the scan
            // must have priced `None`.
            if p.attach_frontier != 0 && p.arcs_blocked == 0 {
                viol!(cx,
                    "net {} pin {} attach_frontier={} arcs_blocked={}",
                    u.net.0, p.pin.0, p.attach_frontier, p.arcs_blocked
                );
            }
            match wave_pin_bucket(p) {
                // `pocket_clean` — attach set strictly inside an
                // unreached pocket.
                5 if !(p.wall_hops >= 2 && p.wall_hops != u32::MAX && p.pocket != u32::MAX) => {
                    viol!(cx,
                        "net {} pin {} pocket_clean with wall_hops={} pocket={}",
                        u.net.0, p.pin.0, p.wall_hops, p.pocket
                    );
                }
                // `frontier_clean` (redefined) — an unreached
                // attach node on the boundary ⇒ `wall_hops == 1`.
                4 if p.wall_hops != 1 => {
                    viol!(cx,
                        "net {} pin {} frontier_clean with wall_hops={}",
                        u.net.0, p.pin.0, p.wall_hops
                    );
                }
                _ => {}
            }
        }
        // `pn.pins` is 1:1 with `u.failed` in order (probe.rs builds
        // it from the same iterator), so failed-index `j` names the
        // probe pin carrying this `wave_pins` record's `RootCause`.
        let paired = nopath > 0 && u.blockers.len() == nopath;
        if nopath == 0 {
            cx.nopath0_nets += 1;
        } else if !paired {
            if attributed == 0 {
                cx.all_unattributed_nets += 1;
            } else {
                cx.partial_nets += 1;
            }
            cx.unattributed_pins += nopath - attributed;
        }
        if !u.wave_pins.is_empty() {
            let mut rank = 0usize;
            for (j, (_, kind)) in u.failed.iter().enumerate() {
                if *kind != FailKind::NoPath {
                    continue;
                }
                let d = &u.wave_pins[rank];
                rank += 1;
                let b = wave_pin_bucket(d);
                cx.buckets[b] += 1;
                cx.cause_buckets.entry(pn.pins[j].cause.name()).or_default()[b] += 1;
            }
        }
        for p in &pn.pins {
            if p.cause == RootCause::NegWave
                && let Some(ev) = p.wave_evidence
                && ev.kind == 2
                && let Some(o) = ev.owner
            {
                nw_owners.insert(o.0);
            }
        }
    }
    cx.ext_present = r.blocker_ext.is_some();
    assert_eq!(
        cx.ext_present, expect_ext,
        "{name}: blocker_ext presence (expect_ext={expect_ext})"
    );
    if let Some(ext) = &r.blocker_ext {
        cx.ext_windows = ext.windows.len();
        let (mut lo, mut hi) = (u32::MAX, 0u32);
        for w in &ext.windows {
            cx.ext_owners += w.owners.len();
            for o in &w.owners {
                match o.outcome {
                    ExtOutcome::Moved => cx.ext_moved += 1,
                    ExtOutcome::Recommitted => cx.ext_recommitted += 1,
                    ExtOutcome::FailedReroute => cx.ext_failed += 1,
                }
                lo = lo.min(o.commit_iter);
                hi = hi.max(o.commit_iter);
            }
        }
        cx.ext_commit_lo = lo;
        cx.ext_commit_hi = hi;
        for (owner, class) in &ext.surviving_walls {
            let i = wall_class_idx(*class);
            cx.wall_classes[i] += 1;
            if nw_owners.contains(&owner.0) {
                cx.wall_nw[i] += 1;
            }
        }
    }

    println!(
        "{name}: WX| unpaired nopath0={} all_unattr={} partial={} unattributed_pins={}",
        cx.nopath0_nets, cx.all_unattributed_nets, cx.partial_nets, cx.unattributed_pins
    );
    for (i, b) in WP_BUCKETS.iter().enumerate() {
        println!("{name}: WX| bucket {b}={}", cx.buckets[i]);
    }
    for (cause, bs) in &cx.cause_buckets {
        println!(
            "{name}: WX| cause {cause} attr={} unseen={} reached={} nofrontier={} \
             clean={} pocket={} nohito={} other={}",
            bs[0], bs[1], bs[2], bs[3], bs[4], bs[5], bs[6], bs[7]
        );
    }
    if let Some(ext) = &r.blocker_ext {
        println!("{name}: WE| windows={}", cx.ext_windows);
        for w in &ext.windows {
            println!(
                "{name}: WE| window fired_iter={} soft_iters={} owners={} moved={} \
                 recommitted={} failed={}",
                w.fired_iter,
                w.soft_iters,
                w.owners.len(),
                w.owners
                    .iter()
                    .filter(|o| o.outcome == ExtOutcome::Moved)
                    .count(),
                w.owners
                    .iter()
                    .filter(|o| o.outcome == ExtOutcome::Recommitted)
                    .count(),
                w.owners
                    .iter()
                    .filter(|o| o.outcome == ExtOutcome::FailedReroute)
                    .count(),
            );
        }
        println!(
            "{name}: WE| owners={} moved={} recommitted={} failed={} \
             commit_iter={}..{}",
            cx.ext_owners,
            cx.ext_moved,
            cx.ext_recommitted,
            cx.ext_failed,
            cx.ext_commit_lo,
            cx.ext_commit_hi
        );
        for (i, c) in WALL_CLASSES.iter().enumerate() {
            println!(
                "{name}: WE| walls {c}={} nw={}",
                cx.wall_classes[i], cx.wall_nw[i]
            );
        }
    } else {
        println!("{name}: WE| absent");
    }
    cx
}

/// `drt-neg-wave-frontier-clean` Phase A aggregates — the `WD|`
/// lines' pinned surface, folded from the final `unrouted` set's
/// `wave_death`/`wave_pins` records. The per-iteration half
/// (`IterStat.wave`) prints as `WI|` lines from the same call.
#[derive(Clone, Debug, Default)]
struct WaveDeathCx {
    /// Nets whose wave-death postmortem ran.
    deaths: usize,
    /// `kind == Exhausted` / `BacktrackOverflow` split.
    exhausted: usize,
    backtrack: usize,
    /// Partition sums over the deaths.
    reached_nodes: u64,
    seen_nodes: u64,
    unreached_seen: u64,
    boundary_nodes: u64,
    reached_unseen: u64,
    /// Live-wave counter sums (the "no budget/cap" evidence —
    /// `model.md` §1).
    pq_pops: u64,
    settled: u64,
    cost_calls: u64,
    cost_blocked: u64,
    cost_clean: u64,
    relaxed: u64,
    /// Per-pin `wall_hops` histogram — slots `[1, 2, 3, 4, 5..=8,
    /// 9+, u32::MAX]`; MAX covers pins with no unreached attach
    /// node and non-`Exhausted` deaths.
    wall_hops_hist: [usize; 7],
    /// Pin-class counts mirroring `WaveIterStat` over the final
    /// set (the `WX|` buckets carry the full taxonomy).
    attach_frontier_pins: usize,
    reached_attach_pins: usize,
    /// `PocketWall` census: records, summed sizes, truncations,
    /// `wall` kind histogram + unattributed count.
    pockets: usize,
    pocket_attach_pins: u64,
    pocket_boundary: u64,
    pocket_arcs_eval: u64,
    pocket_arcs_blocked: u64,
    pocket_truncated: usize,
    pocket_wall_kind: [usize; 4],
    pocket_unattributed: usize,
    /// Distinct kind-2 (`Net`) wall owners and their joins against
    /// the attach-census universe, the ext-window owners, and the
    /// routed set — the Phase-B rip-up-attribution overlap check
    /// (`decision.md` C2).
    wall_owners: BTreeSet<u32>,
    wall_attach_overlap: usize,
    wall_ext_overlap: usize,
    wall_routed: usize,
    /// `pocket_clean` pins' primary-pocket wall census — the C2
    /// gate's per-pin join (`decision.md`): the pin's `pocket`
    /// component's `PocketWall.wall` kind histogram, plus the
    /// kind-2 (`Net`) owners outside the attach/ext owner
    /// universe (the "unattributed wall" population C2 would
    /// rip up).
    pc_pins: usize,
    pc_wall_kind: [usize; 4],
    pc_wall_none: usize,
    pc_net_unattr: usize,
    pc_net_unattr_owners: BTreeSet<u32>,
}

/// Net-level wave-death census (`drt-neg-wave-frontier-clean`
/// Phase A): folds `r.unrouted[*].wave_death`/`wave_pins` into
/// `WD|` aggregate lines and `r.iter_stats[].wave` into `WI|`
/// per-iteration lines. `census` supplies the attach-blocker
/// owner universe for the pocket-wall join. Prints only — the
/// returned struct is the literal-pinning surface.
fn wave_death_census(name: &str, r: &RouteDb, census: &AttachCensus) -> WaveDeathCx {
    let mut cx = WaveDeathCx::default();
    let attach_universe: BTreeSet<u32> = census
        .blockers
        .values()
        .flat_map(|s| s.iter().copied())
        .collect();
    let ext_owners: BTreeSet<u32> = r
        .blocker_ext
        .iter()
        .flat_map(|e| e.windows.iter())
        .flat_map(|w| w.owners.iter())
        .map(|o| o.net.0)
        .collect();
    for u in &r.unrouted {
        let Some(d) = &u.wave_death else {
            continue;
        };
        cx.deaths += 1;
        match d.kind {
            WaveDeathKind::Exhausted => cx.exhausted += 1,
            WaveDeathKind::BacktrackOverflow => cx.backtrack += 1,
        }
        cx.reached_nodes += u64::from(d.reached_nodes);
        cx.seen_nodes += u64::from(d.seen_nodes);
        cx.unreached_seen += u64::from(d.unreached_seen);
        cx.boundary_nodes += u64::from(d.boundary_nodes);
        cx.reached_unseen += u64::from(d.reached_unseen);
        cx.pq_pops += d.pq_pops;
        cx.settled += d.settled;
        cx.cost_calls += d.cost_calls;
        cx.cost_blocked += d.cost_blocked;
        cx.cost_clean += d.cost_clean;
        cx.relaxed += d.relaxed;
        for p in &u.wave_pins {
            let h = match p.wall_hops {
                u32::MAX => 6,
                1..=4 => (p.wall_hops - 1) as usize,
                5..=8 => 4,
                _ => 5,
            };
            cx.wall_hops_hist[h] += 1;
            if p.attach_frontier > 0 {
                cx.attach_frontier_pins += 1;
            }
            if p.attach_reached > 0 {
                cx.reached_attach_pins += 1;
            }
        }
        for w in &d.pocket_walls {
            cx.pockets += 1;
            cx.pocket_attach_pins += u64::from(w.attach_pins);
            cx.pocket_boundary += u64::from(w.boundary_nodes);
            cx.pocket_arcs_eval += u64::from(w.arcs_eval);
            cx.pocket_arcs_blocked += u64::from(w.arcs_blocked);
            if w.truncated {
                cx.pocket_truncated += 1;
            }
            match &w.wall {
                Some(b) => {
                    cx.pocket_wall_kind[b.kind as usize] += 1;
                    if b.kind == 2 && let Some(o) = b.owner {
                        cx.wall_owners.insert(o.0);
                    }
                }
                None => cx.pocket_unattributed += 1,
            }
        }
        // C2 gate join (`decision.md`): each `pocket_clean` pin's
        // primary pocket (`wall_hops` argmin component) names one
        // `PocketWall`; classify its `wall` and test kind-2 owners
        // against the attach/ext universe.
        if u.wave_pins.iter().any(|p| wave_pin_bucket(p) == 5) {
            let walls: BTreeMap<u32, &PocketWall> = d
                .pocket_walls
                .iter()
                .map(|w| (w.component, w))
                .collect();
            for p in &u.wave_pins {
                if wave_pin_bucket(p) != 5 || p.pocket == u32::MAX {
                    continue;
                }
                cx.pc_pins += 1;
                match walls.get(&p.pocket).and_then(|w| w.wall.as_ref()) {
                    Some(b) => {
                        cx.pc_wall_kind[b.kind as usize] += 1;
                        if b.kind == 2
                            && let Some(o) = b.owner
                            && !attach_universe.contains(&o.0)
                            && !ext_owners.contains(&o.0)
                        {
                            cx.pc_net_unattr += 1;
                            cx.pc_net_unattr_owners.insert(o.0);
                        }
                    }
                    None => cx.pc_wall_none += 1,
                }
            }
        }
    }
    let routed: BTreeSet<u32> = r.nets.iter().map(|n| n.net.0).collect();
    cx.wall_attach_overlap = cx.wall_owners.intersection(&attach_universe).count();
    cx.wall_ext_overlap = cx.wall_owners.intersection(&ext_owners).count();
    cx.wall_routed = cx.wall_owners.intersection(&routed).count();

    println!(
        "{name}: WD| deaths={} exhausted={} backtrack={}",
        cx.deaths, cx.exhausted, cx.backtrack
    );
    println!(
        "{name}: WD| partition reached={} seen={} unreached={} boundary={} reached_unseen={}",
        cx.reached_nodes, cx.seen_nodes, cx.unreached_seen, cx.boundary_nodes, cx.reached_unseen
    );
    println!(
        "{name}: WD| wave pops={} settled={} costs={} blocked={} clean={} relaxed={}",
        cx.pq_pops, cx.settled, cx.cost_calls, cx.cost_blocked, cx.cost_clean, cx.relaxed
    );
    println!(
        "{name}: WD| wall_hops 1={} 2={} 3={} 4={} 5_8={} 9p={} max={}",
        cx.wall_hops_hist[0],
        cx.wall_hops_hist[1],
        cx.wall_hops_hist[2],
        cx.wall_hops_hist[3],
        cx.wall_hops_hist[4],
        cx.wall_hops_hist[5],
        cx.wall_hops_hist[6]
    );
    println!(
        "{name}: WD| pins frontier_attach={} reached_attach={}",
        cx.attach_frontier_pins, cx.reached_attach_pins
    );
    println!(
        "{name}: WD| pockets n={} pins={} boundary={} arcs={}/{} truncated={} \
         wall k0={} k1={} k2={} k3={} unattributed={}",
        cx.pockets,
        cx.pocket_attach_pins,
        cx.pocket_boundary,
        cx.pocket_arcs_eval,
        cx.pocket_arcs_blocked,
        cx.pocket_truncated,
        cx.pocket_wall_kind[0],
        cx.pocket_wall_kind[1],
        cx.pocket_wall_kind[2],
        cx.pocket_wall_kind[3],
        cx.pocket_unattributed
    );
    println!(
        "{name}: WD| wall_owners={} attach_overlap={} ext_overlap={} routed={}",
        cx.wall_owners.len(),
        cx.wall_attach_overlap,
        cx.wall_ext_overlap,
        cx.wall_routed
    );
    println!(
        "{name}: WD| pc_wall pins={} k0={} k1={} k2={} k3={} none={} \
         net_unattr={} net_unattr_owners={}",
        cx.pc_pins,
        cx.pc_wall_kind[0],
        cx.pc_wall_kind[1],
        cx.pc_wall_kind[2],
        cx.pc_wall_kind[3],
        cx.pc_wall_none,
        cx.pc_net_unattr,
        cx.pc_net_unattr_owners.len()
    );
    for (i, s) in r.iter_stats.iter().enumerate() {
        let w = &s.wave;
        println!(
            "{name}: WI| iter={} attempted={} routed={} prov={} deaths={} exhausted={} \
             backtrack={} nopath={} frontier_attach={} reached_attach={} pocket={} frontier_true={}",
            i + 1,
            s.attempted,
            s.routed,
            s.prov_collisions,
            w.deaths,
            w.exhausted,
            w.backtrack,
            w.nopath_pins,
            w.attach_frontier_pins,
            w.reached_attach_pins,
            w.pocket_pins,
            w.frontier_true_pins
        );
    }
    cx
}

/// `drt-neg-wave-postb1` Phase A aggregates — the `NW|` census's
/// literal-pinning surface (`design/model.md` §4–§6).
#[derive(Clone, Debug, Default)]
struct WaveNegCx {
    /// `neg_wave*` probe pins covered — asserted equal to the three
    /// class counts summed.
    pins: usize,
    /// Pins missing an `AttachPinRecord`, `WavePinDiag`, or
    /// `wave_death` (all expected 0 — asserted).
    missing: usize,
    diag_missing: usize,
    death_none: usize,
    /// `wave_death.kind` split over covered pins.
    death_exhausted: usize,
    death_backtrack: usize,
    /// `wave_evidence` (`pinwall`) kind histogram + absent count +
    /// unpaired-net count.
    pinwall_kind: [usize; 4],
    pinwall_none: usize,
    pinwall_unpaired: usize,
    /// `pocket_walls[component == diag.pocket].wall` kind histogram
    /// + absent count.
    pocketwall_kind: [usize; 4],
    pocketwall_none: usize,
    /// Pin-level rip-up-universe coverage — a pin counts in every
    /// category it touches; `miss` = no wall owner in any universe.
    ext_hit: usize,
    ext_attach: usize,
    ext_wave: usize,
    ext_surv: usize,
    ext_att_only: usize,
    ext_miss: usize,
    /// `surviving_walls` `WallClass` histogram over the distinct
    /// wall owners the census pins name (the `WE| walls`
    /// precedent, restricted to the wave-death population).
    walls: [usize; 6],
    /// Post-window attempt status vs the last fired window's
    /// granted range — each true flag counts the pin.
    att_in_win: usize,
    att_post_win: usize,
    att_died_win: usize,
    att_died_post: usize,
    att_winless: usize,
    /// §5 first-match-wins classes + per-cause splits.
    class_ripupable: usize,
    class_window_exhausted: usize,
    class_pocket_geometric: usize,
    class_unattributed: usize,
    cause_class: BTreeMap<&'static str, [usize; 4]>,
    /// `ripupable` pins by which wall read supplied the uncovered
    /// kind-2 owner — a three-way split (sums to `ripupable`).
    ripup_src_pinwall: usize,
    ripup_src_pocketwall: usize,
    ripup_src_both: usize,
    /// `window_exhausted` coverage source (single label by
    /// precedence ext > surv > att_only) + the overlapping
    /// multi-universe count.
    wex_cov_ext: usize,
    wex_cov_surv: usize,
    wex_cov_att_only: usize,
    wex_multi: usize,
    /// `window_exhausted` pins with ≥1 kind-2 wall owner inside
    /// the §6 w4-input set vs not.
    wex_w4cov: usize,
    wex_w4uncov: usize,
    /// §6 w4-input census — committed-filtered per-side sizes and
    /// their union (the exact set a 4th window would re-queue).
    w4_attach: usize,
    w4_wave: usize,
    w4_owners: usize,
}

/// `NW| pin` wall render — `k{kind}` plus the owner net's name when
/// present; `-` for no wall record.
fn nw_wall(db: &DesignDb, w: Option<WaveBlocker>) -> String {
    match w {
        None => "-".to_string(),
        Some(b) => match b.owner {
            Some(o) => format!("k{}:{}", b.kind, net_name(db, o)),
            None => format!("k{}", b.kind),
        },
    }
}

/// Wave-side residual census (`drt-neg-wave-postb1` Phase A): for
/// every probe pin classified `neg_wave*` — the wave-death
/// population — joins the real-run `AttachPinRecord` (the two
/// Phase-A attempt-iteration bitmasks), the net's `WavePinDiag`
/// and `WaveDeath`/`PocketWall` records, the pin's
/// `wave_evidence`, and the `blocker_ext` window report, then
/// applies the `design/model.md` §5 first-match-wins residual
/// classification (rip-up-able / window-exhausted /
/// pocket-geometric / unattributed) plus the §6 w4-input census —
/// the exact owner set a 4th extension window would see. Prints
/// `NW|` lines; observational only, nothing on the route path
/// reads it. Runs on the displacer s4 legs only (the `WB|`/`WX|`/
/// `WE|`/`WD|` call-site convention — `blocker_ext` is `Some` iff
/// ≥1 window fired, asserted like `wave_residual_census`'s
/// `expect_ext`).
fn wave_neg_census(
    name: &str,
    db: &DesignDb,
    rep: &ProbeReport,
    r: &RouteDb,
    census: &AttachCensus,
) -> WaveNegCx {
    let mut cx = WaveNegCx::default();
    assert!(
        r.iterations <= 64,
        "{name}: iterations={} exceeds the u64 attempt-bitmask width",
        r.iterations
    );
    assert!(
        r.blocker_ext.is_some(),
        "{name}: NW| census requires fired extension windows"
    );
    // U_att — the attach-side blocker pool (`⋃ census.blockers`
    // values, the `AR|` universe).
    let attach_universe: BTreeSet<u32> = census
        .blockers
        .values()
        .flat_map(|s| s.iter().copied())
        .collect();
    let routed: BTreeSet<u32> = r.nets.iter().map(|n| n.net.0).collect();
    // U_ext — fired-window re-queue owners with collapsed episode
    // outcome (`Moved > Recommitted > FailedReroute`, the `AR|`
    // precedence) and per-side source flags.
    #[derive(Clone, Copy, Default)]
    struct ExtOwner {
        attach: bool,
        wave: bool,
        rank: u8,
    }
    let mut ext_owners: BTreeMap<u32, ExtOwner> = BTreeMap::new();
    if let Some(ext) = &r.blocker_ext {
        for w in &ext.windows {
            for o in &w.owners {
                if !(o.attach_src || o.wave_src) {
                    continue;
                }
                let ent = ext_owners.entry(o.net.0).or_default();
                ent.attach |= o.attach_src;
                ent.wave |= o.wave_src;
                ent.rank = ent.rank.max(match o.outcome {
                    ExtOutcome::FailedReroute => 0,
                    ExtOutcome::Recommitted => 1,
                    ExtOutcome::Moved => 2,
                });
            }
        }
    }
    let surviving = r.blocker_ext.as_ref().map(|e| &e.surviving_walls);
    // §6 w4-input census — the router's ext computation mirrored at
    // the final rip-up iteration (under `= 3` the
    // `ext_windows < ATTACH_EXT_MAX_WINDOWS` gate is already false
    // there, so this is exactly the input `= 4` would see).
    let mut w4_attach: BTreeSet<u32> = BTreeSet::new();
    for (pin, rec) in &census.pins {
        if rec.iter == r.iterations
            && rec.hard
            && matches!(rec.outcome, AttachPinOutcome::Refused(_))
            && let Some(bs) = census.blockers.get(pin)
        {
            w4_attach.extend(bs.iter().copied());
        }
    }
    let mut w4_wave: BTreeSet<u32> = BTreeSet::new();
    for u in &r.unrouted {
        for b in &u.blockers {
            if b.kind == 2
                && let Some(o) = b.owner
            {
                w4_wave.insert(o.0);
            }
        }
    }
    w4_attach.retain(|o| routed.contains(o));
    w4_wave.retain(|o| routed.contains(o));
    let w4_owners: BTreeSet<u32> = w4_attach.union(&w4_wave).copied().collect();
    cx.w4_attach = w4_attach.len();
    cx.w4_wave = w4_wave.len();
    cx.w4_owners = w4_owners.len();
    // Post-window attempt status compares against the last fired
    // window's granted range `F+1..=F+soft_iters+1` — bit indices
    // `F..=F+soft_iters`; `post` is every bit beyond (empty under
    // `= 3` by construction — the last granted iter is the final
    // hard iter).
    let last_win = r
        .blocker_ext
        .as_ref()
        .and_then(|e| e.windows.last())
        .map(|w| (w.fired_iter, w.soft_iters));
    // Distinct wall owners across the whole census — the `NW| walls`
    // multiset's domain.
    let mut all_wall_owners: BTreeSet<u32> = BTreeSet::new();
    for (pn, u) in rep.nets.iter().zip(&r.unrouted) {
        // `tests.md`: the `WX|` presence invariant re-checked
        // through this join.
        assert_eq!(
            u.wave_death.is_some(),
            !u.wave_pins.is_empty(),
            "{name}: net {} wave_death/wave_pins presence mismatch",
            u.net.0
        );
        let nopath = u
            .failed
            .iter()
            .filter(|(_, k)| *k == FailKind::NoPath)
            .count();
        let paired = nopath > 0 && u.blockers.len() == nopath;
        for pp in &pn.pins {
            if !matches!(
                pp.cause,
                RootCause::NegWave
                    | RootCause::NegWaveObsFrontier
                    | RootCause::NegWaveUnattributed
            ) {
                continue;
            }
            cx.pins += 1;
            let rec = census.pins.get(&pp.pin);
            if rec.is_none() {
                cx.missing += 1;
            }
            if let Some(rec) = rec {
                assert!(
                    rec.hard,
                    "{name}: {} last attempt was not the hard iter",
                    pp.pin.0
                );
                assert_eq!(
                    rec.iter, r.iterations,
                    "{name}: {} iter={} iterations={}",
                    pp.pin.0, rec.iter, r.iterations
                );
                assert!(
                    matches!(
                        rec.outcome,
                        AttachPinOutcome::NotAttempted(AttachAbsent::PreAttachFailure)
                    ),
                    "{name}: {} outcome {:?}",
                    pp.pin.0,
                    rec.outcome
                );
                // Bitmask consistency (`tests.md`): the final
                // attempt folded, the final outcome was
                // `PreAttachFailure`, and the fail mask is a
                // subset of the attempt mask.
                let ib = rec.iter - 1;
                assert_eq!(
                    rec.attempt_iters >> ib & 1,
                    1,
                    "{name}: {} attempt_iters missing the final-iter bit",
                    pp.pin.0
                );
                assert_eq!(
                    rec.pre_attach_fail_iters >> ib & 1,
                    1,
                    "{name}: {} pre_attach_fail_iters missing the final-iter bit",
                    pp.pin.0
                );
                assert_eq!(
                    rec.pre_attach_fail_iters & !rec.attempt_iters,
                    0,
                    "{name}: {} pre_attach_fail_iters not a subset of attempt_iters",
                    pp.pin.0
                );
            }
            let diag = u.wave_pins.iter().find(|d| d.pin == pp.pin);
            if diag.is_none() {
                cx.diag_missing += 1;
            }
            match u.wave_death.as_ref().map(|d| d.kind) {
                Some(WaveDeathKind::Exhausted) => cx.death_exhausted += 1,
                Some(WaveDeathKind::BacktrackOverflow) => cx.death_backtrack += 1,
                None => cx.death_none += 1,
            }
            // The two wall reads (`model.md` §4): the pin-adjacent
            // `wave_evidence` and the component-level
            // `PocketWall.wall` — both always recorded; §5 reads
            // the union.
            let pinwall = pp.wave_evidence;
            let pocketwall = match diag.map(|d| d.pocket) {
                Some(p) if p != u32::MAX => {
                    let pw = u.wave_death.as_ref().and_then(|d| {
                        d.pocket_walls.iter().find(|w| w.component == p)
                    });
                    assert!(
                        pw.is_some(),
                        "{name}: net {} pin {} pocket {} has no PocketWall",
                        u.net.0,
                        pp.pin.0,
                        p
                    );
                    pw.and_then(|w| w.wall)
                }
                _ => None,
            };
            match pinwall {
                Some(b) => cx.pinwall_kind[b.kind as usize] += 1,
                None => cx.pinwall_none += 1,
            }
            if !paired {
                cx.pinwall_unpaired += 1;
            }
            match pocketwall {
                Some(b) => cx.pocketwall_kind[b.kind as usize] += 1,
                None => cx.pocketwall_none += 1,
            }
            let walls = [pinwall, pocketwall];
            // Kind-2 wall owners are committed at exit — an
            // uncommitted one holds no marks and cannot wall
            // (`tests.md`); a violation is a census anomaly.
            for w in walls.into_iter().flatten() {
                if w.kind == 2
                    && let Some(o) = w.owner
                {
                    assert!(
                        routed.contains(&o.0),
                        "{name}: net {} pin {} kind-2 wall owner {} is not committed",
                        u.net.0,
                        pp.pin.0,
                        o.0
                    );
                }
            }
            // §5 coverage: per wall owner, membership in U_ext /
            // U_surv / U_att. `covered` = in any of the three.
            let covered = |o: u32| -> bool {
                ext_owners.contains_key(&o)
                    || surviving.is_some_and(|m| m.contains_key(&NetId(o)))
                    || attach_universe.contains(&o)
            };
            let cover = |o: u32| -> (bool, bool, bool, u8, Option<WallClass>) {
                let e = ext_owners.get(&o);
                let s = surviving.and_then(|m| m.get(&NetId(o))).copied();
                (
                    e.is_some(),
                    e.is_some_and(|e| e.attach),
                    e.is_some_and(|e| e.wave),
                    e.map_or(0, |e| e.rank),
                    s,
                )
            };
            let mut owners: BTreeSet<u32> = BTreeSet::new();
            for b in walls.into_iter().flatten() {
                if let Some(o) = b.owner {
                    owners.insert(o.0);
                }
            }
            all_wall_owners.extend(owners.iter().copied());
            let mut hit = 0usize;
            let mut hit_attach = 0usize;
            let mut hit_wave = 0usize;
            let mut best_rank = 0u8;
            let mut surv_n = 0usize;
            let mut surv_classes: BTreeSet<WallClass> = BTreeSet::new();
            let mut att_only_n = 0usize;
            let mut covered_any = false;
            for &o in &owners {
                let (in_ext, ea, ew, rank, s) = cover(o);
                let in_att = attach_universe.contains(&o);
                if in_ext || s.is_some() || in_att {
                    covered_any = true;
                }
                if in_ext {
                    hit += 1;
                    best_rank = best_rank.max(rank);
                    if ea {
                        hit_attach += 1;
                    }
                    if ew {
                        hit_wave += 1;
                    }
                }
                if let Some(sc) = s {
                    surv_n += 1;
                    surv_classes.insert(sc);
                }
                if in_att && !in_ext && s.is_none() {
                    att_only_n += 1;
                }
            }
            if hit > 0 {
                cx.ext_hit += 1;
            }
            if hit_attach > 0 {
                cx.ext_attach += 1;
            }
            if hit_wave > 0 {
                cx.ext_wave += 1;
            }
            if surv_n > 0 {
                cx.ext_surv += 1;
            }
            if att_only_n > 0 {
                cx.ext_att_only += 1;
            }
            if !covered_any {
                cx.ext_miss += 1;
            }
            // §5 first-match-wins over the kind-2 walls: an
            // uncovered kind-2 owner is rip-up-able; a covered
            // one means iterations ran out (`window_exhausted`);
            // no kind-2 wall at all leaves only immovable kinds
            // (`pocket_geometric`) or nothing (`unattributed`).
            let mut k2_uncov = false;
            let mut k2_cov = false;
            let mut read_uncov = [false; 2];
            for (ri, w) in walls.into_iter().enumerate() {
                let Some(b) = w else { continue };
                if b.kind != 2 {
                    continue;
                }
                let Some(o) = b.owner else { continue };
                if covered(o.0) {
                    k2_cov = true;
                } else {
                    k2_uncov = true;
                    read_uncov[ri] = true;
                }
            }
            let wv: Vec<WaveBlocker> = walls.into_iter().flatten().collect();
            let class_idx = if k2_uncov {
                0
            } else if k2_cov {
                1
            } else if !wv.is_empty() {
                2
            } else {
                3
            };
            match class_idx {
                0 => cx.class_ripupable += 1,
                1 => cx.class_window_exhausted += 1,
                2 => cx.class_pocket_geometric += 1,
                _ => cx.class_unattributed += 1,
            }
            cx.cause_class.entry(pp.cause.name()).or_default()[class_idx] += 1;
            // Sub-axes for the decision gate.
            if class_idx == 0 {
                match (read_uncov[0], read_uncov[1]) {
                    (true, true) => cx.ripup_src_both += 1,
                    (true, false) => cx.ripup_src_pinwall += 1,
                    (false, true) => cx.ripup_src_pocketwall += 1,
                    (false, false) => {}
                }
            }
            if class_idx == 1 {
                // Coverage source, single label by precedence
                // ext > surv > att_only over the pin's kind-2
                // owners; `multi` counts pins whose kind-2 owners
                // span ≥2 distinct universes.
                let mut touched = 0u8;
                let mut has_ext = false;
                let mut has_surv = false;
                let mut w4cov = false;
                for b in wv.iter().filter(|b| b.kind == 2) {
                    let Some(o) = b.owner else { continue };
                    let (in_ext, _, _, _, s) = cover(o.0);
                    let in_att = attach_universe.contains(&o.0);
                    if in_ext {
                        has_ext = true;
                        touched |= 1;
                    }
                    if s.is_some() {
                        has_surv = true;
                        touched |= 2;
                    }
                    if in_att {
                        touched |= 4;
                    }
                    if w4_owners.contains(&o.0) {
                        w4cov = true;
                    }
                }
                if has_ext {
                    cx.wex_cov_ext += 1;
                } else if has_surv {
                    cx.wex_cov_surv += 1;
                } else {
                    cx.wex_cov_att_only += 1;
                }
                if touched.count_ones() >= 2 {
                    cx.wex_multi += 1;
                }
                if w4cov {
                    cx.wex_w4cov += 1;
                } else {
                    cx.wex_w4uncov += 1;
                }
            }
            // Post-window attempt status vs the last fired
            // window's granted range.
            let (mut in_win, mut post_win, mut died_win, mut died_post) =
                (false, false, false, false);
            match (last_win, rec) {
                (Some((f, s)), Some(rec)) => {
                    let granted = ((1u128 << (s as u128 + 1)) - 1) << f as u128;
                    let beyond = u128::MAX << (f as u128 + s as u128 + 1);
                    let am = rec.attempt_iters as u128;
                    let pm = rec.pre_attach_fail_iters as u128;
                    in_win = am & granted != 0;
                    post_win = am & beyond != 0;
                    died_win = pm & granted != 0;
                    died_post = pm & beyond != 0;
                    if in_win {
                        cx.att_in_win += 1;
                    }
                    if post_win {
                        cx.att_post_win += 1;
                    }
                    if died_win {
                        cx.att_died_win += 1;
                    }
                    if died_post {
                        cx.att_died_post += 1;
                    }
                }
                (None, _) => cx.att_winless += 1,
                _ => {}
            }
            // Per-pin line.
            let death = u
                .wave_death
                .as_ref()
                .map(|d| match d.kind {
                    WaveDeathKind::Exhausted => "exhausted",
                    WaveDeathKind::BacktrackOverflow => "backtrack",
                })
                .unwrap_or("none");
            let bucket = diag
                .map(|d| WP_BUCKETS[wave_pin_bucket(d)])
                .unwrap_or("missing");
            let hops = diag
                .map(|d| {
                    if d.wall_hops == u32::MAX {
                        "none".to_string()
                    } else {
                        d.wall_hops.to_string()
                    }
                })
                .unwrap_or_else(|| "missing".to_string());
            let pocket = diag
                .map(|d| {
                    if d.pocket == u32::MAX {
                        "none".to_string()
                    } else {
                        d.pocket.to_string()
                    }
                })
                .unwrap_or_else(|| "missing".to_string());
            let primary = pinwall.or(pocketwall);
            let ext_tag = if hit > 0 {
                let src = match (hit_attach > 0, hit_wave > 0) {
                    (true, true) => "AW",
                    (true, false) => "A",
                    (false, true) => "W",
                    (false, false) => "?",
                };
                format!(
                    "hit{src}:{}",
                    match best_rank {
                        2 => "m",
                        1 => "r",
                        _ => "f",
                    }
                )
            } else if !surv_classes.is_empty() {
                format!(
                    "surv:{}",
                    surv_classes
                        .iter()
                        .map(|c| WALL_CLASSES[wall_class_idx(*c)])
                        .collect::<Vec<_>>()
                        .join("+")
                )
            } else if att_only_n > 0 {
                "att".to_string()
            } else {
                "none".to_string()
            };
            let att_tag = match last_win {
                None => "winless".to_string(),
                Some(_) => {
                    let mut t = Vec::new();
                    if in_win {
                        t.push("in");
                    }
                    if post_win {
                        t.push("post");
                    }
                    if died_win {
                        t.push("died");
                    }
                    if died_post {
                        t.push("dpost");
                    }
                    if t.is_empty() {
                        "-".to_string()
                    } else {
                        t.join("+")
                    }
                }
            };
            println!(
                "{name}: NW| pin {} net={} cause={} paired={} death={} bucket={} \
                 hops={} pocket={} pinwall={} pocketwall={} primary={} ext={} att={} class={}",
                pin_label(db, pp.pin),
                net_name(db, pn.net),
                pp.cause.name(),
                u8::from(paired),
                death,
                bucket,
                hops,
                pocket,
                nw_wall(db, pinwall),
                nw_wall(db, pocketwall),
                nw_wall(db, primary),
                ext_tag,
                att_tag,
                [
                    "ripupable",
                    "window_exhausted",
                    "pocket_geometric",
                    "unattributed",
                ][class_idx]
            );
        }
    }
    if let Some(s) = surviving {
        for &o in &all_wall_owners {
            if let Some(wc) = s.get(&NetId(o)) {
                cx.walls[wall_class_idx(*wc)] += 1;
            }
        }
    }
    let class_counts = rep.class_counts();
    assert_eq!(
        cx.pins,
        class_counts["neg_wave"]
            + class_counts["neg_wave_obs_frontier"]
            + class_counts["neg_wave_unattributed"],
        "{name}: NW| pins must equal the neg_wave* class counts summed"
    );
    assert_eq!(cx.missing, 0, "{name}: neg_wave* pins missing census records");
    assert_eq!(cx.diag_missing, 0, "{name}: neg_wave* pins missing WavePinDiag");
    assert_eq!(cx.death_none, 0, "{name}: neg_wave* pins with wave_death=None");
    assert_eq!(
        cx.class_ripupable + cx.class_window_exhausted + cx.class_pocket_geometric
            + cx.class_unattributed,
        cx.pins,
        "{name}: NW| classification must be total"
    );

    println!(
        "{name}: NW| pins={} missing={} diag_missing={} death_none={}",
        cx.pins, cx.missing, cx.diag_missing, cx.death_none
    );
    println!(
        "{name}: NW| death exhausted={} backtrack={} none={}",
        cx.death_exhausted, cx.death_backtrack, cx.death_none
    );
    println!(
        "{name}: NW| pinwall k0={} k1={} k2={} k3={} none={} unpaired={}",
        cx.pinwall_kind[0],
        cx.pinwall_kind[1],
        cx.pinwall_kind[2],
        cx.pinwall_kind[3],
        cx.pinwall_none,
        cx.pinwall_unpaired
    );
    println!(
        "{name}: NW| pocketwall k0={} k1={} k2={} k3={} none={}",
        cx.pocketwall_kind[0],
        cx.pocketwall_kind[1],
        cx.pocketwall_kind[2],
        cx.pocketwall_kind[3],
        cx.pocketwall_none
    );
    println!(
        "{name}: NW| ext hit={} attach={} wave={} surv={} att_only={} miss={}",
        cx.ext_hit, cx.ext_attach, cx.ext_wave, cx.ext_surv, cx.ext_att_only, cx.ext_miss
    );
    println!(
        "{name}: NW| walls ext_moved={} ext_recommitted={} ext_failed={} window_new={} \
         window_recommit={} standing={}",
        cx.walls[0], cx.walls[1], cx.walls[2], cx.walls[3], cx.walls[4], cx.walls[5]
    );
    println!(
        "{name}: NW| att in_win={} post_win={} died_win={} died_post={} winless={}",
        cx.att_in_win, cx.att_post_win, cx.att_died_win, cx.att_died_post, cx.att_winless
    );
    println!(
        "{name}: NW| class ripupable={} window_exhausted={} pocket_geometric={} unattributed={}",
        cx.class_ripupable, cx.class_window_exhausted, cx.class_pocket_geometric,
        cx.class_unattributed
    );
    for cause in ["neg_wave", "neg_wave_obs_frontier", "neg_wave_unattributed"] {
        let c = cx.cause_class.get(cause).copied().unwrap_or_default();
        println!(
            "{name}: NW| class {cause} ripupable={} window_exhausted={} pocket_geometric={} \
             unattributed={}",
            c[0], c[1], c[2], c[3]
        );
    }
    println!(
        "{name}: NW| ripup src pinwall={} pocketwall={} both={}",
        cx.ripup_src_pinwall, cx.ripup_src_pocketwall, cx.ripup_src_both
    );
    println!(
        "{name}: NW| wex cov ext={} surv={} att_only={} multi={}",
        cx.wex_cov_ext, cx.wex_cov_surv, cx.wex_cov_att_only, cx.wex_multi
    );
    println!(
        "{name}: NW| wex w4cov={} w4uncov={}",
        cx.wex_w4cov, cx.wex_w4uncov
    );
    println!(
        "{name}: NW| w4 attach={} wave={} owners={}",
        cx.w4_attach, cx.w4_wave, cx.w4_owners
    );
    cx
}

/// `drt-neg-attach-residual` Phase A aggregates — the `AR|` census's
/// literal-pinning surface (`design/model.md` §4–§5).
#[derive(Clone, Debug, Default)]
struct AttachResidual {
    /// `neg_attach_stub` pins found in `census.pins` — asserted equal
    /// to the `("neg_attach_stub","empty")` crosstab cell by callers.
    pins: usize,
    /// Residual pins missing a census record (expected 0 — asserted).
    missing: usize,
    /// Per-pin dominant last-call `AttachSkips` token histogram —
    /// `counts()` field order, first-maximum wins ties.
    skip_hist: BTreeMap<&'static str, usize>,
    /// `offer_dominant_class` histogram — the six-class precedence.
    offer_hist: BTreeMap<&'static str, usize>,
    /// Extension-universe read: `hit` = the pin's wall-capable
    /// blocker owners intersect a fired window's re-queue set;
    /// `attach` = ≥1 intersecting owner carried `attach_src`,
    /// `wave` = hit but every intersecting owner is `wave_src`-only,
    /// `miss` = no intersection. `moved`/`recommitted`/`failed` are
    /// the collapsed best `ExtOutcome` over intersecting owners
    /// (`Moved` > `Recommitted` > `FailedReroute`).
    ext_hit: usize,
    ext_attach: usize,
    ext_wave: usize,
    ext_miss: usize,
    ext_moved: usize,
    ext_recommitted: usize,
    ext_failed: usize,
    /// `blockers ∩ surviving_walls` `WallClass` pair multiset plus
    /// the pins carrying ≥1 surviving wall.
    wall_pairs: [usize; 6],
    wall_pins: usize,
    /// §5 classes — first-match-wins retryable / structural /
    /// migrant; the unnamed tail (foreign offers with no
    /// committed-`Net` wall and no clean miss) lands structural.
    class_retryable: usize,
    class_structural: usize,
    class_migrant: usize,
    /// `first_attach_iter` histogram over migrant pins.
    migrant_iters: BTreeMap<u32, usize>,
    /// Pins with each trajectory counter > 0 — the prov-capable
    /// read the decision gate's deferred-retry arm needs.
    traj_prov: usize,
    traj_refused: usize,
    traj_clean: usize,
    traj_notatt: usize,
    traj_pre_fail: usize,
    /// Retryable sub-axes for the gate: `clean_miss`-dominant pins
    /// and `foreign`-dominant pins with an in-tree committed-`Net`
    /// wall (`blk_net > 0`); `ext_miss` = retryable pins whose
    /// blocker owners never entered any window's re-queue universe,
    /// `foreign_ext_miss` the same restricted to the foreign arm —
    /// the D3 input (walls that never got a rip-up chance).
    retry_clean_miss: usize,
    retry_foreign_blknet: usize,
    retry_ext_miss: usize,
    retry_foreign_ext_miss: usize,
}

/// Attach-side residual census (`drt-neg-attach-residual` Phase A):
/// for every probe pin classified `neg_attach_stub`, joins the
/// real-run `AttachPinRecord` (last-attempt outcome, skip histogram,
/// offer classes, trajectory counters, the two Phase-A timing
/// fields), the pin's wall-capable blocker owners
/// (`AttachCensus.blockers`), and the `blocker_ext` window report —
/// then applies the `design/model.md` §5 first-match-wins
/// classification. Prints `AR|` aggregate lines plus one `AR| pin`
/// line per residual pin; observational only, nothing on the route
/// path reads it.
fn attach_residual_census(
    name: &str,
    db: &DesignDb,
    rep: &ProbeReport,
    r: &RouteDb,
    census: &AttachCensus,
) -> AttachResidual {
    let mut cx = AttachResidual::default();
    // Extension-universe owner table (`model.md` §4): an owner enters
    // when a fired window named it via `attach_src` or `wave_src`;
    // its episode outcome collapses per owner at
    // `Moved > Recommitted > FailedReroute` precedence.
    #[derive(Clone, Copy, Default)]
    struct ExtOwner {
        attach: bool,
        wave: bool,
        rank: u8,
    }
    let mut ext_owners: BTreeMap<u32, ExtOwner> = BTreeMap::new();
    if let Some(ext) = &r.blocker_ext {
        for w in &ext.windows {
            for o in &w.owners {
                if !(o.attach_src || o.wave_src) {
                    continue;
                }
                let ent = ext_owners.entry(o.net.0).or_default();
                ent.attach |= o.attach_src;
                ent.wave |= o.wave_src;
                ent.rank = ent.rank.max(match o.outcome {
                    ExtOutcome::FailedReroute => 0,
                    ExtOutcome::Recommitted => 1,
                    ExtOutcome::Moved => 2,
                });
            }
        }
    }
    let first_fired = r
        .blocker_ext
        .as_ref()
        .and_then(|e| e.windows.first())
        .map(|w| w.fired_iter);
    let surviving = r
        .blocker_ext
        .as_ref()
        .map(|e| &e.surviving_walls);
    for pn in &rep.nets {
        for pp in &pn.pins {
            if pp.cause != RootCause::NegAttachStub {
                continue;
            }
            let Some(rec) = census.pins.get(&pp.pin) else {
                cx.missing += 1;
                continue;
            };
            cx.pins += 1;
            assert!(
                rec.hard,
                "{name}: {} residual record's last attempt was not hard",
                pp.pin.0
            );
            assert!(
                matches!(rec.outcome, AttachPinOutcome::Refused(_)),
                "{name}: {} residual outcome {:?}",
                pp.pin.0,
                rec.outcome
            );
            assert!(
                rec.first_attach_iter > 0 && rec.first_attach_iter <= rec.iter,
                "{name}: {} first_attach_iter={} iter={}",
                pp.pin.0,
                rec.first_attach_iter,
                rec.iter
            );
            assert!(
                rec.n_pre_attach_fail <= rec.n_notatt,
                "{name}: {} n_pre_attach_fail={} n_notatt={}",
                pp.pin.0,
                rec.n_pre_attach_fail,
                rec.n_notatt
            );
            let skips = match rec.outcome {
                AttachPinOutcome::Refused(AttachRefusal::RejectExhausted { skips })
                | AttachPinOutcome::Refused(AttachRefusal::Empty { skips }) => skips,
                _ => unreachable!("residual outcome asserted Refused"),
            };
            // `skip_dom`: argmax over `counts()` — fixed field order is
            // the tie-break (first maximum wins); every residual
            // record is `Empty` and must carry a nonempty histogram.
            let mut skip_dom = None;
            let mut skip_best = 0u32;
            for (tok, n) in skips.counts() {
                if n > skip_best {
                    skip_best = n;
                    skip_dom = Some(tok);
                }
            }
            let skip_dom = skip_dom.unwrap_or_else(|| {
                panic!("{name}: {} Refused with an empty skip histogram", pp.pin.0)
            });
            *cx.skip_hist.entry(skip_dom).or_default() += 1;
            let offer_cls = offer_dominant_class(rec);
            *cx.offer_hist.entry(offer_cls).or_default() += 1;
            // Extension-universe intersection + surviving-wall
            // multiset over the pin's wall-capable blocker owners.
            let mut hit_owners = 0usize;
            let mut hit_attach = 0usize;
            let mut hit_wave = 0usize;
            let mut best_rank = 0u8;
            let mut pin_walls = [0usize; 6];
            if let Some(owners) = census.blockers.get(&pp.pin) {
                for &o in owners {
                    if let Some(eo) = ext_owners.get(&o) {
                        hit_owners += 1;
                        if eo.attach {
                            hit_attach += 1;
                        } else {
                            hit_wave += 1;
                        }
                        best_rank = best_rank.max(eo.rank);
                    }
                    if let Some(walls) = surviving
                        && let Some(wc) = walls.get(&NetId(o))
                    {
                        pin_walls[wall_class_idx(*wc)] += 1;
                    }
                }
            }
            // `model.md` §5 — first match wins. The final `else` is
            // the structural tail the precedence leaves unnamed: a
            // `foreign`-dominant pin whose in-tree walls are all
            // `Pin`-owned or whose foreign offers sit out-of-tree
            // (`blk_net == 0`) has no rip-up-movable wall and no
            // clean miss — nothing a bounded mechanism reaches.
            let migrant = first_fired
                .is_some_and(|f| rec.first_attach_iter > f && rec.n_pre_attach_fail > 0);
            let class = if migrant {
                "migrant"
            } else if !matches!(skip_dom, "not_in_tree" | "foreign_gate_off")
                || matches!(offer_cls, "immovable" | "none" | "no_offers" | "clean_tree")
                || matches!(
                    rec.outcome,
                    AttachPinOutcome::Refused(AttachRefusal::RejectExhausted { .. })
                )
            {
                "structural"
            } else if rec.offer_clean_miss > 0 || (rec.offer_foreign > 0 && rec.blk_net > 0) {
                "retryable"
            } else {
                "structural"
            };
            match class {
                "retryable" => cx.class_retryable += 1,
                "structural" => cx.class_structural += 1,
                _ => cx.class_migrant += 1,
            }
            if migrant {
                *cx.migrant_iters.entry(rec.first_attach_iter).or_default() += 1;
            }
            if rec.n_prov > 0 {
                cx.traj_prov += 1;
            }
            if rec.n_refused > 0 {
                cx.traj_refused += 1;
            }
            if rec.n_clean > 0 {
                cx.traj_clean += 1;
            }
            if rec.n_notatt > 0 {
                cx.traj_notatt += 1;
            }
            if rec.n_pre_attach_fail > 0 {
                cx.traj_pre_fail += 1;
            }
            if hit_owners > 0 {
                cx.ext_hit += 1;
                if hit_attach > 0 {
                    cx.ext_attach += 1;
                } else {
                    cx.ext_wave += 1;
                }
                match best_rank {
                    2 => cx.ext_moved += 1,
                    1 => cx.ext_recommitted += 1,
                    _ => cx.ext_failed += 1,
                }
            } else {
                cx.ext_miss += 1;
            }
            if pin_walls.iter().any(|&n| n > 0) {
                cx.wall_pins += 1;
            }
            for (i, &n) in pin_walls.iter().enumerate() {
                cx.wall_pairs[i] += n;
            }
            if class == "retryable" {
                match offer_cls {
                    "clean_miss" => cx.retry_clean_miss += 1,
                    "foreign" => {
                        cx.retry_foreign_blknet += 1;
                        if hit_owners == 0 {
                            cx.retry_foreign_ext_miss += 1;
                        }
                    }
                    _ => {}
                }
                if hit_owners == 0 {
                    cx.retry_ext_miss += 1;
                }
            }
            let ext_tag = if hit_owners == 0 {
                "miss".to_string()
            } else {
                let o = match best_rank {
                    2 => "m",
                    1 => "r",
                    _ => "f",
                };
                format!("hit{hit_attach}/{hit_wave}/{o}")
            };
            let wall_tag = if pin_walls.iter().all(|&n| n == 0) {
                "-".to_string()
            } else {
                WALL_CLASSES
                    .iter()
                    .zip(pin_walls.iter())
                    .filter(|(_, n)| **n > 0)
                    .map(|(c, &n)| format!("{c}:{n}"))
                    .collect::<Vec<_>>()
                    .join("+")
            };
            println!(
                "{name}: AR| pin {} net={} skip={} offer={} ext={} walls={} fai={} paf={} class={}",
                pin_label(db, pp.pin),
                net_name(db, pn.net),
                skip_dom,
                offer_cls,
                ext_tag,
                wall_tag,
                rec.first_attach_iter,
                rec.n_pre_attach_fail,
                class
            );
        }
    }
    assert_eq!(
        cx.missing, 0,
        "{name}: neg_attach_stub pins missing attach census records"
    );
    assert_eq!(
        cx.class_retryable + cx.class_structural + cx.class_migrant,
        cx.pins,
        "{name}: AR| classification must be total over the residual pins"
    );

    println!("{name}: AR| pins={} missing={}", cx.pins, cx.missing);
    let skip_order: Vec<&'static str> =
        AttachSkips::default().counts().map(|(t, _)| t).collect();
    for tok in skip_order {
        println!(
            "{name}: AR| skip {tok}={}",
            cx.skip_hist.get(tok).copied().unwrap_or(0)
        );
    }
    for tok in [
        "clean_miss",
        "foreign",
        "immovable",
        "none",
        "clean_tree",
        "no_offers",
    ] {
        println!(
            "{name}: AR| offer {tok}={}",
            cx.offer_hist.get(tok).copied().unwrap_or(0)
        );
    }
    println!(
        "{name}: AR| ext hit={} attach={} wave={} miss={} moved={} recommitted={} failed={}",
        cx.ext_hit,
        cx.ext_attach,
        cx.ext_wave,
        cx.ext_miss,
        cx.ext_moved,
        cx.ext_recommitted,
        cx.ext_failed
    );
    println!(
        "{name}: AR| walls ext_moved={} ext_recommitted={} ext_failed={} window_new={} \
         window_recommit={} standing={} pins={}",
        cx.wall_pairs[0],
        cx.wall_pairs[1],
        cx.wall_pairs[2],
        cx.wall_pairs[3],
        cx.wall_pairs[4],
        cx.wall_pairs[5],
        cx.wall_pins
    );
    println!(
        "{name}: AR| class retryable={} structural={} migrant={}",
        cx.class_retryable, cx.class_structural, cx.class_migrant
    );
    let iters = cx
        .migrant_iters
        .iter()
        .map(|(i, n)| format!("{i}={n}"))
        .collect::<Vec<_>>()
        .join(" ");
    println!(
        "{name}: AR| migrant first_attach_iter {}",
        if iters.is_empty() { "none".to_string() } else { iters }
    );
    println!(
        "{name}: AR| traj prov={} refused={} clean={} notatt={} pre_fail={}",
        cx.traj_prov, cx.traj_refused, cx.traj_clean, cx.traj_notatt, cx.traj_pre_fail
    );
    println!(
        "{name}: AR| retry clean_miss={} foreign_blknet={} foreign_ext_miss={} ext_miss={}",
        cx.retry_clean_miss,
        cx.retry_foreign_blknet,
        cx.retry_foreign_ext_miss,
        cx.retry_ext_miss
    );
    cx
}

fn probe_find<'a>(
    rep: &'a ProbeReport,
    db: &DesignDb,
    net: &str,
    pin: &str,
) -> &'a ProbePin {
    rep.nets
        .iter()
        .find(|n| net_name(db, n.net) == net)
        .and_then(|n| n.pins.iter().find(|p| pin_label(db, p.pin) == pin))
        .unwrap_or_else(|| panic!("probe pin {net}/{pin} missing"))
}

/// gcd's final unrouted population decomposes exactly once per pin;
/// the counts transcribe into `docs/results.md`.
#[test]
fn test_unrouted_probe_gcd() {
    let leg = gcd_leg();
    let (db, tech, tracks, join, vias, r) = (
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        &leg.vias,
        &leg.route,
    );
    let rep = probe_unrouted(db, tech, tracks, join, LOADED_OPTS, vias, r, 0, leg.cfg.wave_steer, leg.cfg.attach_block_price, leg.cfg.steer_surcharge, leg.cfg.displacer());
    probe_report_lines("gcd", &rep, db);
    assert_probe_coverage(&rep, db, r);
    // `drt-neg-wave-residual`: the blocker extension is
    // displacer-only — the default rip-up posture never fires it.
    assert!(leg.route.blocker_ext.is_none());
    let xt = attach_crosstab_lines("gcd", &rep, &leg.attach);
    let ar = attach_residual_census("gcd", db, &rep, &leg.route, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "gcd: AR| census must cover exactly the neg_attach_stub cell"
    );
    // The measured attach-side decomposition on the steered default
    // route (`gcd.drt.wave-steer-bounded.bg.log`, transcribed into
    // `docs/results.md`): every `neg_attach_stub` pin's last attempt
    // is the hard iteration, where `prov_enabled` is false — its
    // pooled candidates die on the foreign gate (`foreign_gate_off`)
    // or never enter the tree (`not_in_tree`), with zero
    // `Reject`/`Immovable` consumes on the absorbing call
    // (`tried`/`immovable` both 0). The wave and geom deaths never
    // reached extraction → `not_attempted_pre_attach`.
    assert_eq!(xt.cells.len(), 3, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 40);
    assert_eq!(xt.cells[&("neg_wave", "not_attempted_pre_attach")], 40);
    assert_eq!(xt.cells[&("geom_pocket", "not_attempted_pre_attach")], 4);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")], 76);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "not_in_tree")], 244);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    // The measured decomposition on the steered default —
    // `docs/results.md` transcribes the same counts: 70 unrouted nets
    // / 84 failed pins (steering moved 10 nets off the unrouted
    // census vs the pre-flip OFF 80/93), all negotiation (the
    // `stub_outside_cover`-backed attach stubs and the `Net`/`Pin`-
    // evidenced wave deaths); no guide-absent io-only catch-alls.
    // The attach-refusal census (`AttachCensus` + `attach_crosstab`,
    // asserted below) attributes each `neg_attach_stub` pin's
    // real-run refusal — `docs/results.md`.
    assert_eq!(rep.nets.len(), 70);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 84);
    assert_eq!(rep.unguided.len(), 0, "{:?}", rep.unguided);
    // `unguided` joins the golden `ours_router.unguided` by name
    // (gcd's golden list is empty).
    let golden_unguided: BTreeSet<String> =
        j_arr(&load_ours_ref("gcd")["ours_router"]["unguided"], "ours_router.unguided")
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
    assert_eq!(
        rep.unguided.iter().map(|&n| net_name(db, n)).collect::<BTreeSet<String>>(),
        golden_unguided
    );
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 40);
    assert_eq!(class_counts["neg_wave"], 40);
    assert_eq!(class_counts["geom_pocket"], 4);
    // Output-unchanged by construction, pinned anyway — the probe ran
    // against `&RouteDb` and cannot move the digest.
    assert_eq!(route_digest(&leg.route), GCD_ROUTE_DIGEST);
}

/// Ignored (measurement): the root-cause probe on the *steered* gcd
/// route — now identical to `test_unrouted_probe_gcd`'s route since
/// `drt-wave-steer-default` made steering the shipped default;
/// `steer_leg_for` delegates to `leg_for`. Kept as the measurement
/// leg `docs/results.md` entries cite — run both steer filters in
/// ONE `cargo test` invocation so the shared `OnceLock` resolves
/// once. Prints the class decomposition for the
/// `neg_wave`/`neg_attach_stub` share delta the measurement card
/// reads; this is a release leg.
#[test]
#[ignore]
fn test_unrouted_probe_gcd_steer() {
    let leg = steer_leg_for("gcd");
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.route,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    probe_report_lines("gcd-steer", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, &leg.route);
    attach_crosstab_lines("gcd-steer", &rep, &leg.attach);
}

/// The probe is a pure function of the same inputs — two runs on the
/// shared leg must land every pin in the same class.
#[test]
fn test_unrouted_probe_deterministic_gcd() {
    let leg = gcd_leg();
    let run = || {
        probe_unrouted(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &leg.route,
            0,
            leg.cfg.wave_steer,
            leg.cfg.attach_block_price,
            leg.cfg.steer_surcharge,
            leg.cfg.displacer(),
        )
    };
    let (a, b) = (run(), run());
    // `nets`/`unguided` compare by `PartialEq` — `elapsed` differs
    // between runs and is excluded by construction (it is wall time).
    assert_eq!(a.nets, b.nets, "probe decomposition must be deterministic");
    assert_eq!(a.unguided, b.unguided);
}

/// Arm B (`probe.md` §4): the `test_maze_pin_collision` fixture's
/// hard arm — io2's met1 port band is the only `Pin` mark on n1's
/// wave path. Dropping it must route n1, and the `(met1, Pin)` wave
/// postmortem lands u0/A in `neg_wave`.
#[test]
fn test_unrouted_probe_pin_collision() {
    let tech = maze_tech();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let comps = "COMPONENTS 2 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\nEND COMPONENTS\n";
    let db = maze_db_custom(&tech, comps, MAZE_PIN_TAIL);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    let n2_guide = "n2\n(\n0 0 5000 5000 met1\n0 0 5000 5000 met2\n)\n";
    let join = maze_guide(
        &db,
        &tech,
        &format!("n1\n(\n0 800 5000 1200 met1\n)\n{n2_guide}"),
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert_eq!(r.unrouted.len(), 1, "{:?}", r.unrouted);
    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
    probe_report_lines("pin_collision", &rep, &db);
    assert_probe_coverage(&rep, &db, &r);
    let p = probe_find(&rep, &db, "n1", "u0/A");
    assert_eq!(p.real_kind, FailKind::NoPath);
    assert_eq!(p.cause, RootCause::NegWave);
    // io2's port band is the `Pin` mark — its owner is n2.
    let n2 = (0..db.net_names.len() as u32)
        .map(NetId)
        .find(|&n| net_name(&db, n) == "n2")
        .expect("fixture net n2");
    assert_eq!(
        p.wave_evidence,
        Some(WaveBlocker {
            layer: 0,
            kind: 3,
            owner: Some(n2),
        }),
        "{:?}",
        p
    );
    assert!(
        rep.nets.iter().all(|n| n.probe_routed),
        "the probe must route n1 once the foreign Pin band is gone"
    );
}

/// Arm A: case 4 of `test_maze_cases` — n1's disjoint guide union
/// lands u0/A in `geom_disjoint`; u2/C's track-less rect lands in
/// `geom_off_track` with `region_escape` set.
#[test]
fn test_unrouted_probe_geom_disjoint() {
    let tech = maze_tech();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let db = maze_db(&tech, false);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    let join = maze_guide(
        &db,
        &tech,
        "n1\n(\n0 0 2000 2000 met1\n3500 500 4500 1500 met1\n)\nn3\n(\n0 0 5000 5000 met1\n)\n",
    );
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert_eq!(r.unrouted.len(), 2, "{:?}", r.unrouted);
    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
    probe_report_lines("geom_disjoint", &rep, &db);
    assert_probe_coverage(&rep, &db, &r);
    let p = probe_find(&rep, &db, "n1", "u0/A");
    assert_eq!(p.real_kind, FailKind::NoPath);
    assert_eq!(p.cause, RootCause::GeomDisjoint);
    let p = probe_find(&rep, &db, "n3", "u2/C");
    assert_eq!(p.real_kind, FailKind::Unattachable);
    assert_eq!(p.cause, RootCause::GeomOffTrack);
    assert!(p.region_escape, "the off-track pin must escape the region");
}

/// Arm C — inject `CELLD`'s OBS seal over u2/C's only attach window,
/// confirm the `geom_obs_sealed` classification, and revert to the
/// `CELLE` baseline which routes clean. The exact class is asserted
/// on the rescan evidence (host-open confinement admits one
/// candidate; its stub dies on the `Obs` mark).
#[test]
fn test_unrouted_probe_geom_obs_sealed() {
    let tech = maze_tech_seal();
    let cfg = MazeConfig {
        wave_steer: false,
        ..MazeConfig::default()
    };
    let comps = |mac: &str| {
        format!(
            "COMPONENTS 3 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\n- u2 {mac} + PLACED ( 1400 800 ) N ;\nEND COMPONENTS\n"
        )
    };
    let guide = "n3\n(\n0 0 5000 5000 met1\n)\n";

    // Baseline — the same pin geometry with no OBS routes.
    let db = maze_db_custom(&tech, &comps("CELLE"), MAZE_DEF_TAIL);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    let join = maze_guide(&db, &tech, guide);
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert!(r.unrouted.is_empty(), "{:?}", r.unrouted);

    // Injected — the OBS seal makes u2/C `Unattachable`, and the
    // probe's rescan lands it in `geom_obs_sealed` (covered line,
    // every admitted candidate's stub refused by `Obs`).
    let db = maze_db_custom(&tech, &comps("CELLD"), MAZE_DEF_TAIL);
    let tracks = layer_tracks(&db, &tech);
    let vias = via_table(&tech, &db).unwrap();
    let join = maze_guide(&db, &tech, guide);
    let r = route_nets(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &cfg);
    assert_eq!(r.unrouted.len(), 1, "{:?}", r.unrouted);
    let rep = probe_unrouted(&db, &tech, &tracks, &join, GRAPHS_OPTS, &vias, &r, 0, false, ATTACH_BLOCK_PRICE, SteerSurcharge::default(), cfg.displacer());
    probe_report_lines("geom_obs_sealed", &rep, &db);
    assert_probe_coverage(&rep, &db, &r);
    let p = probe_find(&rep, &db, "n3", "u2/C");
    assert_eq!(p.real_kind, FailKind::Unattachable);
    assert_eq!(p.cause, RootCause::GeomObsSealed);
    assert!(p.region_escape, "the sealed pin's strict set must be empty");
}

/// Ignored (runtime): the picorv32 probe re-attempts the steered
/// default route's 1,814 final-unrouted nets (`drt-wave-steer-default`
/// flipped `wave_steer` on; the pre-flip OFF leg measured 2,137 nets /
/// ~50 min total on this host — route leg ~46 min + probe ~3.8 min).
/// Run: `cargo test --release -p grus-eda-core --test drt
/// test_unrouted_probe_picorv32 -- --ignored --nocapture`.
///
/// The live census is 1,814 nets / 3,188 pins — steering moved 323
/// nets off the unrouted census vs the pre-flip OFF 2,137 / 3,489
/// (`picorv32.drt.closure-cost.cs.log`; digest `0x8d2f2d7cd8944174`).
/// `drt-attach-probes` had moved unrouted 1,731 → 2,137 before the
/// flip (attach/closure paints now emit probes, so overlapping attach
/// paint re-queues instead of committing); `drt-provisional-attach`
/// measured the identical decomposition before/after — **no
/// provisional attach committed** (route digest unchanged; the
/// `drt: attach` census reads `foreign_pooled=66 prov_painted=0
/// prov_rejected=0 prov_committed=0` over soft iters 1–7 —
/// foreign-carrying candidates pool but cleans always win the sort
/// on this design, `docs/results.md`). The attach-refusal census
/// (`AttachCensus` + `attach_crosstab`, asserted below) attributes
/// each unrouted pin's real-run attach outcome — cells and skip
/// sums literal-pinned from the steered CS leg — `docs/results.md`
/// `drt-attach-refusal-census` entry.
#[test]
#[ignore]
fn test_unrouted_probe_picorv32() {
    let leg = leg_for("picorv32");
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.route,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    probe_report_lines("picorv32", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, &leg.route);
    // `drt-neg-wave-residual`: the blocker extension is
    // displacer-only — the default rip-up posture never fires it.
    assert!(leg.route.blocker_ext.is_none());
    let xt = attach_crosstab_lines("picorv32", &rep, &leg.attach);
    let ar = attach_residual_census("picorv32", &leg.db, &rep, &leg.route, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "picorv32: AR| census must cover exactly the neg_attach_stub cell"
    );
    // The census cells and skip sums are literal-pinned from the
    // steered CS leg (`picorv32.drt.closure-cost.cs.log`,
    // `docs/results.md`) — a regression pin for future routing
    // changes, not a re-measurement (the leg is not re-run here).
    assert_eq!(xt.cells.len(), 6, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 1077);
    assert_eq!(xt.cells[&("neg_wave", "not_attempted_pre_attach")], 1477);
    assert_eq!(
        xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
        51
    );
    assert_eq!(
        xt.cells[&("neg_wave_unattributed", "not_attempted_pre_attach")],
        44
    );
    assert_eq!(
        xt.cells[&("geom_met3_bridge", "not_attempted_pre_attach")],
        466
    );
    assert_eq!(xt.cells[&("geom_pocket", "not_attempted_pre_attach")], 73);
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
        6528
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
        2088
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
        1076
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
        1077
    );
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    assert_eq!(rep.nets.len(), 1814);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 3188);
    // The met3-bridge anchor pinned as the union census (124 bridged
    // unions over the live unrouted set — steered; the pre-flip OFF
    // leg measured 136) separately from the class count (32 nets
    // carry `geom_met3_bridge` pins after the probe-rescue split —
    // 626 pins on bridged nets rescued to negotiation). The spec's
    // "43" was the union census of the 108-net v0.12.4 era;
    // lineage in `docs/results.md`.
    assert_eq!(
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).count(),
        124
    );
    assert_eq!(rep.net_counts()["geom_met3_bridge"], 32);
    // The measured decomposition — every named class pinned, zeros
    // included (a named class at 0 is evidence).
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 1077);
    assert_eq!(class_counts["neg_wave"], 1477);
    assert_eq!(class_counts["geom_met3_bridge"], 466);
    assert_eq!(class_counts["geom_pocket"], 73);
    assert_eq!(class_counts["neg_wave_obs_frontier"], 51);
    assert_eq!(class_counts["neg_wave_unattributed"], 44);
    assert_eq!(class_counts["neg_attach_port"], 0);
    assert_eq!(class_counts["geom_disjoint"], 0);
    assert_eq!(class_counts["geom_no_in_region"], 0);
    assert_eq!(class_counts["geom_obs_sealed"], 0);
    assert_eq!(class_counts["geom_off_track"], 0);
    // The guide-absent io-port population (67), joined by name to
    // the golden `ours_router.unguided` list.
    let golden_unguided: BTreeSet<String> =
        j_arr(&load_ours_ref("picorv32")["ours_router"]["unguided"], "ours_router.unguided")
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
    assert_eq!(
        rep.unguided.iter().map(|&n| net_name(&leg.db, n)).collect::<BTreeSet<String>>(),
        golden_unguided
    );
    assert_eq!(rep.unguided.len(), 67, "{:?}", rep.unguided);
}

/// Ignored (measurement): the root-cause probe on the *steered*
/// picorv32 route — identical to `test_unrouted_probe_picorv32`'s
/// route since `drt-wave-steer-default` made steering the shipped
/// default (`steer_leg_for` delegates to `leg_for`). Kept as the
/// measurement leg `docs/results.md` entries cite — run BOTH steer
/// filters in ONE `cargo test` invocation so the shared `OnceLock`
/// resolves once. Coverage invariants only — the steered
/// decomposition is recorded in `docs/results.md`, not
/// literal-pinned (steered output is configuration-dependent).
#[test]
#[ignore]
fn test_unrouted_probe_picorv32_steer() {
    let leg = steer_leg_for("picorv32");
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.route,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    probe_report_lines("picorv32-steer", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, &leg.route);
    attach_crosstab_lines("picorv32-steer", &rep, &leg.attach);
}

/// Ignored (measurement): the root-cause probe on the gcd s4+displacer
/// route — `MazeConfig { res_hist_step: 4, ripup: RipupMode::Displacer }`,
/// the `--res-hist-step 4 --ripup-mode displacer` posture of the
/// `docs/results.md` 2026-12-04 quality frontier (`unrouted=53` vs the
/// steered default's 70). The probe is posture-agnostic: it re-attempts
/// each `u.failed` pin with `hist=0`/`ResHist::default()` and no rip-up
/// context, so class movement vs the steered default reflects only the
/// changed unrouted input set (`docs/e6-drt.md`). Prints the class
/// table + attach crosstab; the measured counts are literal-pinned —
/// `docs/results.md` `drt-unrouted-analysis-s4`.
/// Run: `cargo test --release -p grus-eda-core --test drt
/// test_unrouted_probe_gcd_s4 -- --ignored --nocapture`.
#[test]
#[ignore]
fn test_unrouted_probe_gcd_s4() {
    let leg = s4_leg_for("gcd");
    println!("gcd-s4: route_ms={}", leg.route_ms);
    println!("gcd-s4: route_digest={:#x}", route_digest(&leg.route));
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.route,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    probe_report_lines("gcd-s4", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, &leg.route);
    let xt = attach_crosstab_lines("gcd-s4", &rep, &leg.attach);
    let ar = attach_residual_census("gcd-s4", &leg.db, &rep, &leg.route, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "gcd-s4: AR| census must cover exactly the neg_attach_stub cell"
    );
    let wb = wave_blocker_census("gcd-s4", &leg.db, &rep, &leg.route, &leg.attach);
    let wr = wave_residual_census("gcd-s4", &rep, &leg.route, true);
    let wd = wave_death_census("gcd-s4", &leg.route, &leg.attach);
    let nw = wave_neg_census("gcd-s4", &leg.db, &rep, &leg.route, &leg.attach);
    // Output invariant: the s4 route is produced by `MazeConfig`
    // alone — the probe is a post-pass and cannot move it. The DEF
    // emit + xxh3 pin guards byte-identity against the CLI s4 leg's
    // `--out-def` (the spec-named sha256 is a one-time external
    // check, recorded in `docs/results.md`). Runs before the
    // literal asserts so a re-pin leg captures every pinned value
    // — route digest, DEF xxh3, census aggregates — in one pass.
    let (db, _emit) = emit_leg(leg);
    let out = tmp_def("gcd-s4");
    write_routed_def(&db, &leg.tech, &placed_def("gcd"), &out, 0)
        .expect("write s4 DEF");
    let bytes = std::fs::read(&out).expect("read s4 DEF");
    println!(
        "gcd-s4: def={} bytes={} xxh3={:#x}",
        out.display(),
        bytes.len(),
        xxh3_64(&bytes)
    );
    assert_eq!(xxh3_64(&bytes), GCD_S4_DEF_XXH3);
    assert!(
        wr.violations.is_empty(),
        "gcd-s4 wave-death invariant violations:\n{}",
        wr.violations.join("\n")
    );
    // The Phase-B owner attribution (`drt-neg-wave-blockers`),
    // re-pinned after `drt-neg-attach-residual`'s B1 bounded
    // clean-miss tree extension: the surviving 10 unrouted nets'
    // records show 8 paired / 2 unpaired, 9 record entries
    // (5 kind-0 + 4 kind-2), and the kind-2 extension input is 4
    // distinct committed owners over 4 entries — none also named
    // by the attach census (49 owners). Of the 4 surviving
    // `neg_wave` pins, 4 pair with kind-2 evidence naming 4
    // distinct owners (0 attach-overlap).
    assert_eq!(wb.paired_nets, 8);
    assert_eq!(wb.unpaired_nets, 2);
    assert_eq!(wb.nw_paired, 4);
    assert_eq!(wb.nw_kind2_owners, 4);
    assert_eq!(wb.nw_overlap, 0);
    assert_eq!(wb.ext_owners, 4);
    assert_eq!(wb.ext_entries, 4);
    assert_eq!(wb.ext_committed, 4);
    assert_eq!(wb.ext_overlap, 0);
    assert_eq!(wb.attach_universe, 49);
    assert_eq!(wb.rec_entries, 9);
    assert_eq!(wb.rec_kind, [5, 0, 4, 0]);
    // `drt-blocker-ext-w3` census aggregates: three extension
    // windows fired (iters 8, 12, 16), re-queueing 63
    // owner-window entries — 61 moved, 2 recommitted, 0 failed
    // reroute, last commits spanning iters 9..20. The surviving
    // kind-2 walls classify 3 ext_moved + 1 ext_recommitted;
    // unpaired nets all attribute (2 nets had zero `NoPath` pins,
    // 0 partial, 0 unattributed pins).
    assert!(wr.ext_present);
    assert_eq!(wr.ext_windows, 3);
    assert_eq!(wr.ext_owners, 63);
    assert_eq!(wr.ext_moved, 61);
    assert_eq!(wr.ext_recommitted, 2);
    assert_eq!(wr.ext_failed, 0);
    assert_eq!((wr.ext_commit_lo, wr.ext_commit_hi), (9, 20));
    assert_eq!(wr.wall_classes, [3, 1, 0, 0, 0, 0]);
    assert_eq!(wr.wall_nw, [3, 1, 0, 0, 0, 0]);
    assert_eq!(wr.nopath0_nets, 2);
    assert_eq!(wr.all_unattributed_nets, 0);
    assert_eq!(wr.partial_nets, 0);
    assert_eq!(wr.unattributed_pins, 0);
    // `drt-neg-wave-frontier-clean` 8-bucket histogram — every
    // surviving pin attributes (`attributed` = 9).
    assert_eq!(wr.buckets, [9, 0, 0, 0, 0, 0, 0, 0]);
    // `drt-neg-wave-frontier-clean` Phase-A death census: 8
    // wave-death nets on the final unrouted set, all `Exhausted`
    // (no `BacktrackOverflow` — the named "other" mechanism stays
    // at 0), `reached ⇒ seen` held everywhere, every death left
    // an unreached pocket, and the 8 pocket walls attribute 6
    // `Obs` + 2 kind-2 `Net` owners.
    assert_eq!(wd.deaths, 8);
    assert_eq!(wd.exhausted, 8);
    assert_eq!(wd.backtrack, 0);
    assert_eq!(wd.reached_unseen, 0);
    assert_eq!(wd.pockets, 8);
    assert_eq!(wd.pocket_wall_kind, [6, 0, 2, 0]);
    assert_eq!(wd.pocket_unattributed, 0);
    assert_eq!(wd.pocket_truncated, 0);
    assert_eq!(wd.wall_owners.len(), 2);
    assert_eq!(wd.wall_attach_overlap, 1);
    assert_eq!(wd.wall_ext_overlap, 1);
    assert_eq!(wd.wall_routed, 2);
    // `drt-neg-wave-postb1` Phase-A wave census (`NW|` lines): the
    // 5-pin `neg_wave*` population — 4 `neg_wave` + 1
    // `neg_wave_obs_frontier` — all `Exhausted` deaths, every pin
    // attempted and wave-died inside the last window's granted
    // iters (`in_win`/`died_win`; `post_win`/`died_post` are
    // empty under `= 3` by construction). Classification:
    // 4 `window_exhausted` (kind-2 walls inside rip-up
    // universes — all 4 also inside the §6 w4-input set) + 1
    // `pocket_geometric` (`Obs`-only walls), 0 `ripupable` —
    // coverage theorem 2 holds (no `pinwall`-sourced uncovered
    // kind-2 owner). `w4 owners=7` — a 4th window would fire on
    // this posture.
    assert_eq!(nw.pins, 5);
    assert_eq!(nw.missing, 0);
    assert_eq!(nw.diag_missing, 0);
    assert_eq!(nw.death_none, 0);
    assert_eq!(nw.death_exhausted, 5);
    assert_eq!(nw.death_backtrack, 0);
    assert_eq!(nw.pinwall_kind, [1, 0, 4, 0]);
    assert_eq!(nw.pinwall_none, 0);
    assert_eq!(nw.pinwall_unpaired, 0);
    assert_eq!(nw.pocketwall_kind, [3, 0, 2, 0]);
    assert_eq!(nw.pocketwall_none, 0);
    assert_eq!(nw.ext_hit, 4);
    assert_eq!(nw.ext_attach, 1);
    assert_eq!(nw.ext_wave, 4);
    assert_eq!(nw.ext_surv, 4);
    assert_eq!(nw.ext_att_only, 1);
    assert_eq!(nw.ext_miss, 1);
    assert_eq!(nw.walls, [3, 1, 0, 0, 0, 0]);
    assert_eq!(nw.att_in_win, 5);
    assert_eq!(nw.att_post_win, 0);
    assert_eq!(nw.att_died_win, 5);
    assert_eq!(nw.att_died_post, 0);
    assert_eq!(nw.att_winless, 0);
    assert_eq!(nw.class_ripupable, 0);
    assert_eq!(nw.class_window_exhausted, 4);
    assert_eq!(nw.class_pocket_geometric, 1);
    assert_eq!(nw.class_unattributed, 0);
    assert_eq!(nw.cause_class["neg_wave"], [0, 4, 0, 0]);
    assert_eq!(nw.cause_class["neg_wave_obs_frontier"], [0, 0, 1, 0]);
    assert!(!nw.cause_class.contains_key("neg_wave_unattributed"));
    assert_eq!(nw.ripup_src_pinwall, 0);
    assert_eq!(nw.ripup_src_pocketwall, 0);
    assert_eq!(nw.ripup_src_both, 0);
    assert_eq!(nw.wex_cov_ext, 4);
    assert_eq!(nw.wex_cov_surv, 0);
    assert_eq!(nw.wex_cov_att_only, 0);
    assert_eq!(nw.wex_multi, 4);
    assert_eq!(nw.wex_w4cov, 4);
    assert_eq!(nw.wex_w4uncov, 0);
    assert_eq!(nw.w4_attach, 3);
    assert_eq!(nw.w4_wave, 4);
    assert_eq!(nw.w4_owners, 7);
    // `drt-neg-attach-residual` B1 re-pin: 10 unrouted nets / 12
    // failed pins — down from the pre-B1 12 / 23 (`neg_wave`
    // 15 -> 4 as the bounded clean-miss tree extension lets more
    // nets finish inside the same iteration budget;
    // `neg_attach_stub` holds at 3 — every surviving pin's last
    // attempt is the hard iteration (`foreign_gate_off` /
    // `not_in_tree` only, zero `Reject`/`Immovable` consumes).
    // The geom deaths never reached extraction.
    // `neg_wave_obs_frontier` (1) persists where the steered
    // default carried none — `Obs`-only wave evidence — and the
    // 2 bridged-union nets' failed pins all probe-rescued to
    // negotiation (`geom_met3_bridge` = 0).
    assert_eq!(leg.route.unrouted.len(), 10);
    assert_eq!(xt.cells.len(), 4, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 3);
    assert_eq!(
        xt.cells[&("neg_wave", "not_attempted_pre_attach")],
        4
    );
    assert_eq!(
        xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
        1
    );
    assert_eq!(
        xt.cells[&("geom_pocket", "not_attempted_pre_attach")],
        4
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
        18
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
        6
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
        3
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
        3
    );
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    // Summed distinct foreign `Net` owners on wall-capable offer
    // nodes — 3 vs the two-window s4's 16.
    assert_eq!(xt.offer_blk[&("neg_attach_stub", "blk_net")], 3);
    assert_eq!(rep.nets.len(), 10);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 12);
    assert_eq!(rep.unguided.len(), 0, "{:?}", rep.unguided);
    // `unguided` joins the golden `ours_router.unguided` by name
    // (gcd's golden list is empty).
    let golden_unguided: BTreeSet<String> =
        j_arr(&load_ours_ref("gcd")["ours_router"]["unguided"], "ours_router.unguided")
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
    assert_eq!(
        rep.unguided.iter().map(|&n| net_name(&leg.db, n)).collect::<BTreeSet<String>>(),
        golden_unguided
    );
    // The met3-bridge anchor: 2 bridged unions over the s4 unrouted
    // set, none carrying `geom_met3_bridge` pins — every failed pin
    // on them probe-rescued to negotiation.
    assert_eq!(
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).count(),
        2
    );
    assert_eq!(rep.net_counts()["geom_met3_bridge"], 0);
    // The measured decomposition — every named class pinned, zeros
    // included (a named class at 0 is evidence).
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 3);
    assert_eq!(class_counts["neg_wave"], 4);
    assert_eq!(class_counts["geom_pocket"], 4);
    assert_eq!(class_counts["neg_wave_obs_frontier"], 1);
    assert_eq!(class_counts["neg_attach_port"], 0);
    assert_eq!(class_counts["neg_wave_unattributed"], 0);
    assert_eq!(class_counts["geom_met3_bridge"], 0);
    assert_eq!(class_counts["geom_disjoint"], 0);
    assert_eq!(class_counts["geom_no_in_region"], 0);
    assert_eq!(class_counts["geom_obs_sealed"], 0);
    assert_eq!(class_counts["geom_off_track"], 0);
    // Output-unchanged by construction, pinned anyway — the probe ran
    // against `&RouteDb` and cannot move the digest.
    assert_eq!(route_digest(&leg.route), GCD_S4_ROUTE_DIGEST);
}

/// Ignored (measurement): the root-cause probe on the picorv32
/// s4+displacer route — same posture and probe-agnosticism argument as
/// `test_unrouted_probe_gcd_s4`; `unrouted=1091` post-attach-blocker
/// extension + blocker scoping vs the steered default's 1,814
/// (`docs/results.md`
/// 2026-12-04 `perf-drt-closure-pairs`). Release leg: the s4 route
/// alone is ~35 min on this host post-`drt-neg-attach-stub`.
/// Run: `cargo test --release -p grus-eda-core --test drt
/// test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`.
#[test]
#[ignore]
fn test_unrouted_probe_picorv32_s4() {
    let leg = s4_leg_for("picorv32");
    println!("picorv32-s4: route_ms={}", leg.route_ms);
    println!(
        "picorv32-s4: route_digest={:#x}",
        route_digest(&leg.route)
    );
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &leg.route,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    probe_report_lines("picorv32-s4", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, &leg.route);
    let xt = attach_crosstab_lines("picorv32-s4", &rep, &leg.attach);
    let ar = attach_residual_census("picorv32-s4", &leg.db, &rep, &leg.route, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "picorv32-s4: AR| census must cover exactly the neg_attach_stub cell"
    );
    let wb = wave_blocker_census("picorv32-s4", &leg.db, &rep, &leg.route, &leg.attach);
    let wr = wave_residual_census("picorv32-s4", &rep, &leg.route, true);
    let wd = wave_death_census("picorv32-s4", &leg.route, &leg.attach);
    let nw = wave_neg_census("picorv32-s4", &leg.db, &rep, &leg.route, &leg.attach);
    // Output invariant: the s4 route is produced by `MazeConfig`
    // alone — the probe is a post-pass and cannot move it. The DEF
    // emit + xxh3 pin guards byte-identity against the CLI s4 leg's
    // `--out-def` (the spec-named sha256 is a one-time external
    // check, recorded in `docs/results.md`). Runs before the
    // literal asserts so a re-pin leg captures every pinned value
    // — route digest, DEF xxh3, census aggregates — in one pass.
    let (db, _emit) = emit_leg(leg);
    let out = tmp_def("picorv32-s4");
    write_routed_def(&db, &leg.tech, &placed_def("picorv32"), &out, 0)
        .expect("write s4 DEF");
    let bytes = std::fs::read(&out).expect("read s4 DEF");
    println!(
        "picorv32-s4: def={} bytes={} xxh3={:#x}",
        out.display(),
        bytes.len(),
        xxh3_64(&bytes)
    );
    assert_eq!(xxh3_64(&bytes), PICORV32_S4_DEF_XXH3);
    assert!(
        wr.violations.is_empty(),
        "picorv32-s4 wave-death invariant violations:\n{}",
        wr.violations.join("\n")
    );
    // The Phase-B owner attribution (`drt-neg-wave-blockers`),
    // re-pinned after `drt-blocker-ext-w3`'s third bounded
    // extension window: the surviving 790 unrouted nets' records
    // show 321 paired / 469 unpaired, 1,607 record entries
    // (470 kind-0 + 25 kind-1 + 1,103 kind-2 + 9 kind-3), and the
    // kind-2 extension input is 744 distinct committed owners
    // over 1,103 entries — 201 of them also named by the attach
    // census (989 owners). Of the 1,325 surviving `neg_wave`
    // pins, 424 pair — 421 kind-2 + 3 kind-3 — naming 298
    // distinct kind-2 owners (107 attach-overlap).
    assert_eq!(wb.paired_nets, 325);
    assert_eq!(wb.unpaired_nets, 427);
    assert_eq!(wb.nw_paired, 472);
    assert_eq!(wb.nw_kind2_owners, 318);
    assert_eq!(wb.nw_overlap, 111);
    assert_eq!(wb.ext_owners, 875);
    assert_eq!(wb.ext_entries, 1301);
    assert_eq!(wb.ext_committed, 875);
    assert_eq!(wb.ext_overlap, 224);
    assert_eq!(wb.attach_universe, 1021);
    assert_eq!(wb.rec_entries, 1793);
    assert_eq!(wb.rec_kind, [457, 24, 1301, 11]);
    // `drt-blocker-ext-w3` census aggregates: three extension
    // windows fired (iters 8, 12, 16), re-queueing 3,169
    // owner-window entries — 2,531 moved, 523 recommitted, 115
    // failed reroute, last commits spanning iters 9..20. The
    // surviving kind-2 walls classify 453 ext_moved + 203
    // ext_recommitted + 54 window_new + 34 standing (the third
    // window collapsed the standing class 138 -> 34); 469 of the
    // 790 unrouted nets are unpaired, of which 360 had zero
    // `NoPath` pins, 28 all-unattributed, 81 partial.
    assert!(wr.ext_present);
    assert_eq!(wr.ext_windows, 3);
    assert_eq!(wr.ext_owners, 3056);
    assert_eq!(wr.ext_moved, 2426);
    assert_eq!(wr.ext_recommitted, 530);
    assert_eq!(wr.ext_failed, 100);
    assert_eq!((wr.ext_commit_lo, wr.ext_commit_hi), (9, 20));
    assert_eq!(wr.wall_classes, [502, 222, 0, 62, 0, 89]);
    assert_eq!(wr.wall_nw, [202, 78, 0, 21, 0, 17]);
    assert_eq!(wr.nopath0_nets, 313);
    assert_eq!(wr.all_unattributed_nets, 23);
    assert_eq!(wr.partial_nets, 91);
    assert_eq!(wr.unattributed_pins, 366);
    // `drt-neg-wave-frontier-clean` 8-bucket histogram — the
    // headline census correction: the old `frontier_clean=288`
    // population recounts entirely under `pocket_clean` (attach
    // sets strictly inside unreached pockets, `wall_hops >= 2`);
    // the redefined `frontier_clean` anomaly class is empty.
    assert_eq!(wr.buckets, [1793, 78, 0, 0, 0, 288, 0, 0]);
    // Phase-A death census (`WD|` lines): 430 wave-death nets on
    // the final unrouted set, all `Exhausted`, `reached ⇒ seen`
    // everywhere, 684 pocket walls fully attributed (552 `Obs` +
    // 3 `ObsPin` + 129 kind-2 `Net` owners — all committed,
    // none truncated).
    assert_eq!(wd.deaths, 439);
    assert_eq!(wd.exhausted, 439);
    assert_eq!(wd.backtrack, 0);
    assert_eq!(wd.reached_unseen, 0);
    assert_eq!(wd.pockets, 686);
    assert_eq!(wd.pocket_wall_kind, [564, 2, 120, 0]);
    assert_eq!(wd.pocket_unattributed, 0);
    assert_eq!(wd.pocket_truncated, 0);
    assert_eq!(wd.wall_owners.len(), 110);
    assert_eq!(wd.wall_attach_overlap, 40);
    assert_eq!(wd.wall_ext_overlap, 58);
    assert_eq!(wd.wall_routed, 110);
    assert_eq!(wd.reached_attach_pins, 0);
    // `drt-neg-wave-postb1` Phase-A wave census (`NW|` lines): the
    // 1,620-pin `neg_wave*` population — all `Exhausted` deaths,
    // every pin attempted and wave-died inside the last window's
    // granted iters (`in_win`/`died_win`; `post_win`/`died_post`
    // are empty under `= 3` by construction). Classification:
    // `pocket_geometric` dominates (1,022 — `Obs`-only walls, the
    // `k0`-heavy `pinwall`/`pocketwall` reads), `window_exhausted`
    // 559 (covered kind-2 walls — 461 also inside the §6
    // w4-input set), `ripupable` 39 — every one pocketwall-sourced
    // (`ripup src pinwall=0`, coverage theorem 2 holds).
    // `w4 owners=1030` — a 4th window would fire on this posture.
    assert_eq!(nw.pins, 1620);
    assert_eq!(nw.missing, 0);
    assert_eq!(nw.diag_missing, 0);
    assert_eq!(nw.death_none, 0);
    assert_eq!(nw.death_exhausted, 1620);
    assert_eq!(nw.death_backtrack, 0);
    assert_eq!(nw.pinwall_kind, [70, 8, 465, 7]);
    assert_eq!(nw.pinwall_none, 1070);
    assert_eq!(nw.pinwall_unpaired, 1070);
    assert_eq!(nw.pocketwall_kind, [1403, 0, 217, 0]);
    assert_eq!(nw.pocketwall_none, 0);
    assert_eq!(nw.ext_hit, 507);
    assert_eq!(nw.ext_attach, 277);
    assert_eq!(nw.ext_wave, 455);
    assert_eq!(nw.ext_surv, 481);
    assert_eq!(nw.ext_att_only, 44);
    assert_eq!(nw.ext_miss, 1037);
    assert_eq!(nw.walls, [209, 81, 0, 22, 0, 17]);
    assert_eq!(nw.att_in_win, 1620);
    assert_eq!(nw.att_post_win, 0);
    assert_eq!(nw.att_died_win, 1620);
    assert_eq!(nw.att_died_post, 0);
    assert_eq!(nw.att_winless, 0);
    assert_eq!(nw.class_ripupable, 39);
    assert_eq!(nw.class_window_exhausted, 559);
    assert_eq!(nw.class_pocket_geometric, 1022);
    assert_eq!(nw.class_unattributed, 0);
    assert_eq!(nw.cause_class["neg_wave"], [34, 551, 939, 0]);
    assert_eq!(nw.cause_class["neg_wave_obs_frontier"], [3, 3, 73, 0]);
    assert_eq!(nw.cause_class["neg_wave_unattributed"], [2, 5, 10, 0]);
    assert_eq!(nw.ripup_src_pinwall, 0);
    assert_eq!(nw.ripup_src_pocketwall, 39);
    assert_eq!(nw.ripup_src_both, 0);
    assert_eq!(nw.wex_cov_ext, 484);
    assert_eq!(nw.wex_cov_surv, 38);
    assert_eq!(nw.wex_cov_att_only, 37);
    assert_eq!(nw.wex_multi, 463);
    assert_eq!(nw.wex_w4cov, 461);
    assert_eq!(nw.wex_w4uncov, 98);
    assert_eq!(nw.w4_attach, 235);
    assert_eq!(nw.w4_wave, 875);
    assert_eq!(nw.w4_owners, 1030);
    // The measured s4 decomposition after the attach-blocker rip-up
    // extension (`drt-neg-attach-stub`), the wall-capable scoping
    // (`drt-attach-blocker-scope`), the wave-death owner union
    // (`drt-neg-wave-blockers`), the bounded extension windows
    // (`drt-neg-wave-residual` Phase B, `drt-blocker-ext-w3`'s
    // third), and `drt-neg-attach-residual`'s B1 bounded
    // clean-miss tree extension: 752 unrouted nets / 2,536 failed
    // pins — down from the pre-B1 790 / 2,431 (`neg_attach_stub`
    // 458 -> 377 pins; `neg_wave` pins 1,325 -> 1,524 as the
    // survivor mix shifts; `neg_wave_obs_frontier` 90 -> 79,
    // `neg_wave_unattributed` 19 -> 17). The geometric floor
    // persisted exactly (`geom_met3_bridge` / `geom_pocket`
    // pin-identical); bridged unions 121 -> 125.
    assert_eq!(leg.route.unrouted.len(), 752);
    assert_eq!(rep.nets.len(), 752);
    assert_eq!(xt.cells.len(), 6, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 377);
    assert_eq!(xt.cells[&("neg_wave", "not_attempted_pre_attach")], 1524);
    assert_eq!(
        xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
        79
    );
    assert_eq!(
        xt.cells[&("neg_wave_unattributed", "not_attempted_pre_attach")],
        17
    );
    assert_eq!(
        xt.cells[&("geom_met3_bridge", "not_attempted_pre_attach")],
        466
    );
    assert_eq!(
        xt.cells[&("geom_pocket", "not_attempted_pre_attach")],
        73
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
        2301
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
        715
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
        377
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
        377
    );
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    // Summed distinct foreign `Net` owners on wall-capable offer
    // nodes — 388 post-B1.
    assert_eq!(xt.offer_blk[&("neg_attach_stub", "blk_net")], 388);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 2536);
    // Output invariant, known pre-measurement: the s4 posture routed
    // picorv32 to `unrouted=1452` before the attach-blocker extension
    // (`docs/results.md` 2026-12-04 `perf-drt-closure-pairs`), 1091
    // after the extension plus blocker scoping; the guide-absent
    // io-only population is join-derived and
    // posture-free.
    assert_eq!(rep.unguided.len(), 67, "{:?}", rep.unguided);
    let golden_unguided: BTreeSet<String> =
        j_arr(
            &load_ours_ref("picorv32")["ours_router"]["unguided"],
            "ours_router.unguided",
        )
        .iter()
        .filter_map(|v| v.as_str().map(String::from))
        .collect();
    assert_eq!(
        rep.unguided.iter().map(|&n| net_name(&leg.db, n)).collect::<BTreeSet<String>>(),
        golden_unguided
    );
    // The met3-bridge anchor: 121 bridged unions over the s4 unrouted
    // set (pre-wave-union: 122), 32 nets still carry
    // `geom_met3_bridge` pins — the geometric class held exact while
    // 948 failed pins on bridged nets probe-rescued to negotiation
    // (pre-wave-union: 975).
    assert_eq!(
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).count(),
        125
    );
    assert_eq!(rep.net_counts()["geom_met3_bridge"], 32);
    // The measured decomposition — every named class pinned, zeros
    // included (a named class at 0 is evidence).
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 377);
    assert_eq!(class_counts["neg_wave"], 1524);
    assert_eq!(class_counts["geom_met3_bridge"], 466);
    assert_eq!(class_counts["geom_pocket"], 73);
    assert_eq!(class_counts["neg_wave_obs_frontier"], 79);
    assert_eq!(class_counts["neg_wave_unattributed"], 17);
    assert_eq!(class_counts["neg_attach_port"], 0);
    assert_eq!(class_counts["geom_disjoint"], 0);
    assert_eq!(class_counts["geom_no_in_region"], 0);
    assert_eq!(class_counts["geom_obs_sealed"], 0);
    assert_eq!(class_counts["geom_off_track"], 0);
    // Output-unchanged by construction, pinned anyway — the probe ran
    // against `&RouteDb` and cannot move the digest.
    assert_eq!(route_digest(&leg.route), PICORV32_S4_ROUTE_DIGEST);
}

// ---------------------------------------------------------------------------
// picorv32 quality-scoping census dumps (`drt-router-quality-scoping`)
// ---------------------------------------------------------------------------

/// `k<kind>@L<layer>:<owner|->` — the `PQW|`/`PW|` wall render: the
/// `NW|` census's `nw_wall` plus the blocker layer resolved through
/// the tech db (`NW|` prints kind+owner only; leg L4's window census
/// is per-layer, so the dump keeps `L<l>`).
fn qs_wall(db: &DesignDb, tech: &TechDb, w: Option<WaveBlocker>) -> String {
    match w {
        None => "-".to_string(),
        Some(b) => {
            let layer = tech
                .routing_layers
                .get(b.layer as usize)
                .map(|l| tech.strings.resolve(l.name))
                .unwrap_or("?");
            match b.owner {
                Some(o) => format!("k{}@L{}:{}", b.kind, layer, net_name(db, o)),
                None => format!("k{}@L{}", b.kind, layer),
            }
        }
    }
}

/// `AttemptPinRecord.attempt_iters` bitmask → 1-based iter list
/// (`"1,3,8"`; bit `i` is iteration `i + 1`). `"-"` when empty.
fn qs_iters(mask: u64) -> String {
    let v: Vec<String> = (0..64)
        .filter(|i| mask >> i & 1 == 1)
        .map(|i| (i + 1).to_string())
        .collect();
    if v.is_empty() {
        "-".to_string()
    } else {
        v.join(",")
    }
}

fn qs_opt_u32(v: u32) -> String {
    if v == 0 || v == u32::MAX {
        "-".to_string()
    } else {
        v.to_string()
    }
}

/// The `CQ|` commit census — one line per guided net in
/// `leg.join.nets` order. `attempt_iters` is the OR of member pins'
/// `AttachPinRecord.attempt_iters` masks; `commit_iter`/`last_
/// attempt_iter` are the max member `rec.iter`, labelled by final
/// state. Caveat (legs.md): `commit_iter` is the last *attempt*
/// iteration — for a routed net that equals its final commit; a
/// net that routed early, was re-queued, and failed its last
/// attempt is unrouted and reports `last_attempt_iter` instead.
/// Pins without census records contribute nothing (counted in
/// `norec` and the summary line).
fn quality_census_cq(name: &str, leg: &RoutedLeg) {
    let r = &leg.route;
    let routed_set: BTreeSet<NetId> = r.nets.iter().map(|n| n.net).collect();
    let unrouted_set: BTreeSet<NetId> = r.unrouted.iter().map(|u| u.net).collect();
    let mut pins_without_records = 0usize;
    for (net, _boxes) in &leg.join.nets {
        let mut mask = 0u64;
        let mut max_iter = 0u32;
        let mut norec = 0usize;
        for &p in leg.db.net_pins(*net) {
            match leg.attach.pins.get(&p) {
                Some(rec) => {
                    mask |= rec.attempt_iters;
                    max_iter = max_iter.max(rec.iter);
                }
                None => norec += 1,
            }
        }
        pins_without_records += norec;
        let is_routed = routed_set.contains(net);
        let is_unrouted = unrouted_set.contains(net);
        let commit = if is_routed {
            qs_opt_u32(max_iter)
        } else {
            "-".to_string()
        };
        let last = if is_unrouted {
            qs_opt_u32(max_iter)
        } else {
            "-".to_string()
        };
        println!(
            "CQ|net={}|routed={}|unrouted={}|pins={}|norec={}|attempt_iters={}|commit_iter={}|last_attempt_iter={}",
            net_name(&leg.db, *net),
            u8::from(is_routed),
            u8::from(is_unrouted),
            leg.db.net_pins(*net).len(),
            norec,
            qs_iters(mask),
            commit,
            last,
        );
    }
    println!(
        "{name}: CQ| nets={} pins_without_records={}",
        leg.join.nets.len(),
        pins_without_records
    );
}

/// The `PQ|`/`PQW|` wave-death dumps — one `PQ|` per unrouted net
/// carrying `wave_death`, one `PQW|` per `PocketWall`. Field-for-
/// field folds of `WaveDeath`/`PocketWall`; `wall` keeps the layer
/// name (`L<l>`) the `NW|` render drops.
fn quality_census_pq(name: &str, leg: &RoutedLeg) {
    let r = &leg.route;
    let mut deaths = 0usize;
    let mut pockets = 0usize;
    for u in &r.unrouted {
        let Some(d) = &u.wave_death else { continue };
        deaths += 1;
        pockets += d.pocket_walls.len();
        let kind = match d.kind {
            WaveDeathKind::Exhausted => "Exhausted",
            WaveDeathKind::BacktrackOverflow => "BacktrackOverflow",
        };
        println!(
            "PQ|net={}|death={}|reached={}|seen={}|unreached={}|boundary={}|pockets={}",
            net_name(&leg.db, u.net),
            kind,
            d.reached_nodes,
            d.seen_nodes,
            d.unreached_seen,
            d.boundary_nodes,
            d.pocket_walls.len(),
        );
        for w in &d.pocket_walls {
            println!(
                "PQW|net={}|component={}|attach_pins={}|boundary_nodes={}|arcs_eval={}|arcs_blocked={}|truncated={}|wall={}",
                net_name(&leg.db, u.net),
                w.component,
                w.attach_pins,
                w.boundary_nodes,
                w.arcs_eval,
                w.arcs_blocked,
                u8::from(w.truncated),
                qs_wall(&leg.db, &leg.tech, w.wall),
            );
        }
    }
    println!("{name}: PQ| deaths={deaths} pockets={pockets}");
}

/// The `PW|` per-pin wave-death dump — the `NW|` census's exact
/// join (`rep.nets` zips `route.unrouted`; `pinwall` is the real
/// route's `u.blockers` relayed as `wave_evidence`, `pocketwall`
/// is `wave_death.pocket_walls[diag.pocket].wall`), minus the
/// ext-coverage arms. One `probe_unrouted` call per leg — the same
/// arguments the `test_unrouted_probe_*` tests pass; `rep.elapsed`
/// is the probe wall time (measurement.md §6).
fn quality_census_pw(name: &str, leg: &RoutedLeg, rep: &ProbeReport) {
    let r = &leg.route;
    let mut pins = 0usize;
    for (pn, u) in rep.nets.iter().zip(&r.unrouted) {
        assert_eq!(
            pn.net, u.net,
            "{name}: probe/unrouted order mismatch at {}",
            u.net.0
        );
        let death = u.wave_death.as_ref().map(|d| d.kind);
        for pp in &pn.pins {
            if !matches!(
                pp.cause,
                RootCause::NegWave
                    | RootCause::NegWaveObsFrontier
                    | RootCause::NegWaveUnattributed
            ) {
                continue;
            }
            pins += 1;
            let diag = u.wave_pins.iter().find(|d| d.pin == pp.pin);
            let pinwall = pp.wave_evidence;
            let pocketwall = match diag.map(|d| d.pocket) {
                Some(p) if p != u32::MAX => u
                    .wave_death
                    .as_ref()
                    .and_then(|d| d.pocket_walls.iter().find(|w| w.component == p))
                    .and_then(|w| w.wall),
                _ => None,
            };
            let hops = diag.map(|d| d.wall_hops).filter(|&h| h != u32::MAX);
            let pocket = diag.map(|d| d.pocket).filter(|&p| p != u32::MAX);
            let fail = match pp.real_kind {
                FailKind::NoPath => "NoPath",
                FailKind::Unattachable => "Unattachable",
            };
            let death_s = match death {
                Some(WaveDeathKind::Exhausted) => "Exhausted",
                Some(WaveDeathKind::BacktrackOverflow) => "BacktrackOverflow",
                None => "none",
            };
            println!(
                "PW|net={}|pin={}|cause={}|fail={}|hops={}|pocket={}|pinwall={}|pocketwall={}|death={}",
                net_name(&leg.db, u.net),
                pin_label(&leg.db, pp.pin),
                pp.cause.name(),
                fail,
                hops.map_or_else(|| "-".to_string(), |h| h.to_string()),
                pocket.map_or_else(|| "-".to_string(), |p| p.to_string()),
                qs_wall(&leg.db, &leg.tech, pinwall),
                qs_wall(&leg.db, &leg.tech, pocketwall),
                death_s,
            );
        }
    }
    println!("{name}: PW| pins={pins}");
}

/// Shared body of the two quality-scoping census tests — prints
/// `route_ms`, `route_digest`, one `IS|` per `iter_stats` entry,
/// the `CQ|` commit census, the `PQ|`/`PQW|` wave-death dumps,
/// then runs `probe_unrouted` once and prints the `PW|` per-pin
/// dump. Print-only: nothing on the route path reads the output.
fn quality_scoping_census(name: &str, leg: &'static RoutedLeg, digest_pin: Option<u64>) {
    let r = &leg.route;
    println!("{name}: route_ms={}", leg.route_ms);
    let digest = route_digest(r);
    println!("{name}: route_digest={digest:#x}");
    if let Some(pin) = digest_pin {
        assert_eq!(digest, pin, "{name}: route_digest drifted");
    }
    for (i, s) in r.iter_stats.iter().enumerate() {
        println!(
            "IS|iter={}|attempted={}|routed={}|prov={}|wave_deaths={}|wave_exhausted={}|wave_backtrack={}|wave_nopath_pins={}|wave_pocket_pins={}|wave_frontier_true={}|wave_reached_attach={}|wave_attach_frontier={}",
            i + 1,
            s.attempted,
            s.routed,
            s.prov_collisions,
            s.wave.deaths,
            s.wave.exhausted,
            s.wave.backtrack,
            s.wave.nopath_pins,
            s.wave.pocket_pins,
            s.wave.frontier_true_pins,
            s.wave.reached_attach_pins,
            s.wave.attach_frontier_pins,
        );
    }
    println!("{name}: IS| iters={}", r.iter_stats.len());
    quality_census_cq(name, leg);
    quality_census_pq(name, leg);
    let rep = probe_unrouted(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        r,
        0,
        leg.cfg.wave_steer,
        leg.cfg.attach_block_price,
        leg.cfg.steer_surcharge,
        leg.cfg.displacer(),
    );
    println!("{name}: probe_ms={}", rep.elapsed.as_millis());
    quality_census_pw(name, leg, &rep);
}

/// `route_digest` pin-after-measure (printed on the first measured
/// run, asserted from then on) — the `0x8d2f2d7cd8944174` value in
/// `docs/results.md` turned out current: the first census run
/// reproduced it exactly.
const PICORV32_ROUTE_DIGEST: u64 = 0x8d2f2d7cd8944174;

/// `drt-router-quality-scoping` L3b — the default-posture leg.
/// Run: `cargo test --release -p grus-eda-core --test drt
/// test_quality_scoping_census_picorv32 -- --exact --ignored
/// --nocapture` (own invocation — `_s4` shares the name prefix).
#[test]
#[ignore]
fn test_quality_scoping_census_picorv32() {
    quality_scoping_census(
        "picorv32-default",
        leg_for("picorv32"),
        Some(PICORV32_ROUTE_DIGEST),
    );
}

/// `drt-router-quality-scoping` L3b — the s4+displacer leg. The
/// digest is hard-pinned to `PICORV32_S4_ROUTE_DIGEST` (same guard
/// as `test_unrouted_probe_picorv32_s4`); the `PW|` per-pin wall
/// reads must reproduce the committed `NW|` census columns for
/// sampled pins — the built-in cross-validation legs.md names.
/// Run: `cargo test --release -p grus-eda-core --test drt
/// test_quality_scoping_census_picorv32_s4 -- --exact --ignored
/// --nocapture`.
#[test]
#[ignore]
fn test_quality_scoping_census_picorv32_s4() {
    quality_scoping_census(
        "picorv32-s4",
        s4_leg_for("picorv32"),
        Some(PICORV32_S4_ROUTE_DIGEST),
    );
}

// ---------------------------------------------------------------------------
// drt-met1-underuse — Phase-A router-side census dumps (MA/GN/GV)
// ---------------------------------------------------------------------------

/// Shared body of the met1-underuse dump legs. Rebuilds
/// `RouteGraphs` with `LOADED_OPTS` — the same build options
/// `route_nets_with_progress` documents for its internal per-net
/// rebuilds (`test_net_graph_rebuild_identity` proves the rebuild is
/// identical) — then prints the three census line families
/// `kurena/tasks/drt-met1-underuse/design/legs.md` names:
///
///   `MA|net|pin|outcome|cand_min|cand_max|n_cand|offer_clean|
///   offer_clean_tree|offer_clean_miss|offer_foreign|offer_immovable|
///   offer_none|blk_net|blk_pin` — one line per guided member pin.
///   `cand_*` is the layer range of the pin's attach-candidate node
///   set (`NetGraph::pin_nodes`); `outcome` comes from
///   `leg.attach.pins` (`not_recorded` when the pin never entered an
///   attach attempt — the routed-clean majority).
///   `GN|layer|nodes|nets_with_layer|hull_masked` — region-node
///   census per routing layer plus the instance-hull mask drop.
///   `GV|lower|upper|via_edges|nodes_lower|nodes_upper` — strict
///   via-edge census per adjacent pair with the transition-surface
///   node counts.
///
/// Print-only: nothing on the route path reads the output.
fn met1_underuse_dump(name: &str, leg: &'static RoutedLeg) {
    let graphs = grus_eda_core::drt::graph::build_route_graphs_ext(
        &leg.db, &leg.tech, &leg.tracks, &leg.join, LOADED_OPTS, 0,
    );
    let lname = |l: u32| -> String {
        leg.tech
            .strings
            .resolve(leg.tech.routing_layers[l as usize].name)
            .to_string()
    };
    for g in &graphs.nets {
        let net = net_name(&leg.db, g.net);
        for (pin, node_ids) in &g.pin_nodes {
            let mut min_layer = u32::MAX;
            let mut max_layer = 0u32;
            for &id in node_ids {
                let l = g.nodes[id as usize].layer.0 as u32;
                min_layer = min_layer.min(l);
                max_layer = max_layer.max(l);
            }
            let (outcome, offers, blks) = match leg.attach.pins.get(pin) {
                Some(r) => (
                    r.outcome.name(),
                    format!(
                        "{}|{}|{}|{}|{}|{}",
                        r.offer_clean,
                        r.offer_clean_tree,
                        r.offer_clean_miss,
                        r.offer_foreign,
                        r.offer_immovable,
                        r.offer_none,
                    ),
                    format!("{}|{}", r.blk_net, r.blk_pin),
                ),
                None => ("not_recorded", "-".repeat(6), "-".repeat(2)),
            };
            println!(
                "MA|{name}|{net}|{}|{outcome}|{}|{}|{}|{offers}|{blks}",
                pin_label(&leg.db, *pin),
                if node_ids.is_empty() {
                    "-".to_string()
                } else {
                    lname(min_layer)
                },
                if node_ids.is_empty() {
                    "-".to_string()
                } else {
                    lname(max_layer)
                },
                node_ids.len(),
            );
        }
    }
    // GN: per-layer node census + nets-with-layer + hull mask.
    let n_layers = leg.tech.routing_layers.len();
    let mut nodes_per = vec![0usize; n_layers];
    let mut nets_per = vec![0usize; n_layers];
    for g in &graphs.nets {
        let mut seen = vec![false; n_layers];
        for n in &g.nodes {
            let l = n.layer.0 as usize;
            nodes_per[l] += 1;
            seen[l] = true;
        }
        for l in 0..n_layers {
            if seen[l] {
                nets_per[l] += 1;
            }
        }
    }
    for l in 0..n_layers {
        println!(
            "GN|{name}|{}|{}|{}|{}",
            leg.tech.strings.resolve(leg.tech.routing_layers[l].name),
            nodes_per[l],
            nets_per[l],
            graphs.hull_masked.get(l).copied().unwrap_or(0),
        );
    }
    // GV: strict via edges per adjacent pair + surface node counts.
    for (i, &ve) in graphs.via_edges_per_pair.iter().enumerate() {
        let lo = leg
            .tech
            .strings
            .resolve(leg.tech.routing_layers[i].name);
        let hi = leg
            .tech
            .strings
            .resolve(leg.tech.routing_layers[i + 1].name);
        println!(
            "GV|{name}|{lo}|{hi}|{ve}|{}|{}",
            nodes_per[i], nodes_per[i + 1]
        );
    }
    println!(
        "{name}: MA|pins={} GN|layers={} GV|pairs={}",
        leg.attach.pins.len(),
        n_layers,
        graphs.via_edges_per_pair.len()
    );
}

/// `drt-met1-underuse` Phase A — gcd leg (the small-design
/// counterfactual anchor). Run: `cargo test --release -p
/// grus-eda-core --test drt test_met1_underuse_dump_gcd -- --exact
/// --ignored --nocapture`.
#[test]
#[ignore]
fn test_met1_underuse_dump_gcd() {
    met1_underuse_dump("gcd", leg_for("gcd"));
}

/// `drt-met1-underuse` Phase A — picorv32 default-posture leg (the
/// posture of record). Shares `PICORV32_LEG` with the
/// quality-scoping census — run in the same `cargo test` invocation
/// when both are wanted. Run: `cargo test --release -p
/// grus-eda-core --test drt test_met1_underuse_dump_picorv32 --
/// --exact --ignored --nocapture`.
#[test]
#[ignore]
fn test_met1_underuse_dump_picorv32() {
    met1_underuse_dump("picorv32", leg_for("picorv32"));
}

// ---------------------------------------------------------------------------
// jpeg unrouted probe legs (`drt-jpeg-residual-census`)
// ---------------------------------------------------------------------------

/// jpeg probe pool cap — siblings pass `0` (rayon default = 10
/// workers); jpeg's per-worker transient is one net's
/// graph+topo+adj+wave (~0.5–1.5 GB at clk scale: 3.4M-node graph),
/// and 10 concurrent giants on a 16 GB host is the named OOM risk.
/// Probe output is thread-count invariant (ordered
/// `par_iter().collect()`, per-net independence), so the census is
/// unaffected.
const JPEG_PROBE_THREADS: usize = 4;
/// Chunk count for `jpeg_probe_chunks` — chunk 0 is the canary,
/// chunks 1..N split the remainder.
const JPEG_PROBE_CHUNKS: usize = 8;
/// Canary composition: the `JPEG_PROBE_CANARY_HEAVY` nets with the
/// most `u.failed` pins (ties → lowest original index) ∪ the first
/// `JPEG_PROBE_CANARY_HEAD` unrouted nets — front-loads the
/// giant-net probe cost + RSS measurement before the bulk chunks
/// commit the remaining ~4–12K nets.
const JPEG_PROBE_CANARY_HEAVY: usize = 8;
const JPEG_PROBE_CANARY_HEAD: usize = 64;

/// Pre-registered byte-identity anchors — the committed HEAD CLI
/// DEFs under the main checkout's
/// `tests/designs/jpeg/runs/drt-s4-posture-eval-head/` (sha256
/// verified this session; `cmp` against them is the external
/// check). Asserted in-test; a divergence is a determinism finding.
const JPEG_S4_I2_DEF_SHA256: &str =
    "9661816a836cdcd979527b430ab52f12821f7364de17147afd744e88455592d1";
const JPEG_DEFAULT_I2_DEF_SHA256: &str =
    "43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64";
/// `route_digest` literals — pin-after-measure per house convention
/// (printed on the first measured run, asserted from then on).
const JPEG_S4_I2_ROUTE_DIGEST: u64 = 0xa7ed00d649b3ae91;
const JPEG_DEFAULT_I2_ROUTE_DIGEST: u64 = 0x240552c2308a71c1;

/// The assertable aggregates `jpeg_route_census` prints — the
/// pre-registered route-parity literals each leg pins.
struct JpegRouteCensus {
    /// `unrouted_kinds` fold — per-pin `FailKind` counts.
    nopath: usize,
    unattachable: usize,
    /// Rendered `unrouted_blockers` histogram body — `""` when the
    /// map is empty (the CLI prints the line only then).
    blockers: String,
    /// `attach-census` fold over `leg.attach.pins` — the same
    /// outcome counts `maze.rs`'s timing-gated eprintln emits.
    attach_pins: usize,
    attach_attached: usize,
    attach_refused: usize,
    attach_not_attempted: usize,
}

/// The CLI-identical emit census for the jpeg probe legs — the
/// `main.rs` `== drt emit` block's fields, minus `hull_masked`
/// (lives on `RouteGraphs`, which `shared_leg_cfg` does not
/// retain — the same documented gap as the aes leg) and the
/// per-pin `    fail` lines (the extract drops them and the
/// `unrouted_kinds` fold carries the same counts). Lines carry no
/// leg-name prefix — they match the CLI shape the committed `.log`
/// extract's ERE was written against. `emit` is `emit_leg`'s
/// report: `routed=`/`unrouted=`/`wirelength_um`/`via.*` read it
/// exactly like the CLI's `apply_routes` report (no reference
/// variant is loaded, so `delegated`/`delta`/`baseline` print `-`
/// like the committed extracts).
fn jpeg_route_census(leg: &RoutedLeg, emit: &EmitReport) -> JpegRouteCensus {
    let r = &leg.route;
    let projected: usize = r.nets.iter().map(|n| n.projected.len()).sum();
    let notch_fills: usize = r.nets.iter().map(|n| n.fills.len()).sum();
    println!(
        "guided={} routed={} unrouted={} projected={projected} collisions={} \
         area_patches={} area_residuals={} iterations={} route_ms={:.0} \
         notch_fills={notch_fills} notch_residuals={} hole_residuals={}",
        leg.join.nets.len(),
        emit.routed,
        emit.unrouted.len(),
        r.collisions.len(),
        r.area_patches,
        r.area_residuals.len(),
        r.iterations,
        leg.route_ms as f64,
        r.notch_residuals.len(),
        r.hole_residuals.len(),
    );
    println!(
        "iter_progress={}",
        r.iter_stats
            .iter()
            .map(|s| s.attempted.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    println!(
        "iter_prov={}",
        r.iter_stats
            .iter()
            .map(|s| s.prov_collisions.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let mut nopath = 0usize;
    let mut unattachable = 0usize;
    for u in &r.unrouted {
        for &(_, k) in &u.failed {
            match k {
                FailKind::NoPath => nopath += 1,
                FailKind::Unattachable => unattachable += 1,
            }
        }
    }
    println!("unrouted_kinds NoPath={nopath} Unattachable={unattachable}");
    let kind = ["Obs", "ObsPin", "Net", "Pin"];
    let mut blk: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    for u in &r.unrouted {
        for b in &u.blockers {
            *blk.entry((b.layer, b.kind)).or_default() += 1;
        }
    }
    let blockers = if blk.is_empty() {
        String::new()
    } else {
        let s = blk
            .iter()
            .map(|(&(l, k), &n)| format!("l{l}{}={n}", kind[k as usize]))
            .collect::<Vec<_>>()
            .join(" ");
        println!("unrouted_blockers {s}");
        s
    };
    for u in &r.unrouted {
        println!("  unrouted {}", guide_net_name(&leg.db, u.net));
    }
    for &(net, pin) in &r.stub_outside_cover {
        println!(
            "  stub_outside_cover {} {}",
            guide_net_name(&leg.db, net),
            pin_label(&leg.db, pin),
        );
    }
    for res in &r.area_residuals {
        println!(
            "  area_residual {} {} area={} bound={} region={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.area_dbu2,
            res.bound_dbu2,
            res.region,
        );
    }
    for res in &r.notch_residuals {
        println!(
            "  notch_residual {} {} a={:?} b={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.a,
            res.b,
        );
    }
    for res in &r.hole_residuals {
        println!(
            "  hole_residual {} {} area={} bound={} region={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.area_dbu2,
            res.bound_dbu2,
            res.region,
        );
    }
    // `drt: attach-census` fold — `maze.rs`'s timing-gated eprintln,
    // reproduced unprefixed so the extract ERE's `attach-census`
    // alternative keeps it.
    let (mut attached, mut refused, mut not_attempted) = (0usize, 0usize, 0usize);
    for rec in leg.attach.pins.values() {
        match rec.outcome {
            AttachPinOutcome::Attached { .. } => attached += 1,
            AttachPinOutcome::Refused(..) => refused += 1,
            AttachPinOutcome::NotAttempted(..) => not_attempted += 1,
        }
    }
    println!(
        "attach-census pins={} attached={attached} refused={refused} \
         not_attempted={not_attempted}",
        leg.attach.pins.len()
    );
    let ours_um = emit.wire_length_dbu as f64 / leg.db.dbu_per_micron.max(1) as f64;
    println!("wirelength_um ours={ours_um:.3} delegated=- delta=- baseline=-");
    for (cut, n) in &emit.vias_per_cut {
        println!("via.{cut:<6} ours={n} delegated=- delta=- baseline=-");
    }
    JpegRouteCensus {
        nopath,
        unattachable,
        blockers,
        attach_pins: leg.attach.pins.len(),
        attach_attached: attached,
        attach_refused: refused,
        attach_not_attempted: not_attempted,
    }
}

/// jpeg-scale probe driver: `probe_unrouted` prints nothing until
/// its `par_iter().collect()` returns, so a monolithic call on
/// ~4K unrouted nets including giant-net graphs risks losing hours
/// of probe evidence to one late OOM. Chunking bounds
/// time-to-first-evidence (per-chunk summary lines survive a later
/// process death — they ARE the partial census the spec's
/// infeasibility branch lands), shapes peak memory (the canary's
/// giants don't coexist with bulk-chunk giants), and caps the
/// probe pool at `JPEG_PROBE_THREADS`. Each chunk probes a subset
/// `RouteDb` (`unrouted` + `stub_outside_cover` are all
/// `probe_unrouted` reads; `blocker_ext` rides along for the
/// census battery's ext-owner joins); the merged `ProbeReport` is
/// re-sorted into `route_db.unrouted` order so
/// `assert_probe_coverage`'s positional zip proves the merge.
fn jpeg_probe_chunks(name: &str, leg: &RoutedLeg) -> ProbeReport {
    let r = &leg.route;
    let n = r.unrouted.len();
    let mut by_failed: Vec<usize> = (0..n).collect();
    by_failed.sort_by_key(|&i| (std::cmp::Reverse(r.unrouted[i].failed.len()), i));
    let mut canary: BTreeSet<usize> = by_failed
        .iter()
        .take(JPEG_PROBE_CANARY_HEAVY)
        .copied()
        .collect();
    canary.extend(0..n.min(JPEG_PROBE_CANARY_HEAD));
    let rest: Vec<usize> = (0..n).filter(|i| !canary.contains(i)).collect();
    let bulk = JPEG_PROBE_CHUNKS.saturating_sub(1).max(1);
    let mut chunks: Vec<Vec<usize>> = Vec::with_capacity(JPEG_PROBE_CHUNKS);
    chunks.push(canary.into_iter().collect());
    for c in 0..bulk {
        let lo = c * rest.len() / bulk;
        let hi = (c + 1) * rest.len() / bulk;
        chunks.push(rest[lo..hi].to_vec());
    }
    let mut nets_all: Vec<ProbeNet> = Vec::new();
    let mut unguided: Vec<NetId> = Vec::new();
    let mut elapsed = std::time::Duration::ZERO;
    for (ci, idx) in chunks.iter().enumerate() {
        let sub = RouteDb {
            unrouted: idx.iter().map(|&i| r.unrouted[i].clone()).collect(),
            stub_outside_cover: r.stub_outside_cover.clone(),
            blocker_ext: r.blocker_ext.clone(),
            ..Default::default()
        };
        let rep = probe_unrouted(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &sub,
            JPEG_PROBE_THREADS,
            leg.cfg.wave_steer,
            leg.cfg.attach_block_price,
            leg.cfg.steer_surcharge,
            leg.cfg.displacer(),
        );
        // One summary line per chunk — all 13 `RootCause` classes,
        // zeros kept: the partial evidence that survives a later
        // process death.
        let classes = rep
            .class_counts()
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" ");
        println!(
            "{name}: chunk {}/{} nets={} pins={} probe_ms={} {classes}",
            ci + 1,
            chunks.len(),
            rep.nets.len(),
            rep.nets.iter().map(|pn| pn.pins.len()).sum::<usize>(),
            rep.elapsed.as_millis(),
        );
        if ci == 0 {
            // Join-derived, not route-derived — identical on every
            // chunk; chunk 0's copy is as good as any.
            unguided = rep.unguided.clone();
        }
        elapsed += rep.elapsed;
        nets_all.extend(rep.nets);
    }
    // Chunk 0's stratified membership breaks positional order —
    // restore `route_db.unrouted` order.
    let pos: BTreeMap<NetId, usize> = r
        .unrouted
        .iter()
        .enumerate()
        .map(|(i, u)| (u.net, i))
        .collect();
    nets_all.sort_by_key(|pn| pos[&pn.net]);
    ProbeReport {
        nets: nets_all,
        unguided,
        elapsed,
    }
}

/// Ignored (measurement): the root-cause probe on the jpeg
/// s4+displacer `--max-iters 2` route — `MazeConfig { max_iters: 2,
/// res_hist_step: 4, ripup: RipupMode::Displacer }`, the
/// `drt-s4-posture-eval-head` CLI leg `jpeg.s4-i2` and the best
/// measured jpeg posture (4,123 unrouted nets / 22,302 failed pins —
/// the largest absolute residual in the suite, concentrated in
/// giant nets). jpeg has never been censused; this leg extends the
/// `probe_unrouted` root-cause decomposition plus the negotiation
/// wave censuses (`WB|`/`WX|`/`WE|`/`WD|`/`WI|`/`NW|`/`AR|`) to it.
///
/// Byte-identity: the route asserts are pre-registered from the
/// committed CLI extract `jpeg.drt.s4-posture-eval-head.s4-i2.log`
/// — a divergence is a determinism finding, not a re-measurement;
/// the DEF sha256 assert is the in-test proof (`cmp` against
/// `runs/drt-s4-posture-eval-head/jpeg.s4-i2.def` is the external
/// check). The probe runs chunked (`jpeg_probe_chunks`,
/// `JPEG_PROBE_THREADS = 4`) so partial census evidence survives a
/// late OOM — the chunk summary lines are the infeasibility-branch
/// artifact.
///
/// Release leg: the CLI route alone was ~4.0 h wall (`route_ms`
/// 14,452,839 ms); probe est. 0.5–3 h at 4 threads.
/// Run: `GRUS_DRT_JPEG_OUT=<main>/tests/designs/jpeg/runs/drt-jpeg-residual-census \
/// cargo test --release -p grus-eda-core --test drt \
/// test_unrouted_probe_jpeg_s4 -- --ignored --nocapture`.
/// WARNING: the bare filter `test_unrouted_probe_jpeg`
/// substring-matches BOTH jpeg legs — one invocation would init
/// both `OnceLock`s and run two jpeg routes + probes concurrently
/// on a 16 GB host. Run each leg in its own invocation under its
/// exact name.
#[test]
#[ignore]
fn test_unrouted_probe_jpeg_s4() {
    use sha2::Digest as _;

    let leg = jpeg_s4_i2_leg();
    let r = &leg.route;
    println!("jpeg-s4-i2: route_ms={}", leg.route_ms);
    println!("jpeg-s4-i2: route_digest={:#x}", route_digest(r));
    {
        // `emit_leg`'s cloned `DesignDb` + `net_geoms` are the
        // probe phase's biggest avoidable resident — the scoped
        // block drops them before `jpeg_probe_chunks` peaks.
        let (db_emit, emit) = emit_leg(leg);
        let census = jpeg_route_census(leg, &emit);
        // Pre-registered route asserts — every literal transcribed
        // from the committed CLI extract (the measurement.md anchor
        // table); a divergence is a determinism/byte-identity
        // finding — stop, root-cause, do not re-pin silently.
        assert_eq!(leg.join.nets.len(), 46568);
        assert_eq!(r.unrouted.len(), 4123);
        assert_eq!((census.nopath, census.unattachable), (21347, 955));
        assert_eq!(r.iterations, 14);
        assert_eq!(
            r.iter_stats
                .iter()
                .map(|s| s.attempted.to_string())
                .collect::<Vec<_>>()
                .join(","),
            "46568,34735,22773,15260,11657,9938,16132,10965,8887,7699,14520,9227,7496,6607"
        );
        assert_eq!(
            r.iter_stats
                .iter()
                .map(|s| s.prov_collisions.to_string())
                .collect::<Vec<_>>()
                .join(","),
            "1326557,0,616305,545284,565477,0,803256,683142,611980,0,820027,650477,560117,0"
        );
        assert_eq!(
            census.blockers,
            "l0Obs=208 l0ObsPin=743 l0Net=8 l1Obs=2965 l1ObsPin=174 l1Net=9907 \
             l2Obs=36 l2Net=2824 l3Pin=1"
        );
        assert_eq!(
            (
                census.attach_pins,
                census.attach_attached,
                census.attach_refused,
                census.attach_not_attempted
            ),
            (166102, 131026, 955, 34121)
        );
        // Displacer posture ⇒ the blocker rip-up extension fired
        // three windows at iters 2/6/10 (`soft_iters=3` each).
        let ext = r
            .blocker_ext
            .as_ref()
            .expect("jpeg s4-i2: blocker_ext absent — displacer windows must have fired");
        assert_eq!(ext.windows.len(), 3);
        assert_eq!(
            ext.windows.iter().map(|w| w.fired_iter).collect::<Vec<_>>(),
            vec![2, 6, 10]
        );
        // DEF emit before the probe — the sha256 assert is the
        // byte-identity contract vs the committed CLI DEF.
        let out_dir = std::env::var_os("GRUS_DRT_JPEG_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| design_dir("jpeg").join("runs/drt-jpeg-residual-census"));
        std::fs::create_dir_all(&out_dir).expect("create jpeg probe out dir");
        let out = out_dir.join("jpeg.s4-i2.def");
        write_routed_def(&db_emit, &leg.tech, &placed_def("jpeg"), &out, 0)
            .expect("write jpeg s4-i2 DEF");
        let bytes = std::fs::read(&out).expect("read jpeg s4-i2 DEF");
        let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
        println!(
            "jpeg-s4-i2: def={} bytes={} xxh3={:#x} sha256={}",
            out.display(),
            bytes.len(),
            xxh3_64(&bytes),
            sha256
        );
        assert_eq!(
            sha256, JPEG_S4_I2_DEF_SHA256,
            "jpeg s4-i2 DEF drifted from the committed CLI route"
        );
    }
    let rep = jpeg_probe_chunks("jpeg-s4-i2", leg);
    probe_report_lines("jpeg-s4-i2", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, r);
    let xt = attach_crosstab_lines("jpeg-s4-i2", &rep, &leg.attach);
    let ar = attach_residual_census("jpeg-s4-i2", &leg.db, &rep, r, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "jpeg-s4-i2: AR| census must cover exactly the neg_attach_stub cell"
    );
    // The wave censuses' aggregate fields pin as literals — the
    // sibling field set (`wb.*`/`wr.*`/`wd.*`/`nw.*` incl. the
    // `nw.class_*` split and `wr.buckets`), transcribed from the
    // measured `jpeg.s4-i2.probe.log` (extract
    // `tests/designs/jpeg/jpeg.drt.jpeg-residual-census.s4-i2.log`).
    let wb = wave_blocker_census("jpeg-s4-i2", &leg.db, &rep, r, &leg.attach);
    let wr = wave_residual_census("jpeg-s4-i2", &rep, r, true);
    let wd = wave_death_census("jpeg-s4-i2", r, &leg.attach);
    let nw = wave_neg_census("jpeg-s4-i2", &leg.db, &rep, r, &leg.attach);
    assert!(
        wr.violations.is_empty(),
        "jpeg-s4-i2 wave-death invariant violations:\n{}",
        wr.violations.join("\n")
    );
    // Output-unchanged by construction, pinned anyway — the probe
    // ran against `&RouteDb` and cannot move the digest.
    assert_eq!(route_digest(r), JPEG_S4_I2_ROUTE_DIGEST);
    // `WB|` owner census: 2,925 paired / 1,198 unpaired unrouted
    // nets; 16,866 record entries (3,209 k0 + 917 k1 + 12,739 k2 +
    // 1 k3) — the kind-2 (`Net`) owner population is 75.6% of all
    // blocker records. The extension input is 8,843 distinct
    // committed kind-2 owners over 12,739 entries (2,262 also named
    // by the attach census; universe 12,338). Of the 16,596
    // `neg_wave` pins, 1,664 pair — naming 1,435 distinct kind-2
    // owners (544 attach-overlap).
    assert_eq!(wb.paired_nets, 2925);
    assert_eq!(wb.unpaired_nets, 1198);
    assert_eq!(wb.nw_paired, 1664);
    assert_eq!(wb.nw_kind2_owners, 1435);
    assert_eq!(wb.nw_overlap, 544);
    assert_eq!(wb.ext_owners, 8843);
    assert_eq!(wb.ext_entries, 12739);
    assert_eq!(wb.ext_committed, 8843);
    assert_eq!(wb.ext_overlap, 2262);
    assert_eq!(wb.attach_universe, 12338);
    assert_eq!(wb.rec_entries, 16866);
    assert_eq!(wb.rec_kind, [3209, 917, 12739, 1]);
    // `WX|`/`WE|` wave-residual census: 808 unpaired nets had zero
    // `NoPath` pins, 190 all-unattributed, 200 partial (4,481
    // unattributed pins total). Bucket histogram — `pocket_clean`
    // carries 2,566 pins, `attributed` 16,866, `attach_unseen`
    // 1,915, every other bucket empty. Three extension windows
    // fired (iters 2/6/10): 30,347 owner-window entries — 25,634
    // moved, 3,685 recommitted, 1,028 failed reroute, last commits
    // spanning iters 3..14. Surviving kind-2 walls: 5,549
    // ext_moved + 2,181 ext_recommitted + 599 window_new + 514
    // standing (968/293/115/59 of them `neg_wave`-paired).
    assert!(wr.ext_present);
    assert_eq!(wr.ext_windows, 3);
    assert_eq!(wr.ext_owners, 30347);
    assert_eq!(wr.ext_moved, 25634);
    assert_eq!(wr.ext_recommitted, 3685);
    assert_eq!(wr.ext_failed, 1028);
    assert_eq!((wr.ext_commit_lo, wr.ext_commit_hi), (3, 14));
    assert_eq!(wr.wall_classes, [5549, 2181, 0, 599, 0, 514]);
    assert_eq!(wr.wall_nw, [968, 293, 0, 115, 0, 59]);
    assert_eq!(wr.nopath0_nets, 808);
    assert_eq!(wr.all_unattributed_nets, 190);
    assert_eq!(wr.partial_nets, 200);
    assert_eq!(wr.unattributed_pins, 4481);
    assert_eq!(wr.buckets, [16866, 1915, 0, 0, 0, 2566, 0, 0]);
    // `WD|` wave-death census: 3,315 wave-death nets on the final
    // unrouted set, all `Exhausted`; 3,388 pockets / 19,432 pins,
    // 1,965,206 boundary arcs fully evaluated (0 truncated),
    // pocket-wall kinds 2,750 k0 + 116 k1 + 522 k2 (0 unattributed).
    // 497 distinct kind-2 wall owners — all routed, 185
    // attach-overlap, 242 ext-overlap. `pocket_clean` pins' primary
    // pockets: 2,566 pins, walls 2,133 k0 + 433 k2, 53 unattributed
    // `Net` owners over 36 nets.
    assert_eq!(wd.deaths, 3315);
    assert_eq!(wd.exhausted, 3315);
    assert_eq!(wd.backtrack, 0);
    assert_eq!(wd.reached_unseen, 0);
    assert_eq!(wd.pockets, 3388);
    assert_eq!(wd.pocket_wall_kind, [2750, 116, 522, 0]);
    assert_eq!(wd.pocket_unattributed, 0);
    assert_eq!(wd.pocket_truncated, 0);
    assert_eq!(wd.wall_owners.len(), 497);
    assert_eq!(wd.wall_attach_overlap, 185);
    assert_eq!(wd.wall_ext_overlap, 242);
    assert_eq!(wd.wall_routed, 497);
    assert_eq!(wd.reached_attach_pins, 0);
    assert_eq!(wd.pc_pins, 2566);
    assert_eq!(wd.pc_wall_kind, [2133, 0, 433, 0]);
    assert_eq!(wd.pc_wall_none, 0);
    assert_eq!(wd.pc_net_unattr, 53);
    assert_eq!(wd.pc_net_unattr_owners.len(), 36);
    // `NW|` wave-side residual census (`drt-neg-wave-postb1`
    // Phase A): the 17,063-pin `neg_wave*` population — all
    // `Exhausted` deaths, every pin attempted and wave-died inside
    // the last window's granted iters. Classification:
    // `pocket_geometric` dominates at 12,927 (75.8% — `Obs`-heavy
    // walls: pocketwall k0=14,149 of 17,063), `window_exhausted`
    // 3,854 (covered kind-2 walls; 2,174 inside the §6 w4-input
    // set), `ripupable` only 282 — every one pocketwall-sourced
    // (`ripup src pinwall=0`, coverage theorem 2 holds).
    // `w4 owners=9313` — a 4th window would fire on this posture.
    assert_eq!(nw.pins, 17063);
    assert_eq!(nw.missing, 0);
    assert_eq!(nw.diag_missing, 0);
    assert_eq!(nw.death_none, 0);
    assert_eq!(nw.death_exhausted, 17063);
    assert_eq!(nw.death_backtrack, 0);
    assert_eq!(nw.pinwall_kind, [142, 156, 1663, 1]);
    assert_eq!(nw.pinwall_none, 15101);
    assert_eq!(nw.pinwall_unpaired, 15101);
    assert_eq!(nw.pocketwall_kind, [14149, 3, 2911, 0]);
    assert_eq!(nw.pocketwall_none, 0);
    assert_eq!(nw.ext_hit, 3772);
    assert_eq!(nw.ext_attach, 1769);
    assert_eq!(nw.ext_wave, 3711);
    assert_eq!(nw.ext_surv, 2336);
    assert_eq!(nw.ext_att_only, 191);
    assert_eq!(nw.ext_miss, 13000);
    assert_eq!(nw.walls, [1052, 307, 0, 123, 0, 66]);
    assert_eq!(nw.att_in_win, 17063);
    assert_eq!(nw.att_post_win, 0);
    assert_eq!(nw.att_died_win, 17063);
    assert_eq!(nw.att_died_post, 0);
    assert_eq!(nw.att_winless, 0);
    assert_eq!(nw.class_ripupable, 282);
    assert_eq!(nw.class_window_exhausted, 3854);
    assert_eq!(nw.class_pocket_geometric, 12927);
    assert_eq!(nw.class_unattributed, 0);
    assert_eq!(nw.cause_class["neg_wave"], [224, 3766, 12606, 0]);
    assert_eq!(
        nw.cause_class["neg_wave_obs_frontier"],
        [36, 50, 263, 0]
    );
    assert_eq!(
        nw.cause_class["neg_wave_unattributed"],
        [22, 38, 58, 0]
    );
    assert_eq!(nw.ripup_src_pinwall, 0);
    assert_eq!(nw.ripup_src_pocketwall, 282);
    assert_eq!(nw.ripup_src_both, 0);
    assert_eq!(nw.wex_cov_ext, 3602);
    assert_eq!(nw.wex_cov_surv, 164);
    assert_eq!(nw.wex_cov_att_only, 88);
    assert_eq!(nw.wex_multi, 2416);
    assert_eq!(nw.wex_w4cov, 2174);
    assert_eq!(nw.wex_w4uncov, 1680);
    assert_eq!(nw.w4_attach, 926);
    assert_eq!(nw.w4_wave, 8843);
    assert_eq!(nw.w4_owners, 9313);
    // The measured decomposition — every named class pinned, zeros
    // included (a named class at 0 is evidence). `neg_wave*` pins
    // carry 76.5% of the 22,302-pin residual; the geometric floor
    // (`geom_*`) is 19.1%; `neg_attach_stub` 4.3%.
    assert_eq!(xt.cells.len(), 6, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 955);
    assert_eq!(
        xt.cells[&("neg_wave", "not_attempted_pre_attach")],
        16596
    );
    assert_eq!(
        xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
        349
    );
    assert_eq!(
        xt.cells[&("neg_wave_unattributed", "not_attempted_pre_attach")],
        118
    );
    assert_eq!(
        xt.cells[&("geom_met3_bridge", "not_attempted_pre_attach")],
        2698
    );
    assert_eq!(
        xt.cells[&("geom_pocket", "not_attempted_pre_attach")],
        1586
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
        5766
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
        1862
    );
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
        954
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
        955
    );
    // Summed distinct foreign `Net` owners on wall-capable offer
    // nodes — 980 at jpeg scale.
    assert_eq!(xt.offer_blk[&("neg_attach_stub", "blk_net")], 980);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 22302);
    // The guide covers every jpeg pin — no io-only unguided nets.
    assert_eq!(rep.unguided.len(), 0, "{:?}", rep.unguided);
    // The met3-bridge anchor: 290 bridged unions over the s4 unrouted
    // set, 136 nets still carry `geom_met3_bridge` pins.
    assert_eq!(
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).count(),
        290
    );
    assert_eq!(rep.net_counts()["geom_met3_bridge"], 136);
    // The measured decomposition — every named class pinned, zeros
    // included (a named class at 0 is evidence).
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 955);
    assert_eq!(class_counts["neg_wave"], 16596);
    assert_eq!(class_counts["geom_met3_bridge"], 2698);
    assert_eq!(class_counts["geom_pocket"], 1586);
    assert_eq!(class_counts["neg_wave_obs_frontier"], 349);
    assert_eq!(class_counts["neg_wave_unattributed"], 118);
    assert_eq!(class_counts["neg_attach_port"], 0);
    assert_eq!(class_counts["geom_disjoint"], 0);
    assert_eq!(class_counts["geom_no_in_region"], 0);
    assert_eq!(class_counts["geom_obs_sealed"], 0);
    assert_eq!(class_counts["geom_off_track"], 0);
    assert_eq!(class_counts["residual_attach_inconsistent"], 0);
    assert_eq!(class_counts["residual_missing_pin"], 0);
}

/// Ignored (measurement): the root-cause probe on the jpeg shipped-
/// default `--max-iters 2` route — `MazeConfig { max_iters: 2 }`,
/// the `drt-s4-posture-eval-head` CLI leg `jpeg.default-i2`
/// (12,647 unrouted nets / 22,719 failed pins). Same skeleton as
/// `test_unrouted_probe_jpeg_s4` minus the wave censuses —
/// `BothParties` never fires extension windows, so `blocker_ext`
/// is asserted absent (the sibling default-leg invariant) and the
/// `WB|`/`WX|`/`WE|`/`WD|`/`NW|` battery does not run. Optional per
/// the ticket's affordability rule — the leg and its DEF-sha256
/// byte-identity contract stay in-tree regardless.
///
/// WARNING: the bare filter `test_unrouted_probe_jpeg`
/// substring-matches BOTH jpeg legs — run this leg only with
/// `--skip test_unrouted_probe_jpeg_s4` (or under its exact name in
/// a separate invocation) so two jpeg routes never coexist on the
/// 16 GB host.
/// Run: `GRUS_DRT_JPEG_OUT=<main>/tests/designs/jpeg/runs/drt-jpeg-residual-census \
/// cargo test --release -p grus-eda-core --test drt \
/// test_unrouted_probe_jpeg -- --ignored --nocapture \
/// --skip test_unrouted_probe_jpeg_s4`.
#[test]
#[ignore]
fn test_unrouted_probe_jpeg() {
    use sha2::Digest as _;

    let leg = jpeg_default_i2_leg();
    let r = &leg.route;
    println!("jpeg-default-i2: route_ms={}", leg.route_ms);
    println!("jpeg-default-i2: route_digest={:#x}", route_digest(r));
    {
        let (db_emit, emit) = emit_leg(leg);
        let census = jpeg_route_census(leg, &emit);
        // Pre-registered route asserts — literals from the committed
        // `jpeg.drt.s4-posture-eval-head.default-i2.log` extract.
        assert_eq!(leg.join.nets.len(), 46568);
        assert_eq!(r.unrouted.len(), 12647);
        assert_eq!((census.nopath, census.unattachable), (16613, 6106));
        assert_eq!(r.iterations, 2);
        assert_eq!(
            r.iter_stats
                .iter()
                .map(|s| s.attempted.to_string())
                .collect::<Vec<_>>()
                .join(","),
            "46568,43142"
        );
        assert_eq!(
            r.iter_stats
                .iter()
                .map(|s| s.prov_collisions.to_string())
                .collect::<Vec<_>>()
                .join(","),
            "1326557,0"
        );
        assert_eq!(
            census.blockers,
            "l0Obs=191 l0ObsPin=447 l1Obs=1779 l1ObsPin=178 l1Net=8361 \
             l2Obs=28 l2Net=1474 l3Pin=1"
        );
        assert_eq!(
            (
                census.attach_pins,
                census.attach_attached,
                census.attach_refused,
                census.attach_not_attempted
            ),
            (166102, 112377, 6106, 47619)
        );
        // BothParties never fires windows — the sibling default-leg
        // invariant.
        assert!(r.blocker_ext.is_none());
        let out_dir = std::env::var_os("GRUS_DRT_JPEG_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|| design_dir("jpeg").join("runs/drt-jpeg-residual-census"));
        std::fs::create_dir_all(&out_dir).expect("create jpeg probe out dir");
        let out = out_dir.join("jpeg.default-i2.def");
        write_routed_def(&db_emit, &leg.tech, &placed_def("jpeg"), &out, 0)
            .expect("write jpeg default-i2 DEF");
        let bytes = std::fs::read(&out).expect("read jpeg default-i2 DEF");
        let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
        println!(
            "jpeg-default-i2: def={} bytes={} xxh3={:#x} sha256={}",
            out.display(),
            bytes.len(),
            xxh3_64(&bytes),
            sha256
        );
        assert_eq!(
            sha256, JPEG_DEFAULT_I2_DEF_SHA256,
            "jpeg default-i2 DEF drifted from the committed CLI route"
        );
    }
    let rep = jpeg_probe_chunks("jpeg-default-i2", leg);
    probe_report_lines("jpeg-default-i2", &rep, &leg.db);
    assert_probe_coverage(&rep, &leg.db, r);
    let xt = attach_crosstab_lines("jpeg-default-i2", &rep, &leg.attach);
    let ar = attach_residual_census("jpeg-default-i2", &leg.db, &rep, r, &leg.attach);
    assert_eq!(
        ar.pins,
        xt.cells.get(&("neg_attach_stub", "empty")).copied().unwrap_or(0),
        "jpeg-default-i2: AR| census must cover exactly the neg_attach_stub cell"
    );
    // Output-unchanged by construction, pinned anyway — the probe
    // ran against `&RouteDb` and cannot move the digest.
    assert_eq!(route_digest(r), JPEG_DEFAULT_I2_ROUTE_DIGEST);
    // The measured decomposition — every named class pinned, zeros
    // included, transcribed from `jpeg.default-i2.probe.log`
    // (extract `tests/designs/jpeg/jpeg.drt.jpeg-residual-census.
    // default-i2.log`). The `geom_*` floor is pin-identical to the
    // s4 leg's (2,698 + 1,586) — posture-invariant, as on picorv32.
    assert_eq!(xt.cells.len(), 6, "{:?}", xt.cells);
    assert_eq!(xt.cells[&("neg_attach_stub", "empty")], 6106);
    assert_eq!(
        xt.cells[&("neg_wave", "not_attempted_pre_attach")],
        11487
    );
    assert_eq!(
        xt.cells[&("neg_wave_obs_frontier", "not_attempted_pre_attach")],
        533
    );
    assert_eq!(
        xt.cells[&("neg_wave_unattributed", "not_attempted_pre_attach")],
        309
    );
    assert_eq!(
        xt.cells[&("geom_met3_bridge", "not_attempted_pre_attach")],
        2698
    );
    assert_eq!(
        xt.cells[&("geom_pocket", "not_attempted_pre_attach")],
        1586
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "not_in_tree")],
        36718
    );
    assert_eq!(
        xt.refusal_skips[&("neg_attach_stub", "foreign_gate_off")],
        12079
    );
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "tried")], 0);
    assert_eq!(xt.refusal_skips[&("neg_attach_stub", "immovable")], 0);
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "not_in_tree")],
        6083
    );
    assert_eq!(
        xt.refusal_pin_skips[&("neg_attach_stub", "foreign_gate_off")],
        6106
    );
    // Summed distinct foreign `Net` owners on wall-capable offer
    // nodes — 6,263 at jpeg default scale.
    assert_eq!(xt.offer_blk[&("neg_attach_stub", "blk_net")], 6263);
    assert_eq!(rep.nets.len(), 12647);
    assert_eq!(rep.nets.iter().map(|n| n.pins.len()).sum::<usize>(), 22719);
    assert_eq!(rep.unguided.len(), 0, "{:?}", rep.unguided);
    assert_eq!(
        rep.nets.iter().filter(|n| n.union == GuideUnion::Bridged).count(),
        355
    );
    assert_eq!(rep.net_counts()["geom_met3_bridge"], 136);
    let class_counts = rep.class_counts();
    assert_eq!(class_counts["neg_attach_stub"], 6106);
    assert_eq!(class_counts["neg_wave"], 11487);
    assert_eq!(class_counts["geom_met3_bridge"], 2698);
    assert_eq!(class_counts["geom_pocket"], 1586);
    assert_eq!(class_counts["neg_wave_obs_frontier"], 533);
    assert_eq!(class_counts["neg_wave_unattributed"], 309);
    assert_eq!(class_counts["neg_attach_port"], 0);
    assert_eq!(class_counts["geom_disjoint"], 0);
    assert_eq!(class_counts["geom_no_in_region"], 0);
    assert_eq!(class_counts["geom_obs_sealed"], 0);
    assert_eq!(class_counts["geom_off_track"], 0);
    assert_eq!(class_counts["residual_attach_inconsistent"], 0);
    assert_eq!(class_counts["residual_missing_pin"], 0);
}

/// `EO|` extension-window owner census (`drt-s4-drc-regression`
/// legs.md §format): one line per `(window, owner)` in stored order
/// plus one per `surviving_walls` entry and a summary — the owner
/// names/outcomes `RouteDb.blocker_ext` carries that no CLI log
/// prints. Lines start at column 0 with no leg-name prefix: the
/// format contract `drc_posture_diff.py` anchors on `^EO\|`, and
/// the committed extract is a `grep '^EO|'` of the run log.
fn print_eo_census(name: &str, db: &DesignDb, r: &RouteDb) {
    let Some(ext) = &r.blocker_ext else {
        println!("{name}: EO| absent");
        return;
    };
    let mut owners = 0usize;
    let (mut moved, mut recommitted, mut failed) = (0usize, 0usize, 0usize);
    for (wi, w) in ext.windows.iter().enumerate() {
        for o in &w.owners {
            owners += 1;
            match o.outcome {
                ExtOutcome::Moved => moved += 1,
                ExtOutcome::Recommitted => recommitted += 1,
                ExtOutcome::FailedReroute => failed += 1,
            }
            println!(
                "EO| window={} fired_iter={} net={} attach_src={} \
                 wave_src={} outcome={:?} commit_iter={}",
                wi + 1,
                w.fired_iter,
                guide_net_name(db, o.net),
                u8::from(o.attach_src),
                u8::from(o.wave_src),
                o.outcome,
                o.commit_iter,
            );
        }
    }
    for (net, class) in &ext.surviving_walls {
        println!("EO| wall class={class:?} net={}", guide_net_name(db, *net));
    }
    println!(
        "EO| summary windows={} owners={owners} moved={moved} \
         recommitted={recommitted} failed={failed} walls={}",
        ext.windows.len(),
        ext.surviving_walls.len(),
    );
}

/// The aes s4+displacer route leg for `drt-s4-drc-regression`
/// Phase A: the eval posture pair
/// (`--res-hist-step 4 --ripup-mode displacer`) routed in-process
/// so `RouteDb.blocker_ext` — the extension-window owner
/// names/outcomes no CLI log prints — is available for the
/// posture-diff attribution. Prints the CLI-identical unrouted
/// census (`guided=`/`unrouted`/`unrouted_kinds`/
/// `unrouted_blockers`/residual/`wirelength_um`/`via.*` lines —
/// every field `drc_posture_diff.py`'s census parser consumes;
/// `hull_masked` and the per-pin `fail` lines need `RouteGraphs`,
/// which the shared leg does not retain, and the parser does not
/// read them), the `EO|` owner census, and emits the routed DEF.
///
/// Output DEF: `$GRUS_DRT_REGRESSION_OUT/aes.s4.def` when the env
/// var is set (long-leg artifacts belong in the main checkout's
/// gitignored `runs/`), else
/// `tests/designs/aes/runs/drt-s4-drc-regression/aes.s4.def`.
/// Prints `def=`/`bytes=`/`xxh3=`/`sha256=` — the sha256 gate vs
/// eval `aes.s4.def` (`987e072d…`) picks `ext_window` vs
/// `ext_window_proxy` in the diff (legs.md §gate).
///
/// Determinism: two separate processes must print identical
/// `route_digest` and DEF `sha256` (acceptance); a divergence is
/// a determinism finding — stop and root-cause.
///
/// Release leg: the eval route_ms was 1,789,413 ms (~30 min).
/// Run: `GRUS_DRT_REGRESSION_OUT=<main>/tests/designs/aes/runs/drt-s4-drc-regression \
/// cargo test --release -p grus-eda-core --test drt \
/// test_drc_regression_probe_aes_s4 -- --ignored --nocapture`.
#[test]
#[ignore]
fn test_drc_regression_probe_aes_s4() {
    use sha2::Digest as _;

    let leg = s4_leg_for("aes");
    let r = &leg.route;
    let (db, report) = emit_leg(leg);
    println!("aes-s4: route_ms={}", leg.route_ms);
    println!("aes-s4: route_digest={:#x}", route_digest(r));
    // CLI-identical emit census (`main.rs` `== drt emit` block):
    // every field the posture diff's log parser reads. `hull_masked`
    // is the only dropped field — it lives on `RouteGraphs`, which
    // `shared_leg_cfg` does not retain.
    let projected: usize = r.nets.iter().map(|n| n.projected.len()).sum();
    let notch_fills: usize = r.nets.iter().map(|n| n.fills.len()).sum();
    println!(
        "guided={} routed={} unrouted={} projected={projected} collisions={} \
         area_patches={} area_residuals={} iterations={} route_ms={:.0} \
         notch_fills={notch_fills} notch_residuals={} hole_residuals={}",
        leg.join.nets.len(),
        report.routed,
        report.unrouted.len(),
        r.collisions.len(),
        r.area_patches,
        r.area_residuals.len(),
        r.iterations,
        leg.route_ms as f64,
        r.notch_residuals.len(),
        r.hole_residuals.len(),
    );
    println!(
        "iter_progress={}",
        r.iter_stats
            .iter()
            .map(|s| s.attempted.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    println!(
        "iter_prov={}",
        r.iter_stats
            .iter()
            .map(|s| s.prov_collisions.to_string())
            .collect::<Vec<_>>()
            .join(",")
    );
    let (mut nopath, mut unatt) = (0usize, 0usize);
    for u in &r.unrouted {
        for &(_, k) in &u.failed {
            match k {
                FailKind::NoPath => nopath += 1,
                FailKind::Unattachable => unatt += 1,
            }
        }
    }
    println!("unrouted_kinds NoPath={nopath} Unattachable={unatt}");
    {
        let kind = ["Obs", "ObsPin", "Net", "Pin"];
        let mut blk: std::collections::BTreeMap<(u8, u8), usize> =
            std::collections::BTreeMap::new();
        for u in &r.unrouted {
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
    for u in &r.unrouted {
        println!("  unrouted {}", guide_net_name(&leg.db, u.net));
    }
    for &(net, pin) in &r.stub_outside_cover {
        println!(
            "  stub_outside_cover {} {}",
            guide_net_name(&leg.db, net),
            pin_label(&leg.db, pin),
        );
    }
    for res in &r.area_residuals {
        println!(
            "  area_residual {} {} area={} bound={} region={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.area_dbu2,
            res.bound_dbu2,
            res.region,
        );
    }
    for res in &r.notch_residuals {
        println!(
            "  notch_residual {} {} a={:?} b={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.a,
            res.b,
        );
    }
    for res in &r.hole_residuals {
        println!(
            "  hole_residual {} {} area={} bound={} region={:?}",
            guide_net_name(&leg.db, res.net),
            leg.tech.strings
                .resolve(leg.tech.routing_layers[res.layer.0 as usize].name),
            res.area_dbu2,
            res.bound_dbu2,
            res.region,
        );
    }
    let ours_um = report.wire_length_dbu as f64 / db.dbu_per_micron.max(1) as f64;
    println!("wirelength_um ours={ours_um:.3} delegated=- delta=- baseline=-");
    for (cut, n) in &report.vias_per_cut {
        println!("via.{cut} ours={n}");
    }
    print_eo_census("aes-s4", &leg.db, r);

    let out_dir = std::env::var_os("GRUS_DRT_REGRESSION_OUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| design_dir("aes").join("runs/drt-s4-drc-regression"));
    std::fs::create_dir_all(&out_dir).expect("create regression out dir");
    let out = out_dir.join("aes.s4.def");
    write_routed_def(&db, &leg.tech, &placed_def("aes"), &out, 0)
        .expect("write aes s4 DEF");
    let bytes = std::fs::read(&out).expect("read aes s4 DEF");
    let sha256 = format!("{:x}", sha2::Sha256::digest(&bytes));
    println!(
        "aes-s4: def={} bytes={} xxh3={:#x} sha256={}",
        out.display(),
        bytes.len(),
        xxh3_64(&bytes),
        sha256,
    );

    // Structural asserts only — every numeric literal waits for the
    // measured extract (house convention: pin-after-measure).
    let ext = r.blocker_ext.as_ref().expect("aes s4: no blocker_ext report");
    assert!(
        !ext.windows.is_empty(),
        "aes s4: blocker_ext present but no window fired — EO census would be empty"
    );
}

/// Occupancy fail-proof (AGENTS §7.7): identical inputs, `Enabled` vs
/// `Disabled` — the outcomes must measurably differ somewhere (route
/// digest or post-hoc collision census), else occupancy constrains
/// nothing and the gate must go red.
#[test]
fn test_maze_occupancy() {
    let on = gcd_leg();
    let off = gcd_occ_off_leg();
    let on_census = overlap_census(&on.route.nets, &on.tech, &on.tracks, &on.vias).len();
    let off_census = overlap_census(&off.route.nets, &off.tech, &off.tracks, &off.vias).len();
    println!(
        "occupancy fail-proof: enabled digest={:#x} census={on_census} | disabled digest={:#x} census={off_census}",
        route_digest(&on.route),
        route_digest(&off.route),
    );
    assert_eq!(
        route_digest(&off.route),
        GCD_OCC_OFF_DIGEST,
        "disabled-mode route drifted — ResHist must be a no-op without foreign hits"
    );
    assert!(
        route_digest(&on.route) != route_digest(&off.route) || on_census != off_census,
        "disabling occupancy changed nothing — occupancy constrains no route"
    );
}

/// Mechanism-A prove-it-red at route level (`drt-res-hist` tests.md
/// §2): identical inputs, only `res_hist_step` differs — the
/// shipped default `RES_HIST_STEP_DEFAULT = 0` disables the history
/// term entirely (`pricing()` false), while the opt-in K2 pick
/// `RES_HIST_STEP` prices contested cells. gcd's soft iterations
/// have a nonzero prov-collision tail, so the accumulated history
/// must move at least one routing decision and the digests must
/// differ. The explicit-0 leg must also equal the shared leg's
/// route — the shipped default *is* the step-0 baseline.
#[test]
fn test_res_hist_step_divergence() {
    let leg = gcd_leg();
    let route_with = |step: u32| {
        route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                res_hist_step: step,
                ..leg.cfg
            },
        )
    };
    let on = route_with(RES_HIST_STEP);
    let off = route_with(0);
    assert_ne!(
        route_digest(&on),
        route_digest(&off),
        "res_hist_step {RES_HIST_STEP} vs 0 produced identical routes — the history term is inert on gcd"
    );
    assert_eq!(
        route_digest(&off),
        route_digest(&leg.route),
        "explicit res_hist_step = 0 drifted from the shipped default route"
    );
}

/// Attach-cost-aware wave steering (`drt-wave-steer`,
/// `docs/e6-negotiation.md` §3.4): `wave_steer` prices each attach
/// node's cheapest §3.2 offer inside `extend_once` — the shipped
/// default since `drt-wave-steer-default`. The gate that keeps
/// `OccMode::Disabled` byte-identical is `wave_steer && mode ==
/// Enabled` — under `Disabled` the offer table is never built and
/// every relaxation prices identically to the pre-change wave, so
/// the Disabled leg's pinned digest is the fail-proof.
/// `drt-wave-steer-bounded` adds `steer_surcharge`: both `Absolute`
/// and `RelativeMin` must stay inert here — the knob is dead config
/// without the offer table.
#[test]
fn test_wave_steer_disabled_inert() {
    let leg = gcd_leg();
    for surcharge in [SteerSurcharge::Absolute, SteerSurcharge::RelativeMin] {
        let r = route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                occ: OccMode::Disabled,
                wave_steer: true,
                steer_surcharge: surcharge,
                ..leg.cfg
            },
        );
        assert_eq!(
            route_digest(&r),
            GCD_OCC_OFF_DIGEST,
            "wave_steer({surcharge:?}) under OccMode::Disabled drifted — \
             the offer-table gate leaked"
        );
    }
}

/// `attach_block_price` is dead config unless `wave_steer` builds the
/// offer table: a non-default price under `wave_steer: false` must
/// reproduce the pinned unsteered gcd digest — the same inertness
/// posture as `--res-hist-step` without history demand. This is also
/// the opt-out byte-identity pin: `--no-wave-steer` resolves to this
/// config.
#[test]
fn test_attach_block_price_inert_without_steer() {
    let leg = gcd_leg();
    let r = route_nets(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &MazeConfig {
            wave_steer: false,
            attach_block_price: 1,
            ..leg.cfg
        },
    );
    assert_eq!(
        route_digest(&r),
        GCD_ROUTE_DIGEST_OFF,
        "attach_block_price without wave_steer moved the route — the knob is not dead config"
    );
}

/// `steer_surcharge` is dead config unless `wave_steer` builds the
/// offer table (`drt-wave-steer-bounded`): both `Absolute` and
/// `RelativeMin` under `wave_steer: false` must reproduce the pinned
/// unsteered gcd digest.
#[test]
fn test_steer_surcharge_inert_without_steer() {
    let leg = gcd_leg();
    for surcharge in [SteerSurcharge::Absolute, SteerSurcharge::RelativeMin] {
        let r = route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                wave_steer: false,
                steer_surcharge: surcharge,
                ..leg.cfg
            },
        );
        assert_eq!(
            route_digest(&r),
            GCD_ROUTE_DIGEST_OFF,
            "steer_surcharge {surcharge:?} without wave_steer moved the \
             route — the knob is not dead config"
        );
    }
}

/// Mechanism prove-it-red at route level: identical inputs, only
/// `wave_steer` differs. gcd measured (release, 2026-12-01, unbounded
/// `Absolute` semantics — `RelativeMin` is route-identical to it per
/// `drt-wave-steer-bounded`'s route-identity argument): the steered
/// route diverges — routed 199 / unrouted 70 vs the unsteered 189 /
/// 80 — because the surcharge reprices contested attach corridors
/// the unsteered wave never reconsidered. `drt-wave-steer-default`
/// flipped the shipped default to steered, so the comparison is now
/// `leg.route` (shipped steered) vs a fresh explicit-OFF route — the
/// `--no-wave-steer` reproduction. The leg is `#[ignore]`d: it is a
/// measurement leg, not a suite pin — the fixture-level pins in
/// `drt::maze::tests` carry the red/green evidence in-suite.
#[test]
#[ignore]
fn test_wave_steer_divergence() {
    let leg = gcd_leg();
    let unsteered = route_nets(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &MazeConfig {
            wave_steer: false,
            ..leg.cfg
        },
    );
    let (a, b) = (route_digest(&unsteered), route_digest(&leg.route));
    println!(
        "wave_steer divergence: unsteered={a:#x} steered={b:#x} unrouted {}/{}",
        unsteered.unrouted.len(),
        leg.route.unrouted.len(),
    );
    assert_ne!(
        a, b,
        "wave_steer left the gcd route bit-identical — steering is inert at route level"
    );
}

/// Determinism with steering on (§7.7): two full steered
/// `route_nets` calls at threads 1 vs 8 produce identical digests —
/// the `attach_w` build reads only attempt-constant state and the
/// offer table is computed once per attempt in pin order. The steered
/// legs carry the `RelativeMin` (bounded) default. Ignored for the
/// same runtime bound as `test_wave_steer_divergence`.
#[test]
#[ignore]
fn test_wave_steer_determinism() {
    let leg = gcd_leg();
    let route_steered = |threads: usize| {
        route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                wave_steer: true,
                threads,
                ..leg.cfg
            },
        )
    };
    let (t1, t8) = (route_steered(1), route_steered(8));
    assert_eq!(t1, t8, "steered routes differ across thread counts");
    assert_eq!(route_digest(&t1), route_digest(&t8));
}

/// Route-identity proof (`drt-wave-steer-bounded` tests.md §2):
/// `RelativeMin` subtracts a per-round constant from every goal's
/// surcharge, so `argmin(path + offer)` — and therefore the whole
/// route — must be bit-identical to `Absolute`. Same-session A/B on
/// gcd: identical digests, census, and iteration series. Ignored —
/// the `Absolute` leg still pays the unbounded flood (~15×
/// unsteered); run only on a measurement digest mismatch or for
/// spot verification, not in the default leg plan.
#[test]
#[ignore]
fn test_steer_surcharge_absolute_parity_gcd() {
    let leg = gcd_leg();
    let route_steered = |surcharge: SteerSurcharge| {
        route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                wave_steer: true,
                steer_surcharge: surcharge,
                ..leg.cfg
            },
        )
    };
    let (abs, rel) = (
        route_steered(SteerSurcharge::Absolute),
        route_steered(SteerSurcharge::RelativeMin),
    );
    println!(
        "steer_surcharge parity: absolute={:#x} relative-min={:#x} \
         unrouted {}/{} iters={:?}/{:?}",
        route_digest(&abs),
        route_digest(&rel),
        abs.unrouted.len(),
        rel.unrouted.len(),
        abs.iter_stats
            .iter()
            .map(|s| (s.attempted, s.routed, s.prov_collisions))
            .collect::<Vec<_>>(),
        rel.iter_stats
            .iter()
            .map(|s| (s.attempted, s.routed, s.prov_collisions))
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        route_digest(&abs),
        route_digest(&rel),
        "RelativeMin moved a winner — the route-identity argument failed"
    );
    assert_eq!(abs.unrouted, rel.unrouted, "unrouted census diverged");
    assert_eq!(abs.iter_stats, rel.iter_stats, "iter series diverged");
}

/// Ignored (measurement): the wave-steered gcd leg — same inputs as
/// `test_maze_census`; since `drt-wave-steer-default` the steered
/// `RelativeMin` route IS the shared default leg (`steer_leg_for`
/// delegates to `leg_for`). Prints the census plus the per-net
/// unrouted block (same shape as `maze_census`, so OFF/ON logs diff
/// cleanly) and the `steer_paid`/`steer_blocked` attach counters
/// (stderr `drt: attach` lines); the digest is recorded in
/// `docs/results.md`, not pinned here. Shares the leg with
/// `test_unrouted_probe_gcd_steer` — run both filters in ONE `cargo
/// test` invocation so the route executes once.
#[test]
#[ignore]
fn test_maze_census_steer_gcd() {
    maze_census_steer("gcd");
}

/// Ignored (runtime): the wave-steered picorv32 leg — same bound as
/// `test_maze_census_picorv32`; the steered `RelativeMin` route is
/// the shared default leg since `drt-wave-steer-default`
/// (`steer_leg_for` delegates to `leg_for`). Run under `--release`;
/// the measurement card reads the census and steer counters from
/// this output. Shares the leg with
/// `test_unrouted_probe_picorv32_steer` — run both filters in ONE
/// `cargo test` invocation so the steered route executes once.
#[test]
#[ignore]
fn test_maze_census_steer_picorv32() {
    maze_census_steer("picorv32");
}

/// Prints the steered leg's census — the route already ran inside
/// `steer_leg_for`'s `OnceLock` init, so this is a pure read plus
/// the measurement print (no asserts; steered output is
/// configuration-dependent and recorded in `docs/results.md`).
fn maze_census_steer(name: &str) {
    let leg = steer_leg_for(name);
    let (db, join, r, ms) = (&leg.db, &leg.join, &leg.route, leg.route_ms);
    let pins_connected: usize = r.nets.iter().map(|n| n.connected.len()).sum();
    let projected: usize = r.nets.iter().map(|n| n.projected.len()).sum();
    println!("== {name} maze census (wave_steer) ==");
    println!(
        "{name}: guided={} routed={} pins_connected={pins_connected} projected={projected} unrouted={} collisions={} iterations={} ms={ms} digest={:#x}",
        join.nets.len(),
        r.nets.len(),
        r.unrouted.len(),
        r.collisions.len(),
        r.iterations,
        route_digest(r),
    );
    println!(
        "{name}: iter_progress={} iter_prov={}",
        r.iter_stats
            .iter()
            .map(|s| s.attempted.to_string())
            .collect::<Vec<_>>()
            .join(","),
        r.iter_stats
            .iter()
            .map(|s| s.prov_collisions.to_string())
            .collect::<Vec<_>>()
            .join(","),
    );
    for u in &r.unrouted {
        let kinds: Vec<String> = u
            .failed
            .iter()
            .map(|&(p, k)| format!("{}:{k:?}", pin_label(db, p)))
            .collect();
        println!("  unrouted {} pins={kinds:?}", net_name(db, u.net));
    }
}

/// §2.4 displacer rip-up A/B (`drt-displacer-ripup` tests.md §3a/§3c):
/// identical inputs, only `MazeConfig::ripup` differs. `BothParties`
/// is the shipped default — its digest must equal the pinned
/// production route; `Displacer` must move gcd's route (the prov
/// tail is nonzero, so the bad-set difference is exercised) with a
/// non-increasing `attempted` sequence (`bad[i+1] ⊆ bad[i]` — a kept
/// net can never be pulled back in) and a clean end state.
/// `ResHistOnly` at `res_hist_step = 0` resolves to both-parties —
/// the step-0 route cannot move even if the default posture flips.
#[test]
fn test_displacer_ripup_divergence() {
    let leg = gcd_leg();
    let route_with = |ripup: RipupMode, res_hist_step: u32| {
        route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                ripup,
                res_hist_step,
                ..leg.cfg
            },
        )
    };
    let both = route_with(RipupMode::BothParties, leg.cfg.res_hist_step);
    let disp = route_with(RipupMode::Displacer, leg.cfg.res_hist_step);
    let rh0 = route_with(RipupMode::ResHistOnly, 0);
    assert_eq!(
        route_digest(&both),
        GCD_ROUTE_DIGEST,
        "BothParties is the shipped default — the A/B baseline must equal the pinned production route"
    );
    assert_ne!(
        route_digest(&disp),
        route_digest(&both),
        "displacer rip-up produced an identical route on gcd — the bad-set difference was never exercised"
    );
    // `bad[i+1] ⊆ bad[i]` holds except at each blocker rip-up
    // extension window's grant boundary (`drt-neg-wave-residual`
    // Phase B): the window re-queues committed blocker-owner nets
    // next to the failed set, so `attempted` may rise once per
    // window — at iteration `max_iters + j · (SOFT_ITERS + 1)`
    // for each fired window j.
    let max_iters = leg.cfg.max_iters as usize;
    let grant = ATTACH_EXT_SOFT_ITERS as usize + 1;
    assert!(
        disp.iter_stats
            .windows(2)
            .enumerate()
            .all(|(k, w)| {
                let it = k + 1;
                let window_boundary = it >= max_iters
                    && (it - max_iters).is_multiple_of(grant)
                    && (it - max_iters) / grant < ATTACH_EXT_MAX_WINDOWS as usize;
                window_boundary || w[0].attempted >= w[1].attempted
            }),
        "displacer attempted sequence rose — a kept net was pulled back into bad: {:?}",
        disp.iter_stats
    );
    let last = disp.iter_stats.last().expect("at least one iteration");
    assert_eq!(last.prov_collisions, 0);
    assert!(disp.collisions.is_empty());
    assert!(disp.pin_collisions.is_empty());
    assert_eq!(
        route_digest(&rh0),
        GCD_ROUTE_DIGEST,
        "ResHistOnly at res_hist_step = 0 must resolve to both-parties — the step-0 route cannot move"
    );
    println!(
        "displacer A/B: both iters={:?} | disp iters={:?} unrouted={}",
        both.iter_stats
            .iter()
            .map(|s| (s.attempted, s.prov_collisions))
            .collect::<Vec<_>>(),
        disp.iter_stats
            .iter()
            .map(|s| (s.attempted, s.prov_collisions))
            .collect::<Vec<_>>(),
        disp.unrouted.len(),
    );
}

/// `OccMode::Disabled` never calls `probe_collisions`, so
/// `displacers` stays empty and every `RipupMode` degenerates to the
/// same `failed`-only `bad` — the byte-identity pin for the spec's
/// hard constraint (`docs/e6-negotiation.md` §2.4).
#[test]
fn test_displacer_ripup_occ_disabled() {
    let leg = gcd_leg();
    let off = route_nets(
        &leg.db,
        &leg.tech,
        &leg.tracks,
        &leg.join,
        LOADED_OPTS,
        &leg.vias,
        &MazeConfig {
            occ: OccMode::Disabled,
            ripup: RipupMode::Displacer,
            ..leg.cfg
        },
    );
    assert_eq!(
        route_digest(&off),
        GCD_OCC_OFF_DIGEST,
        "OccMode::Disabled route drifted under RipupMode::Displacer"
    );
}

/// Determinism with nonzero evidence (§7.7): two full `route_nets`
/// calls produce an identical `RouteDb` and identical digest on both
/// designs.
#[test]
fn test_maze_determinism() {
    maze_determinism("gcd");
}

/// Ignored (runtime): two full picorv32 routes, same bound as the
/// census — see `test_maze_census_picorv32` and docs/results.md.
#[test]
#[ignore]
fn test_maze_determinism_picorv32() {
    maze_determinism("picorv32");
}

fn maze_determinism(name: &str) {
    {
        let leg = leg_for(name);
        let r1 = &leg.route;
        let (r2, c2) = route_fresh(leg);
        assert!(
            !r1.nets.is_empty(),
            "{name}: empty route set proves nothing"
        );
        assert_ne!(route_digest(r1), 0, "{name}: zero digest");
        assert_eq!(r1, &r2, "{name}: nondeterministic routes");
        assert_eq!(route_digest(r1), route_digest(&r2));
        // The census folds in `bad` order from the same parallel
        // outcomes — it must be as deterministic as the route.
        assert_eq!(leg.attach, c2, "{name}: nondeterministic attach census");
    }
}

/// Digest coverage fail-proof (AGENTS §7.7): `iter_stats` is a
/// deterministic output serialized into `route_digest` — flip one
/// field and the digest must move, else the new record is invisible
/// to the determinism gate. `IterStat.wave` is the exception by
/// design (`drt-neg-wave-frontier-clean`): the wave-death census
/// is evidence-only, so flipping it must NOT move the digest.
#[test]
fn test_route_digest_covers_iter_stats() {
    let a = RouteDb {
        iter_stats: vec![IterStat {
            attempted: 3,
            routed: 3,
            prov_collisions: 0,
            wave: Default::default(),
        }],
        ..RouteDb::default()
    };
    let mut b = a.clone();
    b.iter_stats[0].prov_collisions = 1;
    assert_ne!(route_digest(&a), route_digest(&b));
    let mut c = a.clone();
    c.iter_stats[0].wave.deaths = 1;
    assert_eq!(route_digest(&a), route_digest(&c));
}

#[test]
fn test_route_digest_covers_pin_collisions() {
    let a = RouteDb::default();
    let mut b = a.clone();
    b.pin_collisions.push(grus_eda_core::drt::maze::Collision {
        a: NetId(1),
        b: NetId(2),
        layer: LayerId(0),
        line: 1000,
        lo: 1900,
        hi: 2100,
    });
    assert_ne!(route_digest(&a), route_digest(&b));
}

/// `GRUS_DRT_MEM` census fail-proof (`drt-scale-memory` commit 1):
/// the capacity walk must read nonzero, internally consistent bytes
/// on the structures it reports — a census returning 0 makes the
/// whole measurement worthless. Asserts the floor (`Σ len × size_of`,
/// capacity ≥ len), never a literal: sizes legitimately move with
/// later changes.
#[test]
fn test_mem_census_sanity() {
    let (tech, db, tracks, _join, graphs, vias) = load_routed_inputs("gcd");
    let graphs_b = grus_eda_core::drt::graph::route_graphs_bytes(&graphs);
    let topos_b =
        grus_eda_core::drt::maze::topos_footprint_bytes(&db, &tech, &tracks, &graphs, &vias);
    println!("gcd mem census: route_graphs={graphs_b} topos={topos_b}");
    let min_graphs: usize = graphs
        .nets
        .iter()
        .map(|g| {
            use grus_eda_core::drt::graph::{RouteEdge, RouteNode, ViaEdge};
            g.nodes.len() * std::mem::size_of::<RouteNode>()
                + g.edges.len() * std::mem::size_of::<RouteEdge>()
                + g.via_edges.len() * std::mem::size_of::<ViaEdge>()
        })
        .sum();
    assert!(graphs_b > 0, "route_graphs_bytes read zero");
    assert!(
        graphs_b >= min_graphs,
        "route_graphs_bytes {graphs_b} under the len floor {min_graphs}"
    );
    assert!(topos_b > 0, "topos_footprint_bytes read zero");
}

// ---------------------------------------------------------------------------
// Rayon determinism (drt-rayon)
//
// The drt parallel sections run inside a per-call thread pool whose
// size is an explicit `threads` input (`drt::pool`): the route legs
// read `MazeConfig::threads`, and `build_route_graphs_ext` /
// `apply_routes` / `write_routed_def` take a `threads` parameter —
// `0` is rayon's default. Build and emit are pinned byte-identical
// across thread counts; the route loop's contract is determinism
// under a *fixed* thread count plus a collision-free end state —
// serial identity across counts is a named non-goal (same-iteration
// searches run against the iteration-start snapshot, so the
// committed stream is a function of pool size).
// ---------------------------------------------------------------------------

/// Graph build folds per-net partials in `join.nets` order — the
/// emitted `RouteGraphs` must be byte-identical between a
/// single-threaded and a multi-threaded pool. The Debug-format
/// comparison covers every field including order.
#[test]
fn test_rayon_graphs_serial_identity() {
    let (tech, db, tracks, _) = load("gcd");
    let (_, join) = load_guide(&db, &tech, "gcd");
    let graphs = |threads: usize| {
        format!(
            "{:?}",
            grus_eda_core::drt::graph::build_route_graphs_ext(
                &db,
                &tech,
                &tracks,
                &join,
                grus_eda_core::drt::graph::GraphOpts {
                    spare_above: 1,
                    escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
                },
                threads,
            )
        )
    };
    assert_eq!(graphs(1), graphs(8), "graph build diverged under 8 threads");
}

/// The streamed attach pass's contract (`docs/e6-drt.md` §7
/// "Resident footprint"): `build_net_graph` per net is a pure
/// function of the shared inputs — occupancy never enters the build —
/// so the per-attempt rebuild is bit-identical to the bulk
/// `build_route_graphs_ext` output. Asserts `PartialEq` per net plus
/// the streamed `RouteGraphs` census (every field but `nets`, which
/// stays empty by construction), under both pool sizes the rebuild
/// can run inside.
#[test]
fn test_net_graph_rebuild_identity() {
    let (tech, db, tracks, _) = load("gcd");
    let (_, join) = load_guide(&db, &tech, "gcd");
    let vias = via_table(&tech, &db).unwrap();
    let opts = grus_eda_core::drt::graph::GraphOpts {
        spare_above: 1,
        escape: Some(grus_eda_core::drt::graph::EscapeCfg::DEFAULT),
    };
    let bulk =
        grus_eda_core::drt::graph::build_route_graphs_ext(&db, &tech, &tracks, &join, opts, 0);
    assert_eq!(bulk.nets.len(), join.nets.len());
    let hull = HullMask::new(&db, &tech);
    for (i, &(net, ref boxes)) in join.nets.iter().enumerate() {
        let mut scratch = Vec::new();
        let nb = grus_eda_core::drt::graph::build_net_graph(
            &db, &tech, &tracks, &hull, net, boxes, opts, &mut scratch,
        );
        assert_eq!(nb.graph, bulk.nets[i], "rebuilt graph diverged at index {i}");
    }
    let mut streamed = Vec::new();
    for threads in [1, 8] {
        let (census, _route_db, _attach) = route_nets_with_progress(
            &db,
            &tech,
            &tracks,
            &join,
            opts,
            &vias,
            &MazeConfig {
                threads,
                ..MazeConfig::default()
            },
            None,
        );
        streamed.push(format!("{census:?}"));
    }
    assert_eq!(
        streamed[0], streamed[1],
        "streamed census diverged under 8 threads"
    );
    let bulk_census = format!("{:?}", {
        let mut b = bulk.clone();
        b.nets.clear();
        b
    });
    assert_eq!(streamed[0], bulk_census, "streamed census != bulk census");
}

/// The route loop's named invariant: snapshot-search / ordered-commit
/// makes the committed stream a pure function of the inputs, so the
/// output is deterministic at *any* thread count — threads=1,
/// threads=8, and a second 8-thread run must all agree on the
/// `route_digest` serialization (geometry, connectivity, iteration
/// stats), with a collision-free end state and an identical unrouted
/// census.
#[test]
fn test_rayon_route_determinism() {
    let leg = gcd_leg();
    let route = |threads: usize| {
        let (_graphs, route_db, attach) = route_nets_with_progress(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                threads,
                ..leg.cfg
            },
            None,
        );
        (route_db, attach)
    };
    let (r1, c1) = route(1);
    let (r2, c2) = route(8);
    let (r3, c3) = route(8);
    assert_ne!(route_digest(&r1), 0, "zero digest proves nothing");
    for (i, r) in [&r1, &r2, &r3].iter().enumerate() {
        assert!(
            r.collisions.is_empty(),
            "arm {i}: routed end state has {} residual collisions",
            r.collisions.len()
        );
    }
    assert_eq!(
        route_digest(&r1),
        route_digest(&r2),
        "threads=1 vs threads=8 route output diverged"
    );
    assert_eq!(
        route_digest(&r2),
        route_digest(&r3),
        "two 8-thread runs diverged"
    );
    assert_eq!(
        r1.unrouted, r2.unrouted,
        "unrouted census differs across thread counts"
    );
    // The attach census folds serially in `bad` order from the same
    // ordered parallel outcomes — thread-count independent like the
    // route itself (`drt-attach-refusal-census`).
    assert_eq!(c1, c2, "attach census differs across thread counts");
    assert_eq!(c2, c3, "attach census differs across repeat runs");
    println!(
        "gcd rayon route: digest={:#x} routed={} unrouted={} collisions={} iterations={}",
        route_digest(&r1),
        r1.nets.len(),
        r1.unrouted.len(),
        r1.collisions.len(),
        r1.iterations
    );
}

/// The displacer's `BTreeSet<NetId>` → `BTreeSet<usize>` → `Vec`
/// ordering must not leak thread-count nondeterminism into the
/// committed stream (`drt-displacer-ripup` tests.md §5): threads 1
/// vs 8 agree on the `Displacer` route digest.
#[test]
fn test_displacer_rayon_determinism() {
    let leg = gcd_leg();
    let route = |threads: usize| {
        route_nets(
            &leg.db,
            &leg.tech,
            &leg.tracks,
            &leg.join,
            LOADED_OPTS,
            &leg.vias,
            &MazeConfig {
                threads,
                ripup: RipupMode::Displacer,
                ..leg.cfg
            },
        )
    };
    let r1 = route(1);
    let r8 = route(8);
    assert!(
        r1.iter_stats[0].prov_collisions > 0,
        "the displacer arm must exercise the collision path"
    );
    assert_eq!(
        route_digest(&r1),
        route_digest(&r8),
        "displacer route diverged across thread counts"
    );
    assert!(r1.collisions.is_empty());
}

// ---------------------------------------------------------------------------
// Routed DEF emission + self-DRC gate
// ---------------------------------------------------------------------------

use grus_eda_core::drc::ShapeSrc;
use grus_eda_core::drc::geom::assemble;
use grus_eda_core::drc::report::{Family, SubsetReport, run_all};
use grus_eda_core::drt::emit::{EmitReport, apply_routes, preemit_check, write_routed_def};

/// Clone `leg.db`, apply the shared `leg.route` into it — the emit
/// half of the gate. Route re-execution is never part of emit; the
/// clone keeps `apply_routes`' `net_geoms` writes off shared state.
fn emit_leg(leg: &'static RoutedLeg) -> (DesignDb, EmitReport) {
    let mut db = leg.db.clone();
    let guided: Vec<NetId> = leg.join.nets.iter().map(|&(n, _)| n).collect();
    let report =
        apply_routes(&mut db, &leg.tech, &guided, &leg.route, &leg.vias, 0).expect("apply_routes");
    (db, report)
}

fn tmp_def(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!("grus-drt-emit-{}-{tag}.def", std::process::id()))
}

fn placed_def(name: &str) -> PathBuf {
    require(design_dir(name).join(format!("{name}.placed.def")))
}

/// The gate sequence: write → re-parse → assemble → `run_all`. The
/// re-parse (`db2`, not `db`) is deliberate — it forces the emitted
/// text through `parse_net_wire`/`resolve_def_via`, so broken grammar
/// or dropped conns surface as parse errors, not wrong geometry.
fn self_drc(out: &Path, tech: &TechDb) -> (DesignDb, SubsetReport) {
    let db2 = parse_def(out, tech, None).expect("emitted DEF re-parses");
    let drc = assemble(&db2, tech).expect("assemble");
    let report = run_all(&drc, tech, &db2.strings);
    (db2, report)
}

fn findings_total(report: &SubsetReport) -> usize {
    report.rules.iter().map(|o| o.findings.len()).sum()
}

fn print_gate(name: &str, report: &SubsetReport) {
    println!("{name} self_drc findings_total={}", findings_total(report));
    for o in &report.rules {
        if o.findings.is_empty() {
            continue;
        }
        println!(
            "  rule={} layer={} candidates={} findings={}",
            o.rule,
            o.layer.as_deref().unwrap_or("-"),
            o.candidates,
            o.findings.len()
        );
        for f in &o.findings {
            println!("    {f:?}");
        }
    }
}

/// Wire/via totals across all nets — the gate's non-vacuity evidence.
fn geom_totals(db: &DesignDb) -> (usize, usize) {
    (
        db.net_geoms.iter().map(|g| g.wire_rects.len()).sum(),
        db.net_geoms.iter().map(|g| g.vias.len()).sum(),
    )
}

/// The structural census vs `<d>.drt.reference.json` — informational
/// signed deltas against the delegated (same-guide) variant, baseline
/// as context. Asserts stay on the non-vacuity properties: emitted
/// cut names are real tech cut layers, totals are nonzero, and both
/// reference variants carry a mappable via census.
fn print_emit_census(name: &str, tech: &TechDb, db: &DesignDb, report: &EmitReport) {
    let cut_names: std::collections::BTreeSet<String> = tech
        .cut_layers
        .iter()
        .map(|c| tech.strings.resolve(c.name).to_string())
        .collect();
    let refj = load_drt_ref(name);
    let by_cut = |variant: &str| -> BTreeMap<String, u64> {
        let v = &refj["variants"][variant];
        let census = v["vias_per_cut_layer"]
            .as_object()
            .unwrap_or_else(|| panic!("{name}: variants.{variant}.vias_per_cut_layer missing"));
        let meaning = v["via_names_meaning"]
            .as_object()
            .unwrap_or_else(|| panic!("{name}: variants.{variant}.via_names_meaning missing"));
        let mut out = BTreeMap::new();
        for (via_name, count) in census {
            let cut = meaning
                .get(via_name)
                .and_then(|m| m.as_str())
                .unwrap_or("<unknown>");
            *out.entry(cut.to_string()).or_default() += count.as_u64().unwrap();
        }
        out
    };
    let delegated = by_cut("delegated");
    let baseline = by_cut("baseline");

    let um = report.wire_length_dbu as f64 / db.dbu_per_micron.max(1) as f64;
    let wl = |v: &serde_json::Value| {
        v["total_wirelength_um"]
            .as_f64()
            .unwrap_or_else(|| panic!("{name}: total_wirelength_um missing"))
    };
    let del_wl = wl(&refj["variants"]["delegated"]);
    let base_wl = wl(&refj["variants"]["baseline"]);
    println!("== {name} emit census ==");
    println!(
        "wirelength_um ours={um:.3} delegated={del_wl:.3} delta={:+.3} baseline={base_wl:.3}",
        um - del_wl
    );
    let mut cuts: std::collections::BTreeSet<String> =
        report.vias_per_cut.keys().cloned().collect();
    cuts.extend(delegated.keys().cloned());
    cuts.extend(baseline.keys().cloned());
    for cut in &cuts {
        let ours = report.vias_per_cut.get(cut).copied().unwrap_or(0) as i64;
        let del = delegated.get(cut).copied();
        let base = baseline.get(cut).copied();
        println!(
            "via.{cut:<6} ours={ours} delegated={} delta={} baseline={}",
            del.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
            del.map(|v| format!("{:+}", ours - v as i64))
                .unwrap_or_else(|| "-".into()),
            base.map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
        );
    }
    assert!(!report.vias_per_cut.is_empty(), "{name}: no vias emitted");
    for cut in report.vias_per_cut.keys() {
        assert!(
            cut_names.contains(cut),
            "{name}: emitted cut name {cut} is not a tech cut layer"
        );
    }
    assert!(
        cuts.iter().filter(|c| cut_names.contains(*c)).count() >= 3,
        "{name}: reference census maps to <3 real cut layers: {cuts:?}"
    );
}

/// Emit → write → re-parse → `run_all` on the shared leg — the
/// shared body of the gcd/picorv32 gate tests. Returns the leg's
/// `RouteDb` so a caller can assert on the min-area patch census.
fn emit_gate(leg: &'static RoutedLeg) -> &'static RouteDb {
    let name = leg.name;
    let tech = &leg.tech;
    let (db, report) = emit_leg(leg);
    let route_db = &leg.route;
    let (rects, vias) = geom_totals(&db);
    println!(
        "{name}: routed={} unrouted={} wire_rects={rects} vias={vias} wirelength_dbu={} area_patches={} area_residuals={}",
        report.routed,
        report.unrouted.len(),
        report.wire_length_dbu,
        route_db.area_patches,
        route_db.area_residuals.len(),
    );
    for n in &report.unrouted {
        println!("  unrouted {n}");
    }
    for r in &route_db.area_residuals {
        println!(
            "  area_residual {} {} area={} bound={} region={:?}",
            net_name(&db, r.net),
            tech.strings
                .resolve(tech.routing_layers[r.layer.0 as usize].name),
            r.area_dbu2,
            r.bound_dbu2,
            r.region,
        );
    }
    assert!(rects > 0 && vias > 0, "{name}: empty emission — vacuous gate");
    print_emit_census(name, tech, &db, &report);

    let out = tmp_def(&format!("{name}-gate"));
    write_routed_def(&db, tech, &placed_def(name), &out, 0).expect("write routed DEF");
    let (db2, drc_report) = self_drc(&out, tech);
    print_gate(name, &drc_report);

    // Non-vacuity: every checked family actually saw candidates — a
    // gate that checks nothing proves nothing.
    for family in [
        Family::Width,
        Family::Spacing,
        Family::Enclosure,
        Family::Area,
    ] {
        let candidates: usize = drc_report
            .rules
            .iter()
            .filter(|o| o.family == family)
            .map(|o| o.candidates)
            .sum();
        assert!(candidates > 0, "{name}: {family:?} family checked nothing");
    }
    // Determinism: a second `run_all` over the same assembled design
    // repeats the report verbatim.
    let drc2 = assemble(&db2, tech).expect("assemble");
    assert_eq!(drc_report, run_all(&drc2, tech, &db2.strings));

    // Byte stability on the design under test itself: the re-parsed
    // geometry re-emits to the same bytes (`out` is its own template,
    // so this exercises the NETS-splice fixed point).
    let out2 = tmp_def(&format!("{name}-gate2"));
    write_routed_def(&db2, tech, &out, &out2, 0).expect("re-emit");
    assert_eq!(
        std::fs::read(&out).unwrap(),
        std::fs::read(&out2).unwrap(),
        "{name}: write → parse → write is not byte-stable"
    );

    let firing: Vec<String> = drc_report
        .rules
        .iter()
        .filter(|o| !o.findings.is_empty())
        .map(|o| format!("{}:{}", o.rule, o.findings.len()))
        .collect();
    assert!(
        firing.is_empty(),
        "{name}: self-DRC findings on our emitted DEF: {firing:?}"
    );
    route_db
}

/// The byte-stable roundtrip — the acceptance's write → parse → write
/// → identical. `out2` uses `out1` as its own template, exercising the
/// fixed point rather than only the placed template.
#[test]
fn test_emit_roundtrip_gcd() {
    let leg = gcd_leg();
    let tech = &leg.tech;
    let (db, report) = emit_leg(leg);
    assert_eq!(report.routed, leg.route.nets.len());
    // The unrouted set is pinned by the e2e golden — a drift names the
    // differing nets in the failure rather than re-baselining a count.
    let golden_unrouted: BTreeSet<String> = j_arr(
        &load_ours_ref("gcd")["ours_router"]["unrouted"],
        "ours_router.unrouted",
    )
    .iter()
    .filter_map(|v| v.as_str().map(str::to_string))
    .collect();
    assert_eq!(
        BTreeSet::from_iter(report.unrouted.iter().cloned()),
        golden_unrouted,
        "gcd: unrouted set diverges from the committed golden"
    );
    assert!(report.wire_length_dbu > 0);
    let (rects, vias) = geom_totals(&db);
    assert!(rects > 0 && vias > 0);

    let out1 = tmp_def("gcd-rt1");
    let out2 = tmp_def("gcd-rt2");
    write_routed_def(&db, tech, &placed_def("gcd"), &out1, 0).expect("write out1");
    let db2 = parse_def(&out1, tech, None).expect("re-parse out1");
    assert_eq!(
        db2.net_geoms, db.net_geoms,
        "re-parsed net_geoms differ from applied geometry"
    );
    write_routed_def(&db2, tech, &out1, &out2, 0).expect("write out2");
    assert_eq!(
        std::fs::read(&out1).unwrap(),
        std::fs::read(&out2).unwrap(),
        "write → parse → write is not byte-stable"
    );
}

/// The acceptance gate: `run_all` reports zero findings across all 50
/// subset rules on our own emitted DEF — the same bar `tests/drc.rs`
/// puts on TritonRoute's. This is our 50-rule lef-expressible subset
/// on our DEF; the full Magic deck check belongs to `e6-drt-e2e`.
#[test]
fn test_emit_selfdrc_gcd() {
    let route_db = emit_gate(gcd_leg());
    // gcd's gate was 0 before the patch — a residual appearing here
    // is a patch regression to investigate, not a count to re-pin.
    assert!(
        route_db.area_residuals.is_empty(),
        "gcd: min-area residuals on a clean gate: {:?}",
        route_db.area_residuals
    );
    assert!(
        route_db.notch_residuals.is_empty() && route_db.hole_residuals.is_empty(),
        "gcd: closure residuals on a clean gate: {:?} {:?}",
        route_db.notch_residuals,
        route_db.hole_residuals
    );
}

/// Ignored for wall clock (`route_nets` ≈ 135 min release) — run
/// detached with `--ignored --nocapture`; the unrouted names print
/// per net (picorv32's met3-bridge `NoPath` class).
#[test]
#[ignore]
fn test_emit_selfdrc_picorv32() {
    emit_gate(leg_for("picorv32"));
}

/// The fail-proof (AGENTS §7.7): the gate must go red on deliberately
/// broken input. Arm A stretches one `wire_rect` onto a foreign
/// neighbour — emit→parse→`run_all` must report the spacing violation
/// the emitted text describes. Arm B routes with `OccMode::Disabled`
/// (`test_maze_occupancy` proves thousands of track collisions) — the
/// overlapping geometry must reach the checker through our emitted
/// text.
#[test]
fn test_emit_fail_proof() {
    // Arm A — injected geometry. The subset checker models spacing as
    // a positive gap in (0, bound): `axis_gap` clamps overlaps to
    // (0,0), which reads as edge-abutting `touching_ok` — a same-layer
    // short is connectivity-check territory, not this subset's. The
    // injected defect is therefore a positive sub-bound gap, the
    // class the spacing rules measure.
    let leg = gcd_leg();
    let tech = &leg.tech;
    let (mut db, _rep) = emit_leg(leg);
    let met1 = tech.layer_by_name[&tech.strings.get("met1").unwrap()];
    let bound = tech.routing_layers[met1.0 as usize].min_spacing_dbu();
    let mut hit = None;
    'scan: for (ai, ga) in db.net_geoms.iter().enumerate() {
        for (aj, &(lid, ra)) in ga.wire_rects.iter().enumerate() {
            if lid != met1 {
                continue;
            }
            for gb in db.net_geoms.iter().skip(ai + 1) {
                for &(blid, rb) in &gb.wire_rects {
                    if blid != lid {
                        continue;
                    }
                    if rb.yl < ra.yh && ra.yl < rb.yh && rb.xl - ra.xh >= bound {
                        hit = Some((ai, aj, rb.xl));
                        break 'scan;
                    }
                }
            }
        }
    }
    let (ai, aj, foreign_xl) =
        hit.expect("no clean foreign-net met1 pair to inject against");
    println!(
        "injected: net {} rect {:?} xh -> {} (gap 1 < bound {bound})",
        net_name(&db, NetId(ai as u32)),
        db.net_geoms[ai].wire_rects[aj],
        foreign_xl - 1
    );
    db.net_geoms[ai].wire_rects[aj].1.xh = foreign_xl - 1;
    let out = tmp_def("gcd-fp-injected");
    write_routed_def(&db, tech, &placed_def("gcd"), &out, 0).expect("write");
    let (_db2, drc_report) = self_drc(&out, tech);
    print_gate("gcd(injected)", &drc_report);
    let spacing_hits: Vec<&str> = drc_report
        .rules
        .iter()
        .filter(|o| o.family == Family::Spacing && !o.findings.is_empty())
        .map(|o| o.rule)
        .collect();
    assert!(
        !spacing_hits.is_empty(),
        "injected overlap produced no spacing finding — the gate is vacuous"
    );

    // Arm B — occupancy disabled.
    let off_leg = gcd_occ_off_leg();
    let tech = &off_leg.tech;
    let (db, _rep) = emit_leg(off_leg);
    assert!(!off_leg.route.nets.is_empty());
    let out = tmp_def("gcd-fp-occ");
    write_routed_def(&db, tech, &placed_def("gcd"), &out, 0).expect("write");
    let (_db2, drc_report) = self_drc(&out, tech);
    print_gate("gcd(occ=disabled)", &drc_report);
    assert!(
        findings_total(&drc_report) >= 1,
        "occupancy-disabled emit must produce DRC findings — the gate is vacuous"
    );
}

/// Determinism with nonzero evidence (§7.7): two full route+emit
/// passes produce identical `RouteDb`s, identical `net_geoms`, and
/// identical emitted bytes.
#[test]
fn test_emit_determinism() {
    let leg = gcd_leg();
    let tech = &leg.tech;
    let (db1, rep1) = emit_leg(leg);
    // Pass 2 routes fresh on the shared inputs — comparing
    // `leg.route` to itself would be reflexive.
    let (r2, _attach2) = route_fresh(leg);
    let mut db2 = leg.db.clone();
    let guided: Vec<NetId> = leg.join.nets.iter().map(|&(n, _)| n).collect();
    let rep2 = apply_routes(&mut db2, tech, &guided, &r2, &leg.vias, 0).expect("apply_routes");
    assert!(!leg.route.nets.is_empty());
    assert_eq!(leg.route, r2, "nondeterministic routes");
    assert_eq!(rep1.wire_length_dbu, rep2.wire_length_dbu);
    assert_eq!(rep1.vias_per_cut, rep2.vias_per_cut);
    assert_eq!(db1.net_geoms, db2.net_geoms);

    let out1 = tmp_def("gcd-det1");
    let out2 = tmp_def("gcd-det2");
    let placed = placed_def("gcd");
    write_routed_def(&db1, tech, &placed, &out1, 0).expect("write 1");
    write_routed_def(&db2, tech, &placed, &out2, 0).expect("write 2");
    assert_eq!(
        std::fs::read(&out1).unwrap(),
        std::fs::read(&out2).unwrap(),
        "two emit passes produced different bytes"
    );
}

/// Emit is byte-identical across thread counts (drt-rayon): the
/// `NetGeom` partials and the `NETS` section strings fold in input
/// order, so `net_geoms`, the `EmitReport` counters, and the emitted
/// DEF bytes must match between a single-threaded and an 8-thread
/// pool on the same `RouteDb`.
#[test]
fn test_rayon_emit_serial_identity() {
    // The leg resolves before any forced-thread arm; the shared
    // `leg.route` feeds both apply arms.
    let leg = gcd_leg();
    let tech = &leg.tech;
    let mut db1 = leg.db.clone();
    let mut db2 = leg.db.clone();
    assert!(!leg.route.nets.is_empty());
    let guided: Vec<NetId> = leg.join.nets.iter().map(|&(n, _)| n).collect();

    let rep1 =
        apply_routes(&mut db1, tech, &guided, &leg.route, &leg.vias, 1).expect("apply_routes serial");
    let rep8 =
        apply_routes(&mut db2, tech, &guided, &leg.route, &leg.vias, 8).expect("apply_routes par8");
    assert_eq!(rep1.wire_length_dbu, rep8.wire_length_dbu);
    assert_eq!(rep1.vias_per_cut, rep8.vias_per_cut);
    assert_eq!(rep1.unrouted, rep8.unrouted);
    assert_eq!(
        db1.net_geoms, db2.net_geoms,
        "net_geoms diverged under 8 threads"
    );

    let placed = placed_def("gcd");
    let out1 = tmp_def("gcd-rayon-e1");
    let out8 = tmp_def("gcd-rayon-e8");
    write_routed_def(&db1, tech, &placed, &out1, 1).expect("write serial");
    write_routed_def(&db2, tech, &placed, &out8, 8).expect("write par8");
    assert_eq!(
        std::fs::read(&out1).unwrap(),
        std::fs::read(&out8).unwrap(),
        "emitted DEF bytes diverged under 8 threads"
    );
}

/// The pre-emit check on clean gcd: zero findings over nonzero
/// coverage, deterministic, `IoPort` rects present in the assembled
/// set — and the load-bearing equivalence: the in-memory report equals
/// the write → re-parse → `run_all` report verbatim, which is what
/// "the checked set is the emitted set" means (AGENTS §7.2 — tested,
/// not asserted in prose).
#[test]
fn test_preemit_gcd() {
    let leg = gcd_leg();
    let tech = &leg.tech;
    let (db, _rep) = emit_leg(leg);
    let pre = preemit_check(&db, tech).expect("preemit_check");
    assert_eq!(
        findings_total(&pre),
        0,
        "clean gcd carries pre-emit findings: {}",
        pre.rules
            .iter()
            .filter(|o| !o.findings.is_empty())
            .map(|o| format!("{}:{}", o.rule, o.findings.len()))
            .collect::<Vec<_>>()
            .join(" ")
    );
    for family in [
        Family::Width,
        Family::Spacing,
        Family::Enclosure,
        Family::Area,
    ] {
        let candidates: usize = pre
            .rules
            .iter()
            .filter(|o| o.family == family)
            .map(|o| o.candidates)
            .sum();
        assert!(candidates > 0, "gcd: {family:?} family checked nothing");
    }
    assert_eq!(pre, preemit_check(&db, tech).expect("preemit_check 2"));

    let io_ports = assemble(&db, tech)
        .expect("assemble")
        .routing
        .iter()
        .flat_map(|ls| ls.rects.iter())
        .filter(|s| s.src == ShapeSrc::IoPort)
        .count();
    assert!(io_ports > 0, "gcd emit carries no IoPort shapes");

    let out = tmp_def("gcd-preemit");
    write_routed_def(&db, tech, &placed_def("gcd"), &out, 0).expect("write");
    let (_db2, drc_report) = self_drc(&out, tech);
    assert_eq!(
        pre, drc_report,
        "in-memory report diverges from the emit→parse report — a writer bug"
    );
}

/// Fail-proof arm for the pre-emit check: a `SignalWire` injected at a
/// 1-DBU gap to a foreign io-port rect must surface as a
/// `Family::Spacing` finding that names the port's rect and net —
/// `IoPort` is a checkable endpoint in the emitted set, not just
/// present geometry.
#[test]
fn test_preemit_foreign_pin() {
    let leg = gcd_leg();
    let tech = &leg.tech;
    let (mut db, _rep) = emit_leg(leg);
    let d = assemble(&db, tech).expect("assemble");
    let (lid, pin_rect, port_net) = d
        .routing
        .iter()
        .enumerate()
        .flat_map(|(l, ls)| ls.rects.iter().map(move |s| (l, s)))
        .find_map(|(l, s)| {
            (s.src == ShapeSrc::IoPort && s.net.is_some())
                .then(|| (LayerId(l as u8), s.rect, s.net.unwrap()))
        })
        .expect("gcd emit carries net-tagged io-port shapes");
    let bound = tech.routing_layers[lid.0 as usize].min_spacing_dbu();
    assert!(bound > 1, "io-port layer has no spacing bound to violate");
    let b = (0..db.num_nets())
        .find(|&n| db.net_names[n] != port_net)
        .expect("a foreign net exists");
    let w = RectDbu::new(
        pin_rect.xh + 1,
        pin_rect.yl,
        pin_rect.xh + 1 + bound,
        pin_rect.yh,
    );
    println!(
        "injected: net {} wire {w:?} on layer {lid:?} at gap 1 < bound {bound} of port rect {pin_rect:?}",
        net_name(&db, NetId(b as u32)),
    );
    db.net_geoms[b].wire_rects.push((lid, w));

    let pre = preemit_check(&db, tech).expect("preemit_check");
    print_gate("gcd(preemit-injected)", &pre);
    assert!(
        findings_total(&pre) >= 1,
        "io-port-adjacent inject produced no finding — the check is vacuous"
    );
    let port_name = db.strings.resolve(port_net).to_string();
    let hit = pre
        .rules
        .iter()
        .filter(|o| o.family == Family::Spacing)
        .flat_map(|o| o.findings.iter())
        .find(|f| f.bboxes.contains(&pin_rect) && f.nets.iter().any(|n| n == &port_name));
    assert!(
        hit.is_some(),
        "no spacing finding names the io-port rect {pin_rect:?} and net {port_name}"
    );
}

/// A forced-failure net emits conns-only — the picorv32 shape without
/// picorv32's cost: n1 routes straight; n3 joins but `u2/C`'s rect
/// holds no track (`Unattachable`) → its record is `( conns ) +
/// USE SIGNAL ;` with no geometry statements.
#[test]
fn test_emit_unrouted_fixture() {
    let tech = maze_tech();
    let comps = "COMPONENTS 3 ;\n- u0 CELL + PLACED ( 900 900 ) N ;\n- u1 CELLB + PLACED ( 3900 2900 ) N ;\n- u2 CELLC + PLACED ( 1400 1400 ) N ;\nEND COMPONENTS\n";
    let def_text = format!("{MAZE_DEF_HEAD}{comps}{MAZE_DEF_TAIL}");
    let mut db = parse_def_bytes(def_text.as_bytes(), &tech, None).expect("fixture DEF parses");
    let tracks = layer_tracks(&db, &tech);
    let join = maze_guide(
        &db,
        &tech,
        "n1\n(\n0 0 5000 2000 met1\n)\nn3\n(\n0 0 5000 5000 met1\n)\n",
    );
    let vias = via_table(&tech, &db).unwrap();
    let route_db = route_nets(
        &db,
        &tech,
        &tracks,
        &join,
        GRAPHS_OPTS,
        &vias,
        &MazeConfig {
            wave_steer: false,
            ..MazeConfig::default()
        },
    );
    assert_eq!(route_db.unrouted.len(), 1, "{:?}", route_db.unrouted);
    let guided: Vec<NetId> = join.nets.iter().map(|&(n, _)| n).collect();
    let report = apply_routes(&mut db, &tech, &guided, &route_db, &vias, 0).expect("apply");
    assert_eq!(report.unrouted, vec!["n3".to_string()]);

    // The fixture's own text is the splice template.
    let template = tmp_def("fixture-template");
    std::fs::write(&template, &def_text).unwrap();
    let out = tmp_def("fixture-unrouted");
    write_routed_def(&db, &tech, &template, &out, 0).expect("write");
    let text = std::fs::read_to_string(&out).unwrap();

    let n3_start = text.find(" - n3 ").expect("n3 record missing");
    let n3_end = n3_start + text[n3_start..].find("+ USE SIGNAL ;").unwrap();
    let n3_rec = &text[n3_start..n3_end];
    assert!(n3_rec.contains("( PIN io3 )") && n3_rec.contains("( u2 C )"), "{n3_rec}");
    assert!(
        !n3_rec.contains("ROUTED") && !n3_rec.contains("NEW"),
        "unrouted net emitted geometry: {n3_rec}"
    );
    parse_def(&out, &tech, None).expect("fixture emit re-parses");
}

// ---------------------------------------------------------------------------
// e6-drt-e2e gate — the routed-DEF golden (`<d>.drt.ours.reference.json`)
// ---------------------------------------------------------------------------

/// Measured Magic findings on our DEF that the ticket pinned rather
/// than closed (`kurena/tasks/e6-drt-e2e/design/gate.md` §0), as
/// `(design, rule, count)` triples — a pin scopes to one design's
/// golden, so a picorv32-only residual never asserts on gcd's zero.
/// A pinned rule asserts `ours == pin && placed == 0` — a residual is
/// ours-only, so the placed baseline firing the same rule means the
/// pin is wrong, not inherited; unpinned rules assert strict
/// `ours == placed`. `(design, rule_id, ours)` — mechanism-named
/// ours-only `lef_expressible` residuals; empty for gcd since the r5
/// met1.2 attribution closed all 7 sites (`docs/results.md`).
/// picorv32 (v0.18.20 emit, DEF sha256_16 `cc96fe38a035446d`,
/// docs/results.md 2026-12-09): `li.3` = our li1 pin-access paint vs
/// LEF-declared OBS li1 inside host hulls — the masked-layer class;
/// `met1.2` = same-net disjoint met1 edges of one net's pin-access
/// cluster < 0.14um; `met3.6` = the emit's named `area_residual`
/// `_02807_` — one routed met3 component at 190500 < 240000 DBU^2
/// that Magic tiles into 5 bbox fragments (self_drc counts the one
/// component; the emit exits VIOLATIONS findings=4 = 3 met1.2 sites
/// + this area residual — the pinned `--self-drc-tolerance` budget
///   is 4 since the v0.18.20 refresh).
const PINNED_LEF_RESIDUALS: &[(&str, &str, i64)] = &[
    ("picorv32", "li.3", 19),
    ("picorv32", "met1.2", 198),
    ("picorv32", "met3.6", 5),
];

/// Magic's two built-in hierarchy-boundary messages — no tech-file
/// rule id, so the deck's `classification` never covers them. Mirrors
/// `check_drt_ours.sh`'s `ALLOWED_UNCLASSIFIED` (the script itself
/// aborts on any *new* unclassified name before writing a golden).
const ALLOWED_UNCLASSIFIED: &[&str] = &[
    "Can't overlap those layers",
    "This layer can't abut or partially overlap between subcells",
];

/// Reads the committed `<d>.drt.ours.reference.json` — the
/// `check_drt_ours.sh` e2e golden. `require`'d: a missing file is a
/// loud failure, never a skip.
fn load_ours_ref(name: &str) -> serde_json::Value {
    let path = require(design_dir(name).join(format!("{name}.drt.ours.reference.json")));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()))
}

/// Reads the committed `<d>.drc.reference.json` — the Magic
/// `drc(full)` golden carrying the `classification` taxonomy this
/// gate joins `lef_expressible` keys against.
fn load_drc_ref(name: &str) -> serde_json::Value {
    let path = require(design_dir(name).join(format!("{name}.drc.reference.json")));
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|e| panic!("failed to parse {}: {e}", path.display()))
}

/// The `(…)` rule-id tail of a rendered Magic `drc why` name — the
/// same extraction `check_drt_ours.sh`'s `rule_id` applies
/// (`\(([^()]*)\)\s*$`).
fn magic_rule_id(rendered: &str) -> Option<String> {
    let inner = rendered.trim_end().strip_suffix(')')?;
    let open = inner.rfind('(')?;
    Some(inner[open + 1..].trim().to_string())
}

fn j_i64(v: &serde_json::Value, ctx: &str) -> i64 {
    v.as_i64()
        .unwrap_or_else(|| panic!("{ctx}: expected integer, got {v}"))
}

fn j_u64(v: &serde_json::Value, ctx: &str) -> u64 {
    v.as_u64()
        .unwrap_or_else(|| panic!("{ctx}: expected unsigned integer, got {v}"))
}

fn j_obj<'a>(
    v: &'a serde_json::Value,
    ctx: &str,
) -> &'a serde_json::Map<String, serde_json::Value> {
    v.as_object()
        .unwrap_or_else(|| panic!("{ctx}: expected object, got {v}"))
}

fn j_arr<'a>(v: &'a serde_json::Value, ctx: &str) -> &'a [serde_json::Value] {
    v.as_array()
        .map(Vec::as_slice)
        .unwrap_or_else(|| panic!("{ctx}: expected array, got {v}"))
}

/// The `gate.md` §1 joins shared by the gcd test and the deferred
/// picorv32 leg.
fn ours_reference_gate(name: &str) {
    let golden = load_ours_ref(name);
    let drc_ref = load_drc_ref(name);
    assert_eq!(
        golden["design"].as_str(),
        Some(name),
        "{name}: golden design field mismatch"
    );

    // -- lef_expressible: completeness + the §0 pinned join ----------
    let classification = j_obj(
        &drc_ref["magic_rules_checked"]["classification"],
        "magic_rules_checked.classification",
    );
    let mut expected: BTreeSet<String> = BTreeSet::new();
    for (tmpl, class) in classification {
        if class.as_str() != Some("lef_expressible") {
            continue;
        }
        let rid = magic_rule_id(tmpl)
            .unwrap_or_else(|| panic!("{name}: lef_expressible template has no rule id: {tmpl}"));
        assert!(
            expected.insert(rid),
            "{name}: duplicate lef_expressible rule id in {tmpl}"
        );
    }
    let lef = j_obj(&golden["magic"]["lef_expressible"], "magic.lef_expressible");
    let got: BTreeSet<String> = lef.keys().cloned().collect();
    assert_eq!(
        got, expected,
        "{name}: magic.lef_expressible keys must be the 50-name taxonomy subset"
    );
    println!("== {name} lef_expressible census ==");
    for (rid, entry) in lef {
        let ours_n = j_i64(&entry["ours"], &format!("{rid}.ours"));
        let placed_n = j_i64(&entry["placed"], &format!("{rid}.placed"));
        let ref_n = j_i64(&entry["routed_ref"], &format!("{rid}.routed_ref"));
        match PINNED_LEF_RESIDUALS
            .iter()
            .find(|(d, r, _)| *d == name && *r == rid.as_str())
        {
            Some(&(_, _, pin)) => {
                assert_eq!(
                    ours_n, pin,
                    "{name}: pinned residual {rid} moved (ours={ours_n}, pinned={pin}) — re-pin or close it"
                );
                assert_eq!(
                    placed_n, 0,
                    "{name}: {rid} fires on the placed baseline — the pin is wrong, not inherited"
                );
            }
            None => assert_eq!(
                ours_n, placed_n,
                "{name}: lef_expressible {rid}: ours={ours_n} placed={placed_n}"
            ),
        }
        assert_eq!(
            entry["inherited"].as_bool(),
            Some(ours_n == placed_n),
            "{name}: {rid}.inherited inconsistent with its counts"
        );
        println!("  lef {rid:<22} ours={ours_n} placed={placed_n} routed_ref={ref_n}");
    }

    // -- magic_only: every row inherited (ours == placed) ------------
    for row in j_arr(&golden["magic"]["magic_only"], "magic.magic_only") {
        assert_eq!(
            row["inherited"].as_bool(),
            Some(true),
            "{name}: magic_only row diverges from the placed baseline: {row}"
        );
    }

    // -- unclassified_fired: every name inside the pinned allowlist --
    for row in j_arr(
        &golden["magic"]["unclassified_fired"],
        "magic.unclassified_fired",
    ) {
        let n = row["name"]
            .as_str()
            .unwrap_or_else(|| panic!("{name}: unclassified_fired row without name: {row}"));
        assert!(
            ALLOWED_UNCLASSIFIED.contains(&n),
            "{name}: unclassified Magic name outside the pinned allowlist: {n}"
        );
    }

    // -- sanity_control: the mutation arm stays live ------------------
    let sanity = &golden["sanity_control"];
    assert_eq!(
        sanity["violated_rules_in_checked_deck"].as_bool(),
        Some(true),
        "{name}: sanity mutation violated a rule absent from the checked deck"
    );
    assert!(
        sanity["mutation"].is_object(),
        "{name}: sanity_control.mutation missing"
    );
    let pinned_ids: BTreeSet<&str> = PINNED_LEF_RESIDUALS
        .iter()
        .filter(|(d, _, _)| *d == name)
        .map(|(_, r, _)| *r)
        .collect();
    let new_unpinned: Vec<&str> = j_arr(
        &sanity["new_rules_vs_clean"],
        "sanity_control.new_rules_vs_clean",
    )
    .iter()
    .filter_map(|v| v.as_str())
    .filter(|n| magic_rule_id(n).is_none_or(|id| !pinned_ids.contains(id.as_str())))
    .collect();
    assert!(
        !new_unpinned.is_empty(),
        "{name}: sanity mutation fired only pinned rules — the control is vacuous"
    );

    // -- ours_router census -------------------------------------------
    let ours = &golden["ours_router"];
    assert!(
        j_u64(&ours["hull_masked"], "ours_router.hull_masked") > 0,
        "{name}: hull mask never fired — vacuous gate"
    );
    let notch_fills = j_u64(&ours["notch_fills"], "ours_router.notch_fills");
    let cli: Vec<&str> = j_arr(&ours["cli_lines"], "ours_router.cli_lines")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let count_lines = |prefix: &str| {
        cli.iter()
            .filter(|l| l.trim_start().starts_with(prefix))
            .count()
    };
    assert_eq!(
        j_u64(&ours["notch_residuals"], "ours_router.notch_residuals") as usize,
        count_lines("notch_residual "),
        "{name}: notch_residuals census must equal its evidence lines"
    );
    assert_eq!(
        j_u64(&ours["hole_residuals"], "ours_router.hole_residuals") as usize,
        count_lines("hole_residual "),
        "{name}: hole_residuals census must equal its evidence lines"
    );
    let cli_unrouted: BTreeSet<&str> = cli
        .iter()
        .filter_map(|l| l.trim().strip_prefix("unrouted "))
        .collect();
    let golden_unrouted: BTreeSet<&str> = j_arr(&ours["unrouted"], "ours_router.unrouted")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let unrouted_count =
        j_u64(&ours["unrouted_count"], "ours_router.unrouted_count") as usize;
    assert_eq!(unrouted_count, golden_unrouted.len());
    assert_eq!(
        cli_unrouted, golden_unrouted,
        "{name}: ours_router.unrouted diverges from its cli_lines evidence"
    );
    // `unrouted_kinds` counts per-pin failures (`UnroutedNet.failed`):
    // every unrouted net names ≥1 failed pin.
    let kinds_sum: u64 = j_obj(&ours["unrouted_kinds"], "ours_router.unrouted_kinds")
        .values()
        .filter_map(|v| v.as_u64())
        .sum();
    if unrouted_count == 0 {
        assert_eq!(kinds_sum, 0, "{name}: unrouted_kinds on a clean run");
    } else {
        assert!(
            kinds_sum >= unrouted_count as u64,
            "{name}: unrouted_kinds sum {kinds_sum} < unrouted_count {unrouted_count}"
        );
    }
    for (k, v) in j_obj(&ours["unrouted_blockers"], "ours_router.unrouted_blockers") {
        assert!(
            v.as_u64().unwrap_or(0) > 0,
            "{name}: unrouted_blockers.{k} is not a positive count"
        );
    }
    // `stub_outside_cover` records every pin that ever had no legal
    // paint — including pins of nets that re-attached on a later
    // iteration (`_165_` on gcd) — so the join is against the
    // `Unattachable` census, not `unrouted`: every final Unattachable
    // pin has a named record.
    let stub_lines = count_lines("stub_outside_cover ");
    let unatt = j_u64(
        &ours["unrouted_kinds"]["Unattachable"],
        "ours_router.unrouted_kinds.Unattachable",
    );
    assert!(
        stub_lines as u64 >= unatt,
        "{name}: {stub_lines} stub_outside_cover lines < {unatt} Unattachable pins"
    );

    // -- openroad block ------------------------------------------------
    assert_eq!(
        golden["openroad"]["drt_report_source"].as_str(),
        Some("not_applicable_native_router"),
        "{name}: openroad.drt_report_source must stay pinned"
    );
    println!(
        "{name}: antenna_violations={} antenna_pin_violations={}",
        golden["openroad"]["antenna_violations"],
        golden["openroad"]["antenna_pin_violations"],
    );

    // -- viability floor -------------------------------------------------
    let dm = &golden["def_metrics"];
    let routed = j_u64(&ours["routed"], "ours_router.routed");
    assert_eq!(
        j_u64(&dm["signal_nets_routed"], "def_metrics.signal_nets_routed"),
        routed,
        "{name}: def_metrics.signal_nets_routed != ours_router.routed"
    );
    let in_def = j_u64(&dm["signal_nets_in_def"], "def_metrics.signal_nets_in_def");
    // `unguided` names nets the guide never covered — single-pin io
    // nets emitting conns-only entries outside the unrouted census
    // (picorv32's 67 irq/pcpi ports; the step-E verifier requires each
    // to be `( PIN <port> )`-only and guide-absent).
    let unguided = j_arr(&ours["unguided"], "ours_router.unguided");
    assert!(
        unguided.iter().all(|v| v.is_string()),
        "{name}: ours_router.unguided must be a string list"
    );
    let unguided_set: BTreeSet<&str> = unguided.iter().filter_map(|v| v.as_str()).collect();
    assert!(
        unguided_set.is_disjoint(&golden_unrouted),
        "{name}: ours_router.unguided overlaps the unrouted census"
    );
    assert_eq!(
        in_def - routed,
        unrouted_count as u64 + unguided.len() as u64,
        "{name}: signal_nets_in_def - routed != unrouted + unguided — the mask would starve the design"
    );

    println!(
        "== {name} ours-router census: routed={routed} unrouted={unrouted_count} \
         hull_masked={} notch_fills={notch_fills} stub_lines={stub_lines} ==",
        ours["hull_masked"]
    );
    println!("{}", serde_json::to_string_pretty(&golden["delta"]).unwrap());
}

/// The r5 e2e gate: the committed `gcd.drt.ours.reference.json` joins
/// against the `drc.reference.json` taxonomy — every `lef_expressible`
/// rule either equals the placed baseline or sits named in
/// `PINNED_LEF_RESIDUALS`, and the mutation control stays live.
#[test]
fn test_e2e_ours_reference_gcd() {
    ours_reference_gate("gcd");
}

/// Byte-equality against the committed `gcd.drt.ours.routed.def` —
/// the file IS the emit golden; `generate_drt_ours.sh --verify`
/// demonstrates the same property script-side.
#[test]
fn test_e2e_ours_def_deterministic_gcd() {
    let leg = gcd_leg();
    let (db, _rep) = emit_leg(leg);
    let out = tmp_def("gcd-ours-det");
    write_routed_def(&db, &leg.tech, &placed_def("gcd"), &out, 0).expect("write routed DEF");
    let committed = require(design_dir("gcd").join("gcd.drt.ours.routed.def"));
    assert_eq!(
        std::fs::read(&committed).unwrap(),
        std::fs::read(&out).unwrap(),
        "gcd: emit diverges from the committed routed DEF — regenerate via \
         tests/designs/generate_drt_ours.sh gcd"
    );
}

/// The picorv32 e2e gate (v0.18.20 emit, DEF sha256_16
/// `cc96fe38a035446d`): `li.3`=19/`met1.2`=198/`met3.6`=5 pinned
/// ours-only residuals (see `PINNED_LEF_RESIDUALS`),
/// `unrouted`=1814, `unguided`=67 io-pin-only nets. No byte-compare
/// determinism test — the routed DEF is ≥1 MB and stays gitignored;
/// `generate_drt_ours.sh picorv32 --verify` demonstrates the property
/// script-side.
#[test]
fn test_e2e_ours_reference_picorv32() {
    ours_reference_gate("picorv32");
}

/// Every emitted `PdnVia` is the `ViaTable` pair default verbatim —
/// emit reselects nothing (the placed shape must be the via the
/// router priced).
#[test]
fn test_emit_via_default_consistency() {
    let leg = gcd_leg();
    let (db, _rep) = emit_leg(leg);
    let vias = &leg.vias;
    let mut placed = 0usize;
    for geom in &db.net_geoms {
        for via in &geom.vias {
            placed += 1;
            let pair = &vias.pairs[via.lower.0 as usize];
            let di = pair.default.expect("via placed on a gap pair");
            let cand = &vias.candidates[pair.candidates[di as usize] as usize];
            assert_eq!(via.lower, cand.lower);
            assert_eq!(via.upper, cand.upper);
            assert_eq!(via.cut, cand.cut);
            assert_eq!(via.cut_count, cand.cut_count);
            assert_eq!(via.name, cand.name);
            assert_eq!(via.geom, cand.geom);
        }
    }
    assert!(placed > 0, "no vias emitted — vacuous");
}

