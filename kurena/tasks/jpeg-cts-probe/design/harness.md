# jpeg-cts-probe — Harness

Two committed code files plus two committed Tcl scripts do
all the work; everything else is capture output under the
gitignored run directory.

- `tests/designs/jpeg/cts_probe.sh` — phase harness:
  `all|artifacts|ours|ref|analyze|compare|comparison|
  census`, bash `set -euo pipefail`, absolute repo-root
  resolution, docker/colima re-exec guard for the two
  container phases (`ref`, `analyze`),
  `run_openroad`/`write_tcl`/`skip_unless_artifacts_ok`
  helpers, per-phase invalidators that never leave stale
  evidence. Structure copied from `flow_probe.sh`.
- `tests/designs/jpeg/emit_cts_probe.py` — stdlib-only
  emitter: path resolution, `input_specs()`/
  `measure_inputs`/`content_check`/`artifacts_verdict`,
  host grus-eda stage runners (`_run_cts` per design),
  container-capture parsers (CTS log/report surface,
  analyze markers/scalars/TSVs), comparison + census
  emission, arrival/topology statistics. Subcommands:
  `artifacts`, `ours`, `compare`/`comparison`, `census`.
- `tests/designs/jpeg/cts_probe_ref.tcl` — jpeg
  TritonCTS, run verbatim (see `engines.md`).
- `tests/designs/jpeg/cts_probe_ref_picorv32.tcl` —
  picorv32 TritonCTS, run verbatim.
- `tests/designs/jpeg/cts_probe_census.json` — written by
  `census` after a real run; the compact committed
  record.

## Path resolution

Identical discipline to `flow_probe.sh`:

- `REPO_ROOT` = the jpeg design dir's parent's parent;
  `PDK_HOST_ROOT` from `PDK_ROOT` env (default `~/.ciel`).
- `DP = tests/designs/jpeg/runs/cts-probe/` — every byte
  of large output lives here (`tests/designs/jpeg/runs/`
  is gitignored). **All four legs' outputs live under this
  one tree**, including picorv32's — the probe is
  self-contained in `tests/designs/jpeg/`; picorv32 paths
  appear only as read-only inputs and as the
  `runs/cts-probe/picorv32/` output prefix.
- Container mounts (host re-exec guard): `-v
  REPO_ROOT:/work -v PDK_HOST_ROOT:/pdk -e PDK_ROOT=/pdk
  -w /work/tests/designs/jpeg` — container paths are
  `/work/tests/designs/jpeg/...`,
  `/work/tests/designs/picorv32/...` (read-only inputs),
  and `/pdk/sky130A/...`.
- PDK files: `libs.ref/sky130_fd_sc_hd/{lib/
  sky130_fd_sc_hd__tt_025C_1v80.lib, lef/
  sky130_fd_sc_hd.lef, techlef/
  sky130_fd_sc_hd__nom.tlef}`. The OpenRCX rules file is
  **not** an input — no `extract_parasitics` runs.

## Run layout (`runs/cts-probe/`)

Hybrid layout: tool-written products live design-first at
`<d>/{ours,ref}/` (pinned by the committed Tcl's absolute
`/work` write paths and the grus-eda argv), probe-side
captures live phase-first at `{ours,ref}/<d>/` — see
`_ours_paths`/`_ref_paths` docstrings in the emitter.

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
             sink_arrivals.tsv, clk_cells.tsv, skipped.txt}
  jpeg/ref/{…identical layout…}
  picorv32/ours/{picorv32.cts.def, …}
  picorv32/ref/{…}
