# jpeg-cts-probe — Engine legs (ours + ref)

Two engine legs per design produce the post-CTS DEFs that
`analysis.md` scores. Both consume the **identical**
`<design>.placed.def` + plain `<design>.sdc`; nothing else
varies.

## Ours leg — `grus-eda cts` on the host (`emit ours`)

One release-binary invocation per design, zero flag
overrides — the `generate_cts_ours.sh` argv shape with the
plain `.sdc` (see overview for why `.sdc` ≡ `.cts.sdc` for
tree construction):

```
target/release/grus-eda cts \
    --tlef /pdk-equivalent-host-path .../sky130_fd_sc_hd__nom.tlef \
    --lef  .../sky130_fd_sc_hd.lef \
    --lib  .../sky130_fd_sc_hd__tt_025C_1v80.lib \
    --def  tests/designs/<d>/<d>.placed.def \
    --sdc  tests/designs/<d>/<d>.sdc \
    --def-out runs/cts-probe/<d>/ours/<d>.cts.ours.def \
    --report   runs/cts-probe/<d>/ours/<d>.cts.ours.report.json
```

(PDK paths are the host `$PDK_ROOT/sky130A/...` paths —
the host leg never sees `/pdk`.)

Per-design stage record (`ours/<d>/<d>.cts.json` +
`.stdout.log`/`.stderr.log`):

- `argv` (logical), `exit_code`, `runtime_ms`,
  `timed_out: false` (schema parity — no timeout applied),
  `completed` = exit 0 **and** `--def-out` exists **and**
  `--report` parses.
- `parse_cts_stdout` → the `CTS:` summary line fields
  (design, clock, buffers, depth, sinks, clock-net HPWL,
  elapsed ms).
- `parse_report_json` → the full `CtsReport`: `design`,
  `clock`, `cts_root_buf`, `cts_buf_list`,
  `inserted_instances`, `tree_buffers`, `dummy_loads`,
  `clock_subnets`, `sinks`, `tree_depth`,
  `avg_sink_wirelength_um`, `clock_net_wirelength_um`,
  `def_components`, `def_signal_nets` — **verbatim, no new
  instrumentation** (spec Q3 constraint).
- `cts_first_error` on failure → `first_blocking_class:
  grus_cts` evidence (def_parse / clock_identification /
  tree / legalize / write_def sub-classification, gf180
  taxonomy).
- `out_def` stamp `{path, bytes, sha256}` +
  `composition_link`: sha256 of the `--def` argument ==
  sha256 of the pinned `<d>.placed.def` (the identical-
  input proof, recorded per leg).
- `report_missing_fields` — any expected `CtsReport` key
  absent is recorded, never default-filled.

**Drift comparisons (informational, never gating):**

- picorv32 ours DEF sha256 vs the stale
  `picorv32.cts.ours.def` (generated under
  `picorv32.cts.sdc`, pre-`repair_clock_levels` code) —
  byte-identical would confirm SDC-flag insensitivity *and*
  code stability since 2026-11-23; any diff is decomposed
  (expected cause: the level-repair pass now emits dummy
  loads). Recorded under `drift.ours_picorv32`.
- jpeg ours: no prior artifact exists on this input —
  the flow probe's ours leg consumed grus-eda's *own*
  place DEF, a different input. Genuinely new
  measurement; nothing to drift against (recorded as
  `drift.ours_jpeg: no_baseline`).

## Ref leg — TritonCTS in the pinned container (`ref` phase)

Two `run_openroad` processes per phase run — one per
committed Tcl script, **verbatim, no hand-edits**:

| design | committed script | reads | writes |
|---|---|---|---|
| jpeg | `cts_probe_ref.tcl` | `/work/tests/designs/jpeg/jpeg.placed.def` + `jpeg.sdc` | `/work/tests/designs/jpeg/runs/cts-probe/jpeg/ref/{jpeg.cts.def, cts_census.txt, cts_scalars.tcl}` |
| picorv32 | `cts_probe_ref_picorv32.tcl` | `/work/tests/designs/picorv32/picorv32.placed.def` + `picorv32.sdc` | `/work/tests/designs/jpeg/runs/cts-probe/picorv32/ref/{picorv32.cts.def, cts_census.txt, cts_scalars.tcl}` |

