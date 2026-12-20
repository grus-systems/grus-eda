#!/usr/bin/env bash
# jpeg (sky130) end-to-end flow-composition probe for grus-eda —
# measurement only, at 6x the picorv32 scale (61,569 cells).
#
# Measures the maximal grus-eda chain composed on ONE design:
#
#   chain-ours (host)  cargo build, then sequential grus-eda
#                      invocations — `place --target-density 0.6` on
#                      the floorplan DEF -> `cts` with zero flag
#                      overrides on THAT output, consuming the derived
#                      propagated jpeg.cts.sdc. The chain stops at the
#                      first incomplete stage. No harness-imposed
#                      timeout: runtime is measured, not bounded.
#   chain-ours-dp      (container) OpenROAD detailed_placement on the
#                      post-CTS DEF -> legalized DEF + caught
#                      check_placement + Placement Analysis block,
#                      plus two clean HPWL-recompute processes
#                      (place output and committed placed.def).
#   chain-post (host)  emit parses the dp captures into dp.json +
#                      hpwl sidecars, then `route --guide-out` on the
#                      legalized DEF (only when dp completed).
#   route-ours         (container) OpenROAD read_guides <grus guide> +
#                      detailed_route -output_drc + check_antennas +
#                      write_def on a staged copy of the ours
#                      legalized DEF.
#   chain-ref          (container) TWO openroad processes — jpeg has
#                      no committed post-CTS DEF, so
#                      openroad_cts_ref runs the committed
#                      flow_probe_cts_ref.tcl verbatim (TritonCTS on
#                      jpeg.placed.def -> chain-ref/jpeg.cts.def +
#                      census/scalar files), then openroad_drt runs
#                      the generated chain_ref.tcl: detailed_placement
#                      (same census as ours) -> global_route
#                      -congestion_iterations 100 -> the identical
#                      detailed_route/check_antennas/write_def tail.
#                      A TritonCTS failure is a measured finding
#                      (first_blocking_class: tritoncts), not a probe
#                      failure.
#   analyze            (container) both routed DEFs through ONE
#                      identical dual-surface analysis Tcl pair — two
#                      clean openroad processes per leg (a single
#                      process evaluating both parasitic surfaces
#                      segfaults inside OpenSTA; see write_analysis_tcls):
#                      process A: placement-estimate parasitics ->
#                      skew/latency/WNS-TNS surface -> check_placement;
#                      process B: OpenRCX extract_parasitics -> the same
#                      metrics surface -> clock-cell census.
#   compare/census      parse every capture into
#                      compare/comparison.json and emit the committed
#                      flow_probe_census.json.
#
# Every prior jpeg probe fed its stage a reference-tool input; this
# probe measures composition — whatever breaks is recorded, not fixed.
# No production Rust changes; no tuning; no reference-artifact
# regeneration (generate_ref.sh / generate_cts_ref.sh /
# generate_drt_ref.sh / generate_guide_ref.sh /
# generate_guide_ours_spef.sh are never invoked).
#
# Phases: artifacts (derive the propagated jpeg.cts.sdc, then hash +
# content-check the pinned inputs against the committed oracle JSON;
# verdict ok|missing|mismatch — NO regen, a bad input is a hard
# artifact_acquisition block) -> chain-ours (build + place + cts +
# chain-ours-dp + chain-post) -> route-ours -> chain-ref -> analyze ->
# compare -> census. Large outputs stay under gitignored
# runs/flow-probe/; flow_probe_census.json is the only committed result.
#
# Usage: tests/designs/jpeg/flow_probe.sh [all|artifacts|chain-ours|chain-ours-dp|route-ours|chain-ref|analyze|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_flow_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/flow-probe"
ART_DIR="${DP}/artifacts"
CHAIN_DIR="${DP}/chain-ours"
PLACE_DIR="${CHAIN_DIR}/place"
CTS_DIR="${CHAIN_DIR}/cts"
DPL_DIR="${CHAIN_DIR}/dp"
ROUTE_DIR="${CHAIN_DIR}/route"
RO_DIR="${DP}/route-ours"
CR_DIR="${DP}/chain-ref"
AN_DIR="${DP}/analyze"
REF_A_DIR="${AN_DIR}/ref"
OURS_A_DIR="${AN_DIR}/ours"
CMP_DIR="${DP}/compare"
CTS_SDC="${DP}/derived/jpeg.cts.sdc"
JPEG_SDC="${SCRIPT_DIR}/jpeg.sdc"
PLACED_DEF="${SCRIPT_DIR}/jpeg.placed.def"
CTS_REF_TCL="${SCRIPT_DIR}/flow_probe_cts_ref.tcl"
OURS_CTS_DEF="${CTS_DIR}/jpeg.cts.def"
LEGAL_DEF="${DPL_DIR}/jpeg.cts.legalized.def"
OURS_GUIDE="${ROUTE_DIR}/jpeg.ours.guide"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from every list on purpose: the phase bodies also run inside
# the container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (the host guard removes it
# separately). chain-ours is host-driven, so its invalidator may drop
# the downstream container captures but still never container_reexec.*.
# Downstream discipline: chain-ours feeds route-ours (staged DEF) which
# feeds analyze/ours; chain-ref feeds analyze/ref; analyze re-stages
# both legs; compare/census derive from everything.
invalidate_artifacts() {
    rm -rf "${CHAIN_DIR}" "${RO_DIR}" "${CR_DIR}" "${AN_DIR}" "${CMP_DIR}"
}

