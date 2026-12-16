#!/usr/bin/env python3
"""Antenna-violation decomposition for the drt-antenna-attrib ticket.

Turns `check_antennas -verbose` transcripts (antenna_probe.sh) plus the
two routed DEFs, the placed DEF, the guide, and the sky130 LEF/TLEF
into the T1-T8 tables consumed by the pre-registered verdict gate in
kurena/tasks/drt-antenna-attrib/design/decision.md. It is a measurement
tool: it never modifies inputs, aborts loudly on grammar drift or
integrity-anchor failure, and its `--out` JSON sidecar is
byte-deterministic (sorted keys, no timestamps, no wall-clock fields).

Cell model: a violated cell is one `(VIOLATED)`-marked requirement in
the verbose log, keyed by (net, pin_label, stack_element, rule_kind)
where rule_kind is par/psr (partial family) or car/csr (cumulative
family) resolved from the requirement label on the `Required ratio:`
line. Stack elements are routing layers (li1, met1..met5) and cut
layers (mcon, via..via4); each maps to exactly one layer group
(pin_access / low_route / upper_route) per the LEF stack order
li1, mcon, met1, via, met2, via2, met3, via3, met4, via4, met5 — a cut
element joins the group of the routing layer immediately above it.

T8 applies the decision.md ordered classifier per violating net; the
verdict is a pure function of T1-T7 outputs.
"""

import argparse
import json
import math
import re
import sys
from collections import Counter, defaultdict

# ---------------------------------------------------------------------------
# names
# ---------------------------------------------------------------------------

def unescape(s):
    """Tcl/DEF escaped name -> raw (`alu_out\\[19\\]` -> `alu_out[19]`)."""
    return re.sub(r"\\(.)", r"\1", s)


# ---------------------------------------------------------------------------
# verbose-log parser (check_antennas -verbose)
# ---------------------------------------------------------------------------

RE_NET = re.compile(r"^Net:\s+(\S+)")
RE_PIN = re.compile(r"^\s+Pin:\s+(\S.*?)\s*$")
RE_LAYER = re.compile(r"^\s+Layer:\s+(\S+)")
RE_RATIO = re.compile(r"^\s+(Partial|Cumulative) area ratio:\s*(-?[\d.]+)")
RE_REQ = re.compile(r"^\s+Required ratio:\s*(-?[\d.]+)\s*\(([^)]*)\)(.*)$")
RE_FOUND_NETS = re.compile(r"Found (\d+) net violations")
RE_FOUND_PINS = re.compile(r"Found (\d+) pin violations")

# requirement label on the `Required ratio:` line -> rule kind
RULE_LABELS = {
    "Gate area": "par",
    "Side area": "psr",
    "Cumulative area": "car",
    "Cumulative side area": "csr",
}
RULE_FAMILY = {"par": "partial", "psr": "partial",
               "car": "cumulative", "csr": "cumulative"}
ARMING_KIND = {"Partial": "partial", "Cumulative": "cumulative"}
# consistency: a "Partial area ratio" arms par/psr, "Cumulative ..." arms car/csr
KIND_RULES = {"partial": {"par", "psr"}, "cumulative": {"car", "csr"}}


def fail(msg):
    sys.exit(f"antenna_decompose: {msg}")


def parse_verbose(path):
    """`check_antennas -verbose` transcript -> ordered violating nets.

    Each net: {"net", "pins": [pin rows], "cells": [violated cells]}.
    Each pin row: {"label" (verbatim), "inst", "mterm", "master"}.
    Each cell: {"pin", "layer", "rule", "family", "actual", "required",
                "severity"}.
    """
    nets = []
    cur_net = cur_pin = cur_layer = None
    pending = None  # (arm_kind, actual) awaiting its Required ratio line
    exp_nets = exp_pins = None
    n_lines = 0
    with open(path) as f:
        for raw in f:
            n_lines += 1
            ln = raw.rstrip("\n")
            m = RE_NET.match(ln)
            if m:
                cur_net = {"net": unescape(m.group(1)), "pins": [], "cells": []}
                nets.append(cur_net)
                cur_pin = cur_layer = None
                pending = None
                continue
            m = RE_FOUND_NETS.search(ln)
            if m:
                exp_nets = int(m.group(1))
                continue
            m = RE_FOUND_PINS.search(ln)
            if m:
                exp_pins = int(m.group(1))
                continue
            if cur_net is None:
                continue
            m = RE_PIN.match(ln)
            if m:
                label = m.group(1)
                master = None
                base = label
                mm = re.match(r"^(.*?)\s*\(([^()]*)\)\s*$", label)
                if mm:
                    base, master = mm.group(1).strip(), mm.group(2).strip()
                inst, _, mterm = base.partition("/")
                cur_pin = {"label": label, "base": base, "inst": inst,
                           "mterm": mterm, "master": master}
                cur_net["pins"].append(cur_pin)
                cur_layer = None
                pending = None
                continue
            m = RE_LAYER.match(ln)
            if m:
                cur_layer = m.group(1)
                pending = None
                continue
            m = RE_RATIO.match(ln)
            if m:
                pending = (ARMING_KIND[m.group(1)], float(m.group(2)))
                continue
            m = RE_REQ.match(ln)
            if m:
                if pending is None:
                    fail(f"{path}:{n_lines}: Required ratio without a "
                         f"preceding area ratio: {ln!r}")
                arm, actual = pending
                pending = None
                required = float(m.group(1))
                label = m.group(2).strip()
                violated = "(VIOLATED)" in m.group(3)
                if label not in RULE_LABELS:
                    fail(f"{path}:{n_lines}: unknown requirement label "
                         f"{label!r}: {ln!r}")
                rule = RULE_LABELS[label]
                if rule not in KIND_RULES[arm]:
                    fail(f"{path}:{n_lines}: arming/kind mismatch "
                         f"({arm} vs {rule}): {ln!r}")
                if violated:
                    if cur_pin is None or cur_layer is None:
                        fail(f"{path}:{n_lines}: VIOLATED outside pin/layer "
                             f"context: {ln!r}")
                    sev = (actual / required) if required > 0 else None
                    cur_net["cells"].append({
                        "pin": cur_pin["base"], "layer": cur_layer,
                        "rule": rule, "family": RULE_FAMILY[rule],
                        "actual": actual, "required": required,
                        "severity": sev,
                    })
                continue
    if exp_nets is None or exp_pins is None:
        fail(f"{path}: missing [INFO ANT-000x] anchors")
    return {"path": path, "nets": nets,
            "anchor_net_violations": exp_nets,
            "anchor_pin_violations": exp_pins}


# ---------------------------------------------------------------------------
# layer model
# ---------------------------------------------------------------------------

