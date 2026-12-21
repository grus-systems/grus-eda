#!/usr/bin/env python3
"""jpeg-guide-optimism-probe — decompose the systematic guide-vs-routed optimism.

Measurement only: the guide-accuracy probe established that both
engines' guide-stage STA estimates are systematically optimistic
(routed is worse than estimated). This probe asks WHERE the bias
comes from by confronting per-net guide assumptions with per-net
routed reality on sky130 jpeg. The routed DEF is geometric ground
truth (actual wire segments, vias, layers per net are directly
parseable); the guide files carry the per-net boxes the estimate
was built from; the guide-stage and routed SPEFs carry the exact
per-net RC each STA surface consumed. Every input is a
hash-verified reuse of prior probe artifacts — no OpenROAD, no
grus-eda, no cargo, no container: all parsing is pure stdlib.

Phases: artifacts (pin committed inputs, resolve + copy + verify
the 10 upstream files against two committed-census oracles) ->
extract (per-net DEF geometry / guide-implied wirelength+vias /
SPEF RC) -> compare (join + question metrics) -> census (compact
committed projection).

Stdlib only. Helpers are reused by import from the committed
gf180mcu emit_*_probe.py modules and the jpeg emit_flow_probe.py
(all main()-guarded, import side-effect free) — only
path-independent pure functions; anything bound to a sibling's
directory constants is reimplemented locally. This module never
modifies the gf180 files, the jpeg sibling probes, or any
committed census.

Usage:
    emit_guide_optimism_probe.py artifacts
    emit_guide_optimism_probe.py extract
    emit_guide_optimism_probe.py compare|comparison
    emit_guide_optimism_probe.py census
"""

from __future__ import annotations

import fnmatch
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[2]
GF180_DIR = REPO_ROOT / "tests" / "designs" / "gf180mcu"
sys.path.insert(0, str(GF180_DIR))

import emit_congestion_probe as congestion
import emit_drt_probe as drt
import emit_flow_probe as flow
import emit_reader_probe as reader

RUNS = HERE / "runs"
DP = RUNS / "guide-optimism-probe"
ART_DIR = DP / "artifacts"
UPSTREAM_DIR = DP / "upstream"
EXTRACT_DIR = DP / "extract"
CMP_DIR = DP / "compare"
ARTIFACTS_JSON = ART_DIR / "artifacts.json"
EXTRACT_JSON = EXTRACT_DIR / "extract.json"
COMPARISON_JSON = CMP_DIR / "comparison.json"
OUT_CENSUS = HERE / "guide_optimism_probe_census.json"

PDK_HOST_ROOT = Path(os.environ.get("PDK_ROOT", os.path.expanduser("~/.ciel")))
SKY130_DIR = PDK_HOST_ROOT / "sky130A"
SC_DIR = SKY130_DIR / "libs.ref" / "sky130_fd_sc_hd"
TLEF = SC_DIR / "techlef" / "sky130_fd_sc_hd__nom.tlef"

FLOW_CENSUS = HERE / "flow_probe_census.json"
ACCURACY_CENSUS = HERE / "guide_accuracy_probe_census.json"

iso_now = reader.iso_now
sha256_file = reader.sha256_file
read_json = reader.read_json
read_text = reader.read_text
logical_path = reader.logical_path
parse_guide_file_raw = congestion.parse_guide_file
unescape_guide_name = congestion.unescape_guide_name
nets_entries = drt.nets_entries
def_units = drt.def_units
DefParseError = drt.DefParseError
_def_fail = drt._def_fail
PATH_KEYWORDS = drt.PATH_KEYWORDS
def_metrics_sky130 = flow.def_metrics_sky130

CHAINS = ("ours", "ref")
GUIDE_ENGINE = {"ours": "grus", "ref": "openroad"}

# Planning-verified implied-wirelength totals (overview.md) — recorded
# as self-check evidence, never assumed: a drift means the segment
# rule or the grid assumption broke.
IMPLIED_WL_EXPECTED = {"ours": 1_400_555_100, "ref": 1_418_136_300}

NOT_RUN = [
    "production_changes (crates/, Cargo.* untouched); changes to any "
    "existing probe harness, census, golden, or committed file outside "
    "the spec files",
    "rerun_of_upstream_stages (placement/CTS/global_route/"
    "detailed_route/STA/SPEF extraction never re-executed; the 10 "
    "upstream artifacts are consumed hash-verified and a "
    "missing/mismatch verdict blocks rather than regenerates — "
    "regeneration commands recorded as evidence, never executed)",
    "openroad_grus_eda_cargo_docker_invocation (host-only probe: no "
    "phase runs a tool; the only subprocess is `git worktree list` "
    "and in-process sha256)",
    "committed_tcl (no analysis Tcl is required — all parsing is "
    "stdlib Python)",
    "picorv32_leg (spec scopes to sky130 jpeg both chains; "
    "flow_ablation_probe_census.json is not an input)",
    "union_length_wire_deduplication (routed wirelength is the "
    "literal Manhattan segment sum; overlapping collinear "
    "duplicates are not merged — documented limitation, both sides "
    "use consistent definitions)",
    "per_pin_rc_delay_attribution (Q4 is per-net RC divergence; "
    "linking to endpoint arrival error is interpretation in the "
    "results shard, not a computed quantity)",
    "endpoint_level_rc_join (the endpoint pairing already exists in "
    "guide_accuracy_probe_census.json, quoted as optimism_context "
    "only)",
    "pdk_data_or_large_artifact_commits (per-net JSONL and extract "
    "products stay under gitignored runs/)",
    "harness_imposed_timeouts (runtime measured, never bounded)",
]


# ---------------------------------------------------------------------------
# path-bound helpers — local copies bound to THIS design dir.
# ---------------------------------------------------------------------------


def rel_design(path: Path) -> str:
    """Path relative to the jpeg design dir (runs/... style)."""
    try:
        return str(path.resolve().relative_to(HERE))
    except ValueError:
        return str(path)


def dig(data, path: str):
    """Tiny JSON path digger: 'a.b.c' with '[key=x]' list filtering,
    e.g. inputs.files[key=jpeg.sdc].sha256. Dots inside the bracket
    (key values like 'jpeg.sdc') are not separators."""
    segs = []
    buf = ""
    depth = 0
    for ch in path:
        if ch == "[":
            depth += 1
        elif ch == "]":
            depth -= 1
        if ch == "." and depth == 0:
            segs.append(buf)
            buf = ""
        else:
            buf += ch
    segs.append(buf)
    cur = data
    for seg in segs:
        m = re.fullmatch(r"(\w+)\[key=(.+)\]", seg)
        if m:
            field, key = m.group(1), m.group(2)
            if not isinstance(cur, dict):
                return None
            cur = cur.get(field)
            if not isinstance(cur, list):
                return None
            cur = next(
                (e for e in cur
                 if isinstance(e, dict) and e.get("key") == key),
                None,
            )
        else:
            if not isinstance(cur, dict):
                return None
            cur = cur.get(seg)
    return cur


def file_stamp(path: Path):
    if not path or not path.is_file():
        return {"path": rel_design(path) if path else None,
                "bytes": None, "sha256": None}
    return {
        "path": rel_design(path),
        "bytes": path.stat().st_size,
        "sha256": sha256_file(path),
    }


def _parse_guide_file(path: Path) -> dict:
    """congestion.parse_guide_file with the path field re-bound to
    this design dir (the gf180 helper resolves rel_design against
    gf180mcu)."""
    out = parse_guide_file_raw(path)
    out["path"] = rel_design(path)
    return out


# ---------------------------------------------------------------------------
# committed inputs + upstream manifests (artifacts phase)
# ---------------------------------------------------------------------------


def committed_input_specs():
    """The pinned committed inputs (upstream.md). The two census
    JSONs are presence+parse oracles — they ARE the sha256 oracles
    for the two upstream groups, resolved via dig() at artifacts
    time; the TLEF is stamped (no committed oracle, required for
    the guide via-pairing layer rank)."""
    return [
        {"group": "committed_oracle_src", "key": "flow_probe_census.json",
         "path": FLOW_CENSUS, "logical": logical_path(FLOW_CENSUS)},
        {"group": "committed_oracle_src",
         "key": "guide_accuracy_probe_census.json",
         "path": ACCURACY_CENSUS, "logical": logical_path(ACCURACY_CENSUS)},
        {"group": "pdk", "key": "sky130_fd_sc_hd__nom.tlef",
         "path": TLEF, "logical": logical_path(TLEF)},
    ]


def _load_oracle_census(path: Path):
    data = read_json(path)
    return data if isinstance(data, dict) else None


def measure_committed_inputs() -> list:
    records = []
    for spec in committed_input_specs():
        path = spec["path"]
        present = path.is_file()
        parse_ok = None
        if spec["group"] == "committed_oracle_src":
            parse_ok = present and _load_oracle_census(path) is not None
        rec = {
            "group": spec["group"],
            "key": spec["key"],
            "logical_path": spec["logical"],
            "host_path": str(path),
            "present": present,
            "bytes": path.stat().st_size if present else None,
            "sha256": sha256_file(path) if present else None,
            "expected_sha256": None,
            "oracle": None,
            "oracle_status": None,
            "parse_ok": parse_ok,
            "match": bool(parse_ok) if parse_ok is not None else None,
        }
        records.append(rec)
    return records


# Two upstream groups, each resolved independently against its own
# committed-census oracle (upstream.md tables).
UPSTREAM_GROUPS = {
    "flow": {
        "prefix": "tests/designs/jpeg/runs/flow-probe",
        "census": FLOW_CENSUS,
        "regeneration": ("tests/designs/jpeg/flow_probe.sh "
                         "(chain-ours / chain-ref / route-ours phases)"),
        "files": [
            {"staged": "ours/jpeg.ours.guide",
             "upstream": "chain-ours/route/jpeg.ours.guide",
             "oracle": "guides.ours.sha256"},
            {"staged": "ours/jpeg.drt.ours.def",
             "upstream": "route-ours/jpeg.drt.ours.def",
             "oracle": "routing.ours.outputs.routed_def.sha256"},
            {"staged": "ours/jpeg.cts.legalized.def",
             "upstream": "chain-ours/dp/jpeg.cts.legalized.def",
             "oracle": "displacement.ours.legalized_def.sha256"},
            {"staged": "ref/jpeg.ref.guide",
             "upstream": "chain-ref/jpeg.ref.guide",
             "oracle": "guides.ref.sha256"},
            {"staged": "ref/jpeg.drt.ref.def",
             "upstream": "chain-ref/jpeg.drt.ref.def",
             "oracle": "routing.ref.outputs.routed_def.sha256"},
            {"staged": "ref/jpeg.cts.legalized.def",
             "upstream": "chain-ref/jpeg.cts.legalized.def",
             "oracle": "displacement.ref.legalized_def.sha256"},
        ],
    },
    "accuracy": {
        "prefix": "tests/designs/jpeg/runs/guide-accuracy-probe",
        "census": ACCURACY_CENSUS,
        "regeneration": ("tests/designs/jpeg/guide_accuracy_probe.sh "
                         "(guide-spef / surfaces phases)"),
        "files": [
            {"staged": "ours/guide.spef",
             "upstream": "spef/jpeg.ours.guide.spef",
             "oracle": "designs.jpeg.chains.ours.surfaces.guide."
                       "spef_sha256"},
            {"staged": "ours/routed.spef",
             "upstream": "surfaces/jpeg/ours/routed/"
                         "routed.parasitics.spef",
             "oracle": "designs.jpeg.chains.ours.surfaces.routed."
                       "spef_sha256"},
            {"staged": "ref/guide.spef",
             "upstream": "surfaces/jpeg/ref/guide/"
                         "guide.parasitics.spef",
             "oracle": "designs.jpeg.chains.ref.surfaces.guide."
                       "spef_sha256"},
            {"staged": "ref/routed.spef",
             "upstream": "surfaces/jpeg/ref/routed/"
                         "routed.parasitics.spef",
             "oracle": "designs.jpeg.chains.ref.surfaces.routed."
                       "spef_sha256"},
        ],
    },
}


def candidate_roots() -> list:
    """$GUIDE_OPTIMISM_UPSTREAM_ROOT first, then every
    `git worktree list --porcelain` path (host-side, no timeout),
    deduplicated, self included."""
    roots = []
    env = os.environ.get("GUIDE_OPTIMISM_UPSTREAM_ROOT")
    if env:
        roots.append(Path(env).expanduser())
    try:
        cp = subprocess.run(
            ["git", "-C", str(REPO_ROOT), "worktree", "list", "--porcelain"],
            capture_output=True,
        )
        if cp.returncode == 0:
            for line in cp.stdout.decode("utf-8", "replace").splitlines():
                if line.startswith("worktree "):
                    roots.append(Path(line[len("worktree "):]))
    except OSError:
        pass
    seen = set()
    out = []
    for r in roots:
        try:
            key = str(r.resolve())
        except OSError:
            key = str(r)
        if key in seen or not r.is_dir():
            continue
        seen.add(key)
        out.append(r)
    return out


