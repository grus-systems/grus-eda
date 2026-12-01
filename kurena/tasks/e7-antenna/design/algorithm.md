# e7-antenna — Reference algorithm (pinned OpenROAD)

Semantic spec for the checker. Source of truth:
`src/ant/src/AntennaChecker.cc` + `Polygon.cc` at OpenROAD commit
`3193955f` (the `openroad-2026-02-17` nix build inside
`ghcr.io/librelane/librelane:3.0.16`). BSD-3 — studied, not copied.
Master (`ant_*` split files) differs; do not use it as reference.

All lengths DBU; all areas µm² after `dbuToMicrons` (applied twice
to DBU² areas, once to `perimeter_dbu × thickness_µm` for side area).

## Pipeline per net (`checkNet`)

Entry: net must be non-special and `getWire() != nullptr`. Ours:
`!net_geoms[n].wire_rects.is_empty() || !net_geoms[n].vias.is_empty()`
(special nets live in `pdn_nets`, never in `net_geoms`).

### 1. `buildLayerMaps` — nodes per layer

Per layer `L` (routing AND cut), build a polygon set = union of:

- every wire shape rect on `L` (DEF `ROUTED` segments, already
  absolute in `net_geoms[n].wire_rects`);
- every via-instance box on `L` — `getViaBoxes` = the via's cut
  rects plus its lower/upper metal enclosure rects. Ours:
  `expand_via(&geom.vias[i], tech)` → `(DrcLayer, RectDbu)` list;
  `DrcLayer::Cut(c)` → cut layer `c`, `DrcLayer::Routing(l)` →
  routing layer `l`.

Then **`avoidPinIntersection`**: for every iterm of the net, every
mpin box on a **ROUTING** layer (cut-layer pin boxes skipped),
subtract the pin's transformed rect polygon from that layer's set
(`set -= pin_pol`). Effects: pin metal is not antenna area, and pin
boundaries split wire polygons into separate nodes.

Each resulting polygon of each layer's set becomes a `GraphNode`
(`id` = global insertion order; `isVia` = layer routing-level == 0;
`pol` = the polygon). Node order within a layer = polygon-set
iteration order — we use our component order (deterministic; the
exact order only matters through the `gate_info` first-node quirk,
§4 — recorded residual).

**Via↔wire adjacency**: for each polygon `via_it` in each CUT
layer's set (in set order, `via_index` = per-layer index):

- `lower_index` = indices of nodes on `via_layer.lower` whose
  polygon ∩ (via polygon ⊕ 1 DBU) has area > 0;
- `upper_index` = same on `via_layer.upper`;
- for each `up`: `upper_node.low_adj.push(via_index)`;
- for each `low`: `via_node.low_adj.push(low_index)`.

`low_adj` semantics: a node on layer `L` holds **indices into the
node vector of `L`'s lower full-stack neighbor**. `findNodesWithIntersection`
inflates the probe polygon by 1 DBU (Manhattan) and keeps nodes with
positive-area overlap — equivalent to **closed-touch** (edge or
point contact counts; a ≥1 DBU gap does not). Our equivalent:
`iter_overlapping` on the probe rect inflated by 1 DBU, or the
`for_each_pair_within(1)` predicate — verify equality in tests.

Full-stack neighbors: `getUpperLayer`/`getLowerLayer` traverse the
whole tech stack in LEF order (routing + cut + masterslice). Our
derived stack and neighbor rules are specified in `model.md`
§stack — sky130 walk order `[li1, mcon, met1, via, …, met5]`;
`CutLayer.above` is the routing layer *below* the cut; `licon`
(pre-li1) is unrecorded and contributes nothing (zero DEF
occurrences).

### 2. `saveGates` — pin probes and the DSU walk

For each iterm, each mpin, each PORT box on a **ROUTING** layer
(transform applied):

- `pin_pol` = pin rect polygon;
- probe `pin_pol` on three layers: the pin's own layer, its
  **full-stack upper and lower neighbors** (may be cut layers —
  via nodes are probed too);
- every hit node id → `pin_nbrs[pin].push(node_id)` (dedup not
  needed; duplicates harmless);
- `pin_polys.push((pin_layer.routing_level, pin))`.

`pin_nbrs` keys are `PinType{name, iterm}` sorted by `PinTypeCmp`
(name order) — a `std::map`, so iteration is name-sorted.

Then DSU over all `node_count` nodes, walking the stack
**bottom → top** (`iter = findRoutingLayer(1)`; `iter =
iter->getUpperLayer()` — every stack element, cuts included):

```
for iter in stack (bottom→top):
    lower = iter.lower_neighbor
    if lower exists:
        if lower is ROUTING:                      # "iter is a via
                                                  #  above routing"
            layer_level = lower.routing_level
            while pin_polys nonempty and
                  pin_polys.back().level <= layer_level:
                pin = pin_polys.pop_back()         # sorted DESC by
                for nbr_id in pin_nbrs[pin]:       #   level; back()=min
                    union all nbr_ids pairwise     #   (transitively)
        for node in nodes[iter]:                   # node↔lower unions
            for idx in node.low_adj:
                union(node.id, nodes[lower][idx].id)
    for node in nodes[iter]:                       # gate attachment
        for (pin, nbrs) in pin_nbrs:                #   name-sorted order
            if any find(nbr) == find(node.id):
                node.gates.insert(pin); break
```

