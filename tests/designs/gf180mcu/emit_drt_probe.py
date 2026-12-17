#!/usr/bin/env python3
"""Detailed-routing delegation probe for grus-eda on the gf180mcuD gcd.

Measurement only: pins the six inputs the DRT probe needs against the
committed scoping, placement-probe, and congestion-probe censuses; parses
the two clean-state OpenROAD captures under runs/drt-probe/ (baseline
`global_route -guide_file` + `detailed_route`, delegated `read_guides` +
`detailed_route`, both ending in `check_antennas` + `write_def`); computes
the delegated-minus-baseline deltas with the sky130 generate_drt_ref.sh
step-C arithmetic adapted to gf180 (indented TLEF VIA/VIARULE blocks,
true per-cut-layer via aggregation); and writes the compact committed
census. Everything large stays under gitignored runs/drt-probe/.

Stdlib only. Small helpers are reused by import from the committed
emit_reader_probe.py and emit_placement_probe.py (same directory); both
modules' main() is guarded so the imports are side-effect free. The
sky130 step-C DEF arithmetic is ported into this file — it lives in a
bash heredoc in tests/designs/generate_drt_ref.sh and cannot be imported.

Usage:
    emit_drt_probe.py artifacts [--post-regen]
        [--congestion-artifacts-exit N] [--congestion-probe-exit N]
    emit_drt_probe.py compare
    emit_drt_probe.py census
"""

from __future__ import annotations

import json
import os
import platform
import re
import shutil
import sys
from pathlib import Path

import emit_placement_probe as placement
import emit_reader_probe as reader

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
RUNS = HERE / "runs"
DP = RUNS / "drt-probe"
BASE_DIR = DP / "baseline"
DEL_DIR = DP / "delegated"
CMP_DIR = DP / "compare"
ART_DIR = DP / "artifacts"
ARTIFACTS_JSON = DP / "artifacts.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "drt_probe_census.json"
SCOPING_CENSUS = HERE / "census.json"
PLACEMENT_CENSUS = HERE / "placement_probe_census.json"
CONGESTION_CENSUS = HERE / "congestion_probe_census.json"

IMAGE = placement.IMAGE
PIN = placement.PIN
FAMILY = placement.FAMILY
VARIANT = placement.VARIANT
SCL = placement.SCL
PDK_HOST_ROOT = placement.PDK_HOST_ROOT
VARIANT_DIR = placement.VARIANT_DIR

LIB = placement.LIB
LEF = placement.LEF
TLEF = placement.TLEF

FINAL_SDC = RUNS / "probe" / "final" / "sdc" / "gcd.sdc"
SDC_LOGICAL = "runs/probe/final/sdc/gcd.sdc"
REF_DEF = RUNS / "placement-probe" / "ref" / "gcd.ref.def"
REF_DEF_LOGICAL = "runs/placement-probe/ref/gcd.ref.def"
OURS_GUIDE = RUNS / "congestion-probe" / "probe" / "gcd.ours.guide"
OURS_GUIDE_LOGICAL = "runs/congestion-probe/probe/gcd.ours.guide"

iso_now = reader.iso_now
sha256_file = reader.sha256_file
read_json = reader.read_json
read_text = reader.read_text
rel_design = reader.rel_design
tool_version = reader.tool_version
cap_exit = placement.cap_exit
reexec_block = placement.reexec_block
log_tail = placement.log_tail
container_path = placement.container_path

NOT_RUN = [
    "STA (any kind) on routed output",
    "antenna repair",
    "CTS",
    "IR-drop analysis",
    "multi-corner analysis",
    "picorv32 scaling",
    "native grus-eda detailed routing",
    "production Rust changes",
    "multi-PDK abstraction",
    "PDK data or large artifact commits",
    "sky130 generate_drt_ref.sh modification",
    "guide-quality repair",
    "flag/setup overrides beyond spec-fixed prelude",
    "OpenSTA",
]

VARIANTS = ("baseline", "delegated")
FIRST_PHASE = {"baseline": "global_route", "delegated": "read_guides"}


# ---------------------------------------------------------------------------
# inputs / artifacts
# ---------------------------------------------------------------------------


def input_specs():
    """The six pinned inputs: 3 PDK files, the final SDC, the placement
    probe's reference placed DEF, and the congestion probe's grus-eda
    guide (the two direct routing inputs). The ioplacement DEF in
    placement.input_specs() is upstream of the placement probe, not a
    DRT input, so only the pdk entries are reused from it."""
    specs = [
        {**spec, "group": "pdk"}
        for spec in placement.input_specs()
        if spec["group"] == "pdk"
    ]
    specs.append(
        {
            "group": "artifact",
            "key": "gcd.sdc",
            "logical_path": SDC_LOGICAL,
            "host_path": FINAL_SDC,
            "container_path": container_path(FINAL_SDC),
        }
    )
    for logical, host in (
        (REF_DEF_LOGICAL, REF_DEF),
        (OURS_GUIDE_LOGICAL, OURS_GUIDE),
    ):
        specs.append(
            {
                "group": "direct_input",
                "key": Path(logical).stem,
                "logical_path": logical,
                "host_path": host,
                "container_path": container_path(host),
            }
        )
    return specs


_SCOPING_HASHES = None


def _scoping_hashes():
    global _SCOPING_HASHES
    if _SCOPING_HASHES is None:
        _SCOPING_HASHES = reader.expected_hashes()
    return _SCOPING_HASHES


def _guide_expected():
    """Expected {bytes, sha256} for gcd.ours.guide from the committed
    congestion census — primary grus_eda.route.out_guide, fallback
    comparison.guide_comparison.guides.ours. {} when unknowable."""
    census = read_json(CONGESTION_CENSUS)
    if not isinstance(census, dict):
        return {}
    route = ((census.get("grus_eda") or {}).get("route") or {})
    out = route.get("out_guide") or {}
    if out.get("sha256") and out.get("bytes") is not None:
        return {"bytes": out.get("bytes"), "sha256": out.get("sha256")}
    guides = (((census.get("comparison") or {}).get("guide_comparison") or {})
              .get("guides") or {})
    ours = guides.get("ours") or {}
    if ours.get("sha256") and ours.get("bytes") is not None:
        return {"bytes": ours.get("bytes"), "sha256": ours.get("sha256")}
    return {}


def expected_for(spec: dict):
    """Expected {bytes, sha256} from the committed oracle censuses —
    never recomputed. Returns {} when no oracle value exists."""
    group = spec["group"]
    logical = spec["logical_path"]
    if group == "direct_input":
        if logical == REF_DEF_LOGICAL:
            census = read_json(PLACEMENT_CENSUS)
            ref = (census or {}).get("reference") or {}
            return {
                "bytes": ref.get("def_bytes"),
                "sha256": ref.get("def_sha256"),
            }
        if logical == OURS_GUIDE_LOGICAL:
            return _guide_expected()
        return {}
    oracle_group = "pdk" if group == "pdk" else "artifacts"
    return _scoping_hashes().get((oracle_group, logical)) or {}


