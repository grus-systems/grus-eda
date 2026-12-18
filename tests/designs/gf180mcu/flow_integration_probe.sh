#!/usr/bin/env bash
# gf180mcuD end-to-end flow-composition probe for grus-eda — measurement only.
#
# Measures the maximal grus-eda chain composed on ONE design:
#
#   chain-ours (host)  cargo build, then three sequential grus-eda
#                      invocations — `place --target-density 0.55` on the
#                      canonical floorplan DEF -> `cts` with the committed
#                      gf180 flag surface on THAT output -> `route
#                      --guide-out --layer-adjust 0.3` global-route guides.
#                      Each stage is its own captured subprocess; the
#                      chain stops at the first incomplete stage.
#   route-ours         (container) OpenROAD read_guides <grus guide> +
#                      detailed_route -output_drc + check_antennas +
#                      write_def on the staged chain-ours post-CTS DEF.
#   chain-ref          (container) the pure-OpenROAD reference chain:
#                      global_route -guide_file + the identical
#                      detailed_route/check_antennas/write_def tail on a
#                      byte-copy of the committed cts_probe ref DEF.
#   analyze            (container) both routed DEFs through ONE
#                      identical dual-surface analysis Tcl pair — two
#                      clean openroad processes per leg (a single
#                      process evaluating both parasitic surfaces
#                      segfaults inside OpenSTA; see write_analysis_tcls):
#                      process A: placement-estimate parasitics ->
#                      skew/latency/WNS-TNS surface -> check_placement;
#                      process B: OpenRCX extract_parasitics -> the same
#                      metrics surface -> buffer census. Marker-bracketed
#                      per stage.
#   compare/census      parse every capture into
#                      compare/comparison.json and emit the committed
#                      flow_integration_probe_census.json.
#
# Every prior gf180 probe fed its stage a reference-tool input; this
# probe measures composition — whatever breaks is recorded, not fixed.
# No production Rust changes; no tuning; no gf180mcu/multi-PDK support
# claim.
#
# Phases: artifacts (hash the 7 pinned inputs against the committed
# scoping + placement + cts censuses; on miss/mismatch rerun
# placement_probe.sh artifacts+ref and cts_probe.sh ref exactly once
# each — never any census) -> chain-ours -> route-ours -> chain-ref ->
# analyze -> compare -> census. Large outputs stay under gitignored
# runs/flow-integration-probe/; flow_integration_probe_census.json is
# the only committed result.
#
# Usage: tests/designs/gf180mcu/flow_integration_probe.sh [all|artifacts|chain-ours|route-ours|chain-ref|analyze|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_flow_integration_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/flow-integration-probe"
ART_DIR="${DP}/artifacts"
CHAIN_DIR="${DP}/chain-ours"
PLACE_DIR="${CHAIN_DIR}/place"
CTS_DIR="${CHAIN_DIR}/cts"
ROUTE_DIR="${CHAIN_DIR}/route"
RO_DIR="${DP}/route-ours"
CR_DIR="${DP}/chain-ref"
AN_DIR="${DP}/analyze"
REF_A_DIR="${AN_DIR}/ref"
OURS_A_DIR="${AN_DIR}/ours"
CMP_DIR="${DP}/compare"
FINAL_SDC="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
CANON_DEF="${SCRIPT_DIR}/runs/placement-probe/canonical/gcd.floorplan.def"
CTS_REF_DEF="${SCRIPT_DIR}/runs/cts-probe/ref/gcd.cts.def"
OURS_CTS_DEF="${CTS_DIR}/gcd.cts.def"
OURS_GUIDE="${ROUTE_DIR}/gcd.ours.guide"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from every list on purpose: the phase bodies also run inside
# the container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (the host guard removes it
# separately). chain-ours is host-only, so its invalidator may drop the
# downstream container captures but still never container_reexec.*.
# Downstream discipline: chain-ours feeds route-ours (staged DEF) which
# feeds analyze/ours; chain-ref feeds analyze/ref; analyze re-stages
# both legs; compare/census derive from everything.
invalidate_artifacts_regen() {
    rm -f "${ART_DIR}/placement_artifacts.log" \
        "${ART_DIR}/placement_artifacts.exit" \
        "${ART_DIR}/placement_artifacts.runtime_s" \
        "${ART_DIR}/placement_ref.log" \
        "${ART_DIR}/placement_ref.exit" \
        "${ART_DIR}/placement_ref.runtime_s" \
        "${ART_DIR}/cts_ref.log" \
        "${ART_DIR}/cts_ref.exit" \
        "${ART_DIR}/cts_ref.runtime_s"
}

