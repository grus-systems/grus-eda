# drt-neg-wave-frontier-clean — Model

Phase A adds observational records that reconstruct the
**wave-settled / graph-seen partition** at each wave death.
Nothing on the routing path reads them. Phase B is
measurement-gated — see `decision.md`.

## 1. The partition the postmortem never computed

At a wave death (`extend_once → None`), three node sets matter:

- `T` = `run.tree_nodes` — committed tree (in `in_tree`).
- `R` = `{ v : run.dstamp[v] == run.stamp }` — nodes the final
  `extend_once` round seeded or relaxed. For the `Exhausted`
  outcome (PQ drained) `R` is exactly the wave-settled set:
  every node the weighted wave reached before dying. `T ⊆ R`.
- `seen` = occupancy-blind BFS from `T` over `adj.adj_to`
  (existing postmortem, ~4851) — the tree's whole graph
  component.

`seen = R ∪ U` where `U = seen \ R` is the **unreached
pocket**: graph-reachable but wave-unreachable. By
construction every arc `R → U` priced `None` during the
failing round — a `Some` would have relaxed the target into
`R` (`nd < cur = u32::MAX` always holds for unreached
targets; surcharge adds cost, never blocks; `hop` only
orders). This is the wave's true frontier, and it is **not**
what `WavePinDiag.arcs_*` measures.

`WavePinDiag`'s scan walks arcs **out of the pin's attach
nodes** to `seen` targets. A failed pin's attach nodes are
never in `R` (a reached attach node would have been popped
and `member_pin`-matched → `found`; absorb_taps would have
connected an `in_tree` one). They lie in `U` (or outside
`seen` → `attach_unseen`). If an unreached attach node were
adjacent to `R`, the symmetric `edge_cost` would price that
arc `None` and the postmortem would count `arcs_blocked`.
Hence `arcs_blocked == 0` ⇒ no attach node touches `R` ⇒ the
pin sits ≥1 unreached hop behind the frontier. **The wall
that killed the wave is upstream of the attach set.**

`hop[]` cannot be the cause for these pins: `hop` is finite
on the whole `seen` component whenever any unconnected
attachable pin's attach node lies in it (BFS over symmetric
adjacency), and `frontier_clean` pins guarantee exactly
that. `u32::MAX`-hop nodes are outside `seen` or outside every
remaining target's component — irrelevant to this bucket.

Budget/cap/round-limit are excluded **by construction**:
`extend_once` has no pop/node/round bound; it returns `None`
only on PQ drain (`found?`) or the parent-chain guard. Phase
A still records the counters so the claim is evidenced, not
asserted.

## 2. Phase A record 1 — `RoundDiag` (per `extend_once`)

`NetRun` gains a private `last_round: RoundDiag` field
(`Clone, Copy`). `extend_once` writes it on **every** return
path; `route_one_net` reads it only on the `None` branch.
**Signature unchanged** — the ~12 unit-test call sites and
`route_one_net`'s call are untouched.

```rust
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RoundOutcome { Connected, Exhausted, BacktrackOverflow }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct RoundDiag {
    outcome: RoundOutcome,
    pops: u64,          // PQ pops (incl. stale)
    stale: u64,         // stale-skipped pops
    settled: u64,       // non-stale pops processed
    cost_calls: u64,    // edge_cost invocations (memo hit+miss)
    cost_blocked: u64,  // edge_cost → None
    cost_clean: u64,    // edge_cost → Some
    relaxed: u64,       // nd < cur pushes
    skipped_tree: u64,  // arcs skipped on in_tree target
    seed_nodes: u64,    // tree_nodes.len() at round start
    pq_remaining: u32,  // pq.len() when the round ended
    found_node: u32,    // BacktrackOverflow / Connected target
    found_pin: u32,
    backtrack_steps: u32,
}
```

`extend_once` accumulates the counters in the existing PQ
loop (locals `pops`/`cost_calls` already exist; add
`stale`/`settled`/`cost_blocked`/`cost_clean`/`relaxed`/
`skipped_tree`). After the loop, before `found?`, snapshot
`pq_remaining = pq.len()` and `seed_nodes`. Three exits:

- PQ drained, `found == None` → `outcome = Exhausted`,
  `pq_remaining == 0` (assert), return `None`.
- `found = Some`, backtrack reaches `in_tree` →
  `outcome = Connected`, return `Some(pi)` (counters kept for
  completeness; not consumed).
- `found = Some`, backtrack guard exhausts →
  `outcome = BacktrackOverflow`, `backtrack_steps =
  g.nodes.len()`, return `None` — **tree may have grown**
  (partial path committed to `in_tree`/`tree_nodes` before the
  guard tripped); the postmortem must not treat `R` as a
  settled frontier. Expected count 0; nonzero is the "other"
  mechanism and a named anomaly.

