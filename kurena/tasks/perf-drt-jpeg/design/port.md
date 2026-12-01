# port — the semantic merge contract (dev HEAD `97108db`)

The rejection memo's required end state, verified against `dev:`
sources. Resolution rule everywhere: **dev's feature set stays
intact; our additions are an observational layer plus the dense
memo**. Where `git rebase`/`merge` leaves conflict markers, resolve
toward this document — never drop a `census`/`wave_steer`/
`res_hist.stats`/`phase_add`/`fold_attach_census` call to make a
hunk fit, and never drop `phases.*`/`SlowNet`/`ArmOutcome`/
`GRUS_DRT_HARD_PROBE` either.

Line numbers below are dev-HEAD (`/tmp`-verified) approximations —
match on symbols, not lines.

## 1. Target signatures

```rust
// NetRun (maze.rs ~3485): replace cost_cache field
-    cost_cache: HashMap<u32, Option<u32>>,
+    /// per-attempt edge_cost memo — see branch comment
+    ecost: Vec<u64>,

impl NetRun {
-    fn new(topo, adj, n_nodes, n_pins) -> Self
+    fn new(topo, adj, n_nodes, n_pins, edge_space: usize) -> Self
     // ecost: vec![u64::MAX; edge_space]  (u64::MAX unevaluated,
     // u64::MAX-1 blocked/None, else the u32 cost)
}

fn extend_once(
    &mut self, g, tracks, tech, vias, occ, own, hist, hard, mode,
    res_hist: &ResHist,
    attach_offers: Option<&[Vec<u32>]>,   // dev — keep
    stats: &mut AttachStats,              // dev — keep (steer_*)
    attach_block_price: u32,              // dev (d577aae) — keep
    phases: &mut RoutePhases,             // ours — append last
) -> Option<usize>

pub(crate) fn route_one_net(
    db, tech, tracks, g, topo, adj, vias, occ, mask, hist, hard,
    mode, res_hist: &ResHist,
    stats: &mut AttachStats,              // dev
    census: &mut AttachAttemptCensus,     // dev
    wave_steer: bool,                     // dev
    attach_block_price: u32,              // dev (d577aae) — keep
    phases: &mut RoutePhases,             // ours — append last
) -> NetOutcome
```

`phases` is always the **last** parameter — matches both sides'
conventions and the review's stated order
(`route_one_net(…, stats, census, wave_steer, attach_block_price,
phases)`, `extend_once(…, attach_offers, stats, attach_block_price,
phases)`). Rev 3 note: dev `d577aae` (`drt-wave-steer-picorv32` +
`drt-displacer-ripup`) added `attach_block_price: u32` as the last
parameter of both functions and made `probe_collisions` return a
`bool` displacer signal consumed by `route_prepared`'s
`RipupMode`/`displacers` rip-up set — `phases` still appends after
them.

## 2. `extend_once` body — merged wave loop

Keep dev's structure; interleave our timers/counters:

- Hop fill + BFS: wrap in `Instant` → `phases.hop_bfs += …`;
  `phases.rounds += 1` (ours).
- `attach_w` build from `attach_offers` (dev, unchanged —
  `wave_steer` path).
- PQ loop:
  - `res_hist.stats.bump(|s| &s.pops, 1)` (dev) **and**
    `phases.pq_pops += 1` (ours) per pop.
  - Stale-entry check, member-pin check: unchanged.
  - Per arc: `res_hist.stats.bump(|s| &s.cost_calls, 1)` (dev),
    then the memo lookup on `self.ecost[eidx as usize]`:
    - miss (`u64::MAX`): `phases.ec_memo_miss += 1`, call
      `edge_cost(…)` exactly as dev does (same arg list incl.
      `&mut hits`, `res_hist`, `&mut keys`), store
      `v.map_or(u64::MAX - 1, u64::from)`.
    - hit: `phases.ec_memo_hit += 1` **and**
      `res_hist.stats.bump(|s| &s.cost_hits, 1)` (dev's counter
      semantics preserved — `drt: res` lines keep meaning);
      decode `None` on `u64::MAX - 1` else `Some(cached as u32)`.
  - `surcharge = attach_w…w[to]`; `nd = d + ec + surcharge` (dev).
  - Relax/push: unchanged.
- After `found`: dev's `attach_w` accounting
  (`stats.steer_paid`, `stats.steer_blocked`) stays.
- `phases.wave += tw.elapsed()` around the PQ loop (ours).
- Backtrack/tree-append: unchanged.

The wave-death `edge_cost` call inside `route_one_net`'s `NoPath`
postmortem (dev ~line 3905+, reads `hits` for the blocker census)
**stays a direct call** — it is not on the hot path and needs the
out-params (same rule as the old base).

## 3. `route_one_net` body — merged

Take **dev's body verbatim** (it is ~1,700 lines newer: census
inserts, `attach_offers` computation gated
`wave_steer && mode == OccMode::Enabled`, `phase_add` calls,
wave-death BFS + blocker attribution, extraction/attach/closure/
geometry assembly, `AttachStats` accumulation) and add:

