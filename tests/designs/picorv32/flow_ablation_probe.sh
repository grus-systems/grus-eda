#!/usr/bin/env bash
# picorv32 (sky130) flow-ablation probe for grus-eda — measurement only.
#
# Decomposes the wirelength/timing gap measured by the sibling
# pico-flow-integration-probe (committed flow_integration_probe_census.json)
# into per-stage main effects by recombining grus-eda and OpenROAD stages
# on shared intermediate artifacts. Three chains, all ending in OpenROAD
# detailed_route plus the identical dual-parasitic-surface analysis Tcl:
#
#   chain-refval      (container) staged byte-copy of the committed
#                      picorv32.cts.def -> one openroad process:
#                      detailed_placement (DP_BEGIN/DP_END census +
#                      write_def picorv32.legalized.def + caught
#                      check_placement) -> global_route
#                      -congestion_iterations 100 -guide_file
#                      picorv32.refval.guide -> identical
#                      detailed_route/check_antennas/write_def tail.
#                      Exact re-run of the sibling's chain-ref; its
#                      legalized DEF is the shared joint.
#   chain-guide-iso   (host) emit guide-iso: cargo build + grus-eda
#                      `route --tlef --lef --def <refval legalized DEF>
#                      --guide-out picorv32.guiso.guide`, zero flag
#                      overrides. Guarded on the legalized DEF existing.
#   route-guide-iso   (container) staged byte-copy of the SAME legalized
#                      DEF + read_guides the grus guide + the identical
#                      DRT tail. No DP, no GR — placement state shared
#                      with chain-refval by construction.
#   chain-cts-iso     (host) emit cts-iso: cargo build + grus-eda `cts`
#                      on the committed picorv32.placed.def (the same
#                      placement the committed TritonCTS picorv32.cts.def
#                      was built on), zero flag overrides.
#   route-cts-iso     (container) staged byte-copy of the grus CTS DEF ->
#                      one openroad process with the same skeleton as
#                      chain-refval: DP (displacement census —
#                      spec-required) -> GR -> identical DRT tail.
#   analyze           (container) all three routed DEFs through ONE
#                      identical dual-process Tcl pair per leg (textually
#                      identical except the DEF path token):
#                      placement-estimate surface -> metrics +
#                      check_placement; then OpenRCX routed surface ->
#                      same metrics + DEF/clock-cell census.
#   compare/census     parse every capture into
#                      compare/comparison.json and emit the committed
#                      flow_ablation_probe_census.json — including the
#                      drift comparison vs the committed sibling census
#                      and the decomposition arithmetic.
#
# Every pinned input is hash-verified against sha256 oracles resolved
# from the committed flow_integration_probe_census.json plus DEF header
# content checks against the committed oracle JSONs; a missing or
# mismatched input is a hard artifact_acquisition block — the probe
# never regenerates reference artifacts. No production Rust changes; no
# tuning; no modification of the sibling or gf180 probe harnesses.
#
# Phases: artifacts -> chain-refval -> chain-guide-iso ->
# route-guide-iso -> chain-cts-iso -> route-cts-iso -> analyze ->
# compare -> census. Large outputs stay under gitignored
# runs/flow-ablation-probe/; flow_ablation_probe_census.json is the only
# committed result.
#
# Usage: tests/designs/picorv32/flow_ablation_probe.sh [all|artifacts|chain-refval|chain-guide-iso|route-guide-iso|chain-cts-iso|route-cts-iso|analyze|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_flow_ablation_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/flow-ablation-probe"
ART_DIR="${DP}/artifacts"
RV_DIR="${DP}/chain-refval"
GI_DIR="${DP}/chain-guide-iso"
GI_STAGE_DIR="${GI_DIR}/guide"
RG_DIR="${DP}/route-guide-iso"
CI_DIR="${DP}/chain-cts-iso"
CI_STAGE_DIR="${CI_DIR}/cts"
RC_DIR="${DP}/route-cts-iso"
AN_DIR="${DP}/analyze"
AN_RV_DIR="${AN_DIR}/refval"
AN_GI_DIR="${AN_DIR}/guide-iso"
AN_CI_DIR="${AN_DIR}/cts-iso"
CMP_DIR="${DP}/compare"
CTS_SDC="${SCRIPT_DIR}/picorv32.cts.sdc"
CTS_DEF_COMMITTED="${SCRIPT_DIR}/picorv32.cts.def"
PLACED_DEF="${SCRIPT_DIR}/picorv32.placed.def"
RV_STAGED_DEF="${RV_DIR}/picorv32.cts.def"
RV_LEGAL_DEF="${RV_DIR}/picorv32.legalized.def"
RV_GUIDE="${RV_DIR}/picorv32.refval.guide"
GI_GUIDE="${GI_STAGE_DIR}/picorv32.guiso.guide"
RG_STAGED_DEF="${RG_DIR}/picorv32.legalized.def"
CI_CTS_DEF="${CI_STAGE_DIR}/picorv32.cts.grus.def"
RC_STAGED_DEF="${RC_DIR}/picorv32.cts.grus.def"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from every container-side list on purpose: the phase bodies
# also run inside the container, where deleting it would unlink the log
# the host docker run is writing through the bind mount (the host guard
# removes it separately). Downstream discipline follows the artifact
# flow: chain-refval's legalized DEF feeds chain-guide-iso (host guide
# stage) -> route-guide-iso -> analyze/guide-iso, and chain-refval's own
# routed DEF feeds analyze/refval; chain-cts-iso feeds route-cts-iso ->
# analyze/cts-iso; analyze re-stages all three legs; compare/census
# derive from everything.
invalidate_artifacts() {
    rm -rf "${RV_DIR}" "${GI_DIR}" "${RG_DIR}" "${CI_DIR}" "${RC_DIR}" \
        "${AN_DIR}" "${CMP_DIR}"
}

