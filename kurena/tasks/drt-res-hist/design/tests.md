# tests — pins and prove-it-red

Three layers: maze.rs internal unit pins (mechanics, fully
deterministic), tests/drt.rs integration pins (end-to-end effect +
Disabled byte-identity), and the digest/golden re-pins the route
change forces.

## 1. Internal unit pins — `maze.rs` `#[cfg(test)] mod tests`

Fixtures already exist: `toy_tech` (1 layer, `pitch=340`, `w=140`,
`s=140` → `w2=70`, `halfw[0]=70`, `spc[0]=140`), `toy_tracks`
(coords `{0,1000,2000,3000}` both axes → `quantum[0]=1000` under
model.md §2), `toy_occ`, `commit_wire` (commits `[lo-70, t-70,
hi+70, t+70]` as `Occupant::Net(7)`). Build `ResHist::new(&tech,
&toy_tracks(), RES_HIST_STEP)` per test.

- **`test_shape_cells_buckets`** — `cells` on a hand rect, assert
  the exact `BTreeSet<ResKey>`:
  - line-window parity with `rasterize`: same rect through
    `occ.rasterize` produces `Mark`s whose `(x_axis, line_idx)` set
    equals the cell set's `(x_axis, line_idx)` projection — the
    strongest available pin that `cells` mirrors `rasterize`'s
    windows (compare against `occ.lines_x[0]`/`lines_y[0]` slots
    directly rather than re-deriving).
  - half-open boundary: two rects abutting at a bucket multiple
    (`seg` boundary at `q=1000`, e.g. `[lo,hi]` ending at 2000 vs
    starting at 2000) share **no** `seg`; overlapping interiors
    share the boundary bucket.
  - negative coordinates: a rect with `xl < 0` buckets via
    `div_euclid` (e.g. `-1.div_euclid(1000) == -1`, not 0) — assert
    the exact `seg` values.
  - degenerate `lo == hi` extent still emits one seg.
  - layer bound: `cells(occ, 1, ...)` on the 1-layer fixture emits
    nothing.
- **`test_shape_cells_endcap`** — committed-rect discipline. Span
  `[1000, 2000]` on line `t = 1000` commits as
  `span_rect(Axis::X, 70, 1000, 1000, 2000) = [930, 930, 2070,
  1070]`; with `quantum = 1000` the exact key set is
  `{(0,true,1,0), (0,true,1,1), (0,true,2,0), (0,true,2,1)}`
  (x-lines 1000, 2000 inside the `w2+s` x-band; y-extent
  `[930,1070)` → segs 0–1) ∪ `{(0,false,1,0), (0,false,1,1),
  (0,false,1,2)}` (y-line 1000 only; x-extent `[930,2070)` → segs
  0–2) — 7 keys. The un-endcapped paint rect `[1000, 930, 2000,
  1070]` yields 5 keys: the x-axis set is identical (same y
  extent), but the y-line x-extent `[1000,2000)` collapses to seg
  `{1}` — the endcap buckets `(0,false,1,0)` and `(0,false,1,2)` are
  lost. Assert both literal sets so the test proves callers must
  pass the committed rect, not the paint rect.
- **`test_res_hist_demand_and_apply`** — commit two foreign wires
  overlapping a probe's committed rect + spacing band; run
  `probe_collisions` (or `record_hits` directly) with a
  `BTreeSet::new()` demand; assert: (a) demand nonempty; (b) the
  same contested cell demanded by two different hits appears once;
  (c) `res_hist.apply(&demand)` bumps each key by exactly 1;
  (d) a second `apply` of the same set → 2 (accumulation across
  iterations); (e) `RES_HIST_CAP` saturation on a hand-seeded map.
- **`test_res_hist_fallback`** — construct the strict/inclusive
  edge case: a `Hit` whose scanned line sits exactly at the
  `partition_point` window edge such that both intersections are
  empty → assert the fallback emits exactly the scanned-line keys
  (line resolved via `Hit.x_axis`/`Hit.line`, segs covering the
  clamped `[min(lo,hi), max(lo,hi)]` — include a `lo > hi` gap hit).
- **`test_edge_cost_res_hist`** — the prove-it-red core:
  - build a `NetGraph`/`Occupancy` fixture where an edge's committed
    rect covers cells present in a seeded `ResHist` (seed via
    `bump` on `cells()` output of the same rect);
  - `edge_cost(...)` returns `base + step·Σhist` — assert the exact
    delta vs an empty `ResHist` (occupied and clean edges alike);
  - `hard = true` → delta absent; `mode = Disabled` → delta absent
    (and `edge_cost` returns the `Some(0)`-extra path);
  - an `Obs`-blocked edge → `None`, no term.
  - **prove-it-red**: comment out the res term → this test fails;
    restore. Record in the commit message (AGENTS §7.7).
