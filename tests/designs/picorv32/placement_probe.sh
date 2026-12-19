#!/usr/bin/env bash
# picorv32 (sky130) placement probe for grus-eda — measurement only.
#
# Isolates the placement main effect left unmeasured by the sibling
# pico-flow-ablation-probe (committed flow_ablation_probe_census.json)
# and compares the two pre-CTS placements directly:
#
#   place      (host) cargo build + grus-eda `place` on
#              picorv32.floorplan.def, zero flag overrides —
#              --target-density 0.55 (config.yaml PL_TARGET_DENSITY,
#              the reference global_placement -density 0.55).
#   cts-p      (container) staged byte-copy of place/picorv32.place.def
#              -> one openroad process: generate_cts_ref.sh step-A
#              verbatim modulo paths (TritonCTS -root_buf clkbuf_16
#              -buf_list "clkbuf_8 clkbuf_4 clkbuf_2" -wire_unit 20 +
#              repair_clock_nets + set_wire_rc/estimate_parasitics
#              -placement + the report surface + census + scalars +
#              write_def picorv32.cts.p.def) with CTS-BEFORE/CTS-TIME
#              stage markers added. The reverse-direction composition:
#              whether TritonCTS accepts grus-eda's placement is the
#              pre-registered Q1, answered by tritoncts_acceptance
#              evidence, never by absent output.
#   route-p    (container) staged byte-copy of cts-p/picorv32.cts.p.def
#              -> the chain-refval skeleton verbatim modulo paths:
#              detailed_placement (DP_BEGIN/DP_END census +
#              write_def picorv32.legalized.def + caught
#              check_placement) -> global_route -congestion_iterations
#              100 -guide_file picorv32.p.guide -> identical
#              detailed_route/check_antennas/write_def tail.
#   quality    (container) two independent legs, one identical
#              quality.tcl each: ours <- staged place.def, ref <-
#              staged committed picorv32.placed.def. Per-net HPWL
#              (nets.tsv), per-instance placed bbox (insts.tsv), and
#              scalars incl. core bbox -> bin-density + per-net
#              distribution aggregations.
#   analyze    (container) staged picorv32.drt.p.def -> the sibling's
#              identical dual-process analyze_a/analyze_b Tcl pair
#              (placement-estimate surface + OpenRCX routed surface).
#   compare/census (host) parse every capture into
#              compare/comparison.json and emit the committed
#              placement_probe_census.json — placement main effect +
#              interaction arithmetic vs the committed ablation
#              census, place reproducibility, tritoncts acceptance,
#              Part-2 distributions.
#
# Every pinned input is hash-verified against sha256 oracles resolved
# from the committed flow_integration_probe_census.json plus DEF header
# content checks against the committed oracle JSONs (picorv32.sdc via
# an authoring-time pin — no census records it); a missing or
# mismatched input is a hard artifact_acquisition block — the probe
# never regenerates reference artifacts. No production Rust changes;
# no tuning; no modification of sibling or gf180 probe harnesses.
#
# Phases: artifacts -> place -> cts-p -> route-p -> quality ->
# analyze -> compare -> census. Large outputs stay under gitignored
# runs/placement-probe/; placement_probe_census.json is the only
# committed result.
#
# Usage: tests/designs/picorv32/placement_probe.sh [all|artifacts|place|cts-p|route-p|quality|analyze|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_placement_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/placement-probe"
ART_DIR="${DP}/artifacts"
PLACE_DIR="${DP}/place"
CTS_DIR="${DP}/cts-p"
ROUTE_DIR="${DP}/route-p"
QUAL_DIR="${DP}/quality"
QUAL_OURS_DIR="${QUAL_DIR}/ours"
QUAL_REF_DIR="${QUAL_DIR}/ref"
AN_DIR="${DP}/analyze"
AN_P_DIR="${AN_DIR}/p"
CMP_DIR="${DP}/compare"
SDC="${SCRIPT_DIR}/picorv32.sdc"
CTS_SDC="${SCRIPT_DIR}/picorv32.cts.sdc"
PLACE_DEF="${PLACE_DIR}/picorv32.place.def"
CTS_P_STAGED_DEF="${CTS_DIR}/picorv32.place.def"
CTS_P_DEF="${CTS_DIR}/picorv32.cts.p.def"
RP_STAGED_DEF="${ROUTE_DIR}/picorv32.cts.p.def"
PLACED_DEF="${SCRIPT_DIR}/picorv32.placed.def"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from every container-side find-delete on purpose: the phase
# bodies also run inside the container, where deleting it would unlink
# the log the host docker run is writing through the bind mount (the
# host guard removes it separately). Downstream discipline follows the
# artifact flow: place feeds cts-p and quality/ours; cts-p feeds
# route-p; route-p feeds analyze; quality.ref consumes the committed
# picorv32.placed.def and is unaffected by place re-runs; compare and
# census derive from everything.
invalidate_artifacts() {
    rm -rf "${PLACE_DIR}" "${CTS_DIR}" "${ROUTE_DIR}" "${QUAL_DIR}" \
        "${AN_DIR}" "${CMP_DIR}"
}

