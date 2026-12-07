# E6 — Negotiated congestion in detailed routing (design proposal)

**Status: partially landed — rev 5.** This document designs
the negotiation-side fix for the unrouted residue measured by
`drt-unrouted-analysis` (v0.16.1) and the DRT scale baselines
(`docs/results.md` 2026-11-28/29). Revs 1–4 were each reviewed by an
external model (`subcon review`, gemini-4-hydrogen-high): rev 1–3
reject (9, 6, 6 findings), rev 4 **changes** (0×S1 / 1×S2 / 3×S3).
Every finding was verified against the code and this revision
incorporates them. Landed so far: the §3.1 probe prerequisite
(`drt-attach-probes`, v0.16.2), §2 Mechanism A opt-in
(`drt-res-hist`, v0.17.0 — shipped `RES_HIST_STEP_DEFAULT = 0`),
and §3 Mechanism B (`drt-provisional-attach`, v0.17.1), §3.4
attach-cost-aware wave steering (`drt-wave-steer`, v0.17.2 —
implemented and measured: +10 gcd nets at ≥16× `route_ms`, and the
picorv32 A/B (`drt-wave-steer-picorv32`) bought −15.1 % unrouted at
2.89× `route_ms`; shipped **default-on** since `drt-wave-steer-default`
(v0.18.0) — bounded `RelativeMin` mode, `--no-wave-steer` is the
byte-identical OFF opt-out; `docs/results.md` 2026-12-01–04),
and the §2.4 displacer rip-up (`drt-displacer-ripup`, v0.17.2 —
opt-in `RipupMode`, default `BothParties`; the step-4
`iter_prov` tail stays non-monotone on both designs, so the
default does not flip). The named follow-up — a bounded-cost
steering variant (`drt-wave-steer-bounded`, v0.17.8:
`SteerSurcharge::RelativeMin`) — landed and measured: route-identity
with the unbounded steered route proven bit-for-bit on gcd and
picorv32, wave flood gone; the 5.10× same-session `route_ms` residual
was iter-8 `closure` (`drt-closure-cost`, v0.17.9 — output-invariant
`LayerPieces` frontier, ratio now 1.09×), clearing the ≤1.5× gate, so
`drt-wave-steer-default` (v0.18.0) flipped `wave_steer` to the shipped
default; the record lives in `docs/results.md`.

The current mechanism is documented in `docs/e6-drt.md` §7; this
document only describes the delta.

## 1. Problem

Two measured facts motivate the design:

1. **Negotiation, not geometry, dominates the unrouted residue.**
   The probe decomposition (`drt::probe`) classifies every unrouted
   pin: gcd 80 nets / 93 pins = 96 % negotiation; picorv32 1,731
   nets / 3,083 pins = 83 % negotiation (`neg_attach_stub` 1,230,
   `neg_wave` 1,206; `geom_met3_bridge` 466 is the largest geometric
   class). The negotiation classes are `neg_attach_stub`,
   `neg_attach_port`, `neg_wave`, `neg_wave_obs_frontier`,
   `neg_wave_unattributed` — pins that route once foreign `Net`/`Pin`
   marks are absent.

2. **Rip-up negotiation reaches a literal fixed point at scale.**
   `iter_stats.prov_collisions` (deduped provisional `Collision`s)
   plateaus bit-identical across soft iterations on every design
   dense enough to congest:

   | design | iter_prov tail | unrouted |
   |---|---|---|
   | gcd | → 0 (converges) | 80 nets |
   | picorv32 | 2,238 → 1,099 (converging) | 1,731 nets |
   | aes | 680,430 ×5 identical | 3,267/9,039 guided |
   | ibex | 621,771 ×4 identical | 3,694/12,129 guided |
   | jpeg | 968,786 ×3 identical | 13,493/46,568 guided |

   `iter_progress` shows the same freeze — jpeg's bad set goes
   `46,568 → 42,053 → … → 41,342 → 41,342`, ~89 % of all nets
   collision-involved through every soft iteration, then mass-fails
   in hard mode.

### 1.1 Why the plateau is structural

The soft-iteration cost of a foreign hit is
`(OCC_PENALTY + hist[i]·HIST_STEP) · k` where `hist[i]` is the
**searching net's** re-queue counter and `k` the distinct foreign
nets on the edge (`hit_verdict`, `docs/e6-drt.md` §7 cost table).
Escalation is per-net, never per-resource: a track segment contested
by fifty nets costs a traversing net exactly what a segment
contested by two costs, and — the plateau mechanism — when ~89 % of
nets sit in `bad` together, every `hist[i]` increments in lockstep
each iteration, so *relative* prices never change, searches replay
identically, and the same collisions reproduce forever. There is no
Pathfinder-style signal that says "this resource is over-demanded";
only "this net keeps losing".

### 1.2 The second gap: attach has no soft pass at all

`neg_attach_stub` (the largest single class on both measured
designs) is not a wave failure — it is `try_pin_paint` refusing
every attach candidate whose access stub or via footprint touches
*any* foreign mark. The comment at the call site is explicit:
"unlike `edge_cost`, emit never gets a soft pass". A corridor
sealed by one foreign net is as final as one sealed by OBS, even
though rip-up could free it next iteration. There is no provisional
attach, no collision record, no re-queue — the pin simply dies
`Unattachable`.

### 1.3 A latent coverage gap this design must close first

