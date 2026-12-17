#!/usr/bin/env bash
# gf180mcuD placement probe for grus-eda — measurement only.
#
# Measures how far `grus-eda place --target-density 0.55` gets on the
# public gf180mcuD gcd floorplan artifacts whose generation was measured
# in pdk-gf180-scoping, against a clean OpenROAD reference run on the
# same canonical DEF (sky130 generate_ref.sh steps 3-4 method). No
# production Rust changes; no gf180mcu/multi-PDK support claim.
#
# Phases: artifacts (hash the 5 pinned inputs against the committed
# scoping census; on miss/mismatch rerun the committed probe.sh env+flow
# — never probe.sh census) -> ref (container: canonicalize the
# post-IO-placement DEF, OpenROAD global+detailed placement reference,
# getTermBBox HPWL recompute) -> probe (host: cargo build + one
# grus-eda place subprocess) -> validate (container: check_placement +
# HPWL recompute + separate detailed_placement on the grus-eda DEF) ->
# census (emit placement_probe_census.json).
# Large outputs stay under runs/placement-probe/ (gitignored);
# placement_probe_census.json is the only committed result.
#
# Usage: tests/designs/gf180mcu/placement_probe.sh [all|artifacts|ref|probe|validate|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
EMIT="${SCRIPT_DIR}/emit_placement_probe.py"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"
VARIANT="gf180mcuD"
SCL="gf180mcu_fd_sc_mcu7t5v0"
PHASE="${1:-all}"
PP="${SCRIPT_DIR}/runs/placement-probe"
CANON_DIR="${PP}/canonical"
REF_DIR="${PP}/ref"
PROBE_DIR="${PP}/probe"
VALIDATE_DIR="${PP}/validate"

# The ref and validate phases need the pinned container (openroad). On
# the host, re-exec just that phase inside it — same docker/colima
# fallback pattern as reader_probe.sh. Inside the container the phase
# body runs directly.
if { [ "${PHASE}" = "ref" ] || [ "${PHASE}" = "validate" ]; } \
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

    # Same fresh-host guard as probe.sh: create the PDK mount point as the
    # invoking user so the -u user can write the Ciel store.
    mkdir -p "${PDK_HOST_ROOT}"

    phase_dir="${PP}/${PHASE}"
    mkdir -p "${phase_dir}" "${CANON_DIR}" "${REF_DIR}" "${VALIDATE_DIR}"

    # Invalidate this phase's captures before the container handoff —
    # and, for ref, the canonicalization captures it owns — so a failed
    # re-exec is classified on this attempt, never against stale outputs.
    case "${PHASE}" in
        ref)
            rm -f "${CANON_DIR}/gcd.floorplan.def" "${CANON_DIR}/canonical_counts.json" \
                "${CANON_DIR}/make_canonical.tcl" "${CANON_DIR}/skipped.txt" \
                "${CANON_DIR}/openroad_canonical.command" "${CANON_DIR}/openroad_canonical.exit" \
                "${CANON_DIR}/openroad_canonical.runtime_s" "${CANON_DIR}/openroad_canonical.log" \
                "${REF_DIR}/gcd.ref.def" "${REF_DIR}/hpwl_ref.json" \
                "${REF_DIR}/make_ref.tcl" "${REF_DIR}/hpwl_ref.tcl" \
                "${REF_DIR}/skipped.txt" "${REF_DIR}/openroad.version.txt" \
                "${REF_DIR}/openroad_ref.command" "${REF_DIR}/openroad_ref.exit" \
                "${REF_DIR}/openroad_ref.runtime_s" "${REF_DIR}/openroad_ref.log" \
                "${REF_DIR}/openroad_hpwl_ref.command" "${REF_DIR}/openroad_hpwl_ref.exit" \
                "${REF_DIR}/openroad_hpwl_ref.runtime_s" "${REF_DIR}/openroad_hpwl_ref.log"
            ;;
        validate)
            rm -f "${VALIDATE_DIR}/hpwl_ours.json" \
                "${VALIDATE_DIR}/check_hpwl.tcl" "${VALIDATE_DIR}/dpl_validate.tcl" \
                "${VALIDATE_DIR}/skipped.txt" \
                "${VALIDATE_DIR}/openroad_check.command" "${VALIDATE_DIR}/openroad_check.exit" \
                "${VALIDATE_DIR}/openroad_check.runtime_s" "${VALIDATE_DIR}/openroad_check.log" \
                "${VALIDATE_DIR}/openroad_dpl.command" "${VALIDATE_DIR}/openroad_dpl.exit" \
                "${VALIDATE_DIR}/openroad_dpl.runtime_s" "${VALIDATE_DIR}/openroad_dpl.log"
            ;;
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
        bash /work/tests/designs/gf180mcu/placement_probe.sh "${PHASE}" \
        > "${phase_dir}/container_reexec.log" 2>&1
    rc=$?
    set -e
    rt_s="$(python3 -c 'import time,sys; print(f"{time.time() - float(sys.argv[1]):.3f}")' "${t0}")"
    echo "${rc}" > "${phase_dir}/container_reexec.exit"
    echo "${rt_s}" > "${phase_dir}/container_reexec.runtime_s"
    cat "${phase_dir}/container_reexec.log" || true

    if [ "${rc}" -ne 0 ]; then
        # Failure-shaped captures so the census classifies this attempt
        # rather than comparing stale or absent outputs.
        case "${PHASE}" in
            ref)
                {
                    echo "containerized ref re-exec failed before openroad capture"
                    cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
                } > "${REF_DIR}/openroad_ref.log"
                echo "container re-exec: ${docker_cmd} run ... placement_probe.sh ref" \
                    > "${REF_DIR}/openroad_ref.command"
                echo "${rc}" > "${REF_DIR}/openroad_ref.exit"
                echo "${rt_s}" > "${REF_DIR}/openroad_ref.runtime_s"
                ;;
            validate)
                {
                    echo "containerized validate re-exec failed before openroad capture"
                    cat "${phase_dir}/container_reexec.log" 2>/dev/null || true
                } > "${VALIDATE_DIR}/openroad_check.log"
                echo "container re-exec: ${docker_cmd} run ... placement_probe.sh validate" \
                    > "${VALIDATE_DIR}/openroad_check.command"
                echo "${rc}" > "${VALIDATE_DIR}/openroad_check.exit"
                echo "${rt_s}" > "${VALIDATE_DIR}/openroad_check.runtime_s"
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

