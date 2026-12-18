#!/usr/bin/env bash
# gf180mcuD clock-tree-synthesis probe for grus-eda — measurement only.
#
# Runs two clean-state legs on the same five pinned inputs (tt Liberty,
# cell LEF, nom TLEF, final SDC, and the placement probe's reference
# placed DEF runs/placement-probe/ref/gcd.ref.def):
#
#   ref/     one OpenROAD process inside the pinned LibreLane container:
#            the sky130 generate_cts_ref.sh step-A Tcl ported with the
#            spec-fixed gf180mcuD invocation
#            (`clock_tree_synthesis -root_buf gf180mcu_fd_sc_mcu7t5v0__clkbuf_16
#            -buf_list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8
#            gf180mcu_fd_sc_mcu7t5v0__clkbuf_4
#            gf180mcu_fd_sc_mcu7t5v0__clkbuf_2" -wire_unit 20`
#            + repair_clock_nets + set_wire_rc -layer Metal2 +
#            estimate_parasitics -placement + the report surface +
#            census + write_def), marker-bracketed with
#            CTS-BEFORE/CTS-TIME per stage.
#   probe/   exactly one as-is `grus-eda cts --tlef --lef --lib --def
#            --sdc --def-out --report` invocation after a release cargo
#            build; CtsConfig::default() is not parameterized for this
#            probe, so any sky130-style buffer/layer mismatch is
#            recorded as evidence, not fixed.
#
# compare parses both capture sets into compare/comparison.json (the
# sky130 step-B metrics assembly ported with degrade-not-fail
# semantics) and census emits the committed cts_probe_census.json.
# No production Rust changes; everything large stays under
# gitignored runs/cts-probe/.
#
# Phases: artifacts (hash the 5 pinned inputs against the committed
# scoping + placement censuses; on miss/mismatch rerun
# placement_probe.sh artifacts+ref exactly once each — never any
# census) -> ref (container) -> probe (host) -> compare -> census.
#
# Usage: tests/designs/gf180mcu/cts_probe.sh [all|artifacts|ref|reference|probe|compare|comparison|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_cts_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
DP="${SCRIPT_DIR}/runs/cts-probe"
REF_DIR="${DP}/ref"
PROBE_DIR="${DP}/probe"
CMP_DIR="${DP}/compare"
ART_DIR="${DP}/artifacts"
PP="${SCRIPT_DIR}/runs/placement-probe"
FINAL_SDC="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
REF_DEF="${PP}/ref/gcd.ref.def"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded here on purpose: the phase body also runs inside the
# container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (the host guard removes it
# separately). Rerunning ref also invalidates the comparison: it
# depends on both legs.
invalidate_ref() {
    rm -f "${REF_DIR}/cts.tcl" "${REF_DIR}/skipped.txt" \
        "${REF_DIR}/openroad.version.txt" \
        "${REF_DIR}/openroad_cts.command" "${REF_DIR}/openroad_cts.exit" \
        "${REF_DIR}/openroad_cts.runtime_s" "${REF_DIR}/openroad_cts.log" \
        "${REF_DIR}/gcd.cts.def" \
        "${REF_DIR}/cts_census.txt" \
        "${REF_DIR}/cts_scalars.tcl" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_probe() {
    rm -f "${PROBE_DIR}/cargo-build.log" "${PROBE_DIR}/cargo-build.exit" \
        "${PROBE_DIR}/cts.stdout.log" "${PROBE_DIR}/cts.stderr.log" \
        "${PROBE_DIR}/cts.json" \
        "${PROBE_DIR}/gcd.cts.ours.def" "${PROBE_DIR}/cts.report.json" \
        "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
}

invalidate_all_outputs() {
    invalidate_ref
    invalidate_probe
    rm -f "${ART_DIR}/placement_artifacts.log" \
        "${ART_DIR}/placement_artifacts.exit" \
        "${ART_DIR}/placement_artifacts.runtime_s" \
        "${ART_DIR}/placement_ref.log" \
        "${ART_DIR}/placement_ref.exit" \
        "${ART_DIR}/placement_ref.runtime_s"
}

# The ref phase needs the pinned container (openroad). On the host,
# re-exec just that phase inside it — same docker/colima fallback
# pattern as drt_probe.sh. Inside the container the phase body runs
# directly.
if [ "${PHASE}" = "ref" ] || [ "${PHASE}" = "reference" ]; then
    if [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
        echo "==> Running cts probe ref inside container ${CONTAINER_IMAGE}..."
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

        phase_dir="${REF_DIR}"
        mkdir -p "${phase_dir}"

        # Invalidate this leg's captures plus the downstream comparison
        # before the container handoff so a failed re-exec is
        # classified on this attempt, never against stale outputs.
        invalidate_ref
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
            bash /work/tests/designs/gf180mcu/cts_probe.sh ref \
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
                echo "containerized ref re-exec failed before openroad capture"
                cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
            } > "${phase_dir}/openroad_cts.log"
            echo "container re-exec: ${docker_cmd} run ... cts_probe.sh ref" \
                > "${phase_dir}/openroad_cts.command"
            echo "${rc}" > "${phase_dir}/openroad_cts.exit"
            echo "${rt_s}" > "${phase_dir}/openroad_cts.runtime_s"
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

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: hash 5 pinned inputs vs scoping + placement censuses"
    local verdict pa_rc=0 pr_rc=0 final t0 rt_s
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        # Regenerated inputs must not be compared against stale CTS
        # outputs; clear this probe's captures (never runs/probe/ inputs,
        # never upstream probe outputs or the committed censuses).
        invalidate_all_outputs
        mkdir -p "${ART_DIR}"
        echo "==> inputs missing/mismatched; rerunning placement_probe.sh artifacts + ref once each"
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
        final="$(python3 "${EMIT}" artifacts --post-regen \
            --placement-artifacts-exit "${pa_rc}" \
            --placement-ref-exit "${pr_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_ref() {
    # Container body: OpenROAD clock_tree_synthesis reference.
    echo "==> phase ref: OpenROAD clock_tree_synthesis"
    mkdir -p "${REF_DIR}"
    invalidate_ref

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}" \
        "${FINAL_SDC}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${REF_DIR}/skipped.txt"
        echo "ref: skipped (missing inputs; see ${REF_DIR}/skipped.txt)"
        return 0
    fi

    openroad -version > "${REF_DIR}/openroad.version.txt" 2>&1 || true

    # The sky130 generate_cts_ref.sh step-A Tcl ported with the
    # spec-fixed gf180mcuD invocation and capitalized Metal2. Every
    # Tcl command is one physical line (`!` history expansion and `\`
    # continuation rules from AGENTS.md E0 lesson 3). Marker pairs
    # bracket each stage so the compare parser can identify the
    # failing command from the last completed CTS-TIME.
    write_tcl "${REF_DIR}/cts.tcl" \
        LIB="${pdk_lib}" LEF="${pdk_lef}" TLEF="${pdk_tlef}" \
        REF_DEF="${REF_DEF}" SDC="${FINAL_SDC}" \
        CENSUS="${REF_DIR}/cts_census.txt" \
        SCALARS="${REF_DIR}/cts_scalars.tcl" \
        CTS_DEF="${REF_DIR}/gcd.cts.def" <<'TCL_EOF'
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@REF_DEF@"
read_sdc "@SDC@"

set block [ord::get_db_block]
foreach inst [$block getInsts] { set pre([$inst getName]) 1 }

set t0 [clock milliseconds]
puts "CTS-BEFORE clock_tree_synthesis"; flush stdout
clock_tree_synthesis -root_buf gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 -buf_list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2" -wire_unit 20
set t1 [clock milliseconds]
puts "CTS-TIME clock_tree_synthesis_ms [expr {$t1 - $t0}]"; flush stdout
puts "CTS-BEFORE repair_clock_nets"; flush stdout
repair_clock_nets
set t2 [clock milliseconds]
puts "CTS-TIME repair_clock_nets_ms [expr {$t2 - $t1}]"; flush stdout
puts "CTS-BEFORE set_wire_rc"; flush stdout
set_wire_rc -layer Metal2
set t3 [clock milliseconds]
puts "CTS-TIME set_wire_rc_ms [expr {$t3 - $t2}]"; flush stdout
puts "CTS-BEFORE estimate_parasitics"; flush stdout
estimate_parasitics -placement
set t4 [clock milliseconds]
puts "CTS-TIME estimate_parasitics_ms [expr {$t4 - $t3}]"; flush stdout
puts "CTS-BEFORE report_surface"; flush stdout
report_cts_config
report_cts
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]
set t5 [clock milliseconds]
puts "CTS-TIME report_surface_ms [expr {$t5 - $t4}]"; flush stdout
puts "CTS-BEFORE cts_census"; flush stdout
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
set fp [open "@CENSUS@" "w"]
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
set fp [open "@SCALARS@" "w"]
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
set t6 [clock milliseconds]
puts "CTS-TIME cts_census_ms [expr {$t6 - $t5}]"; flush stdout
puts "CTS-BEFORE write_def"; flush stdout
write_def "@CTS_DEF@"
set t7 [clock milliseconds]
puts "CTS-TIME write_def_ms [expr {$t7 - $t6}]"; flush stdout
exit
TCL_EOF

    run_openroad "${REF_DIR}" "openroad_cts" "${REF_DIR}/cts.tcl"
}

