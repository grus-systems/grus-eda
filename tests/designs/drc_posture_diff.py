#!/usr/bin/env python3
"""Posture-pair DRC/antenna diff for the drt s4-regression attribution.

Compares two routed-DEF postures (conventionally `default` vs the
opt-in `s4` = `--res-hist-step 4 --ripup-mode displacer`) on finding
identity, per-net geometry, and antenna violations, then classifies
each new/regressed finding by tag multiset.

Inputs (all explicit paths; missing input is a hard error):

  --default-drc / --s4-drc   `grus-eda drc --json` reports
  --default-log / --s4-log   `grus-eda drt` route logs (CLI census
                             format: `guided=`/`routed=` totals,
                             `  unrouted <name>` blocks,
                             `area_residual`/`notch_residual`/
                             `hole_residual`/`stub_outside_cover`
                             lines, `wirelength_um ours=`,
                             `via.<cut> ours=` totals; the in-test
                             probe leg prints the identical format)
  --default-def / --s4-def   routed DEFs
  --tlef                     optional TLEF for via-name -> cut-layer
                             resolution (self-check groups DEF vias
                             by cut; without it vias group by raw
                             via name and the per-cut check is
                             reported as skipped)
  --lef                      optional LEF; its `UNITS DATABASE
                             MICRONS <n>` is cross-checked against
                             the DEF `UNITS DISTANCE MICRONS <n>`
                             factors (never hardcoded)
  --eo                       optional extension-window owner census
                             (`EO|` lines from the s4 probe leg)
  --eo-def-sha256            sha256 of the DEF the EO file was
                             produced from; when it equals the
                             --s4-def sha256 the eo tag is exact
                             (`ext_window`), otherwise the owners
                             join by name only (`ext_window_proxy`)
  --out                      optional JSON sidecar (full tag
                             multiset + antenna deltas)
  --label                    report header label

Finding identity: `(rule, frozenset(nets), frozenset(bboxes))` over
`rules[].findings[]`. A finding whose key is absent from the other
posture but whose union-bbox center lies within MOVED_UM of a
same-rule counterpart (one-to-one, nearest-first, deterministic
tie-break) is `moved` — the same violation with shifted geometry.
DBU->um uses each DEF's own `UNITS DISTANCE MICRONS <n>` factor.

DEF parser approximation: per net — wire records
`NEW|+ ROUTED <layer> ( x y ) ( x y ) [more points]` contribute
Manhattan length over consecutive points (emit writes one
WireSeg per record, so the sum equals `wire_length_dbu` exactly);
via records `<layer> ( x y ) <via_name>` count as vias at zero
length; `RECT` records (self-spacing fills) count as geometry at
zero length. The summed wirelength must match the log's
`wirelength_um ours=` (x dbu_per_micron) and the summed via
counts must equal the `via.* ours=` totals — a mismatch is a
parser bug or an emit surprise and aborts the run.

routed_status per named net (first match wins): s4_only_routed /
changed_both / identical_both / lost_in_s4 / partial_both /
unrouted_both. The unrouted census comes from the `  unrouted
<name>` log lines; DEF-escaped names (`\\[` etc.) are unescaped to
join the raw names the DRC JSON emits.
"""

import argparse
import hashlib
import json
import math
import re
import sys
from collections import Counter, defaultdict

MOVED_UM = 50.0
CLUSTER_UM = 100.0


# ---------------------------------------------------------------------------
# name handling
# ---------------------------------------------------------------------------

def unescape(s):
    """DEF/log escaped name -> raw name (`u0.tmp_w\\[0\\]` -> `u0.tmp_w[0]`)."""
    return re.sub(r"\\(.)", r"\1", s)


# ---------------------------------------------------------------------------
# DRC JSON
# ---------------------------------------------------------------------------

def finding_key(rule, finding):
    nets = frozenset(finding.get("nets", []))
    bboxes = frozenset((b["xl"], b["yl"], b["xh"], b["yh"]) for b in finding["bboxes"])
    return (rule, nets, bboxes)


def parse_drc(path):
    with open(path) as f:
        d = json.load(f)
    rules = {}
    for r in d["rules"]:
        rules[r["rule"]] = {
            "family": r.get("family"),
            "layer": r.get("layer"),
            "bound": r.get("bound"),
            "candidates": r.get("candidates", 0),
            "findings": r.get("findings", []),
        }
    antenna = d.get("antenna") or {"nets": [], "violating_nets": 0, "violating_pins": 0}
    return {"rules": rules, "antenna": antenna, "runtime_ms": d.get("runtime_ms")}


def union_center_um(bbox_tuples, dbu):
    xl = min(b[0] for b in bbox_tuples)
    yl = min(b[1] for b in bbox_tuples)
    xh = max(b[2] for b in bbox_tuples)
    yh = max(b[3] for b in bbox_tuples)
    return ((xl + xh) / 2.0 / dbu, (yl + yh) / 2.0 / dbu)


# ---------------------------------------------------------------------------
# route log
# ---------------------------------------------------------------------------

