# drt-wave-steer — overview

Design for `docs/e6-negotiation.md` §3.4: price attach geometry
*inside* the wave search so `extend_once` stops grabbing the
nearest attach corridor blind. Spec: `kurena/tasks/drt-wave-steer/spec/`.

## The limit being fixed

`extend_once` (`maze.rs`) is a goal-directed Dijkstra: multi-source
from `tree_nodes`, `hop[v]` = unweighted BFS distance to the nearest
unconnected attachable pin's attach set, PQ keyed `(dist + hop, v)`.
The first popped node with an unconnected attachable member pin
(`member_pin` CSR) wins — the wave connects that pin and stops.
`hop = 0` exactly on attach nodes of unconnected pins, so among
targets the pop order is plain `dist` order: **the cheapest *path* to
any attach node wins, with no knowledge of what attach will cost
there**.

`try_pin_paint` then pools Proj/Access candidates only over
*in-tree* attach nodes of the pin (`run.in_tree[v]` gate). When the
first-reached corridor's attach candidates are all foreign-contested
(soft iterations → provisional paint → re-queue churn) or all refused
(hard iteration → `stub_blocked` → `Unattachable`), attach nodes of
the same pin a few hops farther away — possibly clean — are never
explored, because the wave already spent the pin. Measured residue:
`neg_attach_stub` 1,539 pins and `neg_wave` 1,312 pins on picorv32
(`tests/drt.rs` probe literals).

## Chosen mechanism: per-attach-node entrance price

Fold an **attach-entry surcharge** into the wave's edge relaxation:

```
nd = d + ec + attach_w[to]
```

where `attach_w[v]` is a per-round `Vec<u32>` (node-indexed) holding,
for every node that is an attach node of ≥1 unconnected attachable
pin, the minimum attach-offer price over those member pins; `0`
elsewhere.

`attach_w` is rebuilt at the top of every `extend_once` round from a
price table computed **once per `route_one_net` attempt** (occupancy
is immutable for the attempt's duration — soft arm searches against
the iteration-start snapshot, hard arm against live `occ` frozen
inside the call — so prices cannot go stale mid-attempt).

### Why this shape

- **It changes only edge weights, nothing else.** The found check,
  backtrack, `absorb_taps`, seed logic, and wave-death census are
  untouched. The first *target* pop is still the winner — but now
  `dist[v]` for a target `v` equals `path_cost(tree→v) +
  attach_w[v]`, so the wave picks `argmin_v (path + attach price)`
  instead of `argmin_v path`. Exactly the §3.4 objective.
- **Search cost is identical in structure.** One extra `u32` load +
  `saturating_add` per edge relaxation — the hot loop grows by a
  single array read on a vector already being touched
  (`dist`/`hop`/`parent` are the same shape). No per-edge occupancy
  scans, no hash lookups, no extended exploration *mechanism*: the
  wave still stops at the first target pop. (The *radius* explored
  can grow when attach prices are large — that is the intended
  steering, and it is what `route_ms` measurement must bound.)
- **Intermediate attach nodes cannot corrupt the accounting.** Any
  attach node of an unconnected pin has `hop = 0`, so it pops before
  any target whose path runs through it (`dist` strictly increases
  along a path) — it would win the round itself. The winning path
  therefore contains no unclaimed attach nodes, and the winner's
  `dist` carries exactly one attach charge: its own. Attach nodes
  entered mid-path in *losing* branches still price correctly —
  entering them really does commit their member pins via
  `absorb_taps`.
- **Uniform prices degenerate to today.** If every attach offer is
  equal (all clean = 0, or all `ATTACH_BLOCK`), `argmin(path + c)` =
  `argmin(path)` — bit-identical choices. Steering only diverges
  where attach quality actually varies, which is what keeps
  uncontested designs (and most of gcd) stable.

### Rejected alternatives

- **Deferred best-target search** (pop targets, track
  `min(dist+price)`, break when `pq.min_f ≥ best`): same objective,
  but requires best-tracking, an explicit break condition, and pops
  strictly more nodes than today whenever prices differ — real
  hot-loop growth for zero semantic gain over entrance pricing.
- **Price inside `edge_cost`/`NetAdj`**: `edge_cost` is shared with
  the wave-death blocker census (a diagnostic that must keep pricing
  pure edge cost) and `NetAdj` is deliberately occupancy-free
  (rebuilt per attempt, `test_net_graph_rebuild_identity` contract).
  Attach prices need live attempt occupancy — they cannot live in
  either place.
- **Price inside `NetTopo`**: `NetTopo` is built once per net against
  *post-premark* occupancy and is never rebuilt — attach prices must
  see the attempt's occupancy (committed routes + foreign marks), so
  they belong to the per-attempt layer, not the frozen topo.

## Cost model (summary — `model.md` is the spec of record)

Per `(pin pi, attach node v)` pair, once per attempt:

```
attach_offer(pi, v) =
    0                                          if v ∈ strict[pi]
    min over admissible candidates anchored at v of
        (OCC_PENALTY + hist·HIST_STEP)·k_foreign
        + res_term                             (§3.2 formula verbatim)
    ATTACH_BLOCK_PRICE                         if no admissible candidate
```

