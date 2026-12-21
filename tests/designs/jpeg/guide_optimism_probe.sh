#!/usr/bin/env bash
# jpeg-guide-optimism-probe — decompose the systematic guide-stage STA
# optimism into wirelength / via / layer / RC-model components by
# confronting per-net guide assumptions against per-net routed reality
# on sky130 jpeg (ours = grus guide chain, ref = OpenROAD guide chain).
# Measurement only; no production changes.
#
# Every input is a hash-verified reuse of prior probe artifacts — the
# 10 upstream files (2 routed DEFs, 2 guides, 2 cts-legalized DEFs,
# 4 SPEFs) are resolved from sibling worktrees and verified against the
# committed flow_probe_census.json / guide_accuracy_probe_census.json
# oracles. No OpenROAD, no grus-eda, no cargo, no container: all
# parsing is pure stdlib Python in emit_guide_optimism_probe.py.
#
# Phases: artifacts (pin committed inputs, resolve + copy + verify
# upstream; verdict ok|missing|mismatch gates extract) -> extract
# (per-net DEF geometry / guide-implied wirelength+vias / SPEF RC ->
# extract/*.json) -> compare (join on canonical net name ->
# comparison.json + per_net.<chain>.jsonl) -> census (compact committed
# projection -> guide_optimism_probe_census.json). Large outputs stay
# under gitignored runs/guide-optimism-probe/; the census JSON is the
# only committed result.
#
# Usage: tests/designs/jpeg/guide_optimism_probe.sh [all|artifacts|extract|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
EMIT="${SCRIPT_DIR}/emit_guide_optimism_probe.py"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/guide-optimism-probe"
ART_DIR="${DP}/artifacts"
UPSTREAM_DIR="${DP}/upstream"
EXTRACT_DIR="${DP}/extract"
CMP_DIR="${DP}/compare"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. artifacts feeds everything
# downstream; extract feeds compare; compare/census are pure
# projections and invalidate nothing themselves (compare clears its
# own outputs before rewriting so a degraded chain cannot leave a
# stale per_net JSONL behind).
invalidate_artifacts() {
    rm -f "${ART_DIR}/artifacts.json"
    rm -rf "${UPSTREAM_DIR}" "${EXTRACT_DIR}" "${CMP_DIR}"
}

invalidate_extract() {
    rm -rf "${EXTRACT_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp" \
        "${CMP_DIR}/per_net.ours.jsonl" "${CMP_DIR}/per_net.ref.jsonl" \
        "${CMP_DIR}/skipped.txt"
}

invalidate_compare() {
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp" \
        "${CMP_DIR}/per_net.ours.jsonl" "${CMP_DIR}/per_net.ref.jsonl" \
        "${CMP_DIR}/skipped.txt"
}

invalidate_all_outputs() {
    rm -rf "${DP}"
}

# The artifacts verdict gate for phases — reads the pinned verdict
# without re-hashing. Anything but "ok" skips the phase with evidence,
# never a stale comparison.
artifacts_verdict() {
    python3 - "${ART_DIR}/artifacts.json" <<'PY'
import json, sys
try:
    print(json.load(open(sys.argv[1])).get("verdict", "missing"))
except Exception:
    print("missing")
PY
}

skip_unless_artifacts_ok() { # dir phase-name — writes skipped.txt, returns 1 on bad verdict
    local dir="$1" name="$2" verdict
    verdict="$(artifacts_verdict)"
    if [ "${verdict}" != "ok" ]; then
        {
            echo "skipped: artifacts verdict=${verdict} — pinned inputs missing/mismatched (see artifacts/artifacts.json)"
        } > "${dir}/skipped.txt"
        echo "${name}: skipped (artifacts verdict=${verdict})"
        return 1
    fi
    return 0
}

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: pin committed inputs, resolve + verify 10 upstream files"
    invalidate_artifacts
    mkdir -p "${ART_DIR}"
    python3 "${EMIT}" artifacts
}

phase_extract() {
    # The verdict gate lives here (host side) AND inside the emitter —
    # a direct `emit extract` invocation degrades the same way.
    echo "==> phase extract: per-net DEF geometry / guide-implied WL+vias / SPEF RC"
    invalidate_extract
    mkdir -p "${EXTRACT_DIR}"
    if ! skip_unless_artifacts_ok "${EXTRACT_DIR}" "extract"; then
        return 0
    fi
    python3 "${EMIT}" extract
}

phase_compare() {
    echo "==> phase compare: join DEF x guide x SPEFs -> comparison.json + per_net JSONL"
    mkdir -p "${CMP_DIR}"
    invalidate_compare
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit guide_optimism_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    extract)            phase_extract ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        invalidate_all_outputs
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        phase_extract || echo "extract phase failed/skipped; continuing" >&2
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|extract|compare|comparison|census]" >&2; exit 2 ;;
esac