invalidate_chain_refval() {
    # Runs inside the container too: never unlink this phase's own
    # container_reexec.* — the host docker run writes it through the
    # bind mount. analyze/guide-iso is downstream of route-guide-iso
    # (invalidated here), so its stale leg captures go too.
    find "${RV_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${GI_DIR}" "${RG_DIR}" "${AN_RV_DIR}" "${AN_GI_DIR}" \
        "${CMP_DIR}"
}

invalidate_chain_guide_iso() {
    rm -rf "${GI_DIR}" "${RG_DIR}" "${AN_GI_DIR}" "${CMP_DIR}"
}

invalidate_route_guide_iso() {
    find "${RG_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${AN_GI_DIR}" "${CMP_DIR}"
}

invalidate_chain_cts_iso() {
    rm -rf "${CI_DIR}" "${RC_DIR}" "${AN_CI_DIR}" "${CMP_DIR}"
}

invalidate_route_cts_iso() {
    find "${RC_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${AN_CI_DIR}" "${CMP_DIR}"
}

invalidate_analyze() {
    find "${AN_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${CMP_DIR}"
}

invalidate_compare() {
    rm -rf "${CMP_DIR}"
}

invalidate_all_outputs() {
    rm -rf "${DP}"
}

# The four container phases need the pinned image (openroad). On the
# host, re-exec just that phase inside it — same docker/colima fallback
# pattern as the sibling probes. Inside the container the phase body
# runs directly.
if { [ "${PHASE}" = "chain-refval" ] || [ "${PHASE}" = "route-guide-iso" ] \
    || [ "${PHASE}" = "route-cts-iso" ] || [ "${PHASE}" = "analyze" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running flow-ablation probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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

    case "${PHASE}" in
        chain-refval)     phase_dir="${RV_DIR}" ;;
        route-guide-iso)  phase_dir="${RG_DIR}" ;;
        route-cts-iso)    phase_dir="${RC_DIR}" ;;
        analyze)          phase_dir="${AN_DIR}" ;;
    esac
    mkdir -p "${phase_dir}"
    if [ "${PHASE}" = "analyze" ]; then
        mkdir -p "${AN_RV_DIR}" "${AN_GI_DIR}" "${AN_CI_DIR}"
    fi

    # Invalidate this phase's captures plus the downstream comparison
    # before the container handoff so a failed re-exec is classified on
    # this attempt, never against stale outputs. container_reexec.* is
    # removed here only — the container body re-runs the same
    # invalidator, which must not unlink the log the host docker run is
    # writing through the bind mount.
    case "${PHASE}" in
        chain-refval)     invalidate_chain_refval ;;
        route-guide-iso)  invalidate_route_guide_iso ;;
        route-cts-iso)    invalidate_route_cts_iso ;;
        analyze)          invalidate_analyze ;;
    esac
    rm -f "${phase_dir}/container_reexec.exit" \
        "${phase_dir}/container_reexec.runtime_s" \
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
        -w "/work/tests/designs/picorv32" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/picorv32/flow_ablation_probe.sh "${PHASE}" \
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
        if [ "${PHASE}" = "analyze" ]; then
            for leg_dir in "${AN_RV_DIR}" "${AN_GI_DIR}" "${AN_CI_DIR}"; do
                for suffix in a b; do
                    {
                        echo "containerized analyze re-exec failed before openroad capture"
                        cat "${AN_DIR}/container_reexec.log" 2>/dev/null || true
                    } > "${leg_dir}/openroad_analysis_${suffix}.log"
                    echo "container re-exec: ${docker_cmd} run ... flow_ablation_probe.sh analyze" \
                        > "${leg_dir}/openroad_analysis_${suffix}.command"
                    echo "${rc}" > "${leg_dir}/openroad_analysis_${suffix}.exit"
                    echo "${rt_s}" > "${leg_dir}/openroad_analysis_${suffix}.runtime_s"
                done
            done
        else
            {
                echo "containerized ${PHASE} re-exec failed before openroad capture"
                cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
            } > "${phase_dir}/openroad_drt.log"
            echo "container re-exec: ${docker_cmd} run ... flow_ablation_probe.sh ${PHASE}" \
                > "${phase_dir}/openroad_drt.command"
            echo "${rc}" > "${phase_dir}/openroad_drt.exit"
            echo "${rt_s}" > "${phase_dir}/openroad_drt.runtime_s"
        fi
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
    pdk="${pdk_root}/sky130A"
    pdk_lib="${pdk}/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
    pdk_tlef="${pdk}/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef"
    pdk_lef="${pdk}/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"
    pdk_rcx="${pdk}/libs.tech/openlane/rules.openrcx.sky130A.nom.calibre"
}

