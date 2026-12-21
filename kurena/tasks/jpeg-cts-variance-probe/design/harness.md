# jpeg-cts-variance-probe — Harness

Five committed code/script files plus two committed
Tcl scripts do all the work; everything else is
capture output under the gitignored run directory.

- `tests/designs/jpeg/cts_variance_probe.sh` — phase
  harness: `all|artifacts|ours|ref|analyze|geometry|
  compare|comparison|census`, bash `set -euo
  pipefail`, absolute repo-root resolution,
  docker/colima re-exec guard for the two container
  phases (`ref`, `analyze`), `run_openroad`/
  `write_tcl`/`skip_unless_artifacts_ok` helpers,
  per-phase invalidators. Structure copied from
  `cts_probe.sh`.
- `tests/designs/jpeg/emit_cts_variance_probe.py` —
  stdlib-only emitter: path resolution,
  `input_specs()`/`measure_inputs`/`content_check`/
  `artifacts_verdict`, host `grus-eda cts` stage
  runners, container-capture parsers, geometry
  driver, Q1–Q4 statistics, comparison + census
  emission. Subcommands: `artifacts`, `ours`,
  `geometry`, `compare`/`comparison`, `census`.
- `tests/designs/jpeg/cts_variance_probe_ref.tcl` —
  jpeg TritonCTS, run verbatim (see `engines.md`).
- `tests/designs/jpeg/cts_variance_probe_ref_picorv32.tcl`
  — picorv32 TritonCTS, run verbatim.
- `tests/designs/jpeg/cts_variance_probe_census.json`
  — written by `census` after a real run; the
  compact committed record.

## Path resolution

Identical discipline to `cts_probe.sh`:

- `REPO_ROOT` = the jpeg design dir's parent's
  parent; `PDK_HOST_ROOT` from `PDK_ROOT` env
  (default `~/.ciel`).
- `DP = tests/designs/jpeg/runs/cts-variance-probe/`
  — every byte of large output lives here
  (`tests/designs/jpeg/runs/` is gitignored). All
  four legs' outputs live under this one tree,
  including picorv32's — the probe is
  self-contained in `tests/designs/jpeg/`;
  picorv32 paths appear only as read-only inputs
  and as the `runs/cts-variance-probe/picorv32/`
  output prefix.
- Container mounts (host re-exec guard): `-v
  REPO_ROOT:/work -v PDK_HOST_ROOT:/pdk -e
  PDK_ROOT=/pdk -w /work/tests/designs/jpeg` —
  container paths are `/work/tests/designs/jpeg/…`,
  `/work/tests/designs/picorv32/…` (read-only
  inputs), `/work/tests/designs/…` for the shared
  geometry libraries (read-only), and
  `/pdk/sky130A/…`.
- PDK files: `libs.ref/sky130_fd_sc_hd/{lib/
  sky130_fd_sc_hd__tt_025C_1v80.lib, lef/
  sky130_fd_sc_hd.lef, techlef/
  sky130_fd_sc_hd__nom.tlef}`. The OpenRCX rules
  file is **not** an input — no
  `extract_parasitics` runs.
- Host-side geometry imports: the emitter inserts
  `tests/designs/` on `sys.path` (alongside the
  gf180 dir, same trick `emit_cts_probe.py` uses
  for `GF180_DIR`) and imports
  `route_quality_census` + `antenna_decompose` —
  pure parsers, no side effects at import (verify
  at implementation: both modules are argparse-
  guarded `main()`s; `antenna_decompose` executes
  only regex/stdlib work at module level).

## Run layout (`runs/cts-variance-probe/`)

Same hybrid layout as the sibling: tool-written
products live design-first at `<d>/{ours,ref}/`,
probe-side captures live phase-first at
`{ours,ref,analyze,geometry}/<d>/<e>/`.

