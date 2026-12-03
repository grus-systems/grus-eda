//! SPEF parse-coverage audit over every `.spef` under `tests/designs/`:
//! a discovery smoke test, a construct census printed for
//! `docs/results.md`, coupling-cap half-to-owner verification on the
//! OpenRCX SPEFs against an independent text scan, and per-construct pins
//! for what the committed files actually contain.
//!
//! Only the six git-tracked SPEFs are hard-required — the rest are
//! gitignored generated artifacts (seeded into worktrees, shipped to CI
//! as the `reference-inputs` artifact; `*/runs/*` never reaches CI).
//! Discovery, not a list, is what keeps coverage honest on a bare
//! checkout, in a seeded worktree, and on CI.
//!
//! Tests fail loudly on missing inputs — no silent skips.

use grus_eda_core::readers::{load_spef, parse_spef, unescape_spef_name};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

fn designs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/designs")
}

fn require(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if !path.exists() {
        panic!("required test input missing: {}", path.display());
    }
    path.to_path_buf()
}

/// The six git-tracked SPEFs — the only ones present on every checkout.
const REQUIRED_SPEFS: &[&str] = &[
    "gcd/gcd.guide.ours.spef",
    "gcd/gcd.guide.spef",
    "gcd/gcd.rcx.spef",
    "gcd/gcd.routed.spef",
    "repro_extreme_ceff/top.spef",
    "sta_edge/resistor_loop/edge.spef",
];

fn discover_spefs() -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("readable tests/designs") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "spef") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(&designs_dir(), &mut out);
    out.sort();
    out
}

fn rel_spef(path: &Path) -> String {
    path.strip_prefix(designs_dir())
        .expect("SPEF under tests/designs")
        .to_string_lossy()
        .replace('\\', "/")
}

/// Every `.spef` under `tests/designs/` parses; the printed table is the
/// parse column of the `docs/results.md` census entry. Timing is a single
/// warm `Instant` per file (page cache hot after the first file) — no
/// cold-path claim.
#[test]
fn test_every_spef_under_tests_designs_parses() {
    let discovered = discover_spefs();
    let rels: BTreeSet<String> = discovered.iter().map(|p| rel_spef(p)).collect();
    assert!(
        discovered.len() >= REQUIRED_SPEFS.len(),
        "discovered {} SPEFs, expected at least the {} tracked ones",
        discovered.len(),
        REQUIRED_SPEFS.len()
    );
    for required in REQUIRED_SPEFS {
        assert!(
            rels.contains(*required),
            "git-tracked SPEF missing from discovery: {required}"
        );
        require(designs_dir().join(required));
    }

    println!("| file | tracked | bytes | warm parse ms | nets | cap entries | resistors |");
    println!("|---|---|---|---|---|---|---|");
    let mut failures = Vec::new();
    for path in &discovered {
        let rel = rel_spef(path);
        let tracked = REQUIRED_SPEFS.contains(&rel.as_str());
        let mark = if tracked { "yes" } else { "gen" };
        let bytes = std::fs::metadata(path).expect("SPEF metadata").len();
        let start = Instant::now();
        let parsed = load_spef(path);
        let ms = start.elapsed().as_secs_f64() * 1e3;
        match parsed {
            Ok(spef) => {
                assert!(!spef.nets.is_empty(), "{rel}: parsed to zero nets");
                let caps: usize = spef.nets.values().map(|n| n.caps.len()).sum();
                let resistors: usize = spef.nets.values().map(|n| n.resistors.len()).sum();
                println!(
                    "| {rel} | {mark} | {bytes} | {ms:.1} | {} | {caps} | {resistors} |",
                    spef.nets.len()
                );
            }
            Err(err) => {
                println!("| {rel} | {mark} | {bytes} | {ms:.1} | FAIL: {err:#} | | |");
                failures.push(rel);
            }
        }
    }
    assert!(failures.is_empty(), "SPEF files failed to parse: {failures:?}");
}

