# pdk-gf180-cts-probe: measurement-only gf180mcuD clock-tree-synthesis probe

Measure how far the current `grus-eda cts` gets on the public gf180mcuD gcd
placement, and capture the TritonCTS reference golden it would be compared
against. This is the next bounded step after
`pdk-gf180-drt-delegation-probe`: placement, congestion/global-route, and
detailed-routing delegation are all measured; CTS is the remaining unmeasured
core-flow stage. It is measurement only: do not implement production PDK
abstraction, do not patch production Rust to make the probe pass (in
particular do not parameterize buffer names or wire layers in this ticket),
and do not claim gf180mcu or multi-PDK support.

Public baseline facts:

- The CTS input is the placement probe's clean OpenROAD reference placed DEF
  `runs/placement-probe/ref/gcd.ref.def` (81,621 bytes, sha256
  `04772711e3caeaf74fd54d678d353c266ac33ad56632b979e07ec8ebd9ebbf3e` in the
  committed `placement_probe_census.json`) plus the scoping flow's final SDC
  `runs/probe/final/sdc/gcd.sdc` (5 ns clock on port `clk`).
- `grus-eda cts` invokes `run_cts` with `CtsConfig::default()`, whose buffer
  macros are hardcoded sky130 names (`sky130_fd_sc_hd__clkbuf_8/4/2`, root
  `clkbuf_16`) and whose RC wire layer is `met2`. The CLI exposes no
  buffer-list, root-buffer, or wire-layer override. gf180mcuD cells are named
  `gf180mcu_fd_sc_mcu7t5v0__clkbuf_*` and its routing layers are capitalized
  `Metal1`-`Metal5`, so an as-is run is expected to fail loudly — the probe
  records exactly where and how, with evidence, instead of assuming it.
- The gf180mcu clock-buffer family is structurally parallel to sky130's:
  `gf180mcu_fd_sc_mcu7t5v0__clkbuf_{1,2,3,4,8,12,16,20}` all exist in the
  cell library. LibreLane's resolved gf180mcuD flow configuration uses
  `CTS_ROOT_BUFFER = gf180mcu_fd_sc_mcu7t5v0__clkbuf_16` and
  `CTS_CLK_BUFFERS = [clkbuf_2, clkbuf_4, clkbuf_8]` — the same strength
  progression as the sky130 measuring stick.
- The LibreLane gf180mcuD scoping flow stopped at placement, so whether
  TritonCTS itself completes on gf180mcuD inside the pinned container is
  genuinely unmeasured. The reference leg of this probe measures that too.
- The committed sky130 harness `tests/designs/generate_cts_ref.sh` is the
  structural template for the reference leg: one clean-state OpenROAD
  process running `clock_tree_synthesis` + `repair_clock_nets` +
  `estimate_parasitics -placement` + the report surface + an odb census of
  inserted instances + `write_def`. Reuse its arithmetic; do not weaken or
  rewrite the sky130 harness itself.

## Pre-registered questions

1. Can the direct inputs (`gcd.ref.def`, final SDC, tt liberty, cell LEF,
   tech LEF) be reused with the committed census hashes, or regenerated
   exactly once through the committed placement-probe phases without
   rewriting any committed census?
2. Does OpenROAD `clock_tree_synthesis` with root buffer
   `gf180mcu_fd_sc_mcu7t5v0__clkbuf_16`, buffer list `clkbuf_8 clkbuf_4
   clkbuf_2`, and `-wire_unit 20` complete on the reference DEF in the
   pinned container? Record exit code, runtime, inserted-instance census
   (per master, with output fanout), tree depth/load statistics from the
   report surface, setup/hold worst skew, max/min clock insertion latency,
   sink-pin count, clock-net count and clock-net HPWL, warning/error code
   census, and output hashes.
3. Does `repair_clock_nets` run, and does `estimate_parasitics -placement`
   with `set_wire_rc -layer Metal2` complete on the post-CTS state?
4. Does `grus-eda cts` load the gf180 inputs (tlef/lef/liberty/DEF/SDC)
   successfully, and what is the exact first failure: buffer-macro
   resolution, wire-layer resolution, clock identification, tree
   construction, legalization, DEF write, or none? Record argv, exit code,
   runtime, stdout/stderr, the first error message verbatim, which load
   phases completed, and whether any output files were produced.
5. What exactly does the gf180 clock-buffer family look like from the
   probe's inputs: which of `clkbuf_{1,2,3,4,8,12,16,20}` exist in the cell
   LEF and in the tt liberty, and what are the input/output pin names and
   inversion behavior of `clkbuf_2`? (Reference-side data for the follow-up
   implementation ticket, parsed stdlib-only from the pinned input files.)
6. What is the first blocking compatibility class: artifact acquisition,
   container handoff, reference CTS, grus-eda input load, grus-eda buffer
   resolution, grus-eda wire-layer resolution, grus-eda clock
   identification, grus-eda tree construction, grus-eda legalization, grus-
   eda DEF write, output parse, or none?

## Required probe shape

- Add a committed `tests/designs/gf180mcu/cts_probe.sh` phase harness and
  `tests/designs/gf180mcu/emit_cts_probe.py` emitter. The Python side must
  be stdlib-only. It may copy or import small helpers from the committed
  gf180 probe harnesses and adapt the sky130 `generate_cts_ref.sh`
  arithmetic, but do not weaken or rewrite existing probe behavior.