# The artifacts verdict gate for container phases — reads the pinned
# verdict without re-hashing. Anything but "ok" skips the phase with
# evidence, never a stale comparison.
artifacts_verdict() {
    python3 - "${ART_DIR}/artifacts.json" <<'PY'
import json, sys
try:
    print(json.load(open(sys.argv[1])).get("verdict", "missing"))
except Exception:
    print("missing")
PY
}

skip_unless_artifacts_ok() { # dir — writes skipped.txt and returns 1 on bad verdict
    local dir="$1" verdict
    verdict="$(artifacts_verdict)"
    if [ "${verdict}" != "ok" ]; then
        {
            echo "skipped: artifacts verdict=${verdict} — pinned inputs missing/mismatched (see artifacts/artifacts.json)"
        } > "${dir}/skipped.txt"
        echo "$2: skipped (artifacts verdict=${verdict})"
        return 1
    fi
    return 0
}

# ---------------------------------------------------------------------------
# Tcl writers
# ---------------------------------------------------------------------------

# chain-refval — the sibling's chain_ref.tcl verbatim modulo run-dir and
# output names: identical prelude, identical flags, identical stage order
# and marker grammar. One openroad process: read_inputs ->
# detailed_placement (DP_BEGIN/DP_END + legalized write_def + caught
# check_placement) -> global_route -guide_file -> identical
# detailed_route/check_antennas/write_def tail.
write_chain_refval_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def legal_def guide
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5" legal_def="$6" guide="$7"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${RV_DIR}/picorv32.cts.def" \
        SDC="${CTS_SDC}" \
        LEGAL_DEF="${legal_def}" GUIDE="${guide}" \
        DRC_RPT="${drc_rpt}" ANT_RPT="${ant_rpt}" \
        ROUTED_DEF="${routed_def}" <<'TCL_EOF'
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"
read_sdc "@SDC@"
set_routing_layers -signal met1-met5 -clock met3-met5
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20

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
puts "DRT-PROBE check_antennas [catch {check_antennas} r]; $r"

puts "DP_BEGIN"
set tdp0 [clock milliseconds]
puts "DRT-BEFORE detailed_placement"; flush stdout
detailed_placement
set tdp1 [clock milliseconds]
puts "DP_END"
puts "DRT-TIME detailed_placement_ms [expr {$tdp1 - $tdp0}]"; flush stdout
write_def "@LEGAL_DEF@"
puts "CHECK_BEGIN"
set chk_rc [catch {check_placement -verbose} chk_msg]
puts "CHECK_END"
puts "CHECK_TCL_RC $chk_rc"
if {$chk_rc != 0} { puts "CHECK_TCL_ERROR $chk_msg" }

puts "GR_BEFORE"
set t0 [clock milliseconds]
puts "DRT-BEFORE global_route"; flush stdout
global_route -verbose -allow_congestion -guide_file "@GUIDE@" -congestion_iterations 100
set t1 [clock milliseconds]
puts "GR_TIME [expr {$t1 - $t0}]"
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
}

