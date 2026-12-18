#!/usr/bin/env bash
# gf180mcuD congestion/global-route probe for grus-eda — measurement only.
#
# Measures `grus-eda congestion --layer-adjust 0.3 --heatmap` and
# `grus-eda route --layer-adjust 0.3 --guide-out` on the placement
# probe's reference placed DEF (runs/placement-probe/ref/gcd.ref.def),
# against a pinned LibreLane-container OpenROAD global_route reference
# (`set_routing_layers -signal Metal2-Metal5`,
# `set_global_routing_layer_adjustment Metal2-Metal5 0.3`,
# `global_route -verbose -allow_congestion -guide_file`), validates both
# guides with OpenROAD `read_guides` + `estimate_parasitics
# -global_routing` in separate processes, and emits
# congestion_probe_census.json. No production Rust changes; no
# multi-PDK support claim.
#
# Phases: artifacts (hash the 6 pinned inputs against the committed
# scoping + placement censuses; on miss/mismatch rerun
# placement_probe.sh artifacts+ref exactly once each — never
# probe.sh census) -> ref (container: OpenROAD global_route + sky130
# step-7f GCell usage dump) -> probe (host: cargo build + the two
# grus-eda subprocesses) -> readback (container: read_guides +
# estimate_parasitics -global_routing per guide) -> compare
# (grid/aggregate/guide/readback comparisons -> comparison.json) ->
# census (emit congestion_probe_census.json). Large outputs stay under
# runs/congestion-probe/ (gitignored); congestion_probe_census.json is
# the only committed result.
#
# Usage: tests/designs/gf180mcu/congestion_probe.sh [all|artifacts|ref|probe|readback|compare|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_congestion_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
CP="${SCRIPT_DIR}/runs/congestion-probe"
PP="${SCRIPT_DIR}/runs/placement-probe"
REF_DIR="${CP}/ref"
PROBE_DIR="${CP}/probe"
RB_DIR="${CP}/readback"
RB_REF_DIR="${RB_DIR}/ref"
RB_OURS_DIR="${RB_DIR}/ours"
COMPARE_DIR="${CP}/compare"
ART_DIR="${CP}/artifacts"
REF_DEF="${PP}/ref/gcd.ref.def"
REF_GUIDE="${REF_DIR}/gcd.ref.guide"
REF_USAGE="${REF_DIR}/gcd.ref.usage.txt"
OURS_GUIDE="${PROBE_DIR}/gcd.ours.guide"

# Capture invalidation sets — a failed or skipped run must never leave
# stale evidence for the census to pick up. container_reexec.* is
# excluded here on purpose: the phase bodies also run inside the
# container, where deleting it would unlink the log the host docker
# run is writing through the bind mount (placement_probe.sh splits the
# same way — the host guard removes it separately).
invalidate_ref() {
    rm -f "${REF_DIR}/make_route.tcl" "${REF_DIR}/skipped.txt" \
        "${REF_DIR}/openroad.version.txt" \
        "${REF_DIR}/gcd.ref.guide" "${REF_USAGE}" \
        "${REF_DIR}/openroad_route.command" "${REF_DIR}/openroad_route.exit" \
        "${REF_DIR}/openroad_route.runtime_s" "${REF_DIR}/openroad_route.log"
}

invalidate_probe() {
    rm -f "${PROBE_DIR}/cargo-build.log" "${PROBE_DIR}/cargo-build.exit" \
        "${PROBE_DIR}/congestion.stdout.log" "${PROBE_DIR}/congestion.stderr.log" \
        "${PROBE_DIR}/congestion.json" \
        "${PROBE_DIR}/route.stdout.log" "${PROBE_DIR}/route.stderr.log" \
        "${PROBE_DIR}/route.json" "${OURS_GUIDE}"
}

invalidate_readback() {
    rm -f "${RB_REF_DIR}/readback.tcl" "${RB_REF_DIR}/skipped.txt" \
        "${RB_REF_DIR}/gcd.ref.guide.spef" \
        "${RB_REF_DIR}/openroad_readback.command" "${RB_REF_DIR}/openroad_readback.exit" \
        "${RB_REF_DIR}/openroad_readback.runtime_s" "${RB_REF_DIR}/openroad_readback.log" \
        "${RB_OURS_DIR}/readback.tcl" "${RB_OURS_DIR}/skipped.txt" \
        "${RB_OURS_DIR}/gcd.ours.guide.spef" \
        "${RB_OURS_DIR}/openroad_readback.command" "${RB_OURS_DIR}/openroad_readback.exit" \
        "${RB_OURS_DIR}/openroad_readback.runtime_s" "${RB_OURS_DIR}/openroad_readback.log"
}

