# jpeg-cts-variance-probe — Implementation steps

Ordered so each step is independently verifiable.
All probe files live in `tests/designs/jpeg/`; all
run output under gitignored
`tests/designs/jpeg/runs/cts-variance-probe/`.
Reference templates: `cts_probe.sh` +
`emit_cts_probe.py` + `cts_probe_ref*.tcl`
(same directory — structure, helpers, marker
discipline), `route_quality_census.py` +
`antenna_decompose.py` (`tests/designs/` — DEF/LEF
geometry libraries).

## Step 0 — Pre-flight input check (no code)

Confirm in the worktree: `jpeg.placed.def`,
`picorv32.placed.def`, `picorv32.cts.def`,
`picorv32.cts.ours.{def,report.json}` present
(gitignored but seeded); committed `jpeg.sdc`,
`picorv32.sdc` (sha256 == `PINNED_PICO_SDC_SHA256`,
`9aec84e0…`), `jpeg.reference.json`,
`picorv32.reference.json`, `picorv32.cts.
reference.json`, `flow_probe_census.json`,
`flow_ablation_probe_census.json`,
`flow_integration_probe_census.json`,
**`cts_probe_census.json`** present; PDK trio
under `$PDK_ROOT/sky130A`; sky130 LEF readable
by `route_quality_census.parse_lef_macros`
(smoke: parse it once, count macros > 0).
Record sha256 of the two placed DEFs vs the
committed oracles (`290ff163…` jpeg via
`flow_probe_census.json`; `538df08e…` picorv32
via `flow_ablation_probe_census.json` group
`cts_input`). Any miss → stop; the probe
hard-fails `artifact_acquisition` by design.

## Step 1 — `cts_variance_probe_ref.tcl` + `cts_variance_probe_ref_picorv32.tcl`

Verbatim-inherit `cts_probe_ref.tcl` /
`cts_probe_ref_picorv32.tcl`: copy each file,
change only the three `/work/` output paths
`runs/cts-probe/<d>/ref/` →
`runs/cts-variance-probe/<d>/ref/` and the
header comment (probe name, phase driver
`cts_variance_probe.sh ref`). Recipe body,
input paths, report surface, census, scalars,
`write_def` — byte-identical.

Verify: `diff` jpeg script vs
`cts_probe_ref.tcl` shows only path/comment
lines; picorv32 likewise. Record the diff
summary for `tcl_inheritance` evidence. Do
**not** run yet.

## Step 2 — `cts_variance_probe.sh` skeleton + host phases

Copy `cts_probe.sh`: shebang/`set -euo
pipefail`, repo-root + `PDK_HOST_ROOT`
resolution, `DP=tests/designs/jpeg/runs/
cts-variance-probe`, phase dispatch
(`all|artifacts|ours|ref|analyze|geometry|
compare|comparison|census`), docker/colima
re-exec guard for `ref`/`analyze`,
`run_openroad`/`write_tcl`/
`skip_unless_artifacts_ok`/`design_paths`
helpers, per-phase invalidators extended for
the `geometry` phase (geometry invalidates
compare; analyze invalidates geometry+compare).

