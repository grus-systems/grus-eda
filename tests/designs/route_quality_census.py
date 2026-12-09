#!/usr/bin/env python3
"""route_quality_census.py — mechanism census for the DRT router-quality
scoping stage (kurena/tasks/drt-router-quality-scoping/design/).

Compares two routed DEFs of the same design (ours vs OpenROAD oroute) and
decomposes the wirelength gap into named mechanism classes:

  C1 layer-mix table       — per-layer wirelength (um) and per-cut via counts
  C2 integrity anchors     — hard checks vs committed *.reference.json
  C3 common-set join       — nets routed by both routers
  C4 met2+ wirelength      — upper-metal share per router (common set)
  C5 off-guide wirelength  — wirelength outside the guide layer set
  C6 status table          — ours-routed/oroute-routed cross-tab +
                             unrouted context
  detour table             — per common net: HPWL lower bound and
                             detour ratio (wirelength / HPWL) per router
  trajectory join          — optional: --trajectory-jsons label=path of
                             --single-def JSONs joined on has_geom
  commit census            — optional: --cq-log IS|/CQ| dump joined on net

HPWL pin coordinates come from placed.def component tuples + LEF macro pin
PORT rects (oriented via the design_db.rs::orient_rect transform) and DEF
PINS FIXED/PLACED points for io pins. Unresolved pins are counted, never
zeroed silently.

Outputs are deterministic: JSON sort_keys, MD tables in stable order.
"""

import argparse
import json
import os
import re
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import antenna_decompose as ad
from antenna_decompose import (
    fail, parse_def, parse_tlef, parse_guide, parse_vias_section,
    unescape, tokenize_geometry, parse_point,
    ROUTING_LAYERS, ROUTING_INDEX, METAL_INDEX, LOW_PLUS_UPPER,
)


def die(msg):
    fail(f"route_quality_census: {msg}")


RE_COMPONENTS = re.compile(r"^COMPONENTS \d+ ;\n(.*?)^END COMPONENTS",
                          re.M | re.S)
RE_COMPONENT_ENTRY = re.compile(r"^\s*-\s+(\S+)\s+(\S+)(.*?);",
                                re.M | re.S)
RE_PLACED_PT = re.compile(
    r"\+\s+(?:PLACED|FIXED)\s*\(\s*(-?\d+)\s+(-?\d+)\s*\)\s*(\S+)")
RE_PINS = re.compile(r"^PINS \d+ ;\n(.*?)^END PINS", re.M | re.S)
RE_PIN_ENTRY = re.compile(r"^\s*-\s+(\S+)(.*?);", re.M | re.S)
RE_PIN_NET = re.compile(r"\+\s+NET\s+(\S+)")
RE_PIN_LAYER = re.compile(r"\+\s+LAYER\s+(\S+)((?:\s*\([^)]*\))*)")
RE_PIN_PT = re.compile(
    r"\+\s+(?:FIXED|PLACED)\s*\(\s*(-?\d+)\s+(-?\d+)\s*\)")
RE_SPECIALNETS = re.compile(r"^SPECIALNETS \d+ ;", re.M)
RE_PATH_START = ad.RE_PATH_START
WL_TOL_UM = 0.01


# ---------------------------------------------------------------------------
# DEF extension parsers
# ---------------------------------------------------------------------------

def parse_placed_components(path):
    """placed DEF COMPONENTS -> {inst: (master, x_dbu, y_dbu, orient)}."""
    text = open(path).read()
    m = RE_COMPONENTS.search(text)
    if m is None:
        die(f"{path}: no COMPONENTS section")
    comps = {}
    for em in RE_COMPONENT_ENTRY.finditer(m.group(1)):
        inst, macro, rest = em.group(1), em.group(2), em.group(3)
        pm = RE_PLACED_PT.search(rest)
        if pm is None:
            die(f"{path}: component {inst} without PLACED/FIXED point")
        comps[unescape(inst)] = (unescape(macro),
                                 int(pm.group(1)), int(pm.group(2)),
                                 pm.group(3))
    return comps


def parse_def_pins(path):
    """DEF PINS -> {pin: {"net","point","port_rects"}}; coords DBU.
    port_rects are relative to the pin point (DEF pin-geometry convention)."""
    text = open(path).read()
    m = RE_PINS.search(text)
    if m is None:
        die(f"{path}: no PINS section")
    pins = {}
    for em in RE_PIN_ENTRY.finditer(m.group(1)):
        name, rest = unescape(em.group(1)), em.group(2)
        nm = RE_PIN_NET.search(rest)
        pm = RE_PIN_PT.search(rest)
        port_rects = []
        for lm in RE_PIN_LAYER.finditer(rest):
            layer = lm.group(1)
            coords = [int(v) for v in re.findall(r"-?\d+", lm.group(2))]
            for i in range(0, len(coords) - 3, 4):
                port_rects.append((layer, tuple(coords[i:i + 4])))
        pins[name] = {"net": unescape(nm.group(1)) if nm else None,
                      "point": (int(pm.group(1)), int(pm.group(2)))
                      if pm else None,
                      "port_rects": port_rects}
    return pins


RE_VIAS = re.compile(r"^VIAS \d+ ;\n(.*?)^END VIAS", re.M | re.S)
RE_VIARULE = re.compile(r"\+\s+VIARULE\s+(\S+)")


def parse_def_viarules(path):
    """DEF VIAS -> {via_name: viarule} via `+ VIARULE <name>` — the
    generated via names (`via2_3_...`) resolve their metal geometry
    through the VIARULE to the TLEF VIA block."""
    text = open(path).read()
    m = RE_VIAS.search(text)
    out = {}
    if m is None:
        return out
    for e in re.split(r"^\s+- ", m.group(1), flags=re.M)[1:]:
        name = e.split()[0]
        rm = RE_VIARULE.search(e)
        if rm is not None:
            out[unescape(name)] = unescape(rm.group(1))
    return out