invalidate_place() {
    # Host phase: no container_reexec.* of its own. quality/ref is
    # downstream-independent (committed placed.def) and survives.
    rm -rf "${PLACE_DIR}" "${CTS_DIR}" "${ROUTE_DIR}" \
        "${QUAL_OURS_DIR}" "${AN_DIR}" "${CMP_DIR}"
}

invalidate_cts_p() {
    find "${CTS_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${ROUTE_DIR}" "${AN_DIR}" "${CMP_DIR}"
}

invalidate_route_p() {
    find "${ROUTE_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${AN_DIR}" "${CMP_DIR}"
}

invalidate_quality() {
    find "${QUAL_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${CMP_DIR}"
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
if { [ "${PHASE}" = "cts-p" ] || [ "${PHASE}" = "route-p" ] \
    || [ "${PHASE}" = "quality" ] || [ "${PHASE}" = "analyze" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running placement probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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
        cts-p)     phase_dir="${CTS_DIR}" ;;
        route-p)   phase_dir="${ROUTE_DIR}" ;;
        quality)   phase_dir="${QUAL_DIR}" ;;
        analyze)   phase_dir="${AN_DIR}" ;;
    esac
    mkdir -p "${phase_dir}"
    if [ "${PHASE}" = "quality" ]; then
        mkdir -p "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"
    fi
    if [ "${PHASE}" = "analyze" ]; then
        mkdir -p "${AN_P_DIR}"
    fi

    # Invalidate this phase's captures plus the downstream comparison
    # before the container handoff so a failed re-exec is classified on
    # this attempt, never against stale outputs. container_reexec.* is
    # removed here only — the container body re-runs the same
    # invalidator, which must not unlink the log the host docker run is
    # writing through the bind mount.
    case "${PHASE}" in
        cts-p)     invalidate_cts_p ;;
        route-p)   invalidate_route_p ;;
        quality)   invalidate_quality ;;
        analyze)   invalidate_analyze ;;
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
        bash /work/tests/designs/picorv32/placement_probe.sh "${PHASE}" \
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
        case "${PHASE}" in
            cts-p)
                {
                    echo "containerized cts-p re-exec failed before openroad capture"
                    cat "${CTS_DIR}/container_reexec.log" 2>/dev/null || true
                } > "${CTS_DIR}/openroad_cts.log"
                echo "container re-exec: ${docker_cmd} run ... placement_probe.sh cts-p" \
                    > "${CTS_DIR}/openroad_cts.command"
                echo "${rc}" > "${CTS_DIR}/openroad_cts.exit"
                echo "${rt_s}" > "${CTS_DIR}/openroad_cts.runtime_s"
                ;;
            route-p)
                {
                    echo "containerized route-p re-exec failed before openroad capture"
                    cat "${ROUTE_DIR}/container_reexec.log" 2>/dev/null || true
                } > "${ROUTE_DIR}/openroad_drt.log"
                echo "container re-exec: ${docker_cmd} run ... placement_probe.sh route-p" \
                    > "${ROUTE_DIR}/openroad_drt.command"
                echo "${rc}" > "${ROUTE_DIR}/openroad_drt.exit"
                echo "${rt_s}" > "${ROUTE_DIR}/openroad_drt.runtime_s"
                ;;
            quality)
                for leg_dir in "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"; do
                    {
                        echo "containerized quality re-exec failed before openroad capture"
                        cat "${QUAL_DIR}/container_reexec.log" 2>/dev/null || true
                    } > "${leg_dir}/openroad_quality.log"
                    echo "container re-exec: ${docker_cmd} run ... placement_probe.sh quality" \
                        > "${leg_dir}/openroad_quality.command"
                    echo "${rc}" > "${leg_dir}/openroad_quality.exit"
                    echo "${rt_s}" > "${leg_dir}/openroad_quality.runtime_s"
                done
                ;;
            analyze)
                for suffix in a b; do
                    {
                        echo "containerized analyze re-exec failed before openroad capture"
                        cat "${AN_DIR}/container_reexec.log" 2>/dev/null || true
                    } > "${AN_P_DIR}/openroad_analysis_${suffix}.log"
                    echo "container re-exec: ${docker_cmd} run ... placement_probe.sh analyze" \
                        > "${AN_P_DIR}/openroad_analysis_${suffix}.command"
                    echo "${rc}" > "${AN_P_DIR}/openroad_analysis_${suffix}.exit"
                    echo "${rt_s}" > "${AN_P_DIR}/openroad_analysis_${suffix}.runtime_s"
                done
                ;;
        esac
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

