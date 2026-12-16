#!/usr/bin/env bash
# gf180mcuD reader + zero-wire STA probe for grus-eda — measurement only.
#
# Measures how far the current grus-eda readers (Liberty, tech+cell LEF,
# Yosys JSON, gate-level Verilog, placed DEF) and the zero-wire `sta`
# path get on the public gf180mcuD artifacts whose generation was
# measured in pdk-gf180-scoping. No production Rust changes; no
# gf180mcu/multi-PDK support claim.
#
# Phases: artifacts (hash the 7 pinned inputs against the committed
# scoping census; on miss/mismatch rerun the committed probe.sh env+flow
# — never probe.sh census, which would rewrite census.json) -> probes
# (host grus-eda reader + zero-wire STA probes, one process per input;
# includes the transformed-SDC min-period enumeration probe) -> ref
# (OpenSTA/OpenROAD zero-wire reference plus the min-period
# -violators capture on the 1 ns SDC, inside the pinned LibreLane
# container) -> census (emit reader_probe_census.json).
# Large outputs stay under runs/reader-probe/ (gitignored);
# reader_probe_census.json is the only committed result.
#
# Usage: tests/designs/gf180mcu/reader_probe.sh [all|artifacts|probes|ref|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_reader_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"

# The ref phase needs the pinned container (openroad/OpenSTA). On the
# host, re-exec just this phase inside it — same docker/colima fallback
# pattern as probe.sh. Inside the container the phase runs directly.
if [ "${PHASE}" = "ref" ] && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running reader probe ref inside container ${CONTAINER_IMAGE}..."
    if docker info >/dev/null 2>&1; then
        docker_cmd="docker"
        route="native"
    else
        docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
        route="colima/mise"
    fi

    machine="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"

    # Same fresh-host guard as probe.sh: create the PDK mount point as the
    # invoking user so the -u user can write the Ciel store.
    mkdir -p "${PDK_HOST_ROOT}"

    # Invalidate the reference outputs before the container handoff. If the
    # handoff itself fails, the census must classify this attempt rather than
    # compare against a stale sta_reference.json from an earlier run.
    ref_dir="${SCRIPT_DIR}/runs/reader-probe/ref"
    mkdir -p "${ref_dir}"
    rm -f "${ref_dir}/skipped.txt" "${ref_dir}/dump_sta_ref.tcl" \
        "${ref_dir}/sta_reference.json" "${ref_dir}/openroad.exit" \
        "${ref_dir}/openroad.runtime_s" "${ref_dir}/openroad.log" \
        "${ref_dir}/openroad.command" "${ref_dir}/openroad.version.txt" \
        "${ref_dir}/min_period_violators.txt" \
        "${ref_dir}/min_period_reference.json" \
        "${ref_dir}/dump_min_period_ref.tcl" \
        "${ref_dir}/openroad_minperiod.exit" \
        "${ref_dir}/openroad_minperiod.runtime_s" \
        "${ref_dir}/openroad_minperiod.log" \
        "${ref_dir}/openroad_minperiod.command" \
        "${ref_dir}/min_period_skipped.txt" \
        "${ref_dir}/container_reexec.exit" "${ref_dir}/container_reexec.runtime_s" \
        "${ref_dir}/container_reexec.log"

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
        bash /work/tests/designs/gf180mcu/reader_probe.sh ref \
        > "${ref_dir}/container_reexec.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${ref_dir}/container_reexec.exit"
    echo "${rt_s}" > "${ref_dir}/container_reexec.runtime_s"
    cat "${ref_dir}/container_reexec.log" || true

    if [ "${rc}" -ne 0 ]; then
        {
            echo "containerized ref re-exec failed before openroad capture"
            cat "${ref_dir}/container_reexec.log" 2>/dev/null || true
        } > "${ref_dir}/openroad.log"
        echo "container re-exec: ${docker_cmd} run ... reader_probe.sh ref" > "${ref_dir}/openroad.command"
        echo "${rc}" > "${ref_dir}/openroad.exit"
        echo "${rt_s}" > "${ref_dir}/openroad.runtime_s"
    fi
    exit "${rc}"
