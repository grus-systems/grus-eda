#!/usr/bin/env bash
# Host-side generation of the placement cap-model golden:
# `grus-eda sta --parasitics placement --spef-out` on the placed DEF
# emits <design>.placement.ours.spef, and guide_caps.py extract pulls
# the per-net *D_NET caps into <design>.placement.model.caps.txt — the
# committed golden for the placement-parasitics cap-model unit tests
# (placement-rc-model; calibration record in docs/results/2026-12.md).
#
# Unlike the guide flow there is a single input — the placed DEF — so
# the ours SPEF and the model caps come from the same estimator run.
# write_spef pins its *DATE line and is deterministic, so a rerun is
# byte-identical.
#
# picorv32's placed DEF is gitignored — run
# tests/designs/picorv32/generate_ref.sh first to produce it (gcd's is
# committed). The picorv32 SPEF stays gitignored like
# picorv32.guide.ours.spef; its caps.txt is committed (< 1 MB).
#
# Usage: generate_placement_ours_spef.sh <design>   (designs: gcd, picorv32)
set -euo pipefail

DESIGN="${1:?usage: generate_placement_ours_spef.sh <design>}"
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
PDK_ROOT_DIR="${PDK_ROOT:-${HOME}/.ciel}"

D="${SCRIPT_DIR}/${DESIGN}"
for f in "${DESIGN}.placed.def" "${DESIGN}.sdc"; do
    if [ ! -f "${D}/${f}" ]; then
        echo "Error: missing ${D}/${f} (regenerate via tests/designs/${DESIGN}/generate_ref.sh)" >&2
        exit 1
    fi
done

PDK_LIB="${PDK_ROOT_DIR}/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
PDK_TLEF="${PDK_ROOT_DIR}/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef"
PDK_LEF="${PDK_ROOT_DIR}/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef"
for f in "${PDK_LIB}" "${PDK_TLEF}" "${PDK_LEF}"; do
    if [ ! -f "${f}" ]; then
        echo "Error: missing PDK file ${f} (set PDK_ROOT or install sky130A into ~/.ciel)" >&2
        exit 1
    fi
done

cd "${REPO_ROOT}"
cargo build --release -p grus-eda
GRUS="${REPO_ROOT}/target/release/grus-eda"

"${GRUS}" sta \
    --lib "${PDK_LIB}" --tlef "${PDK_TLEF}" --lef "${PDK_LEF}" \
    --def "${D}/${DESIGN}.placed.def" --sdc "${D}/${DESIGN}.sdc" \
    --parasitics placement \
    --spef-out "${D}/${DESIGN}.placement.ours.spef"

python3 "${SCRIPT_DIR}/guide_caps.py" extract \
    "${D}/${DESIGN}.placement.ours.spef" \
    "${D}/${DESIGN}.placement.model.caps.txt"

echo "wrote ${D}/${DESIGN}.placement.ours.spef and ${D}/${DESIGN}.placement.model.caps.txt"
