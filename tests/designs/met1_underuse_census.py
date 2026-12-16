#!/usr/bin/env python3
"""met1_underuse_census.py — Phase-A measurement census for the
`drt-met1-underuse` ticket (kurena/tasks/drt-met1-underuse/design/).

Answers "why does the router avoid met1?" with DEF-side tables that
re-derive every number legs.md names:

  supply/demand  — per routing layer: effective channel track-length
                   (track-line outside placed-cell hulls, die-level and
                   guide-box-bounded) vs routed wirelength demand,
                   split access-stub vs through-route, ours vs oroute.
  tiles          — fixed 20 um tile map: per-tile met1 supply vs
                   ours/oroute wirelength -> utilization, top-10
                   saturation tiles.
  entry census   — per routed-net endpoint (pin): the lowest routing
                   layer carrying committed geometry within R = 3 um;
                   ours vs oroute entry-layer histograms on the
                   common routed-net join.
  met1 segments  — met1 segment length distribution, stub-only vs
                   through nets, guide-box containment.

`--single-def` mode censuses one routed DEF (probe arms): layer
wirelength, unrouted guided count (with --guide), entry census and
met1 segment census; supply/tiles are design-level and skipped.

All geometry DBU; wirelength reported in um (dbu_per_micron from the
DEF UNITS record). Outputs deterministic JSON (sort_keys) + MD.
Integrity gates (--ours-ref/--oroute-ref/--drc-ref) die loudly on
anchor mismatch, mirroring route_quality_census.py.
"""

import argparse
import bisect
import json
import os
import re
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import antenna_decompose as ad
from antenna_decompose import (
    fail, unescape, ROUTING_LAYERS, ROUTING_INDEX, METAL_INDEX,
    LOW_PLUS_UPPER,
)
import route_quality_census as rqc
from route_quality_census import (
    parse_placed_components, parse_def_pins, parse_lef_macros,
    parse_guide, parse_guide_boxes, cell_pin_point, pin_point_ctx,
    orient_rect, aggregate_layers, ref_via_cuts, parse_emit_log,
)

TILE_DBU = 20000          # 20 um fixed grid (no GCELLGRID in inputs)
STUB_LEN_DBU = 2000       # < 2 um segment => access-stub candidate
ENTRY_RADIUS_DBU = 3000   # 3 um pin access window
WL_TOL_UM = 0.01


def die(msg):
    fail(f"met1_underuse_census: {msg}")


# ---------------------------------------------------------------------------
# DEF header parsers (placed.def side)
# ---------------------------------------------------------------------------

RE_DIEAREA = re.compile(
    r"DIEAREA \(\s*(-?\d+)\s+(-?\d+)\s*\)\s*\(\s*(-?\d+)\s+(-?\d+)\s*\)")
RE_TRACKS = re.compile(
    r"TRACKS (X|Y)\s+(-?\d+)\s+DO\s+(\d+)\s+STEP\s+(-?\d+)\s+LAYER\s+(.+?)\s*;")


def parse_diearea(path):
    m = RE_DIEAREA.search(open(path).read())
    if m is None:
        die(f"{path}: no DIEAREA")
    return tuple(int(v) for v in m.groups())


def parse_tracks(path):
    """placed DEF TRACKS -> {layer: {"x": [coords], "y": [coords]}}.

    `TRACKS X` declares vertical lines (x-coords, `tracks_x` in
    tracks.rs); `TRACKS Y` declares horizontal lines (y-coords)."""
    out = defaultdict(lambda: {"x": [], "y": []})
    for m in RE_TRACKS.finditer(open(path).read()):
        axis, start, num, step = m.group(1), int(m.group(2)), \
            int(m.group(3)), int(m.group(4))
        for lname in m.group(5).split():
            lname = unescape(lname)
            if lname not in ROUTING_INDEX:
                continue
            coords = [start + k * step for k in range(num)]
            out[lname][axis.lower()].extend(coords)
    for layer in out.values():
        for axis in ("x", "y"):
            layer[axis].sort()
    return dict(out)


# ---------------------------------------------------------------------------
# cell hull index (placed components x LEF SIZE x orient)
# ---------------------------------------------------------------------------

class HullIndex:
    """Placed-instance hull rects grouped into y-bands.

    bands: sorted [(yl, yh)] -> {"ivs": sorted [(xl, xh)],
    "merged": disjoint sorted [(xl, xh)]}. Cells in a band share the
    hull y-interval (placement rows); W/E/FW/FE orients swap w/h but
    stay in their own band."""

    def __init__(self, placed_path, lef_path):
        comps = parse_placed_components(placed_path)
        macros = parse_lef_macros(lef_path)
        by_band = defaultdict(list)
        n_missing = 0
        for inst, (master, x, y, orient) in comps.items():
            mac = macros.get(master)
            if mac is None or not mac["w_dbu"] or not mac["h_dbu"]:
                n_missing += 1
                continue
            w, h = mac["w_dbu"], mac["h_dbu"]
            o = orient_rect((0, 0, w, h), w, h, orient)
            xl, yl = x + o[0], y + o[1]
            xh, yh = x + o[2], y + o[3]
            by_band[(yl, yh)].append((xl, xh))
        self.bands = []
        for (yl, yh), ivs in sorted(by_band.items()):
            ivs.sort()
            merged = merge_intervals(ivs)
            self.bands.append({
                "yl": yl, "yh": yh, "ivs": ivs, "merged": merged,
                "starts": [a for a, _ in merged]})
        self.n_cells = sum(len(b["ivs"]) for b in self.bands)
        self.n_missing_macro = n_missing
        self._yl = [b["yl"] for b in self.bands]

    def bands_covering_y(self, y):
        """Bands whose [yl, yh] contains y (edge-inclusive)."""
        out = []
        # bands sorted by yl; scan back from partition point while
        # yh >= y. Adjacent-row bands are y-disjoint, so this is 1-2.
        pos = bisect.bisect_right(self._yl, y)
        for i in range(pos - 1, -1, -1):
            b = self.bands[i]
            if b["yh"] < y:
                break
            if b["yl"] <= y <= b["yh"]:
                out.append(b)
        return out

    def covers_point(self, x, y):
        """True when (x,y) lies inside any placed-cell hull."""
        for b in self.bands_covering_y(y):
            ivs = b["merged"]
            pos = bisect.bisect_right(b["starts"], x) - 1
            for j in (pos, pos + 1):
                if 0 <= j < len(ivs) and ivs[j][0] <= x <= ivs[j][1]:
                    return True
        return False


