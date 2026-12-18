# Harness — `cts_probe.sh` + `emit_cts_probe.py`

Two new committed files under `tests/designs/gf180mcu/`,
mirroring the `congestion_probe.sh` / `emit_congestion_probe.py`
and `drt_probe.sh` / `emit_drt_probe.py` split: the shell script
is a thin phase orchestrator; the Python emitter resolves
paths, pins inputs, parses captures, computes the comparison,
and writes the census. Stdlib-only; helpers are reused **by
import** from the committed `emit_reader_probe.py` and
`emit_placement_probe.py` (both `main()`-guarded), plus
`emit_drt_probe.py` for the `[LEVEL CODE-]` log census
(`code_census`, `bucket_excerpts`, `LOG_CODES` — all
module-level, import side-effect free). It must not modify
`emit_reader_probe.py`, `emit_placement_probe.py`,
`emit_congestion_probe.py`, `emit_drt_probe.py`,
`emit_census.py`, `probe.sh`, `reader_probe.sh`,
`placement_probe.sh`, `congestion_probe.sh`, `drt_probe.sh`,
or `tests/designs/generate_cts_ref.sh`.

## Path resolution (`emit_cts_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/cts-probe/` (gitignored via
  `tests/designs/gf180mcu/runs/`). Subdirs:
  - `ref/` — `cts.tcl`, `skipped.txt`,
    `openroad.version.txt`, `openroad_cts.{command,exit,
    runtime_s,log}`, `gcd.cts.def`, `cts_census.txt`,
    `cts_scalars.tcl`, `container_reexec.{log,exit,
    runtime_s}`
  - `probe/` — `cargo-build.{log,exit}`,
    `cts.stdout.log`, `cts.stderr.log`, `cts.json`,
    `gcd.cts.ours.def`, `cts.report.json`
  - `compare/` — `comparison.json`
  - `artifacts/` — `placement_artifacts.{log,exit,
    runtime_s}` and `placement_ref.{log,exit,runtime_s}`
    captures of the one-shot regeneration subprocesses
  - `artifacts.json` — input pinning record