- `phases: &mut RoutePhases` param (signature above).
- `NetRun::new(topo, adj, g.nodes.len(), m,
  g.edges.len() + g.via_edges.len() + adj.relax.len())`.
- Our `Instant` timers at the same boundaries the old branch used
  (reference: `git show d8c34dd:crates/grus-eda-core/src/drt/maze.rs`
  — `phases.*` writes at the hop-BFS/wave/death/extract/attach/
  closure/geom boundaries): wave-death block → `phases.death`/
  `deaths`; extraction → `extract`; per-pin attach/`try_pin_paint`
  loop → `attach` + `paint_calls`; `close_self_spacing`/
  `close_voids` → `closure` + `closure_calls`; geometry assembly →
  `geom`.
- Dev's `res_hist.phase_add(Phase::Wave|Extract|Attach|Close|Tail,
  …)` calls stay exactly where they are — `PhaseStats` (5 coarse
  buckets, global atomic ns) and `RoutePhases` (fine-grained,
  per-attempt summed) are complementary, both observational.
- Pass `attach_offers.as_deref()`, `stats`, `phases` into the
  `extend_once` call inside the connect loop.

## 4. `route_prepared` — arms

### Serial hard arm (gate: `hard && !hard_probe`)

Dev's loop + our per-attempt `ph`:

- `let mut ph = RoutePhases::default();` beside `let mut ac =
  AttachAttemptCensus::new();`.
- Time `mk_graph` → `ph.graph`, `NetAdj::new` → `ph.adj`,
  `route_one_net` → `ph.route`, `commit_route` → `ph.commit_route`
  (ours); dev's `attempt_hi` mem accounting unchanged.
- Call: `route_one_net(…, true, cfg.occ, &res_hist,
  &mut attach_iter, &mut ac, cfg.wave_steer, cfg.attach_block_price,
  &mut ph)`.
- After the match: dev's
  `fold_attach_census(&mut attach_census, ac, true, false, it)`
  **stays, same args, same position** (comment: hard iteration's
  `prov_enabled` is false by construction).
- `phases_iter += ph`; `note_slow(…)` with `SlowNet` (ours).
- Timing output, merged: dev's enriched per-net line
  (`res pops=… ecalls=… gets=… att=… phase w=… x=… a=… c=… t=…ms`,
  gated `el > 500 ms || bi % 500 == 0`) **plus** our cumulative
  `drt: hard bi/N graph=… adj=… route=… commit=… elapsed=…` every
  1,000 nets. Both print; neither replaces the other.

### Parallel arm (`Vec<ArmOutcome>`)

```rust
struct ArmOutcome {
    outcome: NetOutcome,
    attempt_b: usize,
    stats: AttachStats,
    census: AttachAttemptCensus,   // dev's tuple element, named
    phases: RoutePhases,           // ours
    nodes: usize,
    edges: usize,
    pins: usize,
}
```

- `map_init` body: `st`, `ac`, `ph` all created per attempt;
  `ph.graph`/`ph.adj`/`ph.route` timed around `mk_graph`/
  `NetAdj::new`/`route_one_net`; call passes `hard` (pass-through —
  `false` on soft iters, `true` only under `GRUS_DRT_HARD_PROBE`),
  `cfg.occ`, `&res_hist`, `&mut st`, `&mut ac`, `cfg.wave_steer`,
  `cfg.attach_block_price`, `&mut ph`.
- Dev's enriched per-net `drt:   net[…] (interleaved) res pops=…
  phase w=…` eprintln stays verbatim (it reads the global
  `res_hist` atomics — unaffected by `ph`).
- `mem_on` accounting: `attempt_b`/`outcomes_b` unchanged;
  `net_outcome_bytes(&o.outcome)` accessor updates for the struct.
- Commit loop per `(ao, &i)`:
  - `attach_iter += ao.stats;`
  - `fold_attach_census(&mut attach_census, ao.census,
    false, cfg.occ == OccMode::Enabled && !hard, it);` — dev's call
    with `prov_enabled` additionally gated `!hard`: on soft iters
    `hard == false` so the argument is identical to dev; under
    HARD_PROBE no provisionals exist (the `probe_collisions` call
    is `&& !hard`-gated), so `prov_enabled = false` is the honest
    record.
  - `ph = ao.phases`; `probe_collisions` timed → `ph.commit_probe`
    under `cfg.occ == OccMode::Enabled && !hard` (ours; dev's
    parallel arm is soft-only so dev's guard lacks `!hard` — the
    merged guard is required for probe mode). Dev `d577aae` made
    `probe_collisions` return a `bool` displacer signal — inside
    the same timed block, `if probe_collisions(…) {
    displacers.insert(join.nets[i].0); }` feeds
    `route_prepared`'s `RipupMode` rip-up set; the `!hard` guard
    means probe mode records no displacers (it breaks before
    rip-up anyway);
    `commit_route` timed → `ph.commit_route`.
  - `phases_iter += ph`; `note_slow` under `hard` (probe arm's
    top-24 table).
- Iteration tail: keep dev's `drt: iter`, `drt: attach iter=`,
  `drt: res iter=` (with `prev_res` deltas), `drt: phase iter=`
  (with `prev_phase` deltas), rip-up/`res_hist.apply(&res_demand)`
  (soft-only — unchanged position after the hard `break`). Add our
  `drt: phases iter=… ec_memo_hit=… ec_memo_miss=…` line next to
  them (prints for every iteration including hard/probe).
- Hard tail (`if hard`): dev's `drt: attach iter=` print +
  `unrouted = …; break;` stays; add our `drt: hard done …` phase
  sums and bounded `drt: hard top` table inside the same `if
  timing` block, for both arm shapes.
- `GRUS_DRT_HARD_PROBE` env read + unconditional banner at
  `route_prepared` entry (ours, unchanged); serial gate becomes
  `if hard && !hard_probe`.

## 5. `probe.rs`

One `route_one_net` call site (~line 432) plus imports:

- Imports: add `RoutePhases` to the `crate::drt::maze` (or
  re-export) use list; **keep** `AttachAttemptCensus` and the
  `AttachCrosstab`/`attach_crosstab` items — dev-only code our
  branch lacks entirely.
- Call args become `…, &mut AttachStats::default(),
  &mut AttachAttemptCensus::default(), wave_steer,
  attach_block_price, &mut RoutePhases::default()` — census +
  wave_steer + block price + phases together, per the review. The
  probe discards all of them (observational), same as today.

## 6. Test call sites (maze.rs `mod tests`)

Mechanical appends — every site keeps dev's args and gains ours:

- `route_one_net` sites (~8: square-route test, census/reject
  fixtures, steer-adjacent tests): append `ATTACH_BLOCK_PRICE,
  &mut RoutePhases::default()` after the existing
  `false`/`wave_steer` arg (dev `d577aae` added the block-price
  parameter; `phases` stays last).
- `extend_once` sites (5 steer tests ~lines 10042–10159): append
  `block_price`/`ATTACH_BLOCK_PRICE` then `&mut
  RoutePhases::default()` after `&mut stats`; keep
  `None`/`Some(&offers)` attach_offers args.
- `NetRun::new` fixtures (paint fixture ~9193, `steer_run`
  ~10021, and our old `fx_paint` site): add the `edge_space`
  argument — `fx.g.edges.len() + fx.g.via_edges.len() +
  fx.adj.relax.len()`.
- `tests/drt.rs`: dev's version already carries the census call
  sites; no `route_one_net` calls there. Keep dev's file; our
  digest pins (`GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`) exist on
  both sides with identical values.

## 7. Docs / Cargo merge notes

- `docs/e6-drt.md`: keep dev's `cost_cache` paragraph (~line 762)
  but update the mechanism name where the Vec replaces the map
  ("memoizes it per edge index in `NetRun.ecost`"); keep dev's
  `drt: res`/`drt: phase`/`drt: attach`/census instrumentation
  text; insert our "Phase instrumentation + hard probe" section
  (old branch lines ~968–1008) adjacent — it documents
  `RoutePhases`, `drt: phases`, `drt: hard done`/`top`, and
  `GRUS_DRT_HARD_PROBE`. Note `ec_memo_*` counts now sit beside
  `cost_calls`/`cost_hits` (`hit + miss == cost_calls` per
  attempt — a built-in cross-check worth one line).
- `docs/results.md`: dev's entries (through the
  drt-res-hist-read-cost post-fix entry) stay; append our
  2026-12-01 perf-drt-jpeg entry **with a base annotation** —
  measured on `9319326`+`d8c34dd`/`8133650` (pre-`cost_cache`,
  pre-`wave_steer`, pre-census); dev's R1 landed the same memo as
  `HashMap` independently; merged-base Vec-vs-HashMap deltas get
  a new dated section ([`measurement.md`](measurement.md)).
- `docs/benchmarks.md`: keep both sides' rows; our jpeg
  scale-marker context row merges beside dev's updates.
- `Cargo.toml`: `[workspace.package] version` → `0.17.4`
  (dev is `0.17.3`; patch bump, same commit as the functional
  change). `Cargo.lock` regenerated.
- `docs/status.md` / `docs/e6-negotiation.md` / other docs:
  dev-only changes — take dev's side wholesale.

## 8. What is NOT in scope for the port

- No change to `wave_steer` semantics, census contents,
  `res_hist` pricing, `fold_attach_census` arguments on non-probe
  paths, or any routing decision.
- No new timing knobs; `GRUS_DRT_TIMING`/`GRUS_DRT_MEM`/
  `GRUS_DRT_HARD_PROBE` are the only env surface added.
- The closure-fixpoint work (candidates.md F5) stays deferred.