# cts-p — generate_cts_ref.sh step-A body verbatim modulo DEF/SDC/output
# paths, plus CTS-BEFORE/CTS-TIME stage markers bracketing read_inputs,
# clock_tree_synthesis, repair_clock_nets, parasitics_placement,
# report_surface, cts_census, write_def (drive tritoncts_acceptance and
# per-stage runtimes). Every Tcl command is one physical line; `== 0`
# not `![]` (AGENTS.md E0 lesson 3).
write_cts_p_tcl() { # leg_dir tcl_name
    local leg_dir="$1" tcl_name="$2"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${CTS_P_STAGED_DEF}" SDC="${SDC}" \
        CTS_DIR="${CTS_DIR}" <<'TCL_EOF'
set t0 [clock milliseconds]
puts "CTS-BEFORE read_inputs"; flush stdout
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
read_sdc "@SDC@"
set block [ord::get_db_block]
foreach inst [$block getInsts] { set pre([$inst getName]) 1 }
set t1 [clock milliseconds]
puts "CTS-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout

set t2 [clock milliseconds]
puts "CTS-BEFORE clock_tree_synthesis"; flush stdout
clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16 -buf_list "sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" -wire_unit 20
set t3 [clock milliseconds]
puts "CTS-TIME clock_tree_synthesis_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "CTS-BEFORE repair_clock_nets"; flush stdout
repair_clock_nets
set t5 [clock milliseconds]
puts "CTS-TIME repair_clock_nets_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "CTS-BEFORE parasitics_placement"; flush stdout
set_wire_rc -layer met2
estimate_parasitics -placement
set t7 [clock milliseconds]
puts "CTS-TIME parasitics_placement_ms [expr {$t7 - $t6}]"; flush stdout

set t8 [clock milliseconds]
puts "CTS-BEFORE report_surface"; flush stdout
report_cts_config
report_cts
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]