phase_probe() {
    # Host phase: release-build grus-eda, then exactly one as-is
    # `grus-eda cts` invocation. CtsConfig is not parameterized for
    # this probe — a sky130-style buffer/layer mismatch is recorded as
    # evidence, not fixed.
    echo "==> phase probe: build + run grus-eda cts"
    mkdir -p "${PROBE_DIR}"
    invalidate_probe

    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${PROBE_DIR}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${PROBE_DIR}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; probe records ran:false" >&2
    fi
    python3 "${EMIT}" probe
}

phase_compare() {
    echo "==> phase compare: parse leg captures -> comparison.json"
    mkdir -p "${CMP_DIR}"
    rm -f "${CMP_DIR}/comparison.json" "${CMP_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit cts_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts)          phase_artifacts ;;
    ref|reference)      phase_ref ;;
    probe)              phase_probe ;;
    compare|comparison) phase_compare ;;
    census)             phase_census ;;
    all)
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        set +e
        bash "${SCRIPT_DIR}/cts_probe.sh" ref
        r_rc=$?
        set -e
        if [ "${r_rc}" -ne 0 ]; then
            echo "ref phase failed (exit ${r_rc}); continuing" >&2
        fi
        phase_probe || echo "probe phase failed; continuing" >&2
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|ref|reference|probe|compare|comparison|census]" >&2; exit 2 ;;
esac
