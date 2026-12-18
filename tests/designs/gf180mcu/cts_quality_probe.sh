#!/usr/bin/env bash
# gf180mcuD post-CTS timing-quality probe for grus-eda — measurement only.
#
# Feeds BOTH post-CTS DEFs through one identical analysis-only OpenROAD
# surface inside the pinned LibreLane container:
#
#   artifacts  hash the six pinned inputs (3 PDK files, final SDC,
#              runs/placement-probe/ref/gcd.ref.def, and the CTS probe's
#              runs/cts-probe/ref/gcd.cts.def) against the committed
#              scoping + placement + cts censuses; on miss/mismatch
#              rerun the committed upstream phases once each
#              (placement_probe.sh artifacts+ref, cts_probe.sh ref —
#              never any census).
#   ours       release-build grus-eda, then exactly one
#              `grus-eda cts` invocation with the spec-fixed gf180 flag
#              surface (--root-buf/--buf-list/--wire-layer/--dummy-cells
#              with inv_4 substituting for sky130's inv_6). A failure is
#              evidence, recorded, not fixed.
#   analyze    (container) stage a byte-copy of each post-CTS DEF,
#              generate one Tcl template differing only in the DEF
#              path, and run one clean `openroad -no_init -no_splash`
#              process per leg (reference first): read_liberty /
#              read_lef x2 / read_def / read_sdc -> set_wire_rc -layer
#              Metal2 -> estimate_parasitics -placement ->
#              check_placement -verbose -> report_clock_skew
#              -setup/-hold + worst_clock_skew -> propagated-clock
#              latency sweep -> sta::worst_slack/total_negative_slack
#              -max/-min -> master-set buffer census + clock-net HPWL
#              -> scalars. Marker-bracketed per stage.
#   compare    parse both capture sets into compare/comparison.json
#              (degrade-not-fail; no fabricated agreement).
#   census     emit the committed cts_quality_probe_census.json.
#
# Everything large stays under gitignored runs/cts-quality-probe/;
# cts_quality_probe_census.json is the only committed result. No
# production Rust changes; no gf180mcu/multi-PDK support claim.
#
# Usage: tests/designs/gf180mcu/cts_quality_probe.sh [all|artifacts|ours|analyze|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_cts_quality_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/cts-quality-probe"
ART_DIR="${DP}/artifacts"
OURS_DIR="${DP}/ours"
AN_DIR="${DP}/analyze"
REF_A_DIR="${AN_DIR}/ref"
OURS_A_DIR="${AN_DIR}/ours"
CMP_DIR="${DP}/compare"
CTS_DP="${SCRIPT_DIR}/runs/cts-probe"
FINAL_SDC="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
REF_DEF="${SCRIPT_DIR}/runs/placement-probe/ref/gcd.ref.def"
CTS_REF_DEF="${CTS_DP}/ref/gcd.cts.def"
OURS_DEF_SRC="${OURS_DIR}/gcd.cts.ours.def"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded from the phase-body lists on purpose: the analyze body also
# runs inside the container, where deleting it would unlink the log
# the host docker run is writing through the bind mount (the host
# guard removes it separately). Rerunning ours invalidates
# analyze/ours (its staged copy derives from the ours DEF) but never
# analyze/ref; rerunning analyze re-stages both copies.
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