# LEF stack order bottom -> top; a cut element joins the group of the
# routing layer immediately above it.
STACK = ["li1", "mcon", "met1", "via", "met2", "via2", "met3",
         "via3", "met4", "via4", "met5"]
ROUTING_LAYERS = ["li1", "met1", "met2", "met3", "met4", "met5"]
ROUTING_INDEX = {l: i for i, l in enumerate(ROUTING_LAYERS)}
# metal index for guide_max_metal: li1 -> 0, metN -> N
METAL_INDEX = {"li1": 0, "met1": 1, "met2": 2, "met3": 3, "met4": 4,
               "met5": 5}

LAYER_GROUP = {}
for _l in ("li1", "met1", "mcon"):
    LAYER_GROUP[_l] = "pin_access"
for _l in ("met2", "via"):
    LAYER_GROUP[_l] = "low_route"
for _l in ("met3", "met4", "met5", "via2", "via3", "via4"):
    LAYER_GROUP[_l] = "upper_route"

# stack element -> routing layer used for guide comparison and
# wl-on-violated-layers: routing elements map to themselves, cut
# elements to the routing layer immediately above them in STACK.
ABOVE_ROUTING = {}
for _i, _el in enumerate(STACK):
    if _el in ROUTING_INDEX:
        ABOVE_ROUTING[_el] = _el
    else:
        for _j in range(_i + 1, len(STACK)):
            if STACK[_j] in ROUTING_INDEX:
                ABOVE_ROUTING[_el] = STACK[_j]
                break

LOW_PLUS_UPPER = {"met2", "met3", "met4", "met5"}


def layer_group(elem):
    g = LAYER_GROUP.get(elem)
    if g is None:
        fail(f"stack element {elem!r} maps to no layer group")
    return g


# ---------------------------------------------------------------------------
# DEF parser (NETS geometry + COMPONENTS diode census)
# ---------------------------------------------------------------------------

RE_UNITS = re.compile(r"UNITS DISTANCE MICRONS (\d+)")
RE_NETS = re.compile(r"^NETS \d+ ;\n(.*?)^END NETS", re.M | re.S)
RE_ENTRY_START = re.compile(r"^\s+- (\S+)(.*)$")
RE_PATH_START = re.compile(r"^\s*(?:NEW|\+\s+(?:ROUTED|COVERED|FIXED))\s+(\S+)(.*)$")
RE_PAREN = re.compile(r"\(([^()]*)\)")
RE_VIA_NAME = re.compile(r"^[A-Za-z_][\w.\[\]/:]*$")
RE_NUM = re.compile(r"^-?\d+$")


def tokenize_geometry(rest):
    """Path-statement tail -> ordered tokens: ('pt', [fields]) |
    ('rect', [4 nums]) | ('via', name) | ('kw', word)."""
    toks = []
    pos = 0
    for m in re.finditer(r"\(([^()]*)\)|([^\s()]+)", rest):
        if m.group(1) is not None:
            toks.append(("paren", m.group(1)))
        else:
            toks.append(("word", m.group(2)))
    out = []
    expect_rect = False
    i = 0
    while i < len(toks):
        kind, val = toks[i]
        if kind == "word":
            if expect_rect:
                fail(f"expected RECT argument group, got {val!r} "
                     f"in {rest!r}")
            if val == "RECT":
                expect_rect = True
                i += 1
                continue
            if RE_VIA_NAME.match(val):
                out.append(("via", val))
                i += 1
                continue
            fail(f"unrecognized token {val!r} in path statement: {rest!r}")
        else:
            fields = val.split()
            if expect_rect:
                if len(fields) != 4 or not all(RE_NUM.match(x) for x in fields):
                    fail(f"malformed RECT args {val!r} in {rest!r}")
                out.append(("rect", [int(x) for x in fields]))
                expect_rect = False
            else:
                if len(fields) not in (2, 3):
                    fail(f"malformed point ({val!r}) in {rest!r}")
                out.append(("pt", fields))
        i += 1
    if expect_rect:
        fail(f"RECT without argument group in {rest!r}")
    return out


def parse_point(fields, last_point, ctx):
    """Resolve one `( x y [ext] )` point; `*` inherits per-axis from
    last_point (which carries across statements within the entry)."""
    if len(fields) == 3:
        ext = fields[2]
        if ext != "0":
            fail(f"{ctx}: nonzero/'*' wire-extension value {ext!r}")
    xy = []
    for axis, t in enumerate(fields[:2]):
        if t == "*":
            if last_point is None:
                fail(f"{ctx}: '*' coordinate with no previous point")
            xy.append(last_point[axis])
        elif RE_NUM.match(t):
            xy.append(int(t))
        else:
            fail(f"{ctx}: non-numeric coordinate {t!r}")
    return (xy[0], xy[1])


def parse_components(text):
    """COMPONENTS section -> {inst: macro}."""
    comps = {}
    m = re.search(r"^COMPONENTS \d+ ;\n(.*?)^END COMPONENTS", text, re.M | re.S)
    if m is None:
        fail("no COMPONENTS section")
    for mm in re.finditer(r"^\s+- (\S+) (\S+)", m.group(1), re.M):
        comps[mm.group(1)] = mm.group(2)
    return comps


def parse_vias_section(text):
    """DEF VIAS section -> {via_name: cut_layer} via `+ LAYERS a cut b`."""
    out = {}
    m = re.search(r"^VIAS \d+ ;\n(.*?)^END VIAS", text, re.M | re.S)
    if m is None:
        return out
    for e in re.split(r"^\s+- ", m.group(1), flags=re.M)[1:]:
        name = e.split()[0]
        lm = re.search(r"\+\s+LAYERS\s+(\S+)\s+(\S+)\s+(\S+)", e)
        if lm is None:
            fail(f"VIAS entry {name!r} without + LAYERS triple")
        out[name] = lm.group(2)
    return out


