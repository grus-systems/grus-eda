# legs — measurement instruments for the four Phase-A legs

All Phase-A work is **measurement-only**: one new Python census
script, one new spot-check script, and test-side print dumps in
`crates/grus-eda-core/tests/drt.rs`. No `src/` change is planned;
§gaps records what would force one. Every number traces to a
committed input, a gitignored run artifact, or a deterministic
script/test output — nothing hand-derived.

## Shared inputs (probes.md fixes provenance)

| input | role |
|---|---|
| `picorv32.drt.ours.routed.def` (sha `cc96fe38…`) | ours routed DEF — legs C1–C7 ours side |
| `picorv32.routed.def` (sha `9f5bf14b…`) | OpenROAD baseline DEF — legs C1–C2 oroute side |
| `picorv32.placed.def`, `picorv32.guide` | pin points, placements, guide layers, pocket windows |
| `picorv32.drt.ours.log` (sibling emit log) | L3a context: `wirelength_um ours=`/`via.* ours=`/`iter_*`/`unrouted_*` lines (router-internal basis — not a C2 anchor) |
| `picorv32.drt.ours.reference.json` | `ours_router.unrouted` (1,814), `openroad.antenna_per_net` (119), cli_lines |
| `picorv32.drt.reference.json` | `variants.baseline` wirelength/vias/antenna anchors for oroute DEF |
| `picorv32.drc.reference.json` | `antenna_per_net` (19) for oroute DEF |
| `picorv32.drt.neg-wave-postb1.s4.log` | committed s4 `NW|` census — leg-4 sample frame |
| TLEF/LEF (`$PDK_ROOT/sky130A`) | via→cut resolution, pin port rects, OBS rects |
| gcd pair (`gcd.routed.def`, `gcd.drt.ours.routed.def`, committed) | cheap control for every script leg |

## L1+L2 — `tests/designs/route_quality_census.py` (legs C1–C7)

One script, `import`-ing `antenna_decompose` via `sys.path`
(`tests/designs/` is its own directory; the module has a clean
`__main__` guard — verified) for the DEF/TLEF/LEF/guide parsers,
the layer model `STACK`/`ROUTING_LAYERS`/`METAL_INDEX`/
`LAYER_GROUP`/`LOW_PLUS_UPPER`, `unescape`, `fail`, and
`check_wirelen`'s anchor convention. Duplicating ~400 lines of
tested parser is the rejected alternative; the import choice is
recorded in the script header. The other spec-listed scripts
were evaluated and not needed: `drc_posture_diff.py`'s
approximate parser is superseded by `parse_def`'s full parse;
`recount_unrouted.py`'s guide-union classes are already covered
by the committed `ours_router.unrouted` list + the probe
`RootCause` census (C6 joins them as context rows).

### DEF census core (reuses `parse_def`)

Per DEF, per net: `layer_wl_um`, `via_cut_counts`,
`wirelength_um`, `has_geom`, `component_pins`, `bbox`. New
aggregations:

- **C1 per-layer wire table** — total µm per routing layer
  {li1,met1..met5} per DEF + per-cut via table {mcon,via,via2,
  via3,via4} per DEF.
- **C2 integrity anchors (abort on mismatch, `fail()`)** — all
  against committed `def_metrics`/`variants` DEF-parse numbers
  (the same parse basis `antenna_decompose.check_wirelen`
  uses, ±0.01 µm):
  - ours DEF `Σ wirelength_um` vs
    `picorv32.drt.ours.reference.json def_metrics.
    total_wirelength_um=159383.66`; per-cut vias vs
    `def_metrics.vias_per_cut_layer` mapped through
    `via_names_meaning` → {mcon:9569, via:15300, via2:4591,
    via3:142, via4:72} = 29,674 total.
  - oroute DEF `Σ wirelength_um` vs `picorv32.drt.reference.json`
    `variants.baseline.total_wirelength_um=320162.155`
    (`wirelength_source=routed_def_parse`); per-cut vias vs
    `variants.baseline.vias_per_cut_layer` mapped through its
    `via_names_meaning` (L1M1_PR_MR→mcon, M1M2_PR and
    M1M2_PR_MR→via, M2M3_PR→via2, M3M4_PR→via3) →
    {mcon:26365, via:31789, via2:1784, via3:90} = 60,028 total.
  - The emit log's `wirelength_um ours=159381.276` is the
    router's *internal* accounting — ~2.4 µm below the DEF-parse
    figure; it is an L3a context row, **not** a C2 anchor.
  - violating-net sets: ours DEF violating names ==
    `openroad.antenna_per_net` (119); oroute == `drc.reference`
    `antenna_per_net` (19).
  - ours unrouted net names (nets with no `has_geom` among the
    guided set) == committed `ours_router.unrouted` (1,814);
    `def_metrics.signal_nets_routed` == 4,930 cross-checked.