`pin_polys` sorted **descending** by the pin layer's routing level;
pop while `back().level <= layer_level` — i.e. each pin's nbrs are
unioned the first time the walk is at an element directly above a
routing layer of level ≥ the pin's. Consequences (all verified
against the pinned source):

- Pins on the **top routing layer** (met5) never pop — no element
  has met5 as lower routing neighbor — but still attach to nodes
  through node↔node unions (met5 violations exist in the reference:
  5 nets).
- A pin attaches to a node iff, **at that node's layer's turn in
  the walk**, some node in `pin_nbrs[pin]` shares its DSU set.
  Unions are bottom-up, so attachment is not purely geometric: it
  depends on walk position. Simulate literally — do not "fix" it.
- `node.gates` is a `std::set<PinType>` — dedup by pin identity.

### 3. `calculateAreas` — per-node info → `gate_info`

For each layer (map order — irrelevant), each node in layer order:

```
info.area      = union_area(node member rects)          # µm²
gates_count    = # iterm gates on node (valid or not)
for gate in node.gates where gate.isITerm:
    info.iterms.push(gate.iterm)          # valid gates only
    info.iterm_gate_area += gateArea(mterm)   # ALL iterm gates
    info.iterm_diff_area += diffArea(mterm)   # ALL iterm gates
    gates_count++
if gates_count == 0: skip node            # pure wire/via node
if layer is routing:
    info.side_area = union_perimeter(node) × thickness_µm
```

`gateArea(mterm)` = **max** over the pin's gate-area entries
(layer qualifier ignored — pinned `Impl::gateArea` takes
`std::max` over all `getGateArea` pairs). `diffArea` likewise.
`isValidGate` = `direction == INPUT && gateArea > 0`.

Then for each **valid** iterm gate on the node:

```
if gate_info[iterm] has layer:  gate_info[iterm][layer] += info
else:                           gate_info[iterm][layer] = info
```

**`NodeInfo::operator+=` sums only `PAR, PSR, diff_PAR, diff_PSR,
area, side_area`** — NOT `iterm_gate_area`, `iterm_diff_area`,
`iterms`, or the CAR fields. Since PAR-family fields are still 0 at
this stage, `+=` effectively sums `area`/`side_area` across the
iterm's nodes on that layer while **`iterm_gate_area` /
`iterm_diff_area` keep the FIRST node's values** (node order =
polygon-set order per layer). Replicate exactly; the first-node
choice is our deterministic component order — named residual vs
OpenROAD's gtl order (only matters when an iterm touches ≥2 nodes
on one layer with different gate sets — rare; census it).

`gate_info` = `iterm → layer → NodeInfo`. An iterm gets an entry on
every layer where a node in its DSU-attached set carried it —
including layers the pin never touches (downward AND upward
propagation through merged sets, bounded by walk order).

### 4. `calculatePAR` / `calculateViaPar` — per (iterm, layer)

For each `gate_info[iterm][layer]` entry, with the layer's
`AntennaRule` factors (defaults: all factors 1.0, minus/plus 0.0,
`diff_metal_reduce` PWL → `getPwlFactor(pwl, iterm_diff_area, 1.0)`;
sky130 has no reduce PWL → 1.0):

Routing layer (`calculateWirePar`):

```
if iterm_diff_area != 0:
    PAR     = diff_metal_factor      × area       / iterm_gate_area
    PSR     = diff_side_metal_factor × side_area  / iterm_gate_area
    diff_PAR = (diff_metal_factor × area × reduce − minus_diff × diff_area)
               / (iterm_gate_area + plus_diff × diff_area)
    diff_PSR = (diff_side_metal_factor × side_area × reduce
                − minus_diff × diff_area)
               / (iterm_gate_area + plus_diff × diff_area)
else:
    PAR     = metal_factor      × area       / iterm_gate_area
    PSR     = side_metal_factor × side_area  / iterm_gate_area
    diff_PAR = metal_factor      × area       × reduce / iterm_gate_area
    diff_PSR = side_metal_factor × side_area  × reduce / iterm_gate_area
```

Cut layer (`calculateViaPar`): same shape with `cut_factor` /
`diff_cut_factor`, **no PSR/diff_PSR** (stay 0).

Note `PAR`/`PSR` themselves switch to the `diff_*_factor` variants
when `iterm_diff_area != 0` — the plain/diff split is not only in
the `diff_*` fields.

### 5. `calculateCAR` — cumulative sums, two chains

Per iterm, walk the stack bottom→top with two accumulators
`sumWire`, `sumVia` (each a `NodeInfo`; `+=` sums the six
ratio/area fields):