def _score_root(group: str, root: Path, census) -> dict:
    """Score one candidate root for one upstream group: per manifest
    file present/sha256_match/sha256_mismatch. Hashing happens only
    when the complete set is present; the first mismatch
    short-circuits."""
    spec = UPSTREAM_GROUPS[group]
    base = root / spec["prefix"]
    files = []
    all_present = True
    for f in spec["files"]:
        src = base / f["upstream"]
        expected = dig(census, f["oracle"]) if census else None
        rec = {
            "staged": f["staged"],
            "upstream": f["upstream"],
            "source_path": str(src),
            "present": src.is_file(),
            "bytes": src.stat().st_size if src.is_file() else None,
            "sha256_expected": expected,
            "sha256_source": None,
            "match": None,
        }
        files.append(rec)
        if not rec["present"]:
            all_present = False
    if not all_present:
        return {"root": str(root), "eligible": False,
                "reason": "incomplete upstream set", "files": files}
    for rec in files:
        src = base / rec["upstream"]
        sha = sha256_file(src)
        rec["sha256_source"] = sha
        if rec["sha256_expected"] is None:
            rec["match"] = None
            rec["oracle_missing"] = True
            return {"root": str(root), "eligible": False,
                    "reason": "oracle field missing", "files": files}
        rec["match"] = sha == rec["sha256_expected"]
        if not rec["match"]:
            return {"root": str(root), "eligible": False,
                    "reason": "sha256 mismatch", "files": files}
    return {"root": str(root), "eligible": True,
            "reason": "all files sha256-verified", "files": files}


def resolve_upstream() -> dict:
    """Per group: score every candidate root, copy the first eligible
    root's files into runs/guide-optimism-probe/upstream/<group>/…,
    re-hash the staged copies. The two groups may resolve to
    different roots. Never writes outside UPSTREAM_DIR or into a
    sibling worktree."""
    roots = candidate_roots()
    out = {}
    for group, spec in UPSTREAM_GROUPS.items():
        census = _load_oracle_census(spec["census"])
        scored = [_score_root(group, r, census) for r in roots]
        winner = next((s for s in scored if s["eligible"]), None)
        rejected = [s for s in scored if s is not winner]
        rec = {
            "source_root": None,
            "source_worktree": None,
            "census_oracle": rel_design(spec["census"]),
            "regeneration": spec["regeneration"],
            "files": [],
            "rejected_roots": [
                {"root": s["root"], "reason": s["reason"],
                 "files": [
                     {"staged": f["staged"], "upstream": f["upstream"],
                      "present": f["present"],
                      "sha256_expected": f["sha256_expected"],
                      "sha256_source": f["sha256_source"],
                      "match": f["match"]}
                     for f in s["files"]]}
                for s in rejected
            ],
            "status": "missing",
        }
        if winner is not None:
            root = Path(winner["root"])
            base = root / spec["prefix"]
            staged_files = []
            copy_ok = True
            for f in spec["files"]:
                src = base / f["upstream"]
                dst = UPSTREAM_DIR / group / f["staged"]
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(src, dst)
                src_sha = sha256_file(src)
                dst_sha = sha256_file(dst)
                expected = dig(census, f["oracle"]) if census else None
                staged_files.append({
                    "staged": f["staged"],
                    "upstream": f["upstream"],
                    "source_root": str(root),
                    "bytes": dst.stat().st_size,
                    "sha256_expected": expected,
                    "sha256_source": src_sha,
                    "sha256_staged": dst_sha,
                    "match": bool(
                        dst_sha == src_sha
                        and (expected is None or dst_sha == expected)),
                })
                if not staged_files[-1]["match"]:
                    copy_ok = False
            rec.update({
                "source_root": str(root),
                "source_worktree": str(root),
                "files": staged_files,
                "status": "ok" if copy_ok else "mismatch",
            })
        elif any(s["reason"] == "sha256 mismatch" for s in scored):
            # All-present-but-mismatched roots exist — a corrupt/stale
            # upstream is a finding, distinct from absent artifacts.
            rec["status"] = "mismatch"
            for s in scored:
                if s["reason"] == "sha256 mismatch":
                    rec.setdefault("mismatch_evidence", []).append(
                        {"root": s["root"],
                         "files": [
                             {"staged": f["staged"],
                              "sha256_expected": f["sha256_expected"],
                              "sha256_source": f["sha256_source"]}
                             for f in s["files"]
                             if f["match"] is False]})
        out[group] = rec
    return out


def upstream_crosscheck(flow_census, accuracy_census) -> dict:
    """The accuracy census's inputs.upstream.jpeg.files[] records the
    same six sha256s as the flow census fields — a disagreement
    between the two committed censuses is itself a finding."""
    files = []
    agree = True
    acc_files = dig(accuracy_census, "inputs.upstream.jpeg.files") or []
    acc_by_upstream = {
        f.get("upstream"): f.get("sha256")
        for f in acc_files if isinstance(f, dict)
    }
    for f in UPSTREAM_GROUPS["flow"]["files"]:
        flow_sha = dig(flow_census, f["oracle"])
        acc_sha = acc_by_upstream.get(f["upstream"])
        ok = bool(flow_sha and acc_sha and flow_sha == acc_sha)
        if not ok:
            agree = False
        files.append({
            "upstream": f["upstream"],
            "flow_census_sha256": flow_sha,
            "accuracy_census_sha256": acc_sha,
            "agree": ok,
        })
    return {"agree": agree, "files": files}


def committed_verdict(records: list, upstream: dict,
                      crosscheck: dict) -> str:
    if any(not r["present"] for r in records):
        return "missing"
    if any(r["match"] is False for r in records):
        return "mismatch"
    if any(r.get("parse_ok") is False for r in records):
        return "mismatch"
    for group, rec in upstream.items():
        if rec["status"] == "missing":
            return "missing"
        if rec["status"] == "mismatch":
            return "mismatch"
        if any(not f["match"] for f in rec["files"]):
            return "mismatch"
    if crosscheck is not None and not crosscheck.get("agree"):
        return "mismatch"
    return "ok"


def cmd_artifacts() -> int:
    ART_DIR.mkdir(parents=True, exist_ok=True)
    records = measure_committed_inputs()
    upstream = resolve_upstream()
    flow_census = _load_oracle_census(FLOW_CENSUS)
    accuracy_census = _load_oracle_census(ACCURACY_CENSUS)
    crosscheck = (
        upstream_crosscheck(flow_census, accuracy_census)
        if flow_census is not None and accuracy_census is not None
        else {"agree": None, "files": [],
              "error": "oracle census unparsable"}
    )
    verdict = committed_verdict(records, upstream, crosscheck)
    payload = {
        "verdict": verdict,
        "generated_at": iso_now(),
        "probe": "jpeg-guide-optimism-probe",
        "committed": records,
        "upstream": upstream,
        "upstream_crosscheck": crosscheck,
    }
    tmp = ART_DIR / "artifacts.json.tmp"
    tmp.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n")
    os.replace(tmp, ARTIFACTS_JSON)
    print(verdict)
    return 0 if verdict == "ok" else 1


def artifacts_verdict_now() -> str:
    data = read_json(ARTIFACTS_JSON)
    if not isinstance(data, dict):
        return "missing"
    return str(data.get("verdict") or "missing")


def artifacts_block() -> dict | None:
    return read_json(ARTIFACTS_JSON) if ARTIFACTS_JSON.is_file() else None


# ---------------------------------------------------------------------------
# extract — per-net DEF geometry, guide-implied wirelength/vias, SPEF RC
# ---------------------------------------------------------------------------

# Statement keywords for the decl/statement line classification
# (metrics.md §1.1). Decl continuation lines start with `(` and never
# match; `+ USE`/`+ NONDEFAULTRULE`-style attributes are not in the
# set.
STMT_KEYWORDS = {
    "ROUTED", "NEW", "FIXED", "COVER", "COVERED", "SHAPE", "MASK",
    "FOLLOWPIN", "STRIPE", "VIRTUAL", "ANTENNA", "END",
}
# Bare non-NEW statement keywords — metrics.md §1.2's exact
# other_statements list (expected 0 in both files; any nonzero
# count is warning evidence, not a parse failure).
OTHER_STMT_KEYWORDS = {
    "FIXED", "COVER", "SHAPE", "FOLLOWPIN", "STRIPE", "VIRTUAL",
    "ANTENNA", "END", "MASK",
}

CLOCK_CELL_PATTERNS = ("*clkbuf*", "*clkinv*", "*clkinvlp*", "*bufinv*")


def _is_clock_celltype(celltype: str) -> bool:
    return any(fnmatch.fnmatch(celltype, pat)
               for pat in CLOCK_CELL_PATTERNS)


def _split_decl_stmt(entry: str):
    """Split one nets_entries record into (decl_text, stmt_text):
    decl = lines before the first routing-statement line; stmt =
    the rest (metrics.md §1.1)."""
    lines = entry.splitlines()
    idx = len(lines)
    for i, ln in enumerate(lines):
        s = ln.strip()
        if not s:
            continue
        t = s[1:].strip() if s.startswith("+") else s
        tok = t.split(None, 1)[0] if t else ""
        if tok in STMT_KEYWORDS:
            idx = i
            break
    return "\n".join(lines[:idx]), "\n".join(lines[idx:])


def _decl_pins(decl_text: str):
    """Pin-connection groups in the decl region: every `( … )` group
    counts as one fanout_pins (includes the driver and `( PIN name )`
    port groups — uniform off-by-one, documented). Returns
    (fanout_pins, [instance names])."""
    groups = re.findall(r"\(([^()]*)\)", decl_text)
    insts = []
    for g in groups:
        fields = g.split()
        if fields and fields[0] != "PIN":
            insts.append(fields[0])
    return len(groups), insts