invalidate_chain_ours() {
    rm -rf "${CHAIN_DIR}" "${RO_DIR}" "${OURS_A_DIR}" "${CMP_DIR}"
    rm -f "${RO_DIR}/container_reexec.exit" \
        "${RO_DIR}/container_reexec.runtime_s" \
        "${RO_DIR}/container_reexec.log"
}

invalidate_chain_ours_dp() {
    # Runs inside the container: never unlink this phase's own
    # container_reexec.* — the host docker run writes it through the
    # bind mount.
    find "${DPL_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${ROUTE_DIR}" "${RO_DIR}" "${OURS_A_DIR}" "${CMP_DIR}"
}

invalidate_route_ours() {
    find "${RO_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${OURS_A_DIR}" "${CMP_DIR}"
}

invalidate_chain_ref() {
    find "${CR_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${REF_A_DIR}" "${CMP_DIR}"
}

invalidate_analyze() {
    find "${AN_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${CMP_DIR}"
}

invalidate_all_outputs() {
    rm -rf "${DP}"
}

# The four container phases need the pinned image (openroad). On the
# host, re-exec just that phase inside it — same docker/colima fallback
# pattern as the sibling probes. Inside the container the phase body
# runs directly.
if { [ "${PHASE}" = "chain-ours-dp" ] || [ "${PHASE}" = "route-ours" ] \
    || [ "${PHASE}" = "chain-ref" ] || [ "${PHASE}" = "analyze" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running flow probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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
        chain-ours-dp) phase_dir="${DPL_DIR}" ;;
        route-ours)    phase_dir="${RO_DIR}" ;;
        chain-ref)     phase_dir="${CR_DIR}" ;;
        analyze)       phase_dir="${AN_DIR}" ;;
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
        chain-ours-dp) invalidate_chain_ours_dp ;;
        route-ours)    invalidate_route_ours ;;
        chain-ref)     invalidate_chain_ref ;;
        analyze)       invalidate_analyze ;;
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
        -w "/work/tests/designs/jpeg" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/jpeg/flow_probe.sh "${PHASE}" \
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
                    echo "container re-exec: ${docker_cmd} run ... flow_probe.sh analyze" \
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
            echo "container re-exec: ${docker_cmd} run ... flow_probe.sh ${PHASE}" \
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