# route-guide-iso — the sibling's route_ours.tcl verbatim modulo names:
# grus-eda guide -> read_guides + detailed_route. No
# set_global_routing_layer_adjustment and no global_route (those knobs
# only affect global_route, which this leg does not run); the guide
# already encodes grus-eda's layer choices.
write_route_guiso_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${RG_DIR}/picorv32.legalized.def" \
        SDC="${CTS_SDC}" GUIDE="${GI_GUIDE}" \
        DRC_RPT="${drc_rpt}" ANT_RPT="${ant_rpt}" \
        ROUTED_DEF="${routed_def}" <<'TCL_EOF'
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"
read_sdc "@SDC@"
set_routing_layers -signal met1-met5 -clock met3-met5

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
}

# route-cts-iso — the same skeleton as chain_refval.tcl (identical
# prelude, adjustments, GR flags, DRT tail; output names suffixed
# ctsiso) on the grus-eda CTS DEF. One process, DP->GR->DRT —
# deliberately identical in structure to chain-refval so the only
# difference is the CTS-produced input DEF.
write_route_ctsiso_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def legal_def guide
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5" legal_def="$6" guide="$7"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${RC_DIR}/picorv32.cts.grus.def" \
        SDC="${CTS_SDC}" \
        LEGAL_DEF="${legal_def}" GUIDE="${guide}" \
        DRC_RPT="${drc_rpt}" ANT_RPT="${ant_rpt}" \
        ROUTED_DEF="${routed_def}" <<'TCL_EOF'
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"
read_sdc "@SDC@"
set_routing_layers -signal met1-met5 -clock met3-met5
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20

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
puts "DRT-PROBE check_antennas [catch {check_antennas} r]; $r"

puts "DP_BEGIN"
set tdp0 [clock milliseconds]
puts "DRT-BEFORE detailed_placement"; flush stdout
detailed_placement
set tdp1 [clock milliseconds]
puts "DP_END"
puts "DRT-TIME detailed_placement_ms [expr {$tdp1 - $tdp0}]"; flush stdout
write_def "@LEGAL_DEF@"
puts "CHECK_BEGIN"
set chk_rc [catch {check_placement -verbose} chk_msg]
puts "CHECK_END"
puts "CHECK_TCL_RC $chk_rc"
if {$chk_rc != 0} { puts "CHECK_TCL_ERROR $chk_msg" }

puts "GR_BEFORE"
set t0 [clock milliseconds]
puts "DRT-BEFORE global_route"; flush stdout
global_route -verbose -allow_congestion -guide_file "@GUIDE@" -congestion_iterations 100
set t1 [clock milliseconds]
puts "GR_TIME [expr {$t1 - $t0}]"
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
}

