# drt-met1-underuse — run record

Phase-A measurement record. Every number below is re-derived by the
committed `tests/designs/met1_underuse_census.py` (commit `c95ac4b`)
or the `#[ignore]`d `test_met1_underuse_dump_*` legs in
`crates/grus-eda-core/tests/drt.rs`. Probe DEFs/logs live under
`tests/designs/{gcd,aes,picorv32}/runs/drt-met1-underuse/`
(gitignored measurement artifacts).

## 0. Artifact provenance (sha-verified)

| artifact | path | check |
|---|---|---|
| ours picorv32 DEF | `tests/designs/picorv32/picorv32.drt.ours.routed.def` | copied from sibling worktree; sha256 prefix `cc96fe38a035446d`, 5,380,125 B == `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` |
| ours picorv32 log | `tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log` | 188,529 B, sibling copy |
| oroute picorv32 DEF | `tests/designs/picorv32/picorv32.routed.def` | sha256_16 `9f5bf14bee45454a` == `picorv32.drc.reference.json` |
| placed/guide | `tests/designs/{picorv32,gcd,aes}/*.placed.def`, `*.guide` | committed |
| PDK | `~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{techlef/sky130_fd_sc_hd__nom.tlef,lef/sky130_fd_sc_hd.lef}` | same paths as `generate_drt_ours.sh` |
| aes ours baseline | `tests/designs/aes/runs/drt-met1-underuse/aes.baseline.def` | emitted this run: `grus-eda drt --tlef … --lef … --def aes.placed.def --guide aes.guide --out-def … --no-self-drc` (no committed aes routed DEF exists) |

Census integrity anchors (wirelength/via totals vs committed
`def_metrics`/`variants.baseline`, routed/unrouted counts,
violating-net sets) all pass on picorv32 and gcd — see
`anchors` in each `met1-supply-demand.json`.

## 1. L1 — met1 supply/demand (picorv32, posture of record)

Command:

```
python3 tests/designs/met1_underuse_census.py \
  --placed-def tests/designs/picorv32/picorv32.placed.def \
  --lef $PDK_LEF --tlef $PDK_TLEF \
  --guide tests/designs/picorv32/picorv32.guide \
  --ours-def tests/designs/picorv32/picorv32.drt.ours.routed.def \
  --oroute-def tests/designs/picorv32/picorv32.routed.def \
  --ours-ref tests/designs/picorv32/picorv32.drt.ours.reference.json \
  --oroute-ref tests/designs/picorv32/picorv32.drt.reference.json \
  --drc-ref tests/designs/picorv32/picorv32.drc.reference.json \
  --ours-log tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log \
  --out tests/designs/picorv32/runs/drt-met1-underuse/met1-supply-demand.json \
  --md  tests/designs/picorv32/runs/drt-met1-underuse/met1-supply-demand.md
```

### Supply (effective channel track-µm outside placed-cell hulls)

| layer | cap_xmove (horiz) | cap_ymove (vert) | cap_xmove_guide | cap_ymove_guide | guide boxes |
|---|---|---|---|---|---|
| li1  | 421,482.8 | 311,549.5 | 273,663.5 | 202,062.5 | 21,876 |
| met1 | 421,482.8 | 421,939.8 | 296,527.4 | 296,495.7 | 28,452 |
| met2 | 311,395.6 | 311,549.5 | 227,480.9 | 227,545.2 | 12,015 |
| met3 | 210,741.4 | 209,866.9 |  82,903.5 |  82,460.7 |    971 |
| met4 | 155,811.9 | 145,795.0 |  20,646.6 |  19,570.6 |    110 |
| met5 |  42,174.6 |  42,279.6 |      88.3 |     105.8 |      3 |

met1 has the *largest* effective channel supply of any layer —
~843k µm die-level (both axes), ~593k µm guide-box-bounded.

### Demand (wire-µm, stub = <2µm seg OR midpoint in pin-access rect)