RE_GUIDED = re.compile(r"^guided=(\d+) routed=(\d+) unrouted=(\d+) ")
RE_UNROUTED = re.compile(r"^  unrouted (\S+)\s*$")
RE_WIRELEN = re.compile(r"^wirelength_um ours=([0-9.]+)")
RE_VIA = re.compile(r"^via\.(\S+)\s+ours=(\d+)")
RE_RES_REGION = re.compile(
    r"^  (area|hole)_residual (\S+) (\S+) area=\d+ bound=\d+ "
    r"region=RectDbu \{ xl: (\d+), yl: (\d+), xh: (\d+), yh: (\d+) \}"
)
RE_NOTCH_RES = re.compile(
    r"^  notch_residual (\S+) (\S+) a=RectDbu \{ xl: (\d+), yl: (\d+), "
    r"xh: (\d+), yh: (\d+) \} b=RectDbu \{ xl: (\d+), yl: (\d+), "
    r"xh: (\d+), yh: (\d+) \}"
)
RE_STUB_OUT = re.compile(r"^  stub_outside_cover (\S+) (\S+)")
RE_BLOCKER_EXT = re.compile(
    r"^drt: blocker-ext window=(\d+) iter=(\d+) attach_blk=(\d+) "
    r"wave_blk=(\d+) failed=(\d+) soft_iters=(\d+)"
)
RE_ITER_PROGRESS = re.compile(r"^iter_progress=(\S+)")


def parse_log(path):
    """CLI/probe-leg route log -> census + residuals."""
    out = {
        "guided": None, "routed": None, "unrouted": None,
        "route_ms": None, "iterations": None,
        "unrouted_nets": set(),
        "unrouted_kinds": {}, "unrouted_blockers": {},
        "wirelength_um": None, "via_ours": {},
        "residuals": [], "stub_outside_cover": set(),
        "ext_windows": [], "iter_progress": None,
    }
    with open(path) as f:
        for line in f:
            line = line.rstrip("\n")
            m = RE_GUIDED.match(line)
            if m:
                out["guided"], out["routed"], out["unrouted"] = map(int, m.groups())
                mm = re.search(r"iterations=(\d+)", line)
                if mm:
                    out["iterations"] = int(mm.group(1))
                mm = re.search(r"route_ms=(\d+)", line)
                if mm:
                    out["route_ms"] = int(mm.group(1))
                continue
            m = RE_UNROUTED.match(line)
            if m:
                out["unrouted_nets"].add(unescape(m.group(1)))
                continue
            if line.startswith("unrouted_kinds "):
                for kv in line.split()[1:]:
                    k, v = kv.split("=")
                    out["unrouted_kinds"][k] = int(v)
                continue
            if line.startswith("unrouted_blockers "):
                for kv in line.split()[1:]:
                    k, v = kv.split("=")
                    out["unrouted_blockers"][k] = int(v)
                continue
            m = RE_WIRELEN.match(line)
            if m:
                out["wirelength_um"] = float(m.group(1))
                continue
            m = RE_VIA.match(line)
            if m:
                out["via_ours"][m.group(1)] = int(m.group(2))
                continue
            m = RE_RES_REGION.match(line)
            if m:
                kind = f"{m.group(1)}_residual"
                net, layer = unescape(m.group(2)), m.group(3)
                rect = tuple(int(m.group(i)) for i in range(4, 8))
                out["residuals"].append((kind, net, layer, [rect]))
                continue
            m = RE_NOTCH_RES.match(line)
            if m:
                net, layer = unescape(m.group(1)), m.group(2)
                a = tuple(int(m.group(i)) for i in range(3, 7))
                b = tuple(int(m.group(i)) for i in range(7, 11))
                out["residuals"].append(("notch_residual", net, layer, [a, b]))
                continue
            m = RE_STUB_OUT.match(line)
            if m:
                out["stub_outside_cover"].add(unescape(m.group(1)))
                continue
            m = RE_BLOCKER_EXT.match(line)
            if m:
                out["ext_windows"].append(tuple(int(g) for g in m.groups()))
                continue
            m = RE_ITER_PROGRESS.match(line)
            if m:
                out["iter_progress"] = m.group(1)
    return out


# ---------------------------------------------------------------------------
# DEF parser
# ---------------------------------------------------------------------------

RE_UNITS = re.compile(r"UNITS DISTANCE MICRONS (\d+)")
RE_NETS = re.compile(r"\nNETS \d+ ;\n(.*?)\nEND NETS", re.S)
RE_NET_START = re.compile(r"^    - (\S+)")
RE_STMT = re.compile(r"^    (?:NEW|\+ ROUTED) (\S+) (.*)$")
RE_POINT = re.compile(r"\(\s*(-?\d+)\s+(-?\d+)\s*\)")
RE_RECT = re.compile(r"RECT \(\s*(-?\d+)\s+(-?\d+)\s+(-?\d+)\s+(-?\d+)\s*\)")