def measure_inputs():
    records = []
    for spec in input_specs():
        e = expected_for(spec)
        rec = {
            "group": spec["group"],
            "logical_path": spec["logical_path"],
            "host_path": str(spec["host_path"]),
            "container_path": spec.get("container_path"),
            "present": False,
            "bytes": None,
            "sha256": None,
            "expected_sha256": e.get("sha256"),
            "expected_bytes": e.get("bytes"),
            "match": False,
        }
        p = spec["host_path"]
        if p.is_file():
            rec["present"] = True
            rec["bytes"] = p.stat().st_size
            rec["sha256"] = sha256_file(p)
            rec["match"] = bool(
                e.get("sha256")
                and rec["sha256"] == e.get("sha256")
                and rec["bytes"] == e.get("bytes")
            )
        records.append(rec)
    return records


def _direct_decision(rec: dict, prior: dict, post_regen: bool) -> str:
    if post_regen:
        if prior.get("first_pass_match"):
            return "reused"
        if rec["match"]:
            return "regenerated"
        return "mismatch" if rec["present"] else "unavailable"
    return "reused" if rec["match"] else "regenerated"


def _capture_runtime(name: str):
    s = read_text(ART_DIR / f"{name}.runtime_s").strip()
    try:
        return float(s) if s else None
    except ValueError:
        return None


def congestion_rerun_record(ca_exit, cp_exit) -> dict:
    return {
        "phases_run": ["artifacts", "probe"],
        "exits": {"artifacts": ca_exit, "probe": cp_exit},
        "runtimes": {
            "artifacts": _capture_runtime("congestion_artifacts"),
            "probe": _capture_runtime("congestion_probe"),
        },
        "log_paths": [
            "runs/drt-probe/artifacts/congestion_artifacts.log",
            "runs/drt-probe/artifacts/congestion_probe.log",
        ],
    }


def cmd_artifacts(post_regen: bool, congestion_artifacts_exit,
                  congestion_probe_exit) -> int:
    records = measure_inputs()
    all_match = all(r["match"] for r in records)
    direct_recs = [r for r in records if r["group"] == "direct_input"]
    prior = read_json(ARTIFACTS_JSON) or {}
    prior_direct = {
        d.get("logical_path"): d for d in (prior.get("direct_inputs") or [])
    }

    if post_regen:
        decision = "regenerated" if all_match else "mismatch"
        first_pass = prior.get("first_pass_all_match")
        if first_pass is None:
            first_pass = False
        rerun = congestion_rerun_record(
            congestion_artifacts_exit, congestion_probe_exit
        )
        rerun["post_regen_all_match"] = all_match
    else:
        decision = "reused" if all_match else "regenerated"
        first_pass = all_match
        # congestion_rerun stays [] until the post-regen call records
        # the one-shot cascade this probe is permitted to run.
        rerun = []

    direct_inputs = []
    for rec in direct_recs:
        prior_d = prior_direct.get(rec["logical_path"]) or {}
        payload = {
            "logical_path": rec["logical_path"],
            "decision": _direct_decision(rec, prior_d, post_regen),
            "bytes": rec["bytes"],
            "sha256": rec["sha256"],
            "expected_sha256": rec["expected_sha256"],
            "expected_bytes": rec["expected_bytes"],
            "match": rec["match"],
            "first_pass_match": (
                rec["match"] if not post_regen
                else prior_d.get("first_pass_match")
            ),
        }
        if payload["first_pass_match"] is None:
            payload["first_pass_match"] = False
        direct_inputs.append(payload)

    payload = {
        "decision": decision,
        "first_pass_all_match": first_pass,
        "generated_at": iso_now(),
        "direct_inputs": direct_inputs,
        "congestion_rerun": rerun,
        "files": records,
    }
    DP.mkdir(parents=True, exist_ok=True)
    tmp = DP / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    if not post_regen and all_match:
        print("reused")
    elif post_regen and not all_match:
        print("mismatch")
    else:
        print("regenerated")
    return 0


# ---------------------------------------------------------------------------
# DEF metrics — ported from tests/designs/generate_drt_ref.sh step C
# (sky130 golden arithmetic, kurena/tasks/e6-drt-ref/design/golden.md),
# with gf180 adaptations: wirelength divides by the DEF-declared UNITS
# DBU (gf180 writes 2000, not sky130's 1000), and via->cut-layer
# resolution parses the gf180 tech LEF's indented VIA and VIARULE blocks.
# ---------------------------------------------------------------------------


class DefParseError(Exception):
    pass


def _def_fail(msg):
    raise DefParseError(msg)


PATH_KEYWORDS = {"NEW", "MASK", "VIRTUAL", "TAPER", "TAPERRULE",
                 "POLYGON", "PATTERN", "STYLE", "SOURCE", "USE", "SHIELD",
                 "VPIN", "SUBNET", "NOSHIELD", "NONDEFAULTRULE", "SYNTHESIZED",
                 "PROPERTY", "ESTCAP"}


def def_units(text: str) -> int:
    """DBU-per-micron declared by the DEF UNITS line. The sky130 golden
    method divides by this parsed value — gf180 OpenROAD writes
    `UNITS DISTANCE MICRONS 2000` (verified on both routed outputs and
    the input placed DEF), so the design doc's assumed 1000 does not
    hold; the declared value is used, never guessed."""
    m = re.search(r"^UNITS DISTANCE MICRONS (\d+)\s*;", text, re.M)
    if m is None:
        _def_fail("DEF UNITS DISTANCE MICRONS line not found")
    dbu = int(m.group(1))
    if dbu <= 0:
        _def_fail(f"DEF UNITS {dbu} is not a positive DBU count")
    return dbu


def nets_entries(text: str):
    m = re.search(r"^NETS (\d+) ;(.*?)^END NETS", text, re.M | re.S)
    if m is None:
        _def_fail("DEF NETS section not found")
    entries = re.split(r"^\s+- ", m.group(2), flags=re.M)[1:]
    if int(m.group(1)) != len(entries):
        _def_fail(f"DEF NETS count {m.group(1)} != parsed entries {len(entries)}")
    return entries


