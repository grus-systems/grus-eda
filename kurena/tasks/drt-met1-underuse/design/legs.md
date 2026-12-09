# drt-met1-underuse — legs

Four Phase-A legs. L3 is pure code reading; L1/L2/L4 are measured.
All measured numbers land in `run-record.md` with tool + command +
sha provenance. Planning peeks cited in `overview.md` are
non-authoritative — every table here is re-derived by the committed
script.

## L1 — met1 supply/demand table (`met1_underuse_census.py`)

**Supply side** (per routing layer, per axis, die-level):

1. Track capacity: parse `TRACKS` statements from the placed DEF
   (both designs' `.placed.def`) → per-layer per-axis track count +
   pitch. Reuse `route_quality_census`'s DEF parsing; add a
   `TRACKS` parser (~40 lines) matching `tracks.rs` semantics
   (X/Y, DO count, STEP).
2. Effective channel track-length: placed-cell hull rects = LEF
   `SIZE` per macro × placement `orient` (new ~30-line `SIZE`
   parser; reuse the census's `orient_rect` transform logic).
   Cells sharing a row y-interval are grouped once: for each
   horizontal track line (y = const), free x-length = die width −
   union of hull x-intervals covering that y; for each vertical
   track line, interval-stab cells by x then union y-intervals.
   Complexity O(cells + tracks) via row-band grouping — picorv32
   has ~10k cells / ~1.4k tracks per axis, seconds.
   Report per layer: `track_len_x` (vertical-track lines' free
   y-length... naming: capacity for movement along axis A rides
   the perpendicular track family — record both raw sums and the
   axis-mapped view `cap[horiz]`/`cap[vert]` per layer).
3. Guide-box-bounded supply: repeat the free-length computation
   restricted to guide-box XYs per layer (met1 boxes specifically)
   — the *offered* supply, since region nodes exist only inside
   guide boxes. This is the number `met1_supply_ratio`'s numerator
   uses (offer-bounded, not die-bounded — conservative).

**Demand side:**

4. Routed wirelength per layer for ours + oroute DEFs, split
   access-stub vs through-route: segment length < 2,000 DBU **or**
   midpoint inside a pin-access rect (LEF pin PORT + placement —
   reuse `pin_points`/`access` machinery from the census) → stub;
   else through. Report both classifications separately so the
   split rule is auditable.
5. Tile saturation map: die → fixed tiles (GCell grid if present
   in placed.def `GCELLGRID`, else 20 µm); per tile per layer:
   wire-µm ours vs oroute + channel supply → utilization. Name the
   top-10 met1-saturation tiles and whether oroute's met1 clusters
   there.

**Outputs:** `met1-supply-demand.{json,md}` + `met1-tiles.{json,md}`
under `runs/drt-met1-underuse/`; deterministic, run ×2 cmp-clean.

## L2 — access-stack census (two instruments)

**Router-side (test dump, `#[ignore]`d, `crates/grus-eda-core/tests/drt.rs`):**

New test(s) reusing `leg_for` shared legs — **one cargo invocation**
so the picorv32 route is paid once:

- `MA|net|pin|kind|layer|outcome` — per member-pin attach record:
  `AttachElemKind` (Strict/Proj/Access), attach node's layer,
  route outcome. Answers: on which layer does each endpoint's
  committed access sit, and how often does access fall back above
  met1?
- `GN|layer|nodes_total|nets_with_layer` — graph census folded
  from `build_route_graphs_ext`: total region nodes per layer and
  per-net met1 presence (offer side measured exactly, not
  approximated — feeds `structural` corroboration).
- `GV|pair|strict_via_edges|nodes_upper|nodes_lower` — strict
  via-edge census per adjacent pair (the transition-surface
  density; picorv32 pins already exist in `docs/e6-drt.md` §6 —
  this re-derives them per-net-normalized).

Designs: gcd (fast) + picorv32 default posture. aes optional if
runtime allows.

**DEF-side (in `met1_underuse_census.py`):**

- Entry-layer census: for each routed-net endpoint (component +
  IO pins resolved to points via `pin_points`), find the lowest
  routing layer with committed wire/via geometry within access
  radius R = 3 µm → entry-layer histogram, ours vs oroute, on the
  common-net join where net names align (ours' DEF net names ==
  oroute's? verify — if not, join on pin coordinates; record the
  join key used).
- met1 stub census: per-net met1 segment count/length distribution
  (the peek's table, made authoritative) + fraction of nets whose
  met1 usage is stub-only (<2µm segments) vs containing ≥1
  through-segment.

**Construction answer (code + track data, no assumption):**
met1 **is** offered for through-routing — every guided net's region
includes met1 wherever met1 guide boxes exist (all 6,744 nets),
bounded to box XYs, hull-masked inside foreign cell hulls
(channel + own-pin-host interior exempt), via edges only at
shared/relaxed crossings. It is *not* access-only by construction;
it *is* channel-confined and guide-box-confined. The `GN|`/`GV|`
dumps quantify the offer exactly.

## L3 — cost-term audit (code reading → table)

Enumerate every term in `maze.rs::edge_cost` (~2669–2791) plus the
topology terms that price reachability, in a table:

| term | formula | layer discrimination | met1 effect |
|---|---|---|---|
| wire `base` | `PREF_COST(1)`/`OFF_AXIS_COST(2)` per track step | **pitch-blind** — same price per step regardless of layer pitch | met1 pays 1/340 per DBU vs met5 1/3400 → **most expensive per µm** (~10× met5, ~1.35× met2, ~2× met3) |
| via `base` | `VIA_COST(4)` flat per adjacent-layer transition | none per-pair | each met1↔met2 hop competes with staying on met2; met1's horizontal-pref makes vertical met1 moves cost OFF_AXIS=2 |
| occupancy `hit_verdict` | `(OCC_PENALTY(8) + hist·HIST_STEP(8))·|foreign nets|` | layer-blind formula; discriminates through occupancy *distribution* | met1 channel congestion vs met2+ open area — quantify via L1 tile map + per-layer foreign-hit census if cheap |
| `res_hist.res_term` | per-cell congestion history | layer-blind formula | same — density-driven |
| attach side (`attach_offer`/`try_pin_paint`/`access_vias`) | reuses `edge_cost` terms; `access_vias` confines via candidates on masked layers to pin rects/cover | masked-layer confinement hits met1 hardest | met1 access-via positions restricted inside foreign hulls |
| graph topology (not edge_cost) | guide-box XY bounds, hull mask, strict+relaxed via edges | structural | met1 nodes only inside met1 boxes; met1 masked in foreign hulls; met1–met2 strict edges = 11,148 vs li1–met1 = 180,427 |

Compare against OpenROAD's *published* cost structure (TritonRoute/
OpenROAD descriptions — per-unit-length wire costs with layer
preferences; **no source reading or copying** per AGENTS.md §3 —
BSD-3 readable but not copied; use published descriptions only).

Deliverable: the audit table verbatim in `run-record.md`,
summarized in `docs/e6-drt.md`; each row names whether it
systematically taxes met1 (yes/no/indirect).

## L4 — counterfactual probes (arms; details in probes.md)

| arm | instrument | designs | measures |
|---|---|---|---|
| G-strip | guide surgery: delete met1 boxes | gcd, aes, picorv32 | unrouted delta + met2+ WL delta — is met1 load-bearing? |
| G-boost | guide surgery: add per-net met1 box over union of guide XY | gcd, aes (+picorv32 if feasible) | availability response — met1 WL share movement |
| C-cost | temporary `maze.rs` `edge_cost` patch: met1 wire-edge subsidy (e.g., met1 base ×0.5 or flat −k), **reverted, never committed** | gcd, aes (+picorv32 optional) | **the `cost-term` primary metric** — `met1_share_response` |

Probe DEFs/logs → `runs/drt-met1-underuse/`; census each with
`met1_underuse_census.py --single-def` mode (existing precedent)
for the layer-share + unrouted table.

**picorv32 sampled-net probe:** if feasible within runtime budget,
run the single most informative arm (chosen after gcd/aes results
— typically C-cost or G-boost) as a full-posture emit (~12 min
detached) and census the full DEF; deterministic net-sample
subset only for the segment-shape table if runtime forces it.
Never fabricate; record pending + repro command if skipped.

## Verdict computation

After all legs: compute the five `decision.md` §1 metrics, apply
the §2 rule, emit the verdict line + hypothesis lines into
`run-record.md` and `docs/results.md`.