def parse_specialnet_geometry(path, via_cut_tlef):
    """SPECIALNETS routed geometry -> {"segs": [(layer,p,q)],
    "vias": [(cut,x,y,name)], "rects": [(layer,x1,y1,x2,y2)]} DBU.
    Used by floor_spotcheck for the immovable (PDN) census."""
    text = open(path).read()
    def_vias = parse_vias_section(text)

    def via_cut(name):
        if name in def_vias:
            return def_vias[name]
        if name in via_cut_tlef:
            return via_cut_tlef[name]
        die(f"{path}: via name {name!r} resolves to no cut layer")

    m = RE_SPECIALNETS.search(text)
    if m is None:
        die(f"{path}: no SPECIALNETS section")
    lines = text[m.end():].split("\n")
    segs, vias, rects = [], [], []
    i = 0
    while i < len(lines):
        ln = lines[i]
        if ln.startswith("END SPECIALNETS"):
            break
        sm = RE_PATH_START.match(ln)
        if sm is None:
            i += 1
            continue
        layer, rest = sm.group(1), sm.group(2)
        rest = rest.split(";")[0]
        rest = re.sub(r"^\s*\d+(?=\s)", "", rest)
        # `+ SHAPE <FOLLOWPIN|STRIPE|...>` is a routing directive, not
        # geometry — the points that follow it are absolute like any
        # other.
        rest = re.sub(r"\+\s*SHAPE\s+\w+", "", rest)
        seg_prev = None
        last_point = None
        for tok in tokenize_geometry(rest):
            if tok[0] == "pt":
                pt = parse_point(tok[1], last_point, f"{path} specialnet")
                if seg_prev is not None:
                    segs.append((layer, seg_prev, pt))
                seg_prev = pt
                last_point = pt
            elif tok[0] == "rect":
                anchor = seg_prev if seg_prev is not None else last_point
                if anchor is None:
                    die(f"{path}: specialnet RECT with no anchor")
                dx1, dy1, dx2, dy2 = tok[1]
                rects.append((layer, anchor[0] + min(dx1, dx2),
                              anchor[1] + min(dy1, dy2),
                              anchor[0] + max(dx1, dx2),
                              anchor[1] + max(dy1, dy2)))
            elif tok[0] == "via":
                at = seg_prev if seg_prev is not None else last_point
                if at is None:
                    die(f"{path}: specialnet via with no anchor")
                vias.append((via_cut(tok[1]), at[0], at[1], tok[1]))
        i += 1
    return {"segs": segs, "vias": vias, "rects": rects}


def parse_guide_boxes(path):
    """Congestion guide -> {net: [(xl,yl,xh,yh,layer)]} DBU — the full
    per-net box list `parse_guide`'s layer-set summary drops. The
    floor spot-check's pocket-proxy window W selects boxes on the
    recorded wall layers."""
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
                try:
                    xl, yl, xh, yh = (int(f[0]), int(f[1]),
                                      int(f[2]), int(f[3]))
                except ValueError:
                    continue
                cur.append((xl, yl, xh, yh, f[4]))
            continue
        if not in_block:
            cur = []
            out[unescape(s)] = cur
    return out


# ---------------------------------------------------------------------------
# TLEF extension parsers
# ---------------------------------------------------------------------------

def parse_tlef_widths(path):
    """TLEF -> {routing layer: width_dbu} (DATABASE MICRONS 1000)."""
    widths = {}
    cur = None
    is_routing = False
    for raw in open(path):
        s = raw.strip()
        if raw.startswith("LAYER "):
            cur = s.split()[1].rstrip(";")
            is_routing = False
            continue
        if cur is None:
            continue
        if s.startswith("TYPE "):
            is_routing = s.split()[1].rstrip(";") == "ROUTING"
        elif s.startswith("WIDTH ") and is_routing:
            widths[cur] = int(round(float(s.split()[1].rstrip(";")) * 1000))
        elif s.startswith("END "):
            cur = None
    return widths


def parse_tlef_pitches(path):
    """TLEF -> {routing layer: pitch_dbu} — the first `PITCH` value
    (x-pitch, microns * 1000). li1's two-axis `PITCH 0.46 0.34`
    contributes its x-pitch; the spot check freezes one scalar
    `track_pitch` from this table (recorded in its JSON)."""
    pitches = {}
    cur = None
    is_routing = False
    for raw in open(path):
        s = raw.strip()
        if raw.startswith("LAYER "):
            cur = s.split()[1].rstrip(";")
            is_routing = False
            continue
        if cur is None:
            continue
        if s.startswith("TYPE "):
            is_routing = s.split()[1].rstrip(";") == "ROUTING"
        elif s.startswith("PITCH ") and is_routing:
            pitches[cur] = int(round(float(s.split()[1].rstrip(";")) * 1000))
        elif s.startswith("END "):
            cur = None
    return pitches


def parse_tlef_via_rects(path):
    """TLEF -> {via_name: {routing_layer: [(xl,yl,xh,yh)]}} via-local DBU."""
    vias = {}
    cur = None
    cur_layer = None
    for raw in open(path):
        s = raw.strip()
        if raw.startswith("VIA "):
            cur = s.split()[1].split(";")[0]
            vias.setdefault(cur, {})
            cur_layer = None
            continue
        if cur is None:
            continue
        if s.startswith("END "):
            cur = None
            cur_layer = None
            continue
        if s.startswith("LAYER "):
            cur_layer = s.split()[1].rstrip(";")
            continue
        if s.startswith("RECT ") and cur_layer in ROUTING_LAYERS:
            vals = [float(v) for v in re.findall(r"-?\d+\.?\d*", s)][:4]
            if len(vals) == 4:
                vias[cur].setdefault(cur_layer, []).append(
                    tuple(int(round(v * 1000)) for v in vals))
    return vias


# ---------------------------------------------------------------------------
# LEF macro parser
# ---------------------------------------------------------------------------

def parse_lef_macros(path):
    """LEF MACRO blocks -> {master: {w_dbu,h_dbu,pins,obs}}.
    pins: {name: [(layer,(xl,yl,xh,yh))]} DBU macro coords.
    obs: [(layer,(xl,yl,xh,yh))] routing-layer OBS only."""
    macros = {}
    master = None
    w_um = h_um = None
    mode = None          # None | "pin" | "obs"
    cur_pin = None       # [name, [(layer, rect)]]
    cur_layer = None

    def flush_pin():
        nonlocal cur_pin
        if cur_pin is not None and master is not None:
            macros[master]["pins"][cur_pin[0]] = cur_pin[1]
        cur_pin = None

    for raw in open(path):
        s = raw.strip()
        if not s or s.startswith("#"):
            continue
        if s.startswith("MACRO "):
            if master is not None:
                die(f"{path}: unterminated MACRO {master}")
            flush_pin()
            master = s.split()[1]
            macros[master] = {"w_dbu": 0, "h_dbu": 0, "pins": {}, "obs": []}
            w_um = h_um = None
            mode = None
            cur_layer = None
            continue
        if master is None:
            continue
        if s.startswith("SIZE "):
            vals = re.findall(r"\d+\.?\d*", s)
            if len(vals) >= 2:
                w_um, h_um = float(vals[0]), float(vals[1])
            continue
        if s.startswith("PIN "):
            flush_pin()
            cur_pin = [s.split()[1].rstrip(";"), []]
            mode = "pin"
            cur_layer = None
            continue
        if s == "OBS":
            flush_pin()
            mode = "obs"
            cur_layer = None
            continue
        if s == "END":
            if mode == "obs":
                mode = None
            # bare END also closes PORT inside a pin; pin stays open
            continue
        if s.startswith("END "):
            name = s.split()[1].rstrip(";")
            if name == master:
                if w_um is not None:
                    macros[master]["w_dbu"] = int(round(w_um * 1000))
                    macros[master]["h_dbu"] = int(round(h_um * 1000))
                flush_pin()
                master = None
                mode = None
            elif mode == "pin" and cur_pin is not None \
                    and name == cur_pin[0]:
                flush_pin()
                mode = None
            elif name == "OBS":
                mode = None
            continue
        if s.startswith("LAYER ") and mode in ("pin", "obs"):
            cur_layer = s.split()[1].rstrip(";")
            continue
        if s.startswith("RECT ") and cur_layer is not None:
            vals = [float(v) for v in
                    re.findall(r"-?\d+\.?\d*", s)][:4]
            if len(vals) == 4:
                rect = tuple(int(round(v * 1000)) for v in vals)
                if mode == "obs":
                    if cur_layer in ROUTING_LAYERS:
                        macros[master]["obs"].append((cur_layer, rect))
                elif mode == "pin" and cur_pin is not None:
                    cur_pin[1].append((cur_layer, rect))
    return macros