compare/comparison.json
```

(`openroad_cts_ref` is the `run_openroad` prefix for each
committed ref Tcl; the `.command/.exit/.runtime_s/.log`
quartet plus `skipped.txt` land in `ref/<design>/`.)

## Pinned inputs (`emit_cts_probe.py artifacts`)

`input_specs()` groups, per design `d ∈ {jpeg,
picorv32}`:

| group | entries | oracle |
|---|---|---|
| `pdk` | 3 sky130_fd_sc_hd files | stamped |
| `committed` | `jpeg.sdc`, `picorv32.sdc` | `jpeg.sdc` oracle-matched vs `flow_probe_census.json` `inputs.files[]` sha256 `7e968b71c0542163…`; `picorv32.sdc` authoring-time sha256 pin — `PINNED_PICO_SDC_SHA256` = `9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1`, the same committed value as `tests/designs/picorv32/emit_placement_probe.py::PINNED_SDC_SHA256` (the file is git-tracked — verify via git; mirrors that probe's pin for the same file rather than adding another census dependency) |
| `committed_oracle` | `jpeg.reference.json`, `picorv32.reference.json`, `picorv32.cts.reference.json`, `flow_probe_census.json`, `flow_ablation_probe_census.json`, `flow_integration_probe_census.json` | presence-checked; their recorded sha256s serve as oracles for the DEF/SDC inputs they cover (the ablation probe's "single source of truth" precedent) |
| `provenance_input` | `jpeg.placed.def`, `picorv32.placed.def` | gitignored, seeded; sha256-oracle vs the committed sibling censuses (`290ff163…` jpeg via `flow_probe_census.json`; `538df08e…` picorv32 via `flow_ablation_probe_census.json` group `cts_input`) + DEF header content-check vs `<d>.reference.json` |
| `drift_baseline` | `picorv32.cts.def` (present in worktrees), `picorv32.cts.ours.def`, `picorv32.cts.ours.report.json` | stamped only — **informational, never gating**: byte/hash drift checks after the run, not stage inputs |

The `picorv32.sdc` pin follows the
`emit_placement_probe.py` authoring-time pattern: a
module constant in `emit_cts_probe.py` returned by
`expected_sha256()` for `("committed", "picorv32.sdc")`
with `oracle_resolved: true` and an
`oracle_source` naming the pin — so the census
`inputs.files[]` entry carries non-null
`expected_sha256`/`match` (acceptance: sha256
verification of *every* committed input). A mismatch
fails the `artifacts` verdict like any oracle miss.

Consumed-group guard: every stage consumes `pdk` +
`committed` + `provenance_input` for its design;
`committed_oracle`/`drift_baseline` gate nothing (their
absence degrades the recheck sections to `null`+reason,
never the verdict — except the oracle JSONs themselves,
whose absence means the sha256 oracles cannot be
resolved and the verdict is `missing`).

`chain_inputs_reason()`-equivalent guards host stages on
the artifacts verdict `ok` + consumed inputs present;
container phases guard via `skip_unless_artifacts_ok` +
their own missing-input lists (placed DEFs, committed
Tcl scripts, PDK files, staged upstream DEFs).

## Emit subcommands

- `artifacts` — `measure_inputs` + `content_check` +
  verdict → `artifacts.json`. Idempotent; no derivation
  needed (no propagated-SDC file is created — see
  overview "plain `.sdc`" note).
- `ours` — per design: guarded on verdict + placed DEF +
  `.sdc` + built binary → one `grus-eda cts` subprocess
  (no timeout), then parse `cts.json`-style stage record:
  argv, exit, runtime_ms, `parse_cts_stdout` CTS-line
  fields, `parse_report_json` report fields,
  `cts_first_error`, out_def stamp + sha256, composition
  link (`--def` sha256 == placed.def sha256). jpeg and
  picorv32 run independently — jpeg's failure never
  skips picorv32.
- `compare`/`comparison` — every stage/capture record →
  `compare/comparison.json`; degrade-never-fail.
- `census` — projects comparison → committed
  `cts_probe_census.json`.

## Shell phases

`cts_probe.sh <phase>`; `all` runs `artifacts` → `ours`
→ `ref` → `analyze` → `compare` → `census` in order. The
two container phases (`ref`, `analyze`) re-exec inside
the pinned image on the host; inside the container the
phase body runs directly. `ours` is host-driven:
`cargo build --release -p grus-eda` (once, failure
recorded, stages still attempted → they record
`binary_missing`) → `emit_cts_probe.py ours`.

Per-phase invalidators drop downstream captures before
each run (`invalidate_*` functions;
`container_reexec.*` excluded inside the container) —
stale evidence can never be compared. `ref` invalidates
`analyze/` + `compare/`; `analyze` invalidates
`compare/`; `ours`/`artifacts` invalidate everything
downstream of their inputs.

## Reused helpers (verified pure, never modified)

Same import surface as `emit_flow_probe.py`:

- gf180mcu modules (`tests/designs/gf180mcu/`):
  `emit_reader_probe` (`iso_now`, `sha256_file`,
  `read_json`, `read_text`, `logical_path`,
  `tool_version`), `emit_placement_probe` (`inum`,
  `fnum`, `probe_warnings`, `first_error_with_stream`,
  `parse_check_placement`, `logical_argv`,
  `container_path`), `emit_cts_probe`
  (`parse_cts_stdout`, `parse_load_phases`,
  `parse_report_json`, `cts_first_error`, `parse_scalars`,
  `parse_census_file`, `_def_units_or_none`,
  `RE_SKEW_TABLE`, `CTS_PHASES`),
  `emit_cts_quality_probe` (`RE_ANALYZE_BEFORE`,
  `RE_ANALYZE_TIME`, `_check_block`),
  `emit_drt_probe` (`signal_nets_in_def`,
  `nonblank_lines`, …as needed).
- picorv32 `emit_flow_integration_probe.py` —
  path-independent pure helpers only, each verified free
  of picorv32-bound constants before import (same rule as
  the jpeg flow emitter; module-level constants never
  imported).
- jpeg-local `emit_flow_probe.py` — **path-independent
  pure helpers only** where needed
  (`def_metrics_sky130`-class DEF parsers), each verified
  free of flow-probe-bound constants; anything bound is
  reimplemented locally. The sibling is never modified.
- New jpeg-local code: `clk_cells.tsv`/`sink_arrivals.tsv`
  parsers, BFS level reconstruction, arrival-distribution
  statistics, per-level load/fanout tables, the
  two-design comparison projection, `first_blocking_class`.

## Pins, determinism, invalidation

- Container image pinned `ghcr.io/librelane/librelane:
  3.0.16` (recorded via `openroad.version.txt` per phase
  dir).
- grus-eda argv are fixed literals per design — the only
  variables are the design's own paths; zero flag
  overrides (sky130 `CtsConfig::default()`).
- Determinism claims limited to: same inputs + same image
  ⇒ same stage records modulo wall-clock fields;
  TritonCTS output DEF hashes recorded and drift-compared
  (jpeg vs `flow_probe_census.json` recorded hash;
  picorv32 vs the present `picorv32.cts.def` file +
  recorded hashes) — `reference_measured`, never an
  oracle gate.
- Invalidation: re-run `artifacts` after input changes;
  verdict/`skip_unless_artifacts_ok` refuse downstream
  phases on missing/mismatched inputs; deleting
  `runs/cts-probe/` resets the probe.

## No-timeout rule (spec-mandated, sibling precedent)

The gf180/picorv32 emitters' `PROBE_TIMEOUT_S` bounds
only small designs' host stages; jpeg-scale runtimes are
unmeasured for `grus-eda cts` on `jpeg.placed.def`
(expected ~1 s from the flow probe's 812 ms on a
same-size input, but measured, not assumed). The jpeg
emitter:

- calls grus-eda stages with **no subprocess timeout**;
- container `run_openroad` / docker re-exec are
  unbounded — unchanged;
- keeps `timed_out: false` in stage records for schema
  parity with the shared parsers;
- records `runtime_ms`/`runtime_s` verbatim.

A genuinely hung stage blocks the phase (visible via
`kurena wait`); that is honest measurement, not a
misclassified failure.
