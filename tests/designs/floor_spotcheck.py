#!/usr/bin/env python3
"""floor_spotcheck.py — leg L4 geometric-floor spot check for the
DRT router-quality scoping stage (kurena/tasks/drt-router-quality-scoping/
design/legs.md §L4).

Prices whether the *recorded walls* of sampled `neg_wave*`/`pocket_
geometric` pins are immovable geometry, using a declared proxy: the
true pocket is a subset of the guide union that cannot be
reconstructed without `src/` records, so W is the net's guide boxes
on each recorded wall layer intersecting a disc of radius R around
the pin point.

Frames (pre-registered sampling — sort population by (net,pin), take
positions floor(i*N/20) for i in 0..19):

  --sample s4      primary: `class=pocket_geometric` NW| lines of the
                   committed picorv32.drt.neg-wave-postb1.s4.log,
                   joined to the s4 leg's PW| dump by (net,pin).
  --sample default secondary: `neg_wave*`-cause NoPath pins of the
                   default leg's PW| dump carrying the "pocket analog"
                   wall-read rule (>=1 non-null wall read, every
                   non-null read kind in {0,1,3} or kind=2 owner=-).

Per sampled pin the window census classifies first-match:

  oroute_through   oroute DEF wire/via/rect intersects W on a wall
                   layer — the region is demonstrably routable.
  self_inflicted   movable-wire coverage >= 30% of W's area on any
                   wall layer (reached only when oroute_through
                   fails, so the covering movable geometry is
                   effectively ours' own wires).
  immovable_seal   immovable rects cover >= 60% of W's area on every
                   assessed wall layer — genuinely immovable floor.
  inconclusive     pin unresolvable, W degenerate, or ambiguous —
                   reported, never dropped.

Immovable census: cell OBS + pin PORT shapes on routing layers
(placed components x LEF), DEF PINS port geometry, PDN SPECIALNETS
geometry. Movable census: routed wire/via/shape rects of BOTH DEFs.
Coverage is exact union-area (x-slab sweep), DBU throughout.

Outputs deterministic JSON (--out) + markdown table (--md).
"""

import argparse
import json
import os
import re
import sys
from collections import Counter, defaultdict

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import route_quality_census as rqc
from route_quality_census import (
    die, parse_def, parse_tlef, parse_tlef_widths, parse_tlef_pitches,
    parse_tlef_via_rects, parse_lef_macros, parse_placed_components,
    parse_def_pins, parse_specialnet_geometry, parse_def_viarules,
    parse_guide_boxes, cell_pin_point, orient_rect, unescape,
)
from antenna_decompose import ROUTING_LAYERS

NSAMPLE = 20
SELF_INFLICTED_MIN = 0.30
IMMOVABLE_SEAL_MIN = 0.60
R_MIN_DBU = 5000      # 5 um
R_MAX_DBU = 20000     # 20 um
R_ABSENT_DBU = 10000  # 10 um fixed when hops is absent
GEOM_KINDS = (0, 1, 3)


# ---------------------------------------------------------------------------
# PW|/NW| log parsers
# ---------------------------------------------------------------------------

RE_PW_WALL = re.compile(r"^k(\d)@L([^:]+)(?::(.*))?$")


def parse_wall(tok):
    """`k<kind>@L<layer>:<owner>` | `k<kind>@L<layer>` | `-`."""
    if tok in ("", "-"):
        return None
    m = RE_PW_WALL.match(tok)
    if m is None:
        die(f"floor_spotcheck: unparseable wall {tok!r}")
    return {"kind": int(m.group(1)), "layer": m.group(2),
            "owner": m.group(3)}


def parse_pw_rows(path):
    """PW| dump log -> list of dicts; wall fields parsed to
    {kind,layer,owner} under `pinwall_w`/`pocketwall_w`."""
    rows = []
    for ln in open(path):
        s = ln.strip()
        if not s.startswith("PW|"):
            continue
        d = rqc.parse_kv(s[3:])
        d["pinwall_w"] = parse_wall(d.get("pinwall", "-"))
        d["pocketwall_w"] = parse_wall(d.get("pocketwall", "-"))
        rows.append(d)
    return rows


