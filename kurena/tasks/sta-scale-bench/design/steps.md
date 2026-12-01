# sta-scale-bench — implementation steps

Ordered so each step is committable and the risky unknown (synthesis
latch mapping) is resolved before any size work. Kurena tickets ≈ one
commit each; sizes here are bigger than the 50–150-line guideline where
the artifact demands it (a generator script, a measurement script) —
keep each ticket to one concern.

## Revision 2 — review fixes (current step list)

Steps 1–6 below all landed in `6951c06`; review rejected on file
placement + script/docs defects. The remaining work is one small
fix-up ticket — specs and verified numbers in `review-fixes.md`:

1. **F1 logs**: `git mv` both `sta-scale-*.log` from repo root into
   `tests/designs/latchscale/`; update the results.md citation;
   change `measure.sh`'s default `OUT` into the same directory;
   add root-anchored `/sta-scale-*.log` to `.gitignore`.
2. **F2 generate.sh**: `want="${1:-all}"` + up-front `case` size
   validation before the `SIZES` loop (exit 2 + usage on unknown).
   Verify with `bash -n` and `generate.sh bogus` (must fail in <1 s,
   before docker). Do not run bare `generate.sh`.
3. **F3+F4 results.md**: "+3-line"→"+2-line"; rewrite the
   untimed-residue sentence with the recomputed per-size percentages;
   rewrite the contention paragraph from the two committed logs only
   (the `elapsed=586 ms` figure is in neither — drop or re-measure).
4. **F5 verify**: `cargo test --workspace --profile verify`,
   `cargo clippy --workspace --all-targets -- -D warnings`,
   `sh -n`/`bash -n` on the two scripts, `git status` shows no root
   logs. One commit for the whole fix-up (single review-response
   unit). No version bump — no functional code change.

---

## Original plan (landed in `6951c06` — record, not to-do)

## 1. Probe: does yosys produce `dlxt*` latches?

- Write minimal `latchpipe_probe.v` (one lane, few stages,
  `always_latch` + `always_comb` cone) under a scratch path (not yet
  committed, or commit as part of the fixture dir).
- Run yosys inside `ghcr.io/librelane/librelane:3.0.16` (colima per
  AGENTS §2: `mise exec docker-cli@latest colima@latest lima@latest --
  colima start --memory 12 --cpu 8` if not running): `read_verilog` →
  `synth -top` (or the minimal proc/opt/techmap/abc sequence) →
  `stat` + `write_verilog`; grep for `dlxt|dlxb|dlrt|dlrb`.
- Record outcome. Pass → Path A; fail → Path B (DEF generator). Write
  the decision + evidence into the eventual README/results entries.
- No repo files change unless the probe script itself is kept.

## 2. Fixture family skeleton (Path A or B per probe)

- Create `tests/designs/latchscale/` with `latchscale.sdc` (gcd.sdc
  shape, wildcard selectors) and the generator (`gen_latchscale.v` +
  `generate.sh` for Path A; `gen_def.py` for Path B — or both if the
  probe is ambiguous and B is needed anyway for exact sizes).
- Emit s1 (~1k cells); verify `grus-eda sta` runs clean on it
  (zero-wire, release binary, host PDK) and record cells/latches/nets.
- Commit: fixture dir + `.gitignore` entries + `tests/designs/README.md`
  provenance section + `latchscale.counts.txt` skeleton.

## 3. Remaining sizes

- Generate s2/s3/s4 per the chosen path; gitignore >1 MB artifacts;
  fill `counts.txt` (endpoints column filled in step 5).
- Path A note: synth.json → `grus-eda floorplan --json` → `grus-eda
  place` per size; keep `*.floorplan.def`/`*.synth.*` ignored.
- Sanity: `grus-eda sta` completes on s4 once before scripting the
  matrix (catches topology/SDC problems while cheap).

## 4. `measure.sh` + phase scope

- Commit `kurena/tasks/sta-scale-bench/measure.sh` implementing
  `measurement.md` (env, PDK paths, REPS per size, phase-report
  capture, RSS extraction, results-table output).
- Land `timing::phase("sta.prepare.clock.parity")` per
  `instrumentation.md` (patch version bump same commit if it goes in
  now; alternatively fold into this ticket's commit if measurement
  shows the residue first — decide by residue, not by preference).
- Smoke: run measure.sh on s1 end-to-end; inspect phase table sanity.

## 5. Measurement matrix

- Run all sizes × REPS; optional legs per `measurement.md` (SPEF s1,
  s4 `sample`, dfxtp control if cheap).
- Fill `counts.txt` endpoints; draft the `docs/results.md` entry.

## 6. Analysis + docs

- Compute scaling law + 100k extrapolation per `analysis.md`.
- Write `docs/results.md` entry and the `docs/benchmarks.md` section.
- Final verify: `cargo test --workspace --profile verify` + clippy
  `-D warnings` green (bench artifacts are inert inputs — suite should
  be unaffected; if the phase scope landed, its own tests cover it).
- Design docs reflect what landed (probe outcome, actual sizes, actual
  instrumentation) — update `fixtures.md`/`measurement.md` deltas if
  reality diverged.

## Files

Revision-2 touch list (operative — details in `review-fixes.md`):

- `tests/designs/latchscale/sta-scale-final-20261201-002952.log` — moved from repo root
- `tests/designs/latchscale/sta-scale-s123-20261130-235904.log` — moved from repo root
- `tests/designs/latchscale/generate.sh` — arg validation fix
- `kurena/tasks/sta-scale-bench/measure.sh` — default OUT path fix
- `docs/results.md` — numeric corrections + log citations + contention rewrite
- `.gitignore` — `/sta-scale-*.log` root-anchored insurance
- `kurena/tasks/sta-scale-bench/design/` — these docs

Landed in `6951c06`, no further change expected: `tests/designs/latchscale/`
(fixture family), `tests/designs/README.md`, `.gitignore` latchscale
patterns, `crates/grus-eda-core/src/sta/analysis.rs` (+2-line parity
scope), `Cargo.toml`/`Cargo.lock` (0.17.2), `docs/results.md` +
`docs/benchmarks.md` entries (revision edits two figures in
results.md only).
