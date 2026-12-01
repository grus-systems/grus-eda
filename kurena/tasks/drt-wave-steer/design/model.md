# model — attach offer, attach_w, and the steered wave objective

Mechanism of record. All changes in
`crates/grus-eda-core/src/drt/maze.rs` unless noted; design-time line
numbers drift, names do not. The attach-candidate arithmetic mirrors
`try_pin_paint` (`maze.rs` ~L3837) verbatim — this file is the spec
for both sides of that mirror.

## 1. attach_offer(pi, v) — per-(pin, node) price

For member pin index `pi` (`pin_nodes` order) and node `v ∈
topo.attach[pi]`, the offer is the cheapest §3.2 attach score `v`
alone could commit for `pi`, or `ATTACH_BLOCK_PRICE` when `v`
offers no admissible candidate:

```
attach_offer(pi, v) =
    0                                             if v ∈ strict[pi]
    min over admissible candidates c anchored at v of score(c)
    ATTACH_BLOCK_PRICE                            if the admissible set is empty
```

`strict[pi]` is `g.pin_nodes[pi].1` — the strict node list. A strict
node in the tree means committed metal inside the pin rect already
(`AttachElem::Strict`), so its offer is `0` and dominates every
Proj/Access candidate, matching `try_pin_paint`'s early return.

### Candidate set at v — the try_pin_paint mirror

`try_pin_paint` pools over `topo.attach[pi]` filtered by
`run.in_tree`. `attach_offer` evaluates the same two candidate
classes restricted to the single node `v`, with `v` treated as the
in-tree node:

**Proj** — gated on `topo.projected[pi]` (strict pins never take
this arm). For each `(si, (lid, r))` in `pin_shapes(db, tech, pin)`
with `g.nodes[v].layer == lid`:

1. `(x, y) = node_xy(g, tracks, v)`;
   `(cx, cy) = (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh))`.
2. Adjacency: skip unless `x == cx || y == cy` (the
   `scan_stub`-emits-nothing case, checked first exactly as
   `try_pin_paint` does).
3. `scan_stub(g, tracks, occ, &topo.cover, v, lid.0, cx, cy,
   &mut hits)` then `attach_verdict(&hits, g.net.0)`:
   - `Immovable` → candidate inadmissible (no consume — `tried_*`
     sets do not exist at wave time; see §4);
   - `Foreign(k)` → admissible iff `prov_enabled`, carrying
     `foreign = k`; inadmissible otherwise;
   - `Clean` → admissible, `foreign = 0`.
4. `mask.seg_allowed(&topo.cover, lid.0, x, y, cx, cy)` must hold
   for non-degenerate stubs (`x != cx || y != cy`) — same order as
   `try_pin_paint`: verdict first, mask second.
5. `res_term` under `res_active`: `stub_committed_rect(g, tracks,
   occ, v, lid.0, cx, cy)` → `res_hist.cells` → dedup →
   `res_hist.step · Σ res_hist.get(k)` — the same keys/sort/dedup
   sequence `try_pin_paint` runs.

**Access** — for each `(ai, av)` in `topo.access[pi]` with
`av.b == v`: `pair.default` must exist; scan the default via
candidate's `DrcLayer::Routing` rects (`occ.scan_rect` +
`exempt_obs`) plus `scan_stub(av.b, av.lower + 1, av.x, av.y)` into
one hit list; same verdict/mask/res_term treatment. The via-rect
set and stub are identical to `try_pin_paint`'s Access arm — the
candidate is anchored at `v` iff `av.b == v`.

Note the Proj arm iterates *every* `v ∈ attach[pi]` in
`try_pin_paint`, not only projected-origin nodes — `attach[pi]` is
the merged strict/projected/access-landing set. `attach_offer`
therefore evaluates Proj candidates for any `v` on a matching layer
when `topo.projected[pi]`, including access-landing nodes that also
happen to be geometrically adjacent to a pin shape — the mirror is
exact.

### score(c)

```
score(c) = (OCC_PENALTY + hist·HIST_STEP)·foreign(c)
         + res_term(c)
```

`hist` is the net's rip-up counter (fixed per attempt), `foreign(c)`
the `attach_verdict` `k_foreign`, `res_term` the §3.2 res-history
term. `attach_offer` takes the **min score over admissible
candidates** — no clean-first flag reordering: see §4 for why the
scalar min is the right wave-side projection of
`try_pin_paint`'s `(foreign > 0, score, class, seq)` ordering.

### Gates (identical to try_pin_paint)

```
prov_enabled = !hard && mode == OccMode::Enabled
res_active   = prov_enabled && res_hist.pricing()
```

