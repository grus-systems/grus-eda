# e7-antenna — LEF antenna grammar

What the LEF inputs declare, what we parse, and what stays
unmodeled. Verified against the pinned sky130 files:
`~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef`
and `.../lef/sky130_fd_sc_hd.lef`.

## TechLEF — layer level

### sky130 actuals (complete inventory — 17 `ANTENNA*` lines)

| Layer | Type | Statements |
|---|---|---|
| li1 | routing | `ANTENNAMODEL OXIDE1 ;` `ANTENNADIFFSIDEAREARATIO PWL ( ( 0 75 ) ( 0.0125 75 ) ( 0.0225 85.125 ) ( 22.5 10200 ) ) ;` |
| mcon | cut | `ANTENNADIFFAREARATIO PWL ( ( 0 3 ) ( 0.0125 3 ) ( 0.0225 3.405 ) ( 22.5 408 ) ) ;` |
| met1–met4 | routing | `ANTENNAMODEL OXIDE1 ;` `ANTENNADIFFSIDEAREARATIO PWL ( ( 0 400 ) ( 0.0125 400 ) ( 0.0225 2609 ) ( 22.5 11600 ) ) ;` |
| via, via2, via3 | cut | `ANTENNADIFFAREARATIO PWL ( ( 0 6 ) ( 0.0125 6 ) ( 0.0225 6.81 ) ( 22.5 816 ) ) ;` |
| met5 | routing | `ANTENNAMODEL OXIDE1 ;` `ANTENNADIFFSIDEAREARATIO PWL` (same as met1–4) |
| via4 | cut | `ANTENNADIFFAREARATIO PWL` (same as via–via3) |
| licon | cut | none (not in `cut_layers` anyway) |

Every routing layer also has `THICKNESS` (0.35 µm metals; li1 thinner)
— **currently skipped by `parse_layer`, must be retained**: side area
= perimeter × thickness.

Consequence for the check: **only diffusion-dependent limits exist**
(`DiffPAR` on cuts, `DiffPSR` on routing). All plain ratios are 0 →
`use_diff` is always true; all factors default to 1.0 so
`diff_* == plain *` numerically. Violations can only come from
PSR (routing, side area) and PAR (cut, area) — CAR/CSR limits are
absent (computed, never violated, still reported for parity).

### Full classic statement set we parse

Inside `LAYER` (routing or cut), store into a per-layer
`AntennaRule` (absent = `has_default_antenna_rule() == false`):

| LEF keyword | ODB rule field | Form |
|---|---|---|
| `ANTENNAMODEL <name>` | model label | word — record, single-model assumption |
| `ANTENNAAREARATIO <f>` | `PAR` | scalar |
| `ANTENNADIFFAREARATIO <f>` or `PWL (...)` | `DiffPAR` | scalar or PWL |
| `ANTENNASIDEAREARATIO <f>` | `PSR` | scalar |
| `ANTENNADIFFSIDEAREARATIO <f>` or `PWL` | `DiffPSR` | scalar or PWL |
| `ANTENNACUMAREARATIO <f>` | `CAR` | scalar |
| `ANTENNACUMDIFFAREARATIO <f>` or `PWL` | `DiffCAR` | scalar or PWL |
| `ANTENNACUMSIDEAREARATIO <f>` | `CSR` | scalar |
| `ANTENNACUMDIFFSIDEAREARATIO <f>` or `PWL` | `DiffCSR` | scalar or PWL |
| `ANTENNAAREAFACTOR [DIFFUSEONLY] <f>` | `AreaFactor` + flag | scalar |
| `ANTENNASIDEAREAFACTOR [DIFFUSEONLY] <f>` | `SideAreaFactor` + flag | scalar |
| `ANTENNAAREAMINUSDIFF <f>` | `AreaMinusDiffFactor` | scalar (default 0) |
| `ANTENNAGATEPLUSDIFF <f>` or `PWL (...)` | `GatePlusDiffFactor` | scalar or PWL |
| `ANTENNAAREADIFFREDUCEPWL (...)` | `AreaDiffReduce` | PWL (default → 1.0) |

The last three are read by the pinned `calculateWirePar`/
`calculateViaPar` (`minus_diff_factor`, `plus_diff_factor`,
`diff_metal_reduce_factor`) — parsed even though sky130 never
declares them, so a future input can't silently lose them.

PWL grammar: `PWL ( ( <x> <y> ) ... )` — x = diffusion area µm²,
y = ratio; store `Vec<(f64, f64)>` in file order (already sorted).
Scalar statements store as a one-point PWL so `getPwlFactor`
semantics (1 index → constant) fall out naturally.

