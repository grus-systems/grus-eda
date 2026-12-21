# jpeg-cts-variance-probe — Engine legs (ours + ref)

Two engine legs per design produce the post-CTS
DEFs that `analysis.md` scores and `measurement.md`
measures. Both consume the **identical**
`<design>.placed.def` + plain `<design>.sdc`; nothing
else varies. This section documents only the deltas
from `jpeg-cts-probe` (`kurena/tasks/jpeg-cts-probe/
design/engines.md` is the full sibling spec — same
argv, same recipe, same rationale); everything not
restated here is inherited verbatim.

## Ours leg — `grus-eda cts` on the host (`emit ours`)

Identical argv shape to the sibling (the
`generate_cts_ours.sh` shape, plain `.sdc`, zero
flag overrides), outputs re-pointed to this probe's
run tree:

```
target/release/grus-eda cts \
    --tlef <host $PDK_ROOT>/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
    --lef  <host $PDK_ROOT>/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
    --lib  <host $PDK_ROOT>/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
    --def  tests/designs/<d>/<d>.placed.def \
    --sdc  tests/designs/<d>/<d>.sdc \
    --def-out runs/cts-variance-probe/<d>/ours/<d>.cts.ours.def \
    --report   runs/cts-variance-probe/<d>/ours/<d>.cts.ours.report.json
```

Per-design stage record (`ours/<d>/<d>.cts.json` +
`.stdout.log`/`.stderr.log`) — same fields as the
sibling: argv, exit_code, runtime_ms,
`timed_out:false`, `completed` = exit 0 ∧ def-out
exists ∧ report parses, `parse_cts_stdout` CTS-line
fields, `parse_report_json` `CtsReport` verbatim,
`cts_first_error`, `out_def` stamp + sha256,
`composition_link` (sha256 `--def` arg == pinned
placed DEF), `report_missing_fields`.

The stage runner is a **local variant** of the
sibling's `_run_cts` — the sibling's is bound to
its own `DP`; ours is parameterized on this
probe's paths. Same subprocess discipline: no
timeout, jpeg/picorv32 independent.

**Determinism oracle (new vs sibling):** the
committed `cts_probe_census.json` `drift.ours_*
.fresh_def_sha256` values (`f441b222…` jpeg,
`afe5f8ca…` picorv32, measured 2026-12-21 on these
exact inputs and this binary lineage) are compared
against our fresh DEFs — recorded under
`determinism`, `reference_measured`, never a gate.
Byte-identical is expected while `crates/` is
untouched; any diff means the CTS code moved since
the sibling run and is a finding to record, not a
probe failure.

## Ref leg — TritonCTS in the pinned container (`ref` phase)

Two `run_openroad` processes per phase run — one
per committed Tcl script, **verbatim, no
hand-edits**:

| design | committed script | reads | writes |
|---|---|---|---|
| jpeg | `cts_variance_probe_ref.tcl` | `/work/tests/designs/jpeg/jpeg.placed.def` + `jpeg.sdc` | `/work/tests/designs/jpeg/runs/cts-variance-probe/jpeg/ref/{jpeg.cts.def, cts_census.txt, cts_scalars.tcl}` |
| picorv32 | `cts_variance_probe_ref_picorv32.tcl` | `/work/tests/designs/picorv32/picorv32.placed.def` + `picorv32.sdc` | `/work/tests/designs/jpeg/runs/cts-variance-probe/picorv32/ref/{picorv32.cts.def, cts_census.txt, cts_scalars.tcl}` |

Recipe — `cts_probe_ref{,_picorv32}.tcl`
verbatim-inherited: identical body to the
sibling's committed scripts (`generate_cts_ref.sh`
step-A recipe: `clock_tree_synthesis -root_buf
sky130_fd_sc_hd__clkbuf_16 -buf_list "clkbuf_8
clkbuf_4 clkbuf_2" -wire_unit 20` →
`repair_clock_nets` → `set_wire_rc -layer met2` →
`estimate_parasitics -placement` → `report_cts*` +
skew/worst_clock_skew + propagated per-pin min/max
sweep → inserted-instance `cts_census.txt` → DEF
scalars `cts_scalars.tcl` → `write_def`), with
only the three `/work/` output paths and the
header comment changed. `diff` against the sibling
scripts must show path/comment lines only —
asserted at review, recorded as
`tcl_inheritance` evidence in the census.

Per-design ref record (`ref/<d>/`) — same as
sibling: `openroad_cts_ref.{command,exit,
runtime_s,log}` quartet, `openroad.version.txt`,
`cts_census.txt` parsed by shared
`parse_census_file`, `cts_scalars.tcl` parsed by
`parse_scalars`, stdout report surface parsed by
`RE_SKEW_TABLE`/master-table regexes, `out_def`
stamp + sha256. Nonzero exit or missing DEF →
`first_blocking_class: tritoncts` evidence; the
other design still runs.

**Determinism oracles:** fresh ref DEF sha256 vs
`cts_probe_census.json` `drift.ref_jpeg.
fresh_def_sha256` (`7ef405eb…`, itself
byte-identical to the `flow_probe_census.json`
record) and `drift.ref_picorv32.fresh_def_sha256`
(`59556c0c…` == committed `picorv32.cts.def` —
byte-compare the file too). Both reproduced
byte-identically on 2026-12-21; same expectation
here, recorded not gated.

## What the engines leg does NOT do

No `detailed_placement`, no `global_route`, no
`detailed_route`, no second parasitic surface, no
hold-time repair, no tuning flags, no SDC
derivation, no modification of the sibling probe's
Tcl/scripts/census. The post-CTS DEFs are final
artifacts — the analyze leg re-reads them from
staged copies.
