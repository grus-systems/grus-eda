#!/usr/bin/env bash
# Regenerate the latchscale STA-benchmark fixture family.
#
# Path A (landed 2026-11-30 — see tests/designs/README.md): yosys
# synthesis through LibreLane 3.0.16 up to Yosys.Synthesis, then our own
# `grus-eda floorplan` + `grus-eda place` for legalized placement. The
# DEFs are therefore "synthesized netlist + our placement", not an
# OpenROAD P&R artifact.
#
# Sizes (W lanes x D stages; cells ~= 2.2-2.3x W*D; optional 4th field
# is lanes-per-latchpipe-instance — see gen_top.py for why s4 needs it):
#   s1  64 x  8  -> ~1k cells    (committed DEF)
#   s2 128 x 16  -> ~5k cells    (gitignored, >1 MB)
#   s3 256 x 32  -> ~19k cells   (gitignored, regenerate)
#   s4 512 x 64  -> ~76k cells   (gitignored; inst_w=2 — a single
#                    512-lane latchpipe instance never leaves the yosys
#                    AST frontend)
#
# Usage: tests/designs/latchscale/generate.sh [s1|s2|s3|s4|all]
# Run from anywhere; docker/colima must be up for the synthesis leg.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${HERE}/../../.." && pwd)"
RUNS="${HERE}/runs"

CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"

# name WxD [inst_w]
SIZES="s1:64:8 s2:128:16 s3:256:32 s4:512:64:2"

BIN="${GRUS_EDA_BIN:-${REPO_ROOT}/target/release/grus-eda}"
if [ ! -x "${BIN}" ]; then
    BIN="${REPO_ROOT}/target/debug/grus-eda"
fi

PDK_LIB="${PDK_HOST_ROOT}/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
PDK_TLEF="${PDK_HOST_ROOT}/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef"
PDK_LEF="${PDK_HOST_ROOT}/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"

synth_size() { # name W D [inst_w]
    local name="$1" w="$2" d="$3" iw="${4:-$2}"
    local dir="${RUNS}/${name}"
    mkdir -p "${dir}"

    python3 "${HERE}/gen_top.py" "latchscale_${name}" "${w}" "${d}" "${iw}" \
        > "${dir}/latchscale_${name}.v"
    cat "${HERE}/latchpipe.v" "${dir}/latchscale_${name}.v" \
        > "${dir}/latchscale_${name}_all.v"
    cat > "${dir}/config.yaml" <<EOF
DESIGN_NAME: latchscale_${name}
VERILOG_FILES: dir::latchscale_${name}_all.v
CLOCK_PERIOD: 5.0
CLOCK_PORT: clk
PNR_SDC_FILE: dir::../../latchscale.sdc
SIGNOFF_SDC_FILE: dir::../../latchscale.sdc
EOF

    echo "==> ${name}: yosys synthesis (${w}x${d}) in ${CONTAINER_IMAGE}..."
    local tag="${name}-$(date +%Y%m%d%H%M%S)"
    docker run --rm \
        -u "$(id -u):$(id -g)" \
        -v "${REPO_ROOT}:/work" \
        -v "${PDK_HOST_ROOT}:/pdk" \
        -e PDK_ROOT=/pdk \
        -w "/work/tests/designs/latchscale/runs/${name}" \
        "${CONTAINER_IMAGE}" \
        librelane config.yaml \
            --run-tag "${tag}" \
            --manual-pdk --pdk-root /pdk --pdk sky130A -s sky130_fd_sc_hd \
            --from Yosys.JsonHeader --to Yosys.Synthesis

    local synth_dir="${RUNS}/${name}/runs/${tag}/02-yosys-synthesis"
    cp "${synth_dir}/latchscale_${name}.nl.v" \
        "${HERE}/latchscale_${name}.synth.v"
    cp "${synth_dir}/latchscale_${name}.nl.v.json" \
        "${HERE}/latchscale_${name}.synth.json"

    echo "==> ${name}: floorplan + place (host)..."
    "${BIN}" floorplan \
        --tlef "${PDK_TLEF}" --lef "${PDK_LEF}" --lib "${PDK_LIB}" \
        --json "${HERE}/latchscale_${name}.synth.json" \
        --out "${HERE}/latchscale_${name}.floorplan.def" \
        --utilization 0.60
    "${BIN}" place \
        --tlef "${PDK_TLEF}" --lef "${PDK_LEF}" \
        --def "${HERE}/latchscale_${name}.floorplan.def" \
        --out-def "${HERE}/latchscale_${name}.placed.def"
}

want="${1:-all}"
case "${want}" in
    all|s1|s2|s3|s4) ;;
    *) echo "usage: $0 [s1|s2|s3|s4|all]" >&2; exit 2 ;;
esac
for spec in ${SIZES}; do
    IFS=':' read -r name w d iw_extra <<<"${spec}"
    iw="${iw_extra:-${w}}"
    if [ "${want}" = "all" ] || [ "${want}" = "${name}" ]; then
        synth_size "${name}" "${w}" "${d}" "${iw}"
    fi
done
