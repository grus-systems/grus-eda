# drt-neg-wave-frontier-clean — Overview

> Attribution ticket: **Phase A is output-invariant by
> construction** (observational records only — nothing on the
> routing path reads them); a Phase-B routing change, if the
> measurement earns one, is bounded and displacer-gated.
> The `WX|` wave-pin census still names an unexplained
> population: on picorv32 s4, pins whose postmortem frontier
> arcs were all evaluated and **none priced blocked**
> (`arcs_eval > 0`, `arcs_blocked == 0`) yet the wave still
> died. Code audit says there is **no PQ/node budget and no
> `extend_once` round cap** — the wave only stops when the
> priority queue drains or the parent-chain guard trips — so
> the population points at a *semantics* question: the
> postmortem's "frontier" is not the wave's frontier.

## Baseline discrepancy (read first)

The spec/goal cites **`frontier_clean` = 344** from the
committed `picorv32.drt.neg-wave-residual.s4.log`. That log is
the **pre-`drt-blocker-ext-w3` snapshot**. The shipped posture
today (`ATTACH_EXT_MAX_WINDOWS = 3`, v0.18.12 — w4 measured a
fourth window and **reverted**) pins
`wr.buckets = [1607, 78, 0, 288, 0]` in
`test_unrouted_probe_picorv32_s4`, and
`picorv32.drt.blocker-ext-w3.s4.log` prints
`WX| bucket frontier_clean=288` on the identical
**790 unrouted nets / 2,431 pins** posture. The =4 experiment
log shows 336 but that route is unshipped. **The mechanism
question is unchanged; the live baseline is 288, not 344.**
This design targets the current pinned population and records
both numbers so the acceptance's "344-pin baseline" is
reconciled explicitly rather than silently re-pinned.

## What exists (verified against code on this HEAD)

- `extend_once` (`maze.rs` ~4396): per-round goal-directed
  wave. `hop[]` = unweighted BFS distance to the nearest
  unconnected attachable pin's attach set (`compute_hop`
  ~4297, occupancy-blind). Seeds = `tree_nodes` at `dist=0`;
  PQ `BinaryHeap<Reverse<(u32,u32)>>` keyed `(g + hop, node)`.
  Loop `while let Some(Reverse((f,v))) = pq.pop()` (~4490):
  stale-skip on `dist + hop < f`, member-pin check via
  `adj.member_pin` (~4499–4506) → `found`, else expand arcs:
  `in_tree` targets skipped, `edge_cost` priced (per-attempt
  `ecost` memo), `nd < cur` relaxes. **Returns `None` on
  exactly two paths**: `found?` after PQ drain (~4583), or the
  backtrack `for _ in 0..g.nodes.len()` guard exhausting
  (~4600–4611). **No pop cap, no node cap, no round cap.**
- `NetRun` (~4190): `connected`, `in_tree`, `tree_nodes`,
  `dist`/`dstamp`, `parent`/`pstamp`, `hop` (AtomicU32),
  `ecost` memo, `stamp`. `absorb_taps` (~4370) connects pins
  whose attach set touches the tree — runs after seed and
  after every successful `extend_once` (~4759, ~5075), **not**
  after a failing round.
- Wave-death postmortem (~4846–5073): on `extend_once →
  None`, `seen[]` = **occupancy-blind** BFS over `adj.adj_to`
  from `run.tree_nodes` (~4851–4864) — graph reachability,
  not wave reachability. Per unconnected attachable pin
  (`!connected[pi] && attachable[pi]` = the attempt's `NoPath`
  set), the scan walks `topo.attach[pi]` nodes with `seen[v]`,
  arcs to `seen` targets, re-prices via `edge_cost`, pushes
  ≤1 `WaveBlocker` per pin (first qualifying hit), then
  `break 'nodes`. `WavePinDiag` (~259) records
  `attach_nodes/attach_seen/arcs_eval/arcs_blocked/
  attributed` — `arcs_*` are **examined-prefix** counters
  (truncated on attributed pins).
- `edge_cost` (~2404) is **direction-independent** for a
  given `eidx`: in-plane edges price the segment span; via/
  relax edges scan both stub legs (`scan_stub` ~2556) and the
  via footprint regardless of traversal direction. `adj`
  pushes every edge class in both directions (~3841–3884).
- `route_digest` (~9163) hashes nets/unrouted
  `connected`+`failed`/collisions/pin_collisions/residuals/
  `stub_outside_cover`/`iterations`/`iter_stats`
  (`attempted`,`routed`,`prov_collisions` only) — **not**
  `blockers`, `wave_pins`, or `blocker_ext`.
