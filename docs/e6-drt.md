# E6 — Detailed Routing Substrate (`docs/e6-drt.md`)

**Current role (2026-12-15): research implementation, frozen.** The supported
routed-DEF path is delegation: grus-eda emits route guides, OpenROAD reads them
with `read_guides`, and OpenROAD `detailed_route` emits the routed DEF
(`tests/designs/generate_drt_ref.sh`). Do not use the built-in router when
routed-DEF completeness matters. Incremental heuristic work on the maze router
is frozen; any future native-routing work must start as a separately approved,
deadline-bounded rebuild with a known detailed-routing architecture.

## Delegated routed-DEF workflow

The verified reference implementation of the delegation boundary is
`tests/designs/generate_drt_ref.sh` for `gcd` and `picorv32`. It is a
verification harness, not a turnkey user command: grus-eda owns guide generation
and OpenROAD owns detailed routing. The shape of the flow is:

```
grus-eda route --tlef <tech.lef> --lef <cells.lef> \
    --def <placed.def> --guide-out <ours.guide>
```

Then, inside the pinned OpenROAD environment, load the same library/LEF/DEF/SDC
inputs and run the delegation leg:

```
set_routing_layers -signal met1-met5 -clock met3-met5
read_guides <ours.guide>
detailed_route -output_drc <drc.rpt> -verbose 0
write_def <routed.def>
```

The layer window above is the sky130 verification spelling from
`generate_drt_ref.sh`, not a PDK-independent default. The script additionally
runs the baseline (`global_route` + `detailed_route`), antenna checks, and
metrics extraction so the delegated output can be compared against the reference
path. A nonzero delegated DRC or antenna count is measurement data, not something
to hide; completeness claims come from the emitted reference JSON and the monthly
verification log.

The on-grid model the maze router needs: which tracks exist per layer,
and where each routed pin can legally attach to them. The delegation
reference this substrate was measured against is `e6-drt-ref`
(`tests/designs/generate_drt_ref.sh`, `<d>.drt.reference.json`).

Non-goals for this stage: maze routing, via insertion, DEF route
emission, track assignment (choosing among candidate access points),
and DRC-aware pruning of access points (spacing to macro OBS is the
router's concern, not the model's).

## 1. Track model

Track coordinates come from two provenances and merge per layer:

- **LEF `TRACKS`** records parse at the top level of any LEF file —
  `TRACKS {X|Y} start DO n STEP s [LAYER l]+ ;`, plus the bare form
  (no `LAYER`), which applies to every routing layer. Because a record
  may precede `UNITS` and the `LAYER` it names, raw µm values buffer on
  `TechDb::lef_track_records` (transient, `serde(skip)`) and expand at
  the end of `parse_lef_bytes` — the `cut_res_above` pattern. `start`
  and `step` round to DBU first (`(v * dbu).round()`, the
  `pitch_dbu`/`offset_dbu` convention), then `coord[k] = x0 + k·s`;
  per-layer lists sort and dedup into `RoutingLayer::tracks_{x,y}`.
  `X` means vertical lines (x-coordinates), `Y` horizontal — the same
  convention `TrackGrid::is_vertical_tracks` documents.
- **DEF `TRACKS`** statements were already parsed into
  `DesignDb::tracks` (`TrackGrid`, already DBU). `drt::tracks::
  layer_tracks` expands every grid (`start_dbu + k·step_dbu`) onto its
  named layers, unions with the LEF lists, and sorts/dedupes.

**The sky130 fact**: `sky130_fd_sc_hd__nom.tlef` declares zero `TRACKS`
records — `RoutingLayer::tracks_*` is empty on every layer, and the
effective grid on gcd/picorv32 is entirely DEF-sourced (12 `TRACKS`
statements per placed DEF: both axes on `li1`, `met1`–`met5`). The LEF
grammar support is exercised by synthetic fixtures; claiming the
sky130 LEF tracks "parse into lists" would be vacuous coverage.

**Preferred axis**: `RoutingLayer.dir` retains the LEF `DIRECTION`
statement (`Horizontal` ↔ `tracks_y`, `Vertical` ↔ `tracks_x` — a
horizontal layer's wires ride horizontal track lines; the
direction-to-axis flip is the one fact easiest to get backwards). A
routing layer whose preferred-axis list is empty is a `TrackGap`
(`drt::tracks::track_gaps`), named and never synthesized from
`PITCH`/`OFFSET`. On sky130: `li1`/`met2`/`met4` are vertical, `met1`/
`met3`/`met5` horizontal.

**Strictness asymmetry**: LEF `TRACKS` errors on an unknown layer name
and applies the bare form to all routing layers; DEF `TRACKS` drops
unknown layers silently and a bare form retains no layers at all
(pre-existing reader behavior, untouched).

## 2. Access-point model

An **access point** is a candidate attachment point: a grid location on
a routing layer where a track line crosses a routed pin's shape. For a
pin rect `R = [xl,xh]×[yl,yh]` on layer `l`:

- each `t ∈ tracks_x[l]` with `xl ≤ t ≤ xh` yields `(t, mid_y)`;
- each `t ∈ tracks_y[l]` with `yl ≤ t ≤ yh` yields `(mid_x, t)`;

with `mid_x = (xl+xh)/2`, `mid_y = (yl+yh)/2` in i32 — truncation
toward zero, which is floor on non-negative die coordinates. Boundaries
are inclusive: a track on the rect edge touches the shape. One point
per track line per rect — not the cross product.

This is deliberately not TritonRoute's access-point algorithm (which
places APs at preferred-track × secondary-track intersections under a
cost model). Our enumeration is a superset candidate list the later
maze router prunes.

**Shape enumeration** (`drt::access::pin_shapes`) mirrors `drc::geom`'s
five-source assembly without flattening the pin key:

- instance pin (`pin_cells[p] == Some(c)`): gated on
  `cell_status ∈ {Placed, Fixed, Cover}` — same gate as `drc::geom`
  source 4. `db.pin_macro_pins[p]` → `MacroPin.rects` (macro coords) →
  `DesignDb::orient_rect` under the cell's orientation → translate by
  `(cell_x_dbu, cell_y_dbu)`.
- io `BTERM` (`pin_cells[p] == None`): `db.pin_io_rects[p]`, already
  absolute (`drc::geom` source 5). `+ SPECIAL` ports (`VGND`/`VPWR`)
  share `pin_cells == None` but are never members of `net_names` nets,
  so they are never visited — no special case.

**Emission order** (determinism contract): nets `0..num_nets()`
ascending → member pins in `net_pins` order (driver first) → candidate
layers ascending by `LayerId` (rects in file order per layer) → per
rect: `tracks_x` hits ascending, then `tracks_y` hits ascending.
Per-pin `(layer, x, y)` duplicates collapse (two overlapping rects of
one pin can yield the same point). `per_layer` counts emitted points.

## 3. Findings taxonomy

Named finding kinds, all gate-blocking on the test designs:

- `off_track` — the pin had candidate rects but zero access points
  (the shape sits entirely between tracks on every candidate layer).
- `no_shapes` — no candidate rects at all: unplaced cell, missing
  `pin_macro_pins` mapping, or io pin without `+ LAYER` rects.
- `TrackGap` — a routing layer whose preferred-axis list is empty.
- `missing_signal` — a ≥2-pin signal net with no guide block. Empty on
  both designs (guide-name resolution failure — an "extra" guide net —
  is a hard error at join, not a census row).
- `absent_expected` — a `net_names` net absent from the guide for a
  known reason: <2 member pins or non-signal members. Named, not a
  failure — gcd has none (VGND/VPWR live in `SPECIALNETS`, never
  `net_names`); picorv32 has 67 single-pin io-port nets
  (`irq[0..31]`, `pcpi_rd[0..31]`, `pcpi_ready`, `pcpi_wait`,
  `pcpi_wr`). Signal-ness has no net-level flag in `DesignDb`, so it
  is classified per member pin: an instance pin is signal unless its
  macro pin is `is_power` (unmapped is conservative-signal); an io
  port is signal iff it is in `io_pins` (`+ SPECIAL` ports are never
  members).
- `zero_coverage` — a (net, layer) with guide boxes but no covered
  track crossing (boxes miss every track on at least one axis). Empty
  on both designs.
- `region_escape` — a member pin of a guided net whose candidate
  shapes contain no in-region node on any layer. The partition gate:
  every member pin attaches or is named, printed per design. Measured:
  gcd 17, picorv32 592 — see §5. The flag is computed on the
  *pre-escape* region: `escape_extend` may re-attach the pin by adding
  bounded pairs outside the guide (§5), and each attempt lands in
  `RouteGraphs::escapes` with its `EscapeKind` — the flag keeps
  meaning "pin metal outside the guide region" while `escapes`
  records the rescue outcome.

`off_track`/`no_shapes`/`TrackGap` are empty on gcd/picorv32; any
entry is a named finding with its pin (`cell/pin` for instance pins,
port name for io pins), not a silent zero.

## 4. Claim boundary

The census gate proves **coverage and determinism on real inputs** —
every signal-net member pin has ≥1 candidate attachment on both
designs, and two runs emit identical point lists; the graph gate adds
the same claims for the region/node/edge enumeration and the pin
attachment partition. Access points and route nodes are *not*:

- **DRC-clean points**: a point may collide with macro OBS or another
  net's shapes — spacing/OBS pruning is the maze router's problem.
- **Track-assigned points**: the report enumerates candidates; choosing
  among them is the TA stage, a later ticket.
- **A reproduction of TritonRoute's AP set**: different algorithm, a
  candidate superset — no comparison against TritonRoute's `pin_access`
  output is claimed.

The route graph is *not*:

- **Costs or direction legality** — both axes are offered on every
  layer (`RouteEdge.axis` records which); preferred-direction legality
  and cost assignment are the maze router's concern.
- **DRC/OBS-pruned** — the region is guide-defined plus the bounded
  pin-halo escape (§5): ≤`halo_lines` index steps around a
  strict-escape pin's shape bbox and ≤`corridor_lines` steps of
  L-corridor back to the region. No node is dropped for spacing or
  blockage overlap. Via edges are likewise
  geometric only (§6): a shared crossing plus guide coverage, not a
  DRC-clean transition.
- **A reproduction of TritonRoute's `FlexGridGraph`** — this is a
  substrate the later search walks, checked by census, not by graph
  diff against the reference implementation.

The via model (§6) is *not*:

- **DRC-aware selection** — `ViaPair::default` is a declared policy
  pick (preferred-direction alignment → area → file order), not a
  per-site legality check; every candidate is retained for the later
  cost model.
- **Stacked/multi-hop transitions** — only one-cut adjacent edges are
  emitted; stacked vias are the search composing them.
- **A reference-via reproduction** — the reference join names the
  majority via per cut layer as evidence for the policy, not a target
  to match (the `mcon` pick is a documented name-only divergence on
  rect-identical candidates).
- **A preferred-anchor node model** — the reference anchors most vias
  at preferred-track crossings across two *different* layers
  (`via-edges.md` §3), positions our same-layer-crossing nodes cannot
  host. §7's relaxed via edges closed the transition gap without
  revising node semantics — each carries its true preferred-crossing
  position separately from its endpoint nodes.
- **FIXED-viarule parameterization** — a DEF `+ VIA <lef>` record is
  matched to its LEF def by the cut-layer triple only; any FIXED
  parameterization beyond that triple is unmodeled.

The routed result (§7) is *not*:

- **DRC-clean** — the occupancy model is spacing-lite: `w/2 + s`
  bands on track lines, no enclosure/cut rules, and unmerged
  OBS marks clipped against their own pin rects. A foreign wire
  that survives onto io-port pin metal is named in
  `RouteDb.pin_collisions` — a residual census, still not a
  search-time error class of its own. Min-area is the one
  rule family with a post-pass: §7's occupancy-strict patch lifts
  sub-bound components along in-plane edges and names what it cannot
  fix in `RouteDb.area_residuals` — residuals the emit gate surfaces
  as `*.6` findings, not a claim of min-area cleanliness; the emitted
  DEF carries the CLI verdict (`self_drc_verdict`, §8), not only a
  findings print.
- **A TritonRoute reproduction** — the search is a pathfinder-style
  tree extension over our own region graph with relaxed (non-strict-
  crossing) via transitions, not a port of `FlexGridGraph`/`drWorker`;
  the census checks connectivity, not route equality.

The emitted DEF (§8) is *not*:

- **Magic-DRC-verified** — the self-DRC gate runs our 50-rule
  `lef_expressible` subset on our own re-parsed output; the full
  Magic deck check on our routed DEF is `e6-drt-e2e`'s container
  gate, not this one's.
- **Connectivity-verified** — the subset checks geometry, not
  netlist continuity; opens beyond the named `unrouted` set and
  antenna checks are e2e scope.
- **Reference-geometry-identical** — the wire-length/via census vs
  `variants.delegated`/`baseline` is informational; topology
  differences are expected and the signed deltas are recorded, not
  gated.

## 5. Guide-bounded track graph

`drt::graph` turns the committed `<d>.guide` files (the OpenROAD
`global_route -guide_file` reference, already round-tripped by
`congestion::guide`) into the on-grid graph the maze search walks.

**Join** (`join_guides`): `resolve_guide_nets` maps each block to a
`NetId` by `guide_net_name` — an unmatched name is a hard error, never
a skip. `net_names` nets with no block classify into `missing_signal`
/ `absent_expected` (§3) in net order.

*Flow contract — clock nets*: the CTS-inserted tree (`clkbuf_*` cells
driving `clknet_*` nets plus the clock root net) lives in `NETS` as
ordinary signal nets and **is routed by `drt`** — the same flow
contract as TritonRoute (detail routing does not alter the CTS-fixed
tree topology). There is no clock-net exclusion: dropping the clock
tree from routing would leave it unmetaled, and the clock is usually
the highest-fanout net in the design — removing it would understate
measured congestion. Clock-specific quality treatment (route-first
ordering, non-default width/spacing rules) is deliberately deferred:
it binds against skew/EM concerns that only become measurable once
STA closure exists.

**Region**: per (net, layer), the union of the net's guide boxes on
that layer clipped to the track grid — a set of covered `(ix, iy)`
track-index pairs. Per box, two `partition_point`s on `tracks_x`/
`tracks_y` give contiguous index ranges and the cross product is
inserted; per-layer sets are kept sorted and deduped. Because coverage
is enumerated per box, diagonally disjoint boxes never spawn corner
nodes (a bounding `covered_x × covered_y` would). A `(net,layer)` with
≥1 box but no covered pair is a `zero_coverage` finding. Work is
`O(Σ box × tracks-per-box)`; the gate asserts the union bound
`nodes ≤ Σ_box |covered ix|·|covered iy|` per net — never `O(die)`.

