# model — ResKey, quantum, shape_cells, demand(h)

Model of record for the mechanism. The arithmetic mirrors
`Occupancy::rasterize`, `scan_wire`, `scan_rect`, `hit_bbox`, and
`commit_route`; all coordinates are DBU `i32`. The spec of record is
`docs/e6-negotiation.md` §2.1–2.2. §1, §3–§6 describe the landed
mechanism (checkpoint `0686813` + `f4e596a`); §2 is updated for the
per-axis quantum this revision lands (`decision.md` §5).

## 1. ResKey

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ResKey {
    layer: u8,
    /// `true` selects `lines_x`/`coords_x` (vertical lines; the
    /// along-line coordinate is y) — identical convention to
    /// `Mark.x_axis`/`Hit.x_axis`.
    x_axis: bool,
    /// Dense slot into `coords_x[layer]`/`coords_y[layer]` — never a
    /// coordinate (`Hit.line` is resolved through `partition_point`
    /// only for the §5 fallback).
    line_idx: u32,
    /// Along-line bucket at `quantum[layer][axis]`, `coord.div_euclid(q)`.
    seg: i32,
}
```

`Ord`/`Hash` give the deterministic `BTreeSet` iteration and
`HashMap` keys the spec requires; field order fixes the sort order.
`i32` is load-bearing: sky130 offsets put track coordinates below 0
and `u32` would wrap them.

## 2. Per-layer, per-axis quantum (updated)

`ResHist::new(tech, tracks, step)` computes
`quantum: Vec<[i32; 2]>` parallel to `tech.routing_layers`:

```
quantum[l][0] = min positive consecutive diff over tracks_x[l]
                | fallback: pitch_x_dbu.max(1)
quantum[l][1] = min positive consecutive diff over tracks_y[l]
                | fallback: pitch_y_dbu.max(1)
```

- **Per-axis, not merged.** The landed version diffed the merged
  `tracks_x ++ tracks_y` list; on split-pitch layers (sky130 li1
  pitches 460/340) interleaved grids yield diffs far below either
  axis pitch (~60 DBU), multiplying `seg` buckets and `ResKey` count
  per rect — the review medium, a plausible contributor to the
  picorv32 `commit=` 7.7×. Each axis now gets its own along-line
  granularity: `x_axis = false` cells (horizontal lines, along-line
  x) bucket at `quantum[l][0]` (tracks_x-derived); `x_axis = true`
  cells (vertical lines, along-line y) bucket at `quantum[l][1]`
  (tracks_y-derived).
- Source stays the coordinate lists, not the LEF `PITCH` fields:
  `drt::tracks::layer_tracks` merges LEF `TRACKS` and DEF `TRACKS`,
  and DEF `TRACKS` can override LEF pitch — the lists are the grid
  the router actually walks. On sky130 the LEF side is empty, so the
  lists are the DEF grid at exact pitch.
- A list with <2 coordinates has no measurable gap → that axis's
  tech-pitch fallback, then a floor of 1 DBU. The fallback is
  unreachable on real PDKs but keeps `div_euclid` total.
- This sharpens the spec's "layer min track pitch" to *per
  along-line axis* — the merged reading was the medium's defect.
  Only opt-in (step > 0) cell geometry moves; the shipped step-0
  route cannot change.

## 3. shape_cells — the rasterize projection

The spec name `shape_cells` is `ResHist::cells` in code:

```rust
fn cells(&self, occ: &Occupancy, layer: u8, r: &RectDbu,
         out: &mut Vec<ResKey>);
```

Guards: `layer as usize >= self.quantum.len() ||
layer as usize >= occ.coords_x.len()` → return. Non-routing layers
never reach here (via loops already filter `DrcLayer::Routing`), but
the bound is cheap insurance at a boundary.

Per layer `l`, `(w2, s) = (occ.halfw[l], occ.spc[l])`, and `q`
selected per arm from `self.quantum[l]`:

**`x_axis = true` (`lines_x`, vertical lines at `coords_x`):**

```
a = coords_x[l].partition_point(|&t| t <= r.xl - w2 - s)
b = coords_x[l].partition_point(|&t| t <  r.xh + w2 + s)
q = quantum[l][1]   // along-line y → tracks_y-derived
for i in a..b:
    for seg in r.yl.div_euclid(q) ..= (r.yh - 1).max(r.yl).div_euclid(q):
        out.push(ResKey { layer, x_axis: true, line_idx: i as u32, seg })