- Inputs must be pinned before use against the committed censuses: the tt
  Liberty, cell LEF, tech LEF, final SDC (against the scoping census) and
  `runs/placement-probe/ref/gcd.ref.def` (against the placement census).
  Record present/missing, bytes, sha256, expected bytes/sha256, and match
  for every input.
- If the direct DEF input is missing or mismatched, run the committed
  `placement_probe.sh artifacts` phase once and then `placement_probe.sh
  ref` once. Never run any `census` phase of any probe to rewrite a
  committed census. Re-hash afterward and record whether each input was
  reused or regenerated. If still missing or mismatched, classify artifact
  acquisition as the blocker rather than measuring a substituted input.
- All generated outputs stay under gitignored
  `tests/designs/gf180mcu/runs/cts-probe/`. Invalidate the relevant outputs
  before each regeneration or container handoff so a failed handoff cannot
  be compared against stale captures.
- The reference leg runs inside the pinned
  `ghcr.io/librelane/librelane:3.0.16` container as one clean-state OpenROAD
  process on the exact input DEF:
  - read the pinned tt liberty, tech LEF, cell LEF, reference placed DEF,
    and final SDC;
  - snapshot pre-existing instance names, then run
    `clock_tree_synthesis -root_buf gf180mcu_fd_sc_mcu7t5v0__clkbuf_16
    -buf_list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2"
    -wire_unit 20` followed by `repair_clock_nets`;
  - `set_wire_rc -layer Metal2`, `estimate_parasitics -placement`;
  - the sky130 report surface: `report_cts_config`, `report_cts`,
    `report_clock_skew -setup/-hold -digits 6`, `worst_clock_skew
    -setup/-hold`, propagated-clock per-register-pin rise max-arrival
    sweep for insertion latency max/min and sink-pin count;
  - the inserted-instance census (name, master, output-net fanout) and
    clock-net identification/HPWL arithmetic exactly as the sky130
    harness, including scalar emission through a Tcl file, never
    hand-written;
  - `write_def` the post-CTS DEF to scratch; record command, exit code,
    runtime, full log, OpenROAD version, and all output hashes.
- The grus-eda leg runs host-side after `cargo build --release -p
  grus-eda`: `grus-eda cts --tlef <gf180 tlef> --lef <gf180 cell lef>
  --lib <gf180 tt liberty> --def <reference placed DEF> --sdc <final SDC>
  --def-out <scratch> --report <scratch json>` with argv, exit code,
  runtime, stdout/stderr, first error verbatim, per-load-phase completion
  evidence, output presence/hash, and build status recorded. Run it
  exactly as-is: no flags beyond the documented CLI, no input mutation,
  no renamed cells or layers.
- The buffer-family census parses the pinned cell LEF and tt liberty
  stdlib-only: presence of each `gf180mcu_fd_sc_mcu7t5v0__clkbuf_N` for N
  in {1,2,3,4,8,12,16,20} in each file, plus `clkbuf_2`'s input/output pin
  names and whether the liberty function is inverting or non-inverting.
  Absence or unparsable structure is recorded, never defaulted.
- The comparison section is deliberately asymmetric: the reference leg
  produces the golden target numbers; the grus-eda leg produces the
  blocker evidence. Where both produced a number for the same quantity
  (e.g. input load success), record it; never fabricate a numeric
  comparison across a failed leg — classify it instead.
- `first_blocking_class` is exactly one of: `artifact_acquisition`,
  `container_handoff`, `reference_cts`, `grus_input_load`,
  `grus_buffer_resolution`, `grus_wire_layer`, `grus_clock_identification`,
  `grus_tree_construction`, `grus_legalization`, `grus_def_write`,
  `output_parse`, `none` — with supporting evidence quoted from the
  captured error text. Classification keys on captured evidence, not on
  assumptions about where the failure ought to be.
- Emit a compact committed `tests/designs/gf180mcu/cts_probe_census.json`
  (well under 1 MB) covering environment, input pinning, reuse/regeneration
  decisions, the reference golden summary, the grus-eda leg outcome, the
  buffer-family census, `first_blocking_class`, up to 20 warning/error
  excerpts, and explicit `not_run` entries.
- Append one dated entry to `docs/results/2026-12.md` and one index line
  to `docs/results.md` recording what ran, the reference headline numbers,
  the grus-eda blocker evidence, and the blocking class. Update the
  gf180mcu scope statement in `tests/designs/README.md` in the same style
  as the earlier probe entries.

## Non-goals

- No production Rust, `Cargo.toml`, `Cargo.lock`, or CI configuration
  changes — in particular no parameterization of CTS buffer names, wire
  layers, or max-loads (that is the expected follow-up ticket informed by
  this measurement).
- No STA endpoint golden on the post-CTS DEF (step-A skew/latency scalars
  are the quality surface here; full endpoint comparison belongs to a later
  STA ticket).
- No renamed-cell or renamed-layer synthetic inputs, no input mutation.
- No CTS result feeding into routing, no multi-corner, no picorv32 scaling.
- No gf180mcu (other variants), sg13g2, or multi-PDK support claims.

## Files

- `tests/designs/gf180mcu/cts_probe.sh`
- `tests/designs/gf180mcu/emit_cts_probe.py`
- `tests/designs/gf180mcu/cts_probe_census.json`
- `docs/results/2026-12.md`
- `docs/results.md`
- `tests/designs/README.md`

## Verify

- test-workspace
- clippy
