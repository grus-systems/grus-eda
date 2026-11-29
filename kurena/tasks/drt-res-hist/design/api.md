# api — signatures and plumbing

Everything lives in `crates/grus-eda-core/src/drt/maze.rs` except the
two propagation touches (`probe.rs`, `main.rs`). Function names and
surrounding code are as of the ticket's base commit.

## 1. New types (maze.rs, beside `Occupancy`/`Mark`)

```rust
pub(crate) struct ResKey { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }
pub(crate) struct ResHist { map: HashMap<ResKey, u32>, quantum: Vec<i32>, step: u32 }

impl ResHist {
    pub(crate) fn new(tech: &TechDb, tracks: &[LayerTracks], step: u32) -> Self;
    pub(crate) fn default_empty() -> Self;          // or derive Default
    pub(crate) fn enabled(&self) -> bool;           // step > 0
    pub(crate) fn pricing(&self) -> bool;           // enabled && !map.is_empty()
    pub(crate) fn cells(&self, occ: &Occupancy, layer: u8, r: &RectDbu,
                        out: &mut Vec<ResKey>);     // model.md §3
    pub(crate) fn get(&self, k: &ResKey) -> u32;
    pub(crate) fn apply(&mut self, demand: &BTreeSet<ResKey>); // bump each, capped
}
```

`quantum` is computed in `new` from `tracks` + `tech.routing_layers`
(model.md §2). `ResKey`/`ResHist` are `pub(crate)` — nothing outside
the crate constructs them; `drt.rs` needs no re-export (its `pub use`
list already exposes only what `probe.rs`/tests/drt.rs touch, and
neither does).

New consts beside the existing cost block (maze.rs ~line 31):

```rust
pub const RES_HIST_STEP: u32 = 8;      // MazeConfig default; K2 sweep baseline
pub const RES_HIST_CAP:  u32 = 1 << 20;
```

## 2. Read side — `edge_cost`

Current signature (maze.rs ~1033):

```rust
fn edge_cost(
    g: &NetGraph, tracks: &[LayerTracks], occ: &Occupancy,
    own: NetId, eidx: usize, n: u32, hard: bool, mode: OccMode,
    hist: &[u32], hits: &mut Vec<Hit>,
) -> Option<u32>
```

Gains `res_hist: &ResHist` and a scratch `keys: &mut Vec<ResKey>`
(cleared beside `hits.clear()` at the top — one allocation reused
across the whole `extend_once` wave, same discipline as `hits`).

Body changes:

1. Up front: `let res_active = !hard && mode == OccMode::Enabled
   && res_hist.pricing();`
2. In the **in-plane arm**, after `commit_rect =
   span_rect(axis, w2, line, c, d)` is known (before or after the
   `scan_wire` call — the rect is already computed there): if
   `res_active`, `res_hist.cells(occ, l, &commit_rect, keys)`.
3. In the **via arm**, per `(dl, r)` in `vcand.rects` after `abs` is
   computed: `cells(occ, lid.0, &abs, keys)` for
   `DrcLayer::Routing` layers (the loop already filters — keep the
   same `if let`/`match` guard). In the **relaxed-via** arm, before
   the footprint loop, emit cells for both implied stub legs —
   resolved committed rects via the stub helper (§4).