// ---------------------------------------------------------------------------
// Text-pass census + the independent scan used by the coupling sweep
// ---------------------------------------------------------------------------

/// `*<digits>` — a NAME_MAP key, not a section header or `*CONN` marker.
fn is_name_map_index(token: &str) -> bool {
    token
        .strip_prefix('*')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// Mirrors `readers::spef::resolve`: `*N`/`*N:suffix` go through the
/// NAME_MAP, everything else is a literal name with `\` escapes stripped.
/// Deliberately re-implemented so the sweep checks the reader against the
/// file text, not against itself.
fn resolve_ref(token: &str, map: &HashMap<&str, String>) -> String {
    if let Some(rest) = token.strip_prefix('*') {
        let (index_end, suffix) = match rest.find(':') {
            Some(i) => (i, Some(&rest[i + 1..])),
            None => (rest.len(), None),
        };
        if let Some(name) = map.get(&token[..1 + index_end]) {
            return match suffix {
                Some(s) => format!("{name}:{s}"),
                None => name.clone(),
            };
        }
    }
    unescape_spef_name(token)
}

/// `*C_UNIT` scale to pF — the same table `parse_spef` applies.
fn cap_unit_scale(value: &str, unit: &str) -> f32 {
    let v: f32 = value.parse().expect("SPEF unit value");
    let scale = match unit.to_ascii_uppercase().as_str() {
        "PF" => 1.0,
        "FF" => 1e-3,
        "NF" => 1e3,
        other => panic!("unsupported SPEF unit `{other}`"),
    };
    v * scale
}

fn parse_f32(token: &str) -> f32 {
    token
        .parse()
        .unwrap_or_else(|_| panic!("bad SPEF value `{token}`"))
}

#[derive(Default)]
struct SpefCensus {
    bytes: u64,
    /// `*<UNIT>` keyword -> "<value> <unit>" as written.
    units: BTreeMap<String, String>,
    name_map_entries: usize,
    d_nets: usize,
    d_net_bad_arity: usize,
    cap_ground: usize,
    cap_coupling: usize,
    cap_other_arity: usize,
    resistors: usize,
    res_other_arity: usize,
    conn_i: usize,
    conn_p: usize,
    /// `\x` escape histogram keyed by the escaped character.
    escapes: BTreeMap<char, usize>,
    /// Name-position tokens containing `/` outside the `*DIVIDER` line.
    hierarchy_names: usize,
    /// `*`-keywords outside the sections/headers this audit expects.
    other_keywords: BTreeMap<String, usize>,
    unparsable_values: usize,
    negative_values: usize,
}

/// `*`-keywords that are expected SPEF vocabulary (headers, sections,
/// unit lines, `*I`/`*P` connection markers). Anything else lands in
/// `other_keywords` — that is how `*FREQ`/`*SCALE_*` would surface.
const KNOWN_KEYWORDS: &[&str] = &[
    "*SPEF",
    "*DESIGN",
    "*DATE",
    "*VENDOR",
    "*PROGRAM",
    "*VERSION",
    "*DESIGN_FLOW",
    "*DIVIDER",
    "*DELIMITER",
    "*BUS_DELIMITER",
    "*T_UNIT",
    "*C_UNIT",
    "*R_UNIT",
    "*L_UNIT",
    "*NAME_MAP",
    "*PORTS",
    "*D_NET",
    "*CONN",
    "*CAP",
    "*RES",
    "*END",
    "*I",
    "*P",
];

#[derive(Clone, Copy)]
enum Section {
    None,
    Conn,
    Cap,
    Res,
}

/// One `*D_NET` block as written: resolved name plus the entries the
/// coupling sweep checks. `cap_nodes` holds every 3-field `*CAP` ground
/// entry's node with its value — the node set `parse_spef`'s owner pass
/// sees before coupling credits are applied.
#[derive(Default)]
struct TextNet {
    name: String,
    cap_nodes: Vec<(String, f32)>,
    /// (first node, second node, value) of every 4-field `*CAP`.
    couplings: Vec<(String, String, f32)>,
    resistors: Vec<(String, String, f32)>,
}

struct Scan {
    census: SpefCensus,
    /// `*D_NET` blocks in file order.
    nets: Vec<TextNet>,
}

fn census_value(census: &mut SpefCensus, token: Option<&&str>) {
    let Some(token) = token else { return };
    match token.parse::<f32>() {
        Ok(v) if v.is_finite() => {
            if v < 0.0 {
                census.negative_values += 1;
            }
        }
        _ => census.unparsable_values += 1,
    }
}

/// Single-pass text scan mirroring `parse_spef`'s section/NAME_MAP state
/// machine: it produces the construct census and the resolved net entries
/// the coupling sweep verifies against `parse_spef`'s output.
fn scan_spef_text(text: &str) -> Scan {
    let mut census = SpefCensus::default();
    let mut c_scale = 1.0f32;
    let mut name_map: HashMap<&str, String> = HashMap::new();
    let mut in_name_map = false;
    let mut open_net = false;
    let mut section = Section::None;
    let mut nets: Vec<TextNet> = Vec::new();

    for line in text.lines() {
        let mut prev_backslash = false;
        for &b in line.as_bytes() {
            if prev_backslash {
                *census.escapes.entry(b as char).or_default() += 1;
                prev_backslash = false;
            } else {
                prev_backslash = b == b'\\';
            }
        }

        let t: Vec<&str> = line.split_ascii_whitespace().collect();
        let Some(&first) = t.first() else {
            continue;
        };
        match first {
            "*C_UNIT" => {
                if t.len() >= 3 {
                    census
                        .units
                        .insert(first.to_string(), format!("{} {}", t[1], t[2]));
                    c_scale = cap_unit_scale(t[1], t[2]);
                }
            }
            "*R_UNIT" | "*T_UNIT" | "*L_UNIT" => {
                if t.len() >= 3 {
                    census
                        .units
                        .insert(first.to_string(), format!("{} {}", t[1], t[2]));
                }
            }
            "*NAME_MAP" => in_name_map = true,
            "*D_NET" => {
                in_name_map = false;
                open_net = true;
                section = Section::None;
                census.d_nets += 1;
                if t.len() != 3 {
                    census.d_net_bad_arity += 1;
                }
                census_value(&mut census, t.get(2));
                let name = resolve_ref(t.get(1).copied().unwrap_or(""), &name_map);
                nets.push(TextNet {
                    name,
                    ..Default::default()
                });
            }
            "*CONN" => section = Section::Conn,
            "*CAP" => section = Section::Cap,
            "*RES" => section = Section::Res,
            "*END" => {
                section = Section::None;
                open_net = false;
            }
            _ if in_name_map && is_name_map_index(first) => {
                census.name_map_entries += 1;
                if let Some(name) = t.get(1) {
                    name_map.insert(first, unescape_spef_name(name));
                }
                if t.get(1).is_some_and(|n| n.contains('/')) {
                    census.hierarchy_names += 1;
                }
            }
            _ if in_name_map && first.starts_with('*') => in_name_map = false,
            _ => {
                if first == "*I" {
                    census.conn_i += 1;
                } else if first == "*P" {
                    census.conn_p += 1;
                }
                if first != "*DIVIDER" {
                    census.hierarchy_names += t[1..]
                        .iter()
                        .filter(|f| !f.starts_with('"') && f.contains('/'))
                        .count();
                }
                if first.starts_with('*') && !KNOWN_KEYWORDS.contains(&first) {
                    *census.other_keywords.entry(first.to_string()).or_default() += 1;
                }
                if !open_net {
                    continue;
                }
                let net = nets.last_mut().expect("open net");
                match section {
                    Section::Cap => match t.len() {
                        3 => {
                            census.cap_ground += 1;
                            census_value(&mut census, t.get(2));
                            net.cap_nodes
                                .push((resolve_ref(t[1], &name_map), parse_f32(t[2]) * c_scale));
                        }
                        4 => {
                            census.cap_coupling += 1;
                            census_value(&mut census, t.get(3));
                            let value = parse_f32(t[3]) * c_scale;
                            net.couplings.push((
                                resolve_ref(t[1], &name_map),
                                resolve_ref(t[2], &name_map),
                                value,
                            ));
                        }
                        _ => census.cap_other_arity += 1,
                    },
                    Section::Res => match t.len() {
                        4 => {
                            census.resistors += 1;
                            census_value(&mut census, t.get(3));
                            net.resistors.push((
                                resolve_ref(t[1], &name_map),
                                resolve_ref(t[2], &name_map),
                                parse_f32(t[3]),
                            ));
                        }
                        _ => census.res_other_arity += 1,
                    },
                    Section::Conn | Section::None => {}
                }
            }
        }
    }
    Scan { census, nets }
}

/// Construct census over every discovered SPEF — the text-pass half of
/// the `docs/results.md` table. Prints one row per file; the parse
/// column comes from `test_every_spef_under_tests_designs_parses`.
#[test]
fn test_spef_construct_census() {
    let discovered = discover_spefs();
    println!(
        "| file | tracked | bytes | units T/C/R/L | NAME_MAP | *D_NET | CAP 3f/4f | *RES | CONN I/P | escapes | hier | other |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for path in &discovered {
        let rel = rel_spef(path);
        let tracked = REQUIRED_SPEFS.contains(&rel.as_str());
        let mark = if tracked { "yes" } else { "gen" };
        let text = std::fs::read_to_string(path).expect("read SPEF");
        let mut scan = scan_spef_text(&text);
        scan.census.bytes = std::fs::metadata(path).expect("SPEF metadata").len();
        let c = &scan.census;

        // Corpus invariants — a violation is a finding, not noise.
        assert_eq!(c.d_net_bad_arity, 0, "{rel}: *D_NET arity != 3");
        assert_eq!(
            c.cap_other_arity + c.res_other_arity,
            0,
            "{rel}: *CAP/*RES arity outside 3/4 (cap) and 4 (res)"
        );
        assert_eq!(
            c.unparsable_values + c.negative_values,
            0,
            "{rel}: unparsable or negative parasitic value"
        );
        for unit in ["*T_UNIT", "*C_UNIT", "*R_UNIT"] {
            assert!(
                c.units.contains_key(unit),
                "{rel}: missing {unit} — the reader would silently default the scale"
            );
        }
        // `HashMap::insert` would silently drop a `*D_NET` whose resolved
        // name collides; assert the text side stays collision-free.
        let names: BTreeSet<&str> = scan.nets.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names.len(),
            scan.nets.len(),
            "{rel}: resolved *D_NET name collision"
        );

        let units = ["*T_UNIT", "*C_UNIT", "*R_UNIT", "*L_UNIT"]
            .map(|k| c.units.get(k).map(String::as_str).unwrap_or("—"))
            .join("/");
        let escapes = if c.escapes.is_empty() {
            "-".to_string()
        } else {
            c.escapes
                .iter()
                .map(|(ch, n)| format!("\\{ch}={n}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        let other = if c.other_keywords.is_empty() {
            "—".to_string()
        } else {
            c.other_keywords
                .iter()
                .map(|(k, n)| format!("{k}={n}"))
                .collect::<Vec<_>>()
                .join(" ")
        };
        println!(
            "| {rel} | {mark} | {} | {units} | {} | {} | {}/{} | {} | {}/{} | {escapes} | {} | {other} |",
            c.bytes,
            c.name_map_entries,
            c.d_nets,
            c.cap_ground,
            c.cap_coupling,
            c.resistors,
            c.conn_i,
            c.conn_p,
            c.hierarchy_names,
        );
    }
}

// ---------------------------------------------------------------------------
// Coupling half-to-owner on real OpenRCX SPEFs
// ---------------------------------------------------------------------------

/// f32 equality for cap entries: values and halves are computed through
/// identical parse/scale/divide operations on both sides, so a 1e-9
/// absolute epsilon (~100 f32 ulp at 1e-4) only absorbs decimal-repr
/// noise, never a real mismatch.
fn cap_has(index: &HashMap<(&str, &str), Vec<f32>>, net: &str, node: &str, value: f32) -> bool {
    index
        .get(&(net, node))
        .is_some_and(|vs| vs.iter().any(|v| (*v - value).abs() <= 1e-9))
}

/// Verifies the local-endpoint convention on a real hierarchical/bus SPEF
/// (`picorv32.rcx.spef` or `gcd.rcx.spef` — OpenRCX output with NAME_MAP,
/// escaped bus names, and 4-field coupling caps). An independent text
/// scan re-derives NAME_MAP resolution, node ownership (resistor
/// endpoints first, then ground-cap nodes, file order), and the expected
/// cap entries; every coupling must place its full value on each endpoint
/// node owned by the listing net — foreign endpoints get nothing.
fn coupling_sweep(path: &Path) {
    let rel = rel_spef(path);
    let text = std::fs::read_to_string(path).expect("read SPEF");
    let scan = scan_spef_text(&text);
    let spef = parse_spef(&text).expect("SPEF parses");

    // (net, node) -> stored cap values, borrowed keys — no clones.
    let mut index: HashMap<(&str, &str), Vec<f32>> = HashMap::new();
    for (net_name, net) in &spef.nets {
        for (node, value) in &net.caps {
            index
                .entry((net_name.as_str(), node.as_str()))
                .or_default()
                .push(*value);
        }
    }

    // Node owners, mirroring parse_spef's post-pass over file-order nets.
    let mut owner: HashMap<&str, usize> = HashMap::new();
    for (i, net) in scan.nets.iter().enumerate() {
        for (a, b, _) in &net.resistors {
            owner.entry(a.as_str()).or_insert(i);
            owner.entry(b.as_str()).or_insert(i);
        }
    }
    for (i, net) in scan.nets.iter().enumerate() {
        for (node, _) in &net.cap_nodes {
            owner.entry(node.as_str()).or_insert(i);
        }
    }

    let mut couplings = 0usize;
    let mut cross_net = 0usize;
    let mut unowned = 0usize;
    let mut local_credits = 0usize;
    for (i, net) in scan.nets.iter().enumerate() {
        let dnet = net.name.as_str();
        for (node, value) in &net.cap_nodes {
            assert!(
                cap_has(&index, dnet, node, *value),
                "{rel}: {dnet} cap on {node} = {value} missing from parsed caps"
            );
        }
        for (first, second, value) in &net.couplings {
            couplings += 1;
            for endpoint in [first, second] {
                match owner.get(endpoint.as_str()) {
                    Some(&j) if j == i => {
                        local_credits += 1;
                        assert!(
                            cap_has(&index, dnet, endpoint, *value),
                            "{rel}: local coupling endpoint {endpoint} = {value} missing from {dnet} caps"
                        );
                    }
                    Some(&j) => {
                        if j != i {
                            cross_net += 1;
                        }
                    }
                    None => unowned += 1,
                }
            }
        }
    }
    assert!(local_credits > 0, "{rel}: no local coupling credits — sweep is vacuous");
    println!(
        "sweep {rel}: {} couplings, {} cross-net endpoint pairs, {local_credits} local credits, {unowned} unowned endpoints",
        couplings, cross_net
    );
}

/// `picorv32.rcx.spef`: 155,122 coupling caps, bus names through
/// NAME_MAP, `\[\]` escapes. Regenerated artifact — the sweep is the
/// regeneration-robust leg; the spot-check test pins exact numbers.
#[test]
fn test_rcx_coupling_invariant_sweep_picorv32() {
    coupling_sweep(&require(designs_dir().join("picorv32/picorv32.rcx.spef")));
}

/// `gcd.rcx.spef`: the small cross-check (3,544 couplings, `\.`, `\$`,
/// `\[\]` escapes in NAME_MAP values).
#[test]
fn test_rcx_coupling_invariant_sweep_gcd() {
    coupling_sweep(&require(designs_dir().join("gcd/gcd.rcx.spef")));
}

/// Spot-checks for the local-endpoint convention on `picorv32.rcx.spef`.
/// The file is a regenerated artifact — a regeneration may legitimately
/// move these numbers; re-pin from the new file (same precedent as
/// `parses_the_gcd_routed_rcx_spef`'s `nets.len() == 269`).
#[test]
fn test_rcx_coupling_local_endpoint_spot_check() {
    let spef = load_spef(&require(
        designs_dir().join("picorv32/picorv32.rcx.spef"),
    ))
    .expect("picorv32.rcx.spef must parse");

    // `*CAP 3181 *15308:CLK *1979:285 0.000259718` under `*D_NET *3`
    // (clk), file line 22226: the first node `_09914_:CLK` belongs to
    // clk's tree, so the full value grounds on it in clk's caps.
    let clk = &spef.nets["clk"];
    assert!(
        clk.caps
            .iter()
            .any(|(n, v)| n == "_09914_:CLK" && (*v - 0.000259718).abs() <= 1e-9),
        "clk caps missing the full coupling value on _09914_:CLK"
    );
    // `_01567_:285` is owned by `_01567_`, so clk's caps carry no entry
    // for it.
    assert!(
        !clk.caps.iter().any(|(n, _)| n == "_01567_:285"),
        "clk caps must not hold _01567_:285 — the endpoint is foreign to clk"
    );

    // `_01567_`'s own block re-lists the same coupling (file line
    // 104107); `_01567_:285` is local there, so it collects the full
    // value — not halves — once per listing that credits it.
    let victim = &spef.nets["_01567_"];
    assert!(
        victim
            .caps
            .iter()
            .any(|(n, v)| n == "_01567_:285" && (*v - 0.000259718).abs() <= 1e-9),
        "_01567_:285 must carry the full coupling value from its own listing"
    );
    assert!(
        !victim
            .caps
            .iter()
            .any(|(n, v)| n == "_01567_:285" && (*v - 0.000129859).abs() <= 1e-9),
        "no half-value coupling caps may remain under the local-endpoint rule"
    );

    // `alu_out[0]` (`*D_NET *5328`, file line 250753): the foreign
    // first-node `clk:14782` earns no cap in alu_out[0] — only endpoints
    // on the listing net's own tree are credited. `_09947_:D` is local
    // to alu_out[0], so it takes the full value.
    let alu = &spef.nets["alu_out[0]"];
    assert!(
        !alu.caps.iter().any(|(n, _)| n == "clk:14782"),
        "alu_out[0] caps must not hold foreign endpoint clk:14782"
    );
    assert!(
        alu.caps
            .iter()
            .any(|(n, v)| n == "_09947_:D" && (*v - 1.00887e-05).abs() <= 1e-9),
        "alu_out[0] caps missing full coupling value on local endpoint _09947_:D"
    );
}

// ---------------------------------------------------------------------------
// Per-construct pins — each names the committed file containing the construct
// ---------------------------------------------------------------------------

/// `gcd.rcx.spef` exercises NAME_MAP `*N:suffix` resolution and every
/// escape the corpus produces (`\.`, `\$`, `\[`, `\]`), plus
/// `*R_UNIT 1 OHM`.
#[test]
fn test_gcd_rcx_name_map_escapes_and_ohm_unit() {
    let spef = load_spef(&require(designs_dir().join(
        "gcd/gcd.rcx.spef",
    )))
    .expect("gcd.rcx.spef must parse");
    // NAME_MAP values `dpath\.a_lt_b\$in0\[0\]` and `ctrl\.state\.out\[1\]`
    // resolve through `*N` references and unescape to these net names.
    assert!(
        spef.nets.contains_key("dpath.a_lt_b$in0[0]"),
        "NAME_MAP `*240` must resolve to dpath.a_lt_b$in0[0]"
    );
    assert!(
        spef.nets.contains_key("ctrl.state.out[1]"),
        "NAME_MAP `*238` must resolve to ctrl.state.out[1]"
    );
    // `*RES 1 clk *3:7 5.51247` under `*R_UNIT 1 OHM` stores 5.51247e-3 kohm.
    let clk = &spef.nets["clk"];
    assert!(
        clk.resistors
            .iter()
            .any(|(a, b, r)| a == "clk" && b == "clk:7" && (*r - 5.51247e-3).abs() <= 1e-9),
        "clk resistor clk->clk:7 must be 5.51247e-3 kohm under *R_UNIT 1 OHM"
    );
}

/// `jpeg.routed.spef` mixes bare `amp[0]` and escaped
/// `dc_diff_dout\[0\]` `*D_NET` names in one file — unescape is a no-op
/// on the bare form and strips `\` on the escaped one, so both spellings
/// land on their bracketed names.
#[test]
fn test_jpeg_mixed_bare_and_escaped_bus_names() {
    let spef = load_spef(&require(designs_dir().join(
        "jpeg/jpeg.routed.spef",
    )))
    .expect("jpeg.routed.spef must parse");
    assert!(spef.nets.contains_key("amp[0]"), "bare bus name amp[0]");
    assert!(
        spef.nets.contains_key("dc_diff_dout[0]"),
        "escaped bus name dc_diff_dout\\[0\\] must unescape to dc_diff_dout[0]"
    );
}

/// `repro_extreme_ceff/top.spef` carries `*I`/`*P` `*CONN` variants the
/// reader ignores by design (`PIN_CAP NONE`): exactly 1 net, 2 caps,
/// 1 resistor.
#[test]
fn test_repro_extreme_ceff_conn_variants_ignored() {
    let spef = load_spef(&require(designs_dir().join(
        "repro_extreme_ceff/top.spef",
    )))
    .expect("top.spef must parse");
    assert_eq!(spef.nets.len(), 1);
    let net = spef.nets.values().next().expect("one net");
    assert_eq!(net.caps.len(), 2);
    assert_eq!(net.resistors.len(), 1);
}

/// `edge.spef` is a hand-written fixture whose resistors form a loop
/// (`n1:1→n1:2→n1:3→n1:1` plus tails): the reader keeps all 7 — the BFS
/// spanning tree drops the loop later, in `spef_net_tree`.
#[test]
fn test_edge_spef_resistor_loop_parses() {
    let spef = load_spef(&require(designs_dir().join(
        "sta_edge/resistor_loop/edge.spef",
    )))
    .expect("edge.spef must parse");
    assert_eq!(spef.nets.len(), 1);
    let net = spef.nets.values().next().expect("one net");
    assert_eq!(net.caps.len(), 6);
    assert_eq!(net.resistors.len(), 7);
}

/// `picorv32.guide.spef` writes literal `0` cap values (`7 clk:7 0`) —
/// kept as `0.0` entries, no special-casing.
#[test]
fn test_guide_spef_zero_caps_kept() {
    let spef = load_spef(&require(designs_dir().join(
        "picorv32/picorv32.guide.spef",
    )))
    .expect("picorv32.guide.spef must parse");
    let clk = &spef.nets["clk"];
    assert!(
        clk.caps.iter().any(|(n, v)| n == "clk:7" && v.to_bits() == 0),
        "clk:7 must keep its literal 0 cap entry"
    );
}
