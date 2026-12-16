# drt-met1-underuse — decision (pre-registered verdict gate)

This file is the authoritative verdict gate. It is written **before**
any Phase-A probe result is examined and must not be edited to fit
outcomes — amendments require a documented reason in `run-record.md`
recorded before the affected metric is computed.

## 1. Bottleneck classes and primary metrics

Each class has exactly one primary metric, a fixed PASS threshold,
and an effect size `e = metric / threshold` (for metrics where larger
is worse, `e = threshold / metric`). Metrics that cannot be computed
record `n/a` and the class cannot PASS on them.

| class | question | primary metric | definition | PASS threshold | effect size |
|---|---|---|---|---|---|
| `access-stack` | do endpoints fail or pay for met1 access and get pushed upward? | `entry_deficit` | oroute met1-entry share − ours met1-entry share, in **percentage points of routed-net endpoints**; "met1-entry" = the lowest routing layer carrying committed geometry within the pin's access window (DEF-side entry-layer census, both DEFs, common-net join where possible) | `entry_deficit ≥ +15.0 pp` | `e = deficit / 15.0` |
| `track-supply` | is effective met1 channel capacity scarce relative to demand? | `met1_supply_ratio` | effective met1 channel track-length (µm of track-line outside placed-cell hulls, both axes, die-level) ÷ oroute met1 wirelength demand (µm) | `ratio < 1.5` **AND** oroute met1 tile-utilization ≥ 50% (saturation corroboration — both required) | `e = 1.5 / ratio` |
| `cost-term` | does edge pricing systematically push length off met1? | `met1_share_response` | Δ met1 wirelength share of total routed wirelength (percentage points) under the strongest met1-favoring **cost** arm, pooled across probe designs (gcd + aes; picorv32 arm counts double-weight if run) | `response ≥ +3.0 pp` **AND** that arm's unrouted delta ≤ +10% of the design's baseline unrouted | `e = response / 3.0` |
| `structural` | is met1 not offered where needed by construction? | `met1_region_gap` | share of oroute met1 wire-µm falling outside our graph's met1 offer = outside guide met1 boxes **plus** inside placed-cell hulls (masked for foreign-pin nets) **plus** on track gaps; computed DEF-side against guide/track/hull data | `gap ≥ 30%` | `e = gap / 30.0` |
| `diffuse` | residual | — | fallback when no class passes or evidence is mixed | — | — |

### Class notes (fixed interpretations)

- **`entry_deficit`** uses the DEF-side census as primary because
  it is computable for both routers identically. The router-side
  attach-layer dump (`MA|` lines) is corroboration: if the DEF-side
  deficit is large but router-side shows met1 attach nodes are
  common (i.e., the deficit is a downstream choice, not an access
  failure), `access-stack` still evaluates on the primary metric —
  the deficit *is* the symptom the class claims. The attach dump
  decides *mechanism within* the class for the Phase-B site, not
  the verdict.
- **`met1_supply_ratio`** units: one µm of track-line hosts ≤ 1 µm of
  wire (collinear disjoint spans share a line; perpendicular
  clearance is second-order and recorded as a caveat). A ratio
  < 1.5 means oroute's met1 usage consumes over two-thirds of all
  channel track-line — genuinely scarce. The utilization conjunct
  prevents a "scarce but oroute doesn't use it" misfire.
- **`met1_share_response`** uses the *cost* arm only (temporary
  `edge_cost` patch), not guide-boost — guide-boost measures
  availability (structural territory) and is reported alongside as
  the discrimination control. If the cost arm is not run (strict
  constraint reading), `cost-term` cannot PASS and the verdict
  records why.
- **`met1_region_gap`** approximates "our graph's offer" as
  guide-met1-boxes ∩ track coverage − cell-hull interior. The
  own-pin-host exception (met1 open inside hulls hosting the net's
  own pins) makes the mask *less* restrictive than the raw hull —
  the approximation overstates the gap slightly — the true gap
  is ≤ the approximated one, so a PASS is the fragile direction
  (the true gap could fall below threshold) and a FAIL is the
  robust one. In practice the PASS survived a common-net-set
  recomputation (0.647 ≥ 0.30) and the Phase-B hull-unmask arm
  confirmed the mechanism empirically — recorded, not assumed.
- **`diffuse`** is the verdict when zero classes PASS, or when ≥2
  PASS and no effect-size dominance (below).

## 2. Verdict rule

- Exactly one class PASS → `mechanism-named:<class>`.
- ≥2 classes PASS → the class with the largest effect size wins iff
  its `e` ≥ 1.5× the runner-up's; otherwise `diffuse`.
- 0 classes PASS → `diffuse`.
- Any required metric `n/a` → that class cannot PASS; if the missing
  metric belonged to the would-be winner, verdict is `diffuse`
  with the gap named.

Verdict line format (run-record + results.md):
`verdict: mechanism-named:<class>` or `verdict: diffuse`, followed
by the five metric values, effect sizes, and one hypothesis line
each (`H_access`, `H_supply`, `H_cost`, `H_struct`, `H_diffuse`)
with the evidence pointer.

## 3. Phase-B eligibility

Phase B is considered **only** on `mechanism-named:<class>` where a
bounded fix site exists for that class (see `phase-b.md`). On
`diffuse`, or on `mechanism-named` with no bounded site, the ticket
lands measurement-only: the legs, tables, audit, and verdict.

## 4. Pre-registered interpretation matrix (probes → classes)

The counterfactual arms discriminate *which* mechanism binds when
multiple metrics are near threshold. Recorded here so outcomes are
not rationalized after the fact:

| observation | reads as |
|---|---|
| guide-boost moves met1 share ≫ cost-arm | availability binds → `structural` flavor |
| cost-arm moves met1 share ≥ +3pp, boost ≪ | price binds → `cost-term` |
| guide-strip spikes unrouted | met1 is load-bearing supply → `track-supply`/`structural` |
| neither arm moves share materially | supply/occupancy/hull binds → `track-supply` or `diffuse` |
| DEF-side entry deficit large, router attach census shows met1 attaches common | downstream choice, not access failure → weighs against `access-stack` |

## 5. Invariants Phase B must preserve (pre-registered)

- picorv32 default posture `unrouted ≤ 1,814`; `lef_expressible`
  findings ≤ pinned residuals.
- Antenna join exact (`antenna_decompose` unchanged-set equality).
- gcd control green (byte-identity / literal asserts unchanged or
  updated only with prove-red).
- Determinism: probe DEFs cmp-clean across repeat emits where the
  tool permits.
- Version bump in the same commit iff emitted output changes;
  `picorv32.drt.ours.reference.json` regenerated by
  `check_drt_ours.sh` only if a fix ships.
- `cargo test --workspace --profile verify` and
  `cargo clippy --workspace --all-targets -- -D warnings` green.
