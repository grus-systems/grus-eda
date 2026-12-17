# Harness — `congestion_probe.sh` + `emit_congestion_probe.py`

Two new committed files under `tests/designs/gf180mcu/`. The shell
script is a thin phase orchestrator (same convention as
`placement_probe.sh` / `reader_probe.sh`); the Python emitter
resolves paths, pins inputs, runs the two grus-eda probes, computes
the comparisons, parses captures, and writes the census. It may
**import** small helpers from the committed `emit_reader_probe.py`
and `emit_placement_probe.py` (stdlib-only siblings, both
`main()`-guarded) but must not modify `emit_reader_probe.py`,
`emit_placement_probe.py`, `emit_census.py`, `probe.sh`,
`reader_probe.sh`, or `placement_probe.sh` behavior for the
existing probes.

## Path resolution (`emit_congestion_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/congestion-probe/` (gitignored via
  `tests/designs/gf180mcu/runs/`). Subdirs:
  - `ref/` — `make_route.tcl`, `openroad_route.{command,exit,
    runtime_s,log}`, `openroad.version.txt`, `gcd.ref.guide`,
    `gcd.ref.usage.txt`, `skipped.txt`, `container_reexec.{log,
    exit,runtime_s}`
  - `probe/` — `cargo-build.{log,exit}`, `congestion.{stdout.log,
    stderr.log,json}`, `route.{stdout.log,stderr.log,json}`,
    `gcd.ours.guide`
  - `readback/ref/` — `readback.tcl`, `openroad_readback.{command,
    exit,runtime_s,log}`, `gcd.ref.guide.spef`, `skipped.txt`
  - `readback/ours/` — same shape with `gcd.ours.guide.spef`
  - `readback/container_reexec.{log,exit,runtime_s}`
  - `compare/` — `comparison.json`
  - `artifacts/` — `placement_artifacts.{log,exit,runtime_s}` and
    `placement_ref.{log,exit,runtime_s}` captures of the one-shot
    regeneration subprocesses
  - `artifacts.json` — input pinning record