invalidate_ours() {
    rm -f "${OURS_DIR}/cargo-build.log" "${OURS_DIR}/cargo-build.exit" \
        "${OURS_DIR}/cts.stdout.log" "${OURS_DIR}/cts.stderr.log" \
        "${OURS_DIR}/cts.json" \
        "${OURS_DIR}/gcd.cts.ours.def" "${OURS_DIR}/cts.report.json" \
        "${OURS_A_DIR}/gcd.cts.def" "${OURS_A_DIR}/analyze.tcl" \
        "${OURS_A_DIR}/skipped.txt" \
        "${OURS_A_DIR}/openroad_analysis.command" \
        "${OURS_A_DIR}/openroad_analysis.exit" \
        "${OURS_A_DIR}/openroad_analysis.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis.log" \
        "${OURS_A_DIR}/analysis_scalars.tcl" \
        "${OURS_A_DIR}/analysis_census.txt" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_analyze() {
    rm -f "${AN_DIR}/openroad.version.txt" \
        "${REF_A_DIR}/gcd.cts.def" "${REF_A_DIR}/analyze.tcl" \
        "${REF_A_DIR}/skipped.txt" \
        "${REF_A_DIR}/openroad_analysis.command" \
        "${REF_A_DIR}/openroad_analysis.exit" \
        "${REF_A_DIR}/openroad_analysis.runtime_s" \
        "${REF_A_DIR}/openroad_analysis.log" \
        "${REF_A_DIR}/analysis_scalars.tcl" \
        "${REF_A_DIR}/analysis_census.txt" \
        "${OURS_A_DIR}/gcd.cts.def" "${OURS_A_DIR}/analyze.tcl" \
        "${OURS_A_DIR}/skipped.txt" \
        "${OURS_A_DIR}/openroad_analysis.command" \
        "${OURS_A_DIR}/openroad_analysis.exit" \
        "${OURS_A_DIR}/openroad_analysis.runtime_s" \
        "${OURS_A_DIR}/openroad_analysis.log" \
        "${OURS_A_DIR}/analysis_scalars.tcl" \
        "${OURS_A_DIR}/analysis_census.txt" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_all_outputs() {
    invalidate_artifacts_regen
    invalidate_ours
    invalidate_analyze
    # Host-side only (the artifacts regen path never runs inside the
    # container): also drop any stale container-handoff captures.
    rm -f "${AN_DIR}/container_reexec.exit" \
        "${AN_DIR}/container_reexec.runtime_s" \
        "${AN_DIR}/container_reexec.log"
}

# The analyze phase needs the pinned container (openroad). On the host,
# re-exec just that phase inside it — same docker/colima fallback
# pattern as cts_probe.sh. Inside the container the phase body runs
# directly.
if [ "${PHASE}" = "analyze" ]; then
    if [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
        echo "==> Running cts quality probe analyze inside container ${CONTAINER_IMAGE}..."
        if docker info >/dev/null 2>&1; then
            docker_cmd="docker"
            route="native"
        else
            docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
            route="colima/mise"
        fi

        machine="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"

        # Same fresh-host guard as probe.sh: create the PDK mount point
        # as the invoking user so the -u user can write the Ciel store.
        mkdir -p "${PDK_HOST_ROOT}"

        mkdir -p "${REF_A_DIR}" "${OURS_A_DIR}"

        # Invalidate this phase's captures plus the downstream
        # comparison before the container handoff so a failed re-exec
        # is classified on this attempt, never against stale outputs.
        # container_reexec.* is removed here only — the container body
        # re-runs invalidate_analyze, which must not unlink the log the
        # host docker run is writing through the bind mount.
        invalidate_analyze
        rm -f "${AN_DIR}/container_reexec.exit" \
            "${AN_DIR}/container_reexec.runtime_s" \
            "${AN_DIR}/container_reexec.log"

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
            bash /work/tests/designs/gf180mcu/cts_quality_probe.sh analyze \
            > "${AN_DIR}/container_reexec.log" 2>&1
        rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${rc}" > "${AN_DIR}/container_reexec.exit"
        echo "${rt_s}" > "${AN_DIR}/container_reexec.runtime_s"
        cat "${AN_DIR}/container_reexec.log" || true

        if [ "${rc}" -ne 0 ]; then
            # Failure-shaped captures for BOTH legs so the census
            # classifies this attempt rather than comparing stale or
            # absent outputs.
            for leg_dir in "${REF_A_DIR}" "${OURS_A_DIR}"; do
                {
                    echo "containerized analyze re-exec failed before openroad capture"
                    cat "${AN_DIR}/container_reexec.log" 2>/dev/null || true
                } > "${leg_dir}/openroad_analysis.log"
                echo "container re-exec: ${docker_cmd} run ... cts_quality_probe.sh analyze" \
                    > "${leg_dir}/openroad_analysis.command"
                echo "${rc}" > "${leg_dir}/openroad_analysis.exit"
                echo "${rt_s}" > "${leg_dir}/openroad_analysis.runtime_s"
            done
        fi
        exit "${rc}"
    fi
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

# The identical analysis-only Tcl for both legs — tokens LIB TLEF LEF
# DEF SDC; the ONLY substituted value that differs between the two
# generated files is DEF. Read order matches the cts probe's cts.tcl
# (nom TLEF before cell LEF — the swapped-order trap is documented in
# the cts probe census). Every Tcl command is one physical line; `== 0`
# not `![]` (AGENTS.md E0 lesson 3). check_placement is wrapped in
# catch: a legality failure is a measurement, not a reason to lose the
# timing metrics. Marker pairs bracket each stage so the compare
# parser can identify the failing stage from the last completed
# ANALYZE-TIME.
write_analysis_tcl() { # leg_dir def_path
    local leg_dir="$1" defp="$2"
    write_tcl "${leg_dir}/analyze.tcl" \
        LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
        DEF="${defp}" SDC="${FINAL_SDC}" <<'TCL_EOF'
set t0 [clock milliseconds]
puts "ANALYZE-BEFORE read_inputs"; flush stdout
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
read_sdc "@SDC@"
set t1 [clock milliseconds]
puts "ANALYZE-TIME read_inputs_ms [expr {$t1 - $t0}]"; flush stdout
set block [ord::get_db_block]
set out_dir [file dirname "@DEF@"]

set t2 [clock milliseconds]
puts "ANALYZE-BEFORE set_wire_rc"; flush stdout
set_wire_rc -layer Metal2
set t3 [clock milliseconds]
puts "ANALYZE-TIME set_wire_rc_ms [expr {$t3 - $t2}]"; flush stdout

set t4 [clock milliseconds]
puts "ANALYZE-BEFORE estimate_parasitics"; flush stdout
estimate_parasitics -placement
set t5 [clock milliseconds]
puts "ANALYZE-TIME estimate_parasitics_ms [expr {$t5 - $t4}]"; flush stdout

set t6 [clock milliseconds]
puts "ANALYZE-BEFORE check_placement"; flush stdout
puts "CHECK_BEGIN"
set chk_rc [catch {check_placement -verbose} chk_msg]
puts "CHECK_END"
puts "CHECK_TCL_RC $chk_rc"
if {$chk_rc != 0} { puts "CHECK_TCL_ERROR $chk_msg" }
set t7 [clock milliseconds]
puts "ANALYZE-TIME check_placement_ms [expr {$t7 - $t6}]"; flush stdout

set t8 [clock milliseconds]
puts "ANALYZE-BEFORE report_surface"; flush stdout
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]
set t9 [clock milliseconds]
puts "ANALYZE-TIME report_surface_ms [expr {$t9 - $t8}]"; flush stdout

set t10 [clock milliseconds]
puts "ANALYZE-BEFORE clock_metrics"; flush stdout
set_propagated_clock [get_clocks core_clk]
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
set t11 [clock milliseconds]
puts "ANALYZE-TIME clock_metrics_ms [expr {$t11 - $t10}]"; flush stdout

set t12 [clock milliseconds]
puts "ANALYZE-BEFORE timing_slack"; flush stdout
set wns_setup [format "%.6f" [sta::worst_slack -max]]
set tns_setup [format "%.6f" [sta::total_negative_slack -max]]
set wns_hold [format "%.6f" [sta::worst_slack -min]]
set tns_hold [format "%.6f" [sta::total_negative_slack -min]]
set t13 [clock milliseconds]
puts "ANALYZE-TIME timing_slack_ms [expr {$t13 - $t12}]"; flush stdout

set t14 [clock milliseconds]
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
set fp [open [file join $out_dir analysis_scalars.tcl] "w"]
puts $fp "set def_components [llength [$block getInsts]]"
puts $fp "set def_signal_nets $signal_nets"
puts $fp "set clock_cell_instances $clock_cell_instances"
puts $fp "set sink_pins $sink_pins"
puts $fp "set lat_min $lat_min"
puts $fp "set lat_max $lat_max"
puts $fp "set wcs_setup $wcs_setup"
puts $fp "set wcs_hold $wcs_hold"
puts $fp "set wns_setup_ns $wns_setup"
puts $fp "set tns_setup_ns $tns_setup"
puts $fp "set wns_hold_ns $wns_hold"
puts $fp "set tns_hold_ns $tns_hold"
puts $fp "set clock_net_count $clock_net_count"
puts $fp "set clock_net_hpwl_dbu $clk_hpwl_dbu"
close $fp
set t15 [clock milliseconds]
puts "ANALYZE-TIME instance_census_ms [expr {$t15 - $t14}]"; flush stdout
exit
TCL_EOF
}

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: hash 6 pinned inputs vs committed censuses"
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

phase_ours() {
    # Host phase: release-build grus-eda, then exactly one as-is
    # `grus-eda cts` invocation with the spec-fixed gf180 flag surface.
    echo "==> phase ours: build + run grus-eda cts"
    mkdir -p "${OURS_DIR}"
    invalidate_ours

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${OURS_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${OURS_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; ours records ran:false" >&2
    fi
    python3 "${EMIT}" ours
}

phase_analyze() {
    # Container body: stage DEF copies, generate the identical Tcl per
    # leg, run one clean openroad process per leg (reference first).
    echo "==> phase analyze: identical-Tcl OpenROAD analysis on both post-CTS DEFs"
    mkdir -p "${REF_A_DIR}" "${OURS_A_DIR}"
    invalidate_analyze

    resolve_pdk
    openroad -version > "${AN_DIR}/openroad.version.txt" 2>&1 || true

    # Stage byte-copies inside this probe's scratch — never the upstream
    # files in place (the Tcl derives output paths from the DEF's
    # directory, and copies give each leg an identical DEF basename).
    if [ -f "${CTS_REF_DEF}" ]; then
        cp "${CTS_REF_DEF}" "${REF_A_DIR}/gcd.cts.def"
        rm -f "${REF_A_DIR}/skipped.txt"
    else
        rm -f "${REF_A_DIR}/gcd.cts.def"
        {
            echo "skipped: missing source ${CTS_REF_DEF}"
        } > "${REF_A_DIR}/skipped.txt"
    fi
    if [ -f "${OURS_DEF_SRC}" ]; then
        cp "${OURS_DEF_SRC}" "${OURS_A_DIR}/gcd.cts.def"
        rm -f "${OURS_A_DIR}/skipped.txt"
    else
        rm -f "${OURS_A_DIR}/gcd.cts.def"
        {
            echo "skipped: missing source ${OURS_DEF_SRC} — the ours CTS leg produced no DEF (see ours/cts.json)"
        } > "${OURS_A_DIR}/skipped.txt"
    fi

    # One Tcl template per leg; only the DEF path differs.
    if [ -f "${REF_A_DIR}/gcd.cts.def" ]; then
        write_analysis_tcl "${REF_A_DIR}" "${REF_A_DIR}/gcd.cts.def"
    fi
    if [ -f "${OURS_A_DIR}/gcd.cts.def" ]; then
        write_analysis_tcl "${OURS_A_DIR}" "${OURS_A_DIR}/gcd.cts.def"
    fi

    # Sequential, independent processes; a ref-leg failure does not
    # skip the ours leg and vice versa.
    if [ -f "${REF_A_DIR}/analyze.tcl" ]; then
        run_openroad "${REF_A_DIR}" "openroad_analysis" \
            "${REF_A_DIR}/analyze.tcl"
    else
        echo "analyze ref: no staged DEF — leg not run"
    fi
    if [ -f "${OURS_A_DIR}/analyze.tcl" ]; then
        run_openroad "${OURS_A_DIR}" "openroad_analysis" \
            "${OURS_A_DIR}/analyze.tcl"
    else
        echo "analyze ours: no staged DEF — leg not run"
    fi
}

phase_compare() {
    echo "==> phase compare: parse leg captures -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit cts_quality_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    ours)               phase_ours ;;
    analyze)            phase_analyze ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        phase_ours || echo "ours phase failed; continuing" >&2
        set +e
        bash "${SCRIPT_DIR}/cts_quality_probe.sh" analyze
        a_rc=$?
        set -e
        if [ "${a_rc}" -ne 0 ]; then
            echo "analyze phase failed (exit ${a_rc}); continuing" >&2
        fi
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|ours|analyze|compare|comparison|census]" >&2; exit 2 ;;
esac