# report_clock_skew prints only the worst skew pair, so max/min insertion delay
# is collected per pin here: the propagated rise arrival at every register clock
# pin (the active edge — fall arrivals sit a half-period out and are not the
# insertion delay), max corner, matching the -setup skew surface.
set_propagated_clock [get_clocks *]
set lat_max -1.0
set lat_min 1.0e9
set sink_pins 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins
            set a [get_property $p arrival_max_rise]
            if {$a > $lat_max} { set lat_max $a }
            if {$a < $lat_min} { set lat_min $a }
        }
    }
}
set t9 [clock milliseconds]
puts "CTS-TIME report_surface_ms [expr {$t9 - $t8}]"; flush stdout

set t10 [clock milliseconds]
puts "CTS-BEFORE cts_census"; flush stdout
# Inserted-instance census: master + output-net ITerm count (unconnected output
# reads as the literal object NULL; fanout <= 1 is the dummy-load classifier).
set fp [open "@CTS_DIR@/cts_census.txt" "w"]
foreach inst [$block getInsts] {
    if {[info exists pre([$inst getName])] == 0} {
        set outfan 0
        foreach it [$inst getITerms] {
            if {[[$it getMTerm] getIoType] eq "OUTPUT"} {
                set n [$it getNet]
                if {$n ne "NULL"} { set outfan [llength [$n getITerms]] }
            }
        }
        puts $fp "[$inst getName] [[$inst getMaster] getName] $outfan"
    }
}
close $fp

# Every net attached to an inserted instance is on the clock tree: the root net
# through the root buffer's input, the subnets between buffers, and the leaf
# nets to the sinks and dummy loads.
array set is_clk_net {}
foreach inst [$block getInsts] {
    if {[info exists pre([$inst getName])] == 0} {
        foreach it [$inst getITerms] {
            set n [$it getNet]
            if {$n ne "NULL"} { set is_clk_net([$n getName]) 1 }
        }
    }
}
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

set fp [open "@CTS_DIR@/cts_scalars.tcl" "w"]
puts $fp "set def_components [llength [$block getInsts]]"
puts $fp "set def_signal_nets $signal_nets"
puts $fp "set wcs_setup $wcs_setup"
puts $fp "set wcs_hold $wcs_hold"
puts $fp "set lat_max $lat_max"
puts $fp "set lat_min $lat_min"
puts $fp "set sink_pins $sink_pins"
puts $fp "set clock_net_hpwl_dbu $clk_hpwl_dbu"
puts $fp "set clock_net_count $clock_net_count"
close $fp
set t11 [clock milliseconds]
puts "CTS-TIME cts_census_ms [expr {$t11 - $t10}]"; flush stdout

set t12 [clock milliseconds]
puts "CTS-BEFORE write_def"; flush stdout
write_def "@CTS_DIR@/picorv32.cts.p.def"
set t13 [clock milliseconds]
puts "CTS-TIME write_def_ms [expr {$t13 - $t12}]"; flush stdout
exit
TCL_EOF
}