- PDK paths identical to the placement/reader probes:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  with `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under `libs.ref/`.
- Host inputs (6 pinned):
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef`
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/gf180mcu_fd_sc_mcu7t5v0__nom.tlef`
  - `runs/probe/final/sdc/gcd.sdc` (pinned for provenance/parity;
    no probe leg consumes it — the spec's ref and readback Tcl
    enumerations omit `read_sdc`)
  - `runs/probe/21-openroad-ioplacement/gcd.def` (upstream
    regeneration input for `placement_probe.sh ref`)
  - `runs/placement-probe/ref/gcd.ref.def` (**direct routing
    input**; container path
    `/work/tests/designs/gf180mcu/runs/placement-probe/ref/gcd.ref.def`)
- Outputs:
  - reference guide `runs/congestion-probe/ref/gcd.ref.guide`
  - reference usage dump `runs/congestion-probe/ref/gcd.ref.usage.txt`
  - ours guide `runs/congestion-probe/probe/gcd.ours.guide`
  - SPEFs `runs/congestion-probe/readback/{ref,ours}/*.spef`
  - comparison `runs/congestion-probe/compare/comparison.json`
  - committed census `tests/designs/gf180mcu/congestion_probe_census.json`

Missing PDK variant/files or missing run inputs are recorded as
`env_unavailable`/`artifact_missing`/`ran:false`; only the
`artifacts` phase may trigger regeneration.

## Pinned inputs and expected hashes

`input_specs()` returns the 6 inputs above with `group`
(`pdk`/`artifact`/`direct_input`), `logical_path`, `host_path`,
`container_path?`. `expected_hashes()` reads **two** committed
oracles — never recomputes them:

- `tests/designs/gf180mcu/census.json` (scoping):
  `pdk.key_files[<logical_path>]` → `{bytes, sha256}` for the 3
  PDK files; `artifacts[]` entries keyed by `path` for
  `runs/probe/final/sdc/gcd.sdc` and
  `runs/probe/21-openroad-ioplacement/gcd.def`.
- `tests/designs/gf180mcu/placement_probe_census.json`:
  `reference.def_bytes` + `reference.def_sha256` for
  `runs/placement-probe/ref/gcd.ref.def`. If that census is absent
  or the `reference` block lacks the hash, expected values are
  `null` → `match=false` → the regeneration path runs; a still-null
  expectation after regen classifies as artifact-acquisition
  failure, never a substituted input.

Expected values verified at planning time: tt lib 20,122,761 B
`330aa943…`, cell LEF 671,072 B `47dadf84…`, nom TLEF 33,043 B
`1e15a88b…`, final SDC 8,503 B `c01130eb…`, ioplacement DEF 81,496 B
`4b8f4cbd…`, ref DEF 81,621 B `04772711…`.

## `congestion_probe.sh` phases

`congestion_probe.sh [all|artifacts|ref|probe|readback|compare|census]`
(default `all`). Order in `all`: `artifacts` → `ref` → `probe` →
`readback` → `compare` → `census`. `ref` and `readback` are
container phases; the rest run on the host.

### Container re-exec (`ref`, `readback`)

Same pattern as `placement_probe.sh`: on the host (no `/.dockerenv`
and no nix openroad path) the phase `mkdir -p "${PDK_HOST_ROOT}"`,
invalidates that phase's prior captures with an explicit `rm -f`
list, then `docker run --rm -u "$(id -u):$(id -g)"` the pinned image
with `-v repo:/work`, `-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`,
the same probe env vars, and `-w /work/tests/designs/gf180mcu`,
re-execing `bash /work/tests/designs/gf180mcu/congestion_probe.sh
<phase>`. Docker route prefers native `docker`, falls back to
`mise exec docker-cli@latest colima@latest lima@latest -- docker`.
Re-exec stdout/stderr/exit/runtime are captured as
`<phase_dir>/container_reexec.{log,exit,runtime_s}`; a handoff
failure writes failure-shaped `openroad_*` captures so the census
classifies this attempt instead of comparing stale outputs.
Inside the container the phase body runs directly (and re-runs its
own `rm -f` invalidation list — idempotent).

### Stale-capture invalidation

Before **each** container handoff and before the grus-eda probes,
the harness removes the prior capture set for the affected stage
with explicit `rm -f` lists (same convention as
`placement_probe.sh`):

- `ref` host re-exec + container body: `ref/*` capture files
  (`make_route.tcl`, `openroad_route.*`, `openroad.version.txt`,
  `gcd.ref.guide`, `gcd.ref.usage.txt`, `skipped.txt`,
  `container_reexec.*`).
- `probe`: `probe/cargo-build.*`, `probe/congestion.*`,
  `probe/route.*`, `probe/gcd.ours.guide` (the emitter also unlinks
  `gcd.ours.guide` before running so a failed run cannot leave a
  stale guide).
- `readback` host re-exec + container body:
  `readback/ref/*`, `readback/ours/*`, `readback/container_reexec.*`.
- `compare`: `compare/comparison.json`.
- `artifacts` non-`reused` verdict: before invoking
  `placement_probe.sh artifacts`/`ref`, clear the
  `runs/congestion-probe/{ref,probe,readback,compare}` capture
  files so regenerated inputs cannot be compared against stale
  congestion outputs. Never delete `runs/placement-probe/` or
  `runs/probe/` inputs — those phases own them.

### `artifacts` (host)

1. `python3 emit_congestion_probe.py artifacts` — hashes the **6**
   pinned inputs against the two committed censuses, writes
   `runs/congestion-probe/artifacts.json`, prints `reused`,
   `regenerated`, or `mismatch`.
2. On any miss/mismatch (spec trigger is the direct routing input;
   any pinned-input miss takes the same bounded path):
   - invalidate `runs/congestion-probe/{ref,probe,readback,compare}`
     captures;
   - run `bash placement_probe.sh artifacts` **once**, capturing
     exit/runtime/log under
     `runs/congestion-probe/artifacts/placement_artifacts.*`;
   - run `bash placement_probe.sh ref` **once**, capturing
     exit/runtime/log under
     `runs/congestion-probe/artifacts/placement_ref.*`;
   - re-run step 1 with
     `--post-regen --placement-artifacts-exit N --placement-ref-exit N`.
   Never `placement_probe.sh census`, never `probe.sh census`.
3. `mismatch` after regeneration is data, not a hidden fix; probes
   measure whatever is present, and a still-missing/mismatched
   direct input classifies `environment_or_artifact_acquisition`.

`artifacts.json` schema mirrors the placement probe: `{decision,
first_pass_all_match, generated_at, direct_routing_input:
{logical_path, decision, bytes, sha256, expected_*}, files: [{group,
logical_path, host_path, container_path?, present, bytes, sha256,
expected_sha256, expected_bytes, match}], placement_rerun:
{phases_run, exits, runtimes, log_paths}}`.

### `ref` (container; OpenROAD reference route + usage dump)

Pre-check container inputs: tlef, cell lef, `gcd.ref.def`. Missing
→ write `ref/skipped.txt` with the missing list and exit 0
(`reference.ran=false`). Then `openroad -version` →
`openroad.version.txt`, generate `ref/make_route.tcl` by heredoc
(`reference.md`), and run **one** `openroad -no_init -no_splash
<make_route.tcl>` process — route, guide, and usage dump share one
db so the dump sees post-route state — captured as
`openroad_route.{command,exit,runtime_s,log}`. The Tcl writes
`gcd.ref.guide` via `-guide_file` and `gcd.ref.usage.txt` via the
sky130 step-7f dbGCellGrid accounting adapted to
`grt_layers {Metal2 Metal3 Metal4 Metal5}`.

### `probe` (host; grus-eda congestion + route)

1. `cargo build --release -p grus-eda` once from the repo root,
   captured as `probe/cargo-build.log`/`.exit`. Build time is
   **not** attributed to probe runtimes. Nonzero build → the
   emitter writes `ran:false` records rather than measuring a
   stale binary.
2. `python3 emit_congestion_probe.py probe` — runs exactly two
   sequential subprocesses (separate processes per spec; the
   `congestion` estimate and the `route` router+guide are
   independent measurements of the same DEF):

   ```
   target/release/grus-eda congestion \
     --tlef <gf180 tlef> --lef <gf180 cell lef> \
     --def runs/placement-probe/ref/gcd.ref.def \
     --layer-adjust 0.3 --heatmap

   target/release/grus-eda route \
     --tlef <gf180 tlef> --lef <gf180 cell lef> \
     --def runs/placement-probe/ref/gcd.ref.def \
     --guide-out runs/congestion-probe/probe/gcd.ours.guide \
     --layer-adjust 0.3
   ```

   Neither passes `--gcell-tracks` — default-grid behavior is part
   of the measurement. Each subprocess gets `time.monotonic`
   `runtime_ms`, exit code, `congestion.stdout.log` /
   `congestion.stderr.log` (and `route.*`), and a JSON record
   (`congestion.json` / `route.json`) with argv (logical paths),
   parsed metrics, warnings, first_error(+stream), output
   presence/hash (guide for `route`), `timed_out`, `completed`.
   If the ref DEF or binary is absent or the build failed, the
   records are `{ran:false, reason:…}` and no subprocess is
   spawned. A nonzero exit never aborts later phases, and a failed
   probe never erases reference/readback evidence.

### `readback` (container; guide readback ×2)

Pre-check per leg (independent `skipped.txt` per leg, phase exits
0 either way):

- `readback/ref/`: needs `ref/gcd.ref.guide` + `gcd.ref.def` +
  tt lib + tlef + lef → `readback/ref/skipped.txt` if missing.
- `readback/ours/`: needs `probe/gcd.ours.guide` + `gcd.ref.def` +
  tt lib + tlef + lef → `readback/ours/skipped.txt` if missing.

Otherwise two **separate** `openroad -no_init -no_splash` processes
(Tcl in `reference.md`): `read_liberty` + `read_lef`×2 + `read_def`
+ `set_wire_rc -layer Metal2` + `read_guides <guide>` +
`estimate_parasitics -global_routing -spef_file <leg spef>`. Each
leg captures `openroad_readback.{command,exit,runtime_s,log}` and
writes its SPEF under the leg dir.

### `compare` (host)

`python3 emit_congestion_probe.py compare` — parses the usage dump,
the reference route log, both probe JSONs, both guides, and both
readback logs; computes the four comparison blocks per
`comparison.md`; writes `runs/congestion-probe/compare/
comparison.json`. Every block degrades to `possible:false` +
`blocker` on missing/unparsable evidence — never implies agreement
or disagreement.

### `census` (host)

`python3 emit_congestion_probe.py census` reads `artifacts.json`,
ref/probe/readback captures, `comparison.json`, the committed
scoping `census.json` and `placement_probe_census.json`, and the
scratch outputs; writes
`tests/designs/gf180mcu/congestion_probe_census.json` per
`census.md`. Missing inputs degrade to `null`/`ran:false` — the
emitter never crashes on absent probe output.

### `all`

`artifacts` → `ref` → `probe` → `readback` → `compare` → `census`.
`all` invokes the two container phases as `bash
congestion_probe.sh <phase>` subprocesses so the host re-exec
guard fires (same pattern as `placement_probe.sh all`); the host
phases run in-process. Each phase tolerates tool failure; `all`
continues to census so partial evidence is recorded (a failed
`ref` still lets `probe`/`readback`/`compare` measure whatever
exists).

## `emit_congestion_probe.py` subcommands

- `artifacts [--post-regen --placement-artifacts-exit N
  --placement-ref-exit N]` — input pinning (6 files, 2 oracles) +
  verdict, as above.
- `probe` — the two grus-eda subprocesses + `congestion.json` /
  `route.json` records.
- `compare` — usage-dump/reference-log/probe/guide/readback
  parsing → `compare/comparison.json`.
- `census` — assemble `congestion_probe_census.json` per
  `census.md`.
- Stdlib only (`json`, `hashlib`, `subprocess`, `re`, `time`,
  `pathlib`, `datetime`, `platform`, `os`, `sys`). Reuse by import:
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `iso_now`, `first_error_excerpt`,
  `stderr_excerpt`, `tool_version` from `emit_reader_probe`;
  `cap_exit`, `reexec_block`, `inum`, `fnum` from
  `emit_placement_probe` (or replicate the same small helpers —
  import is preferred, duplication acceptable where signatures
  differ).

## grus-eda stdout parsing (regex set for `probe`)

- Load banner: `Loading technology from (.+?) and (.+?)` (debug
  paths; recorded, not matched on).
- Grid: `Congestion Estimation: design=(\S+), grid=(\d+)x(\d+),
  tile_w=(\d+) dbu, tile_h=(\d+) dbu` → `nx`, `ny`, `tile_w_dbu`,
  `tile_h_dbu`. **No origin is printed** —
  `origin_x_dbu`/`origin_y_dbu` record `null` with
  `parse_status:"unavailable"`.
- Totals: `Routing Resources: total_capacity=(\S+),
  total_demand=(\S+), total_overflow=(\S+)` → capacity/demand as
  integers (`{:.0}` output), overflow as float (`{:.1}`).
- Metrics: `Congestion Metrics: max_edge_overflow=(\S+),
  top_05pct_overflow=(\S+), overflow_gcells=(\d+)/(\d+)` →
  `max_edge_overflow`, `top_05pct_overflow`, `overflow_gcells`,
  `grid_cells`.
- Runtime: `Runtime: load=(\S+)ms, estimation=(\S+)ms`.
- Route only: `Guide: nets=(\d+) boxes=(\d+) wrote (.+)`.
- Guide layer histogram (route): counted from the written guide
  file by the `compare` phase (boxes per layer name) — recorded in
  `comparison.guide_comparison.layer_histogram`; the probe record
  carries net/box counts from stdout.
- LEF skip summary on stderr: `lef: skipped (\d+) statements`
  (always-on diagnostic, recorded not failed).
- `first_error`: first `Error:`/`error`/`panicked` block (≤20
  lines) on nonzero exit; `stderr_excerpt`: first ~10 stderr lines
  when non-empty. Zero exit alone is **not** success evidence —
  `completed` requires exit 0 AND the `Congestion Estimation`
  line parsed AND `Routing Resources` parsed (congestion) /
  exit 0 AND guide file present AND `Guide:` line parsed (route).

## What deliberately does not change

- `probe.sh`, `emit_census.py`, `census.json`, `reader_probe.sh`,
  `emit_reader_probe.py`, `reader_probe_census.json`,
  `placement_probe.sh`, `emit_placement_probe.py`,
  `placement_probe_census.json` — untouched. This probe *invokes*
  `placement_probe.sh artifacts`/`ref` as committed subprocesses;
  it never edits them.
- No production Rust, no `Cargo.toml`/`Cargo.lock`, no PDK data or
  large artifacts committed, no per-edge congestion instrumentation.
