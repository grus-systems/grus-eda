# api — signatures and plumbing

Everything lives in `crates/grus-eda-core/src/drt/maze.rs` except the
propagation touches (`probe.rs`, `main.rs`). Sections 2–4 and the
write-side mechanics record the landed mechanism (checkpoint
`0686813` + `f4e596a`); §1, §5, and §6 carry the deltas this revision
adds — the dev-merge reconciliation (`merge.md`), the per-axis
quantum (`model.md` §2), and the posture-B defaults
(`decision.md` §1). Line numbers move, names do not.

## 1. Types and constants (maze.rs) — target state

```rust
pub const RES_HIST_STEP: u32 = 4;        // K2 sweep pick — opt-in, NOT the default
pub const RES_HIST_STEP_DEFAULT: u32 = 0; // shipped default: mechanism off
pub const RES_HIST_CAP:  u32 = 1 << 20;

pub(crate) struct ResKey { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }
pub(crate) struct ResHist {
    map: HashMap<ResKey, u32>,
    quantum: Vec<[i32; 2]>,  // per-axis — was Vec<i32> merged-grid
    step: u32,
}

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

`ResHist` stays `#[derive(Default)]` (`step = 0`, empty
map/quantum): probe and unit-test call sites pass
`&ResHist::default()` and cost nothing. `ResKey`/`ResHist` are
`pub(crate)`.

`MazeConfig.res_hist_step` doc updated: `0` is the shipped default
(card decision — picorv32-scale legs infeasible at every nonzero
step); `RES_HIST_STEP` is the K2 pick for opt-in. `MazeConfig::default()`
sets `res_hist_step: RES_HIST_STEP_DEFAULT`.

`grus-eda drt --res-hist-step`: `default_value_t =
RES_HIST_STEP_DEFAULT`; help names the K2 pick
(`RES_HIST_STEP = 4`, `docs/results.md`).

`quantum` becomes `Vec<[i32; 2]>` — `[x_along, y_along]` min
positive diffs computed **per axis** (no `tracks_x ++ tracks_y`
merge), per-axis tech-pitch fallback (`pitch_x_dbu` /
`pitch_y_dbu`), floor 1 — `model.md` §2. `cells` selects
`self.quantum[l][x_axis as usize]` per arm.

## 2. Read side — `edge_cost` (unchanged by this revision)

```rust
fn edge_cost(
    g: &NetGraph, tracks: &[LayerTracks], tech: &TechDb, vias: &ViaTable,
    occ: &Occupancy, relax: &[RelaxedVia], cover: &PinCover,
    eidx: u32, own: u32, hist: u32, hard: bool, mode: OccMode,
    hits: &mut Vec<Hit>, res_hist: &ResHist, keys: &mut Vec<ResKey>,
) -> Option<u32>
```

Body (as built):

1. `hits.clear(); keys.clear();`
2. `let res_active = !hard && mode == OccMode::Enabled &&
   res_hist.pricing();`
3. In-plane arm: after `commit_rect = span_rect(axis, w2, line,
   c, d)`, `if res_active { res_hist.cells(occ, l, &commit_rect,
   keys); }` — the committed rect, never `paint`.
4. Via arm: relaxed vias emit cells for both implied stub legs via
   `stub_committed_rect` plus every `(dl, r)` in `vcand.rects`
   filtered to `DrcLayer::Routing`.
5. `let mut extra = hit_verdict(hits, own, hist, hard, mode)?;` —
   `None` returns before any `res_hist.get`.
6. `if res_active`: `keys.sort_unstable(); keys.dedup();` then
   `extra = extra.saturating_add(res_hist.step.saturating_mul(
   keys.iter().fold(0u32, |a, k| a.saturating_add(res_hist.get(k)))));`
7. `Some(base.saturating_add(extra))`.

`step = 0`, `Disabled`, `hard`, and iteration 1 (`map` empty) all
leave `res_active` false — those paths skip enumeration and lookups
entirely. Blocked edges may enumerate cells eagerly but perform no
lookups.

## 3. Search plumbing (unchanged)

- `NetRun::extend_once(..., res_hist: &ResHist)` declares `hits`/
  `keys` once per wave; `nd` accumulation is `saturating_add`.
