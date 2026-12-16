# sta-min-period-reference — steps

Ordered, committable units. Fixture work only — no Rust, no version
bump (acceptance forbids `Cargo.toml`/`Cargo.lock` changes; a
test-fixture addition is not a functional change).

## Step 0 — baseline

- `git status` clean on the task branch.
- Baseline green: `cargo test --workspace --profile verify` and
  `cargo clippy --workspace --all-targets -- -D warnings` (the
  `workflow.toml` verify pair). No Rust changes are planned, so this
  only proves the tree was green before fixture files landed.

**Gate:** baseline green.

## Step 1 — fixture inputs + generator (one commit)

- `tests/designs/sta_edge/min_period/min_period.def` per `fixture.md` §1
  (5 components, 3 ports, 7 nets; `qdfr`/`qlt` single-pin nets per the
  `check_arcs` precedent — if OpenSTA/DEF rejects them, drop the pins
  from NETS and record it).
- Four SDCs per `fixture.md` §2.
- `patch_min_period.py` per `fixture.md` §3: brace-matched cell/pin
  lookup, exact `cell ("name")` matching, loud failure on missing or
  ambiguous targets, `--lib/--variant/--out` CLI, variant table as
  specified. Unit-check it on the host first against the real lib at
  `$PDK_ROOT/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib`
  (read-only input; output to a scratch dir) — all four variants must
  patch cleanly and a deliberately broken variant spec must fail loudly.
- `generate_ref.sh` per `fixture.md` §4 (self-containerizing preamble
  copied from `min_pulse_width`, `SCRATCH_DIR` intermediates,
  `collect_min_period_json` with no `!` in Tcl).

**Gate:** `bash tests/designs/sta_edge/min_period/generate_ref.sh`
completes inside the pinned image and writes
`min_period.reference.json`; every `runs[]` entry has the expected row
pins (`u_ff/CLK`, `u_dfr/CLK_N`, `u_lt/GATE_N` subset per variant). If
rows diverge from `fixture.md` §5 expectations, that is data — proceed
to Step 2 and let `census.md` record the measured behavior; do not tune
synthetic values to force the exploratory outcome.

## Step 2 — reproduction check (record, may fold into Step 3's commit)

- Rerun the exact committed `generate_ref.sh`.
- `git diff --exit-code -- tests/designs/sta_edge/min_period/` and
  `git status --porcelain -- tests/designs/sta_edge/min_period/` must
  be clean — the same check CI's sta_edge loop performs. Record the
  commands and result for `census.md`.

**Gate:** byte-for-byte reproduction confirmed.

## Step 3 — fixture README (one commit, may fold into Step 4)

- `tests/designs/sta_edge/min_period/README.md`: topology summary,
  the synthetic-value table (single source of truth — mirror
  `fixture.md` §3), the four SDC scenarios, the patch-variant
  descriptions, the report-visibility limitation (`-violators` shows
  only VIOLATED rows; no-flag shows only the worst row; MET rows not
  enumerable), provenance (public sky130hd cells; Liberty transformation
  synthetic, generated outside the repo; no PDK data committed), and
  the reproduction-check record.

## Step 4 — catalog + census + results shard (one commit)

- `tests/designs/README.md`: extend the `sta_edge` bullet list with a
  `min_period` line — hand-written sky130hd fixture, patched-lib
  provenance, golden emitted by committed `generate_ref.sh`, link to
  the fixture README. Draft text in `docs.md`.
- `kurena/tasks/sta-min-period-reference/design/census.md`: fill the
  verdict table with measured values per `census.md` (all seven
  hypotheses + the measured duplicate-arc rule + visibility record +
  reproduction record + row counts + not-run list).
- `docs/results/2026-12.md`: dated entry per `docs.md` — exact
  commands, runtime, fixture shape, patch variants, row counts, and
  what was not run.

**Gate:** docs committed; `cargo test --workspace --profile verify` +
clippy green (no Rust touched — expected pass, still run and record).

## Files

- `tests/designs/sta_edge/min_period/` — `min_period.def`,
  `viol_unc.sdc`, `viol_nounc.sdc`, `viol_prop.sdc`, `ideal.sdc`,
  `patch_min_period.py`, `generate_ref.sh`,
  `min_period.reference.json`, `README.md`
- `tests/designs/README.md`
- `docs/results/2026-12.md`
- `kurena/tasks/sta-min-period-reference/design/`