`NetRun::new` initializes `last_round: RoundDiag::default()`.

## 3. Phase A record 2 — `WaveDeath` (per failed net)

`UnroutedNet` gains `pub wave_death: Option<WaveDeath>` after
`wave_pins`. `Some` iff the wave-death postmortem ran (⇔
`!wave_pins.is_empty()`); `None` on every non-wave-death
failure path (empty region, no attachable, post-loop
unconnected, `stub_blocked`).

```rust
#[derive(Clone, Debug, PartialEq)]   // matches UnroutedNet's derives
pub struct WaveDeath {
    pub kind: WaveDeathKind,        // Exhausted | BacktrackOverflow
    // — live-wave counters (copied from RoundDiag) —
    pub pq_pops: u64,
    pub stale_pops: u64,
    pub settled: u64,
    pub cost_calls: u64,
    pub cost_blocked: u64,
    pub cost_clean: u64,
    pub relaxed: u64,
    pub seed_nodes: u64,
    pub pq_remaining: u32,
    pub found_node: u32,            // BacktrackOverflow only
    pub found_pin: u32,
    pub backtrack_steps: u32,
    // — death-time partition (Exhausted only; 0/MAX otherwise) —
    pub reached_nodes: u32,         // |R| = dstamp==stamp count
    pub seen_nodes: u32,            // |seen|
    pub unreached_seen: u32,        // |U| = seen \ R
    pub boundary_nodes: u32,        // U nodes adjacent to R
    // — per-pocket wall census (Exhausted only) —
    pub pocket_walls: Vec<PocketWall>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveDeathKind { Exhausted, BacktrackOverflow }

#[derive(Clone, Debug, PartialEq)]
pub struct PocketWall {
    pub component: u32,     // U-component id (BFS order)
    pub attach_pins: u32,   // distinct failed pins touching it
    pub boundary_nodes: u32,
    pub arcs_eval: u32,     // boundary arcs edge_cost'd (capped)
    pub arcs_blocked: u32,
    pub truncated: bool,    // arc cap hit — wall may be deeper
    pub wall: Option<WaveBlocker>, // first qualifying hit, adj order
}
```

`fail(...)` gains a fifth parameter `wave_death:
Option<WaveDeath>`; the wave-death site passes `Some`, the
other `fail(` sites and the `stub_blocked` ctor pass `None`.
`net_outcome_bytes`/`unrouted_bytes` add `wave_death` vec
bytes honestly.

`route_digest` does **not** hash `wave_death` (same exclusion
as `blockers`/`wave_pins`) — evidence, not route output.

## 4. The `Exhausted` partition (computed once per death)

Inside the existing `if extend_once(...).is_none()` block,
after the `seen` BFS (~4864) and only when
`run.last_round.outcome == Exhausted`:

- `reached(v) := run.dstamp[v] == run.stamp` — closure over
  existing arrays, no copy. `T ⊆ R ⊆ seen` (assert
  `reached ⇒ seen` while counting; a violation is a named
  anomaly, not a panic).
- `in_u(v) := seen[v] && !reached(v)`.
- **Component labelling**: BFS over the `in_u`-induced
  subgraph (`adj.adj_to` filtered to `in_u` targets), node-id
  order → `comp[v]`, components numbered in first-touch
  order. Every `in_u` node belongs to a component that
  contains ≥1 boundary node (the last `R→U` crossing on any
  tree path) — assert `pocket_dist` finite for all `in_u`.
- **Boundary + `pocket_dist`**: a `in_u` node is *boundary*
  iff it has an arc to a `reached` node (`pocket_dist = 0`).
  Multi-source BFS from all boundary nodes over `in_u` arcs
  assigns `pocket_dist[v]` = min `in_u`-internal arcs to the
  nearest boundary node. Boundary nodes collected per comp
  (`BTreeMap<comp, Vec<u32>>`, node-id order) for the wall
  scan.
- `unreached_seen`, `boundary_nodes`, `reached_nodes`,
  `seen_nodes` counts fold into `WaveDeath`.

Cost: two BFS passes over `U` arcs per wave death — same
order as the existing `seen` BFS, no occupancy scans.

For `BacktrackOverflow`: skip the partition (`reached_nodes`
still counted for the record; `unreached_seen`/`boundary`/
`pocket_walls` stay 0/empty; per-pin pocket fields stay
`MAX`), because `R` is a mid-search touched set, not a
frontier.

## 5. Phase A record 3 — `WavePinDiag` extension

`WavePinDiag` stays `Copy`; gains five `u32` fields
(+20 B/pin, ~2k pins ⇒ ~40 KB):

