# drt-router-quality-scoping: where does the router-quality gap live?

Three completed arcs left one shared root: **our detailed
router's quality vs OpenROAD's**. Two measured symptoms, one
suspected cause:

- **Geometric floor** (`drt-jpeg-residual-census`, picorv32
  census): 63–77% of failed-pin wall mass is `pocket_geometric`
  / `geom_*` — immovable `Obs` and geometry the rip-up machinery
  cannot touch. Negotiation is exhausted; further unrouted
  reduction needs better *routing itself*.
- **Antenna tail** (`drt-antenna-attrib`, verdict `diffuse`):
  ours violates on *shorter* wire per violating pin than
  OpenROAD but with **98.7% of wire on met2+ vs oroute's 62.4%**,
  and **23.6% of violated cells sit off-guide** vs 0.0%.

This ticket is a **measurement-only scoping**: decompose the
router-quality gap into named mechanism classes so the next
fix ticket has a target. No `crates/` routing change.

## Phase A — decomposition (required)

All legs on the committed pair `picorv32.placed.def` →
`picorv32.routed.def` (OpenROAD) vs `picorv32.drt.ours.routed.def`
(ours, v0.18.20 default posture). Smaller designs (gcd, aes) as
controls where legs are cheap.

1. **Per-layer wire census.** For each routed DEF: total wire
   length per layer, via count per cut layer, and the
   met2+-share of *violating* vs *non-violating* nets
   (extend `antenna_decompose.py` or a sibling script — reuse
   its integrity gates). Questions: does ours systematically
   push length onto upper layers? Is the off-guide 23.6%
   concentrated on specific layers?
2. **Detour/quality census.** Per-net actual routed length vs a
   lower bound (Manhattan or HPWL on the same pin set) for both
   DEFs: distribution of detour ratio, top-decile share. Does
   ours take systematically longer paths (rip-up churn
   artifacts) or shorter-but-wrong-layer paths?
3. **Rip-up/iteration census.** From the existing
   `picorv32.drt.ours.reference.json` route log + rerun legs if
   needed: how many nets needed rip-up iterations, final-pass
   vs negotiated-pass wirelength delta, and whether late-pass
   wires concentrate on upper layers (a plausible antenna-tail
   mechanism: negotiation pushes survivors onto met3+).
4. **Geometric-floor spot check.** For the top `pocket_geometric`
   walls in the picorv32 census: sample ~20 and classify whether
   the blocking `Obs` is (a) genuinely immovable (macro/blockage)
   or (b) another net's wire that a *better first-pass route*
   would have avoided. This distinguishes "floor is real" from
   "floor is self-inflicted by early routing choices".
5. **Verdict gate** (pre-register before examining tables): name
   the dominant gap class —
   `layer-allocation` (upper-layer overuse is the main
   differentiator), `detour-quality` (ours routes longer/worse
   paths), `ripup-churn` (late negotiation degrades wire
   quality), `floor-is-real` (sample shows walls are truly
   immovable), or `diffuse`. If diffuse, record the decomposition
   as the named residual.

## Phase B — bounded fix (conditional)

Only if Phase A names a dominant class AND a bounded fix exists
in scope. Candidate directions (evaluate, don't assume): a
layer-usage cost term in the maze router, guide-layer
penalty for off-guide wires, or rip-up ordering change. Same
constraints as prior DRT tickets: default-posture non-regression
(unrouted ≤ 1,814 picorv32, findings ≤ pinned residuals), gcd
control, determinism `cmp`-clean, version bump iff output
changes. If no bounded fix qualifies: measurement-only.

## Measurement

- Primary: per-layer wire/via tables, detour-ratio
distributions, rip-up pass deltas, floor spot-check sample —
all committed under `kurena/tasks/drt-router-quality-scoping/design/`
or summarized in `docs/results.md`.
- Legs: DEF parsing + scripts (~minutes); optional picorv32
  default emit re-run (~12 min detached) only if Phase B needs
  fresh routed output.

## Hard constraints

- OpenROAD BSD-3 — source readable for understanding, not copied.
- Measurement-only unless Phase B ships; no `crates/` change
  otherwise.
- `cargo test --workspace --profile verify` + clippy green.
- Public-repo rule: no closed-run scale citations.

## Files

- `tests/designs/antenna_decompose.py`, `drc_posture_diff.py`,
  `recount_unrouted.py` (reuse/extend)
- `tests/designs/picorv32/picorv32.{placed,routed,drt.ours.routed}.def`,
  `picorv32.drt.ours.reference.json`, `picorv32.drt.reference.json`
- `crates/grus-eda-core/src/drt/` (Phase B only)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `kurena/tasks/drt-router-quality-scoping/design/`
