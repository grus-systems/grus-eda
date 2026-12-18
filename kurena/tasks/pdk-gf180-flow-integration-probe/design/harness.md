# Harness — `flow_integration_probe.sh` + `emit_flow_integration_probe.py`

Two new committed files under `tests/designs/gf180mcu/`,
mirroring the `drt_probe.sh`/`emit_drt_probe.py` and
`cts_quality_probe.sh`/`emit_cts_quality_probe.py` splits:
the shell script is a thin phase orchestrator; the Python
emitter resolves paths, pins inputs, runs the host-side
grus-eda chain, parses captures, computes comparisons, and
writes the census. Stdlib-only; helpers are reused **by
import** from the committed `emit_reader_probe.py`,
`emit_placement_probe.py`, `emit_cts_probe.py`,
`emit_drt_probe.py`, and `emit_congestion_probe.py` (all
`main()`-guarded, import side-effect free). It must not
modify any existing probe script, emitter, or census —
including the upstream probes whose phases it invokes for
regeneration and whose censuses it reads as hash/value
oracles.

## Path resolution (`emit_flow_integration_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/flow-integration-probe/` (gitignored
  via `tests/designs/gf180mcu/runs/`). Subdirs:
  - `artifacts/` — `placement_artifacts.{log,exit,
    runtime_s}`, `placement_ref.{log,exit,runtime_s}`,
    `cts_ref.{log,exit,runtime_s}` captures of the
    one-shot regeneration subprocesses
  - `chain-ours/cargo-build.{log,exit}` — the single
    release build shared by all three grus-eda stages
  - `chain-ours/place/` — `place.json`,
    `place.stdout.log`, `place.stderr.log`,
    `gcd.place.def`
  - `chain-ours/cts/` — `cts.json`, `cts.stdout.log`,
    `cts.stderr.log`, `gcd.cts.def`, `cts.report.json`
  - `chain-ours/route/` — `route.json`,
    `route.stdout.log`, `route.stderr.log`,
    `gcd.ours.guide`
  - `route-ours/` — `route_ours.tcl`, `gcd.cts.def`
    (staged byte-copy of the chain-ours post-CTS DEF),
    `skipped.txt`, `openroad.version.txt`,
    `openroad_drt.{command,exit,runtime_s,log}`,
    `gcd.ours.drc.rpt`, `gcd.ours.antenna.rpt`,
    `gcd.drt.ours.def`, `container_reexec.{log,exit,
    runtime_s}`
  - `chain-ref/` — `chain_ref.tcl`, `gcd.cts.def`
    (staged byte-copy of the committed TritonCTS DEF),
    `gcd.chain-ref.guide`, `gcd.ref.drc.rpt`,
    `gcd.ref.antenna.rpt`, `gcd.drt.ref.def`, plus the
    same capture set as `route-ours/`
  - `analyze/` — `openroad.version.txt`,
    `container_reexec.{log,exit,runtime_s}`, and per-leg
    dirs `ours/` + `ref/` each holding `gcd.routed.def`
    (staged byte-copy), `analyze.tcl`, `skipped.txt`,
    `openroad_analysis.{command,exit,runtime_s,log}`,
    `gcd.routed.spef` (OpenRCX write_spef output),
    `analysis_scalars.tcl`, `analysis_census.txt`
  - `compare/` — `comparison.json`
  - `artifacts.json` — input pinning record
- PDK paths identical to the sibling probes:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`,
  `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under
  `libs.ref/` — reuse `placement.LIB/.LEF/.TLEF/.PIN/
  .VARIANT/.SCL/.PDK_HOST_ROOT/.VARIANT_DIR/.IMAGE` by
  import. Additional stamped (unpinned) PDK file:
  `libs.tech/openlane/rules.openrcx.gf180mcuD.nom` — the
  analyze surface-B extraction deck; recorded under
  `environment.pdk.openrcx_rules` with path/bytes/
  sha256, never in the pinned-inputs match set (no
  committed oracle covers it).
- Host/container inputs (7 pinned):
  - 3 PDK files (tt `.lib`, cell `.lef`, nom `.tlef`)
    — group `pdk`, scoping-census oracle.
  - `runs/probe/final/sdc/gcd.sdc` — group `artifact`,
    scoping-census oracle.
  - `runs/placement-probe/canonical/gcd.floorplan.def`
    — group `direct_input`, oracle
    `placement_probe_census.json` `canonicalization.
    output_bytes`/`output_sha256`; **consumed** by
    chain-ours `place`.
  - `runs/placement-probe/ref/gcd.ref.def` — group
    `provenance_input`, oracle `placement_probe_census.
    json` `reference.def_bytes`/`def_sha256`; pinned for
    provenance only, **not consumed**.
  - `runs/cts-probe/ref/gcd.cts.def` — group
    `reference_def`, oracle `cts_probe_census.json`
    `reference.outputs.cts_def`; **consumed** by
    chain-ref.
