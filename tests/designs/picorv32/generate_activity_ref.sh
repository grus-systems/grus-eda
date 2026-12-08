#!/usr/bin/env bash
# Reference generation for the picorv32 per-pin activity golden
# (n7-activity-golden). Runs pico_act_probe_pins.tcl — which reads the
# committed deterministic pin manifest pico_act_pins.tsv — inside
# ghcr.io/librelane/librelane:3.0.16 on picorv32.placed.def +
# picorv32.sdc, twice, and emits picorv32.activity.reference.json:
# {"sessions": {"default": {"activity": {<pin>: {density, prob,
# source}}}}} — the microbench golden schema with a single default
# (unannotated) session. Every committed number is parsed from tool
# output — nothing is hand-typed.
#
# Regenerate: bash tests/designs/picorv32/generate_activity_ref.sh
# (requires Colima/docker, the ~/.ciel PDK, and picorv32.placed.def
# from tests/designs/picorv32/generate_ref.sh; ~1-2 min — the
# DEF/LEF/lib parse dominates).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
CONTAINER_IMAGE="ghcr.io/librelane/librelane:3.0.16"
PDK_HOST_ROOT="${PDK_ROOT:-${HOME}/.ciel}"

if [ ! -d "${PDK_HOST_ROOT}/sky130A" ]; then
    echo "Error: sky130A PDK not found at ${PDK_HOST_ROOT}/sky130A." >&2
    echo "Please ensure Ciel/Volare sky130A is installed in ~/.ciel or set PDK_ROOT." >&2
    exit 1
fi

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
        -w "/work" \
        "${CONTAINER_IMAGE}" \
        bash /work/tests/designs/picorv32/generate_activity_ref.sh
    exit 0
fi

cd /work

for f in tests/designs/picorv32/picorv32.placed.def \
         tests/designs/picorv32/picorv32.sdc \
         tests/designs/picorv32/pico_act_pins.tsv \
         tests/designs/picorv32/pico_act_probe_pins.tcl; do
    if [ ! -f "$f" ]; then
        echo "generate_activity_ref.sh: missing $f" >&2
        if [ "$f" = "tests/designs/picorv32/picorv32.placed.def" ]; then
            echo "generate_activity_ref.sh: run tests/designs/picorv32/generate_ref.sh first" >&2
        fi
        exit 1
    fi
done

# 1. Probe twice — the determinism gate compares the ACT rows (the
#    container image has no cmp/diff; python3 does the compare).
for run in 1 2; do
    openroad -no_init -no_splash -exit \
        /work/tests/designs/picorv32/pico_act_probe_pins.tcl \
        > "/tmp/n7ag-probe-${run}.txt" 2>&1
done

# 2. Parse run 1 into the golden JSON. Assertions before writing:
#    zero ERROR rows, pin set == manifest column-1 set exactly, every
#    density/prob a finite float, and the two probe runs' ACT rows
#    byte-identical.
python3 - <<'PY'
import json
import math
import re
import sys

ACT = re.compile(r"^ACT (\S+) (\S+) (\S+) (\S+)$")
ACT_ERR = re.compile(r"^ACT (\S+) ERROR(?:\s+(.*))?$")


def act_lines(path):
    return [l for l in open(path).read().splitlines() if l.startswith("ACT ")]


run1, run2 = act_lines("/tmp/n7ag-probe-1.txt"), act_lines("/tmp/n7ag-probe-2.txt")
if run1 != run2:
    for a, b in zip(run1, run2):
        if a != b:
            print(f"probe run diff: {a!r} vs {b!r}", file=sys.stderr)
            break
    if len(run1) != len(run2):
        print(f"probe run diff: {len(run1)} vs {len(run2)} ACT rows", file=sys.stderr)
    sys.exit("probe output differs between runs")
print(f"probe determinism: two runs identical ({len(run1)} ACT rows)")

manifest_pins = []
for line in open("/work/tests/designs/picorv32/pico_act_pins.tsv"):
    line = line.rstrip("\n")
    if not line or line.startswith("#") or line.startswith("pin\t"):
        continue
    manifest_pins.append(line.split("\t")[0])

activity = {}
errors = []
for line in run1:
    me = ACT_ERR.match(line)
    if me:
        errors.append((me.group(1), me.group(2) or "ERROR"))
        continue
    m = ACT.match(line)
    if not m:
        if line.startswith("ACT "):
            errors.append((line, "unparseable ACT row"))
        continue
    pin, d, p, src = m.group(1), m.group(2), m.group(3), m.group(4)
    try:
        density, prob = float(d), float(p)
    except ValueError:
        errors.append((pin, f"unparseable: {d} {p}"))
        continue
    if not (math.isfinite(density) and math.isfinite(prob)):
        errors.append((pin, f"non-finite: {density} {prob}"))
        continue
    activity[pin] = {"density": density, "prob": prob, "source": src}

if errors:
    for pin, msg in errors:
        print(f"ERROR row: {pin} {msg}", file=sys.stderr)
    sys.exit("probe emitted ERROR/unparseable rows")

got = set(activity)
want = set(manifest_pins)
if got != want:
    print(f"pin set mismatch: missing={sorted(want-got)[:5]} "
          f"extra={sorted(got-want)[:5]} "
          f"(missing {len(want-got)}, extra {len(got-want)})", file=sys.stderr)
    sys.exit("golden pin set != manifest pin set")
if len(activity) != len(manifest_pins):
    sys.exit("duplicate pins in probe output")

out = {"sessions": {"default": {"activity": activity}}}
with open("/work/tests/designs/picorv32/picorv32.activity.reference.json", "w") as f:
    json.dump(out, f, indent=2, sort_keys=True)
    f.write("\n")
print(f"wrote picorv32.activity.reference.json ({len(activity)} pins)")
PY