def _parse_net_statements(stmt_text: str, net_name: str) -> dict:
    """Per-net routed-path walk — emit_flow_probe._parse_path_taper's
    token loop verbatim (same keyword handling, `*`/last-point
    semantics, point/RECT/via-token rules, non-Manhattan and
    malformed-grammar _def_fails) plus exactly two additions:
    (a) the layer token at each ROUTED/NEW/FIXED/COVER keyword is
    captured into cur_layer so wire segments attribute to
    wl_dbu_by_layer[cur_layer]; (b) rect_records / other_statements
    / third_coord_points are counted as evidence. Wirelength and
    via totals therefore reconcile exactly against
    def_metrics_sky130's independent re-parse."""
    wl_by_layer = {}
    wl_total = 0
    via_names = {}
    via_count = 0
    rect_records = 0
    other_statements = 0
    third_coord_points = 0
    last_point = None
    seg_prev = None
    cur_layer = None
    tokens = re.sub(r"([();])", r" \1 ", stmt_text).split()
    i = 0
    n = len(tokens)
    while i < n:
        tok = tokens[i]
        if tok == ";":
            i += 1
            break
        if tok == "+":
            kw = tokens[i + 1] if i + 1 < n else ""
            if kw in ("ROUTED", "COVERED", "FIXED"):
                if i + 2 >= n:
                    _def_fail(
                        f"net {net_name}: +{kw} without layer token")
                cur_layer = tokens[i + 2]
                i += 3
                if i < n and re.fullmatch(r"\d+", tokens[i]):
                    i += 1
                seg_prev = None
                if kw != "ROUTED":
                    other_statements += 1
                continue
            if kw in ("SHAPE", "MASK"):
                i += 3
                other_statements += 1
                continue
            _def_fail(
                f"net {net_name}: unrecognized +{kw} in routed path: "
                f"{' '.join(tokens[max(0, i - 4):i + 8])!r}")
        elif tok == "NEW":
            if i + 1 >= n:
                _def_fail(f"net {net_name}: NEW without layer token")
            cur_layer = tokens[i + 1]
            i += 2
            if i < n and re.fullmatch(r"\d+", tokens[i]):
                i += 1
            seg_prev = None
        elif tok == "TAPER":
            # sky130 OpenROAD write_def emits `NEW <layer> TAPER ...`
            # — TAPER is a segment/via attribute carrying no geometry
            # of its own (same consumption as _parse_path_taper).
            i += 1
            continue
        elif tok in OTHER_STMT_KEYWORDS:
            # Bare non-NEW statement keywords — grammar not present in
            # either routed DEF (verified); counted as evidence, never
            # a parse failure. The following tokens still walk
            # normally, so any real divergence shows up in the
            # def_crosscheck totals.
            other_statements += 1
            i += 1
            seg_prev = None
            continue
        elif tok == "(":
            j = i + 1
            coords = []
            while j < n and tokens[j] != ")":
                coords.append(tokens[j])
                j += 1
            if j >= n or len(coords) not in (2, 3):
                _def_fail(f"net {net_name}: malformed point at token {i}: "
                          f"{' '.join(tokens[i:i + 7])!r}")
            if len(coords) == 3:
                third_coord_points += 1
                if coords[2] == "*":
                    _def_fail(
                        f"net {net_name}: '*' extension coordinate: "
                        f"{' '.join(coords)!r}")
                if int(coords[2]) != 0:
                    _def_fail(
                        f"net {net_name}: nonzero wire-extension value "
                        f"{coords[2]!r} (tapered wire is unmeasured grammar)")
            xy = []
            for axis, t in enumerate(coords[:2]):
                if t == "*":
                    if last_point is None:
                        _def_fail(
                            f"net {net_name}: '*' coordinate with no "
                            "previous point")
                    xy.append(last_point[axis])
                else:
                    xy.append(int(t))
            pt = (xy[0], xy[1])
            if seg_prev is not None:
                dx, dy = abs(pt[0] - seg_prev[0]), abs(pt[1] - seg_prev[1])
                if dx and dy:
                    _def_fail(
                        f"net {net_name}: non-Manhattan segment "
                        f"{seg_prev} -> {pt} in routed path")
                seglen = dx + dy
                if cur_layer is None:
                    _def_fail(
                        f"net {net_name}: wire segment before any "
                        "layer keyword")
                wl_by_layer[cur_layer] = wl_by_layer.get(cur_layer, 0) + seglen
                wl_total += seglen
            seg_prev = pt
            last_point = pt
            i = j + 1
        elif tok == "RECT":
            # Pin-access patch after a point: RECT ( dx1 dy1 dx2 dy2 ),
            # zero path length like a via token.
            if (i + 6 >= n or tokens[i + 1] != "("
                    or tokens[i + 6] != ")"):
                _def_fail(
                    f"net {net_name}: malformed RECT at token {i}: "
                    f"{' '.join(tokens[i:i + 8])!r}")
            rect_records += 1
            i += 7
        elif tok in PATH_KEYWORDS or tok == ")":
            _def_fail(
                f"net {net_name}: unexpected token {tok!r} in routed path")
        elif re.fullmatch(r"[A-Za-z_][\w.\[\]/:]*", tok):
            via_names[tok] = via_names.get(tok, 0) + 1
            via_count += 1
            i += 1
        else:
            _def_fail(
                f"net {net_name}: unrecognized token {tok!r} in routed path")
    return {
        "wl_dbu_total": wl_total,
        "wl_dbu_by_layer": wl_by_layer,
        "via_count": via_count,
        "via_names": via_names,
        "rect_records": rect_records,
        "other_statements": other_statements,
        "third_coord_points": third_coord_points,
    }


def _parse_components_clock(text: str):
    """COMPONENTS pass -> (clock-cell instance name set, instance
    count). Clock-cell family: celltype matching *clkbuf*|*clkinv*|
    *clkinvlp*|*bufinv* — the flow probe's Tcl rule ported (plain
    inverters and inv_* dummy loads are NOT clock cells)."""
    m = re.search(r"^COMPONENTS \d+ ;(.*?)^END COMPONENTS",
                  text, re.M | re.S)
    cells = set()
    if not m:
        return cells
    for cm in re.finditer(r"(?m)^\s+- (\S+)\s+(\S+)", m.group(1)):
        inst, celltype = cm.group(1), cm.group(2)
        if _is_clock_celltype(celltype):
            cells.add(inst)
    return cells


def _parse_gcellgrid(text: str):
    """GCELLGRID X/Y -> {origin, step, count} per axis (metrics.md
    §1.4)."""
    out = {}
    for axis in ("X", "Y"):
        m = re.search(
            rf"^GCELLGRID {axis} (\d+) DO (\d+) STEP (\d+)\s*;",
            text, re.M)
        if m is None:
            _def_fail(f"DEF GCELLGRID {axis} line not found")
        out[axis.lower()] = {
            "origin": int(m.group(1)),
            "count": int(m.group(2)),
            "step": int(m.group(3)),
        }
    return out


def _grid_block(grid) -> dict:
    return {
        "step_x_dbu": grid["x"]["step"],
        "step_y_dbu": grid["y"]["step"],
        "origin": [grid["x"]["origin"], grid["y"]["origin"]],
        "nx": grid["x"]["count"],
        "ny": grid["y"]["count"],
    }


def _context_grid(def_path: Path):
    """GCELLGRID of a context DEF (the cts-legalized DEF) for the
    grid-agreement cross-check; None when absent/unparsable."""
    if not def_path.is_file():
        return None
    try:
        text = def_path.read_text(errors="replace")
        return _grid_block(_parse_gcellgrid(text))
    except Exception:
        return None


def parse_routed_def(def_path: Path, chain: str,
                     context_def: Path,
                     flow_census) -> dict:
    """Routed DEF -> per-net geometric ground truth
    (metrics.md §1). Returns the extract record; the per-net list is
    written to extract/def/<chain>.json by the caller."""
    t0 = time.monotonic()
    rec = {
        "chain": chain,
        "source": file_stamp(def_path),
        "context_def": file_stamp(context_def),
        "parse_status": "ok",
        "error": None,
        "nets_header": None,
        "nets_parsed": 0,
        "units_dbu_per_micron": None,
        "grid": None,
        "def_grid_agrees": None,
        "context_grid": None,
        "clock_cells": 0,
        "clock_nets": 0,
        "clock_classification_check": None,
        "totals": {},
        "via_names_total": {},
        "def_crosscheck": None,
        "nets": [],
        "runtime_s": None,
    }
    try:
        text = def_path.read_text(errors="replace")
        rec["units_dbu_per_micron"] = def_units(text)
        header = re.search(r"^NETS (\d+) ;", text, re.M)
        rec["nets_header"] = int(header.group(1)) if header else None
        grid = _parse_gcellgrid(text)
        rec["grid"] = _grid_block(grid)
        rec["context_grid"] = _context_grid(context_def)
        # Three-state: the ref chain's legalized DEF carries no
        # GCELLGRID section at all (different writer path) — an
        # absent context grid is "unverifiable" (None), not a
        # disagreement.
        rec["def_grid_agrees"] = (
            None if rec["context_grid"] is None
            else rec["context_grid"] == rec["grid"])
        clock_cells = _parse_components_clock(text)
        rec["clock_cells"] = len(clock_cells)

        nets = []
        tot = {"wl_dbu": 0, "via_count": 0, "rect_records": 0,
               "other_statements": 0, "third_coord_points": 0}
        via_names_total = {}
        clock_nets = 0
        nets_routed = 0
        for entry in nets_entries(text):
            raw_name = entry.split()[0]
            name = unescape_guide_name(raw_name)
            if "+ ROUTED" in entry:
                nets_routed += 1
            decl_text, stmt_text = _split_decl_stmt(entry)
            fanout, insts = _decl_pins(decl_text)
            is_clock = any(i in clock_cells for i in insts)
            if is_clock:
                clock_nets += 1
            stm = _parse_net_statements(stmt_text, name)
            for vn, n in stm["via_names"].items():
                via_names_total[vn] = via_names_total.get(vn, 0) + n
            tot["wl_dbu"] += stm["wl_dbu_total"]
            tot["via_count"] += stm["via_count"]
            tot["rect_records"] += stm["rect_records"]
            tot["other_statements"] += stm["other_statements"]
            tot["third_coord_points"] += stm["third_coord_points"]
            nets.append({
                "name": name,
                "fanout_pins": fanout,
                "is_clock": is_clock,
                "wl_dbu_total": stm["wl_dbu_total"],
                "wl_dbu_by_layer": stm["wl_dbu_by_layer"],
                "via_count": stm["via_count"],
                "via_names": stm["via_names"],
                "rect_records": stm["rect_records"],
                "other_statements": stm["other_statements"],
                "third_coord_points": stm["third_coord_points"],
            })
        rec["nets"] = nets
        rec["nets_parsed"] = len(nets)
        rec["clock_nets"] = clock_nets
        rec["totals"] = tot
        rec["via_names_total"] = via_names_total

        # Independent cross-check: the flow probe's proven
        # _parse_path_taper totals over the same file — integer
        # quantities, exact equality or a bug (AGENTS.md lesson 5).
        try:
            x = def_metrics_sky130(def_path)
            rec["def_crosscheck"] = {
                "wl_match": x["wirelength_dbu"] == tot["wl_dbu"],
                "via_match": x["via_count_total"] == tot["via_count"],
                "via_names_match": x["vias_per_name"] == via_names_total,
                "expected": {
                    "wirelength_dbu": x["wirelength_dbu"],
                    "via_count_total": x["via_count_total"],
                    "vias_per_name": x["vias_per_name"],
                    "nets_total": x["nets_total"],
                    "nets_routed": x["nets_routed"],
                },
                "actual": {
                    "wirelength_dbu": tot["wl_dbu"],
                    "via_count_total": tot["via_count"],
                    "vias_per_name": via_names_total,
                    "nets_total": rec["nets_parsed"],
                    "nets_routed": nets_routed,
                },
            }
        except Exception as e:
            rec["def_crosscheck"] = {
                "error": f"{type(e).__name__}: {e}",
                "wl_match": None, "via_match": None,
                "via_names_match": None,
            }

        # Clock classification vs the flow census's Tcl-rule counts —
        # cross-evidence; a mismatch is a warning, not a block.
        exp_nets = dig(flow_census, f"analysis.{chain}.clock_net.count")
        exp_cells = dig(flow_census,
                        f"analysis.{chain}.census.clock_cell_instances")
        rec["clock_classification_check"] = {
            "clock_nets_def": clock_nets,
            "clock_nets_expected": exp_nets,
            "clock_nets_match": (
                clock_nets == exp_nets if exp_nets is not None else None),
            "clock_cells_def": len(clock_cells),
            "clock_cells_expected": exp_cells,
            "clock_cells_match": (
                len(clock_cells) == exp_cells
                if exp_cells is not None else None),
        }
    except DefParseError as e:
        rec["parse_status"] = "error"
        rec["error"] = str(e)[:500]
        rec["nets"] = []
    except Exception as e:
        rec["parse_status"] = "error"
        rec["error"] = f"{type(e).__name__}: {e}"[:500]
        rec["nets"] = []
    rec["runtime_s"] = round(time.monotonic() - t0, 3)
    return rec


def _tdiv(a: int, b: int) -> int:
    """Rust i32 `/` — truncation toward zero. Guide box coordinates
    are non-negative so this equals `//`, kept exact regardless."""
    q = abs(a) // abs(b)
    return q if (a < 0) == (b < 0) else -q


def tlef_routing_layers(tlef_path: Path):
    """Routing-layer order from the stamped sky130 tech LEF: `LAYER
    <name>` blocks with `TYPE ROUTING` in file order ->
    ({name: rank}, [name by rank])."""
    text = tlef_path.read_text(errors="replace")
    rank = {}
    names = []
    for m in re.finditer(r"(?ms)^LAYER\s+(\S+)\s*\n(.*?)^END\b", text):
        name, body = m.group(1), m.group(2)
        if re.search(r"(?m)^\s*TYPE\s+ROUTING\b", body):
            rank[name] = len(names)
            names.append(name)
    return rank, names


def _gseg_is_via(s) -> bool:
    return s[0] == s[3] and s[1] == s[4]