```
artifacts/{artifacts.json}
ours/
  cargo-build.{log,exit}
  jpeg/{jpeg.cts.json, jpeg.cts.stdout.log,
        jpeg.cts.stderr.log}
  picorv32/{picorv32.cts.json, picorv32.cts.stdout.log,
            picorv32.cts.stderr.log}
jpeg/ours/{jpeg.cts.ours.def, jpeg.cts.ours.report.json}
picorv32/ours/{picorv32.cts.ours.def,
                picorv32.cts.ours.report.json}
jpeg/ref/{jpeg.cts.def, cts_census.txt, cts_scalars.tcl}
picorv32/ref/{picorv32.cts.def, cts_census.txt,
              cts_scalars.tcl}
ref/
  container_reexec.{log,exit,runtime_s}
  openroad.version.txt
  jpeg/{openroad_cts_ref.{command,exit,runtime_s,log},
        skipped.txt}
  picorv32/{openroad_cts_ref.{…}, skipped.txt}
analyze/
  container_reexec.{log,exit,runtime_s}
  openroad.version.txt
  jpeg/ours/{jpeg.cts.def (staged byte-copy), analyze.tcl,
             openroad_analysis.{…}, analysis_scalars.tcl,
             sink_arrivals.tsv, clk_cells.tsv,
             node_pins.tsv, skipped.txt}
  jpeg/ref/{…identical layout…}
  picorv32/ours/{picorv32.cts.def, …}
  picorv32/ref/{…}
geometry/
  jpeg.ours.json  jpeg.ref.json
  picorv32.ours.json  picorv32.ref.json
  geometry_index.json
compare/comparison.json
```

(`openroad_cts_ref`/`openroad_analysis` are the
`run_openroad` prefixes; the `.command/.exit/
.runtime_s/.log` quartet plus `skipped.txt` land in
the phase dirs.)

## Pinned inputs (`emit_cts_variance_probe.py artifacts`)

`input_specs()` groups, per design `d ∈ {jpeg,
picorv32}` — the sibling's set **plus** the CTS
probe census as an oracle:

| group | entries | oracle |
|---|---|---|
| `pdk` | 3 sky130_fd_sc_hd files | stamped |
| `committed` | `jpeg.sdc`, `picorv32.sdc` | `jpeg.sdc` oracle-matched vs `flow_probe_census.json` sha256 `7e968b71…`; `picorv32.sdc` authoring-time pin — reuse `emit_cts_probe.PINNED_PICO_SDC_SHA256` (`9aec84e0…`) |
| `committed_oracle` | `jpeg.reference.json`, `picorv32.reference.json`, `picorv32.cts.reference.json`, `flow_probe_census.json`, `flow_ablation_probe_census.json`, `flow_integration_probe_census.json`, **`cts_probe_census.json`** | presence-checked; recorded sha256s serve as oracles (DEF hashes in its `drift` block, SDC/placed-DEF hashes in `inputs.files[]`) |
| `provenance_input` | `jpeg.placed.def`, `picorv32.placed.def` | gitignored, seeded; sha256-oracle vs the committed sibling censuses (`290ff163…` jpeg via `flow_probe_census.json`; `538df08e…` picorv32 via `flow_ablation_probe_census.json` group `cts_input`) + DEF header content-check vs `<d>.reference.json` |
| `drift_baseline` | `picorv32.cts.def`, `picorv32.cts.ours.{def,report.json}` | stamped only — informational, never gating |

Consumed-group guard: every stage consumes `pdk` +
`committed` + `provenance_input` for its design;
`committed_oracle`/`drift_baseline` gate nothing
(their absence degrades the recheck/determinism
sections to `null`+reason — except the oracle JSONs
themselves, whose absence means oracles cannot
resolve → verdict `missing`).

## Emit subcommands

- `artifacts` — `measure_inputs` + `content_check`
  + verdict → `artifacts.json`. Idempotent.
- `ours` — per design: guarded on verdict + placed
  DEF + `.sdc` + built binary → one `grus-eda cts`
  subprocess (no timeout), then the stage record
  (argv, exit, runtime_ms, `parse_cts_stdout`,
  `parse_report_json`, `cts_first_error`, out_def
  stamp + sha256, composition link). jpeg and
  picorv32 independent.
- `geometry` — per leg: guarded on artifacts
  verdict + staged DEF + clk_cells/sink_arrivals
  TSVs + PDK LEF → DEF/LEF geometry extraction →
  `geometry/<d>.<e>.json` + `geometry_index.json`.
  Degrade-never-fail per leg (`skipped.txt`-style
  reason in the leg record, never an exception).
- `compare`/`comparison` — every stage/capture +
  geometry record → `compare/comparison.json`;
  degrade-never-fail.
- `census` — projects comparison → committed
  `cts_variance_probe_census.json`.

## Shell phases

`cts_variance_probe.sh <phase>`; `all` runs
`artifacts` → `ours` → `ref` → `analyze` →
`geometry` → `compare` → `census`. The two
container phases re-exec inside the pinned image
on the host; inside the container the phase body
runs directly. `ours`, `geometry`, `compare`,
`census` are host phases. `ours` does
`cargo build --release -p grus-eda` once
(failure recorded; stages still attempted →
`binary_missing`).

