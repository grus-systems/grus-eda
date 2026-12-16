# sta-min-period-reference — fixture `tests/designs/sta_edge/min_period/`

New `sta_edge` case directory following the `min_pulse_width`/
`check_arcs` convention: hand-written DEF + SDCs + committed
`generate_ref.sh` + committed `*.reference.json` golden. CI's
`tests/designs/sta_edge/*/generate_ref.sh` loop regenerates and
`git diff --exit-code`s it, so the whole pipeline must be
deterministic inside the pinned image.

Committed files:

```
min_period.def            # hand-written DEF (below)
viol_unc.sdc              # period 0.6 + clock uncertainty 0.1
viol_nounc.sdc            # period 0.6, no clock uncertainty
viol_prop.sdc             # period 0.6 + uncertainty + set_propagated_clock
ideal.sdc                 # period 5.0 + uncertainty (nonviolating)
patch_min_period.py       # structural Liberty patcher (python3, stdlib)
generate_ref.sh           # self-containerizing generator
min_period.reference.json # committed golden (< 1 MB; ~16 runs x ~3 rows)
README.md                 # fixture doc: topology, synthetic values,
                          # scenarios, report-visibility limitation
```

Nothing else is committed: patched `.lib` copies, scratch reports, and
probe logs stay in `mktemp` dirs (the existing `SCRATCH_DIR` +
`trap rm -rf` convention).

## 1. `min_period.def` — topology

Header copied verbatim from `check_arcs.def`/`mpw.def` (VERSION 5.8,
DIVIDERCHAR, BUSBITCHARS, `unithd` rows, TRACKS). Small on purpose —
the spec warns that the pulse-width fixture's extra branches make row
attribution ambiguous; this DEF has exactly one instance per patched
cell so every `min_period` row maps to one library patch lane.

Components (5):

| inst | cell | role |
|---|---|---|
| `u_clkb` | `clkbuf_2` | `clk -> c1`; real clock-cell delay for the propagated scenario |
| `u_dbuf` | `buf_2` | `din -> d1` data buffer |
| `u_ff` | `dfxtp_1` | positive-edge flop — patch lane 1 (`pin ("CLK")`) |
| `u_dfr` | `dfrtn_1` | negative-edge flop — patch lane 2 (`pin ("CLK_N")`) |
| `u_lt` | `dlxtn_1` | latch — patch lane 3 (`pin ("GATE_N")`), ordering discriminator |

Ports: `clk`, `din` (INPUT), `y` (OUTPUT) — `+ LAYER met1 ( -70 -70 )
( 70 70 ) + PLACED` style, spread down the left edge like the siblings.

Nets:

```
- clk   ( PIN clk )  ( u_clkb A )                                    + USE SIGNAL ;
- c1    ( u_clkb X ) ( u_ff CLK ) ( u_dfr CLK_N ) ( u_lt GATE_N )    + USE SIGNAL ;
- din   ( PIN din )  ( u_dbuf A )                                    + USE SIGNAL ;
- d1    ( u_dbuf X ) ( u_ff D ) ( u_dfr D ) ( u_dfr RESET_B )
                     ( u_lt D )                                      + USE SIGNAL ;
- y     ( u_ff Q )   ( PIN y )                                       + USE SIGNAL ;
- qdfr  ( u_dfr Q )                                                 + USE SIGNAL ;
- qlt   ( u_lt Q )                                                  + USE SIGNAL ;
```

`qdfr`/`qlt` are single-pin dangling nets — the `check_arcs`
precedent (`qb1`/`qb2`). If the DEF reader or OpenSTA rejects a
single-pin net, leave `u_dfr/Q` and `u_lt/Q` out of the NETS list
entirely and record the choice in the fixture README + results entry.
`u_dfr/RESET_B` rides `d1` (same as `mpw.def`); it adds ordinary
recovery/removal endpoints that never enter the min-period row set.

Expected `min_period` row pins (one per patched cell, clock pin only):
`u_ff/CLK`, `u_dfr/CLK_N`, `u_lt/GATE_N` — at most 3 rows per run.

## 2. SDCs

Base shape = `min_pulse_width/viol.sdc` + `ideal.sdc` merged (same
latency/transition/I/O-delay skeleton); only the clock period,
uncertainty, and propagated flag differ.

- `viol_unc.sdc`: `create_clock -period 0.6`, `set_clock_latency 1.0`,
  `set_clock_latency -source 0.2`, `set_clock_transition 0.3`,
  `set_clock_uncertainty 0.1`, `set_input_delay 0.5 -clock core_clk
  [all_inputs -no_clocks]`, `set_output_delay 0.5 -clock core_clk
  [all_outputs]`, `set_input_transition 0.15 [all_inputs]`,
  `set_load 0.05 [all_outputs]`.
- `viol_nounc.sdc`: identical minus the `set_clock_uncertainty` line.
- `viol_prop.sdc`: `viol_unc.sdc` + `set_propagated_clock [get_clocks
  core_clk]` appended (clock path goes `clk -> u_clkb -> c1`, real
  `clkbuf_2` cell delay).
