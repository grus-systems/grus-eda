# decision — Phase-B gate, fix constraints, non-regression matrix

Phase B is conditional and its shape is chosen from Phase-A
evidence — this doc fixes the **gate**, the **constraints**,
and the **measurement matrix**, not the implementation.

## Gate (pre-registered)

Phase B ships only if ALL hold:

1. **Mechanism-attributable** on aes: a named mechanism with
   measurable footprint in the diff (analysis.md §hypothesis
   mapping). "Diffie"/"drift" with no concentration →
   measurement-only landing, named residual.
2. **Bounded fix exists** that plausibly removes or reduces
   that footprint — one change, reviewable in a single
   commit-scale diff, in `crates/grus-eda-core/src/drt/*`
   and/or `crates/grus-eda/src/*` (spec Files).
3. **Non-regression matrix passable** within the leg budget
   below — if the only fix that helps aes necessarily
   regresses picorv32/gcd posture numbers, the honest landing
   is the named residual + measurement, not a forced fix.

## Candidate fix shapes (selection rule, not a commitment)

Choose the shape that targets the named mechanism's
footprint; prefer displacer-gated changes (smallest
blast radius). Illustrative shapes — Phase A picks:

- **Window-scoped guard / owner narrowing** — if
  `ext_window`-tagged findings dominate: constrain which
  owners re-queue on a window fire, or add a local
  spacing/commit check inside the window's soft iterations.
  Bounded version = narrower owner set or a cheap local
  check at commit; an antenna/DRC model inside the maze is
  NOT bounded — reject that shape.
- **Posture knob** — if the mechanism is inherent to
  displacer churn but a narrower variant avoids it (e.g.
  fewer windows, different `soft_iters`, res-hist exempt
  class): expose as opt-in flag/preset variant, not a
  default change.
- **Cost-term tweak** — if res-hist step-4 layer/via drift
  is the mechanism: adjust the res-hist surcharge or
  congestion-memory update on soft iterations only.
- **Antenna-aware detour cost** — only if Phase A ties
  antenna deltas to a specific, cheaply-computable route
  feature (e.g. layer-run length feeding a pin type); the
  router has no antenna model today, so anything beyond a
  simple length/layer penalty is out of bounds.

Explicitly out of scope for Phase B: re-tuning
`ATTACH_EXT_MAX_WINDOWS`/`SOFT_ITERS` globally (w3/w4/w4p1b
already measured that frontier), changing BothParties
behavior unless Phase A *proves* the mechanism is
posture-independent (then justify in the entry), any jpeg
re-route.

## Non-regression matrix (if Phase B ships)

| check | how | pass criterion |
|---|---|---|
| BothParties byte-identical | displacer-gated fix ⇒ existing pinned `route_digest`/`*_DEF_XXH3` tests green; if fix touches shared code, `gcd.default` leg DEF `cmp`/`sha256` vs committed `gcd.drt.ours.routed.def` (`ec48baaf…` pin, `test_e2e_ours_def_deterministic_gcd`) + picorv32 default leg record | byte-identical DEFs; any shared-code change must show identical digests, not "close" |
| unrouted nets non-increasing | every measured posture post-fix vs its pre-fix/eval baseline | `unrouted=` nets ≤ baseline on aes.s4, picorv32.s4, gcd.s4 (and any other posture measured) |
| picorv32/gcd posture numbers | pinned literals in `tests/drt.rs` s4 probe legs + fresh legs per legs.md §Phase-B | unrouted nets/pins non-increasing; s4 DRC gain preserved (DRC on emitted DEFs vs eval pair — picorv32 must not lose its improvement) |
| aes s4 target | re-run probe leg + DRC diff vs eval s4 | new-finding count and/or antenna violations move in the intended direction; unrouted non-increasing |
| determinism | 2 processes per changed posture → identical `route_digest` + DEF sha256 | acceptance item |
| suite | `cargo test --workspace --profile verify` + `cargo clippy --workspace -- -D warnings` | green |

"Non-regressed" for pinned literals means the numbers may
only stay flat or improve; if a fix legitimately changes an
s4 route for the better, literals re-pin **downward** with
the extract cited — never upward without a named reason.

## Docs to update (Phase A always; Phase B additionally)

- `docs/results.md` — dated entries: Phase-A attribution
  (diff tables, tag counts, verdict, jpeg cost statement)
  and, if shipped, the Phase-B fix entry with the full
  non-regression matrix actuals. Quotes come from committed
  extracts verbatim.
- `docs/e6-drc.md` — DRC residual section: the s4-posture
  regression attribution + residual (or fix pointer).
- `docs/e6-negotiation.md` — mechanism doc: which
  negotiation mechanism owns the footprint (or the diffuse
  residual).
- `docs/status.md` — E6 row known-gaps line + Last-updated.
- `Cargo.toml` — `[workspace.package] version` patch bump in
  the SAME commit as any functional Phase-B change; none for
  measurement-only.

## Landing shapes

- **Mechanism found + fix ships**: commits per steps.md;
  version patch bump; results.md carries both entries.
- **Mechanism found, no bounded fix**: measurement-only +
  named residual stating the mechanism and why no bounded
  fix exists (precedent: `drt-blocker-ext-w4` revert,
  `drt-neg-wave-postb1`).
- **Diffuse**: measurement-only + named residual "s4
  route-quality drift on large designs — no attributable
  mechanism at this granularity"; the per-tag tables in
  results.md are the evidence against re-litigation.

## Files

- `docs/results.md`, `docs/e6-drc.md`,
  `docs/e6-negotiation.md`, `docs/status.md`
- `Cargo.toml` — only with a Phase-B functional change
- `crates/grus-eda-core/src/drt/*`,
  `crates/grus-eda/src/*` — Phase B only
- `crates/grus-eda-core/tests/drt.rs` — pins/legs per
  legs.md