invalidate_compare() {
    rm -f "${COMPARE_DIR}/comparison.json" "${COMPARE_DIR}/comparison.json.tmp"
}

invalidate_all_outputs() {
    invalidate_ref
    invalidate_probe
    invalidate_readback
    invalidate_compare
    rm -f "${REF_DIR}/container_reexec.exit" "${REF_DIR}/container_reexec.runtime_s" \
        "${REF_DIR}/container_reexec.log" \
        "${RB_DIR}/container_reexec.exit" "${RB_DIR}/container_reexec.runtime_s" \
        "${RB_DIR}/container_reexec.log"
}

# The ref and readback phases need the pinned container (openroad). On
# the host, re-exec just that phase inside it — same docker/colima
# fallback pattern as placement_probe.sh. Inside the container the
# phase body runs directly.
if { [ "${PHASE}" = "ref" ] || [ "${PHASE}" = "readback" ]; } \
    && [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running congestion probe ${PHASE} inside container ${CONTAINER_IMAGE}..."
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

    phase_dir="${CP}/${PHASE}"
    mkdir -p "${phase_dir}" "${REF_DIR}" "${RB_DIR}"

    # Invalidate this phase's captures before the container handoff so
    # a failed re-exec is classified on this attempt, never against
    # stale outputs.
    case "${PHASE}" in
        ref)       invalidate_ref ;;
        readback)  invalidate_readback ;;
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
        bash /work/tests/designs/gf180mcu/congestion_probe.sh "${PHASE}" \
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
            ref)
                {
                    echo "containerized ref re-exec failed before openroad capture"
                    cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
                } > "${REF_DIR}/openroad_route.log"
                echo "container re-exec: ${docker_cmd} run ... congestion_probe.sh ref" \
                    > "${REF_DIR}/openroad_route.command"
                echo "${rc}" > "${REF_DIR}/openroad_route.exit"
                echo "${rt_s}" > "${REF_DIR}/openroad_route.runtime_s"
                ;;
            readback)
                for leg_dir in "${RB_REF_DIR}" "${RB_OURS_DIR}"; do
                    {
                        echo "containerized readback re-exec failed before openroad capture"
                        cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
                    } > "${leg_dir}/openroad_readback.log"
                    echo "container re-exec: ${docker_cmd} run ... congestion_probe.sh readback" \
                        > "${leg_dir}/openroad_readback.command"
                    echo "${rc}" > "${leg_dir}/openroad_readback.exit"
                    echo "${rt_s}" > "${leg_dir}/openroad_readback.runtime_s"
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
    pdk="${pdk_root}/ciel/gf180mcu/versions/${PIN}/${VARIANT}"
    pdk_lib="${pdk}/libs.ref/${SCL}/lib/${SCL}__tt_025C_5v00.lib"
    pdk_tlef="${pdk}/libs.ref/${SCL}/techlef/${SCL}__nom.tlef"
    pdk_lef="${pdk}/libs.ref/${SCL}/lef/${SCL}.lef"
}

# ---------------------------------------------------------------------------
# phases
# ---------------------------------------------------------------------------

