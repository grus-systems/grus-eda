# Chain — `chain-ours` grus-eda stages + reference-chain provenance

Host phase (`flow_integration_probe.sh chain-ours` →
`emit_flow_integration_probe.py chain`). One
`cargo build --release -p grus-eda` per phase run
(captured under `chain-ours/cargo-build.{log,exit}`),
then **three captured invocations in order**, each its
own JSON record + stdout/stderr logs + output-file hash.
This is the composition the spec exists to measure:
every stage consumes the **previous grus-eda stage's
output from the same run** — never a reference-tool
intermediate.

## Composition evidence (acceptance: hashes, not assertion)

Each stage record carries an `inputs` block —
`{path, bytes, sha256}` of the DEF it consumed, hashed
at invocation time — and an `outputs`/`out_def`/
`out_guide` block with the same fields for what it
wrote. The census additionally records, per stage, the
upstream stage's `out_def.sha256` next to this stage's
recorded input sha256; `emit` asserts nothing — a
mismatch or absent file is recorded data. Downstream
OpenROAD legs stage byte-copies of these outputs and
record `matches_source` (see `routing.md` /
`analysis.md`), closing the hash chain from canonical
DEF → routed DEF → analysis.

## Stage 1 — `place`

```
grus-eda place \
  --tlef <TLEF> --lef <LEF> \
  --def  runs/placement-probe/canonical/gcd.floorplan.def \
  --out-def runs/flow-integration-probe/chain-ours/place/gcd.place.def \
  --target-density 0.55
```

- Identical argv shape to `emit_placement_probe.
  cmd_probe` except `--out-def` lands in this probe's
  scratch (the placement probe's own `gcd.ours.def`
  is not touched).
- Input: the canonical unplaced DEF — hash-pinned in
  `artifacts` against `placement_probe_census.json`
  `canonicalization.output_*`.
- Record → `chain-ours/place/place.json`;
  `parse_place_metrics(stdout)` for the
  global-placement/legalization/write metric groups;
  `completed` = exit 0 + `out_def.present` +
  `legalization.final_hpwl_dbu` parsed + write block
  `parse_status` ok/partial (the placement probe's own
  completion rule, reused).
- Writer note (recorded expectation, not assumed):
  `place` uses the template `write_def` — the
  canonical DEF's header/PINS/NETS are preserved
  verbatim; only COMPONENTS is re-emitted.

## Stage 2 — `cts`

Runs only when stage 1 `completed`; otherwise
`ran:false, reason:"upstream_place_not_completed"`.

```
GRUS_PHASE_TIMING=1 grus-eda cts \
  --tlef <TLEF> --lef <LEF> --lib <LIB> \
  --def  runs/flow-integration-probe/chain-ours/place/gcd.place.def \
  --sdc  runs/probe/final/sdc/gcd.sdc \
  --def-out runs/flow-integration-probe/chain-ours/cts/gcd.cts.def \
  --report   runs/flow-integration-probe/chain-ours/cts/cts.report.json \
  --root-buf gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 \
  --buf-list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2" \
  --wire-layer Metal2 \
  --dummy-cells "gf180mcu_fd_sc_mcu7t5v0__clkbuf_1 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_16 gf180mcu_fd_sc_mcu7t5v0__clkinv_2 gf180mcu_fd_sc_mcu7t5v0__inv_4"
```

- The **committed gf180 flag surface** verbatim from
  `emit_cts_quality_probe.py` (`CTS_ROOT_BUF`,
  `CTS_BUF_LIST`, `CTS_WIRE_LAYER`, `CTS_DUMMY_CELLS`)
  — reused by import; `inv_4` substitutes sky130's
  `inv_6` exactly as the quality probe records. The
  `substitutions` block is copied into this census
  unchanged (same surface, same PDK).