### LEF extensions the pinned checker does NOT read — detected, not modeled

`ANTENNACUMROUTINGPLUSCUT` (master-era cumulative variant — absent
from the pinned `AntennaModel`/`initAntennaRules`), pin/macro-level
`ANTENNAMODEL` model selection, `ANTENNAPARTIAL*` and
`ANTENNAMAX*CAR` (pin level — the pinned `calculateAreas`
implements neither partial nor MAX terms).

Parser policy: recognize the classic set above; for any other
`ANTENNA*` token, record it in a per-parse counter surfaced via
the existing LEF skip-report path (same convention as other
unmodeled statements). If a nonzero count ever appears on a
checked-in input, the checker must refuse rather than approximate:
`check` returns `Err` naming the keywords, and `grus-eda drc`
degrades the antenna section to unavailable while still emitting
the 50-rule report (overview.md §Key decisions). `sky130` inputs
keep it at zero. `ANTENNAMODEL` on a PIN/MACRO selecting a
non-default model is likewise unsupported → same counter.

## Cell LEF — pin level

### sky130 actuals

- `ANTENNAGATEAREA <f> ;` — 1314 occurrences, on input pins,
  unqualified scalar, µm² (e.g. `0.126000`, `0.159000`).
- `ANTENNADIFFAREA <f> ;` — 450 occurrences, on output pins,
  unqualified scalar (e.g. `0.429000`).
- `ANTENNACELL` — 1 occurrence, the `CLASS CORE ANTENNACELL`
  marker on the antenna-diode cell macro; class data, not per-pin.

No `LAYER <name>` qualifiers, no `ANTENNAPARTIALMETALAREA`,
`ANTENNAPARTIALMETALSIDEAREA`, `ANTENNAPARTIALCUTAREA`,
`ANTENNAMAXAREACAR`, `ANTENNAMAXSIDEAREACAR`, `ANTENNAMAXCUTCAR`,
no pin `ANTENNAMODEL`.

### Parsed pin grammar

Inside `PIN`, alongside `DIRECTION`/`USE`/`PORT`:

```
ANTENNAGATEAREA            <f> [LAYER <layer-name>] ;
ANTENNADIFFAREA            <f> [LAYER <layer-name>] ;
ANTENNAPARTIALMETALAREA    <f> [LAYER <layer-name>] ;
ANTENNAPARTIALMETALSIDEAREA <f> [LAYER <layer-name>] ;
ANTENNAPARTIALCUTAREA      <f> [LAYER <layer-name>] ;
ANTENNAMAXAREACAR          <f> [LAYER <layer-name>] ;
ANTENNAMAXSIDEAREACAR      <f> [LAYER <layer-name>] ;
ANTENNAMAXCUTCAR           <f> [LAYER <layer-name>] ;
```

Each becomes an `AntennaValue { value, layer: Option<AntennaLayer> }`
entry (`None` = unqualified). The optional `LAYER` name resolves
against `layer_by_name` (routing) and `cut_layer_by_name` (cut) at
parse time; unresolvable → bail.

**Checker consumption (pinned semantics)**: only `gate_area` and
`diff_area` are read, each via `max` over all entries — layer
qualifiers and the partial/MAX lists are *stored but unused*,
matching the pinned `calculateAreas` which implements neither
partial-area nor MAX*CAR terms. Qualified entries keep their
`AntennaLayer` so a future master-semantic port has the data.

Macro-level `ANTENNAMODEL`/`ANTENNAPARTIAL*` on the MACRO block,
pin/macro `ANTENNAMODEL` model selection, and any `ANTENNA*` token
outside the grammar above → the unmodeled-counter path (`lef.md`
§layer level).

## ODB accessors these map to (pinned revision)

- `dbTechLayer::getDefaultAntennaRule()` → per-layer `AntennaRule`.
- `dbTechAntennaPinModel::getGateArea` → max over
  `MacroPin.antenna.gate_area` (pinned `Impl::gateArea` ignores the
  layer qualifier); `dbMTerm::getDiffArea` → max over `diff_area`.
  Partial/MAX accessors exist in ODB but the pinned checker never
  calls them — our stored-but-unused lists match that exactly.
- `dbTechLayer::getThickness` → `RoutingLayer.thickness_dbu`.
- `dbTechLayer::getUpperLayer/getLowerLayer` → derived stack
  adjacency (see `model.md` §stack).
- `dbTechLayer::getRoutingLevel` → routing layers 1..N, cuts 0 —
  our stack walk ordinal (cuts interleaved) plays the same role.
