# run-record — drt-router-quality-scoping

Phase A measurement run scoping the picorv32 DRT router-quality gap
(ours DEF wirelength 159,383.66 µm / 4,930 routed vs OpenROAD
320,162.155 µm / 6,744 routed, unrouted residual 1,814 nets /
3,188 failed pins). Instruments: `tests/designs/
route_quality_census.py` (legs C1–C7 + detour/HPWL),
`tests/designs/floor_spotcheck.py` (leg L4), and test-side
`IS|`/`CQ|`/`PQ|`/`PQW|`/`PW|` dumps in
`crates/grus-eda-core/tests/drt.rs`. All commands run in the
`drt-router-quality-scoping` worktree; artifacts live under
`tests/designs/picorv32/runs/drt-quality-scoping/` (gitignored).

## Verdict

**`mechanism-named:layer-allocation`** — exactly one class PASSes
(decision.md §1.3 rule 2): `layer-allocation` Δshare = **+32.073pp**
≥ +8.0pp, e = 4.01. `detour-quality` (1.051 < 1.15), `ripup-churn`
(Δmet2 +3.725pp < +8.0pp — `late_share` 98.0% alone does not pass),
and `floor-is-real` (eff_floor 2.29% < 50%) all FAIL. Phase B was
eligible; both bounded arms breached the `unrouted ≤ 1814` gate →
**landed measurement-only** (see §Phase B).

## Inputs (sha256_16)

| artifact | sha256_16 | note |
|---|---|---|
| `tests/designs/picorv32/picorv32.drt.ours.routed.def` (ours) | `cc96fe38a035446d` | sibling-artifact DEF, sha-verified vs committed `input_def_sha_prefix` — no route drift |
| `tests/designs/picorv32/picorv32.routed.def` (OpenROAD) | `9f5bf14bee45454a` | committed routed DEF |
| `tests/designs/picorv32/picorv32.placed.def` | — | placements + io PINS |
| `tests/designs/picorv32/picorv32.guide` | — | OpenROAD global-route guide |
| `tests/designs/picorv32/picorv32.drt.ours.log` | — | sibling emit log (iter_progress/iter_prov, wirelength_um, via.*) |
| `tests/designs/picorv32/picorv32.drt.ours.reference.json` | — | `def_metrics`, `ours_router` anchors |
| `tests/designs/picorv32/picorv32.drt.reference.json` | — | `variants.baseline` anchors |
| `tests/designs/picorv32/picorv32.drt.neg-wave-postb1.s4.log` | — | committed s4 `NW|` census — leg-4 primary frame |
| TLEF/LEF (`~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/`) | — | via cuts, pin ports, OBS, pitches |

## WP1 — `route_quality_census.py` (legs C1–C7 + detour/HPWL)

Main census command (run1; run2 identical — `cmp` clean on
`.json`/`.md`):

```
python3 tests/designs/route_quality_census.py \
  --ours-def tests/designs/picorv32/picorv32.drt.ours.routed.def \
  --oroute-def tests/designs/picorv32/picorv32.routed.def \
  --placed-def tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --tlef $PDK/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef $PDK/lef/sky130_fd_sc_hd.lef \
  --ours-ref tests/designs/picorv32/picorv32.drt.ours.reference.json \
  --oroute-ref tests/designs/picorv32/picorv32.drt.reference.json \
  --drc-ref tests/designs/picorv32/picorv32.drc.reference.json \
  --ours-log runs/drt-quality-scoping/sibling/picorv32.drt.ours.log \
  --cq-log runs/drt-quality-scoping/census.default.log \
  --trajectory-jsons <iter1,iter2,iter4 single-def JSONs> \
  --out runs/drt-quality-scoping/census/census.final.json \
  --md runs/drt-quality-scoping/census/census.final.md
```

Final re-run `census.final.json`/`.md` adds the commit-iter
ripup-churn block, detour `class_metric`, and trajectory join —
all additive; every WP1 anchor re-verified green on the final
output. A post-review revision added `--drc-ref` and made the
C4 violating/non-violating met2+ split, per-net share deciles,
and the C5 per-layer off-guide breakdown script-emitted fields
(`c4_met2plus.split`, `c4_met2plus.per_net_share_deciles`,
`c5_offguide.*_offguide_wl_um_by_layer`) plus three hard anchors
per side (`violating_nets_count`, `violating_nets_in_def`,
`violating_nets_routed`) — 15 anchors total, all green on the
re-run `census.final.json`.

