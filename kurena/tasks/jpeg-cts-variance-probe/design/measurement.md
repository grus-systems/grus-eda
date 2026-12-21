# jpeg-cts-variance-probe — Geometry extraction + Q1–Q4 statistics

The new measurement core. Two halves: (1) `geometry`
phase — per-leg clock-net geometry from the staged
post-CTS DEF + committed LEF, host-side stdlib
Python; (2) `compare` — the four statistical
analyses over geometry + the analysis-leg TSVs.

## Why geometry is an estimate, and why that is correct

Post-CTS DEFs carry **no routed wires** — clock
nets are `CTS_NDR_0` pin lists (verified on
committed `picorv32.cts.def`). "Wire-segment
length" is therefore a **pin-position geometric
estimate**: for each clock net, resolve the
driver pin point and every load pin point, then
measure Manhattan distances. This is a proxy for
the wire the eventual router builds — but it is
*identical-methodology* on both engines, which is
exactly what the geometry-vs-buffering comparison
requires. Estimated wire RC is proportional to
length under `set_wire_rc -layer met2` (single
layer, uniform rc per unit length), so
slope-per-µm ≡ slope-per-RC up to a constant —
recorded in `methods`, no separate RC extraction.

## Geometry extraction (`emit geometry` → `geometry/<d>.<e>.json`)

Per leg, guarded on: artifacts verdict `ok` +
staged DEF present + `clk_cells.tsv` +
`sink_arrivals.tsv` parsed non-empty + LEF present.
Degrade-never-fail: any leg-level failure → leg
record `ok:false` + reason, other legs proceed.

**Inputs per leg:**
- staged DEF `analyze/<d>/<e>/<d>.cts.def`
  (the analyzed bytes — same file STA scored)
- `analyze/<d>/<e>/clk_cells.tsv`,
  `sink_arrivals.tsv` (parsed via the reused
  `parse_clk_cells`/`parse_sink_arrivals`)
- `tests/designs/<d>/<d>.sdc` not needed here;
  LEF = `$PDK_ROOT/sky130A/libs.ref/
  sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef` (pdk
  input, stamped)

**Steps:**

1. **Parse DEF geometry** (imported libraries,
   read-only):
   - `route_quality_census.parse_placed_
     components(def)` → `{inst: (master, x_dbu,
     y_dbu, orient)}`
   - `route_quality_census.parse_def_pins(def)`
     → top-level pins (for `io_pins` resolution)
   - `antenna_decompose.parse_def(def, {})` →
     per-net `{component_pins: [(inst,mterm)],
     io_pins: [...]}` — post-CTS DEFs have no
     `+ ROUTED`/`NEW` geometry so `via_cut_tlef`
     is the empty dict (no vias can appear; a
     via token would fail loudly inside
     `parse_def`, which is correct)
   - `route_quality_census.parse_lef_macros(
     lef)` → pin rects per master — **parsed
     once per phase run and shared across the
     four legs** (LEF is identical; record
     `lef_sha256` in `geometry_index.json`)
2. **Clock-net set** = `net_driver` keys from
   `build_topology(clk, arrivals)` (every net a
   clk* cell drives) ∪ sink nets from
   `sink_arrivals.tsv` (should be a subset —
   recorded if not) − nothing else. The `clk`
   port net (drives only the root buffer's
   input) is **excluded** from level
   distributions and recorded as
   `excluded_input_nets: ["clk"]` — it has no
   driver level.
3. **Driver identification per net:** driver
   inst = `topo["net_driver"][net]`; driver pin
   = the `(inst, mterm)` tuple in the net's
   `component_pins` whose inst == driver (a
   buffer contributes exactly one pin tuple per
   net — its output pin; its input pin lives on
   the parent net). Multi-driver nets (recorded
   by `build_topology` as `multi_driver_nets`)
   → first driver wins + `multi_driver` flag on
   the net record.
4. **Pin points:** `route_quality_census.
   cell_pin_point(ctx, inst, mterm)` per pin —
   ctx built per leg (`pin_point_ctx` shape but
   components/pins_def from *this* DEF, macros
   shared). Returns µm floats (LEF mean-rect-
   center + orient, the `pin_pos_dbu`
   convention). Unresolved pins counted per net
   (`unresolved: {reason: n}`) — **never
   zeroed**; a net needs ≥2 resolved points and
   a resolved driver point to be measurable,
   else it lands in `unresolved_nets` with
   reason, excluded from distributions.
   `io_pins` resolve via `pins_def` point (µm).
