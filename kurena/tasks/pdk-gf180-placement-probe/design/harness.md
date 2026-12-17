# Harness — `placement_probe.sh` + `emit_placement_probe.py`

Two new committed files under `tests/designs/gf180mcu/`. The shell
script is a thin phase orchestrator (same convention as `probe.sh` /
`reader_probe.sh`); the Python emitter resolves paths, pins inputs,
runs the single grus-eda probe, parses captures, and writes the
census. It may **import** small helpers from the committed
`emit_reader_probe.py` (stdlib-only sibling) but must not modify
`emit_reader_probe.py`, `reader_probe.sh`, `emit_census.py`, or
`probe.sh` behavior for the existing probes.

## Path resolution (`emit_placement_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/placement-probe/` (gitignored via
  `tests/designs/gf180mcu/runs/`). Subdirs:
  - `canonical/` — `gcd.floorplan.def`, `canonical_counts.json`,
    `openroad_canonical.{command,exit,runtime_s,log}`, `skipped.txt`
  - `ref/` — `gcd.ref.def`, `hpwl_ref.json`, `openroad_ref.*`,
    `openroad_hpwl_ref.*`, `openroad.version.txt`, `skipped.txt`
  - `probe/` — `place.json`, `gcd.ours.def`,
    `place.stdout.log`, `place.stderr.log`, `cargo-build.{log,exit}`
  - `validate/` — `hpwl_ours.json`, `openroad_check.*`,
    `openroad_dpl.*`, `skipped.txt`
  - `artifacts.json` — input pinning record