| layer | side | stub | through | n_stub | n_through |
|---|---|---|---|---|---|
| met1 | ours   |   8,060.2 |   9,357.9 | 14,362 |  2,291 |
| met1 | oroute |  14,393.0 | 119,068.7 | 19,857 | 15,014 |
| met2 | ours   |   4,129.5 |  88,313.8 |  5,214 |  6,766 |
| met2 | oroute |   7,102.5 | 151,672.5 |  7,753 | 15,737 |
| met3 | ours   |     878.4 |  43,077.6 |  1,024 |  2,241 |
| met3 | oroute |     179.8 |  25,208.6 |    211 |    908 |
| met4 | ours   |       9.7 |   3,097.7 |     11 |     98 |
| met4 | oroute |       0.0 |   2,537.1 |      0 |     45 |
| met5 | ours   |      38.5 |   2,405.3 |     39 |     61 |
| li1  | ours   |       9.8 |       5.4 |     71 |      2 |

ours met1 total 17,418 µm vs oroute 133,462 µm; ours met1 is
stub-dominated (8.1k stub vs 9.4k through) while oroute's is
through-dominated (14.4k stub vs 119.1k through).

### met1 segment shape + net census

| side | n_segs | total µm | median DBU | p90 DBU | max DBU | frac<2µm segs | WL frac<2µm |
|---|---|---|---|---|---|---|---|
| ours   | 16,653 | 17,418.1 |   517 |  2,500 | 36,880 | 0.862 | 0.463 |
| oroute | 34,871 | 133,461.7 | 1,380 |  9,660 | 175,260 | 0.569 | 0.108 |

nets with met1: ours 4,928 (stub-only 3,473 = 70.5%); oroute 6,541
(stub-only 2,242 = 34.3%).

### met1 guide containment (own-net met1 boxes, segment midpoints)

- ours: inside 17,360.7 µm (99.67%), outside 57.4 µm
- oroute: inside 107,169.7 µm (80.30%), outside 26,292.0 µm (19.7%)

### met1 tile saturation (20 µm fixed grid, 518 tiles with met1 WL)

- max oroute tile utilization 0.538 (tile 16,11); only 2/518 tiles
  ≥ 50%; oroute met1 WL inside ≥50%-util tiles = 1,141.2 µm of
  133,461.7 µm (0.86%). Top-10 tiles table in the MD artifact.
- ours utilization ≤ ~6% everywhere — nowhere near saturation.

### met1_region_gap (decision.md §1 structural metric)

Offer approximation: midpoint inside own-net met1 guide box AND
outside every placed-cell hull AND on a met1 track line. The
own-pin-host hull exemption is not modeled (overstates gap —
conservative per decision.md).

| side | gap share | outside µm / total µm | reasons (µm, overlapping) |
|---|---|---|---|
| ours   | 0.6924 | 12,060.9 / 17,418.1 | inside_hull 12,058.1, outside_guide_box 57.4, off_track 2.3 |
| oroute | **0.6401** | **85,434.9 / 133,461.7** | inside_hull 70,111.7, outside_guide_box 26,292.0, off_track 3,502.3 |

For oroute, `inside_hull` dominates: 52.5% of its met1 wirelength
runs inside placed-cell hulls — legal because sky130_fd_sc_hd LEF
carries `OBS` on **li1 only** (verified: `OBS LAYER li1` in every
macro; no met1 OBS) and foreign met1 pins are the only interior
obstacle. Our `HullMask` masks met1 inside *every* foreign hull
(`hull_masked_layer` = {li1, met1}), so that space is not in our
graph's offer.

Note on ours' own 0.69: our emitted met1 does run inside hulls —
only inside *host* hulls (own-pin cells, `hull_host_open_layer`),
which the approximation counts as outside-offer. The metric is
defined on oroute's demand vs our offer, so ours' row is context,
not the verdict input.

### gcd cross-check (same script, committed DEF pair)