def guide_net_implied(boxes, tw: int, th: int,
                      layer_rank: dict, rank_names: list):
    """boxToGlobalRouting segment emission + updateVias pairing for
    one net (metrics.md §2; parasitics.rs:894-935 ported verbatim —
    the two `while`s are sequential, not exclusive). Returns
    (record, error)."""
    segs = []
    for (xl, yl, xh, yh, layer) in boxes:
        l = layer_rank.get(layer)
        if l is None:
            return None, (f"guide layer {layer!r} absent from the "
                          "TLEF routing rank map")
        x0 = tw * _tdiv(xl, tw) + tw // 2
        y0 = th * _tdiv(yl, th) + th // 2
        x1 = tw * _tdiv(xh, tw) - tw // 2
        y1 = th * _tdiv(yh, th) - th // 2
        if x0 == x1 and y0 == y1:
            segs.append([x0, y0, l, x1, y1, l])
        while y0 == y1 and x0 + tw <= x1:
            segs.append([x0, y0, l, x0 + tw, y0, l])
            x0 += tw
        while x0 == x1 and y0 + th <= y1:
            segs.append([x0, y0, l, x0, y0 + th, l])
            y0 += th

    # updateVias: one forward pass over consecutive pairs; a
    # zero-length segment adjacent to a wire one layer up becomes a
    # via (s1.l1 = s2.l0); symmetrically a zero-length s2 below
    # s1's layer is raised (s2.l0 = s1.l1).
    for i in range(len(segs) - 1):
        s1, s2 = segs[i], segs[i + 1]
        if (_gseg_is_via(s1) and s1[2] + 1 == s2[2]
                and ((s1[0], s1[1]) == (s2[0], s2[1])
                     or (s1[0], s1[1]) == (s2[3], s2[4]))):
            s1[5] = s2[2]
        elif (_gseg_is_via(s2) and s2[2] + 1 == s1[2]
                and ((s2[0], s2[1]) == (s1[0], s1[1])
                     or (s2[0], s2[1]) == (s1[3], s1[4]))):
            s2[2] = s1[5]

    wl_by_layer = {}
    via_count = 0
    stub_selfloops = 0
    via_pairs = {}
    wl_total = 0
    for s in segs:
        seglen = abs(s[3] - s[0]) + abs(s[4] - s[1])
        if seglen:
            lname = rank_names[s[2]]
            wl_by_layer[lname] = wl_by_layer.get(lname, 0) + seglen
            wl_total += seglen
        elif s[2] != s[5]:
            via_count += 1
            key = f"{rank_names[s[2]]}_to_{rank_names[s[5]]}"
            via_pairs[key] = via_pairs.get(key, 0) + 1
        else:
            stub_selfloops += 1
    return {
        "implied_wl_dbu_total": wl_total,
        "implied_wl_dbu_by_layer": wl_by_layer,
        "implied_via_count": via_count,
        "implied_stub_selfloops": stub_selfloops,
        "implied_via_pairs": via_pairs,
        "n_boxes": len(boxes),
        "n_segments": len(segs),
    }, None


def parse_guide(path: Path, chain: str, grid: dict,
                layer_rank: dict, rank_names: list) -> dict:
    """Guide file -> per-net guide-implied wirelength + vias
    (metrics.md §2)."""
    t0 = time.monotonic()
    rec = {
        "chain": chain,
        "source": file_stamp(path),
        "parse_status": "ok",
        "error": None,
        "grid": grid,
        "layer_rank": layer_rank,
        "nets_parsed": 0,
        "nets_with_errors": 0,
        "implied_wl_total": 0,
        "implied_via_total": 0,
        "implied_stub_total": 0,
        "implied_wl_selfcheck": None,
        "nets": [],
        "runtime_s": None,
    }
    try:
        parsed = _parse_guide_file(path)
        pstatus = parsed.get("parse_status")
        if pstatus != "ok":
            rec["parse_status"] = ("missing" if pstatus == "missing"
                                   else "error")
            rec["error"] = (f"parse_guide_file: "
                            f"{parsed.get('error')}")[:500]
            rec["runtime_s"] = round(time.monotonic() - t0, 3)
            return rec
        if not grid or not grid.get("step_x_dbu") \
                or not grid.get("step_y_dbu"):
            rec["parse_status"] = "error"
            rec["error"] = "routed-DEF grid unavailable — cannot " \
                           "evaluate boxToGlobalRouting"
            rec["runtime_s"] = round(time.monotonic() - t0, 3)
            return rec
        tw = grid["step_x_dbu"]
        th = grid["step_y_dbu"]
        nets = []
        for _raw_name, key, boxes in parsed.get("nets") or []:
            # parse_guide_file already returns key =
            # unescape_guide_name(name) — the canonical join key;
            # a second unescape would corrupt names containing
            # literal backslash sequences.
            name = key
            implied, err = guide_net_implied(
                boxes, tw, th, layer_rank, rank_names)
            if err is not None:
                rec["nets_with_errors"] += 1
                nets.append({
                    "name": name,
                    "parse_status": "error",
                    "error": err,
                    "n_boxes": len(boxes),
                })
                continue
            implied["parse_status"] = "ok"
            implied["error"] = None
            nets.append({"name": name, **implied})
            rec["implied_wl_total"] += implied["implied_wl_dbu_total"]
            rec["implied_via_total"] += implied["implied_via_count"]
            rec["implied_stub_total"] += implied["implied_stub_selfloops"]
        rec["nets"] = nets
        rec["nets_parsed"] = len(nets)
        # Per-net errors are counted, not fatal (metrics.md §2.2) —
        # but when EVERY net fails (e.g. an empty TLEF rank map),
        # the file produced no usable metrics: escalate to a file
        # parse_status error so first_blocking_class reports
        # guide_parse rather than a silent analysis degrade.
        if nets and rec["nets_with_errors"] == len(nets):
            rec["parse_status"] = "error"
            rec["error"] = ("all parsed nets failed per-net "
                            "evaluation (first: "
                            f"{nets[0].get('error')})")[:500]
        expected = IMPLIED_WL_EXPECTED.get(chain)
        rec["implied_wl_selfcheck"] = {
            "expected_wl_dbu": expected,
            "actual_wl_dbu": rec["implied_wl_total"],
            "match": (rec["implied_wl_total"] == expected
                      if expected is not None else None),
        }
    except Exception as e:
        rec["parse_status"] = "error"
        rec["error"] = f"{type(e).__name__}: {e}"[:500]
        rec["nets"] = []
    rec["runtime_s"] = round(time.monotonic() - t0, 3)
    return rec


# ---------------------------------------------------------------------------
# SPEF -> per-net RC (metrics.md §3)
# ---------------------------------------------------------------------------

RE_SPEF_UNIT = re.compile(r"^\*([A-Z_]+)\s+([0-9.eE+-]+)\s+(\S+)")
RE_NAME_MAP_ENTRY = re.compile(r"^\*(\d+)\s+(\S.*)$")
RE_D_NET = re.compile(r"^\*D_NET\s+(\S+)\s+(\S+)")

CAP_UNIT_TO_PF = {"PF": 1.0, "FF": 1e-6, "NF": 1e3, "UF": 1e6}
RES_UNIT_TO_KOHM = {"OHM": 1e-3, "KOHM": 1.0}


def parse_spef(path: Path, chain: str, stage: str) -> dict:
    """SPEF -> per-net {cap_pf, res_kohm_sum, entry counts}
    (metrics.md §3.1). Unit headers normalize cap to PF and
    resistance to KOHM; *NAME_MAP resolves `*D_NET *n` refs
    (routed SPEFs only); *CAP 4-field entries are coupling caps —
    counted, never summed (the *D_NET header cap is the
    authoritative per-net total)."""
    t0 = time.monotonic()
    rec = {
        "chain": chain,
        "stage": stage,
        "source": file_stamp(path),
        "parse_status": "ok",
        "error": None,
        "units": {},
        "name_map_entries": 0,
        "nets_parsed": 0,
        "nets_with_errors": 0,
        "totals": {},
        "nets": [],
        "runtime_s": None,
    }
    try:
        if not path.is_file():
            rec["parse_status"] = "missing"
            rec["error"] = "file absent"
            rec["runtime_s"] = round(time.monotonic() - t0, 3)
            return rec
        cap_factor = None
        res_factor = None
        name_map = {}
        in_name_map = False
        nets = []
        cur = None
        section = None
        unit_missing = []
        unit_unknown = []
        for raw in path.read_text(errors="replace").splitlines():
            s = raw.strip()
            if not s:
                continue
            if in_name_map:
                m = RE_NAME_MAP_ENTRY.match(s)
                if m:
                    name_map[int(m.group(1))] = m.group(2).strip()
                    continue
                in_name_map = False
            if s.startswith("*"):
                if s == "*NAME_MAP":
                    in_name_map = True
                    continue
                if s == "*D_NET" or s.startswith("*D_NET "):
                    m = RE_D_NET.match(s)
                    raw_name = m.group(1) if m else ""
                    cap_tok = m.group(2) if m else "0"
                    nm = re.fullmatch(r"\*(\d+)", raw_name)
                    name = None
                    err = None
                    if m is None:
                        err = "malformed *D_NET line"
                    elif nm:
                        name = name_map.get(int(nm.group(1)))
                        if name is None:
                            err = (f"unresolvable *NAME_MAP ref "
                                   f"{raw_name!r}")
                    else:
                        name = raw_name
                    name = unescape_guide_name(name) if name else raw_name
                    try:
                        cap_pf = (float(cap_tok) * cap_factor
                                  if cap_factor is not None else None)
                    except ValueError:
                        cap_pf = None
                        err = (err or "") + " non-numeric *D_NET cap"
                    cur = {
                        "name": name,
                        "cap_pf": cap_pf,
                        "res_kohm_sum": 0.0,
                        "res_selfloop_entries": 0,
                        "res_selfloop_kohm": 0.0,
                        "cap_entries": 0,
                        "coupling_cap_entries": 0,
                        "cap_malformed": 0,
                        "res_entries": 0,
                        "res_malformed": 0,
                        "parse_status": "error" if err else "ok",
                        "error": err.strip() or None if err else None,
                    }
                    nets.append(cur)
                    section = None
                    continue
                if s == "*CONN":
                    section = "conn"
                    continue
                if s == "*CAP":
                    section = "cap"
                    continue
                if s == "*RES":
                    section = "res"
                    continue
                if s == "*END":
                    section = None
                    cur = None
                    continue
                um = RE_SPEF_UNIT.match(s)
                if um:
                    tag, num, unit = um.group(1), um.group(2), um.group(3)
                    rec["units"][tag] = f"{num} {unit}"
                    if tag == "C_UNIT":
                        if unit in CAP_UNIT_TO_PF:
                            cap_factor = float(num) * CAP_UNIT_TO_PF[unit]
                        else:
                            unit_unknown.append(f"C_UNIT {num} {unit}")
                    elif tag == "R_UNIT":
                        if unit in RES_UNIT_TO_KOHM:
                            res_factor = float(num) * RES_UNIT_TO_KOHM[unit]
                        else:
                            unit_unknown.append(f"R_UNIT {num} {unit}")
                    continue
                # *PORTS, *P/*I/*G conn lines, *L, headers — ignored.
                continue
            # Bare line: a *CAP/*RES entry inside a net block.
            if cur is None or section is None:
                continue
            fields = s.split()
            if section == "cap":
                if len(fields) == 3:
                    cur["cap_entries"] += 1
                elif len(fields) == 4:
                    cur["coupling_cap_entries"] += 1
                else:
                    cur["cap_malformed"] += 1
            elif section == "res":
                if len(fields) == 4:
                    try:
                        rval = (float(fields[3]) * res_factor
                                if res_factor is not None else 0.0)
                        cur["res_kohm_sum"] += rval
                        cur["res_entries"] += 1
                        if fields[1] == fields[2]:
                            cur["res_selfloop_entries"] += 1
                            cur["res_selfloop_kohm"] += rval
                    except ValueError:
                        cur["res_malformed"] += 1
                else:
                    cur["res_malformed"] += 1
        rec["name_map_entries"] = len(name_map)
        for tag in ("T_UNIT", "C_UNIT", "R_UNIT"):
            if tag not in rec["units"]:
                unit_missing.append(tag)
        if unit_unknown:
            rec["parse_status"] = "error"
            rec["error"] = ("unknown SPEF units: "
                            + ", ".join(unit_unknown))[:500]
        elif unit_missing:
            rec["parse_status"] = "error"
            rec["error"] = ("missing SPEF unit headers: "
                            + ", ".join(unit_missing))[:500]
        rec["nets"] = nets
        rec["nets_parsed"] = len(nets)
        rec["nets_with_errors"] = sum(
            1 for n in nets if n.get("parse_status") == "error")
        # Same wholesale-escalation rule as the guide parser: every
        # net failing (e.g. NAME_MAP absent for an all-`*n` file)
        # means the file carries no usable RC — file-level error.
        if rec["parse_status"] == "ok" and nets \
                and rec["nets_with_errors"] == len(nets):
            rec["parse_status"] = "error"
            rec["error"] = ("all parsed nets failed per-net "
                            "evaluation (first: "
                            f"{nets[0].get('error')})")[:500]
        tot = {"cap_pf": 0.0, "res_kohm_sum": 0.0,
               "res_selfloop_entries": 0, "res_selfloop_kohm": 0.0,
               "cap_entries": 0, "coupling_cap_entries": 0,
               "res_entries": 0, "cap_malformed": 0,
               "res_malformed": 0}
        for n in nets:
            for k in tot:
                v = n.get(k)
                if isinstance(v, (int, float)):
                    tot[k] += v
        rec["totals"] = tot
    except Exception as e:
        rec["parse_status"] = "error"
        rec["error"] = f"{type(e).__name__}: {e}"[:500]
        rec["nets"] = []
    rec["runtime_s"] = round(time.monotonic() - t0, 3)
    return rec


def _write_json(path: Path, payload, indent: int = 2) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.parent / (path.name + ".tmp")
    tmp.write_text(json.dumps(payload, indent=indent, sort_keys=True)
                   + "\n")
    os.replace(tmp, path)