- Outputs (all under `runs/flow-integration-probe/` or
  gitignored upstream `runs/`, never committed): every
  staged copy, Tcl, guide, SPEF, routed DEF, DRC/antenna
  report, `compare/comparison.json`, committed census
  `tests/designs/gf180mcu/flow_integration_probe_census.json`.

Missing PDK variant/files or missing run inputs are
recorded as `match:false`/`ran:false`/`skipped.txt`; only
the `artifacts` phase may trigger regeneration.

## Pinned inputs and expected hashes

`input_specs()` returns the 7 inputs with `group`
(`pdk`/`artifact`/`direct_input`/`provenance_input`/
`reference_def`), `logical_path`, `host_path`,
`container_path?`:

- `group:"pdk"` ×3 — reuse `placement.input_specs()`
  filtered to `group == "pdk"`.
- `group:"artifact"` — `runs/probe/final/sdc/gcd.sdc`
  (scoping-census oracle via
  `emit_reader_probe.expected_hashes()`).
- `group:"direct_input"` —
  `runs/placement-probe/canonical/gcd.floorplan.def`.
- `group:"provenance_input"` —
  `runs/placement-probe/ref/gcd.ref.def`.
- `group:"reference_def"` —
  `runs/cts-probe/ref/gcd.cts.def`.

`expected_for(spec)` resolves `{bytes, sha256}` from the
committed oracle censuses — never recomputed:

- `pdk`/`artifact` → `reader.expected_hashes()`
  (`("pdk", logical)` / `("artifacts", logical)`).
- `direct_input` → `placement_probe_census.json`
  `canonicalization.output_bytes`/`output_sha256`.
- `provenance_input` → `placement_probe_census.json`
  `reference.def_bytes`/`def_sha256`.
- `reference_def` → `cts_probe_census.json`
  `reference.outputs.cts_def.{bytes,sha256}`.

`measure_inputs()` / `cmd_artifacts()` follow the
`emit_cts_quality_probe.py` shape exactly: per-file
`{present, bytes, sha256, expected_*, match}` records,
`artifacts.json` with `decision`
(`reused`/`regenerated`/`mismatch`),
`first_pass_all_match`, `direct_inputs[]` per-input
decision (`reused`/`regenerated`/`mismatch`/
`unavailable` + `first_pass_match`), and `regen` — the
one-shot upstream cascade record. `--post-regen` +
exit-code passthroughs record the cascade; a second call
never re-runs it.

## Phases and invalidation

`flow_integration_probe.sh [all|artifacts|chain-ours|
route-ours|chain-ref|analyze|compare|comparison|census]`.

- `artifacts` — `emit_flow_integration_probe.py
  artifacts`; on verdict != `reused`, invalidate all
  downstream captures and run the committed cascade once:
  `placement_probe.sh artifacts` → `placement_probe.sh
  ref` → `cts_probe.sh ref` (each captured under
  `artifacts/`), then `artifacts --post-regen` with the
  three exit codes. Never any upstream `census`
  subcommand, never `runs/probe/` inputs, never upstream
  probe outputs or censuses.
- `chain-ours` — host phase: `cargo build --release -p
  grus-eda` (captured once under `chain-ours/`), then
  `emit_flow_integration_probe.py chain` runs the three
  grus-eda stages sequentially — see `chain.md`.
- `route-ours`, `chain-ref`, `analyze` — container
  phases, each with its own host→container re-exec guard
  (the `/.dockerenv`/nix-openroad check → `docker run`
  or `mise exec docker-cli@latest colima@latest lima@latest
  -- docker run` fallback, `-v repo:/work -v
  $PDK_HOST_ROOT:/pdk -e PDK_ROOT=/pdk`, `-u
  $(id -u):$(id -g)`), `container_reexec.{log,exit,
  runtime_s}` captures, and failure-shaped
  `openroad_*.log`/`.command`/`.exit`/`.runtime_s`
  captures on re-exec failure — the `drt_probe.sh` /
  `cts_quality_probe.sh` pattern, one guard per phase.
- `compare|comparison` — `emit ... compare` →
  `compare/comparison.json` (degrade-not-fail).
- `census` — `emit ... census` → committed
  `flow_integration_probe_census.json`.
- `all` — artifacts → chain-ours → route-ours →
  chain-ref → analyze → compare → census, each
  container phase invoked as `bash
  flow_integration_probe.sh <phase>` so its own re-exec
  guard applies; failures are recorded and the run
  continues (the `drt_probe.sh all` pattern).

