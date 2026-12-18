# Steps — implementation order

Design docs only at this stage; this file sequences the
implementation work for the IMPLEMENT stage. Order is
dependency-driven: emitters before harness before real
runs before docs.

## 1. `emit_cts_probe.py` — bottom-up

Write the emitter first (the shell script is thin and
depends on its subcommands existing):

1. Module skeleton: imports (stdlib + the three committed
   emitters' helpers per `harness.md`), path constants,
   `main()` dispatch on `artifacts|probe|compare|census`.
2. `input_specs()` + `expected_for()` + `cmd_artifacts()`
   — pin the 5 inputs against `census.json` (via
   `expected_hashes`) and `placement_probe_census.json`
   (`reference.def_bytes`/`def_sha256`); write
   `artifacts.json`; implement the one-shot regen path
   (two `placement_probe.sh` subprocess calls +
   `--post-regen` re-hash). Verify `python3
   emit_cts_probe.py artifacts` on this worktree — expect
   `regenerated` (runs/placement-probe absent here) or
   `reused`/`mismatch` depending on what the cascade
   produces; the record itself is the check.
3. `cmd_probe()` — guards, the spec-fixed argv,
   `GRUS_PHASE_TIMING=1`, captures, `probe/cts.json`.
   Test with a deliberately wrong input? No — test only
   the guard paths (`not_ran` records) since the real leg
   runs once.
4. `cmd_compare()` — port sky130 step-B parsing
   (scalars, report surface, census aggregation, code
   census, markers, hashes) with degrade-not-fail;
   buffer-family LEF/liberty parse; `comparison.json`.
5. `cmd_census()` — `first_blocking_class` ordered
   classifier (patterns + quoted evidence), `not_run`
   list, warnings cap, census write.

## 2. `cts_probe.sh` — phase orchestrator

Mirror `congestion_probe.sh`/`drt_probe.sh` structure:
`all|artifacts|ref|reference|probe|compare|comparison|
census`, container re-exec guard for `ref`, invalidation
lists, `emit` dispatch. `bash -n` syntax check; dry-run
`artifacts` phase end-to-end (it is host-side and safe —
it only hashes + may invoke committed placement phases).

## 3. Real run

`bash tests/designs/gf180mcu/cts_probe.sh all` — expected
first-run behavior on a fresh worktree:

- `artifacts`: `runs/placement-probe/` missing →
  `placement_probe.sh artifacts` runs (which itself may
  cascade `probe.sh env`+`flow` → container re-exec for
  the scoping flow — that is the committed upstream
  behavior, allowed and recorded), then
  `placement_probe.sh ref` (container re-exec), then
  re-hash → expect `regenerated` with all 5 inputs
  `match:true`.
- `ref`: container re-exec → OpenROAD CTS on
  `gcd.ref.def`. Open question the probe answers: does
  TritonCTS complete on gf180mcuD in the pinned image?
  (Librelane's gf180mcuD flow config uses the same
  clkbuf progression, so plausibly yes — measured, not
  assumed.)
- `probe`: `cargo build --release -p grus-eda` then one
  `grus-eda cts`. Expected first failure per
  `overview.md`: buffer-macro resolution
  (`sky130_fd_sc_hd__clkbuf_*` not in gf180 tech DB) →
  `grus_buffer_resolution`. Record actual.
- `compare` + `census`: assemble + classify.

Capture every phase exit/runtime; a failed phase is
recorded, not fatal to census.

## 4. Committed census + docs

1. Verify `cts_probe_census.json` < 1 MB, well-formed,
   all required blocks present, `not_run` complete,
   `first_blocking_class` ∈ the 12+`none` set.
2. `census.md` measured-results appendix (this design
   dir).
3. `docs/results/2026-12.md` — one dated entry: what
   ran, reference headline numbers, grus blocker
   evidence, blocking class.
4. `docs/results.md` — "Latest dated entries" index
   line + bump the 2026-12 month count if that section
   tracks it (match existing entry style exactly).
5. `tests/designs/README.md` — gf180mcu committed-file
   list gains `cts_probe.sh`, `emit_cts_probe.py`,
   `cts_probe_census.json`; scope statement updated in
   the established style (measurement-only, what was
   measured, what remains unclaimed).

## 5. Verify lanes

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

No production Rust changes are expected, so both should
pass trivially; run them anyway (spec requires).
Python side: `python3 -c "import ast; ast.parse(...)"`
or `python3 -m py_compile emit_cts_probe.py` for syntax;
stdlib-only is enforced by inspection (no third-party
imports) — there is no Python test lane.

## 6. Commit split (suggested)

1. `tests/designs/gf180mcu/cts_probe.sh` +
   `emit_cts_probe.py` (+ generated
   `cts_probe_census.json` once the real run exists —
   the census is meaningless before it; if the pipeline
   prefers, commit harness first then census+docs in a
   second commit).
2. `docs/results/2026-12.md`, `docs/results.md`,
   `tests/designs/README.md`.
3. Design docs under `kurena/tasks/pdk-gf180-cts-probe/
   design/` (pipeline artifact, stays committed).

## Files

- `tests/designs/gf180mcu/cts_probe.sh` — phase harness
- `tests/designs/gf180mcu/emit_cts_probe.py` — emitter
  (artifacts/probe/compare/census)
- `tests/designs/gf180mcu/cts_probe_census.json` —
  committed compact census (generated, < 1 MB)
- `tests/designs/gf180mcu/runs/cts-probe/` — gitignored
  scratch (Tcl, logs, census text, scalars, post-CTS
  DEFs, JSONs)
- `tests/designs/README.md` — file list + scope
  statement
- `docs/results/2026-12.md` — dated entry
- `docs/results.md` — index line
- `kurena/tasks/pdk-gf180-cts-probe/design/` — these
  documents
