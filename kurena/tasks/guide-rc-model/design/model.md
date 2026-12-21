# guide-rc-model — RC model

What `estimate_guide_parasitics` emits per net after the change, where
each term is computed, and which semantics are deliberately frozen.
All line references are to
`crates/grus-eda-core/src/sta/parasitics.rs` at planning time; the
implementer re-anchors after edits.

## Current model (what changes)

`estimate_guide_parasitics` (line ~842) builds `layer_rc`
(`c_pf_per_um = cap_per_sq_um·width + 2·edge_cap_per_um`, the LEF
isolated-wire formula) and `via_kohm`, then calls `guide_net_tree`
per `(NetId, boxes)` in `net_boxes`. Inside `guide_net_tree`:

- Box→segment emission (`boxToGlobalRouting` port, ~898–916): each
  `GuideBox` becomes zero or more `GSeg`s whose endpoints are adjacent
  GCell **centers** (`tw`/`th` apart), all on the box's layer.
- `updateVias` pass (~920–935): a zero-length seg adjacent to a wire
  one layer up/down is rewritten into a cross-layer via (`l0 != l1`).
- Graph build (~939–958): non-via segs charge
  `cap = rc.c_pf_per_um · len_um` **split half/half** to the two
  endpoint nodes and `edge R = r_kohm_per_um · len_um`; via segs
  charge **only** `edge R = via_kohm[min(l0,l1)]` — zero capacitance.
  Same-layer zero-length segs stay `l0 == l1` and become `n n r`
  self-loops through `RouteGraph::edge`'s `a == b` branch.
- Pin attach (~993–1022): `cap = rc.c_pf_per_um · dist_um` split
  half/half leaf/`cap_node`; the conn→conn+1 cut via's resistance is
  lumped into the pin edge (`via_r` from `pin_node_lookup`, which
  returns the conn+1 node only when one exists).
- BFS → `NetRcTree`; `total_wire_cap_pf = Σ g.cap`; `lumped_flag`
  (~1100) uses the dead-cap fraction (~0.32) and dead-`*P` rule.

## New model — three cap terms

Everything below lands inside the guide path only. `WireRc`,
`build_net_tree`, `estimate_placement_parasitics`, `write_spef`,
`NetRcTree`, `lumped_flag`'s threshold, and every resistor/self-loop
are **unchanged**.

### Term 1 — scaled isolated-wire cap (`α`)

At the two cap-assignment sites (wire-seg loop ~953, pin-wire ~1013):

```
cap_wire  = α · rc.c_pf_per_um · len_um        (wire segs)
cap_pin   = α · rc.c_pf_per_um · dist_um       (pin stubs, hit.is_some() only)
```

α < 1 is the measured correction: routed node caps are 0.55× (signal)
/ 0.72× (clock) of guide caps on the name-joined jpeg subset — the
isolated-wire LEF values assume no neighbors. α applies uniformly to
wire and pin-wire terms (both are the same isolated-wire model).
Resistors are **not** scaled.

### Term 2 — via capacitance (`C_via`)

- Cross-layer via segs in the graph loop: after `updateVias`, a true
  via has `s.l0 != s.l1` (same-layer stubs keep `l0 == l1` — use this
  to exclude self-loop stubs). Charge `C_via` split half/half to
  `g.cap[a]`/`g.cap[b]`, same pi convention as wire caps. The existing
  `g.edge(a, b, via_r)` is untouched.
- Pin-attach vias: `pin_node_lookup` signals the conn→conn+1 attach by
  returning `wire_layer == conn.0 + 1` (the via is physically at the
  grid point). Charge the **full** `C_via` to `cap_node` — the via is
  a lumped element at that point, not distributed along the pin stub.
  The `hit.is_none()` fallback attaches on `conn` → no via cap.

`C_via` is calibrated **per implied via**. The optimism census shows
implied vias undercount routed vias ~1.8×; absorbing that into the
cap-side constant is deliberate — it keeps topology (and therefore
via-count and res metrics) untouched. The doc and const comment must
say "per implied via, calibrated", not claim a physical per-via value.

### Term 3 — density-proportional coupling cap (`κ`, `ρ̂`)

Coupling is the dominant missing term (~55% of routed cap, flat vs
fanout) and must be shaped by local wire density, not net class —
the estimator never sees a clock flag; density does the shaping.

**Density field** (built once per `estimate_guide_parasitics` call,
before the net loop):

- Factor the box→`GSeg` emission loop out of `guide_net_tree` into a
  shared helper (e.g. `guide_box_segs(boxes, tw, th) -> Vec<GSeg>`) so
  the density pass and the tree pass cannot drift apart. `updateVias`
  is *not* needed for density (via segs are zero-length).
- For every net in `net_boxes` — including nets `guide_net_tree`
  later rejects (no driver, <2 pins): their boxes are still routed
  wire — for every non-degenerate seg (`x0!=x1 || y0!=y1`): the seg
  joins adjacent cell centers, so attribute `len_um / 2` to each
  endpoint's cell on the seg's layer:
  `cell = grid.gcell_xy(x, y)` → flat index `y*nx + x`; store
  `rho[layer][cell]` as `Vec<f32>` of `num_layers · nx · ny`
  (`gcell_xy` already clamps out-of-range coords).
- Accumulation order is fixed: `net_boxes` slice order → box order →
  seg emission order → two endpoint adds per seg. f32 adds in that
  order are deterministic.

