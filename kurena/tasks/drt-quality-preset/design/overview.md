# drt-quality-preset — overview

Ship the measured s4+displacer posture as a named CLI preset on
`grus-eda drt`. Pure sugar: `--preset quality` must expand to
exactly `--res-hist-step 4 --ripup-mode displacer` and produce a
byte-identical routed DEF. No routing-behavior change —
`MazeConfig`, `RipupMode`, `ResHist`, and every router internal are
untouched; the expansion lives entirely in the CLI layer.

## Decisions

- **Flag**: `--preset <name>` (not `--quality`). The eval verdict
  (`docs/results.md` 2026-12-06, `drt-s4-posture-eval`) names "a
  `--preset`/posture mechanism bundling the s4 flags"; `--preset` is
  the mechanism, `quality` is the posture-agnostic preset name.
  `--quality` would collide semantically with the value it selects
  and is less extensible if a second non-quality preset ever lands.
- **Preset name**: `quality`. Deliberately not `s4` — `s4` is the
  internal iteration/res-hist parameter (`RES_HIST_STEP`), not a
  user-facing posture name (goal.md scope 1).
- **Expansion is literal**: `PresetArg::Quality` maps to
  `(res_hist_step = 4, ripup = Displacer)` with the `4` written as a
  literal, *not* `maze::RES_HIST_STEP`. Same rule as
  `s4_leg_for` (`tests/drt.rs` ~L1567): the preset is bound to the
  measured argv, and must not silently track the const if the K2
  pick is ever re-measured.
- **Precedence: hard error.** `--preset` declares
  `conflicts_with_all = ["res_hist_step", "ripup"]` (clap arg ids =
  field names; the `--ripup-mode` long does not change the id).
  Rationale: the preset *is* those flags — letting explicit knobs
  override per-field would bless unmeasured combinations (e.g.
  preset + `--res-hist-step 8`) and make "byte-identical to the
  explicit argv" ambiguous. clap rejects the mix at parse time.
  Verified against clap_builder 4.6.7 (`validator.rs`
  `validate_conflicts` filters on
  `check_explicit(&ArgPredicate::IsPresent)`): args carrying only
  `default_value_t` are not "explicitly present", so
  `--preset quality` alone does not false-conflict with the
  defaulted `--res-hist-step`/`--ripup-mode`.
- **Non-preset knobs unaffected**: `--max-iters`, `--occ`,
  `--no-wave-steer`, `--self-drc*`, `--reference`, etc. combine
  freely with `--preset` (the jpeg `capped@2` posture
  `--max-iters 2 --res-hist-step 4 --ripup-mode displacer` is the
  precedent — `--preset quality --max-iters 2` must parse).
- **Byte-identity proof, two legs**:
  - gcd: permanent in-suite CLI test — run the `drt` arm twice on
    `gcd.placed.def` + `gcd.guide` (preset argv vs explicit argv),
    `assert_eq!` on the emitted DEF bytes. Cheap (~2 s4 gcd runs).
  - picorv32: one-shot measurement leg during implementation —
    `--preset quality` DEF sha256 must equal the recorded
    explicit-flag anchor `0b9d6ccd29ebe59e0f026be259551002e475d41260805eef9e8e4a88889a5be9`
    (the eval's `picorv32.s4.def`, produced by the explicit argv at
    `5f572a0`; `git diff 5f572a0..HEAD` touches no `crates/` or
    `Cargo.toml`, so the anchor is valid on this tree). Fallback if
    the anchor is judged insufficient: rerun the explicit argv leg
    too (~2 × ~50 min serial) and compare same-session.
- **Version**: patch bump `0.18.13 → 0.18.14` in root
  `Cargo.toml` `[workspace.package]` — functional CLI addition while
  0.x (AGENTS §5 / global rules), same commit as the code change.

## Work packages

1. **WP1 — CLI surface** (`crates/grus-eda/src/main.rs`):
   `PresetArg` enum + `DrtArgs.preset` field + `posture()` +
   expansion in the `Commands::Drt` arm + help text; parse tests.
2. **WP2 — gcd byte-identity test** (same file, `mod tests`):
   `cli_drt_preset_quality_byte_identical` + prove-red.
3. **WP3 — picorv32 preset leg** (measurement, main checkout):
   run `--preset quality`, sha256 vs anchor, census cross-check,
   committed log extract.
4. **WP4 — docs + version + verify**: `docs/e6-drt.md`,
   `docs/status.md`, `docs/results.md`, `Cargo.toml` bump;
   `cargo test --workspace --profile verify` + clippy `-D warnings`.

WP3 is wall-clock bound (~50 min route) and can run detached while
WP4 docs are drafted; it needs the WP1 binary.

## Files

- `crates/grus-eda/src/main.rs`
- `Cargo.toml`
- `docs/e6-drt.md`
- `docs/status.md`
- `docs/results.md`
- `tests/designs/picorv32/picorv32.drt.quality-preset.preset.log`
