# jpeg-flow-probe — Analysis legs

Both routed DEFs are scored on **one identical
analysis-only Tcl pair** — two clean openroad processes
per leg (`openroad_analysis_a`, `openroad_analysis_b`),
differing only in the substituted DEF path. Copied from
picorv32's `write_analysis_tcls`; jpeg changes names only
(the clock token `core_clk` is already correct).

## Why two processes (inherited constraint)

Evaluating STA under placement-estimate parasitics and
then again after `extract_parasitics` **in one process
segfaults inside OpenSTA** on this pinned image
(`sta::ClkSkew::srcLatency` → `sta::Tag::clkEdge`;
bisected during the picorv32 probe — stale timing-graph
state, not a single command). Surface A and surface B are
therefore separate processes; `analysis_scalars.tcl`
appends across them so a surface-B abort cannot lose
surface-A numbers.

## Per-leg layout (`analyze/{ref,ours}/`)

```
analyze/<leg>/
  jpeg.routed.def        staged byte-copy (matches_source
                         sha256 vs the routed DEF)
  analyze_a.tcl          generated, DEF path substituted
  analyze_b.tcl          generated, identical modulo DEF
  openroad_analysis_a.{command,exit,runtime_s,log}
  openroad_analysis_b.{command,exit,runtime_s,log}
  analysis_scalars.tcl   appended "set" lines (w*/a* keys)
  analysis_census.txt    clock-cell census (surface B)
  jpeg.routed.spef       routed SPEF (surface B only)
  skipped.txt            when the leg's routed DEF absent
```

Staging rule (picorv32-identical): `cp` the routed DEF to
the identical basename `jpeg.routed.def` inside each leg
dir — the Tcl derives all output paths from the DEF's own
directory (`set out_dir [file dirname "@DEF@"]; cd
$out_dir`), so identical basenames keep the two legs'
Tcls literally identical modulo the DEF path, and
`tcl_identical_modulo_def_path` is asserted by diff.

## `analyze_a.tcl` — placement-estimate surface

Stages (each `ANALYZE-BEFORE <stage>` /
`ANALYZE-TIME <stage>_ms` bracketed):

1. `read_inputs` — `read_liberty`/`read_lef`×2/`read_def`
   staged DEF/`read_sdc <derived jpeg.cts.sdc>`.
2. `parasitics_placement` — `set_wire_rc -layer met2` +
   `estimate_parasitics -placement` (no SPEF written).
3. `metrics_placement` — `report_clock_skew -setup/-hold
   -digits 6`, `worst_clock_skew -setup/-hold`,
   `set_propagated_clock [get_clocks core_clk]`, per-
   register-clock-pin `arrival_max_rise` min/max loop
   (latency), `sta::worst_slack`/`total_negative_slack`
   ±max/min (WNS/TNS) → appended to `analysis_scalars.tcl`
   with `_placement` suffix.
4. `check_placement` — caught `check_placement -verbose`
   inside the CHECK marker block (only surface A carries
   it).

## `analyze_b.tcl` — routed OpenRCX surface

1. `read_inputs` — identical.
2. `parasitics_routed` — `define_process_corner
   -ext_model_index 0 X` + `extract_parasitics
   -ext_model_file <rules.openrcx.sky130A.nom.calibre>
   -lef_res` + `write_spef jpeg.routed.spef` +
   `read_spef` (round-trip so STA sees the extracted
   parasitics).
3. `metrics_routed` — the identical metrics block,
   `_routed` suffix.
4. `instance_census` — clock-cell census
   (`*clkbuf* *clkinv* *clkinvlp* *bufinv*` masters →
   `analysis_census.txt` lines `name master outfan` +
   clock-net set) + DEF scalars appended to
   `analysis_scalars.tcl`: `def_components`,
   `def_signal_nets`, `clock_cell_instances`,
   `clock_net_count`, `clock_net_hpwl_dbu`.

## Records (`comparison.analysis.{ours,ref}`)

Per leg: `analyze_a`/`analyze_b` process records
(`{exit_code, runtime_s, command, log_path}` + parsed
stage times + marker presence), `analysis_scalars.tcl`
parsed into the `wcs_setup/hold`, `lat_min/max`,
`sink_pins`, `wns/tns_setup/hold` pairs per surface,
`check_placement` verdict (surface A only),
`analysis_census.txt` parsed, `jpeg.routed.spef` stamp
(surface B), `staged_def` info with `matches_source`.
Leg-level `runtime_s` per surface; `tcl_identical_modulo_
def_path` assertion; `parasitics_commands` records the
exact `estimate_parasitics`/`extract_parasitics` lines.

## Comparison surface

- `comparison.metrics` — ours-minus-ref deltas on every
  paired scalar (skew setup/hold, latency min/max, WNS/TNS
  setup/hold, def_components, signal_nets,
  clock_cell_instances, clock_net_hpwl_dbu) per parasitic
  surface; `null`+reason when either side unavailable.
- `comparison.skew_shift` — ref-minus-ours skew summary,
  same shape as picorv32.

## jpeg-specific notes

- `extract_parasitics` OpenRCX on a 61k-cell routed DEF
  is **unmeasured** — `generate_ref.sh` only ever ran
  `estimate_parasitics -placement` on jpeg. Runtime is
  recorded; nonzero exit/OOM degrades that surface's
  record, never the phase.
- `set_propagated_clock [get_clocks core_clk]` — jpeg's
  clock (`create_clock -name core_clk -period 5.0`).
- `read_sdc` = derived propagated `jpeg.cts.sdc` on both
  legs — identical constraints, so deltas attribute to
  the DEFs.
- Sink count expectation ~4,375 (4,309 dfxtp_2 + 64
  dfrtp_2 + 2 dfstp_2) — `sink_pins_*` is a cross-check
  against the CTS census.
