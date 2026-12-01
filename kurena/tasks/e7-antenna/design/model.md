# e7-antenna — Data model

Type-level design for antenna retention and the report. All new
`Vec` fields carry `#[serde(default)]`; all types derive
`Clone`/`Debug`/`PartialEq`/`Serialize`/`Deserialize`.

## `tech_db.rs` — layer antenna rules + pin antenna values

```rust
/// One PWL or scalar antenna limit, µm² → ratio. File order is
/// already x-sorted; evaluation is `getPwlFactor` semantics
/// (single point → constant; else linear interp, last-slope
/// extrapolation).
pub type AntennaPwl = Vec<(f64, f64)>;

/// Per-layer antenna rule — the classic LEF statement set. Absent
/// (`None` on the layer) = OpenDB `hasDefaultAntennaRule() == false`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AntennaRule {
    /// Model label from `ANTENNAMODEL` (diagnostics only).
    #[serde(default)]
    pub model: Option<SymbolId>,
    pub par: f64,            // ANTENNAAREARATIO
    pub diff_par: AntennaPwl, // ANTENNADIFFAREARATIO
    pub psr: f64,            // ANTENNASIDEAREARATIO
    pub diff_psr: AntennaPwl, // ANTENNADIFFSIDEAREARATIO
    pub car: f64,            // ANTENNACUMAREARATIO
    pub diff_car: AntennaPwl, // ANTENNACUMDIFFAREARATIO
    pub csr: f64,            // ANTENNACUMSIDEAREARATIO
    pub diff_csr: AntennaPwl, // ANTENNACUMDIFFSIDEAREARATIO
    pub area_factor: f64,        // ANTENNAAREAFACTOR (default 1)
    pub area_factor_diffuse_only: bool,
    pub side_area_factor: f64,   // ANTENNASIDEAREAFACTOR (default 1)
    pub side_area_factor_diffuse_only: bool,
    pub area_minus_diff: f64,    // ANTENNAAREAMINUSDIFF (default 0)
    pub gate_plus_diff: AntennaPwl, // ANTENNAGATEPLUSDIFF
    pub area_diff_reduce: AntennaPwl, // ANTENNAAREADIFFREDUCEPWL
    /// LEF57/58 PROPERTY forms — detected, unsupported; see lef.md.
    #[serde(default)]
    pub unmodeled: Vec<SymbolId>,
}
```

`RoutingLayer` gains:

```rust
    /// LEF `THICKNESS`, DBU. 0 = undeclared (side-area checks on
    /// this layer report required=0 / are skipped per makeAntennaModel
    /// ANT-13 rule — sky130 always declares it).
    #[serde(default)]
    pub thickness_dbu: i32,
    /// Layer antenna rule; `None` = no default antenna rule.
    #[serde(default)]
    pub antenna: Option<AntennaRule>,
```

`CutLayer` gains `pub antenna: Option<AntennaRule>` (same shape —
only `diff_par` is ever populated in sky130).

`impl AntennaRule { pub fn is_default(&self) -> bool }` —
`has_default_antenna_rule()` equivalent: `Some` with any non-default
field set. Simpler: `antenna.is_some()` since the parser only
constructs `Some` when ≥1 antenna keyword appeared.

## Layer stack — derived, not stored

OpenDB `getUpperLayer`/`getLowerLayer`/`findRoutingLayer` navigate
the **full** tech stack (routing + cut + masterslice, in LEF
order). The pinned walk starts at `findRoutingLayer(1)` (li1) and
ascends via `getUpperLayer` — everything at/below li1 (nwell, pwell,
**licon**) is never visited as `iter`, though licon via polygons
still form nodes that li1's `low_adj` can union with.

sky130 tlef order (verified): `nwell, pwell` (MASTERSLICE),
`licon` (CUT), `li1`, `mcon`, `met1`, `via`, `met2`, `via2`, `met3`,
`via3`, `met4`, `via4`, `met5`. Note **licon sits below li1** — it
is a diffusion contact, not a li1↔met1 via (that is `mcon`).

