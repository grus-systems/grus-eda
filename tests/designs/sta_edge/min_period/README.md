# sta_edge/min_period — Liberty `minimum_period` reference fixture

Measurement-only fixture for Liberty `minimum_period` semantics:
synthetic `min_period` pin attributes and `timing_type :
"minimum_period"` arcs are patched into the public sky130hd
`tt_025C_1v80` library at generation time, and OpenSTA
`report_check_types -min_period` rows are committed as
`min_period.reference.json`. This is reference evidence for a later
production STA ticket — grus-eda does **not** evaluate
`minimum_period` yet, and nothing here claims support.

## Topology (`min_period.def`)

Hand-written DEF, `sky130_fd_sc_hd` cells only, 5 components / 3 ports
/ 7 nets:

| inst | cell | role |
|---|---|---|
| `u_clkb` | `clkbuf_2` | `clk -> c1`; real clock-cell delay for the propagated-clock scenario |
| `u_dbuf` | `buf_2` | `din -> d1` data buffer (ordinary I/O timing only) |
| `u_ff` | `dfxtp_1` | positive-edge flop — patch lane 1 (`pin ("CLK")`) |
| `u_dfr` | `dfrtn_1` | negative-edge flop — patch lane 2 (`pin ("CLK_N")`) |
| `u_lt` | `dlxtn_1` | latch — patch lane 3 (`pin ("GATE_N")`), three-arc ordering discriminator |

Clock net `c1` fans out to the three patched pins; `d1` feeds `u_ff/D`,
`u_dfr/D`, `u_dfr/RESET_B` (same shape as `min_pulse_width/mpw.def`),
`u_lt/D`; `y` is `u_ff/Q` plus the `y` output port. `qdfr` (`u_dfr/Q`)
and `qlt` (`u_lt/Q`) are single-pin dangling nets, the `check_arcs`
`qb1`/`qb2` precedent — OpenSTA and the DEF reader accept them.

Expected `min_period` row pins (clock pin only, one per patched cell):
`u_ff/CLK`, `u_dfr/CLK_N`, `u_lt/GATE_N` — at most 3 rows per run.

## Synthetic values (single source of truth)

All values are synthetic, chosen far enough apart (>0.15 ns) that
`-digits 6` rounding cannot hide a precedence rule, and all above the
0.6 ns violating period so every produced row is VIOLATED under the
`viol_*` SDCs.

`attr` = pin-level `min_period : <v>;` inserted into the pin block;
`arcs` = `timing () { ... timing_type : "minimum_period"; }` blocks
appended in library order. `when` uses only `D`/`!D` (present on all
three cells; the gf180 `sdf_cond` mechanism is out of scope).

| variant | cell/pin | attr | arcs in library order |
|---|---|---|---|
| `main` | `dfxtp_1`/`CLK` | 0.700 | rise 0.950 `when:"!D"`; rise 0.900 `when:"D"` |
| | `dfrtn_1`/`CLK_N` | 1.100 | fall 1.300 `when:"D"`; fall 1.500 `when:"!D"` |
| | `dlxtn_1`/`GATE_N` | 2.000 | rise 2.950 `when:"!D"`; rise 2.900 `when:"D"`; rise 2.850 `when:"!D"` |
| `noattr` | same as `main` except `dfrtn_1` attr **absent** (fall arcs remain) | — | — |
| `both` | `dfxtp_1`/`CLK`: attr 0.700 kept, two rise arcs **replaced** by one arc carrying `rise_constraint(scalar) 0.900` + `fall_constraint(scalar) 1.300`, `when:"D"`; `dfrtn_1`/`dlxtn_1` same as `main` | | |
| `arcs` | all three attrs **absent**; arcs identical to `main` | — | — |

Each arc text shape (sky130 quoting style):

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

## Scenarios (`*.sdc`)

Same latency/transition/I/O-delay skeleton as `min_pulse_width`;
only clock period, uncertainty, and the propagated flag differ.

| sdc | period | uncertainty | propagated | isolates |
|---|---|---|---|---|
| `viol_unc.sdc` | 0.6 | 0.1 | no | violating clock + uncertainty |
| `viol_nounc.sdc` | 0.6 | — | no | same period without uncertainty |
| `viol_prop.sdc` | 0.6 | 0.1 | yes (`set_propagated_clock`) | real `clkbuf_2` delay in the clock path |
| `ideal.sdc` | 5.0 | 0.1 | no | nonviolating: every row MET |

## Report-visibility limitation

`report_check_types -min_period -violators` prints **only VIOLATED
rows**; the no-flag form prints **only the single worst-slack row**.
There is no flag that enumerates MET rows. Consequences baked into the
golden:

- `viol_*` runs carry the full row set in `rows` (all synthetic
  requireds exceed the 0.6 ns period → every produced row violates).
- `ideal` runs have an empty `rows` array; `worst_row` records the
  worst-slack row (`u_lt/GATE_N`, slack +2.1 ns) as the only visible
  evidence. MET rows other than the worst are not enumerable.

## Provenance

- Base cells/netlist: hand-written in this repository on public
  `sky130_fd_sc_hd` (`dfxtp_1`, `dfrtn_1`, `dlxtn_1`, `clkbuf_2`,
  `buf_2`).
- Liberty input: the public sky130hd `tt_025C_1v80` library from the
  host PDK root (`~/.ciel`, mounted `/pdk` in the container).
- Liberty transformation: **synthetic**, applied at generation time by
  the committed `patch_min_period.py` (brace-matched cell/pin lookup,
  no fixed line numbers, loud failure on missing/ambiguous targets).
  Patched copies live only in a `mktemp` scratch dir — **no PDK data
  and no patched-library content is committed**.
- Golden: `min_period.reference.json` emitted by the committed
  `generate_ref.sh` from OpenSTA `report_check_types -min_period`
  output inside `ghcr.io/librelane/librelane:3.0.16`. Every measured
  value (`period_ns`, `min_period_ns`, `slack_ns`) is parsed report
  text at `-digits 6`; scenario metadata (`clock_period_ns`,
  `clock_uncertainty_ns`, `propagated_clock`) describes the SDC
  inputs, not measured values.

## Reproduction

```
bash tests/designs/sta_edge/min_period/generate_ref.sh
```

self-containerizes into the pinned image (docker/colima fallback like
the sibling fixtures). Verified 2026-12-16 on this host: rerun of the
exact committed script reproduced `min_period.reference.json`
byte-for-byte — `git diff --exit-code --
tests/designs/sta_edge/min_period/` clean and `git status --porcelain`
empty for the fixture dir after regeneration (the same check CI's
sta_edge loop performs). Runtime ≈ 5 s for all 16 runs.