# The identical dual-surface analysis Tcl for all three legs, split
# into two clean openroad processes per leg — tokens LIB TLEF LEF DEF
# SDC (analyze_a) / LIB TLEF LEF DEF SDC RCX_RULES (analyze_b); the ONLY
# substituted value that differs between the legs' files is DEF.
#
#   analyze_a.tcl  read_inputs -> parasitics_placement
#                  (set_wire_rc -layer met2 + estimate_parasitics
#                  -placement) -> metrics_placement (skew/latency/
#                  WNS-TNS, scalars written "w") -> check_placement
#                  (caught).
#   analyze_b.tcl  read_inputs -> parasitics_routed (OpenRCX
#                  extract_parasitics + write_spef + read_spef) ->
#                  metrics_routed (identical metrics block, scalars
#                  appended "a") -> instance_census (appends the
#                  DEF-level shared scalars keys).
#
# Why two processes: evaluating STA under placement-estimate
# parasitics and then again after extract_parasitics in ONE process
# segfaults inside OpenSTA (sta::ClkSkew::srcLatency ->
# sta::Tag::clkEdge on this pinned image — bisected: any one of the
# skew-report / propagated-clock-arrival / slack-query groups removed
# from surface A avoids it, so it is stale timing-graph state, not a
# single command). Separate processes give each parasitic surface an
# unpolluted STA state; the stage markers are identical in both files
# so the union of the two logs parses like the single-process layout.
# analysis_scalars.tcl is appended across processes so a surface-B
# abort cannot lose surface-A numbers. Marker pairs bracket each
# stage. Every Tcl command is one physical line; `== 0` not `![]`
# (AGENTS.md E0 lesson 3).
write_analysis_tcls() { # leg_dir def_path
    local leg_dir="$1" defp="$2"
    write_tcl "${leg_dir}/analyze_a.tcl" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${defp}" SDC="${CTS_SDC}" <<'TCL_EOF'
set t0 [clock milliseconds]
puts "ANALYZE-BEFORE read_inputs"; flush stdout
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
read_sdc "@SDC@"
set block [ord::get_db_block]
set out_dir [file dirname "@DEF@"]
cd $out_dir
set t1 [clock milliseconds]
puts "ANALYZE-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout

set t2 [clock milliseconds]
puts "ANALYZE-BEFORE parasitics_placement"; flush stdout
set_wire_rc -layer met2
estimate_parasitics -placement
set t3 [clock milliseconds]
puts "ANALYZE-TIME parasitics_placement_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "ANALYZE-BEFORE metrics_placement"; flush stdout
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup_placement [worst_clock_skew -setup]
set wcs_hold_placement [worst_clock_skew -hold]
set_propagated_clock [get_clocks core_clk]
set lat_max_placement -1.0
set lat_min_placement 1.0e9
set sink_pins_placement 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins_placement
            set a [get_property $p arrival_max_rise]
            if {$a > $lat_max_placement} { set lat_max_placement $a }
            if {$a < $lat_min_placement} { set lat_min_placement $a }
        }
    }
}
set wns_setup_placement [format "%.6f" [sta::worst_slack -max]]
set tns_setup_placement [format "%.6f" [sta::total_negative_slack -max]]
set wns_hold_placement [format "%.6f" [sta::worst_slack -min]]
set tns_hold_placement [format "%.6f" [sta::total_negative_slack -min]]
set fp [open [file join $out_dir analysis_scalars.tcl] "w"]
puts $fp "set wcs_setup_placement $wcs_setup_placement"
puts $fp "set wcs_hold_placement $wcs_hold_placement"
puts $fp "set lat_min_placement $lat_min_placement"
puts $fp "set lat_max_placement $lat_max_placement"
puts $fp "set sink_pins_placement $sink_pins_placement"
puts $fp "set wns_setup_ns_placement $wns_setup_placement"
puts $fp "set tns_setup_ns_placement $tns_setup_placement"
puts $fp "set wns_hold_ns_placement $wns_hold_placement"
puts $fp "set tns_hold_ns_placement $tns_hold_placement"
close $fp
set t5 [clock milliseconds]
puts "ANALYZE-TIME metrics_placement_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "ANALYZE-BEFORE check_placement"; flush stdout
puts "CHECK_BEGIN"
set chk_rc [catch {check_placement -verbose} chk_msg]
puts "CHECK_END"
puts "CHECK_TCL_RC $chk_rc"
if {$chk_rc != 0} { puts "CHECK_TCL_ERROR $chk_msg" }
set t7 [clock milliseconds]
puts "ANALYZE-TIME check_placement_ms [expr {$t7 - $t6}]"; flush stdout
exit
TCL_EOF

    write_tcl "${leg_dir}/analyze_b.tcl" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${defp}" SDC="${CTS_SDC}" RCX_RULES="${pdk_rcx}" <<'TCL_EOF'
set t0 [clock milliseconds]
puts "ANALYZE-BEFORE read_inputs"; flush stdout
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
read_sdc "@SDC@"
set block [ord::get_db_block]
set out_dir [file dirname "@DEF@"]
cd $out_dir
set t1 [clock milliseconds]
puts "ANALYZE-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout

