use anyhow::{Context, Result, bail};
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;
use xxhash_rust::xxh3::Xxh3DefaultBuilder;

type FastMap<K, V> = HashMap<K, V, Xxh3DefaultBuilder>;

/// One `*D_NET`: ground capacitors per node and resistors between nodes, in pF and kohm.
/// `couplings` keeps the raw `(first, second, value)` of every 4-field `*CAP` entry for
/// consumers that model crosstalk; the grounded-cap pass in [`parse_spef`] credits each
/// coupling at full value on every endpoint node that belongs to the listing net.
#[derive(Clone, Debug, Default)]
pub struct SpefNet {
    pub total_cap_pf: f32,
    pub caps: Vec<(String, f32)>,
    pub resistors: Vec<(String, String, f32)>,
    pub couplings: Vec<(String, String, f32)>,
}

/// A `*D_NET` under parse: its name, its parasitics, and the `(first, second, value)` of each coupling cap.
type NetParse = (String, SpefNet, Vec<(String, String, f32)>);

#[derive(Clone, Debug, Default)]
pub struct Spef {
    pub nets: HashMap<String, SpefNet>,
}

/// Drops the backslash escapes SPEF puts before bus brackets and the hierarchy delimiter.
pub fn unescape_spef_name(name: &str) -> String {
    unescape_spef_name_cow(name).into_owned()
}

/// Borrowed when the name has no `\` to strip — the common case on real SPEF.
fn unescape_spef_name_cow(name: &str) -> Cow<'_, str> {
    if name.contains('\\') {
        Cow::Owned(name.replace('\\', ""))
    } else {
        Cow::Borrowed(name)
    }
}

fn unit_scale(value: &str, unit: &str, base: &[(&str, f32)]) -> Result<f32> {
    let v: f32 = value
        .parse()
        .with_context(|| format!("bad SPEF unit value `{value}`"))?;
    let u = unit.to_ascii_uppercase();
    base.iter()
        .find(|(name, _)| *name == u)
        .map(|&(_, scale)| v * scale)
        .with_context(|| format!("unsupported SPEF unit `{unit}`"))
}

/// `*12` or `*12:3` refer to the NAME_MAP; everything else is a literal name.
fn resolve<'a>(token: &'a str, map: &'a FastMap<&'a str, String>) -> Cow<'a, str> {
    if let Some(rest) = token.strip_prefix('*') {
        let (index_end, suffix) = match rest.find(':') {
            Some(i) => (i, Some(&rest[i + 1..])),
            None => (rest.len(), None),
        };
        if let Some(name) = map.get(&token[..1 + index_end]) {
            return match suffix {
                Some(s) => Cow::Owned(format!("{name}:{s}")),
                None => Cow::Borrowed(name.as_str()),
            };
        }
    }
    unescape_spef_name_cow(token)
}

/// `*12` in a NAME_MAP section or reference. Anything else starting with `*` is a section header
/// (`*PORTS`) or a `*CONN` pin reference (`*I`), so it cannot be read as a NAME_MAP entry.
fn is_name_map_index(token: &str) -> bool {
    token
        .strip_prefix('*')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

pub fn load_spef(path: &Path) -> Result<Spef> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("Failed to read SPEF {:?}", path))?;
    parse_spef(&text)
}

