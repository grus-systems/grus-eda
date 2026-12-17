# Steps

Ordered implementation for the implement stage. Verification for the
whole ticket is `cargo test --workspace --profile verify` + clippy
`-D warnings` (no Rust changes expected, but the gate still runs).
The design docs under `kurena/tasks/pdk-gf180-placement-probe/design/`
are pipeline artifacts and stay committed; this ticket adds the two
harness files, the emitted census, and the results/docs entries.

## 1. `emit_placement_probe.py`

Single-file Python 3 stdlib script (same style as
`emit_reader_probe.py`/`emit_census.py`):

- `resolve()` — design-dir-relative paths; scratch root
  `runs/placement-probe/{canonical,ref,probe,validate}`; PDK variant
  dir from `$PDK_ROOT` (default `~/.ciel`); container-path mapping
  (`/pdk/ciel/gf180mcu/versions/<pin>/gf180mcuD`, `/work/...`).
- `input_specs()` — the **5** pinned inputs only: tt LIB, cell LEF,
  nom TLEF, `runs/probe/21-openroad-ioplacement/gcd.def`,
  `runs/probe/final/sdc/gcd.sdc`.
- `expected_hashes()` — read committed `census.json`; select the
  matching `artifacts[]`/`pdk.key_files` entries (reuse
  `emit_reader_probe.expected_hashes()` by import or replicate the
  same lookup; do not change the reader emitter).
- Reuse by import (`import emit_reader_probe as reader`):
  `sha256_file`, `read_json`, `read_text`, `rel_design`,
  `logical_path`, `iso_now`, `first_error_excerpt`,
  `stderr_excerpt`, `tool_version`. The import is safe — the reader
  emitter's `main()` is guarded.
- Subcommands:
  - `artifacts [--post-regen --env-exit N --flow-exit N]` — hash the
    5 inputs, compare, write `runs/placement-probe/artifacts.json`,
    print `reused|regenerated|mismatch` (same decision semantics as
    the reader probe).
  - `probe` — run the single `grus-eda place` subprocess per
    `harness.md`, capture stdout/stderr/exit/`runtime_ms`, parse the
    regex set into `probe/place.json`, hash `gcd.ours.def`. Record
    `ran:false` when the canonical DEF or binary is absent.
  - `census` — assemble `placement_probe_census.json` per `census.md`:
    environment, inputs, canonicalization (counts JSON + DEF-text
    counts), reference (GP/DPL parses + `hpwl_ref`), grus probe record,
    validation (`check_placement` violations + separate
    `detailed_placement` metrics + `hpwl_ours`), `hpwl_comparison`,
    `stdout_hpwl`, `first_blocking_class` (selection order in
    `census.md`), ≤20 warning/error excerpts, `not_run`. Tolerate every
    missing input.
- Parsers needed: grus stdout regexes (`harness.md`), OpenROAD
  `Global placement finished at iteration`, `Placement Analysis`
  block, `check failed (N)` sum, `getTermBBox` JSONs, canonical
  `type|status` counts JSON, DEF-text section counts. All stdlib
  `re`/`json`.

## 2. `placement_probe.sh`

Bash, `set -euo pipefail`, executable, header comment in the
`probe.sh`/`reader_probe.sh` style. Phases
`all|artifacts|ref|probe|validate|census`:

- Host guard for `ref`/`validate`: same docker/colima re-exec block as
  `reader_probe.sh` (image, `-u`, `/work`+`/pdk` mounts, `PDK_ROOT=/pdk`,
  `mkdir -p "${PDK_HOST_ROOT}"`, `container_reexec.*` captures,
  failure-shaped `openroad_*` captures on handoff failure). Inside-
  container detection identical (`/.dockerenv` or nix openroad path).
- Stale invalidation: explicit `rm -f` lists before each container
  handoff and before the grus probe; on `artifacts` non-`reused`,
  clear `runs/placement-probe/{canonical,ref,probe,validate}` captures
  before `probe.sh env`+`flow` (never `probe.sh census`, never delete
  `runs/probe/`).
- `artifacts`: `python3 emit_placement_probe.py artifacts`; on
  `regenerated` run `bash probe.sh env && bash probe.sh flow` once,
  then re-run with `--post-regen --env-exit … --flow-exit …`.
- `ref` (container body): input pre-check → `skipped.txt` + exit 0 if
  missing; else generate the three Tcl files by heredoc
  (`canonicalization.md`, `reference.md`) and run three separate
  `openroad -no_init -no_splash` processes with
  `openroad_{canonical,ref,hpwl_ref}.{command,exit,runtime_s,log}`;
  record `openroad.version.txt`.