`hard`, `mode`, `hist`, `res_hist` are `route_one_net` parameters —
fixed for the whole attempt, so offers are attempt-constant (§7).

## 2. ATTACH_BLOCK_PRICE

When `v` offers no admissible candidate for `pi` (every Proj/Access
candidate `Immovable`, or `Foreign` under `!prov_enabled`), the
offer is `ATTACH_BLOCK_PRICE` — a new constant:

```
pub const ATTACH_BLOCK_PRICE: u32 = 1 << 16;  // 65,536
```

Rationale:

- **Must exceed every admissible score.** Worst-case admissible
  score ≈ `(OCC_PENALTY + hist·HIST_STEP)·k_foreign + res_term`.
  `hist ≤ MAX_ITERS−1 = 7` → multiplier ≤ 64; `k_foreign` is the
  distinct foreign-net count on one attach stub/via — small single
  digits on real designs; `res_term` is `0` at the shipped
  `res_hist_step = 0` and bounded by `step · cells · stored` under
  opt-in. 2^16 sits far above the plausible range (~10^2–10^4) so a
  blocked attach always sorts after a feasible one.
- **Must stay finite.** An infinite/unreachable price would turn
  `Unattachable` pins into `NoPath` — the wave must still reach
  last-resort attach nodes so `try_pin_paint` can deliver its
  verdict. Finite price preserves `FailKind` semantics exactly:
  contested-but-paintable attach is always preferred; truly sealed
  attach is reached only when nothing better exists.
- **Bounded for arithmetic.** `dist` accumulates with
  `saturating_add`; a 2^16 surcharge keeps saturated distances
  ordered (larger = less attractive) without wrapping. Sweep
  candidate if measurement says the constant mis-orders — named
  knob, not hidden.

## 3. attach_w[v] — per-round node surcharge

At the top of each `extend_once` round, after the `hop` BFS:

```
attach_w.fill(u32::MAX)                      // n_nodes entries
for pi in 0..m where !connected[pi] && topo.attachable[pi]:
    for (k, &v) in topo.attach[pi].iter().enumerate():
        attach_w[v] = min(attach_w[v], offer[pi][k])
for x in &mut attach_w:
    if *x == u32::MAX { *x = 0 }             // non-target → no charge
```

`offer[pi]` is a `Vec<u32>` parallel to `topo.attach[pi]`, computed
once per attempt (§7). `attach_w[v]` is therefore the **minimum
offer over the pin's unconnected attachable member pins at `v`** —
the cheapest pin `v` can serve. Nodes with no unconnected attachable
member get `0`: entering them commits nothing new (their member pins
are already connected, or they serve no pin).

**Aggregate choice — `min`, not `max`/`sum`.** Entering `v` commits
*all* its unconnected member pins via `absorb_taps`, but each pin's
paint pools over *all* its in-tree attach nodes — `v` contributes
one candidate set, never a veto. A node shared by a well-attachable
pin and a hopeless one is still valuable to the first; the second
pin's fate is decided by its own (priced) attach nodes in later
rounds or by the pooled paint. `min` keeps multi-pin nodes from
being over-deterrered; the residual under-count (secondary members'
offers unpriced at `v`) is a named approximation — their attach
nodes carry their own prices when the wave targets them.

## 4. Named approximations (what the wave cannot see)

- **`tried_proj`/`tried_arc`**: populated during extraction by
  `Immovable` refusals and `ClosureResult::Reject`s — both exist
  only *after* the wave loop. Offers evaluate every candidate as
  untried. A pin whose best offer gets Reject-consumed re-paints
  worse; the wave priced the pre-Reject optimum. Bounded: Rejects
  are rare and the re-paint pool still contains `v`'s other
  candidates.
- **Pooled paint vs per-node offer**: `try_pin_paint` takes the min
  over *all* in-tree attach nodes of a pin; `attach_offer(pi,v)`
  prices `v` alone. Later tree growth can add better nodes → actual
  paint cost ≤ offer. Conservative direction (overestimate), never
  optimistic.
- **clean-first vs scalar min**: `try_pin_paint` sorts by
  `(foreign > 0, score, class, seq)` — a clean candidate always
  beats a provisional one regardless of score. `attach_offer` takes
  raw `min score`. Under the shipped `res_hist_step = 0`,
  `res_term = 0` so clean score = 0 < any foreign score ≥
  `OCC_PENALTY` — scalar min *is* clean-first. Under opt-in
  `res_hist_step > 0`, a clean candidate spanning hot history cells
  can outscore a cold provisional one numerically while still
  winning the paint — the wave may then prefer the provisional
  corridor. Documented divergence, bounded to the res-hist opt-in
  path (already infeasible at picorv32 scale); revisit with a
  tiered encoding only if both opt-ins ever combine.
