# placement-rc-model — cap model design

Shipped only if `measurement.md` convicts the two-error composition.
The skeleton (two-pass refactor + `NEUTRAL` constants) lands first at
bit-exact behavior; `CALIBRATED` constants are filled from the
measurement.

## Cap model

```rust
#[derive(Clone, Copy)]
struct PlacementCapModel {
    /// Scale on the LEF isolated-wire term applied to every tree edge:
    ///   cap = α · rc.c_pf_per_um · len_um
    /// The isolated-wire formula assumes no neighbors; routed node caps
    /// measure a fraction of it on sparse wire (guide calibration:
    /// ~0.55× signal / ~0.72× clock of guide values on jpeg).
    wire_cap_scale: f32,
    /// Coupling coefficient, pF per µm of wire at `rho_hat = 1`
    /// (per-GCell die-average attributed PD-segment length). Charged
    /// per tree-edge endpoint as `κ·(len/2)·rho_hat(cell)`.
    coupling_kappa: f32,
}

impl PlacementCapModel {
    const CALIBRATED: Self = /* filled from measurement.md step 2 */;
    /// Bit-exact pre-model behavior; used by the OpenROAD-equivalence
    /// tests so the tree≡SPEF evidence survives the intentional
    /// calibrated divergence.
    const NEUTRAL: Self = Self { wire_cap_scale: 1.0, coupling_kappa: 0.0 };
}
```

Two terms, mirroring `GuideCapModel` — **no via term**: PD segments
have no layer, so there is nothing to charge a via against (and the
guide calibration rejected a per-via term on evidence anyway).

## Density field

```rust
/// Local wire-density field for the coupling term: per-GCell
/// attributed PD-segment length in µm, rasterized from every net's
/// placement segments — including driverless nets that `build_net_tree`
/// later rejects, whose wire still exists physically (same argument as
/// the guide pre-pass over nets `guide_net_tree` rejects).
struct PlacementDensity {
    /// Grid geometry (see "Grid geometry" below).
    origin_x_dbu: i32, origin_y_dbu: i32,
    gcell_w_dbu: i32, gcell_h_dbu: i32,
    nx: usize, ny: usize,
    /// `nx * ny` attributed length, µm. Single layer — the placement
    /// estimate has no per-layer RC.
    rho: Vec<f32>,
    /// Die-average attributed length per cell, µm.
    mean: f32,
}
```

`rho_hat(cell, own)` = `(rho[cell] − own[cell]).max(0) / mean`,
`0.0` when `mean <= 0` or the grid is degenerate — same leave-one-out
semantics as `GuideDensity::rho_hat` (a wire does not couple to
itself; `own` is only ever queried, never iterated, so HashMap order
cannot leak into output).

### Which nets feed the field

