# pico-flow-ablation-probe — Analysis design

All three routed DEFs
(`chain-refval/picorv32.drt.refval.def`,
`route-guide-iso/picorv32.drt.guiso.def`,
`route-cts-iso/picorv32.drt.ctsiso.def`) are scored on **one
identical analysis-only Tcl pair** — the sibling probe's
two-process structure verbatim, generalized from two legs to
three. Two clean `openroad` processes per leg because one
process segfaults inside OpenSTA after `extract_parasitics`
(sibling/gf180 finding; kept).

Per leg dir (`analyze/{refval,guide-iso,cts-iso}/`):

- staged byte-copy `picorv32.routed.def` — identical
  basename on all three legs (sibling discipline).
- `analyze_a.tcl` / `analyze_b.tcl` — **textually identical
  across legs except the DEF path token** (`@DEF@`); the
  emitter asserts this by diffing the generated files with
  the path line masked. The Tcl bodies are the sibling's
  `write_analysis_tcls` output verbatim — same prelude, same
  metrics block, same marker names — only `@DEF@` and the
  leg's SPEF/output paths differ.
- `openroad_analyze_a.{command,exit,runtime_s,log,tcl}`,
  `openroad_analyze_b.{...}` — same capture set.
- `stages.json` parsed from `ANALYZE-BEFORE`/`ANALYZE-TIME`
  markers (regexes reused from `emit_cts_quality_probe`).

## Shared prelude (both Tcl files, all legs)

```tcl
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/.../analyze/<leg>/picorv32.routed.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_wire_rc  -layer met2
```

- `picorv32.cts.sdc` (propagated clock) — the post-CTS
  constraint, consistent with every probe stage. Note: for
  chain-cts-iso the propagated clock was inserted by
  *grus-eda* CTS, not TritonCTS — the SDC is still the same
  committed file (it constrains `core_clk` regardless of
  which tool built the tree); this is the spec's "identical
  post-route analysis surface".
- `set_wire_rc -layer met2` — the picorv32
  placement-estimate convention.

## analyze_a — placement-estimate parasitics surface

```tcl
estimate_parasitics -placement
# identical metrics block (all legs):
report_clock_skew -setup -digits 6
worst_clock_skew -setup
set_propagated_clock [get_clocks core_clk]
# per-clock-pin arrival_min/avg/max + slew_min/max over
#   all_registers is_clock pins
# sta::worst_slack / total_negative_slack, -max and -min
catch {check_placement} msg
puts "CHECK_PLACEMENT: $msg"
```

Produces `analysis.<leg>.placement_surface` — skew
setup/hold, latency min/max, WNS/TNS setup/hold,
`check_placement` verdict on the routed DEF.

## analyze_b — routed (OpenRCX) parasitics surface

```tcl
define_process_corner -ext_model_index 0 X
extract_parasitics -ext_model_file \
  /pdk/sky130A/libs.tech/openlane/rules.openrcx.sky130A.nom.calibre \
  -lef_res
write_spef /work/.../analyze/<leg>/picorv32.routed.spef
read_spef  /work/.../analyze/<leg>/picorv32.routed.spef
# identical metrics block (suffix _routed)
# instance census: def_components / def_signal_nets,
#   clock_net_hpwl, clock_cell_instances (sibling family rule)
```

- RCX rules file = committed sky130
  `rules.openrcx.sky130A.nom.calibre` (`.calibre` suffix);
  stamped in artifacts.
- `write_spef` + `read_spef` round-trip kept — proves
  extraction completeness; SPEF stays under `runs/`
  (gitignored).

## Leg independence and guards

`analyze` loops legs `refval → guide-iso → cts-iso`. Each
leg is guarded independently: missing routed DEF or
incomplete `write_def` stage → `skipped.txt` in that leg's
dir, other legs still run. analyze_a failure does not block
analyze_b within a leg (sibling behavior). A leg whose
chain never routed contributes `null` surfaces + reason —
the decomposition marks it unavailable rather than
fabricating.

## What the surfaces feed

- `comparison.metrics.<surface>.<metric>` — per-leg values
  + `guide_effect`/`cts_effect` deltas (census.md).
- `comparison.skew_shift.<leg>` — within-leg
  routed−placement skew difference (same-DEF parasitic
  delta; per-chain skew-shift comparison is descriptive
  evidence for the timing-gap decomposition).
- `analysis.<leg>.parasitics_command` — exact Tcl lines,
  recorded verbatim per leg (spec: identical surface is a
  claim that must be checkable).