```rust
pub attach_reached: u32,  // attach nodes in R (dstamp==stamp)
pub attach_unreached: u32,// attach nodes in U (seen \ R)
pub attach_frontier: u32, // unreached attach nodes with pocket_dist==0
pub wall_hops: u32,       // min (pocket_dist+1) over unreached attach nodes; MAX if none
pub pocket: u32,          // comp of the argmin node; MAX if none
```

Computed in a **pre-pass** over `topo.attach[pi]` before the
existing `'nodes` scan — complete (not prefix-truncated)
because they classify reachability, not scan examination:

- `attach_reached`/`attach_unreached` partition the pin's
  attach nodes by `reached`/`seen`. Invariant:
  `attach_reached + attach_unreached ==` complete seen count
  (may exceed examined `attach_seen` on attributed pins —
  documented; `attach_seen` keeps its examined-prefix
  semantics for the existing buckets).
- `attach_frontier` counts unreached attach nodes with
  `pocket_dist == 0` (adjacent to `R`). Expected **0** on
  every `frontier_clean` pin; >0 ⇒ the postmortem's own scan
  should have priced that arc `None` — a semantic anomaly.
- `wall_hops` = min over unreached attach nodes of
  `pocket_dist[v] + 1` — the number of arcs from the attach
  node to the wave frontier `R`. Today's `frontier_clean`
  population (old bucket: `arcs_eval > 0 && arcs_blocked ==
  0`, i.e. what becomes `pocket_clean` after §8) ⇒
  `wall_hops ≥ 2` (the pin is pocket-interior). `wall_hops ==
  1` ⇒ some unreached attach node sits on the frontier ⇒ its
  arc to `R` is a `seen→seen` arc the scan must have priced
  `None` ⇒ `arcs_blocked > 0` ⇒ not clean. Assertable.
- `pocket` = `comp[v]` of the node achieving `wall_hops`
  (ties → first in `ids` order — deterministic).

Expected values on today's `frontier_clean` population
(→ `pocket_clean` bucket): `attach_reached == 0`,
`attach_unreached == attach_seen`, `attach_frontier == 0`,
`2 ≤ wall_hops ≤ pocket diameter`, `pocket != MAX`.

## 6. `PocketWall` census (bounded)

After the per-pin loop, for each `comp` touched by ≥1 failed
pin (`pocket_pins: BTreeMap<comp, BTreeSet<pi>>` filled during
the pre-pass — `attach_pins = set.len()`):

- Scan the comp's boundary nodes (node-id order) and their
  arcs to `reached` targets (`adj` order). Each arc is the
  reverse of a wave-frontier arc (`edge_cost` is
  direction-independent — same `eidx`, same verdict).
- `edge_cost` until the first `None` with a qualifying hit
  (same predicate as the existing postmortem: `Obs`, foreign
  `ObsPin`, or `hard`-mode foreign `Net`/`Pin`) → record
  `wall: Some(WaveBlocker)`; `None`-without-qualifying-hit
  continues; cap `arcs_eval` per comp (constant, e.g. 4096)
  with `truncated = true` — the wall exists regardless; the
  cap only bounds owner-attribution cost on pathological
  pockets.
- `PocketWall`s emit in `component` order (`BTreeMap`).

This names **what** walls the pocket for the pins behind it —
the evidence Phase B's rip-up-attribution branch needs, and
the overlap check against the existing ext/attach owner
universe (`decision.md` C2).

## 7. Phase A record 4 — `IterStat.wave` (per iteration)

`IterStat` gains `pub wave: WaveIterStat` (`Copy`):

```rust
pub struct WaveIterStat {
    pub deaths: u32,              // failed attempts w/ wave_death
    pub exhausted: u32,           // kind == Exhausted
    pub backtrack: u32,           // kind == BacktrackOverflow
    pub nopath_pins: u32,         // Σ wave_pins.len()
    pub attach_frontier_pins: u32,// pins with attach_frontier > 0
    pub pocket_pins: u32,         // arcs_eval>0 && arcs_blocked==0
                                  //   && attach_frontier==0 && wall_hops>=2
    pub frontier_true_pins: u32,  // arcs_eval>0 && arcs_blocked==0
                                  //   && attach_frontier>0
    pub reached_attach_pins: u32, // attach_reached > 0
}
```

Accumulated in both commit arms' `NetOutcome::Failed` branch
from `unrouted.wave_death`/`wave_pins` (fields already on the
record — no recompute), pushed into `iter_stats` at ~8366.
`route_digest` hashes only `attempted`/`routed`/
`prov_collisions` — `wave` is excluded (evidence, like
`blockers`); `IterStat` `PartialEq` covers it, so
`test_route_digest_covers_iter_stats` and the
Absolute/RelativeMin `iter_stats` equality asserts keep their
meaning (deterministic construction must hold).

This is the **per-iteration** half of the acceptance: every
rip-up iteration's wave deaths are counted by outcome and
pin class, not just the final hard iteration's `unrouted`.