- PDK paths identical to the reader probe:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  with `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under `libs.ref/`.
- Host inputs:
  - `runs/probe/21-openroad-ioplacement/gcd.def` (canonicalization
    input; container path `/work/tests/designs/gf180mcu/runs/probe/21-openroad-ioplacement/gcd.def`)
  - `runs/probe/final/sdc/gcd.sdc` (reference parity input)
- Outputs:
  - canonical DEF `runs/placement-probe/canonical/gcd.floorplan.def`
  - grus-eda DEF `runs/placement-probe/probe/gcd.ours.def`
  - reference DEF `runs/placement-probe/ref/gcd.ref.def`
  - committed census `tests/designs/gf180mcu/placement_probe_census.json`

Missing PDK variant/files or missing run inputs are recorded as
`env_unavailable`/`artifact_missing`/`ran:false`; only the `artifacts`
phase may trigger regeneration.

## `placement_probe.sh` phases

`placement_probe.sh [all|artifacts|ref|probe|validate|census]`
(default `all`). Order in `all`: `artifacts` → `ref` → `probe` →
`validate` → `census`. `ref` and `validate` are container phases;
`probe`, `artifacts`, and `census` run on the host.

### Container re-exec (`ref`, `validate`)

Same pattern as `reader_probe.sh`: on the host (no `/.dockerenv` and
no nix openroad path) the phase `mkdir -p "${PDK_HOST_ROOT}"`,
invalidates that phase's prior captures with an explicit `rm -f`
list, then `docker run --rm -u "$(id -u):$(id -g)"` the pinned image
with `-v repo:/work`, `-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`,
the same probe env vars, and `-w /work/tests/designs/gf180mcu`,
re-execing `bash /work/tests/designs/gf180mcu/placement_probe.sh
<phase>`. Docker route prefers native `docker`, falls back to
`mise exec docker-cli@latest colima@latest lima@latest -- docker`.
Re-exec stdout/stderr/exit/runtime are captured as
`<phase_dir>/container_reexec.{log,exit,runtime_s}`; a handoff
failure writes failure-shaped `openroad_*.exit/log/command` captures
so the census classifies this attempt instead of comparing stale
outputs. Inside the container the phase body runs directly.

### Stale-capture invalidation

Before **each** container handoff and before the grus-eda probe, the
harness removes the prior capture set for the affected stage with
explicit `rm -f` lists (same convention as `reader_probe.sh`):

- `ref` host re-exec + container body: `canonical/*` and `ref/*`
  capture files (DEFs, counts JSON, Tcls, `openroad_*`, `skipped.txt`,
  `container_reexec.*`).
- `probe`: `probe/gcd.ours.def`, `probe/place.json`,
  `probe/place.stdout.log`, `probe/place.stderr.log` (the emitter also
  unlinks `gcd.ours.def` before running so a failed run cannot leave a
  stale DEF).
- `validate` host re-exec + container body: `validate/*` capture
  files (`hpwl_ours.json`, `openroad_check.*`, `openroad_dpl.*`,
  `skipped.txt`, `container_reexec.*`).
- `artifacts` non-`reused` verdict: before `probe.sh env`+`flow`,
  clear the `runs/placement-probe/{canonical,ref,probe,validate}`
  capture files so regenerated inputs cannot be compared against
  stale placement outputs. Never delete `runs/probe/` inputs.

### `artifacts` (host)

1. `python3 emit_placement_probe.py artifacts` — hashes the **5**
   pinned inputs (3 PDK files + ioplacement DEF + final SDC) against
   the committed scoping `census.json`, writes
   `runs/placement-probe/artifacts.json`, prints `reused`,
   `regenerated`, or `mismatch`.
2. On `regenerated` (any input missing/mismatched): run
   `bash probe.sh env` then `bash probe.sh flow` **exactly once**
   (never `probe.sh census`), then re-run step 1 with
   `--post-regen --env-exit … --flow-exit …`.
3. `mismatch` after regeneration is data, not a hidden fix; probes
   measure whatever is present.

`artifacts.json` schema mirrors the reader probe: `{decision,
first_pass_all_match, generated_at, files: [{group, logical_path,
host_path, container_path?, present, bytes, sha256, expected_sha256,
expected_bytes, match}], flow_rerun}`.

### `ref` (container; canonicalization + OpenROAD reference + ref HPWL)

Pre-check container inputs: tlef, cell lef, tt lib, ioplacement DEF,
final SDC. Missing → write `canonical/skipped.txt` + `ref/skipped.txt`
with the missing list and exit 0 (`canonicalization.ran=false`,
`reference.ran=false`). Then three separate `openroad -no_init
-no_splash <tcl-file>` processes, each with `*.command/.exit/
.runtime_s/.log` captures:

1. **Canonicalization** — `canonical/make_canonical.tcl`
   (`canonicalization.md`): read tlef+lef+ioplacement DEF, count
   pre/post `type|status`, mark `getType eq "CORE"` `UNPLACED`,
   `write_def canonical/gcd.floorplan.def`, emit
   `canonical/canonical_counts.json`. Capture prefix
   `openroad_canonical`.
2. **Reference** — only if the canonical DEF exists: `ref/make_ref.tcl`
   (`reference.md`): read tt lib + tlef + lef + canonical DEF + final
   SDC, `global_placement -density 0.55`, `detailed_placement`,
   `write_def ref/gcd.ref.def`. Capture prefix `openroad_ref`; record
   `openroad -version` first line in `openroad.version.txt`.
3. **Reference HPWL** — only if `gcd.ref.def` exists:
   `ref/hpwl_ref.tcl` (`reference.md`): read tlef+lef+ref DEF, run the
   shared `getTermBBox` loop, write `ref/hpwl_ref.json`. Capture
   prefix `openroad_hpwl_ref`.

### `probe` (host; grus-eda place)

1. `cargo build --release -p grus-eda` once from the repo root,
   captured as `probe/cargo-build.log`/`.exit`. Build time is **not**
   attributed to the probe runtime. Nonzero build → the emitter writes
   `ran:false` rather than measuring a stale binary.
2. `python3 emit_placement_probe.py probe` — runs exactly one
   subprocess:

   ```
   target/release/grus-eda place \
     --tlef <gf180 tlef> --lef <gf180 cell lef> \
     --def runs/placement-probe/canonical/gcd.floorplan.def \
     --out-def runs/placement-probe/probe/gcd.ours.def \
     --target-density 0.55
   ```

   argv uses absolute host paths; the census records logical paths.
   Captures `place.stdout.log`, `place.stderr.log`,
   `time.monotonic` wall `runtime_ms`, exit code, and writes
   `probe/place.json` with parsed metrics (`harness.md`/`census.md`
   for the regex set). If the canonical DEF is absent or the build
   failed, the record is `{ran:false, reason:…}` and no subprocess is
   spawned. A nonzero exit never aborts later phases.

### `validate` (container; ours-DEF legality + HPWL + separate DPL)

Pre-check `probe/gcd.ours.def` + tlef + lef. Missing →
`validate/skipped.txt`, exit 0. Otherwise two separate OpenROAD
processes (the post-`detailed_placement` mutation is **not** written
back and is not the grus-eda output):

1. `validate/check_hpwl.tcl` — read tlef+lef+ours DEF;
   `CHECK_BEGIN`; `check_placement -verbose`; `CHECK_END`; then the
   shared `getTermBBox` HPWL loop → `validate/hpwl_ours.json`.
   Capture prefix `openroad_check`.
2. `validate/dpl_validate.tcl` — read tlef+lef+ours DEF;
   `DPL_BEGIN`; `detailed_placement`; `DPL_END`; no `write_def`.
   Capture prefix `openroad_dpl`.

`check_placement` does not mutate placement, so HPWL recompute in the
same process is still "before any detailed-placement mutation". The
separate `detailed_placement` process exists because the spec requires
its displacement/HPWL metrics as an independent validation leg.

### `census` (host)

`python3 emit_placement_probe.py census` reads `artifacts.json`,
canonical counts, ref/probe/validate captures, the committed scoping
`census.json`, and the scratch DEFs; writes
`tests/designs/gf180mcu/placement_probe_census.json`. Missing inputs
degrade to `null`/`ran:false` — the emitter never crashes on absent
probe output.

### `all`

`artifacts` → `ref` → `probe` → `validate` → `census`. `all` invokes
the two container phases as `bash placement_probe.sh ref` and
`bash placement_probe.sh validate` subprocesses so the host re-exec
guard fires (same pattern as `reader_probe.sh all` → `ref`);
`artifacts`/`probe`/`census` run in-process. Each phase tolerates tool
failure; `all` continues to census so partial evidence is recorded (a
failed `ref` still lets `probe`/`validate` measure whatever exists,
and vice versa).

## `emit_placement_probe.py` subcommands

- `artifacts [--post-regen --env-exit N --flow-exit N]` — input
  pinning (5 files) + verdict, as above.
- `probe` — the single grus-eda `place` subprocess + `place.json`.
- `census` — assemble `placement_probe_census.json` per `census.md`:
  environment, inputs, canonicalization, reference, grus probe,
  validation, `hpwl_comparison`, `stdout_hpwl`,
  `first_blocking_class`, ≤20 warning/error excerpts, `not_run`.
- Stdlib only (`json`, `hashlib`, `subprocess`, `re`, `time`,
  `pathlib`, `datetime`, `platform`, `os`, `sys`). Reuse by import:
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `iso_now`, `first_error_excerpt`, `stderr_excerpt`,
  `tool_version` from `emit_reader_probe`; placement-specific
  `input_specs()`/`expected_hashes()` select the 5 pinned inputs from
  the same `census.json` oracle (`artifacts[]` + `pdk.key_files`).

## grus-eda stdout parsing (regex set for `probe`)

- Load: `Loaded design (\S+): (\d+) cells \((\d+) movable\), (\d+) nets, (\d+) rows, elapsed=([0-9.]+)ms`
- GP converged: `Global placement: converged in (\d+) iters, final_overflow=([0-9.]+), final_hpwl=([0-9.]+)um, elapsed=([0-9.]+)ms \(([0-9.]+)us/iter\)`
- GP non-converged: `Global placement: did not converge \(iteration limit reached\) in (\d+) iters, …` (same fields; `converged=false`)
- Legalization: `Legalization: pre_legal_hpwl=(\d+) dbu, post_abacus_hpwl=(\d+) dbu, final_hpwl=(\d+) dbu \(([0-9.]+)um\), avg_disp=([0-9.]+)um, max_disp=([0-9.]+)um, elapsed=([0-9.]+)ms`
- Write: `Wrote placed DEF successfully in ([0-9.]+)ms \(total placement runtime: ([0-9.]+)ms\)`
- LEF skip summary on stderr: `lef: skipped (\d+) statements` (always-on diagnostic, recorded not failed)
- `first_error`: first `Error:`/`error`/`panicked` block (≤20 lines)
  on nonzero exit; `stderr_excerpt`: first ~10 stderr lines when
  non-empty. Zero exit alone is **not** success evidence —
  `completed` requires exit 0 AND `gcd.ours.def` present AND
  `legalization.final_hpwl_dbu` parsed AND `write` parsed.

## What deliberately does not change

- `probe.sh`, `emit_census.py`, `census.json`, `reader_probe.sh`,
  `emit_reader_probe.py`, `reader_probe_census.json` — untouched.
- No production Rust, no `Cargo.toml`/`Cargo.lock`, no PDK data or
  large artifacts committed.