**Leave-one-out**: a net must not couple to itself. Per net, build
`own: HashMap<u64, f32>` keyed `(layer << 32) | cell` → attributed
length, from the same seg list the tree pass uses; effective density
at a lookup is `rho[l][c] − own[(l,c)]`, clamped `≥ 0`. The map is
only queried (`get`), never iterated → no ordering hazard.

**Normalization**: `rho_hat(l, c) = rho_eff(l, c) / mean_l`, where
`mean_l = (Σ_c rho[l][c]) / (nx·ny)` — per-layer die-average density,
so `rho_hat ≈ 1` at typical density and `κ` is comparable across
designs (jpeg → picorv32 transfer is an acceptance criterion).
Guard `mean_l == 0` → `rho_hat = 0`.

**Charge**: per non-via wire seg, per endpoint node —

```
g.cap[node] += κ · (len_um / 2) · rho_hat(l, cell_of_endpoint)
```

Same-layer density only (adjacent-layer coupling is a possible
refinement if calibration demands; record the decision either way).
No coupling on via segs (zero length), pin stubs (sub-cell, and the
field only sees box-segs), or self-loop stubs.

### Constant set

Private consts (or one small struct) in `parasitics.rs`, doc comments
citing the results-shard calibration entry — `SPEF_STUB_RES_KOHM`
precedent:

- `GUIDE_WIRE_CAP_SCALE` (α, f32) — expected ~0.6–0.75.
- `GUIDE_VIA_CAP_PF` (`C_via`, pF per implied via) — expected
  fF-scale; absorbs the via-count undercount.
- `GUIDE_COUPLING_KAPPA` (κ, pF per µm at `rho_hat = 1`) — expected
  ~1e-4 pF/µm scale; final value is whatever the calibration loop
  lands, not a-priori.

No `TechDb` fields: LEF carries no via-cap or coupling data; these
are fitted model constants. `tech_db.rs` stays untouched.

## Signature / plumbing

```rust
pub fn estimate_guide_parasitics(
    design: &DesignDb,
    tech: &TechDb,
    grid: &GCellGrid,
    net_boxes: &[(NetId, Vec<GuideBox>)],
) -> NetParasitics
```

Unchanged. Internally: build `density` (early-out to an all-zero
field when `gcell_w_dbu <= 0 || gcell_h_dbu <= 0` — the same guard
`guide_net_tree` already applies), pass `&density` into
`guide_net_tree` as a new private param.

`net_boxes` already covers every net that has guide boxes on both
call paths (`--guide` file via `parse_guides`/`resolve_guide_nets`,
internal `build_guides`), so "all nets" for the density field is
exactly the slice argument.

## Frozen semantics (explicit non-goals)

- All edge resistors, via resistors, self-loops, dead-component
  sentinels, `pin_node` mapping, `lumped_flag` threshold.
- `total_wire_cap_pf` / `dead_wire_cap_pf` keep their meanings — they
  now sum the corrected caps; `write_spef`'s `*D_NET` consistency is
  automatic.
- `lumped_flag` may flip on marginal nets because dead-cap fractions
  shift slightly — acceptable approximation drift, noted in e4-guides.
- Placement-stage estimator, congestion/DRT guide consumers, SPEF
  parser — untouched.
- No clock/signal/net-class logic anywhere in production code. The
  probe's `is_clock` rule (`*clkbuf*`/`*clkinv*` cell names) is a
  measurement bucket only.

## Rejected alternatives (spec candidates 1–3 mapping)

- **Candidate 1 (per-via capacitance)** — adopted as Term 2, but
  calibrated per *implied* via. Via capacitance alone cannot satisfy
  the shaping constraint: signal nets average ~3.9 implied vias vs
  ~3.3 fF cap — a uniform per-via term inflates them proportionally
  to their size and pushes the already-below-1.0 signal ratio further
  down.
- **Candidate 2 (fringe/coupling beyond the edge term)** — adopted as
  Term 3, but density-shaped rather than a uniform multiplier: the
  routed SPEF shows coupling ≈ 55% of total cap with share flat vs
  fanout, so only a local-density term reproduces the clock/signal
  asymmetry.
- **Candidate 3 (via-count estimation correction)** — rejected.
  Inventing additional via edges means inventing route geometry the
  guide does not contain; it would change `edge_r_kohm` totals
  (res_ratio guardrail) and make the via-count metric look better
  without physical basis. The honest cap-side absorption into
  `C_via_pf` (per implied via) captures the cap effect while topology
  — and therefore res_ratio and via_ratio — stays measured truth.
  If calibration shows via cap alone dominates the clock gap and
  density coupling proves uncorrelated, revisit — but record the
  rejected path either way.
- **Uniform cap inflation** — rejected by the spec itself; the census
  shows signal already overestimates (0.88), so any uniform term
  deepens the signal error while fixing clock.
- **Explicit clock-net detection** — rejected: the estimator has no
  clock flag and adding one (cell-name sniffing) would be a hack that
  doesn't transfer across designs/PDKs. Density shaping is the
  physical mechanism — clock nets are dense because they are clock
  nets.

## Why this shape satisfies the shaping constraint

- Signal median must not move further down: α deflates the isolated
  term ~25–40%, but coupling+via add back ∝ local density. Sparse
  signal nets sit at `rho_hat < 1` → small coupling → net cap drops
  moderately; dense signal nets recover. The median lands where κ and
  α put it — calibrated, not assumed.
- Clock nets concentrate on shared trunk channels → high `rho_hat` →
  large coupling → cap_ratio rises toward 1.0 without any clock
  awareness in the code.
- res_ratio / via-count ratio: topology and all R terms untouched →
  unchanged by construction; the shard records them as guardrails.
