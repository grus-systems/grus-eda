# steps — ordered work packages

## WP1 — CLI surface + parse tests

`crates/grus-eda/src/main.rs` only.

1. Add `PresetArg` (ValueEnum, `Quality`) + `posture()` next to
   `RipupArg`/`SteerSurchargeArg` (~L918–953), per api.md.
2. Add `DrtArgs.preset: Option<PresetArg>` with
   `conflicts_with_all = ["res_hist_step", "ripup"]` and the help
   text; touch up the `--res-hist-step`/`--ripup-mode` help clauses.
3. In `Commands::Drt` (~L2878–2917): resolve
   `(res_hist_step, ripup_arg)` via `args.preset`, convert to
   `RipupMode`, feed `MazeConfig`.
4. Extend `cli_drt_parses` (~L3514+) with the preset cases from
   tests.md §1.
5. `cargo build -p grus-eda` + `cargo test -p grus-eda` (the CLI
   crate's unit tests) + `cargo clippy -p grus-eda -- -D warnings`.
6. Manual: `cargo run -p grus-eda -- drt --help | grep -A3 preset`
   shows the documented expansion; a bogus/conflicting argv errors.

Commit candidate: `feat: Add --preset quality to grus-eda drt` —
include the `Cargo.toml` version bump in this commit (repo rule:
version rides with the functional change).

## WP2 — gcd byte-identity test

Same file, `mod tests`.

1. Add `cli_drt_preset_quality_byte_identical` per tests.md §2
   (two `run()` legs on gcd, `assert_eq!` on DEF bytes, temp-file
   cleanup).
2. Run it: `cargo test -p grus-eda cli_drt_preset_quality_byte_identical`
   — green. (`--profile verify` for the suite gate comes in WP4.)
3. Prove-red: set `posture()` step to `3`, rerun — must fail;
   restore `4`, rerun — green. Note the red run in the commit
   message (AGENTS §7 rule 7).
4. Record the emitted DEF sha256 (`shasum -a 256` on the temp
   outputs during a `--nocapture` run, or a dedicated pair of CLI
   invocations) for the results.md entry.

Fold into the WP1 commit if it lands together, else a `test:`
commit.

## WP3 — picorv32 preset leg (long pole, ~50 min route)

Run in the **main checkout** (not the worktree) so `runs/`
artifacts survive (kurena#39). Needs the WP1 release binary —
`cargo build --release -p grus-eda` in the main checkout on the
merged/committed code, or build the worktree binary and invoke it
by absolute path (state which was done in results.md).

1. Verify preconditions: `git status` clean-ish, PDK files exist,
   `picorv32.placed.def`/`.guide` present (else
   `tests/designs/picorv32/generate_ref.sh`).
2. Run the preset leg per tests.md §3 (`--no-self-drc --preset
   quality`, `GRUS_DRT_TIMING=1`, tee to
   `runs/drt-quality-preset/picorv32.preset.log`). Detached/background
   — it is the long pole; draft WP4 docs meanwhile.
3. On completion: `shasum -a 256` the DEF → must equal
   `0b9d6ccd29ebe59e0f026be259551002e475d41260805eef9e8e4a88889a5be9`.
   Extract the census lines (`unrouted=`, `iterations=`,
   `blocker-ext`, `route_ms`) for the cross-check.
4. Copy the filtered extract back to the worktree as
   `tests/designs/picorv32/picorv32.drt.quality-preset.preset.log`
   (grep ERE from `drt-s4-posture-eval/design/measurement.md`).
5. Fallback (only if the anchor is unusable): run the explicit-flag
   leg too and compare same-session; record which path ran.

## WP4 — docs + verify + close

1. `docs/e6-drt.md`: synopsis + verdict paragraph (docs.md §1–2).
2. `docs/status.md`: E6 cell clause + `Last updated:` entry with
   `v0.18.14`.
3. `docs/results.md`: the two dated entries (preset surface/gcd
   byte-identity; picorv32 leg) with verbatim numbers and filenames.
4. Verify: `cargo test --workspace --profile verify` and
   `cargo clippy --workspace -- -D warnings` (the workflow.toml
   verify commands) — both green. The verify suite includes the new
   gcd byte-identity test; picorv32 legs stay `#[ignore]`d as before.
5. Commit docs (+ extract) as `docs:`; confirm `git status` shows
   only intended paths; never `git add -A`.

## Acceptance mapping

| acceptance item | covered by |
|---|---|
| preset selects s4+displacer; `--help` documents | WP1 (`PresetArg`, help text) |
| DEF byte-identical on gcd + picorv32 | WP2 test + WP3 anchor leg |
| explicit-flag interaction defined/documented/tested | api.md table + WP1 parse tests |
| default/BothParties untouched | no core/default changes; existing digest/xxh3 pins must pass unmodified in WP4 verify |
| e6-drt.md + status.md record name/basis/caveat | WP4 |
| version bump same commit | WP1 (`Cargo.toml` 0.18.14) |
| verify + clippy green | WP4 |

## Files

- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `docs/e6-drt.md`
- `docs/status.md`
- `docs/results.md`
- `tests/designs/picorv32/picorv32.drt.quality-preset.preset.log`