def parse_path(tokens, net_name: str):
    """Manhattan point-chain parse over one + ROUTED path. `*` repeats the
    corresponding axis of the previous point across NEW breaks; via tokens
    and NEW breaks contribute 0 length. A non-Manhattan segment, nonzero
    wire-extension, or unrecognized token aborts — grammar surprise."""
    length_dbu = 0
    via_counts = {}
    last_point = None   # '*' resolution carries across NEW breaks
    seg_prev = None     # continuity only within one ROUTED/NEW chain
    i = 0
    while i < len(tokens):
        tok = tokens[i]
        if tok == ";":
            i += 1
            break
        if tok == "+":
            kw = tokens[i + 1] if i + 1 < len(tokens) else ""
            if kw in ("ROUTED", "COVERED", "FIXED"):
                if i + 2 >= len(tokens):
                    _def_fail(f"net {net_name}: +{kw} without layer token")
                i += 3
                if i < len(tokens) and re.fullmatch(r"\d+", tokens[i]):
                    i += 1  # optional path width
                seg_prev = None
                continue
            if kw in ("SHAPE", "MASK"):
                i += 3
                continue
            _def_fail(f"net {net_name}: unrecognized +{kw} in routed path: "
                      f"{' '.join(tokens[max(0, i - 4):i + 8])!r}")
        elif tok == "NEW":
            if i + 1 >= len(tokens):
                _def_fail(f"net {net_name}: NEW without layer token")
            i += 2
            if i < len(tokens) and re.fullmatch(r"\d+", tokens[i]):
                i += 1
            seg_prev = None
        elif tok == "(":
            # ( x y ) or ( x y ext ) — the optional third element is the DEF
            # wire-extension value at the point, not a distance axis.
            j = i + 1
            coords = []
            while j < len(tokens) and tokens[j] != ")":
                coords.append(tokens[j])
                j += 1
            if j >= len(tokens) or len(coords) not in (2, 3):
                _def_fail(f"net {net_name}: malformed point at token {i}: "
                          f"{' '.join(tokens[i:i + 7])!r}")
            if len(coords) == 3:
                if coords[2] == "*":
                    _def_fail(f"net {net_name}: '*' extension coordinate: "
                              f"{' '.join(coords)!r}")
                if int(coords[2]) != 0:
                    _def_fail(f"net {net_name}: nonzero wire-extension value "
                              f"{coords[2]!r} (tapered wire is unmeasured grammar)")
            xy = []
            for axis, t in enumerate(coords[:2]):
                if t == "*":
                    if last_point is None:
                        _def_fail(f"net {net_name}: '*' coordinate with no previous point")
                    xy.append(last_point[axis])
                else:
                    xy.append(int(t))
            pt = (xy[0], xy[1])
            if seg_prev is not None:
                dx, dy = abs(pt[0] - seg_prev[0]), abs(pt[1] - seg_prev[1])
                if dx and dy:
                    _def_fail(f"net {net_name}: non-Manhattan segment "
                              f"{seg_prev} -> {pt} in routed path")
                length_dbu += dx + dy
            seg_prev = pt
            last_point = pt
            i = j + 1
        elif tok == "RECT":
            # Pin-access patch after a point: RECT ( dx1 dy1 dx2 dy2 ),
            # zero path length like a via token.
            if (i + 6 >= len(tokens) or tokens[i + 1] != "("
                    or tokens[i + 6] != ")"):
                _def_fail(f"net {net_name}: malformed RECT at token {i}: "
                          f"{' '.join(tokens[i:i + 8])!r}")
            i += 7
        elif tok in PATH_KEYWORDS or tok == ")":
            _def_fail(f"net {net_name}: unexpected token {tok!r} in routed path")
        elif re.fullmatch(r"[A-Za-z_][\w.\[\]/:]*", tok):
            via_counts[tok] = via_counts.get(tok, 0) + 1
            i += 1
        else:
            _def_fail(f"net {net_name}: unrecognized token {tok!r} in routed path")
    return length_dbu, via_counts


def def_metrics(def_path: Path) -> dict:
    """Raw routed-DEF metrics: units, net counts, wirelength DBU/µm,
    per-via-name counts, DEF VIAS name->VIARULE map."""
    text = def_path.read_text(errors="replace")
    dbu = def_units(text)
    # DEF-written via names (VIAS section) map to their + VIARULE, not a
    # LEF cut layer — kept under their own key, never dropped.
    def_vias = {}
    m = re.search(r"^VIAS \d+ ;(.*?)^END VIAS", text, re.M | re.S)
    if m:
        for vm in re.finditer(r"^\s+- (\S+)\s+\+ VIARULE (\S+)", m.group(1), re.M):
            def_vias[vm.group(1)] = vm.group(2)
    total_dbu = 0
    via_counts = {}
    routed = 0
    nets_total = 0
    for entry in nets_entries(text):
        nets_total += 1
        net = entry.split()[0]
        idx = entry.find("+ ROUTED")
        if idx == -1:
            continue
        routed += 1
        tokens = re.sub(r"([();])", r" \1 ", entry[idx:]).split()
        if tokens[0] != "+" or tokens[1] != "ROUTED":
            _def_fail(f"net {net}: + ROUTED present but token parse lost it")
        length, vias = parse_path(tokens, net)
        total_dbu += length
        for name, n in vias.items():
            via_counts[name] = via_counts.get(name, 0) + n
    return {
        "units_dbu": dbu,
        "nets_total": nets_total,
        "nets_routed": routed,
        "wirelength_dbu": total_dbu,
        "wirelength_um": round(total_dbu / dbu, 3),
        "vias_per_name": via_counts,
        "via_count_total": sum(via_counts.values()),
        "def_vias": def_vias,
    }


# gf180 writes VIA and VIARULE blocks indented (" VIA Via1_HH  DEFAULT" /
# " END Via1_HH"), so the sky130 column-0 anchors match nothing here.
# VIA blocks list the cut layer first (Via1..Via4, then the two metals);
# VIARULE GENERATE blocks list the two metals first and the cut layer
# last. The cut layer is therefore layers[0] for VIA and the first
# non-Metal layer for VIARULE — parsed, never hardcoded.
RE_VIA_BLOCK = re.compile(
    r"^[ \t]*VIA[ \t]+(\S+)[^\n]*\n(.*?)^[ \t]*END[ \t]+\1[ \t]*$",
    re.M | re.S,
)
RE_VIARULE_BLOCK = re.compile(
    r"^VIARULE[ \t]+(\S+)[^\n]*\n(.*?)^END[ \t]+\1[ \t]*$",
    re.M | re.S,
)
RE_LAYER_LINE = re.compile(r"^[ \t]*LAYER[ \t]+(\S+)[ \t]*;", re.M)


def via_names_meaning(tlef_path: Path) -> dict:
    """{via_name: {cut_layer, layers, kind}} from the pinned gf180 tech
    LEF's VIA and VIARULE blocks. kind is VIA or VIARULE; both name
    forms can appear as via tokens in OpenROAD-written DEF paths."""
    text = read_text(tlef_path)
    meaning = {}
    for m in RE_VIA_BLOCK.finditer(text):
        layers = RE_LAYER_LINE.findall(m.group(2))
        meaning[m.group(1)] = {
            "cut_layer": layers[0] if layers else None,
            "layers": layers,
            "kind": "VIA",
        }
    for m in RE_VIARULE_BLOCK.finditer(text):
        layers = RE_LAYER_LINE.findall(m.group(2))
        cut = next((l for l in layers if not l.startswith("Metal")), None)
        meaning[m.group(1)] = {
            "cut_layer": cut,
            "layers": layers,
            "kind": "VIARULE",
        }
    return meaning


def resolve_vias(vias_per_name: dict, def_vias: dict,
                 via_meaning: dict) -> dict:
    """Aggregate raw via-token counts into per-cut-layer and
    per-VIARULE-rule views. Tokens that resolve nowhere stay visible in
    per_via_name — never silently dropped."""
    per_cut_layer = {}
    def_viarule = {}

    def add_cut(cut, n):
        if cut:
            per_cut_layer[cut] = per_cut_layer.get(cut, 0) + n

    for name, n in vias_per_name.items():
        meaning = via_meaning.get(name)
        if meaning is not None:
            add_cut(meaning.get("cut_layer"), n)
            if meaning.get("kind") == "VIARULE":
                def_viarule[name] = def_viarule.get(name, 0) + n
            continue
        rule = def_vias.get(name)
        if rule is not None:
            def_viarule[rule] = def_viarule.get(rule, 0) + n
            rmeaning = via_meaning.get(rule)
            if rmeaning is not None:
                add_cut(rmeaning.get("cut_layer"), n)
    return {
        "per_via_name": dict(sorted(vias_per_name.items())),
        "per_cut_layer": dict(sorted(per_cut_layer.items())),
        "def_viarule": dict(sorted(def_viarule.items())),
    }