def parse_def(path):
    """Routed DEF -> per-net geometry census + signatures."""
    with open(path) as f:
        text = f.read()
    m = RE_UNITS.search(text)
    if not m:
        raise SystemExit(f"{path}: no UNITS DISTANCE MICRONS record")
    dbu = int(m.group(1))
    m = RE_NETS.search(text)
    if not m:
        raise SystemExit(f"{path}: no NETS section")
    nets = {}
    cur = None
    for line in m.group(1).splitlines():
        nm = RE_NET_START.match(line)
        if nm:
            cur = unescape(nm.group(1))
            nets[cur] = {"items": [], "wire_pts": [], "vias": [], "rects": []}
            continue
        sm = RE_STMT.match(line)
        if not (sm and cur is not None):
            continue
        layer, rest = sm.group(1), sm.group(2)
        pts = RE_POINT.findall(rest)
        rm = RE_RECT.search(rest)
        if rm:
            # `<layer> ( x y ) RECT ( dx1 dy1 dx2 dy2 )` — fill record.
            x, y = int(pts[0][0]), int(pts[0][1])
            d = tuple(int(v) for v in rm.groups())
            nets[cur]["rects"].append((layer, x, y) + d)
            nets[cur]["items"].append(f"r:{layer}:{x},{y},{','.join(map(str, d))}")
        elif len(pts) >= 2:
            coords = [(int(a), int(b)) for a, b in pts]
            nets[cur]["wire_pts"].append((layer, coords))
            segs = []
            for i in range(len(coords) - 1):
                p, q = coords[i], coords[i + 1]
                lo = (min(p[0], q[0]), min(p[1], q[1]))
                hi = (max(p[0], q[0]), max(p[1], q[1]))
                segs.append(f"w:{layer}:{lo[0]},{lo[1]}-{hi[0]},{hi[1]}")
            nets[cur]["items"].extend(segs)
        elif len(pts) == 1:
            # via: `<layer> ( x y ) <via_name>`
            tail = rest[rest.rfind(")") + 1:].strip()
            toks = tail.split()
            if not toks:
                raise SystemExit(f"{path}: via stmt without name: {line!r}")
            via_name = unescape(toks[-1])
            x, y = int(pts[0][0]), int(pts[0][1])
            nets[cur]["vias"].append((layer, x, y, via_name))
            nets[cur]["items"].append(f"v:{layer}:{x},{y}:{via_name}")
        else:
            raise SystemExit(f"{path}: unparseable stmt: {line!r}")
    for name, g in nets.items():
        g["signature"] = hashlib.sha256(
            "\n".join(sorted(g["items"])).encode()
        ).hexdigest()[:16]
        wl = 0
        layer_wl = Counter()
        for layer, coords in g["wire_pts"]:
            for i in range(len(coords) - 1):
                (x1, y1), (x2, y2) = coords[i], coords[i + 1]
                ln = abs(x2 - x1) + abs(y2 - y1)
                wl += ln
                layer_wl[layer] += ln
        g["wirelength_dbu"] = wl
        g["wirelength_um"] = wl / dbu
        g["vias_total"] = len(g["vias"])
        g["layer_wl"] = dict(layer_wl)
        g["has_geom"] = bool(g["items"])
        xs, ys = [], []
        for _, coords in g["wire_pts"]:
            for x, y in coords:
                xs.append(x)
                ys.append(y)
        for _, x, y, _ in g["vias"]:
            xs.append(x)
            ys.append(y)
        for _, x, y, a, b, c, d_ in g["rects"]:
            xs += [x + a, x + c]
            ys += [y + b, y + d_]
        g["bbox"] = (min(xs), min(ys), max(xs), max(ys)) if xs else None
    return {"dbu_per_micron": dbu, "nets": nets, "path": path}


def parse_tlef_via_cuts(path):
    """TLEF VIA <name> blocks -> via_name -> cut layer name.

    CUT layers are `LAYER <n>` blocks containing `TYPE CUT`; a VIA
    block's `LAYER <n>` records name the cut plus the two routing
    layers — the cut is the one that is CUT-typed.
    """
    cut_names = set()
    via_layers = {}
    cur_via = None
    cur_layer = None
    layer_is_cut = False
    with open(path) as f:
        for line in f:
            s = line.strip()
            if cur_layer is not None:
                if s.startswith("END "):
                    if layer_is_cut:
                        cut_names.add(cur_layer)
                    cur_layer = None
                    layer_is_cut = False
                    continue
                if s.startswith("TYPE CUT"):
                    layer_is_cut = True
                continue
            if cur_via is not None:
                if s.startswith("END "):
                    cur_via = None
                    continue
                lm = re.match(r"LAYER (\S+)", s)
                if lm:
                    via_layers[cur_via].append(lm.group(1))
                continue
            mv = re.match(r"VIA (\S+)", s)
            if mv:
                cur_via = mv.group(1)
                via_layers[cur_via] = []
                continue
            ml = re.match(r"LAYER (\S+)\s*$", s)
            if ml:
                cur_layer = ml.group(1)
                layer_is_cut = False
    out = {}
    for name, layers in via_layers.items():
        cuts = [l for l in layers if l in cut_names]
        if len(cuts) == 1:
            out[name] = cuts[0]
    return out


# ---------------------------------------------------------------------------
# EO| extension-window owner census
# ---------------------------------------------------------------------------

RE_EO_OWNER = re.compile(
    r"^EO\| window=(\d+) fired_iter=(\d+) net=(\S+) attach_src=(\d) "
    r"wave_src=(\d) outcome=(\S+) commit_iter=(\d+)"
)
RE_EO_WALL = re.compile(r"^EO\| wall class=(\S+) net=(\S+)")
RE_EO_SUMMARY = re.compile(r"^EO\| summary (.*)$")


