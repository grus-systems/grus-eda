# def-pin-shapes — Tests & evidence

## Unit test (in `def.rs`'s `#[cfg(test)] mod tests`)

Fixture: a small DEF in the committed multi-line dialect plus a LEF
with two routing layers. `MINI_LEF` has only `met1`; either extend it
with a `met2` ROUTING layer (no existing test asserts
`mini_tech().routing_layers.len()`) or add a dedicated `PIN_LEF` const —
prefer the dedicated const to keep `MINI_*` fixtures untouched. Reuse
`parse_lef_bytes` + `TechDb::rebuild_maps()` exactly as `mini_tech()`
does (`def.rs:2636-2644`).

Fixture DEF sketch (PINS only is what matters; keep DIEAREA/ROW/
COMPONENTS minimal but valid, and add a `NETS` record per `+ NET`
name — `n_clk`, `n_sig`, `n_multi`, `n_plain` — so `pin_nets` links
and the writer emits `+ NET`):

```
PINS 4 ;
    - clk + NET n_clk + DIRECTION INPUT + USE SIGNAL
      + PORT
        + LAYER met1 ( -70 -70 ) ( 70 70 )
        + PLACED ( 300 84660 ) N ;
    - sig + NET n_sig + DIRECTION OUTPUT + USE SIGNAL
      + PORT
        + LAYER met1 ( 10 20 ) ( 110 120 )
        + PLACED ( 100 100 ) N ;
    - multi + NET n_multi + DIRECTION INOUT + USE SIGNAL
      + PORT
        + LAYER met1 ( -50 -50 ) ( 50 50 )
        + LAYER met2 ( -30 -80 ) ( 30 80 )
        + PLACED ( 500 500 ) N ;
    - plain + NET n_plain + DIRECTION OUTPUT + USE SIGNAL + PORT + PLACED ( 700 700 ) N ;
END PINS
```

Case coverage vs acceptance:

- `clk` — centered rect (`layer_off = 0`): emitted PINS text must equal
  the input dialect byte-for-byte.
- `sig` — non-centered rect: `pin_offset` becomes `(160,170)`
  (`placed + (60,70)`); written `+ PLACED ( 160 170 )` with relative
  rect `( -50 -50 ) ( 50 50 )`. Re-parse must reproduce the original
  absolute rect `(110,120)-(210,220)` and `pin_offset (160,170)`.
- `multi` — two `+ LAYER` entries on different layers: input order
  preserved; last rect is `met2` so it anchors `pin_offset`. Compute
  expected values by hand in the test comment or assert only the
  round-trip equality (preferred — assert equality, not literals, for
  this case).
- `plain` — no `+ LAYER`: emitted line must be the legacy single-line
  form, byte-identical to pre-change output.

Assertions:

1. Snapshot `pin_io_rects`/`pin_offset_*` for every `io_pins` entry
   after the first parse.
2. `write_def_full` to a temp file (unique name with `process::id()`,
   the `temp_def` precedent at `cts/mod.rs:199-205`), read the text.
3. Extract the `PINS … END PINS` block and `assert_eq!` against an
   expected literal covering all four pins — this single assertion
   proves the centered dialect, the non-centered transform, the
   multi-layer ordering, and the shapeless legacy line at once.
4. Re-parse the emitted file (`parse_def` on the temp path) and assert
   per-pin `pin_io_rects` and `pin_offset_x/y_dbu` equal the snapshot
   exactly (`Vec<(LayerId, RectDbu)>` is `PartialEq`).
5. Remove the temp file.

## Red demonstration (acceptance: "demonstrated red")

After the test passes, neuter the emission once — e.g. change the
branch condition to `false &&` or comment out the `+ LAYER` block —
run the single test (`cargo test -p grus-eda-core
readers::def::tests::<name> -- --exact`), confirm it fails on the
re-parse equality (re-parsed `pin_io_rects` empty vs snapshot non-empty)
and on the PINS-block literal. Restore, re-run green. Record the
one-line outcome in the commit message body.

## Golden regeneration

`tests/designs/gcd/gcd.cts.ours.def` is the only committed artifact
`write_def_full` produces with shape-carrying pins:

```
cargo build --release -p grus-eda   # the script does this itself
bash tests/designs/generate_cts_ours.sh gcd
```

Requires the sky130 PDK at `~/.ciel` (present on this host; the script
fails loudly otherwise). The script rewrites both
`gcd.cts.ours.def` and `gcd.cts.ours.report.json`.

Expected evidence for the commit message / design record:

- `git diff tests/designs/gcd/gcd.cts.ours.def` shows changes **only**
  inside `PINS … END PINS`: each of the 54 signal pins expands from one
  line to the 4-line `+ PORT`/`+ LAYER`/`+ PLACED` form (gcd pins carry
  one centered `+ LAYER` each; `VGND`/`VPWR` are `+ SPECIAL`, not in
  `io_pins`, still absent). COMPONENTS/NETS/TRACKS sections byte-
  identical — `run_cts` and the rest of `write_def_full` are untouched.
- `git diff tests/designs/gcd/gcd.cts.ours.report.json` must be empty;
  if it moved, stop — the writer cannot affect CTS census data.
- `git status` after regen: no other golden moved. If anything else
  under `tests/designs/` changed, it is out of scope — investigate
  before committing.
- Sanity: re-parse both `gcd.placed.def` and the regenerated
  `gcd.cts.ours.def`; the 54 io pins' absolute `pin_io_rects` sets are
  identical (CTS does not move pins). Can be checked by eyeballing the
  diff or a scratch assertion — do not commit scratch files.

`test_gcd_cts_ours_def_deterministic` (`cts/mod.rs:1413`) compares a
fresh emission to the committed file — it is red between the code
change and the regen, green after. Run the regen **before** the final
`cargo test --workspace --profile verify`.

## Regression watch list (verify lane)

`cargo test --workspace --profile verify` + `cargo clippy --workspace
--all-targets -- -D warnings` (the two configured lanes; the spec
selects all lanes — `sta-regression` is `runner = "eda"` and may or may
not run on this host).

Tests whose numbers can legitimately move (pin shapes now reach
`pin_attach` on re-parsed emitted DEFs — see overview.md "Main risk"):

- `grus-eda-core::cts::tests::test_gcd_cts_e2e` /
  `test_picorv32_cts_e2e` — per-pin endpoint diffs vs the
  shape-carrying reference golden; expect movement toward reference.
- `test_cts_propagated_sta_{gcd,picorv32}` — spread bound is loose
  (0.5 ns); watch anyway.
- `crates/grus-eda/src/tests.rs::cli_cts_parse_and_gcd_e2e` — re-parses
  the emitted DEF; asserts report census + legality, not STA numbers.
- `design_db::tests::test_mutation_def_roundtrip` — re-parses emitted
  DEF; membership/driver asserts only.
- `test_untouched_net_emission_identical`, `test_mutation_def_roundtrip`'s
  PINS-block-before/after-CTS comparisons — both sides emitted by the
  same writer, still equal.

Any e2e failure: compare per element, name the root cause, record in
the commit — do not touch tolerances.
