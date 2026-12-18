# def-pin-shapes — Emission format

Change site: the PINS loop in `write_def_full`,
`crates/grus-eda-core/src/readers/def.rs:2048-2067`.

## Per-pin decision

For `pin` in `db.io_pins`, `p = pin.0 as usize`:

- `db.pin_io_rects[p].is_empty()` → emit exactly today's line, byte for
  byte:

  ```
      - <name> + NET <net> + DIRECTION <dir> + USE SIGNAL + PORT + PLACED ( <ox> <oy> ) N ;
  ```

- non-empty → emit the OpenROAD dialect (reference: `gcd.placed.def`
  PINS section, `gcd.cts.def`):

  ```
      - <name> + NET <net> + DIRECTION <dir> + USE SIGNAL
        + PORT
          + LAYER <lname> ( <x1> <y1> ) ( <x2> <y2> )
          + LAYER <lname2> ( <x1> <y1> ) ( <x2> <y2> )
          + PLACED ( <ox> <oy> ) N ;
  ```

  Indents: 4 spaces before `-`, 6 before `+ PORT`, 8 before each
  `+ LAYER`/`+ PLACED`. One `+ LAYER` per `pin_io_rects[p]` entry, in
  stored order (input order — the reader pushes in attribute order).
  `+ LAYER` lines precede `+ PLACED`, matching OpenROAD output.

The header line keeps the existing pieces unchanged: `name()` escape,
optional `+ NET` only when `db.pin_nets[p]` is `Some`, the existing
`PinDir` → `INPUT`/`OUTPUT`/`INOUT` match, hardcoded `+ USE SIGNAL`.
Only the tail (`+ PORT + PLACED … ;` vs the multi-line block) branches.

## Coordinate transform

With `ox = db.pin_offset_x_dbu[p]`, `oy = db.pin_offset_y_dbu[p]`:

```
x1 = r.xl - ox   y1 = r.yl - oy
x2 = r.xh - ox   y2 = r.yh - oy
```

`r` is already normalized (`xl <= xh`, `yl <= yh`) by the reader, so
emit `( x1 y1 ) ( x2 y2 )` lower-left then upper-right — the same corner
order every committed reference file uses. `i32` subtraction is exact;
no clamping or reordering.

## Layer name resolution

Mirror the TRACKS emitter (`def.rs:1988-1994`):

```rust
// An unresolvable id would silently drop geometry on re-parse; the
// parser only produces valid ids.
debug_assert!(
    tech_db.routing_layers.get(lid.0 as usize).is_some(),
    "PINS `+ LAYER` references out-of-range LayerId {}",
    lid.0
);
if let Some(layer) = tech_db.routing_layers.get(lid.0 as usize) {
    escape_def_name(tech_db.strings.resolve(layer.name))
}
```

`escape_def_name` (`def.rs:134`) is required — layer names are DEF
words. `tech_db.strings`, not `db.strings`: the two interners are
separate (same split the TRACKS and MACRO-name lookups already use).

## Non-goals restated as code shape

- No orientation modeling: `N` stays hardcoded for every pin.
- No `FIXED`/`COVER`/`SPECIAL`/`USE` modeling: unchanged hardcodings.
- No `pin_io_layer` use: per-rect `LayerId` in `pin_io_rects` is the
  source of truth; `pin_io_layer` is the last entry's layer by
  construction and adds nothing.
- No reader changes.

## Why this is sufficient for OpenROAD

`check_placement`'s DPL-0386 fires on bterms with zero port shapes.
After this change every written IO pin that had shapes in the source
DEF carries the same absolute rectangles; OpenDB reconstructs
identical bterm geometry. The written `+ PLACED` point is
`pin_offset` (the last rect's absolute center for DEF-parsed pins), so
relative rects are centered on it for the last entry — a legal, if not
input-identical, split; absolute geometry is what DRC/PDN/STA consume.
