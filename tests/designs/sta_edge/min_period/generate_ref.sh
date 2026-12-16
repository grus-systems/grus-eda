#!/usr/bin/env bash
# Reference generation for the sta_edge/min_period fixture: OpenSTA
# `report_check_types -min_period` rows on min_period.def under four
# patch variants x four clock scenarios. The Liberty input is the
# public sky130hd tt_025C_1v80 library structurally patched at
# generation time by patch_min_period.py (synthetic min_period
# attributes and minimum_period arcs; scratch output only — no PDK or
# patched-library content is committed). Each variant x scenario runs
# in its own OpenSTA process because read_sdc accumulates. The
# -violators table gives the full VIOLATED row set; the no-flag form
# gives only the worst-slack row (MET rows are not enumerable — see
# the fixture README). Every committed value is parsed report text.
# Runs inside ghcr.io/librelane/librelane:3.0.16.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../../.." && pwd)"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"

if [ ! -f /.dockerenv ] && [ ! -f /nix/var/nix/profiles/default/bin/openroad ]; then
    if docker info >/dev/null 2>&1; then
        docker_cmd="docker"
    else
        docker_cmd="mise exec docker-cli@latest colima@latest lima@latest -- docker"
    fi
    ${docker_cmd} run --rm \
        -u "$(id -u):$(id -g)" \
        -v "${REPO_ROOT}:/work" \
        -v "${PDK_HOST_ROOT}:/pdk" \
        -e PDK_ROOT=/pdk \
        -w "/work/tests/designs/sta_edge/min_period" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/sta_edge/min_period/generate_ref.sh
    exit 0
fi

# Per-run intermediates (patched libs, report text, per-run JSON) live
# in a scratch dir so a mid-run failure leaves no stale untracked
# files in the fixture dir.
SCRATCH_DIR="$(mktemp -d)"
trap 'rm -rf "$SCRATCH_DIR"' EXIT

LIB_PATH=/pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
LEF_TLEF=/pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
LEF=/pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
DEF_PATH=/work/tests/designs/sta_edge/min_period/min_period.def
SDC_DIR=/work/tests/designs/sta_edge/min_period

VARIANTS="main noattr both arcs"
# name|sdc file|clock period|uncertainty (null = absent)|propagated
SCENARIOS="viol_unc|viol_unc.sdc|0.6|0.1|false
viol_nounc|viol_nounc.sdc|0.6|null|false
viol_prop|viol_prop.sdc|0.6|0.1|true
ideal|ideal.sdc|5.0|0.1|false"

for v in $VARIANTS; do
    python3 "${SCRIPT_DIR}/patch_min_period.py" \
        --lib "$LIB_PATH" --variant "$v" --out "$SCRATCH_DIR/lib_$v.lib"
done