/// Parses the subset of IEEE 1481 that OpenROAD and common extractors write. Capacitance is
/// converted to pF and resistance to kohm, so that `R * C` is in ns.
pub fn parse_spef(text: &str) -> Result<Spef> {
    #[derive(PartialEq)]
    enum Section {
        None,
        Conn,
        Cap,
        Res,
    }
    let mut c_scale = 1.0f32;
    let mut r_scale = 1.0f32;
    // `*<digits>` keys, slices of the input text — identical lookup semantics to
    // the old `HashMap<String, String>` keyed by the same token, without the
    // `format!("*{index}")` probe allocation.
    let mut name_map: FastMap<&str, String> = FastMap::default();
    let mut in_name_map = false;
    // Finished nets in file order, with the (second node, value) of each coupling cap they list.
    let mut ended: Vec<NetParse> = Vec::new();
    let mut current: Option<NetParse> = None;
    let mut section = Section::None;

    for (line_no, line) in text.lines().enumerate() {
        // At most 4 fields are ever consumed; the fifth slot keeps `len()`
        // able to tell a 4-field line from an over-long one (a reject).
        let mut buf = [""; 5];
        let mut n = 0usize;
        for tok in line.split_ascii_whitespace() {
            if n < buf.len() {
                buf[n] = tok;
            }
            n += 1;
        }
        let tokens = &buf[..n.min(buf.len())];
        let Some(&first) = tokens.first() else {
            continue;
        };
        let at = || format!("SPEF line {}", line_no + 1);
        match first {
            "*C_UNIT" | "*R_UNIT" | "*T_UNIT" if tokens.len() < 3 => {
                bail!("{}: `{first}` needs a value and a unit", at());
            }
            "*C_UNIT" => {
                c_scale = unit_scale(
                    tokens[1],
                    tokens[2],
                    &[("PF", 1.0), ("FF", 1e-3), ("NF", 1e3)],
                )
                .with_context(at)?;
            }
            "*R_UNIT" => {
                r_scale = unit_scale(
                    tokens[1],
                    tokens[2],
                    &[("KOHM", 1.0), ("OHM", 1e-3), ("MOHM", 1e3)],
                )
                .with_context(at)?;
            }
            "*T_UNIT" => {
                // R [kohm] * C [pF] is in ns, so only a ns time unit is consistent with the model.
                let scale = unit_scale(tokens[1], tokens[2], &[("NS", 1.0), ("PS", 1e-3)])
                    .with_context(at)?;
                if (scale - 1.0).abs() > 1e-6 {
                    bail!("{}: only `1 NS` is supported as *T_UNIT", at());
                }
            }
            "*NAME_MAP" => in_name_map = true,
            "*D_NET" => {
                in_name_map = false;
                if tokens.len() < 3 {
                    bail!("{}: malformed *D_NET", at());
                }
                if current.is_some() {
                    bail!("{}: *D_NET without *END", at());
                }
                let net = SpefNet {
                    total_cap_pf: fast_float2::parse::<f32, _>(tokens[2]).with_context(at)? * c_scale,
                    ..Default::default()
                };
                current = Some((resolve(tokens[1], &name_map).into_owned(), net, Vec::new()));
                section = Section::None;
            }
            "*CONN" => section = Section::Conn,
            "*CAP" => section = Section::Cap,
            "*RES" => section = Section::Res,
            "*END" => {
                if let Some(finished) = current.take() {
                    ended.push(finished);
                }
                section = Section::None;
            }
            _ if in_name_map && is_name_map_index(first) => {
                if tokens.len() < 2 {
                    bail!("{}: NAME_MAP entry `{first}` has no name", at());
                }
                name_map.insert(first, unescape_spef_name(tokens[1]));
            }
            _ if in_name_map && first.starts_with('*') => in_name_map = false,
            _ => {
                let Some((_, net, couplings)) = current.as_mut() else {
                    continue;
                };
                match section {
                    Section::Cap if tokens.len() == 3 => {
                        net.caps.push((
                            resolve(tokens[1], &name_map).into_owned(),
                            fast_float2::parse::<f32, _>(tokens[2]).with_context(at)? * c_scale,
                        ));
                    }
                    Section::Cap if tokens.len() == 4 => {
                        let value = fast_float2::parse::<f32, _>(tokens[3]).with_context(at)? * c_scale;
                        couplings.push((
                            resolve(tokens[1], &name_map).into_owned(),
                            resolve(tokens[2], &name_map).into_owned(),
                            value,
                        ));
                    }
                    Section::Cap => bail!("{}: *CAP entry must have 3 or 4 fields", at()),
                    Section::Res if tokens.len() == 4 => {
                        net.resistors.push((
                            resolve(tokens[1], &name_map).into_owned(),
                            resolve(tokens[2], &name_map).into_owned(),
                            fast_float2::parse::<f32, _>(tokens[3]).with_context(at)? * r_scale,
                        ));
                    }
                    Section::Res => bail!("{}: *RES entry must have 4 fields", at()),
                    // *CONN entries are not modeled, and lines outside any section carry header
                    // fields (*SPEF, *DESIGN, *DATE, ...) that the database does not use.
                    Section::Conn | Section::None => {}
                }
            }
        }
    }
    if current.is_some() {
        bail!("SPEF: *D_NET without *END (truncated file?)");
    }

    // Node owners: resistor endpoints first, then cap first-nodes; the first net in file order wins.
    let mut owner: FastMap<&str, usize> = FastMap::default();
    for (i, (_, net, _)) in ended.iter().enumerate() {
        for (a, b, _) in &net.resistors {
            owner.entry(a.as_str()).or_insert(i);
            owner.entry(b.as_str()).or_insert(i);
        }
    }
    for (i, (_, net, _)) in ended.iter().enumerate() {
        for (node, _) in &net.caps {
            owner.entry(node.as_str()).or_insert(i);
        }
    }
    // A coupling cap grounds its full value on every endpoint node that belongs to the
    // listing net's tree (measured on OpenSTA `report_dcalc`: single-listed couplings credit
    // only the local endpoint — `latch_parasitic` gclk_net C1 stays at its ground-cap value —
    // while OpenRCX's double listing credits each side once, reproducing the earlier
    // full-first + half-per-listing rule's live caps on routed SPEFs).
    let mut credits: Vec<(usize, String, f32)> = Vec::new();
    for (i, (_, _, couplings)) in ended.iter().enumerate() {
        for (first, second, value) in couplings {
            if owner.get(first.as_str()) == Some(&i) {
                credits.push((i, first.clone(), *value));
            }
            if owner.get(second.as_str()) == Some(&i) {
                credits.push((i, second.clone(), *value));
            }
        }
    }
    drop(owner);
    for (i, node, value) in credits {
        ended[i].1.caps.push((node, value));
    }
    for (_, net, couplings) in ended.iter_mut() {
        net.couplings = std::mem::take(couplings);
    }

    let mut spef = Spef::default();
    for (name, net, _) in ended {
        spef.nets.insert(name, net);
    }
    Ok(spef)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{design_dir, require};

    const SAMPLE: &str = "*SPEF \"ieee 1481-1999\"\n*C_UNIT 1 FF\n*R_UNIT 1 OHM\n*T_UNIT 1 NS\n\
        *NAME_MAP\n*1 net\\[0\\]\n*2 u1\n\
        *D_NET *1 5\n*CONN\n*I *2:A I\n*CAP\n1 *1:1 2\n2 *1:1 *1:2 1\n*RES\n1 *1:1 *2:A 100\n*END\n";

    #[test]
    fn converts_units_and_resolves_the_name_map() {
        let spef = parse_spef(SAMPLE).unwrap();
        let net = &spef.nets["net[0]"];
        assert!((net.total_cap_pf - 0.005).abs() < 1e-9);
        assert_eq!(net.caps.len(), 2);
        assert_eq!(net.caps[0].0, "net[0]:1");
        assert!((net.caps[0].1 - 0.002).abs() < 1e-9);
        // 1 OHM = 1e-3 kohm
        assert_eq!(net.resistors[0].1, "u1:A");
        assert!((net.resistors[0].2 - 0.1).abs() < 1e-6);
    }

    #[test]
    fn rejects_a_time_unit_other_than_ns() {
        assert!(parse_spef("*T_UNIT 1 PS\n").is_err());
    }

    #[test]
    fn test_aes_routed_spef_present() {
        let path = require(design_dir("aes").join("aes.routed.spef"));
        let spef = load_spef(&path).expect("aes.routed.spef must parse");
        assert!(!spef.nets.is_empty(), "aes.routed.spef has no nets");
    }

    #[test]
    fn test_jpeg_routed_spef_present() {
        let path = require(design_dir("jpeg").join("jpeg.routed.spef"));
        let spef = load_spef(&path).expect("jpeg.routed.spef must parse");
        assert!(!spef.nets.is_empty(), "jpeg.routed.spef has no nets");
    }

    #[test]
    fn test_ibex_routed_spef_present() {
        let path = require(design_dir("ibex").join("ibex.routed.spef"));
        let spef = load_spef(&path).expect("ibex.routed.spef must parse");
        assert!(!spef.nets.is_empty(), "ibex.routed.spef has no nets");
    }

    #[test]
    fn rejects_a_unit_line_without_its_unit() {
        assert!(parse_spef("*C_UNIT 1\n").is_err());
    }

    #[test]
    fn rejects_a_cap_entry_with_a_missing_value() {
        let text = SAMPLE.replace("2 *1:1 *1:2 1\n", "2 *1:1 *1:2\n");
        let msg = format!("{:#}", parse_spef(&text).unwrap_err());
        assert!(msg.contains("SPEF line 13"), "{msg}");
    }

    #[test]
    fn rejects_a_res_entry_with_a_missing_value() {
        let text = SAMPLE.replace("1 *1:1 *2:A 100\n", "1 *1:1 *2:A\n");
        assert!(parse_spef(&text).is_err());
    }

    #[test]
    fn rejects_a_net_without_end() {
        let text = SAMPLE.replace("*END\n", "");
        let msg = format!("{:#}", parse_spef(&text).unwrap_err());
        assert!(msg.contains("without *END"), "{msg}");
    }

    #[test]
    fn rejects_a_second_d_net_before_the_first_one_ends() {
        let text = "*D_NET A 1\n*D_NET B 1\n*END\n";
        let msg = format!("{:#}", parse_spef(text).unwrap_err());
        assert!(msg.contains("without *END"), "{msg}");
    }

    #[test]
    fn rejects_a_name_map_entry_without_a_name() {
        let text = SAMPLE.replace("*2 u1\n", "*2\n");
        assert!(parse_spef(&text).is_err());
    }

    #[test]
    fn rejects_a_numbered_name_map_entry_without_a_name() {
        let err = parse_spef("*NAME_MAP\n*123\n").unwrap_err();
        assert!(format!("{err:#}").contains("NAME_MAP entry `*123` has no name"));
    }

    #[test]
    fn name_map_ends_at_the_ports_section() {
        let text = "*C_UNIT 1 FF\n*R_UNIT 1 OHM\n*NAME_MAP\n*1 net\n*PORTS\nclk I\n\
            *D_NET *1 5\n*CAP\n1 *1:1 2\n*RES\n1 *1:1 *1:2 1\n*END\n";
        let spef = parse_spef(text).unwrap();
        assert!(spef.nets.contains_key("net"));
    }

    #[test]
    fn parses_the_gcd_routed_rcx_spef() {
        let path = require(design_dir("gcd").join("gcd.rcx.spef"));
        let spef = load_spef(&path).expect("gcd.rcx.spef must parse");
        assert_eq!(spef.nets.len(), 269);
        assert!(
            spef.nets.contains_key("clk"),
            "NAME_MAP entry *3 must resolve to clk"
        );
    }

    fn cap_at(net: &SpefNet, node: &str) -> f32 {
        net.caps
            .iter()
            .filter(|(n, _)| n == node)
            .map(|(_, v)| v)
            .sum()
    }

    /// Net A lists couplings to B:1 (owned by B's resistor), to Z:9 (owned by nobody), and to A:2
    /// (owned by A's own resistor). A coupling grounds its full value on each endpoint node that
    /// belongs to the listing net — foreign endpoints get nothing (OpenSTA `report_dcalc` on
    /// `latch_parasitic`: a single listing under `d_la3` leaves `gclk_net`'s C1 at its
    /// ground-cap value). Net B re-lists the A:1–B:1 coupling OpenRCX-style, so B:1 collects
    /// the full value from its own block.
    #[test]
    fn coupling_grounds_full_value_on_local_endpoints() {
        let text = "*C_UNIT 1 FF\n*R_UNIT 1 OHM\n*T_UNIT 1 NS\n\
            *D_NET A 3\n*CAP\n1 A:1 1\n2 A:1 B:1 2\n3 A:1 Z:9 6\n4 A:1 A:2 4\n*RES\n1 A:1 A:2 100\n*END\n\
            *D_NET B 1\n*CAP\n1 B:2 1\n2 B:1 A:1 2\n*RES\n1 B:1 B:2 50\n*END\n";
        let spef = parse_spef(text).unwrap();
        let (a, b) = (&spef.nets["A"], &spef.nets["B"]);
        assert!((a.total_cap_pf - 0.003).abs() < 1e-6);
        assert!(
            (cap_at(a, "A:1") - 0.013).abs() < 1e-6,
            "full coupling values stay on the local first node"
        );
        assert!(
            (cap_at(a, "A:2") - 0.004).abs() < 1e-6,
            "A:2 is local to A's listing and gets the full value"
        );
        assert!(
            (cap_at(b, "B:1") - 0.002).abs() < 1e-6,
            "B:1 is foreign to A's listing but local to B's own"
        );
        assert!((cap_at(b, "B:2") - 0.001).abs() < 1e-6);
        assert_eq!(a.couplings.len(), 3);
        assert_eq!(b.couplings.len(), 1);
        assert!(
            spef.nets.values().all(|n| cap_at(n, "Z:9") == 0.0),
            "unowned node gets nothing"
        );
    }

    /// Every truncation from the first `*D_NET` through its `*END` must be rejected, and no
    /// truncation may panic.
    #[test]
    fn test_every_truncation_of_sample_is_rejected_or_parsed_without_panic() {
        let net_start = SAMPLE.find("*D_NET").expect("fixture has a net");
        let end = SAMPLE.find("*END").expect("fixture has *END") + "*END".len();
        for n in 0..=SAMPLE.len() {
            let result = parse_spef(&SAMPLE[..n]);
            if n >= net_start + "*D_NET".len() && n < end {
                assert!(result.is_err(), "truncation at {n} bytes was accepted");
            }
        }
    }
}
