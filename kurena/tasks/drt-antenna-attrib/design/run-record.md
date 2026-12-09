# run-record — drt-antenna-attrib

Phase A measurement run for the picorv32 antenna gap
(`check_antennas`: ours DEF 119 net / 236 pin violations vs
OpenROAD routed DEF 19 / 19). All commands run from the worktree
root on 2026-12-11; artifacts live under
`tests/designs/picorv32/runs/drt-antenna-attrib/` (gitignored).

## Verdict

**`diffuse`** — no mechanism class reaches the pre-registered
≥60/119-net dominant threshold (`decision.md` §1).

| class | ours violating nets |
|---|---|
| `layer_choice` | 42 |
| `antenna_unaware_long_wire` | 39 |
| `unclassified_residual` | 38 |
| `pin_access_paint` | 0 |
| `missing_diode` | 0 |

Phase B: **not shipped** — `diffuse` is measurement-only per
`decision.md` §1/§4. No `crates/` change, no version bump.

## Inputs (sha256_16)

| artifact | sha256_16 | note |
|---|---|---|
| `tests/designs/picorv32/picorv32.routed.def` (OpenROAD) | `9f5bf14bee45454a` | committed golden input |
| `tests/designs/picorv32/picorv32.drt.ours.routed.def` (ours) | `cc96fe38a035446d` | copied from `e7-antenna-refresh` worktree; matches committed `picorv32.drt.ours.reference.json` `input_def_sha_prefix` — no route drift |
| `tests/designs/picorv32/picorv32.placed.def` | — | placed DEF for diode census |
| `tests/designs/picorv32/picorv32.guide` | — | OpenROAD `global_route -guide_file` output (committed) |
| TLEF `sky130_fd_sc_hd__nom.tlef`, LEF `sky130_fd_sc_hd.lef` | — | `~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/` |

## WP1 — probe legs (`tests/designs/antenna_probe.sh`, librelane:3.0.16)

Command shape: `bash tests/designs/antenna_probe.sh <def-repo-rel> <log-repo-rel>`.

| leg | DEF | wall | result |
|---|---|---|---|
| antenna.ours.run1/run2 | ours routed DEF | 2 s each | `Found 119 net violations` / `Found 236 pin violations` — logs byte-identical across runs (`cmp` clean) |
| antenna.or.run1/run2 | OpenROAD routed DEF | 31 s each | `Found 19` / `Found 19` — logs byte-identical |
| gcd.smoke | `gcd.routed.def` | <1 s | 0 net / 0 pin violations |
| gcd.ours.smoke | `gcd.drt.ours.routed.def` | <1 s | 0 net / 0 pin violations |

`grus-eda drc` legs (`target/release/grus-eda`, v0.18.20), ×2 per
DEF, JSON + log under the run dir:

| leg | antenna `runtime_ms` | result |
|---|---|---|
| grus_drc.ours.run1/run2 | 40.72 / 40.39 ms | 119 nets / 236 pins — identical modulo `runtime_ms` |
| grus_drc.or.run1/run2 | 144.67 / 220.53 ms | 19 / 19 — identical modulo `runtime_ms` |

Sibling cross-check artifacts from `e7-antenna-refresh`
(`sibling/antenna.log`, `sibling/grus_drc.picorv32.{json,log}`,
`sibling/grus_drc.picorv32.routed_ref.json`) show the same antenna
blocks — the gap is stable across sessions.

## WP2 — `tests/designs/antenna_decompose.py`

Command (run1 inputs; run2 identical modulo path strings):

```
python3 tests/designs/antenna_decompose.py \
  --ours-log  runs/drt-antenna-attrib/antenna.ours.run1.log \
  --oroute-log runs/drt-antenna-attrib/antenna.or.run1.log \
  --ours-def  tests/designs/picorv32/picorv32.drt.ours.routed.def \
  --oroute-def tests/designs/picorv32/picorv32.routed.def \
  --placed-def tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --tlef ~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef  ~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
  --ours-drc-json  runs/drt-antenna-attrib/grus_drc.ours.run1.json \
  --oroute-drc-json runs/drt-antenna-attrib/grus_drc.or.run1.json \
  --ours-ref-json  tests/designs/picorv32/picorv32.drt.ours.reference.json \
  --oroute-ref-json tests/designs/picorv32/picorv32.drc.reference.json \
  --out runs/drt-antenna-attrib/decomp.run1.json \
  --md  runs/drt-antenna-attrib/decomp.run1.md
```

