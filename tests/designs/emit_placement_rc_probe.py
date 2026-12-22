#!/usr/bin/env python3
"""emit_placement_rc_probe — placement-stage parasitics vs routed extraction.

placement-rc-model step 1: measure whether the guide-rc-model two-error
cap composition (sparse wire over-charged by the isolated-wire formula,
dense regions under-charged for lack of coupling) exists in
`estimate_placement_parasitics`'s PD-tree cap model. Host-only: the
release `grus-eda` binary produces the placement SPEF and runs STA;
all SPEF/DEF parsing is stdlib Python reusing the committed
`emit_guide_optimism_probe` helpers by import (that module is
main-guarded and import side-effect free; it is NOT modified).

Phases:

  spef <design>   run `grus-eda sta --parasitics placement --spef-out`
                  on <design>.placed.def -> runs/placement-rc-probe/
                  <design>.placement.spef (per-design runs/ dir is
                  gitignored).
  join <design>   per-net `*D_NET` cap join placement-vs-routed SPEF,
                  stratified by net class / fanout bucket / routed-cap
                  decile -> per_net.<design>.<label>.jsonl +
                  summary.<design>.<label>.json under the same dir.
  sta  <design>   our STA twice on the same DEF/SDC — `--parasitics
                  placement` vs `--spef <routed>` — and diff per-endpoint
                  slack. Isolates the parasitic surface with our engine
                  on both sides -> sta.<design>.<label>.json.

Routed ground truth per design (the `*.routed.spef` files are NOT this —
they are OpenROAD's own `estimate_parasitics -placement` output, the
reference *placement estimate*):

  gcd       tests/designs/gcd/gcd.rcx.spef        (committed; OpenRCX
             extract_parasitics on the pre-CTS routed DEF)
  picorv32  tests/designs/picorv32/picorv32.rcx.spef (gitignored;
             regenerate via tests/designs/picorv32/generate_ref.sh)
  jpeg      <worktree>/tests/designs/jpeg/runs/guide-accuracy-probe/
             surfaces/jpeg/<ours|ref>/routed/routed.parasitics.spef
             (post-CTS OpenRCX surfaces from the guide-accuracy probe;
             --surface ours|ref, default ours; regenerate via
             tests/designs/jpeg/guide_accuracy_probe.sh artifacts
             guide-spef surfaces inside the LibreLane container)

Net class: `clock` iff the unescaped net name is a `create_clock`
`get_ports` target or starts with `clknet_` (the CTS tree-net prefix
both our CTS and OpenROAD ccopt emit). Pre-CTS designs (gcd, picorv32)
have exactly the `clk` port net; jpeg's routed surfaces are post-CTS
and carry ~600 `clknet_*` nets that have no placement-side counterpart —
the class totals (all nets per side) carry that comparison, the
name-joined per-net table does not pretend the netlists match.

Usage:
    emit_placement_rc_probe.py spef gcd
    emit_placement_rc_probe.py join jpeg --surface ours
    emit_placement_rc_probe.py sta  picorv32
"""

from __future__ import annotations

import argparse
import bisect
import hashlib
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent          # tests/designs
REPO_ROOT = HERE.parents[1]                       # repo root
sys.path.insert(0, str(HERE / "jpeg"))

import emit_guide_optimism_probe as optimism      # noqa: E402

PDK_ROOT_DIR = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
SC_DIR = PDK_ROOT_DIR / "sky130A" / "libs.ref" / "sky130_fd_sc_hd"
PDK_LIB = SC_DIR / "lib" / "sky130_fd_sc_hd__tt_025C_1v80.lib"
PDK_TLEF = SC_DIR / "techlef" / "sky130_fd_sc_hd__nom.tlef"
PDK_LEF = SC_DIR / "lef" / "sky130_fd_sc_hd.lef"

GRUS = REPO_ROOT / "target" / "release" / "grus-eda"

# Sibling worktrees live next to this one under .kurena/wt/ (or wherever
# the checkout layout puts them); the jpeg routed surfaces were produced
# by the guide-accuracy-probe run and are consumed hash-verified by path.
JPEG_SURFACE_GLOB = (
    "tests/designs/jpeg/runs/guide-accuracy-probe/surfaces/jpeg"
    "/{surface}/routed/routed.parasitics.spef"
)