```

**`x_axis = false` (`lines_y`, horizontal lines at `coords_y`):** the
same with `yl/yh` in the band predicates and `xl/xh` in the bucket
range, `x_axis: false`, `coords_y`/`lines_y`, `q = quantum[l][0]`.

This is `rasterize` verbatim minus the `Interval` payload: identical
`partition_point` bounds (strict `w2 + s` band — `<=` start, `<` end),
identical per-line slot indexing, and the along-line extent is the
rect's own `[lo, hi]` on that axis.

**Half-open buckets** — `[lo, hi]` claims
`lo.div_euclid(q) ..= (hi - 1).max(lo).div_euclid(q)`: bucket `b`
covers `[b·q, (b+1)·q)`, so shapes merely abutting at a bucket
boundary share no cell. The `.max(lo)` keeps a degenerate `lo == hi`
extent at one bucket — `cells` must always emit ≥1 seg per covered
line or the cell would be invisible to both sides.

**Committed-rect discipline** (`e6-negotiation.md` §2.1): callers pass
the *committed* rect — wires/stubs with ±`w/2` square endcaps
(`span_rect`, the rect `commit_route` rasterizes), via rects as
placed, `RelaxedVia` implied stub legs via `stub_committed_rect`,
and post-merge `EdgeProbe::Rect` fill rects as `r` verbatim. The
un-endcapped `exempt_obs` paint never feeds `cells`.

## 4. ResHist store

```rust
#[derive(Default)]
pub(crate) struct ResHist {
    map: HashMap<ResKey, u32>,
    quantum: Vec<[i32; 2]>,   // §2, indexed by layer then axis
    step: u32,                // configured price; 0 disables both sides
}

pub const RES_HIST_STEP: u32 = 4;         // K2 sweep pick — opt-in, not default
pub const RES_HIST_STEP_DEFAULT: u32 = 0; // shipped default (posture B)
pub const RES_HIST_CAP:  u32 = 1 << 20;   // per-cell stored-value cap
```

- `Default` = empty map, empty quantum, `step = 0` — `pricing()` is
  false, so probe/test call sites that pass it cost nothing, and the
  shipped default route is bit-identical to the pre-change baseline.
- `enabled()` = `step > 0` — the **write-side** gate (demand is
  collected from iteration 1 even while the map is still empty).
- `pricing()` = `enabled() && !map.is_empty()` — the **read-side**
  gate; iteration 1 and every `step = 0` run skip enumeration and
  lookups entirely.
- `get(k) -> u32`: `map.get(k).copied().unwrap_or(0)`.
- `apply(&BTreeSet<ResKey>)`: the iteration-end `for k in demand {
  bump(k) }`, where `bump` saturates at `RES_HIST_CAP`. Dedup lives in
  the caller's `BTreeSet`, so one contested cell costs exactly one
  increment per soft iteration regardless of hit count.

`&ResHist` is `Sync` (plain data) — shared across the parallel
snapshot search exactly like `&Occupancy`; mutated only by
`route_prepared`'s serial commit tail.

## 5. Write side — demand(h)

For every **foreign** hit (`Occupant::Net(m)`/`Pin(m)` with
`m != own.0` — the same filter `record_hits` applies; `Obs`,
`ObsPin`, and own-net hits contribute nothing), on the hit's layer
with `s = occ.spc[layer]`:

```
own      = committed rect of the committing probe on this layer
own_s    = shape_cells(own ⊕ s)      // ⊕ s: expand rect by s all sides
foreign  = hit_bbox(h)               // the foreign committed rect
foreign_s= shape_cells(foreign ⊕ s)
demand(h) = (own_s ∩ shape_cells(foreign))
          ∪ (shape_cells(own) ∩ foreign_s)
          ∪ fallback(h)              // only when the two terms are ∅