# The chain-ours-dp Tcl set — three clean openroad processes:
#   dp_ours.tcl    read_lef x2 + read_def <post-CTS DEF> -> DP_BEGIN/
#                  DP_END bracketed detailed_placement -> write_def
#                  legalized DEF -> caught check_placement (CHECK_*
#                  marker block so the shared parser reads the verdict).
#   hpwl_ours.tcl  identical HPWL recompute on the place output.
#   hpwl_ref.tcl   identical HPWL recompute on the committed placed.def.
# The HPWL expression is generate_ref.sh step 8 verbatim: getTermBBox
# dx+dy summed over non-special nets.
write_dp_tcls() { # dpl_dir cts_def_path
    local dpl_dir="$1" cts_def="$2"
    write_tcl "${dpl_dir}/dp_ours.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${cts_def}" \
        LEGAL_DEF="${LEGAL_DEF}" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CTS_DEF@"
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
exit
TCL_EOF

    write_tcl "${dpl_dir}/hpwl_ours.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${PLACE_DIR}/jpeg.place.def" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
set block [ord::get_db_block]
set hpwl 0
set snets 0
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        incr snets
        set bbox [$net getTermBBox]
        set dx [expr {[$bbox xMax] - [$bbox xMin]}]
        set dy [expr {[$bbox yMax] - [$bbox yMin]}]
        incr hpwl [expr {$dx + $dy}]
    }
}
puts "HPWL_DB_U $hpwl"
puts "HPWL_SIGNAL_NETS $snets"
exit
TCL_EOF

    write_tcl "${dpl_dir}/hpwl_ref.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${PLACED_DEF}" <<'TCL_EOF'
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
set block [ord::get_db_block]
set hpwl 0
set snets 0
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        incr snets
        set bbox [$net getTermBBox]
        set dx [expr {[$bbox xMax] - [$bbox xMin]}]
        set dy [expr {[$bbox yMax] - [$bbox yMin]}]
        incr hpwl [expr {$dx + $dy}]
    }
}
puts "HPWL_DB_U $hpwl"
puts "HPWL_SIGNAL_NETS $snets"
exit
TCL_EOF
}

# route-ours — ours leg: grus-eda guide -> read_guides +
# detailed_route. No set_global_routing_layer_adjustment (no
# global_route on this leg); set_routing_layers is the committed
# prelude, identical on both legs.
write_route_ours_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${RO_DIR}/jpeg.cts.def" \
        SDC="${CTS_SDC}" GUIDE="${OURS_GUIDE}" \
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

# chain-ref — the pure-OpenROAD reference chain in ONE openroad
# process: identical prelude -> detailed_placement (same census as
# ours) -> global_route -congestion_iterations 100 (the committed
# jpeg.guide measuring stick, generate_ref.sh step 5c) -> the
# identical detailed_route/check_antennas/write_def tail as
# route-ours.
write_chain_ref_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def legal_def guide
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5" legal_def="$6" guide="$7"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${CR_DIR}/jpeg.cts.def" \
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

# The identical dual-surface analysis Tcl for both legs, split into two
# clean openroad processes per leg — tokens LIB TLEF LEF DEF SDC
# (analyze_a) / LIB TLEF LEF DEF SDC RCX_RULES (analyze_b); the ONLY
# substituted value that differs between the two legs' files is DEF.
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
write_spef [file join $out_dir jpeg.routed.spef]
read_spef [file join $out_dir jpeg.routed.spef]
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
    local verdict
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    # Inputs are never regenerated by this probe — a non-ok verdict
    # must not leave stale downstream evidence behind.
    invalidate_artifacts
}

