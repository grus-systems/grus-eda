# def-pin-shapes — Overview

## Goal

Make `write_def_full` emit the IO pin port geometry the database already
holds (`db.pin_io_rects`, absolute `(LayerId, RectDbu)` per `+ LAYER`
entry), so DEFs we write carry `+ LAYER` shapes inside `+ PORT` like the
reference DEFs do. Motivation: OpenROAD `check_placement` aborts on our
post-CTS DEF with `[ERROR DPL-0386] BTerm clk has no shapes`
(`first_blocking_class: placement_illegal` in
`tests/designs/gf180mcu/cts_quality_probe_census.json`).

## Current code shape

There are three DEF writers; only one drops pin shapes:

- `write_def` (`crates/grus-eda-core/src/readers/def.rs:1859`) — template
  splice: rewrites `COMPONENTS` only, copies the template's `PINS`
  section verbatim. Pin shapes already survive. Used by `grus-eda place`
  and `drt`-adjacent flows. **No change.**
- `drt::emit::write_routed_def`
  (`crates/grus-eda-core/src/drt/emit.rs:391`) — splices `NETS` only;
  `PINS` comes from the template (`gcd.placed.def`, which has shapes).
  **No change.**
- `write_def_full` (`def.rs:1939`, PINS loop at `def.rs:2048-2067`) —
  emits a complete DEF from the DB with no template. This is the only
  writer that synthesizes PINS lines, and it hardcodes
  `+ DIRECTION … + USE SIGNAL + PORT + PLACED ( x y ) N ;` per pin,
  dropping every `+ LAYER`. Used by `grus-eda floorplan`
  (`main.rs:2054`) and `grus-eda cts` (`main.rs:2814`). **This is the
  change site.**

## Data model facts (verified against the reader)

Pin parse (`add_pin`, `def.rs:429-544`):

- Each `+ LAYER name ( x1 y1 ) ( x2 y2 )` pushes `(LayerId, RectDbu)`
  onto `io_rects` in input order (`def.rs:466-494`); rects are
  normalized `min/max` and stored **absolute** by adding the `+ PLACED`
  point (`def.rs:526-536`). Multiple `+ LAYER` entries accumulate.
- `layer_off_x/y` is overwritten per `+ LAYER`, so it ends as the center
  of the **last** rect's relative coords; `pin_offset = placed +
  layer_off` (`def.rs:521-522`). For DEF-parsed pins this equals the
  absolute center of the last `pin_io_rects` entry (integer division is
  identical on both sides: `(x1+x2)/2` is order- and normalization-
  invariant).
- `pin_io_layer` keeps only the last `+ LAYER`'s `LayerId`
  (`def.rs:523`) — the writer does not need it; each `pin_io_rects`
  entry carries its own layer.
- `+ SPECIAL` pins (gcd's `VGND`/`VPWR`, which carry two `+ LAYER`
  entries each) are parsed but **not** pushed to `db.io_pins`
  (`def.rs:539-542`), so `write_def_full` never emitted them and still
  won't. Their shapes remain dropped — a pre-existing limitation already
  recorded at `design_db.rs:1286-1289`, out of scope.
- `LayerId` indexes `tech_db.routing_layers`; the name resolves via
  `tech_db.strings.resolve(layer.name)` — the same lookup the TRACKS
  emitter uses (`def.rs:1988-1994`).

## Writeback rule and its exactness

For each pin in `db.io_pins` with non-empty `db.pin_io_rects[p]`:

- `+ PLACED` stays `( pin_offset_x_dbu[p], pin_offset_y_dbu[p] )` —
  unchanged from today.
- Each stored absolute rect `(lid, r)` is written as one `+ LAYER`
  statement with corners `r.* − pin_offset`, in stored (input) order.

Re-parse check: written placed point `P' = pin_offset`; written relative
rect `R' = abs − pin_offset`; re-parsed absolute `= P' + R' = abs` —
exact in `i32` (subtraction then addition, no rounding). The re-parsed
`pin_offset'` is `P' + center(R'_last) = pin_offset + (center(abs_last)
− pin_offset) = center(abs_last)`, which equals `pin_offset` for every
DEF-parsed pin (see above). For pins whose shapes were synthesized by
hand (tests only — no production producer populates `pin_io_rects`
outside `readers/def.rs`), absolute rects still round-trip exactly even
if `pin_offset` re-anchors to the last rect's center; that is the
documented semantic, not a defect.

