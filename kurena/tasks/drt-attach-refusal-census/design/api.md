# api — public surface

> **Rev-2 status: as-built.** Wip checkpoint `189d6f8` implements
> this surface (incl. the anticipated `refusal_pin_skips` field);
> this document remains the API record. Resume plan: `overview.md` /
> `steps.md`.

All new public types live in `crates/grus-eda-core/src/drt/maze.rs`
next to `AttachStats` (shape and field docs in `model.md` §1 — not
repeated here). `AttachAttemptCensus`/`AttachPinTally` are
`pub(crate)`.

## `maze.rs`

```rust
pub struct AttachCensus { pub pins: BTreeMap<PinId, AttachPinRecord> }
pub struct AttachPinRecord { /* outcome, consumed_reject,
    consumed_immovable, hard, prov_enabled, iter — all pub */ }
pub enum AttachPinOutcome {
    Attached { kind: AttachElemKind, provisional: bool },
    Refused(AttachRefusal),
    NotAttempted(AttachAbsent),
}
pub enum AttachElemKind { Strict, Proj, Access }
pub enum AttachRefusal {
    RejectExhausted { skips: AttachSkips },
    Empty { skips: AttachSkips },
}
pub enum AttachAbsent { NoAttachWindow, PreAttachFailure }
pub struct AttachSkips { /* 10 pub u32 fields — model.md §1 */ }

impl AttachPinOutcome {
    /// Stable crosstab token (`RootCause::name()` precedent).
    pub fn name(&self) -> &'static str;
}
impl AttachSkips {
    /// `(field token, count)` for every field, fixed order —
    /// `"tried"`, `"immovable"`, `"foreign_gate_off"`, `"mask_skip"`,
    /// `"nonadjacent"`, `"not_in_tree"`, `"layer_mismatch"`,
    /// `"no_arc"`, `"no_proj_window"`, `"no_access"`.
    pub fn counts(&self) -> impl Iterator<Item = (&'static str, u32)>;
}
```

Derives: `AttachCensus`/`AttachPinRecord`/`AttachPinOutcome`/
`AttachRefusal`/`AttachElemKind`/`AttachAbsent`/`AttachSkips` all
`Clone, Copy-or-Clone, Debug, PartialEq, Eq` (+ `Default` where
sensible) — matching `AttachStats`/`IterStat` style. `AttachCensus`
needs `Clone + Debug + Default` for the `RouteGraphs`-free tuple
return and test storage in `RoutedLeg` (`Sync + Send` — `BTreeMap`
of `Copy` records is both; the existing `need::<RoutedLeg>()`
const-check covers it).

### Signature changes

```rust
// was -> RouteDb; now -> (RouteGraphs, RouteDb, AttachCensus)
pub fn route_nets_with_progress(
    db: &DesignDb, tech: &TechDb, tracks: &[LayerTracks],
    join: &GuideJoin, opts: GraphOpts, vias: &ViaTable,
    cfg: &MazeConfig,
    progress: Option<&mut dyn FnMut(RouteProgress)>,
) -> (RouteGraphs, RouteDb, AttachCensus);

// unchanged signature — discards .2
pub fn route_nets(...) -> RouteDb;

// private
fn route_prepared(...) -> (RouteDb, AttachCensus);

// pub(crate) — new last param
pub(crate) fn route_one_net(
    /* …existing params… */
    res_hist: &ResHist,
    stats: &mut AttachStats,
    census: &mut AttachAttemptCensus,   // NEW
) -> NetOutcome;

// private — new last param
fn try_pin_paint(
    /* …existing params… */
    stats: &mut AttachStats,
    foreign: &mut u32,
    census: &mut AttachAttemptCensus,   // NEW
) -> Option<AttachElem>;
```

Call-site updates (mechanical `&mut AttachAttemptCensus::default()`
or a real map):

- `route_prepared` hard arm + soft arm (`map_init`) — real per-attempt
  maps (§5 of `model.md`).
- `route_prepared`'s `mod tests` caller (`test_min_area_patch_in_route_nets`,
  ~L6533) — destructure `(route_db, _attach)`.
- `probe.rs::probe_net` (~L428) — throwaway
  `&mut AttachAttemptCensus::default()` + `AttachAttemptCensus`
  import; comment mirrors the `AttachStats` throwaway note.
- `maze.rs` `mod tests` `route_one_net` sites (~L6181, ~L7346,
  ~L8013, ~L8078) — throwaway or bound for assertions.
- `maze.rs` `fx_paint` helper (~L7577 calls `try_pin_paint`) —
  gains a `census: &mut AttachAttemptCensus` param so unit pins can
  read outcomes.
- `grus-eda/src/main.rs` ~L2154 — destructure
  `let (graphs, route_db, _attach) = …` (or `(.., route_db)`).

## `probe.rs`

```rust
pub struct AttachCrosstab {
    pub cells: BTreeMap<(&'static str, &'static str), usize>,
    pub refusal_skips: BTreeMap<(&'static str, &'static str), usize>,
    /// (added at implementation) per-pin presence counts —
    /// `(RootCause, skip token)` → number of refused pins whose
    /// last-call histogram holds ≥1 of that skip. The acceptance's
    /// "fraction of `neg_attach_stub` pins" needs a per-pin
    /// denominator: `refusal_skips` sums per-candidate counts (a
    /// pin's histogram may carry several reasons), this counts
    /// pins.
    pub refusal_pin_skips: BTreeMap<(&'static str, &'static str), usize>,
    pub census_missing: usize,
}

/// `RootCause` × attach-refusal cross-tab over the `u.failed` pin
/// set — pure join, no routing state.
pub fn attach_crosstab(
    report: &ProbeReport,
    census: &AttachCensus,
) -> AttachCrosstab;
```

Imports `AttachCensus`, `AttachPinOutcome`, `AttachRefusal` from
`super::maze` (already imports `AttachStats`, `route_one_net`, …).

## `drt.rs` re-exports

`crates/grus-eda-core/src/drt.rs`'s `pub use maze::{…}` list gains
the census types tests import (`AttachCensus`, `AttachPinOutcome`,
`AttachRefusal`, `AttachElemKind`, `AttachAbsent`, `AttachSkips`,
`AttachPinRecord`) — or tests use the full `drt::maze::` path
like the existing `use grus_eda_core::drt::maze::{…}` import;
either is fine, pick at implementation (re-export is one line).

## Not in the API

- `RouteDb` — **no fields added** (spec hard constraint).
- `AttachStats` — unchanged; stays `pub(crate)` per-iteration
  event counters.
- `RouteGraphs` — unchanged (rejected carrier, `overview.md`).
- No serialization, no `route_digest` input, no CLI flag — the
  census rides the existing return path; `GRUS_DRT_TIMING` only
  gates the summary print.
