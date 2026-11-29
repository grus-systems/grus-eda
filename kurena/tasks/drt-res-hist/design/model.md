# model — ResKey, quantum, shape_cells, demand(h)

The arithmetic of `docs/e6-negotiation.md` §2.1–2.2, pinned to the
code it mirrors (`Occupancy::rasterize`, `scan_wire`, `scan_rect`,
`hit_bbox`, `commit_route`). All coordinates are DBU `i32`; all
bucket indices are `i32` via `div_euclid` (negative track coordinates
occur — sky130 met1 `offset_y_dbu = 170` with `w/2 + s` bands reaching
below 0 — `u32` would wrap them).

## 1. ResKey

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct ResKey {
    pub layer: u8,
    /// `true` selects `lines_x`/`coords_x` (vertical lines; the
    /// along-line coordinate is y) — identical convention to
    /// `Mark.x_axis`/`Hit.x_axis`.
    pub x_axis: bool,
    /// Dense slot index into `coords_x[layer]`/`coords_y[layer]`
    /// (never a coordinate — `Hit.line` is a coordinate and is
    /// resolved through `partition_point` only for the §5 fallback).
    pub line_idx: u32,
    /// Along-line bucket at `quantum[layer]`, `coord.div_euclid(q)`.
    pub seg: i32,
}
```

`Ord`/`Hash` derives give the deterministic `BTreeSet` iteration and
`HashMap` keys the spec requires; field order fixes the sort order —
any fixed order is deterministic, no canonicalization needed.

## 2. Per-layer quantum (K1)

`ResHist::new(tech, tracks, step)` computes `quantum: Vec<i32>`
parallel to `tech.routing_layers`:

```
quantum[l] = min positive consecutive diff over
             (tracks_x[l] ++ tracks_y[l])          // merged grid
           | fallback: min(pitch_x_dbu, pitch_y_dbu).max(1)
           | floor:    1
```

- Primary source is the **merged coordinate lists**, not the LEF
  `PITCH` fields: `drt::tracks::layer_tracks` merges LEF `TRACKS`
  and DEF `TRACKS` grids, and DEF `TRACKS` can override LEF pitch —
  the lists are the grid the router actually walks. On sky130 the
  LEF side is always empty so the lists are the DEF grid at exact
  pitch.
- A layer whose two lists hold <2 coordinates total has no measurable
  gap → tech-pitch fallback (`pitch_x_dbu.min(pitch_y_dbu)`, the
  per-axis LEF `PITCH` values `RoutingLayer` already carries).
- Both sources absent/degenerate → `1` DBU. Recorded as unreachable
  on real PDKs (every routing layer declares `PITCH`); it keeps
  `div_euclid` total rather than adding a failure mode.
- The spec's "layer min track pitch" reads as the *minimum* spacing
  on either axis — a single quantum per layer covering both
  orientations, matching `ResKey`'s single `seg` field.

## 3. shape_cells — the rasterize projection

```rust
impl ResHist {
    /// Appends every ResKey the committed rect `r` on `layer`
    /// projects onto — the read-only mirror of `Occupancy::rasterize`.
    /// No dedup inside one call (line × bucket grid is unique by
    /// construction); callers dedup across rects/hits.
    fn cells(&self, occ: &Occupancy, layer: u8, r: &RectDbu,
             out: &mut Vec<ResKey>);
}
```

Guards: `layer as usize >= self.quantum.len() ||
layer as usize >= occ.coords_x.len()` → return (non-routing layers
never reach here — via loops already filter `DrcLayer::Routing` —
but the bound is cheap insurance at a boundary).

Per layer `l`, `(w2, s) = (occ.halfw[l], occ.spc[l])`, `q =
self.quantum[l]`:

**x_axis = true (`lines_x`, vertical lines at `coords_x`):**

```
a = coords_x[l].partition_point(|&t| t <= r.xl - w2 - s)
b = coords_x[l].partition_point(|&t| t <  r.xh + w2 + s)
for i in a..b:
    for seg in r.yl.div_euclid(q) ..= (r.yh - 1).max(r.yl).div_euclid(q):
        out.push(ResKey { layer, x_axis: true, line_idx: i as u32, seg })