def _write_jsonl(path: Path, records) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.parent / (path.name + ".tmp")
    with open(tmp, "w") as f:
        for r in records:
            f.write(json.dumps(r, sort_keys=True) + "\n")
    os.replace(tmp, path)


def _extract_public(rec: dict) -> dict:
    """Compact per-source record for extract.json / comparison."""
    out = {k: v for k, v in rec.items() if k != "nets"}
    out["nets_emitted"] = len(rec.get("nets") or [])
    return out


def _stub_spef_check(chain: str, sources: dict) -> dict:
    """implied_stub_selfloops (updateVias port) vs self-loop *RES
    entries in the chain's guide SPEF — expected exact equality."""
    guide = sources.get(f"guide.{chain}") or {}
    spef = sources.get(f"spef.{chain}.guide") or {}
    stubs = guide.get("implied_stub_total")
    spef_self = ((spef.get("totals") or {})
                 .get("res_selfloop_entries"))
    return {
        "implied_stub_selfloops": stubs,
        "spef_selfloop_res_entries": spef_self,
        "match": (stubs == spef_self
                  if stubs is not None and spef_self is not None
                  else None),
    }


def cmd_extract() -> int:
    if artifacts_verdict_now() != "ok":
        EXTRACT_DIR.mkdir(parents=True, exist_ok=True)
        (EXTRACT_DIR / "skipped.txt").write_text(
            "skipped: artifacts verdict != ok — run "
            "guide_optimism_probe.sh artifacts first\n")
        print("extract: skipped (artifacts verdict != ok)")
        return 1
    artifacts = artifacts_block() or {}
    EXTRACT_DIR.mkdir(parents=True, exist_ok=True)

    # TLEF stamp -> routing-layer rank map (guide via pairing).
    tlef_host = None
    for f in artifacts.get("committed") or []:
        if f.get("key") == "sky130_fd_sc_hd__nom.tlef":
            tlef_host = f.get("host_path")
    layer_rank, rank_names = {}, []
    tlef_error = None
    if tlef_host and Path(tlef_host).is_file():
        try:
            layer_rank, rank_names = tlef_routing_layers(Path(tlef_host))
        except Exception as e:
            tlef_error = f"{type(e).__name__}: {e}"
    else:
        tlef_error = "stamped TLEF path absent"

    flow_census = _load_oracle_census(FLOW_CENSUS)
    sources = {}
    warnings = []
    if tlef_error:
        warnings.append(f"tlef: {tlef_error}")

    # DEFs first — the guide implied model needs each chain's grid.
    grids = {}
    for chain in CHAINS:
        def_path = UPSTREAM_DIR / "flow" / chain / f"jpeg.drt.{chain}.def"
        ctx_path = (UPSTREAM_DIR / "flow" / chain
                    / "jpeg.cts.legalized.def")
        tag = f"def.{chain}"
        print(f"extract: routed DEF {chain} ...", flush=True)
        rec = parse_routed_def(def_path, chain, ctx_path, flow_census)
        grids[chain] = rec.get("grid")
        _write_json(EXTRACT_DIR / "def" / f"{chain}.json", rec,
                    indent=None)
        sources[tag] = _extract_public(rec)
        if rec.get("parse_status") != "ok":
            warnings.append(f"{tag}: parse_status={rec.get('parse_status')}"
                            f" {rec.get('error')}")
        xc = rec.get("def_crosscheck") or {}
        if xc.get("wl_match") is False or xc.get("via_match") is False \
                or xc.get("via_names_match") is False:
            warnings.append(
                f"{tag}: def_crosscheck mismatch "
                f"wl={xc.get('wl_match')} via={xc.get('via_match')} "
                f"via_names={xc.get('via_names_match')}")
        cc = rec.get("clock_classification_check") or {}
        if cc.get("clock_nets_match") is False \
                or cc.get("clock_cells_match") is False:
            warnings.append(
                f"{tag}: clock classification vs flow census "
                f"nets={cc.get('clock_nets_def')}/"
                f"{cc.get('clock_nets_expected')} "
                f"cells={cc.get('clock_cells_def')}/"
                f"{cc.get('clock_cells_expected')}")
        if rec.get("def_grid_agrees") is not True:
            warnings.append(
                f"{tag}: GCELLGRID vs context legalized DEF "
                f"agrees={rec.get('def_grid_agrees')}")
        t = rec.get("totals") or {}
        if t.get("other_statements") or t.get("third_coord_points") \
                or t.get("rect_records"):
            warnings.append(
                f"{tag}: evidence counters rect={t.get('rect_records')} "
                f"other={t.get('other_statements')} "
                f"third_coord={t.get('third_coord_points')}")

    for chain in CHAINS:
        guide_path = (UPSTREAM_DIR / "flow" / chain
                      / f"jpeg.{chain}.guide")
        tag = f"guide.{chain}"
        print(f"extract: guide {chain} ...", flush=True)
        rec = parse_guide(guide_path, chain, grids.get(chain),
                          layer_rank, rank_names)
        _write_json(EXTRACT_DIR / "guide" / f"{chain}.json", rec,
                    indent=None)
        sources[tag] = _extract_public(rec)
        if rec.get("parse_status") != "ok":
            warnings.append(f"{tag}: parse_status={rec.get('parse_status')}"
                            f" {rec.get('error')}")
        if rec.get("nets_with_errors"):
            warnings.append(
                f"{tag}: {rec['nets_with_errors']} nets with per-net "
                "errors (see extract/guide JSON)")
        sc = rec.get("implied_wl_selfcheck") or {}
        if sc.get("match") is False:
            warnings.append(
                f"{tag}: implied_wl_selfcheck "
                f"{sc.get('actual_wl_dbu')} != expected "
                f"{sc.get('expected_wl_dbu')}")

    for chain in CHAINS:
        for stage in ("guide", "routed"):
            spef_path = (UPSTREAM_DIR / "accuracy" / chain
                         / f"{stage}.spef")
            tag = f"spef.{chain}.{stage}"
            print(f"extract: SPEF {chain}.{stage} ...", flush=True)
            rec = parse_spef(spef_path, chain, stage)
            _write_json(EXTRACT_DIR / "spef" / f"{chain}.{stage}.json",
                        rec, indent=None)
            sources[tag] = _extract_public(rec)
            if rec.get("parse_status") != "ok":
                warnings.append(
                    f"{tag}: parse_status={rec.get('parse_status')} "
                    f"{rec.get('error')}")
            if rec.get("nets_with_errors"):
                warnings.append(
                    f"{tag}: {rec['nets_with_errors']} nets with "
                    "per-net errors")

    selfchecks = {
        "def_crosscheck": {
            chain: (sources.get(f"def.{chain}") or {}).get(
                "def_crosscheck") for chain in CHAINS},
        "implied_wl_totals": {
            chain: (sources.get(f"guide.{chain}") or {}).get(
                "implied_wl_selfcheck") for chain in CHAINS},
        "clock_net_counts": {
            chain: (sources.get(f"def.{chain}") or {}).get(
                "clock_classification_check") for chain in CHAINS},
        "grid": {
            chain: {
                "grid": (sources.get(f"def.{chain}") or {}).get("grid"),
                "def_grid_agrees": (sources.get(f"def.{chain}") or {})
                .get("def_grid_agrees"),
            } for chain in CHAINS},
        # The guide model's unpaired zero-length segments (stub
        # self-loops) should appear 1:1 as self-loop *RES entries in
        # the guide SPEF — an exact integer cross-check of the
        # updateVias port against the actual guide RC output.
        "stub_spef_crosscheck": {
            chain: _stub_spef_check(chain, sources)
            for chain in CHAINS},
    }
    for chain in CHAINS:
        chk = selfchecks["stub_spef_crosscheck"][chain]
        if chk.get("match") is False:
            warnings.append(
                f"stub_spef_crosscheck.{chain}: implied stubs "
                f"{chk.get('implied_stub_selfloops')} != guide SPEF "
                f"self-loop RES {chk.get('spef_selfloop_res_entries')}")
    payload = {
        "generated_at": iso_now(),
        "probe": "jpeg-guide-optimism-probe",
        "artifacts_verdict": artifacts_verdict_now(),
        "tlef": {"path": tlef_host, "layer_rank": layer_rank,
                 "rank_names": rank_names, "error": tlef_error},
        "sources": sources,
        "selfchecks": selfchecks,
        "warnings": warnings,
        "runtimes": {tag: rec.get("runtime_s")
                     for tag, rec in sources.items()},
    }
    _write_json(EXTRACT_JSON, payload)
    print(f"wrote {rel_design(EXTRACT_JSON)}")
    bad = [t for t, r in sources.items()
           if r.get("parse_status") not in ("ok", "missing")]
    return 0 if not bad else 1


# ---------------------------------------------------------------------------
# compare — join + question metrics
# ---------------------------------------------------------------------------

FANOUT_BUCKETS = ["1", "2", "3-4", "5-8", "9-16", "17-32", "33+"]
WL_BUCKETS = ["<20k", "20k-100k", "100k-500k", ">=500k"]


def fanout_bucket(pins) -> str:
    if pins is None:
        return "unknown"
    if pins <= 1:
        return "1"
    if pins == 2:
        return "2"
    if pins <= 4:
        return "3-4"
    if pins <= 8:
        return "5-8"
    if pins <= 16:
        return "9-16"
    if pins <= 32:
        return "17-32"
    return "33+"


def wl_bucket(wl) -> str:
    if wl is None:
        return "unknown"
    if wl < 20000:
        return "<20k"
    if wl < 100000:
        return "20k-100k"
    if wl < 500000:
        return "100k-500k"
    return ">=500k"


def _percentile(sorted_vals: list, q: float):
    """Linear-interpolation percentile — rank q*(n-1), floor/ceil
    interpolation (the sibling convention; ~6 lines stdlib, no
    numpy)."""
    n = len(sorted_vals)
    if n == 0:
        return None
    if n == 1:
        return sorted_vals[0]
    rank = q * (n - 1)
    lo = int(rank)
    hi = min(lo + 1, n - 1)
    frac = rank - lo
    return sorted_vals[lo] + (sorted_vals[hi] - sorted_vals[lo]) * frac


def _r6(v):
    return round(v, 6) if isinstance(v, float) else v


def _dist(values) -> dict:
    """{n, min, median, p90, max, mean} over the given numeric
    values (caller pre-filters Nones)."""
    vals = [v for v in values if isinstance(v, (int, float))]
    if not vals:
        return {"n": 0, "min": None, "median": None, "p90": None,
                "max": None, "mean": None}
    s = sorted(vals)
    n = len(s)
    return {
        "n": n,
        "min": _r6(s[0]),
        "median": _r6(_percentile(s, 0.50)),
        "p90": _r6(_percentile(s, 0.90)),
        "max": _r6(s[-1]),
        "mean": _r6(sum(s) / n),
    }


def _scope_dists(recs: list, value_fn) -> dict:
    """Distribution per scope: all + by_class{signal,clock} +
    by_fanout + by_wl_bucket. Every pre-registered bucket key is
    always emitted (empty -> n:0 null stats)."""
    def vals(rs):
        return [value_fn(r) for r in rs]

    def cls(name):
        return name == "clock"

    all_recs = recs
    by_class = {
        "signal": [r for r in recs if not cls(r.get("net_class"))],
        "clock": [r for r in recs if cls(r.get("net_class"))],
    }
    by_fanout = {b: [r for r in recs
                     if r.get("fanout_bucket") == b]
                 for b in FANOUT_BUCKETS}
    by_fanout["unknown"] = [r for r in recs
                            if r.get("fanout_bucket") == "unknown"]
    by_wl = {b: [r for r in recs if r.get("wl_bucket") == b]
             for b in WL_BUCKETS}
    by_wl["unknown"] = [r for r in recs
                        if r.get("wl_bucket") == "unknown"]
    return {
        "all": _dist(vals(all_recs)),
        "by_class": {c: _dist(vals(rs)) for c, rs in by_class.items()},
        "by_fanout": {b: _dist(vals(rs)) for b, rs in by_fanout.items()},
        "by_wl_bucket": {b: _dist(vals(rs)) for b, rs in by_wl.items()},
    }


def _class_dists(recs: list, value_fn) -> dict:
    """{all, by_class:{signal,clock}} only (Q3/Q4 shape)."""
    by_class = {
        "signal": [r for r in recs if r.get("net_class") != "clock"],
        "clock": [r for r in recs if r.get("net_class") == "clock"],
    }
    return {
        "all": _dist([value_fn(r) for r in recs]),
        "by_class": {c: _dist([value_fn(r) for r in rs])
                     for c, rs in by_class.items()},
    }