Wall ~0.8 s per invocation. Outputs: `decomp.run{1,1b,1c,2}.{json,md}`
in the run dir.

### Integrity gates (all fired green; prove-red below)

- verbose-log self-anchors (`Found N net/pin violations`) and
  committed goldens: ours 119/236, oroute 19/19;
- per-(pin, layer, rule) violated-cell set equality between the
  verbose parse and `grus-eda drc` JSON — exact on both DEFs
  (119/119 and 19/19 nets);
- total DEF wirelength vs committed `def_metrics`:
  ours 159383.66 µm == reference 159383.66 µm exactly;
  oroute ref JSON carries no `def_metrics` → skipped;
- every violating net has DEF geometry (zero unrouted overlap).

### Prove-red

| perturbation | observed failure |
|---|---|
| swapped ours/oroute logs | `ours: parsed 19/19 != golden 119/236` |
| renamed violating net `_00009_` in DEF copy | `violating net '_00009_' absent from DEF` |
| dropped one routed segment of `_00009_` | `DEF wirelen 159380.9 != reference 159383.66` |

### Determinism

- `decomp.run1.{json,md}` vs `decomp.run1b` vs `decomp.run1c`
  (same inputs, 3 invocations): `cmp` byte-identical;
- `decomp.run2.{json,md}` (run2 probe inputs): identical to run1
  after normalizing the embedded `.run1.`→`.run2.` path strings —
  probe logs were already `cmp`-clean across runs.

## T1–T8 transcription (`decomp.run1.md`, verbatim)

### ours — 119 net / 236 pin violations, 237 violated cells

#### T1 layer groups (cells | nets)

| group | family | cells | nets |
|---|---|---|---|
| pin_access | partial | 0 | 0 |
| pin_access | cumulative | 0 | 0 |
| low_route | partial | 85 | 31 |
| low_route | cumulative | 0 | 0 |
| upper_route | partial | 152 | 92 |
| upper_route | cumulative | 0 | 0 |
| cut | partial | 0 | 0 |
| cut | cumulative | 0 | 0 |

stack elements: met2=85, met3=130, met4=6, met5=16

#### T2 severity

- max_severity: n=119 median=1.912 p90=3.539 max=11.863
- max_actual: median=764.860 p90=1415.600 max=4745.140
- top-10 share of total max_severity: 0.207; of max_actual: 0.207
- severity hist: {'<=1.5': 36, '1.5-2.0': 32, '2.0-3.0': 33, '3.0-5.0': 16, '5.0-10.0': 1, '>10.0': 1}
- actual hist: {'<=400.0': 0, '400.0-700.0': 54, '700.0-1000.0': 39, '1000.0-1500.0': 15, '1500.0-2500.0': 10, '>2500.0': 1}

#### T3 partial vs cumulative

| family | cells | pins |
|---|---|---|
| partial | 237 | 236 |
| cumulative | 0 | 0 |

#### T4 net class

| class | nets |
|---|---|
| anonymous_guided | 92 |
| mem_guided | 9 |
| signal_guided | 18 |

#### T5 wire exposure

| metric | viol med | viol p90 | nonviol med | nonviol p90 |
|---|---|---|---|---|
| wirelength_um | 132.532 | 1247.755 | 8.190 | 27.850 |
| wl_low_plus_upper_share | 0.987 | 0.997 | 0.773 | 0.962 |
| fanout | 2 | 33 | 2 | 4 |
| vias | 5 | 107 | 3 | 9 |
| segments | 8 | 99 | 4 | 10 |
| wirelen_per_violating_pin | 128.815 | 525.138 | - | - |

#### T6 guide correlation

- off-guide violated-cell share: 0.236 (56/237)
- guided violating nets: 119/119
- guide layer hist: {'li1': 119, 'met1': 119, 'met2': 119, 'met3': 61, 'met4': 12, 'met5': 1}

#### T8 mechanism classes

| class | nets |
|---|---|
| antenna_unaware_long_wire | 39 |
| layer_choice | 42 |
| unclassified_residual | 38 |

### oroute — 19 net / 19 pin violations, 19 violated cells

#### T1 layer groups

