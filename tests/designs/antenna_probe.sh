#!/usr/bin/env bash
# Minimal OpenROAD `check_antennas -verbose` probe for one DEF —
# the generate_drc_ref.sh step-A idiom reduced to the antenna leg:
# read tlef + cell lef + the DEF, command-surface probes,
# `check_antennas -verbose` with a bare fallback, DRC-ANT-RESULT
# markers. No write_def, no Magic, no DRT regen.
#
# The transcript is deterministic: it carries the DEF sha256
# (`DRC-ANT-DEF-SHA`) but no wall-clock fields, so two runs on the
# same DEF are `cmp`-clean. Wall time is reported on stderr only.
#
# Usage: antenna_probe.sh <def-repo-rel-path> <log-repo-rel-path>
#   e.g. antenna_probe.sh tests/designs/picorv32/picorv32.routed.def \
#            tests/designs/picorv32/runs/drc-antenna-attrib/antenna.or.run1.log
# Paths are repo-relative; the log's parent directory is created.
# Runs inside ghcr.io/librelane/librelane:3.0.16 via Docker/Colima
# when not already in-container.
set -euo pipefail

DEF_REL="${1:?usage: antenna_probe.sh <def-repo-rel-path> <log-repo-rel-path>}"
LOG_REL="${2:?usage: antenna_probe.sh <def-repo-rel-path> <log-repo-rel-path>}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"

case "${DEF_REL}" in
    /*|*..*) echo "Error: DEF path must be a repo-relative path without '..': ${DEF_REL}" >&2; exit 1 ;;
esac
case "${LOG_REL}" in
    /*|*..*) echo "Error: log path must be a repo-relative path without '..': ${LOG_REL}" >&2; exit 1 ;;
esac
if [ ! -f "${REPO_ROOT}/${DEF_REL}" ]; then
    echo "Error: missing DEF ${REPO_ROOT}/${DEF_REL}" >&2
    exit 1
fi
if [ ! -d "${PDK_HOST_ROOT}/sky130A" ]; then
    echo "Error: sky130A PDK not found at ${PDK_HOST_ROOT}/sky130A." >&2
    exit 1
fi

if [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    if docker info >/dev/null 2>&1; then
        docker_cmd="docker"
    else
        docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
    fi
    IMAGE_ID="$(${docker_cmd} image inspect --format '{{.Id}}' "${CONTAINER_IMAGE}")"
    ${docker_cmd} run --rm \
        -u "$(id -u):$(id -g)" \
        -v "${REPO_ROOT}:/work" \
        -v "${PDK_HOST_ROOT}:/pdk" \
        -e PDK_ROOT=/pdk \
        -e ANT_DEF_REL="${DEF_REL}" \
        -e ANT_LOG_REL="${LOG_REL}" \
        -e ANT_IMAGE_ID="${IMAGE_ID}" \
        -w "/work" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/antenna_probe.sh "${DEF_REL}" "${LOG_REL}"
    exit 0
fi

# In-container paths are /work/<repo-rel>; a native (nix) openroad on
# the host sees the real repo root instead.
if [ -f /.dockerenv ]; then
    ROOT_PREFIX=/work
else
    ROOT_PREFIX="${REPO_ROOT}"
fi
DEF_ABS="${ROOT_PREFIX}/${DEF_REL}"
LOG_ABS="${ROOT_PREFIX}/${LOG_REL}"
mkdir -p "$(dirname "${LOG_ABS}")"

# Tcl on stdin: `!` is history expansion (write `== 0`) and `\` does not
# continue long lines — every Tcl command below is one physical line.
# Transcript echoes can contain marker text inside `puts` commands, so
# every parser regex anchors at `^` — markers are `DRC-`.
SECONDS=0
DEF_SHA="$(python3 -c 'import hashlib,sys; print(hashlib.sha256(open(sys.argv[1],"rb").read()).hexdigest())' "${DEF_ABS}")"
export ANT_DEF_REL="${DEF_REL}"
export ANT_DEF_ABS="${DEF_ABS}"
export ANT_DEF_SHA="${DEF_SHA}"
export ANT_IMAGE_ID="${ANT_IMAGE_ID:-local}"
openroad -no_init -no_splash 2>&1 << 'EOF' | tee "${LOG_ABS}"
puts "DRC-ANT-DEF ${env(ANT_DEF_REL)}"
puts "DRC-ANT-DEF-SHA $env(ANT_DEF_SHA)"
puts "DRC-ANT-IMAGE $env(ANT_IMAGE_ID)"
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def $env(ANT_DEF_ABS)
puts "DRC-ANT-READDEF-OK"
puts "DRC-ANT-SURFACE [info commands *antenna*]"
if {[llength [info commands check_antennas]] == 0} {
    puts "DRC-FATAL missing command: check_antennas"
    exit 1
}
set acode [catch {check_antennas -verbose} ares]
puts "DRC-ANT-RESULT code=$acode result=$ares"
if {$acode != 0} {
    set bcode [catch {check_antennas} bres]
    puts "DRC-ANT-RESULT-BARE code=$bcode result=$bres"
}
exit
EOF
T_ANT=$SECONDS

if grep -q "^DRC-FATAL" "${LOG_ABS}"; then
    echo "Error: antenna probe reported DRC-FATAL (see ${LOG_ABS})." >&2
    exit 1
fi
echo "antenna_probe: ${DEF_REL} -> ${LOG_REL} wall=${T_ANT}s sha256_16=${DEF_SHA:0:16}" >&2
