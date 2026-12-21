# jpeg-cts-probe — Implementation steps

Ordered so each step is independently verifiable. All
probe files live in `tests/designs/jpeg/`; all run output
under gitignored `tests/designs/jpeg/runs/cts-probe/`.
Reference templates: `flow_probe.sh` +
`emit_flow_probe.py` (same directory — structure,
helpers, marker discipline), `cts_quality_probe.sh`
(single-surface analysis Tcl), `generate_cts_ref.sh`
step A (ref recipe).

## Step 0 — Pre-flight input check (no code)

Confirm in the worktree: `jpeg.placed.def`,
`picorv32.placed.def`, `picorv32.cts.def`,
`picorv32.cts.ours.{def,report.json}` present (gitignored
but seeded); committed `jpeg.sdc`, `picorv32.sdc`
(sha256 == `PINNED_PICO_SDC_SHA256`, `9aec84e0…`),
`jpeg.reference.json`, `picorv32.reference.json`,
`picorv32.cts.reference.json`, `flow_probe_census.json`,
`flow_ablation_probe_census.json`,
`flow_integration_probe_census.json` present; PDK trio
under `$PDK_ROOT/sky130A`. Record sha256 of the two
placed DEFs and compare against the committed census
oracles (`290ff163…` jpeg via `flow_probe_census.json`;
`538df08e…` picorv32 via `flow_ablation_probe_census.json`
group `cts_input`). Any miss → stop; the probe hard-fails
`artifact_acquisition` by design.

## Step 1 — `cts_probe_ref.tcl` + `cts_probe_ref_picorv32.tcl`

Two committed Tcl scripts, `flow_probe_cts_ref.tcl`'s
recipe verbatim modulo paths:

- jpeg: copy `flow_probe_cts_ref.tcl`; change only the
  three output paths `runs/flow-probe/chain-ref/` →
  `runs/cts-probe/jpeg/ref/` (census txt, scalars tcl,
  write_def target); update the header comment (probe
  name, phase driver `cts_probe.sh ref`, input
  `jpeg.placed.def`+`jpeg.sdc` unchanged). The
  `read_def`/`read_sdc`/PDK paths are already correct.
- picorv32: same body; `read_def
  /work/tests/designs/picorv32/picorv32.placed.def`,
  `read_sdc /work/tests/designs/picorv32/picorv32.sdc`,
  outputs under
  `/work/tests/designs/jpeg/runs/cts-probe/picorv32/ref/`
  (basename `picorv32.cts.def`); header comment notes it
  reads picorv32 inputs read-only from the jpeg probe
  tree.

Verify by inspection: `diff` jpeg script vs
`flow_probe_cts_ref.tcl` shows only path/comment lines;
picorv32 script vs jpeg script shows only path/comment
lines. Do **not** run yet (needs the harness).

## Step 2 — `cts_probe.sh` skeleton + `artifacts`/`ours` phases

Copy `flow_probe.sh` structure: shebang/`set -euo
pipefail`, repo-root + `PDK_HOST_ROOT` resolution,
`DP=tests/designs/jpeg/runs/cts-probe`, phase dispatch,
docker/colima re-exec guard (needed for `ref`/`analyze`
— stub bodies initially), `run_openroad`/`write_tcl`/
`skip_unless_artifacts_ok` helpers (copy verbatim from
`flow_probe.sh`), per-phase invalidators.

`phase_artifacts`: `python3 emit_cts_probe.py artifacts`
→ verdict; on non-`ok` print verdict + exit (no regen —
divergence from gf180's upstream-rerun behavior is
intentional: there is no upstream probe to rerun; the
inputs are external artifacts).

`phase_ours`: `cargo build --release -p grus-eda` once
(log+exit captured, nonzero tolerated — stages record
`binary_missing`) → `python3 emit_cts_probe.py ours`.

## Step 3 — `emit_cts_probe.py` core: paths + inputs + verdict

Port from `emit_flow_probe.py` (same directory — reuse
by import for path-independent helpers, reimplement
jpeg-flow-bound ones locally):

- Path constants: `JPEG_DIR`, `PICO_DIR =
  tests/designs/picorv32`, `DP`, per-design placed DEF /
  SDC / ref-JSON paths, `REF_TCL_JPEG`,
  `REF_TCL_PICO`, ours output dirs.
- `input_specs()` per `harness.md` table (pdk ×3,
  committed SDCs ×2, committed_oracle JSONs, provenance
  placed DEFs ×2, drift_baseline picorv32 artifacts).
- `content_check`: `direct_input`/`provenance_input` →
  DEF header counts vs `<d>.reference.json`
  (`placement.parse_def_counts` — reuse);
  `committed` `jpeg.sdc` → oracle sha256 lookup in
  `flow_probe_census.json` `inputs.files[]`
  (`7e968b71…`); picorv32 placed DEF sha256 oracle from
  `flow_ablation_probe_census.json` `inputs.files[]`
  group `cts_input`. Oracle resolution failure →
  `missing`, never skip.