# ---------------------------------------------------------------------------
# Orientation — mirror crates/grus-eda-core/src/design_db.rs::orient_rect
# ---------------------------------------------------------------------------

def orient_rect(r, w, h, orient):
    xl, yl, xh, yh = r
    if orient == "N":
        return r
    if orient == "S":
        return (w - xh, h - yh, w - xl, h - yl)
    if orient == "W":
        return (h - yh, xl, h - yl, xh)
    if orient == "E":
        return (yl, w - xh, yh, w - xl)
    if orient == "FN":
        return (w - xh, yl, w - xl, yh)
    if orient == "FS":
        return (xl, h - yh, xh, h - yl)
    if orient == "FW":
        return (yl, xl, yh, xh)
    if orient == "FE":
        return (h - yh, w - xh, h - yl, w - xl)
    die(f"unknown DEF orient {orient!r}")


def pin_point_ctx(placed_path, lef_path):
    """One-time context for HPWL pin resolution."""
    return {"comps": parse_placed_components(placed_path),
            "pins_def": parse_def_pins(placed_path),
            "macros": parse_lef_macros(lef_path)}


def truncated_axis(base, off, frac, mirrored):
    """Mirror design_db.rs::truncated_axis."""
    if not frac:
        return base - off if mirrored else base + off
    fl = base - off - 1 if mirrored else base + off
    return fl + 1 if fl < 0 else fl


def cell_pin_point(ctx, inst, mterm):
    """-> ((x_um, y_um) | None, unresolved_reason|None).

    Mirrors DesignDb::pin_pos_dbu: the pin offset is the LEF PORT mean
    rect center (all layers, readers/lef.rs mean_center) transformed by
    the placement orient. legs.md's "union of lowest-layer rects" center
    can land in empty space on non-convex pins (e.g. a21oi Y); the
    router's own convention is the honest pin-point model here."""
    comps = ctx["comps"]
    if inst not in comps:
        return None, "inst_missing"
    master, x, y, orient = comps[inst]
    mac = ctx["macros"].get(master)
    if mac is None:
        return None, "macro_missing"
    plist = mac["pins"].get(unescape(mterm))
    if not plist:
        return None, "pin_missing"
    sx = sy = 0
    n = 0
    for _layer, (x1, y1, x2, y2) in plist:
        sx += x1 + x2
        sy += y1 + y2
        n += 1
    den = 2 * n
    ox, fx = sx // den, (sx % den) != 0
    oy, fy = sy // den, (sy % den) != 0
    w, h = mac["w_dbu"], mac["h_dbu"]
    cx, cy = x, y
    if orient == "N":
        ax = truncated_axis(cx, ox, fx, False)
        ay = truncated_axis(cy, oy, fy, False)
    elif orient == "S":
        ax = truncated_axis(cx + w, ox, fx, True)
        ay = truncated_axis(cy + h, oy, fy, True)
    elif orient == "W":
        ax = truncated_axis(cx + h, oy, fy, True)
        ay = truncated_axis(cy, ox, fx, False)
    elif orient == "E":
        ax = truncated_axis(cx, oy, fy, False)
        ay = truncated_axis(cy + w, ox, fx, True)
    elif orient == "FN":
        ax = truncated_axis(cx + w, ox, fx, True)
        ay = truncated_axis(cy, oy, fy, False)
    elif orient == "FS":
        ax = truncated_axis(cx, ox, fx, False)
        ay = truncated_axis(cy + h, oy, fy, True)
    elif orient == "FW":
        ax = truncated_axis(cx, oy, fy, False)
        ay = truncated_axis(cy, ox, fx, False)
    elif orient == "FE":
        ax = truncated_axis(cx + h, oy, fy, True)
        ay = truncated_axis(cy + w, ox, fx, True)
    else:
        die(f"unknown DEF orient {orient!r}")
    return (ax / 1000.0, ay / 1000.0), None


def hpwl_for_net(ctx, net_entry):
    """-> (hpwl_um|None, n_pins, n_pts, unresolved Counter)."""
    pts = []
    unres = Counter()
    for inst, mterm in net_entry["component_pins"]:
        p, why = cell_pin_point(ctx, inst, mterm)
        if p is None:
            unres[why] += 1
        else:
            pts.append(p)
    for iopin in net_entry.get("io_pins", []):
        rec = ctx["pins_def"].get(unescape(iopin))
        if rec is None or rec["point"] is None:
            unres["io_pin_missing"] += 1
            continue
        pts.append((rec["point"][0] / 1000.0, rec["point"][1] / 1000.0))
    n_pins = (len(net_entry["component_pins"])
              + len(net_entry.get("io_pins", [])))
    if len(pts) < 2:
        return None, n_pins, len(pts), unres
    xs = [p[0] for p in pts]
    ys = [p[1] for p in pts]
    return (max(xs) - min(xs)) + (max(ys) - min(ys)), n_pins, len(pts), unres


# ---------------------------------------------------------------------------
# shared per-net metrics
# ---------------------------------------------------------------------------

def net_wl_um(defd, name):
    return defd["nets"][name]["wirelength_um"]


def net_met2plus_wl_um(defd, name):
    g = defd["nets"][name]
    return sum(v for l, v in g["layer_wl_um"].items() if l in LOW_PLUS_UPPER)


def net_offguide_by_layer(defd, name, gentry):
    g = defd["nets"][name]
    gmax = gentry["max_metal"]
    glayers = gentry["layers"]
    out = defaultdict(float)
    for l, v in g["layer_wl_um"].items():
        if l not in glayers or METAL_INDEX.get(l, 99) > gmax:
            out[l] += v
    return out