```
for layer in stack order:
    if iterm has entry on layer:
        if layer is cut (routing_level == 0):
            sumVia += entry
            entry.CAR       += sumVia.PAR
            entry.CSR       += sumVia.PSR      # always 0 (no via PSR)
            entry.diff_CAR  += sumVia.diff_PAR
            entry.diff_CSR  += sumVia.diff_PSR
        else:
            sumWire += entry
            entry.CAR       += sumWire.PAR     # cumulative over
            entry.CSR       += sumWire.PSR     #   ROUTING layers only
            entry.diff_CAR  += sumWire.diff_PAR
            entry.diff_CSR  += sumWire.diff_PSR
```

**Wires and vias accumulate separately** — a routing layer's CAR
includes only routing-layer PARs at/below it; a cut's CAR only cut
PARs. (Master's routing-plus-cut variant does not exist in the
pinned build.) Entries absent from `gate_info` contribute nothing
and do not reset accumulators.

### 6. `checkRatioViolations` — the four checks

Per (iterm, layer) entry, only when `layer.hasDefaultAntennaRule()`
(our `antenna.is_some()`):

- always: `checkPAR` + `checkCAR`;
- routing layers only (`routing_level != 0`): + `checkPSR` +
  `checkCSR`.

Each check (margin `ratio_margin` = 0 for `check_antennas`):

```
required_plain  = rule.par / psr / car / csr          (scalar, 0 if absent)
required_diff   = getPwlFactor(rule.diff_*, iterm_diff_area, 0.0)
if iterm_diff_area != 0 || required_plain == 0:
    compare diff_value vs required_diff; violated iff required_diff != 0
    and diff_value > required_diff
else:
    compare plain_value vs required_plain; violated iff required_plain != 0
    and value > required_plain
```

`getPwlFactor`: empty PWL → default; single point → its ratio;
else linear interpolation between bracketing points, and past the
last point **extrapolate with the last segment's slope**
(`ratio_last + (x - x_last) × slope_last`). sky130 PWLs are
x-sorted; evaluate in file order exactly as above (the loop
recomputes slope per segment — same result).

For sky130 every entry has `iterm_diff_area == 0` on input-pin
groups… not guaranteed — output iterms sharing a node contribute
their diff areas (§3), so `iterm_diff_area != 0` is possible and
the diff-PWL path is live. Both paths must be implemented.

`checkPAR`'s reported `calculated/required` = whichever branch ran
(diff values when `use_diff`) — keep both actual+required in our
`RatioCheck` for report parity.

### 7. `checkGates` / counting

Per iterm in `gate_info` (any order for counting; we emit
name-sorted):

```
pin_has_violation = false
for (layer, info) in iterm's layers:      # layer order irrelevant
    if layer has antenna rule:
        node_has_violation = checkRatioViolations(...)
        if node_has_violation:
            pin_has_violation = true; net.violated = true
pin_violation_count += pin_has_violation ? 1 : 0
```

Per net: `pin_violations = checkGates(...)`; global:
`net_violation_count += (pin_violations > 0)`;
`pin_violation_count += pin_violations`.

Report block per analyzed net (even non-violating, when verbose —
the reference `antenna_per_net` only lists violated nets, but the
verbose report prints every analyzed net's `Net:` block; our JSON
keeps all, CLI marks violated):

```
Net: <name>
  Pin:   <inst>/<pin> (<master>)
    Layer: <layer>
      Partial area ratio:   <diff_PAR or PAR>    Required ratio: <req> (Gate area) [(VIOLATED)]
      Partial area ratio:   <diff_PSR or PSR>    Required ratio: <req> (Side area) [(VIOLATED)]   # routing only
      Cumulative area ratio: <diff_CAR or CAR>   Required ratio: <req> (Cumulative area) [(VIOLATED)]
      Cumulative area ratio: <diff_CSR or CSR>   Required ratio: <req> (Cumulative side area) [(VIOLATED)]  # routing only
```

`antenna_per_net` join key: `(net name, "inst/pin (master)")` →
set of violated layer names. Our report must expose the same triple.

## What is deliberately NOT ported

- Diode repair (`repair_antennas` path inside `checkGates`,
  `diode_mterm`, `max_diode_count_per_gate`, `antenna_violations`
  `Violations` list, `excess_ratio` repair loop).
- Guide-based checking (`haveGuides`/`WireBuilder`) — all inputs
  are detailed-routed.
- `designIsPlaced`/`haveRoutedNets` preflight errors — ours just
  analyzes nets with wires.
- `ANTENNACUMROUTINGPLUSCUT`, `ANTENNAGATEPLUSDIFF`,
  `ANTENNAAREAMINUSDIFF`, `ANTENNAAREADIFFREDUCEPWL`, pin
  `ANTENNAMODEL`, partial/MAX pin fields — absent from sky130;
  parser counts them, checker refuses loudly if nonzero
  (`lef.md`).
- Block/hierarchical pins (`CLASS BLOCK` partial-area path).