# Shared getTermBBox HPWL recompute — the committed sky130 arithmetic
# (tests/designs/gcd/generate_ref.sh ~lines 678-689): skip special nets,
# sum (xMax-xMin)+(yMax-yMin) in integer DBU, count signal/special nets
# and connected net pins. Emitted identically for the reference DEF and
# the grus-eda DEF so the comparison is meaningful.
write_hpwl_tcl() { # out_tcl def_path json_path def_name
    local out="$1" defp="$2" jsonp="$3" defname="$4"
    write_tcl "${out}" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" DEF="${defp}" \
        JSON="${jsonp}" DEF_NAME="${defname}" <<'TCL_EOF'
# getTermBBox HPWL recompute — identical arithmetic for the reference
# and grus-eda outputs (generate_ref.sh step-9 method).
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@DEF@"
set block [ord::get_db_block]
set signal_nets 0
set special_nets 0
set connected_net_pins 0
set hpwl_dbu 0
foreach net [$block getNets] {
    if {[$net isSpecial]} {
        incr special_nets
    } else {
        incr signal_nets
        incr connected_net_pins [expr {[llength [$net getITerms]] + [llength [$net getBTerms]]}]
        set bbox [$net getTermBBox]
        set dx [expr {[$bbox xMax] - [$bbox xMin]}]
        set dy [expr {[$bbox yMax] - [$bbox yMin]}]
        incr hpwl_dbu [expr {$dx + $dy}]
    }
}
set fp [open "@JSON@" "w"]
puts $fp "{"
puts $fp "  \"design\": \"gcd\","
puts $fp "  \"def\": \"@DEF_NAME@\","
puts $fp "  \"hpwl_dbu\": $hpwl_dbu,"
puts $fp "  \"signal_nets\": $signal_nets,"
puts $fp "  \"special_nets\": $special_nets,"
puts $fp "  \"connected_net_pins\": $connected_net_pins"
puts $fp "}"
close $fp
puts "Wrote @JSON@"
exit
TCL_EOF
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
    echo "==> phase artifacts: hash pinned inputs vs scoping census"
    local verdict env_rc=0 flow_rc=0 final
    verdict="$(python3 "${EMIT}" artifacts)"
    echo "artifacts: ${verdict}"
    if [ "${verdict}" != "reused" ]; then
        # Regenerated inputs must not be compared against stale
        # placement outputs; clear this probe's captures (never
        # runs/probe/ inputs, never probe.sh census).
        rm -f "${CANON_DIR}/gcd.floorplan.def" "${CANON_DIR}/canonical_counts.json" \
            "${CANON_DIR}/make_canonical.tcl" "${CANON_DIR}/skipped.txt" \
            "${CANON_DIR}/openroad_canonical.command" "${CANON_DIR}/openroad_canonical.exit" \
            "${CANON_DIR}/openroad_canonical.runtime_s" "${CANON_DIR}/openroad_canonical.log" \
            "${REF_DIR}/gcd.ref.def" "${REF_DIR}/hpwl_ref.json" \
            "${REF_DIR}/make_ref.tcl" "${REF_DIR}/hpwl_ref.tcl" \
            "${REF_DIR}/skipped.txt" "${REF_DIR}/openroad.version.txt" \
            "${REF_DIR}/openroad_ref.command" "${REF_DIR}/openroad_ref.exit" \
            "${REF_DIR}/openroad_ref.runtime_s" "${REF_DIR}/openroad_ref.log" \
            "${REF_DIR}/openroad_hpwl_ref.command" "${REF_DIR}/openroad_hpwl_ref.exit" \
            "${REF_DIR}/openroad_hpwl_ref.runtime_s" "${REF_DIR}/openroad_hpwl_ref.log" \
            "${REF_DIR}/container_reexec.exit" "${REF_DIR}/container_reexec.runtime_s" \
            "${REF_DIR}/container_reexec.log" \
            "${PROBE_DIR}/gcd.ours.def" "${PROBE_DIR}/place.json" \
            "${PROBE_DIR}/place.stdout.log" "${PROBE_DIR}/place.stderr.log" \
            "${PROBE_DIR}/cargo-build.log" "${PROBE_DIR}/cargo-build.exit" \
            "${VALIDATE_DIR}/hpwl_ours.json" \
            "${VALIDATE_DIR}/check_hpwl.tcl" "${VALIDATE_DIR}/dpl_validate.tcl" \
            "${VALIDATE_DIR}/skipped.txt" \
            "${VALIDATE_DIR}/openroad_check.command" "${VALIDATE_DIR}/openroad_check.exit" \
            "${VALIDATE_DIR}/openroad_check.runtime_s" "${VALIDATE_DIR}/openroad_check.log" \
            "${VALIDATE_DIR}/openroad_dpl.command" "${VALIDATE_DIR}/openroad_dpl.exit" \
            "${VALIDATE_DIR}/openroad_dpl.runtime_s" "${VALIDATE_DIR}/openroad_dpl.log" \
            "${VALIDATE_DIR}/container_reexec.exit" "${VALIDATE_DIR}/container_reexec.runtime_s" \
            "${VALIDATE_DIR}/container_reexec.log"
        echo "==> inputs missing/mismatched; rerunning committed probe.sh env + flow"
        bash "${SCRIPT_DIR}/probe.sh" env || env_rc=$?
        bash "${SCRIPT_DIR}/probe.sh" flow || flow_rc=$?
        final="$(python3 "${EMIT}" artifacts --post-regen --env-exit "${env_rc}" --flow-exit "${flow_rc}")"
        echo "artifacts(post-regen): ${final}"
    fi
}