`phase_artifacts`: `python3
emit_cts_variance_probe.py artifacts` →
verdict; non-`ok` → print + invalidate
everything (no regen — same intentional
divergence from gf180's upstream-rerun).

`phase_ours`: `cargo build --release -p
grus-eda` once → `emit_cts_variance_probe.py
ours`.

`phase_geometry` (host, no container): guard
on verdict → `emit_cts_variance_probe.py
geometry`.

Stub `ref`/`analyze`/`compare`/`census`
bodies initially.

## Step 3 — `emit_cts_variance_probe.py` core: paths + inputs + verdict

Port from `emit_cts_probe.py` (same directory
— import its pure helpers, reimplement its
`DP`-bound ones locally):

- Path constants: `JPEG_DIR`, `PICO_DIR`,
  `DP = runs/cts-variance-probe`, per-design
  placed DEF/SDC/ref-JSON paths,
  `REF_TCL_JPEG`/`REF_TCL_PICO` → the new Tcl
  names, `CTS_PROBE_CENSUS =
  HERE/"cts_probe_census.json"`, `LEF` (pdk),
  geometry/comparison output paths.
- `sys.path` inserts: `GF180_DIR` (same trick)
  + `HERE.parent` (`tests/designs/`) for
  `route_quality_census`/`antenna_decompose`.
- `input_specs()` per `harness.md` table —
  sibling set + `cts_probe_census.json` in
  `committed_oracle`.
- `content_check`/`expected_sha256`/
  `measure_inputs`/`artifacts_verdict` — port;
  reuse `emit_cts_probe.PINNED_PICO_SDC_SHA256`
  by import for the picorv32.sdc pin.
- Imports (verify pure before use): gf180
  helpers as in `emit_cts_probe.py`; jpeg
  sibling `emit_cts_probe` pure functions
  (`parse_sink_arrivals`, `parse_clk_cells`,
  `_percentile`, `arrival_stats`,
  `_is_dummy_cell`, `build_topology`,
  `parse_analyze_stages`,
  `_scalars_typed`-class helpers,
  `_leg_metrics`, `PINNED_PICO_SDC_SHA256`);
  `emit_flow_probe` jpeg-dir-bound helpers
  (same `HERE` → identical bindings);
  `route_quality_census` +
  `antenna_decompose` geometry functions.
- `NOT_RUN` list per overview.

Test: `python3 emit_cts_variance_probe.py
artifacts` → `artifacts/artifacts.json`
verdict `ok`.

## Step 4 — `ours` stage runners + `emit ours`

Local `_run_cts(design)` variant (sibling's is
`DP`-bound): same argv literals, outputs to
`runs/cts-variance-probe/<d>/ours/`, no
timeout, `timed_out:false`, same parse calls
(`parse_cts_stdout`, `parse_report_json`,
`cts_first_error`), out_def stamp + sha256 +
`composition_link`. jpeg/picorv32 independent.

Test: `bash cts_variance_probe.sh ours` → two
`*.cts.json` + `*.cts.ours.def` +
`*.report.json` per design; picorv32 `sinks`
== 1597, jpeg == 4375 sanity.

## Step 5 — `ref` + `analyze` Tcl generation + phases

- `phase_ref`: per design, guard on verdict +
  placed DEF + SDC + committed Tcl + PDK →
  `run_openroad cts_variance_probe_ref{
  ,_picorv32}.tcl` prefix `openroad_cts_ref`
  in `ref/<d>/`; per-design `skipped.txt`.
- `write_analysis_tcl(leg_dir, def_path,
  sdc_path)` in the shell heredoc: sibling
  template **verbatim** through
  `check_placement` (copy the block from
  `cts_probe.sh` unchanged — including the
  `set_propagated_clock`-before-
  `estimate_parasitics` ordering comment) plus
  the new `node_arrivals` stage between
  `metrics` and `instance_census` per
  `analysis.md` (clk* inst enumeration →
  `node_pins.tsv` rows `inst port iotype net
  arrival|-`; sta-side resolution via
  `all_instances` name map + `get_pins -of` +
  `port_name` match + `arrival_max_rise` in
  `catch`; `NODE_PINS_*` counters; degrade to
  `-` arrivals + status field, never stage
  failure). `ANALYZE_STAGES` gains
  `node_arrivals`.
- `phase_analyze`: stage byte-copies, generate
  four `analyze.tcl`s, one `run_openroad` per
  leg (ref legs first within each design —
  sibling `ANALYZE_ORDER`).

Implementer note: the sta-side pin accessor
is the one unverified piece — probe it on the
pinned image first with a scratch Tcl under
`runs/` (never committed); record the working
form in `analysis.md`'s accessor field. If
`get_pins -of` rejects the sta instance or
arrivals come back empty for all clk pins,
ship db-side rows with `-` and
`node_pins.status: arrivals_unavailable`.

Test `bash cts_variance_probe.sh ref` then
`analyze`: expect 2 ref DEFs + 4 analysis
legs; jpeg ref DEF sha256 == `7ef405eb…` is
the first determinism check; `node_pins.tsv`
row counts ≈ 2–3× clk cell counts.

## Step 6 — `geometry` phase + per-leg extraction

`emit_cts_variance_probe.py geometry`:

- Per leg guard (verdict + staged DEF +
  clk_cells/sink_arrivals parsed + LEF) →
  `geometry/<d>.<e>.json` + `geometry_index.
  json`; per-leg degrade (`ok:false`+reason).
- Implement per `measurement.md` "Geometry
  extraction": parse_placed_components +
  parse_def_pins + parse_def(def, {}) +
  parse_lef_macros (once, shared); clock-net
  set from `build_topology`; driver/pin-point
  resolution via `cell_pin_point`; per-net
  `{level, driver, master, star_um, hpwl_um,
  edges[], load classes}` + sink pin-point
  map. Load classes via inst ∈ clk_cells +
  sink-row suffix match.
- Sanity self-checks recorded per leg:
  resolved_nets/nets ratio, unresolved pin
  reasons histogram, sink_points_resolved vs
  `sink_pins`, `clk` port net exclusion count.

Test: `python3 emit_cts_variance_probe.py
geometry` → four JSONs; spot-check jpeg ref
`clknet_*` star_um magnitudes vs
`clock_net_hpwl_dbu/608` (~89k dbu ≈ 89 µm
mean — same order expected).

## Step 7 — Q1–Q4 statistics + `compare`/`census`

- Parsers: reuse sibling's (`parse_scalars`,
  `parse_census_file`, `RE_SKEW_TABLE`,
  `parse_check_placement`+`_check_block`,
  `parse_analyze_stages`, `parse_sink_
  arrivals`, `parse_clk_cells`, `arrival_
  stats`, `_percentile`, `build_topology`,
  `_is_dummy_cell`, `_leg_metrics`) + new
  `parse_node_pins`.
