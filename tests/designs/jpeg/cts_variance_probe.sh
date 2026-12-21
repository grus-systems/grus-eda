#!/usr/bin/env bash
# jpeg-cts-variance-probe — WHERE does clock arrival-time variance enter
# the grus-eda tree vs the TritonCTS tree? Measurement only: both engines
# regenerate the per-design post-CTS DEFs on the IDENTICAL committed input
# placement (jpeg.placed.def + jpeg.sdc, picorv32.placed.def +
# picorv32.sdc), all four DEFs are scored on one identical OpenROAD STA
# surface (the jpeg-cts-probe template verbatim plus a degradable
# node_arrivals stage), then host-side stdlib geometry extraction +
# Q1-Q4 statistics decompose arrival variance into wire-geometry vs
# buffering mechanisms. No production changes, no CTS tuning, no detailed
# routing, no timeouts — runtime is measured.
#
#   artifacts (host)  hash-pin + content-check every input for BOTH
#                     designs against the committed sibling-census
#                     oracles (incl. cts_probe_census.json); verdict
#                     ok|missing|mismatch — NO regen, a bad input is a
#                     hard artifact_acquisition block.
#   ours       (host) cargo build --release -p grus-eda once, then one
#                     grus-eda cts per design on the pinned placed DEF +
#                     plain .sdc, zero flag overrides.
#   ref        (container) two independent openroad processes running
#                     the committed cts_variance_probe_ref{,_picorv32}.tcl
#                     verbatim — TritonCTS + repair_clock_nets +
#                     set_wire_rc met2 + estimate_parasitics -placement +
#                     report surface + census + write_def. A TritonCTS
#                     failure is a measured finding (first_blocking_class:
#                     tritoncts), not a probe failure.
#   analyze    (container) stage a hash-recorded byte-copy of each
#                     post-CTS DEF, generate ONE Tcl template per leg
#                     differing only in the input-path tokens, run one
#                     clean openroad process per leg (reference legs
#                     first within each design; all four independent).
#   geometry   (host) per-leg clock-net geometry extraction from the
#                     staged post-CTS DEF + committed LEF ->
#                     geometry/<d>.<e>.json (degrade-never-fail per leg).
#   compare/census (host) degrade-not-fail parsing + Q1-Q4 statistics
#                     into compare/comparison.json and the committed
#                     cts_variance_probe_census.json.
#
# All four legs' outputs live under gitignored
# tests/designs/jpeg/runs/cts-variance-probe/ — the probe is
# self-contained in tests/designs/jpeg/; picorv32 paths appear only as
# read-only inputs and as the runs/cts-variance-probe/picorv32/ output
# prefix.
#
# Usage: tests/designs/jpeg/cts_variance_probe.sh [all|artifacts|ours|ref|analyze|geometry|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_cts_variance_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PHASE="${1:-all}"
PICO_DIR="${REPO_ROOT}/tests/designs/picorv32"
DP="${SCRIPT_DIR}/runs/cts-variance-probe"
ART_DIR="${DP}/artifacts"
OURS_DIR="${DP}/ours"
REF_DIR="${DP}/ref"
AN_DIR="${DP}/analyze"
GEO_DIR="${DP}/geometry"
CMP_DIR="${DP}/compare"

JPEG_PLACED_DEF="${SCRIPT_DIR}/jpeg.placed.def"
JPEG_SDC="${SCRIPT_DIR}/jpeg.sdc"
PICO_PLACED_DEF="${PICO_DIR}/picorv32.placed.def"
PICO_SDC="${PICO_DIR}/picorv32.sdc"
REF_TCL_JPEG="${SCRIPT_DIR}/cts_variance_probe_ref.tcl"
REF_TCL_PICO="${SCRIPT_DIR}/cts_variance_probe_ref_picorv32.tcl"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from every list on purpose: the phase bodies also run inside
# the container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (the host guard removes it
# separately). Downstream discipline: artifacts gates everything; ours
# feeds analyze/*/ours; ref feeds analyze/*/ref; analyze re-stages all
# four legs; geometry consumes the staged DEFs + analysis TSVs; compare/
# census derive from everything.
invalidate_artifacts() {
    rm -rf "${OURS_DIR}" "${REF_DIR}" "${AN_DIR}" "${GEO_DIR}" "${CMP_DIR}" \
        "${DP}/jpeg" "${DP}/picorv32"
}