### Invalidation sets

A failed or re-run phase must never leave stale
downstream evidence. `container_reexec.*` is excluded
from the in-container invalidation lists (the host guard
removes it separately — deleting it inside the container
would unlink the log the host `docker run` writes through
the bind mount).

- `invalidate_artifacts_regen()` — the three upstream
  cascade captures only.
- `invalidate_chain_ours()` — `chain-ours/` entirely
  (cargo-build + all three stage dirs' json/logs/defs/
  guide) **plus** `route-ours/` (its staged DEF derives
  from the cts output), `analyze/ours/` (its staged DEF
  derives from route-ours' output), and
  `compare/comparison.json`. Rerunning chain-ours
  invalidates the whole ours downstream but never
  `chain-ref/` or `analyze/ref/`.
- `invalidate_route_ours()` — `route-ours/` captures +
  `analyze/ours/` + comparison. Never `chain-ref/` or
  `analyze/ref/`.
- `invalidate_chain_ref()` — `chain-ref/` captures +
  `analyze/ref/` + comparison. Never `route-ours/` or
  `analyze/ours/`.
- `invalidate_analyze()` — both legs' staged copies,
  Tcl, skipped.txt, openroad_analysis.*, SPEF,
  scalars/census + comparison. Re-running analyze
  re-stages both copies.
- `invalidate_all_outputs()` — everything above +
  host-side `container_reexec.*` under the three
  container phase dirs.

Dependency direction is strictly ours-chain →
route-ours → analyze/ours and ref-chain → analyze/ref;
`compare`/`census` always re-derive from whatever
captures exist (degrade-not-fail).

## Emit subcommands

`emit_flow_integration_probe.py`:

- `artifacts [--post-regen] [--placement-artifacts-exit
  N] [--placement-ref-exit N] [--cts-ref-exit N]` —
  pinning verdict + `artifacts.json`.
- `chain` — the three-stage grus-eda chain; writes
  `chain-ours/{place,cts,route}/<stage>.json` records
  (see `chain.md`). Stops at the first incomplete stage;
  later stages get `ran:false` records with
  `reason:"upstream_<stage>_not_completed"`.
- `compare|comparison` — parses all captures →
  `compare/comparison.json`.
- `census` — → committed census JSON.

## Reused helpers (import, never modify)

- `emit_reader_probe`: `iso_now`, `sha256_file`,
  `read_json`, `read_text`, `rel_design`,
  `logical_path`, `tool_version`, `expected_hashes`,
  `stderr_excerpt`.
- `emit_placement_probe`: `IMAGE`, `PIN`, `FAMILY`,
  `VARIANT`, `SCL`, `PDK_HOST_ROOT`, `VARIANT_DIR`,
  `LIB`, `LEF`, `TLEF`, `GRUS`, `PROBE_TIMEOUT_S`,
  `inum`, `fnum`, `metric_group`, `cap_exit`,
  `reexec_block`, `log_tail`, `container_path`,
  `logical_argv`, `probe_warnings`,
  `first_error_with_stream`, `parse_place_metrics`.
- `emit_cts_probe`: `CTS_PHASES`,
  `parse_cts_stdout`, `parse_load_phases`,
  `parse_report_json`, `cts_first_error`,
  `parse_scalars`, `parse_census_file`, `RE_SKEW_TABLE`,
  `_def_units_or_none`.
- `emit_drt_probe`: `def_metrics`, `def_units`,
  `nets_entries`, `via_names_meaning`, `resolve_vias`,
  `signal_nets_in_def`, `nonblank_lines`, `file_stamp`,
  `code_census`, `bucket_excerpts`, `LOG_CODES`,
  `parse_log` (called with `"baseline"` for the ref leg
  and `"delegated"` for the ours leg — the DRT-BEFORE/
  DRT-TIME marker grammar is identical), `DefParseError`.
- `emit_congestion_probe`: `parse_congestion_stdout`,
  `parse_guide_file`, `compare_guides`,
  `unescape_guide_name`.

New code in the emitter: `input_specs()`/`expected_for()`
for the 7-input oracle map, `cmd_artifacts`, `cmd_chain`
(three sequential guarded subprocesses), the routing-leg
variant parser (adapted `emit_drt_probe.parse_variant`
for this probe's paths/names), the analysis-leg parser
(adapted `emit_cts_quality_probe.build_analysis_leg` for
the dual-parasitic-surface Tcl), the guide census
comparison, the metrics/skew-shift builders, the ordered
`first_blocking_class` classifier, and `cmd_census`.
