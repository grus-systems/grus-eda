# drt-met1-hull-penalty: hull-interior met1 as costly-but-legal

`drt-met1-underuse` (merged) named the mechanism:
`mechanism-named:structural` — 64% of OpenROAD's met1
wirelength falls outside our graph's offer, 82% of that inside
placed-cell hulls masked by `hull_masked_layer` (sky130_fd_sc_hd
carries no met1 OBS, so met1 transit inside foreign hulls is
legal; foreign met1 pins stay `ObsPin` hard-blocks). The
full-unmask Phase-B arm proved the mechanism (met1 share
0.097→0.175 picorv32) but breached `unrouted ≤ 1,814`
(→2,111, +16.4%) via rip-up churn — hull-interior commits
collide with pin access.

This ticket tests the named follow-up: **hull-interior met1 as
a penalty, not a mask** — legal but expensive, so the router
uses it only when nothing cheaper exists. Hypothesis: retains
the share gain direction while keeping (or improving)
routability, because through-hull met1 becomes a last-resort
escape rather than a first-class competitor that collides.

## Phase A — implementation + arm sweep (required)

1. **Bounded site.** Candidate: keep met1 nodes inside foreign
   hulls in the graph (revert the mask for met1 only — li1
   stays masked) and add a per-edge penalty in `edge_cost`
   (or the occupancy/pricing path) keyed on "met1 edge whose
   cells lie inside a foreign cell hull". Reuse the existing
   hull/cell-occupancy data; do not build a parallel structure.
   If the mask is load-bearing for graph size/perf, an
   equivalent GraphOpts-gated variant is acceptable — record
   the choice.
2. **Penalty sweep.** At least 3 magnitudes (e.g. base-cost
   multiplier ~2×, ~4×, ~8× on the hull-interior surcharge, or
   the natural parameterization the site suggests) on **gcd +
   aes + picorv32** default posture, `--no-self-drc` probe
   emits. Record per arm: routed/unrouted, total WL, met1 share,
   met2+ share, antenna-violating-net count (cheap DEF-side
   re-check via `antenna_decompose.py` or `drc::antenna`).
3. **Pre-registered ship gate** (fix in design doc before
   arms): an arm ships iff on picorv32 **all** hold —
   unrouted ≤ 1,814 (target: ≤ baseline, i.e. penalty must not
   cost routability), met2+ WL share measurably below 0.891
   (pre-register the minimum delta, e.g. ≥ 2pp), antenna
   violating nets ≤ 119, `lef_expressible` findings ≤ pinned
   residuals; gcd unrouted ≤ 70 and findings unchanged; every
   emitted DEF `cmp`-deterministic across two runs.
4. **Verdict**: `shipped` (one arm passes all gates → Phase B
   below), `penalty-insufficient` (share gain but unroutability
   still breached at all magnitudes), or `penalty-futile`
   (no meaningful share movement at any magnitude).

## Phase B — ship path (conditional on `shipped`)

- Keep the winning arm's penalty as the default posture (not a
  flag, unless the site makes a flag cleaner — record choice).
- Regenerate `picorv32.drt.ours.routed.def` + reference JSON via
  `generate_drt_ours.sh` (detached ~12 min leg) and run
  `check_drt_ours.sh` verify lanes; update goldens with
  prove-red.
- Version bump in the same commit as the functional change.
- `docs/results.md` entry with arm table + shipped numbers;
  `docs/e6-drt.md`/`docs/status.md` updated.

If no arm passes: measurement-only — arm table + verdict in
`docs/results.md`, `e6-drt.md` follow-up note updated ("hull
penalty also breaches / futile"), no `crates/` src diff, no
version bump, committed DEFs untouched.

## Hard constraints

- OpenROAD BSD-3 readable-not-copied; OpenSTA GPL untouched.
- li1 mask stays (its OBS/paint density is the documented
  reason); only met1 hull-interior handling changes.
- `cargo test --workspace --profile verify` + clippy green.
- Public-repo rule: no closed-run scale citations.

## Files

- `crates/grus-eda-core/src/drt/{graph,maze}.rs` (the arm)
- `crates/grus-eda-core/tests/drt.rs` (dump legs if needed)
- `tests/designs/{met1_underuse_census,route_quality_census,antenna_decompose}.py` (measurement reuse)
- `tests/designs/{picorv32,gcd,aes}/` committed DEFs + reference JSONs (ship path only)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `kurena/tasks/drt-met1-hull-penalty/design/`
