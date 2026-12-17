# Steps — implementation order and commit split

## 1. Write `emit_drt_probe.py`

`tests/designs/gf180mcu/emit_drt_probe.py`, stdlib-only,
`main()`-guarded. Order of construction (bottom-up so each piece
is testable before the orchestrator exists):

1. Imports + constants: `IMAGE`, `PIN`, `VARIANT`, `SCL`,
   `PDK_HOST_ROOT`, run-root `runs/drt-probe`, the 6
   `input_specs()`, `expected_for()` reading the three censuses
   (`emit_reader_probe.expected_hashes` for PDK+SDC,
   `placement_probe_census.json` `reference.def_*` for
   `gcd.ref.def`, `congestion_probe_census.json`
   `grus_eda.route.out_guide` → `comparison.guide_comparison.
   guides.ours` fallback for `gcd.ours.guide`).
2. `cmd_artifacts` — hash/compare → `artifacts.json` → verdict;
   `--post-regen` + exit-code passthroughs for the
   `congestion_rerun` record.
3. Ported step-C arithmetic (pure functions first):
   `def_units`, `nets_entries`, `parse_path`, `routed_metrics`,
   `via_names_meaning` (TLEF `VIA`/`END` parse with
   `^\s*VIA` — the gf180 indentation fix), `parse_openroad_log`
   (code census, ANT verdicts, `DRT-TIME`/`DRT-BEFORE`/`DRT-SURFACE`/
   `DRT-PROBE`/`DRT-FATAL` extraction, phase buckets,
   `phase_split_status`).
4. `cmd_compare` — per-variant assembly → `comparison.json` per
   `comparison.md`.
5. `cmd_census` — `first_blocking_class` ordered classifier
   (exactly the 10 categories in `census.md`), `not_run`,
   `warnings` cap → `drt_probe_census.json`.

Do not import `emit_congestion_probe` (unneeded weight); import
the two helper modules listed in `harness.md` only.

## 2. Write `drt_probe.sh`

`tests/designs/gf180mcu/drt_probe.sh` — thin orchestrator per
`harness.md`: usage/phase dispatch, `all` ordering with
subprocess invocation of the two container phases, container
re-exec guards (`/.dockerenv`/nix-openroad check → docker run
with `-v repo:/work -v $PDK_HOST_ROOT:/pdk -e PDK_ROOT=/pdk`),
`invalidate_*` lists including `compare/comparison.json`,
`skipped.txt` pre-checks, `write_tcl` heredoc generation,
`run_openroad` capture helper, and the `artifacts` regen cascade
(`congestion_probe.sh artifacts` + `probe` once each, captured
under `artifacts/`).

## 3. Real run

```sh
cd tests/designs/gf180mcu
bash drt_probe.sh all
```

Prerequisites: Colima/Docker running, `~/.ciel` PDK present.
**Expected:** this worktree lacks `runs/placement-probe/` and
`runs/congestion-probe/`, so both direct inputs are absent and the
`artifacts` phase will run the full committed cascade —
`congestion_probe.sh artifacts` (which itself cascades
`placement_probe.sh artifacts`+`ref`, and `probe.sh env`+`flow`
only if its own inputs miss; `runs/probe/final/sdc/gcd.sdc`
exists) then `congestion_probe.sh probe` (cargo build + guide
emission). First run is substantially longer than a warm rerun;
that is the designed path and `congestion_rerun` records it.

Inspect in order: `runs/drt-probe/artifacts.json` (input verdicts
+ `congestion_rerun`), each variant's `openroad_drt.exit`/
`runtime_s`/`log` tail, `compare/comparison.json`, then
`drt_probe_census.json` (`first_blocking_class`, deltas, warning
census, `phase_split_status`).

## 4. Verify the run against the design

- `phase_split_status` — record which mode the real transcript
  showed; if `markers_not_interleaved`, the delegated split
  fields are legitimately `null` and that is the finding.
- Grammar surprises — any parse `blocker` is data; do **not**
  patch the parser to force `possible:true`.
- Confirm no committed census changed: `git status` must show
  only the new files + intended docs.
- Confirm `runs/` stayed untracked (gitignored).

## 5. Fill `design/census.md` measured-results appendix

Headline numbers (per-variant exit/runtime/DRC/antenna/
wirelength/vias/routed nets), delegated−baseline deltas,
`first_blocking_class`, `phase_split_status`, regen verdicts —
same appendix style as `kurena/tasks/pdk-gf180-congestion-probe/
design/census.md`.

## 6. Documentation updates

- `tests/designs/README.md` — gf180mcuD section: add
  `drt_probe.sh`, `emit_drt_probe.py`, `drt_probe_census.json`
  to the committed-file list; extend the measurement-only scope
  sentence to cover detailed-routing delegation (still no
  production claims).
- `docs/results/2026-12.md` — one dated entry in the established
  format (date, design, what ran, headline numbers, runtime,
  deviations/failures kept).
- `docs/results.md` — update the "Latest dated entries" pointer
  line and the 2026-12 month count
  (`rg -c "^#{2,3} 2026-" docs/results/2026-12.md`).

## 7. Verify lanes

Per spec `## Verify`: `test-workspace` and `clippy` lanes — no
Rust changes, so both should pass trivially; run them anyway.
Python is exercised by the real run itself (no pytest harness
exists for the probe emitters — consistent with the other
emitters).

## 8. Commit split (suggested)

1. `test: Add gf180mcu DRT delegation probe harness` —
   `drt_probe.sh` + `emit_drt_probe.py` (+ `design/` docs if the
   pipeline commits them separately — follow kurena convention:
   design docs are pipeline artifacts and stay committed).
2. `test: Record gf180mcu DRT delegation probe census` —
   `drt_probe_census.json` + `design/census.md` measured appendix.
3. `docs: Index gf180mcu DRT delegation probe results` —
   `tests/designs/README.md`, `docs/results/2026-12.md`,
   `docs/results.md`.

Never `git add -A`; stage explicit paths. `runs/` content is
gitignored and must not be staged.

## Files

- `tests/designs/gf180mcu/drt_probe.sh` — new
- `tests/designs/gf180mcu/emit_drt_probe.py` — new
- `tests/designs/gf180mcu/drt_probe_census.json` — new (generated)
- `tests/designs/gf180mcu/runs/drt-probe/` — gitignored scratch
- `tests/designs/README.md` — committed-file list + scope line
- `docs/results/2026-12.md` — dated entry
- `docs/results.md` — index pointer + month count
- `kurena/tasks/pdk-gf180-drt-delegation-probe/design/` — these
  documents (+ `census.md` appendix)

Untouched by contract: every existing gf180mcu probe file, all
three committed censuses + `census.json`,
`tests/designs/generate_drt_ref.sh`, sky130 goldens, all Rust
sources and manifests.
