# drt-neg-attach-residual — Decision gate

Pre-registered before Phase-A numbers exist. Apply
**first-match-wins** to the `AR|` tables from Step 2. The gate
selects at most one mechanism; "no fix" is a first-class
outcome.

## Inputs (per posture, primary = picorv32 s4)

- Class counts: `retryable` / `structural` / `migrant` over the
  458-pin residual.
- Retryable sub-axes: `skip_dom` histogram, `offer_cls`
  histogram, `ext_hit`/`ext_moved`/`wall_cls` distributions,
  `n_prov`/`n_clean` trajectory summary.
- Sanity: `AR|` totals == `neg_attach_stub` cells; all records
  `hard == true`.

## Branches

- **D0 — anomaly stop.** `AR|` census missing, totals don't
  sum, any record not `hard`, or Phase-A legs moved any route
  literal → stop; the records are wrong, not the router. Fix
  the census; do not pick a branch on bad data.
- **D1 — measurement-only (named residual).** `structural +
  migrant >= retryable`, OR retryable is dominant but every
  retryable pin's mechanism is already exhausted (e.g. all
  `ext_moved` walls still refuse AND `offer_clean_miss == 0`
  for all — nothing left for any bounded mechanism to reach).
  Land the `AR|` census + docs naming the residual composition;
  no router change beyond Phase A. This is the expected honest
  outcome if the residual is dominated by tried-set/shape
  exhaustion or window migrants.
- **D2 — B1 bounded tree extension.** `retryable` dominant
  AND `offer_clean_miss > 0` is the dominant retryable
  sub-axis (clean offers on nodes the wave never reached).
  Ship model.md §6-B1: post-wave, pre-extraction bounded
  best-first extension toward each qualifying pin's clean-miss
  attach nodes, displacer-gated, `g.nodes.len()` pops/attempt
  budget. This is the branch the current aggregate already
  points at (`clean_miss` = 458/458) — Phase A must confirm it
  survives per-pin and isn't all migrant/structural.
- **D3 — B2 extension-input widening.** `retryable` dominant
  AND driven by `offer_foreign`/`blk_net` walls AND
  `ext_hit == false` for the dominant share (blocker owners
  that never entered any window's re-queue universe — walls
  that never got a rip-up chance). Ship model.md §6-B2:
  union the named subclass's blocker owners into the attach-side
  `ext` input; still ≤ 3 windows. Not a 4th window.
- **D4 — B3 deferred attach retry.** `retryable` dominant AND
  `skip_dom == foreign_gate_off` dominant AND the pins show
  prov-capable trajectories (`n_prov > 0` or soft-iter
  `n_refused > 0`). Ship model.md §6-B3: one deferred soft
  attach pass for the named subclass. Shape is fixed only this
  far — Phase A must name the class; if the named class can't
  be bounded, fall through to D1.
- **D5 — fallthrough.** Retryable dominant but no sub-axis
  reaches a D2/D3/D4 majority (e.g. three-way split) → D1
  measurement-only with the split named.

## Kill conditions (any Phase-B branch)

- `unrouted` net count increases on **any** measured posture
  vs its Step-0 baseline.
- Any `BothParties` leg moves a single pre-existing literal.
- Determinism fails (two separate-process digests differ).
- DRC findings or antenna metrics regress vs baseline DEFs.
- `route_ms` grows beyond the ticket's reporting tolerance —
  no hard bound pre-registered; a large regression (> ~10%
  on picorv32 s4) requires justification in results.md or
  reverts to D1.

On kill: revert the mechanism commit, keep Phase A, land
D1 with the kill evidence recorded.

## What Phase B may never do

- Touch `BothParties` behavior (no ungated mechanism).
- Add a 4th extension window or raise `ATTACH_EXT_MAX_WINDOWS`
  (w4 measured and reverted exactly this).
- Read census fields on the routing path (records stay
  observational; `route_digest` must not hash them).
- Ship more than one mechanism.