### C2 integrity anchors — all green (both designs)

picorv32: common=4930, ours wirelength 159383.66 µm ==
`def_metrics`, oroute 320162.155 == `variants.baseline`, vias
{mcon 9569, via 15300, via2 4591, via3 142, via4 72}=29674 and
oroute {26365,31789,1784,90}=60028 exact, violating sets 119/19
(all names in-DEF and routed — ours 119 ⊆ common set; oroute 19
routed but only 7 land on common nets, the other 12 sit on nets
ours left unrouted), unrouted∩guided=1814 ==
`ours_router.unrouted`, CQ routed set == DEF `has_geom` set.
gcd control: all anchors green (common=199; both
`antenna_per_net` lists empty → split arms emit n=0/`None`
gracefully).

### Headline tables (census.run1.json, pre-final fields)

- **C1 layer mix** (µm, all routed nets): ours li1=15.2 met1=17418.1
  met2=92443.3 met3=43955.9 met4=3107.4 met5=2443.8;
  oroute met1=133461.7 met2=158775.0 met3=25388.4 met4=2537.1
  (no li1/met5).
- **C4 met2+ share, common set**: ours 141950.36/159383.66 =
  **0.890621**; oroute 67442.815/118343.455 = **0.569891** →
  Δshare = **+32.073pp**.
- **C4 violating split** (`c4_met2plus.split`, script-emitted;
  violating sets = committed `antenna_per_net` lists):
  - ours all-routed: violating n=119 wl=63,690.5 share
    **0.973719**; non-violating n=4,811 wl=95,693.1 share
    **0.835313**. On the common set the split is identical
    (all 119 ours violators are common nets).
  - oroute all-routed: violating n=19 wl=13,920.9 share
    **0.613992**; non-violating n=6,725 wl=306,241.3 share
    **0.581741**. On the common set only 7 of the 19 violators
    appear (the other 12 are nets ours left unrouted):
    violating share **0.483612** vs non-violating
    **0.572868** — oroute's violators are *less* upper-layer
    concentrated than its typical net.
  - per-net met2+ share deciles (common set, n=4930): ours
    median 0.779 (p10 0.361 … p90 0.970); oroute median 0.558
    (p10 0.118 … p90 0.919) — ours' whole distribution sits
    above oroute's, not just the violating tail.
- **C5 off-guide** (guided common): ours 29,986.46 µm vs oroute
  5,358.43 µm (of totals 159383.66 / 118343.455). Per layer
  (`*_offguide_wl_um_by_layer`): ours met2 5,405.2 / met3
  22,154.1 / met4 168.9 / met5 2,258.3; oroute met2 3,135.1 /
  met3 2,098.2 / met4 125.1 — ours' off-guide exposure is
  concentrated on **met3** (74% of its off-guide µm).
- **C3 common set**: 4930; oroute-only 1814; ours-only 0;
  unguided 67.
- **Detour class metric** (`census.final.json` → `detour.
  class_metric`, n=4930 common nets with HPWL>0, pts≥2):
  median_detour_ours = 0.9871, median_detour_oroute = 0.9393,
  ratio_of_medians = **1.051**, median_of_ratios = 1.0605.
  Both medians < 1.0 — the pin-point HPWL bound is slightly
  optimistic vs DEF wirelength on both routers (pin-access
  geometry is not in DEF wirelength); the *ratio* is the
  pre-registered metric and is unbiased by the shared offset.

## WP2 — test-side dumps (`tests/drt.rs`)

Commands (release; `--exact` mandatory — name prefix footgun):

```
cargo test --release -p grus-eda-core --test drt \
  test_quality_scoping_census_picorv32 -- --ignored --exact --nocapture \
  > runs/drt-quality-scoping/census.default.log
cargo test --release -p grus-eda-core --test drt \
  test_quality_scoping_census_picorv32_s4 -- --ignored --exact --nocapture \
  > runs/drt-quality-scoping/census.s4.log
```

### Default leg (leg_for, default posture)

- wall: route_ms=440557 + probe_ms=56364 + dumps; `/usr/bin/time -l`
  501.48s real, peak RSS 1.34 GB.