| metric | ours | oroute |
|---|---|---|
| met1 supply cap (xmove+ymove, die) | 38,182.6 µm | — |
| met1 demand | 623.4 µm | 2,956.1 µm |
| met1_region_gap | 0.6476 | **0.5717** (inside_hull 1,655.9 of 1,690.1 outside) |
| entry census (common, 552 endpoints) | li1 425 / met1 91 / met2 19 / met3 17 | li1 513 / met1 3 / met2 19 / met3 17 |
| unrouted guided | 70 | 0 |

## 2. L2 — access-stack census

### DEF-side entry-layer census (lowest routing layer with committed
geometry within R = 3 µm of each member-pin point)

picorv32 common-net join (14,440 endpoints):

| scope | li1 | met1 | met2 | met3 | met4 | met5 | none | unresolved |
|---|---|---|---|---|---|---|---|---|
| ours (all routed = common)   | 11,299 | 2,936 | 153 | 49 | 0 | 0 | 3 | 0 |
| oroute (common subset)       | 14,236 |     2 | 154 | 48 | 0 | 0 | 0 | 0 |

met1-entry shares: ours 20.33%, oroute 0.014% →
`entry_deficit = 0.014 − 20.33 = −20.32 pp` (needs ≥ +15 → FAIL).
Ours touches met1 at pins *more* often than oroute — the deficit
runs opposite the access-stack hypothesis. oroute enters at li1
(98.6%) and climbs; ours splits li1/met1 access.

gcd common (552 endpoints): ours li1 425 / met1 91 (16.5%); oroute
li1 513 / met1 3 (0.5%) → deficit −15.9 pp, same direction.

### Router-side dumps (`MA|`/`GN|`/`GV|`)

See §5 for the captured lines. gcd leg (1.97 s test):

```
GN|gcd|li1|110293|269|108431
GN|gcd|met1|266027|269|118751
GN|gcd|met2|194247|269|0
GN|gcd|met3|73114|184|0
GN|gcd|met4|12319|28|0
GN|gcd|met5|532|3|0
GV|gcd|li1|met1|6636|110293|266027
GV|gcd|met1|met2|375|266027|194247
GV|gcd|met2|met3|0|194247|73114
GV|gcd|met3|met4|11|73114|12319
GV|gcd|met4|met5|0|12319|532
```

`hull_masked` drops 118,751 met1 region nodes on gcd — the mask
removes ~31% of met1's would-be nodes there.

picorv32 leg (974 s test, `--nocapture`): 27,787 `MA|`/`GN|`/`GV|`
lines captured to `runs/drt-met1-underuse/router-dump.txt` (+ full
log `router-dump-full.log`).

```
GN|picorv32|li1|3028567|6744|3669760
GN|picorv32|met1|9174748|6744|5242647
GN|picorv32|met2|8384363|6744|0
GN|picorv32|met3|2906774|4524|0
GN|picorv32|met4|1099764|313|0
GN|picorv32|met5|31870|79|0
GV|picorv32|li1|met1|180427|3028567|9174748
GV|picorv32|met1|met2|12415|9174748|8384363
GV|picorv32|met2|met3|0|8384363|2906774
GV|picorv32|met3|met4|730|2906774|1099764
GV|picorv32|met4|met5|8|1099764|31870
```

`hull_masked` drops 5,242,647 met1 region nodes on picorv32 — the
mask removes ~36% of met1's would-be offer (9.17M offered of
~14.4M unmasked-analogous), the largest single suppression of any
layer. met1–met2 strict via edges 12,415; met2–met3 = 0 (the named
grid-gap residual).

`MA|` fold (26,834 member pins): attach candidates are single-layer
— li1-only 25,943 pins, met1-only 549, met2-only 102, met3-only 3,
no candidates 237. Outcomes: attached_access 10,389,
attached_strict 6,762, attached_proj 188, empty 1,077,
not_attempted_pre_attach 8,418. Access attaches at li1/met1 pin
layers — corroborates that endpoints are not being pushed off
met1; the underuse is in the trunk, not the access stack.