**Nodes/edges**: one `RouteNode (layer, ix, iy)` per covered pair —
an x-track ∩ y-track crossing by construction. Edges join
consecutive-index nodes on the same layer on both axes
(`(l,ix,iy)–(l,ix+1,iy)` and `(l,ix,iy)–(l,ix,iy+1)`, each unordered
pair once) — the induced subgraph of the grid restricted to in-region
nodes, so an edge never wires across an uncovered corridor gap.
Emission order is fixed (layers ascending → pairs ascending → per
node the +x then +y probe, in node order): two runs are byte-identical
and the gate double-runs with nonzero totals. Per-net graph builds
run in parallel (drt-rayon) — the shared accumulators
(`zero_coverage`, `region_escape`, `escapes`, the per-pair/per-layer
censuses) become per-net partials folded serially in `join.nets`
order, so byte-identity holds under any thread count and is pinned
by `test_rayon_graphs_serial_identity`.

*Recorded simplification*: an edge trusts that the unit segment
between adjacent-index in-region nodes stays inside the union — two
boxes can cover adjacent x-tracks at one y-track while leaving a
sub-pitch sliver between them. GCell-aligned guide boxes abut, and
sub-track coverage is not modeled.

**Access hookup**: attachment is evaluated per pin over its
`drt::access::pin_shapes` candidate rects: a node `(l, ix, iy)`
attaches when it lies inside a pin rect — `xl ≤ x_ix ≤ xh ∧
yl ≤ y_iy ≤ yh`. The spec's literal reading ("an access point `(x,y)`
is attached when `(x,y)` is an in-region track crossing") degenerates:
APs carry `(track, rect_midline)` coordinates and a pin-rect midline
is almost never a track coordinate, so the literal check would escape
~89% of gcd's member pins (measured). The implemented rule is "the
crossing the AP designates" — every in-region node inside a pin shape
corresponds to an x-track AP and a y-track AP of that pin. A member
pin with zero attached nodes on every layer is a `region_escape`,
named in the census.

Measured escapes are two genuine classes: (a) the pin shape straddles
a GCell boundary and the in-box sliver holds tracks on one axis only —
gcd `_313_/X`, `_301_/B1`, `_307_/B1` and picorv32's 355 instance-pin
escapes (e.g. `_09474_/S`: FS-placed `mux2_1`, the li1 box stops at
the GCell edge mid-rect and each in-box fragment sees a single axis);
(b) io ports whose ±140 DBU `met2` square holds an x-track but no
y-track (gcd's 14 `req_msg`/`resp_msg` ports, picorv32's 237 io
escapes) — no complete crossing exists inside the pin shape. The
pinned gcd set is asserted by name in `tests/drt.rs`.

**Escape mechanism** (`escape_extend`, `GraphOpts::escape` — on by
default; runs between `transit_extend` and node emission): for each
member pin with no strict in-region node — the same covered-range
test the attach loop applies, factored as `strict_hits` — a **halo**
is built on layers `pin_lo..=max(pin_hi, first_unmasked)` (an li1 pin
gets {li1, met1, met2}, the whole via-descent stack to the
corridor-friendly surface): the covered pairs of the pin's shape bbox
with the covered index range inflated `EscapeCfg::halo_lines` (=2)
steps on each axis, each candidate kept only where
`hull.point_allowed` passes and it is not already in `region`.
When the halo already touches `region` (an index-adjacent pair
induces an edge at emission) the pairs merge and the pin attaches —
`EscapeKind::Halo` with span 0. Otherwise the argmin-span layer —
`escape_span`, a bounded windowed enumeration of the layer's region
pairs (distance on an unobstructed 4-connected index grid is
Manhattan distance; each pair is pruned in O(1) by its distance to
the halo bbox — `cap = corridor_lines` (floored at 1, since an
adjacent pair needs no corridor) for candidates, uncapped on
the refusal path so the recorded gap is exact — never a grid BFS),
the unmasked surface winning ties — tries an L-corridor of
≤`EscapeCfg::corridor_lines` (=8, ≈1–2 GCell pitches) index steps
back to it: every corridor pair must pass `point_allowed` or the next
candidate layer is tried. Outcomes: `halo(span=N)` corridor landed;
`corridor_masked` every within-bound corridor died at the mask (the
legal halo stays, so the pin can still attach); `corridor_bound
(span=N)` the nearest region pair exceeded the bound (N the measured
gap); `no_anchor` no non-halo region pair on any escape layer — the
corridor had no target; `halo_empty` no candidate survived
(sub-pitch rects, mask-sealed windows). The refused kinds add no
pairs; the pin's final `FailKind` follows the route-time attach
ladder — `Unattachable` when every rung is empty, `NoPath` when a
transit-island/projection/access landing survives (the fixture's
escape-off arm is the latter). The corridor bound is total
Manhattan index steps,
both legs — a rescue window for "guide box stops just short", not an
arbitrary rewrite. Records land in `RouteGraphs::escapes` (net, pin,
kind, `pairs_added`, `corridor_span`) and the fail line carries
`escape=<token>` for escaped pins (§8). Measured: gcd
{halo: 7, halo_empty: 10}, picorv32
{halo: 425, corridor_masked: 9, halo_empty: 158}.