def parse_def(path, via_cut_tlef, keep_geom=False):
    """Routed DEF -> per-net geometry census + component map.

    `keep_geom` retains the raw `wire_segs`/`via_pts`/`shape_rects`
    geometry lists per net (DBU) — the floor spot-check's movable-
    coverage census consumes them; the default drops them."""
    text = open(path).read()
    m = RE_UNITS.search(text)
    if m is None:
        fail(f"{path}: no UNITS DISTANCE MICRONS record")
    dbu = int(m.group(1))
    comps = parse_components(text)
    def_vias = parse_vias_section(text)

    def via_cut(name):
        if name in def_vias:
            return def_vias[name]
        if name in via_cut_tlef:
            return via_cut_tlef[name]
        fail(f"{path}: via name {name!r} resolves to no cut layer")

    m = RE_NETS.search(text)
    if m is None:
        fail(f"{path}: no NETS section")
    body = m.group(1)
    lines = body.splitlines()
    nets = {}
    i = 0
    n = len(lines)
    while i < n:
        if not lines[i].strip():
            i += 1
            continue
        hm = RE_ENTRY_START.match(lines[i])
        if hm is None:
            fail(f"{path}: unrecognized NETS line {i}: {lines[i]!r}")
        name = unescape(hm.group(1))
        entry_lines = [hm.group(2)]
        i += 1
        while ";" not in entry_lines[-1]:
            if i >= n:
                fail(f"{path}: unterminated NETS entry for {name!r}")
            entry_lines.append(lines[i])
            i += 1
        nets[name] = {"component_pins": [], "io_pins": [], "port": None,
                      "wire_pts": [], "vias": [], "rects": []}
        # Pin tuples occupy every entry line before the first geometry
        # statement (`NEW`/`+ ROUTED|COVERED|FIXED`); they may span
        # many lines (clk carries ~1.6k pins). Scanning only the first
        # line undercounts fanout — the HPWL leg needs them all.
        header_lines = []
        for el in entry_lines:
            if RE_PATH_START.match(el):
                break
            header_lines.append(el)
        header = "\n".join(header_lines)
        for pm in RE_PAREN.finditer(header):
            fields = pm.group(1).split()
            if fields and fields[0] == "PIN":
                nets[name]["io_pins"].append(fields[1] if len(fields) > 1 else "")
                nets[name]["port"] = fields[1] if len(fields) > 1 else ""
            elif len(fields) == 2:
                nets[name]["component_pins"].append((fields[0], fields[1]))
            else:
                fail(f"{path}: unrecognized pin tuple ({pm.group(1)!r}) "
                     f"on net {name}")
        last_point = None
        geom_seen = False
        for el in entry_lines[1:]:
            sm = RE_PATH_START.match(el)
            if sm is None:
                continue  # + USE / other metadata lines carry no geometry
            layer, rest = sm.group(1), sm.group(2)
            # strip trailing ';' and an optional path width —
            # tokenize_geometry only sees geometry
            rest = rest.split(";")[0]
            rest = re.sub(r"^\s*\d+(?=\s)", "", rest)
            seg_prev = None
            for tok in tokenize_geometry(rest):
                if tok[0] == "pt":
                    pt = parse_point(tok[1], last_point,
                                     f"{path} net {name}")
                    if seg_prev is not None:
                        nets[name]["wire_pts"].append(
                            (layer, seg_prev, pt))
                    seg_prev = pt
                    last_point = pt
                    geom_seen = True
                elif tok[0] == "rect":
                    anchor = seg_prev if seg_prev is not None \
                        else last_point
                    if anchor is None:
                        fail(f"{path} net {name}: RECT with no anchor point")
                    dx1, dy1, dx2, dy2 = tok[1]
                    nets[name]["rects"].append(
                        (layer, anchor[0] + min(dx1, dx2),
                         anchor[1] + min(dy1, dy2),
                         anchor[0] + max(dx1, dx2),
                         anchor[1] + max(dy1, dy2)))
                    geom_seen = True
                elif tok[0] == "via":
                    at = seg_prev if seg_prev is not None else last_point
                    if at is None:
                        fail(f"{path} net {name}: via with no anchor point")
                    nets[name]["vias"].append(
                        (via_cut(tok[1]), at[0], at[1], tok[1]))
                    geom_seen = True
        nets[name]["has_geom"] = geom_seen or bool(nets[name]["vias"]) \
            or bool(nets[name]["rects"])
        nets[name]["fanout"] = len(nets[name]["component_pins"])
        nets[name]["port_present"] = nets[name]["port"] is not None
    # per-net derived geometry
    for name, g in nets.items():
        wl = Counter()
        for layer, p, q in g["wire_pts"]:
            wl[layer] += abs(q[0] - p[0]) + abs(q[1] - p[1])
        g["wirelength_dbu"] = sum(wl.values())
        g["wirelength_um"] = g["wirelength_dbu"] / dbu
        g["layer_wl_dbu"] = dict(wl)
        g["layer_wl_um"] = {k: v / dbu for k, v in wl.items()}
        g["via_cut_counts"] = Counter(v[0] for v in g["vias"])
        g["segments"] = len(g["wire_pts"])
        g["via_names"] = Counter(v[3] for v in g["vias"])
        xs, ys = [], []
        for _, p, q in g["wire_pts"]:
            xs += [p[0], q[0]]
            ys += [p[1], q[1]]
        for _, x, y, _ in g["vias"]:
            xs.append(x)
            ys.append(y)
        for _, x1, y1, x2, y2 in g["rects"]:
            xs += [x1, x2]
            ys += [y1, y2]
        g["bbox"] = (min(xs), min(ys), max(xs), max(ys)) if xs else None
        if keep_geom:
            g["wire_segs"] = list(g["wire_pts"])
            g["via_pts"] = list(g["vias"])
            g["shape_rects"] = list(g["rects"])
        del g["wire_pts"], g["vias"], g["rects"]
    return {"path": path, "dbu_per_micron": dbu, "nets": nets,
            "components": comps, "def_vias": def_vias}


# ---------------------------------------------------------------------------
# TLEF / LEF parsing
# ---------------------------------------------------------------------------

def parse_tlef(path):
    """TLEF -> {via: cut_layer} for every named VIA block."""
    text = open(path).read()
    cut_names = set()
    for m in re.finditer(r"^LAYER (\S+)\n(.*?)^END \1", text, re.M | re.S):
        if re.search(r"^\s*TYPE CUT\s*;", m.group(2), re.M):
            cut_names.add(m.group(1))
    via_cut = {}
    for m in re.finditer(r"^VIA (\S+).*?^END \1", text, re.M | re.S):
        name, blk = m.group(1), m.group(0)
        layers = re.findall(r"^\s*LAYER (\S+)\s*;", blk, re.M)
        cuts = [l for l in layers if l in cut_names]
        if len(cuts) == 1:
            via_cut[name] = cuts[0]
    return {"via_cut": via_cut}


def parse_lef_gate_areas(path):
    """LEF -> {(master, mterm): max ANTENNAGATEAREA}."""
    out = {}
    master = pin = None
    for line in open(path):
        s = line.strip()
        mm = re.match(r"^MACRO (\S+)", s)
        if mm:
            master, pin = mm.group(1), None
            continue
        mp = re.match(r"^PIN (\S+)", s)
        if mp and master is not None:
            pin = mp.group(1)
            continue
        if s.startswith("END "):
            tok = s.split()[1]
            if pin is not None and tok == pin:
                pin = None
            elif master is not None and tok == master:
                master = None
            continue
        ma = re.match(r"^ANTENNAGATEAREA\s+([\d.]+)", s)
        if ma and master is not None and pin is not None:
            key = (master, pin)
            v = float(ma.group(1))
            out[key] = max(out.get(key, 0.0), v)
    return out