- `--def` is stage 1's `gcd.place.def` — **this is
  Q1**: prior probes fed `gcd.ref.def`; here CTS must
  parse grus-eda's own placed DEF (template-written,
  canonical header). Any `cts:`-context failure is
  classified by `emit_cts_probe._classify_grus_failure`
  machinery (load → buffer → wire → clock → tree →
  legalization → write, earliest stage wins, verbatim
  `_excerpt` evidence).
- Record → `chain-ours/cts/cts.json` — same shape as
  the quality probe's `ours/cts.json` (`argv`,
  `exit_code`, `runtime_ms`, `timed_out`, `cts_line`
  metrics, `load_phases`, `warnings`, `first_error`,
  `out_def`/`report` stamps, `completed` per the
  quality probe's rule: exit 0 + DEF + CTS summary
  line + report JSON all parse).
- Writer note: `cts` uses `write_def_full` — emits
  GCELLGRID (verbatim from the parsed DEF's
  `gcell_grids`, else `compute_default_grid` fallback)
  which `grus-eda route` consumes via
  `GCellGrid::build`; whether the canonical DEF carries
  a GCELLGRID is itself recorded (the route stage's
  printed grid dims are the evidence).

## Stage 3 — `route` (guide generation)

Runs only when stage 2 `completed`; otherwise
`ran:false, reason:"upstream_cts_not_completed"`.

```
grus-eda route \
  --tlef <TLEF> --lef <LEF> \
  --def  runs/flow-integration-probe/chain-ours/cts/gcd.cts.def \
  --guide-out runs/flow-integration-probe/chain-ours/route/gcd.ours.guide \
  --layer-adjust 0.3
```

- `route` internally runs `estimate_congestion` +
  `route_design` + `build_guides` + `write_guides`
  (main.rs `Commands::Route`) — the congestion probe's
  `route` arm verbatim except `--def` is the post-CTS
  DEF and `--guide-out` lands in this probe's scratch.
- `--layer-adjust 0.3` is the committed gf180 surface
  (`emit_congestion_probe.LAYER_ADJUST`).
- Record → `chain-ours/route/route.json` —
  `parse_congestion_stdout(stdout)` metric groups
  (grid/totals/congestion_metrics/runtime/guide) +
  `out_guide` stamp; `completed` = exit 0 + guide
  present + `Guide:` line parsed
  (`congestion_probe.probe_completed("route")` rule).
- **Q2 evidence**: the post-CTS design has more
  instances (clock tree), more nets (clock
  subnets + sink nets), and possibly a different
  GCELLGRID than the no-CTS `gcd.ref.def` run — the
  printed grid dims, totals, and the emitted guide's
  own census (`guides.ours`) are compared against the
  congestion probe's committed no-CTS values in
  `comparison.md`.

## Stage records and the completion matrix

Each `<stage>.json` is self-contained
(`{stage, ran, reason, argv, exit_code, runtime_ms,
timed_out, inputs[], outputs{}, metrics, warnings,
first_error, record_path, completed}`); a stage that
never ran still gets a record so the census can show
*where* the chain stopped. `chains.ours.completion`
in the census is `{place, cts, guide}` →
`completed|failed|skipped|not_run` + reason — the
per-stage completion matrix row for the ours chain.

## Reference-chain provenance (no re-measurement)

The reference chain's construction inputs are the
committed artifacts only:

- Placement: `runs/placement-probe/ref/gcd.ref.def`
  (hash-pinned, provenance only — **not** re-run, not
  consumed by routing).
- CTS: `runs/cts-probe/ref/gcd.cts.def` — the
  TritonCTS post-CTS DEF, hash-pinned against
  `cts_probe_census.json`; consumed by `chain-ref`
  (see `routing.md`). Its construction (OpenROAD
  `clock_tree_synthesis` on `gcd.ref.def`) is **not**
  re-measured — the spec's honesty rule.
- Only routing (`global_route` + `detailed_route`)
  and analysis are freshly run for the reference side.
