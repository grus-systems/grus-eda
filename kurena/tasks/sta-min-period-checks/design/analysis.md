# STA analysis design — `minimum_period` check family

Scope: `crates/grus-eda-core/src/sta/analysis.rs`,
`crates/grus-eda-core/src/sta/mod.rs`, `crates/grus-eda/src/main.rs`.

Everything below keys off the measured semantics in
`tests/designs/sta_edge/min_period/` (see `overview.md`). The check
pin is defined operationally as "the design pin of a sequential/latch
cell carrying a `min_period` attribute or a self-related
`minimum_period` arc" — the clock-domain annotation at evaluation
time is the clock-ness gate (`u8::MAX` → named skip).

## Data structures

### `MinPeriodCheck` (private, near `PulseWidthCheck` ~L1220)

```rust
/// One `minimum_period` candidate resolved at graph-build time:
/// the check pin plus the Liberty bound selection already applied
/// (scalar winning-arc `rise_constraint`, else the pin attribute).
/// Rows are evaluated later against the pin's clock-domain period.
#[derive(Clone, Copy, Debug)]
struct MinPeriodCheck {
    pin: PinId,
    required_ns: f32,
}
```

Selection is pure Liberty data — resolving it in `build_graph` keeps
`eval_min_period_checks` free of arc/grouping logic and makes the
value identical for every exception class (exception partitioning
cannot change it, same argument as pulse rows having no launch side).

### `TimingGraph`

New field `min_period_checks: Vec<MinPeriodCheck>` (empty vec default
in every constructor site — the struct is built in one place,
`build_graph`).

### `MinPeriodCheckReport` (public, near `PulseWidthCheckReport`
~L493)

```rust
/// One evaluated `minimum_period` row — an independent report
/// family like `pulse_width_checks`: never enters `endpoints`,
/// WNS/TNS, setup/hold violation counts, or critical paths
/// (measured `sta_edge/min_period`).
#[derive(Clone, Debug, Serialize)]
pub struct MinPeriodCheckReport {
    pub pin: String,
    /// The check pin's clock-domain period — the SDC `create_clock`
    /// period. Uncertainty, propagated clock delay, input slews and
    /// derates do not enter (measured: `viol_unc` ≡ `viol_nounc` ≡
    /// `viol_prop` row-for-row).
    pub actual_ns: f32,
    /// Selected Liberty bound: scalar `rise_constraint` of the
    /// winning arc, else the pin-level `min_period` attribute.
    pub required_ns: f32,
    /// `actual_ns - required_ns`; negative = violated.
    pub slack_ns: f32,
}
```

### `StaReport`

```rust
/// Evaluated `minimum_period` rows, sorted by pin name — separate
/// from `pulse_width_checks` and `endpoints` (measured
/// `sta_edge/min_period` semantics; see `docs/e3-sta.md`).
pub min_period_checks: Vec<MinPeriodCheckReport>,
```

Placed after `pulse_width_checks`; serialized unconditionally like
that field (no `skip_serializing_if` — an empty family is explicit).

## `build_graph` — candidate collection

### Arc dispatch arm

Add a `TimingType::MinimumPeriod` arm **immediately after the
`TimingType::MinPulseWidth` arm** (~L1680) and **before** the
`is_deferred_check` guard arm and the latch `_ if let` arm — match
order matters: a latch's `minimum_period` arc must be consumed here,
not fall into the latch-borrow arm or `unsupported_arcs`.

```rust
TimingType::MinimumPeriod => {
    if !(lib_cell.is_sequential || lib_cell.is_latch) {
        *skipped
            .min_period_unsupported
            .entry("non_sequential_carrier".into())
            .or_default() += 1;
    } else if src != dst {
        *skipped
            .min_period_unsupported
            .entry("non_self_related".into())
            .or_default() += 1;
    } else {
        // `src == dst` iff `arc.related_pin == arc.target_pin`
        // (lib→design pin mapping is injective); library order is
        // preserved because arcs drain per pin in declaration order.
        mp_arcs.entry(dst.0).or_default().push(lib_arc);
        if min_period_arc_has_non_scalar(arc) {
            *skipped
                .min_period_unsupported
                .entry("non_scalar_constraint".into())
                .or_default() += 1;
        }
    }
}
```

Notes:

- `mp_arcs: BTreeMap<u32, Vec<u32>>` (design-pin index → global
  `lib.arcs` indices, in library order) and `mp_attrs:
  BTreeMap<u32, f32>` are `build_graph` locals declared before the
  cell loop.
