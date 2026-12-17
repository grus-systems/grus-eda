# Harness — `drt_probe.sh` + `emit_drt_probe.py`

Two new committed files under `tests/designs/gf180mcu/`, mirroring
the `congestion_probe.sh` / `emit_congestion_probe.py` split: the
shell script is a thin phase orchestrator; the Python emitter
resolves paths, pins inputs, computes comparisons, parses captures,
and writes the census. Stdlib-only; helpers are reused **by import**
from the committed `emit_reader_probe.py` and
`emit_placement_probe.py` (both `main()`-guarded). It must not
modify `emit_reader_probe.py`, `emit_placement_probe.py`,
`emit_congestion_probe.py`, `emit_census.py`, `probe.sh`,
`reader_probe.sh`, `placement_probe.sh`, `congestion_probe.sh`, or
`tests/designs/generate_drt_ref.sh`.

No grus-eda subprocess runs in this probe — both variants are pure
OpenROAD inside the pinned container, so there is **no cargo build
phase** (unlike `congestion_probe.sh probe`). The guide is a pinned
*input* here, not a product of this probe.

## Path resolution (`emit_drt_probe.py`)

- Design dir: `tests/designs/gf180mcu/` (script-relative).
- Scratch root: `runs/drt-probe/` (gitignored via
  `tests/designs/gf180mcu/runs/`). Subdirs:
  - `baseline/` — `baseline.tcl`, `skipped.txt`,
    `openroad.version.txt`, `openroad_drt.{command,exit,
    runtime_s,log}`, `gcd.baseline.guide`,
    `gcd.baseline.drc.rpt`, `gcd.baseline.antenna.rpt`,
    `gcd.drt.baseline.def`, `container_reexec.{log,exit,
    runtime_s}`
  - `delegated/` — `delegated.tcl`, `skipped.txt`,
    `openroad.version.txt`, `openroad_drt.{command,exit,
    runtime_s,log}`, `gcd.drt.delegated.def`,
    `gcd.delegated.drc.rpt`, `gcd.delegated.antenna.rpt`,
    `container_reexec.{log,exit,runtime_s}` (no guide output — the
    delegated variant consumes the pinned input guide)
  - `compare/` — `comparison.json`
  - `artifacts/` — `congestion_artifacts.{log,exit,runtime_s}` and
    `congestion_probe.{log,exit,runtime_s}` captures of the
    one-shot regeneration subprocesses
  - `artifacts.json` — input pinning record
- PDK paths identical to the other gf180mcu probes:
  `$PDK_ROOT/ciel/gf180mcu/versions/54435919abffb937387ec956209f9cf5fd2dfbee/gf180mcuD`
  with `PDK_ROOT` default `~/.ciel`; LIB/LEF/TLEF under `libs.ref/`.
- Host inputs (6 pinned):
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lib/gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib`
    — pinned for provenance/parity; **no probe leg reads it**
    (detailed routing does not consume Liberty; same convention as
    the congestion probe pinning the SDC it never read)
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/lef/gf180mcu_fd_sc_mcu7t5v0.lef`
  - `libs.ref/gf180mcu_fd_sc_mcu7t5v0/techlef/gf180mcu_fd_sc_mcu7t5v0__nom.tlef`
  - `runs/probe/final/sdc/gcd.sdc` (read by `read_sdc` in both
    prelude legs)
  - `runs/placement-probe/ref/gcd.ref.def` (**direct input** —
    the placed DEF both variants route; container path
    `/work/tests/designs/gf180mcu/runs/placement-probe/ref/gcd.ref.def`)
  - `runs/congestion-probe/probe/gcd.ours.guide` (**direct input** —
    delegated variant's `read_guides` argument; container path
    `/work/tests/designs/gf180mcu/runs/congestion-probe/probe/gcd.ours.guide`)
