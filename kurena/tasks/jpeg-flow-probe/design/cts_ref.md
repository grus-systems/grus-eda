# jpeg-flow-probe — `flow_probe_cts_ref.tcl` (committed reference CTS)

jpeg has no committed post-CTS DEF and no committed
`jpeg.cts.sdc`/`jpeg.cts.reference.json` — the reference
CTS leg must be produced inside the probe. The spec allows
exactly one committed Tcl script for this; it is
`tests/designs/jpeg/flow_probe_cts_ref.tcl`, run **verbatim**
by `flow_probe.sh chain-ref` inside the pinned container —
never generated, never hand-edited per run.

## Recipe provenance

The script is `tests/designs/generate_cts_ref.sh` **step
A** verbatim modulo paths: same reads, same
`clock_tree_synthesis` line, same `repair_clock_nets`,
same `set_wire_rc -layer met2` + `estimate_parasitics
-placement`, same report surface, same inserted-instance
census (`pre`-name array diff), same clock-net HPWL +
scalars file, same `write_def` + `exit`. Steps B (JSON
assembly — a bash heredoc, not importable) and C (the
`cts.sta.reference.json` OpenSTA golden) are **not**
reproduced: the emitter parses the transcript + census
files directly (`reference_measured`, no oracle), and the
probe's analyze legs already provide the STA surface.

## Content contract (what implementation must write)

A single Tcl file, every command one physical line, `== 0`
not `![]` where boolean tests appear (AGENTS.md E0
lesson 3 — though as a file, not stdin, `!` expansion is
not a hazard; keep the convention anyway). Container
paths are absolute:

```tcl
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/tests/designs/jpeg/jpeg.placed.def
read_sdc     /work/tests/designs/jpeg/jpeg.sdc

set block [ord::get_db_block]
foreach inst [$block getInsts] { set pre([$inst getName]) 1 }

clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16 -buf_list "sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" -wire_unit 20
repair_clock_nets
set_wire_rc -layer met2
estimate_parasitics -placement

report_cts_config
report_cts
report_clock_skew -setup -digits 6
report_clock_skew -hold -digits 6
set wcs_setup [worst_clock_skew -setup]
set wcs_hold [worst_clock_skew -hold]

set_propagated_clock [get_clocks *]
set lat_max -1.0
set lat_min 1.0e9
set sink_pins 0
foreach cell [all_registers] {
    foreach p [get_pins -of $cell] {
        if {[get_property $p is_clock] == 1} {
            incr sink_pins
            set a [get_property $p arrival_max_rise]
            if {$a > $lat_max} { set lat_max $a }
            if {$a < $lat_min} { set lat_min $a }
        }
    }
}

# inserted-instance census -> cts_census.txt
#   (name master outfan; outfan<=1 is the dummy-load class)
# clock-net HPWL + DEF scalars -> cts_scalars.tcl
#   (def_components def_signal_nets wcs_setup wcs_hold
#    lat_max lat_min sink_pins clock_net_hpwl_dbu
#    clock_net_count)

write_def /work/tests/designs/jpeg/runs/flow-probe/chain-ref/jpeg.cts.def
exit
```

(The two file-writing blocks are spelled out in
`generate_cts_ref.sh` lines ~95–160 — copy them with only
the output paths changed to
`/work/tests/designs/jpeg/runs/flow-probe/chain-ref/
{cts_census.txt,cts_scalars.tcl}`.)

## Outputs and their consumers

| output | consumer |
|---|---|
| `chain-ref/jpeg.cts.def` | `chain_ref.tcl` `read_def` (the staged basename — also the tritoncts output hash) |
| `chain-ref/cts_census.txt` | emitter `parse_census_file` → per-master tree/dummy census (`cts_comparison`, `cts_generation.parsed`) |
| `chain-ref/cts_scalars.tcl` | emitter `parse_scalars` → `def_components`, `def_signal_nets`, `wcs_*`, `lat_*`, `sink_pins`, `clock_net_hpwl_dbu`, `clock_net_count` |
| stdout log (`openroad_cts_ref.log` via `run_openroad`) | `report_cts_config`/`report_cts`/skew tables → existing cts parsers (`RE_SKEW_TABLE`, `parse_master_cell_table`, `parse_cts_scalars`-family regexes) |

All four land inside the gitignored run dir; the script
reads only the pinned `jpeg.placed.def` + `jpeg.sdc` and
writes only under `runs/flow-probe/chain-ref/` — it never
mutates committed artifacts.

## Determinism and failure semantics

- Deterministic given pinned inputs + pinned image
  (TritonCTS `write_def` is deterministic — the same claim
  the committed picorv32/gcd CTS goldens rely on). The
  output DEF's sha256 is **recorded**, not oracle-matched:
  there is no committed jpeg CTS golden → census labels
  this `reference_measured`.
- Nonzero exit / Tcl error / missing `jpeg.cts.def` →
  `chains.ref.cts_generation` records the failure
  verbatim; `chain-ref`'s `openroad_drt` writes
  `skipped.txt`; classifier reports
  `first_blocking_class: tritoncts`, leg `ref`.
- `read_sdc` uses plain committed `jpeg.sdc`, NOT the
  derived propagated file: `set_propagated_clock` inside
  CTS input would be circular (the tree doesn't exist
  yet). Matches `generate_cts_ref.sh`, which reads
  `$D.sdc`. Every *post*-CTS consumer uses the derived
  `runs/flow-probe/derived/jpeg.cts.sdc`.
- Invocation: `run_openroad chain-ref openroad_cts_ref
  /work/tests/designs/jpeg/flow_probe_cts_ref.tcl` —
  `openroad -no_init -no_splash <file>`; captures
  `openroad_cts_ref.{command,exit,runtime_s,log}` in
  `chain-ref/`.
- Whether TritonCTS completes on jpeg at all is itself
  measured finding Q7 — sink count ~4,375 vs picorv32's
  1,597, and jpeg's `repair_clock_nets`/buffer insertion
  on a 6×-larger clock load is unmeasured.