- **`test_res_hist_step_zero_inert`** — `ResHist::new(tech, tracks,
  0)`: `enabled()`/`pricing()` both false. `edge_cost` on a fixture
  whose cells are seeded in a `step = RES_HIST_STEP` hist returns
  the identical cost under the `step = 0` hist — the read gate is
  `pricing()`, so a zero-step store never prices. (End-to-end
  Disabled byte-identity is the `GCD_OCC_OFF_DIGEST` pin below.)

## 2. Integration pins — `tests/drt.rs`

- **`GCD_ROUTE_DIGEST` re-pin** — the Enabled-route digest moves by
  design (res term changes iter-2+ decisions wherever iter-1/2
  produced foreign hits). Re-pin from a real run, comment naming
  the run, same procedure as prior re-pins. If it does *not* move,
  that itself is a finding — gcd's prov tail is 25→6→0, so demand
  exists in iters 1–2; record the observation either way.
- **`GCD_OCC_OFF_DIGEST` (new pin)** — Disabled-mode byte-identity:
  capture `route_digest(gcd_occ_off_leg().route)` on the **pre-change
  tree** (stash or `git worktree` at base) before landing, pin as a
  const with a comment naming the capture run; assert post-change.
  This is the spec's "`OccMode::Disabled` output byte-identical"
  acceptance made checkable. Same leg already exists as
  `GCD_OCC_OFF_LEG` OnceLock.
- **Step-off divergence** — the behavioral prove-it-red at route
  level: run the gcd leg's `route_nets` twice — once with
  `MazeConfig { res_hist_step: RES_HIST_STEP, .. }`, once with
  `res_hist_step: 0` — assert `route_digest(a) != route_digest(b)`.
  This proves the term actually prices decisions on a real design
  (gcd has prov collisions in iters 1–2 → nonempty demand → live
  term). If gcd happens to produce identical digests (possible if no
  contested cell ever sits on a chosen edge), escalate in order:
  (a) the picorv32 leg (`#[ignore]`, same two-config compare —
  heavier but near-certain to diverge), (b) a synthetic
  two-net-contest fixture in tests/drt.rs modeled on
  `test_maze_pin_collision`'s arm-B shape. Record which leg proved
  divergence in `docs/results.md`.
  Cost note: this doubles the gcd leg's route time inside the test
  — acceptable (gcd leg is the cheap one; the suite already runs it
  multiple times).
- **Determinism** — `test_rayon_route_determinism` /
  `test_maze_determinism` need no changes: `&ResHist` is read-only
  inside `par_iter` (assert `ResHist: Sync` via the existing
  `drt_search_inputs_are_sync_send`-style helper if touched — add
  `assert_sync_send::<ResHist>()` there). Route digest identical
  across `RAYON_NUM_THREADS` is then structural; the verification
  run still executes it.
- **Unrouted/iteration stats** — no new assertions on
  `iter_stats.prov_collisions` direction (the plateau metric is a
  measurement, `measurement.md` — a test asserting "prov decreased"
  would be flaky across designs).

## 3. Goldens and digest files

- `tests/designs/gcd/gcd.drt.ours.reference.json` +
  `gcd.drt.ours.routed.def` — regenerate via
  `tests/designs/generate_drt_ours.sh gcd` then verify with
  `check_drt_ours.sh gcd` (script names per prior entries; confirm
  exact flags in `tests/designs/README.md` at implementation time).
  The `ours_router` block's digest/unrouted numbers move; committed
  golden must match byte-for-byte what `test_e2e_ours_def_deterministic_gcd`
  re-emits.
- picorv32 golden — attempt regen; if deferred (>1 h route + emit),
  name it in results.md like `drt-unrouted-analysis` did.

## 4. What is NOT pinned

- No snapshot/golden of `res_hist` contents — it's transient router
  state; the *effect* is pinned via digest divergence + plateau
  numbers in results.md.
- No unit test asserting `quantum` fallback chain beyond the
  coords-derived value — the pitch fallback is unreachable on the
  toy fixture (it has coords); a synthetic `<2 coords` `LayerTracks`
  case is cheap to add inside `test_shape_cells_buckets` if desired
  (`quantum` correctness is asserted indirectly through `seg`
  values in every cells test).