def signal_nets_in_def(def_path: Path):
    """NETS entries in the input placed DEF (the 'present' denominator)."""
    try:
        text = def_path.read_text(errors="replace")
        return len(nets_entries(text))
    except (OSError, DefParseError):
        return None


# ---------------------------------------------------------------------------
# OpenROAD log parsing — DRT-SURFACE/DRT-PROBE/DRT-FATAL verbatim records,
# DRT-TIME ms markers, coded-line census, ANT verdicts, and the
# DRT-BEFORE/DRT-TIME positional phase split (reference.md).
# ---------------------------------------------------------------------------

# Coded-line grammar: `[LEVEL FAMILY-NNNN]` — group 2 is the full code
# (DRT-0349, GRT-0008, ANT-0008), not the sky130 family prefix, because
# the spec's warning census is per-code.
LOG_CODES = re.compile(r"^\[(INFO|WARNING|ERROR) ([A-Z][A-Z0-9-]*)\]")
RE_DRT_TIME = re.compile(r"^DRT-TIME (\S+) (\d+)\s*$", re.M)
RE_DRT_BEFORE = re.compile(r"^DRT-BEFORE (\S+)\s*$")
RE_DRT_SURFACE = re.compile(r"^DRT-SURFACE (.+)$", re.M)
RE_DRT_PROBE = re.compile(r"^DRT-PROBE .+$", re.M)
RE_DRT_FATAL = re.compile(r"^DRT-FATAL .+$", re.M)
RE_ANT_NET = re.compile(r"Found (\d+) net violations")
RE_ANT_PIN = re.compile(r"Found (\d+) pin violations")

EXPECTED_MARKERS = {
    "baseline": [
        ("before", "global_route"), ("time", "global_route_ms"),
        ("before", "detailed_route"), ("time", "detailed_route_ms"),
        ("before", "check_antennas"), ("time", "check_antennas_ms"),
        ("time", "total_route_ms"),
    ],
    "delegated": [
        ("before", "read_guides"), ("time", "read_guides_ms"),
        ("before", "detailed_route"), ("time", "detailed_route_ms"),
        ("before", "check_antennas"), ("time", "check_antennas_ms"),
        ("time", "total_route_ms"),
    ],
}


def code_census(lines) -> dict:
    warn, err, info = {}, {}, 0
    for ln in lines:
        m = LOG_CODES.match(ln)
        if not m:
            continue
        level, code = m.group(1), m.group(2)
        if level == "INFO":
            info += 1
        elif level == "WARNING":
            warn[code] = warn.get(code, 0) + 1
        elif level == "ERROR":
            err[code] = err.get(code, 0) + 1
    return {"WARNING": warn, "ERROR": err, "INFO_total": info}


def bucket_excerpts(bucket_lines, limit=3) -> list:
    out = []
    for ln in bucket_lines:
        m = LOG_CODES.match(ln)
        if m and m.group(1) in ("WARNING", "ERROR"):
            out.append(ln.strip()[:200])
            if len(out) >= limit:
                break
    return out


def parse_log(text: str, variant: str) -> dict:
    """Parse one variant's openroad_drt.log transcript."""
    out = {
        "surface": None,
        "surface_count": 0,
        "probe": None,
        "fatal": [],
        "times_ms": {},
        "times": {},
        "phases_completed": [],
        "split_status": "not_run",
        "buckets": None,
        "bucket_excerpts": [],
        "warning_error_census": None,
        "coded_lines": 0,
        "antenna_net": None,
        "antenna_pin": None,
        "antenna_verdict_ok": False,
    }
    if not text:
        return out
    lines = text.splitlines()

    surface = RE_DRT_SURFACE.findall(text)
    out["surface_count"] = len(surface)
    if len(surface) == 4:
        out["surface"] = {
            "route": surface[0],
            "antenna": surface[1],
            "guide": surface[2],
            "wire_length": surface[3],
        }
    probes = RE_DRT_PROBE.findall(text)
    out["probe"] = probes[0] if probes else None
    out["fatal"] = RE_DRT_FATAL.findall(text)

    times = dict(RE_DRT_TIME.findall(text))
    out["times_ms"] = times
    first = FIRST_PHASE[variant]
    for ms_name, sec_name in (
        (f"{first}_ms", f"{first}_s"),
        ("detailed_route_ms", "detailed_route_s"),
        ("check_antennas_ms", "check_antennas_s"),
        ("total_route_ms", "total_route_s"),
    ):
        if ms_name in times:
            out["times"][sec_name] = round(int(times[ms_name]) / 1000.0, 3)
    for phase in (first, "detailed_route", "check_antennas"):
        if f"{phase}_ms" in times:
            out["phases_completed"].append(phase)

    # Positional phase split: DRT-BEFORE <phase> / DRT-TIME <phase>_ms
    # sentinels must appear in the expected order for bucket attribution.
    events = []
    for i, ln in enumerate(lines):
        mb = RE_DRT_BEFORE.match(ln)
        if mb:
            events.append((i, "before", mb.group(1)))
            continue
        mt = RE_DRT_TIME.match(ln)
        if mt:
            events.append((i, "time", mt.group(1)))
    expected = EXPECTED_MARKERS[variant]
    matched = []
    j = 0
    for ev in events:
        if j < len(expected) and (ev[1], ev[2]) == expected[j]:
            matched.append(ev[0])
            j += 1
    if not events:
        out["split_status"] = "no_markers"
    elif j == len(expected):
        out["split_status"] = "ok"
        # matched[0]=before p1, [1]=time p1, [2]=before p2, [3]=time p2,
        # [4]=before p3, [5]=time p3, [6]=time total.
        pre_end = matched[0]
        p1 = lines[matched[0]:matched[2]]
        p2 = lines[matched[2]:matched[4]]
        p3 = lines[matched[4]:matched[6]]
        epi = lines[matched[6]:]
        pre = lines[:pre_end]
        out["buckets"] = {
            "preamble": code_census(pre),
            FIRST_PHASE[variant]: code_census(p1),
            "detailed_route": code_census(p2),
            "check_antennas": code_census(p3),
            "epilogue": code_census(epi),
        }
        names = ["preamble", FIRST_PHASE[variant], "detailed_route",
                 "check_antennas", "epilogue"]
        slices = [pre, p1, p2, p3, epi]
        # Delegated read_guides/detailed_route excerpts first (spec),
        # then the remaining buckets in order.
        order = list(range(len(names)))
        if variant == "delegated":
            pri = [i for i, n in enumerate(names)
                   if n in ("read_guides", "detailed_route")]
            order = pri + [i for i in order if i not in pri]
        for i in order:
            for ex in bucket_excerpts(slices[i]):
                out["bucket_excerpts"].append(
                    {"phase": names[i], "stream": "log", "excerpt": ex}
                )
    else:
        out["split_status"] = "markers_not_interleaved"

    out["warning_error_census"] = code_census(lines)
    out["coded_lines"] = sum(1 for ln in lines if LOG_CODES.match(ln))

    ant_lines = [
        ln for ln in lines
        if (m := LOG_CODES.match(ln)) and m.group(2).startswith("ANT")
    ]
    ant_text = "\n".join(ant_lines)
    net_v = RE_ANT_NET.findall(ant_text)
    pin_v = RE_ANT_PIN.findall(ant_text)
    if len(net_v) == 1:
        out["antenna_net"] = int(net_v[0])
    if len(pin_v) == 1:
        out["antenna_pin"] = int(pin_v[0])
    out["antenna_verdict_ok"] = len(net_v) == 1 and len(pin_v) == 1
    return out