- `ideal.sdc`: same as `viol_unc.sdc` with `-period 5.0` (all synthetic
  requireds < 5.0 → every row MET → exercises the visibility
  limitation).

Period 0.6 is below every synthetic constraint value (min 0.8), so under
the `viol_*` SDCs every produced row violates and `-violators` yields
the full row set — the spec's "required values meant to be visible
must exceed the clock period" rule.

## 3. Patch variants — `patch_min_period.py`

Four deterministic variants, selected by `--variant`. Each patches the
three cells below; `attr` = pin-level `min_period : <v>;` inserted
into the pin block, `arcs` = `timing () { ... timing_type :
"minimum_period"; }` blocks appended in list order (library order).
Arc text shape (sky130 quoting style, matching the lib's own
`timing_type : "min_pulse_width"`):

```
timing () {
    related_output_pin : "Q";
    related_pin : "<PIN>";
    rise_constraint(scalar) { values("<v>"); }   // and/or fall_constraint(scalar)
    sim_opt : "runlvl=5 accurate=1";
    timing_type : "minimum_period";
    when : "<expr>";                              // optional
}
```

`related_output_pin` is `"Q"` for all three cells (`dfxtp_1`,
`dfrtn_1`, `dlxtn_1` all have `pin ("Q")`). `when` expressions use only
`D`/`!D` — `D` exists on all three cells, matching the gf180
`when : "D"`/`"!D"` form (no `sdf_cond`: that mechanism needs SDF
parameters and is out of scope).

| variant | cell/pin | attr `min_period` | arcs in library order |
|---|---|---|---|
| `main` | `dfxtp_1`/`CLK` | 1.000 | rise 0.950 `when:"!D"`; rise 0.900 `when:"D"` |
| | `dfrtn_1`/`CLK_N` | 1.100 | fall 1.300 `when:"D"`; fall 1.500 `when:"!D"` |
| | `dlxtn_1`/`GATE_N` | 2.000 | rise 2.950 `when:"!D"`; rise 2.900 `when:"D"`; rise 2.850 `when:"!D"` |
| `noattr` | same as `main` except `dfrtn_1` attr **absent** (fall arcs remain) | — | — |
| `both` | `dfxtp_1`/`CLK`: attr 1.000 kept, two rise arcs **replaced** by one arc carrying `rise_constraint(scalar) 0.900` + `fall_constraint(scalar) 0.800`, `when:"D"`; `dfrtn_1`/`dlxtn_1` same as `main` | | |
| `arcs` | all three attrs **absent**; arcs identical to `main` | — | — |

Rationale per acceptance item:

- `dfxtp_1` (main/noattr/arcs): contradictory larger pin-attr bait (1.000)
  distinct from both arc values; two conditional rise arcs whose
  first/last differ (0.950 vs 0.900) — ordering discriminator.
- `dfrtn_1` (main/both/arcs): attr 1.100 vs fall-arc values 1.300/
  1.500 — contradictory; `noattr` removes only this attr with the
  fall-only arcs remaining → measures row disappearance.
- `dlxtn_1`: three-arc ordering discriminator — values 2.950/2.900/
  2.850 make first, last, min, max, and middle all distinct so a wrong
  ordering rule cannot hide.
- `both`: single arc, rise 0.900 vs fall 0.800 vs attr 1.000 —
  four-way discrimination of rise/fall/attr and min/max composition rules.
- `arcs`: zero `min_period` attributes in the whole patched lib —
  isolates "arcs alone produce rows" from "attr creates the check".

All values are ≥0.7 ns, far above the 0.6 viol period and far enough
apart that `-digits 6` rounding cannot confuse them.

### `patch_min_period.py` requirements

- python3 stdlib only (container has Python 3.13.9; verified).
- Locate `cell ("sky130_fd_sc_hd__dfxtp_1")`, `("..._dfrtn_1")`,
  `("..._dlxtn_1")` and `pin ("CLK")`/`("CLK_N")`/`("GATE_N")` by
  brace-depth matching — **no fixed line numbers**. Exact
  `cell ("name")` matching is required: `edfxtp_1`, `sdfxtp_1`,
  `sedfxtp_1` etc. share prefixes.
- Insertion point: immediately before the pin block's closing brace
  (attributes are unordered in Liberty).
- Fail loudly (`sys.exit` + stderr message, nonzero status) if any
  expected cell/pin is absent or ambiguous, or if the insertion count
  differs from the spec (e.g., exactly one `dfxtp_1` cell, one `CLK`
  pin inside it).
- Deterministic: fixed variant table, fixed insertion text → patched
  lib bytes are a pure function of (input lib, variant).
- CLI: `--lib <path> --variant <name> --out <path>`; prints a one-line
  summary per patched pin (cell, pin, attr?, arc count).

## 4. `generate_ref.sh`

Clone the `min_pulse_width/generate_ref.sh` skeleton: header comment,
`SCRIPT_DIR`/`REPO_ROOT`/`CONTAINER_IMAGE`/`PDK_HOST_ROOT` preamble,
host→container self-re-exec (`/.dockerenv` guard, docker/mise-colima
fallback, `/work` + `/pdk` mounts), in-container `SCRATCH_DIR` +
`trap rm -rf`.