def merge_intervals(ivs):
    """Sorted [(a,b)] -> disjoint merged [(a,b)]."""
    out = []
    for a, b in ivs:
        if out and a <= out[-1][1]:
            if b > out[-1][1]:
                out[-1] = (out[-1][0], b)
        else:
            out.append((a, b))
    return out


def free_intervals(blocked, lo, hi):
    """Complement of sorted disjoint `blocked` [(a,b)] inside [lo,hi]."""
    out = []
    cur = lo
    for a, b in blocked:
        a = max(a, lo)
        b = min(b, hi)
        if b <= cur:
            continue
        if a > cur:
            out.append((cur, min(a, hi)))
        cur = max(cur, b)
        if cur >= hi:
            break
    if cur < hi:
        out.append((cur, hi))
    return [(a, b) for a, b in out if b > a]


def interval_len(ivs):
    return sum(b - a for a, b in ivs)


# ---------------------------------------------------------------------------
# supply: channel track-length outside cell hulls
# ---------------------------------------------------------------------------

def supply_layer(hulls, die, tracks_layer, guide_boxes_by_line=None,
                 tile_acc=None):
    """Effective track-line length (DBU) for one layer, both movement
    axes. tracks_layer = {"x": [x-coords of vertical lines],
    "y": [y-coords of horizontal lines]}.

    cap_xmove: horizontal wire rides horizontal lines (tracks_y / "y"
    list) — free x-length per line.
    cap_ymove: vertical wire rides vertical lines (tracks_x / "x") —
    free y-length per line.

    guide_boxes_by_line: optional {"y": {line_idx: [(xl,xh)]},
    "x": {line_idx: [(yl,yh)]}} restricting offered length to guide
    box XYs (the router's region nodes exist only inside guide boxes).
    tile_acc: optional {(tx,ty): dbu} accumulating per-tile supply.
    """
    die_xl, die_yl, die_xh, die_yh = die
    res = {"cap_xmove_dbu": 0, "cap_ymove_dbu": 0,
           "cap_xmove_guide_dbu": 0, "cap_ymove_guide_dbu": 0,
           "n_lines_x": len(tracks_layer["x"]),
           "n_lines_y": len(tracks_layer["y"])}

    def band_blocked_xivs(y):
        """Union of hull x-intervals covering horizontal line y."""
        ivs = []
        for b in hulls.bands_covering_y(y):
            ivs.extend(b["ivs"])
        ivs.sort()
        return merge_intervals(ivs)

    # horizontal movement: y-lines, free x-length
    for iy, y in enumerate(tracks_layer["y"]):
        blocked = band_blocked_xivs(y)
        free = free_intervals(blocked, die_xl, die_xh)
        res["cap_xmove_dbu"] += interval_len(free)
        if tile_acc is not None:
            ty = y // TILE_DBU
            for a, b in free:
                c0, c1 = a // TILE_DBU, (b - 1) // TILE_DBU
                for tx in range(c0, c1 + 1):
                    lo = max(a, tx * TILE_DBU)
                    hi = min(b, (tx + 1) * TILE_DBU)
                    tile_acc[(tx, ty)] += hi - lo
        if guide_boxes_by_line is not None:
            gb = guide_boxes_by_line["y"].get(iy)
            if gb:
                u = merge_intervals(sorted(gb))
                res["cap_xmove_guide_dbu"] += interval_len(
                    intersect_intervals(free, u))
    # vertical movement: x-lines, free y-length
    for ix, x in enumerate(tracks_layer["x"]):
        blocked_y = []
        for b in hulls.bands:
            ivs = b["merged"]
            # does any cell of this band cover x? merged ivs are
            # disjoint+sorted — the candidate is the last iv with
            # a <= x, plus its successor for the boundary case.
            pos = bisect.bisect_right(b["starts"], x) - 1
            hit = False
            for j in (pos, pos + 1):
                if 0 <= j < len(ivs) and ivs[j][0] <= x <= ivs[j][1]:
                    hit = True
                    break
            if hit:
                blocked_y.append((b["yl"], b["yh"]))
        blocked_y = merge_intervals(blocked_y)
        free = free_intervals(blocked_y, die_yl, die_yh)
        res["cap_ymove_dbu"] += interval_len(free)
        if tile_acc is not None:
            tx = x // TILE_DBU
            for a, b in free:
                r0, r1 = a // TILE_DBU, (b - 1) // TILE_DBU
                for ty in range(r0, r1 + 1):
                    lo = max(a, ty * TILE_DBU)
                    hi = min(b, (ty + 1) * TILE_DBU)
                    tile_acc[(tx, ty)] += hi - lo
        if guide_boxes_by_line is not None:
            gb = guide_boxes_by_line["x"].get(ix)
            if gb:
                u = merge_intervals(sorted(gb))
                res["cap_ymove_guide_dbu"] += interval_len(
                    intersect_intervals(free, u))
    return res


def intersect_intervals(a, b):
    """Intersection length-preserving merge of two sorted disjoint
    interval lists -> sorted disjoint list."""
    out = []
    i = j = 0
    while i < len(a) and j < len(b):
        lo = max(a[i][0], b[j][0])
        hi = min(a[i][1], b[j][1])
        if lo < hi:
            out.append((lo, hi))
        if a[i][1] < b[j][1]:
            i += 1
        else:
            j += 1
    return out