# ---------------------------------------------------------------------------
# guide
# ---------------------------------------------------------------------------

def parse_guide(path):
    """Congestion guide -> {net: {"layers": set, "max_metal": int}}."""
    out = {}
    cur = None
    in_block = False
    for line in open(path):
        s = line.strip()
        if not s:
            continue
        if s == "(":
            in_block = True
            continue
        if s == ")":
            in_block = False
            cur = None
            continue
        if in_block and cur is not None:
            f = s.split()
            if len(f) == 5:
                layer = f[4]
                cur["layers"].add(layer)
                if layer in METAL_INDEX:
                    cur["max_metal"] = max(cur["max_metal"], METAL_INDEX[layer])
            continue
        if not in_block:
            cur = {"layers": set(), "max_metal": -1}
            out[unescape(s)] = cur
    return out


# ---------------------------------------------------------------------------
# diode census
# ---------------------------------------------------------------------------

def diode_census(defn):
    """-> ({inst: macro} filtered to diode macros, {net: [diode insts]})."""
    diodes = {i: m for i, m in defn["components"].items()
              if "diode" in m.lower()}
    nets = defaultdict(list)
    for name, g in defn["nets"].items():
        for inst, _pin in g["component_pins"]:
            if inst in diodes:
                nets[name].append(inst)
    return {"count": len(diodes), "instances": diodes,
            "nets": {k: sorted(v) for k, v in sorted(nets.items())}}


# ---------------------------------------------------------------------------
# per-net violation enrichment
# ---------------------------------------------------------------------------

def net_class(name, guided):
    low = name.lower()
    if "clk" in low or "clock" in low:
        cls = "clock"
    elif name.startswith("mem_"):
        cls = "mem"
    elif re.fullmatch(r"_\d+_", name):
        cls = "anonymous"
    else:
        cls = "signal"
    return f"{cls}_{'guided' if guided else 'unguided'}"


def enrich_violations(vlog, defn, guide):
    """Join verbose cells to DEF geometry + guide; emit per-net records."""
    out = []
    seen = set()
    for vn in vlog["nets"]:
        name = vn["net"]
        if name in seen:
            fail(f"{vlog['path']}: duplicate Net block {name!r}")
        seen.add(name)
        g = defn["nets"].get(name)
        if g is None:
            fail(f"{vlog['path']}: violating net {name!r} absent from DEF")
        cells = vn["cells"]
        if not cells:
            fail(f"{vlog['path']}: Net block {name!r} has no violated cells")
        gd = guide.get(name)
        guided = gd is not None
        guide_layers = sorted(gd["layers"]) if gd else []
        guide_max = gd["max_metal"] if gd else -1
        # per-cell enrichment
        enriched = []
        grp_cells = Counter()
        fam_cells = Counter()
        upper_offguide = 0
        upper_total = 0
        for c in cells:
            grp = layer_group(c["layer"])
            e = dict(c)
            e["group"] = grp
            e["routing_layer"] = ABOVE_ROUTING[c["layer"]]
            rl = e["routing_layer"]
            off = (rl not in (gd["layers"] if gd else set())) or \
                (METAL_INDEX[rl] > guide_max)
            e["off_guide"] = off
            enriched.append(e)
            grp_cells[grp] += 1
            fam_cells[c["family"]] += 1
            if grp == "upper_route":
                upper_total += 1
                if off:
                    upper_offguide += 1
        severities = [c["severity"] for c in enriched
                      if c["severity"] is not None]
        max_sev = max(severities) if severities else None
        max_act = max(c["actual"] for c in enriched)
        # wire exposure
        wl_total = g["wirelength_um"]
        wl_low_upper = sum(g["layer_wl_um"].get(l, 0.0)
                           for l in LOW_PLUS_UPPER)
        wl_low_upper_share = (wl_low_upper / wl_total) if wl_total else 0.0
        violated_routing = {ABOVE_ROUTING[c["layer"]] for c in enriched}
        wl_on_viol = sum(g["layer_wl_um"].get(l, 0.0)
                         for l in violated_routing)
        wl_on_viol_share = (wl_on_viol / wl_total) if wl_total else 0.0
        n_viol_pins = len({c["pin"] for c in enriched})
        rec = {
            "net": name,
            "net_class": net_class(name, guided),
            "guided": guided,
            "guide_layers": guide_layers,
            "guide_max_metal": guide_max if guided else None,
            "cells": enriched,
            "n_cells": len(enriched),
            "cells_by_group": dict(sorted(grp_cells.items())),
            "cells_by_family": dict(sorted(fam_cells.items())),
            "violated_pins": n_viol_pins,
            "pin_rows": len(vn["pins"]),
            "max_severity": max_sev,
            "max_actual": max_act,
            "routed": g["has_geom"],
            "fanout": g["fanout"],
            "port_present": g["port_present"],
            "wirelength_um": wl_total,
            "wirelength_by_layer_um": dict(sorted(g["layer_wl_um"].items())),
            "wl_low_plus_upper_share": wl_low_upper_share,
            "wl_on_violated_layers_share": wl_on_viol_share,
            "vias_by_cut": dict(sorted(g["via_cut_counts"].items())),
            "via_total": sum(g["via_cut_counts"].values()),
            "segments": g["segments"],
            "bbox": list(g["bbox"]) if g["bbox"] else None,
            "wirelen_per_violating_pin":
                (wl_total / n_viol_pins) if n_viol_pins else None,
            "upper_route_cells": upper_total,
            "upper_route_offguide_cells": upper_offguide,
        }
        # gate-area proxy per cell: actual * gate_area (side-area units)
        for e in rec["cells"]:
            master = None
            for p in vn["pins"]:
                if p["base"] == e["pin"]:
                    master = p["master"]
                    break
            ga = None
            if master:
                inst, _, mterm = e["pin"].partition("/")
                ga = GATE_AREAS.get((master, mterm))
            e["gate_area"] = ga
            e["side_area_proxy"] = (e["actual"] * ga
                                    if ga is not None else None)
        out.append(rec)
    return out


GATE_AREAS = {}


# ---------------------------------------------------------------------------
# T8 classifier (decision.md section 1, ordered, first match wins)
# ---------------------------------------------------------------------------

