# Liberty layer design — `minimum_period` parsing and retention

Scope: `crates/grus-eda-core/src/lib_db.rs`,
`crates/grus-eda-core/src/readers/liberty.rs`,
`crates/grus-eda-core/src/interner.rs` (test literals only).

All parser pseudocode below uses the file's actual `Lexer` idiom
(`lexer.next_token()` + `Token::Ident("name")` match arms +
`if let Some(Token::Colon) = lexer.next_token() && let
Some(Token::Str(s) | Token::Ident(s)) = lexer.next_token()`), not a
positional cursor.

## `lib_db.rs`

### `TimingType` (~L14–51)

Add a variant immediately after `MinPulseWidth` (L34) — keeps the
evaluated check families together and `Other` last:

```rust
/// Minimum clock period at the related pin (`minimum_period`): an
/// intra-cell check on the clock pin, never a data-propagation arc.
/// Evaluated as its own STA row family — see
/// `TimingGraph::min_period_checks`.
MinimumPeriod,
```

`parse_timing_type` is the only producer; every `TimingType::`
consumer in `analysis.rs`/`cts/delay.rs` filters by explicit
`matches!`/`==` lists, so the new variant is ignored everywhere
except `build_graph`'s dispatch (handled in `analysis.md`). `Other`
remains the fallback for unknown types.

### `LibPin` (~L109)

```rust
/// Pin-level `min_period` check bound in ns (`None` = undeclared),
/// `time_unit`-scaled like `max_transition`. Fallback for
/// `minimum_period` rows when no usable arc exists (measured
/// `sta_edge/min_period`).
pub min_period: Option<f32>,
```

Placement: after `max_transition`, before `function`.

### `LibTimingArc` (~L95)

```rust
/// Raw `when` state expression interned verbatim (`"!D"`, `"D"`, …)
/// — `None` when the arc has no `when` attribute. Retained as the
/// order-preserving group key for `minimum_period` row selection;
/// never Boolean-evaluated. Same precedent as
/// `LibPinInternalPower.when`.
pub when: Option<SymbolId>,
```

Placement: after `target_pin`, before `timing_sense`.

Retained for **all** arcs, not just `minimum_period` ones: `when` is
parsed independently of `timing_type` and attribute order inside
`timing()` is not fixed (`patch_min_period.py` emits `when` **last**,
after `timing_type`). Serde/bincode shapes change → cache bump below.

## `readers/liberty.rs`

### `parse_timing_type` (~L220)

Add before the `_ => TimingType::Other` arm:

```rust
"minimum_period" => TimingType::MinimumPeriod,
```

### `CACHE_VERSION` (L19)

`9` → `10`. The struct-field/discriminant comment at the top of the
file should mention `LibPin.min_period` and `LibTimingArc.when`.
Single site — `load_liberty`/`load_liberty_in` share it (L1570,
L1628).

### `when` capture in `parse_timing_body` (~L1241–1296)

Add a `let mut when: Option<SymbolId> = None;` local and a match arm
**before** the `Token::Ident(_) if skip_statement_or_group(lexer)`
fallback (L1291) — that fallback currently discards `when` values:

```rust
Token::Ident("when") => {
    if let Some(Token::Colon) = lexer.next_token()
        && let Some(Token::Str(s) | Token::Ident(s)) = lexer.next_token()
    {
        when = Some(db.strings.intern(s));
    }
}
```

No explicit `;` consumption needed — the trailing `Token::Semi` is
ignored by `_ => {}` next iteration, same as `related_pin`.

Then `when` joins each tuple pushed to `arcs_out` (L1299–1320). The
tuples are already 9 elements (`pin_arcs`) / 10 (`pending_arcs`) with
raw `Option<NldmTable>` fields; growing them again is unreadable —
introduce a private struct and use it for both:

```rust
struct RawArc {
    related: SymbolId,          // unresolved pin name; resolved at cell close
    when: Option<SymbolId>,
    sense: TimingSense,
    ttype: TimingType,
    cell_rise: Option<NldmTable>,
    cell_fall: Option<NldmTable>,
    rise_trans: Option<NldmTable>,
    fall_trans: Option<NldmTable>,
    rise_const: Option<NldmTable>,
    fall_const: Option<NldmTable>,
}
```