- `expected_sha256`: census-oracle table as above plus
  the `picorv32.sdc` authoring-time pin
  (`PINNED_PICO_SDC_SHA256`, harness.md) — returns
  `(pin, oracle_source, True)` for
  `("committed", "picorv32.sdc")` so the census entry
  carries non-null `expected_sha256`/`match`.
- `measure_inputs`, `artifacts_verdict`,
  `chain_inputs_reason`-equivalent guards.
- Imports (verify pure before use — same rule as
  `emit_flow_probe.py`): gf180mcu `emit_reader_probe`
  (`iso_now`, `sha256_file`, `read_json`, `read_text`,
  `logical_path`, `tool_version`), `emit_placement_probe`
  (`inum`, `fnum`, `probe_warnings`, `first_error_with_
  stream`, `parse_check_placement`, `logical_argv`,
  `container_path`, `parse_def_counts`),
  `emit_cts_probe` (`parse_cts_stdout`,
  `parse_load_phases`, `parse_report_json`,
  `cts_first_error`, `parse_scalars`, `parse_census_file`,
  `_def_units_or_none`, `RE_SKEW_TABLE`, `CTS_PHASES`),
  `emit_cts_quality_probe` (`RE_ANALYZE_BEFORE`,
  `RE_ANALYZE_TIME`, `_check_block`).

Test: `python3 emit_cts_probe.py artifacts` →
`artifacts/artifacts.json` verdict `ok` (Step-0 hashes
already verified — this just mechanizes it).

## Step 4 — `ours` stage runners + `emit ours`

`_run_cts(design)`: guarded stage record — argv literal
(harness.md), `subprocess.run` **no timeout**,
`timed_out:false`, stdout/stderr to per-design logs,
`parse_cts_stdout` + `parse_report_json` +
`cts_first_error`, out_def `{path,bytes,sha256}`,
`composition_link` (sha256 `--def` arg == pinned placed
DEF). jpeg and picorv32 independent — run both, collect
both records even if one fails.

`phase_ours` in `cts_probe.sh` already calls it (Step 2).
Test: `bash cts_probe.sh ours` → two `*.cts.json` +
`*.cts.ours.def` + `*.report.json` per design; picorv32
report `sinks` == 1597 sanity check; jpeg `sinks` ==
4375.

## Step 5 — `ref` + `analyze` Tcl generation + phases

- `write_analysis_tcl(leg_dir, def_path)` — port the
  gf180 `write_analysis_tcl` shape with the stage order
  from `analysis.md`: `read_inputs` →
  `parasitics_placement` → `metrics` (set_propagated_
  clock FIRST → skew reports → wcs → arrival sweep →
  sink_arrivals.tsv → WNS/TNS) → `instance_census`
  (clk_cells.tsv + scalars) → `check_placement` →
  `exit`. Tokens LIB/TLEF/LEF/DEF/SDC; SDC = plain
  `<d>.sdc`. The pin→net accessor ships as db `findInst`
  + MTerm-name match + ITerm `getNet` — `get_nets
  -of_objects` was tried first and returns STA-namespace
  names that never join to the DEF-canonical
  `clk_cells.tsv` names (verified on the pinned image;
  analysis.md records the shipped method).