### Construction answer (code + track data)

met1 **is** offered for through-routing by construction:
`graph.rs::net_region` bounds each guided net's XY by its guide
boxes and offers every guided layer plus `spare_above=1`; all 6,744
picorv32 guided nets carry met1 boxes (28,452 boxes). The binding
constraints are (a) guide-box XY confinement — oroute puts 19.7%
of its met1 outside the net's own met1 boxes, unreachable for us;
(b) `HullMask` — met1 masked inside every foreign cell hull,
removing the interior channel space oroute uses for 52.5% of its
met1; (c) via edges only at shared/relaxed crossings
(met1–met2 strict edges = 11,148 vs li1–met1 = 180,427 on
picorv32 under the pinned `spare_above=0` graph; the operative
router graph built with `spare_above=1` — the `GV|` dump above —
reports 12,415 met1–met2 / 730 met3–met4 / 8 met4–met5, both
counts correct for their respective `GraphOpts`).

## 3. L3 — cost-term audit (`maze.rs::edge_cost` ~2669–2791 + topology)

| term | formula | layer discrimination | met1 effect |
|---|---|---|---|
| wire `base` | `PREF_COST(1)` when `e.axis == pref_axis(dir)` else `OFF_AXIS_COST(2)`, **per track-index step** | **pitch-blind** — one step costs the same on every layer regardless of pitch | met1 pays 1/340 DBU⁻¹ pref vs met2 1/460, met3 1/680, met4 1/920, met5 1/3400 → **most expensive layer per µm** (~1.35× met2, ~2× met3, ~2.7× met4, ~10× met5); sky130 met1 preferred dir = horizontal, so vertical met1 moves pay OFF_AXIS=2 → ~2.7× met2's vertical per-µm |
| via `base` | `VIA_COST(4)` flat per adjacent-layer transition (strict `via_edges` + `relax` implied stubs) | none per-pair — li1→met1 costs the same as met4→met5 | each met1↔met2 hop must beat staying on met2; combined with the per-µm wire penalty, long trunks prefer met2+ |
| occupancy `hit_verdict` | `(OCC_PENALTY(8) + hist·HIST_STEP(8))·|foreign occupants|`; `None` (blocked) under hard mode | layer-blind formula; discriminates only through occupancy *distribution* | indirect — met1 channel cells near cells/pins accumulate foreign hits; not a systematic met1 tax |
| `res_hist.res_term` | `Σ res_hist[cell]` over the edge's committed cells (soft iters, `OccMode::Enabled`, pricing on) | layer-blind formula, density-driven | indirect — same congestion-history channel as occupancy |
| attach side (`attach_offer`/`try_pin_paint`/`access_vias`) | reuses `edge_cost`; `access_vias` confines via candidates on masked layers to pin rects/cover | masked-layer confinement hits met1 hardest (met1 is hull-masked + host-open only at own-pin hulls) | met1 access-via positions restricted inside foreign hulls — but DEF-side entry census shows ours *over*-uses met1 entry vs oroute, so access is not the binding constraint |
| graph topology (not `edge_cost`) | guide-box XY bounds per (net, layer), `HullMask` node drops, strict+relaxed via edges | **structural** | met1 nodes exist only inside met1 guide boxes; masked inside foreign hulls; transition surface met1–met2 = 11,148 strict edges vs li1–met1 = 180,427 |

OpenROAD comparison (published descriptions only — TritonRoute/
OpenROAD layer-cost structure): ORFS detailed routing prices wirelength
per unit length with per-layer weights and via costs per transition;
its cost is **per-µm**, not per-track-step, so fine-pitch layers are
not penalized for pitch. Our per-step pricing inverts that: the
finest-pitch layer (met1, 340 DBU) is the most expensive per µm.
This is a real cost-term asymmetry — whether it *binds* is the
C-cost arm's question (§4).