phase_ref() {
    # Container body: canonicalization + OpenROAD reference + ref HPWL.
    echo "==> phase ref: canonicalize + OpenROAD reference + HPWL recompute"
    mkdir -p "${CANON_DIR}" "${REF_DIR}"
    rm -f "${CANON_DIR}/gcd.floorplan.def" "${CANON_DIR}/canonical_counts.json" \
        "${CANON_DIR}/make_canonical.tcl" "${CANON_DIR}/skipped.txt" \
        "${CANON_DIR}/openroad_canonical.command" "${CANON_DIR}/openroad_canonical.exit" \
        "${CANON_DIR}/openroad_canonical.runtime_s" "${CANON_DIR}/openroad_canonical.log" \
        "${REF_DIR}/gcd.ref.def" "${REF_DIR}/hpwl_ref.json" \
        "${REF_DIR}/make_ref.tcl" "${REF_DIR}/hpwl_ref.tcl" \
        "${REF_DIR}/skipped.txt" "${REF_DIR}/openroad.version.txt" \
        "${REF_DIR}/openroad_ref.command" "${REF_DIR}/openroad_ref.exit" \
        "${REF_DIR}/openroad_ref.runtime_s" "${REF_DIR}/openroad_ref.log" \
        "${REF_DIR}/openroad_hpwl_ref.command" "${REF_DIR}/openroad_hpwl_ref.exit" \
        "${REF_DIR}/openroad_hpwl_ref.runtime_s" "${REF_DIR}/openroad_hpwl_ref.log"

    resolve_pdk
    local iop_def="${SCRIPT_DIR}/runs/probe/21-openroad-ioplacement/gcd.def"
    local sdc="${SCRIPT_DIR}/runs/probe/final/sdc/gcd.sdc"
    local canon_def="${CANON_DIR}/gcd.floorplan.def"
    local canon_counts="${CANON_DIR}/canonical_counts.json"
    local ref_def="${REF_DIR}/gcd.ref.def"
    local hpwl_ref_json="${REF_DIR}/hpwl_ref.json"

    local missing=()
    local f
    for f in "${pdk_lib}" "${pdk_tlef}" "${pdk_lef}" "${iop_def}" "${sdc}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${CANON_DIR}/skipped.txt"
        cp "${CANON_DIR}/skipped.txt" "${REF_DIR}/skipped.txt"
        echo "ref: skipped (missing inputs; see ${CANON_DIR}/skipped.txt)"
        return 0
    fi

    openroad -version > "${REF_DIR}/openroad.version.txt" 2>&1 || true

    # Leg 1: canonicalization — sky130 generate_ref.sh step 3 adapted:
    # mark every instance whose OpenROAD master type is exactly CORE
    # UNPLACED, write the scratch floorplan DEF + type|status counts.
    write_tcl "${CANON_DIR}/make_canonical.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" IOP_DEF="${iop_def}" \
        COUNTS_JSON="${canon_counts}" CANON_DEF="${canon_def}" <<'TCL_EOF'
# Canonicalization for the gf180mcuD placement probe: adapt
# tests/designs/gcd/generate_ref.sh step 3 — mark every instance whose
# OpenROAD master type is exactly CORE as UNPLACED, then write a
# scratch floorplan DEF plus pre/post type|status counts.
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@IOP_DEF@"
set block [ord::get_db_block]

proc emit_counts {fp arrayName} {
    upvar $arrayName counts
    set keys [lsort [array names counts]]
    puts $fp "{"
    set first 1
    foreach k $keys {
        if {!$first} { puts $fp "," }
        set first 0
        puts $fp "    \"$k\": [dict get [array get counts] $k]"
    }
    puts $fp "  }"
}

proc snapshot_counts {block} {
    array set counts {}
    foreach inst [$block getInsts] {
        set type [[$inst getMaster] getType]
        # getPlacementStatus returns a bare token (PLACED/FIRM/UNPLACED/COVER);
        # keep it as a string — do not eval/uplevel it.
        set status [$inst getPlacementStatus]
        incr counts($type|$status)
    }
    return [array get counts]
}

set pre_list [snapshot_counts $block]
array set pre {}
foreach {k v} $pre_list { set pre($k) $v }

set marked 0
foreach inst [$block getInsts] {
    if {[[$inst getMaster] getType] eq "CORE"} {
        $inst setPlacementStatus UNPLACED
        incr marked
    }
}

set post_list [snapshot_counts $block]
array set post {}
foreach {k v} $post_list { set post($k) $v }

set signal_nets 0
set special_nets 0
foreach net [$block getNets] {
    if {[$net isSpecial]} { incr special_nets } else { incr signal_nets }
}

set fp [open "@COUNTS_JSON@" "w"]
puts $fp "{"
puts $fp "  \"design\": \"gcd\","
puts $fp "  \"instances\": [llength [$block getInsts]],"
puts $fp "  \"marked_core\": $marked,"
puts $fp "  \"rows\": [llength [$block getRows]],"
puts $fp "  \"nets\": [llength [$block getNets]],"
puts $fp "  \"signal_nets\": $signal_nets,"
puts $fp "  \"special_nets\": $special_nets,"
puts $fp "  \"pre_counts\": "
emit_counts $fp pre
puts $fp "  ,"
puts $fp "  \"post_counts\": "
emit_counts $fp post
puts $fp "}"
close $fp

write_def "@CANON_DEF@"
exit
TCL_EOF
    run_openroad "${CANON_DIR}" "openroad_canonical" "${CANON_DIR}/make_canonical.tcl"

    # Leg 2: OpenROAD reference — generate_ref.sh step 4 on the exact
    # canonical DEF (global_placement -density 0.55 + detailed_placement;
    # the final SDC is loaded for parity though placement ignores it).
    if [ -f "${canon_def}" ]; then
        write_tcl "${REF_DIR}/make_ref.tcl" \
            LIB="${pdk_lib}" TLEF="${pdk_tlef}" LEF="${pdk_lef}" \
            CANON_DEF="${canon_def}" SDC="${sdc}" REF_DEF="${ref_def}" <<'TCL_EOF'
# OpenROAD reference for the gf180mcuD placement probe: same method as
# tests/designs/gcd/generate_ref.sh step 4 — global_placement -density
# 0.55 + detailed_placement on the canonical floorplan DEF.
read_liberty "@LIB@"
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@CANON_DEF@"
read_sdc "@SDC@"
puts "REF_GP_BEGIN"
global_placement -density 0.55
puts "REF_GP_END"
puts "REF_DPL_BEGIN"
detailed_placement
puts "REF_DPL_END"
write_def "@REF_DEF@"
exit
TCL_EOF
        run_openroad "${REF_DIR}" "openroad_ref" "${REF_DIR}/make_ref.tcl"
    else
        echo "ref: canonical DEF absent — reference leg not run"
    fi

    # Leg 3: reference HPWL — separate process so the recompute reads
    # the DEF file OpenROAD wrote, not in-memory state.
    if [ -f "${ref_def}" ]; then
        write_hpwl_tcl "${REF_DIR}/hpwl_ref.tcl" "${ref_def}" "${hpwl_ref_json}" \
            "runs/placement-probe/ref/gcd.ref.def"
        run_openroad "${REF_DIR}" "openroad_hpwl_ref" "${REF_DIR}/hpwl_ref.tcl"
    else
        echo "ref: reference DEF absent — HPWL recompute not run"
    fi
}

