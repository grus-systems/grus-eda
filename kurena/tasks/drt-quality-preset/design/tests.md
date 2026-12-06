# tests — parse coverage, gcd byte-identity, picorv32 anchor leg

Three layers: clap parse tests (cheap, in `mod tests`), a permanent
gcd byte-identity CLI test (in-suite, verify profile), and a
one-shot picorv32 measurement leg (recorded in `docs/results.md`).

## 1. Parse tests — extend `cli_drt_parses`

The existing `cli_drt_parses` test (`crates/grus-eda/src/main.rs`
~L3514–3670, already builds the `base` drt argv and asserts
`RipupArg`/wave-steer flag behavior) gains a preset block:

- `--preset quality` parses; `args.preset == Some(PresetArg::Quality)`
  and the knob fields stay at defaults (`args.res_hist_step == 0`,
  `args.ripup == RipupArg::BothParties`) — proves the preset does not
  ride on explicit-knob state.
- `PresetArg::Quality.posture() == (4, RipupArg::Displacer)` — pins
  the expansion table itself.
- `--preset bogus` → `try_parse_from` is `Err` (value_enum).
- `--preset quality --res-hist-step 4` → `Err` (conflict).
- `--preset quality --ripup-mode displacer` → `Err` (conflict).
- `--preset quality --res-hist-step 0` → `Err` (explicit presence
  conflicts even at the default value).
- `--preset quality --max-iters 2` → parses (non-preset knob free).
- Optionally `--preset quality --occ disabled` parses (documents the
  inert-but-defined combination).

These are parse-level only — they cannot see `MazeConfig`, which is
why layer 2 exists.

## 2. gcd byte-identity — `cli_drt_preset_quality_byte_identical`

New `#[test]` in `mod tests`, modeled on
`cli_drt_selfdrc_gates_exit` (~L3678): same `sky130_hd()`/`require()`
PDK+design resolution (fails loudly when inputs are missing — no
silent skip), same `drt_argv` closure shape, two `run(cli)` calls:

- leg A: `… --out-def <tmpA> --preset quality`
- leg B: `… --out-def <tmpB> --res-hist-step 4 --ripup-mode displacer`

Both on `gcd.placed.def` + `gcd.guide`, self-DRC left at its default
(gcd s4 emits 0 findings → both exit 0; also exercises the real
verdict path). Assert:

```rust
assert_eq!(
    std::fs::read(&def_a).unwrap(),
    std::fs::read(&def_b).unwrap(),
    "--preset quality must emit the byte-identical DEF of \
     --res-hist-step 4 --ripup-mode displacer"
);
```

Print `bytes=`/`xxh3`-equivalent info via `println!` for the
results.md record (no new deps — byte equality is the assertion;
the sha256 quoted in results.md comes from an external
`shasum -a 256` on the temp files or a rerun, not from the test).
Clean up both temp DEFs in a final loop like the existing test.

Cost: two s4-posture gcd routes (~8 s `route_ms` each + load/emit/
self-DRC) — same order as the four default runs
`cli_drt_selfdrc_gates_exit` already performs; acceptable for the
verify profile.

**Prove-red** (AGENTS §7 rule 7): temporarily change
`PresetArg::Quality.posture()` to `(3, RipupArg::Displacer)`, run
`cargo test -p grus-eda cli_drt_preset_quality_byte_identical` —
must fail on the byte assert — then restore. Record the red run in
the commit message.

## 3. picorv32 — one-shot preset leg vs recorded anchor

The s4 posture is already pinned at library level
(`PICORV32_S4_DEF_XXH3`, `test_unrouted_probe_picorv32_s4` —
`#[ignore]`d, ~35–50 min) but nothing exercises the *CLI preset
spelling* on picorv32. One measurement leg closes the acceptance
gap; run in the **main checkout** so artifacts survive worktree
deletion (kurena#39):

```sh
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
git status --porcelain            # clean, on dev
cargo build --release -p grus-eda
PDK=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd
mkdir -p tests/designs/picorv32/runs/drt-quality-preset
GRUS_DRT_TIMING=1 target/release/grus-eda drt \
  --tlef "$PDK/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef  "$PDK/lef/sky130_fd_sc_hd.lef" \
  --def  tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --out-def tests/designs/picorv32/runs/drt-quality-preset/picorv32.preset.def \
  --no-self-drc --preset quality \
  2>&1 | tee tests/designs/picorv32/runs/drt-quality-preset/picorv32.preset.log
shasum -a 256 tests/designs/picorv32/runs/drt-quality-preset/picorv32.preset.def
```

Precondition: `picorv32.placed.def`/`.guide` exist (gitignored —
regenerate via `tests/designs/picorv32/generate_ref.sh` if missing;
the eval's own precondition note applies).

**Anchor** (verified during planning): the eval's explicit-flag
`picorv32.s4.def` still sits in
`tests/designs/picorv32/runs/drt-s4-posture-eval/` and hashes to
`0b9d6ccd29ebe59e0f026be259551002e475d41260805eef9e8e4a88889a5be9`
— the full form of the `0b9d6ccd…` prefix committed in
`docs/results.md`. `git diff 5f572a0..HEAD -- crates/ Cargo.toml`
is empty, so the anchor is valid on this tree. The preset DEF must
hash to the same value.

**Census cross-check** (from the same log, cheap secondary
evidence the same posture ran): `unrouted=790`, unrouted pins
`NoPath`=1,973 + `Unattachable`=458 = 2,431, `iterations=20`,
`blocker-ext` windows fired at iters 8/12/16, `route_ms` ≈ 3.0 M ms
(session-dependent — compare shape, not literal).

**Fallback**: if the anchor is judged insufficient (e.g. the runs
dir was cleaned), rerun the explicit argv leg
(`--res-hist-step 4 --ripup-mode displacer`, same other flags) into
the same runs dir and `cmp`/sha256-compare same-session — ~2 ×
~50 min serial. Record whichever pair was actually run in
`docs/results.md` (AGENTS §2 rule 9: say what you ran).

**Committed extract**: filtered-verbatim log per house convention
(same grep ERE as `drt-s4-posture-eval/design/measurement.md`
§Extract contract) →
`tests/designs/picorv32/picorv32.drt.quality-preset.preset.log`.
Raw DEF/log/JSON stay in `runs/drt-quality-preset/` (gitignored) —
the ~7 MB routed DEF is never committed (picorv32 precedent).

## 4. What is NOT tested (and why)

- No `crates/grus-eda-core/tests/drt.rs` changes: the preset never
  reaches the library; `MazeConfig`-level s4 coverage already exists
  (`s4_leg_for`, `GCD/PICORV32_S4_*` pins).
- No aes/ibex/jpeg legs: acceptance names gcd + picorv32; the eval
  already measured the posture on all five and the preset is
  design-agnostic sugar.
- No `--help` snapshot test exists in the suite; `--help` coverage
  is the arg `help` string itself (acceptance: "`--help` documents
  it" — satisfied by the help text, verified manually via
  `cargo run -p grus-eda -- drt --help`).

## Files

- `crates/grus-eda/src/main.rs`
- `tests/designs/picorv32/picorv32.drt.quality-preset.preset.log`
