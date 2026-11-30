# model — per-pin attach census

> **Rev-2 status: as-built.** Wip checkpoint `189d6f8` implements this
> model; this document remains the design-of-record for the census
> mechanics. Resume plan and remaining work: `overview.md` /
> `steps.md`. One as-built addition beyond the text below:
> `AttachCrosstab.refusal_pin_skips` (`probe.rs`) — the per-pin
> presence counts the `api.md`/`docs.md` fraction denominators need.

All changes in `crates/grus-eda-core/src/drt/maze.rs` unless noted.
Design-time line numbers (`try_pin_paint` L3837–4123, `'outer` loop
L3500–3565, `route_one_net` L3078–3629+, `route_prepared`
L5202–5623, `route_nests_with_progress` L5047–5194) — they drift;
the named functions are the anchors.

## 1. Types

Public census (returned to callers/tests — `pub`):

```rust
/// Per-pin attach census — observational only, the per-pin
/// counterpart of `AttachStats`: each member pin's terminal
/// `try_pin_paint` outcome of its LAST `route_one_net` attempt,
/// last attempt wins. Never read by a routing decision, never
/// serialized into `RouteDb`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttachCensus {
    /// `PinId` → record. A DEF pin belongs to exactly one net
    /// (`db.pin_nets` is single-valued), so `PinId` is a unique
    /// join key for the probe's `(net, pin)` iteration.
    pub pins: BTreeMap<PinId, AttachPinRecord>,
}

/// One pin's attach outcome in its last route attempt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttachPinRecord {
    pub outcome: AttachPinOutcome,
    /// `ClosureResult::Reject` tried-set consumes in that attempt.
    pub consumed_reject: u32,
    /// `AttachVerdict::Immovable` tried-set consumes in that attempt.
    pub consumed_immovable: u32,
    /// The attempt was the hard (last) rip-up iteration.
    pub hard: bool,
    /// `prov_enabled` of that attempt (`!hard && OccMode::Enabled`)
    /// — distinguishes hard-iter gate-off skips from soft-iter
    /// `Disabled` gate-off skips.
    pub prov_enabled: bool,
    /// Rip-up iteration index (1-based) of the last attempt.
    pub iter: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachPinOutcome {
    /// Last call returned `Some` — the painted element survived to
    /// the attempt's end (or the attempt routed). `provisional`:
    /// the winner's `k_foreign > 0`.
    Attached { kind: AttachElemKind, provisional: bool },
    /// Last call returned `None` — `cands` empty; `kind` splits
    /// Reject-driven exhaustion from candidate-empty.
    Refused(AttachRefusal),
    /// The last attempt never reached extraction — no
    /// `try_pin_paint` call ran for this pin there.
    NotAttempted(AttachAbsent),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachElemKind { Strict, Proj, Access }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachRefusal {
    /// Every pooled candidate was painted then consumed by
    /// `ClosureResult::Reject` — derived as `consumed_reject > 0
    /// && consumed_immovable == 0` at the absorbing `None`.
    /// `skips` is the last call's histogram (the never-pooled
    /// remainder).
    RejectExhausted { skips: AttachSkips },
    /// `cands` empty otherwise — at least one immovable consume or
    /// no reject consumes.
    Empty { skips: AttachSkips },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachAbsent {
    /// `topo.attachable[pi]` false — no strict/projection/access
    /// candidate exists (the `project_attach` empty-window case).
    NoAttachWindow,
    /// `attachable`, but the attempt died before extraction
    /// (wave `NoPath`, empty region, seed failure, unconnectable
    /// leftover).
    PreAttachFailure,
}

