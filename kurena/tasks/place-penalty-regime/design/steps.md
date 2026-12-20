# place-penalty-regime — Implementation steps

Order puts the solver change first (it must compile and run before any
measurement is meaningful), then test-bound updates, then measurement,
golden regen, docs, and version — matching the `place-b2b-initial`
precedent of landing code before goldens.

## 1. `nesterov.rs` — regime change

- Add `DENSITY_PENALTY_FACTOR` constant and replace `lambda_k`
  initialization with the fixed `density_penalty` per `regime.md`.
- In the loop: rename `lambda_k` uses to `density_penalty`; delete the
  lambda-update block, `hpwl_cur`, `est_hpwl_um`, and the per-iteration
  `compute_hpwl_um` call.
- Change `NesterovConfig::default().max_iters` 300 → 1000 (working
  value; finalize from measurements).
- `cargo check -p grus-eda-core` — expect dead-code warnings only if
  anything was missed; there should be none after the deletions.

## 2. Compile-and-smoke the new regime

- `cargo test -p grus-eda-core nesterov` — the gcd test will likely
  fail on `iterations < 300` (expected; update in step 3) but must show
  `converged` and `final_overflow <= 0.10`. If it does **not**
  converge, stop and run the `regime.md` tuning protocol before
  touching anything else.
- Quick manual check on the smallest real input:
  `cargo build --release -p grus-eda && ./target/release/grus-eda place
  --tlef <nom.tlef> --lef <hd.lef> --def tests/designs/gcd/
  gcd.floorplan.def --out-def /tmp/gcd_new.def` — confirm convergence
  line and runtime.

## 3. Test-bound updates

- `nesterov.rs` gcd test + `legalize.rs` aes/jpeg/ibex/picorv32 tests:
  replace `iterations < 300` bounds per `tests.md`.
- `cargo test -p grus-eda-core placement::` — all green, including the
  5% legalized-HPWL bounds. A bound failure here is a real finding:
  tune the factor per `regime.md` or stop and report; never relax the
  assertion.

## 4. Full-design measurement sweep

- Run `grus-eda place` (release) on all six floorplan DEFs — gcd, aes,
  jpeg, ibex, picorv32 (gitignored seeds, present in worktree) and
  latchscale s1 (needs `generate.sh s1` first for its floorplan DEF;
  do this now since step 5 needs it anyway).
- Record per design: converged, iterations, final_overflow, GP
  final_hpwl_um, wall runtime; plus legalized HPWL dbu (place stdout
  prints it) and `--diag-json` `global_placement` totals where useful
  for the terminal-gamma check.
- Decide final `DENSITY_PENALTY_FACTOR` (default 0.00008 unless the
  sweep forces tuning) and final `max_iters` (worst observed × ~1.25
  headroom, ≥ 1000). Re-run the sweep if either changed.
- Byte-determinism: two `place` runs on gcd.floorplan.def → `cmp`;
  record sha256s.

## 5. Golden regeneration + downstream check

- `tests/designs/latchscale/generate.sh s1` (or just its place leg if
  the floorplan DEF already exists from step 4) → regenerates
  `latchscale_s1.placed.def`; `git diff --stat` it.
- Re-run the latchscale place leg once more → byte-identical golden.
- `cargo test -p grus-eda-core latchscale` — confirm the two
  latchscale-consuming STA tests stay green.

## 6. Docs + version + gates

- `docs/e2-placement.md` edits per `docs.md`.
- `docs/results/2026-12.md` dated entry; `docs/status.md` E2 paragraph
  only if numbers moved.
- Bump `[workspace.package] version` 0.18.26 → 0.18.27 (patch:
  functional change under 0.x) in `Cargo.toml`, same commit.
- Gates: `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo fmt --check`.
- Commit: `feat:` message with the before/after table, factor/max_iters
  rationale, golden note, determinism shas, agent trailer. Stage
  explicit paths only.