## 4. L4 — counterfactual probes

Guide surgery (no src change): `.guide` blocks rewritten by a
Python filter — G-strip deletes every ` met1` box line; G-boost
appends one `minx miny maxx maxy met1` box per net = union XY of
that net's existing boxes. Emit argv matches `generate_drt_ours.sh`
minus `--reference`/`--self-drc-tolerance`, with `--no-self-drc`:

```
grus-eda drt --tlef $PDK_TLEF --lef $PDK_LEF \
  --def <design>.placed.def --guide <variant>.guide \
  --out-def runs/drt-met1-underuse/<design>.<arm>.def --no-self-drc
```

### gcd (269 guided nets; baseline == committed DEF, `cmp`-verified)

| arm | routed | unrouted | total WL µm | met1 share | met2+ share |
|---|---|---|---|---|---|
| baseline  | 199 |  70 | 4,263 | 0.1462 | 0.8538 |
| G-strip   |  70 | 199 |   318 | 0.4905 | 0.5095 |
| G-boost   | 193 |  76 | 4,217 | 0.1558 | 0.8442 |

G-strip is catastrophic (+129 unrouted): met1 guide coverage is
load-bearing for routability — consistent with `track-supply`/
`structural` in the interpretation matrix. G-boost moves met1
share only +0.9 pp and *costs* 6 unrouted: widening met1 boxes
inside the existing XY footprint does not unlock through-routing —
the binding constraint is not box XY area.

### aes (9,039 guided nets; ours-side only — no committed routed DEF)

baseline emitted this run (see §0): WL 228,134 µm, met1 share
0.1056, unrouted 3,122.

| arm | routed | unrouted | total WL µm | met1 share | met2+ share |
|---|---|---|---|---|---|
| baseline  | 5,917 | 3,122 | 228,134 | 0.1056 | 0.8942 |
| G-strip   | 1,974 | 7,065 |  10,586 | 0.4903 | 0.5071 |
| G-boost   | 5,792 | 3,247 | 250,397 | 0.1235 | 0.8762 |
| C-cost    | (pending) | | | | |

G-strip catastrophic (+3,943 unrouted) — same load-bearing signal
as gcd/picorv32. G-boost +1.79 pp met1 share, +125 unrouted (+4.0%).

### picorv32 (6,744 guided nets)

| arm | routed | unrouted | total WL µm | met1 share | met2+ share |
|---|---|---|---|---|---|
| baseline (committed) | 4,930 | 1,814 | 179,656 | 0.0970 | 0.8910 |
| G-strip   | 1,766 | 4,978 |  10,273 | 0.4895 | ~0.51 |
| G-boost   | 4,666 | 2,078 | 240,244 | 0.1014 | ~0.898 |
| C-cost    | (not emitted — gcd already fails the unrouted conjunct; see §5) | | | | |

G-strip catastrophic (+3,164 unrouted): removing met1 guide boxes
leaves only li1+spare coverage and most nets cannot route — met1
guide coverage is load-bearing supply on all three designs.
G-boost +0.44 pp met1 share, +264 unrouted (+14.6%) — same
non-binding signal as gcd/aes.

### C-cost arm (temporary `maze.rs` patch — working tree only)

Patch (verbatim, `/tmp/ccost.patch` — 26 lines): `edge_cost` wire
branch gains `let mut base;` + after the PREF/OFF_AXIS select,
`if tech.strings.get("met1") == Some(tech.routing_layers[l].name) {
base /= 2; }` — met1 wire base PREF 1→0, OFF_AXIS 2→1. Applied to
the working tree only, `cargo build --release -p grus-eda`, arms
emitted, then `git checkout` + rebuild. Never staged.

