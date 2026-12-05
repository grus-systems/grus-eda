# drt-neg-wave-residual — Model

Phase A adds two observational record sets. Neither is read by
any routing decision; both are written from state the router
already has, in deterministic order. Phase B is measurement-
gated — see `decision.md`.

## 1. What the extension window does today

Inside `route_prepared`'s rip-up loop, the first `hard`
iteration (`it == cap`, ~7546) ends by writing `unrouted`
(~8231) and then — only when `!attach_ext_done && displacer`
(~8287) — building the extension input:

- **attach side** (~8289–8297): refused pins of *this* hard
  iteration whose `AttachPinRecord.hard` holds, unioning
  `attach_census.blockers[pin]` owner `NetId`s resolved via
  `net_idx`.
- **wave side** (~8302–8312): every kind-2 (`Net`) `WaveBlocker`
  owner in *this* iteration's `unrouted[*].blockers` — paired
  or not, the net-level record is the input.

`ext.retain(|&i| routes[i].is_some())` (~8317) keeps only
committed routes; on non-empty the arm latches
`attach_ext_done`, extends `cap` by `ATTACH_EXT_SOFT_ITERS + 1`
(= 3 soft + 1 new hard), clears `unrouted`, and re-queues
`failed_idx ∪ ext` — unmarking `marks[i]`, `routes[i] = None`,
`hist[i] += 1` (~8329–8340). The window is iterations
`fired_iter+1 ..= fired_iter+4`; the last is hard and rewrites
`unrouted`. `attach_ext_done` latches forever — **one window
per run, displacer postures only**.

What is *not* recorded anywhere today:

- whether an ext owner's route changed during the window
  (its `routes[i]` is simply overwritten on recommit);
- which window iteration each owner last committed on;
- whether a surviving wall owner was in the ext input at all,
  or committed fresh during the window, or stood untouched;
- why individual `NoPath` pins produced zero `blockers`
  records (the postmortem keeps no per-pin trace).

## 2. Phase A record 1 — `wave_pins` (the unpaired-gap layer)

### Shape

```rust
/// Per-`NoPath`-pin wave-death attribution detail
/// (`drt-neg-wave-residual` Phase A): why a failed pin did or
/// did not produce a `blockers` record. `wave_pins[k]`
/// describes the k-th `FailKind::NoPath` entry of `failed` —
/// populated only by the wave-death postmortem, so
/// `wave_pins.len() == 0 || wave_pins.len() == #NoPath(u)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WavePinDiag {
    /// The pin this record describes — `g.pin_nodes[pi].0`.
    /// Alignment is by `NoPath`-subsequence order; the field
    /// makes misalignment assertable.
    pub pin: PinId,
    /// `topo.attach[pin]`'s candidate-node count.
    pub attach_nodes: u32,
    /// Of those, nodes `v` with `seen[v]` — inside the tree's
    /// occupancy-blind graph pocket at death. For attributed
    /// pins this counts only the examined prefix (the scan
    /// `break`s on first hit).
    pub attach_seen: u32,
    /// Arcs `(v→to)` whose `edge_cost` was invoked
    /// (`seen[v] && seen[to]`). Prefix-truncated for
    /// attributed pins, complete for unattributed ones.
    pub arcs_eval: u32,
    /// Of `arcs_eval`, arcs `edge_cost` priced `None`.
    pub arcs_blocked: u32,
    /// A qualifying `WaveBlocker` hit was found — this pin
    /// contributed a `blockers` record. Count of `true` equals
    /// `blockers.len()`; probe `paired` holds iff all are true.
    pub attributed: bool,
}
```

`UnroutedNet` gains `pub wave_pins: Vec<WavePinDiag>` beside
`blockers` (~261). The postmortem loop (~4787–4875) builds one
diag per iterated pin — the iterated set is *exactly*
`!connected[pi] && topo.attachable[pi]`, i.e. the attempt's
`NoPath` pins in `pin_nodes` order, matching the `NoPath`
subsequence of `ordered_failed` (~4534).

### Counter semantics — "examined", not "total"

The existing loop `continue`s/`break 'nodes` early; counters
increment where the work happens:

- `attach_seen += 1` after the `seen[v]` check passes, inside
  `'nodes` — so for an attributed pin it counts seen attach
  nodes only up to and including the hit node.
- `arcs_eval += 1` immediately before the `edge_cost` call
  (after `seen[to]` passes).
- `arcs_blocked += 1` when `edge_cost` returns `None`.
- `attributed = true` where `blockers.push` runs, then
  `break 'nodes` as today.

Unattributed pins run the scan to completion, so their
counters are complete; attributed pins carry the prefix that
produced their record. This is deliberate — the counters
answer "what did the postmortem look at", and the pins that
matter for the gap are precisely the unattributed ones.

### `fail()` signature

`fail(connected, failed, blockers)` (~4499) gains a fourth
parameter `wave_pins: Vec<WavePinDiag>`; `UnroutedNet` literal
inside gains the field. Call sites: the wave-death site
(~4879) passes the real vec; the other four `fail(` sites
(~4516, ~4553, ~4578, ~4892) pass `Vec::new()`; the
`stub_blocked` constructor (~5152–5163) adds
`wave_pins: Vec::new()` (its pins are all flipped to
`Unattachable` — no `NoPath` pins exist there by
construction).

### Invariants (assertable in tests)

- `u.wave_pins.is_empty() || u.wave_pins.len() ==
  u.failed.iter().filter(|(_, k)| *k == NoPath).count()`.
- `u.wave_pins[k].pin ==` the k-th `NoPath` pin of `u.failed`.
- `u.wave_pins.iter().filter(|d| d.attributed).count() ==
  u.blockers.len()`.
- `attributed ⇒ attach_seen ≥ 1 && arcs_eval ≥ 1 &&
  arcs_blocked ≥ 1` (the hit required a seen node, an
  evaluated blocked arc, and a qualifying occupant).
- Non-wave-death failures (empty region ~4516, no attachable
  ~4553, post-loop unconnected ~4892, `stub_blocked` ~5152)
  have `wave_pins` empty — and `nopath == 0` on all but the
  defensive ~4516/~4578 sites, which the empty-vec disjunct
  covers.

### Bucket taxonomy (derived test-side, not stored)

For each `WavePinDiag`, exactly one of:

| bucket | condition | meaning |
|---|---|---|
| `Attributed` | `attributed` | has a `blockers` record — contributes to `paired` |
| `AttachUnseen` | `!attributed && attach_seen == 0` | every attach node outside the tree's graph pocket — the wall is upstream of the pin's whole attach region; no arc exists to attribute |
| `NoFrontierArc` | `!attributed && attach_seen > 0 && arcs_eval == 0` | seen attach nodes but none has an arc to another seen node — seen-islands, wall not adjacent |
| `FrontierClean` | `!attributed && arcs_eval > 0 && arcs_blocked == 0` | every examined frontier arc prices clean — the death wall is ≥2 hops from the pin's attach set, beyond the postmortem's 1-hop horizon |
| `BlockedNoHit` | `!attributed && arcs_blocked > 0` | blocked arcs existed but no qualifying hit — expected ≈0 (only the defensive `pair.default == None` path or own-mark-only hits); nonzero is a named anomaly |

`AttachUnseen` also covers `attach_nodes == 0` (pin with no
attach candidates at all — expected rare/impossible for
`attachable` pins; the census may sub-split on
`attach_nodes`).

## 3. Phase A record 2 — `BlockerExtReport` (the window layer)

### Shape