- `route_one_net(..., res_hist: &ResHist)` — **post-merge**: dev's
  attach-probes body + this trailing param (`merge.md` rule 2).
- Callers: `route_prepared` soft arm `&res_hist` inside
  `bad.par_iter()` (read-only `&`, same discipline as `&Occupancy`);
  hard arm `&res_hist` (inert under `!hard` gate); `probe.rs`
  `probe_net` and internal tests pass `&ResHist::default()`.

## 4. Committed-rect helpers (unchanged)

- `span_rect(axis, w2, line, lo, hi) -> RectDbu` — the ±`w/2`
  square-endcap committed rect.
- `stub_committed_rect(g, tracks, occ, n, l, x, y) ->
  Option<RectDbu>` — `RelaxedVia` implied stub leg's committed
  rect; read and write sides agree by construction.
- `cells_sorted(hist, occ, layer, r) -> BTreeSet<ResKey>` —
  `ResHist::cells` into a set for `demand(h)` intersections.
- `rect_expand_s(r, s) -> RectDbu` — the `⊕ s` expansion.
- `fallback_line_keys(hist, occ, h) -> Vec<ResKey>` — the §2.2
  boundary fallback.
- `ResCtx<'a> { occ, hist, demand }` — the three-borrow bundle.
- `CellPair` / `CellPairCache` type aliases (`f4e596a`).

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

**Post-merge**: dev's `EdgeProbe` set gains `Rect { l, r }`
(attach/closure fills). The merged `probe_collisions` keeps dev's
probe loop and our `res`/`demand` params; **every arm computes
`own_rect`** — `Wire`/`Stub` → `span_rect`, `ViaFp` → placed
pair-default rect, and **`Rect { l, r }` → `own_rect = r` on layer
`l`** (`merge.md` rule 5 — without it, fill hits record collisions
but no demand, breaking spec §2.2's every-foreign-Hit rule for the
probe class attach-probes added).

`record_hits` demand block (unchanged): for every foreign
`Net`/`Pin` hit when `rctx.hist.enabled()`, compute
`demand(h) = (own ⊕ s ∩ foreign) ∪ (own ∩ foreign ⊕ s)` with the
`fallback_line_keys` boundary case, accumulate into
`rctx.demand`; `own_cells` lazy per call; `fcache`
(`CellPairCache`) per call.

`route_prepared`: `res_demand` inside the iteration loop,
`probe_collisions` under `cfg.occ == OccMode::Enabled`,
`res_hist.apply(&res_demand)` after `iter_stats.push` + the
`if hard { break }` — soft iterations only.

## 6. Files outside the spec's `## Files`

- `crates/grus-eda-core/src/drt/probe.rs` — `&ResHist::default()`.
- `crates/grus-eda/src/main.rs` — `MazeConfig` literal names
  `res_hist_step`; `--res-hist-step` (default `RES_HIST_STEP_DEFAULT`
  post-flip).
- `Cargo.toml` / `Cargo.lock` / `crates/grus-eda/Cargo.toml` —
  workspace `0.17.0`; the `grus-eda-core = "0.17"` dep requirement.
- `tests/designs/gcd/gcd.drt.ours.{reference.json,routed.def}` —
  regenerated post-flip at step 0; expected byte-identical routed
  DEF to dev's committed golden.
- `tests/designs/picorv32/picorv32.drt.ours.reference.json` —
  dev's attach-probes version taken at merge.

## 7. What does NOT change

- `Occupancy` fields/methods; `hit_verdict`, `scan_wire`,
  `scan_rect`, `scan_stub`, `probe_net`, `route_nests`,
  `RouteDb`/`NetRoute`/`WireSeg`, `route_digest` coverage.
- Hard-mode blocking semantics; `OccMode::Disabled` byte-identity
  (no lookups, no updates — `probe_collisions` is never called).
- `MAX_ITERS`; the K2 pick stays `4` for opt-in.
- The shipped default route: step 0 makes `enabled()`/`pricing()`
  false everywhere, so output and wall time match the pre-change
  baseline (one `ResHist::new` quantum pass per `route_nets` is the
  only residual cost).