set t2 [clock milliseconds]
puts "ANALYZE-BEFORE parasitics_routed"; flush stdout
define_process_corner -ext_model_index 0 X
extract_parasitics -ext_model_file "@RCX_RULES@" -lef_res
write_spef [file join $out_dir picorv32.routed.spef]
read_spef [file join $out_dir picorv32.routed.spef]
set t3 [clock milliseconds]
puts "ANALYZE-TIME parasitics_routed_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "ANALYZE-BEFORE metrics_routed"; flush stdout
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup_routed [worst_clock_skew -setup]
set wcs_hold_routed [worst_clock_skew -hold]
set_propagated_clock [get_clocks core_clk]
set lat_max_routed -1.0
set lat_min_routed 1.0e9
set sink_pins_routed 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins_routed
            set a [get_property $p arrival_max_rise]
            if {$a > $lat_max_routed} { set lat_max_routed $a }
            if {$a < $lat_min_routed} { set lat_min_routed $a }
        }
    }
}
set wns_setup_routed [format "%.6f" [sta::worst_slack -max]]
set tns_setup_routed [format "%.6f" [sta::total_negative_slack -max]]
set wns_hold_routed [format "%.6f" [sta::worst_slack -min]]
set tns_hold_routed [format "%.6f" [sta::total_negative_slack -min]]
set fp [open [file join $out_dir analysis_scalars.tcl] "a"]
puts $fp "set wcs_setup_routed $wcs_setup_routed"
puts $fp "set wcs_hold_routed $wcs_hold_routed"
puts $fp "set lat_min_routed $lat_min_routed"
puts $fp "set lat_max_routed $lat_max_routed"
puts $fp "set sink_pins_routed $sink_pins_routed"
puts $fp "set wns_setup_ns_routed $wns_setup_routed"
puts $fp "set tns_setup_ns_routed $tns_setup_routed"
puts $fp "set wns_hold_ns_routed $wns_hold_routed"
puts $fp "set tns_hold_ns_routed $tns_hold_routed"
close $fp
set t5 [clock milliseconds]
puts "ANALYZE-TIME metrics_routed_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "ANALYZE-BEFORE instance_census"; flush stdout
# sky130 clock-cell family: clkbuf/clkinv/clkinvlp/bufinv masters —
# the cells grus-eda cts and TritonCTS place on the clock net.
# Plain inverters (incl. the inv_6 dummy-load candidate) are NOT
# clock cells; the boundary is recorded in census warnings.
set fp [open [file join $out_dir analysis_census.txt] "w"]
set clock_cell_instances 0
array set is_clk_net {}
foreach inst [$block getInsts] {
    set mname [[$inst getMaster] getName]
    set is_clk 0
    foreach pat [list *clkbuf* *clkinv* *clkinvlp* *bufinv*] {
        if {[string match $pat $mname]} { set is_clk 1; break }
    }
    if {$is_clk} {
        incr clock_cell_instances
        set outfan 0
        foreach it [$inst getITerms] {
            if {[[$it getMTerm] getIoType] eq "OUTPUT"} {
                set n [$it getNet]
                if {$n ne "NULL"} { set outfan [llength [$n getITerms]] }
            }
        }
        puts $fp "[$inst getName] $mname $outfan"
        foreach it [$inst getITerms] {
            set n [$it getNet]
            if {$n ne "NULL"} { set is_clk_net([$n getName]) 1 }
        }
    }
}
close $fp
set clk_hpwl_dbu 0
set signal_nets 0
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        incr signal_nets
        if {[info exists is_clk_net([$net getName])]} {
            set bbox [$net getTermBBox]
            incr clk_hpwl_dbu [expr {[$bbox xMax] - [$bbox xMin] + [$bbox yMax] - [$bbox yMin]}]
        }
    }
}
set clock_net_count [llength [array names is_clk_net]]
set fp [open [file join $out_dir analysis_scalars.tcl] "a"]
puts $fp "set def_components [llength [$block getInsts]]"
puts $fp "set def_signal_nets $signal_nets"
puts $fp "set clock_cell_instances $clock_cell_instances"
puts $fp "set clock_net_count $clock_net_count"
puts $fp "set clock_net_hpwl_dbu $clk_hpwl_dbu"
close $fp
set t7 [clock milliseconds]
puts "ANALYZE-TIME instance_census_ms [expr {$t7 - $t6}]"; flush stdout
exit
TCL_EOF
}

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: hash + content-check pinned inputs vs committed oracles"
    local verdict rc
    set +e
    verdict="$(python3 "${EMIT}" artifacts)"
    rc=$?
    set -e
    echo "artifacts: ${verdict} (emit exit ${rc})"
    # Inputs are never regenerated by this probe — a non-ok verdict
    # must not leave stale downstream evidence behind.
    invalidate_artifacts
    if [ "${rc}" -ne 0 ]; then
        if [ "${verdict}" = "missing" ]; then
            {
                echo "artifacts verdict=missing — pinned inputs absent;"
                echo "regenerate them first (the probe never does):"
                echo "  bash tests/designs/picorv32/generate_ref.sh"
                echo "  bash tests/designs/generate_cts_ref.sh picorv32"
            } >&2
        fi
        echo "artifacts verdict=${verdict} — downstream phases will refuse" >&2
    fi
    return "${rc}"
}

phase_chain_refval() {
    # Container body: the pure-OpenROAD reference chain re-run —
    # detailed_placement -> global_route -> detailed_route tail on a
    # byte-copy of the committed picorv32.cts.def.
    echo "==> phase chain-refval: OpenROAD DP + global_route + detailed_route reference chain"
    mkdir -p "${RV_DIR}"
    invalidate_chain_refval

    resolve_pdk
    skip_unless_artifacts_ok "${RV_DIR}" "chain-refval" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${CTS_SDC}" \
        "${CTS_DEF_COMMITTED}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${RV_DIR}/skipped.txt"
        echo "chain-refval: skipped (missing inputs; see ${RV_DIR}/skipped.txt)"
        return 0
    fi

    cp "${CTS_DEF_COMMITTED}" "${RV_STAGED_DEF}"
    rm -f "${RV_DIR}/skipped.txt"
    openroad -version > "${RV_DIR}/openroad.version.txt" 2>&1 || true

    write_chain_refval_tcl "${RV_DIR}" chain_refval.tcl \
        "${RV_DIR}/picorv32.drt.refval.drc.rpt" \
        "${RV_DIR}/picorv32.antenna.refval.rpt" \
        "${RV_DIR}/picorv32.drt.refval.def" \
        "${RV_DIR}/picorv32.legalized.def" \
        "${RV_DIR}/picorv32.refval.guide"
    run_openroad "${RV_DIR}" "openroad_drt" "${RV_DIR}/chain_refval.tcl"
}