For the common centered-rect input (gcd's `clk`: `+ LAYER met3 (
-300 -300 ) ( 300 300 )` + `+ PLACED ( 300 84660 )`), `layer_off = 0`,
`pin_offset = placed`, and the written relative rects equal the input's
— the emitted PINS text reproduces the input dialect byte-for-byte.

## Emitted dialect

Match the OpenROAD/committed-reference layout verbatim
(`gcd.placed.def`, `gcd.cts.def`):

```
    - clk + NET clk + DIRECTION INPUT + USE SIGNAL
      + PORT
        + LAYER met3 ( -300 -300 ) ( 300 300 )
        + PLACED ( 300 84660 ) N ;
```

`+ LAYER` before `+ PLACED`, `+ PORT` on its own line, 4/6/8-space
indents. Pins with empty `pin_io_rects` keep today's single-line form
byte-identical (acceptance requirement).

## Blast radius

- `grus-eda floorplan`: builds the DB from yosys-json/Verilog readers,
  which push empty `pin_io_rects` everywhere — output byte-identical.
- `grus-eda cts` on a DEF with pin shapes (gcd, picorv32): emitted DEF
  gains `+ LAYER` lines. Committed golden `tests/designs/gcd/
  gcd.cts.ours.def` must be regenerated via
  `tests/designs/generate_cts_ours.sh gcd`; picorv32's ours DEF is
  gitignored. `gcd.cts.ours.report.json` is CTS census data, not DEF
  text — must come out unchanged.
- `write_def` / `write_routed_def` consumers (`place`, `drt`,
  `latchscale_s1.placed.def`, `gcd.drt.ours.routed.def`): untouched.

## Main risk — STA on the re-parsed emitted DEF

`cts/mod.rs` tests run STA on the DEF `write_def_full` just emitted
(`cts_sta_run` → `sta_on_def`, `cts/mod.rs:926-974`).
`estimate_placement_parasitics` → `pin_attach`/`pin_rects_dbu`
(`sta/parasitics.rs:589-619, 737+`) consumes `pin_io_rects` for IO pins:
attach point, die-edge vote, and connection layer all change once the
re-parsed DEF carries shapes. The CTS e2e golden
(`gcd.cts.sta.reference.json` `cts_placement_rc`) was produced by
OpenSTA `estimate_parasitics -placement` on `gcd.cts.def` — a DEF that
*has* pin shapes (`generate_cts_ref.sh` step C). So the ours side was
missing physics the reference side has; adding shapes should move our
numbers **toward** the golden, but magnitudes are unmeasured. Watch at
verify time: `test_gcd_cts_e2e`, `test_picorv32_cts_e2e`,
`test_cts_propagated_sta_{gcd,picorv32}`, `cli_cts_parse_and_gcd_e2e`,
`test_mutation_def_roundtrip` (`design_db.rs:1252`, re-parses emitted
DEF — compares membership/drivers only, expected safe), and the
determinism pair (`test_gcd_cts_ours_def_deterministic` goes red until
the golden is regenerated — expected, regenerate before final verify).

If an e2e criterion newly fails, do not loosen tolerances: per
`AGENTS.md` §7.5 compare per element (per pin/net), name the root cause,
and record it. Most likely outcome is improved agreement; a regression
would mean the writeback geometry is wrong somewhere — recheck against
`pin_io_rects` before touching anything else.