Per-phase invalidators drop downstream captures
before each run (`invalidate_*` functions;
`container_reexec.*` excluded inside the
container): `artifacts` invalidates everything;
`ours` invalidates analyze-ours + geometry +
compare; `ref` invalidates analyze-ref +
geometry + compare; `analyze` invalidates all of
geometry + compare; `geometry` invalidates
compare.

## Reused helpers (verified pure, never modified)

Import surface — each verified free of
path-bound constants before import (same rule as
`emit_flow_probe.py`/`emit_cts_probe.py`):

- gf180mcu modules (`tests/designs/gf180mcu/`):
  `emit_reader_probe` (`iso_now`, `sha256_file`,
  `read_json`, `read_text`, `logical_path`,
  `tool_version`), `emit_placement_probe`
  (`inum`, `fnum`, `probe_warnings`,
  `first_error_with_stream`,
  `parse_check_placement`, `logical_argv`,
  `container_path`, `parse_def_counts`),
  `emit_cts_probe` (`parse_cts_stdout`,
  `parse_load_phases`, `parse_report_json`,
  `cts_first_error`, `parse_scalars`,
  `parse_census_file`, `_def_units_or_none`,
  `RE_SKEW_TABLE`, `CTS_PHASES`),
  `emit_cts_quality_probe` (`RE_ANALYZE_BEFORE`,
  `RE_ANALYZE_TIME`, `_check_block`),
  `emit_drt_probe` (as needed).
- jpeg sibling `emit_cts_probe.py` — the
  path-independent pure helpers:
  `parse_sink_arrivals`, `parse_clk_cells`,
  `_percentile`, `arrival_stats`, `_is_dummy_cell`,
  `build_topology`, `parse_analyze_stages`,
  `_staged_def_info`-class stamp helpers,
  `_leg_metrics`, `PINNED_PICO_SDC_SHA256`,
  `EXPECTED_REPORT_KEYS`-class constants, the
  `first_blocking_class` taxonomy table (ported,
  not imported — it is bound to the sibling's
  leg graph). Anything bound to the sibling's
  `DP`/run layout is reimplemented locally.
- jpeg sibling `emit_flow_probe.py` —
  path-independent pure helpers + the
  jpeg-dir-bound helpers that resolve
  identically here (`rel_design`, `cap_exit`,
  `log_tail`, `_file_stamp`, `_output_stamp`,
  `_input_stamp`, `_build_block`, `_not_ran_stage`,
  `_stage_rec`, `_run_grus`,
  `_classify_grus_failure`) — same `HERE`, same
  bindings as the sibling emitter.
- `tests/designs/route_quality_census.py` +
  `tests/designs/antenna_decompose.py` — DEF/LEF
  geometry libraries (see `measurement.md`).
- New jpeg-local code: `node_pins.tsv` parser,
  DEF clock-net geometry extraction, wire-
  segment distributions, slope/correlation
  statistics, nested-ANOVA variance
  decomposition, residual-structure tests,
  determinism/reference-recheck projections,
  `first_blocking_class` (ported taxonomy +
  `def_geometry`).

## Pins, determinism, invalidation

- Container image pinned `ghcr.io/librelane/
  librelane:3.0.16` (recorded via
  `openroad.version.txt` per phase dir).
- grus-eda argv are fixed literals per design —
  the only variables are the design's own paths;
  zero flag overrides.
- Determinism claims limited to: same inputs +
  same image ⇒ same stage records modulo
  wall-clock fields; all four post-CTS DEF
  sha256s recorded and drift-compared against
  `cts_probe_census.json` `drift.*.fresh_def_
  sha256` — `reference_measured`, never an
  oracle gate (a diff is a recorded finding;
  the measurement still proceeds on the fresh
  DEFs).
- Invalidation: re-run `artifacts` after input
  changes; verdict/`skip_unless_artifacts_ok`
  refuse downstream phases on missing/
  mismatched inputs; deleting
  `runs/cts-variance-probe/` resets the probe.

## No-timeout rule (spec-mandated, sibling precedent)

The jpeg emitter calls grus-eda stages and
`run_openroad`/docker re-exec with **no
subprocess timeout**; `timed_out: false` stays
in stage records for schema parity;
`runtime_ms`/`runtime_s` recorded verbatim. A
genuinely hung stage blocks the phase (visible
via `kurena wait`) — honest measurement, not a
misclassified failure.