def nonblank_lines(path: Path):
    try:
        return sum(1 for line in open(path, errors="replace") if line.strip())
    except OSError:
        return None


def file_stamp(path: Path):
    if not path.is_file():
        return None
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


# ---------------------------------------------------------------------------
# per-variant assembly
# ---------------------------------------------------------------------------


def _variant_paths(name: str, dirpath: Path) -> dict:
    return {
        "tcl": dirpath / f"{name}.tcl",
        "skipped": dirpath / "skipped.txt",
        "version": dirpath / "openroad.version.txt",
        "drc": dirpath / f"gcd.{name}.drc.rpt",
        "antenna": dirpath / f"gcd.{name}.antenna.rpt",
        "def": dirpath / f"gcd.drt.{name}.def",
        "guide": dirpath / "gcd.baseline.guide" if name == "baseline" else None,
    }


def parse_variant(name: str, dirpath: Path, via_meaning: dict,
                  in_def_nets) -> dict:
    paths = _variant_paths(name, dirpath)
    rec = {
        "name": name,
        "ran": False,
        "skip_reason": None,
        "tcl_path": rel_design(paths["tcl"]),
        "command": None,
        "exit": None,
        "runtime_s": None,
        "log_path": None,
        "log_present": False,
        "openroad_version": None,
        "version_path": None,
        "container_reexec": {"ran": False, "exit": None,
                             "runtime_s": None, "log_path": None},
        "surface": None,
        "surface_count": 0,
        "antenna_probe": None,
        "fatal": [],
        "times": {},
        "times_ms": {},
        "phases_completed": [],
        "phase_split_status": "not_run",
        "buckets": None,
        "bucket_excerpts": [],
        "warning_error_census": None,
        "coded_lines": 0,
        "drc_violations": None,
        "drc_report": None,
        "antenna": {
            "net_violations": None,
            "pin_violations": None,
            "violations": None,
            "report_lines": None,
            "report": None,
        },
        "signal_nets": {"in_def": in_def_nets, "routed": None,
                        "unrouted": None},
        "def_units_dbu": None,
        "wirelength_um": None,
        "vias": {"total": None, "per_via_name": {}, "per_cut_layer": {},
                 "def_viarule": {}, "via_names_meaning": via_meaning},
        "outputs": {"guide": None, "routed_def": None,
                    "drc_report": None, "antenna_report": None},
        "parse_status": "not_run",
        "sub": {},
    }
    skip = read_text(paths["skipped"]).strip()
    if skip:
        rec["skip_reason"] = skip
    cap = cap_exit(dirpath, "openroad_drt")
    rec["ran"] = cap["exit_present"]
    rec["command"] = cap["command"]
    rec["exit"] = cap["exit_code"]
    rec["runtime_s"] = cap["runtime_s"]
    rec["log_path"] = cap["log_path"]
    rec["log_present"] = bool(cap["log_text"])
    rex = reexec_block(dirpath)
    rec["container_reexec"] = {
        "ran": rex.get("ran"),
        "exit": rex.get("exit_code"),
        "runtime_s": rex.get("runtime_s"),
        "log_path": rex.get("log_path"),
    }
    if paths["version"].is_file():
        lines = read_text(paths["version"]).splitlines()
        rec["openroad_version"] = lines[0].strip() if lines else None
        rec["version_path"] = rel_design(paths["version"])

    if not cap["exit_present"]:
        rec["parse_status"] = "skipped" if skip else "not_run"
        return rec

    parsed = parse_log(cap["log_text"], name)
    rec.update({k: parsed[k] for k in (
        "surface", "surface_count", "fatal", "times", "times_ms",
        "phases_completed", "buckets", "bucket_excerpts",
        "warning_error_census", "coded_lines",
    )})
    rec["antenna_probe"] = parsed["probe"]
    rec["phase_split_status"] = parsed["split_status"]
    rec["antenna"]["net_violations"] = parsed["antenna_net"]
    rec["antenna"]["pin_violations"] = parsed["antenna_pin"]
    if parsed["antenna_verdict_ok"]:
        rec["antenna"]["violations"] = (
            parsed["antenna_net"] + parsed["antenna_pin"]
        )

    # DRC report — non-blank-lines convention; an absent file on a
    # completed run is evidence of an output-stage failure.
    drc_lines = nonblank_lines(paths["drc"])
    rec["drc_violations"] = drc_lines
    rec["drc_report"] = file_stamp(paths["drc"])
    if rec["drc_report"] is not None:
        rec["drc_report"]["nonblank_lines"] = drc_lines

    # Antenna report — non-blank line count is the report-side record.
    ant_lines = nonblank_lines(paths["antenna"])
    rec["antenna"]["report_lines"] = ant_lines
    rec["antenna"]["report"] = file_stamp(paths["antenna"])
    if rec["antenna"]["report"] is not None:
        rec["antenna"]["report"]["nonblank_lines"] = ant_lines

    # Output stamps (guide is baseline-only provenance).
    rec["outputs"]["guide"] = (
        file_stamp(paths["guide"]) if paths["guide"] is not None else None
    )
    rec["outputs"]["routed_def"] = file_stamp(paths["def"])
    rec["outputs"]["drc_report"] = rec["drc_report"]
    rec["outputs"]["antenna_report"] = rec["antenna"]["report"]

    # Routed-DEF metrics — grammar surprises degrade to a recorded
    # parse failure, never a patched-over zero.
    def_ok = False
    def_err = None
    if paths["def"].is_file():
        try:
            metrics = def_metrics(paths["def"])
            resolved = resolve_vias(
                metrics["vias_per_name"], metrics["def_vias"], via_meaning
            )
            rec["def_units_dbu"] = metrics["units_dbu"]
            rec["wirelength_um"] = metrics["wirelength_um"]
            rec["vias"] = {
                "total": metrics["via_count_total"],
                "per_via_name": resolved["per_via_name"],
                "per_cut_layer": resolved["per_cut_layer"],
                "def_viarule": resolved["def_viarule"],
                "via_names_meaning": via_meaning,
            }
            rec["signal_nets"]["routed"] = metrics["nets_routed"]
            if in_def_nets is not None:
                rec["signal_nets"]["unrouted"] = (
                    in_def_nets - metrics["nets_routed"]
                )
            def_ok = True
        except (OSError, DefParseError) as e:
            def_err = str(e)
    else:
        def_err = "routed DEF absent"

    # Granular sub-statuses (comparison.md).
    first = FIRST_PHASE[name]
    expected_ms = [f"{first}_ms", "detailed_route_ms",
                   "check_antennas_ms", "total_route_ms"]
    missing_ms = [k for k in expected_ms if k not in rec["times_ms"]]
    sub = {
        "log": "ok" if rec["log_present"] else "missing",
        "version": "ok" if rec["version_path"] else "missing",
        "surface": ("ok" if rec["surface_count"] == 4
                    else f"expected_4_found_{rec['surface_count']}"),
        "probe": "ok" if rec["antenna_probe"] else "missing",
        "times": "ok" if not missing_ms else f"missing:{','.join(missing_ms)}",
        "drc_report": ("ok" if rec["drc_report"] is not None else "missing"),
        "antenna": (
            "ok" if (parsed["antenna_verdict_ok"]
                     and rec["antenna"]["report"] is not None)
            else "verdict_or_report_missing"
        ),
        "routed_def": "ok" if def_ok else f"failed:{def_err}",
        "warning_census": (
            "ok" if rec["coded_lines"] > 0 else "no_coded_lines"
        ),
        "phase_warnings": rec["phase_split_status"],
    }
    rec["sub"] = sub
    rec["parse_status"] = (
        "ok" if all(
            v == "ok" or v == "markers_not_interleaved"
            for v in sub.values()
        ) else "incomplete"
    )
    return rec


