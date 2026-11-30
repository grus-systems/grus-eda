#!/bin/sh
# sta-scale-bench measurement driver: latchscale sizes x reps, one raw log
# plus a parsed summary table. Zero-wire STA leg only (SPEF is an optional
# separate leg, see design/measurement.md).
#
# Usage: sh kurena/tasks/sta-scale-bench/measure.sh [log-file]
#   Default log lands in tests/designs/latchscale/ next to the committed
#   evidence logs; pass an explicit path to override.
#   REPS=5            reps for s1-s3        (default 5)
#   REPS_S4=3         reps for s4           (default 3; set 1 for a single
#                     honest rep if one run exceeds ~10 min)
#   SIZES="s1 s2"     subset of sizes        (default "s1 s2 s3 s4")
#   BIN=path          grus-eda binary       (default target/release/grus-eda)
# Run from the repo root. Requires the latchscale placed DEFs
# (tests/designs/latchscale/generate.sh) and the host PDK at $PDK_ROOT.
set -u

REPS="${REPS:-5}"
REPS_S4="${REPS_S4:-3}"
SIZES="${SIZES:-s1 s2 s3 s4}"
OUT="${1:-tests/designs/latchscale/sta-scale-$(date +%Y%m%d-%H%M%S).log}"
BIN="${BIN:-target/release/grus-eda}"
PDK="${PDK_ROOT:-$HOME/.ciel}/sky130A/libs.ref/sky130_fd_sc_hd"
LIB="$PDK/lib/sky130_fd_sc_hd__tt_025C_1v80.lib"
TLEF="$PDK/techlef/sky130_fd_sc_hd__nom.tlef"
LEF="$PDK/lef/sky130_fd_sc_hd.lef"
D=tests/designs/latchscale

{
    echo "# sta-scale-bench measurement log"
    echo "# date: $(date -u +%Y-%m-%dT%H:%M:%SZ)"
    echo "# machine: $(sysctl -n machdep.cpu.brand_string) / $(sysctl -n hw.memsize) bytes / $(sw_vers -productVersion)"
    echo "# binary: $BIN ($($BIN --version 2>/dev/null || echo 'version n/a'))"
    echo "# git: $(git rev-parse HEAD 2>/dev/null) dirty=$(git status --porcelain 2>/dev/null | wc -l | tr -d ' ')"
    echo "# lib: $LIB"
    echo "# tlef: $TLEF"
    echo "# lef: $LEF"
    echo "# mode: zero-wire (no --parasitics/--spef), GRUS_PHASE_TIMING=1, /usr/bin/time -l, warm Liberty cache"
    echo "# reps: s1-s3=$REPS s4=$REPS_S4 sizes=$SIZES"
} >"$OUT"

for size in $SIZES; do
    def="$D/latchscale_${size}.placed.def"
    if [ ! -f "$def" ]; then
        echo "### MISSING $def — run tests/designs/latchscale/generate.sh $size" >>"$OUT"
        continue
    fi
    n=$REPS
    [ "$size" = "s4" ] && n=$REPS_S4
    for rep in $(seq 1 "$n"); do
        {
            echo "### cell=sta.zerowire.$size rep=$rep"
            GRUS_PHASE_TIMING=1 /usr/bin/time -l "$BIN" sta \
                --lib "$LIB" --tlef "$TLEF" --lef "$LEF" \
                --def "$def" --sdc "$D/latchscale.sdc"
            echo "### end cell=sta.zerowire.$size rep=$rep status=$?"
        } >>"$OUT" 2>&1
    done
done

echo "wrote $OUT"

# Parsed summary: per rep, wall (time -l real), peak RSS, sta elapsed,
# endpoints, and the phase shares that matter for the scaling fit.
python3 - "$OUT" <<'PYEOF'
import re, sys, statistics

log = open(sys.argv[1]).read()
blocks = re.split(r"^### cell=(\S+) rep=(\d+)\n", log, flags=re.M)
# blocks[0] = header; then (cell, rep, body) triples
rows = []
for i in range(1, len(blocks) - 2, 3):
    cell, rep, body = blocks[i], int(blocks[i + 1]), blocks[i + 2]
    m = re.search(r"STA \(zero wire\): endpoints=(\d+).*?elapsed=([\d.]+)ms", body)
    t = re.search(r"^\s*([\d.]+) real\s", body, flags=re.M)
    rss = re.search(r"^\s*(\d+)\s+maximum resident set size", body, flags=re.M)
    phases = {name: float(ms) for name, ms, _cnt in
              re.findall(r"^phase (\S+)\s+([\d.]+) ms\s+x(\d+)", body, flags=re.M)}
    if not (m and t and rss):
        continue
    rows.append(dict(
        cell=cell, rep=rep,
        endpoints=int(m.group(1)), sta_ms=float(m.group(2)),
        wall_s=float(t.group(1)), rss_mb=int(rss.group(1)) / 1e6,
        phases=phases,
    ))

by_cell = {}
for r in rows:
    by_cell.setdefault(r["cell"], []).append(r)

keys = ["sta.load.liberty", "sta.load.lef", "sta.load.def", "sta.load.sdc",
        "sta.prepare.loads", "sta.prepare.pi_models", "sta.prepare.wire_delays",
        "sta.prepare.graph", "sta.prepare.levels", "sta.prepare.ports",
        "sta.prepare.clock.parity", "sta.prepare.clock.slew",
        "sta.prepare.clock.walk", "sta.prepare.clock.seed",
        "sta.prepare.launch", "sta.eval.seeds", "sta.eval.walk",
        "sta.eval.endpoints", "sta.slew.seeds", "sta.slew.walk",
        "sta.assemble"]
print(f"{'cell':28} {'rep':>3} {'endpoints':>9} {'sta_ms':>9} {'wall_s':>7} {'rss_MB':>8} " +
      " ".join(f"{k.split('.')[-1]:>12}" for k in keys))
for cell, rs in by_cell.items():
    for r in rs:
        ph = " ".join(f"{r['phases'].get(k, 0.0):12.2f}" for k in keys)
        print(f"{cell:28} {r['rep']:>3} {r['endpoints']:>9} {r['sta_ms']:>9.2f} "
              f"{r['wall_s']:>7.2f} {r['rss_mb']:>8.1f} {ph}")
    walls = [r["wall_s"] for r in rs]
    rss = [r["rss_mb"] for r in rs]
    ep = rs[0]["endpoints"]
    # median phase shares across reps, for the scaling-law fit
    med = {k: statistics.median(r["phases"].get(k, 0.0) for r in rs)
           for k in keys}
    top = sorted(med.items(), key=lambda kv: -kv[1])[:6]
    print(f"{'  median':28} {'':>3} {ep:>9} {'':>9} {statistics.median(walls):>7.2f} "
          f"{statistics.median(rss):>8.1f}  (min {min(walls):.2f} max {max(walls):.2f})")
    print(f"{'  top phases':28} {'':>3} {'':>9} {'':>9} {'':>9} {'':>9} " +
          "  ".join(f"{k}={v:.1f}ms" for k, v in top))
PYEOF
