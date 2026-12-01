#!/usr/bin/env bash
# Reference generation for the microbench `mbs` sequential-cone fixture.
# mbs isolates OpenSTA's cyclic-cone activity semantics: grounded sequential
# loops (xor/and feedback through dfxtp), a converged-to-zero cone, an
# autonomous toggle, a one-way dependent of a resolved loop, a mutual-xor
# loop, ungrounded Q->D loops, and a buf loop. The script runs one openroad
# process per session inside ghcr.io/librelane/librelane:3.0.16 and emits
# mbs.activity.reference.json: per-session {annotation split, per-pin
# "get_property <pin> activity" (density, P(1), source), report_power
# groups}. Every committed number is parsed from tool output — nothing is
# hand-typed.
#
# Sessions: s_none (no annotation — the regime the irdrop gate uses) and
# s_p40 (mbs_p40.sdc, period 40 ns — pins the f_clk clip and the f_clk/10
# input seed's period scaling). s_none's filtered stdout is committed as
# mbs.none.openroad.txt; s_p40's stdout stays in /tmp.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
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
        -w "/work/tests/designs/microbench" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/microbench/generate_seqcone_ref.sh
    exit 0
fi

cd /work/tests/designs/microbench

# 1. Common reads: tlef + lef + tt lib + mbs.def + mbs.sdc / mbs_p40.sdc.
cat > /tmp/mbs_reads.tcl <<'TCL'
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/microbench/mbs.def
read_sdc /work/tests/designs/microbench/mbs.sdc
TCL
cat > /tmp/mbs_reads40.tcl <<'TCL'
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def /work/tests/designs/microbench/mbs.def
read_sdc /work/tests/designs/microbench/mbs_p40.sdc
TCL

# Per-pin activity dump: `get_property <pin> activity` yields
# "<density/s> <P(1)> <source>" (same format as mba, measured 2026-11-19).
# Every cell pin is queried by name — object interpolation prints pointers.
cat > /tmp/mbs_dump.tcl <<'TCL'
report_activity_annotation
foreach p {clk a qg qa qt q3 q4 q5 qw qb} {
    puts "ACTP $p [get_property [get_port $p] activity]"
}
foreach p {u_f0/D u_f0/CLK u_f0/Q u_xg/A u_xg/B u_xg/X \
           u_f1/D u_f1/CLK u_f1/Q u_ag/A u_ag/B u_ag/X \
           u_f2/D u_f2/CLK u_f2/Q u_ti/A u_ti/Y \
           u_f3/D u_f3/CLK u_f3/Q u_xh/A u_xh/B u_xh/X \
           u_f4/D u_f4/CLK u_f4/Q u_x4/A u_x4/B u_x4/X \
           u_f5/D u_f5/CLK u_f5/Q u_x5/A u_x5/B u_x5/X \
           u_fw/D u_fw/CLK u_fw/Q u_fc/D u_fc/CLK u_fc/Q \
           u_fb/D u_fb/CLK u_fb/Q u_buf/A u_buf/X} {
    puts "ACTI $p [get_property [get_pin $p] activity]"
}
report_power -digits 6
TCL

# 2. Sessions — one openroad process each; stdout -> /tmp/out_<s>.txt.
run_session() {
    local name="$1" reads="$2"; shift 2
    {
        cat "$reads"
        printf '%s\n' "$@"
        cat /tmp/mbs_dump.tcl
    } > "/tmp/session_${name}.tcl"
    openroad -no_init -no_splash -exit "/tmp/session_${name}.tcl" \
        > "/tmp/out_${name}.txt" 2>&1
    echo "----- ${name} done"
}

run_session s_none /tmp/mbs_reads.tcl
run_session s_p40 /tmp/mbs_reads40.tcl

# s_none's stdout is committed FILTERED (INFO/WARNING/banner/blank dropped;
# not verbatim) as mbs.none.openroad.txt — same convention as mba.none.
grep -v '^\[INFO\|^\[WARNING\|^The NOWIREEXTENSIONATPIN\|^$' \
    /tmp/out_s_none.txt > /work/tests/designs/microbench/mbs.none.openroad.txt

# 3. Parse every session into mbs.activity.reference.json.
python3 - <<'PY'
import json
import re

ACT = re.compile(r"^ACT([PI]) (\S+) (\S+) (\S+) (\w+)")
ROW = re.compile(
    r"^\s*(Sequential|Combinational|Clock|Macro|Pad|Total)\s+"
    r"(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+(\S+%)\s*$"
)
SPLIT = re.compile(r"^([a-z_]+)\s+(\d+)\s*$")
SESSIONS = ["s_none", "s_p40"]

out = {"sessions": {}}
for s in SESSIONS:
    groups = {}
    annotation = {}
    activity = {}
    for line in open(f"/tmp/out_{s}.txt"):
        m = ACT.match(line)
        if m:
            activity[m.group(2)] = {
                "density": float(m.group(3)),
                "prob": float(m.group(4)),
                "source": m.group(5),
            }
            continue
        m = ROW.match(line)
        if m:
            name = "total" if m.group(1) == "Total" else m.group(1)
            groups[name] = {
                "internal_w": float(m.group(2)),
                "switching_w": float(m.group(3)),
                "leakage_w": float(m.group(4)),
                "total_w": float(m.group(5)),
            }
            continue
        m = SPLIT.match(line)
        if m and "Group" not in line:
            annotation[m.group(1)] = int(m.group(2))
    out["sessions"][s] = {
        "annotation": annotation,
        "activity": activity,
        "power_groups": groups,
    }

with open("/work/tests/designs/microbench/mbs.activity.reference.json", "w") as f:
    json.dump(out, f, indent=2, sort_keys=True)
    f.write("\n")
print("wrote mbs.activity.reference.json")
PY