```

`⊕ s` expands the rect by the layer spacing `s` on all four sides —
*not* `w/2 + s`; `cells` adds the `w/2 + s` band itself for line
lookup. The expansion makes the intersection nonempty on valid gap
collisions (diagonal vias whose bare cell sets are disjoint but whose
spacing bands meet), and the two terms are the two directions of
threat — symmetric pressure, so a re-routed foreign net pays history
on *its own* track cells.

**Post-merge probe coverage**: dev's `EdgeProbe::Rect { l, r }`
(attach/closure fills) computes `own = r` — the fill rect is the
committed shape verbatim. Every probe class feeds demand; spec
§2.2's every-foreign-Hit rule has no carve-out (`merge.md` rule 5).

**Fallback** — `e6-negotiation.md` §2.2's boundary case:
`scan_rect`/`scan_wire` query lines with *inclusive* bounds while
`rasterize`/`cells` use *strict* bounds, so a hit on a track exactly
at the window edge can empty both intersections. When they are empty:

```
line_idx = coords_{h.x_axis ? x : y}[h.layer]
            .partition_point(|&t| t < h.line)   // h.line ∈ coords by construction
(a, b)   = (min(h.lo, h.hi), max(h.lo, h.hi))    // gap hits store lo > hi
segs     = a.div_euclid(q) ..= (b - 1).max(a).div_euclid(q)
fallback = { ResKey { layer: h.layer, x_axis: h.x_axis, line_idx, seg } }
```

One `ResKey` per seg on the hit's own scanned line — every hit then
records ≥1 key. `Hit.x_axis`/`Hit.line` are used **only** here;
keys otherwise come from shape geometry. The fallback's `q` is
`quantum[l][h.x_axis as usize]` — the same per-axis pick `cells`
makes (`h.x_axis` names the scanned line's orientation, so the
along-line axis and the quantum index coincide).

**Aggregation and cache**: all demand keys of an iteration collect
into one `BTreeSet<ResKey>` (`route_prepared`'s `res_demand`, declared
inside the iteration loop beside `prov`/`prov_pins`) — deduped across
hits, probes, edges, and nets. `ResHist::apply(&res_demand)` runs once
in the serial tail after `iter_stats.push` and the `if hard { break }`
— soft iterations only. Under `OccMode::Disabled` `probe_collisions`
is never called so the set stays empty; under `step = 0`
`enabled()` is false so demand is never collected.

`record_hits` computes the committing probe's `(plain, ⊕s)` cell sets
lazily on the first foreign hit (`own_cells`). Foreign committed
rects recur across the hits of one scan, so `fcache:
HashMap<(layer, xl, yl, xh, yh), (BTreeSet, BTreeSet)>` (the
`CellPairCache` alias) lives inside the call — semantics-preserving
(same demand sets), motivated by the picorv32 `commit=` 7.7×
measurement (`measurement.md` §5). The route-level `(layer, rect)`
cache is still deferred.

## 6. Read side — the edge term

```
extra(edge) = (OCC_PENALTY + hist_net·HIST_STEP) · k_foreign
            + step · Σ_{distinct ResKey r ∈ shape_cells(edge)} res_hist[r]
```

- `shape_cells(edge)` is the **union** over the edge's committed
  rects — in-plane: one `span_rect`; strict via: the pair-default
  routing rects; relaxed via: those **plus** both implied stub legs.
  Post-merge attach probes do not reach `edge_cost` (they are
  commit-time `EdgeProbe`s, not search edges). Distinct-key dedup
  across the edge's rects matters: a relaxed via's stub and
  footprint can share cells on the lower layer.
- The term is added **after** `hit_verdict` returns `Some` —
  `Obs`/foreign-`ObsPin`/hard-blocked edges return `None` and skip
  the map lookups entirely. Occupied-but-not-blocked edges and clean
  edges get the term identically — the unconditional read is required
  because every `bad` net is ripped out of `occ` each soft iteration,
  so contested-but-empty resources show zero foreign hits.
- Gate: `!hard && mode == OccMode::Enabled && res_hist.pricing()`.
  Hard mode neither reads nor updates; `Disabled` returns `Some(0)`
  inside `hit_verdict` before the foreign-net cost scan, and
  `res_active` is false so `cells` never enumerates. `pricing()`
  being false under `step = 0`/empty map gives iteration 1 and the
  shipped default the same skip for free.
- Arithmetic safety: per-edge sum ≤ ~30 cells × `RES_HIST_CAP`
  ≈ 3.1e7, × `step` ≤ 32 ≈ 1e9 < `u32::MAX`; computed with
  `saturating_add`/`saturating_mul`, and `extend_once`'s
  `d + ec` accumulation is `saturating_add` — a saturated cost only
  ever makes an edge less attractive.