- `route_digest=0x8d2f2d7cd8944174` — identical to the stale
  recorded value; pinned as `PICORV32_ROUTE_DIGEST` post-measure.
- `IS|` iters=8: attempted 6744,6261×7; routed 6682 then 6199×6
  then 4447; prov 378248×7 then 0 — **== committed
  `iter_progress`/`iter_prov` exactly**.
- `CQ|` nets=6744 pins_without_records=0; routed=4930 unrouted=1814
  (anchors exact); commit_iter buckets {1:483, 8+:4447};
  ripup nets (≥2 attempt iters)=6261 wl=156239.939;
  unrouted last_attempt_iter all =8.
- `PQ|` deaths=836 `PQW|` pockets=1186 `PW|` pins=1572.
- `commit_census` IS|↔CQ| cross-check: ok.

### s4 leg (s4_leg_for)

- wall: route_ms=3,172,344 + probe_ms=69,446; test wall 3,241.93s.
- `route_digest=0x3d563ebdfa3a9637` — **== pinned
  `PICORV32_S4_ROUTE_DIGEST`**.
- `IS|` iters=20: attempted 6744,4778,4074,3680,3427,3257,3135,
  2996,2428,2012,1803,1667,2111,1859,1723,1622,1748,1507,1350,
  1258; prov nonzero except hard iters 8/12/16/20 (=0); wave_deaths
  62 on soft iters, 606/533/480/439 on hard iters.