# Tool-written leg products live design-first at
# runs/cts-variance-probe/<d>/{ours,ref}/ (the grus-eda --def-out/--report
# argv and the committed Tcl's absolute write paths pin these);
# probe-side captures live phase-first at
# runs/cts-variance-probe/{ours,ref}/<d>/.
invalidate_ours() {
    rm -rf "${OURS_DIR}" \
        "${DP}/jpeg/ours" "${DP}/picorv32/ours" \
        "${AN_DIR}/jpeg/ours" "${AN_DIR}/picorv32/ours" \
        "${GEO_DIR}/jpeg.ours.json" "${GEO_DIR}/picorv32.ours.json" \
        "${CMP_DIR}"
}

invalidate_ref() {
    [ -d "${REF_DIR}" ] || true
    find "${REF_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} + 2>/dev/null || true
    rm -rf "${DP}/jpeg/ref" "${DP}/picorv32/ref" \
        "${AN_DIR}/jpeg/ref" "${AN_DIR}/picorv32/ref" \
        "${GEO_DIR}/jpeg.ref.json" "${GEO_DIR}/picorv32.ref.json" \
        "${CMP_DIR}"
}

invalidate_analyze() {
    [ -d "${AN_DIR}" ] || return 0
    find "${AN_DIR}" -mindepth 1 -maxdepth 1 \
        ! -name 'container_reexec.*' -exec rm -rf {} +
    rm -rf "${GEO_DIR}" "${CMP_DIR}"
}

invalidate_geometry() {
    rm -rf "${GEO_DIR}" "${CMP_DIR}"
}

invalidate_all_outputs() {
    rm -rf "${DP}"
}

# The two container phases need the pinned image (openroad). On the host,
# re-exec just that phase inside it — same docker/colima fallback pattern
# as the sibling probes. Inside the container the phase body runs
# directly.
if { [ "${PHASE}" = "ref" ] || [ "${PHASE}" = "analyze" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running cts variance probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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
        ref)     phase_dir="${REF_DIR}" ;;
        analyze) phase_dir="${AN_DIR}" ;;
    esac
    mkdir -p "${phase_dir}"

    # Invalidate this phase's captures plus the downstream comparison
    # before the container handoff so a failed re-exec is classified on
    # this attempt, never against stale outputs. container_reexec.* is
    # removed here only — the container body re-runs the same
    # invalidator, which must not unlink the log the host docker run is
    # writing through the bind mount.
    case "${PHASE}" in
        ref)     invalidate_ref ;;
        analyze) invalidate_analyze ;;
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
        bash /work/tests/designs/jpeg/cts_variance_probe.sh "${PHASE}" \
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
            for leg_dir in "${AN_DIR}/jpeg/ref" "${AN_DIR}/jpeg/ours" \
                "${AN_DIR}/picorv32/ref" "${AN_DIR}/picorv32/ours"; do
                mkdir -p "${leg_dir}"
                {
                    echo "containerized analyze re-exec failed before openroad capture"
                    cat "${AN_DIR}/container_reexec.log" 2>/dev/null || true
                } > "${leg_dir}/openroad_analysis.log"
                echo "container re-exec: ${docker_cmd} run ... cts_variance_probe.sh analyze" \
                    > "${leg_dir}/openroad_analysis.command"
                echo "${rc}" > "${leg_dir}/openroad_analysis.exit"
                echo "${rt_s}" > "${leg_dir}/openroad_analysis.runtime_s"
            done
        else
            for d in jpeg picorv32; do
                leg_dir="${REF_DIR}/${d}"
                mkdir -p "${leg_dir}"
                {
                    echo "containerized ref re-exec failed before openroad capture"
                    cat "${REF_DIR}/container_reexec.log" 2>/dev/null || true
                } > "${leg_dir}/openroad_cts_ref.log"
                echo "container re-exec: ${docker_cmd} run ... cts_variance_probe.sh ref" \
                    > "${leg_dir}/openroad_cts_ref.command"
                echo "${rc}" > "${leg_dir}/openroad_cts_ref.exit"
                echo "${rt_s}" > "${leg_dir}/openroad_cts_ref.runtime_s"
            done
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