def guide_boxes_by_line(tracks_layer, boxes):
    """boxes = [(xl,yl,xh,yh)] on one layer -> per-line interval lists
    for the guide-bounded supply pass."""
    ty = tracks_layer["y"]
    tx = tracks_layer["x"]
    y_map = defaultdict(list)
    x_map = defaultdict(list)
    for xl, yl, xh, yh in boxes:
        i0 = bisect.bisect_left(ty, yl)
        i1 = bisect.bisect_right(ty, yh)
        for i in range(i0, i1):
            y_map[i].append((xl, xh))
        j0 = bisect.bisect_left(tx, xl)
        j1 = bisect.bisect_right(tx, xh)
        for j in range(j0, j1):
            x_map[j].append((yl, yh))
    return {"y": y_map, "x": x_map}


# ---------------------------------------------------------------------------
# pin access rects (LEF pin PORT + placement; DEF PINS for io)
# ---------------------------------------------------------------------------

def net_pin_rects(placed_path, lef_path):
    """{net_name: [(layer, (xl,yl,xh,yh))]} absolute DBU — every member
    pin's routing-layer rects (the access-stub test's 'pin-access
    rect')."""
    comps = parse_placed_components(placed_path)
    pins_def = parse_def_pins(placed_path)
    macros = parse_lef_macros(lef_path)
    placed = rqc.parse_def(placed_path, {}, keep_geom=False)
    out = defaultdict(list)
    for name, entry in placed["nets"].items():
        rects = []
        for inst, mterm in entry["component_pins"]:
            if inst not in comps:
                continue
            master, x, y, orient = comps[inst]
            mac = macros.get(master)
            if mac is None:
                continue
            plist = mac["pins"].get(unescape(mterm))
            if not plist:
                continue
            w, h = mac["w_dbu"], mac["h_dbu"]
            for layer, r in plist:
                if layer not in ROUTING_INDEX:
                    continue
                o = orient_rect(r, w, h, orient)
                rects.append((layer, (x + o[0], y + o[1],
                                      x + o[2], y + o[3])))
        for iopin in entry.get("io_pins", []):
            rec = pins_def.get(unescape(iopin))
            if rec is None or rec["point"] is None:
                continue
            px, py = rec["point"]
            for layer, r in rec["port_rects"]:
                if layer not in ROUTING_INDEX:
                    continue
                rects.append((layer, (px + min(r[0], r[2]),
                                      py + min(r[1], r[3]),
                                      px + max(r[0], r[2]),
                                      py + max(r[1], r[3]))))
        if rects:
            out[name] = rects
    return dict(out)


# ---------------------------------------------------------------------------
# demand: stub vs through split + per-tile wirelength
# ---------------------------------------------------------------------------