```rust
/// One-shot blocker rip-up extension outcome
/// (`drt-neg-wave-residual` Phase A): per re-queued owner net,
/// whether its committed route changed during the window, plus
/// the surviving wave-wall census. Written once at rip-up-loop
/// exit, before the min-area patch — observational only, never
/// read by a routing decision, never hashed into
/// `route_digest`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BlockerExtReport {
    /// Rip-up iteration (1-based `it`) the extension fired on —
    /// the hard iteration whose failure census fed `ext`.
    pub fired_iter: u32,
    /// Soft iterations granted — `ATTACH_EXT_SOFT_ITERS`.
    pub soft_iters: u32,
    /// Per re-queued owner, `ext` (BTreeSet → join-index)
    /// order — deterministic.
    pub owners: Vec<ExtOwnerOutcome>,
    /// Kind-2 (`Net`) owners named by the FINAL unrouted
    /// iteration's blocker records, classified against the
    /// window — `NetId`-keyed, deduplicated (one class per
    /// owner; pin/net multiplicity stays with the records).
    pub surviving_walls: BTreeMap<NetId, WallClass>,
}

/// One extension-input owner net's window outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtOwnerOutcome {
    /// Owner net — `join.nets[i].0` for re-queued index `i`.
    pub net: NetId,
    /// Named by the attach-census refused-pin blocker union.
    pub attach_src: bool,
    /// Named by a wave-death kind-2 (`Net`-owner) record.
    pub wave_src: bool,
    /// `xxh3_64` of the committed `NetRoute` at fire time —
    /// the wall as the failed nets saw it (`0` impossible:
    /// `ext.retain` kept only committed routes).
    pub pre_hash: u64,
    /// Rip-up iteration of the net's last commit before loop
    /// exit; for `FailedReroute` this predates the window.
    pub commit_iter: u32,
    /// Window outcome.
    pub outcome: ExtOutcome,
}

/// How an ext owner's committed route fared across the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtOutcome {
    /// Final committed route's hash differs from fire-time —
    /// the wall moved.
    Moved,
    /// Final route hash equals fire-time — the wall stood
    /// despite the rip-up. (A move-and-return within the
    /// 4-iteration window is indistinguishable — documented
    /// limitation, bounded by the window size.)
    Recommitted,
    /// `routes[i]` is `None` at loop exit — the owner itself
    /// failed to re-route and now sits in `unrouted`.
    FailedReroute,
}

/// How a surviving kind-2 wall owner's standing route relates
/// to the extension window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WallClass {
    /// Ext input; outcome `Moved`.
    ExtMoved,
    /// Ext input; outcome `Recommitted`.
    ExtRecommitted,
    /// Ext input; outcome `FailedReroute` — defensive: a failed
    /// owner holds no marks and cannot wall anything.
    ExtFailed,
    /// Not ext input; committed during the window
    /// (`last_commit > fired_iter`) and its route differs from
    /// fire-time — a wall that formed or moved during
    /// negotiation.
    WindowNew,
    /// Not ext input; ripped during the window but recommitted
    /// the identical route — displaced, yet the wall stood.
    WindowRecommit,
    /// Not ext input; `last_commit <= fired_iter` — untouched
    /// since before the window; its `NetRoute` is literally the
    /// same object, so the wall never moved.
    Standing,
}
```

`RouteDb` gains `pub blocker_ext: Option<BlockerExtReport>`
(~918) — `None` whenever the extension never fired
(non-displacer postures, or an empty ext input), which makes
"extension fired" itself assertable.

### Transient state inside `route_prepared`

Three locals, declared beside `attach_ext_done` (~7526):

```rust
// `drt-neg-wave-residual` Phase A — write-only census state.
let mut last_commit = vec![0u32; n];       // per-net last commit iter
let mut ext_fire: Option<ExtFire> = None;  // set inside the ext arm
```

```rust
struct ExtFire {
    iter: u32,                    // `it` at fire
    owners: BTreeSet<usize>,      // post-retain ext (join idx)
    attach: BTreeSet<usize>,      // pre-extend attach-only set
    wave: BTreeSet<usize>,        // wave-side set (pre-union)
    pre_hash: Vec<u64>,           // per-net route hash at fire (0 = unrouted)
}
```

- `last_commit[i] = it;` at both commit sites (~7721, ~8025),
  right after `routes[i] = Some(route)`. One `u32` store per
  commit — never read by a decision.