# Per-design path helper: echoes "<placed_def> <sdc> <ref_tcl>" for $1.
design_paths() { # design
    case "$1" in
        jpeg)
            echo "${JPEG_PLACED_DEF} ${JPEG_SDC} ${REF_TCL_JPEG}" ;;
        picorv32)
            echo "${PICO_PLACED_DEF} ${PICO_SDC} ${REF_TCL_PICO}" ;;
        *) return 1 ;;
    esac
}

# ---------------------------------------------------------------------------
# Tcl writer — the ONE analysis template for all four legs. Tokens LIB
# TLEF LEF DEF SDC; the only substituted values that differ between legs
# are the per-design input paths (LIB/TLEF/LEF are identical everywhere).
# Stages: read_inputs -> parasitics_placement -> metrics -> node_arrivals
# -> instance_census -> check_placement, each bracketed ANALYZE-BEFORE /
# ANALYZE-TIME. The template is the jpeg-cts-probe template verbatim
# through check_placement plus the degradable node_arrivals stage.
# Every Tcl command is one physical line; `== 0` not `![]`
# (AGENTS.md E0 lesson 3).
# ---------------------------------------------------------------------------
write_analysis_tcl() { # leg_dir def_path sdc_path
    local leg_dir="$1" defp="$2" sdcp="$3"
    write_tcl "${leg_dir}/analyze.tcl" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${defp}" SDC="${sdcp}" <<'TCL_EOF'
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
# Plain .sdc leaves the clock unpropagated at read_sdc. Propagate BEFORE
# estimate_parasitics, not merely before the skew queries: measured on
# this image, estimate_parasitics -placement under an unpropagated clock
# under-annotates the clock-tree nets (jpeg ref leg: lat 0.934-0.975 ns
# vs the in-CTS 1.214-1.270 ns on byte-identical DEF; propagating first
# reproduces the in-CTS scalars exactly). TritonCTS leaves the clock
# propagated in its own process, so this ordering is what makes the
# analysis surface match the in-CTS surface.
set_propagated_clock [get_clocks core_clk]
set t1 [clock milliseconds]
puts "ANALYZE-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout

set t2 [clock milliseconds]
puts "ANALYZE-BEFORE parasitics_placement"; flush stdout
set_wire_rc -layer met2
estimate_parasitics -placement
set t3 [clock milliseconds]
puts "ANALYZE-TIME parasitics_placement_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "ANALYZE-BEFORE metrics"; flush stdout
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]
set fp [open [file join $out_dir sink_arrivals.tsv] "w"]
set lat_max -1.0
set lat_min 1.0e9
set sink_pins 0
set pin_db_hit 0
set pin_db_miss 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins
            set a [get_property $p arrival_max_rise]
            # Pin->net name resolved in the DEF namespace: the sweep's
            # pin objects are STA pins (no getNet), and get_nets
            # -of_objects returns STA-namespace nets whose names never
            # join to the DEF-canonical clk_cells.tsv names (verified
            # on the pinned image). findInst + MTerm-name match +
            # ITerm getNet yields the DEF net name (clknet_*_clk).
            set nname "-"
            set parts [split [get_full_name $p] "/"]
            set iname [join [lrange $parts 0 end-1] "/"]
            set pname [$p port_name]
            if {![catch {set dbinst [$block findInst $iname]}] && $dbinst ne "NULL" && $dbinst ne ""} {
                foreach it [$dbinst getITerms] {
                    if {[[ $it getMTerm] getName] eq $pname} {
                        set dn [$it getNet]
                        if {$dn ne "NULL"} {
                            if {[catch {set nname [$dn getName]}]} { set nname "$dn" }
                        }
                        break
                    }
                }
            }
            if {$nname eq "-"} { incr pin_db_miss } else { incr pin_db_hit }
            puts $fp "[get_full_name $p]\t$a\t$nname"
            if {$a > $lat_max} { set lat_max $a }
            if {$a < $lat_min} { set lat_min $a }
        }
    }
}
close $fp
puts "PIN_DB_HIT $pin_db_hit"
puts "PIN_DB_MISS $pin_db_miss"
set wns_setup [format "%.6f" [sta::worst_slack -max]]
set tns_setup [format "%.6f" [sta::total_negative_slack -max]]
set wns_hold [format "%.6f" [sta::worst_slack -min]]
set tns_hold [format "%.6f" [sta::total_negative_slack -min]]
set fp [open [file join $out_dir analysis_scalars.tcl] "w"]
puts $fp "set wcs_setup $wcs_setup"
puts $fp "set wcs_hold $wcs_hold"
puts $fp "set lat_min $lat_min"
puts $fp "set lat_max $lat_max"
puts $fp "set sink_pins $sink_pins"
puts $fp "set wns_setup_ns $wns_setup"
puts $fp "set tns_setup_ns $tns_setup"
puts $fp "set wns_hold_ns $wns_hold"
puts $fp "set tns_hold_ns $tns_hold"
close $fp
set t5 [clock milliseconds]
puts "ANALYZE-TIME metrics_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "ANALYZE-BEFORE node_arrivals"; flush stdout
# node_pins.tsv — one row per signal (non-special-net) pin of every clk*
# instance: inst, port, iotype, DEF net name, and the STA-side
# arrival_max_rise resolved through sta::find_instance + get_pins -of +
# port_name match (verified on the pinned image: all_instances does not
# exist in this OpenSTA; per-instance find_instance resolves every clk*
# db name). Degradable by construction: any resolution failure lands as
# "-" in the arrival column and is counted, never a stage failure.
set fp [open [file join $out_dir node_pins.tsv] "w"]
set node_pins_rows 0
set node_pins_resolved 0
set node_pins_missing 0
set node_pins_matched 0
set node_pins_missed 0
foreach inst [$block getInsts] {
    set iname [$inst getName]
    if {![string match "clk*" $iname]} { continue }
    set dbpins {}
    foreach it [$inst getITerms] {
        set n [$it getNet]
        if {$n eq "NULL"} { continue }
        if {[$n isSpecial] == 1} { continue }
        lappend dbpins [list [[$it getMTerm] getName] [[$it getMTerm] getIoType] [$n getName]]
    }
    array set arr_map {}
    set sta_ok 0
    if {![catch {set si [sta::find_instance $iname]}] && $si ne ""} {
        set sta_ok 1
        incr node_pins_matched
        if {![catch {
            foreach p [get_pins -of $si] {
                set av "-"
                if {![catch {set av [get_property $p arrival_max_rise]}]} {}
                set arr_map([$p port_name]) $av
            }
        }]} {}
    }
    if {!$sta_ok} { incr node_pins_missed }
    foreach dp $dbpins {
        set port [lindex $dp 0]
        set iotype [lindex $dp 1]
        set nname [lindex $dp 2]
        set av "-"
        if {[info exists arr_map($port)]} { set av $arr_map($port) }
        puts $fp "$iname\t$port\t$iotype\t$nname\t$av"
        incr node_pins_rows
        if {$av eq "-"} { incr node_pins_missing } else { incr node_pins_resolved }
    }
}
close $fp
puts "NODE_PINS_ROWS $node_pins_rows"
puts "NODE_PINS_RESOLVED $node_pins_resolved"
puts "NODE_PINS_MISSING $node_pins_missing"
puts "NODE_PINS_STA_MATCHED $node_pins_matched"
puts "NODE_PINS_STA_MISSED $node_pins_missed"
puts "NODE_PINS_ACCESSOR sta_find_instance_get_pins_port_name_arrival_max_rise"
set fp [open [file join $out_dir analysis_scalars.tcl] "a"]
puts $fp "set node_pins_rows $node_pins_rows"
puts $fp "set node_pins_resolved $node_pins_resolved"
puts $fp "set node_pins_missing $node_pins_missing"
puts $fp "set node_pins_sta_matched $node_pins_matched"
puts $fp "set node_pins_sta_missed $node_pins_missed"
close $fp
set t7 [clock milliseconds]
puts "ANALYZE-TIME node_arrivals_ms [expr {$t7 - $t6}]"; flush stdout