Committed metal that is **not a graph edge escapes the
provisional-collision scan entirely**. `probe_collisions` replays
`EdgeProbe`s built from `run.used_edges` — tree wires, via edges,
relaxed vias. The attach/closure paints (`PaintSrc::ProjStub`,
`PaintSrc::Access`, and the `close_self_spacing` fills) merge into
`NetRoute.wires`/`fills` and commit as `Net(own)` marks, but emit
no probes (`EdgeProbe` has only `Wire`/`Stub`/`ViaFp` variants — no
rect-scan form for arbitrary fills). In soft iterations
`try_pin_paint`'s hard check scans the *iteration-start snapshot*,
so two nets can paint the same attach corridor against the same
stale occupancy, both commit, and the overlap is never recorded —
a silent emit-time spacing violation. This is a live correctness
gap independent of the negotiation work (consistent with the
nonzero self-DRC findings on the aes/ibex/jpeg baselines) and
mechanism B below cannot land without closing it.

## 2. Mechanism A — per-resource history cost

Pathfinder-style negotiated congestion: congestion price lives on
the **resource**, accumulates every iteration the resource stays
contested, and is read by every searching edge that can use it.

### 2.1 Resource identity — occupancy cells, not pairwise overlaps

Rev 1 keyed history on the `Collision` overlap tuple
`(layer, line, lo, hi)`; rev 2 moved to intrinsic track-line buckets
but still derived write-side keys from `Hit.lo..Hit.hi`, which
review showed is wrong twice over: gap collisions store `lo > hi`
(the two shape extents do not overlap — only their spacing bands
do), yielding an empty bucket range; and a `Hit` only describes
the mark *as projected onto the scanning candidate's line*, so
charging it leaves the other party's own track cells unpriced —
asymmetric pressure that lets the incumbent keep its resource free
while the challenger pays forever.

The resource is therefore defined on the **occupancy grid itself** —
the same cells `Occupancy::rasterize` projects every committed
shape onto:

```
ResKey { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }
```

- `x_axis`/`line_idx` select one `lines_x`/`lines_y` track array
  slot — the dense index already used by `LayerTracks` (global
  across nets, unlike per-net graph node numbering).
- `seg` buckets the along-line coordinate at per-layer quantum
  `RES_HIST_QUANTUM` (K1, candidate: the layer's minimum track
  pitch). `seg` is **`i32`**, computed with
  `coord.div_euclid(quantum)` — sky130 boundary tracks and unit
  tests produce negative coordinates (met1 `offset_y_dbu = 170`,
  `w/2 + s` bands reach `-40`), and `u32` would wrap them. Bucket
  membership is **half-open**: a shape covering `[lo, hi]` claims
  `lo.div_euclid(q) ..= (hi - 1).max(lo).div_euclid(q)` — matching
  `Occupancy`'s strict-overlap rule, so shapes merely abutting at
  a bucket boundary do not share a cell.
- `shape_cells` always maps the **committed rect**, not the
  `exempt_obs` paint: wires and stubs commit with ±`w/2` square
  endcaps (`[c - w2, d + w2]` along the line, `[t - w2, t + w2]`
  perpendicular — what `commit_route` rasterizes and `scan_wire`
  probes), while `edge_cost`/`scan_stub`/`EdgeProbe::Stub` build
  un-endcapped rects for the obs-exemption test only. Using the
  un-endcapped rect would drop endcap cells from both reads and
  writes.
- One shape maps to a *set* of ResKeys exactly the way `rasterize`
  projects it: every track line inside the shape's `w/2 + s` band
  on both axes × the along-line bucket range of the shape's extent
  on that line. Call this `shape_cells(shape) -> ResKey set`. It
  needs only the shape's rect(s) and layer — no collision partner —
  which is what makes unconditional reads possible (§2.3). Track
  lines are enumerated by `coords_x`/`coords_y`
  `partition_point`, so `line_idx` comes out directly (never from
  `Hit.line`, which is a coordinate).

### 2.2 Store, write side, read side — one symmetric rule

```rust
struct ResHist {
    // read-only & shared during parallel search, like &Occupancy;
    // mutated only in the serial commit/update phase
    // as implemented: BTreeMap<ResKey, u32> — the read path
    // range-scans nonzero cells (`cells_nonzero`) instead of
    // hashing every enumerated cell; see docs/results.md
    // 2026-12-01 drt-res-hist-read-cost entry 2 (K3 resolved)
    map: BTreeMap<ResKey, u32>,
}
```