phase_artifacts() {
    echo "==> phase artifacts: hash pinned inputs vs scoping + placement censuses"
    local verdict a_rc=0 r_rc=0 final t0 rt_s
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        # Regenerated inputs must not be compared against stale
        # congestion outputs; clear this probe's captures (never
        # runs/probe/ inputs, never upstream probe outputs or the
        # committed censuses).
        invalidate_all_outputs
        mkdir -p "${ART_DIR}"
        echo "==> inputs missing/mismatched; rerunning placement_probe.sh artifacts + ref once each"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" artifacts \
            > "${ART_DIR}/placement_artifacts.log" 2>&1
        a_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${a_rc}" > "${ART_DIR}/placement_artifacts.exit"
        echo "${rt_s}" > "${ART_DIR}/placement_artifacts.runtime_s"
        t0="$(python3 -c 'import time; print(time.time())')"
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" ref \
            > "${ART_DIR}/placement_ref.log" 2>&1
        r_rc=$?
        set -e
        rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
        echo "${r_rc}" > "${ART_DIR}/placement_ref.exit"
        echo "${rt_s}" > "${ART_DIR}/placement_ref.runtime_s"
        final="$(python3 "${EMIT}" artifacts --post-regen \
            --placement-artifacts-exit "${a_rc}" --placement-ref-exit "${r_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_ref() {
    # Container body: OpenROAD global_route reference + per-edge
    # GCell usage dump (sky130 generate_ref.sh step-7f method).
    echo "==> phase ref: OpenROAD global_route + GCell usage dump"
    mkdir -p "${REF_DIR}"
    invalidate_ref

    resolve_pdk
    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}"; do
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

    write_tcl "${REF_DIR}/make_route.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" REF_DEF="${REF_DEF}" \
        GUIDE="${REF_GUIDE}" USAGE="${REF_USAGE}" <<'TCL_EOF'
# OpenROAD reference global_route + GCell usage dump for the
# pdk-gf180-congestion-probe: signal layers Metal2-Metal5 (gf180 has
# no li1; Metal1 is pin access), uniform 0.3 layer adjustment
# (LibreLane gf180mcuD GRT_ADJUSTMENT), sky130 step-7f dbGCellGrid
# H/V edge accounting.
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@REF_DEF@"

set_routing_layers -signal Metal2-Metal5
set_global_routing_layer_adjustment Metal2-Metal5 0.3
global_route -verbose -allow_congestion -guide_file "@GUIDE@"

set db [ord::get_db]
set tech [$db getTech]
set block [ord::get_db_block]
set grt_layers {Metal2 Metal3 Metal4 Metal5}

set ggrid [$block getGCellGrid]
set gx_list [$ggrid getGridX]
set gy_list [$ggrid getGridY]
set nx [llength $gx_list]
set ny [llength $gy_list]
set ox [lindex $gx_list 0]
set oy [lindex $gy_list 0]
set tile [expr {[lindex $gx_list 1] - $ox}]
if {$tile ne [expr {[lindex $gy_list 1] - $oy}]} {
    error "GCell tiles are not square; the usage dump assumes one tile size"
}

proc value_or_zero {d k} {
    if {[dict exists $d $k]} {
        return [dict get $d $k]
    }
    return 0
}

set hdir [dict create]
foreach lname $grt_layers {
    dict set hdir $lname [expr {[[$tech findLayer $lname] getDirection] eq "HORIZONTAL"}]
}

set hcap [dict create]
set vcap [dict create]
foreach lname $grt_layers {
    set lyr [$tech findLayer $lname]
    if {[dict get $hdir $lname]} {
        for {set y 0} {$y < $ny} {incr y} {
            for {set x 0} {$x < [expr {$nx - 1}]} {incr x} {
                dict incr hcap "$x,$y" [expr {int([$ggrid getCapacity $lyr $x $y])}]
            }
        }
    } else {
        for {set x 0} {$x < $nx} {incr x} {
            for {set y 0} {$y < [expr {$ny - 1}]} {incr y} {
                dict incr vcap "$x,$y" [expr {int([$ggrid getCapacity $lyr $x $y])}]
            }
        }
    }
}

set hu [dict create]
set vu [dict create]
foreach lname $grt_layers {
    set lyr [$tech findLayer $lname]
    if {[dict get $hdir $lname]} {
        for {set y 0} {$y < $ny} {incr y} {
            for {set x 0} {$x < [expr {$nx - 1}]} {incr x} {
                dict incr hu "$x,$y" [expr {int([$ggrid getUsage $lyr $x $y])}]
            }
        }
    } else {
        for {set x 0} {$x < $nx} {incr x} {
            for {set y 0} {$y < [expr {$ny - 1}]} {incr y} {
                dict incr vu "$x,$y" [expr {int([$ggrid getUsage $lyr $x $y])}]
            }
        }
    }
}

set out [open "@USAGE@" "w"]
puts $out "# origin_x_dbu $ox"
puts $out "# origin_y_dbu $oy"
puts $out "# tile_dbu $tile"
puts $out "# nx $nx"
puts $out "# ny $ny"
for {set y 0} {$y < $ny} {incr y} {
    for {set x 0} {$x < [expr {$nx - 1}]} {incr x} {
        set k "$x,$y"
        set u [value_or_zero $hu $k]
        set c [value_or_zero $hcap $k]
        if {$u > 0 || $c > 0} {
            puts $out "H $x $y $u $c"
        }
    }
}
for {set x 0} {$x < $nx} {incr x} {
    for {set y 0} {$y < [expr {$ny - 1}]} {incr y} {
        set k "$x,$y"
        set u [value_or_zero $vu $k]
        set c [value_or_zero $vcap $k]
        if {$u > 0 || $c > 0} {
            puts $out "V $x $y $u $c"
        }
    }
}
close $out
exit
TCL_EOF
    run_openroad "${REF_DIR}" "openroad_route" "${REF_DIR}/make_route.tcl"
}

phase_probe() {
    echo "==> phase probe: build + run grus-eda congestion and route"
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

phase_readback() {
    # Container body: read_guides + estimate_parasitics -global_routing
    # acceptance check — one OpenROAD process per guide
    # (check_guide_readback.sh method, set_wire_rc before read_guides
    # because estimate_parasitics needs the RC model).
    echo "==> phase readback: read_guides + estimate_parasitics per guide"
    mkdir -p "${RB_REF_DIR}" "${RB_OURS_DIR}"
    invalidate_readback

    resolve_pdk

    write_skipped() { # dir missing-path...
        local dir="$1"
        shift
        {
            echo "skipped: missing inputs"
            local f
            for f in "$@"; do printf '  %s\n' "${f}"; done
        } > "${dir}/skipped.txt"
    }

    write_readback_tcl() { # out_tcl guide_path spef_path
        write_tcl "$1" \
            LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
            REF_DEF="${REF_DEF}" GUIDE="$2" SPEF="$3" <<'TCL_EOF'
# Read-back check for one emitted route guide: OpenROAD `read_guides`
# then `estimate_parasitics -global_routing` (EST-0018 needs
# set_wire_rc first — same method as check_guide_readback.sh).
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@REF_DEF@"
set_wire_rc -layer Metal2
read_guides "@GUIDE@"
puts "RB_GUIDES_DONE"
estimate_parasitics -global_routing -spef_file "@SPEF@"
puts "RB_EST_DONE"
exit
TCL_EOF
    }

    local ref_missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}" "${REF_GUIDE}"; do
        [ -f "${f}" ] || ref_missing+=("${f}")
    done
    if [ "${#ref_missing[@]}" -gt 0 ]; then
        write_skipped "${RB_REF_DIR}" "${ref_missing[@]}"
        echo "readback ref: skipped (missing inputs; see ${RB_REF_DIR}/skipped.txt)"
    else
        write_readback_tcl "${RB_REF_DIR}/readback.tcl" "${REF_GUIDE}" \
            "${RB_REF_DIR}/gcd.ref.guide.spef"
        run_openroad "${RB_REF_DIR}" "openroad_readback" "${RB_REF_DIR}/readback.tcl"
    fi

    local ours_missing=()
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${REF_DEF}" "${OURS_GUIDE}"; do
        [ -f "${f}" ] || ours_missing+=("${f}")
    done
    if [ "${#ours_missing[@]}" -gt 0 ]; then
        write_skipped "${RB_OURS_DIR}" "${ours_missing[@]}"
        echo "readback ours: skipped (missing inputs; see ${RB_OURS_DIR}/skipped.txt)"
    else
        write_readback_tcl "${RB_OURS_DIR}/readback.tcl" "${OURS_GUIDE}" \
            "${RB_OURS_DIR}/gcd.ours.guide.spef"
        run_openroad "${RB_OURS_DIR}" "openroad_readback" "${RB_OURS_DIR}/readback.tcl"
    fi
}

phase_compare() {
    echo "==> phase compare: grid/aggregate/guide/readback comparisons"
    mkdir -p "${COMPARE_DIR}"
    rm -f "${COMPARE_DIR}/comparison.json" "${COMPARE_DIR}/comparison.json.tmp"
    python3 "${EMIT}" compare
}

phase_census() {
    echo "==> phase census: emit congestion_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts) phase_artifacts ;;
    ref)       phase_ref ;;
    probe)     phase_probe ;;
    readback)  phase_readback ;;
    compare)   phase_compare ;;
    census)    phase_census ;;
    all)
        phase_artifacts || echo "artifacts phase failed; continuing" >&2
        set +e
        bash "${SCRIPT_DIR}/congestion_probe.sh" ref
        ref_rc=$?
        set -e
        if [ "${ref_rc}" -ne 0 ]; then
            echo "ref phase failed (exit ${ref_rc}); continuing" >&2
        fi
        phase_probe || echo "probe phase failed; continuing" >&2
        set +e
        bash "${SCRIPT_DIR}/congestion_probe.sh" readback
        rb_rc=$?
        set -e
        if [ "${rb_rc}" -ne 0 ]; then
            echo "readback phase failed (exit ${rb_rc}); continuing" >&2
        fi
        phase_compare || echo "compare phase failed; continuing" >&2
        phase_census || echo "census phase failed; continuing" >&2
        ;;
    *) echo "usage: $0 [all|artifacts|ref|probe|readback|compare|census]" >&2; exit 2 ;;
esac
