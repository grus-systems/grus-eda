# api — signatures and plumbing (as-built)

Everything lives in `crates/grus-eda-core/src/drt/maze.rs` except the
propagation touches (`probe.rs`, `main.rs`). This file records the
checkpoint `0686813` signatures; line numbers move, names do not.

## 1. Types and constants (maze.rs)

```rust
pub const RES_HIST_STEP: u32 = 4;      // K2 sweep pick; CLI/MazeConfig default
pub const RES_HIST_CAP:  u32 = 1 << 20;

pub(crate) struct ResKey { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }
pub(crate) struct ResHist { map: HashMap<ResKey, u32>, quantum: Vec<i32>, step: u32 }

impl ResHist {
    pub(crate) fn new(tech: &TechDb, tracks: &[LayerTracks], step: u32) -> Self;
    fn enabled(&self) -> bool;    // step > 0 — write-side gate
    fn pricing(&self) -> bool;    // enabled && !map.is_empty() — read-side gate
    fn get(&self, k: &ResKey) -> u32;
    fn apply(&mut self, demand: &BTreeSet<ResKey>);
    fn cells(&self, occ: &Occupancy, layer: u8, r: &RectDbu,
             out: &mut Vec<ResKey>);
}
```

`ResHist` is `#[derive(Default)]`: `step = 0`, empty map/quantum —
probe and unit-test call sites pass `&ResHist::default()` and cost
nothing. `quantum` is computed in `new` from `tracks` +
`tech.routing_layers` (`model.md` §2). `ResKey`/`ResHist` are
`pub(crate)`; nothing outside the crate constructs them.

`MazeConfig` gained `pub res_hist_step: u32` (`Default =
RES_HIST_STEP`); `..MazeConfig::default()` literals are unaffected and
the one full literal in `main.rs` names the field. `grus-eda drt`
gained `--res-hist-step` (`default_value_t = RES_HIST_STEP`, `0`
disables) for the K2 sweep and step-off A/B.

## 2. Read side — `edge_cost`

As-built signature:

```rust
fn edge_cost(
    g: &NetGraph, tracks: &[LayerTracks], tech: &TechDb, vias: &ViaTable,
    occ: &Occupancy, relax: &[RelaxedVia], cover: &PinCover,
    eidx: u32, own: u32, hist: u32, hard: bool, mode: OccMode,
    hits: &mut Vec<Hit>, res_hist: &ResHist, keys: &mut Vec<ResKey>,
) -> Option<u32>
```

Body:

1. `hits.clear(); keys.clear();`
2. `let res_active = !hard && mode == OccMode::Enabled &&
   res_hist.pricing();`
3. **In-plane arm**: after `commit_rect = span_rect(axis, w2, line,
   c, d)` is known, `if res_active { res_hist.cells(occ, l,
   &commit_rect, keys); }` — the committed rect, never `paint`.
4. **Via arm**: for relaxed vias, `scan_stub` runs first, then
   `if res_active` emits cells for both implied stub legs via
   `stub_committed_rect`; for every `(dl, r)` in `vcand.rects`
   filtered to `DrcLayer::Routing`, `cells(occ, lid.0, &abs, keys)`
   after `abs` is computed.
5. `let mut extra = hit_verdict(hits, own, hist, hard, mode)?;` — a
   `None` verdict returns before any `res_hist.get`.
6. `if res_active`: `keys.sort_unstable(); keys.dedup();` then
   `extra = extra.saturating_add(res_hist.step.saturating_mul(
   keys.iter().fold(0u32, |a, k| a.saturating_add(res_hist.get(k)))));`
7. `Some(base.saturating_add(extra))`.

Iteration 1 (`map` empty), `step = 0`, `Disabled`, and `hard` all
leave `res_active` false, so those paths skip cell enumeration and
map reads entirely. Blocked edges may have enumerated cells eagerly
but perform no lookups — the spec's "blocked edges skip the lookup".

## 3. Search plumbing

- `NetRun::extend_once(..., hist: u32, hard: bool, mode: OccMode,
  res_hist: &ResHist)` declares `let mut hits = Vec::new(); let mut
  keys = Vec::new();` once per wave and passes both to every
  `edge_cost` call; `nd` accumulation is `d.saturating_add(ec)`.
- `route_one_net(..., occ: &Occupancy, mask, hist: u32, hard: bool,
  mode: OccMode, res_hist: &ResHist) -> NetOutcome` passes through;
  the blocker-diagnosis `edge_cost` call gets `res_hist` and a local
  `keys` vec.
- Callers:
  - `route_prepared` soft arm: `route_one_net(..., false, cfg.occ,
    &res_hist)` inside `bad.par_iter()` — `&ResHist` is read-only
    across the snapshot, same discipline as `&Occupancy`.
  - `route_prepared` hard arm: `route_one_net(..., true, cfg.occ,
    &res_hist)` — the `!hard` gate makes the store inert.
  - `probe.rs` `probe_net`: `&ResHist::default()`.
  - maze.rs internal `route_one_net` tests: `&ResHist::default()`.