- Arcs that fail `cell_pin_for_lib_pin` never reach dispatch — they
  already count `unresolved_arcs`, consistent with every other arc
  type.
- `src != dst` is the resolved-pin comparison the spec asks for
  ("target pin and resolved `related_pin` are the same scanned clock
  pin"); `related_pin == target_pin` as `LibPinId`s is equivalent and
  either spelling is fine.
- The arc is **consumed** — it never enters `consumer_lists`, never
  becomes a graph edge, and contributes nothing to arrival
  propagation. That is what keeps ordinary endpoints invariant.

### Pin-attribute scan + selection (after the main cell loop, before
clock-net seeding or anywhere before `TimingGraph` construction)

```rust
// Pin-level `min_period` attributes on sequential/latch cells.
// Non-sequential carriers are counted loudly, never evaluated.
for c in 0..design.num_cells() {
    let cell = CellId(c as u32);
    let Some(lcid) = design.cell_lib_ids[c] else { continue };
    let lib_cell = &cx.lib.cells[lcid.0 as usize];
    let carrier_ok = lib_cell.is_sequential || lib_cell.is_latch;
    for lp in lib_cell.pin_offset..lib_cell.pin_offset + u32::from(lib_cell.pin_count) {
        let lib_pin = &cx.lib.pins[lp as usize];
        if lib_pin.min_period.is_none() {
            continue;
        }
        if !carrier_ok {
            *skipped.min_period_unsupported
                .entry("non_sequential_carrier".into()).or_default() += 1;
            continue;
        }
        match cx.cell_pin_for_lib_pin(cell, LibPinId(lp as u16)) {
            Some(pin) => {
                mp_attrs.entry(pin.0).or_insert(lib_pin.min_period.unwrap());
            }
            None => {
                *skipped.min_period_unsupported
                    .entry("unresolved_pin".into()).or_default() += 1;
            }
        }
    }
}
```

(`mp_attrs: BTreeMap<u32, f32>`; multiple lib pins could theoretically
map to one design pin — `or_insert` keeps first, matching
`cell_pin_for_lib_pin`'s first-match convention. In practice one
design pin has one lib pin.)

Then resolve each candidate pin — iterate the union of `mp_arcs` and
`mp_attrs` keys (e.g. collect both into one
`BTreeMap<u32, (Option<f32>, Vec<u32>)>` up front; `BTreeMap` keeps
iteration deterministic):

```rust
for (pin_idx, (attr, arc_ids)) in candidates {
    let required = select_min_period_required(cx.lib, attr, &arc_ids);
    if let Some(required_ns) = required {
        graph.min_period_checks.push(MinPeriodCheck {
            pin: PinId(pin_idx),
            required_ns,
        });
    }
    // Neither usable arc nor attribute → fall-only-no-attr shape:
    // silently inert per the measured rule (its arcs were consumed
    // above; nothing to count — OpenSTA emits no row either).
}
```

### Pure helpers (unit-testable, `fn` near `build_graph`)

```rust
/// A `minimum_period` arc is usable when it carries a **scalar**
/// `rise_constraint` table (`values.len() == 1`). Non-scalar tables
/// are counted by the caller and never evaluated.
fn min_period_usable_rise(arc: &LibTimingArc) -> bool;

/// Any non-scalar `rise_constraint`/`fall_constraint` table on the
/// arc — counted once per arc under `non_scalar_constraint`.
fn min_period_arc_has_non_scalar(arc: &LibTimingArc) -> bool;

/// Measured row selection (`sta_edge/min_period`): among usable-rise
/// arcs, group by exact `when` text — arcs with `when: None` form one
/// group (the spec's "empty string" key), distinct interned strings
/// are distinct groups — keep the first arc per group in library
/// order, and the **first arc of the last distinct group** supplies
/// the required value. No usable rise arc → the pin attribute.
/// Neither → `None`.
///
/// This is string grouping, never Boolean evaluation; the
/// unconditional-duplicate corner is mechanics, not committed-fixture
/// evidence. A literal `when : ""` is degenerate and unmeasured —
/// grouping it with the `None` group or as its own group are both
/// acceptable; pick one and note it.
fn select_min_period_required(
    lib: &LibDb,
    attr_ns: Option<f32>,
    arc_indices: &[u32],
) -> Option<f32>;
```