def classify_net(rec, ctx):
    """-> mechanism class for one violating net."""
    cells = rec["cells"]
    n = len(cells)
    grp = Counter(c["group"] for c in cells)
    # 1. missing_diode
    if (ctx["ours_diode_count"] == 0 and ctx["oroute_diode_count"] > 0
            and rec["net"] in ctx["oroute_diode_nets"]):
        return "missing_diode"
    # 2. pin_access_paint
    if grp["pin_access"] * 2 >= n:
        return "pin_access_paint"
    cum = [c for c in cells if c["family"] == "cumulative"]
    if cum:
        cum_pa = sum(1 for c in cum if c["group"] == "pin_access")
        upper_partial = any(c["group"] == "upper_route"
                            and c["family"] == "partial" for c in cells)
        if cum_pa * 2 >= len(cum) and not upper_partial:
            return "pin_access_paint"
    # 3. layer_choice
    if grp["upper_route"] * 2 >= n:
        up = [c for c in cells if c["group"] == "upper_route"]
        off = sum(1 for c in up if c["off_guide"])
        if off * 2 >= len(up):
            return "layer_choice"
    # 4. antenna_unaware_long_wire
    if (rec["max_severity"] is not None and rec["max_severity"] >= 2.0
            and rec["wl_low_plus_upper_share"] >= 0.5):
        return "antenna_unaware_long_wire"
    return "unclassified_residual"


MECHANISM_CLASSES = ["missing_diode", "pin_access_paint", "layer_choice",
                     "antenna_unaware_long_wire", "unclassified_residual"]
DOMINANT_MIN = 60  # >50% of 119 ours violating nets


# ---------------------------------------------------------------------------
# statistics helpers
# ---------------------------------------------------------------------------

def pct(sorted_vals, q):
    """Nearest-rank percentile on an ascending-sorted list."""
    if not sorted_vals:
        return None
    k = max(1, math.ceil(q * len(sorted_vals)))
    return sorted_vals[k - 1]


def stats(vals):
    vals = sorted(v for v in vals if v is not None)
    if not vals:
        return {"n": 0}
    n = len(vals)
    mean = sum(vals) / n
    return {"n": n, "min": vals[0], "max": vals[-1], "mean": mean,
            "median": pct(vals, 0.5), "p90": pct(vals, 0.9)}


SEVERITY_EDGES = [1.5, 2.0, 3.0, 5.0, 10.0]
ACTUAL_EDGES = [400.0, 700.0, 1000.0, 1500.0, 2500.0]


def hist(vals, edges):
    labels = [f"<={edges[0]}"] + [f"{a}-{b}" for a, b in
                                 zip(edges, edges[1:])] + [f">{edges[-1]}"]
    counts = [0] * (len(edges) + 1)
    for v in vals:
        if v is None:
            continue
        for i, e in enumerate(edges):
            if v <= e:
                counts[i] += 1
                break
        else:
            counts[-1] += 1
    return dict(zip(labels, counts))


# ---------------------------------------------------------------------------
# T1-T7 table builders
# ---------------------------------------------------------------------------

def t1_layer_groups(recs):
    """Violated-cell + distinct-net counts per group x family, plus the
    raw stack-element histogram."""
    cells = Counter()
    nets = defaultdict(set)
    elem_cells = Counter()
    elem_nets = defaultdict(set)
    for r in recs:
        for c in r["cells"]:
            key = (c["group"], c["family"])
            cells[key] += 1
            nets[key].add(r["net"])
            elem_cells[c["layer"]] += 1
            elem_nets[c["layer"]].add(r["net"])
    return {
        "cells_by_group_family": {
            f"{g}|{f}": {"cells": cells[(g, f)], "nets": len(nets[(g, f)])}
            for g in ("pin_access", "low_route", "upper_route", "cut")
            for f in ("partial", "cumulative")
        },
        "cells_by_element": dict(sorted(elem_cells.items())),
        "nets_by_element": {k: len(v) for k, v in sorted(elem_nets.items())},
    }


def t2_severity(recs):
    sev = [r["max_severity"] for r in recs]
    act = [r["max_actual"] for r in recs]
    sev_sum = sum(s for s in sev if s is not None)
    act_sum = sum(act)
    sev_sorted = sorted(s for s in sev if s is not None)
    act_sorted = sorted(act)
    top_sev = sev_sorted[-10:][::-1] if sev_sorted else []
    top_act = act_sorted[-10:][::-1] if act_sorted else []
    sev_top10 = sum(top_sev) / sev_sum if sev_sum else None
    act_top10 = sum(top_act) / act_sum if act_sum else None
    return {
        "max_severity": stats(sev),
        "max_actual": stats(act),
        "severity_hist": hist(sev, SEVERITY_EDGES),
        "actual_hist": hist(act, ACTUAL_EDGES),
        "top10_severity_share": sev_top10,
        "top10_actual_share": act_top10,
        "top10_nets_by_severity": [
            {"net": r["net"], "max_severity": r["max_severity"]}
            for r in sorted((r for r in recs if r["max_severity"] is not None),
                            key=lambda r: -r["max_severity"])[:10]
        ],
        "null_severity_nets": sorted(r["net"] for r in recs
                                     if r["max_severity"] is None),
    }


def t3_partial_cumulative(recs):
    fam_cells = Counter()
    fam_pins = defaultdict(set)
    grp_fam = Counter()
    for r in recs:
        for c in r["cells"]:
            fam_cells[c["family"]] += 1
            fam_pins[c["family"]].add((r["net"], c["pin"]))
            grp_fam[(c["group"], c["family"])] += 1
    return {
        "cells_by_family": dict(sorted(fam_cells.items())),
        "pins_by_family": {k: len(v) for k, v in sorted(fam_pins.items())},
        "cells_by_group_family": {
            f"{g}|{f}": grp_fam[(g, f)]
            for g in ("pin_access", "low_route", "upper_route", "cut")
            for f in ("partial", "cumulative")
        },
    }


def t4_net_class(recs):
    tab = Counter()
    for r in recs:
        tab[r["net_class"]] += 1
    return {"class_counts": dict(sorted(tab.items()))}