| group | family | cells | nets |
|---|---|---|---|
| pin_access | partial | 11 | 11 |
| low_route | partial | 4 | 4 |
| upper_route | partial | 4 | 4 |

stack elements: met1=11, met2=4, met3=4

#### T2 severity

- max_severity: n=19 median=1.308 p90=3.223 max=3.383
- top-10 share of total max_severity: 0.657
- severity hist: {'<=1.5': 14, '1.5-2.0': 1, '2.0-3.0': 2, '3.0-5.0': 2}

#### T3/T4

- partial 19 cells / 19 pins; cumulative 0
- classes: anonymous_guided 9, mem_guided 4, signal_guided 6

#### T5 wire exposure

| metric | viol med | viol p90 | nonviol med | nonviol p90 |
|---|---|---|---|---|
| wirelength_um | 381.675 | 1899.520 | 10.080 | 49.045 |
| wl_low_plus_upper_share | 0.624 | 0.999 | 0.531 | 0.899 |
| fanout | 6 | 7 | 2 | 4 |
| vias | 22 | 166 | 4 | 10 |
| wirelen_per_violating_pin | 381.675 | 1899.520 | - | - |

#### T8 mechanism classes

| class | nets |
|---|---|
| pin_access_paint | 11 |
| antenna_unaware_long_wire | 3 |
| unclassified_residual | 5 |

### T7 diode census

- ours DEF: 0 diode cells (0 nets); oroute DEF: 0; placed DEF: 0
- `diode_coverage_share`: 0.000 (0/119)

## Hypothesis verdicts (`decision.md` §2)

- **antenna_unaware_routing**: ours violators wirelen/violating-pin
  median=128.815 p90=525.138 µm vs oroute median=381.675
  p90=1899.520 µm; ours max_severity<1.5 on 36/119 nets;
  dominant classes layer_choice 42 / antenna_unaware_long_wire 39 /
  unclassified_residual 38 → contributing, not sole mechanism.
  Note the direction is opposite to "longer wires": ours violates
  on *shorter* wire per violating pin but with 98.7% of wire on
  met2+ (oroute: 62.4%) — upper-layer exposure per unit wire is
  the differentiator, consistent with layer_choice+residual.
- **missing_antenna_diodes**: ours=0, oroute=0, placed=0 diodes;
  coverage 0/119 → refuted as a differentiator (neither tool
  inserts `sky130_fd_sc_hd__diode_2`; it exists in the LEF but is
  unused in all three DEFs).
- **pin_access_paint**: ours pin_access cells=0, cumulative cells=0
  of 237 → refuted for ours (oroute's own 19 include 11
  pin_access/met1 cells, but that is OpenROAD's residual, not our
  gap).
- **layer_choice**: ours off-guide violated-cell share 0.236
  (56/237) vs oroute 0.000; layer_choice class count 42 →
  largest single class but below the 60-net gate; weakened toward
  `inherited_from_guide` only where the guide itself allows the
  layer (guide hist shows met3 allowed for 61/119 violating nets).

## Deviations / notes

- Verbose grammar carries four requirement labels —
  `(Gate area)`→par, `(Side area)`→psr, `(Cumulative area)`→car,
  `(Cumulative side area)`→csr. All 237 ours + 19 oroute violated
  cells are `psr` at required=400.00; par/car/csr rows exist in
  the log but none violated.
- DEF path grammar in NETS carries no width/`+ SHAPE` tokens (those
  appear only in SPECIALNETS, which the parser does not read);
  `+ USE` ordering differs between the two DEFs and is skipped as
  metadata.
- Via naming differs: ours uses VIARULE names (`L1M1_PR`…), oroute
  adds `_MR` variants and `viaN_*` DEF-VIAS names; all resolved via
  TLEF `VIA` blocks + the DEF `VIAS` section.
- `grus-eda drc` oroute `runtime_ms.antenna` varies (144.67 vs
  220.53 ms) across identical inputs — wall-clock field only; the
  antenna JSON blocks are identical.
- Emit `route_ms` not re-measured: Phase A reuses the committed
  ours DEF (sha-verified against the reference input prefix); no
  regeneration was needed.
- `unclassified_residual` sharpest form: 38 nets, median
  max_severity 1.53, mostly 1–3 violated cells on met2/met3,
  on-guide, thin margin over the 400 limit — a diffuse tail rather
  than a single mechanism.