## 4. Committed-rect helpers

- `span_rect(axis, w2, line, lo, hi) -> RectDbu` — the existing
  ±`w/2` square-endcap rect `commit_route` rasterizes; reused, not
  forked.
- `stub_committed_rect(g, tracks, occ, n, l, x, y) -> Option<RectDbu>`
  — the committed rect of one `RelaxedVia` implied stub leg; `None`
  when the node sits on the via (or, defensively, both coordinates
  differ). Used by `edge_cost`'s relaxed arm for cells;
  `EdgeProbe::Stub` resolves the same geometry from `(axis, ti, c,
  d)` through `line_coord` + `span_rect`, so read and write sides
  agree by construction.
- `cells_sorted(hist, occ, layer, r) -> BTreeSet<ResKey>` —
  `ResHist::cells` into a set for `demand(h)` intersections.
- `rect_expand_s(r, s) -> RectDbu` — the `⊕ s` expansion (spacing
  only, not `w/2 + s`).
- `fallback_line_keys(hist, occ, h) -> Vec<ResKey>` — the §2.2
  boundary fallback (`model.md` §5).
- `ResCtx<'a> { occ, hist, demand }` — bundles the three borrows so
  `record_hits` does not grow three parameters.

## 5. Write side — `probe_collisions` / `record_hits` / `route_prepared`

```rust
fn probe_collisions(
    occ: &Occupancy, vias: &ViaTable, cover: &PinCover,
    probes: &[EdgeProbe], own: NetId,
    out: &mut BTreeSet<Collision>, out_pins: &mut BTreeSet<Collision>,
    hits: &mut Vec<Hit>, res: &ResHist, demand: &mut BTreeSet<ResKey>,
);

fn record_hits(
    layer: LayerId, hits: &[Hit], own: NetId, own_rect: RectDbu,
    out: &mut BTreeSet<Collision>, out_pins: &mut BTreeSet<Collision>,
    rctx: &mut ResCtx<'_>,
);
```

`probe_collisions` builds `ResCtx` once per call. Per arm it computes
`own_rect` — `span_rect` for `Wire`/`Stub`, the placed via rect for
`ViaFp` — and passes it to `record_hits`.

Inside `record_hits`, for every foreign `Net`/`Pin` hit (both the
`prov` and `prov_pins` variants — demand is computed for **every**
foreign hit, not only spacing-collision-counted ones) when
`rctx.hist.enabled()`:

```rust
let s = rctx.occ.spc[h.layer as usize];
let (own_plain, own_spc) = own_cells.get_or_insert_with(|| (
    cells_sorted(hist, occ, layer.0, &own_rect),
    cells_sorted(hist, occ, layer.0, &rect_expand_s(&own_rect, s)),
));
let foreign = hit_bbox(h);
let f = fcache.entry((h.layer, foreign.xl, foreign.yl, foreign.xh, foreign.yh))
    .or_insert_with(|| (
        cells_sorted(hist, occ, h.layer, &foreign),
        cells_sorted(hist, occ, h.layer, &rect_expand_s(&foreign, s)),
    ));
let mut d = BTreeSet::new();
d.extend(own_spc.intersection(&f.0).copied());
d.extend(own_plain.intersection(&f.1).copied());
if d.is_empty() { d.extend(fallback_line_keys(hist, occ, h)); }
rctx.demand.extend(d);
```

`own_cells` is lazy (most probes record no foreign hit); `fcache` is
per `record_hits` call — the implemented `measurement.md` §5
fallback (a). `route_prepared` declares `res_demand` inside the
iteration loop, passes `&res_hist` + `&mut res_demand` to
`probe_collisions` only under `cfg.occ == OccMode::Enabled`, and
after `iter_stats.push` + the `if hard { break }` runs
`res_hist.apply(&res_demand)` — soft iterations only, no extra gate
(the set is empty under `Disabled`/`step = 0`).

## 6. Files outside the spec's `## Files` (as landed)

- `crates/grus-eda-core/src/drt/probe.rs` — `route_one_net` gained a
  parameter; the probe path passes `&ResHist::default()`.
- `crates/grus-eda/src/main.rs` — the `MazeConfig` full literal names
  `res_hist_step`; `--res-hist-step` is the K2 sweep knob.
- `Cargo.toml` / `Cargo.lock` — workspace `0.16.1 → 0.17.0` for the
  pub `MazeConfig` field.
- `tests/designs/gcd/gcd.drt.ours.{reference.json,routed.def}` —
  regenerated via the committed scripts because the route digest
  moves by design.

## 7. What does NOT change

- `Occupancy` fields/methods — `cells` re-implements the
  `partition_point` windows deliberately (it emits `ResKey`s for
  history; `rasterize` writes `Interval`s for hit detection).
- `hit_verdict`, `scan_wire`, `scan_rect`, `scan_stub`, `probe_net`,
  `route_nests`, `RouteDb`/`NetRoute`/`WireSeg`, `route_digest`
  coverage — `ResHist` is router-internal state, not route output.
- Hard-mode blocking semantics and `OccMode::Disabled` byte-identity.