- PDK paths identical to the other gf180mcu probes:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  with `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under
  `libs.ref/` — reuse `placement.LIB/.LEF/.TLEF/.PIN/.VARIANT/
  .SCL/.PDK_HOST_ROOT/.VARIANT_DIR/.IMAGE` constants by import.
- Host inputs (5 pinned):
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef`
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/gf180mcu_fd_sc_mcu7t5v0__nom.tlef`
    (all three `read_*`'d by the reference leg; the tt lib is
    also `--lib` for the grus leg)
  - `runs/probe/final/sdc/gcd.sdc` (read by `read_sdc` in the
    reference leg, `--sdc` in the grus leg)
  - `runs/placement-probe/ref/gcd.ref.def` (**direct input** —
    `read_def` in the reference leg, `--def` in the grus leg;
    container path
    `/work/tests/designs/gf180mcu/runs/placement-probe/ref/gcd.ref.def`)
- Outputs (all under `runs/cts-probe/`, never committed):
  `ref/gcd.cts.def` (post-CTS DEF — **never committed**),
  `ref/cts_census.txt`, `ref/cts_scalars.tcl`,
  `probe/gcd.cts.ours.def`, `probe/cts.report.json`,
  `compare/comparison.json`, committed census
  `tests/designs/gf180mcu/cts_probe_census.json`.

Missing PDK variant/files or missing run inputs are recorded
as `match:false`/`ran:false`/`skipped.txt`; only the
`artifacts` phase may trigger regeneration.

## Pinned inputs and expected hashes

`input_specs()` returns the 5 inputs with `group`
(`pdk`/`artifact`/`direct_input`), `logical_path`,
`host_path`, `container_path?`:

- `group:"pdk"` ×3 — reuse `placement.input_specs()` filtered
  to `group == "pdk"` (same convention as `emit_drt_probe`).
- `group:"artifact"` — `runs/probe/final/sdc/gcd.sdc`.
- `group:"direct_input"` — `runs/placement-probe/ref/gcd.ref.def`.

`expected_for(spec)` reads **two** committed oracles — never
recomputes them:

- `tests/designs/gf180mcu/census.json` (scoping):
  `pdk.key_files[<logical_path>]` → `{bytes, sha256}` for the
  3 PDK files; `artifacts[]` entries keyed by `path` for the
  SDC — via `emit_reader_probe.expected_hashes()`.
- `tests/designs/gf180mcu/placement_probe_census.json`:
  `reference.def_bytes` + `reference.def_sha256` for
  `gcd.ref.def`. If the census or fields are absent, expected
  values are `null` → `match=false` → the regeneration path
  runs; a still-null expectation after regen classifies as
  artifact-acquisition failure, never a substituted input.

`artifacts.json` schema mirrors the drt probe:
`{decision, first_pass_all_match, generated_at,
direct_inputs: [{logical_path, decision, bytes, sha256,
expected_sha256, expected_bytes, match, first_pass_match}…],
placement_rerun: {phases_run, exits, runtimes, log_paths,
post_regen_all_match} | [], files: [{group,
logical_path, host_path, container_path?, present, bytes,
sha256, expected_sha256, expected_bytes, match}]}`.

**Regeneration trigger**: any pinned-input miss/mismatch —
the same bounded-path convention as `congestion_probe.sh` and
`drt_probe.sh` (the spec's direct-input case is a subset; an
SDC or PDK miss has no other sanctioned regen and the cascade
below is the committed path that can reproduce them via
`probe.sh env`+`flow`). On `verdict != "reused"`:

1. `invalidate_all_outputs()`;
2. `bash placement_probe.sh artifacts` **once**, captured as
   `artifacts/placement_artifacts.{log,exit,runtime_s}`;
3. `bash placement_probe.sh ref` **once**, captured as
   `artifacts/placement_ref.{log,exit,runtime_s}`;
4. re-run `emit_cts_probe.py artifacts --post-regen
   --placement-artifacts-exit N --placement-ref-exit N`.

The placement `artifacts` phase itself cascades `probe.sh
env`+`flow` (→ possibly `probe.sh`'s own container re-exec)
exactly as committed when *its* inputs miss, and `ref`
self-re-execs into the pinned container on the host. **Never**
run `placement_probe.sh census`, `probe.sh census`,
`reader_probe.sh census`, `congestion_probe.sh census`, or
`drt_probe.sh census` — no committed census is ever rewritten
by this probe.

## `cts_probe.sh` phases

`cts_probe.sh [all|artifacts|ref|reference|probe|compare|
comparison|census]` (default `all`; `reference` and
`comparison` are accepted aliases — the spec names the phases
descriptively). Order in `all`: `artifacts` → `ref` → `probe`
→ `compare` → `census`. `ref` is the only container phase
(own host re-exec guard); the rest run on the host. `all`
invokes `ref` as `bash cts_probe.sh ref` so the re-exec guard
fires; host phases run in-process. A nonzero phase is
recorded and does not stop census (partial evidence is still
measured).

### Container re-exec (`ref`)

Identical pattern to `congestion_probe.sh`'s `ref` /
`drt_probe.sh`'s variants: on the host (no `/.dockerenv` and
no nix openroad path) the phase `mkdir -p
"${PDK_HOST_ROOT}"`, runs `invalidate_ref()` plus removes
`ref/container_reexec.*`, then `docker run --rm -u
"$(id -u):$(id -g)"` the pinned image with `-v repo:/work`,
`-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`, the same
`PROBE_*` env vars, `-w /work/tests/designs/gf180mcu`,
re-execing `bash /work/tests/designs/gf180mcu/cts_probe.sh
ref`. Docker route prefers native `docker`, falls back to
`mise exec docker-cli@latest colima@latest lima@latest --
docker`. Re-exec stdout/stderr/exit/runtime →
`ref/container_reexec.{log,exit,runtime_s}`; a handoff
failure writes failure-shaped `openroad_cts.*` captures so
the census classifies this attempt (`container_handoff`
takes precedence over `reference_cts` — see `census.md`).
Inside the container the phase body runs directly (and
re-runs its own `rm -f` invalidation list — idempotent).

### Stale-capture invalidation

Explicit `rm -f` lists before each container handoff, before
each phase run, and on the artifacts regen path (same
convention as the sibling probes):

- `invalidate_ref()` — `ref/cts.tcl`, `ref/skipped.txt`,
  `ref/openroad.version.txt`, `ref/openroad_cts.*`,
  `ref/gcd.cts.def`, `ref/cts_census.txt`,
  `ref/cts_scalars.tcl`, **and** `compare/comparison.json`
  (+`.tmp`) — the comparison depends on the reference leg.
- `invalidate_probe()` — `probe/cargo-build.*`,
  `probe/cts.stdout.log`, `probe/cts.stderr.log`,
  `probe/cts.json`, `probe/gcd.cts.ours.def`,
  `probe/cts.report.json`, **and** `compare/comparison.json`.
- `invalidate_all_outputs()` — both sets + comparison +
  `artifacts/placement_*` regen captures; invoked by
  `artifacts` on a non-`reused` verdict. Never deletes
  `runs/placement-probe/`, `runs/probe/`, or any upstream
  probe output — upstream phases own those.

`container_reexec.*` is excluded from the phase-body
invalidation lists on purpose (the body also runs inside the
container, where deleting it would unlink the log the host
docker run is writing through the bind mount); the host
guard removes it separately — same split as
`congestion_probe.sh`/`drt_probe.sh`.

### `artifacts` (host)

1. `python3 emit_cts_probe.py artifacts` — hashes the 5
   pinned inputs against the two committed censuses, writes
   `runs/cts-probe/artifacts.json`, prints `reused`,
   `regenerated`, or `mismatch`.
2. On any miss/mismatch: `invalidate_all_outputs()`, then the
   two committed placement phases once each (above), then
   step 1 with `--post-regen` + exit passthroughs.
3. `mismatch` after regeneration is data, not a hidden fix;
   the legs measure whatever is present and a
   still-missing/mismatched input classifies
   `artifact_acquisition`.

### `ref` (container; OpenROAD CTS reference)

Host guard → container re-exec → container body:

1. `mkdir -p ref/`; `invalidate_ref()` (idempotent).
2. `resolve_pdk`; pre-check container inputs: tt lib, cell
   lef, nom tlef, `gcd.ref.def`, final SDC. Missing → write
   `skipped.txt` with the missing list, exit 0
   (`reference.ran=false`).
3. `openroad -version` → `openroad.version.txt`.
4. Generate `ref/cts.tcl` by heredoc (`reference.md` — full
   Tcl spec there) and run **one**
   `openroad -no_init -no_splash cts.tcl` process captured
   as `openroad_cts.{command,exit,runtime_s,log}`.

### `probe` (host; grus-eda CTS leg)

1. `mkdir -p probe/`; `invalidate_probe()`; unlink
   `probe/gcd.cts.ours.def` + `probe/cts.report.json` so a
   failed run leaves no stale outputs.
2. `(cd "$REPO_ROOT" && cargo build --release -p grus-eda)`
   → `probe/cargo-build.{log,exit}` (same as
   `congestion_probe.sh probe` / `placement_probe.sh probe`).
3. `python3 emit_cts_probe.py probe` — guards (build exit
   present/0, `GRUS` binary exists, the 5 inputs present —
   else `not_ran` records), then **exactly one**
   `subprocess.run` of the spec-fixed argv (`probe.md`) with
   `GRUS_PHASE_TIMING=1` in the environment, 900 s timeout,
   stdout/stderr captured to `cts.stdout.log` /
   `cts.stderr.log`, record to `probe/cts.json`.

### `compare` (host)

`python3 emit_cts_probe.py compare` — parses `ref/`
captures (log markers, report surface, `cts_census.txt`,
`cts_scalars.tcl`, output hashes) and the `probe/` leg
record; assembles the asymmetric comparison per
`comparison.md`; writes
`runs/cts-probe/compare/comparison.json`. Every block
degrades to `parse_status`/`possible:false` + `blocker` on
missing/unparsable evidence — never implies agreement or
disagreement, never fabricates a number. Runs even when a
leg was skipped/failed.

### `census` (host)

`python3 emit_cts_probe.py census` reads `artifacts.json`,
the ref + probe capture sets, `comparison.json`, and the
two committed oracles' context; parses the buffer-family
census from the pinned cell LEF + tt liberty; writes
`tests/designs/gf180mcu/cts_probe_census.json` per
`census.md`. Missing inputs degrade to `null`/`ran:false` —
the emitter never crashes on absent probe output.

## `emit_cts_probe.py` subcommands

- `artifacts [--post-regen --placement-artifacts-exit N
  --placement-ref-exit N]` — input pinning (5 files, 2
  oracles) + verdict + `placement_rerun` record.
- `probe` — cargo-build guard + one `grus-eda cts`
  subprocess → `probe/cts.json` (`probe.md`).
- `compare` — reference-metrics assembly + grus-leg
  projection → `compare/comparison.json` (`comparison.md`).
- `census` — buffer-family census + `first_blocking_class`
  ordered classifier + `not_run` + `warnings` cap →
  `cts_probe_census.json` (`census.md`).
- Stdlib only (`json`, `hashlib`, `re`, `os`, `sys`, `time`,
  `pathlib`, `datetime`, `platform`, `math`, `subprocess`,
  `shutil`). Reuse by import: `iso_now`, `sha256_file`,
  `read_json`, `read_text`, `rel_design`, `logical_path`,
  `tool_version`, `expected_hashes`, `stderr_excerpt`,
  `FIRST_ERR_RE` from `emit_reader_probe`; `inum`, `fnum`,
  `metric_group`, `cap_exit`, `reexec_block`, `log_tail`,
  `container_path`, `GRUS`, `PROBE_TIMEOUT_S`-class
  constants from `emit_placement_probe`; `code_census`,
  `bucket_excerpts`, `LOG_CODES` from `emit_drt_probe`.
  The sky130 step-A Tcl and step-B metrics assembly are
  **ported/adapted** into the shell heredoc and this file —
  they live in `generate_cts_ref.sh` and cannot be imported.

## What deliberately does not change

- `probe.sh`, `emit_census.py`, `census.json`,
  `reader_probe.sh`, `emit_reader_probe.py`,
  `reader_probe_census.json`, `placement_probe.sh`,
  `emit_placement_probe.py`, `placement_probe_census.json`,
  `congestion_probe.sh`, `emit_congestion_probe.py`,
  `congestion_probe_census.json`, `drt_probe.sh`,
  `emit_drt_probe.py`, `drt_probe_census.json`,
  `tests/designs/generate_cts_ref.sh`,
  `tests/designs/gcd/gcd.cts.reference.json` — untouched.
  This probe *invokes* `placement_probe.sh artifacts`/`ref`
  as committed subprocesses; it never edits them.
- No production Rust (`crates/`), no `Cargo.toml`/
  `Cargo.lock`, no CI configuration, no PDK data or large
  artifacts committed.