- **C3 common-set join** — nets with `has_geom` in both DEFs
  (expected 4,930); per-net `wirelength_um` ours vs oroute →
  delta distribution (median/p90/min/max + share of nets where
  ours > oroute).
- **C4 met2+ share** — wirelength-weighted share of
  {met2..met5} over {li1,met1..met5}: per DEF overall, split
  violating vs non-violating (committed `antenna_per_net`
  lists), and per-net deciles on the common set.
- **C5 off-guide layer census** — per net, wirelength on layers
  outside its `parse_guide` layer set (and above
  `guide_max_metal`), per DEF, split by layer — answers "is the
  off-guide 23.6% concentrated on specific layers?".
- **C6 routed-status table** — per net: ours{routed,unrouted} ×
  oroute{routed}; unrouted ours nets get their committed
  `unrouted_kinds`/probe class joined (context rows only).

### Pin points + HPWL (leg 2, same script)

New parsers (~200 lines, the only heavy new code):

- `parse_placed_components(path)` → `{inst: (master, x, y,
  orient)}` from `COMPONENTS` `+ PLACED ( x y ) <orient>`.
- `parse_lef_pin_ports(path)` → `{(master, pin): (layer,
  xl,yl,xh,yh)}` — lowest routing-layer `PORT` `RECT` per LEF
  `PIN` block (reuse the `parse_lef_gate_areas` block-walk
  pattern; `ANTENNAGATEAREA` parse untouched).
- `parse_def_pins(path)` → io `PINS` entries: net →
  `FIXED ( x y )` point (fallback: lowest `PORT` `LAYER` rect
  center).
- `pin_points(net)` → for each `(inst, pin)` in the DEF net's
  `component_pins`: placement + LEF port rect → DEF-orientation
  transform (N/S/E/W/FN/FS/FW/FE — standard DEF orient matrix)
  → absolute point; io pins via `parse_def_pins`. Nets with
  <2 resolved points or HPWL = 0 are excluded and counted
  (`pin_coverage` reported per DEF — expected ≈100%; a shortfall
  is a finding, not silent).
- `hpwl(net)` = `(max_x−min_x)+(max_y−min_y)` in µm.
- **Detour table** — per common-set net: `wirelength_um` per
  DEF, `hpwl_um`, `detour = wirelength/hpwl`; distribution
  deciles, median/p90, and **top-decile share** = share of
  `Σ(wirelength − hpwl)` excess contributed by the top-decile
  detour nets, per DEF. ours-vs-oroute on identical nets only.

Outputs: `--out` deterministic JSON sidecar + `--md` report;
run ×2 → `cmp` clean (measurement.md §cmp).

### gcd control

Same script on the committed gcd pair — exercises every parser
branch (incl. orientation transforms) on a second design; tables
land in run-record as the control column.

## L3 — rip-up/iteration census

### L3a — committed evidence (zero compute)

From `picorv32.drt.ours.log` + `picorv32.drt.ours.reference.json`
cli_lines/`def_metrics`: `iterations=8`,
`iter_progress=6744,6261,…` (8 entries, flat after iter 2),
`iter_prov=378248,…,0` (provisional collisions nonzero through
iter 7, zero on the hard iter), `unrouted_kinds`,
`unrouted_blockers` (`l1Net=929 l2Net=340 …`). Wirelength is
reported on **both** bases with the distinction named:
router-internal `wirelength_um ours=159381.276
delegated=313416.220` vs DEF-parse `def_metrics.
total_wirelength_um=159383.66` (ours) / `variants.baseline
=320162.155`, `variants.delegated=313416.22` (oroute-side);
`via.* ours=` lines vs `def_metrics.vias_per_cut_layer`. This
is the pass-count + negotiated-vs-delegated wirelength frame;
the per-pass `routed` counts and per-net commit detail come
from L3b.

