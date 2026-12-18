# def-pin-shapes: write IO pin port shapes back in DEF output

The DEF reader parses `+ LAYER` port shapes on IO pins and stores them —
`db.pin_io_layer` and `db.pin_io_rects` hold the layer and the absolute
rectangles, and DRC (`drc/geom.rs`) and PDN (`pdn/mesh.rs`) already consume
them. The DEF writer ignores all of it: the PINS section is emitted as one
hardcoded line per pin (`+ DIRECTION … + USE SIGNAL + PORT + PLACED ( x y )
N ;`) with no `+ LAYER` geometry at all. The gf180mcuD CTS quality probe
measured the cost: OpenROAD `check_placement` on a grus-eda-written
post-CTS DEF aborts with `[ERROR DPL-0386] BTerm clk has no shapes`
(`first_blocking_class: placement_illegal` in the committed
`cts_quality_probe_census.json`). The reference DEF, whose pins carry
shapes, does not hit this. This ticket makes the writer emit the port
geometry the database already holds. It is a small, bounded production
change — the data model needs nothing new.

Public baseline facts:

- `crates/grus-eda-core/src/readers/def.rs` PINS parsing reads `+ LAYER
  name ( x1 y1 ) ( x2 y2 )` into `pin_io_rects` as absolute shapes
  (relative rect + the original placed point) and folds the rect center
  into `pin_offset_x/y_dbu` (`x + layer_off_x`). The writer at the end of
  the same file emits the hardcoded single-line form for every IO pin.
- Because the fold makes `pin_offset` coincide with the absolute rect
  center for a single-rect pin, the original split between placed point
  and relative rect is not recoverable in general — but the absolute
  geometry is fully preserved in `pin_io_rects`. The requirement is
  therefore absolute-geometry fidelity, not byte-identical reproduction
  of the original attribute split.
- Real inputs in this repository's flows write centered rects (gcd's clk
  pin: `+ LAYER Metal3 ( -560 -560 ) ( 560 560 ) + PLACED ( 560 262640 )
  N`), where placed point and rect center coincide, so the natural
  writeback — `+ PLACED` at `pin_offset`, `+ LAYER` rects relative to
  `pin_offset` — reproduces the input exactly on centered shapes and
  preserves absolute geometry exactly in all cases.
- The workspace version is `0.18.23` in the root `Cargo.toml`; per
  `AGENTS.md` a functional change bumps patch in the same commit.

## Required change

- In the DEF writer's PINS section, emit the full PORT geometry for IO
  pins that carry shapes: the pin's `+ LAYER` statement(s) with rectangles
  expressed relative to the written placed point, inside the existing
  `+ PORT` block, matching the input dialect (`+ LAYER` before `+ PLACED`,
  as OpenROAD writes it). Pins with empty `pin_io_rects` must produce
  byte-identical output to today.
- The written `+ PLACED` point stays `pin_offset` as today; written LAYER
  rects are `pin_io_rects` translated by `−pin_offset`. This preserves
  every absolute rectangle exactly, and reproduces centered-input pins
  byte-for-byte.
- Layer names come from the tech DB strings already keyed by the stored
  `LayerId` — no inference, no renaming.
- Multiple rects (multiple `+ LAYER` entries on one pin) round-trip in
  input order.
- Orient: the reader validates but does not store pin orientation; the
  writer already hardcodes `N`. Keep that as-is — do not expand scope.
- Bump `[workspace.package] version` to `0.18.24` in the same commit as
  the functional change.

## Required evidence

- A round-trip unit test: parse a DEF snippet with a shape-carrying pin
  (centered and non-centered cases), write it, re-parse — the re-read
  absolute `pin_io_rects` must equal the originals exactly. For the
  centered case the written PINS text must match the input dialect.
- Proof the test can fail: with the shape emission removed the round-trip
  test goes red (demonstrate once during development, note it in the
  commit or design doc).
- Existing goldens that contain written DEF output
  (`tests/designs/gcd/gcd.cts.ours.def` and any others the change touches)
  are regenerated as part of the commit, with the before/after PINS diff
  summarized in the commit message or design doc — this is an intentional
  output change, not a regression. Goldens whose pins carry no shapes must
  not change at all.
- `cargo test --workspace --profile verify` and the clippy lane pass.

## Non-goals

- No reader changes unless a real defect is found in shape parsing (the
  current parse is consumed by DRC/PDN and treated as correct).
- No multi-PORT-per-pin modeling beyond what the reader already parses.
- No gf180mcuD re-measurement in this ticket — the quality probe re-run
  after merge is the measurement, same discipline as the CTS tickets.
- No orientation modeling, no SPECIALS/NETS shape writeback changes.

## Files

- `crates/grus-eda-core/src/readers/def.rs`
- `crates/grus-eda/src/tests.rs` (only if integration coverage needs it)
- `tests/designs/` regenerated goldens strictly where pin-shape output
  changes
- `Cargo.toml`
- `Cargo.lock`