- `parse_timing_body`'s `arcs_out` becomes `&mut Vec<RawArc>`;
  `related_pin` multi-name expansion pushes one `RawArc` per name
  (cloning the six `Option<NldmTable>`s as today).
- `parse_pin_body`'s `pin_arcs` and `pending_arcs` become
  `Vec<RawArc>` / `Vec<(LibPinId, RawArc)>`; the drain loop at
  L1119–1132 and the resolution loop at L734–752 destructure
  `RawArc` and set `LibTimingArc { when: raw.when, .. }`.
- Arcs whose `related_pin` name does not resolve are still dropped at
  L737 — unchanged; a dropped min-period arc simply never reaches
  `db.arcs` (and is not counted anywhere — same as today for all arc
  types).

### Pin-level `min_period` in `parse_pin_body` (~L946–1139)

Local `let mut min_period = None;` beside `max_transition` (L973),
match arm beside the `max_transition` arm:

```rust
Token::Ident("min_period") => {
    if let Some(Token::Colon) = lexer.next_token()
        && let Some(Token::Ident(s) | Token::Str(s)) = lexer.next_token()
    {
        min_period = Some(number_value(s, "min_period")? * db.time_unit_ns);
    }
}
```

`number_value(s, attr)` (L262) takes the token string — matches the
`capacitance`/`max_transition` arms exactly. Stored on the `LibPin`
literal at L1090–1109. `parse_seq_cell_block`'s synthetic `IQ`/`IQ_N`
placeholder pins get `min_period: None` (they are overwritten in
place when a real pin of the same name parses, L1110–1117).

`min_period` is scalar-only per Liberty; `number_value` already
rejects non-numeric tokens. Non-scalar pin attributes are out of
scope.

### Ripple — struct literal updates

Every `LibPin { .. }` / `LibTimingArc { .. }` literal needs the new
fields or fails to compile:

- `liberty.rs`: `LibPin` literals in `parse_pin_body` (~L1090) and
  `parse_seq_cell_block` placeholders; `LibTimingArc` literal at
  L740–751.
- `interner.rs` ~L166–212: test `LibPin`/`LibTimingArc` literals →
  `min_period: None`, `when: None`.
- `analysis/tests.rs` ~L4620: `LibPin` literal → `min_period: None`.

The compiler enumerates all of them.

## Tests (`readers/liberty.rs` `#[cfg(test)]` module)

1. `test_minimum_period_type_and_when`: small `.lib` text with a
   `timing()` carrying `timing_type : "minimum_period"`,
   `when : "!D"`, `rise_constraint(scalar)`/`fall_constraint(scalar)`,
   `related_pin`, plus the fixture's other attributes
   (`related_output_pin`, `sim_opt`) to prove they still skip cleanly
   — assert `arc.timing_type == TimingType::MinimumPeriod`,
   `db.strings[arc.when.unwrap()] == "!D"`, `when == None` on an arc
   without it.
2. `test_pin_min_period_time_unit`: `time_unit : "2ns"` +
   `min_period : 0.5;` → `pin.min_period == Some(1.0)` (proves
   time-unit scaling).
3. `test_non_scalar_min_period_constraint`: `rise_constraint(lut)`
   multi-value parses to `values.len() > 1` — the shape the
   analysis-side scalar check rejects.
4. `test_cache_roundtrip_min_period`: write a `.lib` with all of the
   above to a tempdir, `load_liberty` twice (cold then warm — second
   call must hit the bincode cache), assert `timing_type`, `when`,
   `min_period` survive identically. `CACHE_VERSION` bump makes any
   pre-change cache a miss, so the warm load exercises the new serde
   fields.

## Files

- `crates/grus-eda-core/src/lib_db.rs`
- `crates/grus-eda-core/src/readers/liberty.rs`
- `crates/grus-eda-core/src/interner.rs` (test literals only)