Every net with `net_pins(net).len() >= 2` contributes its PD
segments — **including driverless nets**. Rationale mirrors the guide
pre-pass ("nets `guide_net_tree` later rejects, whose boxes are still
routed wire"): a driverless net still gets routed. The pseudo-root is
`pin_pts[0]` (the PD builder's own convention); `net_driver` gating
stays in pass 2 exactly where it is today. Nets with < 2 pins emit
no segments and contribute nothing.

### Rasterization rule

PD segments are axis-aligned (Manhattan) but can span many cells —
endpoint-half attribution (the guide rule) would dump a long trunk's
length into two cells and miss the interior. Instead attribute by
uniform arc-length sampling:

```
man_len_dbu = |x1−x0| + |y1−y0|
n            = max(1, ceil(man_len_dbu / min(gcell_w_dbu, gcell_h_dbu)))
for i in 0..n:
    t = (i + 0.5) / n                      # segment midpoint rule
    p = lerp(p0, p1, t)
    rho[gcell_xy(p)] += man_len_um / n
```

- Total attributed per segment = `man_len_um` exactly (conservation —
  same invariant `attribute_seg_density` has via `len/2 + len/2`).
- Deterministic: fixed sample count and positions, no HashMap
  iteration.
- Zero-length segments (`split_degree4_nodes` coincident-node stubs)
  contribute nothing.
- Cost: `O(Σ_segments ceil(len/min_cell))` ≈ total PD wirelength /
  cell size — thousands of samples per design, negligible next to the
  PD construction itself.

`own` per net is rebuilt in pass 2 from the same stored segments with
the same rule — identical attribution, no drift possible.

## Two-pass flow

`estimate_placement_parasitics_with_tree` currently does one parallel
pass: per net, `segments(&pin_pts)` → intern → BFS → caps. The model
needs the density field *before* caps, so it becomes:

```
pass 1 (parallel over nets, same <512 serial threshold):
    NetWork { pin_pts: Vec<Pt>, segments: Vec<(Pt,Pt)> } | None
    for every net with >= 2 pins — pin_pts via pin_pos_dbu,
    segments via the injected F (build_pd_tree_for_points or the
    A/B builders). The `pd_check_failed` atomic keeps working: F is
    still invoked here.

density (sequential, net-index order — deterministic):
    PlacementDensity::build(&works, geometry, dbu)
    — skipped entirely when model.coupling_kappa == 0
    (NEUTRAL path stays bit-exact AND cheap)

pass 2 (parallel over nets):
    build_net_tree(design, tech, rc, net, work, &density, model)
    — identical intern/adjacency/BFS as today; only the cap arithmetic
      in the BFS edge loop changes (below).
```

`NetWork` stores `pin_pts` + `segments` so pass 2 never re-invokes F —
the PD construction (the dominant cost) runs exactly once per net,
same as today. Memory is `O(total segments)` ≈ a few MB on jpeg.

### Charge rule (inside the existing BFS)

When BFS discovers tree edge `u → v` with `length_um`:

```
cap = model.wire_cap_scale * rc.c_pf_per_um * length_um
wire_cap[v_node] += cap / 2  +  κ·(len/2)·rho_hat(cell(points[v]), own)
wire_cap[u_node] += cap / 2  +  κ·(len/2)·rho_hat(cell(points[u]), own)
edge_r.push(rc.r_kohm_per_um * length_um)     // UNCHANGED
total_cap += cap + κ·(len/2)·(ρ̂_u + ρ̂_v)      // feeds *D_NET / SPEF
```

- Coupling is charged per tree-edge endpoint against the endpoint
  point's cell — the same shape as `guide_net_tree`'s per-endpoint
  charge.
- Non-tree edges (cycles the BFS drops) contribute no cap — unchanged
  semantics.
- Zero-length edges: `cap = 0`, coupling `0` — unchanged.
- `edge_r_kohm`, `parent`, `pin_node`, `dead`, `self_loops`, `lumped`,
  `dead_wire_cap_pf`, `NetRcTree`, `write_spef`, `spef_parasitics`,
  `WireRc`, the guide path: **untouched**.

## API changes

```rust
pub fn estimate_placement_parasitics(design, tech, rc) -> NetParasitics
    // = _with_tree_model(..., build_pd_tree_for_points + check counter,
    //                    PlacementCapModel::CALIBRATED)

pub(crate) fn estimate_placement_parasitics_with_tree<F>(...)
    // signature UNCHANGED — A/B measurement tests keep compiling;
    // runs CALIBRATED.

pub(crate) fn estimate_placement_parasitics_with_tree_model<F>(
    design, tech, rc, segments: F, model: PlacementCapModel,
) -> NetParasitics
    // new; NEUTRAL is reachable for the equivalence tests.

fn build_net_tree(design, tech, rc, net, work: &NetWork,
                  density: &PlacementDensity, model: PlacementCapModel)
    -> Option<NetRcTree>
    // signature changes: takes precomputed NetWork instead of calling F.
```

`estimate_placement_parasitics` keeps its `pd_check_failed_nets`
counter — **revision-2 correction:** the shipped wrapper counts
`check_passed` failures for every ≥2-pin net, but pass 1 now invokes
the PD builder for driverless nets too (the density field needs
their wire), so the counter over-counts versus the pre-refactor
semantics (F ran only after the `net_driver` gate, i.e. only for
nets that produce a tree). Restore exact semantics with a dedicated
pass-1 in `estimate_placement_parasitics` that calls
`build_pd_tree_for_points` directly and counts only driven nets —
full spec in `revision-2.md` item 3.

For the equivalence tests (`parasitics.rs` `mod tests` is in-file, so
private items are reachable): a small `pub(crate)` or module-private
helper produces `NetWork` for one net (`placement_net_work(design,
tech, net, &build_pd_points)`), and tests call
`estimate_placement_parasitics_with_tree_model(..., NEUTRAL)` or
`build_net_tree` with an empty `PlacementDensity` (`empty()`
constructor or `Default`; `rho_hat` already returns 0 on
`cells == 0`/`mean <= 0`). With `κ = 0` the density is never
consulted — `rho_hat` returns 0 on an empty field — so NEUTRAL
output is bit-identical to today. This is the guardrail
that keeps `test_pd_vs_spef_parasitics_agree` meaningful: it now
proves "PD tree ≡ OpenROAD tree" rather than "our shipped caps ≡
OpenROAD's", which is the honest claim after calibration.

## Grid geometry

`PlacementDensity` needs only `(origin_x, origin_y, w, h, nx, ny)` +
`gcell_x`/`gcell_y` clamping — NOT the congestion capacity vectors.
`GCellGrid::build` computes geometry at `gcell.rs:112-131` then sweeps
every cell × routing layer for OBS obstacles (the expensive half).
`measure_root` calls the estimator per CTS trial, so paying
`GCellGrid::build` per call is unacceptable.

Extract the geometry half:

```rust
// gcell.rs
pub(crate) fn grid_geometry(
    design_db: &DesignDb, tech_db: &TechDb,
    gcell_tracks_override: Option<i32>,
) -> (i32, i32, i32, i32, usize, usize)   // ox, oy, w, h, nx, ny
```

`GCellGrid::build` calls it (single source — the DEF `GCELLGRID`
rows vs `compute_default_grid` precedence cannot drift), and
`PlacementDensity` stores the tuple plus local `gcell_x`/`gcell_y`
equivalents (6 lines, same clamp semantics). `estimate_guide_parasitics`
is untouched — it keeps taking `&GCellGrid` from its callers.

Degenerate geometry (`w/h <= 0`, `nx/ny == 0`): `cells = 0`,
`mean = 0`, every `rho_hat` returns 0 → coupling term vanishes,
`α` scaling still applies. Matches `GuideDensity`'s degenerate-grid
early-out.

## Determinism

- Pass 1/2 use the existing `n_nets < 512` serial / rayon
  `into_par_iter().collect()` pattern — indexed order preserved.
- Density accumulation is a sequential loop over net index — fixed
  order, f32 adds in fixed order.
- `own` maps are query-only; sampling is position-deterministic.
- `write_spef` pins `*DATE` as before.

## Alternatives considered

| Alternative | Rejected because |
|---|---|
| Uniform cap inflation (single scalar) | The guide census showed the gap is class- and density-shaped (clock 1.31 vs signal 0.88); a scalar cannot close one without worsening the other. Spec requires physical shaping. |
| Per-pin-stub density / pin-cluster field | Pins are points, not wire; ignores where the PD tree actually routes. Segments are the wire. |
| HPWL-bbox density per net | Cruder than the tree itself; the segments are already computed — use them. |
| Reuse `GCellGrid::build` | Pays full congestion-capacity cost inside CTS's per-trial loop for six integers. |
| Copy guide constants (α=0.36, κ=1.15e-4) | Spec: topology differs (single-layer Manhattan PD vs multi-layer guide boxes); unmeasured copying is a defect. Measure, then calibrate. |
| Via-cap term | No layer info on PD segments; guide calibration rejected it on evidence. |