invalidate_chain_ours() {
    rm -f "${CHAIN_DIR}/cargo-build.log" "${CHAIN_DIR}/cargo-build.exit" \
        "${PLACE_DIR}/place.json" "${PLACE_DIR}/place.stdout.log" \
        "${PLACE_DIR}/place.stderr.log" "${PLACE_DIR}/gcd.place.def" \
        "${CTS_DIR}/cts.json" "${CTS_DIR}/cts.stdout.log" \
        "${CTS_DIR}/cts.stderr.log" "${CTS_DIR}/gcd.cts.def" \
        "${CTS_DIR}/cts.report.json" \
        "${ROUTE_DIR}/route.json" "${ROUTE_DIR}/route.stdout.log" \
        "${ROUTE_DIR}/route.stderr.log" "${ROUTE_DIR}/gcd.ours.guide" \
        "${RO_DIR}/route_ours.tcl" "${RO_DIR}/skipped.txt" \
        "${RO_DIR}/openroad.version.txt" \
        "${RO_DIR}/gcd.cts.def" "${RO_DIR}/gcd.ours.drc.rpt" \
        "${RO_DIR}/gcd.ours.antenna.rpt" "${RO_DIR}/gcd.drt.ours.def" \
        "${RO_DIR}/openroad_drt.command" "${RO_DIR}/openroad_drt.exit" \
        "${RO_DIR}/openroad_drt.runtime_s" "${RO_DIR}/openroad_drt.log" \
        "${OURS_A_DIR}/gcd.routed.def" "${OURS_A_DIR}/analyze_a.tcl" \
        "${OURS_A_DIR}/analyze_b.tcl" "${OURS_A_DIR}/skipped.txt" \
        "${OURS_A_DIR}/openroad_analysis_a.command" \
        "${OURS_A_DIR}/openroad_analysis_a.exit" \
        "${OURS_A_DIR}/openroad_analysis_a.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_a.log" \
        "${OURS_A_DIR}/openroad_analysis_b.command" \
        "${OURS_A_DIR}/openroad_analysis_b.exit" \
        "${OURS_A_DIR}/openroad_analysis_b.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_b.log" \
        "${OURS_A_DIR}/analysis_scalars.tcl" \
        "${OURS_A_DIR}/analysis_census.txt" \
        "${OURS_A_DIR}/gcd.routed.spef" \
        "${OURS_A_DIR}"/*.totCap \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_route_ours() {
    rm -f "${RO_DIR}/route_ours.tcl" "${RO_DIR}/skipped.txt" \
        "${RO_DIR}/openroad.version.txt" \
        "${RO_DIR}/gcd.cts.def" "${RO_DIR}/gcd.ours.drc.rpt" \
        "${RO_DIR}/gcd.ours.antenna.rpt" "${RO_DIR}/gcd.drt.ours.def" \
        "${RO_DIR}/openroad_drt.command" "${RO_DIR}/openroad_drt.exit" \
        "${RO_DIR}/openroad_drt.runtime_s" "${RO_DIR}/openroad_drt.log" \
        "${OURS_A_DIR}/gcd.routed.def" "${OURS_A_DIR}/analyze_a.tcl" \
        "${OURS_A_DIR}/analyze_b.tcl" "${OURS_A_DIR}/skipped.txt" \
        "${OURS_A_DIR}/openroad_analysis_a.command" \
        "${OURS_A_DIR}/openroad_analysis_a.exit" \
        "${OURS_A_DIR}/openroad_analysis_a.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_a.log" \
        "${OURS_A_DIR}/openroad_analysis_b.command" \
        "${OURS_A_DIR}/openroad_analysis_b.exit" \
        "${OURS_A_DIR}/openroad_analysis_b.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_b.log" \
        "${OURS_A_DIR}/analysis_scalars.tcl" \
        "${OURS_A_DIR}/analysis_census.txt" \
        "${OURS_A_DIR}/gcd.routed.spef" \
        "${OURS_A_DIR}"/*.totCap \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_chain_ref() {
    rm -f "${CR_DIR}/chain_ref.tcl" "${CR_DIR}/skipped.txt" \
        "${CR_DIR}/openroad.version.txt" \
        "${CR_DIR}/gcd.cts.def" "${CR_DIR}/gcd.chain-ref.guide" \
        "${CR_DIR}/gcd.ref.drc.rpt" "${CR_DIR}/gcd.ref.antenna.rpt" \
        "${CR_DIR}/gcd.drt.ref.def" \
        "${CR_DIR}/openroad_drt.command" "${CR_DIR}/openroad_drt.exit" \
        "${CR_DIR}/openroad_drt.runtime_s" "${CR_DIR}/openroad_drt.log" \
        "${REF_A_DIR}/gcd.routed.def" "${REF_A_DIR}/analyze_a.tcl" \
        "${REF_A_DIR}/analyze_b.tcl" "${REF_A_DIR}/skipped.txt" \
        "${REF_A_DIR}/openroad_analysis_a.command" \
        "${REF_A_DIR}/openroad_analysis_a.exit" \
        "${REF_A_DIR}/openroad_analysis_a.runtime_s" \
        "${REF_A_DIR}/openroad_analysis_a.log" \
        "${REF_A_DIR}/openroad_analysis_b.command" \
        "${REF_A_DIR}/openroad_analysis_b.exit" \
        "${REF_A_DIR}/openroad_analysis_b.runtime_s" \
        "${REF_A_DIR}/openroad_analysis_b.log" \
        "${REF_A_DIR}/analysis_scalars.tcl" \
        "${REF_A_DIR}/analysis_census.txt" \
        "${REF_A_DIR}/gcd.routed.spef" \
        "${REF_A_DIR}"/*.totCap \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_analyze() {
    rm -f "${AN_DIR}/openroad.version.txt" \
        "${REF_A_DIR}/gcd.routed.def" "${REF_A_DIR}/analyze_a.tcl" \
        "${REF_A_DIR}/analyze_b.tcl" "${REF_A_DIR}/skipped.txt" \
        "${REF_A_DIR}/openroad_analysis_a.command" \
        "${REF_A_DIR}/openroad_analysis_a.exit" \
        "${REF_A_DIR}/openroad_analysis_a.runtime_s" \
        "${REF_A_DIR}/openroad_analysis_a.log" \
        "${REF_A_DIR}/openroad_analysis_b.command" \
        "${REF_A_DIR}/openroad_analysis_b.exit" \
        "${REF_A_DIR}/openroad_analysis_b.runtime_s" \
        "${REF_A_DIR}/openroad_analysis_b.log" \
        "${REF_A_DIR}/analysis_scalars.tcl" \
        "${REF_A_DIR}/analysis_census.txt" \
        "${REF_A_DIR}/gcd.routed.spef" \
        "${REF_A_DIR}"/*.totCap \
        "${OURS_A_DIR}/gcd.routed.def" "${OURS_A_DIR}/analyze_a.tcl" \
        "${OURS_A_DIR}/analyze_b.tcl" "${OURS_A_DIR}/skipped.txt" \
        "${OURS_A_DIR}/openroad_analysis_a.command" \
        "${OURS_A_DIR}/openroad_analysis_a.exit" \
        "${OURS_A_DIR}/openroad_analysis_a.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_a.log" \
        "${OURS_A_DIR}/openroad_analysis_b.command" \
        "${OURS_A_DIR}/openroad_analysis_b.exit" \
        "${OURS_A_DIR}/openroad_analysis_b.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis_b.log" \
        "${OURS_A_DIR}/analysis_scalars.tcl" \
        "${OURS_A_DIR}/analysis_census.txt" \
        "${OURS_A_DIR}/gcd.routed.spef" \
        "${OURS_A_DIR}"/*.totCap \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_all_outputs() {
    invalidate_artifacts_regen
    invalidate_chain_ours
    invalidate_chain_ref
    invalidate_analyze
    # Host-side only (artifacts regen never runs inside the container):
    # also drop every stale container-handoff capture.
    rm -f "${RO_DIR}/container_reexec.exit" \
        "${RO_DIR}/container_reexec.runtime_s" \
        "${RO_DIR}/container_reexec.log" \
        "${CR_DIR}/container_reexec.exit" \
        "${CR_DIR}/container_reexec.runtime_s" \
        "${CR_DIR}/container_reexec.log" \
        "${AN_DIR}/container_reexec.exit" \
        "${AN_DIR}/container_reexec.runtime_s" \
        "${AN_DIR}/container_reexec.log"
}

# The three container phases need the pinned image (openroad). On the
# host, re-exec just that phase inside it — same docker/colima fallback
# pattern as the sibling probes. Inside the container the phase body
# runs directly.
if { [ "${PHASE}" = "route-ours" ] || [ "${PHASE}" = "chain-ref" ] \
    || [ "${PHASE}" = "analyze" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running flow-integration probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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
        route-ours) phase_dir="${RO_DIR}" ;;
        chain-ref)  phase_dir="${CR_DIR}" ;;
        analyze)    phase_dir="${AN_DIR}" ;;
    esac
    mkdir -p "${phase_dir}"
    if [ "${PHASE}" = "analyze" ]; then
        mkdir -p "${REF_A_DIR}" "${OURS_A_DIR}"
    fi

    # Invalidate this phase's captures plus the downstream comparison
    # before the container handoff so a failed re-exec is classified on
    # this attempt, never against stale outputs. container_reexec.* is
    # removed here only — the container body re-runs the same
    # invalidator, which must not unlink the log the host docker run is
    # writing through the bind mount.
    case "${PHASE}" in
        route-ours) invalidate_route_ours ;;
        chain-ref)  invalidate_chain_ref ;;
        analyze)    invalidate_analyze ;;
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
        -w "/work/tests/designs/gf180mcu" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/gf180mcu/flow_integration_probe.sh "${PHASE}" \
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
            for leg_dir in "${REF_A_DIR}" "${OURS_A_DIR}"; do
                for suffix in a b; do
                    {
                        echo "containerized analyze re-exec failed before openroad capture"
                        cat "${AN_DIR}/container_reexec.log" 2>/dev/null || true
                    } > "${leg_dir}/openroad_analysis_${suffix}.log"
                    echo "container re-exec: ${docker_cmd} run ... flow_integration_probe.sh analyze" \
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
            echo "container re-exec: ${docker_cmd} run ... flow_integration_probe.sh ${PHASE}" \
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
    pdk="${pdk_root}/ciel/gf180mcu/versions/${PIN}/${VARIANT}"
    pdk_lib="${pdk}/libs.ref/${SCL}/lib/${SCL}__tt_025C_5v00.lib"
    pdk_tlef="${pdk}/libs.ref/${SCL}/techlef/${SCL}__nom.tlef"
    pdk_lef="${pdk}/libs.ref/${SCL}/lef/${SCL}.lef"
    pdk_rcx="${pdk}/libs.tech/openlane/rules.openrcx.gf180mcuD.nom"
}

# ---------------------------------------------------------------------------
# Tcl writers
# ---------------------------------------------------------------------------

# The routing-leg Tcl — emit_drt_probe's marker/record grammar verbatim:
# DRT-SURFACE x4, DRT-PROBE bare check_antennas, DRT-FATAL on missing
# commands, DRT-BEFORE/DRT-TIME ms markers, identical prelude
# (read_lef nom.tlef + cell lef, read_def, read_sdc,
# set_routing_layers -signal Metal2-Metal5,
# set_global_routing_layer_adjustment Metal2-Metal5 0.3). Only the
# first routing command differs: ours consumes the grus-eda guide via
# read_guides; ref produces its own via global_route -guide_file.
write_routing_tcl() { # leg_dir kind(ours|ref) tcl_name drc_rpt ant_rpt routed_def
    local leg_dir="$1" kind="$2" tcl_name="$3" \
        drc_rpt="$4" ant_rpt="$5" routed_def="$6"
    local first_name first_block
    if [ "${kind}" = "ours" ]; then
        first_name="read_guides"
        first_block="read_guides \"${OURS_GUIDE}\""
    else
        first_name="global_route"
        first_block="global_route -verbose -allow_congestion -guide_file \"${CR_DIR}/gcd.chain-ref.guide\""
    fi
    write_tcl "${leg_dir}/${tcl_name}" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" CTS_DEF="${leg_dir}/gcd.cts.def" \
        SDC="${FINAL_SDC}" FIRST_NAME="${first_name}" \
        FIRST_BLOCK="${first_block}" \
        DRC_RPT="${drc_rpt}" ANT_RPT="${ant_rpt}" \
        ROUTED_DEF="${routed_def}" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"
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
puts "DRT-BEFORE @FIRST_NAME@"; flush stdout
@FIRST_BLOCK@
set t1 [clock milliseconds]
puts "DRT-TIME @FIRST_NAME@_ms [expr {$t1 - $t0}]"; flush stdout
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

# The identical dual-surface analysis Tcl for both legs, split into two
# clean openroad processes per leg — tokens LIB TLEF LEF DEF SDC
# (analyze_a) / LIB TLEF LEF DEF SDC RCX_RULES (analyze_b); the ONLY
# substituted value that differs between the two legs' files is DEF.
#
#   analyze_a.tcl  read_inputs -> parasitics_placement
#                  (set_wire_rc -layer Metal2 + estimate_parasitics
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
        DEF="${defp}" SDC="${FINAL_SDC}" <<'TCL_EOF'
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
set_wire_rc -layer Metal2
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
        DEF="${defp}" SDC="${FINAL_SDC}" RCX_RULES="${pdk_rcx}" <<'TCL_EOF'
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
write_spef [file join $out_dir gcd.routed.spef]
read_spef [file join $out_dir gcd.routed.spef]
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
set clk_masters [list gf180mcu_fd_sc_mcu7t5v0__clkbuf_1 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 gf180mcu_fd_sc_mcu7t5v0__clkinv_2 gf180mcu_fd_sc_mcu7t5v0__inv_4]
set fp [open [file join $out_dir analysis_census.txt] "w"]
set clock_cell_instances 0
array set is_clk_net {}
foreach inst [$block getInsts] {
    set mname [[$inst getMaster] getName]
    if {$mname in $clk_masters} {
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
    echo "==> phase artifacts: hash 7 pinned inputs vs committed censuses"
    local verdict pa_rc=0 pr_rc=0 cr_rc=0 final t0 rt_s
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        # Regenerated inputs must not be compared against stale probe
        # outputs; clear this probe's captures (never runs/probe/
        # inputs, never upstream probe outputs, never any census).
        invalidate_all_outputs
        mkdir -p "${ART_DIR}"
        echo "==> inputs missing/mismatched; rerunning committed upstream phases once each"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" artifacts \
            > "${ART_DIR}/placement_artifacts.log" 2>&1
        pa_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${pa_rc}" > "${ART_DIR}/placement_artifacts.exit"
        echo "${rt_s}" > "${ART_DIR}/placement_artifacts.runtime_s"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" ref \
            > "${ART_DIR}/placement_ref.log" 2>&1
        pr_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${pr_rc}" > "${ART_DIR}/placement_ref.exit"
        echo "${rt_s}" > "${ART_DIR}/placement_ref.runtime_s"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/cts_probe.sh" ref \
            > "${ART_DIR}/cts_ref.log" 2>&1
        cr_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${cr_rc}" > "${ART_DIR}/cts_ref.exit"
        echo "${rt_s}" > "${ART_DIR}/cts_ref.runtime_s"
        final="$(python3 "${EMIT}" artifacts --post-regen \
            --placement-artifacts-exit "${pa_rc}" \
            --placement-ref-exit "${pr_rc}" \
            --cts-ref-exit "${cr_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_chain_ours() {
    # Host phase: release-build grus-eda, then the emitter runs the
    # three-stage chain as sequential captured subprocesses
    # (place -> cts -> route), stopping at the first incomplete stage.
    echo "==> phase chain-ours: build + grus-eda place -> cts -> route"
    mkdir -p "${CHAIN_DIR}" "${PLACE_DIR}" "${CTS_DIR}" "${ROUTE_DIR}"
    invalidate_chain_ours
    rm -f "${RO_DIR}/container_reexec.exit" \
        "${RO_DIR}/container_reexec.runtime_s" \
        "${RO_DIR}/container_reexec.log"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${CHAIN_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${CHAIN_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; chain records ran:false" >&2
    fi
    python3 "${EMIT}" chain
}

phase_route_ours() {
    # Container body: stage a byte-copy of the chain-ours post-CTS DEF,
    # then OpenROAD read_guides <grus guide> + detailed_route on it.
    echo "==> phase route-ours: read_guides + detailed_route on the grus-eda chain"
    mkdir -p "${RO_DIR}"
    invalidate_route_ours

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${FINAL_SDC}" \
        "${OURS_CTS_DEF}" "${OURS_GUIDE}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${RO_DIR}/skipped.txt"
        echo "route-ours: skipped (missing inputs; see ${RO_DIR}/skipped.txt)"
        return 0
    fi

    cp "${OURS_CTS_DEF}" "${RO_DIR}/gcd.cts.def"
    rm -f "${RO_DIR}/skipped.txt"
    openroad -version > "${RO_DIR}/openroad.version.txt" 2>&1 || true

    write_routing_tcl "${RO_DIR}" ours route_ours.tcl \
        "${RO_DIR}/gcd.ours.drc.rpt" "${RO_DIR}/gcd.ours.antenna.rpt" \
        "${RO_DIR}/gcd.drt.ours.def"
    run_openroad "${RO_DIR}" "openroad_drt" "${RO_DIR}/route_ours.tcl"
}

phase_chain_ref() {
    # Container body: the pure-OpenROAD reference chain — global_route
    # -guide_file on the committed cts_probe ref DEF + the identical
    # detailed_route/check_antennas/write_def tail.
    echo "==> phase chain-ref: OpenROAD global_route + detailed_route reference chain"
    mkdir -p "${CR_DIR}"
    invalidate_chain_ref

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${FINAL_SDC}" "${CTS_REF_DEF}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${CR_DIR}/skipped.txt"
        echo "chain-ref: skipped (missing inputs; see ${CR_DIR}/skipped.txt)"
        return 0
    fi

    cp "${CTS_REF_DEF}" "${CR_DIR}/gcd.cts.def"
    rm -f "${CR_DIR}/skipped.txt"
    openroad -version > "${CR_DIR}/openroad.version.txt" 2>&1 || true

    write_routing_tcl "${CR_DIR}" ref chain_ref.tcl \
        "${CR_DIR}/gcd.ref.drc.rpt" "${CR_DIR}/gcd.ref.antenna.rpt" \
        "${CR_DIR}/gcd.drt.ref.def"
    run_openroad "${CR_DIR}" "openroad_drt" "${CR_DIR}/chain_ref.tcl"
}

phase_analyze() {
    # Container body: stage both routed DEFs, generate the identical
    # dual-surface Tcl pair per leg, run two clean openroad processes
    # per leg (surface A then surface B; reference leg first).
    echo "==> phase analyze: identical-Tcl dual-surface OpenROAD analysis on both routed DEFs"
    mkdir -p "${REF_A_DIR}" "${OURS_A_DIR}"
    invalidate_analyze

    resolve_pdk
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    # Stage byte-copies inside this probe's scratch — never the phase
    # dirs in place (the Tcl derives output paths from the DEF's
    # directory, and copies give each leg an identical DEF basename).
    if [ -f "${CR_DIR}/gcd.drt.ref.def" ]; then
        cp "${CR_DIR}/gcd.drt.ref.def" "${REF_A_DIR}/gcd.routed.def"
        rm -f "${REF_A_DIR}/skipped.txt"
    else
        rm -f "${REF_A_DIR}/gcd.routed.def"
        {
            echo "skipped: missing source ${CR_DIR}/gcd.drt.ref.def — the chain-ref leg produced no routed DEF (see chain-ref/openroad_drt.*)"
        } > "${REF_A_DIR}/skipped.txt"
    fi
    if [ -f "${RO_DIR}/gcd.drt.ours.def" ]; then
        cp "${RO_DIR}/gcd.drt.ours.def" "${OURS_A_DIR}/gcd.routed.def"
        rm -f "${OURS_A_DIR}/skipped.txt"
    else
        rm -f "${OURS_A_DIR}/gcd.routed.def"
        {
            echo "skipped: missing source ${RO_DIR}/gcd.drt.ours.def — the route-ours leg produced no routed DEF (see route-ours/openroad_drt.*)"
        } > "${OURS_A_DIR}/skipped.txt"
    fi

    # One Tcl pair per leg; only the DEF path differs.
    if [ -f "${REF_A_DIR}/gcd.routed.def" ]; then
        write_analysis_tcls "${REF_A_DIR}" "${REF_A_DIR}/gcd.routed.def"
    fi
    if [ -f "${OURS_A_DIR}/gcd.routed.def" ]; then
        write_analysis_tcls "${OURS_A_DIR}" "${OURS_A_DIR}/gcd.routed.def"
    fi

    # Sequential, independent processes; a ref-leg failure does not
    # skip the ours leg and vice versa, and a surface-A crash does not
    # skip surface B (separate processes by design — see
    # write_analysis_tcls).
    if [ -f "${REF_A_DIR}/analyze_a.tcl" ]; then
        run_openroad "${REF_A_DIR}" "openroad_analysis_a" \
            "${REF_A_DIR}/analyze_a.tcl"
        run_openroad "${REF_A_DIR}" "openroad_analysis_b" \
            "${REF_A_DIR}/analyze_b.tcl"
    else
        echo "analyze ref: no staged DEF — leg not run"
    fi
    if [ -f "${OURS_A_DIR}/analyze_a.tcl" ]; then
        run_openroad "${OURS_A_DIR}" "openroad_analysis_a" \
            "${OURS_A_DIR}/analyze_a.tcl"
        run_openroad "${OURS_A_DIR}" "openroad_analysis_b" \
            "${OURS_A_DIR}/analyze_b.tcl"
    else
        echo "analyze ours: no staged DEF — leg not run"
    fi
}

phase_compare() {
    echo "==> phase compare: parse all captures -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit flow_integration_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    chain-ours)         phase_chain_ours ;;
    route-ours)         phase_route_ours ;;
    chain-ref)          phase_chain_ref ;;
    analyze)            phase_analyze ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        phase_chain_ours || echo "chain-ours phase failed; continuing" >&2
        for p in route-ours chain-ref analyze; do
            set +e
            bash "${SCRIPT_DIR}/flow_integration_probe.sh" "${p}"
            p_rc=$?
            set -e
            if [ "${p_rc}" -ne 0 ]; then
                echo "${p} phase failed (exit ${p_rc}); continuing" >&2
            fi
        done
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|chain-ours|route-ours|chain-ref|analyze|compare|comparison|census]" >&2; exit 2 ;;
esac
