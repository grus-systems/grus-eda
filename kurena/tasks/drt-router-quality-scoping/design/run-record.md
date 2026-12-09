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
  --ours-log runs/drt-quality-scoping/sibling/picorv32.drt.ours.log \
  --cq-log runs/drt-quality-scoping/census.default.log \
  --trajectory-jsons <iter1,iter2,iter4 single-def JSONs> \
  --out runs/drt-quality-scoping/census/census.final.json \
  --md runs/drt-quality-scoping/census/census.final.md
```

Final re-run `census.final.json`/`.md` adds the commit-iter
ripup-churn block, detour `class_metric`, and trajectory join —
all additive; every WP1 anchor re-verified green on the final
output.

### C2 integrity anchors — all green (both designs)

picorv32: common=4930, ours wirelength 159383.66 µm ==
`def_metrics`, oroute 320162.155 == `variants.baseline`, vias
{mcon 9569, via 15300, via2 4591, via3 142, via4 72}=29674 and
oroute {26365,31789,1784,90}=60028 exact, violating sets 119/19,
unrouted∩guided=1814 == `ours_router.unrouted`, CQ routed set ==
DEF `has_geom` set. gcd control: all anchors green (common=199).

### Headline tables (census.run1.json, pre-final fields)

- **C1 layer mix** (µm, all routed nets): ours li1=15.2 met1=17418.1
  met2=92443.3 met3=43955.9 met4=3107.4 met5=2443.8;
  oroute met1=133461.7 met2=158775.0 met3=25388.4 met4=2537.1
  (no li1/met5).
- **C4 met2+ share, common set**: ours 141950.36/159383.66 =
  **0.890621**; oroute 67442.815/118343.455 = **0.569891** →
  Δshare = **+32.073pp**.
- **C5 off-guide** (guided common): ours 29986.46 µm vs oroute
  5358.43 µm (of totals 159383.66 / 118343.455).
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