- New statistics per `measurement.md`:
  per-level wire distributions (Q1),
  pin_level + leaf_net slopes with
  Pearson/Spearman (Q2), nested-ANOVA
  decomposition with `ss_sum_check` (Q3),
  residual spatial/structural tests with
  fixed-seed permutation (Q4), `cross_design`
  synthesis (Q5).
- `determinism` + `reference_recheck.
  surface_identity` projections vs committed
  `cts_probe_census.json` (oracles in
  `census.md`).
- `first_blocking_class` — ported taxonomy +
  `def_geometry`.
- `cmd_census` → committed
  `cts_variance_probe_census.json` (atomic
  write; < 1 MB).

Test: `python3 emit_cts_variance_probe.py
compare` → JSON validates; spot-check jpeg
`measurement.ours.slope_evidence.pin_level.
slope_ps_per_um` vs `…ref…` — the sign/magnitude
is the deliverable, not a gate.

## Step 8 — Full run + docs/results entry

`bash tests/designs/jpeg/cts_variance_probe.sh
all`. Then:

- `docs/results/2026-12.md`: dated entry —
  date, designs, per-engine Q1–Q4 headline
  numbers, deltas, determinism/recheck
  results, `first_blocking_class`, runtime.
  Divergent/unexpected values logged with root
  cause (they are the deliverable). Include the
  mechanism interpretation the spec asks for
  (geometry vs buffering evidence per design,
  incl. the picorv32 inversion check).
- `docs/results.md`: month table entry count +
  latest-entry list line, same commit
  (`rg -c "^#{2,3} 2026-" docs/results/2026-12.md`
  per the file's own rules).
- Commit `cts_variance_probe.sh`,
  `emit_cts_variance_probe.py`, both Tcl
  scripts, `cts_variance_probe_census.json`,
  docs entries — explicit paths only, never
  `git add -A`.

## Step 9 — Self-review checklist before handoff

- [ ] `diff` each ref Tcl vs its `cts_probe_ref*`
      sibling = paths + comments only.
- [ ] All four `analyze.tcl`s identical modulo
      `/work/` tokens (`tcl_identical_modulo_
      input_paths: true`); `tcl_inheritance`
      recorded.
- [ ] `composition_link_ok` true for both ours
      legs.
- [ ] `sink_pins` == 4375 (jpeg) / 1597
      (picorv32) on all four legs;
      `surface_identity` deltas vs
      `cts_probe_census.json` all ~0.
- [ ] `determinism.identical` recorded for all
      four DEFs (expected true; diff = finding).
- [ ] `ss_sum_check` passes on all legs;
      `depth_nonuniform` absent (or recorded).
- [ ] No timeouts; `timed_out:false` literals.
- [ ] No production Rust / Cargo.* / other-probe
      files touched; `git status` shows only
      spec `## Files`.
- [ ] `not_run` lists every spec non-goal.
- [ ] Census < 1 MB; TSVs/DEFs/geometry edge
      lists only under `runs/`.
- [ ] `node_pins` accessor + status recorded
      per leg (resolved or `arrivals_unavailable`).

## Step 10 — Review-correction pass (if review rejects)

Same discipline as the sibling: measurement
legs (`ours`/`ref`/`analyze`/`geometry`) are
never re-run for doc/pinning corrections —
only cheap projection subcommands
(`artifacts`, `compare`, `census`) re-run;
`git diff` the census to prove measured
numbers unchanged.
