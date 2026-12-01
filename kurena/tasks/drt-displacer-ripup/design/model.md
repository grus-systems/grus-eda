# model — displacer-only `bad`-set construction

> **Status: landed** at checkpoint `5c65084` as specified below —
> kept as the design of record; do not re-implement. See
> `overview.md` §Resume state.

All changes in `crates/grus-eda-core/src/drt/maze.rs` unless noted.
Line numbers are pre-change HEAD (`9319326`); they drift, names do
not.

## 1. Semantics resolution (read this first)

`goal.md` prose says "the committing net whose `probe_collisions`
recorded the hit keeps its route, the displaced-upon party is
re-queued." `acceptance.md` and `e6-negotiation.md` §2.4 say the
opposite party assignment: collect `BTreeSet<NetId>` of **committers
with ≥1 recorded hit** into `bad`.

**This design implements the acceptance/e6 reading**: the *later*
committer in `bad` order — the net whose probes found foreign
`Net`/`Pin` marks already in `occ` — is the **displacer** and is
re-queued; the already-committed foreign party keeps its route.
Reasons:

- acceptance.md defines the `bad` input as "committers with ≥1
  recorded `probe_collisions` hit" — `bad` members are re-queued by
  construction, so the committer is the one that moves.
- e6 §2.4's stated cost "commit-order bias (earlier-in-`bad` nets
  win contests)" only makes sense if the earlier committer stays:
  the first committer in `bad` order sees no same-iteration foreign
  marks, commits clean, and is never the displacer.
- e6 §2.4's purpose — "every contested resource retains ≥1 claimant
  in `occ`" — holds because the foreign party's marks are never
  ripped up; the displacer's are.
- `goal.md`'s "keeps its route / displaced-upon party is re-queued"
  clause contradicts its own acceptance checklist and is treated as
  a wording slip; `docs.md` rewrites §2.4 to state the landed
  semantics unambiguously.

Consequence worth naming: the *kept* party is the earlier committer
(or a kept net from a prior iteration). It is never re-evaluated —
the stranded-victim cost e6 §2.4 predicts. The displacer (later
committer) is the only party that re-queues, so `hist` escalates
only for losers — the intended differentiation.

## 2. `RipupMode` and `MazeConfig`

```rust
/// `bad`-set construction rule (`docs/e6-negotiation.md` §2.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RipupMode {
    /// Current behavior: failed ∪ both parties of `prov` ∪ `a` of
    /// `prov_pins`. The shipped default — this ticket does not move
    /// default routing.
    BothParties,
    /// §2.4 option 2: failed ∪ committers with ≥1 recorded
    /// `probe_collisions` hit. The foreign party keeps its route.
    Displacer,
    /// `Displacer` iff `res_hist_step > 0`, else `BothParties` —
    /// the res-hist-only posture: step-0 output stays
    /// both-parties-identical, opt-in res-hist gets the displacer
    /// rule.
    ResHistOnly,
}
```

`MazeConfig` gains `pub ripup: RipupMode`; `Default` sets
`RipupMode::BothParties`. Every existing construction uses
`MazeConfig::default()` or struct-update syntax (`..leg.cfg`,
`..MazeConfig::default()`), so only the exhaustive literal in
`main.rs` (~L2161) must name the field. `RipupMode` is added to the
`pub use maze::{...}` list in `crates/grus-eda-core/src/drt.rs` so
`grus_eda_core::drt::RipupMode` resolves like `OccMode`.

Effective mode, computed once in `route_prepared` before the loop:

```rust
let displacer = match cfg.ripup {
    RipupMode::BothParties => false,
    RipupMode::Displacer => true,
    RipupMode::ResHistOnly => cfg.res_hist_step > 0,
};
```

`ResHistOnly` resolves against the *configured* step, not
`res_hist.enabled()` — `enabled()` is `step > 0` anyway, so the two
agree; using `cfg.res_hist_step` keeps the resolution a pure config
function (unit-testable without a `ResHist`).

## 3. Hit detection — `probe_collisions`/`record_hits` return `bool`

The displacer set needs "this committer recorded ≥1 foreign hit",
which `Collision` cannot express (net×net hits canonicalize `a < b`,
so the committer is not recoverable from the set). `own: NetId` is
already a `probe_collisions` parameter — the callsite knows the
committer; the probe just has to say whether it hit anything.

- `record_hits(...) -> bool`: returns `true` iff it encountered ≥1
  `Occupant::Net(m) | Occupant::Pin(m)` with `m != own.0` — i.e. it
  attempted ≥1 `out`/`out_pins` insert. Set a `saw` flag in the
  existing foreign-match arm; return it at the end. Demand
  accumulation is unchanged (still runs per foreign hit).
- `probe_collisions(...) -> bool`: ORs the four `record_hits`
  results (`Wire`, `Stub`, `ViaFp` per rect, `Rect`). Returns `true`
  iff `own` recorded ≥1 hit this call.

Callers that ignore the return (`record_hits` unit tests,
`probe_collisions` in `test_provisional_attach_records_collision`)
compile unchanged — `bool` is not `#[must_use]`. The commit-loop
callsite is the only consumer of the value.

Why a return value and not `prov.len()`/`prov_pins.len()` deltas:
deltas measure *new deduped tuples*, not hits — a committer whose
only hits duplicate collisions an earlier probe already inserted
would be missed. The `bool` is the literal "≥1 recorded hit" the
spec names and stays correct if `Collision` keys ever change.

