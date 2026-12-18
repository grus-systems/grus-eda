# Steps — implementation order

Design docs committed first (`kurena push --detach`
planning stage), then implementation as **one logical
commit** (the probe harness + census + results entry —
the spec's `## Files` is a single deliverable; split
only if the diff grows unwieldy, harness first then
emitter+census+entry as a second commit).

## Implementation steps

1. **`emit_cts_quality_probe.py`** — path resolution,
   `input_specs()` (6 inputs, 3 oracles),
   `expected_for()`, `artifacts` verdict + regen record,
   `ours` guards + single argv subprocess →
   `ours/cts.json`, `compare` projection + metrics +
   `reference_recheck` + `tcl_identical_modulo_def_path`
   → `compare/comparison.json`, `census` schema +
   ordered `first_blocking_class` classifier +
   `substitutions` + `clock_cell_family` + `not_run` +
   `warnings` → `cts_quality_probe_census.json`. Reuse
   by import per `harness.md`; never modify the imported
   emitters.
2. **`cts_quality_probe.sh`** — phases `all|artifacts|
   ours|analyze|compare|comparison|census`; container
   re-exec guard for `analyze`; invalidation lists;
   DEF staging (`cp` + `skipped.txt`); `write_tcl` ×2
   (only `DEF` token differs); `run_openroad`-style
   captures per leg; the analyze Tcl per
   `analysis.md` (read order TLEF→LEF→DEF→SDC, markers,
   `set_wire_rc -layer Metal2`, `estimate_parasitics
   -placement`, `check_placement -verbose` bracketed,
   skew/`worst_clock_skew`, propagated-clock latency
   sweep + `sta::worst_slack`/`total_negative_slack`
   `-max`/`-min`, master-set census, HPWL, scalars).
3. **Real run** — `bash tests/designs/gf180mcu/
   cts_quality_probe.sh all` end-to-end (host; `analyze`
   self-re-execs into the pinned container — Colima
   must be up: `mise exec docker-cli@latest
   colima@latest lima@latest -- colima start --memory 12
   --cpu 8` per AGENTS.md §2).
4. **Verify captures** — `runs/cts-quality-probe/
   artifacts.json` verdict; `ours/cts.json` (expect:
   `exit_code:0`, `completed:true`, `load_phases.
   observed:true` — the goal asserts ~50 ms exit 0;
   record whatever happens); `analyze/{ref,ours}/
   openroad_analysis.exit` both 0 (a DEF parse failure
   on ours is a *finding*, not a harness bug — check
   `first_blocking_class` evidence reads correctly);
   `analysis_scalars.tcl` + `analysis_census.txt` per
   leg; `compare/comparison.json` two-sided metrics +
   `reference_recheck`; committed census written.
5. **`census.md` appendix** — `## Measured results`
   section filled from captures (never expectations).
6. **`docs/results/2026-12.md`** — one dated entry in
   the established format (see below).
7. **Verify lanes** — `## Verify` lanes per spec
   (`test-workspace` + `clippy` — no Rust touched, but
   the lanes still run); `cargo test --workspace
   --profile verify` and clippy `-D warnings` must
   pass. Also `python3 -m py_compile
   emit_cts_quality_probe.py` + `bash -n
   cts_quality_probe.sh` as local sanity (not a lane).
8. **Commit** — explicit paths only (never `git add
   -A`): the two new harness files, the committed
   census JSON, the design docs (already committed at
   planning), `docs/results/2026-12.md`, this
   `census.md` appendix. Message per AGENTS.md
   conventional-commit style + agent trailer.

## Expected real-run shape (expectations, not promises)

- `artifacts`: this worktree's `runs/` lacks
  `placement-probe/` + `cts-probe/` → first pass
  `regenerated`, cascade `placement_probe.sh artifacts`
  (which may itself cascade `probe.sh env`+`flow`) →
  `placement_probe.sh ref` → `cts_probe.sh ref`, each
  once, exits recorded. `gcd.cts.def` hash must equal
  `4acc2daf…` post-regen or `match:false` stands as
  data.
- `ours`: `cargo build --release -p grus-eda` then one
  `grus-eda cts` with the gf180 flag surface. Goal
  asserts exit 0 ~50 ms → `gcd.cts.ours.def` +
  `cts.report.json` produced. A failure is recorded
  verbatim (`first_error`, `first_blocking_class`
  evidence) — do not tune.
- `analyze`: two clean `openroad` processes in the
  pinned container. `ref` should reproduce the
  committed in-CTS values closely
  (`reference_recheck` deltas near zero — any real
  divergence is the interesting Q4 finding);
  `ours` measures whatever DEF grus-eda wrote.
- `compare`/`census`: `comparison.json` + committed
  census; `first_blocking_class` almost certainly
  `none` if both legs run clean with 0 ours
  violations — or `placement_illegal`/`def_parse`/
  `analysis_crash`/`output_parse` with verbatim
  evidence if not.

## `docs/results/2026-12.md` entry

Established format (mirroring the `pdk-gf180-cts-probe`
entry): `### <date> — pdk-gf180-cts-quality-probe:
<one-line outcome>` then narrative — what ran (phases,
container pin, flag surface), the measured numbers
(ours vs ref skew/latency/WNS-TNS/legality, deltas,
reference recheck), runtime, divergences/failures with
root cause named, and the residual ("measurement only —
no tuning; gap is next ticket's input"). Failed or
divergent runs stay in the log per AGENTS.md §2 —
including the regeneration cascade if it ran.

## Deliberately untouched (verify before commit)

`cts_probe.sh`, `emit_cts_probe.py`,
`cts_probe_census.json`, `placement_probe.*`,
`congestion_probe.*`, `drt_probe.*`, `reader_probe.*`,
`probe.sh`, `emit_census.py`, `census.json`,
`tests/designs/generate_cts_ref.sh`,
`tests/designs/gcd/*.reference.json`, all `crates/`,
`Cargo.toml`/`Cargo.lock`, `tests/designs/README.md`,
`docs/results.md`, any `runs/` content (gitignored).
`git status` must show only the spec's `## Files`.