# ---------------------------------------------------------------------------
# comparison
# ---------------------------------------------------------------------------


def build_comparison(vbase: dict, vdel: dict) -> dict:
    comp = {"possible": False, "blocker": None, "deltas": None}
    problems = []
    for name, v in (("baseline", vbase), ("delegated", vdel)):
        if not v.get("ran"):
            problems.append(f"{name}: variant did not run")
            continue
        if v.get("skip_reason"):
            problems.append(f"{name}: skipped — {v['skip_reason'][:120]}")
            continue
        if v.get("parse_status") != "ok":
            bad = [f"{k}={s}" for k, s in (v.get("sub") or {}).items()
                   if s != "ok" and s != "markers_not_interleaved"]
            problems.append(
                f"{name}: parse_status={v.get('parse_status')}"
                + (f" ({'; '.join(bad[:4])})" if bad else "")
            )
    if problems:
        comp["blocker"] = "; ".join(problems)
        return comp

    b, d = vbase, vdel
    wl_delta = d["wirelength_um"] - b["wirelength_um"]
    bt = (b["times"] or {}).get("total_route_s")
    dt = (d["times"] or {}).get("total_route_s")
    via_delta = {}
    for layer in sorted(
        set(b["vias"]["per_cut_layer"]) | set(d["vias"]["per_cut_layer"])
    ):
        via_delta[layer] = (
            d["vias"]["per_cut_layer"].get(layer, 0)
            - b["vias"]["per_cut_layer"].get(layer, 0)
        )
    comp["possible"] = True
    comp["deltas"] = {
        "drc_violations": d["drc_violations"] - b["drc_violations"],
        "antenna_violations": (
            (d["antenna"]["violations"] or 0)
            - (b["antenna"]["violations"] or 0)
        ),
        "antenna_net_violations": (
            (d["antenna"]["net_violations"] or 0)
            - (b["antenna"]["net_violations"] or 0)
        ),
        "antenna_pin_violations": (
            (d["antenna"]["pin_violations"] or 0)
            - (b["antenna"]["pin_violations"] or 0)
        ),
        "total_wirelength_um": round(wl_delta, 3),
        "total_wirelength_pct": (
            round(wl_delta / b["wirelength_um"] * 100, 6)
            if b["wirelength_um"] else None
        ),
        "via_count_total": d["vias"]["total"] - b["vias"]["total"],
        "vias_per_cut_layer": via_delta,
        "runtime_ratio": (
            round(dt / bt, 6) if bt else None
        ),
        "total_route_s": (
            round(dt - bt, 3) if (bt is not None and dt is not None) else None
        ),
    }
    return comp


def build_variants() -> dict:
    via_meaning = via_names_meaning(TLEF)
    in_def_nets = signal_nets_in_def(REF_DEF)
    return {
        name: parse_variant(name, _variant_dir(name), via_meaning,
                            in_def_nets)
        for name in VARIANTS
    }


def _variant_dir(name: str) -> Path:
    return BASE_DIR if name == "baseline" else DEL_DIR


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    variants = build_variants()
    comparison = build_comparison(variants["baseline"], variants["delegated"])
    payload = {
        "generated_at": iso_now(),
        "image": IMAGE,
        "variants": variants,
        "comparison": comparison,
        # The file was produced — the comparison block's possible/blocker
        # fields carry whether deltas could be computed.
        "parse_status": "ok",
    }
    tmp = CMP_DIR / "comparison.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2) + "\n")
    os.replace(tmp, COMPARISON_JSON)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    return 0


# ---------------------------------------------------------------------------
# census
# ---------------------------------------------------------------------------


def input_file_records(artifacts: dict) -> list:
    return [
        {
            "group": f.get("group"),
            "logical_path": f.get("logical_path"),
            "host_path": f.get("host_path"),
            "container_path": f.get("container_path"),
            "present": f.get("present"),
            "bytes": f.get("bytes"),
            "sha256": f.get("sha256"),
            "expected_sha256": f.get("expected_sha256"),
            "expected_bytes": f.get("expected_bytes"),
            "match": f.get("match"),
        }
        for f in (artifacts.get("files") or [])
    ]


def project_variant(rec: dict) -> dict:
    """Compact per-variant census block (census.md schema)."""
    times = rec.get("times") or {}
    first = FIRST_PHASE[rec["name"]]
    times_out = {
        f"{first}_s": times.get(f"{first}_s"),
        "detailed_route_s": times.get("detailed_route_s"),
        "check_antennas_s": times.get("check_antennas_s"),
        "total_route_s": times.get("total_route_s"),
    }
    pw = None
    if rec.get("buckets") is not None:
        pw = {
            "split_status": rec.get("phase_split_status"),
            "buckets": rec.get("buckets"),
            "excerpts": (rec.get("bucket_excerpts") or [])[:10],
        }
    elif rec.get("phase_split_status") not in (None, "not_run"):
        pw = {"split_status": rec.get("phase_split_status"),
              "buckets": None, "excerpts": []}
    antenna = rec.get("antenna") or {}

    def out_stamp(stamp):
        if not stamp:
            return None
        return {"bytes": stamp.get("bytes"), "sha256": stamp.get("sha256")}

    outputs = rec.get("outputs") or {}
    return {
        "ran": rec.get("ran"),
        "skip_reason": rec.get("skip_reason"),
        "tcl_path": rec.get("tcl_path"),
        "command": rec.get("command"),
        "exit": rec.get("exit"),
        "runtime_s": rec.get("runtime_s"),
        "openroad_version": rec.get("openroad_version"),
        "container_reexec": rec.get("container_reexec"),
        "times": times_out,
        "phases_completed": rec.get("phases_completed") or [],
        "surface": rec.get("surface"),
        "antenna_probe": rec.get("antenna_probe"),
        "drc_violations": rec.get("drc_violations"),
        "antenna": {
            "net_violations": antenna.get("net_violations"),
            "pin_violations": antenna.get("pin_violations"),
            "violations": antenna.get("violations"),
            "report_lines": antenna.get("report_lines"),
        },
        "signal_nets": rec.get("signal_nets"),
        "def_units_dbu": rec.get("def_units_dbu"),
        "wirelength_um": rec.get("wirelength_um"),
        "vias": rec.get("vias"),
        "outputs": {
            k: out_stamp(outputs.get(k)) for k in
            ("guide", "routed_def", "drc_report", "antenna_report")
        },
        "warning_error_census": rec.get("warning_error_census"),
        "phase_warnings": pw,
        "parse_status": rec.get("parse_status"),
    }