- `IterStat` (~375) is `Copy` and hashed only on the three
  convergence fields; `route_prepared` pushes one per
  iteration (~8366) for soft **and** hard arms.
- Test census (`tests/drt.rs`): `WP_BUCKETS`/`wave_pin_bucket`
  (~3003–3023) derive Attributed / AttachUnseen /
  NoFrontierArc / **FrontierClean** / BlockedNoHit;
  `wave_residual_census` (~3086) prints `WX|`/`WE|`/`WB|` and
  asserts structural invariants every leg. s4 legs:
  `test_unrouted_probe_{gcd,picorv32}_s4` (`#[ignore]`d,
  ~3710/~3897) via `s4_leg_for` (`res_hist_step: 4`,
  `RipupMode::Displacer`); pinned literals ~2499–2502 and
  `wr.buckets` asserts ~3774/~3966.

## The mechanism hypothesis (what Phase A must prove or kill)

`frontier_clean` says: the pin's **attach-centric 1-hop**
scan found seen attach nodes whose arcs to seen targets all
price clean. It does **not** say the wave's frontier was
clean. The wave's true frontier at death is the cut between
the **wave-settled set** `R = {v : dstamp[v] == stamp}` and
the graph-seen pocket `seen \ R`. Every arc `R → seen\R`
priced `None` (else the target would have relaxed in). The
postmortem never looks at that cut — it only looks at arcs
**out of the pin's attach nodes**.

Because `edge_cost` is direction-independent and `adj` is
symmetric, an unreached attach node adjacent to `R` would
show a blocked arc in the postmortem (`arcs_blocked > 0`).
Therefore today's `frontier_clean` pins (which become
`pocket_clean` after the re-bucketing in model.md §8) should
be **strictly interior** to unreached pockets: their attach
nodes sit ≥1 unreached hop behind the wave frontier
(`wall_hops ≥ 2`), so the wall that killed the wave is
*upstream of the pin's attach set* and invisible to the 1-hop
scan. That is a
**postmortem scope/semantics gap**, not a routing bug — the
wave correctly died on blocked boundary arcs; the census
just did not look there.

Phase A instruments exactly this partition and records
per-pin/per-iteration evidence. Phase B is a pre-registered
gate (`decision.md`): census correction ships by default; a
bounded pocket-wall rip-up attribution ships only if the
walls are unattributed `Net` owners and the measurement
non-regresses.

## Plan

- **Phase A (observational, output-invariant)** — new records
  (model.md):
  - `NetRun.last_round: RoundDiag` — per-`extend_once`
    outcome + PQ/arc counters, written inside `extend_once`
    (signature unchanged; unit tests untouched).
  - `UnroutedNet.wave_death: Option<WaveDeath>` — net-level
    death record: kind (`Exhausted` vs `BacktrackOverflow`),
    live counters, `R`/`seen`/`unreached` partition sizes,
    boundary-node count, and bounded per-pocket wall records.
  - `WavePinDiag` += `attach_reached`, `attach_unreached`,
    `attach_frontier`, `wall_hops`, `pocket` — the
    reachability classification that re-buckets
    `frontier_clean` into true-clean-frontier (anomaly) vs
    pocket-interior (the real population).
  - `IterStat.wave: WaveIterStat` — per-iteration death/pin
    counts (excluded from `route_digest`, like `blockers`).
  - Test-side: 8-bucket taxonomy + `WD|`/`WI|` census lines.
- **Measurement** — picorv32 s4 primary + gcd s4 contrast +
  default controls; baseline legs in the **main checkout**
  `runs/` dirs (kurena#39), post legs attended in worktree.
- **Phase B (conditional, decision.md)** — C1 census
  correction (default), C2 bounded pocket-wall rip-up
  attribution (only if unattributed `Net` walls dominate and
  the gate passes), C3 named residual.

## Constraints

- Phase A records are **write-only on the attribution
  path** — no routing decision, price, ordering, or rip-up
  input reads `wave_death`/`last_round`/the new pin fields /
  `IterStat.wave`. `route_digest`, DEF emission, the
  `unrouted_blockers` CLI/JSON surface stay byte-identical.
- Determinism: all new state derives from deterministic
  order (`BTreeMap`/`BTreeSet`, serial hard arm, `adj` arc
  order, node-id order); `RouteDb`/`IterStat` `PartialEq`
  cover the new fields.
- `BothParties` postures: records populate on wave deaths
  regardless of posture but are write-only → routes
  byte-identical (pinned literals prove it).
- Baseline legs run in the **main checkout** `runs/` dirs;
  post-change legs attended in the worktree (kurena#39);
  picorv32 s4 ~45 min; committed `.log` extracts per
  convention; version bump rides the last code commit.