```

**x_axis = false (`lines_y`, horizontal lines at `coords_y`):** the
same with `yl/yh` in the band predicates and `xl/xh` in the bucket
range, `x_axis: false`, `coords_y`/`lines_y`.

This is `rasterize` verbatim minus the `Interval` payload: identical
`partition_point` bounds (strict `w2 + s` band — `<=` start, `<` end),
identical per-line slot indexing, and the along-line extent is the
rect's own `[lo, hi]` on that axis — for `lines_x` that is `[r.yl,
r.yh]` (y), for `lines_y` `[r.xl, r.xh]` (x), matching what
`rasterize` stores as `Interval { lo, hi }`.

**Half-open buckets** — `[lo, hi]` claims
`lo.div_euclid(q) ..= (hi - 1).max(lo).div_euclid(q)`: bucket `b`
covers `[b·q, (b+1)·q)`, so shapes merely abutting at a bucket
boundary share no cell, matching `Occupancy`'s strict-overlap rule.
The `.max(lo)` keeps a degenerate `lo == hi` (or inverted) extent at
one bucket — `shape_cells` must always emit ≥1 seg per covered line
or the cell would be invisible to both sides.

**Committed-rect discipline** (`e6-negotiation.md` §2.1): callers
pass the *committed* rect — wires/stubs with ±`w/2` square endcaps,
via rects as placed, fills excluded (they emit no probes today —
`drt-attach-probes` territory). The un-endcapped `exempt_obs` paint
(`[c, line−w2, d, line+w2]` in `edge_cost`, `paint` in
`EdgeProbe::Stub`) is for the OBS-exemption test only and must never
feed `cells` — it would drop the endcap cells from both reads and
writes.

## 4. ResHist store

```rust
pub(crate) struct ResHist {
    map: HashMap<ResKey, u32>,   // dense-Vec alternative = spec K3
    quantum: Vec<i32>,           // §2, indexed by layer
    step: u32,                   // RES_HIST_STEP default; K2 sweep value
}

pub const RES_HIST_STEP: u32 = 8;        // = HIST_STEP (spec §2.3)
pub const RES_HIST_CAP:  u32 = 1 << 20;  // per-cell stored-value cap
```

- `Default` = empty map, empty quantum, `step = 0` — `pricing()` is
  false, so probe/test call sites that pass it cost nothing.
- `enabled()` = `step > 0` — the **write-side** gate (demand must be
  collected from iteration 1 even while the map is still empty).
- `pricing()` = `enabled() && !map.is_empty()` — the **read-side**
  gate; iteration 1 and every `step = 0` run skip enumeration and
  lookups entirely.
- `bump(k)`: `*map.entry(k).or_insert(0) =
  (*e).saturating_add(1).min(RES_HIST_CAP)` — +1 per key per soft
  iteration regardless of how many hits/edges/nets demanded it
  (dedup happens in the `BTreeSet`, not here).
- `get(k) -> u32`: `map.get(k).copied().unwrap_or(0)`.
- `apply(&BTreeSet<ResKey>)`: the iteration-end `for k in demand
  { bump(k) }`, kept as one method so the cap rule lives in one
  place.

`&ResHist` is `Sync` (plain data) — shared across the parallel
snapshot search exactly like `&Occupancy`; mutated only by
`route_prepared`'s serial commit tail.

## 5. Write side — demand(h)

For every **foreign** hit (`Occupant::Net(m)`/`Pin(m)` with
`m != own.0` — the same filter `record_hits` already applies; `Obs`,
`ObsPin`, own-net hits contribute nothing), on the hit's layer with
`s = occ.spc[layer]`:

```
own      = committed rect of the committing probe on this layer
own_s    = shape_cells(own ⊕ s)      // ⊕ s: expand rect by s all sides
foreign  = hit_bbox(h)               // the foreign committed rect —
                                     // rasterize stores full extents,
                                     // so this is exact, not clipped