def parse_eo(path):
    owners = defaultdict(list)  # net -> [(window, fired_iter, outcome, commit_iter, attach_src, wave_src)]
    walls = Counter()
    summary = None
    with open(path) as f:
        for line in f:
            line = line.rstrip("\n")
            m = RE_EO_OWNER.match(line)
            if m:
                w, fi, net, a, ws, oc, ci = m.groups()
                owners[unescape(net)].append(
                    (int(w), int(fi), oc, int(ci), a == "1", ws == "1")
                )
                continue
            m = RE_EO_WALL.match(line)
            if m:
                walls[m.group(1)] += 1
                continue
            m = RE_EO_SUMMARY.match(line)
            if m:
                summary = m.group(1)
    return {"owners": dict(owners), "walls": dict(walls), "summary": summary}


# ---------------------------------------------------------------------------
# finding diff
# ---------------------------------------------------------------------------

def diff_findings(default_drc, s4_drc, dbu_d, dbu_s):
    """Per-rule unchanged/moved/new/resolved partition."""
    per_rule = {}
    for rule in sorted(set(default_drc["rules"]) | set(s4_drc["rules"])):
        rd = default_drc["rules"].get(rule)
        rs = s4_drc["rules"].get(rule)
        fmap_d = {}
        for f in (rd["findings"] if rd else []):
            fmap_d.setdefault(finding_key(rule, f), f)
        fmap_s = {}
        for f in (rs["findings"] if rs else []):
            fmap_s.setdefault(finding_key(rule, f), f)

        def center_of(key, dbu):
            return union_center_um(list(key[2]), dbu)

        unchanged = [k for k in fmap_s if k in fmap_d]
        used_d = set(unchanged)
        rem_s = [k for k in fmap_s if k not in fmap_d]
        cand_d = [k for k in fmap_d if k not in used_d]
        pairs = []
        for ks in rem_s:
            cs = center_of(ks, dbu_s)
            for kd in cand_d:
                if kd in used_d:
                    continue
                cd = center_of(kd, dbu_d)
                dist = math.hypot(cs[0] - cd[0], cs[1] - cd[1])
                if dist <= MOVED_UM:
                    pairs.append((dist, repr(ks), repr(kd), ks, kd))
        pairs.sort(key=lambda p: (p[0], p[1], p[2]))
        moved = []
        taken_s, taken_d = set(), set()
        for dist, _, _, ks, kd in pairs:
            if ks in taken_s or kd in taken_d:
                continue
            taken_s.add(ks)
            taken_d.add(kd)
            used_d.add(kd)
            moved.append((ks, kd, dist))
        new_keys = [k for k in rem_s if k not in taken_s]
        resolved_keys = [k for k in fmap_d if k not in used_d]
        per_rule[rule] = {
            "family": (rs or rd)["family"],
            "layer": (rs or rd)["layer"],
            "candidates_d": rd["candidates"] if rd else 0,
            "candidates_s": rs["candidates"] if rs else 0,
            "unchanged": unchanged,
            "moved": moved,
            "new": new_keys,
            "resolved": resolved_keys,
            "s4_finding": fmap_s,
            "default_finding": fmap_d,
        }
    return per_rule


# ---------------------------------------------------------------------------
# classification tags
# ---------------------------------------------------------------------------

def net_scope(finding):
    nets = set(finding.get("nets", []))
    if len(nets) <= 1:
        return "same_net" if nets else "untagged"
    return "foreign"


def routed_status(net, unr_d, unr_s, defd, defs):
    gd = net in defd["nets"] and defd["nets"][net]["has_geom"]
    gs = net in defs["nets"] and defs["nets"][net]["has_geom"]
    ud = net in unr_d
    us = net in unr_s
    if ud and gs:
        return "s4_only_routed"
    if gd and gs:
        if defd["nets"][net]["signature"] == defs["nets"][net]["signature"]:
            return "identical_both"
        return "changed_both"
    if gd and (us or not gs):
        return "lost_in_s4"
    if ud and us and gd and gs:
        return "partial_both"
    if ud and us and not gs:
        return "unrouted_both"
    return "unknown"