RE_NW = re.compile(r"NW\|\s+pin\s+(\S+)\s+(.*)$")


def parse_nw_rows(path):
    """Committed NW| census lines -> list of {pin, net, ..., class}."""
    rows = []
    for ln in open(path):
        m = RE_NW.search(ln)
        if m is None:
            continue
        kv = {"pin": m.group(1)}
        for tok in m.group(2).split():
            if "=" in tok:
                k, v = tok.split("=", 1)
                kv[k] = v
        rows.append(kv)
    return rows


def pick_samples(population):
    """population: sorted [(net,pin)] -> the 20 pre-registered
    positions floor(i*N/20), i in 0..19."""
    n = len(population)
    if n < NSAMPLE:
        die(f"floor_spotcheck: population {n} < {NSAMPLE}")
    return [population[(i * n) // NSAMPLE] for i in range(NSAMPLE)]


def analog_ok(row):
    """Default-leg `pocket_analog` rule (legs.md §L4): neg_wave*-cause
    NoPath pin with >=1 non-null wall read where every non-null read
    has kind in {0,1,3} or kind=2 with no owner."""
    if row.get("fail") != "NoPath":
        return False
    if not row.get("cause", "").startswith("neg_wave"):
        return False
    walls = [w for w in (row["pinwall_w"], row["pocketwall_w"]) if w]
    if not walls:
        return False
    for w in walls:
        if w["kind"] in GEOM_KINDS:
            continue
        if w["kind"] == 2 and w["owner"] is None:
            continue
        return False
    return True


# ---------------------------------------------------------------------------
# geometry helpers (all DBU)
# ---------------------------------------------------------------------------

def norm_rect(r):
    return (min(r[0], r[2]), min(r[1], r[3]),
            max(r[0], r[2]), max(r[1], r[3]))


def seg_rect(p, q, width_dbu):
    """Axis-aligned wire segment -> covering rect (perp width/2).
    Diagonal segs fall back to the width-expanded bbox (counted)."""
    (x1, y1), (x2, y2) = p, q
    hw = width_dbu // 2
    if y1 == y2:
        return (min(x1, x2), y1 - hw, max(x1, x2), y1 + hw)
    if x1 == x2:
        return (x1 - hw, min(y1, y2), x1 + hw, max(y1, y2))
    return (min(x1, x2) - hw, min(y1, y2) - hw,
            max(x1, x2) + hw, max(y1, y2) + hw)


def rect_isect(a, b):
    x1, y1 = max(a[0], b[0]), max(a[1], b[1])
    x2, y2 = min(a[2], b[2]), min(a[3], b[3])
    return (x1, y1, x2, y2) if x1 < x2 and y1 < y2 else None


def union_area(rects):
    """Exact union area of DBU rects — x-slab sweep with an active
    set, y-interval merge per slab."""
    rects = [r for r in rects if r[2] > r[0] and r[3] > r[1]]
    if not rects:
        return 0
    by_x1 = defaultdict(list)
    by_x2 = defaultdict(list)
    for r in rects:
        by_x1[r[0]].append(r)
        by_x2[r[2]].append(r)
    xs = sorted(set(by_x1) | set(by_x2))
    active = []
    area = 0
    ai = 0  # active list is kept sorted-free; expiry filtered per slab
    for i in range(len(xs) - 1):
        xa, xb = xs[i], xs[i + 1]
        if xb <= xa:
            continue
        active.extend(by_x1.pop(xa, ()))
        active = [r for r in active if r[2] > xa]
        iv = sorted((r[1], r[3]) for r in active if r[0] <= xa)
        h = 0
        cy = None
        for a, b in iv:
            if cy is None:
                cy, hi = a, b
            elif a <= hi:
                hi = max(hi, b)
            else:
                h += hi - cy
                cy, hi = a, b
        if cy is not None:
            h += hi - cy
        area += (xb - xa) * h
    return area


def coverage(census_rects, w_rects):
    """-> (covered_area, w_area): union area of pairwise rect
    intersections over union area of W."""
    if not w_rects:
        return 0, 0
    xs = [r[0] for r in w_rects] + [r[2] for r in w_rects]
    ys = [r[1] for r in w_rects] + [r[3] for r in w_rects]
    wb = (min(xs), min(ys), max(xs), max(ys))
    cand = [r for r in census_rects
            if r[0] <= wb[2] and r[2] >= wb[0]
            and r[1] <= wb[3] and r[3] >= wb[1]]
    its = []
    for c in cand:
        for w in w_rects:
            i = rect_isect(c, w)
            if i is not None:
                its.append(i)
    return union_area(its), union_area(w_rects)


def disc_hit(box, cx, cy, r2):
    nx = min(max(cx, box[0]), box[2])
    ny = min(max(cy, box[1]), box[3])
    return (nx - cx) ** 2 + (ny - cy) ** 2 <= r2


# ---------------------------------------------------------------------------
# per-layer census index
# ---------------------------------------------------------------------------

class FloorIndex:
    """Immovable/movable rect census per routing layer, built once.

    immovable: cell OBS + pin PORT shapes on routing layers (placed
    components x LEF, orient_rect + translate — the design_db.rs
    convention), DEF PINS port geometry, PDN SPECIALNETS.
    movable[defn]: wire segs (width-expanded), shape rects, via
    rects (VIARULE -> TLEF VIA block, via-local rects offset to the
    via point — the default-via approximation, counted).
    """

    def __init__(self, placed_path, lef_path, tlef_path, guide_path,
                 ours_def_path, oroute_def_path):
        self.comps = parse_placed_components(placed_path)
        self.pins_def = parse_def_pins(placed_path)
        self.macros = parse_lef_macros(lef_path)
        ctx = {"comps": self.comps, "pins_def": self.pins_def,
               "macros": self.macros}
        self.ctx = ctx
        tlef = parse_tlef(tlef_path)
        self.widths = parse_tlef_widths(tlef_path)
        self.pitches = parse_tlef_pitches(tlef_path)
        self.tlef_vias = parse_tlef_via_rects(tlef_path)
        self.guide = parse_guide_boxes(guide_path)
        self.defs = {}
        self.viarules = {}
        for tag, path in (("ours", ours_def_path),
                          ("oroute", oroute_def_path)):
            self.defs[tag] = parse_def(path, tlef["via_cut"],
                                       keep_geom=True)
            for k, v in parse_def_viarules(path).items():
                self.viarules.setdefault(k, v)
        for k, v in parse_def_viarules(placed_path).items():
            self.viarules.setdefault(k, v)
        self.spec = parse_specialnet_geometry(placed_path,
                                              tlef["via_cut"])
        self._imm = {}
        self._mov = {"ours": {}, "oroute": {}}
        self.diag = Counter()

    # -- via geometry ----------------------------------------------------

    def via_layer_rects(self, def_via_name, x, y):
        """-> {layer: [abs rects]} for one placed via, or {} when the
        name resolves to no VIARULE/TLEF block (counted)."""
        # Path-statement via names are VIARULE names already; DEF
        # VIAS entry names resolve through `+ VIARULE` first.
        rule = self.viarules.get(def_via_name, def_via_name)
        if rule not in self.tlef_vias:
            self.diag[f"via_unresolved:{def_via_name}"] += 1
            return {}
        out = {}
        for layer, rects in self.tlef_vias[rule].items():
            out[layer] = [(x + xl, y + yl, x + xh, y + yh)
                          for xl, yl, xh, yh in rects]
        return out

    # -- immovable --------------------------------------------------------

    def immovable(self, layer):
        if layer in self._imm:
            return self._imm[layer]
        rects = []
        for inst, (master, x, y, orient) in self.comps.items():
            mac = self.macros.get(master)
            if mac is None:
                self.diag["macro_missing"] += 1
                continue
            w, h = mac["w_dbu"], mac["h_dbu"]
            for l, r in mac["obs"]:
                if l != layer:
                    continue
                o = orient_rect(r, w, h, orient)
                rects.append((x + o[0], y + o[1], x + o[2], y + o[3]))
            for pin_rects in mac["pins"].values():
                for l, r in pin_rects:
                    if l != layer:
                        continue
                    o = orient_rect(r, w, h, orient)
                    rects.append((x + o[0], y + o[1],
                                  x + o[2], y + o[3]))
        for rec in self.pins_def.values():
            if rec["point"] is None:
                continue
            px, py = rec["point"]
            for l, r in rec["port_rects"]:
                if l != layer:
                    continue
                rects.append((px + min(r[0], r[2]),
                              py + min(r[1], r[3]),
                              px + max(r[0], r[2]),
                              py + max(r[1], r[3])))
        for l, p, q in self.spec["segs"]:
            if l == layer:
                rects.append(seg_rect(p, q, self.widths.get(l, 0)))
        for l, x1, y1, x2, y2 in self.spec["rects"]:
            if l == layer:
                rects.append((x1, y1, x2, y2))
        for _cut, x, y, vname in self.spec["vias"]:
            for rl, vrs in self.via_layer_rects(vname, x, y).items():
                if rl == layer:
                    rects.extend(vrs)
        self._imm[layer] = rects
        return rects

    # -- movable ----------------------------------------------------------

    def movable(self, layer, which):
        cache = self._mov[which]
        if layer in cache:
            return cache[layer]
        rects = []
        for _name, g in self.defs[which]["nets"].items():
            for l, p, q in g["wire_segs"]:
                if l == layer:
                    rects.append(seg_rect(p, q, self.widths.get(l, 0)))
            for l, x1, y1, x2, y2 in g["shape_rects"]:
                if l == layer:
                    rects.append((x1, y1, x2, y2))
            for _cut, x, y, vname in g["via_pts"]:
                for rl, vrs in self.via_layer_rects(vname, x, y).items():
                    if rl == layer:
                        rects.extend(vrs)
        cache[layer] = rects
        return rects

    # -- window -----------------------------------------------------------

    def window(self, net, layer, cx, cy, r_dbu):
        """Guide boxes of `net` on `layer` intersecting the pin disc —
        full boxes form W (legs.md §L4 step 2)."""
        r2 = r_dbu * r_dbu
        boxes = []
        for b in self.guide.get(net, []):
            if b[4] != layer:
                continue
            if disc_hit(b, cx, cy, r2):
                boxes.append(b[:4])
        return boxes

    def pin_point(self, label):
        """-> (x_dbu, y_dbu) | (None, reason)."""
        if "/" in label:
            inst, mterm = label.split("/", 1)
            p, why = cell_pin_point(self.ctx, inst, mterm)
            if p is None:
                return None, why
            return (round(p[0] * 1000), round(p[1] * 1000)), None
        rec = self.pins_def.get(label)
        if rec is None or rec["point"] is None:
            return None, "io_pin_missing"
        return rec["point"], None


# ---------------------------------------------------------------------------
# per-sample evaluation
# ---------------------------------------------------------------------------

def hops_of(row):
    try:
        return int(row.get("hops", "-"))
    except ValueError:
        return None


def eval_sample(idx, pitch_dbu, net, pin_label, row):
    """-> evidence dict for one sampled pin."""
    out = {"net": net, "pin": pin_label,
           "cause": row.get("cause", "-"),
           "walls": [w for w in (row["pinwall_w"], row["pocketwall_w"])
                     if w]}
    pt, why = idx.pin_point(pin_label)
    out["pin_point"] = list(pt) if pt else None
    out["pin_unresolved"] = why
    walls = out["walls"]
    layers = sorted({w["layer"] for w in walls})
    out["wall_layers"] = layers
    if pt is None or not layers:
        out["class"] = "inconclusive"
        out["reason"] = "pin_unresolved" if pt is None else "no_wall_reads"
        return out
    hops = hops_of(row)
    if hops is None:
        r_dbu = R_ABSENT_DBU
    else:
        r_dbu = min(max(hops * pitch_dbu, R_MIN_DBU), R_MAX_DBU)
    out["hops"] = hops
    out["R_dbu"] = r_dbu
    cx, cy = pt
    per_layer = {}
    for layer in layers:
        w = idx.window(net, layer, cx, cy, r_dbu)
        ent = {"guide_boxes": len(w)}
        if not w:
            ent["empty"] = True
            per_layer[layer] = ent
            continue
        imm = idx.immovable(layer)
        ia, wa = coverage(imm, w)
        ent["w_area_dbu2"] = wa
        ent["imm_area_dbu2"] = ia
        ent["imm_frac"] = round(ia / wa, 4) if wa else None
        # movable census = both DEFs' wire/via/shape rects (legs.md
        # §L4 step 3); when `oroute_through` fails the oroute half
        # contributes zero area inside W anyway.
        mov_o = idx.movable(layer, "ours")
        mov_r = idx.movable(layer, "oroute")
        ma, _ = coverage(mov_o + mov_r, w)
        ent["mov_area_dbu2"] = ma
        ent["mov_frac"] = round(ma / wa, 4) if wa else None
        ra, _ = coverage(mov_r, w)
        ent["mov_oroute_area_dbu2"] = ra
        ent["oroute_frac"] = round(ra / wa, 4) if wa else None
        ent["oroute_through"] = ra > 0
        per_layer[layer] = ent
    out["per_layer"] = per_layer
    assessed = {l: e for l, e in per_layer.items() if not e.get("empty")}
    if not assessed:
        out["class"] = "inconclusive"
        out["reason"] = "degenerate_W"
        return out
    if any(e["oroute_through"] for e in assessed.values()):
        out["class"] = "oroute_through"
        return out
    if any((e["mov_frac"] or 0) >= SELF_INFLICTED_MIN
           for e in assessed.values()):
        out["class"] = "self_inflicted"
        return out
    if all((e["imm_frac"] or 0) >= IMMOVABLE_SEAL_MIN
           for e in assessed.values()):
        out["class"] = "immovable_seal"
        return out
    out["class"] = "inconclusive"
    out["reason"] = "ambiguous"
    return out


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------

def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--sample", choices=("s4", "default"), required=True)
    ap.add_argument("--pw", required=True,
                    help="PW| dump log for the frame")
    ap.add_argument("--nw-log",
                    help="committed NW| census log (required for s4)")
    ap.add_argument("--placed-def", required=True)
    ap.add_argument("--lef", required=True)
    ap.add_argument("--tlef", required=True)
    ap.add_argument("--guide", required=True)
    ap.add_argument("--ours-def", required=True)
    ap.add_argument("--oroute-def", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--md")
    args = ap.parse_args()

    pw_rows = parse_pw_rows(args.pw)
    pw_by_key = {(r["net"], r["pin"]): r for r in pw_rows}

    if args.sample == "s4":
        if not args.nw_log:
            die("--sample s4 requires --nw-log")
        nw = [r for r in parse_nw_rows(args.nw_log)
              if r.get("class") == "pocket_geometric"]
        population = sorted({(r["net"], r["pin"]) for r in nw})
        picked = pick_samples(population)
        samples = []
        for net, pin in picked:
            row = pw_by_key.get((net, pin))
            if row is None:
                die(f"floor_spotcheck: sampled pin {net}/{pin} has no "
                    f"PW| row in {args.pw}")
            samples.append((net, pin, row))
    else:
        population = sorted({(r["net"], r["pin"]) for r in pw_rows
                             if analog_ok(r)})
        picked = pick_samples(population)
        samples = [(net, pin, pw_by_key[(net, pin)])
                   for net, pin in picked]

    idx = FloorIndex(args.placed_def, args.lef, args.tlef, args.guide,
                     args.ours_def, args.oroute_def)
    pitch_dbu = idx.pitches.get("met1")
    if pitch_dbu is None:
        die("floor_spotcheck: no met1 PITCH in TLEF")
    pitches = {k: idx.pitches[k] for k in ROUTING_LAYERS
               if k in idx.pitches}

    records = []
    counts = Counter()
    for net, pin, row in samples:
        rec = eval_sample(idx, pitch_dbu, net, pin, row)
        counts[rec["class"]] += 1
        records.append(rec)

    doc = {
        "sample": args.sample,
        "pw_log": args.pw,
        "nw_log": args.nw_log,
        "population_size": len(population),
        "sampling": "sort by (net,pin); positions floor(i*N/20), "
                    "i in 0..19",
        "track_pitch_dbu": pitch_dbu,
        "track_pitch_source": "met1 PITCH first value (TLEF), frozen",
        "pitch_table_dbu": pitches,
        "r_rule": "clamp(hops*track_pitch_dbu, 5000, 20000); "
                  "10000 when hops absent",
        "thresholds": {"self_inflicted": SELF_INFLICTED_MIN,
                       "immovable_seal": IMMOVABLE_SEAL_MIN},
        "via_model": "DEF via -> VIARULE -> TLEF VIA default rects, "
                     "via-local offsets at the via point",
        "classes": dict(sorted(counts.items())),
        "spot_frac": round(counts.get("immovable_seal", 0) / NSAMPLE, 4),
        "diagnostics": dict(sorted(idx.diag.items())),
        "samples": records,
    }
    with open(args.out, "w") as f:
        json.dump(doc, f, indent=1, sort_keys=True)
        f.write("\n")

    if args.md:
        with open(args.md, "w") as f:
            f.write(f"# floor_spotcheck — {args.sample} frame\n\n")
            f.write(f"population={len(population)} sampled={NSAMPLE} "
                    f"track_pitch={pitch_dbu}DBU "
                    f"classes={dict(sorted(counts.items()))} "
                    f"spot_frac={doc['spot_frac']}\n\n")
            f.write("| net | pin | hops | R(um) | layers | class | "
                    "imm% | mov% | oroute% |\n")
            f.write("|---|---|---|---|---|---|---|---|---|\n")
            for rec in records:
                layers = ",".join(rec.get("wall_layers", []))
                fr = []
                for l in rec.get("wall_layers", []):
                    e = rec.get("per_layer", {}).get(l, {})
                    fr.append(f"{l}:{e.get('imm_frac','-')}/"
                              f"{e.get('mov_frac','-')}/"
                              f"{e.get('oroute_frac','-')}")
                imm = ";".join(fr)
                hops = rec.get("hops")
                f.write(f"| {rec['net']} | {rec['pin']} | "
                        f"{hops if hops is not None else '-'} | "
                        f"{(rec.get('R_dbu') or 0)/1000:.0f} | "
                        f"{layers} | {rec['class']} | {imm} | |\n")
            f.write("\n")
            for rec in records:
                f.write(f"### {rec['net']} / {rec['pin']} — "
                        f"{rec['class']}\n\n")
                f.write(f"- cause={rec.get('cause')} "
                        f"hops={rec.get('hops')} "
                        f"R={rec.get('R_dbu')} "
                        f"pin_point={rec.get('pin_point')} "
                        f"unresolved={rec.get('pin_unresolved')}\n")
                for w in rec.get("walls", []):
                    f.write(f"- wall k{w['kind']}@L{w['layer']}"
                            f":{w.get('owner') or '-'}\n")
                for l, e in sorted(rec.get("per_layer", {}).items()):
                    f.write(f"- {l}: boxes={e.get('guide_boxes')} "
                            f"empty={e.get('empty', False)} "
                            f"W={e.get('w_area_dbu2')} "
                            f"imm={e.get('imm_area_dbu2')} "
                            f"({e.get('imm_frac')}) "
                            f"mov={e.get('mov_area_dbu2')} "
                            f"({e.get('mov_frac')}) "
                            f"oroute={e.get('mov_oroute_area_dbu2')} "
                            f"({e.get('oroute_frac')}) "
                            f"through={e.get('oroute_through')}\n")
                f.write("\n")
    print(f"floor_spotcheck[{args.sample}]: "
          f"population={len(population)} classes={dict(counts)} "
          f"spot_frac={doc['spot_frac']} -> {args.out}")


if __name__ == "__main__":
    main()