# route-p — the sibling's write_chain_refval_tcl body verbatim modulo
# substituted paths/names: identical prelude, identical flags, identical
# stage order and marker grammar. The only differences are the staged
# input DEF (picorv32.cts.p.def), the guide/output/report names, and
# the run dir.
write_route_p_tcl() { # leg_dir tcl_name drc_rpt ant_rpt routed_def legal_def guide
    local leg_dir="$1" tcl_name="$2" \
        drc_rpt="$3" ant_rpt="$4" routed_def="$5" legal_def="$6" guide="$7"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        CTS_DEF="${RP_STAGED_DEF}" \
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

# quality — one identical Tcl per leg; only @DEF@/@OUT_DIR@ differ.
# Per-net HPWL on the getTermBBox dx+dy basis (identical to
# generate_ref.sh step 8 / the committed hpwl recompute), per-instance
# placed bbox for bin density, core bbox as the dbRow::getBBox union
# (inst-union fallback recorded in Python when unavailable), die area,
# and the is_clock pin census that splits clock vs signal nets.
# Every Tcl command is one physical line; `== 0` not `![]`.
write_quality_tcl() { # leg_dir tcl_name def_path out_dir
    local leg_dir="$1" tcl_name="$2" defp="$3" outd="$4"
    write_tcl "${leg_dir}/${tcl_name}" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${defp}" SDC="${SDC}" OUT_DIR="${outd}" <<'TCL_EOF'
set t0 [clock milliseconds]
puts "QUALITY-BEFORE read_inputs"; flush stdout
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
read_sdc "@SDC@"
set block [ord::get_db_block]
set t1 [clock milliseconds]
puts "QUALITY-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout

set t2 [clock milliseconds]
puts "QUALITY-BEFORE parasitics_placement"; flush stdout
set_wire_rc -layer met2
estimate_parasitics -placement
set t3 [clock milliseconds]
puts "QUALITY-TIME parasitics_placement_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "QUALITY-BEFORE clock_pins"; flush stdout
# clock-pin full-name set (flat inst/pin naming). Verified: zero
# instance names in picorv32.placed.def contain '/', so
# get_full_name $p == "<odb inst>/<odb mterm>" for every pin.
array set clk_pin {}
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            set clk_pin([get_full_name $p]) 1
        }
    }
}
set n_clk_pins [llength [array names clk_pin]]
set t5 [clock milliseconds]
puts "QUALITY-TIME clock_pins_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "QUALITY-BEFORE nets_dump"; flush stdout
# nets.tsv — per-net half-perimeter HPWL, basis IDENTICAL to
# generate_ref.sh step 8 / the committed hpwl recompute:
# getTermBBox dx+dy summed per non-special net. Fields:
#   hpwl_dbu <TAB> nterms <TAB> is_clock <TAB> net_name
# (name last — DEF names may contain escaped whitespace; join key is
#  the verbatim odb getName, identical netlist => identical names)
set fp [open "@OUT_DIR@/nets.tsv" "w"]
set signal_nets 0
set clock_nets 0
foreach net [$block getNets] {
    if {[$net isSpecial] == 0} {
        incr signal_nets
        set bbox [$net getTermBBox]
        set hpwl [expr {[$bbox xMax]-[$bbox xMin] + [$bbox yMax]-[$bbox yMin]}]
        set nterms [expr {[llength [$net getITerms]] + [llength [$net getBTerms]]}]
        set is_clk 0
        foreach it [$net getITerms] {
            set nm "[[ $it getInst] getName]/[[ $it getMTerm] getName]"
            if {[info exists clk_pin($nm)]} { set is_clk 1; break }
        }
        if {$is_clk == 1} { incr clock_nets }
        puts $fp "$hpwl\t$nterms\t$is_clk\t[$net getName]"
    }
}
close $fp
set t7 [clock milliseconds]
puts "QUALITY-TIME nets_dump_ms [expr {$t7 - $t6}]"; flush stdout

set t8 [clock milliseconds]
puts "QUALITY-BEFORE insts_dump"; flush stdout
# insts.tsv — per-instance master + placed bbox (dbu) for bin density:
#   master <TAB> x1 <TAB> y1 <TAB> x2 <TAB> y2 <TAB> inst_name
set fp [open "@OUT_DIR@/insts.tsv" "w"]
set n_skip 0
set insts_written 0
foreach inst [$block getInsts] {
    if {[catch {set bb [$inst getBBox]}] == 0 && [$bb xMax] > [$bb xMin] && [$bb yMax] > [$bb yMin]} {
        puts $fp "[[ $inst getMaster] getName]\t[$bb xMin]\t[$bb yMin]\t[$bb xMax]\t[$bb yMax]\t[$inst getName]"
        incr insts_written
    } else {
        incr n_skip
    }
}
close $fp
set t9 [clock milliseconds]
puts "QUALITY-TIME insts_dump_ms [expr {$t9 - $t8}]"; flush stdout