def _layer_order(extract_rank_names):
    """Canonical layer order for share maps: TLEF routing rank
    order, then any extras alphabetically."""
    return list(extract_rank_names or [])


def _chain_layer_metrics(recs, rank_names):
    """Q2: routed vs implied per-layer wirelength shares + deltas.
    Shape per census.md: the all-scope maps sit at the top level of
    q2_layers, per-class scopes under by_class. Every TLEF routing
    layer is always emitted (share 0 on a side with no wire) so the
    layer story is complete even when a layer carries no wire."""
    order = _layer_order(rank_names)
    seen = set(order)
    for r in recs:
        d = (r.get("def") or {}).get("wl_dbu_by_layer") or {}
        g = (r.get("guide") or {}).get("implied_wl_dbu_by_layer") or {}
        seen.update(d.keys())
        seen.update(g.keys())
    layers = [l for l in order]
    layers += sorted(l for l in seen if l not in order)

    def block(rs):
        routed_tot = sum(
            ((r.get("def") or {}).get("wl_dbu_total") or 0) for r in rs)
        implied_tot = sum(
            ((r.get("guide") or {}).get("implied_wl_dbu_total") or 0)
            for r in rs)
        routed_by = {l: 0 for l in layers}
        implied_by = {l: 0 for l in layers}
        for r in rs:
            d = (r.get("def") or {}).get("wl_dbu_by_layer") or {}
            g = (r.get("guide") or {}).get("implied_wl_dbu_by_layer") or {}
            for l in layers:
                routed_by[l] += d.get(l, 0)
                implied_by[l] += g.get(l, 0)
        routed_share = {
            l: (_r6(routed_by[l] / routed_tot)
                if routed_tot else None) for l in layers}
        implied_share = {
            l: (_r6(implied_by[l] / implied_tot)
                if implied_tot else None) for l in layers}
        delta_share = {
            l: (_r6(routed_share[l] - implied_share[l])
                if routed_share[l] is not None
                and implied_share[l] is not None else None)
            for l in layers}
        return {
            "routed_share": routed_share,
            "implied_share": implied_share,
            "delta_share": delta_share,
            "wl_dbu_by_layer": {
                "routed": {l: routed_by[l] for l in layers},
                "implied": {l: implied_by[l] for l in layers},
            },
            "wl_dbu_totals": {"routed": routed_tot,
                              "implied": implied_tot},
        }

    return {
        **block(recs),
        "by_class": {
            "signal": block([r for r in recs
                             if r.get("net_class") != "clock"]),
            "clock": block([r for r in recs
                            if r.get("net_class") == "clock"]),
        },
    }


def _q4_scope(rs):
    """One Q4 scope's stage totals: guide/routed sums + total
    ratios (metrics.md §5 Q4 — per class)."""
    def side(prefix):
        out = {"cap_pf": 0.0, "res_kohm_sum": 0.0,
               "res_selfloop_entries": 0, "res_selfloop_kohm": 0.0,
               "cap_entries": 0, "coupling_cap_entries": 0,
               "res_entries": 0, "cap_malformed": 0,
               "res_malformed": 0, "nets": 0}
        for r in rs:
            rec = r.get(prefix) or {}
            for k in out:
                if k == "nets":
                    continue
                v = rec.get(k)
                if isinstance(v, (int, float)):
                    out[k] += v
            out["nets"] += 1
        return out
    guide = side("guide_spef")
    routed = side("routed_spef")
    return {
        "guide": guide,
        "routed": routed,
        "cap_ratio_total": (
            _r6(routed["cap_pf"] / guide["cap_pf"])
            if guide["cap_pf"] else None),
        "res_ratio_total": (
            _r6(routed["res_kohm_sum"] / guide["res_kohm_sum"])
            if guide["res_kohm_sum"] else None),
    }


def _q4_totals(recs):
    """Q4 stage totals — all-scope maps at top level (census.md
    shape), per-class scopes under by_class (metrics.md §5)."""
    return {
        **_q4_scope(recs),
        "by_class": {
            "signal": _q4_scope([r for r in recs
                                 if r.get("net_class") != "clock"]),
            "clock": _q4_scope([r for r in recs
                                if r.get("net_class") == "clock"]),
        },
    }


def _q5_summary(recs):
    """Q5 clock-vs-signal decomposition summary per class."""
    out = {}
    for cls_name, rs in (
            ("signal", [r for r in recs
                        if r.get("net_class") != "clock"]),
            ("clock", [r for r in recs
                       if r.get("net_class") == "clock"])):
        out[cls_name] = {
            "nets": len(rs),
            "wl_ratio_median": _dist(
                [r.get("wl_ratio") for r in rs])["median"],
            "wl_delta_median_dbu": _dist(
                [r.get("wl_delta_dbu") for r in rs])["median"],
            "cap_ratio_median": _dist(
                [r.get("cap_ratio") for r in rs])["median"],
            "res_ratio_median": _dist(
                [r.get("res_ratio") for r in rs])["median"],
            "via_delta_median": _dist(
                [r.get("via_delta") for r in rs])["median"],
            "via_ratio_median": _dist(
                [r.get("via_ratio") for r in rs])["median"],
            "wl_dbu_total": sum(
                (r.get("def") or {}).get("wl_dbu_total") or 0
                for r in rs),
            "implied_wl_dbu_total": sum(
                (r.get("guide") or {}).get("implied_wl_dbu_total") or 0
                for r in rs),
            "cap_pf_guide_total": sum(
                (r.get("guide_spef") or {}).get("cap_pf") or 0.0
                for r in rs),
            "cap_pf_routed_total": sum(
                (r.get("routed_spef") or {}).get("cap_pf") or 0.0
                for r in rs),
            "res_kohm_guide_total": sum(
                (r.get("guide_spef") or {}).get("res_kohm_sum") or 0.0
                for r in rs),
            "res_kohm_routed_total": sum(
                (r.get("routed_spef") or {}).get("res_kohm_sum") or 0.0
                for r in rs),
        }
    return out


def _load_extract_product(kind: str, chain: str, stage: str = None):
    """Load one extract product; returns (record_or_None, reason)."""
    if kind == "def":
        path = EXTRACT_DIR / "def" / f"{chain}.json"
    elif kind == "guide":
        path = EXTRACT_DIR / "guide" / f"{chain}.json"
    elif kind == "spef":
        path = EXTRACT_DIR / "spef" / f"{chain}.{stage}.json"
    else:
        return None, f"unknown extract kind {kind}"
    if not path.is_file():
        return None, f"extract product absent: {rel_design(path)}"
    data = read_json(path)
    if not isinstance(data, dict):
        return None, f"extract product unparsable: {rel_design(path)}"
    if data.get("parse_status") not in (None, "ok"):
        return data, (f"parse_status={data.get('parse_status')}: "
                      f"{data.get('error')}")
    return data, None


def _net_map(rec: dict):
    """{name: net record} for one extract product."""
    out = {}
    dupes = 0
    for n in rec.get("nets") or []:
        name = n.get("name")
        if name is None:
            continue
        if name in out:
            dupes += 1
        out[name] = n
    return out, dupes


def _rec_ok(rec: dict) -> bool:
    """A joined-source record carries usable metrics: present and
    not marked parse_status error/missing (per-net errors keep
    parse_status='error' on the record itself)."""
    return bool(rec) and rec.get("parse_status") in (None, "ok")