/// Last-call skip histogram — per-candidate skip reasons counted
/// during the terminal `try_pin_paint` call's enumeration, plus
/// two pin-level absence markers (0 or 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttachSkips {
    /// `tried_proj`/`tried_arc` hit — equals the attempt's total
    /// tried-set size at call time.
    pub tried: u32,
    /// Fresh `AttachVerdict::Immovable` this call (consumes).
    pub immovable: u32,
    /// `AttachVerdict::Foreign` under `!prov_enabled`.
    pub foreign_gate_off: u32,
    /// `mask.seg_allowed` fail (Proj candidates only).
    pub mask_skip: u32,
    /// Proj node fails `x == cx || y == cy`.
    pub nonadjacent: u32,
    /// Attach node / access landing not in `run.in_tree`.
    pub not_in_tree: u32,
    /// Proj `(si, v)` pair: `g.nodes[v].layer != shape layer`.
    pub layer_mismatch: u32,
    /// Access arc: `vias.pairs[av.lower].default` is `None`.
    pub no_arc: u32,
    /// Pin-level: non-strict pin whose `project_attach` window was
    /// empty (`!strict.is_empty() == false && !topo.projected[pi]`).
    pub no_proj_window: u32,
    /// Pin-level: `topo.access[pi]` empty.
    pub no_access: u32,
}
```

Attempt-local working state (`pub(crate)` — `route_one_net` and
`try_pin_paint` are `pub(crate)`, `probe.rs` passes a throwaway):

```rust
/// Attempt-local per-pin tally — one `route_one_net` call's working
/// copy; `route_prepared` folds it into `AttachCensus` in `bad`
/// order. Fresh per attempt by contract.
pub(crate) type AttachAttemptCensus = BTreeMap<PinId, AttachPinTally>;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct AttachPinTally {
    /// `ClosureResult::Reject` consumes this attempt.
    pub reject: u32,
    /// `AttachVerdict::Immovable` consumes this attempt.
    pub immovable: u32,
    /// Last `try_pin_paint` call's outcome — `Some` after the eager
    /// `NotAttempted` mark or any paint call.
    pub outcome: Option<AttachPinOutcome>,
}
```

`AttachPinOutcome::name()` yields the stable crosstab token
(`"attached_strict"`, `"attached_proj"`, `"attached_proj_prov"`,
`"attached_access"`, `"attached_access_prov"`, `"reject_exhausted"`,
`"empty"`, `"not_attempted_no_window"`,
`"not_attempted_pre_attach"`); `AttachSkips::counts()` yields
`(&'static str, u32)` per field in fixed order for the breakdown
table.

## 2. Write sites

### 2.1 `route_one_net` — eager `NotAttempted` mark

Immediately after `let m = g.pin_nodes.len()` (before the first
`fail` call), insert one tally per member pin:

```rust
for (pi, &(pin, _)) in g.pin_nodes.iter().enumerate() {
    census.insert(
        pin,
        AttachPinTally {
            outcome: Some(AttachPinOutcome::NotAttempted(
                if topo.attachable[pi] {
                    AttachAbsent::PreAttachFailure
                } else {
                    AttachAbsent::NoAttachWindow
                },
            )),
            ..Default::default()
        },
    );
}
```

Every pre-extraction `fail` return (empty graph/`m == 0`,
`!attachable.any`, seed `None`, wave death, `!connected.all`)
leaves these standing — correct, because `try_pin_paint` provably
never ran (extraction is the first caller). If the attempt reaches
extraction, §2.2 overwrites each pin's outcome; the mark is the
default, not an override. `m == 0`/empty-`pin_nodes` nets mark
nothing — vacuous.

### 2.2 `try_pin_paint` — per-call outcome + skip histogram

New last parameter `census: &mut AttachAttemptCensus` (the fn
already carries `#[allow(clippy::too_many_arguments)]`). After the
`pin`/`strict` destructure:

```rust
let tally = census.entry(pin).or_default();
```

(`entry().or_default()` — self-sufficient for direct unit-test
calls like `fx_paint`, which bypass `route_one_net`'s eager mark.)

Write sites, one per return path:

- **Strict early return** (`strict.iter().any(in_tree)`):
  `tally.outcome = Attached { kind: Strict, provisional: false }`.
- **`None` path** — replace `let w = cands.first()?;` with a
  `let Some(w) = … else` that first stores
  `Refused(kind)` then returns `None`; `kind` is
  `RejectExhausted { skips }` iff `tally.reject > 0 &&
  tally.immovable == 0`, else `Empty { skips }` (§4).
- **`Some` path** — after the paint `match`, before `Some(w.elem)`:
  `Attached { kind: <Proj|Access>, provisional: w.foreign > 0 }`.

Immovable consumes are counted where they happen: both
`AttachVerdict::Immovable` arms do `skips.immovable += 1` **and**
`tally.immovable += 1` alongside the existing `tried_*` insert.

The skip histogram `skips` is a local `AttachSkips` accumulated
through the enumeration on *every* call (a handful of `+= 1`s —
noise next to `scan_stub`); only the terminal `None` call's copy
is stored. `Some` calls discard it.

### 2.3 `route_one_net` — `Reject` arm provenance

In the `'outer` loop's `ClosureResult::Reject { pin, src }` arm,
`tally.reject` increments **exactly when a tried-set insert
happens** — inside the `Some(AttachElem::Proj(..))` and
`Some(AttachElem::Access(..))` arms of `elem[pin].take()`, not the
`_` defensive arm:

```rust
Some(AttachElem::Proj(si, v)) => {
    tried_proj[pin].insert((si, v));
    census
        .get_mut(&g.pin_nodes[pin].0)
        .expect("attach census entry")
        .reject += 1;
}
// Access arm identical with tried_arc
```

The entry is guaranteed: `elem[pin]` was `Some` ⇒ `try_pin_paint`
ran ⇒ `entry()` created it. (`expect` documents the invariant —
same style as `net_idx.get(..).expect("unrouted net must be
guided")` in `probe.rs`.)

## 3. Skip-site mapping

Every `continue` in `try_pin_paint`'s enumeration maps to exactly
one field. The combined filter conditions are **split** into
separate `if`s purely for attribution — identical short-circuit
semantics, negligible cost (a few comparisons vs `scan_stub`).

Proj block (`topo.projected[pi]` gate, `si` outer × `topo.attach[pi]`
inner):

| code site (design-time) | condition | field |
|---|---|---|
| L3887 | `g.nodes[v].layer != lid` | `layer_mismatch` |
| L3888 | `!run.in_tree[v]` | `not_in_tree` |
| L3889 | `tried_proj.contains(&(si, v))` | `tried` |
| L3899 | `x != cx && y != cy` | `nonadjacent` |
| L3905–3907 | `Immovable` verdict | `immovable` (+ consume) |
| L3910–3911 | `Foreign` ∧ `!prov_enabled` | `foreign_gate_off` |
| L3926–3927 | `seg_allowed` fail | `mask_skip` |

Access block (`topo.access[pi]`):

| code site | condition | field |
|---|---|---|
| L3966 | `!run.in_tree[av.b]` | `not_in_tree` |
| L3966 | `tried_arc.contains(&ai)` | `tried` |
| L3970–3971 | `pair.default` `None` | `no_arc` |
| L3996–4017 | `Immovable` verdict | `immovable` (+ consume) |
| L4019–4022 | `Foreign` ∧ `!prov_enabled` | `foreign_gate_off` |

Pin-level markers, set once per call before enumeration:

```rust
if strict.is_empty() && !topo.projected[pi] {
    skips.no_proj_window = 1;
}
if topo.access[pi].is_empty() {
    skips.no_access = 1;
}
```

`no_proj_window` = non-strict pin whose `project_attach` window was
empty — the spec's "missing-window". (`projected[pi]` is only set
for non-strict pins in `NetTopo::new` L2535, so the `strict.is_empty()`
conjunct is required: strict pins legitimately have
`projected == false`.)

Spec-list coverage: `immovable` ✓, `foreign_gate_off` ✓,
`mask_skip` ✓, `tried` ✓, `nonadjacent` ✓, `no_arc`/`no_proj_window`
✓ (as `no_arc` / `no_proj_window` fields), plus `not_in_tree`,
`layer_mismatch`, `no_access` for completeness.

## 4. Outcome derivation

Within one attempt, for one pin, `try_pin_paint` calls form a
sequence `[Some]* → [None]*`: `None` is **absorbing** — candidate
admissibility only shrinks (`tried_*` inserts are permanent;
`in_tree`, `topo.*`, `occ`, `prov_enabled` are attempt-static), so
once `cands` is empty it stays empty. The map overwrite therefore
always holds the terminal call's outcome.

`RejectExhausted` vs `Empty` at the absorbing `None`:

- `tally.reject` = `Reject`-arm tried-inserts so far (all Rejects
  happen between `'outer` passes — fixed during any one call).
- `tally.immovable` = `Immovable`-verdict tried-inserts so far,
  *including this call's* fresh ones.
- `reject > 0 && immovable == 0` ⇒ every admissible candidate was
  painted (paint order = fixed sort order, one consume per call)
  then `Reject`-consumed ⇒ `RejectExhausted`. Static skips may
  coexist — they never pooled, so "every *pooled* candidate
  Reject'd" still holds; they remain visible in `skips`.
- Otherwise ⇒ `Empty` — pure immovable exhaustion, mixed
  reject+immovable, or no consumes at all (static skips only).
  `consumed_reject`/`consumed_immovable` on the record carry the
  provenance split the `tried` bucket cannot.

**Invariants** (unit-pin targets):

- `skips.tried + skips.immovable == consumed_reject +
  consumed_immovable` at the terminal call — every tried-set entry
  re-encounters as a `tried` skip, and this call's fresh
  `immovable` skips are the only non-`tried` consumes. (Consumed
  candidates always reach the tried check: they were in-tree and
  layer-matched when consumed, and both are attempt-static.)
- `consumed_*` count tried-set *inserts*, which are unique per
  candidate ⇒ `consumed_reject + consumed_immovable ==
  |tried_proj| + |tried_arc|` at attempt end.

## 5. Merge semantics — `route_prepared`

```rust
let mut attach_census = AttachCensus::default();   // beside `unrouted`
```

- **Hard arm** (serial, `it == cap`): fresh `AttachAttemptCensus`
  per net, passed `&mut` to `route_one_net`; after the `match`,
  `fold_attach_census(&mut attach_census, ac, hard = true,
  prov_enabled = false, it)`.
- **Soft arm** (parallel snapshot): fresh map inside `map_init`,
  carried in the outcomes tuple `(out, attempt_b, st, ac)`;
  `collect` preserves `bad` order; the serial commit loop folds
  each attempt's map with `hard = false`,
  `prov_enabled = cfg.occ == OccMode::Enabled`, `it` — right beside
  the existing `attach_iter += st`.

```rust
fn fold_attach_census(
    census: &mut AttachCensus,
    attempt: AttachAttemptCensus,
    hard: bool,
    prov_enabled: bool,
    iter: u32,
) {
    for (pin, t) in attempt {
        census.pins.insert(
            pin,
            AttachPinRecord {
                outcome: t
                    .outcome
                    .expect("route_one_net marks every member pin"),
                consumed_reject: t.reject,
                consumed_immovable: t.immovable,
                hard,
                prov_enabled,
                iter,
            },
        );
    }
}
```

Last-wins is automatic: nets re-queued across iterations overwrite
their pins' records; the hard iteration is always the last attempt
for every still-`bad` net, so every `unrouted` net's member pins
carry `hard == true` records. Merge order within an iteration is
irrelevant (attempts touch disjoint pin sets); across iterations
later folds win — deterministic for any thread count.

`route_prepared` returns `(RouteDb, AttachCensus)`;
`route_nests_with_progress` returns `(RouteGraphs, RouteDb,
AttachCensus)`; `route_nets` keeps `-> RouteDb` via `.1`.
`RouteDb`/`route_digest`/serialization untouched.

A `GRUS_DRT_TIMING` summary line after the rip-up loop prints
outcome-kind counts (`pins= attached= refused= not_attempted=`)
— counts only, deterministic, for `docs/results.md` "what ran".

## 6. Join — `probe::attach_crosstab`

```rust
pub struct AttachCrosstab {
    /// (RootCause::name(), outcome token) → pin count over
    /// `report.nets[].pins[]` — the `u.failed` set.
    pub cells: BTreeMap<(&'static str, &'static str), usize>,
    /// For `Refused` pins: (RootCause, skip token) → summed
    /// per-candidate counts over the pins' last-call histograms
    /// (both `empty` and `reject_exhausted` contribute).
    pub refusal_skips: BTreeMap<(&'static str, &'static str), usize>,
    /// `u.failed` pins absent from `census` — the coverage
    /// invariant; expected 0, asserted by tests.
    pub census_missing: usize,
}

pub fn attach_crosstab(report: &ProbeReport, census: &AttachCensus) -> AttachCrosstab;
```

Pure function: iterate `report.nets → pins`, look up
`census.pins[pp.pin]`, bucket by `(pp.cause.name(),
rec.outcome.name())`; for `Refused` outcomes also fold
`skips.counts()` into `refusal_skips`. Structural note for the
verdict write-up: `u.failed` pins are *unconnected* at fail time —
`Attached` outcomes cannot appear in `cells` (an attached pin stays
connected ⇒ lands in `u.connected`, not `u.failed`). The census
still records `Attached` for completeness (acceptance item 1:
"attached elem kind / refused reason").

## 7. Byte-identity + determinism argument

- The census is **write-only** from the router's perspective:
  `try_pin_paint`/`route_one_net`/`route_prepared` mutate maps and
  counters that no routing decision reads. The only reads are the
  refusal-kind computation (§4) — which feeds the census record,
  never control flow — and the post-loop timing print.
- Skip-site condition splits preserve short-circuit semantics
  exactly (each original `A || B || C` becomes sequential `if`s —
  same accept/reject set, same order of side effects: none of the
  conditions have side effects).
- `tried_*` insert sites, sort key, paint blocks, `stats`
  increments: untouched.
- Per-attempt maps are owned by single-threaded `route_one_net`
  calls inside `pool.install` snapshots; merging is serial in the
  commit tail — identical argument to `attach_iter += st`.
- `AttachCensus` is not in `RouteDb`, not hashed by `route_digest`,
  not emitted — `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`,
  `iter_prov`, `iter_progress`, goldens all hold by construction;
  the verify legs prove it.

## 8. Edge cases

- **`stub_blocked` duplicate pushes**: a refused pin is re-evaluated
  every `'outer` pass and re-writes the same `Refused` outcome —
  idempotent, last-write identical.
- **Pin attaches after earlier refusals**: calls `[None, …, Some]`
  can't happen (`None` absorbing), but `[Some, Reject, Some]` can —
  final `Attached` correctly wins.
- **Provisional attaches**: `provisional: w.foreign > 0` records
  the winner's `k_foreign`; soft-iter `Reject` of a provisional
  paint counts in `consumed_reject` (and `AttachStats::
  prov_rejected` as before). Census and stats stay independent.
- **Probe's `route_one_net`**: gets a throwaway
  `&mut AttachAttemptCensus::default()` — probe occupancy has no
  `Net`/`Pin` marks so its outcomes differ from the real run's;
  discarded, documented like the `AttachStats` throwaway.
- **`max_iters = 1`**: the only iteration is hard — every unrouted
  pin still gets `hard == true` records; soft-context fields just
  never appear.
- **`OccMode::Disabled` legs** (`GCD_OCC_OFF_LEG`): `prov_enabled`
  false on every soft iter — `foreign_gate_off` skips recorded
  with `hard = false, prov_enabled = false`, distinguishable from
  the hard iter's `hard = true` records.
- **Memory/perf**: ~13k pins × ~40-byte records + per-attempt maps
  of tens of entries — trivial; histogram increments are noise
  next to `scan_stub`. `route_ms`/hard-iter wall time are
  acceptance metrics.