- `phase_ref`: per design, guard on artifacts verdict +
  placed DEF + SDC + committed Tcl + PDK → stage check
  (DEF present? it's an *output* — no pre-check) →
  `run_openroad cts_probe_ref{,_picorv32}.tcl` with
  prefix `openroad_cts_ref` in `ref/<d>/` → per-design
  `skipped.txt` on guard fail. Two independent
  `run_openroad` calls in one phase (or two sub-phases —
  implementer's choice, both recorded).
- `phase_analyze`: stage byte-copies of the four DEFs
  (sha256 + `matches_source` recorded), generate four
  `analyze.tcl`s, run one `run_openroad` per leg
  (prefix `openroad_analysis`), `skipped.txt` for
  missing sources. Reference legs first within each
  design (matches sibling ordering convention).

Test `bash cts_probe.sh ref` then `bash cts_probe.sh
analyze` — expect 2 ref DEFs + 4 analysis legs; jpeg ref
DEF sha256 == `7ef405eb…` (flow census) is the first
real determinism check.

## Step 6 — Parsers: captures → `comparison.json`

Port + extend:

- Reuse: `parse_scalars`, `parse_census_file`,
  `RE_SKEW_TABLE` master-table parse,
  `parse_check_placement` + `_check_block`,
  `parse_analyze_stages` (`RE_ANALYZE_*`),
  `parse_report_json`, `parse_cts_stdout`,
  `cts_first_error`, `tool_version`.
- New (jpeg-local): `parse_sink_arrivals` (TSV →
  `{pin, arrival, net}`), `parse_clk_cells` (TSV →
  cells with split `|` fields), `arrival_stats`
  (count/min/max/spread/mean/pstdev/p50/p90/p99 +
  per_level), `build_levels` (BFS per census.md),
  `level_loads`, `buffer_mix`, `root_anomaly` detect,
  cross-checks (Tcl counts vs Python counts).
- `cmd_compare`: assemble per-design blocks +
  `comparison.metrics` deltas + `cross_design` +
  `drift` + `reference_recheck` +
  `first_blocking_class` + `warnings` + `not_run` →
  `compare/comparison.json`.

Test: `python3 emit_cts_probe.py compare` → JSON
validates; spot-check jpeg `analysis.ours.metrics.
lat_spread` vs `analysis.ref.metrics.lat_spread`.

## Step 7 — `census` + committed `cts_probe_census.json`

`cmd_census`: project comparison → compact census per
`census.md` schema; write
`tests/designs/jpeg/cts_probe_census.json` atomically.
This file is committed only after a real full run.

## Step 8 — Full run + docs/results entry

`bash tests/designs/jpeg/cts_probe.sh all` (or phase by
phase). Then:

- `docs/results/2026-12.md`: dated entry — date, design
  pair, per-engine skew/latency surface, deltas,
  arrival-distribution findings, drift/recheck results,
  `first_blocking_class`, runtime. Divergent values
  logged with root cause (they are the deliverable).
- `docs/results.md`: one index line.
- Commit `cts_probe.sh`, `emit_cts_probe.py`, both Tcl
  scripts, `cts_probe_census.json`, docs entries —
  explicit paths only, never `git add -A`.

## Step 9 — Self-review checklist before handoff

- [ ] `diff` ref Tcl vs `flow_probe_cts_ref.tcl` = paths
      + comments only; picorv32 variant = same modulo
      design paths.
- [ ] All four `analyze.tcl`s identical modulo the `/work/`
      input-path tokens (`tcl_identical_modulo_def_path: true`).
- [ ] `composition_link_ok` true for both ours legs.
- [ ] `sink_pins` == 4375 (jpeg) / 1597 (picorv32) on all
      four legs.
- [ ] No timeouts anywhere; `timed_out:false` literals.
- [ ] No production Rust / Cargo.* / other-probe files
      touched; `git status` shows only spec `## Files`.
- [ ] `not_run` lists every spec non-goal.
- [ ] Census < 1 MB; TSVs/DEFs only under `runs/`.

## Step 10 — Review-correction pass (post-measurement)

The first implement/verify/review cycle completed: the
probe ran end-to-end, `cts_probe_census.json` and the
results entry are committed, and the human review
accepted the measurement but rejected the design on
three medium + two low documentation/pinning issues.
**No measurement leg re-runs** — `ours`, `ref`,
`analyze`, `compare` outputs under `runs/cts-probe/`
are untouched. Ordered corrections:

1. `emit_cts_probe.py` — add
   `PINNED_PICO_SDC_SHA256 =
   "9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1"`
   (verify `shasum -a 256
   tests/designs/picorv32/picorv32.sdc` matches; it is
   the same value as
   `tests/designs/picorv32/emit_placement_probe.py::
   PINNED_SDC_SHA256`) and return it from
   `expected_sha256()` for `("committed",
   "picorv32.sdc")` with `oracle_resolved: true` and an
   `oracle_source` naming the authoring-time pin.
2. `emit_cts_probe.py` — delete the unused
   `PROBE_TIMEOUT_S = placement.PROBE_TIMEOUT_S`
   binding (and its stale comment — the constant is
   never referenced in this module, unlike
   `emit_flow_probe.py` where it appears in
   failure-class strings) and the unused
   `reexec_block = flow.reexec_block` binding.
3. Re-run only the cheap projection subcommands:
   `python3 emit_cts_probe.py artifacts` then
   `python3 emit_cts_probe.py census` (comparison.json
   is reused from `runs/`; `generated_at` refreshes).
   The committed census changes only in the
   `picorv32.sdc` `inputs.files[]` entry
   (`expected_sha256`/`oracle_source`/
   `oracle_resolved`/`match` become non-null/true) and
   timestamps — **every measured number identical**;
   `git diff` the census to prove it.
4. `docs/results/2026-12.md` — rewrite the
   `**Inputs.**` paragraph: every leg consumed the
   plain committed `<design>.sdc` (jpeg legs
   `jpeg.sdc` oracle-matched vs `flow_probe_census.
   json`; picorv32 legs `picorv32.sdc` authoring-time
   pinned); `jpeg.cts.sdc` is not an input of this
   probe (it is the flow probe's gitignored derived
   run artifact `runs/flow-probe/derived/
   jpeg.cts.sdc`); `picorv32.cts.sdc` is a committed
   input of picorv32's own probes, not this one.
5. `docs/results/2026-12.md` — fix the topology
   level-count wording: jpeg ref has **7 buffer
   levels** (BFS levels 0–6, 607 buffers) with
   sinks+dummies at level 7, not "8 buffer levels"
   (census `level_loads.ref`). All other numbers in
   the entry stay byte-identical.
6. Commit `emit_cts_probe.py`, `cts_probe_census.
   json`, `docs/results/2026-12.md` with explicit
   paths (design docs are committed separately by the
   pipeline); message records that the measurement is
   unchanged and only pinning/docs corrections landed.