fi

phase_artifacts() {
    echo "==> phase artifacts: hash pinned inputs vs scoping census"
    local verdict env_rc=0 flow_rc=0 final
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        echo "==> inputs missing/mismatched; rerunning committed probe.sh env + flow"
        bash "${SCRIPT_DIR}/probe.sh" env || env_rc=$?
        bash "${SCRIPT_DIR}/probe.sh" flow || flow_rc=$?
        final="$(python3 "${EMIT}" artifacts --post-regen --env-exit "${env_rc}" --flow-exit "${flow_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_probes() {
    echo "==> phase probes: build + run grus-eda reader/STA probes"
    local probes_dir="${SCRIPT_DIR}/runs/reader-probe/probes"
    mkdir -p "${probes_dir}"
    set +e
    (cd "${REPO_ROOT}" && cargo build --release -p grus-eda) \
        > "${probes_dir}/cargo-build.log" 2>&1
    local build_rc=$?
    set -e
    echo "${build_rc}" > "${probes_dir}/cargo-build.exit"
    if [ "${build_rc}" -ne 0 ]; then
        echo "cargo build --release failed; probes record ran:false" >&2
    fi
    python3 "${EMIT}" probes
}

phase_ref() {
    echo "==> phase ref: OpenSTA/OpenROAD zero-wire reference"
    local ref_dir="${SCRIPT_DIR}/runs/reader-probe/ref"
    mkdir -p "${ref_dir}"
    # Stale captures from an earlier run must not masquerade as this
    # run's outcome — neither a skip marker nor a successful JSON.
    rm -f "${ref_dir}/skipped.txt" "${ref_dir}/dump_sta_ref.tcl" \
        "${ref_dir}/sta_reference.json" "${ref_dir}/openroad.exit" \
        "${ref_dir}/openroad.runtime_s" "${ref_dir}/openroad.log" \
        "${ref_dir}/openroad.command" "${ref_dir}/openroad.version.txt" \
        "${ref_dir}/min_period_violators.txt" \
        "${ref_dir}/min_period_reference.json" \
        "${ref_dir}/dump_min_period_ref.tcl" \
        "${ref_dir}/openroad_minperiod.exit" \
        "${ref_dir}/openroad_minperiod.runtime_s" \
        "${ref_dir}/openroad_minperiod.log" \
        "${ref_dir}/openroad_minperiod.command" \
        "${ref_dir}/min_period_skipped.txt"

    local pdk_root="${PDK_ROOT:-${PDK_HOST_ROOT}}"
    local pdk="${pdk_root}/ciel/gf180mcu/versions/${PIN}/${VARIANT}"
    local lib="${pdk}/libs.ref/${SCL}/lib/${SCL}__tt_025C_5v00.lib"
    local tlef="${pdk}/libs.ref/${SCL}/techlef/${SCL}__nom.tlef"
    local lef="${pdk}/libs.ref/${SCL}/lef/${SCL}.lef"
    local def="${SCRIPT_DIR}/runs/probe/final/def/gcd.def"
    local sdc="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
    local out_json="${ref_dir}/sta_reference.json"

    local missing=()
    local f
    for f in "${lib}" "${tlef}" "${lef}" "${def}" "${sdc}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${ref_dir}/skipped.txt"
        echo "ref: skipped (missing inputs; see skipped.txt)"
        return 0
    fi

    openroad -version > "${ref_dir}/openroad.version.txt" 2>&1 || true

    # Tcl is the committed generate_ref.sh step-9 method adapted for
    # gf180mcu paths: max-first endpoint collection, sta::time_sta_ui for
    # path values, null for absent/non-finite fields.
    {
        cat <<'TCL_EOF'
# Zero-wire STA reference for the gf180mcuD gcd reader probe.
# Adapted from tests/designs/gcd/generate_ref.sh step 9
# (collect_endpoints_json). PathEnd/Vertex methods return SI seconds and go
# through sta::time_sta_ui (-> ns); sta::worst_slack and
# sta::total_negative_slack already return user units (ns).
# Endpoints are collected max-first: calling find_timing_paths -min before
# iterating the -max PathEnds invalidates them and segfaults OpenROAD.

proc jnum {v} {
    # JSON number or null: a non-finite slack (no timed paths) becomes null.
    if {[catch {expr {double($v)}} r] || $r > 1e30 || $r < -1e30} {
        return "null"
    }
    return [format "%.6f" $r]
}

proc jstr {s} {
    return [string map [list "\\" "\\\\" "\"" "\\\"" "\n" "\\n" "\t" "\\t"] $s]
}

proc ep {arrName name} {
    upvar $arrName arr
    if {[info exists arr($name)]} {
        return $arr($name)
    }
    return "null"
}

proc collect_endpoints_json {} {
    array set max_arr {}
    array set max_req {}
    array set max_slack {}
    array set max_slew {}
    array set min_arr {}
    array set min_req {}
    array set min_slack {}
    array set min_slew {}
    array set seen {}
    set pins {}

    set paths_max [find_timing_paths -path_delay max -endpoint_path_count 1 -group_path_count 1000]
    foreach pe $paths_max {
        set name [get_full_name [$pe pin]]
        set v [$pe vertex]
        set seen($name) 1
        lappend pins $name
        set max_arr($name) [jnum [sta::time_sta_ui [$pe data_arrival_time]]]
        set max_req($name) [jnum [sta::time_sta_ui [$pe data_required_time]]]
        set max_slack($name) [jnum [sta::time_sta_ui [$pe slack]]]
        set max_slew($name) [jnum [sta::time_sta_ui [$v slew [$pe end_transition] max]]]
    }

    set paths_min [find_timing_paths -path_delay min -endpoint_path_count 1 -group_path_count 1000]
    foreach pe $paths_min {
        set name [get_full_name [$pe pin]]
        set v [$pe vertex]
        if {![info exists seen($name)]} {
            set seen($name) 1
            lappend pins $name
        }
        set min_arr($name) [jnum [sta::time_sta_ui [$pe data_arrival_time]]]
        set min_req($name) [jnum [sta::time_sta_ui [$pe data_required_time]]]
        set min_slack($name) [jnum [sta::time_sta_ui [$pe slack]]]
        set min_slew($name) [jnum [sta::time_sta_ui [$v slew [$pe end_transition] min]]]
    }

    set sorted_pins [lsort -dictionary $pins]
    set entries {}
    foreach name $sorted_pins {
        lappend entries "      {\"pin\": \"[jstr $name]\", \"max_arr_ns\": [ep max_arr $name], \"max_req_ns\": [ep max_req $name], \"max_slack_ns\": [ep max_slack $name], \"max_slew_ns\": [ep max_slew $name], \"min_arr_ns\": [ep min_arr $name], \"min_req_ns\": [ep min_req $name], \"min_slack_ns\": [ep min_slack $name], \"min_slew_ns\": [ep min_slew $name]}"
    }
    return [join $entries ",\n"]
}
TCL_EOF
        cat <<TCL_PATHS
read_liberty "${lib}"
read_lef "${tlef}"
read_lef "${lef}"
read_def "${def}"
read_sdc "${sdc}"

set fp [open "${out_json}" "w"]
TCL_PATHS
        cat <<'TCL_EOF'
set zw_wns_max [jnum [sta::worst_slack -max]]
set zw_tns_max [jnum [sta::total_negative_slack -max]]
set zw_wns_min [jnum [sta::worst_slack -min]]
set zw_tns_min [jnum [sta::total_negative_slack -min]]
set zw_endpoints [collect_endpoints_json]

puts $fp "{"
puts $fp "  \"design\": \"gcd\","
puts $fp "  \"pdk\": \"gf180mcu_fd_sc_mcu7t5v0\","
puts $fp "  \"corner\": \"nom_tt_025C_5v00\","
puts $fp "  \"zero_wire\": {"
puts $fp "    \"wns_max_ns\": $zw_wns_max,"
puts $fp "    \"tns_max_ns\": $zw_tns_max,"
puts $fp "    \"wns_min_ns\": $zw_wns_min,"
puts $fp "    \"tns_min_ns\": $zw_tns_min,"
puts $fp "    \"endpoints\": \["
puts $fp $zw_endpoints
puts $fp "    ]"
puts $fp "  }"
puts $fp "}"
close $fp
puts "Wrote sta_reference.json"
exit
TCL_EOF
    } > "${ref_dir}/dump_sta_ref.tcl"

    local t0 rc rt_s
    t0="$(python3 -c 'import time; print(time.time())')"
    echo "openroad -no_init -no_splash ${ref_dir}/dump_sta_ref.tcl" > "${ref_dir}/openroad.command"
    set +e
    openroad -no_init -no_splash "${ref_dir}/dump_sta_ref.tcl" > "${ref_dir}/openroad.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${ref_dir}/openroad.exit"
    echo "${rt_s}" > "${ref_dir}/openroad.runtime_s"
    echo "ref: openroad exit=${rc} runtime=${rt_s}s log=${ref_dir}/openroad.log"

    # Min-period leg: independent OpenROAD process on the same inputs
    # plus the 1 ns transformed SDC (read_sdc accumulates, so it cannot
    # share the endpoint run's session). A failure here must not erase
    # the endpoint reference above.
    local sdc_1ns="${SCRIPT_DIR}/runs/reader-probe/sdc/gcd.1ns.sdc"
    python3 "${EMIT}" transform-sdc || true
    if [ ! -f "${sdc_1ns}" ]; then
        echo "skipped: transformed SDC unavailable — see runs/reader-probe/sdc-transform.json" \
            > "${ref_dir}/min_period_skipped.txt"
        echo "ref(min-period): skipped (transformed SDC unavailable)"
        return 0
    fi

    local mp_tcl="${ref_dir}/dump_min_period_ref.tcl"
    local mp_txt="${ref_dir}/min_period_violators.txt"
    cat > "${mp_tcl}" <<TCL_EOF
# Min-period reference for the gf180mcuD gcd reader probe: OpenSTA
# report_check_types -min_period -violators on the 1 ns transformed
# SDC (every expected row violates there, so -violators enumerates the
# full row set; MET rows are not enumerable — see
# sta-min-period-reference/design/probe.md). Row parsing is host-side
# in emit_reader_probe.py; this capture is the raw report text.
read_liberty "${lib}"
read_lef "${tlef}"
read_lef "${lef}"
read_def "${def}"
read_sdc "${sdc_1ns}"
report_check_types -min_period -violators -digits 6 > "${mp_txt}"
exit
TCL_EOF

    t0="$(python3 -c 'import time; print(time.time())')"
    echo "openroad -no_init -no_splash ${mp_tcl}" > "${ref_dir}/openroad_minperiod.command"
    set +e
    openroad -no_init -no_splash "${mp_tcl}" > "${ref_dir}/openroad_minperiod.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${ref_dir}/openroad_minperiod.exit"
    echo "${rt_s}" > "${ref_dir}/openroad_minperiod.runtime_s"
    echo "ref(min-period): openroad exit=${rc} runtime=${rt_s}s log=${ref_dir}/openroad_minperiod.log"
}

phase_census() {
    echo "==> phase census: emit reader_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts) phase_artifacts ;;
    probes)    phase_probes ;;
    ref)       phase_ref ;;
    census)    phase_census ;;
    all)
        phase_artifacts
        phase_probes
        set +e
        bash "${SCRIPT_DIR}/reader_probe.sh" ref
        ref_rc=$?
        set -e
        if [ "${ref_rc}" -ne 0 ]; then
            echo "ref phase failed (exit ${ref_rc}); continuing to census" >&2
        fi
        phase_census
        ;;
    *) echo "usage: $0 [all|artifacts|probes|ref|census]" >&2; exit 2 ;;
esac