## 8. Bucket taxonomy (test-side, 8 buckets)

`WP_BUCKETS` grows from 5 to 8; `wave_pin_bucket`
reclassifies using the new fields. Order matters — anomaly
buckets precede the clean/blocked split so a reached attach
node is never hidden inside `no_frontier_arc`:

| # | bucket | condition | meaning |
|---|---|---|---|
| 0 | `attributed` | `attributed` | has a `blockers` record (unchanged) |
| 1 | `attach_unseen` | `!attr && attach_seen == 0` | whole attach set outside `seen` (unchanged) |
| 2 | `reached_attach` | `!attr && attach_reached > 0` | wave reached an attach node yet pin stayed `NoPath` — member-CSR/target-check anomaly; expected 0 |
| 3 | `no_frontier_arc` | `!attr && attach_reached == 0 && arcs_eval == 0` | seen attach nodes, no seen-seen arc (unchanged modulo the `attach_reached` guard) |
| 4 | `frontier_clean` | `!attr && arcs_eval > 0 && arcs_blocked == 0 && attach_frontier > 0` | **redefined**: attach node on the wave frontier, all examined arcs clean — the wave *should* have expanded; expected ≈0, nonzero is a semantic bug |
| 5 | `pocket_clean` | `!attr && arcs_eval > 0 && arcs_blocked == 0 && attach_frontier == 0 && wall_hops >= 2` | **new**: the 288/344 population — attach set strictly inside an unreached pocket; wall is `wall_hops` arcs upstream |
| 6 | `blocked_nohit` | `!attr && arcs_blocked > 0` | blocked arcs, no qualifying hit (unchanged) |
| 7 | `other_clean` | remaining `!attr && arcs_eval > 0 && arcs_blocked == 0` | catch-all — e.g. `attach_frontier == 0 && wall_hops <= 1`/`MAX` (`BacktrackOverflow` deaths, or a partition-model violation); expected 0 on `Exhausted` deaths, nonzero is a named anomaly |

Before/after evidence: pre-change `WX| bucket
frontier_clean=288`; post-change the same pins must appear
under `pocket_clean` and `frontier_clean` must collapse to
its anomaly residue (~0). That *is* the census-correction
deliverable.

## 9. Invariants (assertable)

- `u.wave_death.is_some() == !u.wave_pins.is_empty()`;
  `wave_death.kind == Exhausted` on all measured legs
  (`backtrack == 0` expected — nonzero is the "other"
  mechanism).
- `wave_death.pq_remaining == 0` on `Exhausted`;
  `settled == reached_nodes`; `cost_blocked ≥` live frontier
  blocks; `reached ⇒ seen`.
- Per pin: `attach_reached == 0` on every `NoPath` pin
  (else `reached_attach` anomaly); `attach_frontier > 0 ⇒
  arcs_blocked > 0` (frontier adjacency is a blocked
  `seen→seen` arc); `pocket_clean`-bucket pins have
  `wall_hops ≥ 2` and `pocket != MAX`; redefined
  `frontier_clean`-bucket pins have `wall_hops == 1`
  (by construction — `attach_frontier > 0` ⇒ some unreached
  attach node has `pocket_dist == 0`).
- `unreached_seen > 0` on every `Exhausted` death with
  `NoPath` pins (else the wave reached the whole component
  yet missed every attach node — member-CSR bug).
- `route_digest`/DEF xxh3/`unrouted_blockers` byte-identical
  in Phase A; `BothParties` literals unmoved.

## 10. Alternatives weighed

| alternative | verdict |
|---|---|
| Change `extend_once` to return a richer outcome struct | rejected — ~12 test call sites + `route_one_net` for state `NetRun` already owns; `last_round` field is signature-free and equally deterministic |
| Record only net-level aggregates (no per-pin fields) | rejected — the acceptance demands per-pin evidence; the pin fields are what re-bucket `frontier_clean` |
| Re-price **all** `R→U` boundary arcs for blocker kinds | rejected — frontier size × 790 nets is unbounded occupancy-scan cost; the per-comp first-hit scan with an arc cap bounds it and still names owners |
| Extend the postmortem scan horizon multi-hop per pin | rejected — exponential pocket exploration per pin; the `U`-component partition computes the same wall once per net |
| Store pocket walls inside `blockers`/`wave_pins` | rejected — `blockers` pairing semantics (`len == #NoPath`) and `wave_pins` Copy-ness must stay intact; `wave_death` is a parallel net-level record |
| Hash `wave_death`/`IterStat.wave` into `route_digest` | rejected — evidence records, not route output; hashing them would break the Phase-A "nothing moves" proof for zero decision value |
| Per-iteration full pin histograms in `IterStat` | rejected — `WaveIterStat` keeps only outcome/pin-class counts; per-pin detail stays on the final `unrouted` where the census joins it |