phase_chain_ours() {
    # Host phase: release-build grus-eda, then chain-pre (place -> cts),
    # the chain-ours-dp container leg (only when cts completed), then
    # chain-post (dp.json + the guide stage).
    echo "==> phase chain-ours: build + grus-eda place -> cts -> dp -> route"
    invalidate_chain_ours
    mkdir -p "${CHAIN_DIR}" "${PLACE_DIR}" "${CTS_DIR}" "${DPL_DIR}" "${ROUTE_DIR}"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${CHAIN_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${CHAIN_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; chain records ran:false" >&2
    fi
    python3 "${EMIT}" chain-pre

    local cts_done
    cts_done="$(python3 - "${CTS_DIR}/cts.json" <<'PY' 2>/dev/null || echo False
import json, sys
try:
    print(json.load(open(sys.argv[1])).get("completed"))
except Exception:
    print("False")
PY
)"
    if [ "${cts_done}" = "True" ]; then
        set +e
        bash "${SCRIPT_DIR}/flow_probe.sh" chain-ours-dp
        local dp_rc=$?
        set -e
        if [ "${dp_rc}" -ne 0 ]; then
            echo "chain-ours-dp failed (exit ${dp_rc}); continuing" >&2
        fi
    else
        echo "chain-ours-dp: cts did not complete — dp leg not run"
    fi
    python3 "${EMIT}" chain-post
}

phase_chain_ours_dp() {
    # Container body: detailed_placement on the post-CTS DEF + the two
    # HPWL recomputes. Runs only when invoked after a completed cts —
    # the file guards below are the standalone-invocation path.
    echo "==> phase chain-ours-dp: detailed_placement + HPWL recomputes"
    mkdir -p "${DPL_DIR}"
    invalidate_chain_ours_dp

    resolve_pdk
    skip_unless_artifacts_ok "${DPL_DIR}" "chain-ours-dp" || return 0
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${OURS_CTS_DEF}" "${PLACED_DEF}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${DPL_DIR}/skipped.txt"
        echo "chain-ours-dp: skipped (missing inputs; see ${DPL_DIR}/skipped.txt)"
        return 0
    fi
    if [ ! -f "${PLACE_DIR}/jpeg.place.def" ]; then
        {
            echo "skipped: missing ${PLACE_DIR}/jpeg.place.def — place did not produce a DEF"
        } > "${DPL_DIR}/skipped.txt"
        echo "chain-ours-dp: skipped (no place DEF)"
        return 0
    fi

    rm -f "${DPL_DIR}/skipped.txt"
    openroad -version > "${DPL_DIR}/openroad.version.txt" 2>&1 || true

    write_dp_tcls "${DPL_DIR}" "${OURS_CTS_DEF}"
    run_openroad "${DPL_DIR}" "openroad_dpl" "${DPL_DIR}/dp_ours.tcl"
    run_openroad "${DPL_DIR}" "openroad_hpwl_ours" "${DPL_DIR}/hpwl_ours.tcl"
    run_openroad "${DPL_DIR}" "openroad_hpwl_ref" "${DPL_DIR}/hpwl_ref.tcl"
}

phase_route_ours() {
    # Container body: stage a byte-copy of the ours legalized DEF under
    # the identical basename the ref leg uses, then OpenROAD
    # read_guides <grus guide> + detailed_route on it.
    echo "==> phase route-ours: read_guides + detailed_route on the grus-eda chain"
    mkdir -p "${RO_DIR}"
    invalidate_route_ours

    resolve_pdk
    skip_unless_artifacts_ok "${RO_DIR}" "route-ours" || return 0
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${pdk_lib}" "${CTS_SDC}" \
        "${LEGAL_DEF}" "${OURS_GUIDE}"; do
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

    cp "${LEGAL_DEF}" "${RO_DIR}/jpeg.cts.def"
    rm -f "${RO_DIR}/skipped.txt"
    openroad -version > "${RO_DIR}/openroad.version.txt" 2>&1 || true

    write_route_ours_tcl "${RO_DIR}" route_ours.tcl \
        "${RO_DIR}/jpeg.drt.ours.drc.rpt" \
        "${RO_DIR}/jpeg.antenna.ours.rpt" \
        "${RO_DIR}/jpeg.drt.ours.def"
    run_openroad "${RO_DIR}" "openroad_drt" "${RO_DIR}/route_ours.tcl"
}

phase_chain_ref() {
    # Container body, TWO openroad processes: openroad_cts_ref runs the
    # committed flow_probe_cts_ref.tcl verbatim (TritonCTS on the pinned
    # jpeg.placed.def -> chain-ref/jpeg.cts.def + cts_census.txt +
    # cts_scalars.tcl); then openroad_drt runs the generated
    # chain_ref.tcl — detailed_placement -> global_route
    # -congestion_iterations 100 -> the identical
    # detailed_route/check_antennas/write_def tail. jpeg has no
    # committed post-CTS DEF, so the CTS leg is generated in-probe; a
    # TritonCTS failure is a measured finding (first_blocking_class:
    # tritoncts), not a probe failure.
    echo "==> phase chain-ref: in-probe TritonCTS + OpenROAD DP/GR/DRT reference chain"
    mkdir -p "${CR_DIR}"
    invalidate_chain_ref

    resolve_pdk
    skip_unless_artifacts_ok "${CR_DIR}" "chain-ref" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${CTS_SDC}" \
        "${PLACED_DEF}" "${CTS_REF_TCL}"; do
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

    rm -f "${CR_DIR}/skipped.txt"
    openroad -version > "${CR_DIR}/openroad.version.txt" 2>&1 || true

    # Process 1 — the committed Tcl verbatim; its write_def lands on the
    # staged basename chain-ref/jpeg.cts.def directly (no second copy).
    run_openroad "${CR_DIR}" "openroad_cts_ref" \
        "${CTS_REF_TCL}"

    # Process 2 — only when TritonCTS produced its DEF; otherwise the
    # phase still completes so the census classifies (tritoncts).
    if [ -f "${CR_DIR}/jpeg.cts.def" ]; then
        write_chain_ref_tcl "${CR_DIR}" chain_ref.tcl \
            "${CR_DIR}/jpeg.drt.ref.drc.rpt" \
            "${CR_DIR}/jpeg.antenna.ref.rpt" \
            "${CR_DIR}/jpeg.drt.ref.def" \
            "${CR_DIR}/jpeg.cts.legalized.def" \
            "${CR_DIR}/jpeg.ref.guide"
        run_openroad "${CR_DIR}" "openroad_drt" "${CR_DIR}/chain_ref.tcl"
    else
        {
            echo "skipped: upstream TritonCTS (flow_probe_cts_ref.tcl) did not produce ${CR_DIR}/jpeg.cts.def — see openroad_cts_ref.*"
        } > "${CR_DIR}/skipped.txt"
        echo "chain-ref: openroad_drt skipped (no jpeg.cts.def from TritonCTS)"
    fi
}

phase_analyze() {
    # Container body: stage both routed DEFs, generate the identical
    # dual-surface Tcl pair per leg, run two clean openroad processes
    # per leg (surface A then surface B; reference leg first).
    echo "==> phase analyze: identical-Tcl dual-surface OpenROAD analysis on both routed DEFs"
    invalidate_analyze
    mkdir -p "${REF_A_DIR}" "${OURS_A_DIR}"

    resolve_pdk
    if ! skip_unless_artifacts_ok "${AN_DIR}" "analyze"; then
        for leg_dir in "${REF_A_DIR}" "${OURS_A_DIR}"; do
            cp "${AN_DIR}/skipped.txt" "${leg_dir}/skipped.txt" 2>/dev/null || true
        done
        return 0
    fi
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    # Stage byte-copies inside this probe's scratch — never the phase
    # dirs in place (the Tcl derives output paths from the DEF's
    # directory, and copies give each leg an identical DEF basename).
    if [ -f "${CR_DIR}/jpeg.drt.ref.def" ]; then
        cp "${CR_DIR}/jpeg.drt.ref.def" "${REF_A_DIR}/jpeg.routed.def"
        rm -f "${REF_A_DIR}/skipped.txt"
    else
        rm -f "${REF_A_DIR}/jpeg.routed.def"
        {
            echo "skipped: missing source ${CR_DIR}/jpeg.drt.ref.def — the chain-ref leg produced no routed DEF (see chain-ref/openroad_drt.*)"
        } > "${REF_A_DIR}/skipped.txt"
    fi
    if [ -f "${RO_DIR}/jpeg.drt.ours.def" ]; then
        cp "${RO_DIR}/jpeg.drt.ours.def" "${OURS_A_DIR}/jpeg.routed.def"
        rm -f "${OURS_A_DIR}/skipped.txt"
    else
        rm -f "${OURS_A_DIR}/jpeg.routed.def"
        {
            echo "skipped: missing source ${RO_DIR}/jpeg.drt.ours.def — the route-ours leg produced no routed DEF (see route-ours/openroad_drt.*)"
        } > "${OURS_A_DIR}/skipped.txt"
    fi

    # One Tcl pair per leg; only the DEF path differs.
    if [ -f "${REF_A_DIR}/jpeg.routed.def" ]; then
        write_analysis_tcls "${REF_A_DIR}" "${REF_A_DIR}/jpeg.routed.def"
    fi
    if [ -f "${OURS_A_DIR}/jpeg.routed.def" ]; then
        write_analysis_tcls "${OURS_A_DIR}" "${OURS_A_DIR}/jpeg.routed.def"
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
    echo "==> phase census: emit flow_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    chain-ours)         phase_chain_ours ;;
    chain-ours-dp)      phase_chain_ours_dp ;;
    route-ours)         phase_route_ours ;;
    chain-ref)          phase_chain_ref ;;
    analyze)            phase_analyze ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        invalidate_all_outputs
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        phase_chain_ours || echo "chain-ours phase failed; continuing" >&2
        for p in route-ours chain-ref analyze; do
            set +e
            bash "${SCRIPT_DIR}/flow_probe.sh" "${p}"
            p_rc=$?
            set -e
            if [ "${p_rc}" -ne 0 ]; then
                echo "${p} phase failed (exit ${p_rc}); continuing" >&2
            fi
        done
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|chain-ours|chain-ours-dp|route-ours|chain-ref|analyze|compare|comparison|census]" >&2; exit 2 ;;
esac