demand(h) = (own_s    ∩ shape_cells(foreign))
          ∪ (own      ∩ shape_cells(foreign ⊕ s))
          ∪ fallback(h)              // only when the two terms are ∅
```

`⊕ s` expands the rect by the layer spacing `s` on all four sides —
*not* `w/2 + s`; `cells` adds the `w/2 + s` band itself for line
lookup. Per `e6-negotiation.md` §2.2 the expansion is what makes the
intersection nonempty on valid gap collisions (diagonal vias whose
bare cell sets are disjoint but whose spacing bands meet), and the
two terms are the two directions of threat — symmetric pressure, so
a re-routed foreign net pays history on *its own* track cells.

**Fallback** — `e6-negotiation.md` §2.2's boundary case: `scan_rect`
queries lines with *inclusive* bounds while `rasterize`/`cells` use
*strict* bounds, so a hit on a track exactly at the window edge can
empty both intersections. When they are empty:

```
line_idx = coords_{h.x_axis ? x : y}[h.layer]
            .partition_point(|&t| t < h.line)   // h.line ∈ coords by construction
(a, b)   = (min(h.lo, h.hi), max(h.lo, h.hi))    // gap hits store lo > hi;
                                                 // the swap covers the
                                                 // contested spacing zone
segs     = a.div_euclid(q) ..= (b - 1).max(a).div_euclid(q)
fallback = { ResKey { layer: h.layer, x_axis: h.x_axis, line_idx, seg } }
```

One `ResKey` per seg on the hit's own scanned line — every hit then
records ≥1 key. `Hit.x_axis`/`Hit.line` are used **only** here;
keys otherwise come from shape geometry (they know their axis —
`Collision`'s missing `x_axis` aliasing does not apply).

**Aggregation**: all demand keys of an iteration collect into one
`BTreeSet<ResKey>` (`route_prepared`'s `res_demand`, beside
`prov`/`prov_pins`) — deduped across hits, probes, edges, and nets,
so one contested cell costs exactly one increment per iteration.
`ResHist::apply(&res_demand)` runs once in the serial tail after
`iter_stats.push` and the `if hard { break }` — soft iterations
only, `OccMode::Disabled` included as a no-op (its commit loop never
calls `probe_collisions`, so the set stays empty).

## 6. Read side — the edge term

```
extra(edge) = (OCC_PENALTY + hist_net·HIST_STEP) · k_foreign
            + step · Σ_{distinct ResKey r ∈ shape_cells(edge)} res_hist[r]
```

- `shape_cells(edge)` is the **union** over the edge's committed
  rects — in-plane: one `span_rect`; strict via: the pair-default
  routing rects; relaxed via: those **plus** both implied stub legs
  (`scan_stub`'s committed metal — already scanned for hits, now
  also priced). Distinct-key dedup across the edge's rects matters:
  a relaxed via's stub and footprint can share cells on the lower
  layer.
- The term is added **after** `hit_verdict` returns `Some` —
  `Obs`/foreign-`ObsPin`/hard-blocked edges return `None` and skip
  the map lookups entirely ("blocked edges skip the lookup").
  Occupied-but-not-blocked edges (soft `Net`/`Pin` hits) and
  completely clean edges get the term identically — the
  unconditional read is required because every `bad` net is ripped
  out of `occ` each soft iteration, so contested-but-empty resources
  show zero foreign hits (spec rev-1 S1).
- Gate: `!hard && mode == OccMode::Enabled && res_hist.pricing()`.
  Hard mode neither reads nor updates; `Disabled` returns `Some(0)`
  inside `hit_verdict` before foreign scans and must not even
  enumerate cells — `pricing()` being false under `step = 0`/empty
  map gives iteration 1 the same skip for free.
- Arithmetic safety: per-edge sum ≤ ~30 cells × `RES_HIST_CAP`
  ≈ 3.1e7, × `step` ≤ 32 ≈ 1e9 < `u32::MAX`; still computed with
  `saturating_add`/`saturating_mul`, and `extend_once`'s
  `d + ec` accumulation switches to `saturating_add` per spec §2.2 —
  a saturated cost only ever makes an edge less attractive.