`select_min_period_required` implementation sketch: filter
`arc_indices` to arcs where `min_period_usable_rise` holds
(`arc.rise_constraint` is `Some(t)` with `t.values.len() == 1` —
`NldmTable` is stored inline on `LibTimingArc`, not by id), group by
`arc.when` (`Option<SymbolId>` — `None` groups together, distinct
`SymbolId`s are distinct strings since `SymbolId` equality is string
equality), record the first arc per group in first-occurrence order,
take the last group's first arc, and return
`arc.rise_constraint.as_ref().unwrap().values[0]`. Fall back to
`attr_ns` when the filtered set is empty.

## `SkipReport` additions

```rust
/// `minimum_period` shapes outside the measured self-related scalar
/// model, by shape key (`non_sequential_carrier`, `non_self_related`,
/// `non_scalar_constraint`, `unresolved_pin`). Counted loudly —
/// never evaluated with invented semantics — and non-empty fails
/// `is_clean`, same contract as `unsupported_arcs` (unlike
/// `recognized_check_arcs`, which is exempt: an unevaluated
/// min-period shape can hide a row OpenSTA reports).
pub min_period_unsupported: BTreeMap<String, usize>,
```

Wire it through every `SkipReport` consumer:

- `nonzero()` (~L650): append `("min_period_unsupported",
  &self.min_period_unsupported)` to the map list.
- `arcs_skipped()` (~L699): add
  `+ self.min_period_unsupported.values().sum::<usize>()`. The map
  mixes arc shapes with the `unresolved_pin` attribute shape, so the
  share is approximate by a handful at most — same spirit as the
  existing counters.
- `is_clean()` (~L725): add `&& self.min_period_unsupported.is_empty()`
  in the map-check cluster (NOT exempt — see field doc).
- `merge_skip_reports` (~L9490): the `SkipReport { .. }` literal
  lists every field — add `min_period_unsupported:
  merge_map(a.min_period_unsupported, b.min_period_unsupported),`
  beside `unsupported_arcs`.
- `total_endpoints` doc (~L609): extend the parenthetical to include
  `minimum_period` candidates.

## Skip kinds

- `EndpointKind` (~L466): add `MinPeriod` — serde snake_case gives
  `"min_period"` in `skipped_endpoints` JSON. Doc mirrors
  `MinPulseWidth`: "`minimum_period` check on a clock pin."
- `SkipReason` (~L508): add unit variant `NoClockDomain` — doc: "the
  pin's clock-domain annotation is absent (`u8::MAX`), so no period
  exists to compare against — never falls back to the first SDC
  clock or `sdc.period_ns()`." All existing variants are unit
  variants; `related` stays a separate `Option<String>` field on
  `SkippedEndpoint` (`None` here).

Check for exhaustive `match`es on both enums at compile time; the
variants are only constructed/read through these paths.

## Evaluation — `eval_min_period_checks`

```rust
/// Evaluate `minimum_period` candidates. `actual` is the check pin's
/// clock-domain period (`clock_domain` → `cx.sdc.clocks[d].period_ns`);
/// pins with no domain annotation produce no row and a named
/// `NoClockDomain` skip — never the first SDC clock, and never the
/// `sdc.period_ns()` fallback `eval_pulse_width_checks` uses
/// (measured `sta_edge/min_period`). Needs no arrival state, clock
/// state, events, or slew: only `cx`, `graph`, `clock_domain`.
fn eval_min_period_checks(
    cx: &Context,
    graph: &TimingGraph,
    clock_domain: &[u8],
    skipped: &mut SkipReport,
    out: &mut Vec<MinPeriodCheckReport>,
)
```

Body: `let sdc = cx.sdc;` then for each `graph.min_period_checks`
entry —

```rust
let pin = chk.pin;
let d = clock_domain.get(pin.0 as usize).copied().unwrap_or(u8::MAX);
if d == u8::MAX {
    skipped.unreached_endpoints += 1;
    skipped.skipped_endpoints.push(SkippedEndpoint {
        pin: cx.pin_name(pin),
        kind: EndpointKind::MinPeriod,
        reason: SkipReason::NoClockDomain,
        related: None,
    });
    continue;
}
let actual = sdc.clocks[d as usize].period_ns;
let slack = actual - chk.required_ns;
out.push(MinPeriodCheckReport {
    pin: cx.pin_name(pin),
    actual_ns: actual,
    required_ns: chk.required_ns,
    slack_ns: slack,
});
```