4. After `hit_verdict(hits, own, hist, hard, mode)` returns:
   `None` → return `None` unchanged (**blocked edges skip the
   lookup** — enumeration already happened eagerly; only the map
   reads/sum are skipped, per spec §2.2's wording).
   `Some(extra)` → if `res_active`: `keys.sort_unstable();
   keys.dedup();` then
   `let sum = keys.iter().fold(0u32, |a, k|
       a.saturating_add(res_hist.get(k)));`
   `extra = extra.saturating_add(
       res_hist.step.saturating_mul(sum));`
   Return `Some(base.saturating_add(extra))` — and the caller's
   `d + ec` accumulation becomes `saturating_add` (model.md §6).

   Restructure the tail from `.map(|extra| base.saturating_add(extra))`
   to a `match`/`let Some(extra) = ... else return None` — the term
   needs the verdict's `Some` payload before deciding.

`hist: &[u32]` stays — the per-net term is unchanged; the res term is
additive.

## 3. Search plumbing — `NetRun::extend_once` / `route_one_net`

- `extend_once(..., hist: &[u32], hard: bool, mode: OccMode,
  res_hist: &ResHist, ...)`: declares `let mut keys =
  Vec::new();` beside `hits`, passes `res_hist` + `&mut keys` to
  every `edge_cost` call.
- `route_one_net(..., occ: &Occupancy, mask, hist: &[u32], hard:
  bool, mode: OccMode, res_hist: &ResHist) -> NetOutcome`: passes
  through to `extend_once`; the blocker-diagnosis `edge_cost` call
  (~line 2799) gets `res_hist` and a local `keys` vec. Hard arm and
  `Disabled` callers pass `&res_hist` too — the gate inside
  `edge_cost` makes it a no-op; no `Option` plumbing.
- Callers:
  - `route_prepared` soft arm: `&res_hist` (the live map — read-only
    inside `par_iter`, mutated only after the join, same discipline
    as the `occ` snapshot).
  - `route_prepared` hard arm: `&res_hist` (gate `!hard` makes it
    inert — spec: hard neither reads nor updates).
  - `probe.rs` `probe_net`: `&ResHist::default()` — probe occupancy
    has no negotiable marks and `probe_collisions` isn't reached on
    that path's demand side; keeps probe output byte-identical.
  - maze.rs internal `route_one_net` tests (~line 5386+):
    `&ResHist::default()`.

## 4. Committed-rect helpers (shared by both sides)

Two small helpers keep read/write geometry identical — the §2.1
invariant ("store and cost see the same committed shape") lives in
one place each:

```rust
/// Committed span rect for a wire/stub on layer `l`: the ±w/2
/// square-endcap rect `commit_route` rasterizes.
fn committed_span(axis: Axis, w2: i32, line_t: i32, lo: i32, hi: i32)
    -> RectDbu   // == span_rect (already exists — reuse, do not fork)

/// Committed rect of a RelaxedVia implied stub leg: node `n` on
/// layer `l` connecting toward via placement (x, y). Returns the
/// ±w2 endcapped span, or None when the node sits on the via
/// (nx == x && ny == y — no leg is drawn).
fn stub_committed_rect(g: &NetGraph, tracks: &[LayerTracks],
    occ: &Occupancy, n: u32, l: LayerId, x: i32, y: i32) -> Option<RectDbu>
```

`stub_committed_rect` resolves `g.nodes[n]` → `(nx, ny)` via
`node_xy`, then emits `span_rect`-equivalent on the axis where the
node differs from the via placement — `commit_route` merges these
legs into `WireSeg`s and rasterizes each with `±hw`, so the per-leg
rect is `RectDbu(min(nx,x)-w2, min(ny,y)-w2, max(nx,x)+w2,
max(ny,y)+w2)` when exactly one coordinate differs. Used by
`edge_cost`'s relaxed arm for cells; `probe_collisions`' `Stub` arm
uses the same formula from the probe's `(axis, ti, c, d)` fields —
both reduce to `span_rect`, which is the single formula
`commit_route` applies to merged `WireSeg`s, so they agree by
construction. Write the doc-comment stating that invariant on
`span_rect`.

## 5. Write side — `probe_collisions` / `record_hits` / `route_prepared`

```rust
fn probe_collisions(
    occ: &Occupancy, vias: &ViaTable, cover: &PinCover,
    probes: &[EdgeProbe], own: NetId,
    out: &mut BTreeSet<Collision>, out_pins: &mut BTreeSet<Collision>,
    hits: &mut Vec<Hit>,
    res: &ResHist, demand: &mut BTreeSet<ResKey>,   // NEW
);
```

- Builds `let mut rctx = ResCtx { occ, hist: res, demand };` once per
  call (private struct bundling the three borrows so `record_hits`
  doesn't grow three params).
- Per arm, computes `own_rect: RectDbu` = the committed rect of that
  probe (§4 helpers — `Wire`/`Stub` via `span_rect`, `ViaFp` per
  `(dl, r)` rect), and passes it to `record_hits`.

`record_hits` takes no `occ` today — `ResCtx` carries all three
(`occ` for `cells`/`spc`, `hist` for `enabled()`, `demand` out):

```rust
struct ResCtx<'a> { occ: &'a Occupancy, hist: &'a ResHist,
                    demand: &'a mut BTreeSet<ResKey> }

fn record_hits(
    layer: LayerId, hits: &[Hit], own: NetId,
    own_rect: RectDbu,            // NEW — committed rect on `layer`
    out: &mut BTreeSet<Collision>, out_pins: &mut BTreeSet<Collision>,
    rctx: &mut ResCtx<'_>,        // NEW
);
```

Inside the foreign-hit arm (`m != own.0`, both `Net` and `Pin`
variants — demand is computed for **every** foreign hit, not only
`prov`-counted ones; `Collision` still only counts spacing
collisions — spec §2.2 "per foreign hit"), when
`rctx.hist.enabled()`:

```rust
// per record_hits call, lazy:
let own_cells  = cells_sorted(own_rect);            // BTreeSet
let own_s_cells = cells_sorted(own_rect ⊕ s);       // expand by occ.spc[layer]
for h in foreign_hits {
    let foreign  = hit_bbox(h);                      // RectDbu
    let f_cells  = cells_sorted(foreign);
    let f_s_cells = cells_sorted(foreign ⊕ s);
    let mut d = BTreeSet::new();
    d.extend(own_s_cells.intersection(&f_cells));
    d.extend(own_cells.intersection(&f_s_cells));
    if d.is_empty() { d.extend(fallback_line_keys(h)); }  // model.md §5
    demand.extend(d);
}
```

`cells_sorted` = `ResHist::cells` into a `Vec` then `BTreeSet::from_iter`
(the intersection needs set semantics; ~30 elements per call, allocs
are trivial vs the scan itself). `own_*` cells are computed **once
per `record_hits` call** (the committing probe's rect is fixed for
the call); `foreign` cells recompute per hit — same bbox repeats
across lines of one `scan_rect` and across iterations, so a
`HashMap<(i32,i32,i32,i32), (BTreeSet,BTreeSet)>` cache *inside* one
`record_hits` call is the named cheap win if `GRUS_DRT_TIMING`'s
`commit=` line regresses; a route-level persistent cache (keyed
`(layer, rect)` — owner-agnostic) is the named bigger win, deferred
until measured (`measurement.md` §5). Do not implement either
preemptively.

`fallback_line_keys(h)`: model.md §5 — resolve `h.line` through
`partition_point` on `coords_{x|y}[h.layer]`, bucket the clamped
`[min(h.lo,h.hi), max(h.lo,h.hi)]` interval at `quantum[h.layer]`.

`route_prepared` soft arm:

```rust
let mut res_hist = ResHist::new(tech, tracks, cfg.res_hist_step);
// per soft iteration, beside prov/prov_pins:
let mut res_demand = BTreeSet::new();
// commit loop passes &res_hist + &mut res_demand to probe_collisions
// ... after iter_stats.push, inside the !hard path:
res_hist.apply(&res_demand);
```

Placement: after `iter_stats.push(...)`, after the
`if hard { ...; break; }` block — soft iterations only. Under
`OccMode::Disabled` `probe_collisions` is never called so
`res_demand` stays empty and `apply` is a no-op; under `step = 0`
`enabled()` is false so demand is never collected. No extra gate
needed — the emptiness invariant carries it.

`MazeConfig` gains `pub res_hist_step: u32` (Default =
`RES_HIST_STEP`); all `..MazeConfig::default()` literals are
unaffected; the one full literal in `main.rs` gains the field.

## 6. Files outside the spec's `## Files` (justified)

- `crates/grus-eda-core/src/drt/probe.rs` — `route_one_net` gains a
  parameter; probe path must pass one. `&ResHist::default()` is the
  semantically correct value (no negotiation pricing in probes).
- `crates/grus-eda/src/main.rs` — the `MazeConfig` full literal must
  name the new field; `--res-hist-step` CLI arg is required for the
  K2 sweep legs, which run through `grus-eda drt` like every prior
  measurement (`--occ`/`--max-iters` precedent). Without it the sweep
  would mean four const-patching rebuilds.
- `Cargo.toml` — workspace version bump per AGENTS §5 (pub
  `MazeConfig` field → minor).

## 7. What does NOT change

- `Occupancy` fields/methods — `cells` reads `coords_*`, `halfw`,
  `spc` and re-implements the `partition_point` windows (duplicating
  ~6 lines of bounds math is deliberate: `rasterize` writes
  `Interval`s into a `BTreeMap` for hit detection; `cells` emits
  `ResKey`s for history — sharing a helper would couple two
  lifecycles for no real dedup).
- `hit_verdict`, `scan_wire`, `scan_rect`, `scan_stub`, `probe_net`,
  `route_nests`, `RouteDb`/`NetRoute`/`WireSeg` — untouched.
- `route_digest` coverage — `ResHist` is router-internal state, not
  route output; digest formula unchanged.