- **`hist`/`res_hist`/occupancy frozen per attempt**: offers are
  computed once before the connect loop; `extend_once` rounds share
  them. `connected[]` is the only per-round input, handled by the
  `attach_w` rebuild.

## 5. Constants

| name | value | meaning |
|---|---|---|
| `ATTACH_BLOCK_PRICE` | `1 << 16` | offer when `v` has no admissible candidate for `pi` — last-resort, never unreachable |
| (reused) `OCC_PENALTY`, `HIST_STEP`, `RES_HIST_STEP`/`res_hist.step` | existing | the §3.2 score formula verbatim — no new cost constants |

## 6. The steered objective — proof sketch

With `attach_w` folded into relaxation as `nd = d +
ec + attach_w[to]`:

- Edge cost becomes `c'(u→v) = edge_cost(u,v) + attach_w[v]` —
  the attach charge rides on *entry* to `v`.
- `attach_w[v] > 0` only on target nodes (unconnected attachable
  member pins exist). Targets have `hop[v] = 0`, so `f(v) =
  dist[v] = path_cost + attach_w[v]`.
- Heuristic consistency is preserved: `hop` is unchanged and
  `c' ≥ c`, so `hop(u) ≤ c(u,v) + hop(v) ≤ c'(u,v) + hop(v)` — pops
  stay nondecreasing in `f`, first-pop `g` stays optimal.
- Any unclaimed attach node `u` on a candidate path to target `t`
  has `dist[u] < dist[t]` (strictly positive edge costs) and
  `hop[u] = hop[t] = 0` → `f(u) < f(t)` → `u` pops first and wins
  the round itself. **The winning path contains no intermediate
  unclaimed attach nodes** → the winner's `dist` carries exactly one
  attach charge: `attach_w[winner]`.
- First target pop = `argmin_v (path_cost(tree→v) + attach_w[v])` —
  the §3.4 objective, with zero change to found/backtrack/absorb.

## 7. Where prices live (per-attempt, not per-topo)

```rust
route_one_net(..., wave_steer: bool, ...)
    // after seed/absorb, before the connect loop:
    let attach_offers: Option<Vec<Vec<u32>>> =
        (wave_steer && mode == OccMode::Enabled).then(|| {
            let mut hits = Vec::new();
            let mut keys = Vec::new();
            topo.attach.iter().enumerate().map(|(pi, ids)| {
                ids.iter().map(|&v| attach_offer(
                    db, tech, tracks, g, topo, vias, occ, mask,
                    pi, v, hist, hard, mode, res_hist,
                    &mut hits, &mut keys,
                )).collect()
            }).collect()
        });
    // connect loop: run.extend_once(..., attach_offers.as_deref(), stats)
```

- **Once per attempt**, before the connect loop — occupancy,
  `hist`, `hard`, `mode`, `res_hist`, `mask` are all immutable for
  the attempt; prices cannot go stale across `extend_once` rounds.
- **Per round**, `extend_once` rebuilds `attach_w` (the `min`
  aggregation of §3) — `O(Σ |attach[pi]|)` integer ops, no scans.
- `attach_offers` is a `route_one_net` local passed to
  `extend_once` as `Option<&[Vec<u32>]>` per round — `None` when
  steering is off (the `mode == Enabled` conjunct inside
  `route_one_net` is the single Disabled-inertness gate, `api.md`
  §3). `NetRun`/`NetAdj`/`NetTopo` signatures are untouched except
  `extend_once`'s two new params.
- Cost per attempt ≈ one `try_pin_paint` gather per pin
  (`O(Σ_pi |attach[pi]| × candidates-per-node)`) — small against the
  wave's `edge_cost` volume; measured via `route_ms`.

## 8. Arithmetic safety

- `attach_offer` scores use the same `saturating_mul`/`saturating_add`
  shape as `try_pin_paint`.
- `attach_w` values ≤ `ATTACH_BLOCK_PRICE = 2^16`; `nd =
  d.saturating_add(ec).saturating_add(attach_w[to])` — a saturated
  `nd` only ever makes a node less attractive, never wraps.
- `f = nd.saturating_add(hop[to])` unchanged.
- `u32::MAX` sentinel for "no unconnected member" is internal to
  the `attach_w` build and always mapped to `0` before relaxation —
  it can never leak into `dist`.