def aggregate_layers(defd):
    wl = defaultdict(float)
    vias = Counter()
    for g in defd["nets"].values():
        for l, v in g["layer_wl_um"].items():
            wl[l] += v
        for cut, cnt in g["via_cut_counts"].items():
            vias[cut] += cnt
    return ({l: round(v, 3) for l, v in sorted(wl.items())},
            dict(sorted(vias.items())))


def ref_via_cuts(ref):
    """reference via counts -> {cut: count} via via_names_meaning."""
    meaning = ref.get("via_names_meaning") or {}
    out = Counter()
    for name, cnt in (ref.get("vias_per_cut_layer") or {}).items():
        cut = meaning.get(name, name)
        out[cut] += cnt
    return dict(sorted(out.items()))


# ---------------------------------------------------------------------------
# modes
# ---------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--ours-def")
    ap.add_argument("--oroute-def")
    ap.add_argument("--placed-def")
    ap.add_argument("--tlef")
    ap.add_argument("--lef")
    ap.add_argument("--guide")
    ap.add_argument("--ours-ref")
    ap.add_argument("--oroute-ref")
    ap.add_argument("--drc-ref")
    ap.add_argument("--ours-log")
    ap.add_argument("--cq-log")
    ap.add_argument("--trajectory-jsons")
    ap.add_argument("--single-def")
    ap.add_argument("--expect-common", type=int, default=None)
    ap.add_argument("--out", required=True)
    ap.add_argument("--md")
    args = ap.parse_args()

    if args.single_def:
        if not all([args.tlef]):
            die("--single-def requires --tlef")
        tlef = parse_tlef(args.tlef)
        run_single(args, tlef["via_cut"])
        return
    for req in ("ours_def", "oroute_def", "placed_def", "tlef", "lef",
                "guide"):
        if getattr(args, req) is None:
            die(f"main mode requires --{req.replace('_', '-')}")
    tlef = parse_tlef(args.tlef)
    run_main(args, tlef["via_cut"])


def run_single(args, via_cut_tlef):
    defd = parse_def(args.single_def, via_cut_tlef, keep_geom=True)
    doc = {"def": args.single_def, "nets": {}}
    for name in sorted(defd["nets"]):
        g = defd["nets"][name]
        doc["nets"][name] = {
            "has_geom": g["has_geom"],
            "wirelength_um": round(g["wirelength_um"], 3),
            "met2plus_wl_um": round(net_met2plus_wl_um(defd, name), 3),
        }
    doc["n_nets"] = len(doc["nets"])
    doc["n_routed"] = sum(1 for v in doc["nets"].values() if v["has_geom"])
    with open(args.out, "w") as f:
        json.dump(doc, f, indent=1, sort_keys=True)
        f.write("\n")
    if args.md:
        with open(args.md, "w") as f:
            f.write(f"# single-def census: {args.single_def}\n\n"
                    f"nets={doc['n_nets']} routed={doc['n_routed']}\n")
    print(f"wrote {args.out}")