def seg_midpoint(p, q):
    return ((p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0)


def pt_in_rect(px, py, r):
    return r[0] <= px <= r[2] and r[1] <= py <= r[3]


def demand_census(defd, pin_rects):
    """Per-layer wirelength split stub/through + per-tile wire DBU.

    stub := segment length < STUB_LEN_DBU OR midpoint inside a
    same-layer pin-access rect of the net. Both rules counted
    separately for auditability (`stub_len`/`stub_pin` overlaps)."""
    wl = defaultdict(lambda: {"stub": 0.0, "through": 0.0,
                              "stub_len_dbu": 0, "stub_pin_dbu": 0,
                              "n_stub": 0, "n_through": 0})
    tile_wl = defaultdict(lambda: defaultdict(int))  # layer -> tile -> dbu
    met1 = {"segs": [], "per_net": {}}
    for name, g in defd["nets"].items():
        if not g["has_geom"]:
            continue
        rects_by_layer = defaultdict(list)
        for layer, r in pin_rects.get(name, []):
            rects_by_layer[layer].append(r)
        net_met1_wl = 0
        net_met1_through = False
        for layer, p, q in g["wire_segs"]:
            length = abs(q[0] - p[0]) + abs(q[1] - p[1])
            mx, my = seg_midpoint(p, q)
            e = wl[layer]
            by_len = length < STUB_LEN_DBU
            by_pin = any(pt_in_rect(mx, my, r)
                         for r in rects_by_layer.get(layer, ()))
            if by_len or by_pin:
                e["stub"] += length
                e["n_stub"] += 1
                if by_len:
                    e["stub_len_dbu"] += length
                if by_pin:
                    e["stub_pin_dbu"] += length
            else:
                e["through"] += length
                e["n_through"] += 1
            tx, ty = int(mx) // TILE_DBU, int(my) // TILE_DBU
            tile_wl[layer][(tx, ty)] += length
            if layer == "met1":
                net_met1_wl += length
                if not (by_len or by_pin):
                    net_met1_through = True
                met1["segs"].append(length)
        if net_met1_wl > 0 or name in met1["per_net"]:
            met1["per_net"][name] = {
                "wl_dbu": net_met1_wl,
                "has_through": net_met1_through}
    # normalize wl to um using the DEF's dbu_per_micron
    dbu = defd["dbu_per_micron"]
    out_wl = {}
    for layer, e in wl.items():
        out_wl[layer] = {
            "stub_um": round(e["stub"] / dbu, 3),
            "through_um": round(e["through"] / dbu, 3),
            "stub_len_um": round(e["stub_len_dbu"] / dbu, 3),
            "stub_pin_um": round(e["stub_pin_dbu"] / dbu, 3),
            "n_stub": e["n_stub"], "n_through": e["n_through"]}
    # tile keys stay (tx,ty) tuples — internal only, never serialized
    out_tiles = {l: dict(sorted(ts.items())) for l, ts in tile_wl.items()}
    return out_wl, out_tiles, met1


def met1_segment_stats(lengths_dbu):
    if not lengths_dbu:
        return None
    s = sorted(lengths_dbu)
    n = len(s)

    def pct(p):
        return s[min(n - 1, int(p * n / 100))]

    return {
        "n_segs": n,
        "total_um": round(sum(s) / 1000.0, 3),
        "median_dbu": pct(50), "p90_dbu": pct(90), "max_dbu": s[-1],
        "frac_lt_2um": round(sum(1 for v in s if v < STUB_LEN_DBU) / n, 6),
        "wl_frac_lt_2um": round(
            sum(v for v in s if v < STUB_LEN_DBU) / sum(s), 6)}


# ---------------------------------------------------------------------------
# entry-layer census
# ---------------------------------------------------------------------------

# cut layer -> adjacent routing layers (STACK order, antenna_decompose)
STACK = ad.STACK
CUT_LAYERS = {}
for _i, _el in enumerate(STACK):
    if _el in ROUTING_INDEX:
        continue
    below = above = None
    for _j in range(_i - 1, -1, -1):
        if STACK[_j] in ROUTING_INDEX:
            below = STACK[_j]
            break
    for _j in range(_i + 1, len(STACK)):
        if STACK[_j] in ROUTING_INDEX:
            above = STACK[_j]
            break
    CUT_LAYERS[_el] = [l for l in (below, above) if l]


def pt_seg_dist2(px, py, p, q):
    """Squared Euclidean distance point->segment (DBU)."""
    x1, y1 = p
    x2, y2 = q
    dx, dy = x2 - x1, y2 - y1
    if dx == 0 and dy == 0:
        return (px - x1) ** 2 + (py - y1) ** 2
    t = ((px - x1) * dx + (py - y1) * dy) / (dx * dx + dy * dy)
    t = max(0.0, min(1.0, t))
    cx, cy = x1 + t * dx, y1 + t * dy
    return (px - cx) ** 2 + (py - cy) ** 2


def pt_rect_dist2(px, py, r):
    dx = max(r[0] - px, 0, px - r[2])
    dy = max(r[1] - py, 0, py - r[3])
    return dx * dx + dy * dy


def entry_layer_for_pin(g, px, py):
    """Lowest routing layer with committed geometry within
    ENTRY_RADIUS_DBU of (px,py); None when nothing is near."""
    r2 = ENTRY_RADIUS_DBU * ENTRY_RADIUS_DBU
    best = None
    for layer, p, q in g["wire_segs"]:
        if pt_seg_dist2(px, py, p, q) <= r2:
            idx = ROUTING_INDEX[layer]
            if best is None or idx < best:
                best = idx
    for _cut, x, y, _name in g["via_pts"]:
        if (px - x) ** 2 + (py - y) ** 2 <= r2:
            for layer in CUT_LAYERS.get(_cut, ()):
                idx = ROUTING_INDEX[layer]
                if best is None or idx < best:
                    best = idx
    for layer, x1, y1, x2, y2 in g["shape_rects"]:
        if pt_rect_dist2(px, py, (x1, y1, x2, y2)) <= r2:
            idx = ROUTING_INDEX[layer]
            if best is None or idx < best:
                best = idx
    return None if best is None else ROUTING_LAYERS[best]


def pin_points_for_net(ctx, entry):
    """-> [(label, (x_dbu, y_dbu)|None, reason|None)] for one placed
    net entry (component_pins + io_pins)."""
    out = []
    for inst, mterm in entry["component_pins"]:
        p, why = cell_pin_point(ctx, inst, mterm)
        if p is None:
            out.append((f"{inst}/{mterm}", None, why))
        else:
            out.append((f"{inst}/{mterm}",
                        (round(p[0] * 1000), round(p[1] * 1000)), None))
    for iopin in entry.get("io_pins", []):
        rec = ctx["pins_def"].get(unescape(iopin))
        if rec is None or rec["point"] is None:
            out.append((unescape(iopin), None, "io_pin_missing"))
        else:
            out.append((unescape(iopin), rec["point"], None))
    return out


def entry_census(defd, placed, ctx, net_filter=None):
    """Entry-layer histogram over routed-net endpoints.

    -> {"hist": {layer: n}, "none": n, "unresolved": n,
        "endpoints": n, "per_net": {net: {layer: n}}} restricted to
    nets with geometry (and `net_filter` when given)."""
    hist = Counter()
    per_net = {}
    unresolved = 0
    none = 0
    total = 0
    for name, g in defd["nets"].items():
        if not g["has_geom"]:
            continue
        if net_filter is not None and name not in net_filter:
            continue
        entry = placed["nets"].get(name)
        if entry is None:
            continue
        nh = Counter()
        for _label, pt, why in pin_points_for_net(ctx, entry):
            total += 1
            if pt is None:
                unresolved += 1
                continue
            layer = entry_layer_for_pin(g, pt[0], pt[1])
            if layer is None:
                none += 1
                nh["none"] += 1
            else:
                hist[layer] += 1
                nh[layer] += 1
        if nh:
            per_net[name] = dict(nh)
    return {"hist": dict(sorted(hist.items())), "none": none,
            "unresolved": unresolved, "endpoints": total,
            "per_net": per_net}


# ---------------------------------------------------------------------------
# met1 guide containment + segment census extras
# ---------------------------------------------------------------------------

def met1_guide_containment(defd, guide_boxes):
    """Fraction of met1 wire-um whose segment midpoint lies inside a
    met1 guide box OF THE SAME NET (the router's per-net offer)."""
    inside = outside = 0.0
    n_in = n_out = 0
    for name, g in defd["nets"].items():
        if not g["has_geom"]:
            continue
        boxes = [b[:4] for b in guide_boxes.get(name, [])
                 if b[4] == "met1"]
        if not boxes:
            for layer, p, q in g["wire_segs"]:
                if layer == "met1":
                    outside += abs(q[0] - p[0]) + abs(q[1] - p[1])
                    n_out += 1
            continue
        for layer, p, q in g["wire_segs"]:
            if layer != "met1":
                continue
            length = abs(q[0] - p[0]) + abs(q[1] - p[1])
            mx, my = seg_midpoint(p, q)
            hit = any(b[0] <= mx <= b[2] and b[1] <= my <= b[3]
                      for b in boxes)
            if hit:
                inside += length
                n_in += 1
            else:
                outside += length
                n_out += 1
    tot = inside + outside
    return {"inside_um": round(inside / 1000.0, 3),
            "outside_um": round(outside / 1000.0, 3),
            "inside_share": round(inside / tot, 6) if tot else None,
            "n_inside": n_in, "n_outside": n_out}


# ---------------------------------------------------------------------------
# met1 region gap (structural metric, decision.md §1)
# ---------------------------------------------------------------------------

def met1_region_gap(defd, guide_boxes, hulls, tracks_layer):
    """Share of the DEF's met1 wire-µm (segment midpoints) falling
    outside our graph's met1 offer. Offer approximation per
    decision.md §1 `met1_region_gap`:

      offered := midpoint inside one of the net's own met1 guide
                 boxes AND not inside any placed-cell hull AND the
                 segment rides a met1 track line (horizontal segs
                 need y in tracks_y, vertical need x in tracks_x;
                 diagonal/zero-length count as off-track).

    The own-pin-host hull exemption is NOT modeled — per
    decision.md the approximation overstates the gap (conservative
    for a structural PASS claim)."""
    ty = set(tracks_layer.get("y", []))
    tx = set(tracks_layer.get("x", []))
    tot = out = 0.0
    reasons = Counter()
    for name, g in defd["nets"].items():
        if not g["has_geom"]:
            continue
        boxes = [b[:4] for b in guide_boxes.get(name, [])
                 if b[4] == "met1"]
        for layer, p, q in g["wire_segs"]:
            if layer != "met1":
                continue
            length = abs(q[0] - p[0]) + abs(q[1] - p[1])
            if length == 0:
                continue
            mx, my = seg_midpoint(p, q)
            tot += length
            in_box = any(b[0] <= mx <= b[2] and b[1] <= my <= b[3]
                         for b in boxes)
            in_hull = hulls.covers_point(mx, my)
            dx, dy = q[0] - p[0], q[1] - p[1]
            if dx == 0 and dy != 0:
                on_track = int(round(mx)) in tx
            elif dy == 0 and dx != 0:
                on_track = int(round(my)) in ty
            else:
                on_track = False
            if not in_box:
                reasons["outside_guide_box"] += length
            if in_hull:
                reasons["inside_hull"] += length
            if not on_track:
                reasons["off_track"] += length
            if not (in_box and not in_hull and on_track):
                out += length
    dbu = defd["dbu_per_micron"]
    return {
        "gap_share": round(out / tot, 6) if tot else None,
        "outside_um": round(out / dbu, 3),
        "total_um": round(tot / dbu, 3),
        "reason_um": {k: round(v / dbu, 3) for k, v in
                      sorted(reasons.items())},
    }


# ---------------------------------------------------------------------------
# anchors
# ---------------------------------------------------------------------------

def run_anchors(ours, oroute, guide, args):
    anchors = []

    def anchor(label, want, got, tol=None):
        ok = (want is not None and abs(want - got) <= tol) if tol \
            is not None else want == got
        anchors.append({"check": label, "want": want, "got": got,
                        "ok": bool(ok)})
        if not ok:
            die(f"anchor failed {label}: want={want} got={got}")

    ours_geom = {n for n, g in ours["nets"].items() if g["has_geom"]}
    oroute_geom = {n for n, g in oroute["nets"].items() if g["has_geom"]}
    ours_nogeom = set(ours["nets"]) - ours_geom
    ours_wl, ours_vias = aggregate_layers(ours)
    oroute_wl, oroute_vias = aggregate_layers(oroute)

    if args.ours_ref:
        ref = json.load(open(args.ours_ref))
        dm = ref["def_metrics"]
        orouter = ref["ours_router"]
        anchor("ours.routed_nets", orouter["routed"], len(ours_geom))
        guided_nogeom = ours_nogeom & set(guide)
        anchor("ours.unrouted_count", orouter["unrouted_count"],
               len(guided_nogeom))
        anchor("ours.total_wirelength_um", dm["total_wirelength_um"],
               round(sum(ours_wl.values()), 3), tol=WL_TOL_UM)
        anchor("ours.vias_by_cut", ref_via_cuts(dm), ours_vias)
    if args.oroute_ref:
        ref = json.load(open(args.oroute_ref))
        base = ref["variants"]["baseline"]
        anchor("oroute.routed_nets", base["signal_nets_routed"],
               len(oroute_geom))
        anchor("oroute.total_wirelength_um",
               base["total_wirelength_um"],
               round(sum(oroute_wl.values()), 3), tol=WL_TOL_UM)
        anchor("oroute.vias_by_cut", ref_via_cuts(base), oroute_vias)
    if args.drc_ref:
        dref = json.load(open(args.drc_ref))
        apn = dref.get("antenna_per_net") or []
        viol = {unescape(e["net"]) for e in apn}
        anchor("oroute.violating_nets_count", len(apn), len(viol))
        anchor("oroute.violating_nets_routed", len(viol),
               len(viol & oroute_geom))
    return anchors


# ---------------------------------------------------------------------------
# main modes
# ---------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--placed-def")
    ap.add_argument("--lef")
    ap.add_argument("--tlef")
    ap.add_argument("--guide")
    ap.add_argument("--ours-def")
    ap.add_argument("--oroute-def")
    ap.add_argument("--ours-ref")
    ap.add_argument("--oroute-ref")
    ap.add_argument("--drc-ref")
    ap.add_argument("--ours-log")
    ap.add_argument("--single-def")
    ap.add_argument("--expect-common", type=int, default=None)
    ap.add_argument("--out", required=True)
    ap.add_argument("--md")
    args = ap.parse_args()

    tlef_vc = None
    if args.tlef:
        tlef_vc = rqc.parse_tlef(args.tlef)["via_cut"]
    elif args.single_def is None:
        die("main mode requires --tlef")

    if args.single_def:
        run_single(args, tlef_vc)
        return
    for req in ("placed_def", "lef", "tlef", "guide", "ours_def",
                "oroute_def"):
        if getattr(args, req) is None:
            die(f"main mode requires --{req.replace('_', '-')}")
    run_main(args, tlef_vc)


def run_single(args, via_cut_tlef):
    defd = rqc.parse_def(args.single_def, via_cut_tlef or {},
                         keep_geom=True)
    wl, _vias = aggregate_layers(defd)
    total = sum(wl.values())
    geom = {n for n, g in defd["nets"].items() if g["has_geom"]}
    doc = {"def": args.single_def,
           "wirelength_um_by_layer": wl,
           "wirelength_um_total": round(total, 3),
           "met1_share": round(wl.get("met1", 0.0) / total, 6)
           if total else None,
           "met2plus_share": round(
               sum(v for l, v in wl.items() if l in LOW_PLUS_UPPER)
               / total, 6) if total else None,
           "routed_nets": len(geom),
           "def_nets": len(defd["nets"])}
    unrouted = None
    if args.guide:
        guide = parse_guide(args.guide)
        guided = set(guide) & set(defd["nets"])
        unrouted = sorted(guided - geom)
        doc["guided_nets"] = len(guided)
        doc["unrouted_count"] = len(unrouted)
        doc["unrouted_names"] = unrouted
    # entry census + demand/segment census need placed/lef context
    if args.placed_def and args.lef:
        placed = rqc.parse_def(args.placed_def, via_cut_tlef or {})
        ctx = pin_point_ctx(args.placed_def, args.lef)
        doc["entry_census"] = entry_census(defd, placed, ctx)
        pin_rects = net_pin_rects(args.placed_def, args.lef)
        _wl_d, _tw, m1 = demand_census(defd, pin_rects)
        lengths = [ln for ln in m1["segs"]]
        doc["met1_segments"] = met1_segment_stats(lengths)
        per_net = m1["per_net"]
        n_stub_only = sum(1 for v in per_net.values()
                          if not v["has_through"])
        doc["met1_net_census"] = {
            "n_nets_with_met1": len(per_net),
            "n_stub_only": n_stub_only,
            "stub_only_share": round(n_stub_only / len(per_net), 6)
            if per_net else None}
    with open(args.out, "w") as f:
        json.dump(doc, f, indent=1, sort_keys=True)
        f.write("\n")
    if args.md:
        with open(args.md, "w") as f:
            f.write(f"# single-def census: {args.single_def}\n\n"
                    f"total_wl={total:.1f} um met1={wl.get('met1', 0):.1f} "
                    f"({doc['met1_share']}) met2+={doc['met2plus_share']} "
                    f"routed={len(geom)}/{len(defd['nets'])}\n")
            if unrouted is not None:
                f.write(f"unrouted_guided={len(unrouted)}\n")
    print(f"wrote {args.out}")


def run_main(args, via_cut_tlef):
    ours = rqc.parse_def(args.ours_def, via_cut_tlef, keep_geom=True)
    oroute = rqc.parse_def(args.oroute_def, via_cut_tlef, keep_geom=True)
    placed = rqc.parse_def(args.placed_def, via_cut_tlef)
    guide = parse_guide(args.guide)
    guide_boxes = parse_guide_boxes(args.guide)

    doc = {"inputs": {k: getattr(args, k) for k in
                      ("ours_def", "oroute_def", "placed_def", "tlef",
                       "lef", "guide", "ours_ref", "oroute_ref",
                       "drc_ref", "ours_log")
                      if getattr(args, k)}}

    ours_geom = {n for n, g in ours["nets"].items() if g["has_geom"]}
    oroute_geom = {n for n, g in oroute["nets"].items() if g["has_geom"]}
    common = sorted(ours_geom & oroute_geom)
    if args.expect_common is not None and len(common) != args.expect_common:
        die(f"common set {len(common)} != expected {args.expect_common}")

    anchors = run_anchors(ours, oroute, guide, args)
    doc["anchors"] = anchors

    # ---- supply ----
    die_area = parse_diearea(args.placed_def)
    tracks = parse_tracks(args.placed_def)
    hulls = HullIndex(args.placed_def, args.lef)
    doc["design"] = {
        "die_dbu": list(die_area),
        "cells_indexed": hulls.n_cells,
        "cells_missing_macro": hulls.n_missing_macro,
        "hull_bands": len(hulls.bands)}

    # per-layer guide boxes (union across nets) for offered supply
    layer_boxes = defaultdict(list)
    for _net, boxes in guide_boxes.items():
        for xl, yl, xh, yh, layer in boxes:
            layer_boxes[layer].append((xl, yl, xh, yh))

    supply = {}
    tile_supply = defaultdict(lambda: defaultdict(int))  # layer->tile->dbu
    for layer in ROUTING_LAYERS:
        tl = tracks.get(layer)
        if tl is None or (not tl["x"] and not tl["y"]):
            continue
        boxes = layer_boxes.get(layer, [])
        gbl = guide_boxes_by_line(tl, boxes) if boxes else None
        tile_acc = defaultdict(int)
        s = supply_layer(hulls, die_area, tl, gbl, tile_acc)
        s["guide_boxes"] = len(boxes)
        for t, v in tile_acc.items():
            tile_supply[layer][t] += v
        for k in ("cap_xmove_dbu", "cap_ymove_dbu",
                  "cap_xmove_guide_dbu", "cap_ymove_guide_dbu"):
            s[k.replace("_dbu", "_um")] = round(s[k] / 1000.0, 3)
            del s[k]
        supply[layer] = s
    doc["supply"] = supply

    # ---- demand ----
    pin_rects = net_pin_rects(args.placed_def, args.lef)
    demand = {}
    tile_wl = {}
    met1 = {}
    for tag, defd in (("ours", ours), ("oroute", oroute)):
        wl_d, tw, m1 = demand_census(defd, pin_rects)
        demand[tag] = wl_d
        tile_wl[tag] = tw
        met1[tag] = m1
    doc["demand"] = demand
    doc["met1_segments"] = {
        tag: met1_segment_stats(met1[tag]["segs"]) for tag in met1}

    # met1 guide containment (own-net met1 boxes)
    doc["met1_guide_containment"] = {
        tag: met1_guide_containment(defd, guide_boxes)
        for tag, defd in (("ours", ours), ("oroute", oroute))}

    # met1 region gap — decision.md §1 structural metric; primary
    # reading is oroute's met1 wire vs our graph's offer.
    m1_tracks = tracks.get("met1", {"x": [], "y": []})
    doc["met1_region_gap"] = {
        tag: met1_region_gap(defd, guide_boxes, hulls, m1_tracks)
        for tag, defd in (("ours", ours), ("oroute", oroute))}

    # met1 per-net stub/through (through = >=1 seg not stub-classified)
    doc["met1_net_shape"] = {}
    for tag, defd in (("ours", ours), ("oroute", oroute)):
        per_net = {}
        for name, g in defd["nets"].items():
            if not g["has_geom"]:
                continue
            wl1 = sum(abs(q[0] - p[0]) + abs(q[1] - p[1])
                      for layer, p, q in g["wire_segs"] if layer == "met1")
            if wl1 <= 0:
                continue
            rects_by_layer = defaultdict(list)
            for layer, r in pin_rects.get(name, []):
                rects_by_layer[layer].append(r)
            has_through = False
            for layer, p, q in g["wire_segs"]:
                if layer != "met1":
                    continue
                length = abs(q[0] - p[0]) + abs(q[1] - p[1])
                mx, my = seg_midpoint(p, q)
                by_pin = any(pt_in_rect(mx, my, r)
                             for r in rects_by_layer.get("met1", ()))
                # stub := short OR inside a pin-access rect; through
                # is a segment failing both.
                if not (length < STUB_LEN_DBU or by_pin):
                    has_through = True
            per_net[name] = {"wl_dbu": wl1, "has_through": has_through}
        n = len(per_net)
        stub_only = sum(1 for v in per_net.values() if not v["has_through"])
        doc["met1_net_shape"][tag] = {
            "n_nets_with_met1": n,
            "n_stub_only": stub_only,
            "stub_only_share": round(stub_only / n, 6) if n else None}

    # ---- tiles ----
    tiles = {}
    for layer in ROUTING_LAYERS:
        ts = tile_supply.get(layer, {})
        rows = []
        seen = set()
        for tag in ("ours", "oroute"):
            for t in tile_wl[tag].get(layer, {}):
                seen.add(t)
        for t in sorted(seen):
            sup = ts.get(t, 0)
            ow = tile_wl["ours"].get(layer, {}).get(t, 0)
            rw = tile_wl["oroute"].get(layer, {}).get(t, 0)
            rows.append({
                "tile": f"{t[0]},{t[1]}",
                "supply_dbu": sup,
                "ours_wl_dbu": ow, "oroute_wl_dbu": rw,
                "ours_util": round(ow / sup, 4) if sup else None,
                "oroute_util": round(rw / sup, 4) if sup else None})
        if rows:
            tiles[layer] = rows
    doc["tiles"] = tiles
    # top-10 met1 saturation tiles by oroute utilization (ties -> wl)
    m1rows = [r for r in tiles.get("met1", [])
              if r["oroute_util"] is not None]
    m1rows.sort(key=lambda r: (-r["oroute_util"], -r["oroute_wl_dbu"],
                               r["tile"]))
    doc["met1_top_tiles"] = m1rows[:10]
    doc["met1_tile_summary"] = {
        "n_tiles": len(m1rows),
        "n_oroute_util_ge_50": sum(1 for r in m1rows
                                   if r["oroute_util"] >= 0.5),
        "max_oroute_util": m1rows[0]["oroute_util"] if m1rows else None,
        "oroute_met1_wl_in_ge50_tiles_um": round(
            sum(r["oroute_wl_dbu"] for r in m1rows
                if r["oroute_util"] >= 0.5) / 1000.0, 3),
        "oroute_met1_wl_total_um": round(
            sum(r["oroute_wl_dbu"] for r in m1rows) / 1000.0, 3)}

    # ---- entry census ----
    ctx = pin_point_ctx(args.placed_def, args.lef)
    ours_entry = entry_census(ours, placed, ctx)
    oroute_entry = entry_census(oroute, placed, ctx)
    common_set = set(common)
    ours_entry_common = entry_census(ours, placed, ctx, common_set)
    oroute_entry_common = entry_census(oroute, placed, ctx, common_set)
    doc["entry_census"] = {
        "ours_all_routed": {k: v for k, v in ours_entry.items()
                            if k != "per_net"},
        "oroute_all_routed": {k: v for k, v in oroute_entry.items()
                              if k != "per_net"},
        "ours_common": {k: v for k, v in ours_entry_common.items()
                        if k != "per_net"},
        "oroute_common": {k: v for k, v in oroute_entry_common.items()
                          if k != "per_net"},
        "common_nets": len(common),
        "per_net": {"ours": ours_entry["per_net"],
                    "oroute": oroute_entry["per_net"]}}

    # unrouted endpoint counts (guided nets w/o geometry)
    ours_nogeom = set(ours["nets"]) - ours_geom
    oroute_nogeom = set(oroute["nets"]) - oroute_geom
    doc["unrouted"] = {
        "ours_guided": len(ours_nogeom & set(guide)),
        "oroute_guided": len(oroute_nogeom & set(guide)),
        "ours_unguided": len(ours_nogeom - set(guide)),
        "oroute_unguided": len(oroute_nogeom - set(guide))}

    if args.ours_log:
        doc["emit_log_context"] = parse_emit_log(args.ours_log)

    # common-set wirelength/layer table (the headline numbers)
    wl_o, wl_r = aggregate_layers(ours)[0], aggregate_layers(oroute)[0]
    doc["layer_wirelength_um"] = {
        "ours_all_routed": wl_o, "oroute_all_routed": wl_r,
        "common_ours": None, "common_oroute": None}
    co = defaultdict(float)
    cr = defaultdict(float)
    for n in common:
        for l, v in ours["nets"][n]["layer_wl_um"].items():
            co[l] += v
        for l, v in oroute["nets"][n]["layer_wl_um"].items():
            cr[l] += v
    doc["layer_wirelength_um"]["common_ours"] = dict(
        sorted((l, round(v, 3)) for l, v in co.items()))
    doc["layer_wirelength_um"]["common_oroute"] = dict(
        sorted((l, round(v, 3)) for l, v in cr.items()))

    with open(args.out, "w") as f:
        json.dump(doc, f, indent=1, sort_keys=True)
        f.write("\n")
    if args.md:
        with open(args.md, "w") as f:
            f.write(main_md(doc))
    print(f"wrote {args.out}")


def main_md(doc):
    s = doc["supply"]
    d = doc["demand"]
    lines = [
        "# met1 underuse census",
        "",
        "## supply (effective channel track-length, um)",
        "",
        "| layer | cap_xmove | cap_ymove | cap_xmove_guide | "
        "cap_ymove_guide | boxes |",
        "|---|---|---|---|---|---|",
    ]
    for l in ROUTING_LAYERS:
        if l not in s:
            continue
        e = s[l]
        lines.append(
            f"| {l} | {e['cap_xmove_um']:.1f} | {e['cap_ymove_um']:.1f} "
            f"| {e['cap_xmove_guide_um']:.1f} | {e['cap_ymove_guide_um']:.1f} "
            f"| {e['guide_boxes']} |")
    lines += [
        "",
        "cap_xmove = horizontal-movement capacity (tracks_y lines' "
        "free x-length outside cell hulls); cap_ymove = vertical "
        "(tracks_x lines' free y-length). *_guide restricts to "
        "guide-box XYs.",
        "",
        "## demand (wirelength um, stub/through split)",
        "",
        "| layer | side | stub | through | n_stub | n_through |",
        "|---|---|---|---|---|---|",
    ]
    for l in ROUTING_LAYERS:
        for side in ("ours", "oroute"):
            e = d.get(side, {}).get(l)
            if not e:
                continue
            lines.append(
                f"| {l} | {side} | {e['stub_um']:.1f} | "
                f"{e['through_um']:.1f} | {e['n_stub']} | "
                f"{e['n_through']} |")
    lines += [
        "",
        "## entry-layer census (lowest layer w/ geometry within 3 um)",
        "",
        "| scope | endpoints | " +
        " | ".join(ROUTING_LAYERS + ["none", "unresolved"]) + " |",
        "|---|---|" + "---|" * (len(ROUTING_LAYERS) + 2),
    ]
    ec = doc["entry_census"]
    for scope in ("ours_all_routed", "oroute_all_routed",
                  "ours_common", "oroute_common"):
        e = ec[scope]
        hist = e["hist"]
        cells = [str(hist.get(l, 0)) for l in ROUTING_LAYERS]
        cells += [str(e["none"]), str(e["unresolved"])]
        lines.append(f"| {scope} | {e['endpoints']} | " +
                     " | ".join(cells) + " |")
    lines += [
        "",
        "## met1 tiles (top-10 by oroute utilization)",
        "",
        "| tile | supply_dbu | ours_wl | oroute_wl | ours_util | "
        "oroute_util |",
        "|---|---|---|---|---|---|",
    ]
    for r in doc["met1_top_tiles"]:
        lines.append(
            f"| {r['tile']} | {r['supply_dbu']} | {r['ours_wl_dbu']} "
            f"| {r['oroute_wl_dbu']} | {r['ours_util']} "
            f"| {r['oroute_util']} |")
    ts = doc["met1_tile_summary"]
    lines += [
        "",
        f"met1 tiles={ts['n_tiles']} "
        f"oroute_util>=0.5: {ts['n_oroute_util_ge_50']} "
        f"max={ts['max_oroute_util']} "
        f"oroute_wl_in_ge50={ts['oroute_met1_wl_in_ge50_tiles_um']} um "
        f"of {ts['oroute_met1_wl_total_um']} um",
        "",
        "## met1 segment census",
        "",
        "| side | n_segs | total_um | median_dbu | p90_dbu | max_dbu | "
        "frac<2um | wl_frac<2um |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for tag in ("ours", "oroute"):
        m = doc["met1_segments"].get(tag)
        if not m:
            continue
        lines.append(
            f"| {tag} | {m['n_segs']} | {m['total_um']} | "
            f"{m['median_dbu']} | {m['p90_dbu']} | {m['max_dbu']} | "
            f"{m['frac_lt_2um']} | {m['wl_frac_lt_2um']} |")
    for tag in ("ours", "oroute"):
        ns = doc["met1_net_shape"].get(tag)
        if ns:
            lines.append(
                f"met1 nets {tag}: n={ns['n_nets_with_met1']} "
                f"stub_only={ns['n_stub_only']} "
                f"({ns['stub_only_share']})")
    for tag in ("ours", "oroute"):
        gc = doc["met1_guide_containment"].get(tag)
        if gc:
            lines.append(
                f"met1 guide containment {tag}: "
                f"inside={gc['inside_um']} um "
                f"({gc['inside_share']}) outside={gc['outside_um']} um")
    for tag in ("ours", "oroute"):
        rg = doc.get("met1_region_gap", {}).get(tag)
        if rg:
            lines.append(
                f"met1 region gap {tag}: {rg['gap_share']} "
                f"({rg['outside_um']} of {rg['total_um']} um) "
                f"reasons={rg['reason_um']}")
    u = doc["unrouted"]
    lines += [
        "",
        f"unrouted guided: ours={u['ours_guided']} "
        f"oroute={u['oroute_guided']}",
    ]
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    main()
