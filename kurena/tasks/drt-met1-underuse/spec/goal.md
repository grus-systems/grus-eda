# drt-met1-underuse: why does the router avoid met1?

`drt-router-quality-scoping` (merged, verdict
`mechanism-named:layer-allocation`) isolated the routing-quality
gap: on the common 4,930-net routed set, ours puts **89.1%** of
wirelength on met2+ vs OpenROAD's **57.0%** (+32pp). The layer
census shows the asymmetry is met1: ours routes only
**17.4k µm on met1** vs OpenROAD's **133.5k µm** — we push
length onto met2/met3 (and met5) that OpenROAD keeps on met1.
This drives both named residuals: the antenna tail (ours'
violators carry met2+ share 0.974) and part of the geometric
floor (upper-layer congestion walls).

Phase B already showed a blunt `edge_cost` layer-bias moves the
metric but costs +12/+11 unrouted nets — the gate breach means
"prefer met1" is not free; something structural makes met1
expensive or unreachable in our router.

This ticket attributes **why** before fixing: Phase A names the
met1 bottleneck; Phase B ships one bounded fix only if the
mechanism is named and a fix stays inside the unrouted gate.

## Phase A — attribution (required first)

All legs on picorv32 default posture (committed DEFs +
`route_quality_census.py`/`floor_spotcheck.py` reuse; fresh
emit ~12 min detached only if instrumentation needs it).

1. **Met1 supply vs demand.** From the tech/track data and the
   routed DEF: how much met1 track capacity exists inside the
   core, how much is consumed by pin-access stubs vs long
   routes, and where met1 capacity is saturated. Compare with
   oroute's met1 occupancy on the same DEF regions.
2. **Access-stack cost.** Our pin access requires the
   li1→mcon→met1→via stack (`graph.rs` access code). Measure:
   (a) what fraction of net endpoints fail or get expensive
   met1 access and get pushed upward instead; (b) whether met1
   routing is restricted to short stubs by construction
   (e.g., met1 treated as access-only layer, tracks not
   offered for through-routing); (c) via-cost asymmetry —
   mcon/via counts ours 29,674 vs oroute 60,028 suggests we
   use *fewer* vias overall; check whether met1↔met2 via
   penalty or direction (met1 horizontal-only) makes met1
   paths lose to met2 detours.
3. **Cost-term audit.** Read `maze.rs`/`graph.rs` `edge_cost`:
   enumerate every term that discriminates by layer
   (congestion history, guide layer preference, layer-change
   penalty, wirelength vs via trade). Identify which terms
   systematically disfavor met1 relative to OpenROAD's known
   layer-cost structure (published descriptions only —
   OpenROAD source is BSD-3 readable but not copied).
4. **Counterfactual probe (bounded).** One or two cheap
   instrumentation legs: met1-cost-zeroed or met1-bias
   strengthened variants on a *small* design (gcd/aes) plus a
   picorv32 sampled-net probe if feasible — measure met1 WL
   share movement vs unrouted delta. This separates "cost
   term too strong" from "structural unavailability".
5. **Verdict gate** (pre-register): name the bottleneck class —
   `access-stack` (met1 unreachable/expensive at pins),
   `track-supply` (met1 capacity saturated or undersupplied),
   `cost-term` (edge_cost systematically prices met1 out),
   `structural` (met1 not offered for the relevant routes by
   construction), or `diffuse`.

## Phase B — bounded fix (conditional)

Only on `mechanism-named` with a bounded fix that keeps
picorv32 unrouted ≤ 1,814 and findings ≤ pinned residuals.
Candidates (evaluate, don't assume): met1 through-route
enablement, access-stack cost rebalance, guide-layer
preference fix, per-layer congestion pricing. Constraints:
default-posture non-regression, gcd control, antenna join
exactness, determinism `cmp`-clean, version bump iff output
changes. If Phase B arms breach gates like last time: record
arm results and land measurement-only.

## Measurement

- Primary: met1 supply/demand table, access-failure census,
  cost-term list with per-term layer discrimination, counter-
  factual probe numbers — committed under the task design dir
  + `docs/results.md` entry.
- Legs: mostly analysis + small-design probes; picorv32 emit
  (~12 min) only if a Phase-B candidate needs fresh output.

## Hard constraints

- OpenROAD BSD-3 readable-not-copied; OpenSTA GPL untouched.
- No `crates/` src change unless Phase B ships.
- `cargo test --workspace --profile verify` + clippy green.
- Public-repo rule: no closed-run scale citations.

## Files

- `tests/designs/route_quality_census.py`, `floor_spotcheck.py`,
  `antenna_decompose.py` (reuse/extend)
- `tests/designs/{picorv32,gcd,aes}/` committed DEFs + reference
  JSONs
- `crates/grus-eda-core/src/drt/{maze,graph,tracks,access}.rs`
  (Phase B only)
- `crates/grus-eda-core/tests/drt.rs` (`#[ignore]`d dumps
  precedent exists)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `kurena/tasks/drt-met1-underuse/design/`
