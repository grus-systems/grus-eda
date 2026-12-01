#!/usr/bin/env bash
# Regenerates latch_parasitic.reference.pinned.json — grus-eda's own STA
# report re-shaped into the `latch_parasitic.reference.json` schema. This is
# the pinned-residual expected file for the latch-Q borrow-launch ticket
# (kurena/tasks/sta-borrow-event-prop): `reference.json` stays the OpenSTA
# golden and is never edited; the pinned file records what our tool reports
# today so strict comparisons keep guarding regressions. Lineage and the
# residual field list live in PINNED.md next to this script and in
# docs/results.md.
#
# Runs on the host with the release binary (the generate_cts_ours.sh
# precedent). Deterministic: write_def_full/STA are bit-stable, so a rerun
# reproduces the committed file byte-for-byte modulo JSON formatting.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../../.." && pwd)"
PDK_ROOT_DIR="${PDK_ROOT:-${HOME}/.ciel}"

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

SCRATCH_DIR="$(mktemp -d)"
trap 'rm -rf "${SCRATCH_DIR}"' EXIT

"${GRUS}" sta \
    --lib "${PDK_LIB}" --tlef "${PDK_TLEF}" --lef "${PDK_LEF}" \
    --def "${SCRIPT_DIR}/latch_parasitic.def" \
    --sdc "${SCRIPT_DIR}/propagated.sdc" \
    --json "${SCRATCH_DIR}/zero_wire.json"

"${GRUS}" sta \
    --lib "${PDK_LIB}" --tlef "${PDK_TLEF}" --lef "${PDK_LEF}" \
    --def "${SCRIPT_DIR}/latch_parasitic.def" \
    --sdc "${SCRIPT_DIR}/propagated.sdc" \
    --spef "${SCRIPT_DIR}/latch_parasitic.spef" \
    --json "${SCRATCH_DIR}/spef.json"

python3 - "${SCRATCH_DIR}" "${SCRIPT_DIR}/latch_parasitic.reference.pinned.json" <<'PYEOF'
import json
import sys

scratch, out_path = sys.argv[1], sys.argv[2]


def mode_block(path):
    r = json.load(open(path))
    return {
        "wns_max_ns": r["wns_max_ns"],
        "tns_max_ns": r["tns_max_ns"],
        "wns_min_ns": r["wns_min_ns"],
        "tns_min_ns": r["tns_min_ns"],
        "setup_violations": r["setup_violations"],
        "hold_violations": r["hold_violations"],
        "endpoints": [
            {
                "pin": e["pin"],
                "max_arr_ns": e["max_arr_ns"],
                "max_req_ns": e["max_req_ns"],
                "max_slack_ns": e["max_slack_ns"],
                "max_slew_ns": e["max_slew_ns"],
                "min_arr_ns": e["min_arr_ns"],
                "min_req_ns": e["min_req_ns"],
                "min_slack_ns": e["min_slack_ns"],
                "min_slew_ns": e["min_slew_ns"],
            }
            for e in r["endpoints"]
        ],
        "pulse_width": [
            {
                "pin": p["pin"],
                "edge": p["edge"],
                "required_ns": p["required_ns"],
                "actual_ns": p["actual_ns"],
                "slack_ns": p["slack_ns"],
            }
            for p in r["pulse_width_checks"]
        ],
    }


doc = {
    "design": "sta_edge_latch_parasitic",
    "zero_wire": mode_block(f"{scratch}/zero_wire.json"),
    "spef": mode_block(f"{scratch}/spef.json"),
}
with open(out_path, "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
print(f"wrote {out_path}")
PYEOF
