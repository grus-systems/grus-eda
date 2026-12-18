# Harness — `cts_quality_probe.sh` + `emit_cts_quality_probe.py`

Two new committed files under `tests/designs/gf180mcu/`,
mirroring the `cts_probe.sh` / `emit_cts_probe.py` split (and
the `congestion_probe`/`drt_probe`/`placement_probe`
precedents behind it): the shell script is a thin phase
orchestrator; the Python emitter resolves paths, pins
inputs, parses captures, computes the comparison, and
writes the census. Stdlib-only; helpers are reused **by
import** from the committed `emit_reader_probe.py`,
`emit_placement_probe.py`, `emit_drt_probe.py`, and
`emit_cts_probe.py` (all `main()`-guarded, import
side-effect free). It must not modify any existing probe
script, emitter, or census — including
`cts_probe.sh`/`emit_cts_probe.py`/`cts_probe_census.json`,
which this probe *reads* (the reference DEF hash oracle and
the in-CTS comparison values) and *invokes* (`cts_probe.sh
ref` regeneration only).

## Path resolution (`emit_cts_quality_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/cts-quality-probe/` (gitignored via
  `tests/designs/gf180mcu/runs/`). Subdirs:
  - `artifacts/` — `placement_artifacts.{log,exit,
    runtime_s}`, `placement_ref.{log,exit,runtime_s}`,
    `cts_ref.{log,exit,runtime_s}` captures of the
    one-shot regeneration subprocesses
  - `ours/` — `cargo-build.{log,exit}`,
    `cts.stdout.log`, `cts.stderr.log`, `cts.json`,
    `gcd.cts.ours.def`, `cts.report.json`
  - `analyze/` — `container_reexec.{log,exit,runtime_s}`,
    `openroad.version.txt`, and per-leg dirs `ref/` +
    `ours/` each holding:
    `gcd.cts.def` (staged copy), `analyze.tcl`,
    `openroad_analysis.{command,exit,runtime_s,log}`,
    `analysis_scalars.tcl`, `analysis_census.txt`,
    `skipped.txt` (leg-level, when the leg's DEF is absent)
  - `compare/` — `comparison.json`
  - `artifacts.json` — input pinning record
- PDK paths identical to the sibling probes:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`,
  `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under
  `libs.ref/` — reuse `placement.LIB/.LEF/.TLEF/.PIN/
  .VARIANT/.SCL/.PDK_HOST_ROOT/.VARIANT_DIR/.IMAGE` by
  import.
- Host/container inputs (6 pinned):
  - 3 PDK files (tt `.lib`, cell `.lef`, nom `.tlef`)
  - `runs/probe/final/sdc/gcd.sdc`
  - `runs/placement-probe/ref/gcd.ref.def` — ours-leg CTS
    input (`--def`); container path
    `/work/tests/designs/gf180mcu/runs/placement-probe/ref/gcd.ref.def`
  - `runs/cts-probe/ref/gcd.cts.def` — reference
    post-CTS DEF (analyze input); container path
    `/work/tests/designs/gf180mcu/runs/cts-probe/ref/gcd.cts.def`
- Outputs (all under `runs/cts-quality-probe/` or
  gitignored upstream `runs/`, never committed): the staged
  DEF copies, `analysis_scalars.tcl`, `analysis_census.txt`,
  `ours/gcd.cts.ours.def`, `ours/cts.report.json`,
  `compare/comparison.json`, committed census
  `tests/designs/gf180mcu/cts_quality_probe_census.json`.

Missing PDK variant/files or missing run inputs are recorded
as `match:false`/`ran:false`/`skipped.txt`; only the
`artifacts` phase may trigger regeneration.

## Pinned inputs and expected hashes

`input_specs()` returns the 6 inputs with `group`
(`pdk`/`artifact`/`direct_input`/`reference_def`),
`logical_path`, `host_path`, `container_path?`:

- `group:"pdk"` ×3 — reuse `placement.input_specs()`
  filtered to `group == "pdk"`.
- `group:"artifact"` — `runs/probe/final/sdc/gcd.sdc`
  (scoping-census oracle via
  `emit_reader_probe.expected_hashes()`).
- `group:"direct_input"` — `runs/placement-probe/ref/
  gcd.ref.def` (oracle:
  `placement_probe_census.json` `reference.def_bytes`/
  `def_sha256`).
- `group:"reference_def"` — `runs/cts-probe/ref/
  gcd.cts.def` (oracle: `cts_probe_census.json`
  `reference.outputs.cts_def.{bytes,sha256}` —
  108,230 B `4acc2daf…` in the committed census).

`expected_for(spec)` reads **three** committed oracles —
never recomputes them: `census.json` (scoping, via
`expected_hashes`), `placement_probe_census.json`, and
`cts_probe_census.json`. Absent oracle fields →
`expected_*=null` → `match=false` → the regeneration path
runs; a still-null expectation after regen classifies as
artifact-acquisition failure, never a substituted input.

`artifacts.json` schema mirrors the cts probe, extended to
six files and a three-phase regen record:
`{decision, first_pass_all_match, generated_at,
direct_inputs: [...per direct/reference_def input...],
regen: {phases_run: ["placement_artifacts","placement_ref",
"cts_ref"], exits: {...}, runtimes_s: {...}, log_paths:
[...]} | [], files: [{group, logical_path, host_path,
container_path?, present, bytes, sha256,
expected_sha256, expected_bytes, match}]}`.

**Regeneration trigger**: any pinned-input miss/mismatch.
On `verdict != "reused"`:

1. `invalidate_all_outputs()`;
2. `bash placement_probe.sh artifacts` **once** →
   `artifacts/placement_artifacts.{log,exit,runtime_s}`;
3. `bash placement_probe.sh ref` **once** →
   `artifacts/placement_ref.{log,exit,runtime_s}`;
4. `bash cts_probe.sh ref` **once** →
   `artifacts/cts_ref.{log,exit,runtime_s}`;
5. re-run `emit_cts_quality_probe.py artifacts
   --post-regen` with the three exit codes passed through.

Each phase runs **at most once** regardless of which input
missed — the spec's sanctioned path is the whole chain, and
`cts_probe.sh ref` needs `gcd.ref.def` present anyway. The
placement `artifacts` phase itself cascades `probe.sh
env`+`flow` (→ possibly its own container re-exec) exactly
as committed when *its* inputs miss; `placement_probe.sh
ref` and `cts_probe.sh ref` self-re-exec into the pinned
container on the host. **Never** run any probe's `census`
subcommand — no committed census is ever rewritten by this
probe. `cts_probe.sh ref` deletes only its own
`runs/cts-probe/ref/*` + `compare/comparison.json`
captures (its committed `invalidate_ref`), never the
committed `cts_probe_census.json`.

## `cts_quality_probe.sh` phases

`cts_quality_probe.sh [all|artifacts|ours|analyze|
compare|comparison|census]` (default `all`; `comparison`
is an accepted alias — the spec names the phase
descriptively). Order in `all`: `artifacts` → `ours` →
`analyze` → `compare` → `census`. `analyze` is the only
container phase (own host re-exec guard); `all` invokes it
as `bash cts_quality_probe.sh analyze` so the guard fires.
A nonzero phase is recorded and does not stop census
(partial evidence is still measured).

### Container re-exec (`analyze`)

Identical pattern to `cts_probe.sh`'s `ref` /
`placement_probe.sh`'s `ref`+`validate`: on the host (no
`/.dockerenv` and no nix openroad path) the phase
`mkdir -p "${PDK_HOST_ROOT}"`, runs `invalidate_analyze()`
plus removes `analyze/container_reexec.*`, then `docker
run --rm -u "$(id -u):$(id -g)"` the pinned image with `-v
repo:/work`, `-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`,
the same `PROBE_*` env vars, `-w
/work/tests/designs/gf180mcu`, re-execing `bash
/work/tests/designs/gf180mcu/cts_quality_probe.sh
analyze`. Docker route prefers native `docker`, falls back
to `mise exec docker-cli@latest colima@latest lima@latest
-- docker`. Re-exec stdout/stderr/exit/runtime →
`analyze/container_reexec.{log,exit,runtime_s}`; a
handoff failure writes failure-shaped `openroad_analysis.*`
captures for **both** legs so the census classifies this
attempt (`analysis_crash` with handoff evidence). Inside
the container the phase body runs directly (and re-runs
its own invalidation — idempotent).