def build_environment(vbase: dict, vdel: dict) -> dict:
    u = platform.uname()
    host = f"{u.system} {u.release} {u.machine}"
    docker = tool_version(["docker", "--version"]) if shutil.which("docker") else None
    colima = tool_version(["colima", "version"]) if shutil.which("colima") else None
    cong = read_json(CONGESTION_CENSUS) or {}
    ge = (cong.get("environment") or {}).get("grus_eda") or {}
    guide_producer = (
        {"version": ge.get("version"), "git_rev": ge.get("git_rev")}
        if ge else None
    )
    return {
        "host": host,
        "docker": docker,
        "colima": colima,
        "image": IMAGE,
        "openroad": {
            "baseline": {
                "version": vbase.get("openroad_version"),
                "version_file": vbase.get("version_path"),
            },
            "delegated": {
                "version": vdel.get("openroad_version"),
                "version_file": vdel.get("version_path"),
            },
        },
        "guide_producer": guide_producer,
    }


def _markers(rec: dict) -> set:
    return set((rec.get("times_ms") or {}).keys())


def _reached(rec: dict, *ms_names) -> bool:
    have = _markers(rec)
    return all(m in have for m in ms_names)


def first_blocking_class(artifacts: dict, variants: dict,
                         comparison: dict) -> dict:
    """The 10 pre-registered categories, evaluated in spec order —
    the first match wins (census.md)."""

    def res(cls, side, stage, basis):
        return {"class": cls, "side": side, "stage": stage, "basis": basis}

    vb = variants.get("baseline") or {}
    vd = variants.get("delegated") or {}

    # 1. artifact_acquisition — pinned inputs still missing/mismatched
    # after the one permitted regen cascade, an oracle census absent so
    # expectations are unknowable, or a container-side skipped.txt.
    files = (artifacts or {}).get("files") or []
    if not files:
        return res(
            "artifact_acquisition", "inputs", "artifacts",
            "artifacts.json missing or empty — the artifacts phase did not run",
        )
    bad = [f for f in files if not f.get("match")]
    for name, v in (("baseline", vb), ("delegated", vd)):
        if v.get("skip_reason"):
            bad.append({"logical_path": f"{name}:skipped.txt",
                        "expected_sha256": "n/a",
                        "detail": v["skip_reason"][:160]})
    if bad:
        names = ", ".join(
            f.get("logical_path", "?") for f in bad[:6]
        )
        unknowable = any(
            f.get("expected_sha256") is None
            for f in bad if f.get("host_path")
        )
        basis = (
            f"pinned inputs missing/mismatched after the regen cascade: {names}"
            + (" (an oracle census is absent, so expectations are unknowable)"
               if unknowable else "")
        )
        return res("artifact_acquisition", "inputs", "artifacts", basis)

    # 2. container_handoff — the docker/colima re-exec itself failed.
    for name, v in (("baseline", vb), ("delegated", vd)):
        rex = v.get("container_reexec") or {}
        if rex.get("ran") and rex.get("exit") not in (None, 0):
            log = rex.get("log_path")
            # The container body echoes its phase banner; its presence
            # means the handoff reached the script (variant-side
            # failure), its absence means the handoff itself failed.
            side = name
            log_text = ""
            if log:
                try:
                    log_text = read_text(HERE / log)
                except OSError:
                    log_text = ""
            if "==> phase" not in log_text:
                side = "container"
            return res(
                "container_handoff", side, f"{name}_container_reexec",
                f"container re-exec for {name} failed "
                f"(exit {rex.get('exit')}); see {log}",
            )

    # 3-7. per-variant stage classes — nonzero openroad exit attributed
    # by which DRT-TIME marker is absent.
    b_exit = vb.get("exit")
    d_exit = vd.get("exit")
    if vb.get("ran") and b_exit not in (None, 0):
        if not _reached(vb, "global_route_ms"):
            return res(
                "baseline_global_route", "baseline", "global_route",
                f"openroad_drt exit={b_exit} before global_route_ms; "
                f"see {vb.get('log_path')}",
            )
        if not _reached(vb, "detailed_route_ms"):
            return res(
                "baseline_detailed_route", "baseline", "detailed_route",
                f"openroad_drt exit={b_exit} after global_route_ms, "
                f"before detailed_route_ms; see {vb.get('log_path')}",
            )
    if vd.get("ran") and d_exit not in (None, 0):
        if not _reached(vd, "read_guides_ms"):
            return res(
                "delegated_read_guides", "delegated", "read_guides",
                f"openroad_drt exit={d_exit} before read_guides_ms; "
                f"see {vd.get('log_path')}",
            )
        if not _reached(vd, "detailed_route_ms"):
            return res(
                "delegated_detailed_route", "delegated", "detailed_route",
                f"openroad_drt exit={d_exit} after read_guides_ms, "
                f"before detailed_route_ms; see {vd.get('log_path')}",
            )
    # 7. antenna_check — nonzero exit after detailed_route, before
    # check_antennas completed.
    for name, v, ex in (("baseline", vb, b_exit), ("delegated", vd, d_exit)):
        if v.get("ran") and ex not in (None, 0) \
                and _reached(v, "detailed_route_ms") \
                and not _reached(v, "check_antennas_ms"):
            return res(
                "antenna_check", name, "check_antennas",
                f"openroad_drt exit={ex} after detailed_route_ms, "
                f"before check_antennas_ms; see {v.get('log_path')}",
            )

    # 8. output_parse — a completed-or-failed run whose output stage
    # cannot produce/parse evidence. Routed-DEF absence/parse failure
    # is class 9, not here.
    for name, v, ex in (("baseline", vb, b_exit), ("delegated", vd, d_exit)):
        if not v.get("ran"):
            return res(
                "output_parse", name, "variant",
                f"{name} produced no openroad_drt capture and no "
                "skipped.txt — the phase did not run",
            )
        if ex is None:
            return res(
                "output_parse", name, "exit_capture",
                f"{name} openroad_drt.exit is unreadable — the exit "
                "capture is incomplete",
            )
        if ex not in (0,) and _reached(v, "check_antennas_ms"):
            return res(
                "output_parse", name, "write_def",
                f"openroad_drt exit={ex} after check_antennas_ms — "
                f"write_def/epilogue failed; see {v.get('log_path')}",
            )
        if ex == 0:
            sub = v.get("sub") or {}
            bad = [f"{k}={s}" for k, s in sub.items()
                   if s not in ("ok", "markers_not_interleaved")
                   and not k.startswith("routed_def")]
            # routed_def absence/parse failure is class 9; everything
            # else on an exit-0 run is output-stage evidence failure.
            if bad:
                return res(
                    "output_parse", name, "output_evidence",
                    f"{name} exited 0 but output evidence is incomplete: "
                    + "; ".join(bad[:5]),
                )

    # 9. comparison_impossible — both variants reached their routing
    # tails, but a routed DEF is missing/unparseable or the comparison
    # itself is missing/unparseable.
    comp = comparison or {}
    comp_path = rel_design(COMPARISON_JSON)
    if comp.get("parse_status") is None or comp.get("parse_status") == "missing":
        return res(
            "comparison_impossible", "none", "comparison",
            f"{comp_path} missing or unparseable — the compare phase did not run",
        )
    for name, v in (("baseline", vb), ("delegated", vd)):
        sub = (v.get("sub") or {}).get("routed_def", "")
        if not str(sub).startswith("ok"):
            return res(
                "comparison_impossible", name, "routed_def",
                f"{name} routed DEF unusable: {sub}",
            )
    deltas = comp.get("deltas")
    if comp.get("possible") is not True or deltas is None:
        return res(
            "comparison_impossible", "none", "comparison",
            f"comparison not possible: {comp.get('blocker')}",
        )

    # 10. none — quality outcomes are recorded data, not blockers.
    return res(
        "none", "none", "comparison",
        "both variants completed and comparison was possible; "
        "quality outcomes recorded as findings",
    )