| design | arm | routed | unrouted | total WL µm | met1 share | Δshare | Δunrouted |
|---|---|---|---|---|---|---|---|
| gcd  | baseline | 199 |  70 |  4,263 | 0.1462 | — | — |
| gcd  | C-cost   | 185 |  84 |  4,477 | 0.3105 | **+16.43 pp** | +14 (+20.0%) |
| aes  | baseline | 5,917 | 3,122 | 228,134 | 0.1056 | — | — |
| aes  | C-cost   | 5,766 | 3,273 | 230,700 | 0.2261 | **+12.06 pp** | +151 (+4.8%) |

The cost arm moves met1 share far past the +3 pp threshold on both
designs — the pitch-blind per-step pricing is a real, binding
cost-term asymmetry. Unrouted conjunct: per-design reading → gcd
+20.0% > +10% **fails**; pooled reading → (14+151)/(70+3,122) =
+5.2% ≤ +10% passes. Verdict computation (§5) records the reading
chosen **before** the metric is scored: per-design — "the design's
baseline unrouted" binds each probe design, and a +20% routability
breach on any design means the arm's share gain is not clean.
Under the pooled alternative cost-term would PASS and win
dominance (e ≈ 4.7 vs structural 2.13) — flagged for review, not
hidden.

## 5. Verdict computation

All legs landed (picorv32 C-cost deliberately not emitted — see
below; it cannot change the verdict under the recorded reading).

| class | metric | value | threshold | e | verdict |
|---|---|---|---|---|---|
| access-stack | `entry_deficit` (picorv32 common, pp) | **−20.32** (oroute 2/14,440 = 0.014% vs ours 2,936/14,440 = 20.34%; gcd corroborates −15.94) | ≥ +15.0 | −1.35 | FAIL |
| track-supply | `met1_supply_ratio` (picorv32) | **6.32** (843,423 µm track-line outside hulls, both axes ÷ 133,462 µm oroute met1 demand; guide-bounded variant 4.44) | < 1.5 AND tile-util ≥ 50% | 0.24 | FAIL — ratio alone fails; tile-util conjunct also fails (2/518 tiles ≥50%, 0.85% of oroute met1 WL inside them, max 0.5377) |
| cost-term | `met1_share_response` | response **+14.2 pp** pooled (gcd +16.43, aes +12.06) ≥ +3.0; unrouted conjunct per-design: gcd +20.0% > +10% → **FAIL** | ≥ +3.0 pp AND ≤ +10% unrouted | n/a (conjunct) | FAIL |
| structural | `met1_region_gap` (picorv32 oroute) | **0.6401** (85,435/133,462 µm outside offer; inside_hull 70,112 = 82% of gap; gcd corroborates 0.5717) | ≥ 0.30 | **2.134** | **PASS** |
| diffuse | — | — | — | — | not reached |

Reading recorded before scoring (decision.md is ambiguous on
whether the `met1_share_response` unrouted conjunct pools across
designs; the choice is documented here per the amendment rule,
before the metric is scored):
the `met1_share_response` unrouted conjunct binds **per design** —
"that arm's unrouted delta ≤ +10% of the design's baseline
unrouted" reads each probe design's arm-vs-baseline delta against
its own baseline; a +20% routability breach on gcd means the arm's
share gain is not clean there. Under the alternative pooled
reading ((14+151)/(70+3,122) = +5.2%) cost-term would PASS with
e ≈ 4.7 and win dominance over structural (2.13 ≥ 1.5× check:
4.7 ≥ 3.20 → cost-term would be the verdict). That alternative is
flagged for review in docs/results.md; the stricter per-design
reading is the verdict of record.

