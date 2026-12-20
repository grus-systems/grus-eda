# jpeg-flow-probe — Implementation steps

Ordered so each step is independently verifiable and the
first real run happens as early as possible. Mirrors the
picorv32 probe's step order with the jpeg deltas
(derived SDC, in-probe TritonCTS, no-timeout, density
0.6, `tritoncts` class).

## Step 1 — `flow_probe_cts_ref.tcl` (committed script)

Write the committed Tcl per `cts_ref.md`: `generate_cts_ref.sh`
step A verbatim modulo paths — pinned reads
(`/pdk/sky130A/...`, `/work/tests/designs/jpeg/...`),
`pre`-array instance snapshot, the one-line
`clock_tree_synthesis -root_buf sky130_fd_sc_hd__clkbuf_16
-buf_list "…clkbuf_8 clkbuf_4 clkbuf_2" -wire_unit 20`,
`repair_clock_nets`, `set_wire_rc -layer met2` +
`estimate_parasitics -placement`, the report surface,
the latency loop, the inserted-instance census →
`chain-ref/cts_census.txt`, the clock-net HPWL + DEF
scalars → `chain-ref/cts_scalars.tcl`, `write_def` →
`chain-ref/jpeg.cts.def`, `exit`.
Dry-run it once inside the container on `jpeg.placed.def`
**as a smoke test only** (script copy with output paths
redirected to a scratch dir, not the probe layout) to
shake out Tcl errors before the harness exists — record
the smoke run in the results entry as a non-census check.
AGENTS.md E0 lessons: `== 0`, one command per line.

## Step 2 — `emit_flow_probe.py` skeleton + `artifacts`

- Path resolution, `RUNS` tree, `input_specs()` table
  (incl. `derived` group), `measure_inputs`,
  content-checks vs `jpeg.reference.json`, verdict.
- SDC derivation: `derived/jpeg.cts.sdc` = `jpeg.sdc` +
  `set_propagated_clock [get_clocks core_clk]`, written
  before verdict computation, sha256-recorded.
- `chain_inputs_reason` consumed-input checks incl. the
  derived file.
- Verify: `python3 emit_flow_probe.py artifacts` →
  `artifacts.json` verdict `ok` on this worktree (the
  gitignored DEFs are present via worktree_seed); confirm
  sha256_16 prefixes match `tests/designs/README.md`
  recorded values (`floorplan 3ef910ed8da1360c`,
  `placed 290ff163998697aa`, `reference.json
  7755d82350ecb36c`).

## Step 3 — `chain-pre`/`chain-post` + host stages

- `_run_grus` wrapper **without** the picorv32
  `PROBE_TIMEOUT_S` timeout (`timed_out: false` kept for
  schema parity).
- `place --tlef/--lef/--def/--out-def --target-density 0.6`,
  `cts --tlef/--lef/--lib/--def/--sdc/--def-out/--report`
  zero-override argv (derived propagated SDC),
  composition-hash recording via `inputs[]`/`outputs[]`
  stamps, per-stage `.json` records + `.stdout.log`/
  `.stderr.log` captures.
- Reused parsers: `parse_place_metrics`, cts report
  parsers — imported from gf180 modules per `harness.md`.
- Verify: `emit chain-pre` runs place+cts on jpeg;
  inspect `converged`/`iterations`/`final_overflow` and
  cts report (sinks ≈ 4,375 expected) — **this is already
  Q1+Q2 evidence** even before the container legs exist.

## Step 4 — `flow_probe.sh` + container legs (dp/route/ref/analyze)

- Shell phases per `harness.md`; `run_openroad`
  re-exec pattern copied from picorv32's shell.
- Generated Tcl: `dp_ours.tcl` + `hpwl_ours.tcl` +
  `hpwl_ref.tcl` (the three-process dp leg),
  `route_ours.tcl`, `chain_ref.tcl` (DP→GR→DRT tail),
  `analyze_a.tcl`/`analyze_b.tcl` — same `write_tcl`
  generators, jpeg paths.
- `chain-ref` phase: `openroad_cts_ref` runs
  `flow_probe_cts_ref.tcl` verbatim → `jpeg.cts.def` +
  `cts_census.txt`/`cts_scalars.tcl` + report surface →
  `chains.ref.cts_generation` record (parsed via
  `parse_census_file`/`parse_scalars` + cts log regexes);
  `openroad_drt` process with `skipped.txt` guard.
- Staged byte-copies with `matches_source` hash checks.
- Verify each phase standalone before `all`.

## Step 5 — `compare`/`census`

- `comparison.json` assembly (shape per `census.md`),
  degrade-never-fail, `first_blocking_class` classifier
  **with the `tritoncts` class** in the documented
  position.
- `cts_comparison` = ours cts report vs parsed
  `cts_generation` (`reference_measured` label).
- `guide_comparison` incl. `committed_reference` census of
  `jpeg.guide`.
- `flow_probe_census.json` emission.
- Verify: run `all` end-to-end (expect long wall time —
  DRT dominates); census must populate every acceptance
  datum or carry `null`+reason.

## Step 6 — Docs

- `docs/results/2026-12.md` entry: date, design, both
  chains' outcomes verbatim (failed legs logged with root
  cause — they are the deliverable), runtimes, what was
  not run; bump month count in `docs/results.md` + index
  line.
- `docs/benchmarks.md` jpeg flow-composition runtimes —
  only the stages actually captured.
- `tests/designs/README.md` jpeg section: probe files,
  prerequisites (`generate_ref.sh` steps for the
  gitignored DEFs), scope sentence.

## Step 7 — Verify lanes

- `cargo test --workspace --profile verify` + clippy —
  no Rust changes expected; run to prove the diff is
  inert to the workspace.
- Shell/python syntax checks on the new files; Tcl smoke
  already covered in step 1.
- Confirm diff scope: only `tests/designs/jpeg/` additions,
  `docs/`, `kurena/tasks/jpeg-flow-probe/design/` — no
  modifications to picorv32/gf180 harnesses, no commits
  of run outputs.