def classify_finding(finding, rule, layer, dbu, unr_d, unr_s, defd, defs,
                     eo_mode, eo_owners):
    """Full tag tuple for one finding."""
    nets = sorted(set(finding.get("nets", [])))
    scope = net_scope(finding)
    statuses = {n: routed_status(n, unr_d, unr_s, defd, defs) for n in nets}
    eo = {}
    for n in nets:
        if n in eo_owners:
            eo[n] = "ext_window" if eo_mode == "exact" else "ext_window_proxy"
        else:
            eo[n] = "none"
    bbs = finding.get("bboxes") or []
    if bbs:
        tuples = [(b["xl"], b["yl"], b["xh"], b["yh"]) for b in bbs]
        cx, cy = union_center_um(tuples, dbu)
        cluster = (rule, layer, int(cx // CLUSTER_UM), int(cy // CLUSTER_UM))
    else:
        cluster = (rule, layer, -1, -1)
    status_vals = set(statuses.values())
    eo_vals = set(eo.values())
    if scope == "same_net":
        primary = "same_net"
    elif eo_vals & {"ext_window", "ext_window_proxy"}:
        primary = "ext_window"
    elif "s4_only_routed" in status_vals:
        primary = "s4_only_routed"
    elif "changed_both" in status_vals:
        primary = "changed_both"
    elif "identical_both" in status_vals:
        primary = "identical_both"
    elif "partial_both" in status_vals:
        primary = "partial_both"
    elif "lost_in_s4" in status_vals:
        primary = "lost_in_s4"
    elif "unrouted_both" in status_vals:
        primary = "unrouted_both"
    elif not nets:
        primary = "untagged"
    else:
        primary = "unknown"
    return {
        "net_scope": scope,
        "nets": nets,
        "routed_status": statuses,
        "eo_member": eo,
        "eo_count": sum(1 for v in eo.values() if v != "none"),
        "cluster": cluster,
        "primary": primary,
    }


# ---------------------------------------------------------------------------
# antenna
# ---------------------------------------------------------------------------

def antenna_violations(ant):
    """net -> {cells: set((pin, layer, ratio)), violating: bool}."""
    per_net = {}
    for n in ant.get("nets", []):
        cells = set()
        net_viol = False
        for p in n.get("pins", []):
            for lay in p.get("layers", []):
                for ratio in ("par", "car", "psr", "csr"):
                    cell = lay.get(ratio)
                    if cell and cell.get("violated"):
                        cells.add((p["pin"], lay["layer"], ratio))
            if p.get("violated"):
                net_viol = True
        if cells:
            net_viol = True
        per_net[n["net"]] = {"cells": cells, "violating": net_viol}
    return per_net


def antenna_diff(d_ant, s_ant):
    dv = antenna_violations(d_ant)
    sv = antenna_violations(s_ant)
    d_viol = {n for n, v in dv.items() if v["violating"]}
    s_viol = {n for n, v in sv.items() if v["violating"]}
    return {
        "d_violating": d_viol,
        "s_violating": s_viol,
        "new_violating": sorted(s_viol - d_viol),
        "resolved_violating": sorted(d_viol - s_viol),
        "persisting": sorted(d_viol & s_viol),
        "d_cells": dv,
        "s_cells": sv,
    }


def cell_type(pin_label):
    m = re.search(r"\(([^()]+)\)\s*$", pin_label)
    return m.group(1) if m else "?"


# ---------------------------------------------------------------------------
# report
# ---------------------------------------------------------------------------

def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--default-drc", required=True)
    ap.add_argument("--s4-drc", required=True)
    ap.add_argument("--default-log", required=True)
    ap.add_argument("--s4-log", required=True)
    ap.add_argument("--default-def", required=True)
    ap.add_argument("--s4-def", required=True)
    ap.add_argument("--tlef")
    ap.add_argument("--lef")
    ap.add_argument("--eo")
    ap.add_argument("--eo-def-sha256")
    ap.add_argument("--out")
    ap.add_argument("--label", default="posture diff")
    args = ap.parse_args()

    d_drc = parse_drc(args.default_drc)
    s_drc = parse_drc(args.s4_drc)
    d_log = parse_log(args.default_log)
    s_log = parse_log(args.s4_log)
    defd = parse_def(args.default_def)
    defs = parse_def(args.s4_def)

    if defd["dbu_per_micron"] != defs["dbu_per_micron"]:
        raise SystemExit(
            f"dbu_per_micron mismatch: default={defd['dbu_per_micron']} "
            f"s4={defs['dbu_per_micron']}"
        )
    dbu = defd["dbu_per_micron"]

    # ---- DEF self-checks ----
    problems = []
    cut_map = parse_tlef_via_cuts(args.tlef) if args.tlef else {}
    for tag, lg, df in (("default", d_log, defd), ("s4", s_log, defs)):
        with_geom = sum(1 for g in df["nets"].values() if g["has_geom"])
        df["_with_geom"] = with_geom
        if lg["routed"] is not None and with_geom != lg["routed"]:
            problems.append(
                f"{tag}: DEF nets-with-geometry {with_geom} != log routed= {lg['routed']}"
            )
        wl_dbu = sum(g["wirelength_dbu"] for g in df["nets"].values())
        df["_wl_um_total"] = wl_dbu / df["dbu_per_micron"]
        if lg["wirelength_um"] is not None:
            diff = abs(df["_wl_um_total"] - lg["wirelength_um"])
            rel = diff / max(lg["wirelength_um"], 1e-9)
            if rel > 0.001:
                problems.append(
                    f"{tag}: DEF wirelength {df['_wl_um_total']:.3f}um vs log "
                    f"{lg['wirelength_um']:.3f}um (rel {rel:.4%})"
                )
        # vias: group by cut (tlef) or raw name; compare to log via.* ours=
        via_by_cut = Counter()
        unmapped = Counter()
        for g in df["nets"].values():
            for _, _, _, vn in g["vias"]:
                cut = cut_map.get(vn)
                if cut is None:
                    unmapped[vn] += 1
                else:
                    via_by_cut[cut] += 1
        df["_via_by_cut"] = via_by_cut
        df["_via_unmapped"] = unmapped
        log_via = lg["via_ours"]
        via_total_def = sum(via_by_cut.values()) + sum(unmapped.values())
        via_total_log = sum(log_via.values())
        if log_via and via_total_def != via_total_log:
            problems.append(
                f"{tag}: DEF via total {via_total_def} != log via.* sum {via_total_log}"
            )
        for cut, cnt in sorted(via_by_cut.items()):
            want = log_via.get(cut)
            if want is not None and want != cnt:
                problems.append(f"{tag}: via {cut} def={cnt} log={want}")
        if unmapped:
            problems.append(
                f"{tag}: {sum(unmapped.values())} vias with names unmapped by TLEF: "
                f"{dict(unmapped)}"
            )
    if problems:
        for p in problems:
            print(f"SELF-CHECK FAIL: {p}", file=sys.stderr)
        raise SystemExit(1)

    # ---- EO mode ----
    eo_owners = set()
    eo_mode = "none"
    eo_info = None
    if args.eo:
        eo_info = parse_eo(args.eo)
        eo_owners = set(eo_info["owners"])
        s4_sha = sha256_file(args.s4_def)
        eo_mode = "exact" if args.eo_def_sha256 == s4_sha else "proxy"

    # ---- finding diff ----
    per_rule = diff_findings(d_drc, s_drc, defd["dbu_per_micron"], defs["dbu_per_micron"])

    kw = dict(
        dbu=dbu, unr_d=d_log["unrouted_nets"], unr_s=s_log["unrouted_nets"],
        defd=defd, defs=defs, eo_mode=eo_mode, eo_owners=eo_owners,
    )
    classified = {"new": {}, "moved": {}, "resolved": {}}
    for rule, rd in per_rule.items():
        layer = rd["layer"] or ""
        for k in rd["new"]:
            f = dict(rd["s4_finding"][k])
            classified["new"][(rule, k)] = classify_finding(f, rule, layer, **kw)
        for ks, kd, dist in rd["moved"]:
            f = dict(rd["s4_finding"][ks])
            t = classify_finding(f, rule, layer, **kw)
            t["moved_from_dist_um"] = dist
            classified["moved"][(rule, ks)] = t
        for k in rd["resolved"]:
            f = dict(rd["default_finding"][k])
            classified["resolved"][(rule, k)] = classify_finding(f, rule, layer, **kw)

    ant = antenna_diff(d_drc["antenna"], s_drc["antenna"])

    def net_delta(name):
        gd = defd["nets"].get(name)
        gs = defs["nets"].get(name)
        return {
            "d_wl_um": gd["wirelength_um"] if gd else 0.0,
            "s_wl_um": gs["wirelength_um"] if gs else 0.0,
            "d_vias": gd["vias_total"] if gd else 0,
            "s_vias": gs["vias_total"] if gs else 0,
            "d_sig": gd["signature"] if gd else None,
            "s_sig": gs["signature"] if gs else None,
            "status": routed_status(
                name, d_log["unrouted_nets"], s_log["unrouted_nets"], defd, defs
            ),
            "eo": ("ext_window" if eo_mode == "exact" else "ext_window_proxy")
            if name in eo_owners else "none",
        }

    # ---- report ----
    out = []
    w = out.append
    w(f"== {args.label} ==")
    w(f"default_drc={args.default_drc}")
    w(f"s4_drc={args.s4_drc}")
    w(f"default_log={args.default_log}")
    w(f"s4_log={args.s4_log}")
    w(f"default_def={args.default_def} sha256={sha256_file(args.default_def)}")
    w(f"s4_def={args.s4_def} sha256={sha256_file(args.s4_def)}")
    w(f"dbu_per_micron={dbu}")
    if args.lef:
        with open(args.lef) as f:
            lm = re.search(r"UNITS DATABASE MICRONS (\d+)", f.read())
        if lm:
            w(f"lef units microns={lm.group(1)}")
    w("")
    w("-- DEF self-check --")
    for tag, lg, df in (("default", d_log, defd), ("s4", s_log, defs)):
        w(
            f"  {tag}: nets={len(df['nets'])} with_geometry={df['_with_geom']} "
            f"log guided={lg['guided']} routed={lg['routed']} unrouted={lg['unrouted']}"
        )
        w(
            f"       wirelength_um def={df['_wl_um_total']:.3f} "
            f"log={lg['wirelength_um']}"
        )
        w(f"       via_by_cut={dict(sorted(df['_via_by_cut'].items()))} "
          f"unmapped={dict(df['_via_unmapped']) if df['_via_unmapped'] else '{}'}")
        w(f"       log via_ours={lg['via_ours']}")
    w("")

    w("-- route census --")
    for tag, lg in (("default", d_log), ("s4", s_log)):
        w(
            f"  {tag}: guided={lg['guided']} routed={lg['routed']} "
            f"unrouted={lg['unrouted']} iterations={lg['iterations']} "
            f"route_ms={lg['route_ms']} iter_progress={lg['iter_progress']}"
        )
        w(f"       unrouted_kinds={lg['unrouted_kinds']} blockers={lg['unrouted_blockers']}")
        for win in lg["ext_windows"]:
            w(
                f"       blocker-ext window={win[0]} iter={win[1]} "
                f"attach_blk={win[2]} wave_blk={win[3]} failed={win[4]}"
            )
    w("")

    w("-- extension-window owners (EO|) --")
    if eo_info is None:
        w("  (no --eo file: ext_window tags all 'none' — window attribution pending)")
    else:
        w(f"  eo_mode={eo_mode} owners={len(eo_owners)}")
        if eo_info["summary"]:
            w(f"  summary: {eo_info['summary']}")
        oc = Counter()
        for recs in eo_info["owners"].values():
            for _, _, outcome, _, _, _ in recs:
                oc[outcome] += 1
        w(f"  owner-window outcomes: {dict(oc)}")
        w(f"  surviving_walls: {dict(eo_info['walls'])}")
    w("")

    w("-- per-rule finding diff (default -> s4) --")
    w(
        f"  {'rule':10s} {'family':9s} {'layer':5s} {'cand_d':>7s} {'cand_s':>7s} "
        f"{'same':>5s} {'movd':>5s} {'new':>4s} {'rsld':>4s}"
    )
    tot = Counter()
    for rule, rd in per_rule.items():
        nu, nm = len(rd["unchanged"]), len(rd["moved"])
        nn, nr = len(rd["new"]), len(rd["resolved"])
        tot.update({"same": nu, "movd": nm, "new": nn, "rsld": nr})
        if nu or nm or nn or nr or rd["candidates_d"] != rd["candidates_s"]:
            w(
                f"  {rule:10s} {str(rd['family']):9s} {str(rd['layer']):5s} "
                f"{rd['candidates_d']:7d} {rd['candidates_s']:7d} "
                f"{nu:5d} {nm:5d} {nn:4d} {nr:4d}"
            )
    w(
        f"  {'TOTAL':10s} {'':9s} {'':5s} {'':7s} {'':7s} "
        f"{tot['same']:5d} {tot['movd']:5d} {tot['new']:4d} {tot['rsld']:4d}"
    )
    w("")
    w("-- candidates delta (rules with nonzero delta) --")
    for rule, rd in per_rule.items():
        if rd["candidates_d"] != rd["candidates_s"]:
            w(
                f"  {rule:10s} {rd['family']} {rd['layer']}: "
                f"{rd['candidates_d']} -> {rd['candidates_s']} "
                f"({rd['candidates_s'] - rd['candidates_d']:+d})"
            )
    w("")

    for side in ("new", "moved", "resolved"):
        items = classified[side]
        if not items:
            continue
        w(f"-- {side} findings: tag counts ({len(items)}) --")
        w(f"  net_scope: {dict(Counter(t['net_scope'] for t in items.values()))}")
        w(f"  primary:   {dict(Counter(t['primary'] for t in items.values()))}")
        rs_c = Counter()
        eo_c = Counter()
        for t in items.values():
            for s in set(t["routed_status"].values()):
                rs_c[s] += 1
            for v in set(t["eo_member"].values()):
                if v != "none":
                    eo_c[v] += 1
        w(f"  routed_status(any-net): {dict(rs_c)}")
        w(f"  eo_member(any-net):      {dict(eo_c)}")
        net_st = Counter()
        for t in items.values():
            for s in t["routed_status"].values():
                net_st[s] += 1
        w(f"  routed_status(per-net):  {dict(net_st)}")
        cl = Counter(t["cluster"] for t in items.values())
        w("  top clusters (rule,layer,bx,by): count")
        for c, n in cl.most_common(10):
            w(f"    {c}: {n}")
        w("")

    w("-- new findings detail --")
    for rule, rd in per_rule.items():
        for k in rd["new"]:
            t = classified["new"][(rule, k)]
            f = rd["s4_finding"][k]
            nets = ",".join(sorted(set(f.get("nets", [])))) or "-"
            w(
                f"  {rule} nets=[{nets}] primary={t['primary']} "
                f"scope={t['net_scope']} statuses={t['routed_status']} "
                f"eo={t['eo_member']} cluster={t['cluster']}"
            )
            for b in f["bboxes"]:
                w(f"      bbox dbu=({b['xl']},{b['yl']})-({b['xh']},{b['yh']})")
    w("")

    if classified["moved"]:
        w("-- moved findings detail --")
        for rule, rd in per_rule.items():
            for ks, kd, dist in rd["moved"]:
                t = classified["moved"][(rule, ks)]
                f = rd["s4_finding"][ks]
                nets = ",".join(sorted(set(f.get("nets", [])))) or "-"
                w(
                    f"  {rule} nets=[{nets}] dist={dist:.1f}um "
                    f"primary={t['primary']} statuses={t['routed_status']} "
                    f"eo={t['eo_member']}"
                )
        w("")

    if classified["resolved"]:
        w("-- resolved findings detail --")
        for rule, rd in per_rule.items():
            for k in rd["resolved"]:
                t = classified["resolved"][(rule, k)]
                f = rd["default_finding"][k]
                nets = ",".join(sorted(set(f.get("nets", [])))) or "-"
                w(
                    f"  {rule} nets=[{nets}] primary={t['primary']} "
                    f"statuses={t['routed_status']} eo={t['eo_member']}"
                )
        w("")

    w("-- antenna --")
    d_ant, s_ant = d_drc["antenna"], s_drc["antenna"]
    w(
        f"  violating nets {d_ant.get('violating_nets')} -> {s_ant.get('violating_nets')} "
        f"(new={len(ant['new_violating'])} resolved={len(ant['resolved_violating'])} "
        f"persisting={len(ant['persisting'])})"
    )
    w(f"  violating pins {d_ant.get('violating_pins')} -> {s_ant.get('violating_pins')}")

    def cell_counts(ant_obj):
        per_layer = Counter()
        per_ratio = Counter()
        for n in ant_obj.get("nets", []):
            for p in n.get("pins", []):
                for lay in p.get("layers", []):
                    for ratio in ("par", "car", "psr", "csr"):
                        c = lay.get(ratio)
                        if c and c.get("violated"):
                            per_layer[lay["layer"]] += 1
                            per_ratio[ratio] += 1
        return per_layer, per_ratio

    dl, dr = cell_counts(d_ant)
    sl, sr = cell_counts(s_ant)
    w("  violated cells per layer d->s4:")
    for layer in sorted(set(dl) | set(sl)):
        w(f"    {layer}: {dl.get(layer, 0)} -> {sl.get(layer, 0)} ({sl.get(layer, 0) - dl.get(layer, 0):+d})")
    w("  violated cells per ratio d->s4:")
    for ratio in ("par", "car", "psr", "csr"):
        w(f"    {ratio}: {dr.get(ratio, 0)} -> {sr.get(ratio, 0)} ({sr.get(ratio, 0) - dr.get(ratio, 0):+d})")
    # persisting nets whose violated-cell set changed
    changed_persist = 0
    for net in ant["persisting"]:
        dc = ant["d_cells"].get(net, {}).get("cells", set())
        sc = ant["s_cells"].get(net, {}).get("cells", set())
        if dc != sc:
            changed_persist += 1
    w(f"  persisting nets with changed violation cells: {changed_persist}")
    w("")
    w(f"-- new antenna-violating nets ({len(ant['new_violating'])}) --")
    for net in ant["new_violating"]:
        d_cells = ant["d_cells"].get(net, {}).get("cells", set())
        s_cells = ant["s_cells"].get(net, {}).get("cells", set())
        new_cells = sorted(s_cells - d_cells)
        nd = net_delta(net)
        w(
            f"  {net} status={nd['status']} eo={nd['eo']} "
            f"dwl={nd['d_wl_um']:.1f} swl={nd['s_wl_um']:.1f} "
            f"(d{nd['d_vias']}->s{nd['s_vias']} vias) new_cells={len(new_cells)}"
        )
        for pin, layer, ratio in new_cells[:20]:
            w(f"      {pin} [{cell_type(pin)}] {layer}/{ratio}")
        if len(new_cells) > 20:
            w(f"      ... +{len(new_cells) - 20} more")
    w("")

    w("-- residual co-location (s4 log) --")
    res = s_log["residuals"]
    w(f"  residual records: {len(res)}")
    area_new = [
        (rule, k)
        for rule, rd in per_rule.items()
        if rd["family"] == "area"
        for k in rd["new"]
    ]
    coloc = 0
    coloc_nets = Counter()
    for rule, k in area_new:
        f = per_rule[rule]["s4_finding"][k]
        layer = per_rule[rule]["layer"]
        hit = False
        for kind, rnet, rlayer, rects in res:
            if rlayer != layer:
                continue
            for b in f["bboxes"]:
                bt = (b["xl"], b["yl"], b["xh"], b["yh"])
                for r in rects:
                    ox = not (bt[2] < r[0] or bt[0] > r[2])
                    oy = not (bt[3] < r[1] or bt[1] > r[3])
                    if ox and oy:
                        hit = True
                        coloc_nets[rnet] += 1
        if hit:
            coloc += 1
    w(
        f"  new area findings: {len(area_new)}, co-located with a logged "
        f"residual region (same layer, bbox overlap): {coloc}"
    )
    for n, c in coloc_nets.most_common(10):
        w(f"    residual net {n}: {c} co-located findings")
    w("")

    report = "\n".join(out) + "\n"
    sys.stdout.write(report)

    if args.out:
        sidecar = {
            "label": args.label,
            "inputs": {k: v for k, v in vars(args).items() if k != "out"},
            "def_sha256": {
                "default": sha256_file(args.default_def),
                "s4": sha256_file(args.s4_def),
            },
            "census": {
                tag: {k: v for k, v in lg.items() if k != "unrouted_nets"}
                for tag, lg in (("default", d_log), ("s4", s_log))
            },
            "unrouted_counts": {
                "default": len(d_log["unrouted_nets"]),
                "s4": len(s_log["unrouted_nets"]),
            },
            "eo": {
                "mode": eo_mode,
                "owners": eo_info["owners"] if eo_info else {},
                "walls": eo_info["walls"] if eo_info else {},
                "summary": eo_info["summary"] if eo_info else None,
            },
            "per_rule": {
                rule: {
                    "family": rd["family"], "layer": rd["layer"],
                    "candidates_d": rd["candidates_d"],
                    "candidates_s": rd["candidates_s"],
                    "n_unchanged": len(rd["unchanged"]),
                    "n_moved": len(rd["moved"]),
                    "n_new": len(rd["new"]),
                    "n_resolved": len(rd["resolved"]),
                }
                for rule, rd in per_rule.items()
            },
            "classified": {
                side: {repr(k): v for k, v in items.items()}
                for side, items in classified.items()
            },
            "antenna": {
                "d_violating_nets": sorted(ant["d_violating"]),
                "s_violating_nets": sorted(ant["s_violating"]),
                "new_violating": ant["new_violating"],
                "resolved_violating": ant["resolved_violating"],
                "persisting": ant["persisting"],
                "new_violating_detail": {
                    n: net_delta(n) for n in ant["new_violating"]
                },
            },
        }
        with open(args.out, "w") as f:
            json.dump(sidecar, f, indent=1, default=str)


if __name__ == "__main__":
    main()