def build_chain(chain: str, extract_meta: dict):
    """Join DEF x guide x guide-SPEF x routed-SPEF on canonical net
    name for one chain; returns (block, None) or (None, status).

    Degrade rule (census.md): a missing/unparsable extract product
    file -> the whole chain is null + reason; a product whose
    parse_status is error/missing is excluded from the join —
    coverage records the hole and first_blocking_class still
    reports the earliest stage failure."""
    specs = [(f"def.{chain}", "def", None),
             (f"guide.{chain}", "guide", None),
             (f"spef.{chain}.guide", "spef", "guide"),
             (f"spef.{chain}.routed", "spef", "routed")]
    products, missing_reasons = {}, {}
    for tag, kind, stage in specs:
        rec, reason = _load_extract_product(kind, chain, stage)
        products[tag] = rec
        if rec is None:
            missing_reasons[tag] = reason
    missing = [t for t, *_ in specs if products[t] is None]
    if missing:
        return None, {"status": "unavailable",
                      "reason": "missing/broken extract products: "
                                + ", ".join(f"{t} ({missing_reasons[t]})"
                                            for t in missing)}

    usable = {}
    excluded = {}
    dupes = {}
    for tag, *_ in specs:
        rec = products[tag]
        status = rec.get("parse_status")
        if status in (None, "ok"):
            usable[tag], dupes[tag] = _net_map(rec)
        else:
            excluded[tag] = (f"parse_status={status}: "
                             f"{str(rec.get('error'))[:200]}")

    # JSONL order: DEF file order when usable, else the first usable
    # source's order (deterministic, documented).
    order_tag = next((t for t, *_ in specs if usable.get(t)), None)
    order_names = []
    if order_tag is not None:
        seen = set()
        for n in products[order_tag].get("nets") or []:
            name = n.get("name")
            if name is not None and name not in seen:
                seen.add(name)
                order_names.append(name)
    joined_set = set()
    if order_tag is not None:
        joined_names = [
            name for name in order_names
            if all(name in usable[t] for t in usable)
        ]
        joined_set = set(joined_names)
    else:
        joined_names = []

    cov_key = {f"def.{chain}": ("def_nets", "def_only"),
               f"guide.{chain}": ("guide_nets", "guide_only"),
               f"spef.{chain}.guide": ("guide_spef_nets",
                                       "guide_spef_only"),
               f"spef.{chain}.routed": ("routed_spef_nets",
                                        "routed_spef_only")}
    coverage = {}
    for tag, (count_key, only_key) in cov_key.items():
        names = {n.get("name") for n in
                 (products[tag].get("nets") or [])
                 if n.get("name") is not None}
        coverage[count_key] = len(names)
        coverage[only_key] = sum(1 for n in names
                                 if n not in joined_set)
    coverage["joined"] = len(joined_names)
    coverage["excluded_sources"] = excluded
    coverage["name_duplicates"] = {t: d for t, d in dupes.items() if d}
    dsrc = products[f"def.{chain}"]
    coverage["clock_nets"] = dsrc.get("clock_nets")
    coverage["clock_classification_check"] = dsrc.get(
        "clock_classification_check")

    recs = []
    for name in joined_names:
        d = usable.get(f"def.{chain}", {}).get(name) or {}
        g = usable.get(f"guide.{chain}", {}).get(name) or {}
        gs = usable.get(f"spef.{chain}.guide", {}).get(name) or {}
        rs = usable.get(f"spef.{chain}.routed", {}).get(name) or {}
        d_ok = _rec_ok(d)
        g_ok = _rec_ok(g)
        gs_ok = _rec_ok(gs)
        rs_ok = _rec_ok(rs)
        implied_wl = (g.get("implied_wl_dbu_total")
                      if g_ok else None)
        implied_vias = (g.get("implied_via_count")
                        if g_ok else None)
        guide_cap = gs.get("cap_pf") if gs_ok else None
        guide_res = gs.get("res_kohm_sum") if gs_ok else None
        routed_cap = rs.get("cap_pf") if rs_ok else None
        routed_res = rs.get("res_kohm_sum") if rs_ok else None
        wl = d.get("wl_dbu_total") if d_ok else None
        d_vias = d.get("via_count") if d_ok else None
        is_clock = bool(d.get("is_clock")) if d_ok else False
        rec = {
            "name": name,
            "is_clock": is_clock,
            "net_class": "clock" if is_clock else "signal",
            "fanout_pins": d.get("fanout_pins") if d_ok else None,
            "fanout_bucket": (fanout_bucket(d.get("fanout_pins"))
                              if d_ok else "unknown"),
            "wl_bucket": (wl_bucket(d.get("wl_dbu_total"))
                          if d_ok else "unknown"),
            "def": {
                "wl_dbu_total": d.get("wl_dbu_total") if d_ok else None,
                "wl_dbu_by_layer": (d.get("wl_dbu_by_layer")
                                    if d_ok else None),
                "via_count": d_vias,
                "via_names": d.get("via_names") if d_ok else None,
                "rect_records": (d.get("rect_records")
                                 if d_ok else None),
                "other_statements": (d.get("other_statements")
                                     if d_ok else None),
                "third_coord_points": (d.get("third_coord_points")
                                       if d_ok else None),
            },
            "guide": {
                "implied_wl_dbu_total": implied_wl,
                "implied_wl_dbu_by_layer": (
                    g.get("implied_wl_dbu_by_layer") if g_ok else None),
                "implied_via_count": implied_vias,
                "implied_stub_selfloops": (
                    g.get("implied_stub_selfloops") if g_ok else None),
                "implied_via_pairs": (
                    g.get("implied_via_pairs") if g_ok else None),
                "n_boxes": g.get("n_boxes") if g_ok else None,
                "n_segments": g.get("n_segments") if g_ok else None,
            },
            "guide_spef": {
                "cap_pf": guide_cap,
                "res_kohm_sum": guide_res,
                "res_selfloop_entries": (
                    gs.get("res_selfloop_entries") if gs_ok else None),
                "res_selfloop_kohm": (
                    gs.get("res_selfloop_kohm") if gs_ok else None),
                "cap_entries": gs.get("cap_entries") if gs_ok else None,
                "coupling_cap_entries": (
                    gs.get("coupling_cap_entries") if gs_ok else None),
                "res_entries": gs.get("res_entries") if gs_ok else None,
            },
            "routed_spef": {
                "cap_pf": routed_cap,
                "res_kohm_sum": routed_res,
                "res_selfloop_entries": (
                    rs.get("res_selfloop_entries") if rs_ok else None),
                "res_selfloop_kohm": (
                    rs.get("res_selfloop_kohm") if rs_ok else None),
                "cap_entries": rs.get("cap_entries") if rs_ok else None,
                "coupling_cap_entries": (
                    rs.get("coupling_cap_entries") if rs_ok else None),
                "res_entries": rs.get("res_entries") if rs_ok else None,
            },
            "wl_ratio": (wl / implied_wl
                         if wl is not None and implied_wl
                         and implied_wl > 0 else None),
            "wl_delta_dbu": (wl - implied_wl
                             if wl is not None
                             and implied_wl is not None else None),
            "via_delta": (d_vias - implied_vias
                          if d_vias is not None
                          and implied_vias is not None else None),
            "via_ratio": (d_vias / implied_vias
                          if d_vias is not None and implied_vias
                          and implied_vias > 0 else None),
            "cap_ratio": (routed_cap / guide_cap
                          if guide_cap and guide_cap > 0
                          and routed_cap is not None else None),
            "res_ratio": (routed_res / guide_res
                          if guide_res and guide_res > 0
                          and routed_res is not None else None),
        }
        recs.append(rec)

    # per_net JSONL — every joined record verbatim, source order.
    jsonl_path = CMP_DIR / f"per_net.{chain}.jsonl"
    _write_jsonl(jsonl_path, recs)

    implied_zero = sum(
        1 for r in recs
        if (r.get("guide") or {}).get("implied_wl_dbu_total") == 0)
    coverage["implied_zero_wl"] = implied_zero
    if implied_zero:
        coverage["implied_zero_wl_note"] = (
            "nets with implied_wl_dbu_total == 0 excluded from "
            "wl_ratio stats; wl_delta_dbu still recorded")

    rank_names = ((extract_meta.get("tlef") or {}).get("rank_names"))
    q1 = {
        "wl_ratio": _scope_dists(recs, lambda r: r.get("wl_ratio")),
        "wl_delta_dbu": _scope_dists(
            recs, lambda r: r.get("wl_delta_dbu")),
        "totals": {
            "routed_wl_dbu": sum(
                (r.get("def") or {}).get("wl_dbu_total") or 0
                for r in recs),
            "implied_wl_dbu": sum(
                (r.get("guide") or {}).get("implied_wl_dbu_total") or 0
                for r in recs),
        },
    }
    iw = q1["totals"]["implied_wl_dbu"]
    q1["totals"]["ratio"] = (
        _r6(q1["totals"]["routed_wl_dbu"] / iw) if iw else None)

    q2 = _chain_layer_metrics(recs, rank_names)

    routed_via_names = {}
    implied_via_pairs = {}
    for r in recs:
        for k, v in (((r.get("def") or {}).get("via_names") or {})
                     .items()):
            routed_via_names[k] = routed_via_names.get(k, 0) + v
        for k, v in (((r.get("guide") or {}).get("implied_via_pairs")
                      or {}).items()):
            implied_via_pairs[k] = implied_via_pairs.get(k, 0) + v
    q3 = {
        "via_delta": _class_dists(recs, lambda r: r.get("via_delta")),
        "via_ratio": _class_dists(recs, lambda r: r.get("via_ratio")),
        "totals": {
            "routed_vias": sum(
                (r.get("def") or {}).get("via_count") or 0
                for r in recs),
            "implied_vias": sum(
                (r.get("guide") or {}).get("implied_via_count") or 0
                for r in recs),
            "implied_stub_selfloops": sum(
                (r.get("guide") or {}).get("implied_stub_selfloops") or 0
                for r in recs),
            "routed_via_per_net_mean": _dist(
                [(r.get("def") or {}).get("via_count")
                 for r in recs])["mean"],
            "implied_via_per_net_mean": _dist(
                [(r.get("guide") or {}).get("implied_via_count")
                 for r in recs])["mean"],
        },
        "routed_via_names": dict(sorted(routed_via_names.items())),
        "implied_via_pairs": dict(sorted(implied_via_pairs.items())),
    }

    cap_zero = sum(
        1 for r in recs
        if not ((r.get("guide_spef") or {}).get("cap_pf") or 0))
    res_zero = sum(
        1 for r in recs
        if not ((r.get("guide_spef") or {}).get("res_kohm_sum") or 0))
    q4 = {
        "cap_ratio": _class_dists(recs, lambda r: r.get("cap_ratio")),
        "res_ratio": _class_dists(recs, lambda r: r.get("res_ratio")),
        "totals": _q4_totals(recs),
        "zero_denominators": {"cap_pf": cap_zero, "res_kohm_sum": res_zero},
    }

    q5 = _q5_summary(recs)

    dgrid = dsrc.get("grid")
    block = {
        "status": "ok",
        "guide_engine": GUIDE_ENGINE.get(chain),
        "coverage": coverage,
        "grid": ({**dgrid, "def_grid_agrees": dsrc.get("def_grid_agrees")}
                 if isinstance(dgrid, dict) else None),
        "q1_wirelength": q1,
        "q2_layers": q2,
        "q3_vias": q3,
        "q4_rc": q4,
        "q5_clock_signal": q5,
        "per_net_jsonl": rel_design(jsonl_path),
        "joined_records": len(recs),
    }
    return block, None


def _med(block, *path):
    cur = block
    for k in path:
        if not isinstance(cur, dict):
            return None
        cur = cur.get(k)
    return cur


def _met3p(block) -> float | None:
    """met3+met4+met5 combined layer-share delta; None when the
    chain block is absent or every component share is undefined."""
    if not isinstance(block, dict):
        return None
    vals = [_med(block, "q2_layers", "delta_share", l)
            for l in ("met3", "met4", "met5")]
    if all(v is None for v in vals):
        return None
    return _r6(sum(v or 0.0 for v in vals))


def build_engine_contrast(chains: dict) -> dict:
    """Q6: compact ours-vs-ref table per headline metric — evidence,
    not a gate."""
    ours = chains.get("ours") or {}
    ref = chains.get("ref") or {}

    def row(metric, o, r):
        delta = (o - r) if isinstance(o, (int, float)) \
            and isinstance(r, (int, float)) else None
        return {"ours": o, "ref": r, "ours_minus_ref": _r6(delta)
                if delta is not None else None}

    def chain_metric(c, fn):
        return fn(c) if c else None

    metrics = {}
    specs = [
        ("median_wl_ratio",
         lambda c: _med(c, "q1_wirelength", "wl_ratio", "all", "median")),
        ("median_cap_ratio",
         lambda c: _med(c, "q4_rc", "cap_ratio", "all", "median")),
        ("median_res_ratio",
         lambda c: _med(c, "q4_rc", "res_ratio", "all", "median")),
        ("total_routed_wl_dbu",
         lambda c: _med(c, "q1_wirelength", "totals", "routed_wl_dbu")),
        ("total_implied_wl_dbu",
         lambda c: _med(c, "q1_wirelength", "totals", "implied_wl_dbu")),
        ("total_routed_vias",
         lambda c: _med(c, "q3_vias", "totals", "routed_vias")),
        ("total_implied_vias",
         lambda c: _med(c, "q3_vias", "totals", "implied_vias")),
        ("median_via_delta",
         lambda c: _med(c, "q3_vias", "via_delta", "all", "median")),
        ("median_via_ratio",
         lambda c: _med(c, "q3_vias", "via_ratio", "all", "median")),
        ("layer_share_delta.met1",
         lambda c: _med(c, "q2_layers", "delta_share", "met1")),
        ("layer_share_delta.met2",
         lambda c: _med(c, "q2_layers", "delta_share", "met2")),
        ("layer_share_delta.met3p",
         lambda c: _met3p(c)),
        ("clock_median_wl_ratio",
         lambda c: _med(c, "q1_wirelength", "wl_ratio", "by_class",
                        "clock", "median")),
        ("clock_median_cap_ratio",
         lambda c: _med(c, "q4_rc", "cap_ratio", "by_class",
                        "clock", "median")),
        ("clock_median_res_ratio",
         lambda c: _med(c, "q4_rc", "res_ratio", "by_class",
                        "clock", "median")),
        ("clock_median_via_delta",
         lambda c: _med(c, "q3_vias", "via_delta", "by_class",
                        "clock", "median")),
        ("signal_median_wl_ratio",
         lambda c: _med(c, "q1_wirelength", "wl_ratio", "by_class",
                        "signal", "median")),
        ("signal_median_cap_ratio",
         lambda c: _med(c, "q4_rc", "cap_ratio", "by_class",
                        "signal", "median")),
    ]
    for name, fn in specs:
        metrics[name] = row(name, chain_metric(ours, fn),
                            chain_metric(ref, fn))
    return metrics


def build_optimism_context() -> dict:
    """Quote — never recompute — the accuracy census's measured
    optimism per chain: the dependent variable the divergence
    metrics are read against."""
    acc = _load_oracle_census(ACCURACY_CENSUS) or {}
    out = {"source": "guide_accuracy_probe_census.json#"
                     "designs.jpeg.chains", "chains": {}}
    surf_keys = ("lat_min", "lat_max", "wcs_setup",
                 "wns_setup_ns", "tns_setup_ns")
    delta_keys = ("lat_min", "lat_max", "wcs_setup", "wns_setup_ns")
    for chain in CHAINS:
        ch = dig(acc, f"designs.jpeg.chains.{chain}") or {}
        entry = {"guide_engine": ch.get("guide_engine")}
        for stage in ("guide", "routed"):
            surf = (ch.get("surfaces") or {}).get(stage) or {}
            entry[stage] = {k: surf.get(k) for k in surf_keys}
        deltas = (ch.get("guide_vs_routed") or {}).get(
            "wns_tns_deltas") or {}
        entry["guide_vs_routed_wns_tns_deltas"] = {
            k: deltas.get(k) for k in delta_keys}
        out["chains"][chain] = entry
    return out


def _extract_sources_public(extract_meta: dict) -> dict:
    """Per-source compact records + selfchecks for comparison.json —
    source tags sit at the top level next to selfchecks/tlef
    (census.md schema; tags are def./guide./spef.-namespaced so no
    key collision is possible)."""
    out = dict(extract_meta.get("sources") or {})
    out["selfchecks"] = extract_meta.get("selfchecks")
    out["tlef"] = extract_meta.get("tlef")
    return out


def build_warnings(artifacts: dict, extract_meta: dict,
                   chains: dict, chain_status: dict,
                   comparison: dict) -> list:
    warns = []
    seen = set()

    def add(prefix, text):
        text = str(text).strip()
        if not text:
            return
        key = text[:200]
        if key in seen or len(warns) >= 40:
            return
        seen.add(key)
        warns.append(f"{prefix}: {text[:300]}")

    for f in artifacts.get("committed") or []:
        if f.get("match") is False or not f.get("present"):
            add("inputs", f"committed input bad: {f.get('key')} "
                f"(present={f.get('present')} match={f.get('match')})")
    for group, rec in (artifacts.get("upstream") or {}).items():
        if rec.get("status") != "ok":
            add("upstream", f"{group}: status={rec.get('status')} "
                f"source_root={rec.get('source_root')}")
        for f in rec.get("files") or []:
            if f.get("match") is False:
                add("upstream", f"{group}:{f.get('staged')} sha256 "
                    f"mismatch expected={f.get('sha256_expected')} "
                    f"got={f.get('sha256_staged') or f.get('sha256_source')}")
        for rr in rec.get("rejected_roots") or []:
            if rr.get("reason") not in (None, "incomplete upstream set"):
                add("upstream", f"{group}: rejected root {rr.get('root')} "
                    f"({rr.get('reason')})")
    xc = artifacts.get("upstream_crosscheck") or {}
    if xc.get("agree") is False:
        add("upstream", "flow/accuracy census sha256 disagreement on "
            "shared upstream files")
    for w in extract_meta.get("warnings") or []:
        add("extract", w)
    for chain, st in chain_status.items():
        if st.get("status") != "ok":
            add(chain, f"chain status={st.get('status')}: "
                f"{st.get('reason')}")
    for chain, block in (chains or {}).items():
        if not isinstance(block, dict) or block.get("status") != "ok":
            continue
        cov = block.get("coverage") or {}
        if cov.get("implied_zero_wl"):
            add(chain, f"implied_zero_wl population "
                f"{cov.get('implied_zero_wl')}")
        for k in ("def_only", "guide_only", "guide_spef_only",
                  "routed_spef_only"):
            if cov.get(k):
                add(chain, f"join coverage hole {k}={cov.get(k)}")
        q4 = block.get("q4_rc") or {}
        zd = q4.get("zero_denominators") or {}
        if zd.get("cap_pf") or zd.get("res_kohm_sum"):
            add(chain, f"RC zero denominators cap={zd.get('cap_pf')} "
                f"res={zd.get('res_kohm_sum')}")
        q1t = (block.get("q1_wirelength") or {}).get("totals") or {}
        if q1t.get("ratio") is not None and q1t["ratio"] <= 0:
            add(chain, f"nonpositive wl ratio total {q1t['ratio']}")
    fbc = comparison.get("first_blocking_class")
    if fbc not in (None, "none"):
        add("blocking", f"first_blocking_class={fbc}: "
            f"{comparison.get('blocking_evidence')}")
    return warns[:40]