## 4. Commit-loop insertion point

`route_prepared`, soft arm only (the hard arm never calls
`probe_collisions` — foreign hits block during search):

```rust
let mut prov: BTreeSet<Collision> = BTreeSet::new();
let mut prov_pins: BTreeSet<Collision> = BTreeSet::new();
// NEW — per-iteration displacer set (reset with prov/prov_pins).
let mut displacers: BTreeSet<NetId> = BTreeSet::new();
```

At the existing `probe_collisions` callsite (~L5398–5411):

```rust
if cfg.occ == OccMode::Enabled {
    if probe_collisions(
        &occ, vias, &topos[i].cover, &probes, join.nets[i].0,
        &mut prov, &mut prov_pins, &mut hits, &res_hist, &mut res_demand,
    ) {
        displacers.insert(join.nets[i].0);
    }
}
```

`displacers` collects under `OccMode::Enabled` regardless of
`cfg.ripup` — the insert is one `BTreeSet` op per *hitting*
committer (rare relative to commits), and collecting always keeps
the A/B surface honest (the set exists identically in both modes;
only `bad` construction reads it differently). Under `Disabled`
the callsite never runs, so `displacers` stays empty.

## 5. `bad` construction

Replace the both-parties block (~L5464–5483) with a mode branch.
`failed`, `res_hist.apply`, `iter_stats`, and the rip-up tail
(`unmark`/`routes[i] = None`/`hist[i] += 1`) are unchanged.

```rust
let mut next: BTreeSet<usize> = failed.iter().map(|(i, _)| *i).collect();
if displacer {
    // §2.4 option 2: re-queue only the committers that recorded a
    // hit. `prov_pins.a == own` already lands here — the directed
    // wire→pin re-queue is preserved by construction, no special
    // case needed. The foreign party is never inserted, so its
    // marks stay in `occ` (≥1 claimant per contested resource).
    for &net in &displacers {
        if let Some(&i) = net_idx.get(&net.0) {
            next.insert(i);
        }
    }
} else {
    for c in &prov {
        if let Some(&i) = net_idx.get(&c.a.0) { next.insert(i); }
        if let Some(&i) = net_idx.get(&c.b.0) { next.insert(i); }
    }
    for c in &prov_pins {
        if let Some(&i) = net_idx.get(&c.a.0) { next.insert(i); }
    }
}
bad = next.into_iter().collect();
```

Properties:

- **`prov_pins` needs no branch.** Its `a` is always `own`, so a
  wire→pin hit puts `own` in `displacers` — identical re-queue set
  to the old `c.a` insert. The pin's net `b` is still never
  re-queued (it is not a committer).
- **Determinism.** `displacers: BTreeSet<NetId>` → `next:
  BTreeSet<usize>` → `bad: Vec` sorted by `join.nets` index — the
  same ordered-commit stream as today for any thread count. The
  set's iteration order cannot leak into routing decisions.
- **`bad[i+1] ⊆ bad[i]` under `Displacer`.** `failed` and
  `displacers` are both subsets of the iteration's committers
  (`bad[i]`); no kept net can be pulled back in, so `iter_progress`
  is non-increasing — a measurable signature vs both-parties
  (whose foreign party may be a kept net outside `bad[i]`, letting
  `attempted` rise).
- **`OccMode::Disabled` byte-identity.** `probe_collisions` is never
  called → `prov`, `prov_pins`, `displacers` all empty → both
  branches degenerate to `failed`-only `bad`, exactly as today.
  Holds under every `RipupMode`.

## 6. What does NOT change

- `Collision` shape, `prov`/`prov_pins` contents, `iter_stats`
  (`prov_collisions = prov.len() + prov_pins.len()`), `res_demand`
  contents and `res_hist.apply` timing — the collision *record* is
  identical; only `bad` *consumption* differs.
- `route_one_net`, `edge_cost`, `hit_verdict`, `try_pin_paint`,
  attach/closure probes — the search side is untouched.
- Hard-iteration semantics (serial interleave, foreign hits block).
- `RouteDb`, `IterStat`, `route_digest` coverage — no new fields;
  the mode's effect is visible through `iter_stats`/`nets`/
  `unrouted` as usual.
- `MAX_ITERS`, `RES_HIST_*` constants, `OccMode`.

## 7. Edge cases named, not hidden

- **Kept-net collisions.** A committer hitting a *kept* net (not in
  `bad[i]`) records `prov`/`prov_pins` exactly as today; under
  `Displacer` only the committer re-queues, the kept net's marks
  stay — this is the stranded-victim mechanism, measured in
  `measurement.md`.
- **Multi-party pile-ups.** N nets colliding on one resource:
  commit order decides — the first stays, every later committer
  that records a hit re-queues. Deterministic but arbitrary
  (commit-order bias, e6 §2.4's named cost).
- **A committer hitting several foreign nets** lands in
  `displacers` once (`BTreeSet` dedup) — one re-queue, not N.
- **`ResHistOnly` at `res_hist_step = 0`** resolves to
  `BothParties` — the shipped default route cannot move even if the
  default mode were flipped to `ResHistOnly` later.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (all mechanism changes — landed at `5c65084`)
- `kurena/tasks/drt-displacer-ripup/design/model.md` (this file)