5. **Per-net record** (kept in the leg JSON —
   this is the Q1/Q2 raw material):
   `{net, level, driver, master, star_um,
   hpwl_um, n_loads, n_sink_loads, n_child_loads,
   n_dummy_loads, n_io_loads, edges: [{to:
   "sink:<inst>/<pin>"|"cell:<inst>"|"io:<pin>",
   um}], unresolved}` where:
   - `level` = driver cell's BFS level
     (`topo["levels"]`)
   - `star_um` = Σ_loads manhattan(driver_pt,
     load_pt) in µm
   - `hpwl_um` = (xmax−xmin)+(ymax−ymin) over all
     resolved pin points — same HPWL convention
     as `clock_net_hpwl_dbu` (dbu there, µm
     here)
   - `edges[].um` = per-load Manhattan length —
     retained for **all** nets (jpeg ~630 nets ×
     ~9 loads ≈ 6k edges; JSON stays < 1 MB per
     leg)
   - load classes: `cell:` = inst ∈ clk_cells
     (child buffer or dummy — distinguished via
     `_is_dummy_cell`), `sink:` = inst ∉
     clk_cells and the (inst,mterm) matches a
     `sink_arrivals.tsv` row's pin suffix —
     cross-checked count vs `sink_pins`; anything
     else → `unclassified_loads` count (should be
     ~0; the `clk` port net is the only expected
     io-load carrier and it is excluded anyway)
6. **Sink pin points** — separate small map
   `{pin_full_name: (x_um, y_um)}` for every
   `sink_arrivals.tsv` row, resolved via
   `cell_pin_point` on (inst, mterm) split from
   the pin name — needed by Q2 pin-level slopes
   and Q4 spatial tests. Unresolved counted.

`geometry_index.json`: per-leg `{path, bytes,
sha256, ok, reason, nets, resolved_nets,
unresolved_nets, edges, sink_points_resolved}`.

## Q1 — per-level wire-segment distributions

Unit = **clock net** (one segment: driver → its
loads). For each leg, group net records by
`level`; per level emit distribution stats over
three length families — all via the reused
`arrival_stats()` (generic population stats:
count/min/max/spread/mean/stdev/p50/p90/p99 —
renamed usage `wire_stats`, same math):

