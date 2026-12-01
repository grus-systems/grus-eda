# sta-corner-sweep — real-corner validation

Acceptance requires ≥2 real sky130 corners with the aggregate table in
`docs/results.md`, each corner's numbers from a real `sta` run, and a
worst-corner summary. The local PDK (`~/.ciel/sky130A`, also `PDK_ROOT`)
ships 16 verified `sky130_fd_sc_hd` timing libs (R8, `docs/results.md`
2026-11-17); there is no separate hold-lib family, so hold typically reuses
the setup lib — the `lib_hold` override exists for flows that pair corners.

## Run

Design: `gcd` placed DEF + SDC (committed inputs, no generation step).
LEF/TLEF from the host PDK (the same files the container mounts at `/pdk`).

```bash
cargo build --release -p grus-eda
PDK=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd

cat > /tmp/gcd-corners.json <<'EOF'
{
  "corners": [
    { "name": "tt_025C_1v80", "lib": "<PDK>/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" },
    { "name": "ss_100C_1v60",  "lib": "<PDK>/lib/sky130_fd_sc_hd__ss_100C_1v60.lib" },
    { "name": "ff_100C_1v95",  "lib": "<PDK>/lib/sky130_fd_sc_hd__ff_100C_1v95.lib" }
  ]
}
EOF

./target/release/grus-eda sta-sweep \
    --corners /tmp/gcd-corners.json \
    --tlef  "$PDK/techlef/sky130_fd_sc_hd__nom.tlef" \
    --lef   "$PDK/lef/sky130_fd_sc_hd.lef" \
    --def   tests/designs/gcd/gcd.placed.def \
    --sdc   tests/designs/gcd/gcd.sdc \
    --json  /tmp/gcd-sweep.json
```

Corner choice rationale: `tt` (typical), `ss_100C_1v60` (slow — expected
setup-worst; it is the corner the committed `multicorner/sta_ss.tcl`
reference used), `ff_100C_1v95` (fast — expected hold-worst; matches
`multicorner/sta_ff.tcl`). Three corners exercise argmin on both sides.
The corner names/paths above are illustrative — the committed
`docs/results.md` entry must record the *exact* table file contents and
command actually run (AGENTS.md §7.1: reproduce as written).

## Sanity cross-check (cheap, do it)

For one corner, run plain `grus-eda sta` with the same lib and confirm the
sweep row's `wns_max_ns`/`tns_max_ns`/`wns_min_ns`/`tns_min_ns`/
violation counts/`endpoints` equal the `STA (...)` summary line — proves
the sweep composes the real run rather than a lookalike. Paste both
outputs' relevant lines into the results entry.

## Optional second entry (only if it stays small)

One heterogeneous run proving per-corner overrides end-to-end: same three
libs, but give `ff_100C_1v95` a `"spef": "tests/designs/gcd/gcd.routed.spef"`
(others inherit zero-wire) — or an `sdc` override. This demonstrates the
schema's override path on real files; label it clearly as a mechanics
demo (mixed parasitic models are not a signoff comparison). Skip if it
threatens the thin scope.

## `docs/results.md` entry contents

`### 2026-11-30 — sta-sweep: multi-corner WNS/TNS aggregation (gcd)`:

- Scope: what was built (subcommand, JSON table, aggregate JSON), and the
  explicit "what was not run" (no container/OpenSTA comparison needed —
  this is a QoL wrapper; per-corner correctness is inherited from the
  already-verified `sta` stage, R8).
- Method: exact command + full corner-table JSON (so the run reproduces
  as written).
- The stdout markdown table verbatim (per-corner WNS setup/hold, TNS,
  violation + endpoint counts, wall_ms) and the `worst:` line.
- The `sta` vs sweep-row cross-check numbers.
- Runtime note: `wall_ms` is per-corner wall time including loads;
  sequential, contended honestly.
- If the optional heterogeneous entry ran, its table too, labeled as a
  mechanics demo.