- Inside the `!ext.is_empty()` arm (~8318), **before**
  `unrouted.clear()`: `attach` = clone of `ext` taken *before*
  `ext.extend(wave)` (~8314) — i.e. move the clone to just
  after the attach loop / before the wave union; `wave` is
  already a separate set; `owners` = `ext.clone()` after
  `retain`; `pre_hash` = one pass over `routes` hashing every
  `Some` (`net_route_hash`, §4) — ~15k hashes once per run,
  negligible vs a 20-minute route.

### Exit-time classification (before the min-area patch)

Insert between the timing block (~8486) and the patch comment
(~8488) — **must precede `patch_net_min_area`** (~8513), which
mutates `route.wires`; hashes are pre-patch route identity.

```rust
let blocker_ext = ext_fire.map(|f| {
    // owners: per ext member, outcome + commit_iter
    // surviving_walls: join final unrouted kind-2 owners
    //   against ext outcomes / last_commit / pre_hash
    BlockerExtReport { .. }
});
```

Owner classification for ext member `i`:

- `routes[i].is_none()` → `FailedReroute`
- else `net_route_hash(routes[i]) == f.pre_hash[i]` →
  `Recommitted`, else `Moved`; `commit_iter = last_commit[i]`.

Surviving-wall classification for each kind-2 owner `NetId` in
`unrouted[*].blockers` (final records only — they are the walls
that actually killed the last hard iteration), resolved to
join index via `net_idx`:

- `i ∈ ext owners` → `WallClass` from its `ExtOutcome`
  (`FailedReroute` → `ExtFailed`, unreachable-but-total).
- `i ∉ ext`:
  - `last_commit[i] <= f.iter` → `Standing` — committed at or
    before the fire iteration and never re-committed since;
    `routes[i]` is the same `NetRoute` object, provably
    identical (`debug_assert` the hash equality — free
    invariant check).
  - `last_commit[i] > f.iter` → committed during the window;
    compare `net_route_hash(routes[i])` vs `f.pre_hash[i]`:
    equal → `WindowRecommit` (ripped as displacer/failed party,
    chose the same route — wall stood anyway); differ (or
    `pre_hash[i] == 0`, was unrouted at fire) → `WindowNew`.
  - `routes[i].is_none()` → skip (a non-committed net holds no
    marks; cannot be a kind-2 owner — unreachable, kept total).

`surviving_walls` is `BTreeMap<NetId, WallClass>` — `entry().
or_insert()`; the class is a pure function of the owner so
re-visits agree (`debug_assert` on mismatch).

Kind-3 (`Pin`) owners are excluded — fixed premarks cannot
move; they are structurally `Standing` and would only pad the
census (the ext input makes the same kind-2-only cut).

### Why this answers "did the walls move"

- `owners` gives the **input side**: of the ~832 nets the
  window re-queued, how many moved / recommitted / failed —
  and `commit_iter` shows whether movers needed all 4 window
  iterations or landed early.
- `surviving_walls` gives the **output side**: of the kind-2
  owners still walling unrouted pins at exit, how many were
  ext inputs that recommitted (wall stood despite rip-up),
  ext inputs that moved (wall relocated — possibly onto new
  victims), fresh window walls, or untouched standing walls.
