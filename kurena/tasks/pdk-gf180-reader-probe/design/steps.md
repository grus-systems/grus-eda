# Steps

Ordered implementation for the implement stage. Verification for the
whole ticket is `cargo test --workspace --profile verify` + clippy
`-D warnings` (no Rust changes expected, but the gate still runs).

## 1. `probe.sh` fresh-host fix

Add `mkdir -p "${PDK_HOST_ROOT}"` on the host side before the `docker
run` in `probe.sh` (host path default `~/.ciel`; the variable already
exists). Rationale in `harness.md`. No other `probe.sh` change.

## 2. `emit_reader_probe.py`

Single-file Python 3 stdlib script (same style as `emit_census.py`):

- `resolve()` — design-dir-relative paths, PDK variant dir from
  `$PDK_ROOT` (default `~/.ciel`), container-path mapping
  (`/pdk/ciel/gf180mcu/versions/<pin>/gf180mcuD`, `/work/...`).
- `expected_hashes()` — read committed `census.json`; return the 7
  `{logical_path, bytes, sha256}` expectations (4 from
  `artifacts[]`, 3 from `pdk.key_files`).
- Subcommands:
  - `artifacts` — hash present files, compare, write
    `runs/reader-probe/artifacts.json`, print verdict
    (`reused|regenerated|mismatch`). Missing files → `regenerated`.
  - `probes` — binary path comes from `GRUS_EDA_BIN` (default
    `target/release/grus-eda`, repo-root-relative; the `cargo build`
    is done by the caller `reader_probe.sh`, not here). Run the 10
    probe commands from `harness.md` via `subprocess.run`,
    `time.monotonic` wall timing, stdout/stderr to
    `runs/reader-probe/probes/<name>.stdout.log`/`.stderr.log`,
    per-probe `<name>.json` records (`failed_stage` parsed from stage
    markers per `harness.md`), count regexes, first-error excerpt.
    `sta_zero_wire_strict` gated on base exit 0. Floorplan `--out`
    paths under `runs/reader-probe/probes/`.
  - `census` — assemble `reader_probe_census.json` per `census.md`:
    environment, inputs, all probe records, flattened `sta` block,
    `cell_names` (DEF COMPONENTS `- <inst> <cell> + <STATUS> …`
    token 2 + the name-set extraction rules in `census.md`),
    `reference`, `comparison` (endpoint-set diff → per-field stats →
    report-level → top-20 divergences; rules in `reference.md`),
    `first_blocking_class` (selection order in `census.md`),
    `not_run`. Tolerate every missing input.
- Never import third-party packages; `json`, `hashlib`, `subprocess`,
  `re`, `time`, `pathlib`, `datetime`, `platform` only.

## 3. `reader_probe.sh`

Bash, `set -euo pipefail`, executable, header comment in the
`probe.sh` style. Phases `all|artifacts|probes|ref|census`:

- Host guard pattern copied from `probe.sh`: the `ref` phase re-execs
  into `ghcr.io/librelane/librelane:3.0.16` via the same docker/colima
  fallback block (image var, `-u "$(id -u):$(id -g)"`, `-v repo:/work`,
  `-v "$PDK_HOST_ROOT":/pdk`, `-e PDK_ROOT=/pdk`,
  `-w /work/tests/designs/gf180mcu`, `bash
  /work/tests/designs/gf180mcu/reader_probe.sh ref`). `mkdir -p
  "$PDK_HOST_ROOT"` before `docker run` (same fresh-host fix).
- `artifacts`: `python3 emit_reader_probe.py artifacts`; on
  `regenerated` run `bash probe.sh env && bash probe.sh flow` (never
  `census`), then re-run the artifacts check.
- `probes`: `cargo build --release -p grus-eda`, then
  `python3 emit_reader_probe.py probes`.
- `ref` (container body): input-existence pre-check → write
  `skipped.txt` + exit 0 if missing; else generate
  `runs/reader-probe/ref/dump_sta_ref.tcl` (heredoc `<<'EOF'`, Tcl in
  `reference.md`), capture `openroad.{command,exit,runtime_s,log,
  version.txt}`, Tcl writes `sta_reference.json`.
- `census`: `python3 emit_reader_probe.py census`.
- Inside-container detection identical to `probe.sh`
  (`/.dockerenv` or nix openroad path) so the `ref` re-exec lands in
  the body, not another docker call.

## 4. Run it for real

```
bash tests/designs/gf180mcu/reader_probe.sh all
```

Expected on this host: PDK already fetched → `artifacts` verdict
`regenerated` anyway (no `runs/` in this worktree) → `probe.sh
env`+`flow`
regenerate the gcd artifacts (~1 min; the scoping run measured 60 s
cold including the PDK fetch, which is already cached here) → probes
run (host `cargo build --release -p grus-eda` first) → `ref` runs
openroad → census written. Record actual runtimes; they go in the
results entry.

If docker/colima or the host Rust toolchain is unavailable in the
implement environment, the script must still produce a census with
`env_unavailable` / `ran:false` fields — degrade, don't abort. (The
scoping worktree's `runs/` cannot be assumed present.)

## 5. Review the census before committing

- Every probe has an entry; failures have `failed_stage` +
  `first_error` excerpts.
- `inputs.*.match` all true (or `decision` explains otherwise).
- `comparison.possible` reflects reality; `first_blocking_class`
  matches the evidence.
- `cell_names.def.gf180_prefixed_names` is non-empty (sanity: the DEF
  really uses `gf180mcu_fd_sc_mcu7t5v0__*` cells) and
  `cell_names.resolution_diffs` is populated (empty lists are a valid
  measurement — record them, don't omit the block).

## 6. Docs + commit split

Commit as logical units (Conventional Commits, English, agent
trailer), suggested split:

1. `fix:`/`chore:` `probe.sh` mkdir fix (tiny, separate).
2. `test:` `emit_reader_probe.py` + `reader_probe.sh` (harness).
3. `test:` `reader_probe_census.json` + `design/census.md` results
   narrative + `docs/results/2026-12.md` entry (the measurement
   record, after a real run).
4. `docs:` `tests/designs/README.md` gf180mcu entry update.

`design/census.md` (new file under
`kurena/tasks/pdk-gf180-reader-probe/design/`) is the measured-results
narrative mirroring `pdk-gf180-scoping/design/census.md`: what ran,
headline numbers per question, divergences, first blocking class,
explicit not-run list. Fill it from the emitted census — never
hand-write numbers (AGENTS.md rule 1/2).

`docs/results/2026-12.md` entry needs: date, design (`gf180mcu gcd
reader/STA probe`), reference vs our values per compared field group,
max diffs, runtimes (probes + sta + openroad), what was not run. Also
add the one-line pointer under "Latest dated entries" in
`docs/results.md` (index convention from the scoping ticket).

## Files

- `tests/designs/gf180mcu/probe.sh` — fresh-host `mkdir -p` fix only
- `tests/designs/gf180mcu/reader_probe.sh` — new harness
- `tests/designs/gf180mcu/emit_reader_probe.py` — new emitter
- `tests/designs/gf180mcu/reader_probe_census.json` — new committed census
- `tests/designs/gf180mcu/runs/` — gitignored outputs (probe logs,
  STA JSONs, ref JSON/Tcl/logs, floorplan byproducts)
- `tests/designs/README.md` — gf180mcu entry update
- `docs/results.md` — "Latest dated entries" pointer line
- `kurena/tasks/pdk-gf180-reader-probe/design/census.md` — results narrative
- `kurena/tasks/pdk-gf180-reader-probe/design/` — these design docs
- `docs/results/2026-12.md` — dated verification entry