**Write side** (serial commit phase, inside
`probe_collisions`/`record_hits` where `Hit`s and the committing
shape's paint rect are both available): for every foreign `Hit`,
the demanded cells are the ResKeys covered by the two shapes'
**spacing-expanded** projections —

```
demand(h) = (shape_cells(own ⊕ s) ∩ shape_cells(foreign))
          ∪ (shape_cells(own) ∩ shape_cells(foreign ⊕ s))
```

where `⊕ s` expands the committed rect by the layer's spacing `s`
(not `w/2 + s` — `shape_cells` adds that band itself for line
lookup) and `foreign = hit_bbox(h)`. The expansion is required:
bare `shape_cells(own) ∩ shape_cells(foreign)` is **empty on valid
gap collisions** — e.g. two vias separated diagonally by less than
`s` project onto disjoint track lines (pitch 340 vs `w/2 + s` 210
bands), so their cell sets never intersect even though the hit
fires. With `⊕ s`, nonemptiness follows from the hit condition
itself: the scanned line always lies inside `own ⊕ (w/2 + 2s)`
which is exactly `shape_cells(own ⊕ s)`'s line reach, the foreign
mark's presence on that line puts it inside
`shape_cells(foreign)`'s line set, and the along-line overlap that
fired the hit guarantees a shared `seg` bucket. The two terms are
the two directions of threat — foreign-occupied cells the
committing shape's spacing zone reaches, and committing-shape
cells the foreign spacing zone reaches — so a re-routed foreign
net pays history on *its own* track cells next iteration:
symmetric pressure, no incumbent exemption. All
demand keys collect into a deterministic `BTreeSet<ResKey>` per
iteration — deduped across hits, edges, and nets, so one contested
cell costs one increment per iteration regardless of how many
pairs hit it (fixes the rev-1/2 multi-`scan_rect` over-count).
`Hit.x_axis`/`Hit.line` are not needed for keys at all; `layer`
comes from the hit/paint — except for one boundary case: the
`demand(h)` intersections are guaranteed nonempty by the hit
condition *only when the scanned track line lies strictly inside
`shape_cells(own ⊕ s)`'s line window*. `scan_rect` queries lines
with **inclusive** bounds while `rasterize`/`shape_cells` use
**strict** bounds, so a hit on a track exactly at the window edge
can produce an empty intersection. For that case, `demand(h)`
additionally unions the ResKeys on the hit's own scanned line
(`Hit.line` coordinate → `line_idx` via `coords_*`
`partition_point`, `Hit.x_axis` selects the array) covering the
clamped along-overlap interval — every hit records ≥1 key.

**Read side**: `edge_cost` computes `shape_cells` of the candidate's
committed shape — the wire paint rect for in-plane edges, each via
rect plus the `RelaxedVia` implied stub legs (`scan_stub` already
knows their rects) for via edges — and adds:

```
RES_HIST_STEP · Σ_{distinct ResKey r ∈ shape_cells(edge)} res_hist[r]
```

to **every** candidate edge in soft iterations — occupied or not.
Concretely: `edge_cost` computes the covered ResKey set once per
call (in-plane: the committed wire rect with square endcaps; via/
relaxed: each via rect on its layer plus the `RelaxedVia` implied
stub legs' committed rects) and adds the term **after**
`hit_verdict` returns `Some` — blocked edges skip the lookup.
The addition is gated on **`!hard && mode == OccMode::Enabled`**:
the hard iteration ignores `res_hist` entirely (it is neither
read nor updated there — see the hard-iteration rule below), and
`OccMode::Disabled` must not even compute the lookups — its early
return inside `hit_verdict` does not cover `edge_cost`, so the
gate must live here. `hard` and `mode` are already `edge_cost`
parameters.
This is the Pathfinder `base + hist` analog and is required,
not optional: every `bad` net is ripped out of `occ` each soft
iteration, so a resource contested purely among `bad` nets shows
zero foreign hits in the snapshot; a hit-conditional read would
never price the very population causing the plateau (rev-1 S1).
Dedup is per distinct key per edge — never per raw `Hit`. Via
footprints enumerate their band lines × buckets (bounded ~10–30
cells); in-plane edges cover ~1–3 buckets typically. As
implemented the read enumerates only *stored* (nonzero) cells in
that window — `cells_nonzero` range-scans the `BTreeMap` — so the
cost is proportional to contested cells near the edge, not the
full band×bucket grid; the write side keeps full-grid
`shape_cells` enumeration because demand discovery needs empty
cells (`docs/results.md` 2026-12-01 entry 2).

`Occupancy`-`Disabled` mode returns `Some(0)` before foreign scans
today and **stays that way** — the resource term lives behind the
same early return, preserving the fail-proof knob's byte-identity
(§5.1).

`RES_HIST_CAP` bounds the *stored per-cell* value; the per-edge sum
multiplies it by the edge's cell count (a via covers ~10–30) and
`extend_once` accumulates `d + ec` unchecked across a path. Worst
case stays under `u32::MAX` at the initial constants
(~30 × 32 × 2^20 ≈ 1e9), but cost accumulation switches to
`saturating_add` as cheap insurance — a saturated cost only ever
makes an edge less attractive, never a wrong route.

### 2.3 Cost formula

```
extra(edge) = (OCC_PENALTY + hist_net·HIST_STEP) · k_foreign
            + RES_HIST_STEP · Σ_{distinct ResKey r ∈ shape_cells(edge)} res_hist[r]
```

The unconditional second term is the resource price; the first is
unchanged per-net history (retained — it still breaks two-net
ping-pong and remains the fairness signal for persistent losers).
Initial `RES_HIST_STEP = HIST_STEP = 8`; sweep {4, 8, 16, 32} (K2).
`RES_HIST_CAP` (initial 1<<20) saturates stored values so
`RES_HIST_STEP · hist` cannot overflow `u32`.

### 2.4 Symmetry: the herd-oscillation hazard and the displacer fallback

Unconditional, symmetric reads fix the *price* gap, but a residual
risk remains: under parallel snapshot search every `bad` net sees
identical `res_hist` prices on a contested-but-empty resource, so
nets with similar cost structures can migrate *together* to the
same alternative and collide there — oscillation between two
resources across iterations (rev-1 S1). Per-net `hist_net`
differentiates only through the `k_foreign` term, which is zero on
empty resources, so it cannot break this tie.

Mitigations, in order of preference:

1. **Measure first**: real designs have heterogeneous pin
   locations, so alternative-path costs differ per net and the
   "herd" is usually partial, not synchronized. K2 sweep on
   gcd + picorv32 shows whether oscillation actually appears in
   `iter_prov` (it would show as a *rising* or non-monotone tail,
   not a plateau).
2. **Displacer rip-up (implemented, `drt-displacer-ripup`)**: the
   K2 sweep's rising `iter_prov` tail fired the trigger, so the
   fallback landed as `RipupMode` on `MazeConfig` —
   `BothParties` (the shipped default, unchanged), `Displacer`,
   and `ResHistOnly` (displacer iff `res_hist_step > 0`), all
   reachable from the CLI as `--ripup-mode
   {both-parties,displacer,res-hist}`. Under `Displacer`, `bad` is
   failed ∪ the committers whose `probe_collisions` recorded ≥1
   foreign `Net`/`Pin` hit (`record_hits`/`probe_collisions` now
   return that flag; the commit loop collects them into a
   `BTreeSet<NetId>`). The *later* committer in `bad` order — the
   net whose probes found foreign marks already in `occ` — is the
   displacer and re-queues; the already-committed foreign party
   keeps its route, so every contested resource retains ≥1
   claimant in `occ` and `bad[i+1] ⊆ bad[i]`. `prov_pins` needs
   no special case: its `a` side is the committer, so the
   directed wire→pin re-queue is preserved by construction.
   `Collision` shape, `prov`/`prov_pins` contents, `iter_stats`,
   and `OccMode::Disabled` byte-identity are unchanged. The
   predicted costs stand and are measured in `docs/results.md`
   (2026-12-01): commit-order bias (earlier-in-`bad` nets win
   contests — deterministic but arbitrary) and *stranded
   victims* (a kept net is never re-evaluated — incumbency
   bias). Ship posture is the card's call; the merged default
   stays `BothParties`.
3. Rejected alternative — sequential rip-up-and-reroute against
   live `occ`: restores pre-rayon semantics and forfeits the
   −70 % `route_ms` win of v0.14.3; not worth it for a price-signal
   problem.

### 2.5 Determinism, memory, iteration budget

- Demand keys are collected in the serial commit phase from sorted
  `BTreeSet`s — deterministic increments; searches read the map
  frozen after the previous iteration (same snapshot discipline as
  `occ`). `&BTreeMap` is `Sync`; output stays thread-count-
  independent.
- Memory O(distinct contested cells) ≈ O(|prov|) — jpeg-scale
  worst case ~1 M keys × ~40 B ≈ 40 MB. K3 resolved as
  `BTreeMap<ResKey,u32>` + `cells_nonzero` range-scan reads (the
  `ResKey` field order is the range order; stored values are all
  ≥1 so presence == nonzero) — the picorv32 profile showed
  per-call enumeration/hash volume, not write-side cost;
  `docs/results.md` 2026-12-01 entry 2 has the numbers.
- **Iteration budget**: `MAX_ITERS = 8` gives 7 soft iterations,
  but history written after soft iteration *k* is first readable
  in iteration *k+1* — so at most **6 units** are ever read during
  soft search (7 stored after the final soft iteration, never
  read). Whether ~6·`RES_HIST_STEP` ≈ 48 of resource price exceeds
  typical detour costs is exactly what K2 measures; if not,
  `MAX_ITERS` is a config constant and can be raised (runtime cost
  roughly linear in soft iterations) — K4, not assumed.
- **Blocker rip-up extension windows** (`drt-neg-attach-stub`,
  generalized by `drt-neg-wave-blockers`, iterated by
  `drt-neg-wave-residual`): on a `displacer` posture, a hard
  iteration that still refuses pins walled by committed `Net`
  routes re-queues the failed nets *and* every named blocker owner
  for `ATTACH_EXT_SOFT_ITERS` (3) soft iterations plus a new hard
  one — `cap += SOFT_ITERS + 1` per fire, at most
  `ATTACH_EXT_MAX_WINDOWS` (= 3 since `drt-blocker-ext-w3`,
  measured: the third window fired on both s4 postures and
  still reduced unrouted nets — picorv32 s4 892→790 at
  +23.5% `route_ms`, gcd s4 17→12 at +20%; `drt-blocker-ext-w4`
  measured the fourth and reverted — it fired at
  `fired_iter=20` on both s4 postures and still bought nets
  (picorv32 790→706 at +34.5%, gcd 12→11 at +18.6%) but gcd's
  marginal yield per added route-second fell to 0.70 nets/s,
  below the pre-registered `G3/4` = 0.97 floor, so the
  negotiation budget stays at 3 windows; `drt-blocker-ext-w4-postb1`
  re-ran the gate on the post-B1 tree with `G3_p` measured
  in-session — the fourth window fired again at
  `fired_iter=20` on both s4 postures, picorv32 s4 fell
  752→659 nets while gcd s4 stayed flat at 10 nets for
  +55–93% `route_ms` (G4_p 0.000 < G3_p/4 1.080 nets/s,
  route-time budget breached, 12 new picorv32 antenna
  nets) → bound stays 3) windows, so
  `iterations ≤ max_iters + 12`. Each window's outcome is recorded
  observationally in `RouteDb.blocker_ext`: per window the owner
  nets' `Moved`/`Recommitted`/`FailedReroute` split against the
  fire-time route hash, plus the surviving kind-2 walls classified
  `Ext*`/`Window*`/`Standing`. The Phase-A census on that report
  is what justified the second window — the first window's walls
  mostly *moved* (picorv32 s4: 290 `ExtMoved` + 45 `WindowNew` vs
  81 `ExtRecommitted`), i.e. rip-up worked but ran out of
  iterations. The records are attribution-only: no routing
  decision reads them and `route_digest` does not hash them.
- **Pocket-interior wave walls** (`drt-neg-wave-frontier-clean`,
  measured, **not shipped** — named residual): the wave-death
  postmortem's `blockers`/`wave_pins` records see only the
  attach-centric 1-hop horizon, so pins walled `wall_hops ≥ 2`
  arcs upstream miscounted as `frontier_clean`. Phase-A
  `WaveDeath`/`PocketWall` records corrected the census
  (picorv32 s4's 288 `frontier_clean` pins are all
  `pocket_clean`; the deaths are `Exhausted` PQ drains, never
  backtrack/budget) and the pre-registered C2 gate measured the
  rip-up case: only **14/288 (4.9%)** of pocket-clean pins'
  primary walls are `Net` owners outside the attach+ext
  universe (8 distinct nets; 229/288 primaries are immovable
  `Obs`) — below the 10% floor, so no pocket-wall owner union
  was added to the extension inputs. The residual mechanism
  and numbers are in `docs/results.md` 2026-12-06; progress
  needs a mechanism that sees past the 1-hop horizon, not
  another window.
- **Post-wave clean-miss tree extension** (`drt-neg-attach-residual`,
  shipped): the `neg_attach_stub` Phase-A census (`AR|` probe
  lines) showed the residual is still `clean_miss`-dominant —
  `OFFER_CLEAN` attach nodes outside the wave-grown tree,
  every pin classified `retryable` (none structural or
  migrant) — split by `ext_hit` into pins whose blocker walls
  entered a rip-up window (418/458 pre-B1, 351/377 post-B1)
  and pins that never did. On `displacer`
  postures the router now grows each failed net's tree toward
  those nodes after the wave loop (`NetRun::extend_clean_miss`:
  best-first from all tree nodes at `edge_cost`, one shared
  `g.nodes.len()`-pop budget, commit only on a provable
  tree-anchored chain). The pass rides the same
  `wave_steer && OccMode::Enabled` offer-table gate as the
  extension windows, so `BothParties`/unsteered routes are
  byte-identical. Measured: picorv32 s4 unrouted 790 → 752
  nets at −17.5% `route_ms` (`neg_attach_stub` 458 → 377
  pins), gcd s4 12 → 10 nets; antenna improved on picorv32 s4
  (122 → 110 violating nets / 156 → 137 pins) with +1
  intra-net `met1.2` DRC finding vs the s4 baseline — the
  delta is recorded in `docs/results.md` 2026-12-07.
- **Post-B1 `neg_wave` residual — named, no mechanism**
  (`drt-neg-wave-postb1`, measurement-only): the wave-side
  `NW|` census decomposed the grown `neg_wave*` population
  (1,620 pins on picorv32 s4, all `Exhausted`) into
  `pocket_geometric` 1,022 (immovable `Obs`-class walls) /
  `window_exhausted` 559 (covered kind-2 walls) /
  `ripupable` 39 (all `pocketwall`-sourced uncovered kind-2
  owners) / `unattributed` 0. Non-actionable classes
  dominate, so the pre-registered gate landed D1: the
  residual is mostly fixed blockages no rip-up window or
  wall-input widening can move; `w4 owners=1030` records
  that a 4th window would fire but K5 was never measured.
  Numbers in `docs/results.md` 2026-12-07.
- **s4 DRC/antenna attribution — named, no mechanism**
  (`drt-s4-drc-regression`, measurement-only): the eval-era
  aes s4 finding regression (3 → 9) decomposes into
  extension-window churn — 6/9 new findings sit on `EO|`
  owner nets (vs the 37 % owner∩routed base rate) and all 3
  resolved findings are owner nets — plus `met1.6`/`met3.6`
  area findings co-located with logged `area_residual`
  regions. The churn class is already flat on HEAD (probe
  leg 3 → 3 vs default); the antenna delta is mostly
  coverage/composition (54/72 new violating nets were
  unrouted under default) with a diffuse `changed_both`
  residual, and a res-hist window-gate candidate was refuted
  by the `res` census (`cells_write` declines monotonically,
  no window-phase spike). Numbers in
  `docs/results.md` 2026-12-07.
- **jpeg `capped@2` residual census — named, no mechanism**
  (`drt-jpeg-residual-census`, measurement-only): the first
  `probe_unrouted` census on jpeg (s4+displacer
  `--max-iters 2`; 4,123 unrouted nets / 22,302 failed pins,
  routes byte-identical to the committed CLI DEFs) decomposes
  `neg_wave*`-dominant — 17,063 pins (76.5 %), of which
  `pocket_geometric` 12,927 / `window_exhausted` 3,854 /
  `ripupable` 282 / `unattributed` 0 — the same
  immovable-wall floor shape as picorv32's post-B1 census at
  ~4× scale (`NW| pocketwall` k0=14,149 of 17,063 = 82.9 %
  `Obs`). `ripupable` is 1.3 % of the residual — below the
  picorv32 4.9 % gate floor; `window_exhausted` is a
  meaningful 17.3 % and `w4 owners=9,313` says a 4th window
  would fire — the largest w4 input measured — recorded as a
  named follow-up (`drt-blocker-ext-w4-jpeg` candidate; the
  w4 bound stays 3 per `drt-blocker-ext-w4-postb1`, and each
  jpeg s4 leg costs ~4 h). The `geom_*` floor is pin-identical
  across postures (4,284 pins). Numbers in
  `docs/results.md` 2026-12-08.
- `route_digest` will move; goldens regenerate via the committed
  scripts per AGENTS.md §2.

## 3. Mechanism B — provisional attach

Gives the attach stage the same soft/hard contract the wave
already has: foreign `Net`/`Pin` marks are a *price*, `Obs`/
`ObsPin` remain hard blocks.

### 3.1 Probe coverage first (prerequisite)

Extend probe extraction so every committed non-edge paint emits
`EdgeProbe`s:

- Attach elements (`ProjStub` legs, `Access` via footprints +
  stubs): the geometry `try_pin_paint` already computes for its
  hard check maps onto `EdgeProbe::Stub`/`ViaFp`.
- `close_self_spacing`/closure **fills**: `EdgeProbe` has no
  rect-scan variant, so add `EdgeProbe::Rect { l: u8, r: RectDbu }`
  replayed via `occ.scan_rect` — fills are committed during
  iterations and can genuinely collide.
- Post-loop `patch_net_min_area` fills are **out of scope**: they
  run serially against live `occ` after the rip-up loop and emit
  `WireSeg`s, not `fills` — they never produce snapshot collisions.

**Emission point matters**: attach/closure probes are built **after
the `try_pin_paint`/`close_self_spacing` `'outer` loop reaches
`ClosureResult::Done`**, from the surviving `elem[pi]` entries and
the accepted fills — alongside the existing `run.used_edges` probe
loop, not inside `try_pin_paint`. A candidate painted provisionally
and then rejected by `close_self_spacing` (`ClosureResult::Reject`
→ `remove_paint` + retry) must leave no probe behind, or
`probe_collisions` records phantom collisions on metal that was
never committed, corrupting both `prov` and `ResHist`.

Without this, provisional attaches commit silently and mechanism B
emits real violations — and today's soft-mode attach/closure
overlaps (the §1.3 gap) stay invisible. This is a correctness fix
on its own and lands first, independently verifiable: after it,
`prov_collisions` counts include attach/closure hits.

### 3.2 The provisional rule

`try_pin_paint` gains the iteration context it lacks today —
`hard`, `mode`, the net's `hist`, and `&ResHist` — through
`route_one_net`, which already carries `hard`/`mode`/`hist` for the
wave. Provisional attach is enabled **only when
`!hard && mode == OccMode::Enabled`**: `OccMode::Disabled` runs its
iterations with `hard = false` but skips `probe_collisions`
entirely, so a provisional attach there would commit foreign
violations that are never recorded or re-queued — breaking both
byte-identity (§5.1) and the §3.3 invariant. Under `Disabled`,
`try_pin_paint` keeps today's unconditional foreign-mark block.

In **soft enabled** iterations:

- A candidate refused *only* by foreign `Net`/`Pin` hits becomes
  **provisionally attachable**: paint it, emit its probes (§3.1),
  mark the pin connected.
- Candidates refused by `Obs`/`ObsPin` are still skipped —
  immovable blockage is not negotiable.
- Candidate score = the **full** edge extra-cost formula applied to
  the candidate's foreign hits and covered cells:
  `(OCC_PENALTY + hist_net·HIST_STEP) · k_foreign +
  RES_HIST_STEP · Σ res_hist[shape_cells(candidate)]`, per-resource
  deduped.
- **Candidates are pooled across both attach classes**: today
  `try_pin_paint` runs the `Proj` loop then the `Access` loop with
  an early return, so a provisional `Proj` candidate would beat a
  clean `Access` one. v1 gathers every admissible untried `Proj`
  (shape × in-tree attach node, `x == cx || y == cy`,
  `mask.seg_allowed`) and `Access` (in-tree landing, untried arc)
  candidate into one list ordered lexicographically by
  `(k_foreign > 0, score, Proj-before-Access, original order)` —
  clean strictly precedes provisional regardless of score (a clean
  candidate spanning history-priced buckets can outscore a
  provisional one numerically; the flag dominates), `Proj` wins
  score ties to preserve today's preference, and the first
  candidate whose paint survives `close_self_spacing` connects.
- **Tried-set discipline**: only *immovable* refusals consume
  tried entries — `Obs`/`ObsPin` hits insert `tried_proj` and
  `tried_arc`. (`tried_proj` insertion on immovable hits exists
  today; `tried_arc` insertion on `Obs`/`ObsPin` is **new** —
  today the Access loop only `continue`s on blocked hits and
  `tried_arc` is populated solely on `ClosureResult::Reject`.)
  Foreign-hit candidates are evaluated
  provisionally, not skipped, so they never consume a try by
  scoring alone; a candidate whose paint is accepted and then
  rejected by `close_self_spacing` (`ClosureResult::Reject`) does
  consume its try so the retry advances to the next candidate —
  otherwise the same candidate re-paints and re-Rejects forever.
- `stub_blocked` now means "no candidate cleared even
  provisionally" — `Unattachable` keeps its meaning for true
  seals. **Recorded edge case**: a pin whose only candidate is
  clean of `Obs` but whose self-spacing notch fill is
  foreign-blocked can still die `Unattachable` via
  `close_self_spacing` `Reject` — provisional attach does not
  cover fill-level blockage; named, not hidden.

In the **hard** iteration nothing changes: foreign marks block,
provisional attach does not exist, unresolved pins fail named.

### 3.3 The safety invariant

Every provisional attach must record ≥1 provisional `Collision`
against live occupancy at commit — the same `probe_collisions`
path as edge probes (§3.1 makes this possible). The re-queue
semantics differ by hit kind and are already correct:

- foreign `Net` hits → canonical net×net `prov` → **both**
  parties enter `bad` under `RipupMode::BothParties` (the
  default); when the displacer rule is active
  (`RipupMode::Displacer`, or `ResHistOnly` with
  `res_hist_step > 0`), only the committing net re-queues — §2.4;
- foreign `Pin` hits → directed `prov_pins` → only the attaching
  wire net `a` re-queues (`b` is an immovable port) — identical
  under every `RipupMode`, since `a` is the committer and lands
  in the displacer set by construction.

Either way the attaching net is re-queued, so a provisional attach
can never survive to emit unresolved: negotiation clears it, or
the hard iteration blocks it and the pin lands in the unrouted
report. This invariant is also what makes §3.1 mandatory, not
optional — and what makes the `OccMode::Enabled` gate in §3.2
mandatory.

### 3.4 Attach-cost-aware wave steering — implemented, default-on

Rev-1 review (S1) showed a deeper limit: the wave
(`extend_once`) connects a pin as soon as *any* attach node enters
the tree, and `try_pin_paint` only sees candidates landing on
in-tree nodes — so when the first-reached attach corridor is
contested, alternative attach nodes behind it are never explored,
and no attach-side score can steer the wave toward them.

**Landed as `drt-wave-steer` (v0.17.2; default-on since
`drt-wave-steer-default`, v0.18.0).** `extend_once`'s
relaxation now charges `attach_w[to]` — the cheapest §3.2 attach
offer (`attach_offer`, a `try_pin_paint` mirror restricted to one
node) over the round's unconnected attachable member pins — so the
wave's first-target-pop means cheapest *path+attach*. Nodes with
no admissible candidate pay `ATTACH_BLOCK_PRICE` (last-resort,
never unreachable); gates mirror `try_pin_paint` exactly
(`!hard && OccMode::Enabled`, `res_active` for the res-hist term).
`OccMode::Disabled` never builds the offer table — byte-identical.
Details: `kurena/tasks/drt-wave-steer/design/{model,api}.md`;
measurement: `docs/results.md` 2026-12-01.

**Measured outcome (gcd + picorv32, release): the mechanism works
and the cost model does not scale — shipped opt-in.** On gcd the
steered route rescued 10 nets (199 routed / 70 unrouted vs 189 /
80) with identical `iter_progress`/`iter_prov`, but `route_ms`
grew ≥16× — soft iterations were untouched (`steer_paid=0`
everywhere offers were uniform-clean) while the hard iteration's
all-`ATTACH_BLOCK_PRICE` frontier forced full-graph settles per
wave round. On picorv32 (`drt-wave-steer-picorv32`, v0.17.3) the
census benefit is larger — 1,814 vs 2,137 unrouted nets (−15.1 %),
`neg_attach_stub` 1,539→1,077 probe pins — at 2.89× `route_ms`
(9.80M vs 3.39M ms same-session): two giant hard-iter nets alone
burned ~91 min of frontier flooding (`net[4958]`: 1,853 nodes,
4,318.9 s — cost follows frontier dynamics, not graph size). A gcd
`ATTACH_BLOCK_PRICE` sweep {4096, 16384, 65536, 1048576} was flat —
identical census and iter series at every price, `route_ms` within
−6.4 %/+2.2 % of the control (`steer_paid` scales
∝B; the blocked set is price-invariant), so the shipped `1<<16`
stands and no smaller-B confirm leg was warranted. Soft-iteration
`iter_progress`/`iter_prov` are *identical* to the unsteered
same-session leg (both sit in the 6261/378,248 fixed point — the
earlier recorded decaying series predates `drt-attach-probes`).
Shipped **opt-in** (`--wave-steer`,
default `false`); a bounded-surcharge or windowed-steering variant
remains the named follow-up — the flood is structural, not
price-proportional.

**Bounded variant landed and measured (`drt-wave-steer-bounded`,
v0.17.8) — opt-in confirmed.** `SteerSurcharge::RelativeMin` (the
shipped steered mode, `--steer-surcharge relative-min`) subtracts
the round's minimum attach offer from every target's surcharge
before charging (`attach_surcharge_table`), so a uniform-offer
round — the all-`ATTACH_BLOCK_PRICE` hard-iteration flood above —
carries zero surcharge and its settled A* frontier degenerates to
the unsteered one. The subtraction is a per-round constant, so
`argmin(path + offer)` and the route are bit-identical to the
unbounded `Absolute` semantics (`--steer-surcharge absolute`
reproduces them); only the settled-frontier cost is bounded. The
structural bound: settle count per `extend_once` round is the A*
frontier to `min_t(path_t + offer_t − min_offer)` — read off
`phases.pq_pops` / `SlowNet.pops` under `GRUS_DRT_TIMING` — not a
price level. `steer_paid`/`steer_blocked` recover the raw charge
(`w[v] + base`) so the census stays comparable across modes.
`steer_surcharge` is dead config unless `wave_steer` builds the
offer table.

Measured (2026-12-02, `docs/results.md`): route-identity holds
bit-for-bit — gcd `0x9e55ce1b47630d34` and picorv32
`0x8d2f2d7cd8944174` reproduce the unbounded steered digests,
census benefit retained (picorv32 4,930/1,814 vs OFF 4,607/2,137),
the wave flood is gone (picorv32 iter-8 `wave` 64.6 s at
OFF-scale; `route_ms` 9,795,082 → 4,180,557 vs unbounded). But the
same-session BO denominator puts bounded `route_ms` at **5.10×**
OFF (819,537 ms) — the residual is iter-8 `closure` 3,420.7 s
(`try_pin_paint` on steered attaches), not the frontier. Per the
pre-registered gate (`decision.md` §1, ≤1.5×) the default did
**not** flip at that time: `wave_steer` stayed `false`, and
`--wave-steer` selected the bounded variant instead of the 2.89×
unbounded one. `drt-closure-cost` (v0.17.9) then removed the
iter-8 `closure` residual output-invariantly — same-session
steered/OFF `route_ms` ratio 5.10× → 1.09×, all gate rows green —
and `drt-wave-steer-default` (v0.18.0) flipped the default:
`MazeConfig::default()` and the bare CLI argv now route steered
(`RelativeMin`), `--no-wave-steer` reproduces the pre-flip OFF
route byte-identically. Iteration-scoped steering (soft iters
only) remains the named contingency if a future card wants the
census win cheaper.

## 4. Interaction and sequencing

- **A before B.** Mechanism A is self-contained (store + cost term
  + iteration-end update) and directly attacks the measured
  plateau. B's candidate scoring consumes `res_hist`, and B's
  probe extension is independently valuable — but B's negotiation
  benefit is largest once contested corridors actually get
  expensive.
- Both feed the same `ResHist`: attach-provisional collisions and
  wave collisions are the same demand signal on the same cells.
- `neg_attach_port` (topo-stage refusal by a foreign io-port `Pin`
  band, 0 pins on both measured designs) is **out of scope** — it
  would need `project_attach`-time negotiation, a third site.
  `geom_*` classes are geometry and untouched by this design.

**jpeg tail attribution** (perf-drt-jpeg-2, measured on the
steered + closure-fixed baseline — `docs/results.md` 2026-12-02
legs R1–R3/B1): the `bad`/`failed` series on jpeg is a
**plateau/fixed-point reached after iter-1**, not
iteration-starved convergence and not rip-up oscillation. R3
(`--max-iters 3`, steered, B0) shows iter-2 soft reproducing
iter-1's census exactly (`bad=43,142 failed=1,707
prov=1,326,557`) while doing different work (`pq_pops` +37 %),
and iter-3 hard reproducing the iter-2-hard counters and DEF
byte-for-byte — iter-2's soft commits were fully transient.
Mechanisms: (a) `bad` volume is owned by
`RipupMode::BothParties` re-queue — iter-1's snapshot searches
cannot see same-iteration commits, `probe_collisions` catches
them at commit → `prov`=1,326,557 provisional collisions → both
parties of every collision re-queue → 43,142 of 46,568 guided
nets (92.6 %) enter `bad` every iteration, and the identical
census iter-1→iter-2 shows the re-queue regenerates the same
set under snapshot occupancy. (b) The 12,647-net residual is a
foreign-metal reach floor — predominantly nets whose wave died
against committed foreign `Net` marks on met1/met2
(`unrouted_blockers l1Net=8,361 l2Net=1,474` vs Obs/ObsPin
≈2.6 K): congestion negotiated as far as hard pricing + steer
allowed — not geometric seal and not attach-window failure
(`Unattachable`=6,106 is the smaller class). (c) Steer on the
soft arm is real but negligible — iter-2 `foreign_pooled=80
steer_paid=3,296` vs the hard arm's 533.5 M: offers degenerate
under snapshot occupancy (few attach candidates see foreign
`Net` marks), so steering cannot prevent the provisional
collisions that generate `bad`. Consequence: soft iterations
past iter-1 are census-inert on jpeg; further reduction needs
a different negotiation regime (opt-in knobs —
`--ripup-mode displacer`, `--res-hist-step 4` — unmeasured
here) or router-capability work, not more of the same loop.

## 5. Verification plan

Per AGENTS.md §2 — reference comparison and honest measurement:

1. **Unit/integration**: existing `tests/drt.rs` legs on gcd and
   picorv32. Expected moves, recorded not assumed: `unrouted` nets
   and per-pin `RootCause` decomposition shift from
   `neg_wave`/`neg_attach_stub` toward geometric/residual; pinned
   digests and goldens regenerate via `generate_drt_ours.sh` /
   `check_drt_ours.sh`; `OccMode::Disabled` must stay
   byte-identical — it skips the resource term (§2.2) *and* keeps
   unconditional foreign-mark blocking in `try_pin_paint` (§3.2).
2. **Plateau metric**: `iter_stats.prov_collisions` per iteration —
   acceptance is a *descending or shrinking* tail where
   aes/ibex/jpeg currently print identical values; a *rising* tail
   is the herd-oscillation signal that triggers §2.4-fallback.
3. **Scale baselines**: rerun the committed invocation on aes
   (~22 min) and ibex (~63 min); jpeg (~30 h) optional — its
   plateau is already documented. Record `route_ms`, peak RSS,
   unrouted census, self-DRC findings in `docs/results.md`.
   Watch hard-iteration wall time: mechanism B enlarges the
   provisional-attach population, and hard mode is serial — the
   jpeg high-fanout cluster already cost ~8,400 s.
4. **Probe re-run**: `drt::probe` on picorv32 before/after — the
   negotiation share should fall; any *new* residual classes are
   named, not smoothed.

## 6. Constants and knobs

| name | initial | meaning |
|---|---|---|
| `RES_HIST_STEP` | 8 (= `HIST_STEP`) | cost added per unit of resource history per covered cell |
| `RES_HIST_CAP` | 1<<20 | saturation bound on stored history |
| K1 `RES_HIST_QUANTUM` | layer min track pitch | along-line bucket width (`i32`, `div_euclid`) |
| K2 step sweep | {4, 8, 16, 32} | pick on gcd + picorv32 unrouted/route_ms |
| K3 store layout | `BTreeMap` + `cells_nonzero` | landed — nonzero range-scan reads; dense `Vec` per line×seg remains the fallback if profiling ever shows it hot |
| K4 `MAX_ITERS` | 8 | raise only if K2 shows ≤6 readable units insufficient |

## 7. Open questions

- Does per-resource history need a present-cost analog
  (`pres_fac · current_occupants`) to avoid over-detour on
  resolved-early resources? Defer until K2 sweep shows the shape.
- Should `res_hist` also price `Pin(foreign)` (io-port) hits in the
  wave? Spec says yes (uniform rule — the demand side already
  records `prov_pins`); measure whether it moves
  `neg_attach_port`-adjacent pins or just adds noise.
- Displacer rip-up (§2.4 fallback): victim-stranding bound — a
  kept net whose resources accumulate high `res_hist` never
  re-evaluates; acceptable as incumbency, or does it need a
  periodic both-party rip? The mechanism landed opt-in
  (`drt-displacer-ripup`); the measured verdict — including
  whether victim-stranding regresses the unrouted census — is in
  `docs/results.md` 2026-12-01 and feeds the card's posture
  decision.
- `Collision`'s missing `x_axis` aliases two resources on one
  layer in the *report*; harmless for counts, noted for anyone
  keying off `RouteDb.collisions` later. The ResHist demand set
  does not share this aliasing (keys come from shape geometry,
  which knows its axis).
