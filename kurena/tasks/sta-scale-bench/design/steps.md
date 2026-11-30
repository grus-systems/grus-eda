# sta-scale-bench — implementation steps

Ordered so each step is committable and the risky unknown (synthesis
latch mapping) is resolved before any size work. Kurena tickets ≈ one
commit each; sizes here are bigger than the 50–150-line guideline where
the artifact demands it (a generator script, a measurement script) —
keep each ticket to one concern.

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

- `tests/designs/latchscale/` — generator script(s), `latchscale.sdc`,
  committed small DEFs, `latchscale.counts.txt`, `generate.sh`
- `tests/designs/README.md` — provenance entry
- `.gitignore` — large-artifact patterns
- `crates/grus-eda-core/src/sta/analysis.rs` — `sta.prepare.clock.parity`
  scope only (conditional)
- `Cargo.toml`, `Cargo.lock` — patch bump iff code lands
- `kurena/tasks/sta-scale-bench/measure.sh`
- `kurena/tasks/sta-scale-bench/design/` — these docs
- `docs/results.md`
- `docs/benchmarks.md`