Deliberately **no** `sdc.period_ns()` fallback — that is the pulse
check's path and the spec forbids it here. `clock_domain` comes from
`StaPrepared.clock_domain` (the ideal-parity-walk annotation; it is
mode-independent, so propagated-clock runs get the same domains —
measured `viol_prop` rows are identical).

## Plumbing

- `collect_endpoints` (~L8327): signature returns
  `Result<(EndpointEntries, Vec<PulseWidthCheckReport>,
  Vec<MinPeriodCheckReport>, SkipReport)>`; add `let mut
  min_period_rows = Vec::new();` beside `pulse_rows` (L9301), call
  `eval_min_period_checks(cx, graph, clock_domain, &mut skipped,
  &mut min_period_rows)` in the same phase block style
  (`sta.eval.endpoints.min_period` or reuse `.pulse` — pick one and
  be consistent), return the 4-tuple.
- `total_endpoints` at ~L8347: add `+ graph.min_period_checks.len()`
  — each `MinPeriodCheck` is exactly one row (unlike pulse, which
  needs `pulse_row_count` because one check emits up to two
  edge rows). Candidates with a resolved `required_ns`, including
  `NoClockDomain` skips, are real endpoints we could not evaluate —
  same contract as unreached pulse checks. Fall-only-no-attr pins
  are not candidates and not counted. Mirror the same `+ len()` at
  the other `total_endpoints` site (~L6345).
- `EvalOutcome` (~L2969): add `min_period_rows:
  Vec<MinPeriodCheckReport>`; `eval_sta` unpacks the new
  `collect_endpoints` tuple and forwards.
- `run_sta_partitioned` (~L6612): next to the pulse block, run
  `eval_min_period_checks(cx, graph, &prepared.clock_domain,
  &mut skipped, &mut min_period_rows)` once on the merged result —
  the per-class `eval_sta` calls inside the class loop also produce
  `min_period_rows` via `collect_endpoints`, but those outcomes'
  `pulse_rows`/`min_period_rows`/`skipped` are already discarded
  (only `entries`/`state`/`events` feed class maps at ~L5406), so
  the merged evaluation is the single counted one — same contract
  as pulse.
- `assemble_sta_report` (~L4456): new parameter
  `min_period_rows: Vec<MinPeriodCheckReport>`; sort by `pin` next
  to the `pulse_rows.sort_by` (L4463); set
  `StaReport.min_period_checks`. Call sites: `eval_sta`'s return
  path (~L2853) and the partitioned path (L6627).

## Corner merge — `merge_corner_reports` (~L9359)

```rust
min_period_checks: merge_min_period_rows(
    setup.min_period_checks,
    hold.min_period_checks,
)?,
```

`merge_min_period_rows` mirrors `merge_pulse_rows` but keys on `pin`
alone (no edge/transition dimension): collect each side into
`BTreeMap<String, &MinPeriodCheckReport>`; if key sets differ →
`bail!("corner libraries produced different min-period check sets")`;
for shared pins keep the row with the **smaller** `slack_ns` (worst
corner), consistent with pulse merge. Empty-vs-empty → empty.

## CLI — `crates/grus-eda/src/main.rs` (~L2096)

After the pulse-width summary block:

```rust
if !report.min_period_checks.is_empty() {
    let violating = report
        .min_period_checks
        .iter()
        .filter(|r| r.slack_ns < 0.0)
        .count();
    println!(
        "min-period checks: {} ({} violating)",
        report.min_period_checks.len(),
        violating
    );
}
```

JSON output needs nothing — `StaReport` serializes the new field
automatically.

## `sta/mod.rs`

Add `MinPeriodCheckReport` to the `pub use` list beside
`PulseWidthCheckReport`. `EndpointKind`/`SkipReason` are already
exported.

## Invariance argument (why ordinary endpoints cannot move)

- `TimingType::MinimumPeriod` arcs are consumed in dispatch before
  any edge construction — they never enter `consumer_lists`, so
  arrival propagation, `eval_seed_state`, events, and endpoint slack
  are bit-identical.
- `LibPin.min_period` is inert data outside this feature.
- `LibTimingArc.when` is inert data.
- The only behavioral additions are the new report family, the new
  skip counters, and `total_endpoints`/`arcs_skipped` accounting.

The integration test proves this empirically (patched vs unpatched
library, same DEF/SDC).

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `crates/grus-eda-core/src/sta/mod.rs`
- `crates/grus-eda/src/main.rs`