- `probe` (host): `cargo build --release -p grus-eda` →
  `probe/cargo-build.{log,exit}`; then `python3
  emit_placement_probe.py probe`.
- `validate` (container body): input pre-check (`gcd.ours.def` +
  tlef + lef) → `skipped.txt` + exit 0 if missing; else two separate
  OpenROAD processes (`check_hpwl.tcl` → `openroad_check.*` +
  `hpwl_ours.json`; `dpl_validate.tcl` → `openroad_dpl.*`, no
  `write_def`).
- `census`: `python3 emit_placement_probe.py census`.
- `all`: `artifacts` → `ref` → `probe` → `validate` → `census`, with
  `ref`/`validate` invoked as `bash placement_probe.sh <phase>`
  subprocesses so the host re-exec guard fires; a nonzero phase is
  recorded and does not stop census.

## 3. Run it for real

```
bash tests/designs/gf180mcu/placement_probe.sh all
```

Expected on this host: `runs/probe/` already holds the pinned scoping
artifacts → `artifacts` verdict `reused` (no `probe.sh env`/`flow`);
on a fresh host or any miss/mismatch the same phase runs
`probe.sh env`+`flow` once before `ref` canonicalizes + runs the
OpenROAD reference + ref HPWL → `probe` builds grus-eda and runs
`place` → `validate` checks/DPLs/HPWLs the ours DEF → census written.
Record actual runtimes; they go in the results entry. If docker or the
host Rust toolchain is unavailable, the script must still emit a census
with `env_unavailable`/`ran:false` fields — degrade, don't abort.

## 4. Review the census before committing

- Every stage has an entry; failures have exit codes + excerpts.
- `inputs.*.match` all true (or `decision` explains otherwise).
- `canonicalization.marked_core` equals the `CORE|PLACED` pre-count;
  `post_counts` shows `CORE|UNPLACED`.
- `grus_eda.probe.completed` reflects the rule in `census.md` (not just
  exit 0); `stdout_hpwl.diff_dbu` is an exact integer.
- `hpwl_comparison.possible`/`blocker` and `first_blocking_class`
  match the evidence; quality outcomes (gap >5%, violations, moved)
  are findings under `none`, not blockers.
- Census is well under 1 MB; large outputs stayed under `runs/`.

## 5. Docs + commit split

Commit as logical units (Conventional Commits, English, agent
trailer), suggested split:

1. `test:` `emit_placement_probe.py` + `placement_probe.sh` (harness).
2. `test:` `placement_probe_census.json` + `design/census.md`
   measured-results section + `docs/results/2026-12.md` entry (the
   measurement record, after a real run).
3. `docs:` `tests/designs/README.md` gf180mcu entry update +
   `docs/results.md` pointer/month-count.

`design/census.md` measured-results section mirrors
`pdk-gf180-reader-probe/design/census.md`: what ran, headline numbers
per question, divergences, first blocking class, explicit not-run
list. Fill it from the emitted census — never hand-write numbers.

`docs/results/2026-12.md` entry needs: date, design (`gf180mcu gcd
placement probe`), reference vs our values (canonicalization counts,
grus GP/legalization/HPWL, OpenROAD reference HPWL, check/detailed
validation, HPWL gaps), runtimes (artifacts/ref/probe/validate), what
was not run. Update `docs/results.md` "Latest dated entries" and the
2026-12 month count per the index rules (`rg -c "^#{2,3} 2026-"
docs/results/2026-12.md`).

`tests/designs/README.md`: add `placement_probe.sh`,
`emit_placement_probe.py`, `placement_probe_census.json` to the
gf180mcu committed list and extend the measurement-only scope
statement with the placement-probe slug/date — no support claim.

## Files

- `tests/designs/gf180mcu/placement_probe.sh` — new harness
- `tests/designs/gf180mcu/emit_placement_probe.py` — new emitter
- `tests/designs/gf180mcu/placement_probe_census.json` — new committed census
- `tests/designs/gf180mcu/runs/placement-probe/` — gitignored outputs
- `tests/designs/README.md` — gf180mcu entry update
- `docs/results.md` — "Latest dated entries" pointer + month count
- `kurena/tasks/pdk-gf180-placement-probe/design/census.md` — measured-results section
- `kurena/tasks/pdk-gf180-placement-probe/design/` — these design docs
- `docs/results/2026-12.md` — dated verification entry
