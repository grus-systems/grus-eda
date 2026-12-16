#!/usr/bin/env bash
# gf180mcuD tooling probe for grus-eda — measurement only.
#
# Answers four pre-registered questions (see
# kurena/tasks/pdk-gf180-scoping/design/overview.md):
#   Q1 can the pinned LibreLane/Ciel path obtain gf180mcuD?
#   Q2 which standard-cell library does it select by default?
#   Q3 can tests/designs/gcd/gcd.v be synthesized + floorplanned on it?
#   Q4 are the generated artifacts usable as follow-up probe inputs?
#
# Phases: env (tool/ciel census) -> flow (A1 LibreLane-auto-Ciel run,
# A2 explicit ciel fetch+enable fallback only on fetch/config failure)
# -> census (emit census.json). Run outputs live under runs/ (gitignored);
# census.json is the only committed result. No PDK data is committed.
#
# Usage: tests/designs/gf180mcu/probe.sh [all|env|flow|census]

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"

CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"
PIN="54435919abffb937387ec956209f9cf5fd2dfbee"

# If running on the host outside Docker, invoke this script inside the container
if [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    echo "==> Running gf180mcu probe inside container ${CONTAINER_IMAGE}..."
    # Prefer a native Docker daemon; fall back to the Colima route used on macOS.
    if docker info >/dev/null 2>&1; then
        docker_cmd="docker"
        route="native"
    else
        docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
        route="colima/mise"
    fi

    machine="$(sysctl -n machdep.cpu.brand_string 2>/dev/null || uname -m)"

    # A missing host PDK root would be created root-owned by the Docker
    # daemon on bind-mount, leaving the -u user unable to write the Ciel
    # store; create it as the invoking user first.
    mkdir -p "${PDK_HOST_ROOT}"

    # Run as the invoking user so generated files are owned by them, not root.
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
        bash /work/tests/designs/gf180mcu/probe.sh "${1:-all}"
    exit 0
fi

DESIGN_DIR="/work/tests/designs/gf180mcu"
RUNS="${DESIGN_DIR}/runs"
CENSUS="${RUNS}/census"
CIEL_DIR="${CENSUS}/ciel"
TOOLS_DIR="${CENSUS}/tools"
PDK_ROOT="/pdk"
VERSION_DIR="${PDK_ROOT}/ciel/gf180mcu/versions/${PIN}"
VARIANT_DIR="${VERSION_DIR}/gf180mcuD"

phase_env() {
    echo "==> phase env: tool + ciel census"
    mkdir -p "${TOOLS_DIR}" "${CIEL_DIR}"
    : > "${CENSUS}/tools.tsv"
    {
        echo "HOST_UNAME=${PROBE_HOST_UNAME:-$(uname -srm)}"
        echo "REPO_ROOT_HOST=${PROBE_REPO_ROOT_HOST:-${REPO_ROOT}}"
        echo "DOCKER_ROUTE=${PROBE_DOCKER_ROUTE:-unknown}"
        echo "CONTAINER_UNAME=$(uname -srm)"
        echo "MACHINE=${PROBE_MACHINE:-$(uname -m)}"
    } > "${CENSUS}/meta.env"

    record_tool() { # name version-command
        local name="$1" cmd="$2" path
        path="$(command -v "${name}" 2>/dev/null || true)"
        printf '%s\t%s\ttools/%s.txt\n' "${name}" "${path}" "${name}" >> "${CENSUS}/tools.tsv"
        bash -c "${cmd}" > "${TOOLS_DIR}/${name}.txt" 2>&1 || true
    }
    record_tool librelane "librelane --version"
    record_tool ciel "ciel --version"
    record_tool openroad "openroad -version"
    record_tool sta "sta -version"
    record_tool yosys "yosys -V"
    record_tool python3 "python3 --version"
    record_tool sha256sum "sha256sum --version | head -1"

    # magic needs a display even for -version; record the nix store path instead.
    local magic_path
    magic_path="$(command -v magic 2>/dev/null || true)"
    printf 'magic\t%s\ttools/magic.txt\n' "${magic_path}" >> "${CENSUS}/tools.tsv"
    {
        echo "path: ${magic_path:-none}"
        ls -la "${magic_path:-/nonexistent}" 2>/dev/null || true
        echo "version_from_path: $(echo "${magic_path}" | grep -oE 'magic-vlsi-[0-9]+\.[0-9]+\.[0-9]+' | head -1)"
        timeout 10 magic -dnull -version 2>&1 | head -3 || true
    } > "${TOOLS_DIR}/magic.txt"

    ciel ls-pdks > "${CIEL_DIR}/ls_pdks.json" 2>&1 || true
    ciel ls --pdk-family gf180mcu > "${CIEL_DIR}/ls_gf180mcu_pre.json" 2>&1 || true
    ciel output --pdk-family gf180mcu > "${CIEL_DIR}/output_gf180mcu_pre.txt" 2>&1 || true
    ciel ls-remote --pdk-family gf180mcu > "${CIEL_DIR}/ls_remote_gf180mcu.txt" 2>"${CIEL_DIR}/ls_remote_gf180mcu.err" || true

    local ll_root
    ll_root="$(python3 -c 'import librelane.common.misc as m; print(m.get_librelane_root())' 2>/dev/null || true)"
    if [ -n "${ll_root}" ] && [ -f "${ll_root}/pdk_hashes.yaml" ]; then
        # LibreLane ships pdk_hashes.yaml mode 444; remove the stale copy
        # first so a repeat env phase does not fail on the read-only file.
        rm -f "${CIEL_DIR}/pdk_hashes.yaml"
        cp "${ll_root}/pdk_hashes.yaml" "${CIEL_DIR}/pdk_hashes.yaml"
    fi
    df -k /pdk | tail -1 > "${CIEL_DIR}/df_pdk.txt" 2>/dev/null || true
}

snapshot_ciel() { # suffix -> ciel/ls_gf180mcu_<suffix>.json etc.
    local suffix="$1"
    ciel ls --pdk-family gf180mcu > "${CIEL_DIR}/ls_gf180mcu_${suffix}.json" 2>&1 || true
    ciel output --pdk-family gf180mcu > "${CIEL_DIR}/output_gf180mcu_${suffix}.txt" 2>&1 || true
}

phase_flow() {
    echo "==> phase flow: A1 LibreLane default Ciel path"
    # Drop every prior flow run dir and capture up front: when A1
    # succeeds the A2 branch never runs, so without this a stale
    # probe-a2 run/capture from an earlier invocation would leak into
    # census.json (stale decisive run + stale artifacts).
    rm -rf "${RUNS}/probe" "${RUNS}/probe-a2"
    rm -f "${RUNS}/probe.librelane.log" "${RUNS}/probe-a2.librelane.log" \
        "${CENSUS}/probe.command" "${CENSUS}/probe.exit" \
        "${CENSUS}/probe.runtime_s" \
        "${CENSUS}/probe-a2.command" "${CENSUS}/probe-a2.exit" \
        "${CENSUS}/probe-a2.runtime_s" "${CENSUS}/probe-a2.extra.json" \
        "${CENSUS}/a2.fetch.log" "${CENSUS}/a2.enable.log" \
        "${CIEL_DIR}/ls_gf180mcu_a1.json" "${CIEL_DIR}/output_gf180mcu_a1.txt" \
        "${CIEL_DIR}/ls_gf180mcu_a2.json" "${CIEL_DIR}/output_gf180mcu_a2.txt"
    local t0 rc rt cmd
    t0="$(date +%s)"
    mkdir -p "${RUNS}"
    cmd="librelane config.yaml --run-tag probe --pdk-root /pdk --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement"
    echo "${cmd}" > "${CENSUS}/probe.command"
    set +e
    (cd "${DESIGN_DIR}" && ${cmd}) > "${RUNS}/probe.librelane.log" 2>&1
    rc=$?
    set -e
    rt="$(($(date +%s) - t0))"
    echo "${rc}" > "${CENSUS}/probe.exit"
    echo "${rt}" > "${CENSUS}/probe.runtime_s"
    mkdir -p "${RUNS}/probe"
    cp "${RUNS}/probe.librelane.log" "${RUNS}/probe/librelane.log" 2>/dev/null || true
    echo "A1: exit=${rc} runtime=${rt}s log=${RUNS}/probe.librelane.log"
    snapshot_ciel a1

    local decision
    decision="$(python3 "${DESIGN_DIR}/emit_census.py" a2-gate "${rc}")"
    echo "A2 gate: ${decision}"
    if [[ "${decision}" != yes* ]]; then
        return 0
    fi

    echo "==> phase flow: A2 explicit ciel fetch + --manual-pdk"
    # Controlled library set: the PDK's own default SCL when resolvable,
    # else the documented gf180mcu candidate.
    local scl="gf180mcu_fd_sc_mcu7t5v0" cfg_tcl cand
    for cfg_tcl in "${VARIANT_DIR}/libs.tech/librelane/config.tcl" \
                   "${VARIANT_DIR}/libs.tech/openlane/config.tcl"; do
        if [ -f "${cfg_tcl}" ]; then
            cand="$(grep -E 'STD_CELL_LIBRARY' "${cfg_tcl}" | tail -1 | grep -oE '"[^"]+"' | tail -1 | tr -d '"' || true)"
            [ -n "${cand}" ] && scl="${cand}"
            break
        fi
    done
    echo "A2 scl requested: ${scl}"

    t0="$(date +%s)"
    local fetch_rc=0 enable_rc=0
    set +e
    ciel fetch "${PIN}" --pdk-family gf180mcu --pdk-root /pdk \
        -l default -l "${scl}" > "${CENSUS}/a2.fetch.log" 2>&1
    fetch_rc=$?
    if [ "${fetch_rc}" -eq 0 ]; then
        ciel enable "${PIN}" --pdk-family gf180mcu --pdk-root /pdk \
            > "${CENSUS}/a2.enable.log" 2>&1
        enable_rc=$?
    fi
    set -e
    local fetch_rt="$(($(date +%s) - t0))"
    echo "A2 fetch: rc=${fetch_rc} enable_rc=${enable_rc} runtime=${fetch_rt}s scl=${scl}"

    t0="$(date +%s)"
    rm -rf "${RUNS}/probe-a2"
    mkdir -p "${RUNS}/probe-a2"
    cmd="librelane config.yaml --run-tag probe-a2 --manual-pdk --pdk-root /pdk --pdk gf180mcuD --from Yosys.JsonHeader --to OpenROAD.DetailedPlacement"
    echo "${cmd}" > "${CENSUS}/probe-a2.command"
    set +e
    (cd "${DESIGN_DIR}" && ${cmd}) > "${RUNS}/probe-a2.librelane.log" 2>&1
    rc=$?
    set -e
    rt="$(($(date +%s) - t0))"
    echo "${rc}" > "${CENSUS}/probe-a2.exit"
    echo "${rt}" > "${CENSUS}/probe-a2.runtime_s"
    cp "${RUNS}/probe-a2.librelane.log" "${RUNS}/probe-a2/librelane.log" 2>/dev/null || true
    echo "A2 flow: exit=${rc} runtime=${rt}s log=${RUNS}/probe-a2.librelane.log"
    snapshot_ciel a2

    printf '{"scl_requested": "%s", "fetch_exit": %d, "enable_exit": %d, "fetch_runtime_s": %d}\n' \
        "${scl}" "${fetch_rc}" "${enable_rc}" "${fetch_rt}" > "${CENSUS}/probe-a2.extra.json"
}

phase_census() {
    echo "==> phase census: emit census.json"
    # Final ciel state snapshot (post = after whichever branches ran).
    snapshot_ciel post
    ciel path --pdk-family gf180mcu "${PIN}" > "${CIEL_DIR}/path_post.txt" 2>&1 || true
    if [ -f "${PDK_ROOT}/ciel/gf180mcu/current" ]; then
        cat "${PDK_ROOT}/ciel/gf180mcu/current" > "${CIEL_DIR}/current_post.txt"
    fi
    python3 "${DESIGN_DIR}/emit_census.py" census
}

PHASE="${1:-all}"
case "${PHASE}" in
    env)    phase_env ;;
    flow)   phase_flow ;;
    census) phase_census ;;
    all)    phase_env; phase_flow; phase_census ;;
    *) echo "usage: $0 [all|env|flow|census]" >&2; exit 2 ;;
esac