`CutLayer.above` = the routing layer parsed immediately before the
cut = the routing layer **below** it (`lef.rs:660` — "the cut layer
sits above the routing layer parsed just before it"). Cuts before
the first routing layer are **not recorded** — `licon` is absent
from `cut_layers` entirely. Recorded cuts and their neighbors:

| cut | `above` (below) | upper routing |
|---|---|---|
| mcon | li1 (0) | met1 (1) |
| via | met1 (1) | met2 (2) |
| via2 | met2 (2) | met3 (3) |
| via3 | met3 (3) | met4 (4) |
| via4 | met4 (4) | met5 (5) |

Walk order bottom→top (the elements the DSU loop visits):
`[li1, mcon, met1, via, met2, via2, met3, via3, met4, via4, met5]`.
Each element's lower full-stack neighbor: routing `k` → the cut
with `above == k-1` if one exists else routing `k-1`; cut `c` →
`routing_layers[c.above]`; li1 → licon (absent → none).

Pin-pop rule restated for our stack: at walk element `e`, if `e`'s
lower neighbor is a **routing** layer of level `L`, pop
`pin_polys` with level ≤ `L` and union their `pin_nbrs`. In sky130
this fires exactly at `mcon, via, via2, via3, via4` (each directly
above a routing layer); **met5 pins never pop** — they still
attach through node↔node unions (met5 violations exist in the
reference). `licon` contributes no walk element, no pin-pop, and
no gate_info layer — its via *metal* boxes still merge into li1
polygons via `expand_via` if they ever appear (zero occurrences in
the committed DEFs — named residual).

Validation at checker entry (not `assemble` — antenna owns it):
every `cut_layers[c].above` is a valid routing index; at most one
cut per `above` value adjacent pair is NOT required (consecutive
cuts would still walk correctly — each cut's lower neighbor is
computed by stack position, not by `above` alone); cuts sorted by
LEF order = `cut_layers` order. A cut whose `above + 1 >= R`
(above the top routing layer) has no upper routing neighbor —
legal, contributes via lower adjacency only.

## `MacroPin` — pin antenna values

```rust
/// One antenna value entry: unqualified (`layer: None`) or
/// qualified to a routing/cut layer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AntennaValue {
    pub value: f64,               // µm²
    /// `None` = unqualified; `Some` = the `LAYER` qualifier.
    pub layer: Option<AntennaLayer>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AntennaLayer {
    Routing(LayerId),
    Cut(u32),                     // cut_layers index
}

/// LEF pin antenna fields, all `Vec`s in file order (last wins on
/// ties per `valueAtOrBelow`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PinAntenna {
    pub gate_area: Vec<AntennaValue>,            // ANTENNAGATEAREA
    pub diff_area: Vec<AntennaValue>,            // ANTENNADIFFAREA
    pub partial_metal_area: Vec<AntennaValue>,
    pub partial_metal_side_area: Vec<AntennaValue>,
    pub partial_cut_area: Vec<AntennaValue>,
    pub max_area_car: Vec<AntennaValue>,
    pub max_side_area_car: Vec<AntennaValue>,
    pub max_cut_car: Vec<AntennaValue>,
}

// MacroPin gains:
    #[serde(default)]
    pub antenna: PinAntenna,
```

 sky130 reality: every `Vec` is `[]` or `[(scalar, None)]` —
`gate_area` on inputs, `diff_area` on outputs, rest empty. The full
`Vec` form is kept because the parser cost is trivial and the
qualified-entry semantics (`valueAtOrBelow`/`valueOnLayer`) are part
of the reference algorithm.

## Pinned-version accessor semantics (what the checker calls)

- `gateArea(mterm)` = **max** over `gate_area` entries (NOT
  `valueAtOrBelow` — the pinned `Impl::gateArea` iterates all
  entries and takes `std::max`). For unqualified scalars identical;
  implement `max_value(entries)`.
- `diffArea(mterm)` = **max** over `diff_area` entries.
- `isValidGate` = `dir == Input && gateArea > 0`.
- `valueAtOrBelow(entries, layer)` — used ONLY inside
  `calculateWirePar`-adjacent paths? **No** — pinned version does
  not call `valueAtOrBelow` at all in the check path (it was a
  master-version helper). Pinned uses `gateArea`/`diffArea` max
  everywhere. `valueOnLayer`/`LayerValues` appear only in master's
  partial/MAX handling which the pinned `calculateAreas` **does
  not implement** — pinned `calculateAreas` has no partial-area or
  MAX*CAR terms at all. Confirmed by reading `AC_pinned.cc`
  `calculateAreas` (lines 464–520): only `area`, `side_area`,
  `iterm_gate_area`, `iterm_diff_area` are accumulated.
- `getPwlFactor(pwl, ref, default)` — as in `lef.md`.

**Design consequence**: we implement the *pinned* surface — max-based
pin areas, no partial/MAX terms. `PinAntenna` still stores all eight
lists (parse-complete), but the checker reads only `gate_area` and
`diff_area` via max. If a sky130 input ever carried PARTIAL*/MAX*
fields, the stored data is there but unused — record in
`docs/e7-drc.md` as an unmodeled-path note (counted by the
unmodeled-keyword counter anyway → would refuse loudly first).

## Report types (`drc/antenna.rs`)

```rust
pub struct AntennaReport {
    /// One entry per analyzed net (routed, non-special) — violated
    /// or not, mirroring `design.nets` in the reference (the pinned
    /// checker keeps every routed net's NetCheck; counts derive
    /// from `violated` flags).
    pub nets: Vec<AntennaNet>,
    pub violating_nets: usize,
    pub violating_pins: usize,
}

pub struct AntennaNet {
    pub net: NetId,
    pub violated: bool,
    /// Valid gate iterms (the `gate_info` keys), sorted by
    /// `inst/pin` label — deterministic output, join-ready.
    pub pins: Vec<AntennaPin>,
}

pub struct AntennaPin {
    pub pin: PinId,              // instance pin (iterm)
    /// "inst_name/pin_name (master)" resolved at print time —
    /// keep ids, resolve via DesignDb+TechDb in the CLI.
    pub violated: bool,
    /// EVERY `gate_info` layer entry, sorted by stack order
    /// (bottom→top) — including layers without an antenna rule.
    /// The reference prints a `Pin:` row for every gate_info iterm
    /// and `antenna_per_net.pins` collects all of them, so
    /// rule-less layers must be retained for join parity
    /// (`has_rule` marks checkability).
    pub layers: Vec<AntennaLayerCheck>,
}

pub struct AntennaLayerCheck {
    /// Stack element — routing LayerId or cut index.
    pub layer: AntennaLayer,
    /// `layer.antenna.is_some()` — checks evaluate only when true.
    pub has_rule: bool,
    pub par: RatioCheck,   // partial area (diff variant when use_diff)
    pub car: RatioCheck,   // cumulative area
    /// Routing layers only (None on cuts — matches the reference
    /// report which prints side-area lines for routing levels only).
    pub psr: Option<RatioCheck>,
    pub csr: Option<RatioCheck>,
}

pub struct RatioCheck {
    pub actual: f64,
    pub required: f64,
    pub violated: bool,
}
```

Count semantics (pinned `checkAntennas`): `violating_nets` = nets
with `pin_violations > 0`; `violating_pins` = Σ per-net count of
gate iterms with ≥1 violated layer. Nets are analyzed iff
`getWire() != nullptr` — ours: `net_geoms[i]` has ≥1 `wire_rects`
or `vias` entry. Special nets never enter `net_geoms` (NETS vs
SPECIALNETS split) — no `isSpecial` check needed.

## CLI surface (`crates/grus-eda/src/main.rs`)

`DrcJsonReport` gains two additive keys; every existing key
unchanged:

- `antenna: Option<AntennaJsonReport>` — `Some(report)` on
  success, `null` on refusal. The `Option` exists for exactly
  this.
- `antenna_error: Option<String>` with
  `#[serde(skip_serializing_if = "Option::is_none")]` — the
  refusal reason (`format!("{e:#}")`) so the JSON artifact is
  self-describing. Absent on success, so success output is
  unchanged.

Text report: `print_antenna`/`antenna_json` take the `Option`; on
`None` the text section prints
`antenna <design>: unavailable — <reason>` and stderr gets
`warning: antenna check unavailable: <reason>` (the established
`warning:` convention, cf. the placement/CTS warnings in
`main.rs`). `DrcRuntime.antenna` keeps the measured elapsed ms
(≈0 on the entry-point refusals, which all bail before the net
loop).

The CLI maps `antenna::check`'s `Err` to `(None, reason)`; `Ok`
flows unchanged. `antenna::check`/`check_census` keep their
`Result` signatures — the refusal stays loud for library callers.
Exit code unchanged: `run` returns `Ok`; the 50-rule path alone
decides success/failure, exactly as before the antenna sibling
existed.

## Invariants

- **I-A1**: `antenna` fields absent ⇒ `None`/empty; parser never
  fabricates defaults beyond LEF semantics (factors default 1.0,
  minus/plus 0.0 at *use* time, not stored).
- **I-A2**: stack derivation is total for sky130 — every
  `cut_layers[c].above` is a valid routing index and `above+1 < R`
  whenever the cut is inter-metal; `assemble`-time validation
  rejects stacks violating this.
- **I-A3**: antenna reads `DesignDb`/`TechDb` directly — never
  `DrcDesign` (per-net separation and iterm identity are lost in
  the merged shape store).
- **I-A4**: `run_all`/`SubsetReport`/`IMPLEMENTED_RULES` untouched;
  antenna is a sibling entry point.