```
verdict: mechanism-named:structural
entry_deficit=-20.32pp (e=-1.35)  supply_ratio=6.32 (e=0.24)
share_response=+14.2pp pooled, unrouted conjunct FAIL per-design (e=n/a)
region_gap=0.6401 (e=2.134)  -> sole PASS -> mechanism-named
H_access:   DEF-side entry census shows ours enters met1 on 20.3%
            of common endpoints vs oroute 0.014% — ours is not
            access-starved; deficit is negative both designs.
            Router-side MA| dump corroborates: only 549/26,834 pins
            have any met1 attach candidate; underuse is trunk-side.
H_supply:   843k µm of met1 track-line outside cell hulls vs 133k
            µm oroute demand (ratio 6.3); oroute saturates only
            2/518 tiles — supply is abundant, not scarce.
H_cost:     cost arm moves met1 share +14pp pooled (pitch-blind
            per-step pricing is real) but breaks the +10% unrouted
            gate on gcd (+20%) — a contributor, not the mechanism.
H_struct:   64% of oroute's met1 wire-µm falls outside our graph's
            met1 offer, 82% of that inside placed-cell hulls —
            the hull mask removes ~36% of met1 region nodes
            (5.24M/9.17M on picorv32). Bounded site:
            hull_masked_layer in graph.rs.
H_diffuse:  n/a — structural passes alone.
```

Phase-B eligibility (decision.md §3): `mechanism-named:structural`
with a bounded site → Phase B runs: unmask met1 in
`hull_masked_layer` (li1 stays masked — its OBS/paint density is
the documented reason for the mask), version bump, re-emit, and
the pinned invariants (picorv32 unrouted ≤ 1,814; `lef_expressible`
residuals; antenna join; gcd control; determinism).

## 6. Phase-B arm — breached invariant, reverted to measurement-only

Phase-B candidate (smallest bounded site for `structural`): remove
`met1` from `hull_masked_layer` in `graph.rs` — met1 transit inside
foreign cell hulls is legal detailed routing (sky130_fd_sc_hd masters
carry no met1 OBS; foreign met1 pins remain `ObsPin` hard-blocks),
and the mask was suppressing ~36% of met1's region offer
(5.24M/9.17M nodes on picorv32, `GN|` dump). li1 stays masked — its
OBS/paint density is the documented reason for the mask. Version
bumped to 0.18.21 in the arm; both re-emitted with
`--no-self-drc`, census'd, then **reverted** per phase-b.md
("breached arm → revert to measurement-only").

| design | arm | routed | unrouted | total WL µm | met1 share |
|---|---|---|---|---|---|
| gcd  | baseline | 199 |  70 | 4,263 | 0.1462 |
| gcd  | hull-unmask | 196 |  73 | 3,816 | 0.2457 |
| picorv32 | baseline (committed) | 4,930 | 1,814 | 179,656 | 0.0970 |
| picorv32 | hull-unmask | 4,633 | **2,111** | 223,612 | 0.1754 |

The arm moves met1 share strongly in the predicted direction
(+9.9pp gcd, +7.8pp picorv32 — the mechanism is real and the site
is correct) **but** picorv32 unrouted rises 1,814 → 2,111 (+16.4%),
breaching the pre-registered `unrouted ≤ 1,814` invariant, and total
WL inflates +24% (rip-up churn: met1-through-hull commits collide
with pin access and each other). gcd's +3 unrouted is inside noise
but does not rescue the picorv32 breach. Per phase-b.md the arm is
reverted; the candidate is recorded as follow-up: a hull-interior
met1 *penalty* (legal but costly) or per-master paint refinement
may keep the share gain without the routability breach — untested.

No fix ships → `picorv32.drt.ours.reference.json` and the committed
`gcd.drt.ours.routed.def` are untouched (output is byte-identical
to pre-ticket state after revert).

## 7. Ran vs pending

- ran: L1 picorv32+gcd supply/demand tables (cmp-clean), L2 DEF-side
  + router dumps (picorv32 `router-dump.txt`, 27,787 lines), L3
  edge-cost audit, L4 all guide arms (gcd/aes/picorv32 G-strip +
  G-boost) + C-cost arms (gcd, aes — picorv32 skipped per §5),
  verdict (§5), Phase-B hull-unmask arm + revert (§6).
- pending at time of writing: docs updates (`results.md`,
  `e6-drt.md`, `status.md`), final `cargo test --profile verify` +
  clippy, commit.