def run_main(args, via_cut_tlef):
    ours = parse_def(args.ours_def, via_cut_tlef, keep_geom=True)
    oroute = parse_def(args.oroute_def, via_cut_tlef, keep_geom=True)
    placed = parse_def(args.placed_def, via_cut_tlef)
    guide = parse_guide(args.guide)

    doc = {"inputs": {k: getattr(args, k) for k in
                      ("ours_def", "oroute_def", "placed_def", "tlef",
                       "lef", "guide", "ours_ref", "oroute_ref",
                       "drc_ref", "ours_log", "cq_log")
                      if getattr(args, k)}}

    ours_wl, ours_vias = aggregate_layers(ours)
    oroute_wl, oroute_vias = aggregate_layers(oroute)
    doc["c1_layer_mix"] = {
        "ours_wirelength_um_by_layer": ours_wl,
        "oroute_wirelength_um_by_layer": oroute_wl,
        "ours_wirelength_um_total": round(sum(ours_wl.values()), 3),
        "oroute_wirelength_um_total": round(sum(oroute_wl.values()), 3),
        "ours_vias_by_cut": ours_vias,
        "oroute_vias_by_cut": oroute_vias,
    }

    # ---- C2 anchors ----
    anchors = []

    def anchor(label, want, got, tol=None):
        if tol is not None:
            ok = want is not None and abs(want - got) <= tol
        else:
            ok = want == got
        anchors.append({"check": label, "want": want, "got": got,
                        "ok": bool(ok)})
        if not ok:
            die(f"anchor failed {label}: want={want} got={got}")

    ours_geom = {n for n, g in ours["nets"].items() if g["has_geom"]}
    oroute_geom = {n for n, g in oroute["nets"].items() if g["has_geom"]}
    ours_nogeom = set(ours["nets"]) - ours_geom
    ours_viol = oroute_viol = None

    if args.ours_ref:
        ref = json.load(open(args.ours_ref))
        dm = ref["def_metrics"]
        orouter = ref["ours_router"]
        anchor("ours.routed_nets", orouter["routed"], len(ours_geom))
        # unrouted anchor: DEF nets w/o geometry that are guided ==
        # committed ours_router.unrouted names
        guided_nogeom = ours_nogeom & set(guide)
        anchor("ours.unrouted_guided_names",
               sorted(unescape(n) for n in orouter["unrouted"]),
               sorted(guided_nogeom))
        anchor("ours.unrouted_count", orouter["unrouted_count"],
               len(guided_nogeom))
        anchor("ours.total_wirelength_um", dm["total_wirelength_um"],
               round(sum(ours_wl.values()), 3), tol=WL_TOL_UM)
        anchor("ours.vias_by_cut", ref_via_cuts(dm), ours_vias)
        unguided_def = set(ours["nets"]) - set(guide)
        want_ung = orouter["unguided"]
        if isinstance(want_ung, list):
            anchor("ours.unguided_names",
                   sorted(unescape(n) for n in want_ung),
                   sorted(unguided_def))
        else:
            anchor("ours.unguided_count", want_ung, len(unguided_def))
        apn = ref.get("openroad", {}).get("antenna_per_net")
        if apn is not None:
            ours_viol = {unescape(e["net"]) for e in apn}
            anchor("ours.violating_nets_count", len(apn), len(ours_viol))
            anchor("ours.violating_nets_in_def", len(ours_viol),
                   len(ours_viol & set(ours["nets"])))
            anchor("ours.violating_nets_routed", len(ours_viol),
                   len(ours_viol & ours_geom))

    if args.oroute_ref:
        ref = json.load(open(args.oroute_ref))
        base = ref["variants"]["baseline"]
        anchor("oroute.routed_nets", base["signal_nets_routed"],
               len(oroute_geom))
        anchor("oroute.total_wirelength_um", base["total_wirelength_um"],
               round(sum(oroute_wl.values()), 3), tol=WL_TOL_UM)
        anchor("oroute.vias_by_cut", ref_via_cuts(base), oroute_vias)

    if args.drc_ref:
        dref = json.load(open(args.drc_ref))
        apn = dref.get("antenna_per_net") or []
        oroute_viol = {unescape(e["net"]) for e in apn}
        anchor("oroute.violating_nets_count", len(apn), len(oroute_viol))
        anchor("oroute.violating_nets_in_def", len(oroute_viol),
               len(oroute_viol & set(oroute["nets"])))
        anchor("oroute.violating_nets_routed", len(oroute_viol),
               len(oroute_viol & oroute_geom))

    common = sorted(ours_geom & oroute_geom)
    if args.expect_common is not None:
        anchor("common_set_size", args.expect_common, len(common))
    doc["c2_anchors"] = anchors

    # ---- C3 common set ----
    doc["c3_common_set"] = {
        "common": len(common),
        "ours_routed": len(ours_geom),
        "oroute_routed": len(oroute_geom),
        "ours_only": len(ours_geom - oroute_geom),
        "oroute_only": len(oroute_geom - ours_geom),
        "def_nets": len(ours["nets"]),
        "guided_nets": len(set(ours["nets"]) & set(guide)),
        "unguided_nets": len(set(ours["nets"]) - set(guide)),
    }

    # ---- C4 met2+ ----
    o_tot = sum(net_wl_um(ours, n) for n in common)
    r_tot = sum(net_wl_um(oroute, n) for n in common)
    o_hi = sum(net_met2plus_wl_um(ours, n) for n in common)
    r_hi = sum(net_met2plus_wl_um(oroute, n) for n in common)
    doc["c4_met2plus"] = {
        "common_nets": len(common),
        "ours_total_wl_um": round(o_tot, 3),
        "oroute_total_wl_um": round(r_tot, 3),
        "ours_met2plus_wl_um": round(o_hi, 3),
        "oroute_met2plus_wl_um": round(r_hi, 3),
        "ours_met2plus_share": round(o_hi / o_tot, 6) if o_tot else None,
        "oroute_met2plus_share": round(r_hi / r_tot, 6) if r_tot else None,
    }

    def met2plus_block(defd, names):
        names = [n for n in names
                 if n in defd["nets"] and defd["nets"][n]["has_geom"]]
        tot = sum(net_wl_um(defd, n) for n in names)
        hi = sum(net_met2plus_wl_um(defd, n) for n in names)
        return {"n": len(names), "wirelength_um": round(tot, 3),
                "met2plus_wl_um": round(hi, 3),
                "met2plus_share": round(hi / tot, 6) if tot else None}

    def share_deciles(defd, names):
        vals = sorted(
            net_met2plus_wl_um(defd, n) / net_wl_um(defd, n)
            for n in names
            if n in defd["nets"] and defd["nets"][n]["has_geom"]
            and net_wl_um(defd, n) > 0)
        if not vals:
            return None
        n = len(vals)
        return {"n": n,
                "deciles": {f"p{p}": round(vals[min(n - 1, int(p * n / 100))], 6)
                            for p in range(10, 100, 10)},
                "median": round(vals[n // 2], 6)}

    doc["c4_met2plus"]["per_net_share_deciles"] = {
        "ours": share_deciles(ours, common),
        "oroute": share_deciles(oroute, common)}

    split = {}
    if ours_viol is not None:
        split["ours_all_routed"] = {
            "violating": met2plus_block(ours, ours_viol),
            "non_violating": met2plus_block(ours, ours_geom - ours_viol)}
        cset = set(common)
        split["common_set"] = {
            "ours_violating": met2plus_block(ours, cset & ours_viol),
            "ours_non_violating":
                met2plus_block(ours, cset - ours_viol)}
    if oroute_viol is not None:
        split["oroute_all_routed"] = {
            "violating": met2plus_block(oroute, oroute_viol),
            "non_violating":
                met2plus_block(oroute, oroute_geom - oroute_viol)}
        cset = set(common)
        split.setdefault("common_set", {}).update({
            "oroute_violating": met2plus_block(oroute, cset & oroute_viol),
            "oroute_non_violating":
                met2plus_block(oroute, cset - oroute_viol)})
    doc["c4_met2plus"]["split"] = split

    # ---- C5 off-guide ----
    c5 = {"guided_common": 0, "unguided_common": 0,
          "ours_offguide_wl_um": 0.0, "oroute_offguide_wl_um": 0.0,
          "ours_total_wl_um": 0.0, "oroute_total_wl_um": 0.0,
          "ours_offguide_wl_um_by_layer": defaultdict(float),
          "oroute_offguide_wl_um_by_layer": defaultdict(float)}
    for n in common:
        ge = guide.get(n)
        c5["ours_total_wl_um"] += net_wl_um(ours, n)
        c5["oroute_total_wl_um"] += net_wl_um(oroute, n)
        if ge is None:
            c5["unguided_common"] += 1
            continue
        c5["guided_common"] += 1
        for l, v in net_offguide_by_layer(ours, n, ge).items():
            c5["ours_offguide_wl_um_by_layer"][l] += v
            c5["ours_offguide_wl_um"] += v
        for l, v in net_offguide_by_layer(oroute, n, ge).items():
            c5["oroute_offguide_wl_um_by_layer"][l] += v
            c5["oroute_offguide_wl_um"] += v
    for k in ("ours_offguide_wl_um", "oroute_offguide_wl_um",
              "ours_total_wl_um", "oroute_total_wl_um"):
        c5[k] = round(c5[k], 3)
    for side in ("ours", "oroute"):
        c5[f"{side}_offguide_wl_um_by_layer"] = {
            l: round(v, 3)
            for l, v in sorted(c5[f"{side}_offguide_wl_um_by_layer"]
                               .items())}
    doc["c5_offguide"] = c5

    # ---- C6 status ----
    oroute_nogeom = set(oroute["nets"]) - oroute_geom
    doc["c6_status"] = {
        "ours_routed_oroute_routed": len(common),
        "ours_routed_oroute_unrouted": len(ours_geom - oroute_geom),
        "ours_unrouted_oroute_routed": len(oroute_geom - ours_geom),
        "ours_unrouted_oroute_unrouted": len(ours_nogeom & oroute_nogeom),
        "ours_unrouted_names": sorted(ours_nogeom),
        "oroute_unrouted_names": sorted(oroute_nogeom),
        "ours_only_names": sorted(ours_geom - oroute_geom),
        "oroute_only_names": sorted(oroute_geom - ours_geom),
    }
    if args.ours_ref:
        orouter = json.load(open(args.ours_ref))["ours_router"]
        doc["c6_status"]["unrouted_kinds"] = orouter.get("unrouted_kinds")
        doc["c6_status"]["unrouted_blockers"] = orouter.get(
            "unrouted_blockers")

    # ---- detour table ----
    ctx = pin_point_ctx(args.placed_def, args.lef)
    detour = []
    hpwl_unres = Counter()
    for n in common:
        entry = placed["nets"].get(n)
        if entry is None:
            hpwl_unres["net_missing_placed"] += 1
            continue
        hpwl, n_pins, n_pts, unres = hpwl_for_net(ctx, entry)
        hpwl_unres.update(unres)
        if hpwl is None:
            hpwl_unres["hpwl_none"] += 1
            continue
        wl_o = net_wl_um(ours, n)
        wl_r = net_wl_um(oroute, n)
        detour.append({
            "net": n, "hpwl_um": round(hpwl, 3), "pins": n_pins,
            "pts": n_pts, "wl_ours_um": round(wl_o, 3),
            "wl_oroute_um": round(wl_r, 3),
            "detour_ours": round(wl_o / hpwl, 4) if hpwl else None,
            "detour_oroute": round(wl_r / hpwl, 4) if hpwl else None})
    detour.sort(key=lambda r: r["net"])

    def detour_stats(wl_key, det_key):
        vals = sorted((e[det_key], e[wl_key] - e["hpwl_um"])
                      for e in detour if e[det_key] is not None)
        n = len(vals)
        if not n:
            return None

        def pct(p):
            return vals[min(n - 1, int(p * n))][0]

        total_excess = sum(x for _, x in vals)
        k = max(1, n // 10)
        top_excess = sum(x for _, x in vals[-k:])
        return {
            "n": n,
            "deciles": {f"p{p}": round(pct(p / 100), 4)
                        for p in range(10, 100, 10)},
            "median": round(pct(0.5), 4), "p90": round(pct(0.9), 4),
            "sum_wirelength_um": round(sum(e[wl_key] for e in detour
                                           if e[det_key] is not None), 3),
            "sum_hpwl_um": round(sum(e["hpwl_um"] for e in detour
                                     if e[det_key] is not None), 3),
            "sum_excess_um": round(total_excess, 3),
            "top_decile_excess_share":
                round(top_excess / total_excess, 6)
                if total_excess else None,
        }

    doc["detour"] = {
        "n_nets": len(detour),
        "hpwl_unresolved": dict(sorted(hpwl_unres.items())),
        "distribution": {
            "ours": detour_stats("wl_ours_um", "detour_ours"),
            "oroute": detour_stats("wl_oroute_um", "detour_oroute"),
        },
        "nets": detour}

    # detour-quality class metric (decision.md §1.2): on common nets
    # with HPWL > 0 and >=2 resolved pin points, ratio of the median
    # per-net detour ratios ours/oroute; median-of-ratios recorded
    # alongside as context.
    qual = [e for e in detour
            if e["detour_ours"] is not None
            and e["detour_oroute"] is not None
            and e["hpwl_um"] > 0 and e["pts"] >= 2]
    if qual:
        mo = sorted(e["detour_ours"] for e in qual)
        mr = sorted(e["detour_oroute"] for e in qual)
        n = len(qual)
        med_o = mo[n // 2] if n % 2 else (mo[n // 2 - 1] + mo[n // 2]) / 2
        med_r = mr[n // 2] if n % 2 else (mr[n // 2 - 1] + mr[n // 2]) / 2
        ratios = sorted(e["detour_ours"] / e["detour_oroute"]
                        for e in qual if e["detour_oroute"])
        med_ratio = ratios[len(ratios) // 2] if ratios else None
        doc["detour"]["class_metric"] = {
            "n_nets": n,
            "median_detour_ours": round(med_o, 4),
            "median_detour_oroute": round(med_r, 4),
            "ratio_of_medians": round(med_o / med_r, 4)
            if med_r else None,
            "median_of_ratios": round(med_ratio, 4)
            if med_ratio is not None else None,
        }

    # ---- trajectory join ----
    if args.trajectory_jsons:
        doc["trajectory"] = trajectory_join(args.trajectory_jsons, ours)

    # ---- commit census ----
    if args.cq_log:
        doc["commit_census"] = commit_census(args.cq_log, ours,
                                             common=common)

    # ---- emit-log context ----
    if args.ours_log:
        doc["emit_log_context"] = parse_emit_log(args.ours_log)

    with open(args.out, "w") as f:
        json.dump(doc, f, indent=1, sort_keys=True)
        f.write("\n")
    if args.md:
        with open(args.md, "w") as f:
            f.write(main_md(doc))
    print(f"wrote {args.out}")


def trajectory_join(spec, ours_defd):
    """Join --single-def JSONs (label=path,...) on the always-routed set:
    nets with has_geom in every posture DEF including committed-8."""
    postures = {}
    for item in spec.split(","):
        label, path = item.split("=", 1)
        postures[label] = json.load(open(path))["nets"]
    ours_rows = {n: {"has_geom": g["has_geom"],
                     "wirelength_um": round(g["wirelength_um"], 3),
                     "met2plus_wl_um":
                         round(net_met2plus_wl_um(ours_defd, n), 3)}
                 for n, g in ours_defd["nets"].items()}
    all_labels = sorted(postures) + ["ours_iter8"]
    rows = dict(postures)
    rows["ours_iter8"] = ours_rows
    universe = set(ours_rows)
    always = sorted(n for n in universe
                    if all(rows[l].get(n, {}).get("has_geom")
                           for l in all_labels))
    out = {"always_routed_nets": len(always), "postures": {}}
    for label in all_labels:
        nets = rows[label]
        wl = sum(nets[n]["wirelength_um"] for n in always)
        m2 = sum(nets[n]["met2plus_wl_um"] for n in always)
        unrouted = sum(1 for v in nets.values() if not v["has_geom"])
        out["postures"][label] = {
            "always_wl_um": round(wl, 3),
            "always_met2plus_wl_um": round(m2, 3),
            "always_met2plus_share": round(m2 / wl, 6) if wl else None,
            "unrouted_total": unrouted}
    # per-net deltas vs iter8 on the always set
    deltas = {}
    for label in all_labels:
        if label == "ours_iter8":
            continue
        diffs = sorted(rows[label][n]["wirelength_um"]
                       - rows["ours_iter8"][n]["wirelength_um"]
                       for n in always)
        deltas[label] = {"n": len(diffs),
                         "sum_um": round(sum(diffs), 3),
                         "median_um": diffs[len(diffs) // 2]
                         if diffs else None}
    out["wl_delta_vs_iter8"] = deltas
    return out


# ---------------------------------------------------------------------------
# CQ|/IS| commit census
# ---------------------------------------------------------------------------

CQ_FIELDS = ("net", "routed", "unrouted", "pins", "norec",
             "attempt_iters", "commit_iter", "last_attempt_iter")


def parse_kv(rest):
    d = {}
    for tok in rest.split("|"):
        if "=" in tok:
            k, v = tok.split("=", 1)
            d[k] = v
    return d


def commit_census(cq_path, ours_defd, common=None):
    """Parse IS|/CQ| lines. Cross-check: per-iter attempted count from
    IS| lines must equal the number of CQ| nets whose attempt_iters
    contains that iter (every attempted net folds a record).

    `common` (optional) restricts the ripup-churn block to the
    ours∩oroute common routed set — decision.md §1.2's `late_share`
    and `Δmet2` denominators."""
    cq = {}
    is_iters = {}
    is_lines = []
    with open(cq_path) as f:
        for ln in f:
            ln = ln.strip()
            if ln.startswith("CQ|"):
                d = parse_kv(ln[3:])
                cq[d.get("net", "")] = d
            elif ln.startswith("IS|"):
                d = parse_kv(ln[3:])
                is_lines.append(d)
                if "iter" in d and "attempted" in d:
                    is_iters[int(d["iter"])] = int(d["attempted"])

    def iters_of(s):
        if not s or s == "-":
            return set()
        return {int(x) for x in s.split(",") if x.lstrip("-").isdigit()}

    per_iter = Counter()
    for d in cq.values():
        for k in iters_of(d.get("attempt_iters", "")):
            per_iter[k] += 1
    mismatches = {k: {"is_attempted": is_iters.get(k),
                      "cq_nets": per_iter.get(k, 0)}
                  for k in sorted(set(is_iters) | set(per_iter))
                  if is_iters.get(k) != per_iter.get(k, 0)}
    if mismatches:
        die(f"commit census iter mismatch: {mismatches}")

    routed = {n for n, d in cq.items() if d.get("routed") == "1"}
    unrouted = {n for n, d in cq.items() if d.get("unrouted") == "1"}
    geom = {n for n, g in ours_defd["nets"].items() if g["has_geom"]}
    if routed != geom:
        die(f"CQ| routed set != DEF has_geom set: "
            f"cq-only={sorted(routed - geom)[:5]} "
            f"def-only={sorted(geom - routed)[:5]}")

    def bucket(ci):
        if ci in ("-", "", None):
            return None
        c = int(ci)
        return "1" if c == 1 else "2-4" if c <= 4 else "5-7" if c <= 7 else "8+"

    buckets = Counter()
    wl_by_bucket = defaultdict(float)
    ripped = 0
    ripped_wl = 0.0
    last_attempt = Counter()
    for n, d in cq.items():
        b = bucket(d.get("commit_iter"))
        if b is not None:
            buckets[b] += 1
            wl = ours_defd["nets"][n]["wirelength_um"] \
                if n in ours_defd["nets"] else 0.0
            wl_by_bucket[b] += wl
        if len(iters_of(d.get("attempt_iters", ""))) >= 2:
            ripped += 1
            if n in ours_defd["nets"]:
                ripped_wl += ours_defd["nets"][n]["wirelength_um"]
        if d.get("unrouted") == "1":
            la = d.get("last_attempt_iter", "-")
            last_attempt[la] += 1
    tot_wl = sum(wl_by_bucket.values())
    out = {
        "cq_nets": len(cq),
        "is_lines": is_lines,
        "iter_attempted_crosscheck": "ok",
        "commit_iter_buckets": dict(sorted(buckets.items())),
        "commit_iter_wl_share": {
            b: round(wl_by_bucket[b] / tot_wl, 6) if tot_wl else None
            for b in sorted(wl_by_bucket)},
        "ripup_nets_ge2_attempt_iters": ripped,
        "ripup_wl_um": round(ripped_wl, 3),
        "attempt_iter_histogram": {str(k): per_iter.get(k, 0)
                                   for k in sorted(per_iter)},
        "unrouted_last_attempt_iter": dict(sorted(last_attempt.items())),
    }

    # ripup-churn class metrics (decision.md §1.2): on the common
    # routed set, late_share = wirelength share of nets whose final
    # commit iter >= 5; dmet2_pp = (met2+ share of late-committed) -
    # (met2+ share of iter-1-committed), percentage points.
    if common is not None:
        wl_late = wl_early = m2_late = m2_early = 0.0
        n_late = n_early = 0
        for n in common:
            d = cq.get(n)
            if d is None:
                continue
            ci = d.get("commit_iter", "-")
            if ci in ("-", "", None):
                continue
            g = ours_defd["nets"].get(n)
            if g is None:
                continue
            wl = g["wirelength_um"]
            m2 = net_met2plus_wl_um(ours_defd, n)
            if int(ci) >= 5:
                wl_late += wl
                m2_late += m2
                n_late += 1
            elif int(ci) == 1:
                wl_early += wl
                m2_early += m2
                n_early += 1
        wl_common = sum(ours_defd["nets"][n]["wirelength_um"]
                        for n in common if n in ours_defd["nets"])
        share_late = m2_late / wl_late if wl_late else None
        share_early = m2_early / wl_early if wl_early else None
        out["ripup_churn"] = {
            "common_nets": len(common),
            "late_nets": n_late,
            "early_nets": n_early,
            "late_share": round(wl_late / wl_common, 6)
            if wl_common else None,
            "met2plus_share_late": round(share_late, 6)
            if share_late is not None else None,
            "met2plus_share_iter1": round(share_early, 6)
            if share_early is not None else None,
            "dmet2_pp": round((share_late - share_early) * 100.0, 3)
            if share_late is not None and share_early is not None
            else None,
        }
    return out


# ---------------------------------------------------------------------------
# emit-log context (informational, not anchors)
# ---------------------------------------------------------------------------

RE_SUMMARY = re.compile(
    r"guided=(\d+) routed=(\d+) unrouted=(\d+) projected=(\d+) "
    r"collisions=(\d+).*?iterations=(\d+) route_ms=(\d+)")
RE_ITER_PROGRESS = re.compile(r"iter_progress=([0-9,]+)")
RE_ITER_PROV = re.compile(r"iter_prov=([0-9,]+)")
RE_KV_LINE = re.compile(r"^(unrouted_kinds|unrouted_blockers)\s+(.*)$",
                        re.M)
RE_WIRELINE = re.compile(
    r"wirelength_um ours=([0-9.]+) delegated=([0-9.]+) "
    r"delta=(-?[0-9.]+) baseline=([0-9.]+)")
RE_VIA_LINE = re.compile(
    r"via\.(\w+)\s+ours=(\S+) delegated=(\S+) delta=(\S+) baseline=(\S+)")


def parse_emit_log(path):
    txt = open(path).read()
    out = {}
    m = RE_SUMMARY.search(txt)
    if m:
        out["summary"] = {
            "guided": int(m.group(1)), "routed": int(m.group(2)),
            "unrouted": int(m.group(3)), "projected": int(m.group(4)),
            "collisions": int(m.group(5)), "iterations": int(m.group(6)),
            "route_ms": int(m.group(7))}
    for key, pat in (("iter_progress", RE_ITER_PROGRESS),
                     ("iter_prov", RE_ITER_PROV)):
        m = pat.search(txt)
        if m:
            out[key] = [int(x) for x in m.group(1).split(",")]
    for m in RE_KV_LINE.finditer(txt):
        kv = {}
        for tok in m.group(2).split():
            if "=" in tok:
                k, v = tok.split("=", 1)
                kv[k] = int(v)
        out[m.group(1)] = kv
    m = RE_WIRELINE.search(txt)
    if m:
        out["wireline"] = {"ours_um": float(m.group(1)),
                           "delegated_um": float(m.group(2)),
                           "delta_um": float(m.group(3)),
                           "baseline_um": float(m.group(4))}
    vias = {}
    for m in RE_VIA_LINE.finditer(txt):
        vias[m.group(1)] = {"ours": m.group(2), "delegated": m.group(3),
                            "baseline": m.group(5)}
    if vias:
        out["via_lines"] = vias
    return out


# ---------------------------------------------------------------------------
# MD report
# ---------------------------------------------------------------------------

def main_md(doc):
    c1 = doc["c1_layer_mix"]
    c4 = doc["c4_met2plus"]
    c5 = doc["c5_offguide"]
    c6 = doc["c6_status"]
    lines = [
        "# route quality census",
        "",
        "## C1 layer mix",
        "",
        "| layer | ours wl (um) | oroute wl (um) |",
        "|---|---|---|",
    ]
    layers = sorted(set(c1["ours_wirelength_um_by_layer"])
                    | set(c1["oroute_wirelength_um_by_layer"]))
    for l in layers:
        lines.append(
            f"| {l} | {c1['ours_wirelength_um_by_layer'].get(l, 0):.1f} "
            f"| {c1['oroute_wirelength_um_by_layer'].get(l, 0):.1f} |")
    lines += [
        f"| **total** | **{c1['ours_wirelength_um_total']:.1f}** "
        f"| **{c1['oroute_wirelength_um_total']:.1f}** |",
        "",
        "| cut | ours vias | oroute vias |",
        "|---|---|---|",
    ]
    cuts = sorted(set(c1["ours_vias_by_cut"])
                  | set(c1["oroute_vias_by_cut"]))
    for c in cuts:
        lines.append(f"| {c} | {c1['ours_vias_by_cut'].get(c, 0)} "
                     f"| {c1['oroute_vias_by_cut'].get(c, 0)} |")
    lines += [
        "",
        "## C3 common set",
        "",
        f"common={doc['c3_common_set']['common']} "
        f"(ours_routed={doc['c3_common_set']['ours_routed']}, "
        f"oroute_routed={doc['c3_common_set']['oroute_routed']}, "
        f"def_nets={doc['c3_common_set']['def_nets']}, "
        f"guided={doc['c3_common_set']['guided_nets']}, "
        f"unguided={doc['c3_common_set']['unguided_nets']})",
        "",
        "## C4 met2+ share (common set)",
        "",
        f"ours={c4['ours_met2plus_wl_um']:.1f} um "
        f"(share {c4['ours_met2plus_share']}) | "
        f"oroute={c4['oroute_met2plus_wl_um']:.1f} um "
        f"(share {c4['oroute_met2plus_share']})",
        "",
    ]
    split = c4.get("split") or {}
    if split:
        lines += ["violating / non-violating met2+ share:", "",
                  "| scope | side | group | n | wl (um) | met2+ (um) "
                  "| share |", "|---|---|---|---|---|---|---|"]
        for scope in ("ours_all_routed", "oroute_all_routed"):
            for group in ("violating", "non_violating"):
                b = (split.get(scope) or {}).get(group)
                if b:
                    lines.append(
                        f"| {scope} | {'ours' if scope.startswith('ours') else 'oroute'} "
                        f"| {group} | {b['n']} | {b['wirelength_um']:.1f} "
                        f"| {b['met2plus_wl_um']:.1f} | {b['met2plus_share']} |")
        cs = split.get("common_set") or {}
        for key in sorted(cs):
            b = cs[key]
            lines.append(
                f"| common_set | {key} | - | {b['n']} "
                f"| {b['wirelength_um']:.1f} | {b['met2plus_wl_um']:.1f} "
                f"| {b['met2plus_share']} |")
        lines.append("")
    dec = c4.get("per_net_share_deciles") or {}
    for side in ("ours", "oroute"):
        d = dec.get(side)
        if d:
            lines.append(
                f"per-net met2+ share deciles ({side}, n={d['n']}): "
                + " ".join(f"{k}={v}" for k, v in d["deciles"].items())
                + f" median={d['median']}")
    if dec:
        lines.append("")
    lines += [
        "## C5 off-guide (common set)",
        "",
        f"guided={c5['guided_common']} unguided={c5['unguided_common']} "
        f"ours_offguide={c5['ours_offguide_wl_um']:.1f} um "
        f"oroute_offguide={c5['oroute_offguide_wl_um']:.1f} um",
        "",
        "| layer | ours off-guide wl (um) | oroute off-guide wl (um) |",
        "|---|---|---|",
    ]
    layers5 = sorted(set(c5.get("ours_offguide_wl_um_by_layer", {}))
                     | set(c5.get("oroute_offguide_wl_um_by_layer", {})))
    for l in layers5:
        lines.append(
            f"| {l} "
            f"| {c5['ours_offguide_wl_um_by_layer'].get(l, 0):.1f} "
            f"| {c5['oroute_offguide_wl_um_by_layer'].get(l, 0):.1f} |")
    lines += [
        "",
        "## C6 status",
        "",
        f"routed∩routed={c6['ours_routed_oroute_routed']} "
        f"ours-only={c6['ours_routed_oroute_unrouted']} "
        f"oroute-only={c6['ours_unrouted_oroute_routed']} "
        f"unrouted∩unrouted={c6['ours_unrouted_oroute_unrouted']}",
        "",
        f"detour nets={doc['detour']['n_nets']} "
        f"hpwl_unresolved={doc['detour']['hpwl_unresolved']}",
    ]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    main()