def first_blocking_class(artifacts: dict, extract_meta: dict,
                         chain_status: dict) -> dict:
    """Ordered first-match across the pipeline (census.md
    taxonomy)."""
    if (artifacts.get("verdict") or "missing") != "ok":
        return {"class": "artifact_acquisition",
                "evidence": f"artifacts verdict="
                            f"{artifacts.get('verdict')}"}
    sources = (extract_meta.get("sources") or {})
    kind_prefix = {"def_parse": "def.", "guide_parse": "guide.",
                   "spef_parse": "spef."}
    for cls in ("def_parse", "guide_parse", "spef_parse"):
        prefix = kind_prefix[cls]
        for tag in sorted(sources):
            if not tag.startswith(prefix):
                continue
            rec = sources.get(tag) or {}
            if rec.get("parse_status") == "error":
                return {"class": cls,
                        "evidence": f"{tag}: {rec.get('error')}"[:400]}
    for chain, st in chain_status.items():
        if st.get("status") not in (None, "ok"):
            return {"class": "analysis",
                    "evidence": f"{chain}: {st.get('status')} "
                                f"{st.get('reason')}"[:400]}
    expected = set()
    for ch in CHAINS:
        expected.add(f"def.{ch}")
        expected.add(f"guide.{ch}")
        for st in ("guide", "routed"):
            expected.add(f"spef.{ch}.{st}")
    have = set(sources)
    if expected <= have and all(
            (sources.get(t) or {}).get("parse_status") == "ok"
            for t in expected):
        return {"class": "none",
                "evidence": "all 8 extract records ok; comparison "
                            "and census emitted"}
    missing = sorted(expected - have)
    not_ok = sorted(
        t for t in expected & have
        if (sources.get(t) or {}).get("parse_status") != "ok")
    return {"class": "analysis",
            "evidence": (f"extract incomplete: missing={missing} "
                         f"not_ok={not_ok}")[:400]}


def comparison_inputs(artifacts: dict) -> dict:
    out = {"committed": [], "upstream": {}}
    for f in artifacts.get("committed") or []:
        out["committed"].append({
            "key": f.get("key"), "sha256": f.get("sha256"),
            "oracle": f.get("oracle"), "match": f.get("match"),
            "present": f.get("present"),
        })
    for group, rec in (artifacts.get("upstream") or {}).items():
        out["upstream"][group] = {
            "source_root": rec.get("source_root"),
            "files": [
                {"staged": f.get("staged"), "upstream": f.get("upstream"),
                 "sha256": f.get("sha256_staged") or f.get("sha256_source"),
                 "match": f.get("match")}
                for f in rec.get("files") or []],
        }
    return out


def build_environment(artifacts: dict) -> dict:
    acc = _load_oracle_census(ACCURACY_CENSUS) or {}
    acc_env = acc.get("environment") or {}
    return {
        "python": platform.python_version(),
        "platform": platform.platform(),
        "openroad_version": acc_env.get("openroad_version"),
        "grus_eda_version": acc_env.get("grus_eda_version"),
        "note": "openroad/grus_eda versions quoted from the accuracy "
                "census for provenance context only — this probe runs "
                "no tools",
    }


def cmd_compare() -> int:
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    artifacts = artifacts_block() or {"verdict": "missing"}
    # Stale extract products must never leak into a comparison made
    # under a bad artifacts verdict: extract/ is only consumed when
    # the verdict is ok (extract itself refuses otherwise, and its
    # invalidate clears the dir — this guard covers direct `emit
    # compare` invocations and verdict changes between phases).
    extract_meta = (read_json(EXTRACT_JSON)
                    if artifacts.get("verdict") == "ok" else None)
    if not isinstance(extract_meta, dict):
        why = ("artifacts verdict != ok — staged extract products "
               "not consumed"
               if artifacts.get("verdict") != "ok"
               else "extract.json absent — extract phase not run")
        extract_meta = {"sources": {}, "selfchecks": None,
                        "warnings": [why], "tlef": None}

    chains = {}
    chain_status = {}
    analysis_error = None
    try:
        for chain in CHAINS:
            try:
                block, err = build_chain(chain, extract_meta)
            except Exception as e:
                block, err = None, {
                    "status": "error",
                    "reason": f"{type(e).__name__}: {e}"[:400]}
            chains[chain] = block
            chain_status[chain] = err or {"status": "ok"}
    except Exception as e:
        analysis_error = f"{type(e).__name__}: {e}"

    fbc = first_blocking_class(artifacts, extract_meta, chain_status)
    if analysis_error:
        fbc = {"class": "analysis", "evidence": analysis_error[:400]}

    payload = {
        "generated_at": iso_now(),
        "probe": "jpeg-guide-optimism-probe",
        "artifacts_verdict": artifacts.get("verdict"),
        "environment": build_environment(artifacts),
        "inputs": comparison_inputs(artifacts),
        "extract": _extract_sources_public(extract_meta),
        "designs": {"jpeg": {"chains": chains}},
        "chain_status": chain_status,
        "engine_contrast": build_engine_contrast(chains),
        "optimism_context": build_optimism_context(),
        "first_blocking_class": fbc.get("class"),
        "blocking_evidence": fbc.get("evidence"),
        "warnings": [],
        "not_run": list(NOT_RUN),
    }
    payload["warnings"] = build_warnings(
        artifacts, extract_meta, chains, chain_status, payload)
    _write_json(COMPARISON_JSON, payload)
    print(f"wrote {rel_design(COMPARISON_JSON)}")
    print(f"first_blocking_class: {fbc['class']}")
    return 0


# ---------------------------------------------------------------------------
# census — compact committed projection
# ---------------------------------------------------------------------------


def _census_skip(reason: str) -> int:
    """Refuse to emit a census without a fresh comparison —
    skipped.txt evidence under compare/, nonzero exit."""
    CMP_DIR.mkdir(parents=True, exist_ok=True)
    (CMP_DIR / "skipped.txt").write_text(f"skipped: {reason}\n")
    print(f"census: skipped ({reason})")
    return 1


def cmd_census() -> int:
    # The committed census is a projection of comparison.json —
    # never invent first_blocking_class without one. Require the
    # file to exist, parse, and carry the CURRENT artifacts
    # verdict (a comparison made under an older verdict is stale
    # evidence, not a census input).
    verdict_now = artifacts_verdict_now()
    comp = read_json(COMPARISON_JSON)
    if not isinstance(comp, dict) or not comp:
        return _census_skip("comparison.json absent or unparsable "
                            "— run compare first")
    if comp.get("artifacts_verdict") != verdict_now:
        return _census_skip(
            f"comparison.json stale: recorded artifacts_verdict="
            f"{comp.get('artifacts_verdict')} current={verdict_now} "
            "— re-run compare")
    comparison = comp
    artifacts_full = artifacts_block() or {}

    chains_out = {}
    for chain, block in ((comparison.get("designs") or {})
                         .get("jpeg", {}).get("chains") or {}).items():
        if not isinstance(block, dict) or block.get("status") != "ok":
            chains_out[chain] = None
            continue
        chains_out[chain] = {
            "guide_engine": block.get("guide_engine"),
            "coverage": block.get("coverage"),
            "grid": block.get("grid"),
            "q1_wirelength": block.get("q1_wirelength"),
            "q2_layers": block.get("q2_layers"),
            "q3_vias": block.get("q3_vias"),
            "q4_rc": block.get("q4_rc"),
            "q5_clock_signal": block.get("q5_clock_signal"),
            "joined_records": block.get("joined_records"),
            "per_net_jsonl": block.get("per_net_jsonl"),
        }

    extract_meta = read_json(EXTRACT_JSON)
    extract_meta = extract_meta if isinstance(extract_meta, dict) else {}
    fbc_class = comparison.get("first_blocking_class")
    fbc_evidence = comparison.get("blocking_evidence")
    if not fbc_class:
        fbc = first_blocking_class(
            artifacts_full,
            extract_meta,
            comparison.get("chain_status") or {})
        fbc_class = fbc.get("class")
        fbc_evidence = fbc.get("evidence")

    census = {
        "probe": "jpeg-guide-optimism-probe",
        "generated_at": iso_now(),
        "environment": comparison.get("environment"),
        "methods": {
            "routed_wirelength": "literal Manhattan segment sum per "
                "layer over NETS wire statements; RECT/pin shapes "
                "excluded; `*` = last explicit coord per axis per "
                "net",
            "guide_implied_wirelength": "boxToGlobalRouting segment "
                "rule (docs/e4-guides.md; parasitics.rs:894-916) on "
                "the routed DEF's GCELLGRID; both engines' guide RC "
                "models share this rule",
            "guide_implied_vias": "updateVias pairing pass "
                "(parasitics.rs:918-935); pin-attach vias excluded",
            "spef_rc": "*D_NET header = total cap (PF); "
                "res_kohm_sum = Σ *RES edges normalized to KOHM; "
                "coupling-cap *CAP entries counted not summed",
            "clock_net": "nets touching *clkbuf*|*clkinv*|*clkinvlp*|"
                "*bufinv* cell instances (flow-probe rule, Python "
                "port)",
            "net_classes": "clock|signal × fanout_bucket × "
                "wl_bucket (pre-registered edges, metrics.md §4)",
            "percentiles": "linear interpolation, rank q*(n-1) "
                "over sorted values (sibling convention)",
        },
        "inputs": {
            "verdict": (artifacts_full.get("verdict")
                        or comparison.get("artifacts_verdict")),
            "committed_files": [
                {"key": f.get("key"), "sha256": f.get("sha256"),
                 "oracle": f.get("oracle"), "match": f.get("match")}
                for f in artifacts_full.get("committed") or []],
            "upstream": {
                group: {
                    "source_root": rec.get("source_root"),
                    "files": [
                        {"staged": f.get("staged"),
                         "upstream": f.get("upstream"),
                         "sha256": f.get("sha256_staged")
                         or f.get("sha256_source"),
                         "match": f.get("match")}
                        for f in rec.get("files") or []],
                }
                for group, rec in
                (artifacts_full.get("upstream") or {}).items()},
            "upstream_crosscheck":
                artifacts_full.get("upstream_crosscheck"),
        },
        "extract_selfchecks": extract_meta.get("selfchecks"),
        "chains": chains_out,
        "engine_contrast": comparison.get("engine_contrast"),
        "optimism_context": comparison.get("optimism_context"),
        "first_blocking_class": fbc_class,
        "blocking_evidence": fbc_evidence,
        "warnings": comparison.get("warnings") or [],
        "not_run": (comparison.get("not_run") or []) + _phase_skips(),
    }
    _write_json(OUT_CENSUS, census)
    print(f"wrote {OUT_CENSUS} ({OUT_CENSUS.stat().st_size} bytes)")
    return 0


def _phase_skips() -> list:
    """Phases skipped by the artifacts verdict — verbatim evidence."""
    skips = []
    for directory, tag in ((EXTRACT_DIR, "extract"),
                           (CMP_DIR, "compare/census")):
        text = read_text(directory / "skipped.txt").strip()
        if text:
            skips.append(f"{tag}: {text.splitlines()[0][:200]}")
    return skips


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
        return cmd_artifacts()
    if cmd == "extract":
        return cmd_extract()
    if cmd in ("compare", "comparison"):
        return cmd_compare()
    if cmd == "census":
        return cmd_census()
    print(f"unknown subcommand: {cmd}\n{__doc__}")
    return 2


if __name__ == "__main__":
    sys.exit(main())