`container_reexec.*` is excluded from the phase-body
invalidation lists on purpose (the body also runs inside
the container, where deleting it would unlink the log the
host docker run is writing through the bind mount); the
host guard removes it separately — same split as every
sibling probe.

### Stale-capture invalidation

Explicit `rm -f` lists before each container handoff,
before each phase run, and on the artifacts regen path:

- `invalidate_artifacts_regen()` — `artifacts/*` regen
  captures only (invoked inside the artifacts phase on a
  non-`reused` verdict, before the three upstream
  subprocesses).
- `invalidate_ours()` — `ours/cargo-build.*`,
  `ours/cts.stdout.log`, `ours/cts.stderr.log`,
  `ours/cts.json`, `ours/gcd.cts.ours.def`,
  `ours/cts.report.json`, **`analyze/ours/*`** (the staged
  copy + that leg's captures derive from the ours DEF),
  and `compare/comparison.json` (+`.tmp`).
- `invalidate_analyze()` — `analyze/container_reexec.*`,
  `analyze/openroad.version.txt`, `analyze/ref/*`,
  `analyze/ours/*`, and
  `compare/comparison.json` (+`.tmp`).
- `invalidate_all_outputs()` — all of the above (used by
  the artifacts regen path). Never deletes
  `runs/placement-probe/`, `runs/cts-probe/`,
  `runs/probe/`, or any upstream probe output — upstream
  phases own those.

Rerunning `ours` invalidates `analyze/ours` but **not**
`analyze/ref` (the reference DEF is unchanged); rerunning
`analyze` re-stages both copies, so a stale staged DEF can
never survive a phase re-run.

### `artifacts` (host)

1. `python3 emit_cts_quality_probe.py artifacts` — hashes
   the 6 pinned inputs against the three committed
   censuses, writes `runs/cts-quality-probe/artifacts.json`,
   prints `reused`, `regenerated`, or `mismatch`.
2. On any miss/mismatch: `invalidate_all_outputs()`, then
   the three committed upstream phases once each (above),
   then step 1 with `--post-regen` + exit passthroughs.
3. `mismatch` after regeneration is data, not a hidden
   fix; legs measure whatever is present and a
   still-missing/mismatched input classifies
   `artifact_acquisition`-equivalent evidence under
   `def_parse` (see `comparison.md`).

### `ours` (host; grus-eda CTS leg)

1. `mkdir -p ours/`; `invalidate_ours()`; the emitter
   additionally unlinks `ours/gcd.cts.ours.def` +
   `ours/cts.report.json` so a failed run leaves no stale
   outputs.
2. `(cd "$REPO_ROOT" && cargo build --release -p
   grus-eda)` → `ours/cargo-build.{log,exit}` (same as the
   sibling probes).
3. `python3 emit_cts_quality_probe.py ours` — guards
   (build exit present/0, `GRUS` binary exists, the 6
   pinned inputs present per `artifacts.json` — else
   `not_ran` records), then **exactly one**
   `subprocess.run` of the spec-fixed argv (`ours.md`)
   with `GRUS_PHASE_TIMING=1`, 900 s timeout, stdout/stderr
   captured, record to `ours/cts.json`.

### `analyze` (container; two identical-Tcl legs)

Host guard → container re-exec → container body:

1. `mkdir -p analyze/{ref,ours}`; `invalidate_analyze()`
   (idempotent); `openroad -version` →
   `analyze/openroad.version.txt`.
2. **Stage DEFs** (reference first):
   - ref: `cp runs/cts-probe/ref/gcd.cts.def
     analyze/ref/gcd.cts.def` when the source exists;
     else write `analyze/ref/skipped.txt` with the missing
     path.
   - ours: `cp ours/gcd.cts.ours.def
     analyze/ours/gcd.cts.def` when present; else
     `analyze/ours/skipped.txt` (reason: the ours CTS leg
     produced no DEF — the `ours/cts.json` record carries
     the cause).
   The staged copies are byte-copies; the emitter records
   each staged DEF's sha256 and whether it matches the
   `artifacts.json` input record (`analysis.md`).
3. **Generate Tcl** — one heredoc template written twice
   via the existing `write_tcl` helper with tokens
   `LIB TLEF LEF DEF SDC`; the only substituted value that
   differs between legs is `DEF`
   (`analysis/ref/gcd.cts.def` vs `analyze/ours/gcd.cts.def`
   container paths). The emitter verifies
   `tcl_identical_modulo_def_path` at compare time.
4. **Run** — one `run_openroad`-style capture per leg:
   `openroad -no_init -no_splash analyze.tcl` →
   `analyze/{leg}/openroad_analysis.{command,exit,
   runtime_s,log}`. Reference leg first, then ours —
   sequential, independent processes; a ref-leg failure
   does not skip the ours leg and vice versa.

### `compare` (host)

`python3 emit_cts_quality_probe.py compare` — parses
`ours/cts.json` + report/stdout captures and both
`analyze/{ref,ours}/` capture sets; assembles the
two-sided comparison per `comparison.md`; writes
`runs/cts-quality-probe/compare/comparison.json`. Every
block degrades to `parse_status`/`null` + reason on
missing/unparsable evidence — never implies agreement or
disagreement, never fabricates a number. Runs even when a
leg was skipped/failed.

### `census` (host)

`python3 emit_cts_quality_probe.py census` reads
`artifacts.json`, the ours + analyze capture sets,
`comparison.json`, and the committed oracle censuses'
context (`cts_probe_census.json` for the in-CTS reference
values and the `gcd.cts.def` hash oracle); writes
`tests/designs/gf180mcu/cts_quality_probe_census.json`
per `census.md`. Missing inputs degrade to
`null`/`ran:false` — the emitter never crashes on absent
probe output.

## `emit_cts_quality_probe.py` subcommands

- `artifacts [--post-regen --placement-artifacts-exit N
  --placement-ref-exit N --cts-ref-exit N]` — input
  pinning (6 files, 3 oracles) + verdict + `regen`
  record.
- `ours` — cargo-build guard + one `grus-eda cts`
  subprocess → `ours/cts.json` (`ours.md`).
- `compare` — ours-leg projection + per-leg analysis
  metrics + deltas + reference recheck →
  `compare/comparison.json` (`comparison.md`).
- `census` — `first_blocking_class` ordered classifier +
  substitutions + `not_run` + `warnings` cap →
  `cts_quality_probe_census.json` (`census.md`).
- Stdlib only. Reuse by import: `iso_now`,
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `tool_version`, `expected_hashes` from
  `emit_reader_probe`; `inum`, `fnum`, `metric_group`,
  `cap_exit`, `reexec_block`, `log_tail`,
  `container_path`, `first_error_with_stream`, `GRUS`,
  `PROBE_TIMEOUT_S`, `input_specs`,
  `parse_check_placement`, `IMAGE`, `PIN`, `VARIANT`,
  `SCL`, `PDK_HOST_ROOT`, `VARIANT_DIR`, `LIB`, `LEF`,
  `TLEF` from `emit_placement_probe`; `code_census`,
  `bucket_excerpts`, `LOG_CODES` from `emit_drt_probe`;
  `parse_scalars`,
  `parse_census_file`, `RE_SKEW_TABLE`,
  `_def_units_or_none`, `parse_cts_stdout`,
  `parse_load_phases`, `parse_report_json`,
  `cts_first_error`, `not_ran_record`, `CTS_PHASES` from
  `emit_cts_probe` (its ours-leg parsers are directly
  reusable — same command, extended flag surface; the
  constants point at cts-probe dirs and are **not**
  reused). The analyze Tcl and the sky130 step-B
  expectations live in `generate_cts_ref.sh` /
  `cts_probe.sh` heredocs — ported, not imported.

## What deliberately does not change

- `cts_probe.sh`, `emit_cts_probe.py`,
  `cts_probe_census.json`, `placement_probe.sh`,
  `emit_placement_probe.py`, `placement_probe_census.json`,
  `congestion_probe.sh`, `drt_probe.sh`,
  `reader_probe.sh`, `probe.sh`, `emit_census.py`,
  `census.json`, `tests/designs/generate_cts_ref.sh`,
  `tests/designs/gcd/gcd.cts.reference.json`, and every
  other committed probe — untouched. This probe *reads*
  `cts_probe_census.json` as an oracle and *invokes*
  `cts_probe.sh ref` / `placement_probe.sh artifacts|ref`
  as committed subprocesses; it never edits them.
- No production Rust (`crates/`), no `Cargo.toml`/
  `Cargo.lock`, no CI configuration, no PDK data or large
  artifacts committed, no `tests/designs/README.md` or
  `docs/results.md` edits (outside the spec's `## Files`).