- The test-side census joins both against probe causes
  (paired `neg_wave` pins' `wave_evidence.owner`, unpaired
  nets' net-level owner sets) → the acceptance's
  moved/recommitted/failed split *and* the residual's wall
  composition.

## 4. Route identity — `net_route_hash`

Route-identity compare needs a hash of the committed
`NetRoute`. Rather than a second encoding, extract the
per-net block of `route_digest` (~8767–8799: `net`, `wires`,
`vias`, `fills`, `connected`, `projected`) into a shared
helper:

```rust
fn put_net_route(buf: &mut Vec<u8>, r: &NetRoute);
fn net_route_hash(r: &NetRoute) -> u64 {
    let mut buf = Vec::new();
    put_net_route(&mut buf, r);
    xxh3_64(&buf)
}
```

`route_digest` calls `put_net_route` per net — **byte-identical
digest output** (same field order, same `to_le_bytes`), and
hash/digest can never drift. Hash covers geometry +
connectivity + projected pins + fills — the same notion of
"route" the digest uses. xxh3-64 collision across ~1k compared
routes is negligible; a false `Recommitted` would mislabel a
census bucket, never corrupt routing — documented, accepted.

`wave_pins`/`blockers`/`blocker_ext` are **not** added to
`route_digest` — they are evidence records, not route output
(same exclusion `blockers` already has); this is what makes
Phase A digest-invariant by construction.

## 5. Memory/cost accounting

- `last_commit`: `n × u32` (~80 KB on picorv32) — one store
  per commit.
- `pre_hash`: computed only when the extension fires (once per
  run max); `n × u64` transient inside `ExtFire`.
- `wave_pins`: ≤ #NoPath pins per failed net (~2,674 records ×
  ~28 B on picorv32 s4) — `unrouted_bytes` and
  `net_outcome_bytes` gain `vec_bytes(&x.wave_pins)` with
  honest comments.
- `blocker_ext`: ~1k owner records + ≤ ~1k wall entries —
  below the `drt: mem` census granularity; noted, not
  estimated.
- Postmortem counters: increments on a path that already calls
  `edge_cost` per arc — no new scans.

## 6. Alternatives weighed

| alternative | verdict |
|---|---|
| Clone each ext owner's `NetRoute` at fire for exact `PartialEq` compare | rejected — ~800 routes × KBs each transient for a census; xxh3-64 over the digest encoding is the codebase's existing identity notion and collision risk is negligible for a label, not a gate |
| Per-iteration owner outcome tracking (which window iter each owner committed/failed on) | partially adopted — `commit_iter` records the *last* commit iter; full per-iter history rejected as O(owners × iters) for no extra decision value |
| Store `wave_pins` diagnostics aggregated per net (bucket counts only) | rejected — loses the per-pin × probe-cause join the unpaired-gap answer needs; per-pin vec is ~64 KB |
| Compute surviving-wall classes test-side from `owners` + a new `RouteDb` commit-iter map | rejected — would need per-net commit iters for *all* nets serialized into `RouteDb` (~15k entries); classifying inside `route_prepared` keeps the public surface to one small report |
| Extend the postmortem horizon (multi-hop wall search) to attribute `FrontierClean`/`AttachUnseen` pins | deferred — that is a *probe/evidence* change, not a routing fix; if the census shows these buckets dominate `neg_wave`, it becomes a named follow-up, not this ticket's Phase B |
| Record `wave_pins` inside `blockers` (widen `WaveBlocker` with a "no hit" variant) | rejected — `blockers`' pairing semantics (`len == #NoPath` ⇔ all attributed) must stay intact; a parallel vec preserves it exactly |

## 7. Invariants the design must preserve

- `route_digest` and DEF xxh3 **do not move** in Phase A —
  the records are excluded from the digest and no decision
  reads them; every existing literal holds (Step-3 gate).
- `unrouted_blockers` CLI line and JSON field byte-identical
  (aggregate `(layer, kind)` only — `wave_pins` is not
  printed).
- Probe pairing rule and all `RootCause` class counts
  preserved — `wave_pins` is additive; classification reads
  `blockers` exactly as before.
- `AttachCensus` semantics untouched.
- Determinism: `wave_pins` derives from the serial hard arm's
  deterministic scan; `blocker_ext` from `BTreeSet`/`BTreeMap`
  order and hash equality — `RouteDb` `PartialEq` (which now
  covers the new fields) still holds across repeat runs.
- `BothParties`: `displacer == false` → extension never fires
  → `blocker_ext == None`; `wave_pins` populates on wave
  deaths regardless of posture but is write-only → routes
  byte-identical.
- Phase-A counters are observational-only: no routing
  decision, price, or ordering reads `wave_pins`,
  `last_commit`, `pre_hash`, or `blocker_ext`.