def build_warnings(variants: dict) -> list:
    warns = []

    def add(stage, stream, excerpt):
        if excerpt and len(warns) < 20:
            warns.append(
                {"stage": stage, "stream": stream,
                 "excerpt": str(excerpt).strip()[:300]}
            )

    # Delegated read_guides/detailed_route excerpts first (spec).
    for v in (variants.get("delegated") or {}, variants.get("baseline") or {}):
        for ex in (v.get("bucket_excerpts") or [])[:6]:
            add(f"{v.get('name')}:{ex.get('phase')}", ex.get("stream"),
                ex.get("excerpt"))

    # Highest-count warning/error codes per variant.
    for name in VARIANTS:
        v = variants.get(name) or {}
        cen = v.get("warning_error_census") or {}
        top = []
        for level in ("WARNING", "ERROR"):
            for code, n in (cen.get(level) or {}).items():
                top.append((n, level, code))
        top.sort(reverse=True)
        log_path = v.get("log_path")
        log_text = ""
        if log_path:
            try:
                log_text = read_text(HERE / log_path)
            except OSError:
                log_text = ""
        for n, level, code in top[:4]:
            excerpt = None
            for ln in log_text.splitlines():
                m = LOG_CODES.match(ln)
                if m and m.group(1) == level and m.group(2) == code:
                    excerpt = ln.strip()[:200]
                    break
            if excerpt is None and log_text:
                excerpt = f"{level} {code} x{n} (no verbatim line captured)"
            add(f"{name}:warning_census", "log",
                f"{level} {code} x{n} — {excerpt}" if excerpt else None)

    # Failed legs get a tail excerpt; re-exec failures too.
    for name in VARIANTS:
        v = variants.get(name) or {}
        d = _variant_dir(name)
        if v.get("ran") and v.get("exit") not in (None, 0):
            add(name, "log", log_tail(d / "openroad_drt.log"))
        rex = v.get("container_reexec") or {}
        if rex.get("ran") and rex.get("exit") not in (None, 0):
            add(f"{name}:container_reexec", "log",
                log_tail(HERE / rex["log_path"]) if rex.get("log_path") else None)
    return warns[:20]


def cmd_census() -> int:
    artifacts = read_json(ARTIFACTS_JSON) or {}
    variants = build_variants()
    comp_json = read_json(COMPARISON_JSON)
    if isinstance(comp_json, dict):
        comparison = {
            "path": rel_design(COMPARISON_JSON),
            "parse_status": comp_json.get("parse_status", "ok"),
            "possible": (comp_json.get("comparison") or {}).get("possible"),
            "blocker": (comp_json.get("comparison") or {}).get("blocker"),
            "deltas": (comp_json.get("comparison") or {}).get("deltas"),
        }
    else:
        comparison = {
            "path": rel_design(COMPARISON_JSON),
            "parse_status": "missing",
            "possible": False,
            "blocker": "compare/comparison.json missing — the compare phase did not run",
            "deltas": None,
        }

    files = input_file_records(artifacts)
    pdk_files = [
        {"logical_path": f.get("logical_path"), "bytes": f.get("bytes"),
         "sha256": f.get("sha256"), "match": f.get("match")}
        for f in files if f.get("group") == "pdk"
    ]

    not_run = list(NOT_RUN)
    for name, v in (("baseline", variants["baseline"]),
                    ("delegated", variants["delegated"])):
        if not v.get("ran"):
            not_run.append(name)
    if not isinstance(comp_json, dict):
        not_run.append("compare")

    census = {
        "ticket": "pdk-gf180-drt-delegation-probe",
        "generated_at": iso_now(),
        "design": VARIANT,
        "probe": "drt",
        "environment": build_environment(
            variants["baseline"], variants["delegated"]
        ),
        "pdk": {
            "repo": "https://github.com/google/open_pdks",
            "open_pdks_rev": PIN,
            "variant": VARIANT,
            "scl": SCL,
            "pdk_root": os.environ.get("PDK_ROOT", "~/.ciel"),
            "files": pdk_files,
        },
        "inputs": {
            "artifacts": {
                "source_censuses": [
                    "tests/designs/gf180mcu/census.json",
                    "tests/designs/gf180mcu/placement_probe_census.json",
                    "tests/designs/gf180mcu/congestion_probe_census.json",
                ],
                "decision": artifacts.get("decision"),
                "first_pass_all_match": artifacts.get("first_pass_all_match"),
                "direct_inputs": artifacts.get("direct_inputs") or [],
                "congestion_rerun": artifacts.get("congestion_rerun"),
                "files": files,
            },
        },
        "variants": {
            name: project_variant(variants[name]) for name in VARIANTS
        },
        "comparison": comparison,
        "first_blocking_class": first_blocking_class(
            artifacts, variants, comparison
        ),
        "warnings": build_warnings(variants),
        "not_run": not_run,
    }
    OUT_CENSUS.write_text(json.dumps(census, indent=2) + "\n")
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------


def main() -> int:
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return 2
    cmd = args[0]
    if cmd == "artifacts":
        post_regen = "--post-regen" in args

        def opt_int(name):
            for i, a in enumerate(args):
                if a == name and i + 1 < len(args):
                    try:
                        return int(args[i + 1])
                    except ValueError:
                        return None
            return None

        return cmd_artifacts(
            post_regen,
            opt_int("--congestion-artifacts-exit"),
            opt_int("--congestion-probe-exit"),
        )
    if cmd == "compare":
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