Candidates mirror `try_pin_paint` exactly — same `attach_verdict`
three-way split, same `prov_enabled = !hard && OccMode::Enabled`
gate, same `res_active` gate, same `mask.seg_allowed` hull check —
restricted to the single node `v` and ignoring `tried_*` sets (they
do not exist yet at wave time; `close_self_spacing` `Reject`s are
unpredictable — named approximation).

`attach_w[v] = min over unconnected attachable member pins pi of
attach_offer(pi, v)`; `0` for non-targets. `ATTACH_BLOCK_PRICE` is a
new named constant — large enough to sort immovable-only attach
strictly after every admissible offer, small enough that `dist`
saturating arithmetic and wave exploration stay bounded (initial
value and rationale in `model.md` §5).

## Interactions

- **`hist` (per-net rip-up count)**: feeds the foreign term exactly
  as in `edge_cost`/`try_pin_paint` — a repeatedly-ripped net's
  contested attach corridors get steadily more expensive.
- **`res_hist` (opt-in)**: `res_term` uses the identical
  `res_active = prov_enabled && res_hist.pricing()` gate and
  `stub_committed_rect` + `res_hist.cells` machinery as
  `try_pin_paint`; at the shipped `res_hist_step = 0` it is `0`.
- **Provisional attach (Mechanism B)**: soft `Enabled` iterations
  price foreign-hit candidates at `(OCC_PENALTY + hist·HIST_STEP)·k`
  — the wave mildly prefers corridors whose attach won't provisionally
  collide, reducing `prov_painted`/`iter_prov` churn; the hard
  iteration prices foreign candidates as inadmissible → `BLOCK`, so
  the decisive pass strongly prefers clean attach geometry — the
  direct attack on `neg_attach_stub`.
- **`OccMode::Disabled`**: steering is gated off entirely
  (`cfg.wave_steer && mode == OccMode::Enabled`) — foreign marks are
  not negotiable there and the Disabled route must stay
  byte-identical (`GCD_OCC_OFF_DIGEST`).
- **`neg_wave`**: no direct reachability gain — pricing cannot open a
  blocked frontier. Expected benefit is indirect: steered early pins
  vacate contested corridors, and attach-dead pins stop claiming
  waves they cannot paint. Measured honestly, not assumed.

## Determinism

- Price table: built serially inside `route_one_net` from immutable
  per-attempt inputs (`occ`, `hist`, `hard`, `mode`, `res_hist`,
  `mask`, frozen `topo`/`g`) — pure function of the attempt's
  inputs, identical under any thread count (each parallel attempt
  builds its own).
- `attach_w` aggregation: `min` over `attach[pi]` order —
  order-insensitive, deterministic.
- Arithmetic: `u32` `saturating_add`/`saturating_mul` throughout,
  same discipline as `edge_cost`.
- Tie-breaks: none added — `attach_w` is a scalar surcharge; all
  existing orderings (CSR adjacency order, `(f, node)` PQ key,
  `member_pin` order) are unchanged.
- `route_digest` coverage unchanged: no `RouteDb`/`IterStat` fields
  added; new census lives in observational `AttachStats` only.

## Iteration-budget cost

- Per attempt: `O(Σ_pi |attach[pi]|)` candidate evaluations ≈ one
  `try_pin_paint` gather per pin — small next to the wave's
  `edge_cost` calls. Cached across the attempt's rounds (prices are
  attempt-constant).
- Per round: `attach_w` rebuild is `O(Σ |attach[pi]|)` min-ops — no
  occupancy scans.
- Hot loop: +1 `u32` load + `saturating_add` per edge relaxation.
- Memory: one `Vec<u32>` per `NetRun`-scale (`n_nodes`) plus the
  per-attempt price table (`Σ |attach[pi]|` `u32`s) — transient,
  inside the existing per-attempt footprint.

## Posture

`MazeConfig.wave_steer: bool`, default **`false`** (opt-in), CLI
`--wave-steer`. No silent default change: measurement on gcd +
picorv32 decides default-on vs opt-in vs unmerged — criteria and
open questions in `decision.md`.

## Files

Superset of paths the implementation may touch.

- `crates/grus-eda-core/src/drt/maze.rs` — `attach_offer`,
  `attach_w` build, `extend_once` relaxation, `route_one_net`
  plumbing, `MazeConfig.wave_steer`, `AttachStats` fields, unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — `wave_steer` param
  plumbing (`probe_unrouted`/`probe_net` mirror the route's flag;
  rationale in `api.md` §6)
- `crates/grus-eda-core/tests/drt.rs` — divergence/determinism pins,
  possible literal re-pins
- `crates/grus-eda/src/main.rs` — `--wave-steer` flag +
  `MazeConfig` literal
- `Cargo.toml`, `Cargo.lock`, `crates/grus-eda/Cargo.toml` —
  workspace patch bump
- `docs/e6-drt.md` — §7 search/cost text
- `docs/e6-negotiation.md` — §3.4 landed-design note
- `docs/results.md` — measurement entry
- `docs/status.md` — if posture ships
- `kurena/tasks/drt-wave-steer/design/`

`graph.rs` is named in the spec's Files but the design touches
nothing there: `NetAdj` stays occupancy-free and
`member_pin`/`attach` already carry everything the price table
needs. `test_net_graph_rebuild_identity` is unaffected by
construction.