phase_probe() {
    echo "==> phase probe: build + run grus-eda place"
    mkdir -p "${PROBE_DIR}" "${VALIDATE_DIR}"
    rm -f "${PROBE_DIR}/gcd.ours.def" "${PROBE_DIR}/place.json" \
        "${PROBE_DIR}/place.stdout.log" "${PROBE_DIR}/place.stderr.log"
    # Validation evidence is derived from the previous ours DEF, so a
    # standalone probe rerun must not leave it available to census.
    rm -f "${VALIDATE_DIR}/hpwl_ours.json" \
        "${VALIDATE_DIR}/check_hpwl.tcl" "${VALIDATE_DIR}/dpl_validate.tcl" \
        "${VALIDATE_DIR}/skipped.txt" \
        "${VALIDATE_DIR}/openroad_check.command" "${VALIDATE_DIR}/openroad_check.exit" \
        "${VALIDATE_DIR}/openroad_check.runtime_s" "${VALIDATE_DIR}/openroad_check.log" \
        "${VALIDATE_DIR}/openroad_dpl.command" "${VALIDATE_DIR}/openroad_dpl.exit" \
        "${VALIDATE_DIR}/openroad_dpl.runtime_s" "${VALIDATE_DIR}/openroad_dpl.log" \
        "${VALIDATE_DIR}/container_reexec.exit" \
        "${VALIDATE_DIR}/container_reexec.runtime_s" "${VALIDATE_DIR}/container_reexec.log"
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

phase_validate() {
    # Container body: check_placement + HPWL recompute, then a separate
    # detailed_placement process whose mutated placement is NOT the
    # grus-eda output.
    echo "==> phase validate: check_placement + HPWL + separate DPL"
    mkdir -p "${VALIDATE_DIR}"
    rm -f "${VALIDATE_DIR}/hpwl_ours.json" \
        "${VALIDATE_DIR}/check_hpwl.tcl" "${VALIDATE_DIR}/dpl_validate.tcl" \
        "${VALIDATE_DIR}/skipped.txt" \
        "${VALIDATE_DIR}/openroad_check.command" "${VALIDATE_DIR}/openroad_check.exit" \
        "${VALIDATE_DIR}/openroad_check.runtime_s" "${VALIDATE_DIR}/openroad_check.log" \
        "${VALIDATE_DIR}/openroad_dpl.command" "${VALIDATE_DIR}/openroad_dpl.exit" \
        "${VALIDATE_DIR}/openroad_dpl.runtime_s" "${VALIDATE_DIR}/openroad_dpl.log"

    resolve_pdk
    local ours_def="${PROBE_DIR}/gcd.ours.def"
    local hpwl_ours_json="${VALIDATE_DIR}/hpwl_ours.json"

    local missing=()
    local f
    for f in "${pdk_tlef}" "${pdk_lef}" "${ours_def}"; do
        [ -f "${f}" ] || missing+=("${f}")
    done
    if [ "${#missing[@]}" -gt 0 ]; then
        {
            echo "skipped: missing inputs"
            printf '  %s\n' "${missing[@]}"
        } > "${VALIDATE_DIR}/skipped.txt"
        echo "validate: skipped (missing inputs; see ${VALIDATE_DIR}/skipped.txt)"
        return 0
    fi

    # Leg 1: check_placement -verbose, then the shared getTermBBox HPWL
    # recompute in the same process (check_placement does not move
    # cells, so the recompute is still pre-mutation).
    write_tcl "${VALIDATE_DIR}/check_hpwl.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" OURS_DEF="${ours_def}" \
        JSON="${hpwl_ours_json}" <<'TCL_EOF'
# Validate the grus-eda output DEF: check_placement -verbose inside
# CHECK_BEGIN/CHECK_END markers, then the shared getTermBBox HPWL loop.
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@OURS_DEF@"
puts "CHECK_BEGIN"
check_placement -verbose
puts "CHECK_END"
set block [ord::get_db_block]
set signal_nets 0
set special_nets 0
set connected_net_pins 0
set hpwl_dbu 0
foreach net [$block getNets] {
    if {[$net isSpecial]} {
        incr special_nets
    } else {
        incr signal_nets
        incr connected_net_pins [expr {[llength [$net getITerms]] + [llength [$net getBTerms]]}]
        set bbox [$net getTermBBox]
        set dx [expr {[$bbox xMax] - [$bbox xMin]}]
        set dy [expr {[$bbox yMax] - [$bbox yMin]}]
        incr hpwl_dbu [expr {$dx + $dy}]
    }
}
set fp [open "@JSON@" "w"]
puts $fp "{"
puts $fp "  \"design\": \"gcd\","
puts $fp "  \"def\": \"runs/placement-probe/probe/gcd.ours.def\","
puts $fp "  \"hpwl_dbu\": $hpwl_dbu,"
puts $fp "  \"signal_nets\": $signal_nets,"
puts $fp "  \"special_nets\": $special_nets,"
puts $fp "  \"connected_net_pins\": $connected_net_pins"
puts $fp "}"
close $fp
exit
TCL_EOF
    run_openroad "${VALIDATE_DIR}" "openroad_check" "${VALIDATE_DIR}/check_hpwl.tcl"

    # Leg 2: separate detailed_placement — displacement/HPWL metrics as
    # an independent validation leg; no write_def, the mutated
    # placement is not the grus-eda output.
    write_tcl "${VALIDATE_DIR}/dpl_validate.tcl" \
        TLEF="${pdk_tlef}" LEF="${pdk_lef}" OURS_DEF="${ours_def}" <<'TCL_EOF'
# Separate detailed_placement validation of the grus-eda output DEF.
# The post-detailed_placement mutation is in-memory only — no write_def.
read_lef "@TLEF@"
read_lef "@LEF@"
read_def "@OURS_DEF@"
puts "DPL_BEGIN"
detailed_placement
puts "DPL_END"
exit
TCL_EOF
    run_openroad "${VALIDATE_DIR}" "openroad_dpl" "${VALIDATE_DIR}/dpl_validate.tcl"
}

phase_census() {
    echo "==> phase census: emit placement_probe_census.json"
    python3 "${EMIT}" census
}

case "${PHASE}" in
    artifacts) phase_artifacts ;;
    ref)       phase_ref ;;
    probe)     phase_probe ;;
    validate)  phase_validate ;;
    census)    phase_census ;;
    all)
        phase_artifacts
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" ref
        ref_rc=$?
        set -e
        if [ "${ref_rc}" -ne 0 ]; then
            echo "ref phase failed (exit ${ref_rc}); continuing" >&2
        fi
        phase_probe
        set +e
        bash "${SCRIPT_DIR}/placement_probe.sh" validate
        val_rc=$?
        set -e
        if [ "${val_rc}" -ne 0 ]; then
            echo "validate phase failed (exit ${val_rc}); continuing" >&2
        fi
        phase_census
        ;;
    *) echo "usage: $0 [all|artifacts|ref|probe|validate|census]" >&2; exit 2 ;;
esac