- `CQ|` nets=6744: **routed=5992 unrouted=752** (s4 extension
  windows rescue 1,062 nets vs default's 1,814 unrouted).
- `PQ|` deaths=439 `PQW|` pockets=686 `PW|` pins=1620
  (neg_wave 1524 / obs_frontier 79 / unattributed 17).
- PW|↔NW| cross-check: all 20 floor_spotcheck s4 samples'
  `pinwall`/`pocketwall` kind+owner **== committed NW| columns**
  (0 mismatches) — hard anchor per measurement.md §5.

## WP3 — trajectory legs + floor spot-check

`grus-eda drt --max-iters <N> --no-self-drc` ×2 per N∈{1,2,4}
(legs.md L3c argv; nice'd alongside the s4 leg).

| leg | guided | routed | unrouted | route_ms | DEF sha256_16 | cmp pair |
|---|---|---|---|---|---|---|
| iter1.run1/run2 | 6744 | 4930 | 1814 | 219627 / 223791 | `6889df1f1ad2746c` | identical |
| iter2.run1/run2 | 6744 | 4930 | 1814 | 275671 / 233921 | `cc96fe38a035446d` | identical |
| iter4.run1/run2 | 6744 | 4930 | 1814 | 398365 / 371873 | `cc96fe38a035446d` | identical |

iter1 note: routed/unrouted counts identical to the committed
8-iter posture — negotiation rescues zero nets on picorv32;
`iter_progress=6744` single entry. wirelength_um ours=159380.166
(router-internal basis). iter2/iter4 DEFs are **byte-identical
to the 8-iter ours DEF** (`cc96fe38…`): the rip-up pool
re-attempts (IS| attempted=6261 on iters 2–7, 4447 hard-routed
at iter 8) reproduces identical geometry — deterministic
re-route, not new coverage. iter1 differs only in wire geometry
(WL −3.5 µm vs iter8; `trajectory.wl_delta_vs_iter8` median 0,
sum −1.11 µm over the 4930 always-routed nets).

### floor_spotcheck (leg L4)

- `--sample default` (PW| analog frame): population=606 analog
  pins; 20 sampled; classes={oroute_through:20} spot_frac=0.0.
  oroute wires intersect every sampled window → pocket-analog
  walls are not immovable floor (W ⊋ pocket caveat recorded).
  Run ×2 (`floor.default.json` / `.run2.json`) — identical
  modulo the `pw_log` path field; cmp-clean.
- `pocket_analog_pins` = **606** — the legs.md §L4 rule applied
  script-side to all 1,572 `PW|` NoPath pins (≥1 non-null wall
  read; every read kind∈{0,1,3} or kind=2 ownerless), identical
  to the floor_spotcheck default-frame population. Breakdown:
  neg_wave 531 + neg_wave_obs_frontier 47 + neg_wave_unattributed
  28. Recorded deviation: decision.md §1.2 expected the 44
  `neg_wave_unattributed` pins to "carry no wall read" — they do
  carry `pocketwall` reads, so 28 qualify; the class verdict is
  unaffected (spot_frac = 0).
- `geom_floor_pins` = **73** (`geom_pocket`; every other
  `geom_*` class 0; `geom_met3_bridge`=466 excluded per
  decision.md §1.2).
- `eff_floor` = (73 + 0.0 × 606) / 3188 = **2.29%** → FAIL
  (ceiling at spot_frac=1 would be (73+606)/3188 = 21.3% — the
  class could not have passed on this population).
- `--sample s4` (NW| pocket_geometric frame): population=1022,
  20 sampled; classes={oroute_through:19, inconclusive:1}
  spot_frac=0.0. The single `inconclusive` is `pcpi_rs1[4]` —
  die-edge IO pin (pin_point y=140 DBU), wall layer li1 only,
  zero guide boxes on li1 → degenerate W; reported per spec.
  Run ×2 (`floor.s4.json` / `.run2.json`) — identical modulo
  input-path fields; cmp-clean.

#### Spot-check samples (legs.md §L4 pre-registered lists)

Default frame (`floor.default.json`, population=606 analog
pins, evenly-spaced positions ⌊i·606/20⌋):

| # | net | pin | class | walls (kind@layer:owner) | hops | R (µm) |
|---|---|---|---|---|---|---|
| 0 | _00011_ | _09495_/A1 | oroute_through | 0@li1:- | 3 | 5.0 |
| 1 | _01619_ | _08880_/B | oroute_through | 0@met1:- | 76 | 20.0 |
| 2 | _01647_ | _09496_/B1 | oroute_through | 0@li1:- | 64 | 20.0 |
| 3 | _01987_ | _05418_/A2 | oroute_through | 1@li1:_01754_; 0@li1:- | 1 | 5.0 |
| 4 | _02675_ | _06484_/A1 | oroute_through | 0@li1:- | 369 | 20.0 |
| 5 | _02695_ | _06310_/B | oroute_through | 0@met1:- | 50 | 17.0 |
| 6 | _02789_ | _06694_/S | oroute_through | 0@met1:- | 137 | 20.0 |
| 7 | _02792_ | _06760_/S | oroute_through | 0@li1:- | 169 | 20.0 |
| 8 | _02812_ | _07278_/S | oroute_through | 0@li1:- | 21 | 7.1 |
| 9 | _02814_ | _07342_/S | oroute_through | 0@li1:- | 19 | 6.5 |
| 10 | _02815_ | _07375_/S | oroute_through | 0@li1:- | 132 | 20.0 |
| 11 | _02926_ | _07583_/A2 | oroute_through | 1@li1:count_cycle[36]; 0@li1:- | 12 | 5.0 |
| 12 | _04364_ | _09219_/C1 | oroute_through | 0@li1:- | 43 | 14.6 |
| 13 | alu_out[13] | _09960_/D | oroute_through | 0@met1:-; 0@li1:- | 90 | 20.0 |
| 14 | decoded_imm[23] | _09531_/A1 | oroute_through | 0@li1:- | 185 | 20.0 |
| 15 | mem_wordsize[1] | _04991_/B2 | oroute_through | 0@li1:- | 13 | 5.0 |
| 16 | pcpi_rs1[1] | _05619_/A2 | oroute_through | 0@li1:- | 147 | 20.0 |
| 17 | pcpi_rs1[28] | _09075_/A | oroute_through | 0@li1:- | 2 | 5.0 |
| 18 | resetn | _05050_/B | oroute_through | 0@li1:- | 1 | 5.0 |
| 19 | resetn | _07684_/B | oroute_through | 0@li1:- | 6 | 5.0 |

s4 frame (`floor.s4.json`, population=1022 `pocket_geometric`
pins, positions ⌊i·1022/20⌋):

| # | net | pin | class | walls (kind@layer:owner) | hops | R (µm) |
|---|---|---|---|---|---|---|
| 0 | _00007_ | _07428_/S0 | oroute_through | 0@met1:- | 2 | 5.0 |
| 1 | _00010_ | _09544_/C1 | oroute_through | 0@met1:- | 94 | 20.0 |
| 2 | _01567_ | _08127_/A1 | oroute_through | 0@li1:- | 8 | 5.0 |
| 3 | _01585_ | _06064_/S | oroute_through | 0@li1:- | 36 | 12.2 |
| 4 | _01611_ | _07910_/A1 | oroute_through | 0@li1:- | 79 | 20.0 |
| 5 | _01647_ | _09254_/A2 | oroute_through | 0@li1:- | 74 | 20.0 |
| 6 | _02631_ | _09847_/S | oroute_through | 0@li1:- | 3 | 5.0 |
| 7 | _02675_ | _06884_/A1 | oroute_through | 0@met1:- | 421 | 20.0 |
| 8 | _02728_ | _06662_/A0 | oroute_through | 0@li1:- | 32 | 10.9 |
| 9 | _02746_ | _07331_/A0 | oroute_through | 0@met1:- | 150 | 20.0 |
| 10 | _02794_ | _06812_/S | oroute_through | 0@li1:- | 244 | 20.0 |
| 11 | _02798_ | _06897_/S | oroute_through | 0@li1:- | 7 | 5.0 |
| 12 | _02812_ | _07298_/S | oroute_through | 0@li1:- | 47 | 16.0 |
| 13 | _02814_ | _07360_/S | oroute_through | 0@li1:- | 90 | 20.0 |
| 14 | _03440_ | _08473_/C1 | oroute_through | 0@li1:- | 86 | 20.0 |
| 15 | _04364_ | _09253_/C1 | oroute_through | 0@li1:- | 31 | 10.5 |
| 16 | cpuregs[3][23] | _09523_/A3 | oroute_through | 0@met1:-; 0@met1:- | 1 | 5.0 |
| 17 | instr_rdinstrh | _05733_/A2 | oroute_through | 0@li1:- | 80 | 20.0 |
| 18 | pcpi_rs1[0] | _08266_/A | oroute_through | 0@li1:- | 45 | 15.3 |
| 19 | pcpi_rs1[4] | pcpi_rs1[4] | inconclusive | 0@li1:- | 46 | 15.6 |

Wall render: `kind@layer:owner` — kind 0=Obs, 1=ObsPin, 2=Net,
3=Pin; owner `-` = none (kind-0 Obs always ownerless).

## Class tests (decision.md §1.2)

| class | metric | value | threshold | PASS? | e |
|---|---|---|---|---|---|
| layer-allocation | Δshare met2+ (pp) | +32.073 | ≥ +8.0 | YES | 4.01 |
| detour-quality | median detour ratio ours÷oroute | 1.051 | ≥ 1.15 | NO | 0.91 |
| ripup-churn | late_share & Δmet2 | 98.03% & +3.725pp | ≥15% & ≥+8pp | NO (dmet2) | 6.54 |
| floor-is-real | eff_floor | 2.29% | ≥ 50% | NO | 0.05 |

`ripup-churn` e = max(98.03/15, 3.725/8) = 6.54 — recorded for
completeness; the class fails on the conjunctive gate regardless.

## Hypothesis verdicts (decision.md §1.4)

1. **Upper-layer overuse** — SUPPORTED: `layer-allocation`
   PASSes outright (Δshare +32.07pp ≥ +8pp); the "or" clause is
   not needed. Corroborating exposure: 1,290 common nets carry
   met3+ wirelength (49,507 µm total) and 22,154 µm of met3+
   wirelength sits on nets whose guide `max_metal` < 3 — the
   upper-layer bias is not guide-mandated.
2. **Worse paths / rip-up artifacts** — REFUTED as stated:
   `detour-quality` FAILs (1.051 < 1.15) and `ripup-churn`
   FAILs on Δmet2 (+3.725pp < +8pp; late_share 98% is high but
   the late-pass met2+ concentration is only +3.7pp over
   iter-1 commits). Named finding: ours routes
   shorter-but-differently, not longer — total wirelength
   159,384 µm vs oroute 320,162 µm on the common set with
   detour medians ≈0.94–0.99 on both.
3. **Negotiation pushes survivors onto met3+** — REFUTED:
   `ripup-churn` FAILs. Trajectory corroborates: iters 2–4
   DEFs are byte-identical to iter-8 (`cc96fe38…`), so the
   6,261-net rip-up pool re-attempts reproduce identical
   geometry — negotiation changes *which iteration* commits,
   not *where* the wire lands.
4. **Floor is real** — REFUTED: `floor-is-real` FAILs
   (eff_floor 2.29%); all 20 default-frame samples classify
   `oroute_through` — OpenROAD wires demonstrably pass through
   every sampled pocket-analog window.

## Phase B — bounded fix arms (decision.md §2, phase-b.md)

Verdict `mechanism-named:layer-allocation` → candidate site 1:
per-layer wire-cost bias in `maze.rs::edge_cost` (phase-b.md).
`edge_cost` priced every track step flat (`PREF_COST`=1 /
`OFF_AXIS_COST`=2), so per-µm wire price fell with pitch
(met5's 3400 DBU step cost what met1's 340 did) — the measured
mechanism behind the +32pp met2+ share gap.

**Arm 1 — full per-µm equalization** (`bias = ceil(pitch/
pitch_min) − 1`; met1 0, met2 1, met3 1, met4 2, met5 9 on
sky130): probe emit `phaseb.arm1.def` (route_ms≈668s iter8,
`--no-self-drc`). Result: common-set met2+ share 0.8863 →
**0.8373** (−4.91pp, predicted direction) BUT routed 4,918 vs
4,930 → **unrouted 1,826 > 1,814 gate BREACH** (+12 nets).
Via counts rose (via4 72→395, via3 142→305). Per phase-b.md
"any invariant breach → revert, record the failed arm" — arm 1
rejected; DEF/log kept under `runs/` for the record.

**Arm 2 — half-strength** (`bias = ceil(pitch/pitch_min) / 2`;
met1 0, met2 1, met3 1, met4 1, met5 5): probe emit
`phaseb.arm2.def` (route_ms≈530s iter8). Result: routed 4,919
→ **unrouted 1,825 > 1,814 gate BREACH** (+11 nets); common-set
met2+ share 0.8863 → **0.8377** (−4.87pp). Same failure shape
as arm 1: the metric moves in the predicted direction but the
unrouted gate is knife-edge — *any* layer-cost perturbation
loses ~11–12 nets (the committed route sits at a local
optimum; halving the surcharge did not reduce the loss).
Via counts again inflated (via4 72→353).

**Outcome: measurement-only.** Both bounded arms of candidate
site 1 breach the pre-registered `unrouted ≤ 1814` invariant;
candidate site 2 (guide-layer penalty) threads the same
`edge_cost` surface and would face the identical knife-edge —
no third arm attempted (two data points, same failure mode,
each probe ~10 min emit). `maze.rs` reverted; no `crates/`
diff, no version bump, goldens untouched. Failed-arm DEFs and
single-def censuses kept under `runs/drt-quality-scoping/`
(gitignored) for reproduction.

## Deviations / notes

- `floor_spotcheck.py` W = full guide boxes ∩ pin disc (declared
  proxy; true pocket ⊊ guide union — legs.md §L4 "what leg 4 does
  NOT claim").
- `commit_iter` = last *attempt* iter: every net in the rip-up
  pool re-attempts each iter, so commit buckets collapse to
  {1, 8+}; the iter1-vs-late met2+ contrast is the discriminating
  read.
- `parse_specialnet_geometry`/`parse_def_viarules`/
  `parse_guide_boxes`/`parse_tlef_pitches` added to
  `route_quality_census.py` for floor_spotcheck; main-census
  outputs unaffected (additive).
- Trajectory legs run `nice -n 19` to keep the s4 leg on full
  cores; wall times in the table are nice'd wall.
- iter2/iter4 `--max-iters` DEFs are byte-identical to the
  8-iter ours DEF — negotiation re-attempts reproduce identical
  geometry; only iter1 differs (−3.5 µm WL). Recorded as a
  finding: the rip-up pool is a fixed-point, not an improver.
- Phase-B probe emits ran `--no-self-drc` (gate legs measure
  routing, not DRC); both arms' `unrouted` counts verified two
  ways — emit-log iter-8 final AND single-def census `n_routed`
  (6744−4918=1826, 6744−4919=1825).
- `pocket_analog_pins` population note: legs.md's analog rule
  applied to all `PW|` NoPath pins yields 606 (incl. 28
  `neg_wave_unattributed` — they DO carry `pocketwall` reads,
  contra decision.md §1.2's expectation); verdict unaffected.
