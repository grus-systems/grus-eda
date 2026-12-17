#!/usr/bin/env bash
# gf180mcuD detailed-routing delegation probe for grus-eda — measurement only.
#
# Runs two clean-state OpenROAD processes inside the pinned LibreLane
# container on the placement probe's reference placed DEF
# (runs/placement-probe/ref/gcd.ref.def) with the spec-fixed prelude
# (`read_lef` nom.tlef + cell lef, `read_def`, `read_sdc`,
# `set_routing_layers -signal Metal2-Metal5`,
# `set_global_routing_layer_adjustment Metal2-Metal5 0.3`):
#
#   baseline/   global_route -verbose -allow_congestion -guide_file
#               <baseline guide> + detailed_route -output_drc ...
#               + check_antennas -report_file ... + write_def
#   delegated/  read_guides <runs/congestion-probe/probe/gcd.ours.guide>
#               + the identical detailed_route/check_antennas/write_def
#               tail — the delta means guide provenance, not routing
#               configuration.
#
# Both variants emit DRT-SURFACE/DRT-PROBE/DRT-FATAL surface records,
# bare-`check_antennas` probe, and DRT-BEFORE/DRT-TIME ms markers
# (reference.md in the kurena design docs). The compare phase ports
# the sky130 generate_drt_ref.sh step-C DEF arithmetic (Manhattan
# wirelength, per-cut-layer via aggregation from the gf180 TLEF's
# indented VIA/VIARULE blocks, ANT verdict grammar) and emits
# compare/comparison.json; census emits the committed
# drt_probe_census.json. No production Rust changes; the guide is a
# pinned input, not a product of this probe.
#
# Phases: artifacts (hash the 6 pinned inputs against the committed
# scoping + placement + congestion censuses; on miss/mismatch rerun
# congestion_probe.sh artifacts+probe exactly once each — never any
# census) -> baseline -> delegated (container phases) -> compare ->
# census. Large outputs stay under runs/drt-probe/ (gitignored);
# drt_probe_census.json is the only committed result.
#
# Usage: tests/designs/gf180mcu/drt_probe.sh [all|artifacts|baseline|delegated|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_drt_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/drt-probe"
BASE_DIR="${DP}/baseline"
DEL_DIR="${DP}/delegated"
CMP_DIR="${DP}/compare"
ART_DIR="${DP}/artifacts"
PP="${SCRIPT_DIR}/runs/placement-probe"
CP="${SCRIPT_DIR}/runs/congestion-probe"
FINAL_SDC="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
REF_DEF="${PP}/ref/gcd.ref.def"
OURS_GUIDE="${CP}/probe/gcd.ours.guide"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded here on purpose: the phase bodies also run inside the
# container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (the host guard removes it
# separately). Rerunning one variant also invalidates the comparison:
# the delta depends on both variants.
invalidate_baseline() {
    rm -f "${BASE_DIR}/baseline.tcl" "${BASE_DIR}/skipped.txt" \
        "${BASE_DIR}/openroad.version.txt" \
        "${BASE_DIR}/openroad_drt.command" "${BASE_DIR}/openroad_drt.exit" \
        "${BASE_DIR}/openroad_drt.runtime_s" "${BASE_DIR}/openroad_drt.log" \
        "${BASE_DIR}/gcd.baseline.guide" \
        "${BASE_DIR}/gcd.baseline.drc.rpt" \
        "${BASE_DIR}/gcd.baseline.antenna.rpt" \
        "${BASE_DIR}/gcd.drt.baseline.def" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_delegated() {
    rm -f "${DEL_DIR}/delegated.tcl" "${DEL_DIR}/skipped.txt" \
        "${DEL_DIR}/openroad.version.txt" \
        "${DEL_DIR}/openroad_drt.command" "${DEL_DIR}/openroad_drt.exit" \
        "${DEL_DIR}/openroad_drt.runtime_s" "${DEL_DIR}/openroad_drt.log" \
        "${DEL_DIR}/gcd.delegated.drc.rpt" \
        "${DEL_DIR}/gcd.delegated.antenna.rpt" \
        "${DEL_DIR}/gcd.drt.delegated.def" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_all_outputs() {
    invalidate_baseline
    invalidate_delegated
    rm -f "${ART_DIR}/congestion_artifacts.log" \
        "${ART_DIR}/congestion_artifacts.exit" \
        "${ART_DIR}/congestion_artifacts.runtime_s" \
        "${ART_DIR}/congestion_probe.log" \
        "${ART_DIR}/congestion_probe.exit" \
        "${ART_DIR}/congestion_probe.runtime_s"
}

# The baseline and delegated phases need the pinned container
# (openroad). On the host, re-exec just that phase inside it — same
# docker/colima fallback pattern as congestion_probe.sh. Inside the
# container the phase body runs directly.
if { [ "${PHASE}" = "baseline" ] || [ "${PHASE}" = "delegated" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running drt probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
    if docker info >/dev/null 2>&1; then
        docker_cmd="docker"
        route="native"
    else
        docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
        route="colima/mise"
    fi

    machine="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"

    # Same fresh-host guard as probe.sh: create the PDK mount point as
    # the invoking user so the -u user can write the Ciel store.
    mkdir -p "${PDK_HOST_ROOT}"

    phase_dir="${DP}/${PHASE}"
    mkdir -p "${phase_dir}"

    # Invalidate this variant's captures plus the downstream comparison
    # before the container handoff so a failed re-exec is classified on
    # this attempt, never against stale outputs.
    case "${PHASE}" in
        baseline)  invalidate_baseline ;;
        delegated) invalidate_delegated ;;
    esac
    rm -f "${phase_dir}/container_reexec.exit" "${phase_dir}/container_reexec.runtime_s" \
        "${phase_dir}/container_reexec.log"

    t0="$(python3 -c 'import time; print(time.time())')"
    set +e
    ${docker_cmd} run --rm \
        -u "$(id -u):$(id -g)" \
        -v "${REPO_ROOT}:/work" \
        -v "${PDK_HOST_ROOT}:/pdk" \
        -e PDK_ROOT=/pdk \
        -e PROBE_DOCKER_ROUTE="${route}" \
        -e PROBE_HOST_UNAME="$(uname -srm)" \
        -e PROBE_REPO_ROOT_HOST="${REPO_ROOT}" \
        -e PROBE_MACHINE="${machine}" \
        -w "/work/tests/designs/gf180mcu" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/gf180mcu/drt_probe.sh "${PHASE}" \
        > "${phase_dir}/container_reexec.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${phase_dir}/container_reexec.exit"
    echo "${rt_s}" > "${phase_dir}/container_reexec.runtime_s"
    cat "${phase_dir}/container_reexec.log" || true

    if [ "${rc}" -ne 0 ]; then
        # Failure-shaped captures so the census classifies this
        # attempt rather than comparing stale or absent outputs.
        {
            echo "containerized ${PHASE} re-exec failed before openroad capture"
            cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
        } > "${phase_dir}/openroad_drt.log"
        echo "container re-exec: ${docker_cmd} run ... drt_probe.sh ${PHASE}" \
            > "${phase_dir}/openroad_drt.command"
        echo "${rc}" > "${phase_dir}/openroad_drt.exit"
        echo "${rt_s}" > "${phase_dir}/openroad_drt.runtime_s"
    fi
    exit "${rc}"
fi

# ---------------------------------------------------------------------------
# shared helpers (container body and host phases)
# ---------------------------------------------------------------------------

# Run one openroad process with .command/.exit/.runtime_s/.log captures.
run_openroad() { # dir prefix tcl
    local dir="$1" prefix="$2" tcl="$3"
    local t0 rc rt_s
    t0="$(python3 -c 'import time; print(time.time())')"
    echo "openroad -no_init -no_splash ${tcl}" > "${dir}/${prefix}.command"
    set +e
    openroad -no_init -no_splash "${tcl}" > "${dir}/${prefix}.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${dir}/${prefix}.exit"
    echo "${rt_s}" > "${dir}/${prefix}.runtime_s"
    echo "${prefix}: openroad exit=${rc} runtime=${rt_s}s log=${dir}/${prefix}.log"
}

# Write a Tcl file from a stdin template, substituting @TOKEN@ markers
# with KEY=VALUE pairs. Keeps Tcl $-variables literal (quoted heredoc)
# while paths come from the shell.
write_tcl() { # outfile KEY=VALUE...
    local out="$1"
    shift
    local body kv k v
    body="$(cat)"
    for kv in "$@"; do
        k="${kv%%=*}"
        v="${kv#*=}"
        body="${body//@${k}@/${v}}"
    done
    printf '%s\n' "${body}" > "${out}"
}

resolve_pdk() {
    pdk_root="${PDK_ROOT:-${PDK_HOST_ROOT}}"
    pdk="${pdk_root}/ciel/gf180mcu/versions/${PIN}/${VARIANT}"
    pdk_lib="${pdk}/libs.ref/${SCL}/lib/${SCL}__tt_025C_5v00.lib"
    pdk_tlef="${pdk}/libs.ref/${SCL}/techlef/${SCL}__nom.tlef"
    pdk_lef="${pdk}/libs.ref/${SCL}/lef/${SCL}.lef"
}

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: hash 6 pinned inputs vs scoping + placement + congestion censuses"
    local verdict ca_rc=0 cp_rc=0 final t0 rt_s
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        # Regenerated inputs must not be compared against stale routed
        # outputs; clear this probe's captures (never runs/probe/ inputs,
        # never upstream probe outputs or the committed censuses).
        invalidate_all_outputs
        mkdir -p "${ART_DIR}"
        echo "==> inputs missing/mismatched; rerunning congestion_probe.sh artifacts + probe once each"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/congestion_probe.sh" artifacts \
            > "${ART_DIR}/congestion_artifacts.log" 2>&1
        ca_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${ca_rc}" > "${ART_DIR}/congestion_artifacts.exit"
        echo "${rt_s}" > "${ART_DIR}/congestion_artifacts.runtime_s"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/congestion_probe.sh" probe \
            > "${ART_DIR}/congestion_probe.log" 2>&1
        cp_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${cp_rc}" > "${ART_DIR}/congestion_probe.exit"
        echo "${rt_s}" > "${ART_DIR}/congestion_probe.runtime_s"
        final="$(python3 "${EMIT}" artifacts --post-regen \
            --congestion-artifacts-exit "${ca_rc}" \
            --congestion-probe-exit "${cp_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_baseline() {
    # Container body: OpenROAD global_route + detailed_route baseline.
    echo "==> phase baseline: OpenROAD global_route + detailed_route"
    mkdir -p "${BASE_DIR}"
    invalidate_baseline

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}" "${FINAL_SDC}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${BASE_DIR}/skipped.txt"
        echo "baseline: skipped (missing inputs; see ${BASE_DIR}/skipped.txt)"
        return 0
    fi

    openroad -version > "${BASE_DIR}/openroad.version.txt" 2>&1 || true

    # Shared prelude + baseline routing tail, one physical line per Tcl
    # command (reference.md). No read_liberty: detailed routing and
    # check_antennas do not consume the Liberty.
    write_tcl "${BASE_DIR}/baseline.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" REF_DEF="${REF_DEF}" \
        SDC="${FINAL_SDC}" GUIDE="${BASE_DIR}/gcd.baseline.guide" \
        DRC_RPT="${BASE_DIR}/gcd.baseline.drc.rpt" \
        ANT_RPT="${BASE_DIR}/gcd.baseline.antenna.rpt" \
        ROUTED_DEF="${BASE_DIR}/gcd.drt.baseline.def" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@REF_DEF@"
read_sdc "@SDC@"

puts "DRT-SURFACE [info commands *route*]"
puts "DRT-SURFACE [info commands *antenna*]"
puts "DRT-SURFACE [info commands *guide*]"
puts "DRT-SURFACE [info commands *wire_length*]"
foreach cmd {global_route read_guides detailed_route check_antennas write_def} {
    if {[llength [info commands $cmd]] == 0} {
        puts "DRT-FATAL missing command: $cmd"
        exit 1
    }
}
# Bare call before routing must error (ANT-0008-class), not silently
# default; the compare parser records the probe verbatim.
puts "DRT-PROBE check_antennas [catch {check_antennas} r]; $r"

set_routing_layers -signal Metal2-Metal5
set_global_routing_layer_adjustment Metal2-Metal5 0.3

set t0 [clock milliseconds]
puts "DRT-BEFORE global_route"; flush stdout
global_route -verbose -allow_congestion -guide_file "@GUIDE@"
set t1 [clock milliseconds]
puts "DRT-TIME global_route_ms [expr {$t1 - $t0}]"; flush stdout
puts "DRT-BEFORE detailed_route"; flush stdout
detailed_route -output_drc "@DRC_RPT@" -verbose 0
set t2 [clock milliseconds]
puts "DRT-TIME detailed_route_ms [expr {$t2 - $t1}]"; flush stdout
puts "DRT-BEFORE check_antennas"; flush stdout
check_antennas -report_file "@ANT_RPT@"
set t3 [clock milliseconds]
puts "DRT-TIME check_antennas_ms [expr {$t3 - $t2}]"; flush stdout
puts "DRT-TIME total_route_ms [expr {$t3 - $t0}]"; flush stdout
write_def "@ROUTED_DEF@"
exit
TCL_EOF

    run_openroad "${BASE_DIR}" "openroad_drt" "${BASE_DIR}/baseline.tcl"
}

phase_delegated() {
    # Container body: read_guides on the pinned grus-eda guide +
    # detailed_route — identical tail to baseline.
    echo "==> phase delegated: read_guides + detailed_route"
    mkdir -p "${DEL_DIR}"
    invalidate_delegated

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}" "${FINAL_SDC}" \
        "${OURS_GUIDE}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${DEL_DIR}/skipped.txt"
        echo "delegated: skipped (missing inputs; see ${DEL_DIR}/skipped.txt)"
        return 0
    fi

    openroad -version > "${DEL_DIR}/openroad.version.txt" 2>&1 || true

    write_tcl "${DEL_DIR}/delegated.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" REF_DEF="${REF_DEF}" \
        SDC="${FINAL_SDC}" GUIDE="${OURS_GUIDE}" \
        DRC_RPT="${DEL_DIR}/gcd.delegated.drc.rpt" \
        ANT_RPT="${DEL_DIR}/gcd.delegated.antenna.rpt" \
        ROUTED_DEF="${DEL_DIR}/gcd.drt.delegated.def" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@REF_DEF@"
read_sdc "@SDC@"

puts "DRT-SURFACE [info commands *route*]"
puts "DRT-SURFACE [info commands *antenna*]"
puts "DRT-SURFACE [info commands *guide*]"
puts "DRT-SURFACE [info commands *wire_length*]"
foreach cmd {global_route read_guides detailed_route check_antennas write_def} {
    if {[llength [info commands $cmd]] == 0} {
        puts "DRT-FATAL missing command: $cmd"
        exit 1
    }
}
# Bare call before routing must error (ANT-0008-class), not silently
# default; the compare parser records the probe verbatim.
puts "DRT-PROBE check_antennas [catch {check_antennas} r]; $r"

set_routing_layers -signal Metal2-Metal5
set_global_routing_layer_adjustment Metal2-Metal5 0.3

set t0 [clock milliseconds]
puts "DRT-BEFORE read_guides"; flush stdout
read_guides "@GUIDE@"
set t1 [clock milliseconds]
puts "DRT-TIME read_guides_ms [expr {$t1 - $t0}]"; flush stdout
puts "DRT-BEFORE detailed_route"; flush stdout
detailed_route -output_drc "@DRC_RPT@" -verbose 0
set t2 [clock milliseconds]
puts "DRT-TIME detailed_route_ms [expr {$t2 - $t1}]"; flush stdout
puts "DRT-BEFORE check_antennas"; flush stdout
check_antennas -report_file "@ANT_RPT@"
set t3 [clock milliseconds]
puts "DRT-TIME check_antennas_ms [expr {$t3 - $t2}]"; flush stdout
puts "DRT-TIME total_route_ms [expr {$t3 - $t0}]"; flush stdout
write_def "@ROUTED_DEF@"
exit
TCL_EOF

    run_openroad "${DEL_DIR}" "openroad_drt" "${DEL_DIR}/delegated.tcl"
}

phase_compare() {
    echo "==> phase compare: parse variant captures -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit drt_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    baseline)           phase_baseline ;;
    delegated)          phase_delegated ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        set +e
        bash "${SCRIPT_DIR}/drt_probe.sh" baseline
        b_rc=$?
        set -e
        if [ "${b_rc}" -ne 0 ]; then
            echo "baseline phase failed (exit ${b_rc}); continuing" >&2
        fi
        set +e
        bash "${SCRIPT_DIR}/drt_probe.sh" delegated
        d_rc=$?
        set -e
        if [ "${d_rc}" -ne 0 ]; then
            echo "delegated phase failed (exit ${d_rc}); continuing" >&2
        fi
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|baseline|delegated|compare|comparison|census]" >&2; exit 2 ;;
esac