run_sta () {
    local variant="$1"
    local sdc_file="$2"
    local run_name="$3"
    local period="$4"
    local unc="$5"
    local prop="$6"
    local out_file="$7"
    # run_name is "<variant>/<sdc-stem>" — not filename-safe; the
    # scratch report files key on variant + sdc stem instead.
    local file_key="${variant}_${run_name##*/}"
    openroad -no_init -no_splash << EOF
# One row per report_check_types -min_period table line, sorted by pin
# (the report is slack-ordered; the golden is name-ordered).
proc collect_min_period_rows {path} {
    set f [open \$path r]
    set rows {}
    while {[gets \$f line] >= 0} {
        if {[regexp {^\s*(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+\((MET|VIOLATED)\)\s*\$} \$line -> pin period req slack status]} {
            lappend rows [list \$pin \$period \$req \$slack \$status]
        }
    }
    close \$f
    return [lsort -dictionary -index 0 \$rows]
}

proc min_period_row_json {r} {
    lassign \$r pin period req slack status
    return "{\"pin\": \"\$pin\", \"period_ns\": \$period, \"min_period_ns\": \$req, \"slack_ns\": \$slack, \"status\": \"\$status\"}"
}

proc min_period_rows_json {rows} {
    set entries {}
    foreach r \$rows {
        lappend entries "      [min_period_row_json \$r]"
    }
    return [join \$entries ",\n"]
}

read_liberty $SCRATCH_DIR/lib_${variant}.lib
read_lef $LEF_TLEF
read_lef $LEF
read_def $DEF_PATH
read_sdc $SDC_DIR/$sdc_file

report_check_types -min_period -violators -digits 6 > $SCRATCH_DIR/rows_${file_key}.txt
report_check_types -min_period -digits 6 > $SCRATCH_DIR/worst_${file_key}.txt
set rows [collect_min_period_rows $SCRATCH_DIR/rows_${file_key}.txt]
set worst [collect_min_period_rows $SCRATCH_DIR/worst_${file_key}.txt]
set worst_json "null"
if {[llength \$worst] > 0} {
    set worst_json [min_period_row_json [lindex \$worst 0]]
}
set rows_json [min_period_rows_json \$rows]

set fp [open "$SCRATCH_DIR/$out_file" "w"]
puts \$fp "{"
puts \$fp "      \"name\": \"${run_name}\","
puts \$fp "      \"variant\": \"${variant}\","
puts \$fp "      \"sdc\": \"${sdc_file}\","
puts \$fp "      \"clock_period_ns\": ${period},"
puts \$fp "      \"clock_uncertainty_ns\": ${unc},"
puts \$fp "      \"propagated_clock\": ${prop},"
puts \$fp "      \"rows\": \["
puts \$fp \$rows_json
puts \$fp "      \],"
puts \$fp "      \"worst_row\": \$worst_json"
puts \$fp "  }"
close \$fp
puts "Wrote $out_file"
exit
EOF
}

for v in $VARIANTS; do
    while IFS='|' read -r stem sdc period unc prop; do
        run_sta "$v" "$sdc" "${v}/${stem}" "$period" "$unc" "$prop" "run_${v}_${stem}.json"
    done <<< "$SCENARIOS"
done

{
    printf '{\n  "design": "sta_edge_min_period",\n'
    printf '  "report_command": "report_check_types -min_period -violators -digits 6",\n'
    printf '  "worst_command": "report_check_types -min_period -digits 6",\n'
    printf '  "visibility": "report_check_types -min_period -violators prints only VIOLATED rows; the no-flag form prints only the worst-slack row. MET rows are not enumerable; nonviolating runs record worst_row only.",\n'
    printf '  "patched_liberty": "sky130_fd_sc_hd__tt_025C_1v80.lib + synthetic minimum_period content via patch_min_period.py (scratch output, uncommitted)",\n'
    printf '  "variants": {\n'
    printf '    "main": {"dfxtp_1/CLK": "attr 0.700 + rise arcs 0.950(!D),0.900(D)", "dfrtn_1/CLK_N": "attr 1.100 + fall arcs 1.300(D),1.500(!D)", "dlxtn_1/GATE_N": "attr 2.000 + rise arcs 2.950(!D),2.900(D),2.850(!D)"},\n'
    printf '    "noattr": {"dfxtp_1/CLK": "as main", "dfrtn_1/CLK_N": "main minus min_period attribute (fall arcs remain)", "dlxtn_1/GATE_N": "as main"},\n'
    printf '    "both": {"dfxtp_1/CLK": "attr 0.700 + single arc rise 0.900 / fall 1.300 when:D", "dfrtn_1/CLK_N": "as main", "dlxtn_1/GATE_N": "as main"},\n'
    printf '    "arcs": {"dfxtp_1/CLK": "no attr; rise arcs as main", "dfrtn_1/CLK_N": "no attr; fall arcs as main", "dlxtn_1/GATE_N": "no attr; rise arcs as main"}\n'
    printf '  },\n'
    printf '  "runs": [\n'
    first=1
    for v in $VARIANTS; do
        while IFS='|' read -r stem sdc period unc prop; do
            if [ $first -eq 0 ]; then printf ',\n'; fi
            first=0
            cat "$SCRATCH_DIR/run_${v}_${stem}.json"
        done <<< "$SCENARIOS"
    done
    printf '\n  ]\n}\n'
} > min_period.reference.json
echo "Wrote min_period.reference.json"