Recipe — `generate_cts_ref.sh` step A verbatim modulo
paths (identical body in both scripts; the jpeg script is
`flow_probe_cts_ref.tcl`'s recipe re-pathed, the
picorv32 script is the same body on picorv32 paths):

```
read_liberty <tt_025C_1v80.lib>
read_lef     <sky130_fd_sc_hd__nom.tlef>
read_lef     <sky130_fd_sc_hd.lef>
read_def     <design>.placed.def
read_sdc     <design>.sdc            # plain, NOT propagated —
                                     # set_propagated_clock inside
                                     # CTS input is circular
<pre-instance snapshot>
clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16 \
    -buf_list "sky130_fd_sc_hd__clkbuf_8 sky130_fd_sc_hd__clkbuf_4 sky130_fd_sc_hd__clkbuf_2" \
    -wire_unit 20
repair_clock_nets
set_wire_rc -layer met2
estimate_parasitics -placement
report_cts_config / report_cts
report_clock_skew -setup/-hold -digits 6
worst_clock_skew -setup/-hold
set_propagated_clock [get_clocks *] + per-register-clock-pin
    arrival_max_rise min/max sweep (sink_pins counted)
inserted-instance census -> cts_census.txt (name master outfan)
clock-net HPWL + def scalars -> cts_scalars.tcl
write_def <design>.cts.def
exit
```

Per-design ref record (`ref/<d>/`):

- `openroad_cts_ref.{command,exit,runtime_s,log}` —
  process quartet; `openroad.version.txt` per phase dir.
- `cts_census.txt` parsed by the shared
  `parse_census_file` → per-master inserted census +
  fanout stats (the `fanout <= 1` dummy classifier — same
  convention as `generate_cts_ref.sh` step B).
- `cts_scalars.tcl` parsed by `parse_scalars` →
  `def_components`, `def_signal_nets`, `wcs_setup/hold`,
  `lat_min/max`, `sink_pins`, `clock_net_hpwl_dbu`,
  `clock_net_count`.
- The stdout report surface parsed by the shared
  `RE_SKEW_TABLE`/master-table regexes → `report_cts`
  "Cells used"/"Dummys used" tables, `CTS-0101/0102`
  sink-wirelength/path-depth lines, `CTS-0207` dummy
  count — the same fields `generate_cts_ref.sh` step B
  assembles into `<d>.cts.reference.json`
  (`reference_measured` — jpeg has no committed CTS
  oracle; picorv32's `picorv32.cts.reference.json` is a
  drift baseline, not a gate).
- `out_def` stamp + sha256.
- A nonzero exit or missing `jpeg.cts.def`/`picorv32.cts.
def` is `first_blocking_class: tritoncts` evidence —
  the phase still completes so the census classifies;
  `analyze` skips that leg via `skipped.txt`.

**Drift comparisons (informational, never gating):**

- jpeg ref DEF sha256 vs the hash recorded in committed
  `flow_probe_census.json`
  (`chains.ref.cts_generation.out_def.sha256` =
  `7ef405eb6ec750363ec7fafa0bc99e74af263d47b38d9a6f1388595ea94fb111`,
  same input DEF+SDC, same recipe) — byte-identical
  expected if TritonCTS is deterministic; any diff is a
  recorded finding. Scalar-level recheck vs
  `chains.ref.cts_scalars` + `chains.ref.cts_generation.
  scalars` (in-CTS process) — the ~1 ps in-CTS vs
  analysis-only deltas the flow probe already showed are
  the expected class.
- picorv32 ref DEF sha256 vs the present
  `picorv32.cts.def` file (byte-compare; recorded hash
  `59556c0c7a4da5e4…` in two committed censuses) +
  field-level recheck vs committed
  `picorv32.cts.reference.json` (inserted 253, depth 4,
  skew −0.034165 ns, latency 0.757265–0.793474 ns) —
  `generate_cts_ref.sh` claims byte-reproduction, so a
  diff is a finding, not noise.
- Both designs' ref legs also recheck the *analysis-only*
  surface against the committed in-CTS numbers — the
  gf180 `reference_recheck` precedent: process-dependent
  STA differences are themselves recorded.

## What the engines leg does NOT do

No `detailed_placement`, no `global_route`, no
`detailed_route`, no second parasitic surface, no
hold-time repair, no tuning flags, no SDC derivation.
The post-CTS DEFs are final artifacts of this probe —
the analysis leg re-reads them from staged copies.
