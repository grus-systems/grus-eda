# Steps

Ordered implementation for the implement stage. Verification for
the whole ticket is `cargo test --workspace --profile verify` +
clippy `-D warnings` (no Rust changes expected, but the gate
still runs). The design docs under
`kurena/tasks/pdk-gf180-congestion-probe/design/` are pipeline
artifacts and stay committed; this ticket adds the two harness
files, the emitted census, and the results/docs entries.

## 1. `emit_congestion_probe.py`

Single-file Python 3 stdlib script (same style as
`emit_placement_probe.py`/`emit_reader_probe.py`):

- `resolve()` — design-dir-relative paths; scratch root
  `runs/congestion-probe/{ref,probe,readback/{ref,ours},compare,
  artifacts}`; PDK variant dir from `$PDK_ROOT` (default
  `~/.ciel`); container-path mapping (`/pdk/ciel/gf180mcu/
  versions/<pin>/gf180mcuD`, `/work/...`).
- `input_specs()` — the **6** pinned inputs (`harness.md`):
  tt LIB, cell LEF, nom TLEF, final SDC, ioplacement DEF,
  `runs/placement-probe/ref/gcd.ref.def`.
- `expected_hashes()` — read **two** committed oracles:
  `census.json` (`pdk.key_files` + `artifacts[]`) for the first
  five, `placement_probe_census.json`
  (`reference.def_bytes`/`def_sha256`) for the direct routing
  input. Null expectations → `match=false` (never substitute).
- Reuse by import (`import emit_reader_probe as reader`,
  `import emit_placement_probe as placement`):
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `iso_now`, `first_error_excerpt`,
  `stderr_excerpt`, `tool_version`, `cap_exit`, `reexec_block`,
  `inum`, `fnum`. Both modules are `main()`-guarded — the import
  is safe.
- Subcommands:
  - `artifacts [--post-regen --placement-artifacts-exit N
    --placement-ref-exit N]` — hash the 6 inputs, compare,
    write `runs/congestion-probe/artifacts.json`, print
    `reused|regenerated|mismatch` (same decision semantics as
    the placement probe; `direct_routing_input.decision`
    recorded separately).
  - `probe` — `cargo build` is done by the shell phase; this
    subcommand runs the two `grus-eda` subprocesses per
    `harness.md`, captures stdout/stderr/exit/`runtime_ms`,
    parses the regex set into `probe/congestion.json` +
    `probe/route.json`, hashes `gcd.ours.guide`. Record
    `ran:false` when the ref DEF or binary is absent.
  - `compare` — parse usage dump + route log + probe JSONs +
    both guides + readback logs → `compare/comparison.json`
    per `comparison.md`.
  - `census` — assemble `congestion_probe_census.json` per
    `census.md`: environment, inputs, reference, grus_eda
    (congestion + route), readback, `comparison`,
    `first_blocking_class` (selection order in `census.md`),
    ≤20 warning/error excerpts, `not_run`. Tolerate every
    missing input.
- Parsers needed (all stdlib `re`/`json`): grus-eda stdout
  regexes (`harness.md`), usage-dump headers/rows, OpenROAD
  `-verbose` GRT log lines (tuned against the real log), guide
  P-GR parser with escape resolution + strict-interior overlap
  (`comparison.md`), readback warning-code counters.

## 2. `congestion_probe.sh`

Bash, `set -euo pipefail`, executable, header comment in the
`probe.sh`/`placement_probe.sh` style. Phases
`all|artifacts|ref|probe|readback|compare|census`:

- Host guard for `ref`/`readback`: same docker/colima re-exec
  block as `placement_probe.sh` (image, `-u`, `/work`+`/pdk`
  mounts, `PDK_ROOT=/pdk`, `mkdir -p "${PDK_HOST_ROOT}"`,
  `container_reexec.*` captures, failure-shaped `openroad_*`
  captures on handoff failure). Inside-container detection
  identical (`/.dockerenv` or nix openroad path).
- Stale invalidation: explicit `rm -f` lists before each
  container handoff and before the grus-eda probes; on
  `artifacts` non-`reused`, clear
  `runs/congestion-probe/{ref,probe,readback,compare}` captures
  before `placement_probe.sh artifacts`+`ref` (never
  `placement_probe.sh census`, never `probe.sh census`, never
  delete `runs/placement-probe/` or `runs/probe/`).
- `artifacts`: `python3 emit_congestion_probe.py artifacts`; on
  non-`reused`, run `bash placement_probe.sh artifacts` then
  `bash placement_probe.sh ref` **once each** (captures under
  `runs/congestion-probe/artifacts/placement_*.{log,exit,
  runtime_s}`), then re-run with `--post-regen`.
- `ref` (container body): input pre-check (tlef + lef +
  `gcd.ref.def`) → `skipped.txt` + exit 0 if missing; else
  `openroad -version` → `openroad.version.txt`, generate
  `make_route.tcl` by heredoc (`reference.md` — route + guide +
  usage dump in one process), run one
  `openroad -no_init -no_splash` → `openroad_route.*`.