def design_dir(design: str) -> Path:
    d = HERE / design
    if not d.is_dir():
        raise SystemExit(f"unknown design {design!r}: no {d}")
    return d


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def file_stamp(path: Path) -> dict:
    return {
        "path": str(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def runs_dir(design: str) -> Path:
    d = design_dir(design) / "runs" / "placement-rc-probe"
    d.mkdir(parents=True, exist_ok=True)
    return d


def require_inputs(design: str) -> tuple[Path, Path]:
    d = design_dir(design)
    placed, sdc = d / f"{design}.placed.def", d / f"{design}.sdc"
    for p, hint in (
        (placed, f"tests/designs/{design}/generate_ref.sh"),
        (sdc, f"tests/designs/{design}/generate_ref.sh"),
    ):
        if not p.is_file():
            raise SystemExit(
                f"missing {p} — regenerate via {hint} "
                "(placed DEF / SDC are gitignored for some designs)"
            )
    return placed, sdc


def default_routed(design: str, surface: str) -> Path:
    if design == "jpeg":
        # This worktree first, then sibling worktrees in sorted order —
        # the surfaces are hash-stable probe artifacts, any copy is the
        # same bytes.
        candidates = []
        own = REPO_ROOT / JPEG_SURFACE_GLOB.format(surface=surface)
        if own.is_file():
            candidates.append(own)
        for root in sorted(REPO_ROOT.parent.glob("*")):
            p = root / JPEG_SURFACE_GLOB.format(surface=surface)
            if p.is_file() and p != own:
                candidates.append(p)
        if not candidates:
            raise SystemExit(
                f"no jpeg routed surface {surface!r} found under "
                f"{REPO_ROOT.parent}/*/ — regenerate via "
                "tests/designs/jpeg/guide_accuracy_probe.sh artifacts "
                "guide-spef surfaces (LibreLane container)"
            )
        return candidates[0]
    if design == "gcd":
        return HERE / "gcd" / "gcd.rcx.spef"
    if design == "picorv32":
        return HERE / "picorv32" / "picorv32.rcx.spef"
    raise SystemExit(f"no default routed SPEF for design {design!r}; pass --routed")


def resolve_routed(design: str, args) -> tuple[Path, str]:
    if args.routed:
        p = Path(args.routed)
        if not p.is_file():
            raise SystemExit(f"--routed {p} does not exist")
        return p, args.label or p.stem
    surface = getattr(args, "surface", None) or "ours"
    p = default_routed(design, surface)
    return p, args.label or (surface if design == "jpeg" else "rcx")


# ---------------------------------------------------------------------------
# spef phase
# ---------------------------------------------------------------------------


def cmd_spef(design: str) -> int:
    placed, sdc = require_inputs(design)
    for p in (PDK_LIB, PDK_TLEF, PDK_LEF):
        if not p.is_file():
            raise SystemExit(
                f"missing PDK file {p} (set PDK_ROOT or install "
                "sky130A into ~/.ciel)"
            )
    if not GRUS.is_file():
        raise SystemExit(
            f"missing {GRUS} — run `cargo build --release -p grus-eda` first"
        )
    out = runs_dir(design) / f"{design}.placement.spef"
    t0 = time.monotonic()
    proc = subprocess.run(
        [
            str(GRUS), "sta",
            "--lib", str(PDK_LIB), "--tlef", str(PDK_TLEF), "--lef", str(PDK_LEF),
            "--def", str(placed), "--sdc", str(sdc),
            "--parasitics", "placement",
            "--spef-out", str(out),
        ],
        capture_output=True, text=True,
    )
    elapsed = time.monotonic() - t0
    sys.stdout.write(proc.stdout)
    sys.stderr.write(proc.stderr)
    if proc.returncode != 0:
        raise SystemExit(f"grus-eda sta failed ({proc.returncode}) for {design}")
    print(f"spef {design}: wrote {out} in {elapsed:.1f}s")
    return 0


# ---------------------------------------------------------------------------
# join phase
# ---------------------------------------------------------------------------


def clock_port_names(sdc_path: Path) -> set:
    """`create_clock ... [get_ports X]` targets -> {X}; falls back to
    {'clk'} when the SDC has no create_clock (all current designs name
    the clock port `clk`)."""
    names = set()
    for line in sdc_path.read_text(errors="replace").splitlines():
        if "create_clock" not in line:
            continue
        for m in re.finditer(r"get_ports\s+([^\s\]]+)", line):
            names.add(optimism.unescape_guide_name(m.group(1)))
    return names or {"clk"}


def is_clock_name(name: str, clock_ports: set) -> bool:
    return name in clock_ports or name.startswith("clknet_")


def parse_placed_def_fanout(def_path: Path) -> dict:
    """Placed DEF NETS section -> {unescaped net name: pin-group count}.
    Reuses the probe's nets_entries/_split_decl_stmt/_decl_pins verbatim;
    on a placed DEF every net entry is decl text (`+ USE`/`+ NET`/
    `+ DIRECTION` are not routing-statement keywords), so the whole
    record feeds _decl_pins — the same (driver + sinks + PIN groups)
    count convention the optimism probe documents."""
    text = def_path.read_text(errors="replace")
    out = {}
    for entry in optimism.nets_entries(text):
        raw_name = entry.split()[0]
        name = optimism.unescape_guide_name(raw_name)
        decl_text, _stmt = optimism._split_decl_stmt(entry)
        fanout, _insts = optimism._decl_pins(decl_text)
        out[name] = fanout
    return out


def spef_cap_map(path: Path, chain: str, stage: str) -> dict:
    rec = optimism.parse_spef(path, chain, stage)
    if rec["parse_status"] != "ok":
        raise SystemExit(
            f"parse_spef {path}: {rec['parse_status']} {rec.get('error')}"
        )
    out = {}
    for net in rec["nets"]:
        if net["name"] is None or net["cap_pf"] is None:
            continue
        out[net["name"]] = net["cap_pf"]
    return out


def _bucket_dists(records, value_fn):
    keys = {
        "all": records,
        "by_class": {
            "signal": [r for r in records if r.get("net_class") != "clock"],
            "clock": [r for r in records if r.get("net_class") == "clock"],
        },
        "by_fanout": {},
        "by_routed_cap_decile": {},
    }
    fanouts = sorted({r.get("fanout_bucket", "unknown") for r in records})
    for b in fanouts:
        keys["by_fanout"][b] = [r for r in records
                                if r.get("fanout_bucket", "unknown") == b]
    deciles = sorted({r.get("routed_cap_decile") for r in records
                      if r.get("routed_cap_decile") is not None})
    for d in deciles:
        keys["by_routed_cap_decile"][str(d)] = [
            r for r in records if r.get("routed_cap_decile") == d]
    return {
        "all": optimism._dist([value_fn(r) for r in keys["all"]]),
        "by_class": {c: optimism._dist([value_fn(r) for r in rs])
                     for c, rs in keys["by_class"].items()},
        "by_fanout": {b: optimism._dist([value_fn(r) for r in rs])
                      for b, rs in keys["by_fanout"].items()},
        "by_routed_cap_decile": {
            d: optimism._dist([value_fn(r) for r in rs])
            for d, rs in keys["by_routed_cap_decile"].items()},
    }


def cmd_join(design: str, args) -> int:
    placed, sdc = require_inputs(design)
    routed, label = resolve_routed(design, args)
    out_dir = runs_dir(design)
    placement_spef = out_dir / f"{design}.placement.spef"
    if not placement_spef.is_file():
        raise SystemExit(
            f"missing {placement_spef} — run `emit_placement_rc_probe.py "
            f"spef {design}` first"
        )
    if not routed.is_file():
        raise SystemExit(f"routed SPEF {routed} does not exist")

    t0 = time.monotonic()
    placement = spef_cap_map(placement_spef, design, "placement")
    routed_caps = spef_cap_map(routed, design, "routed")
    def_fanout = parse_placed_def_fanout(placed)
    clock_ports = clock_port_names(sdc)

    joined_names = sorted(set(placement) & set(routed_caps))
    # Routed-cap decile edges over joined nets (size proxy).
    sorted_routed = sorted(routed_caps[n] for n in joined_names)
    n_joined = len(sorted_routed)

    def decile(cap):
        # Equal-count deciles by rank: decile of the first position whose
        # sorted value is >= cap.
        lo = bisect.bisect_left(sorted_routed, cap)
        return min(9, (lo * 10) // max(1, n_joined))

    records = []
    for name in joined_names:
        pc, rc = placement[name], routed_caps[name]
        fanout = def_fanout.get(name)
        ratio = (rc / pc) if pc > 0 else None
        records.append({
            "name": name,
            "net_class": "clock" if is_clock_name(name, clock_ports) else "signal",
            "cap_placement_pf": pc,
            "cap_routed_pf": rc,
            "cap_ratio": ratio,
            "fanout_pins": fanout,
            "fanout_bucket": optimism.fanout_bucket(fanout),
            "routed_cap_decile": decile(rc),
        })

    jsonl_path = out_dir / f"per_net.{design}.{label}.jsonl"
    with open(jsonl_path, "w") as f:
        for r in records:
            f.write(json.dumps(r, sort_keys=True) + "\n")

    def class_of(name):
        return "clock" if is_clock_name(name, clock_ports) else "signal"

    def totals(cap_map):
        t = {"all": 0.0, "clock": 0.0, "signal": 0.0}
        for name, cap in cap_map.items():
            t["all"] += cap
            t[class_of(name)] += cap
        return t

    ptot, rtot = totals(placement), totals(routed_caps)
    # Joined-only totals (apples-to-apples name join).
    jplace = sum(placement[n] for n in joined_names)
    jrouted = sum(routed_caps[n] for n in joined_names)

    ratio_records = [r for r in records if r["cap_ratio"] is not None]
    summary = {
        "design": design,
        "label": label,
        "clock_ports": sorted(clock_ports),
        "inputs": {
            "placement_spef": file_stamp(placement_spef),
            "routed_spef": file_stamp(routed),
            "placed_def": file_stamp(placed),
        },
        "counts": {
            "placement_d_net": len(placement),
            "routed_d_net": len(routed_caps),
            "joined": len(joined_names),
            "only_in_placement": len(set(placement) - set(routed_caps)),
            "only_in_routed": len(set(routed_caps) - set(placement)),
        },
        "totals_pf": {"placement": ptot, "routed": rtot},
        "class_total_ratio_all_nets": {
            "all": (rtot["all"] / ptot["all"]) if ptot["all"] > 0 else None,
            "clock": (rtot["clock"] / ptot["clock"]) if ptot["clock"] > 0 else None,
            "signal": (rtot["signal"] / ptot["signal"]) if ptot["signal"] > 0 else None,
        },
        "joined": {
            "n": len(joined_names),
            "cap_ratio_total": jrouted / jplace if jplace > 0 else None,
            "cap_ratio": _bucket_dists(ratio_records, lambda r: r["cap_ratio"]),
        },
        "unjoined": {
            "only_in_routed_clock": {
                "n": sum(1 for n in set(routed_caps) - set(placement)
                         if class_of(n) == "clock"),
                "cap_pf": sum(routed_caps[n] for n in set(routed_caps)
                              - set(placement) if class_of(n) == "clock"),
            },
            "only_in_routed_signal": {
                "n": sum(1 for n in set(routed_caps) - set(placement)
                         if class_of(n) == "signal"),
                "cap_pf": sum(routed_caps[n] for n in set(routed_caps)
                              - set(placement) if class_of(n) == "signal"),
            },
            "only_in_placement": {
                "n": len(set(placement) - set(routed_caps)),
                "cap_pf": sum(placement[n] for n in set(placement)
                              - set(routed_caps)),
            },
        },
        "runtime_s": round(time.monotonic() - t0, 3),
    }
    summary_path = out_dir / f"summary.{design}.{label}.json"
    summary_path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(f"join {design}/{label}: {len(joined_names)} joined nets "
          f"({summary['counts']['only_in_routed']} routed-only, "
          f"{summary['counts']['only_in_placement']} placement-only) "
          f"-> {jsonl_path}, {summary_path}")
    cr = summary["class_total_ratio_all_nets"]
    print(f"  class total ratio (routed/placement, all nets): "
          f"all={cr['all']:.4f} clock={cr['clock']:.4f} signal={cr['signal']:.4f}")
    med = summary["joined"]["cap_ratio"]["by_class"]
    for cls in ("signal", "clock"):
        m = med[cls]["median"]
        print(f"  joined cap_ratio median {cls}: {m}")
    return 0


# ---------------------------------------------------------------------------
# sta phase
# ---------------------------------------------------------------------------


def run_sta_json(design: str, placed: Path, sdc: Path, out_json: Path,
                 extra: list) -> dict:
    cmd = [
        str(GRUS), "sta",
        "--lib", str(PDK_LIB), "--tlef", str(PDK_TLEF), "--lef", str(PDK_LEF),
        "--def", str(placed), "--sdc", str(sdc),
        "--json", str(out_json),
        *extra,
    ]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    sys.stdout.write(proc.stdout)
    sys.stderr.write(proc.stderr)
    if proc.returncode != 0:
        raise SystemExit(f"grus-eda sta failed ({proc.returncode}): {' '.join(cmd)}")
    return json.loads(out_json.read_text())


def cmd_sta(design: str, args) -> int:
    placed, sdc = require_inputs(design)
    routed, label = resolve_routed(design, args)
    out_dir = runs_dir(design)

    rep_place = run_sta_json(
        design, placed, sdc, out_dir / f"sta.{design}.{label}.placement.json",
        ["--parasitics", "placement"])
    rep_routed = run_sta_json(
        design, placed, sdc, out_dir / f"sta.{design}.{label}.routed.json",
        ["--spef", str(routed)])

    def ep_map(rep):
        return {e["pin"]: e for e in rep.get("endpoints", [])}

    ep_p, ep_r = ep_map(rep_place), ep_map(rep_routed)
    common = sorted(set(ep_p) & set(ep_r))
    deltas_max, deltas_min = [], []
    for pin in common:
        a, b = ep_p[pin], ep_r[pin]
        if a.get("max_slack_ns") is not None and b.get("max_slack_ns") is not None:
            deltas_max.append(a["max_slack_ns"] - b["max_slack_ns"])
        if a.get("min_slack_ns") is not None and b.get("min_slack_ns") is not None:
            deltas_min.append(a["min_slack_ns"] - b["min_slack_ns"])

    summary = {
        "design": design,
        "label": label,
        "inputs": {
            "placed_def": file_stamp(placed),
            "routed_spef": file_stamp(routed),
        },
        "placement": {
            "wns_max_ns": rep_place.get("wns_max_ns"),
            "tns_max_ns": rep_place.get("tns_max_ns"),
            "wns_min_ns": rep_place.get("wns_min_ns"),
            "tns_min_ns": rep_place.get("tns_min_ns"),
            "endpoints": len(rep_place.get("endpoints", [])),
        },
        "routed_spef": {
            "wns_max_ns": rep_routed.get("wns_max_ns"),
            "tns_max_ns": rep_routed.get("tns_max_ns"),
            "wns_min_ns": rep_routed.get("wns_min_ns"),
            "tns_min_ns": rep_routed.get("tns_min_ns"),
            "endpoints": len(rep_routed.get("endpoints", [])),
        },
        "endpoint_join": {
            "common": len(common),
            "only_placement": len(set(ep_p) - set(ep_r)),
            "only_routed": len(set(ep_r) - set(ep_p)),
            # placement minus routed: positive = placement estimate
            # optimistic (more slack than routed truth).
            "delta_max_slack_ns": optimism._dist(deltas_max),
            "delta_min_slack_ns": optimism._dist(deltas_min),
        },
    }
    out = out_dir / f"sta.{design}.{label}.json"
    out.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n")
    print(f"sta {design}/{label}: endpoints joined {len(common)} "
          f"-> {out}")
    print(f"  wns_max placement={summary['placement']['wns_max_ns']:.6f} "
          f"routed={summary['routed_spef']['wns_max_ns']:.6f}")
    dm = summary["endpoint_join"]["delta_max_slack_ns"]
    print(f"  delta max_slack (placement-routed) ns: median={dm['median']} "
          f"mean={dm['mean']} p90={dm['p90']}")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("spef", "join", "sta"):
        p = sub.add_parser(name)
        p.add_argument("design")
        if name != "spef":
            p.add_argument("--routed", help="explicit routed SPEF path")
            p.add_argument("--label", help="output label (default: surface/rcx)")
        if name in ("join", "sta"):
            p.add_argument("--surface", choices=("ours", "ref"),
                           default="ours",
                           help="jpeg routed surface (default ours)")
    args = ap.parse_args()
    if args.cmd == "spef":
        return cmd_spef(args.design)
    if args.cmd == "join":
        return cmd_join(args.design, args)
    return cmd_sta(args.design, args)


if __name__ == "__main__":
    sys.exit(main())