- Outputs (all under `runs/drt-probe/`, never committed):
  baseline guide `baseline/gcd.baseline.guide`, routed DEFs
  `baseline/gcd.drt.baseline.def` + `delegated/gcd.drt.delegated.def`,
  DRC reports `*.drc.rpt`, antenna reports `*.antenna.rpt`,
  comparison `compare/comparison.json`, committed census
  `tests/designs/gf180mcu/drt_probe_census.json`.
  **Deliberate difference from sky130**: `generate_drt_ref.sh`
  copies DRC/antenna reports into the design dir when <1 MB; this
  probe keeps every report under gitignored `runs/` per the spec
  ("full logs, Tcl, guides, routed DEFs, DRC/antenna reports …
  remain under gitignored runs/") — the census carries only
  non-blank-line counts and hashes.

Missing PDK variant/files or missing run inputs are recorded as
`match:false`/`ran:false`/`skipped.txt`; only the `artifacts` phase
may trigger regeneration.

## Pinned inputs and expected hashes

`input_specs()` returns the 6 inputs with `group`
(`pdk`/`artifact`/`direct_input`), `logical_path`, `host_path`,
`container_path?`. `expected_for(spec)` reads **three** committed
oracles — never recomputes them:

- `tests/designs/gf180mcu/census.json` (scoping):
  `pdk.key_files[<logical_path>]` → `{bytes, sha256}` for the 3
  PDK files; `artifacts[]` entries keyed by `path` for
  `runs/probe/final/sdc/gcd.sdc` — via
  `emit_reader_probe.expected_hashes()`.
- `tests/designs/gf180mcu/placement_probe_census.json`:
  `reference.def_bytes` + `reference.def_sha256` for
  `runs/placement-probe/ref/gcd.ref.def`.
- `tests/designs/gf180mcu/congestion_probe_census.json`:
  `grus_eda.route.out_guide.{bytes,sha256}` for
  `runs/congestion-probe/probe/gcd.ours.guide`, falling back to
  `comparison.guide_comparison.guides.ours.{bytes,sha256}` when
  the probe record is absent. If the census or fields are absent,
  expected values are `null` → `match=false` → the regeneration
  path runs; a still-null expectation after regen classifies as
  artifact-acquisition failure, never a substituted input.

Verified expected values: tt lib 20,122,761 B `330aa943…`, cell LEF
671,072 B `47dadf84…`, nom TLEF 33,043 B `1e15a88b…`, final SDC
8,503 B `c01130eb…`, ref DEF 81,621 B `04772711…`, ours guide
75,972 B `2998747f…`.

## `drt_probe.sh` phases

`drt_probe.sh [all|artifacts|baseline|delegated|compare|census]`
(default `all`; `comparison` is accepted as an alias for
`compare` — the spec's acceptance names the phase descriptively).
Order in `all`: `artifacts` → `baseline` → `delegated` → `compare`
→ `census`. `baseline` and `delegated` are container phases (each
with its own host re-exec guard); the rest run on the host.

### Container re-exec (`baseline`, `delegated`)

Identical pattern to `congestion_probe.sh`'s `ref`/`readback`:
on the host (no `/.dockerenv` and no nix openroad path) the phase
`mkdir -p "${PDK_HOST_ROOT}"`, invalidates that variant's prior
captures plus `compare/comparison.json` (a variant rerun must
invalidate its downstream comparison), then `docker run --rm
-u "$(id -u):$(id -g)"` the pinned image with `-v repo:/work`,
`-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`, the same probe env
vars, `-w /work/tests/designs/gf180mcu`, re-execing
`bash /work/tests/designs/gf180mcu/drt_probe.sh <phase>`. Docker
route prefers native `docker`, falls back to
`mise exec docker-cli@latest colima@latest lima@latest -- docker`.
Re-exec stdout/stderr/exit/runtime →
`<variant>/container_reexec.{log,exit,runtime_s}`; a handoff
failure writes failure-shaped `openroad_drt.*` captures so the
census classifies this attempt (`container_handoff` takes
precedence over the variant-stage classes — see `census.md`).
Inside the container the phase body runs directly (and re-runs its
own `rm -f` invalidation list — idempotent).

### Stale-capture invalidation

Explicit `rm -f` lists before each container handoff and before
each variant run (same convention as `congestion_probe.sh`):

- `invalidate_baseline()` — `baseline/baseline.tcl`,
  `baseline/skipped.txt`, `baseline/openroad.version.txt`,
  `baseline/openroad_drt.*`, `baseline/gcd.baseline.guide`,
  `baseline/gcd.baseline.drc.rpt`,
  `baseline/gcd.baseline.antenna.rpt`,
  `baseline/gcd.drt.baseline.def`, **and**
  `compare/comparison.json` (+`.tmp`). Rerunning baseline
  invalidates the comparison because the delta depends on both
  variants.
- `invalidate_delegated()` — same list under `delegated/` (minus
  the guide, which is an input) **and** `compare/comparison.json`.
- `invalidate_all_outputs()` — both variant sets + comparison +
  `artifacts/congestion_*` regen captures; invoked by `artifacts`
  on a non-`reused` verdict so regenerated inputs are never
  compared against stale routed outputs. Never deletes
  `runs/placement-probe/`, `runs/congestion-probe/`, or
  `runs/probe/` — upstream phases own those.

### `artifacts` (host)

1. `python3 emit_drt_probe.py artifacts` — hashes the **6** pinned
   inputs against the three committed censuses, writes
   `runs/drt-probe/artifacts.json`, prints `reused`,
   `regenerated`, or `mismatch`.
2. On **any** pinned-input miss/mismatch (the spec's trigger names
   the two direct inputs; any-input miss takes the same bounded
   path, matching `congestion_probe.sh artifacts` semantics —
   upstream PDK/SDC mismatches have no other sanctioned regen):
   - `invalidate_all_outputs()`;
   - `bash congestion_probe.sh artifacts` **once**, captured as
     `artifacts/congestion_artifacts.{log,exit,runtime_s}`;
   - `bash congestion_probe.sh probe` **once**, captured as
     `artifacts/congestion_probe.{log,exit,runtime_s}`;
   - re-run step 1 with
     `--post-regen --congestion-artifacts-exit N
     --congestion-probe-exit N`.
   The congestion `artifacts` phase itself cascades
   `placement_probe.sh artifacts`+`ref` (→ `probe.sh env`+`flow`)
   exactly as committed when *its* inputs miss. **Never** run
   `congestion_probe.sh census`, `placement_probe.sh census`,
   `probe.sh census`, or `reader_probe.sh census` — no committed
   census is ever rewritten by this probe.
3. `mismatch` after regeneration is data, not a hidden fix; the
   variants measure whatever is present and a
   still-missing/mismatched input classifies
   `artifact_acquisition`.

`artifacts.json` schema mirrors the congestion probe:
`{decision, first_pass_all_match, generated_at,
direct_inputs: [{logical_path, decision, bytes, sha256,
expected_sha256, expected_bytes, match, first_pass_match}…],
congestion_rerun: {phases_run, exits, runtimes, log_paths},
files: [{group, logical_path, host_path, container_path?,
present, bytes, sha256, expected_sha256, expected_bytes,
match}]}`.

### `baseline` (container; OpenROAD global_route + detailed_route)

Host guard → container re-exec → container body:

1. `mkdir -p baseline/`; `invalidate_baseline()` (idempotent).
2. `resolve_pdk`; pre-check container inputs: tlef, cell lef,
   `gcd.ref.def`, final SDC. Missing → write `skipped.txt` with the
   missing list, exit 0 (`variants.baseline.ran=false`).
3. `openroad -version` → `openroad.version.txt`.
4. Generate `baseline/baseline.tcl` by heredoc (`reference.md` —
   full Tcl text there) and run **one**
   `openroad -no_init -no_splash baseline.tcl` process captured as
   `openroad_drt.{command,exit,runtime_s,log}`.

### `delegated` (container; read_guides + detailed_route)

Same shape under `delegated/`; the input pre-check additionally
requires `runs/congestion-probe/probe/gcd.ours.guide`. The Tcl
(`reference.md`) is identical to baseline except `read_guides
<gcd.ours.guide>` replaces the `global_route` call — same prelude,
same probes, same `detailed_route`/`check_antennas`/`write_def`
tail, so the delta means guide provenance, not routing
configuration.

### `compare` (host)

`python3 emit_drt_probe.py compare` — parses both variant logs,
DRC/antenna reports, routed DEFs, and the pinned TLEF; computes
per-variant metrics + the delegated−baseline delta per
`comparison.md`; writes `runs/drt-probe/compare/comparison.json`.
Every block degrades to `possible:false` + `blocker` on
missing/unparsable evidence — never implies agreement or
disagreement. Runs even when a variant was skipped/failed.

### `census` (host)

`python3 emit_drt_probe.py census` reads `artifacts.json`, both
variant capture sets, `comparison.json`, and the three committed
oracles' context; writes `tests/designs/gf180mcu/drt_probe_census.json`
per `census.md`. Missing inputs degrade to `null`/`ran:false` —
the emitter never crashes on absent probe output.

### `all`

`artifacts` → `baseline` → `delegated` → `compare` → `census`.
`all` invokes the two container phases as `bash
drt_probe.sh <phase>` subprocesses so the host re-exec guard
fires; host phases run in-process. A nonzero phase is recorded
and does not stop census (partial evidence is still measured).

## `emit_drt_probe.py` subcommands

- `artifacts [--post-regen --congestion-artifacts-exit N
  --congestion-probe-exit N]` — input pinning (6 files, 3
  oracles) + verdict + `congestion_rerun` record.
- `compare` — per-variant log/report/DEF parsing →
  `compare/comparison.json` per `comparison.md`.
- `census` — assemble `drt_probe_census.json` per `census.md`.
- Stdlib only (`json`, `hashlib`, `re`, `os`, `sys`, `time`,
  `pathlib`, `datetime`, `platform`, `math`). Reuse by import:
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `iso_now`, `tool_version`, `expected_hashes`
  from `emit_reader_probe`; `inum`, `fnum`, `metric_group`,
  `cap_exit`, `reexec_block`, `log_tail`, `container_path` from
  `emit_placement_probe`. The sky130 step-C DEF arithmetic is
  **ported** into this file (it lives in a bash heredoc in
  `generate_drt_ref.sh`, so it cannot be imported) — see
  `comparison.md` for the gf180 deltas (indented `VIA`/`END`
  blocks, true per-cut-layer aggregation).

## What deliberately does not change

- `probe.sh`, `emit_census.py`, `census.json`, `reader_probe.sh`,
  `emit_reader_probe.py`, `reader_probe_census.json`,
  `placement_probe.sh`, `emit_placement_probe.py`,
  `placement_probe_census.json`, `congestion_probe.sh`,
  `emit_congestion_probe.py`, `congestion_probe_census.json`,
  `tests/designs/generate_drt_ref.sh`,
  `tests/designs/gcd/gcd.drt.reference.json` — untouched. This
  probe *invokes* `congestion_probe.sh artifacts`/`probe` as
  committed subprocesses; it never edits them.
- No production Rust, no `Cargo.toml`/`Cargo.lock`, no CI
  configuration, no PDK data or large artifacts committed.