- `probe` (host): `cargo build --release -p grus-eda` →
  `probe/cargo-build.{log,exit}`; then `python3
  emit_congestion_probe.py probe` (two grus-eda subprocesses).
- `readback` (container body): per-leg pre-checks → per-leg
  `skipped.txt`; else two separate `openroad` processes
  (`readback/{ref,ours}/readback.tcl` →
  `openroad_readback.*` + leg SPEF).
- `compare`: `python3 emit_congestion_probe.py compare`.
- `census`: `python3 emit_congestion_probe.py census`.
- `all`: `artifacts` → `ref` → `probe` → `readback` → `compare`
  → `census`, with `ref`/`readback` invoked as `bash
  congestion_probe.sh <phase>` subprocesses so the host re-exec
  guard fires; a nonzero phase is recorded and does not stop
  census.

## 3. Run it for real

```
bash tests/designs/gf180mcu/congestion_probe.sh all
```

Expected on this host: `runs/placement-probe/` is absent →
`artifacts` verdict `regenerated` after one
`placement_probe.sh artifacts` (expected `reused` for its own 5
inputs) + one `placement_probe.sh ref` (canonicalize +
`global_placement -density 0.55` + `detailed_placement` →
`gcd.ref.def`, hash should match `04772711…`) → re-hash →
`ref` routes + dumps → `probe` builds and runs both grus-eda
commands → `readback` validates both guides → `compare` +
`census`. On a host where `runs/placement-probe/ref/gcd.ref.def`
already exists and matches, `artifacts` verdicts `reused` and no
placement phases run. Record actual runtimes; they go in the
results entry. If docker or the host Rust toolchain is
unavailable, the script must still emit a census with
`env_unavailable`/`ran:false` fields — degrade, don't abort.

## 4. Review the census before committing

- Every stage has an entry; failures have exit codes + excerpts.
- `inputs.artifacts.files` all `match:true` (or `decision`
  explains otherwise); `direct_routing_input.decision` states
  `reused`/`regenerated`/`unavailable`.
- `reference.usage_dump.parse_status == "ok"` with nonzero
  `row_count`; `guide.parse_status == "ok"`.
- `grus_eda.congestion.completed`/`route.completed` reflect the
  rule in `harness.md` (not just exit 0).
- `comparison.*.possible`/`blocker` match the evidence;
  `first_blocking_class` matches the selection order; quality
  outcomes (grid mismatch, gaps, overlap <0.70, readback counts)
  are findings under `none`, not blockers.
- Census is well under 1 MB; large outputs stayed under `runs/`.

## 5. Docs + commit split

Commit as logical units (Conventional Commits, English, agent
trailer), suggested split:

1. `test:` `emit_congestion_probe.py` + `congestion_probe.sh`
   (harness).
2. `test:` `congestion_probe_census.json` + `design/census.md`
   measured-results section + `docs/results/2026-12.md` entry
   (the measurement record, after a real run).
3. `docs:` `tests/designs/README.md` gf180mcu entry update +
   `docs/results.md` pointer/month-count.

`design/census.md` measured-results section mirrors
`pdk-gf180-placement-probe/design/census.md`: what ran, headline
numbers per question, divergences, first blocking class,
explicit not-run list. Fill it from the emitted census — never
hand-write numbers.

`docs/results/2026-12.md` entry needs: date, design (`gf180mcu
gcd congestion probe`), reference vs our values (ref grid +
usage-dump totals + wirelength/routed nets, ours grid + totals +
overflow metrics, grid/aggregate gaps, guide overlap/box-count
metrics, readback warning counts), runtimes (artifacts/ref/
probe/readback/compare), what was not run. Update
`docs/results.md` "Latest dated entries" and the 2026-12 month
count per the index rules (`rg -c "^#{2,3} 2026-"
docs/results/2026-12.md`).

`tests/designs/README.md`: add `congestion_probe.sh`,
`emit_congestion_probe.py`, `congestion_probe_census.json` to
the gf180mcu committed list and extend the measurement-only
scope statement with the congestion-probe slug/date — no
support claim.

## Files

- `tests/designs/gf180mcu/congestion_probe.sh` — new harness
- `tests/designs/gf180mcu/emit_congestion_probe.py` — new emitter
- `tests/designs/gf180mcu/congestion_probe_census.json` — new
  committed census
- `tests/designs/gf180mcu/runs/congestion-probe/` — gitignored
  outputs
- `tests/designs/README.md` — gf180mcu entry update
- `docs/results.md` — "Latest dated entries" pointer + month
  count
- `kurena/tasks/pdk-gf180-congestion-probe/design/census.md` —
  measured-results section
- `kurena/tasks/pdk-gf180-congestion-probe/design/` — these
  design docs
- `docs/results/2026-12.md` — dated verification entry