Router implication: the maze side needs no escape code — halo and
corridor pairs enter `region` before emission, so strict attach,
`project_attach`, `access_vias` and `relaxed_vias` all see them, and
the §7 occupancy checks apply identically (no exemption path) —
proven by the fixture's `OccMode` enabled-vs-disabled arm on a
foreign `Pin` band that geometrically covers only escaped pairs
(`Obs`/`ObsPin` cannot contrast — they hard-block before the
`Disabled` check). The
§7 projection fallback remains the attach path for class-(b) io
ports whose inflated window still holds no complete crossing (gcd's
10 `halo_empty` records), plus `spare_above = 1` region layers for
OBS-sealed pockets: guide boxes bound the search in XY, but the
guide's layer choice does not bind which layer detailed routing taps
on. The remaining recorded gap is the met2–met3
transition itself (§6's disjoint-grids gap) — relaxed edges bridge
strict-crossing sparsity *within* a pair whose upper preferred lines
exist, and met2–met3 has no transition path at all.

## 6. Via model

`drt::via` builds the per-design `ViaTable` and `drt::graph` emits
`ViaEdge`s — the layer-transition half of the substrate.

**Candidate table** (`via_table`): every LEF `VIA` in
`tech.via_defs` (file order) then every resolvable DEF `VIAS` record
in `db.def_vias` (record order) is expanded at the origin by
`drc::geom::expand_via` into `ViaCandidate.rects` — the same geometry
the DRC walkers price — plus its total painted `area_dbu2`. The DEF
reader now retains those records: `+ VIARULE` generated records keep
their `GeneratedViaGeom`; `+ VIA <lef>` records resolve through
`tech.via_by_name` and keep `ViaGeom::Lef` under their DEF name;
`+ RECT` inline records stay unresolvable and are not retained (same
lazy-error semantics as wire resolution). A def whose `(lower,
upper)` is an adjacent pair joins `pairs[lower]`; any other span is a
named `UnmatchedVia`, and a pair with zero candidates is a named
`ViaGap` — sky130 has neither on real inputs (all 25 LEF defs land on
adjacent pairs; the placed DEFs' four generated records add one each
to met1–met2 … met4–met5).

**Default policy** (`ViaPair::default`): `min` by
`(nonpref_metal, area_dbu2, declaration order)` — first the count of
metal rects elongated *against* their layer's preferred direction
(the techlef's `PR`/`PR_R`/`PR_M`/`PR_MR` naming encodes which metals
ride the preferred direction), then total painted area, then file
order. This is a declared pick, not DRC-driven selection; every
candidate stays in the table for the later cost model.

**Reference join** (the census test deserializes
`<d>.drt.reference.json` and groups `vias_per_cut_layer` by the
file's `via_names_meaning` mapping): sky130 picks `M1M2_PR`,
`M2M3_PR`, `M3M4_PR` on `via`/`via2`/`via3` — the policy's pick on
all three. On `mcon` the reference majority is `L1M1_PR_MR` while the
policy picks `L1M1_PR`: the two candidates are **rect-for-rect
identical** (asserted in `test_via_candidate_table`), so the
divergence is name-only — the reference's rotated-name twin is the
same painted geometry. `via4` has candidates but zero reference
instances on both designs; its `M4M5_PR` pick is policy-only,
unobserved.

| pair | cut | candidates | default | ref majority | ref total |
|---|---|---|---|---|---|
| li1–met1 | mcon | 5 | `L1M1_PR` | `L1M1_PR_MR` (name-only) | 884 / 26,365 |
| met1–met2 | via | 6 | `M1M2_PR` | `M1M2_PR` | 883 / 31,789 |
| met2–met3 | via2 | 6 | `M2M3_PR` | `M2M3_PR` | 28 / 1,784 |
| met3–met4 | via3 | 6 | `M3M4_PR` | `M3M4_PR` | 2 / 90 |
| met4–met5 | via4 | 6 | `M4M5_PR` | unobserved | 0 / 0 |

(ref totals: gcd / picorv32; the met1–met2 row groups `M1M2_PR` and
`M1M2_PR_MR`, both present in the reference.)

**Via edges** (`NetGraph::via_edges`): a `ViaEdge{lower, upper}`
joins node `(l, ix, iy)` to node `(l+1, jx, jy)` iff the lower node's
physical `(x, y)` binary-search-hits *both* upper track lists and the
resulting `(jx, jy)` is a covered upper pair — the same coordinate a
track crossing on both layers *and* guide-covered on both.
Non-preferred-axis tracks count: every coordinate in a layer's
`tracks_x`/`tracks_y` is a real grid line. Each lower node emits ≤1
edge and distinct coordinates map to distinct upper nodes, so ≤1 via
edge exists per coordinate per pair. Emission is deterministic
(adjacent pair ascending → lower node order) and geometric only — no
`ViaTable` is consulted: edges are the shared-crossing evidence,
candidate legality/pricing is the router's join. Per-pair totals land
in `RouteGraphs::via_edges_per_pair`.

**Census** (`test_via_edge_census`, pinned per design):

| pair | gcd | picorv32 |
|---|---|---|
| li1–met1 | 6,636 | 180,427 |
| met1–met2 | 322 | 11,148 |
| met2–met3 | 0 | 0 |
| met3–met4 | 2 | 47 |
| met4–met5 | 0 | 0 |
| **total** | **6,960** | **191,622** |

Two named zeros. **met2–met3 is an edge-domain tech gap**: met2's
DEF grids are `230 + 460k` (≡10 mod 20) on both axes while met3's are
`340 + 680k` (≡0 mod 20) — the coordinate sets are disjoint, so *no*
shared crossing exists anywhere on the die; `M2M3_PR` vias are
legal on track-adjacent geometry the strict crossing rule cannot see.
The router will need an offset-snap rule (TritonRoute places `via2`
freely — the reference has 28/1,784 instances) before this pair can
route; recorded, not worked around. **met4–met5** has shared
crossings (both ≡20 mod 40; e.g. `x = y = 39100` on gcd's grid) but
zero guide-covered node pairs on both designs — a coverage gap, not
a grid gap.

**Fixture** (`test_via_edge_fixture`, synthetic LEF/DEF): a node
present on the lower layer only — same `(x,y)` fails the upper
track-list search — gets no via edge, and a coordinate shared by both
grids but outside the guide gets none either; the gate asserts both.

## 7. Maze search

`drt::maze` connects each guided net's member pins inside its region
graph — snapshot-search / ordered-commit (drt-rayon): in each soft
iteration every net in `bad` searches against the iteration-start
occupancy in parallel, then the outcomes commit serially in `bad`
order; the last (hard) iteration keeps the serial interleave because
its in-search foreign-hit blocking needs live occupancy. The
committed stream is a pure function of the inputs, so output is
deterministic at *any* thread count — but it is **not**
serial-identical to the old interleave (searches no longer see
same-iteration earlier commits, so stale conflicts land as
provisional collisions and re-queue — `route_digest` legitimately
moved, re-pinned in `tests/drt.rs`). `route_nets` returns a
`RouteDb`:
per-net `NetRoute`s (merged wire segments, via placements, connected
pins), a named unrouted report, the post-hoc collision census, and
the iteration count.

**Region input**: the tests build graphs with
`build_route_graphs_ext(.., GraphOpts{spare_above: 1, escape:
Some(EscapeCfg::DEFAULT)})` — every guide box's XY
is also covered on `top_guided + 1`, and strict-escape pins get the
§5 bounded halo/corridor pairs merged into `region` before emission.
Guide boxes bound the search in
XY, but their layer choice does not bind detailed routing: OBS-sealed
pin pockets are reached one layer above the global route's pick
(OpenROAD's gcd `_038_` escapes its li1+met1 guide on met2 inside the
same guide XY — the precedent this spare layer answers).

**Attach sets**: strict `pin_nodes` first — the §5 in-region
node-inside-pin-rect rule. When strict is empty the pin falls back
to **projection** (`project_attach`): for each candidate rect
`(l, r)`, the in-region nodes on `l` whose `ix`/`iy` sit inside the
rect's covered track ranges expanded by one line on each side, on at
least one covered line. A met2 io-port square holds an x-track but no
y-track, so the tapping wire runs *along* that x-track and the
adjacent-line nodes are the connection points; the one-line margin
matters because a far node on a covered line can coincide with
another pin's attach node, which `absorb_taps` would claim as a
zero-edge connection. A projected tap node may sit off the pin
shape — `route_one_net` paints the single-axis **access stub**
closing the gap at extraction (the node's x or y lies inside the
rect's covered range by `project_attach` construction, so the stub
is always axis-aligned and reaches the pin metal); `NetRoute::
projected` names every pin connected this way (gcd: 8). The implied
stub is committed metal, so admission is occupancy-checked twice:
`project_attach` scans it against the premark-only occupancy at topo
time (`Net` marks cannot exist yet), and `try_pin_paint` re-scans
against live occupancy before painting — the `attach_verdict`
split (`Obs`/`ObsPin` immovable always; foreign `Net`/`Pin`
provisionally attachable under the soft-pass gate below) refusing
any candidate whose only stub must cross fixed blockage; refused
candidates exhaust named, never hang. A pin with
empty strict *and* projection sets is `Unattachable`.

**Edge classes** — one unified `u32` index space per net:
`[0, E)` in-plane edges, `[E, E+V)` strict via edges (§6's shared
`(x,y)` crossings, gated on `pairs[k].default.is_some()`), `[E+V,
E+V+R)` **relaxed via edges**. A real via needs a *preferred*-track
crossing — the vertical layer's x-track and the horizontal layer's
y-track — not a same-layer-node crossing; strict crossings coincide
only every 7820 DBU on li1–met1/met1–met2 and never on met2–met3
(the §6 gap), so strict edges alone leave pin areas disconnected.
For every node `v` on routing layer `k` (with `k+1` a routing layer
and `pairs[k].default` set) the maze synthesizes one relaxed edge:
upper `Horizontal` ⇒ via at `(v.x, nearest upper y-track)`, `b` the
in-region upper node on that line nearest `v.x` (bracketing entries
of the sorted ix list, lower index on ties); upper `Vertical`
mirrors it. The true position `(x, y)` sits on both layers'
preferred wires; the hang node is the same wire a track step away at
most. Recorded looseness: the implied stubs may step outside the
guide boxes (boxes are GCell-boundary, not exact) and are not
searched — but they *are* committed metal, occupancy-scanned via
`scan_stub` before the via footprint check and emitted as real
`WireSeg`s at extraction. **Single-nearest rule (recorded gap)**: if
the nearest upper preferred line holds no in-region node, `v` gets
no relaxed edge — a named stranded-pocket class; on gcd it stays
theoretical (`unrouted=0`), while picorv32 measured 65 `NoPath`
nets inside already-`met2`-connected guide unions at the v0.12.4
census (pockets, OBS seals, or final-pass occupancy —
`docs/results.md`). This includes
met2–met3: `M2M3_PR` is a default pair, so relaxed edges do give
it a transition path wherever a nearby met3 preferred line carries
in-region nodes — the §6 "dead capacity" note survives as the
met3-bridge residual class (whose ≤met2 guide union only met3+
rejoins: 43 picorv32 nets at the v0.12.4 census, 142 bridged
unions over the current unrouted set — the probe splits that
union census into its `geom_met3_bridge` class count and
probe-rescued nets, `docs/results.md`; the census test's
classifier names both classes and rejects anything else).
Emitted in node
order — deterministic; parallel strict/relaxed edges coexist and the
equal-`VIA_COST` tie breaks toward the strict arc (CSR order), with
extraction deduping the placement on `(lower, x, y)`.

**Search** (pathfinder-style tree extension): `NetTopo` keeps only
the occupancy-snapshot half of per-net state — attach sets, the
`PinCover` hull mask, pin-anchored access arcs, and `cover` —
captured once per net against post-premark occupancy. The
occupancy-free half (`NetAdj`: member CSR, relaxed vias, CSR
adjacency over the unified index space) plus the `NetGraph` itself
is rebuilt per attempt — pure functions of the kept topo and the
shared inputs, byte-identical arc order (see "Resident footprint"
below). The tree seeds at the driver
pin's attach set (`net_driver`, else the first attachable member in
`net_pins` order). Each extension round: a unit-weight BFS over all
arc classes from every unconnected attachable pin's attach set fills
`hop[v]` (occupancy-blind, so it undercounts — a consistent
heuristic since every edge costs ≥1 hop); a `BinaryHeap` keyed
`(g + hop, node)` then pops the same minimum-`g` target a plain
Dijkstra would without flooding the region. `u32::MAX`-hop nodes
sort last; the wave still exhausts before `None`, so the `NoPath`
verdict is unchanged. On a hit the `parent` chain backtracks to the
tree — provably simple (strictly decreasing `dist`), but bounded at
`nodes.len()` steps so a broken invariant surfaces as `NoPath`,
never a hang. `absorb_taps` then marks unconnected pins whose attach
set already touches the tree (shared attach nodes connect for free).
Wave exhaustion with targets left ⇒ the remaining pins are `NoPath`.
Each arc relaxation prices its edge through `edge_cost` — an
occupancy scan plus the foreign-net verdict below. Since v0.17.3 the
per-attempt `NetRun.ecost` memo caches that `Option<u32>` per
unified edge id: the pricing inputs (`occ`, `hist`, `hard`, `mode`,
`res_hist`) are fixed until the post-search commit, so a hit is the
bit-identical recompute result and the repeated evaluations across
rounds and PQ re-pops cost one occupancy scan per unique edge per
attempt. The memo is `NetRun`-scoped — never shared across attempts,
where `occ`/`res_hist` differ.

**Attach-cost-aware steering** (`wave_steer`, default-on since
`drt-wave-steer-default` — `--no-wave-steer` opts out;
`docs/e6-negotiation.md` §3.4, `drt-wave-steer`): each
attempt first builds an attach-offer table — `attach_offer(pi, v)`
prices the cheapest §3.2 attach candidate `v` alone could commit
for pin `pi` (the `try_pin_paint` Proj/Access arms restricted to
one node, the configured block price when nothing is admissible —
`ATTACH_BLOCK_PRICE` shipped, `--attach-block-price` overrides for
sweeps). Each extension round then charges `attach_w[to]` — the min
offer over the round's unconnected attachable member pins — inside the
relaxation (`nd = d + ec + attach_w[to]`), so the first-target-pop
means cheapest *path+attach*, not cheapest path. `hop`, `found`,
backtrack, and `absorb_taps` are unchanged; `OccMode::Disabled`
never builds the table (byte-identical), `wave_steer: false` leaves
`attach_block_price` dead config, and `--no-wave-steer` reproduces
the pre-flip OFF route byte-identically (`0xb5e6912dae8f0634` gcd /
`0x1fd7693db8b786c4` picorv32). Measured on gcd: +10
routed nets at ≥16× `route_ms`; on picorv32: −323 unrouted nets
(−15.1 %) — shipped default-on with the bounded `RelativeMin`
surcharge after `drt-closure-cost` brought same-session
steered/OFF `route_ms` to 1.09× (`docs/results.md` 2026-12-01,
2026-12-03); the `drt-wave-steer-picorv32`
sweep found no better `attach_block_price` (flat across
{4096, 16384, 65536, 1048576}).

**Surcharge normalization** (`steer_surcharge`, `drt-wave-steer-
bounded`): `attach_surcharge_table` rebuilds `attach_w` per round
under one of two `SteerSurcharge` modes. `Absolute` charges the
raw offer (the unbounded semantics above); `RelativeMin` — the
shipped steered mode, `MazeConfig::default()` and
`--steer-surcharge relative-min` — subtracts the round's minimum
target offer first, so a uniform-offer round (the all-block-price
hard-iteration flood that produced the 2.89×) charges zero
surcharge and its settled A* frontier degenerates to the unsteered
one. The subtraction is a per-round constant: `argmin(path +
offer)` is unchanged, so the route is bit-identical to `Absolute`
while the settle count (`phases.pq_pops`, `SlowNet.pops` under
`GRUS_DRT_TIMING`) is bounded by the normalized frontier.
`steer_paid`/`steer_blocked` recover the raw charge as
`w[v] + base`, keeping the census comparable across modes.
`steer_surcharge` is dead config unless `wave_steer` builds the
offer table; `Absolute` remains the reproduction escape.

**Costs** — hop count, not distance (recorded simplification):

| constant | value | meaning |
|---|---|---|
| `PREF_COST` | 1 | in-plane edge along the layer's preferred axis |
| `OFF_AXIS_COST` | 2 | in-plane edge against it (stubs/jogs) |
| `VIA_COST` | 4 | one layer transition, strict or relaxed |
| `OCC_PENALTY` | 8 | per distinct foreign net hit, soft iterations |
| `HIST_STEP` | 8 | added per re-queue to the penalty multiplier |
| `RES_HIST_STEP` | 4 (opt-in K2 pick; shipped default `RES_HIST_STEP_DEFAULT = 0`; bundled with `--ripup-mode displacer` as `--preset quality`) | `step · Σ` stored demand over the edge's committed cells, soft iterations |
| `ATTACH_BLOCK_PRICE` | 1<<16 (shipped default; `--attach-block-price` overrides for sweeps) | attach-entry surcharge when a node offers no admissible §3.2 candidate — last-resort, never unreachable (`wave_steer` on, the shipped default; dead config under `--no-wave-steer`); the shipped steered mode normalizes it per round via `SteerSurcharge::RelativeMin` (`--steer-surcharge`), `Absolute` reproduces the unbounded route |
| `MAX_ITERS` | 8 | iteration cap; the last iteration is hard mode — a `displacer` posture's blocker rip-up extension can add `ATTACH_EXT_MAX_WINDOWS · (ATTACH_EXT_SOFT_ITERS + 1)` more (`drt-neg-attach-stub`, generalized by `drt-neg-wave-blockers`, iterated by `drt-neg-wave-residual`) |
| `ATTACH_EXT_SOFT_ITERS` | 3 | soft rip-up iterations granted per fired window, on top of the cap + one new hard iteration, when the hard iteration still refuses attachable pins whose blocker sets name committed `Net` routes — attach-offer blockers or wave-death blocker owners; `displacer` postures only |
| `ATTACH_EXT_MAX_WINDOWS` | 3 | extension windows per run — each fire re-derives the owner union from that hard iteration's fresh failure census (`drt-neg-wave-residual` Phase B: the Phase-A census showed the single window's walls mostly moved, so a bounded second window keeps negotiating; `drt-blocker-ext-w3` measured the third: it fired on both s4 postures and still bought unrouted nets — picorv32 s4 892→790 nets / 2,563→2,431 pins at +23.5% `route_ms`, gcd s4 17→12 nets / 34→23 pins at +20%; `drt-blocker-ext-w4` measured the fourth and reverted: it fired on both s4 postures at `fired_iter=20` and still bought nets — picorv32 s4 790→706 / gcd s4 12→11 — but gcd's marginal yield fell below the pre-registered floor (0.70 nets/s < `G3/4` 0.97), so 3 is the measured sweet spot; `drt-blocker-ext-w4-postb1` re-measured on the post-B1 tree with a same-session `G3_p` reference and reached the same verdict — the fourth window fired on both s4 postures at `fired_iter=20` (`iterations` 20→24), picorv32 s4 improved further (752→659 nets / 2,536→2,343 pins) while gcd s4 stayed flat at 10 nets for +55–93% `route_ms`, failing the `G3_p/4` efficiency floor (0.000 < 1.080 nets/s) and the route-time budget, so the bound stays 3) |

Mechanism B's attach-candidate scoring (`try_pin_paint`) reuses
`OCC_PENALTY`, `HIST_STEP`, and `res_hist.step` through the same
`(OCC_PENALTY + hist·HIST_STEP) · k_foreign +
RES_HIST_STEP · Σ res_hist[cells]` formula the wave edge cost
uses — it adds no constants of its own. `attach_offer` (the
`wave_steer` price table) scores through the identical formula, so
the wave's attach-entry surcharge and `try_pin_paint`'s candidate
ranking can never disagree about what an attach costs.

The preferred axis follows §1's direction-to-axis flip: a
`Horizontal` layer's `Axis::X` edges cost `PREF_COST`; `Vertical`'s
`Axis::Y` edges.

**Occupancy** (`Occupancy`): committed geometry — macro OBS, pin
shapes, committed wires/stubs, via footprints — rasterized onto
track lines so an edge's conflict check is a per-line interval
query. Per layer, `lines_y`/`lines_x` are `Vec<Line>` indexed by
track position — the mark domain is exactly the track index set
(rasterization only ever touches track lines), so a slot index
replaces the old `BTreeMap<i32, Line>` keyed lookup — with the
sorted coordinate lists `coords_y`/`coords_x` held alongside for
`Hit.line` reconstruction and the `scan_rect`/`rasterize` window
`partition_point`s. A `Line` is `lo`-sorted `ivs` plus a `max_hi`
skip index per `SKIP_CHUNK = 16` chunk (rebuilt eagerly from the
dirty chunk; a scan skips `max_hi ≤ qlo` chunks and stops at
`lo ≥ qhi` — identical hit *set*, both consumers order-insensitive).
A rect `r` marks
`[r.yl, r.yh]` on every vertical line inside the strict
`w/2 + s` band (`w/2 = width_dbu/2`, `s = min_spacing_dbu()`) and
`[r.xl, r.xh]` likewise on horizontal lines; `perp_*` stores the
perpendicular extent so `scan_rect` runs the true 2-D test on via
footprints. Candidate `scan_wire` hits are intervals overlapping
`[c − w/2 − s, d + w/2 + s]` — edge-distance `< s` along the line;
perpendicular `< s` is guaranteed by the band. A collision sliver
containing no track line on either axis is the recorded miss class.
Cut-layer occupancy stays unmodeled (spacing-lite); io-port rects
mark `Pin(own_net)` (pre-mark below) — the unmarked class produced
real emit-time `met3.2` findings the first gate run surfaced.

The `ScanStats` census counts through cache-line-padded
`AtomicU64` slots indexed by a per-worker ticket (a `Cell` would
block `Sync`, and a single shared word serialized the inner scan
loops ~7× under parallel search); totals stay exact because the
query stream is a pure function of the occupancy state each
iteration opened with.

Four occupant classes in `hit_verdict`:

| mark | soft iteration | last iteration (hard) |
|---|---|---|
| `Obs(cell)` (OBS clipped against the cell's pin rects), `Obs(u32::MAX)` (net-less pin metal, PDN) | hard block | hard block |
| `ObsPin(own)` (instance-pin metal) | free | free |
| `ObsPin(foreign)` | hard block | hard block |
| `Net(own)` | free | free |
| `Net(foreign)` | `+(OCC_PENALTY + hist·HIST_STEP)` per distinct foreign net | hard block |
| `Pin(own)` | free | free |
| `Pin(foreign)` | same penalty, pooled into the distinct set — and recorded (below) | hard block |

The **pin-rect exemption** replaces the old whole-cell carve:
`premark_obs` clips every cell's OBS paint against the cell's own
pin rects — the pin-area part becomes an `ObsPin(pin_net)` mark
(own-free, foreign hard block; instance-pin metal sits inside a hull
where Magic reports a foreign landing as a subcell overlap, so
soft-pricing cannot apply), and the residual slabs wall *every* net,
the host's included — real access keeps full `w/2 + s` clearance to
non-pin OBS like the delegated routes do.

`Pin` marks (io-port rects, outside every hull) are the asymmetric
case: rip-up cannot move a port, so the *wire* is the movable party.
A foreign `Pin` hit is soft-priced like `Net` in soft iterations but
recorded as a **directed** provisional `Collision` (`a` = the
committing wire net, `b` = the pin's owning net) that re-queues `a`
alone — re-queuing the pin's net would churn the queue without
clearing the mark, and `hist[b]` would escalate unfairly. On the
last iteration a foreign `Pin` hit is a hard block like `Net`; a
wire×pin overlap that nevertheless survives is named in
`RouteDb.pin_collisions` (the `pin_overlap_census`, expected empty —
an entry is a residual, never hidden). Instance-pin `ObsPin` hits
stay unrecorded: already a hard block, so a recorded hit would mean
the edge was never committed, or a bug. Macro OBS marks use the
**unmerged** `obs_rects_raw` set — the `merge_connected_obs` bbox
fills the decap/edge gaps pins need.

**Pre-mark** (`premark_obs`, once at `route_nets` start — a thin
`premark_marks(.., io_pin_marks: true)` wrapper so the probe can
rerun the same rasterization minus io-port `Pin` marks): every
`{Placed, Fixed, Cover}` cell's `obs_rects_raw` +
`pin_obs_rects` on routing layers, clipped against the cell's own
pin rects → `Obs(cell)` (the `drc::geom` source-4 convention —
`orient_rect` + translate); every member pin's shapes →
`ObsPin(own_net)` for instance pins, `Pin(own_net)` for io-port
rects, `Obs(u32::MAX)` when the pin has no net (the shared
`rasterize_pin_marks` rule — `pin_overlap_census` rebuilds exactly
these marks so the census measures what the router saw); and every
PDN `SPECIALNETS` wire rect and via-stack routing-layer rect
(`expand_via`-expanded) → `Obs(u32::MAX)` — signal routes must hold
the `w/2 + s` band off the power grid, the shapes the emit-time
self-DRC measures spacing against.

**Commit** (`commit_route`): merged wire rects (`± w/2`), relaxed-via
stub wires, projected-pin access stubs, and via footprints (the
default candidate's routing rects shifted to the placement) →
`Net(net)`, logged as `Mark`s — the rip-up journal (`unmark` frees
them).

**Order and rip-up**: nets commit in `bad` order (a
`join.nets`-ordered subset). In soft
iterations the foreign hits a committed edge actually took are
recorded as provisional `Collision`s deduped on `(a, b, layer, line,
lo, hi)` — foreign-`Net` hits canonically (`a < b`), foreign-`Pin`
hits *directed* (`a` = wire net, `b` = pin net). The scan runs at
commit time (`edge_collisions` inside the ordered-commit loop)
against live `occ` — prior-iteration marks plus every earlier
same-iteration commit — which is what makes same-iteration stale
conflicts from snapshot search visible; under `OccMode::Enabled` it
precedes each `commit_route` rasterization. After each round:
`bad` = unrouted nets ∪ both parties of every net×net provisional ∪
the `a` side only of every wire→pin provisional — and a collision's
foreign party may be a kept net (committed in an earlier iteration,
its marks still in `occ`), so `bad[i+1]` need not ⊆ `bad[i]` and
`iter_progress` is not guaranteed non-increasing; each bad net's
marks are ripped up and its `hist` escalates — per-net escalation
breaks the two-net ping-pong cycle. `MazeConfig::ripup`
(`RipupMode`, `docs/e6-negotiation.md` §2.4, `drt-displacer-ripup`)
selects the rule: `BothParties` (the shipped default) is the
construction above; `Displacer` builds `bad` as failed ∪ the
committers whose `probe_collisions` recorded ≥1 foreign `Net`/`Pin`
hit — the displaced-upon party keeps its route, so `bad[i+1] ⊆
bad[i]` there; `ResHistOnly` resolves to `Displacer` iff
`res_hist_step > 0`. `OccMode::Disabled` never probes, so every
mode degenerates to the failed-only set and stays byte-identical.
Kept nets stay committed and
price later re-routes. Cap `MAX_ITERS = 8`; the last iteration runs
hard mode and its failures become the unrouted report. Each
iteration's `bad`-set size, committed-route count, and deduped
provisional `Collision` count (net×net + wire→pin) are recorded in
`RouteDb.iter_stats` (one `IterStat` per iteration; the hard
iteration always records `prov_collisions = 0` since foreign hits
block instead of reporting). `OccMode::Disabled` (the
fail-proof knob) skips foreign-`Net`/`Pin` checks and collision
recording entirely; `Obs` and foreign `ObsPin` still block — fixed
blockage, not "occupancy". After the cap, two post-hoc censuses run
(`Enabled` only): `overlap_census` rebuilds every route's wire rects
and via footprints into a fresh occupancy (no OBS) and reports each
cross-net pair whose `R + s`-intersect rule violates — the exact
`RouteDb.collisions` list; `pin_overlap_census` rebuilds the route
`Net` marks plus the `rasterize_pin_marks` premarks and reports each
wire×`Pin`/`ObsPin` pair the same rule violates — the directed
`RouteDb.pin_collisions` list.

**Attach-blocker rip-up extension** (`drt-neg-attach-stub`): the
`neg_attach_stub` residual class was decomposed by Phase-A
attribution — `attach_offer` now returns an `AttachOffer { price,
cls }` whose `cls` classifies each attach node's candidate
pool (`OFFER_CLEAN`/`FOREIGN`/`IMMOVABLE`/`NONE`, clean taking
precedence), and `AttachCensus` carries per-pin offer-class counts,
foreign `Net`/`Pin` blocker owner sets (`AttachBlockers` — one row
per `(pin, node)` offer pair, collected in `attach_offer`'s
candidate scan), and per-class trajectory
counters (`n_clean`/`n_prov`/`n_refused`/`n_notatt`). The offer
table exists only under `wave_steer && OccMode::Enabled`; the
class counts and trajectory counters it feeds are observational,
while `AttachCensus.blockers` feeds the re-queue set of the
extension below. `drt-attach-blocker-scope` narrowed that set to
the measured wall: the post-wave fold — where `run.in_tree` and
`cls` are both final — unions a node's foreign owners into the
pin's `blk_*` fields only when the node is in-tree and its offer
is not `OFFER_CLEAN`. Out-of-tree nodes are skipped `not_in_tree`
by `try_pin_paint` before any occupancy scan, and an
`OFFER_CLEAN` node always pools a clean candidate ahead of its
foreign ones, so neither can wall a refused pin; owners seen only
on such nodes stay census-display fields and never reach
`AttachCensus.blockers`. The attribution named one dominant
mechanism on gcd and picorv32: every refused pin's offers were
*clean* but sat on nodes the wave never grew into the tree
(`clean_miss` dominant), while every in-tree candidate evaluated
`Foreign` and named committed `Net` routes as blockers. Under
`Displacer` those blockers are immortal — a cleanly-committed
route never fails and never becomes a displacer, so its marks
stand for the whole run while the provisional attacher re-queues
into the same wall every soft iteration. When the hard iteration
still refuses attachable pins whose blocker sets name committed
`Net` routes, the loop converts that iteration into
`ATTACH_EXT_SOFT_ITERS` (3) soft rip-up iterations plus one new
hard one: the failed nets re-queue together with every named
blocker net — marks unmarked, `routes[i]` cleared, `hist`
escalated — giving the foreign marks one bounded negotiation
window to move. The extension is bounded
(`ext_windows < ATTACH_EXT_MAX_WINDOWS`, `drt-neg-wave-residual`
Phase B — it was one-shot `attach_ext_done` before the census
showed the first window's walls mostly moved),
deterministic (blocker union is a `BTreeSet` in census order),
and gated to `displacer` postures: under `BothParties` the same
attach collisions already land in `prov` and re-queue both
parties every soft iteration, so shipped-default routes stay
byte-identical. It is also inert without the offer table —
`AttachCensus.blockers` is populated only from `attach_offer`'s
`AttachBlockers`, which exists solely under `wave_steer &&
OccMode::Enabled`, so `--no-wave-steer` and `OccMode::Disabled`
runs name no blockers and never extend — and under every
non-`displacer` `RipupMode` resolution (`BothParties`,
`ResHistOnly` at step 0) by the same gate. Measured: the
extension took picorv32 s4 unrouted 1,452 → 1,094
nets with `neg_attach_stub` 941 → 588 pins (836 → 497 nets) —
fired once at iter 8 with 631 blocker nets — and blocker scoping
then moved it to 1,091 nets / 2,726 pins (`blk_net` 638 → 610,
`neg_attach_stub` 588 → 590 pins); gcd s4 went 53 → 30 → 28
nets (`blk_net` 10 → 7, extension re-queue 32 → 30 blocker
nets), `neg_attach_stub` 35 → 10 → 7; gcd
steered-default and the picorv32 default/steer postures
byte-identical (per-leg numbers in `docs/results.md`).

**Wave-death blocker owners** (`drt-neg-wave-blockers`): the
`neg_wave` residual got the same treatment. Phase A made the
wave-death postmortem's `UnroutedNet.blockers` records carry the
blocking mark's owner — `WaveBlocker { layer, kind, owner }`
replaces the bare `(layer, kind)` pair, with `owner = Some(NetId)`
on `ObsPin`/`Net`/`Pin` marks and `None` on `Obs` cell blockage —
so the probe's pairing rule (`blockers.len() == #NoPath`) and its
kind-2/3 → `neg_wave` classification read `.kind` only and every
class count is preserved by construction. The `WB|` census lines
in the s4 legs aggregate the owner sets: paired/unpaired nets,
per-(cause × kind) evidence, the kind-2 owner universe, its
committed split, and its overlap with `AttachCensus.blockers`'s
owner universe. Phase B generalized the extension above: at the
same one-shot decision point the kind-2 (`Net`) owners across the
hard iteration's `unrouted[*].blockers` union into the re-queue
set — `Pin`/`ObsPin` owners are excluded because a fixed premark
cannot be ripped (the `prov_pins` wire-side-only rule encodes the
same asymmetry), and owners absent from `net_idx` or already
unrouted filter out with the attach side's `routes[i].is_some()`
retain. The wave-dead net itself never commits, so its walls get
no `prov` edge — under `BothParties` the gate stays a scope
decision (attach-side blockers already re-queue through `prov`),
and a BothParties wave extension is a named follow-up, not a
coverage claim. `drt-neg-wave-residual` Phase B then iterated
the window: `attach_ext_done` became `ext_windows <
ATTACH_EXT_MAX_WINDOWS` (= 3 since `drt-blocker-ext-w3`,
re-confirmed as the measured bound by `drt-blocker-ext-w4`
and again on the post-B1 tree by
`drt-blocker-ext-w4-postb1`) —
each fired window's final hard
iteration re-derives the same union from that iteration's fresh
`unrouted`/`AttachCensus` records and fires again while the
owner set stays non-empty, so `iterations` may reach
`max_iters + 3 · (ATTACH_EXT_SOFT_ITERS + 1)`. The `drt:
blocker-ext` timing line reports the window index plus the
attach- and wave-side contributions (`window=N attach_blk=A
wave_blk=W`). Measured: gcd s4 unrouted 28 → 24 → 17 → 12
nets (`neg_wave` 33 → 18 → 14 → 15 pins, `neg_attach_stub`
7 → 25 → 15 → 3 as surviving pins die at the next wall);
picorv32 s4 1,051 → 892 → 790 nets / 2,674 → 2,563 → 2,431
pins (`neg_wave` 1,406 → 1,410 → 1,325, `neg_attach_stub`
626 → 511 → 458; per-leg numbers in `docs/results.md`), then
the post-B1 `extend_clean_miss` tree extension took picorv32
s4 790 → 752 nets / 2,431 → 2,536 pins and gcd s4 12 → 10
nets / 23 → 12 pins.
`drt-blocker-ext-w4` measured a fourth window on both s4
postures — it fired at `fired_iter=20` (`iterations` 20 → 24)
and still bought unrouted nets (picorv32 s4 790 → 706 at
+34.5% `route_ms`, gcd s4 12 → 11 at +18.6%) — but the
pre-registered marginal-efficiency clause failed on gcd
(0.70 nets/s < `G3/4` 0.97), so the bound reverted to 3.
`drt-blocker-ext-w4-postb1` re-ran the same gate on the
post-B1 tree with the window-3 marginal `G3_p` measured
in-session (`= 2` legs): the fourth window fired again at
`fired_iter=20` on both postures and picorv32 s4 improved
further (752 → 659 nets / 2,536 → 2,343 pins at a
noise-level `route_ms` delta) while gcd s4 stayed flat at
10 nets for +55–93% `route_ms` — `G4_p` 0.000 nets/s vs the
`G3_p/4` = 1.080 floor, plus a route-time-budget breach and
new picorv32 antenna findings — so the bound stays at the
measured sweet spot, 3.

**Post-wave clean-miss tree extension** (`drt-neg-attach-residual`):
the `neg_attach_stub` residual's Phase-A census (`AR|` lines on
the probe legs) showed the surviving class is still
`clean_miss`-dominant — `OFFER_CLEAN` attach nodes the wave never
grew into the tree — now split by `ext_hit` into pins whose
blocker walls entered a rip-up window and pins that never got
one. On `displacer` postures with the offer table live
(`wave_steer && OccMode::Enabled`, the same gate as the
extension windows), `route_one_net` runs
`NetRun::extend_clean_miss` after the wave loop: for each
connected attachable pin whose clean attach nodes are all
outside the tree, a best-first search seeded from every tree
node at dist 0 relaxes non-tree neighbors at `edge_cost` — no
attach surcharge, no hop field — under one shared budget of
`g.nodes.len()` pops per attempt. A found chain commits to the
tree only when its parent walk provably reaches a tree node
within `g.nodes.len()` steps, so a truncated search can never
half-extend. The pass is timed as `RoutePhases.extend` and
printed as `extend=` on the `drt: phases`/`drt: hard done`
lines; the `AR|` records (`first_attach_iter`,
`n_pre_attach_fail` on `AttachPinRecord`) stay observational —
no routing decision reads them and `route_digest` does not
hash them. The mechanism cannot fire on `BothParties` or
unsteered/`OccMode::Disabled` runs — `attach_offers` exists
only under `wave_steer && OccMode::Enabled` — so
shipped-default routes stay byte-identical. Measured: picorv32
s4 unrouted 790 → 752 nets (`neg_attach_stub` 458 → 377 pins,
still all `retryable`/`clean_miss`; `route_ms` −17.5%), gcd s4
12 → 10 nets / 23 → 12 pins; per-leg numbers, the determinism
double-runs, and the DRC/antenna delta are in
`docs/results.md` 2026-12-07.

**Post-B1 wave-death census** (`drt-neg-wave-postb1`): the
`neg_wave*` residual got the wave-side counterpart of `AR|`.
`AttachPinRecord` carries two more observational `u64`
bitmasks — `attempt_iters` (bit `iter-1` on every
`fold_attach_census` fold) and `pre_attach_fail_iters` (same,
`NotAttempted(PreAttachFailure)` folds only, no
`first_attach_iter` guard) — pure functions of
`(outcome, iter)` that `route_digest` never hashes. The
`wave_neg_census` test helper joins each `neg_wave*` probe
pin's record, `WavePinDiag`, `wave_death`/`PocketWall`,
`wave_evidence`, and the `blocker_ext` report, then prints
`NW|` lines on the two s4 probe legs: per-pin wall pairing
and rip-up-universe coverage (`U_ext` fired-window owners ∪
`U_surv` `surviving_walls` ∪ `U_att` the attach blocker
pool), attempt/death status vs the last fired window's
granted iters, and a first-match-wins residual class —
`ripupable` (uncovered kind-2 wall owner),
`window_exhausted` (covered kind-2 owner),
`pocket_geometric` (immovable kinds only), `unattributed`
(no wall evidence) — plus the w4-input census mirroring the
router's ext computation at the final rip-up iteration. The
measured split on picorv32 s4 (1,620 pins, all `Exhausted`):
`pocket_geometric` 1,022 / `window_exhausted` 559 /
`ripupable` 39 / `unattributed` 0 — non-actionable classes
dominate, so the pre-registered gate selected measurement-
only (D1); `w4 owners=1030` says a 4th window *would* fire
but was never measured. Per-leg tables and the w4/K5 answer
are in `docs/results.md` 2026-12-07.

**Per-resource congestion history** (Mechanism A,
`docs/e6-negotiation.md` §2, `drt-res-hist`): alongside the
per-net `hist` escalation, a `ResHist` store prices the *resources*
soft iterations keep contesting. A committed shape projects onto
`ResKey { layer, x_axis, line_idx, seg }` cells — the same
`w/2 + s` track-line window `rasterize` marks (recomputed by
`ResHist::cells`, never the un-endcapped `exempt_obs` paint rect)
plus a `div_euclid` bucket at the layer's per-axis track-grid
quantum (`quantum[l][axis]` — each along-line axis's own minimum
track gap) —
and every `hit_verdict == Some` candidate pays
`RES_HIST_STEP · Σ res_hist[cell]` over its distinct committed
cells, gated `!hard && OccMode::Enabled && pricing()`; blocked
edges return `None` before any map read and cost accumulation is
saturating end to end. The store is a `BTreeMap<ResKey,u32>` whose
`ResKey` field order *is* the range order, so the read path
(`cells_nonzero`, used by `edge_cost` and `try_pin_paint`)
range-scans only stored nonzero cells inside the edge's
band×bucket window instead of hashing every enumerated cell —
the write side keeps full-grid `cells()`/`cells_sorted`
enumeration because demand discovery needs empty cells. Within
one `route_one_net` attempt `edge_cost` is pure (occ snapshot +
frozen `res_hist` + per-attempt constants), so `extend_once`
memoizes it per edge index in `NetRun.ecost` — output-
invariant on both step values, and it removes ~88–96% of `edge_cost`
evaluations (`cost_calls`/`cost_hits` counters). A `ResStats`
census (`drt: res iter=N` deltas, `drt: res totals`, cumulative
fields on the `drt:   net[…]` timing prints) plus `PhaseStats`
(`drt: phase`) ride the same `&ResHist` — observational only,
`GRUS_DRT_TIMING`-gated emission. The write side runs inside the
serial commit phase: `probe_collisions`/`record_hits` compute
`demand(h) = (own ⊕ s ∩ hit) ∪ (own ∩ hit ⊕ s)` per foreign `Hit`
into a per-iteration `BTreeSet` (with a scanned-line fallback when
both intersections are empty), and `ResHist::apply` bumps each key
once per soft iteration — the hard iteration neither reads nor
updates, and `OccMode::Disabled` stays a no-op by emptiness.
`perf-drt-res-hist-mem` (`v0.18.5`) replaced the write path's
per-rect `BTreeSet` collects with sorted dedup `Vec`s
(`cells_sorted`) plus a merge-join `intersect_sorted` and a reused
per-call scratch — the picorv32 s4 M1 census measured 74–250 M
`ResKey` pushes/iter through `cells_write` that ratcheted the
malloc footprint past 31 GB phys_footprint by iter 5/6; the
emitted demand set is identical by construction (gcd DEF sha256
byte-identical, every `drt: res`/`drt: iter` non-time counter
identical).
`RES_HIST_STEP = 4` is the K2 sweep pick (`docs/results.md`),
shipped **off** by default (`RES_HIST_STEP_DEFAULT = 0`) — opt in
via `--res-hist-step N`; `RES_HIST_CAP = 1 << 20`. Post-fix
measurement (`drt-res-hist-read-cost`, `docs/results.md`
2026-12-01 entry 2): the read-side fix took picorv32 step-4
iter-2's total `gets` to 339.7M vs 15.2B accumulated in the
pre-fix 38-min partial (and gcd's ~59×), but the picorv32 step-4
leg still exceeds the ~3× step-0 wall bound — the residual is
the `close_self_spacing` fixpoint on res-altered routes (iter-2
`phase` close ≈ 12× wave; iter-3 `sample` ~81%
`BTreeMap::insert`), not the read side.
`drt-s4-posture-eval` (2026-12-06, `docs/results.md`) measured
the posture pair on all five routed designs: unrouted **nets**
fall under s4 everywhere (−35.0% aes to −82.9% gcd; picorv32
−56.4%, ibex −50.2%, jpeg-capped@2 −65.1%) but unrouted **pins**
only −2.2% to −11.8% on the three largest designs (`NoPath`
rises as `Unattachable` collapses — nets become stubs),
`route_ms` ratios are 3.64×–7.27× with all three extension
windows firing every leg, and DRC/antenna regresses on every
axis on aes and jpeg; on picorv32 and ibex DRC findings
improve, with antenna mixed on picorv32 (nets 119→122,
pins 236→156) and improved on ibex.
Verdict: **preset** — shipped as `--preset quality`
(`drt-quality-preset`, `v0.18.14`): the named form of exactly
`--res-hist-step 4 --ripup-mode displacer` (literal expansion,
hard parse-error on the constituent flags), DEF byte-identical
to the explicit argv on gcd (in-suite
`cli_drt_preset_quality_byte_identical`) and picorv32 (sha256 vs
the recorded explicit-flag anchor — `docs/results.md`
2026-12-06). The posture stays opt-in, no default flip; at
ship time the aes/jpeg keep-opt-in caveat stood (superseded
by the eval-head re-measurement below).
`drt-s4-posture-eval-head` (2026-12-08, `docs/results.md`)
re-measured jpeg `capped@2` on HEAD (v0.18.17, post-B1) and
folded the `drt-s4-drc-regression` aes HEAD numbers into the
decision table: jpeg unrouted nets 12,647→4,123 (−67.4%) but
pins only −1.8% (22,719→22,302 — `NoPath` grows as
`Unattachable` collapses), findings 29→37 and antenna
377/550→433/646 decompose coverage/churn-dominated per
`drc_posture_diff.py` (120/145 new antenna nets
`s4_only_routed` `dwl=0.0`; findings ~+1 net on shared
routes), aes findings flat 3→3 with antenna +20/+44 at 80%
coverage. Under the criterion-3 standard neither contested
design genuinely regresses on every DRC axis → the
aes/jpeg keep-opt-in caveat **empties**: all five designs
recommend **preset**, with the cost disclosure unchanged
(`route_ms` 3.64×–7.27× eval / 6.61–6.81× HEAD-measured
pairs, all windows firing, weak pin yield on the large
designs).

**Provisional attach** (Mechanism B,
`docs/e6-negotiation.md` §3, `drt-provisional-attach`): the attach
stage gets the same soft/hard contract the wave already has —
foreign `Net`/`Pin` marks are a price, `Obs`/`ObsPin` remain hard
blocks. `try_pin_paint` gathers every admissible untried `Proj`
(shape × in-tree attach node, `x == cx || y == cy`,
`mask.seg_allowed`) and `Access` (in-tree landing, untried arc)
candidate into one pool ordered `(k_foreign > 0, score,
Proj-before-Access, enumeration order)` — clean strictly precedes
provisional regardless of score (the flag dominates), `Proj` wins
score ties, and the first candidate whose paint survives
`close_self_spacing` connects. A candidate refused *only* by
foreign `Net`/`Pin` hits is **provisionally attachable**: painted,
probed by the same attach/closure `EdgeProbe` pipeline, pin marked
connected. Its score is the full edge extra-cost formula on the
candidate's foreign hits and covered cells —
`(OCC_PENALTY + hist·HIST_STEP) · k_foreign +
RES_HIST_STEP · Σ res_hist[shape_cells]`, per-resource deduped.
The gate is exactly `!hard && mode == OccMode::Enabled`:
`OccMode::Disabled` skips `probe_collisions` entirely, so a
provisional attach there would commit foreign violations that are
never recorded or re-queued — `Disabled` keeps the unconditional
foreign-mark block, and the hard iteration does too (unresolved
pins fail named). Tried-set discipline: only `Obs`/`ObsPin`
refusals consume `tried_proj`/`tried_arc` — foreign evaluation
alone consumes nothing, and a `ClosureResult::Reject` consumes
the painted candidate's try so the retry advances instead of
re-painting the same loser forever. The §3.3 safety invariant
holds by construction: every provisional attach records ≥1
`prov`/`prov_pins` collision at commit (foreign `Net` → both
parties re-queue; foreign `Pin` → the attaching wire net only),
so negotiation clears it or the hard iteration blocks it — a
provisional attach never survives to emit unresolved. Named edge
case (`e6-negotiation.md` §3.2): a pin whose only candidate is
clean of `Obs` but whose self-spacing notch fill is foreign-blocked
can still die `Unattachable` via `ClosureResult::Reject` —
provisional attach does not cover fill-level blockage.

**Closure pair frontier** (`drt-closure-cost`, `v0.17.9`): the
attribution leg (`kurena/tasks/drt-closure-cost/design/
attribution.md`, `docs/results.md` 2026-12-03 legs IA/IC) named the
iter-8 `closure=` residual's cost as O1 — a fill cascade ×
all-pairs rescan inside `close_self_spacing`'s `'fix` loop: after
every `try_fill` commit the loop re-sorted and re-walked *all*
piece pairs, so one gcd call ran 16.06 G pair evals for 5,159
fills and the picorv32 steered hard iteration spent 3,420.7 s of
3,536 s `route=` there. `notch_axis`/`try_fill` are pure in the
two piece rects (occ/mask/cover read-only), so a fill can only
create pairs involving the new piece — `LayerPieces` keeps the
piece map keyed by the old sorted order plus a `BTreeSet`
frontier of unadjudicated notch pairs and drains
`pop_first()` instead of rescanning, reproducing the exact old
`try_fill` call order (fill set, `Reject` identity, residual
order all preserved — output-invariant, proven by bit-identical
digests on gcd `0x9e55ce1b47630d34` and picorv32 steered
`0x8d2f2d7cd8944174`/OFF `0x1fd7693db8b786c4`, census deltas 0;
`cl_pairs` now counts frontier pops, `cl_fixr`/`cl_fpr`/
`cl_fills` are unchanged counters). Measured: iter-8 closure
gcd 156.66 s → 0.67 s, picorv32 steered 3,420.7 s → 9.02 s,
picorv32 OFF 106.7 s → 1.01 s; same-session steered/OFF
`route_ms` ratio 5.10× → 1.09× — all four
`decision.md` gate rows green, so `wave_steer` default-on
**shipped** (`drt-wave-steer-default`: `MazeConfig::default()`
carries `wave_steer: true` with `RelativeMin`, `--no-wave-steer`
is the byte-identical OFF opt-out). `perf-drt-res-hist-mem`
(`v0.18.5`) then found the frontier's remaining leak: `add`
re-generated *every* historical notch pair into `cand` on each
committed fill, so adjudicated pairs popped only to `seen`-skip —
picorv32 s4 `cl_pairs` ran 51–169 M/iter against ~200–260 K
`cl_fills`, the `sample`-named driver of the 53 GB footprint.
`LayerPieces` now carries the adjudicated `seen` set itself and
`add` skips re-inserting seen pairs — the same
output-invariance argument (a seen pair's pop outcome was always
`continue`; piece rects are immutable), gcd digest/counters
byte-identical. `perf-drt-closure-pairs` (`v0.18.6`) then
attributed the residual on picorv32 s4: the `seen` gate stopped
re-*inserting* adjudicated pairs but `add` still enumerated
candidates for **every** piece of a rect, so `|A|×|B|`
duplicate-rect piece pairs kept queueing into `cand` and popped
only to `seen`-skip — iter-5 `cl_pairs`=714.8 M pops of which
`cl_skips`=714.5 M (**99.96 %**) against `cl_trys`=316,747
adjudications, `cl_candmax`=151.9 M pending pairs (~12 GB of
`BTreeSet` nodes). `LayerPieces` now keeps `rect_min` — the
`PieceKey`-minimum piece per distinct rect — and only
rect-min pieces enumerate notch candidates (`add` early-returns
when the rect is already represented). For any rect pair the
minimum `PieceKey` pair is always the two rect-min pieces and
is the only piece pair that can pass `seen.insert`, so every
suppressed candidate was a guaranteed skip: the pop stream is
the old stream minus guaranteed `continue`s, `cl_seen_skips`≡0
by construction, and the fill sequence is identical
(`test_layerpieces_rectmin_adjudication_identity` pins the
stream against an all-pairs replica). Measured on picorv32 s4:
iter-6 `closure=` 5,757.7 s → 60.8 s, `cl_pairs`
2,838,378,295 → 423,566, full-leg `route_ms` 7,475,236 →
993,871 (7.5×) with DEF sha256 `3804c7bf…` and every
routing-decision counter identical on all 8 iters; the
`cl_void` fill pass (59.9 s on iter-6) is the named residual
inside `closure=`.

**Min-area patch** (`patch_net_min_area`, once per committed net
after the iteration loop — occupancy then holds the final foreign
picture, and patches rasterize straight into it so later nets'
patches respect earlier ones): the picorv32 self-DRC gate surfaced
`*.6` findings the search's spacing-lite model never priced — TritonRoute's
equivalent is a post-route min-area patch pass, and this is ours.
Per routing layer with `AREA` declared the net's metal is rebuilt
exactly the way `check_area_report` sees it — wires `± w/2` as
`SignalWire`, pair-default via routing-layer rects as `Via`,
member-pin shapes as `MacroPin`/`IoPort` — merged by
`union::components`, evaluated only when a component holds a drawn
member (a `MacroPin`-only island is never evaluated, mirroring the
checker's `is_drawn` gate). A sub-bound component tries
`patch_component`: from each in-rect node it walks `+pref` then
`−pref` along adjacent covered nodes on its line — every step is one
in-plane `g.edges` span, so patch metal stays inside the guide
region and on-track by construction. A step commits only when
`scan_wire` reports own-net `Net`/`Pin`/`ObsPin` hits exclusively —
**occupancy-strict**: any `Obs` hit or foreign `Net`/`Pin`/`ObsPin`
hit stops that direction (patch metal is optional, not access), and
the strictness holds even under `OccMode::Disabled`. On reaching
`union_area ≥ bound` the accumulated span commits as one `WireSeg`
marked `Net(own)`; the layer re-derives because one patch can merge
two sub-bound components into a cleared union. A component no walk
lifts lands in `RouteDb.area_residuals` — `AreaResidual{net, layer,
region, area_dbu2, bound_dbu2}` — the named decline arm: every
residual maps to a `*.6` self-DRC finding if the gate fires, and a
`*.6` finding with no matching residual is a model divergence (a bug,
not a tolerance). Recorded step-domain gap: the walk follows in-plane
edges only — a component needing off-axis metal or a detour through
an index gap is residual-bound even when legal metal could reach.

**Unrouted taxonomy**: `UnroutedNet` names `connected` pins plus
`failed` per-pin `(PinId, FailKind)` — `Unattachable` (no attach
candidate cleared: strict + projection sets empty, or every pooled
candidate immovably refused, gate-off foreign, or
`Reject`-exhausted) vs `NoPath` (attachable but unreachable:
pocket walls, region-component splits, or hard-mode blocking). An
empty region is `NoPath`, never a panic; a leftover `Unattachable`
member after the loop still lands the net in the report. Two
attribution records ride the report since `drt-neg-wave-residual`
Phase A — observational only, never read by a routing decision and
never hashed into `route_digest`: `blockers`
(`Vec<WaveBlocker { layer, kind, owner }>` — the first blocking
mark per failed pin's pocket-reachable attach arcs, `owner =
Some(NetId)` on `ObsPin`/`Net`/`Pin` marks, `None` on `Obs` cell
blockage) and `wave_pins` (`Vec<WavePinDiag>` — one record per
`NoPath` pin, aligned to the `NoPath` subsequence of `failed`,
with `attach_nodes`/`attach_seen`/`arcs_eval`/`arcs_blocked`
postmortem counters explaining why the pin's attach arcs all
priced blocked, plus the `drt-neg-wave-frontier-clean` pocket
fields `attach_unreached`/`attach_frontier`/`attach_reached`/
`wall_hops`/`pocket`). `drt-neg-wave-frontier-clean` Phase A
added the death-level records on the same observational footing
— `UnroutedNet.wave_death` (`Option<WaveDeath>`: the `R`/`seen`/`U`
partition — `R` the `dstamp == stamp` wave-settled set, `seen` the
occupancy-blind tree component grown from the seeds, `U = seen \ R`
the unreached pocket — live-wave counters, the `wall_hops`
histogram, and `pocket_walls` (`Vec<PocketWall>` — per pocket the
boundary wall's `(layer, kind, owner)` census)), `WavePinDiag`'s
pocket fields above, and `IterStat.wave` (`Option<WaveIterStat>`
per-iteration accumulation). The wave-death postmortem's
frontier is the `R→U` cut, not the pin's own attach arcs: the
attach-centric 1-hop horizon sees only arcs adjacent to attach
nodes, so a pin whose pocket wall sits `wall_hops ≥ 2` arcs
upstream reads as "clean" to it — the corrected `frontier_clean`
bucket (`attach_frontier > 0`, i.e. an attach node on the pocket
boundary, `wall_hops == 1`) vs `pocket_clean` (`wall_hops ≥ 2`)
split in `wave_residual_census`'s eight-bucket taxonomy is what
`drt-neg-wave-frontier-clean` measured (picorv32 s4's old
`frontier_clean = 288` recounts entirely as `pocket_clean`;
`docs/results.md` 2026-12-06). `RouteDb.blocker_ext`
(`Option<BlockerExtReport>`) records the rip-up extension
episode: per fired window its re-queued owner nets' outcomes
(`Moved`/`Recommitted`/`FailedReroute` vs the fire-time
`net_route_hash`) plus the surviving kind-2 walls classified
`Ext*`/`Window*`/`Standing` against the episode.

**Determinism**: fixed net/pin/neighbor order, the `(g + hop, node)`
total-order PQ (equal keys pop the lower node id), integer costs,
`BTree` containers, canonical extraction (merged sorted wires,
deduped sorted vias), `relaxed_vias` in node order, and the `NetTopo`
cache's byte-identical arcs. Two full runs produce identical
`RouteDb`s — asserted on the full structure plus the nonzero `xxh3`
`route_digest`.

**Root-cause probe** (`drt::probe`, drt-unrouted-analysis): the
unrouted report's decomposition — analysis only, never part of the
route path. `probe_unrouted` rebuilds `premark_obs` occupancy minus
every io-port `Pin` mark (`premark_marks(.., io_pin_marks = false)`
— a fresh occupancy carries no `Net` marks, and an own `Pin` mark is
free to its own net under every verdict, so dropping all `Pin` marks
is equivalent to dropping foreign ones), then re-runs one
`route_one_net` attempt per `route_db.unrouted` net inside
`drt_pool(threads)` (`hist=0`, `hard=false`, `OccMode::Enabled` — no
negotiable marks exist in the probe occupancy, so hard-vs-soft is
moot and `Obs`/`ObsPin` walls block in every mode; with no
`Net`/`Pin` marks `k_foreign` is always 0, provisional attach
never engages, and probe `route_one_net` output is byte-identical —
class-count movement reflects only the changed unrouted input
set); the net's
`NetGraph`/`NetTopo`/`NetAdj` are rebuilt against that occupancy
(the topo rebuild is legal exactly because it never leaves the
analysis). Each `u.failed` pin then
lands in exactly one `RootCause` by the fixed cascade
(`design/taxonomy.md` §3): probe `Routed`/pin-connected splits
negotiation — `neg_attach_stub` vs `neg_attach_port` on
`stub_outside_cover` membership for `Unattachable`, and for `NoPath`
the wave-death `blockers` census (paired per pin when it covers the
`NoPath` set 1:1, else the net-level set — each `WaveBlocker`
record carries the blocking mark's owner `NetId`, `None` on `Obs`
cell blockage, since `drt-neg-wave-blockers`) splits `neg_wave`
(`Net`/`Pin` evidence, kinds 2/3) from `neg_wave_obs_frontier`
(`Obs`/`ObsPin` only — the mark drop was not the mechanism) and
`neg_wave_unattributed` (empty census); probe-still-failed splits
geometric — `geom_off_track`/`geom_no_in_region`/`geom_obs_sealed`
by a read-only `project_attach` rescan (covered tracks → windowed
candidates → `fill_blocked` stubs) for `Unattachable`, and
`geom_met3_bridge`/`geom_disjoint`/`geom_pocket` by the moved
`graph::guide_union` predicate for `NoPath`. `residual_missing_pin`
and `residual_attach_inconsistent` are the named catch-alls — both
asserted 0 on the shipped legs, so `class_counts` sums exactly to
the unrouted pin census. Guide-absent io-pin-only nets
(`absent_expected` ∩ single-member io-port-only — the golden
verifier's step-E rule) are named in `unguided` rather than
classified. `ProbeReport.elapsed` measures the probe itself.
Measured decompositions and costs live in `docs/results.md` (gcd:
80 nets / 93 pins = 53 `neg_attach_stub` + 36 `neg_wave` + 4
`geom_pocket`; picorv32, re-measured on the post-attach-probes
route for `drt-provisional-attach` — identical before/after that
mechanism since the route digest did not move: 2,137 nets / 3,489
pins = 2,950 negotiation vs 539 geometric, led by
`neg_attach_stub` 1,539 and `neg_wave` 1,312 with
`geom_met3_bridge` 466 pins / 32 nets the dominant geometry —
union census 136 pinned separately). The probe legs now cover two
postures: the shipped steered-default and the opt-in s4+displacer
config (`test_unrouted_probe_{gcd,picorv32}_s4`, ignored
measurement legs; decompositions in `docs/results.md`
`drt-unrouted-analysis-s4`). The probe is posture-agnostic: its
`route_one_net` re-attempt carries `hist = 0` +
`ResHist::default()` and no rip-up context — with no `Net`/`Pin`
marks in the probe occupancy, res-hist demand cannot accumulate
and the `ripup` bad-set rule never applies — so the same probe
serves any `MazeConfig`, and class movement between postures
reflects only the changed `u.failed` input set.

**Instrumentation**: `GRUS_DRT_TIMING` (any value) makes `route_nets`
print premark/topo/per-iteration/per-slow-net timings to stderr —
opt-in emission, zero printing cost unset; it feeds
`docs/results.md` runtime evidence. The same flag also appends the
`ScanStats` query census per iteration and an `occ-scan totals`
line at route end (`wire`/`rect` call counts, lines and intervals
visited, hits pushed, marks inserted/removed). The counting itself
is unconditional `Cell` bumps inside every scan — not zero-cost
(billions of per-interval increments on gcd) but a handful of
single-thread adds per query, measured below timer noise against
the BTreeMap work being replaced; only the emission is gated. The
totals record the query shape behind the `Vec<Line>` pick in
`docs/results.md`. The same flag prints a per-soft-iteration
`drt: attach` census line — `foreign_pooled`/`prov_painted`/
`prov_rejected`/`prov_committed` attach-pool event counts
(`AttachStats`: events, not distinct candidates; gate-scoped —
foreign verdicts under `hard`/`Disabled` never reach the pool).
It is observational only — never read by a routing decision, never
serialized into `RouteDb`.
`route_nets_with_progress` also returns an `AttachCensus` beside
the `RouteDb` (`drt-attach-refusal-census`): per member pin, the
terminal outcome of its last `try_pin_paint` call in its last
route attempt — attached elem kind, `reject_exhausted`, `empty`
with a skip-reason histogram, or `not_attempted` — with the
attempt's `hard`/`prov_enabled`/`iter` context.
`drt::probe::attach_crosstab` joins it with the `RootCause`
decomposition over the `u.failed` pin set. The `pins` records
are observational only — written by the attach path, never
serialized into `RouteDb`; `blockers` is the exception, read by
the blocker rip-up extension (`drt-neg-attach-stub`,
scoped to wall-capable offer nodes by `drt-attach-blocker-scope`,
generalized to wave-death owners by `drt-neg-wave-blockers` —
the extension also reads the serialized `UnroutedNet.blockers`
kind-2 owner sets). The census merge is serial in `bad` order so
it is thread-count independent.
Separately, `route_nets_with_progress` emits a `RouteProgress`
snapshot per attempted net to an opt-in sink; `grus-eda drt` wires
that sink to stderr and prints `drt: iter N nets k/q unrouted=u
elapsed=Ts` every 500 nets or 60 s, plus each iteration's last net —
the supported always-on channel (stdout's census block is untouched).
Under parallel search the per-attempt progress point is the commit —
the only moment an attempt's disposition exists in `bad` order.

**Thread control** (drt-rayon): every drt parallel section — graph
build, `NetTopo` build, soft-iteration search, `apply_routes`,
`nets_section` — runs inside a per-call `rayon::ThreadPool`
(`drt::pool::drt_pool`) whose size is an explicit `threads` input:
`MazeConfig.threads` covers both route legs (attach pass and rip-up
loop), while `build_route_graphs_ext`, `apply_routes`, and
`write_routed_def` take a `threads: usize` parameter. `0` keeps
rayon's default parallelism. The library never reads the
environment — `grus-eda drt` reads `RAYON_NUM_THREADS` once at the
`Commands::Drt` boundary and passes the count down, so CLI behavior
is unchanged and tests force per-call counts without touching
process state. `GRUS_DRT_TIMING` reports the pool size as a
`threads=N` token on each timing line.

**Resident footprint** (drt-scale-memory): `route_nets` takes
`(join, GraphOpts)` and builds no persistent per-net graphs — the
attach pass streams `build_net_graph` per net inside `map_init`,
extracts the occupancy-snapshot `NetTopo`, and drops the graph; the
returned `RouteGraphs` is a census-only fold (`nets` stays empty).
Every attempt then rebuilds `(NetGraph, NetAdj)` inside the search
map (`route_prepared`'s `mk_graph` — the production seam replays
`build_net_graph`, the unit-test seam feeds synthetic fixtures), so
at most `threads` pairs are in flight instead of every net's graph +
topology for the whole run. Rebuild is legal because `NetAdj`'s
inputs — `relaxed_vias`, the member CSR, and the adjacency CSR —
never read occupancy (only `attach`/`access`/`cover` do, and they
stay in the kept topo). The commit-time stale-collision scan is
likewise graph-free: extraction resolves every committed paint's
scan parameters into `EdgeProbe`s — tree edges, relaxed-via stub
legs and plates, attach paint (`Proj` stub legs via `stub_probe`,
`Access` via footprints + upper stubs), and accepted
`close_self_spacing`/`close_voids` fills (`EdgeProbe::Rect`) — and
`probe_collisions` replays them against live `occ` at commit in the
same order the per-edge scans ran. Attach/closure probes resolve
after `ClosureResult::Done` from the surviving `elem` entries and
accepted fills, so a `Reject`ed candidate leaves zero probes —
identical collision sets. `GRUS_DRT_MEM` prints the structural split:
`post_graphs`/`post_topos` capacity walks, per-iteration
`attempt_hi` (the transient rebuild hi-water — measured on the
snapshot arm and, since v0.15.1, on the serial hard arm too; the
bound is `threads × attempt_hi`, not `nets × (graph+topo)`), and
`post_route`/`post_emit`. Measured (`docs/results.md`,
drt-scale-memory): gcd `topos` 91.0 MB → 0.26 MB, peak RSS
153.1 → 95.2 MB; picorv32 `topos` census 3.13 GB → 8.0 MB, peak RSS
2.37 GB → 958 MB — the bound is now `threads ×` the worst guide
union's `(graph, adj)` pair (`attempt_hi` 217.5 MB on picorv32), not
linear in net count. Routed DEF stays byte-identical;
`test_net_graph_rebuild_identity` pins rebuild ≡
bulk per net plus the streamed census ≡ the bulk `RouteGraphs`
fields.

`perf-drt-res-hist-mem` (`v0.18.5`) extended the same census to
the res-hist/displacer iteration state the picorv32 s4
attribution leg needed (`docs/results.md` 2026-12-03/04). Each
soft iteration prints `drt: mem iter=N` twice —
`phase=search_end` right after the parallel `outcomes` collect
and `phase=commit_end` after the serial commit loop — so the
`rss=` delta across the pair is the commit path's own ratchet;
`bad=` is the search cohort size. `outcomes=` splits into
`outcomes_r=<n>/<bytes>` / `outcomes_f=<n>/<bytes>` (routed vs
failed `NetOutcome` content — `net_outcome_bytes` walks the
`NetRoute`/`UnroutedNet` vecs and adds `probes.len() ×
size_of::<EdgeProbe>()`), `attempt_hi_run=` reports the largest
per-attempt `netrun_bytes` + `attach_offers` estimate beside the
all-time `attempt_hi=` pair hi-water, and `cache=` is the
`AttemptCache` resident bytes. The commit-side sets print as
`btree_est` estimates (`BTREE_NODE_EST` + the caller's inline
`size_of` element bytes): `resmap=` is `ResHist.map` (`ResKey` +
`u32` via `reskey_est`), and `demand=`/`prov=`/`prov_pins=`/
`displacers=` are the per-iteration `BTreeSet`s — populated only
at `commit_end`, zero at `search_end`. Resident accumulators
print as len/`size_of` drift columns: `res_of`/`hist`/
`unrouted`/`topos`/`attach_census`/`iter_stats`. Inside the
commit loop a throttled `drt: mem commit i/N` row every
`max(1, bad/16)` commits carries `rss=` plus the four set
estimates for the within-iteration growth curve, and `drt: res
iter=`/`totals` gained `map_est=` so the res line and mem line
agree on `ResHist.map` sizing. The helpers live in `drt/mem.rs`
(`btree_est`, `netrun_bytes`) with the per-structure walkers in
`maze.rs` (`net_outcome_bytes`, `unrouted_bytes`,
`attach_census_bytes`, `attempt_run_bytes`, `reskey_est`). These
fields are what named the two churn terms fixed inline above —
the `cells_sorted`/`intersect_sorted` write path and the
`LayerPieces` adjudicated-pair `seen` gate — and they bound the
residual: on picorv32 s4 the post-fix leg reached the iter-8
census with `rss=` (`ru_maxrss` hi-water) flat at 11.9 GB while
vmmap phys_footprint peaked at 43.9 GB transient — malloc
retained-empty zones plus swap, not live routing state — and
closed `unrouted=1452` vs the steered-default 1814. The
remaining footprint driver (per-attempt `NetRun`/search
transients) is a named residual, not fixed — the closure pair
frontier term was retired by `perf-drt-closure-pairs`
(`v0.18.6`): picorv32 s4 `rss` hi-water 11.9 GB → 1.4 GB and
`route_ms` 7,475,236 → 993,871 with DEF sha256 and every
routing-decision counter identical (`docs/results.md`
2026-12-04).

**Phase instrumentation + hard probe** (perf-drt-jpeg): under
`GRUS_DRT_TIMING`, every rip-up iteration prints a `drt: phases`
line summing the per-attempt `RoutePhases` record — `graph`/`adj`
rebuild, `route_one_net` wall (`route`) split into `hop`/`wave`/
`death`/`extract`/`attach`/`closure`/`geom` plus the post-wave
clean-miss `extend` (`drt-neg-attach-residual`), and the
commit-side
`commit_probe`/`commit_route` — plus work counters (`rounds`,
`pq_pops`, `deaths`, `paint`, `closure_calls`, `ec_memo_hit`,
`ec_memo_miss`). `ec_memo_*` count the per-attempt `edge_cost`
memo inside `extend_once`'s wave: each `adj_eidx` is priced at most
once per `route_one_net` attempt (the pricing inputs — `occ`,
`hist`, `hard`, `mode`, `res_hist` — are fixed until the post-search
commit, so a stored `Option<u32>` is bit-identical to a recompute);
`ec_memo_miss` is the number of real occupancy scans the wave ran
and `ec_memo_hit` the repeat evaluations served from the memo.
The serial hard arm
additionally prints a cumulative `drt: hard bi/N …` line every
1,000 nets, a `drt: hard done` phase-sum line, and a bounded
top-24 slowest-net table (`bi`, net name, pins/nodes/edges,
elapsed, `pops` — the attempt's `extend_once` PQ-pop settle count,
the per-net evidence the bounded-surcharge measurement reads —
plus the sub-phase split) — under probe mode the same table comes
from the parallel arm's carried per-attempt records. The min-area
patch line splits `graph=`/`net=` and a `drt: census` line times
the two overlap censuses. All of it is observational (`AttachStats`
precedent): written through `&mut`, printed to stderr, never read
by a routing decision.

`GRUS_DRT_HARD_PROBE` (any value) replaces the serial hard
iteration's live-occupancy interleave with the snapshot arm's
shape priced `hard=true`: every bad net searches against the
iteration-entry occupancy on the rayon pool, then commits serially
in `bad` order with `probe_collisions` skipped (hard mode records
no provisionals, so `prov_collisions` reports an honest 0). The
result is a **measurement artifact, never a golden**: searches
cannot see same-iteration commits, so nets that would have blocked
on an earlier hard-arm commit may overlap — the `collisions`
census reports that honestly, and the emitted DEF is deterministic
(ordered commit) but describes a different route than the serial
arm would produce. The banner `drt: HARD-PROBE …` prints
unconditionally when the var is set; unset, the serial arm runs
bit-identically. The probe exists to price the serial-interleave
residual (`docs/results.md` perf-drt-jpeg entries) — the real arm
is semantics, not accident.

**Intra-attempt parallelism + attempt cache** (perf-drt-jpeg-2,
v0.18.1): four output-invariant speedups ship behind the same
observational instrumentation. (1) The `hop` BFS inside
`extend_once` runs level-synchronous `par_iter` expansion when
the net clears `PAR_BFS_MIN_NODES` (300 K) or
`PAR_BFS_MIN_ARCS` (1 M) and a frontier reaches
`PAR_BFS_LEVEL_MIN` (512); `hop` is `Vec<AtomicU32>` CAS-claimed
— BFS distances are unique so claim order never changes the
resulting `hop[]`, and the serial expansion runs below the
gates. On the serial hard arm each attempt is wrapped in
`pool.install` so the gated BFS joins the configured
`drt_pool(cfg.threads)`, never the global pool. (2) The wave's
three hot `res_hist.stats` bumps (`pops`/`cost_calls`/
`cost_hits`, ~70 G locked RMWs/iter on jpeg) accumulate in
plain locals and fold once per `extend_once` round —
`res_hist.stats.totals()` can therefore under-report those
three fields by up to one in-flight wave per worker for
mid-iteration readers (the `drt: net[…]` debug prints); no
routing decision reads stats mid-attempt and every
iteration-end `drt: res` print runs after all folds → exact.
(3) `BinaryHeap::from(seeds)` heapifies the wave seed set in
O(tree) instead of n·log(n) pushes — `(f, v)` keys are unique,
so the pop sequence is identical; MAX-hop seeds still drain on
wave-death because their pops/`edge_cost` calls are
`res_hist.stats` semantics. (4) `AttemptCache` reuses
`(NetGraph, NetAdj)` pairs across attempts *and* iterations —
they are pure functions of (net index, kept `NetTopo`, shared
inputs), so a hit returns the bit-identical structures a
rebuild would. Gates: `ATTEMPT_CACHE_MIN_NODES` (250 K),
`ATTEMPT_CACHE_MIN_BYTES` (32 MiB), `ATTEMPT_CACHE_CAP_BYTES`
(1.5 GiB resident); first-come insert, no eviction — a later
giant simply rebuilds. New `RoutePhases` fields
(`offers`/`surcharge`/`seeds`/`seeds_max`) time the steer
offer scan, surcharge-table build, and seed heapify;
`SlowNet`/`drt: hard top` gain `graph`/`adj` columns (≈0 on a
cache hit) and `drt: mem iter=` gains `cache=` (resident
attempt-cache bytes). jpeg `--max-iters 2` measured
`route_ms` −40 % with DEF sha256 + every work counter
bit-identical (`docs/results.md` perf-drt-jpeg-2 entries);
offers+surcharge measured ≈0.6 % of `route=` — below the
parallelization gate, timers kept for attribution.

## 8. Routed DEF emission

`drt::emit` turns a `RouteDb` into routed DEF in two steps:
`apply_routes` writes each net's geometry into `db.net_geoms`, and
`write_routed_def` splices a canonical `NETS` section into the placed
DEF template — everything outside `NETS n ;` … `END NETS` passes
through verbatim (`VIAS`, the `SPECIALNETS` PDN, `TRACKS`, `PINS`,
`GCELLGRID` all survive; the PDN is why `write_def_full` was
rejected — it now emits `TRACKS`/`GCELLGRID` but still regenerates
only `COMPONENTS`+`NETS` and drops the PDN shapes the self-DRC
picture needs).

**Geometry mapping**: every `WireSeg` expands to the square-cap rect
`seg ± w/2` — identical to `parse_net_wire`'s two-point expansion and
to `commit_route`'s occupancy rasterization, so the emitted DEF
describes exactly the shapes the router priced. Every `ViaPlace`
becomes a `PdnVia` naming its pair's `ViaTable` **default** verbatim
— the emitter never reselects, because the placed shape must be the
via the router priced. A `default == None` pair reaching emit is a
graphs/table bug and bails; `vp.lower != cand.lower` likewise. Every
`route_db.unrouted` net resets to `NetGeom::default()` — a guided net
with no route emits a conns-only record, never stale geometry, and
its DEF spelling is named in `EmitReport.unrouted`.

**Record grammar** (TritonRoute's statement order):

```
 - <def_spelling> ( <comp> <pin> ) …
   + ROUTED <layer> ( x1 y1 ) ( x2 y2 )
   NEW <layer> ( x1 y1 ) ( x2 y2 )
   NEW <lower_layer> ( x y ) <via_name>
   + USE SIGNAL ;
```

Exactly one `+ ROUTED` — the first emitted statement — then `NEW`
per remaining wire and per via. **No width token**: a bare integer
after the layer parses as a point coordinate in regular `NETS`
records — width is a `SPECIALNETS`-only construct, and TritonRoute's
committed routed DEFs confirm the zero-width form. A standalone via
record's layer token is the via's **lower** metal. Statements order
deterministically: wires in `WireSeg` order (`layer, x1, y1, x2,
y2` — canonical endpoint order keeps `(x1,y1) ≤ (x2,y2)`), vias in
`ViaPlace` order (`lower, x, y`), nets in `db` order (= template
`NETS` order on DEF input). `apply_routes` and `nets_section`
assemble per-net in parallel and fold serially in that same order —
the emitted text is byte-identical under any thread count
(`test_rayon_emit_serial_identity`).

**Byte stability** — `write(parse(write(db))) == write(db)`: the
non-NETS bytes pass through verbatim both passes; `NETS` regenerates
from `net_geoms` identically (net order preserved by parse's
record-order append, conn order by `net_pin_ids`, and each wire rect
recovers its centerline as `(xl+w2, yl+w2)–(xh−w2, yh−w2)` on the
horizontal arm, symmetric on vertical — the exact fixed point of the
`± w/2` expansion). A `wire_rect` that is not square-cap-expressible
— foreign geometry like a `RECT` stub in a re-routed template —
bails by name rather than distorting.

**Self-DRC gate**: the emitted file re-parses through
`parse_net_wire`/`resolve_def_via` (`db2`, not `db` — broken grammar
or an unresolvable via name surfaces as a parse error, not wrong
geometry), `drc::geom::assemble` builds the full picture (our signal
geometry + the template's PDN stripes + macro pins/OBS + io rects),
and `drc::report::run_all` applies the same 50-rule `lef_expressible`
subset `tests/drc.rs` puts on TritonRoute's routed DEFs at 0
findings. Measured scope: the spacing family compares *connectivity
islands* — same-net touching paint merges into one component, so a
sub-spacing concavity between prongs bridged elsewhere in the island
is invisible to it while Magic `drc(full)` measures edge-to-edge
inside the island (the r5 `met1.2` class, closed at emit — see §9).
The claim boundary of §4 stands: this is our subset on our DEF; the
full Magic deck check on our routed DEF is `e6-drt-e2e`.

**CLI** — the research router command (not the supported routed-DEF path):

```
grus-eda drt --tlef <t> --lef <l> --def <placed.def> \
    --guide <d>.guide --out-def <routed.def> \
    [--reference <d>.drt.reference.json] [--self-drc | --no-self-drc] \
    [--self-drc-tolerance N] [--occ enabled|disabled] [--max-iters N] \
    [--res-hist-step N] \
    [--ripup-mode both-parties|displacer|res-hist] \
    [--preset quality]
```

`--preset quality` is sugar for exactly `--res-hist-step 4
--ripup-mode displacer` — the measured s4+displacer posture of
`drt-s4-posture-eval` (`docs/results.md` 2026-12-06). The preset
IS those flags: clap rejects combining it with either constituent
flag at parse time, and every other knob (`--max-iters`, `--occ`,
`--no-wave-steer`, …) stays free.

prints the emit census (`guided/routed/unrouted/projected/
collisions/area_patches/area_residuals/iterations/route_ms`, the
`iter_progress=<attempted,…>` / `iter_prov=<prov_collisions,…>`
comma-joined per-iteration series from `RouteDb.iter_stats` (the
last `iter_prov` entry is always 0 — the hard iteration reports
no provisionals), one
`unrouted <name>` line per unrouted net, one `area_residual
<net> <layer> area=… bound=… region=…` line per unfixable §7
component, and — only when non-empty, so a clean census stays
byte-identical — one `pin_collision <a> <b> <layer> line=…
iv=[lo,hi]` line per `RouteDb.pin_collisions` survivor), the
informational `wirelength_um` + `via.<cut>`
deltas vs `variants.delegated`/`baseline`, and — self-DRC is
default-on, `--no-self-drc` the explicit opt-out — the
re-parse→assemble→`run_all` verdict on the emitted DEF, announced by
a `self_drc_verdict <CLEAN | VIOLATIONS findings=N tolerance=T |
TOLERATED findings=N tolerance=T | SKIPPED (--no-self-drc; routed=
counts connectivity, not DRC)>` line printed directly beneath
`guided=` and followed by the `self_drc` findings block before the
unrouted listing. Under each `unrouted`
line one `    fail <inst>/<pin> <FailKind>[ region_escape]
[ escape=<token>]` line
names every member pin's *final* classification (`u.failed`; the
`region_escape` suffix marks a pin whose shapes held no in-region
strict node at graph build — an ever-failed alternative census is
`stub_outside_cover`). `escape=<token>` appears on exactly the pins
with a `RouteGraphs::escapes` record — the §5 rescue attempt's
outcome, one of `halo` (halo merged, span 0), `halo(span=N)`
(L-corridor landed), `corridor_bound(span=N)` (nearest region pair
beyond the bound — the refused rescue's measured distance; N is the
exact gap from the uncapped refusal probe, never a sentinel),
`corridor_masked` (every within-bound corridor died at the mask),
`no_anchor` (no non-halo region pair on any escape layer — the
corridor had no target),
`halo_empty` (no halo candidate survived). On gcd no escaped pin
ends in `u.failed`, so the committed `cli_lines` show no token;
`recount_unrouted.py` accepts 3–5 fields per fail line. `routed=` is
a connectivity count — all member pins joined — never a DRC claim;
the DRC verdict of the same run is the `self_drc_verdict` line
printed directly beneath it. The CLI exits 1 when the emitted DEF's
self-DRC `findings_total` exceeds `--self-drc-tolerance` (default
0); the routed DEF is still written and `wrote routed DEF to …`
still prints — only the verdict fails. `CLEAN`, `TOLERATED`, and
`SKIPPED` exit 0; `unrouted>0` does not gate (a named census class,
not a violation gate). `--no-self-drc` skips the check deliberately
and its `SKIPPED` verdict marks the census so `routed=` cannot be
misread as clean; `--self-drc-tolerance` exists for the named
picorv32 residual, pinned per design in `generate_drt_ours.sh`. The
stricter per-rule gate remains `tests/drt.rs`.

## 9. End-to-end Magic gate (`e6-drt-e2e`)

`tests/designs/check_drt_ours.sh <d>` scores the committed
`<d>.drt.ours.routed.def` with Magic `drc(full)` inside the pinned
LibreLane container — the full 278-statement deck, not our 50-rule
subset — and assembles `<d>.drt.ours.reference.json`: per-rule
`lef_expressible`/`magic_only`/`unclassified` decompositions across
{our DEF, the placed baseline, TritonRoute's routed reference}, a
`sanity_control` mutation arm, the `ours_router` emit census
(including `cli_lines` evidence and the `unguided` class — DEF
signal nets with a `( PIN <port> )`-only record that the guide
never covered, each verified io-pin-only or the script fails),
`def_metrics`, `delta` vs both references, and OpenROAD antenna
counts. `generate_drt_ours.sh <d> --verify` double-emits and
byte-compares.

**gcd outcome** (numbers in `docs/results.md`): `lef_expressible` =
0 on all 50 rules — trajectory ~3025 → 847 → 514 → 317 → 0, the
last hop a `try_fill` mask-decomposition fix (the `met1.2` 32-fragment
residual: fills stopped short of the facing band because the li1-strict
uncovered-cover carve ran on `hull_host_open` met1; skipping it on
host-open layers closed all 7 sites and the `_099_` notch residual).
`magic_only` rows are the inherited cell-master nwell paint
(6/120/300, identical on every input); `unclassified_fired` empty;
antenna 0. `unrouted=80` — the golden's `ours_router.unrouted` is
the pinned list; `notch_fills=343`, all residual vectors empty.
Mechanisms: `kurena/tasks/e6-drt-e2e/design/`.

**picorv32 outcome** (numbers in `docs/results.md`; golden
regenerated at `v0.16.2` by drt-attach-probes — before that the
committed golden was still the `v0.12.9` pin):
`lef_expressible` non-inherited rows are `li.3` ours=19 (masked-layer
class, unchanged) and `met1.2` ours=150 — same-net disjoint met1
edges < 0.14 µm inside pin-access clusters, all X3; the emit-time
self-DRC sees 3 of them (`_04161_`, `_02942_`, `_03041_`) and the
run passes at the pinned `--self-drc-tolerance 3` budget
(`TOLERATED`, findings=3 — at `v0.16.1` HEAD the same emit failed
the gate at findings=6, the silent attach-paint overlaps this
ticket's probes now reject). Both pinned in
`PINNED_LEF_RESIDUALS`. `magic_only` all inherited,
`unclassified_fired` empty, Magic `count_total`=8104, antenna
115 net / 184 pin. Census: `routed=4607 unrouted=2137 unguided=67`
(`irq[*]`/`pcpi_*` io-pin-only nets the guide never covers — the
delegated reference shows the identical gap); `notch_fills=13828`,
all residual vectors empty, `collisions=0`, wirelength
126,512.73 µm. `test_e2e_ours_reference_picorv32` runs the same
joins; no determinism byte-compare test — the ~5.3 MB routed DEF
stays gitignored; the `v0.16.2` emit ran without `--verify` (a
second ~46 min route was not spent), so determinism stays pinned by
the serial/parallel identity tests and gcd's byte-compare test —
the last clean `--verify` double-emit is the `v0.12.9` record
(`OURS-DETERMINISTIC` sha256 `505baea2f937702f`, `docs/results.md`).

Refresh (`e7-antenna-refresh`, 2026-12-09): the golden was
regenerated at `v0.18.20` on the HEAD default-posture emit
(DEF sha256_16 `cc96fe38a035446d`, ~12 min `route_ms`=713,898 —
the `v0.16.2` emit's ~46 min). Census `routed=4930
unrouted=1814 unguided=67`; `lef_expressible` nonzero rows
`li.3`=19, `met1.2`=198, `met3.6`=5 — the last is the emit's
named `area_residual _02807_` (self-DRC exits VIOLATIONS
findings=4 over the tolerance-3 budget: the same 3 `met1.2`
sites plus this area residual, recorded not fixed);
`PINNED_LEF_RESIDUALS` re-pinned to match. OpenROAD
`check_antennas` reports 119 net / 236 pin and our
`drc::antenna` joins it exactly (119/119 per-net, also
119/236). Numbers in `docs/results.md` 2026-12-09.

**Test gate** (`tests/drt.rs`): `test_e2e_ours_reference_gcd` joins
the golden to the `drc.reference.json` taxonomy — strict
`ours == placed` per unpinned `lef_expressible` rule, the
`PINNED_LEF_RESIDUALS` mechanism (picorv32 `li.3`/`met1.2`/`met3.6`) for
named residuals, `magic_only` all-inherited, the two-name
`unclassified` allowlist, the sanity-control liveness asserts, the
`cli_lines`-evidence census joins, and the viability floor
(`signal_nets_routed == routed` and `nets_in_def − routed ==
unrouted_count + unguided` — the `unguided` term names io-pin-only
nets outside the guide, picorv32's 67 `irq`/`pcpi` ports).
`test_e2e_ours_def_deterministic_gcd` byte-compares a fresh emit to
the committed DEF; `test_e2e_ours_reference_picorv32` applies the
same gate to the committed picorv32 golden.

**Quality-gap scoping** (`drt-router-quality-scoping`, 2026-12-09):
the ours-vs-OpenROAD picorv32 routing gap (159,384 µm / 4,930
routed vs 320,162 µm / 6,744; 1,814 unrouted guided nets /
3,188 failed pins) was decomposed per mechanism class against a
pre-registered decision gate (`kurena/tasks/
drt-router-quality-scoping/design/`). Verdict
**`mechanism-named:layer-allocation`**: on the 4,930-net common
routed set ours puts 89.06% of wirelength on met2+ vs OpenROAD's
56.99% (Δ +32.07pp ≥ the +8.0pp gate); detour-quality (median
wl/HPWL ratio 1.051 < 1.15), ripup-churn (late_share 98.0% but
Δmet2 +3.7pp < +8pp), and floor-is-real (eff_floor 2.29% < 50%;
all 40 spot-check samples across both frames classify
`oroute_through`/`inconclusive` — OpenROAD wires pass through
every sampled pocket window) all FAIL. Phase B was eligible and
evaluated: two bounded `edge_cost` wire-layer-bias arms
(pitch-proportional surcharge, full and half strength) each
moved the met2+ share −4.9pp in the predicted direction but
breached the `unrouted ≤ 1814` invariant (+12/+11 nets) — the
committed route sits at a knife-edge local optimum, so the
ticket landed **measurement-only** (`maze.rs` reverted, no
version bump). Named residual for follow-up: the unrouted gate
has zero headroom — a shipping fix needs a cost change provably
inert on the failing set or a paired routability repair.
Full numbers: `docs/results.md` 2026-12-09 entry and
`design/run-record.md`.

**Met1 underuse attribution** (`drt-met1-underuse`, 2026-12-10):
the flip side of the layer-allocation verdict above — ours puts
only 17,418 µm on met1 vs OpenROAD's 133,462 µm on the same
4,930-net common set (met1 share 0.097 vs ~0.52 of routed WL).
A pre-registered five-class gate (`access-stack` /
`track-supply` / `cost-term` / `structural` / `diffuse`,
`kurena/tasks/drt-met1-underuse/design/decision.md`) measured:
entry census shows ours enters *more* nets on met1 than
OpenROAD (−20.3pp deficit, access-stack FAIL); met1 channel
track-supply outside cell hulls is 6.3× oroute demand with only
2/518 tiles ≥50% utilized (track-supply FAIL); a temporary
halved `edge_cost` met1 arm moved share +14pp pooled but broke
the +10% unrouted conjunct on gcd (cost-term FAIL); and 64% of
oroute's met1 wire-µm falls outside our graph's met1 offer —
82% of that inside placed-cell hulls masked by
`hull_masked_layer` (structural PASS, e=2.13; the `GN|` dump
shows 5.24M/9.17M met1 region nodes hull-masked, the largest
suppression of any layer). Phase B removed met1 from the mask:
met1 share rose as predicted (gcd 0.146→0.246, picorv32
0.097→0.175) but picorv32 unrouted breached 1,814→2,111 —
reverted per the pre-registered invariant, **measurement-only**,
no version bump. Named follow-up: hull-interior met1 penalty or
per-master paint refinement; the zero-headroom unrouted gate now
blocks both the cost-term and structural directions.

Supply/demand summary (picorv32, `met1_underuse_census.py`):
met1 effective channel supply outside cell hulls is the largest
of any layer (~843k µm track-line both axes, ~593k µm
guide-bounded) vs oroute met1 demand 133,462 µm — ratio 6.3,
not scarce. Ours' met1 is stub-dominated (8.1k stub / 9.4k
through µm, 70.5% of nets stub-only) vs oroute through-dominated
(14.4k / 119.1k, 34.3% stub-only). oroute saturates only 2/518
met1 tiles (max util 0.538); ours ≤ ~6% everywhere.

Access-stack census (14,440 common endpoints, R=3 µm): ours
enters met1 on 20.33% vs oroute 0.014% — ours is *not*
access-starved (entry_deficit −20.3pp, hypothesis FAIL).
Router-side `MA|`: only 549/26,834 pins have any met1 attach
candidate — single-layer li1 access dominates; the underuse is
trunk-side. `GN|`: 5.24M/9.17M met1 region nodes hull-masked
(largest suppression of any layer); `GV|` strict met1–met2 via
edges 12,415 (spare_above=1 operative graph; 11,148 under the
spare_above=0 pinned graph) vs li1–met1 180,427.

Cost-term audit (`maze.rs::edge_cost`): wire `base` is
pitch-blind per track-step — met1 (340 DBU pitch) is the most
expensive layer per µm (~1.35× met2, ~2× met3, ~10× met5), and
vertical met1 pays OFF_AXIS=2 (~2.7× met2 vertical per µm).
Via cost is flat per transition. Oroute prices per-µm with
per-layer weights — our per-step pricing inverts that on the
finest-pitch layer. Real asymmetry (C-cost arm +14pp pooled)
but fails the routability conjunct.

Counterfactual outcomes: G-strip catastrophic on all three
designs (+129 gcd / +3,943 aes / +3,164 picorv32 unrouted —
met1 guide coverage is load-bearing); G-boost +0.4–1.8pp met1
share at +6/+125/+264 unrouted (box XY widening does not unlock
through-routing); C-cost +12.1–16.4pp share at +14/+151
unrouted (gcd +20.0% breaches per-design conjunct); hull-unmask
+9.9pp/+7.8pp share at picorv32 +297 unrouted (reverted).
Full tables: `docs/results.md` 2026-12-10 entry and
`kurena/tasks/drt-met1-underuse/design/run-record.md`.

**Hull-interior met1 penalty** (`drt-met1-hull-penalty`,
2026-12-10): the named follow-up above, measured. Phase-A patch
(uncommitted, reverted after measurement) added
`HullMask::seg_priced` + `MazeConfig.hull_met1_penalty`
(`Option<u32>`: absent = masked, 0 = open, K = flat `edge_cost`
surcharge on plane edges transiting a foreign cell hull) plus
`--hull-met1-penalty`. Pre-registered sweep masked/open/p8/p32/
p128 ×2 on gcd+aes+picorv32 (+p512 fired by the upward rule,
p4 not fired) — every priced leg `cmp`-deterministic, masked
controls bit-identical to committed artifacts, open arm
reproduces the predecessor's unmask numbers exactly
(picorv32 unrouted 2,111 / met1 share 0.1754). Verdict
**penalty-insufficient**: priced arms move picorv32 met2+
share −6.0 to −6.1 pp (G=6.124 pp ≥ 2.0) but saturate far short
of the mask — unrouted stays 2,048–2,094 vs the 1,814 ceiling
at every priced K through 512 (only ~17–63 of open's
+297-net breach recovered; p8 is the worst at 2,094, K≥32
sits at 2,048–2,051), picorv32/aes priced arms also introduce
a new `li.6` finding class (9–20) outside the pinned baseline
composition, and the gcd control breaches `unrouted ≤ 70` on
every unmasked arm (73–75, findings stay 0). No `crates/`
diff, no version bump, committed DEFs untouched.

Condensed arm table (unrouted / met1 share / met2+ share;
full metrics in `docs/results.md` 2026-12-10):

| design | masked | open | p8 | p32 | p128 | p512 |
|---|---|---|---|---|---|---|
| gcd | 70 / .146 / .854 | 73 / .246 / .753 | 75 / .223 / .772 | 75 / .218 / .777 | 74 / .218 / .776 | 74 / .218 / .776 |
| aes | 3,122 / .106 / .894 | 3,126 / .249 / .749 | 2,951 / .220 / .772 | 2,923 / .220 / .771 | 2,938 / .221 / .770 | 2,938 / .221 / .770 |
| picorv32 | 1,814 / .109 / .891 | 2,111 / .175 / .824 | 2,094 / .165 / .830 | 2,048 / .164 / .830 | 2,050 / .164 / .829 | 2,051 / .164 / .830 |

Full arm table + verdict: `docs/results.md` 2026-12-10 entry
and `kurena/tasks/drt-met1-hull-penalty/design/run-record.md`.
Named residuals: via/relax/access geometry inside foreign hulls
stays legal-unpenalized (legs.md L1.3 approximation — the
`li.6` findings suggest stub/via leakage may matter); the
unrouted ceiling has zero headroom, so any future hull-interior
relaxation needs a routability mechanism alongside the penalty.
