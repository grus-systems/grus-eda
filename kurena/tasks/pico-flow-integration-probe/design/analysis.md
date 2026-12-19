# pico-flow-integration-probe — Analysis design

Both routed DEFs (`route-ours/picorv32.drt.ours.def`,
`chain-ref/picorv32.drt.ref.def`) are scored on **one
identical analysis-only Tcl pair** — the gf180
two-process structure, adapted to sky130 paths. Two
clean `openroad` processes per leg because one process
segfaults inside OpenSTA after `extract_parasitics`
(gf180 finding; kept).

Per leg dir (`analyze/ours/`, `analyze/ref/`):

- staged byte-copy `picorv32.routed.def` — identical
  basename on both legs (gf180 discipline).
- `analyze_a.tcl` / `analyze_b.tcl` — **textually
  identical between legs except the DEF path token**
  (`@DEF@`); the emitter/shell asserts this by diffing
  the two generated files with the path line masked.
- `openroad_analyze_a.{command,exit,runtime_s,log,tcl}`,
  `openroad_analyze_b.{...}` — same capture set.
- `stages.json` parsed from `ANALYZE-BEFORE`/`ANALYZE-TIME`
  markers (marker names reused verbatim from
  `emit_cts_quality_probe`'s `RE_ANALYZE_*`).

## Shared prelude (both Tcl files)

```tcl
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/.../analyze/<leg>/picorv32.routed.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_wire_rc  -layer met2
```

- `picorv32.cts.sdc` (propagated clock) — the
  post-CTS constraint, consistent with every other
  probe stage.
- `set_wire_rc -layer met2` — the picorv32
  placement-estimate convention (generate_cts_ref.sh
  step C, check_guide_readback.sh).

## analyze_a — placement-estimate parasitics surface

```tcl
estimate_parasitics -placement
# metrics block (identical text in both files):
report_clock_skew -setup -digits 6
worst_clock_skew -setup
set_propagated_clock [get_clocks core_clk]
# per-clock-pin arrival_min/avg/max + slew_min/max over
#   all_registers is_clock pins (generate_cts_ref step C
#   shape — feeds the clock_pin census)
# sta::worst_slack / total_negative_slack, -max and -min
#   (setup + hold)
catch {check_placement} msg
puts "CHECK_PLACEMENT: $msg"
```

Produces `analysis.{leg}.placement_surface`:

- skew setup/hold (worst + per-endpoint stats the
  parser extracts), latency min/max, WNS/TNS
  setup/hold.
- `check_placement` verdict on the *routed* DEF —
  evidence about whether routing preserved legality.

## analyze_b — routed (OpenRCX) parasitics surface

```tcl
define_process_corner -ext_model_index 0 X
extract_parasitics -ext_model_file \
  /pdk/sky130A/libs.tech/openlane/rules.openrcx.sky130A.nom.calibre \
  -lef_res
write_spef /work/.../analyze/<leg>/picorv32.routed.spef
read_spef  /work/.../analyze/<leg>/picorv32.routed.spef
# identical metrics block (suffix _routed)
# instance census:
#   def_components / def_signal_nets (from the DEF)
#   clock_net_hpwl — HPWL over nets whose driver/sink
#     master matches the clock-cell family rule
#   clock_cell_instances — instances whose master name
#     matches the family rule below
```

- RCX rules file = the committed sky130
  `rules.openrcx.sky130A.nom.calibre` (note `.calibre`
  suffix — unlike gf180's `.nom`); stamped in
  artifacts, path recorded in the leg record.
- `write_spef` + `read_spef` round-trip is kept even
  though nothing downstream consumes the SPEF — it
  proves the extraction is complete and gives the leg a
  concrete routed-parasitics artifact (gitignored,
  ~MBs, under `runs/`).

### Clock-cell family rule (census, documented verbatim in census.json)

An instance counts as a clock-tree cell iff its master
name matches any of: `*clkbuf*`, `*clkinv*`,
`*clkinvlp*`, `*bufinv*`, or equals
`sky130_fd_sc_hd__inv_6` — the union of grus-eda
`CtsConfig` buf/dummy candidates and the masters the
committed TritonCTS reference actually used
(`picorv32.cts.reference.json` tree_buffers +
dummy_loads keys). This is a *descriptive* census field;
no acceptance metric depends on its exact boundary.
`clock_net_hpwl` = HPWL summed over nets containing ≥1
pin of such an instance — same "nets attached to clock
cells" definition `generate_cts_ref.sh` uses for its
CTS census.

## Leg records (`analysis.{ours,ref}`)

Per leg, `emit compare` assembles:

- `completion`: per-process exit/runtime + stage
  matrix (`read_inputs`, `estimate_parasitics`,
  `metrics`, `check_placement` for A;
  `define_process_corner`, `extract_parasitics`,
  `write_spef`, `read_spef`, `metrics`, `instance_census`
  for B) with marker timings.
- `placement_surface`: skew_setup/skew_hold (worst +
  distribution fields the Tcl prints), WNS/TNS
  setup/hold, latency spread, `check_placement`
  verdict, `def_components`/`def_signal_nets`/
  `clock_net_hpwl`/`clock_cell_instances` census.
- `routed_surface`: identical fields after OpenRCX —
  this is the primary comparison surface.
- `parasitics_command`: the exact
  `estimate_parasitics`/`extract_parasitics` Tcl lines
  as written (spec: "record the exact parasitics
  command").
- `runtimes`: wall `runtime_s` per process + marker ms
  per stage.

## Guard ordering

`analyze` refuses (records `skipped.txt` per leg) when
the leg's routed DEF or its `write_def` stage is
incomplete. analyze_a failure does not block analyze_b
within a leg — both run and each records its own
outcome (gf180 behavior; the segfault-prone ordering
is process-level, not stage-level).