Inside the container:

1. For each variant `main noattr both arcs`:
   `python3 /work/tests/designs/sta_edge/min_period/patch_min_period.py
   --lib /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
   --variant $v --out $SCRATCH_DIR/lib_$v.lib`
2. For each variant × sdc (`viol_unc viol_nounc viol_prop ideal` —
   16 runs), one `openroad -no_init -no_splash` process:
   `read_liberty $SCRATCH_DIR/lib_$v.lib`, the two LEF reads, `read_def
   .../min_period.def`, `read_sdc .../$sdc.sdc`, then
   `report_check_types -min_period -violators -digits 6` and
   `report_check_types -min_period -digits 6` (worst-row form).
3. A `collect_min_period_json` Tcl proc regex-parses the table rows
   into JSON fragments — same collector style as
   `collect_pulse_width_json`, rows re-sorted `lsort -dictionary` by
   pin (report order is slack-sorted; golden is name-ordered).
4. Assemble `min_period.reference.json` in the fixture dir.

Row regex (report line shape
`u_ff/CLK    0.600000    0.900000   -0.300000 (VIOLATED)`):

```
^\s*(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+\((MET|VIOLATED)\)\s*$
```

→ `{pin, period_ns, min_period_ns, slack_ns, status}`. Header and
`----` separator lines cannot match. Values are emitted as the
report's own `%.6f` text (JSON numbers) — parse, never compute.

Tcl-on-stdin rule (AGENTS §7.3): the collector contains **no `!`** —
the `when:"!D"` literals live only inside the Python patcher/Liberty
text, never in Tcl.

### JSON schema

```jsonc
{
  "design": "sta_edge_min_period",
  "report_command": "report_check_types -min_period -violators -digits 6",
  "worst_command": "report_check_types -min_period -digits 6",
  "visibility": "report_check_types -min_period -violators prints only VIOLATED rows; the no-flag form prints only the worst-slack row. MET rows are not enumerable; nonviolating runs record worst_row only.",
  "patched_liberty": "sky130_fd_sc_hd__tt_025C_1v80.lib + synthetic minimum_period content via patch_min_period.py (scratch output, uncommitted)",
  "variants": {
    "main":   {"dfxtp_1/CLK": "attr 1.000 + rise arcs 0.950(!D),0.900(D)",
               "dfrtn_1/CLK_N": "attr 1.100 + fall arcs 1.300(D),1.500(!D)",
               "dlxtn_1/GATE_N": "attr 2.000 + rise arcs 2.950(!D),2.900(D),2.850(!D)"},
    "noattr": {"…": "main minus dfrtn_1 min_period attribute"},
    "both":   {"…": "dfxtp_1 arcs replaced by single both-table arc rise 0.900/fall 0.800"},
    "arcs":   {"…": "all min_period attributes absent; arcs as main"}
  },
  "runs": [
    {
      "name": "main/viol_unc",            // <variant>/<sdc-stem>
      "variant": "main",
      "sdc": "viol_unc.sdc",
      "clock_period_ns": 0.6,
      "clock_uncertainty_ns": 0.1,        // null when absent
      "propagated_clock": false,
      "rows": [                           // -violators table, name-sorted
        {"pin": "u_dfr/CLK_N", "period_ns": 0.6, "min_period_ns": 1.1,
         "slack_ns": -0.5, "status": "VIOLATED"}
      ],
      "worst_row": {"pin": "…", "…": "…"} // no-flag report's single row; null if table empty
    }
    // … 16 entries, fixed order: variant-major, sdc order
    //   viol_unc, viol_nounc, viol_prop, ideal
  ]
}
```

Scenario metadata (`clock_period_ns`, `clock_uncertainty_ns`,
`propagated_clock`) is emitted from the script's own SDC table — it
describes inputs, not measured values; every measured number
(`period_ns`, `min_period_ns`, `slack_ns`) is parsed report text.
Endpoint/WNS data is deliberately absent (spec: keep ordinary endpoint
data out; endpoint equivalence is covered elsewhere).

## 5. Exploratory expectations (NOT evidence)

From the planning-time scratch probe (`probe.md`; mpw.def, uncommitted
patched libs): expected committed rows under `viol_*` (period 0.6) —

| run | u_ff/CLK | u_dfr/CLK_N | u_lt/GATE_N |
|---|---|---|---|
| main | 0.900 | 1.100 | 2.900 |
| noattr | 0.900 | *(no row)* | 2.900 |
| both | 0.900 (rise table) | 1.100 | 2.900 |
| arcs | 0.900 | *(no row)* | 2.900 |

`ideal` runs: `-violators` table empty; `worst_row` = smallest-slack
row (`u_lt/GATE_N` expected, slack ≈ +2.1). If the committed run
diverges from this table, the committed numbers win — record the
divergence in `census.md` and the results entry, do not tune values to
match the probe.