### L3b — test-side dumps (`crates/grus-eda-core/tests/drt.rs`)

Two new `#[ignore]`d tests sharing the existing `OnceLock`
legs — no new route, no `src/` change, print-only (the
`drt-neg-wave-postb1`/`drt-jpeg-residual-census` precedent):

```rust
#[test] #[ignore]
fn test_quality_scoping_census_picorv32()      // leg_for("picorv32") — default posture
#[test] #[ignore]
fn test_quality_scoping_census_picorv32_s4()   // s4_leg_for("picorv32") — s4 posture
```

Each prints, in order: `route_ms`, `route_digest`, then:

- **`IS|` iter_stats lines** — one per `leg.route.iter_stats`
  entry: `IS|iter=<k>|attempted=<a>|routed=<r>|prov=<p>` (+ the
  `wave` sub-counters if cheaply printable). Per-pass commit
  counts the CLI log does not carry.
- **`CQ|` commit census** — one line per guided net
  (`leg.join.nets` order): net name, routed flag, unrouted flag,
  `attempt_iters` (union of member pins' `AttachPinRecord.
  attempt_iters` bitmasks rendered as an iter list),
  `commit_iter` = max member `rec.iter` for routed nets (their
  last attempt succeeded — see caveat), `last_attempt_iter` for
  unrouted nets, pin count. Pin→net join via `db.pin_nets`;
  pins without census records contribute nothing (counted).
  Caveat recorded in the test comment: `commit_iter` is the
  last *attempt* iteration — for a routed net that equals its
  final commit; a net that routed early, was re-queued, and
  failed its last attempt is unrouted and reports
  `last_attempt_iter` instead.
- **`PQ|`/`PQW|`/`PW|` wave-death dumps** (leg L4 input — see
  below). These fold `leg.route.unrouted[*].wave_death` /
  `wave_pins` / `PocketWall` plus the **probe report**
  (`probe_unrouted`, same call the `test_unrouted_probe_*`
  tests make — `rep.nets` zips `route.unrouted` in order): the
  pin-adjacent wall read is `wave_evidence` — the **real
  route's** `u.blockers` entry relayed through the probe report
  (`probe.rs` ~528: `paired.then(|| u.blockers[wave_rank])`,
  real occupancy, not probe occupancy) — the pocket wall is the
  real route's `wave_death.pocket_walls[diag.pocket].wall` —
  the same two reads the `NW|` census unions (`tests/drt.rs`
  ~3958–3990).
  Probe cost is incurred once per leg; record its wall time.

Run each test in its own `cargo test` invocation under its
exact name (the libtest substring filter footgun is documented
in jpeg `legs.md` — and note `test_quality_scoping_census_
picorv32` is itself a prefix of `_s4`, so `--exact` is
mandatory; measurement.md §3 has the commands). Default leg
≈ 12 min route + probe + dumps; s4 leg ≈ 51 min route + probe
+ dumps. Both detached. On the s4 leg the dump's per-pin wall
reads must reproduce the committed `NW|` `pinwall`/
`pocketwall`/`primary`/`hops`/`pocket` columns for sampled
pins (kind+owner; `NW|` renders no layer — the dump's `L<l>`
field is extra, asserted only for presence) — a built-in
cross-validation of both the dump and the census. The s4 leg
may additionally call `wave_neg_census` for its aggregate
lines; not required.

### L3c — `--max-iters` trajectory legs (CLI, detached)

`grus-eda drt` directly (release binary), same argv as
`generate_drt_ours.sh` minus self-DRC:

```
grus-eda drt --tlef $TLEF --lef $LEF \
  --def picorv32.placed.def --guide picorv32.guide \
  --out-def runs/drt-quality-scoping/iter<N>.run<R>.def \
  --reference picorv32.drt.reference.json \
  --max-iters <N> --no-self-drc | tee iter<N>.run<R>.log
```

for `N ∈ {1, 2, 4}` × `R ∈ {1, 2}` (determinism `cmp` on the DEF
pairs — the tool permits it, so acceptance requires it). The
committed ours DEF is the `N=8` point — no rerun. `N=1`
minimizes negotiation (exact soft/hard split recorded from the
emitted `iter_progress`); the trajectory measures
negotiation-depth vs wirelength/layer-mix. Estimated ≈15 min
per run pair, all detached. Each emitted DEF goes through
`route_quality_census.py` → per-posture C1/C4 tables; the join
is per-net wirelength + met2+ share on nets routed in *all*
postures (always-routed set), giving the negotiated-vs-final
wirelength delta and layer trajectory the spec asks for.
`--max-iters` semantics recorded: `cap = max_iters` on the
default (BothParties) posture — no ext windows, so the
trajectory stays on one algorithm family.

### L3 outputs feeding decision.md

- C7 commit-iteration layer census: per-net `commit_iter`
  bucket {1, 2–4, 5–7, 8} × {wirelength share, met2+ share} on
  the common set — the `ripup-churn` primary metric
  (`late_share`, `Δmet2` with late = commit_iter ≥5).
- rip-up participation: nets with `popcount(attempt_iters) ≥ 2`
  (needed rip-up), distribution over iters, unrouted nets'
  `last_attempt_iter` histogram.
- trajectory corroboration: wirelength + met2+ share at
  N ∈ {1,2,4,8} on the always-routed set.

## L4 — geometric-floor spot check

### Sample (pre-registered here, listed in run-record)

Deterministic stratified rule for both frames: sort the
population by `(net, pin)`; for `N` pins take the 20 at
positions `⌊i·N/20⌋` for `i = 0..19` (evenly spaced, includes
both ends, exactly 20). The exact lists are computed by
`floor_spotcheck.py --sample` and pasted into run-record.

- **Primary (spec-named):** the committed s4 census —
  `class=pocket_geometric` `NW|` lines in
  `picorv32.drt.neg-wave-postb1.s4.log` (1,022 pins → positions
  0, 51, 102, …, 970).
- **Secondary (posture of record):** the default leg's
  pocket-geometric-analog pins — `neg_wave*`-cause `NoPath`
  pins with ≥1 non-null wall read where every non-null wall
  read has `kind ∈ {0,1,3}` or `kind=2` with `owner=-`
  (definition below), same sampling rule. This is the
  population Phase B would actually face.

### `PQ|`/`PQW|`/`PW|` dumps (legs.md §L3b; same two tests)

Per `leg.route.unrouted` net with `wave_death.is_some()`:

```
PQ|net=<name>|death=<Exhausted|BacktrackOverflow>|reached=<n>|seen=<n>|unreached=<n>|boundary=<n>|pockets=<n>
PQW|net=<name>|component=<c>|attach_pins=<n>|boundary_nodes=<n>|arcs_eval=<n>|arcs_blocked=<n>|truncated=<0|1>|wall=<k@L<l>:<owner|->|->
PW|net=<name>|pin=<inst>/<pin>|cause=<RootCause>|fail=<NoPath|Unattachable|->|hops=<n|->|pocket=<c|->|pinwall=<k@L<l>:<owner|->|->|pocketwall=<k@L<l>:<owner|->|->|death=<Exhausted|BacktrackOverflow|none>
```

Field sources (all read-only folds over existing records):

- `PQ|` ← `WaveDeath`: `reached`=`reached_nodes`,
  `seen`=`seen_nodes`, `unreached`=`unreached_seen`,
  `boundary`=`boundary_nodes`, `pockets`=`pocket_walls.len()`.
- `PQW|` ← `PocketWall` fields verbatim; `wall` renders the
  `Option<WaveBlocker>` as `k<kind>@L<layer>:<owner>` —
  `layer` is `WaveBlocker.layer` resolved to a layer name via
  the tech db (the `NW|` `nw_wall` render drops layer; this
  dump keeps it because leg 4's window census is per-layer),
  `owner` is `NetId`→net name via `db.net_names`, `-` when the
  blocker is `None` or `owner` is `None` (kind-0 `Obs` always
  has `owner=None` — there is no cell-name field; kind-1
  `ObsPin`/kind-3 `Pin` owners are the pin's *net*, kind-2 the
  committed route's net).
- `PW|` ← the `NW|` census's exact join (`tests/drt.rs`
  ~3876–3990), minus the ext-coverage arms: iterate
  `rep.nets.zip(&r.unrouted)`, filter probe pins to
  `RootCause::NegWave|NegWaveObsFrontier|NegWaveUnattributed`
  (`cause=` printed for all three — the script subsets
  `neg_wave*`); `pinwall` = `pp.wave_evidence` (the real run's
  `u.blockers` relayed by the probe report — real occupancy),
  `pocketwall` = `wave_death.pocket_walls
  [diag.pocket].wall` when `diag.pocket != u32::MAX`,
  `hops` = `diag.wall_hops` (`-` on `u32::MAX`/missing diag),
  `pocket` = `diag.pocket` (`-` on `u32::MAX`/missing),
  `fail` = the pin's `FailKind` from `u.failed` (`-` when
  absent), `death` = `wave_death.kind` (`none` when `None`).
  `rep` comes from one `probe_unrouted` call per leg — same
  arguments as the `test_unrouted_probe_*` tests; its wall
  time is recorded (measurement.md §6).

All fields already exist in `WaveDeath`/`PocketWall`/
`WaveBlocker`/`WavePinDiag`/the probe report — the dump is a
read-only fold, ~120 lines of test code including the probe
call. On the s4 leg the dump's per-pin kind+owner wall reads
must reproduce the committed `NW|` `pinwall`/`pocketwall`/
`primary`/`hops`/`pocket` columns for sampled pins — a
built-in cross-validation of both the dump and the census
(`NW|` prints no layer; `L<l>` is asserted present, not
cross-checked).

**`route_digest` anchors (per posture).** s4: the printed digest
must equal the pinned `PICORV32_S4_ROUTE_DIGEST`
(`0x3d563ebdfa3a9637`) — hard assert, same as
`test_unrouted_probe_picorv32_s4`. Default: **no pinned const
exists** — the recorded value `0x8d2f2d7cd8944174`
(`docs/results.md`, `picorv32.drt.closure-cost.cs.log`) predates
later routing changes and is not asserted anywhere. First run
prints the digest; it is then literal-pinned as
`PICORV32_ROUTE_DIGEST` (pin-after-measure convention,
`tests/drt.rs` ~5840) and asserted on subsequent runs. The
artifact-level anchor stays the emitted DEF sha256
`cc96fe38a035446d` (WP0/bootstrap + any re-emit); a first-run
digest differing from `0x8d2f2d7cd8944174` is expected if the
route moved since that record — record both values in
run-record, do not treat the stale record as a gate.

**Default-leg analog class** (computed script-side from `PW|`):
a `NoPath` pin is `pocket_analog` iff it has ≥1 non-null wall
read (`pinwall` or `pocketwall`) and every non-null wall read
has `kind ∈ {0,1,3}` or `kind=2` with `owner=-` — mirroring
the `NW|` first-match rule minus the ext-coverage arms (which
need `blocker_ext`, absent on the default posture) and the
`ripupable`/`window_exhausted` split (kind-2 with owner is
negotiable on both postures). The s4 leg's
`pocket_geometric` pins are the same rule *with* ext coverage
— the script cross-tabulates both.

### `tests/designs/floor_spotcheck.py` (leg L4 classifier)

Inputs per frame: the frame's `PW|` dump log (`--pw`, wall
kinds **with layer** — the committed `NW|` log carries kind+owner
but no layer, so it cannot drive the per-layer window census),
plus for `--sample s4` the committed
`picorv32.drt.neg-wave-postb1.s4.log` `NW|` lines as the
selection frame (sampled pins are then joined to `PW|` rows by
`(net, pin)` — a missing join is an error, not a skip).

Per sampled pin:

1. **Pin point** — reuse the L2 `pin_points` extractor
   (placed.def + LEF + DEF PINS).
2. **Pocket-proxy window `W`** — per recorded wall layer, the
   net's `parse_guide` boxes on that layer intersecting a disc
   of radius `R = clamp(hops × track_pitch, 5 µm, 20 µm)`
   around the pin point (`hops` = `PW|`/`NW|` `wall_hops`, an
   arc distance ≈ track steps; `R = 10 µm` fixed when `hops`
   is absent; pitch from TPE/LEF — recorded once, then
   frozen). `W` is the honest available proxy: the true
   pocket is a subset of the guide union we cannot reconstruct
   without `src/` records; `R` is recorded per sample.
3. **Window census on wall layers** — rects intersecting `W`:
   - *immovable*: cell `OBS` rects (placed components × LEF
     `obs_rects` — new ~50-line LEF OBS parser), PDN
     `SPECIALNETS` geometry, pin `PORT` shapes on routing layers
     (ObsPin sources), DEF `PINS` port geometry.
   - *movable*: routed wire/via rects from **both** DEFs on the
     same layers (ours + oroute).
4. **First-match classification** (pre-registered):
   - `oroute_through` — oroute DEF wire intersects `W` on a wall
     layer → the region is demonstrably routable.
   - `self_inflicted` — movable-wire coverage ≥30% of `W`'s area
     on any wall layer. Reached only when `oroute_through`
     fails, so the covering movable geometry is effectively
     ours' own wires → the seal is self-inflicted.
   - `immovable_seal` — immovable rects cover ≥60% of `W`'s area
     on **every** wall layer (and neither arm above fired) →
     genuinely immovable floor.
   - `inconclusive` — pin unresolvable, `W` degenerate, or
     evidence ambiguous. Reported, never dropped.
5. **Aggregate** — counts per class per sample frame (s4
   primary + default analog), the full per-sample evidence table
   (pin, net, wall kind/layer/owner, `R`, coverage numbers,
   class), and `spot_frac` = `immovable_seal / 20` per frame —
   the `floor-is-real` metric input. Thresholds are fixed here;
   adjusting them after seeing samples requires a recorded
   reason in run-record.

### What leg 4 does NOT claim

- It does not reconstruct the exact pocket (impossible without
  `src/` records — §gaps); `W` is a declared proxy and
  `inconclusive` is a first-class outcome.
- It does not re-classify `pocket_geometric` pins as floor —
  they are `neg_wave*` (probe-routable); the spot check prices
  whether the *recorded walls* are immovable geometry, which is
  the spec's (a)/(b) question honestly stated.
- `geom_met3_bridge` (466 pins, the largest `geom_*` class) is
  a guide-shape residual — reported separately, never counted
  in `geom_floor_pins`.

## gcd control

`route_quality_census.py` runs on the committed gcd pair
(`gcd.routed.def` oroute vs `gcd.drt.ours.routed.def` ours,
placed/guide committed) — exercises every parser branch incl.
orientation transforms on a second design; gcd has zero antenna
violations so the violating-split arms degenerate gracefully
(noted, not an error). `floor_spotcheck.py` imports the same
pin-point/guide/geometry helpers from `route_quality_census`
(one import chain: `floor_spotcheck → route_quality_census →
antenna_decompose`), so the gcd census run covers its shared
parsers; a gcd spot-check sample is out of scope — the
populations are picorv32-specific. The test dumps have gcd
legs already (`gcd_leg`/`GCD_S4_LEG` OnceLocks exist); running
them is optional — the picorv32 legs are the deliverable, and
the new tests add functions, not shared-code changes.

## §gaps — what would force a `src/` change (expect none)

- Wall **position** (node coords) and occupant detail for
  `Obs(cell)` are not in `WaveBlocker`/`PocketWall` — leg 4
  works around it with the declared `W` proxy + geometric
  census. If the spot check proves inconclusive at scale, the
  named follow-up is an observational record extension
  (`WaveBlocker` position/occupant fields or a `DRT_DEBUG_NET`-
  gated pocket print) — a `src/` change for a *later* ticket,
  not this one.
- Per-iteration wirelength is not recorded anywhere; the
  `--max-iters` trajectory (L3c) measures it across postures
  instead — no `IterStat` extension needed.
- `commit_iter` per net is approximated from
  `AttachPinRecord.iter` (last-attempt semantics documented in
  L3b); `last_commit[i]` is loop-local and not retained —
  retaining it would be a `src/` change, avoided.
- Probe-occupancy `wave_death` (`u2`) is discarded by
  `probe_net` — the clean-occupancy pocket-wall picture would
  need a `probe.rs` extension; the real-occupancy `PQ|` dump +
  the geometric census cover the spec's question without it.