set t10 [clock milliseconds]
puts "QUALITY-BEFORE scalars"; flush stdout
# quality_scalars.tcl — counts + core bbox (rows union; dbRow::getBBox
# inside catch per row; n_rows_ok==0 -> core_bbox lines absent ->
# Python inst-union fallback, basis recorded) + die area.
set n_rows_ok 0
set bxmin 999999999999999
set bymin 999999999999999
set bxmax -999999999999999
set bymax -999999999999999
foreach row [$block getRows] {
    if {[catch {set rb [$row getBBox]}] == 0} {
        if {[$rb xMin] < $bxmin} { set bxmin [$rb xMin] }
        if {[$rb yMin] < $bymin} { set bymin [$rb yMin] }
        if {[$rb xMax] > $bxmax} { set bxmax [$rb xMax] }
        if {[$rb yMax] > $bymax} { set bymax [$rb yMax] }
        incr n_rows_ok
    }
}
set die_area_dbu null
if {[catch {set da [$block getDieArea]}] == 0} {
    if {[catch {set da_w [expr {([$da xMax]-[$da xMin])*([$da yMax]-[$da yMin])}]}] == 0} {
        set die_area_dbu $da_w
    }
}
set fp [open "@OUT_DIR@/quality_scalars.tcl" "w"]
puts $fp "set n_clk_pins $n_clk_pins"
puts $fp "set signal_nets $signal_nets"
puts $fp "set def_components [llength [$block getInsts]]"
puts $fp "set insts_total [llength [$block getInsts]]"
puts $fp "set insts_skipped $n_skip"
puts $fp "set clock_nets $clock_nets"
puts $fp "set core_bbox_rows $n_rows_ok"
if {$n_rows_ok > 0} {
    puts $fp "set core_bbox_xmin $bxmin"
    puts $fp "set core_bbox_ymin $bymin"
    puts $fp "set core_bbox_xmax $bxmax"
    puts $fp "set core_bbox_ymax $bymax"
    puts $fp "set core_bbox_basis rows"
} else {
    puts $fp "set core_bbox_basis none"
}
puts $fp "set die_area_dbu $die_area_dbu"
close $fp
set t11 [clock milliseconds]
puts "QUALITY-TIME scalars_ms [expr {$t11 - $t10}]"; flush stdout
exit
TCL_EOF
}

# The identical dual-surface analysis Tcl for leg p — copied verbatim
# from flow_ablation_probe.sh: analyze_a.tcl (read_inputs ->
# parasitics_placement -> metrics_placement -> check_placement) and
# analyze_b.tcl (read_inputs -> parasitics_routed OpenRCX ->
# metrics_routed -> instance_census), two clean processes per leg for
# the recorded OpenSTA segfault reason. Only the @DEF@ token differs
# from the sibling's legs; the Tcl text must be identical.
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