set t8 [clock milliseconds]
puts "ANALYZE-BEFORE instance_census"; flush stdout
# Clock-cell census by instance-name prefix: both placed DEFs contain zero
# clk* instances in COMPONENTS, and both engines prefix every inserted
# cell (ours clkbuf_*/clkdmy_*, TritonCTS clkbuf_*/clkload*). Stronger
# than the committed master-pattern census — plain inverters used as
# dummy loads are captured here.
set fp [open [file join $out_dir clk_cells.tsv] "w"]
set clock_cell_instances 0
array set is_clk_net {}
foreach inst [$block getInsts] {
    set iname [$inst getName]
    if {![string match "clk*" $iname]} { continue }
    incr clock_cell_instances
    set in_nets {}
    set out_nets {}
    set out_fanouts {}
    set cell_nets {}
    foreach it [$inst getITerms] {
        set n [$it getNet]
        if {$n eq "NULL"} { continue }
        if {[$n isSpecial] == 1} { continue }
        set iotype [[$it getMTerm] getIoType]
        set nn [$n getName]
        lappend cell_nets $nn
        if {$iotype eq "INPUT"} {
            lappend in_nets $nn
        } elseif {$iotype eq "OUTPUT"} {
            lappend out_nets $nn
            lappend out_fanouts [llength [$n getITerms]]
        }
    }
    set in_str "-"
    if {[llength $in_nets] > 0} { set in_str [join $in_nets "|"] }
    set out_str "-"
    if {[llength $out_nets] > 0} { set out_str [join $out_nets "|"] }
    set fan_str "-"
    if {[llength $out_fanouts] > 0} { set fan_str [join $out_fanouts "|"] }
    puts $fp "$iname\t[[$inst getMaster] getName]\t$in_str\t$out_str\t$fan_str"
    foreach nn $cell_nets { set is_clk_net($nn) 1 }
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
set t9 [clock milliseconds]
puts "ANALYZE-TIME instance_census_ms [expr {$t9 - $t8}]"; flush stdout

set t10 [clock milliseconds]
puts "ANALYZE-BEFORE check_placement"; flush stdout
puts "CHECK_BEGIN"
set chk_rc [catch {check_placement -verbose} chk_msg]
puts "CHECK_END"
puts "CHECK_TCL_RC $chk_rc"
if {$chk_rc != 0} { puts "CHECK_TCL_ERROR $chk_msg" }
set t11 [clock milliseconds]
puts "ANALYZE-TIME check_placement_ms [expr {$t11 - $t10}]"; flush stdout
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

phase_ours() {
    # Host phase: release-build grus-eda once, then one `grus-eda cts`
    # per design on the pinned placed DEF + plain .sdc, zero flag
    # overrides. jpeg and picorv32 run independently.
    echo "==> phase ours: cargo build + grus-eda cts (jpeg, picorv32)"
    invalidate_ours
    mkdir -p "${OURS_DIR}"

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${OURS_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${OURS_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; ours stages record ran:false" >&2
    fi
    python3 "${EMIT}" ours
}

phase_ref() {
    # Container body: one openroad process per design running the
    # committed cts_variance_probe_ref{,_picorv32}.tcl verbatim —
    # TritonCTS on the pinned placed DEF -> ref/<d>/<d>.cts.def +
    # cts_census.txt + cts_scalars.tcl. The two designs are independent:
    # one design's guard failure or TritonCTS crash never blocks the
    # other.
    echo "==> phase ref: in-probe TritonCTS per design (jpeg, picorv32)"
    mkdir -p "${REF_DIR}/jpeg" "${REF_DIR}/picorv32"
    invalidate_ref

    resolve_pdk
    openroad -version > "${REF_DIR}/openroad.version.txt" 2>&1 || true

    local d dir placed sdc tcl f
    local -a missing
    for d in jpeg picorv32; do
        dir="${REF_DIR}/${d}"
        mkdir -p "${dir}" "${DP}/${d}/ref"
        read -r placed sdc tcl <<<"$(design_paths "${d}")"
        if ! skip_unless_artifacts_ok "${dir}" "ref-${d}"; then
            continue
        fi
        missing=()
        for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" \
            "${placed}" "${sdc}" "${tcl}"; do
            [ -f "${f}" ] || missing+=("${f}")
        done
        if [ "${#missing[@]}" -gt 0 ]; then
            {
                echo "skipped: missing inputs"
                printf '  %s\n' "${missing[@]}"
            } > "${dir}/skipped.txt"
            echo "ref-${d}: skipped (missing inputs; see ${dir}/skipped.txt)"
            continue
        fi

        rm -f "${dir}/skipped.txt"
        # The committed Tcl writes its DEF/census/scalars to absolute
        # /work paths inside this probe's ref/<d>/ tree directly.
        run_openroad "${dir}" "openroad_cts_ref" "${tcl}"
    done
}

phase_analyze() {
    # Container body: stage a byte-copy of each post-CTS DEF under
    # analyze/<d>/<e>/<d>.cts.def, generate the one analyze.tcl template
    # per leg, run one clean openroad process per leg — reference legs
    # first within each design, all four independent.
    echo "==> phase analyze: identical-Tcl OpenROAD analysis on all four post-CTS DEFs"
    invalidate_analyze
    mkdir -p "${AN_DIR}/jpeg/ours" "${AN_DIR}/jpeg/ref" \
        "${AN_DIR}/picorv32/ours" "${AN_DIR}/picorv32/ref"

    resolve_pdk
    if ! skip_unless_artifacts_ok "${AN_DIR}" "analyze"; then
        for d in jpeg picorv32; do
            for e in ours ref; do
                cp "${AN_DIR}/skipped.txt" "${AN_DIR}/${d}/${e}/skipped.txt" 2>/dev/null || true
            done
        done
        return 0
    fi
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    local d e leg_dir src sdc staged_def
    for d in jpeg picorv32; do
        for e in ref ours; do
            leg_dir="${AN_DIR}/${d}/${e}"
            mkdir -p "${leg_dir}"
            if [ "${e}" = "ours" ]; then
                src="${DP}/${d}/ours/${d}.cts.ours.def"
            else
                src="${DP}/${d}/ref/${d}.cts.def"
            fi
            if [ "${d}" = "jpeg" ]; then
                sdc="${JPEG_SDC}"
            else
                sdc="${PICO_SDC}"
            fi
            staged_def="${leg_dir}/${d}.cts.def"
            if [ -f "${src}" ]; then
                cp "${src}" "${staged_def}"
                rm -f "${leg_dir}/skipped.txt"
            else
                rm -f "${staged_def}"
                {
                    echo "skipped: missing source ${src} — the ${e} CTS leg produced no DEF (see ${e} stage captures)"
                } > "${leg_dir}/skipped.txt"
                continue
            fi
            write_analysis_tcl "${leg_dir}" "${staged_def}" "${sdc}"
            run_openroad "${leg_dir}" "openroad_analysis" \
                "${leg_dir}/analyze.tcl"
        done
    done
}

phase_geometry() {
    # Host phase: per-leg clock-net geometry extraction from the staged
    # post-CTS DEF + the analysis TSVs + the committed LEF. Degrade-
    # never-fail per leg inside the emitter.
    echo "==> phase geometry: per-leg DEF/LEF clock-net geometry"
    invalidate_geometry
    mkdir -p "${GEO_DIR}"
    python3 "${EMIT}" geometry
}

phase_compare() {
    echo "==> phase compare: parse all captures + Q1-Q4 -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit cts_variance_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    ours)               phase_ours ;;
    ref)                phase_ref ;;
    analyze)            phase_analyze ;;
    geometry)           phase_geometry ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        invalidate_all_outputs
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        phase_ours || echo "ours phase failed; continuing" >&2
        for p in ref analyze; do
            set +e
            bash "${SCRIPT_DIR}/cts_variance_probe.sh" "${p}"
            p_rc=$?
            set -e
            if [ "${p_rc}" -ne 0 ]; then
                echo "${p} phase failed (exit ${p_rc}); continuing" >&2
            fi
        done
        phase_geometry || echo "geometry phase failed; continuing" >&2
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|ours|ref|analyze|geometry|compare|comparison|census]" >&2; exit 2 ;;
esac