- `star_um` — per-net star wirelength
- `hpwl_um` — per-net HPWL
- `edge_um` — pooled per-load edge lengths
  (flattened across the level's nets)

Plus `nets` count and `total_star_um` per level.
The `input_net` (`clk`) exclusion and every
`unresolved_nets` bucket are recorded with
counts. Comparison block adds ours−ref deltas on
the headline stats (per-level stdev of `star_um`
and `edge_um`, total wirelength) — the raw
material for "is the wire variation itself
larger in the grus-eda tree?"

## Q2 — slope/correlation evidence

Deviation definition (spec): `dev_i =
arrival_i − mean(arrivals)` per leg — population
mean over that leg's own classified sinks.

Two granularities, both recorded:

- **`pin_level`** (primary): one sample per
  classified sink — `x` = its leaf-driver→sink
  edge length (`edges[]` entry class `sink:`),
  `y` = `dev_i`. n = sink count (4,375 /
  1,597 expected). Statistics: OLS slope
  (ns/µm → reported `slope_ps_per_um` =
  slope×1000), Pearson r, Spearman ρ (rank
  correlation, ~20-line stdlib impl —
  `scipy`-free; document method), plus
  `x_stdev_um`, `y_stdev_ns` context so "steeper
  slope at comparable wire variation" is
  checkable from the census alone.
- **`leaf_net`** (secondary): one sample per
  leaf net (net whose loads include ≥1 sink) —
  `x` = net `star_um` (and a second row-set on
  mean edge `um`), `y` = mean `dev` of its
  sinks. slope + r across ~500–600 nets.

Both computed per leg; the design block adds
ours−ref deltas on slope/r. Sinks with
unresolved driver edge or `net == "-"` are
excluded + counted (`excluded` field).
Interpretation (geometry vs buffering) is **not**
computed — it is the results shard's job; the
census carries the evidence side by side.

## Q3 — level-by-level variance decomposition

**Method (documented verbatim in census
`methods.variance_decomposition`): nested
ANOVA / hierarchical sums of squares on sink
arrivals — exact telescoping, no distributional
assumptions.**

Population: classified sinks only
(`unclassified_drivers == 0` expected;
excluded+counted otherwise). Requires uniform
sink-driver level: all sinks' drivers at the
max buffer BFS level `B` — verified per leg
from `arrival_per_level` (single row) +
`topo["levels"]`; non-uniform →
`decomposition: null` + `depth_nonuniform`
reason (all four sibling legs are uniform;
record, don't force).

Definitions: sink `i` arrival `a_i`; grand mean
`M`; leaf driver `ℓ(i)` = `net_driver[sink.
net]` at level `B`; `M_g` = mean arrival of
sinks under level-k ancestor group `g`;
`n_g` = sink count.

```
SS_total      = Σ_i (a_i − M)²
SS_within_leaf= Σ_ℓ Σ_{i∈ℓ} (a_i − M_ℓ)²
for k = B … 1:
  SS_between_k = Σ_{g ∈ level-k groups}
                 n_g · (M_g − M_{parent(g)})²
  (parent(g) = g's level-(k−1) ancestor group;
   level-0 parent = the root ⇒ M = grand mean)
```

Identity (exact): `SS_total = SS_within_leaf +
Σ_k SS_between_k` — recorded `ss_sum_check`
(|sum − SS_total| < 1e-12·SS_total else warning).
Reported per leg: `total_variance = SS_total/N`
(population variance, ns² — same convention as
`pstdev`²), `within_leaf_share`, and
`between_level: {"1": ss_k/SS_total, …, "B": …}`
plus absolute `ss_ns2` per level. Interpretation
(recorded, not computed): `SS_between_k` is the
variance explained by partitioning sinks on
their level-k ancestor *incremental over
level k−1* — "variance attributable to level-k
subtree membership"; `SS_within_leaf` is the
residual inside leaf-driver groups (leaf wire +
sink-pin differences).

Ancestor mapping: parent of cell `c` = the
clk cell whose `out_nets` intersect `c.in_nets`
(buffers have one input net; multi-parent →
`parent_anomaly` recorded, BFS-min-level parent
used — same convention as `build_topology`).
Unreached cells excluded + counted.

**Supporting evidence (degradable):**
`node_arrival_per_level[]` — per-level stats
(mean/stdev/min/max) over `node_pins.tsv`
OUTPUT rows joined via `topo["levels"]` — where
spread accumulates in the tree itself. Absent
TSV/unresolved arrivals → `null` +
`node_arrivals: unavailable` warning.

## Q4 — residual-structure evidence

Residuals (two populations, both recorded):

- `within_leaf`: `r_i = a_i − M_{ℓ(i)}` —
  leaf-group mean removed; isolates
  within-leaf-net spread.
- `leaf_means`: `e_ℓ = M_ℓ − M` — one value
  per leaf driver (the between-leaf signal
  itself).

**Spatial test** (both populations): sink
positions = resolved pin points (Q-geometry
step 6); leaf positions = driver pin points.
Statistic = **between-cell SS share**:
partition points into a `8×8` grid over the
point bbox; `share = Σ_c n_c(p̄_c − p̄)² /
Σ_i (v_i − v̄)²`. Null = same statistic under
200 random permutations of values across
fixed positions, `random.Random(20261221)`
(fixed seed → deterministic), `perm_p =
(1 + #{perm ≥ obs}) / 201`. Also
`nn_corr` = Pearson r between each point's
value and the mean of its 4 nearest neighbors
(kd-tree-free: O(n²) over ≤4.4k points is
fine — or grid-bucketed, implementer's choice,
recorded).

**Structural breakdowns:**
- `by_leaf_master`: per leaf-driver master
  (`clkbuf_8`/`clkbuf_16`/…) → `{n_sinks,
  residual_mean, residual_stdev}` over
  `within_leaf` residuals — buffering-mix
  fingerprint.
- `by_level`: residual stdev per sink driver
  level (single level expected — recorded
  anyway).
- `corr_fanout`: Pearson r(`r_i`,
  log1p(out_fanouts of leaf driver)) —
  fanout-residual link (uniform fanout ⇒
  expect ~0; a nonzero value is a finding).
- `corr_edge`: already covered by Q2
  `pin_level` slope — cross-referenced, not
  duplicated.

All tests population-scoped per leg; deltas
ours−ref on the headline stats (perm_p,
between_share, nn_corr) in the design
comparison.

## `cross_design` (Q5)

Synthesis block (evidence, not a gate):
per-design {slope_ps_per_um ours/ref ratio,
edge_stdev ratio, star stdev ratio,
decomposition top-share level + share,
residual spatial perm_p} for jpeg vs
picorv32 + `verdict_hint` free text on whether
the wire-geometry/slope relationship inverts —
interpretation lives in the results shard.