def t5_wire_exposure(recs, defn, violating_names):
    """Violating-net wire exposure + non-violating routed-net baseline."""
    def wire_stats(rs):
        return {
            "wirelength_um": stats([r["wirelength_um"] for r in rs]),
            "wl_low_plus_upper_share":
                stats([r["wl_low_plus_upper_share"] for r in rs]),
            "wl_on_violated_layers_share":
                stats([r["wl_on_violated_layers_share"] for r in rs]),
            "fanout": stats([r["fanout"] for r in rs]),
            "vias": stats([r["via_total"] for r in rs]),
            "segments": stats([r["segments"] for r in rs]),
            "wirelen_per_violating_pin":
                stats([r["wirelen_per_violating_pin"] for r in rs]),
        }
    nonviol = [g for name, g in defn["nets"].items()
               if name not in violating_names and g["has_geom"]]

    def lu_share(g):
        tot = g["wirelength_um"]
        lu = sum(g["layer_wl_um"].get(l, 0.0) for l in LOW_PLUS_UPPER)
        return lu / tot if tot else 0.0

    return {
        "violating": wire_stats(recs),
        "non_violating_routed": {
            "n_nets": len(nonviol),
            "wirelength_um": stats([g["wirelength_um"] for g in nonviol]),
            "wl_low_plus_upper_share": stats([lu_share(g) for g in nonviol]),
            "fanout": stats([g["fanout"] for g in nonviol]),
            "vias": stats([sum(g["via_cut_counts"].values())
                           for g in nonviol]),
            "segments": stats([g["segments"] for g in nonviol]),
        },
        "per_net": [{
            "net": r["net"],
            "wirelength_um": r["wirelength_um"],
            "wl_low_plus_upper_share": r["wl_low_plus_upper_share"],
            "wl_on_violated_layers_share": r["wl_on_violated_layers_share"],
            "fanout": r["fanout"],
            "via_total": r["via_total"],
            "segments": r["segments"],
            "wirelen_per_violating_pin": r["wirelen_per_violating_pin"],
            "wirelength_by_layer_um": r["wirelength_by_layer_um"],
            "violated_pins": r["violated_pins"],
        } for r in sorted(recs, key=lambda r: r["net"])],
    }


def t6_guide(recs):
    """Share of violated cells off-guide (absent layer or above
    guide_max_metal), per net and aggregated; guide layer histogram."""
    tot = off = 0
    guide_hist = Counter()
    per_net = []
    for r in recs:
        cells = r["cells"]
        o = sum(1 for c in cells if c["off_guide"])
        tot += len(cells)
        off += o
        for l in r["guide_layers"]:
            guide_hist[l] += 1
        per_net.append({"net": r["net"], "guided": r["guided"],
                        "off_guide_cells": o, "n_cells": len(cells),
                        "share": o / len(cells)})
    return {
        "off_guide_cell_share": off / tot if tot else None,
        "off_guide_cells": off, "cells": tot,
        "guided_violating_nets": sum(1 for r in recs if r["guided"]),
        "guide_layer_hist_of_violators": dict(sorted(guide_hist.items())),
        "per_net": per_net,
    }


def t7_diodes(defn_ours, defn_oroute, defn_placed, ours_names):
    ours = diode_census(defn_ours)
    oroute = diode_census(defn_oroute)
    placed = diode_census(defn_placed)
    cover = len(set(ours_names) & set(oroute["nets"]))
    return {
        "ours": {"diode_cells": ours["count"],
                 "diode_instances": ours["instances"],
                 "diode_nets": ours["nets"]},
        "oroute": {"diode_cells": oroute["count"],
                   "diode_instances": oroute["instances"],
                   "diode_nets": oroute["nets"]},
        "placed": {"diode_cells": placed["count"],
                   "diode_instances": placed["instances"],
                   "diode_nets": placed["nets"]},
        "diode_coverage_share": cover / len(ours_names) if ours_names else None,
        "coverage_nets": cover,
        "coverage_denominator": len(ours_names),
    }


# ---------------------------------------------------------------------------
# integration checks
# ---------------------------------------------------------------------------

def check_anchors(vlog, expect_nets, expect_pins, role):
    parsed_nets = len(vlog["nets"])
    parsed_pins = len({(vn["net"], c["pin"]) for vn in vlog["nets"]
                       for c in vn["cells"]})
    if parsed_nets != vlog["anchor_net_violations"]:
        fail(f"{role}: parsed {parsed_nets} Net blocks != anchor "
             f"{vlog['anchor_net_violations']}")
    if parsed_pins != vlog["anchor_pin_violations"]:
        fail(f"{role}: parsed {parsed_pins} violating pins != anchor "
             f"{vlog['anchor_pin_violations']}")
    if parsed_nets != expect_nets or parsed_pins != expect_pins:
        fail(f"{role}: parsed {parsed_nets}/{parsed_pins} != golden "
             f"{expect_nets}/{expect_pins} (committed-reference drift)")
    return parsed_nets, parsed_pins


def check_drc_json(path, recs, role):
    """Cross-check our `drc::antenna` JSON vs the verbose parse:
    per-net violated (pin, layer, rule) sets must agree exactly."""
    d = json.load(open(path))
    ant = d.get("antenna")
    if ant is None:
        fail(f"{role}: {path} has no antenna object")
    if ant.get("antenna_error") or "violating_nets" not in ant:
        fail(f"{role}: {path} antenna refusal: {ant.get('antenna_error')}")
    jnets = {unescape(n["net"]): n for n in ant["nets"]}
    vnets = {r["net"]: r for r in recs}
    if set(jnets) != set(vnets):
        only_j = sorted(set(jnets) - set(vnets))[:5]
        only_v = sorted(set(vnets) - set(jnets))[:5]
        fail(f"{role}: drc-json/verbose net-set mismatch "
             f"only_json={only_j} only_verbose={only_v}")
    for name, r in vnets.items():
        vset = {(c["pin"], c["layer"], c["rule"]) for c in r["cells"]}
        jset = set()
        for p in jnets[name]["pins"]:
            pbase = re.sub(r"\s*\([^()]*\)\s*$", "", p["pin"]).strip()
            for l in p["layers"]:
                for rk in ("par", "psr", "car", "csr"):
                    chk = l.get(rk)
                    if isinstance(chk, dict) and chk.get("violated"):
                        jset.add((pbase, l["layer"], rk))
        if jset != vset:
            fail(f"{role}: net {name!r} violated-cell mismatch "
                 f"json-only={sorted(jset - vset)[:4]} "
                 f"verbose-only={sorted(vset - jset)[:4]}")
    return {"nets": len(vnets),
            "json_violating_nets": ant.get("violating_nets"),
            "json_violating_pins": ant.get("violating_pins")}


def check_wirelen(defn, ref_path, role):
    """DEF wirelen total vs reference json def_metrics where present."""
    if ref_path is None:
        return None
    ref = json.load(open(ref_path))
    dm = ref.get("def_metrics") or {}
    want = dm.get("total_wirelength_um")
    if want is None:
        return {"skipped": "no def_metrics.total_wirelength_um"}
    got = round(sum(g["wirelength_um"] for g in defn["nets"].values()), 6)
    if abs(got - want) > 0.01:
        fail(f"{role}: DEF wirelen {got} != reference {want}")
    return {"def_wirelength_um": got, "reference": want}


# ---------------------------------------------------------------------------
# markdown report
# ---------------------------------------------------------------------------

def md_table(headers, rows):
    out = ["| " + " | ".join(headers) + " |",
           "|" + "---|" * len(headers)]
    for r in rows:
        out.append("| " + " | ".join(str(c) for c in r) + " |")
    return "\n".join(out)


def fmt(x, nd=3):
    if x is None:
        return "-"
    if isinstance(x, float):
        return f"{x:.{nd}f}"
    return str(x)