phase_place() {
    # Host phase: release-build grus-eda, then emit place — the
    # sibling's exact `place` argv, zero flag overrides. Downstream
    # captures are invalidated up front so a failed place never feeds
    # stale inputs to cts-p/quality.
    echo "==> phase place: build + grus-eda place on picorv32.floorplan.def"
    invalidate_place
    mkdir -p "${PLACE_DIR}"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${PLACE_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${PLACE_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; stage records ran:false" >&2
    fi
    python3 "${EMIT}" place
}

phase_cts_p() {
    # Container body: staged byte-copy of the grus-eda place DEF, then
    # one openroad process — generate_cts_ref.sh step-A verbatim
    # modulo paths (TritonCTS + repair + placement parasitics + report
    # surface + census + scalars + write_def) with stage markers.
    echo "==> phase cts-p: TritonCTS on the grus-eda placement (reverse-direction composition)"
    mkdir -p "${CTS_DIR}"
    invalidate_cts_p

    resolve_pdk
    skip_unless_artifacts_ok "${CTS_DIR}" "cts-p" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${SDC}" \
        "${PLACE_DEF}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${CTS_DIR}/skipped.txt"
        echo "cts-p: skipped (missing inputs; see ${CTS_DIR}/skipped.txt)"
        return 0
    fi

    cp "${PLACE_DEF}" "${CTS_P_STAGED_DEF}"
    rm -f "${CTS_DIR}/skipped.txt"
    openroad -version > "${CTS_DIR}/openroad.version.txt" 2>&1 || true

    write_cts_p_tcl "${CTS_DIR}" cts_p.tcl
    run_openroad "${CTS_DIR}" "openroad_cts" "${CTS_DIR}/cts_p.tcl"
}

phase_route_p() {
    # Container body: stage a byte-copy of the cts-p DEF, then the
    # chain-refval skeleton (DP -> GR -> DRT tail) on it.
    echo "==> phase route-p: OpenROAD DP + global_route + detailed_route on the chain-P post-CTS DEF"
    mkdir -p "${ROUTE_DIR}"
    invalidate_route_p

    resolve_pdk
    skip_unless_artifacts_ok "${ROUTE_DIR}" "route-p" || return 0
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${CTS_SDC}" \
        "${CTS_P_DEF}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${ROUTE_DIR}/skipped.txt"
        echo "route-p: skipped (missing inputs; see ${ROUTE_DIR}/skipped.txt)"
        return 0
    fi

    cp "${CTS_P_DEF}" "${RP_STAGED_DEF}"
    rm -f "${ROUTE_DIR}/skipped.txt"
    openroad -version > "${ROUTE_DIR}/openroad.version.txt" 2>&1 || true

    write_route_p_tcl "${ROUTE_DIR}" route_p.tcl \
        "${ROUTE_DIR}/picorv32.drt.p.drc.rpt" \
        "${ROUTE_DIR}/picorv32.antenna.p.rpt" \
        "${ROUTE_DIR}/picorv32.drt.p.def" \
        "${ROUTE_DIR}/picorv32.legalized.def" \
        "${ROUTE_DIR}/picorv32.p.guide"
    run_openroad "${ROUTE_DIR}" "openroad_drt" "${ROUTE_DIR}/route_p.tcl"
}

phase_quality() {
    # Container body: two independent legs — ours staged from the
    # grus-eda place DEF, ref staged from the committed
    # picorv32.placed.def — each running the identical quality.tcl.
    # A missing leg input skips only that leg.
    echo "==> phase quality: per-net HPWL + bin-density on both pre-CTS placements"
    mkdir -p "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"
    invalidate_quality
    mkdir -p "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"

    resolve_pdk
    if ! skip_unless_artifacts_ok "${QUAL_DIR}" "quality"; then
        for leg_dir in "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"; do
            cp "${QUAL_DIR}/skipped.txt" "${leg_dir}/skipped.txt" 2>/dev/null || true
        done
        return 0
    fi
    openroad -version > "${QUAL_DIR}/openroad.version.txt" 2>&1 || true

    stage_leg() { # leg_dir source_def missing_reason
        local leg_dir="$1" src="$2" reason="$3"
        if [ -f "${src}" ]; then
            cp "${src}" "${leg_dir}/picorv32.placement.def"
            rm -f "${leg_dir}/skipped.txt"
        else
            rm -f "${leg_dir}/picorv32.placement.def"
            {
                echo "skipped: missing source ${src} — ${reason} (see the producing stage's captures)"
            } > "${leg_dir}/skipped.txt"
        fi
    }
    stage_leg "${QUAL_OURS_DIR}" "${PLACE_DEF}" \
        "the place stage produced no picorv32.place.def"
    stage_leg "${QUAL_REF_DIR}" "${PLACED_DEF}" \
        "the committed picorv32.placed.def is absent"

    if [ -f "${QUAL_OURS_DIR}/picorv32.placement.def" ]; then
        write_quality_tcl "${QUAL_OURS_DIR}" quality.tcl \
            "${QUAL_OURS_DIR}/picorv32.placement.def" "${QUAL_OURS_DIR}"
    fi
    if [ -f "${QUAL_REF_DIR}/picorv32.placement.def" ]; then
        write_quality_tcl "${QUAL_REF_DIR}" quality.tcl \
            "${QUAL_REF_DIR}/picorv32.placement.def" "${QUAL_REF_DIR}"
    fi

    for leg_dir in "${QUAL_OURS_DIR}" "${QUAL_REF_DIR}"; do
        if [ -f "${leg_dir}/quality.tcl" ]; then
            run_openroad "${leg_dir}" "openroad_quality" \
                "${leg_dir}/quality.tcl"
        else
            echo "quality $(basename "${leg_dir}"): no staged DEF — leg not run"
        fi
    done
}

phase_analyze() {
    # Container body: stage the route-p routed DEF, generate the
    # identical dual-surface Tcl pair, run two clean openroad
    # processes (surface A then surface B).
    echo "==> phase analyze: identical-Tcl dual-surface OpenROAD analysis on the chain-P routed DEF"
    mkdir -p "${AN_DIR}"
    invalidate_analyze
    mkdir -p "${AN_P_DIR}"

    resolve_pdk
    if ! skip_unless_artifacts_ok "${AN_DIR}" "analyze"; then
        cp "${AN_DIR}/skipped.txt" "${AN_P_DIR}/skipped.txt" 2>/dev/null || true
        return 0
    fi
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    # Stage a byte-copy inside this probe's scratch — never the phase
    # dir in place (the Tcl derives output paths from the DEF's
    # directory, and the copy gives the leg an identical DEF basename).
    if [ -f "${ROUTE_DIR}/picorv32.drt.p.def" ]; then
        cp "${ROUTE_DIR}/picorv32.drt.p.def" "${AN_P_DIR}/picorv32.routed.def"
        rm -f "${AN_P_DIR}/skipped.txt"
    else
        rm -f "${AN_P_DIR}/picorv32.routed.def"
        {
            echo "skipped: missing source ${ROUTE_DIR}/picorv32.drt.p.def — the route-p leg produced no routed DEF (see the route-p captures)"
        } > "${AN_P_DIR}/skipped.txt"
    fi

    if [ -f "${AN_P_DIR}/picorv32.routed.def" ]; then
        write_analysis_tcls "${AN_P_DIR}" "${AN_P_DIR}/picorv32.routed.def"
    fi

    # Sequential, independent processes; a surface-A crash does not
    # skip surface B (separate processes by design — see
    # write_analysis_tcls).
    if [ -f "${AN_P_DIR}/analyze_a.tcl" ]; then
        run_openroad "${AN_P_DIR}" "openroad_analysis_a" \
            "${AN_P_DIR}/analyze_a.tcl"
        run_openroad "${AN_P_DIR}" "openroad_analysis_b" \
            "${AN_P_DIR}/analyze_b.tcl"
    else
        echo "analyze p: no staged DEF — leg not run"
    fi
}

phase_compare() {
    echo "==> phase compare: parse all captures -> comparison.json"
    invalidate_compare
    mkdir -p "${CMP_DIR}"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit placement_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    place)              phase_place ;;
    cts-p)              phase_cts_p ;;
    route-p)            phase_route_p ;;
    quality)            phase_quality ;;
    analyze)            phase_analyze ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        invalidate_all_outputs
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        for p in place cts-p route-p quality analyze; do
            set +e
            bash "${SCRIPT_DIR}/placement_probe.sh" "${p}"
            p_rc=$?
            set -e
            if [ "${p_rc}" -ne 0 ]; then
                echo "${p} phase failed (exit ${p_rc}); continuing" >&2
            fi
        done
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|place|cts-p|route-p|quality|analyze|compare|comparison|census]" >&2; exit 2 ;;
esac