phase_chain_guide_iso() {
    # Host phase: release-build grus-eda, then emit guide-iso —
    # `route --guide-out` on chain-refval's legalized DEF (the emit
    # records ran:false + reason when the shared joint is absent).
    echo "==> phase chain-guide-iso: build + grus-eda route --guide-out on the refval legalized DEF"
    invalidate_chain_guide_iso
    mkdir -p "${GI_DIR}" "${GI_STAGE_DIR}"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${GI_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${GI_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; stage records ran:false" >&2
    fi
    python3 "${EMIT}" guide-iso
}

phase_route_guide_iso() {
    # Container body: stage a byte-copy of the SAME legalized DEF
    # chain-refval wrote, then OpenROAD read_guides <grus guide> +
    # detailed_route on it.
    echo "==> phase route-guide-iso: read_guides + detailed_route on the grus-eda guide"
    mkdir -p "${RG_DIR}"
    invalidate_route_guide_iso

    resolve_pdk
    skip_unless_artifacts_ok "${RG_DIR}" "route-guide-iso" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${CTS_SDC}" \
        "${RV_LEGAL_DEF}" "${GI_GUIDE}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${RG_DIR}/skipped.txt"
        echo "route-guide-iso: skipped (missing inputs; see ${RG_DIR}/skipped.txt)"
        return 0
    fi

    cp "${RV_LEGAL_DEF}" "${RG_STAGED_DEF}"
    rm -f "${RG_DIR}/skipped.txt"
    openroad -version > "${RG_DIR}/openroad.version.txt" 2>&1 || true

    write_route_guiso_tcl "${RG_DIR}" route_guiso.tcl \
        "${RG_DIR}/picorv32.drt.guiso.drc.rpt" \
        "${RG_DIR}/picorv32.antenna.guiso.rpt" \
        "${RG_DIR}/picorv32.drt.guiso.def"
    run_openroad "${RG_DIR}" "openroad_drt" "${RG_DIR}/route_guiso.tcl"
}

phase_chain_cts_iso() {
    # Host phase: release-build grus-eda, then emit cts-iso —
    # `cts` on the committed picorv32.placed.def (zero flag
    # overrides; sky130 defaults are the configuration under test).
    echo "==> phase chain-cts-iso: build + grus-eda cts on the reference placement"
    invalidate_chain_cts_iso
    mkdir -p "${CI_DIR}" "${CI_STAGE_DIR}"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${CI_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${CI_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; stage records ran:false" >&2
    fi
    python3 "${EMIT}" cts-iso
}

phase_route_cts_iso() {
    # Container body: stage a byte-copy of the grus-eda CTS DEF, then
    # the same openroad skeleton as chain-refval (DP -> GR -> DRT tail)
    # on it.
    echo "==> phase route-cts-iso: OpenROAD DP + global_route + detailed_route on the grus-eda CTS DEF"
    mkdir -p "${RC_DIR}"
    invalidate_route_cts_iso

    resolve_pdk
    skip_unless_artifacts_ok "${RC_DIR}" "route-cts-iso" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${CTS_SDC}" \
        "${CI_CTS_DEF}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${RC_DIR}/skipped.txt"
        echo "route-cts-iso: skipped (missing inputs; see ${RC_DIR}/skipped.txt)"
        return 0
    fi

    cp "${CI_CTS_DEF}" "${RC_STAGED_DEF}"
    rm -f "${RC_DIR}/skipped.txt"
    openroad -version > "${RC_DIR}/openroad.version.txt" 2>&1 || true

    write_route_ctsiso_tcl "${RC_DIR}" route_ctsiso.tcl \
        "${RC_DIR}/picorv32.drt.ctsiso.drc.rpt" \
        "${RC_DIR}/picorv32.antenna.ctsiso.rpt" \
        "${RC_DIR}/picorv32.drt.ctsiso.def" \
        "${RC_DIR}/picorv32.legalized.def" \
        "${RC_DIR}/picorv32.ctsiso.guide"
    run_openroad "${RC_DIR}" "openroad_drt" "${RC_DIR}/route_ctsiso.tcl"
}

phase_analyze() {
    # Container body: stage all three routed DEFs, generate the
    # identical dual-surface Tcl pair per leg, run two clean openroad
    # processes per leg (surface A then surface B; refval first).
    echo "==> phase analyze: identical-Tcl dual-surface OpenROAD analysis on all three routed DEFs"
    invalidate_analyze
    mkdir -p "${AN_RV_DIR}" "${AN_GI_DIR}" "${AN_CI_DIR}"

    resolve_pdk
    if ! skip_unless_artifacts_ok "${AN_DIR}" "analyze"; then
        for leg_dir in "${AN_RV_DIR}" "${AN_GI_DIR}" "${AN_CI_DIR}"; do
            cp "${AN_DIR}/skipped.txt" "${leg_dir}/skipped.txt" 2>/dev/null || true
        done
        return 0
    fi
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    # Stage byte-copies inside this probe's scratch — never the phase
    # dirs in place (the Tcl derives output paths from the DEF's
    # directory, and copies give each leg an identical DEF basename).
    stage_leg() { # leg_dir source_def missing_reason
        local leg_dir="$1" src="$2" reason="$3"
        if [ -f "${src}" ]; then
            cp "${src}" "${leg_dir}/picorv32.routed.def"
            rm -f "${leg_dir}/skipped.txt"
        else
            rm -f "${leg_dir}/picorv32.routed.def"
            {
                echo "skipped: missing source ${src} — ${reason} (see the producing leg's captures)"
            } > "${leg_dir}/skipped.txt"
        fi
    }
    stage_leg "${AN_RV_DIR}" "${RV_DIR}/picorv32.drt.refval.def" \
        "the chain-refval leg produced no routed DEF"
    stage_leg "${AN_GI_DIR}" "${RG_DIR}/picorv32.drt.guiso.def" \
        "the route-guide-iso leg produced no routed DEF"
    stage_leg "${AN_CI_DIR}" "${RC_DIR}/picorv32.drt.ctsiso.def" \
        "the route-cts-iso leg produced no routed DEF"

    # One Tcl pair per leg; only the DEF path differs.
    if [ -f "${AN_RV_DIR}/picorv32.routed.def" ]; then
        write_analysis_tcls "${AN_RV_DIR}" "${AN_RV_DIR}/picorv32.routed.def"
    fi
    if [ -f "${AN_GI_DIR}/picorv32.routed.def" ]; then
        write_analysis_tcls "${AN_GI_DIR}" "${AN_GI_DIR}/picorv32.routed.def"
    fi
    if [ -f "${AN_CI_DIR}/picorv32.routed.def" ]; then
        write_analysis_tcls "${AN_CI_DIR}" "${AN_CI_DIR}/picorv32.routed.def"
    fi

    # Sequential, independent processes; a leg failure does not skip
    # the others and a surface-A crash does not skip surface B
    # (separate processes by design — see write_analysis_tcls).
    for leg_dir in "${AN_RV_DIR}" "${AN_GI_DIR}" "${AN_CI_DIR}"; do
        if [ -f "${leg_dir}/analyze_a.tcl" ]; then
            run_openroad "${leg_dir}" "openroad_analysis_a" \
                "${leg_dir}/analyze_a.tcl"
            run_openroad "${leg_dir}" "openroad_analysis_b" \
                "${leg_dir}/analyze_b.tcl"
        else
            echo "analyze $(basename "${leg_dir}"): no staged DEF — leg not run"
        fi
    done
}

phase_compare() {
    echo "==> phase compare: parse all captures -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit flow_ablation_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    chain-refval)       phase_chain_refval ;;
    chain-guide-iso)    phase_chain_guide_iso ;;
    route-guide-iso)    phase_route_guide_iso ;;
    chain-cts-iso)      phase_chain_cts_iso ;;
    route-cts-iso)      phase_route_cts_iso ;;
    analyze)            phase_analyze ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        invalidate_all_outputs
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        for p in chain-refval chain-guide-iso route-guide-iso \
            chain-cts-iso route-cts-iso analyze; do
            set +e
            bash "${SCRIPT_DIR}/flow_ablation_probe.sh" "${p}"
            p_rc=$?
            set -e
            if [ "${p_rc}" -ne 0 ]; then
                echo "${p} phase failed (exit ${p_rc}); continuing" >&2
            fi
        done
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|chain-refval|chain-guide-iso|route-guide-iso|chain-cts-iso|route-cts-iso|analyze|compare|comparison|census]" >&2; exit 2 ;;
esac