def build_md(data):
    L = []
    A = data["inputs"]
    L.append(f"# antenna decomposition — {data['design']}")
    L.append("")
    L.append(f"- ours log: `{A['ours_log']}`; DEF: `{A['ours_def']}`")
    L.append(f"- oroute log: `{A['oroute_log']}`; DEF: `{A['oroute_def']}`")
    L.append(f"- verdict: **{data['verdict']['verdict']}** "
             f"(class counts: {data['verdict']['class_counts']})")
    L.append("")
    for role in ("ours", "oroute"):
        s = data[role]
        L.append(f"## {role} — {s['counts']['net_violations']} net / "
                 f"{s['counts']['pin_violations']} pin violations, "
                 f"{s['counts']['violated_cells']} violated cells")
        L.append("")
        L.append("### T1 layer groups (cells | nets)")
        L.append("")
        rows = []
        for k, v in s["T1"]["cells_by_group_family"].items():
            g, f = k.split("|")
            rows.append([g, f, v["cells"], v["nets"]])
        L.append(md_table(["group", "family", "cells", "nets"], rows))
        L.append("")
        L.append("stack elements: " +
                 ", ".join(f"{k}={v}" for k, v in
                           s["T1"]["cells_by_element"].items()))
        L.append("")
        L.append("### T2 severity")
        L.append("")
        L.append(f"- max_severity: n={s['T2']['max_severity']['n']} "
                 f"median={fmt(s['T2']['max_severity'].get('median'))} "
                 f"p90={fmt(s['T2']['max_severity'].get('p90'))} "
                 f"max={fmt(s['T2']['max_severity'].get('max'))}")
        L.append(f"- max_actual: median={fmt(s['T2']['max_actual'].get('median'))} "
                 f"p90={fmt(s['T2']['max_actual'].get('p90'))} "
                 f"max={fmt(s['T2']['max_actual'].get('max'))}")
        L.append(f"- top-10 share of total max_severity: "
                 f"{fmt(s['T2']['top10_severity_share'])}; of max_actual: "
                 f"{fmt(s['T2']['top10_actual_share'])}")
        L.append(f"- severity hist: {s['T2']['severity_hist']}")
        L.append(f"- actual hist: {s['T2']['actual_hist']}")
        L.append("")
        L.append("### T3 partial vs cumulative")
        L.append("")
        L.append(md_table(["family", "cells", "pins"],
                          [[k, s["T3"]["cells_by_family"].get(k, 0),
                            s["T3"]["pins_by_family"].get(k, 0)]
                           for k in ("partial", "cumulative")]))
        L.append("")
        L.append("### T4 net class")
        L.append("")
        L.append(md_table(["class", "nets"],
                          [[k, v] for k, v in
                           s["T4"]["class_counts"].items()]))
        L.append("")
        L.append("### T5 wire exposure")
        L.append("")
        L.append("violating vs non-violating-routed (median/p90):")
        L.append("")
        rows = []
        for key in ("wirelength_um", "wl_low_plus_upper_share",
                    "fanout", "vias", "segments",
                    "wirelen_per_violating_pin"):
            v = s["T5"]["violating"].get(key, {})
            nv = s["T5"]["non_violating_routed"].get(key, {})
            rows.append([key, fmt(v.get("median")), fmt(v.get("p90")),
                         fmt(nv.get("median")), fmt(nv.get("p90"))])
        L.append(md_table(["metric", "viol med", "viol p90",
                           "nonviol med", "nonviol p90"], rows))
        L.append("")
        if role == "ours":
            L.append("### T6 guide correlation")
            L.append("")
            L.append(f"- off-guide violated-cell share: "
                     f"{fmt(s['T6']['off_guide_cell_share'])} "
                     f"({s['T6']['off_guide_cells']}/{s['T6']['cells']})")
            L.append(f"- guided violating nets: "
                     f"{s['T6']['guided_violating_nets']}/{len(s['nets'])}")
            L.append(f"- guide layer hist: {s['T6']['guide_layer_hist_of_violators']}")
            L.append("")
        L.append("### T8 mechanism classes")
        L.append("")
        L.append(md_table(["class", "nets"],
                          [[k, v] for k, v in
                           sorted(s["T8"]["class_counts"].items())]))
        L.append("")
    L.append("## T7 diode census")
    L.append("")
    t7 = data["T7"]
    L.append(f"- ours DEF: {t7['ours']['diode_cells']} diode cells "
             f"({len(t7['ours']['diode_nets'])} nets)")
    L.append(f"- oroute DEF: {t7['oroute']['diode_cells']} diode cells "
             f"({len(t7['oroute']['diode_nets'])} nets)")
    L.append(f"- placed DEF: {t7['placed']['diode_cells']} diode cells "
             f"({len(t7['placed']['diode_nets'])} nets)")
    L.append(f"- diode_coverage_share (ours violators in oroute "
             f"diode_nets): {fmt(t7['diode_coverage_share'])} "
             f"({t7['coverage_nets']}/{t7['coverage_denominator']})")
    L.append("")
    L.append("## hypotheses (decision.md section 2)")
    L.append("")
    for k, v in data["verdict"]["hypotheses"].items():
        L.append(f"- **{k}**: {v}")
    L.append("")
    return "\n".join(L) + "\n"


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--ours-log", required=True)
    ap.add_argument("--oroute-log", required=True)
    ap.add_argument("--ours-def", required=True)
    ap.add_argument("--oroute-def", required=True)
    ap.add_argument("--placed-def", required=True)
    ap.add_argument("--guide", required=True)
    ap.add_argument("--tlef", required=True)
    ap.add_argument("--lef", required=True)
    ap.add_argument("--ours-drc-json")
    ap.add_argument("--oroute-drc-json")
    ap.add_argument("--ours-ref-json",
                    help="reference JSON with def_metrics for the "
                         "wirelen cross-check (optional)")
    ap.add_argument("--oroute-ref-json")
    ap.add_argument("--design", default="picorv32")
    ap.add_argument("--out", help="deterministic JSON sidecar path")
    ap.add_argument("--md", help="markdown report path")
    args = ap.parse_args()

    global GATE_AREAS
    GATE_AREAS = parse_lef_gate_areas(args.lef)
    tlef = parse_tlef(args.tlef)

    vlog_o = parse_verbose(args.ours_log)
    vlog_r = parse_verbose(args.oroute_log)
    def_o = parse_def(args.ours_def, tlef["via_cut"])
    def_r = parse_def(args.oroute_def, tlef["via_cut"])
    def_p = parse_def(args.placed_def, tlef["via_cut"])
    guide = parse_guide(args.guide)

    # integrity anchors: log-declared counts, then committed goldens
    check_anchors(vlog_o, 119, 236, "ours")
    check_anchors(vlog_r, 19, 19, "oroute")

    recs_o = enrich_violations(vlog_o, def_o, guide)
    recs_r = enrich_violations(vlog_r, def_r, guide)

    # every violating net must be routed (zero unrouted overlap)
    for r in recs_o + recs_r:
        if not r["routed"]:
            fail(f"violating net {r['net']!r} has no DEF geometry")

    # wirelen cross-check vs committed reference where provided
    wl_o = check_wirelen(def_o, args.ours_ref_json, "ours")
    wl_r = check_wirelen(def_r, args.oroute_ref_json, "oroute")

    drc_x = {}
    if args.ours_drc_json:
        drc_x["ours"] = check_drc_json(args.ours_drc_json, recs_o, "ours")
    if args.oroute_drc_json:
        drc_x["oroute"] = check_drc_json(args.oroute_drc_json, recs_r,
                                         "oroute")

    t7 = t7_diodes(def_o, def_r, def_p, [r["net"] for r in recs_o])

    ctx = {
        "ours_diode_count": t7["ours"]["diode_cells"],
        "oroute_diode_count": t7["oroute"]["diode_cells"],
        "oroute_diode_nets": set(t7["oroute"]["diode_nets"]),
    }
    for r in recs_o:
        r["mechanism"] = classify_net(r, ctx)
    # oroute nets: same ordered rules; missing_diode can only fire if an
    # oroute violator sits in its own diode_nets set (diode present yet
    # still violating — reported verbatim, gate consumes ours only)
    for r in recs_r:
        r["mechanism"] = classify_net(r, ctx)

    def side(recs, defn, include_t6):
        counts = {
            "net_violations": len(recs),
            "pin_violations": len({(r["net"], c["pin"]) for r in recs
                                   for c in r["cells"]}),
            "violated_cells": sum(r["n_cells"] for r in recs),
        }
        out = {
            "counts": counts,
            "nets": {r["net"]: r for r in sorted(recs, key=lambda r: r["net"])},
            "T1": t1_layer_groups(recs),
            "T2": t2_severity(recs),
            "T3": t3_partial_cumulative(recs),
            "T4": t4_net_class(recs),
            "T5": t5_wire_exposure(
                recs, defn, {r["net"] for r in recs}),
            "T8": {
                "class_counts": dict(Counter(r["mechanism"] for r in recs)),
                "per_net": {r["net"]: r["mechanism"] for r in recs},
            },
        }
        if include_t6:
            out["T6"] = t6_guide(recs)
        return out

    ours_names = [r["net"] for r in recs_o]
    data = {
        "tool": "tests/designs/antenna_decompose.py",
        "design": args.design,
        "inputs": {
            "ours_log": args.ours_log, "oroute_log": args.oroute_log,
            "ours_def": args.ours_def, "oroute_def": args.oroute_def,
            "placed_def": args.placed_def, "guide": args.guide,
            "tlef": args.tlef, "lef": args.lef,
            "ours_drc_json": args.ours_drc_json,
            "oroute_drc_json": args.oroute_drc_json,
            "ours_ref_json": args.ours_ref_json,
            "oroute_ref_json": args.oroute_ref_json,
        },
        "integrity": {
            "anchors": {
                "ours": {"nets": 119, "pins": 236},
                "oroute": {"nets": 19, "pins": 19},
            },
            "wirelen_crosscheck": {"ours": wl_o, "oroute": wl_r},
            "drc_json_crosscheck": drc_x,
        },
        "T7": t7,
        "ours": side(recs_o, def_o, True),
        "oroute": side(recs_r, def_r, False),
    }

    class_counts = Counter(r["mechanism"] for r in recs_o)
    dominant = [c for c in MECHANISM_CLASSES
                if class_counts.get(c, 0) >= DOMINANT_MIN]
    verdict = (f"mechanism-named:{dominant[0]}" if len(dominant) == 1
               else "diffuse")

    # hypothesis lines (decision.md section 2)
    def wire_cmp():
        vo = stats([r["wirelen_per_violating_pin"] for r in recs_o])
        vr = stats([r["wirelen_per_violating_pin"] for r in recs_r])
        return (f"ours violators wirelen/violating-pin "
                f"median={fmt(vo.get('median'))} p90={fmt(vo.get('p90'))} "
                f"um vs oroute median={fmt(vr.get('median'))} "
                f"p90={fmt(vr.get('p90'))} um")

    hyps = {}
    sev_low = sum(1 for r in recs_o
                  if r["max_severity"] is not None
                  and r["max_severity"] < 1.5)
    hyps["antenna_unaware_routing"] = (
        f"{wire_cmp()}; ours max_severity<1.5 on {sev_low}/"
        f"{len(recs_o)} nets; dominant classes "
        f"{class_counts.most_common(3)}")
    hyps["missing_antenna_diodes"] = (
        f"ours={t7['ours']['diode_cells']} oroute={t7['oroute']['diode_cells']} "
        f"placed={t7['placed']['diode_cells']} diodes; "
        f"coverage={t7['coverage_nets']}/{t7['coverage_denominator']}")
    t3o = data["ours"]["T3"]
    pa = t3o["cells_by_group_family"]
    hyps["pin_access_paint"] = (
        f"pin_access cells={pa.get('pin_access|partial', 0)}+"
        f"{pa.get('pin_access|cumulative', 0)}; "
        f"cumulative cells={t3o['cells_by_family'].get('cumulative', 0)} "
        f"of {sum(t3o['cells_by_family'].values())}")
    t6o = data["ours"]["T6"]
    oc = sum(1 for r in recs_r for c in r["cells"] if c["off_guide"])
    on = sum(r["n_cells"] for r in recs_r)
    hyps["layer_choice"] = (
        f"ours off-guide cell share={fmt(t6o['off_guide_cell_share'])}; "
        f"oroute off-guide cell share="
        f"{fmt(oc / on if on else None)}; "
        f"layer_choice class count={class_counts.get('layer_choice', 0)}")

    data["verdict"] = {
        "verdict": verdict,
        "class_counts": dict(sorted(class_counts.items())),
        "dominant_threshold_nets": DOMINANT_MIN,
        "hypotheses": hyps,
    }

    md = build_md(data)
    if args.md:
        with open(args.md, "w") as f:
            f.write(md)
    if args.out:
        with open(args.out, "w") as f:
            json.dump(data, f, indent=1, sort_keys=True)
            f.write("\n")
    # stdout summary
    print(f"verdict: {verdict} class_counts={data['verdict']['class_counts']}")
    for role in ("ours", "oroute"):
        c = data[role]["counts"]
        print(f"{role}: {c['net_violations']} nets {c['pin_violations']} pins "
              f"{c['violated_cells']} cells")


if __name__ == "__main__":
    main()
