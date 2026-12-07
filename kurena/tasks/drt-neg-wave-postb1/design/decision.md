# drt-neg-wave-postb1 — Decision gate

Pre-registered before Phase-A numbers exist. Apply
**first-match-wins** to the `NW|` tables from Step 2 (primary
posture = picorv32 s4; gcd s4 is the cheap control). The gate
selects at most one mechanism; "no fix" is a first-class
outcome.

## Inputs (per posture, primary = picorv32 s4)

- Class counts: `ripupable` / `window_exhausted` /
  `pocket_geometric` / `unattributed` over the `neg_wave*`
  population (and the `neg_wave`-only slice).
- Sub-axes: `NW| ripup src` (wall-read supply — `pinwall`
  expected 0 per coverage theorem 2), `NW| wex cov`
  (ext/surv/att_only/multi), `NW| wex w4cov`/`w4uncov`,
  `NW| ext`/`surv`/`att`/`miss` coverage, `NW| walls`
  `WallClass` multiset, `NW| att` attempt-status histogram.
- **w4 census**: `NW| w4 attach / wave / owners` —
  the exact would-be window-4 input (nonzero `owners` ⇒ `= 4`
  fires on that posture).
- Pre-B1 vs post-B1 comparison (results.md table): which
  `WX|` buckets grew, which mechanism inputs cover them.
- Sanity: `NW|` totals == `neg_wave*` class counts;
  `missing == 0`; all records `PreAttachFailure` on the
  final hard iter.

## The w4/K5 question (answered here, before any branch)

"Would a 4th extension window pass K5 on the new tree?"

- **Would it fire?** — answered exactly by `NW| w4 owners`:
  `0` on both displacer postures ⇒ vacuous, `= 3` stays, K5
  moot (recorded as the explicit answer). `> 0` ⇒ it would
  fire; K5 can only be answered by the `= 4` measurement —
  which is branch D2 itself. There is no cheaper instrument:
  the marginal-gain-per-route-ms clause needs real legs.
- **Would it be expected to pass?** — Phase-A evidence:
  `surviving_walls` `standing` grew 34 → 89 and
  `window_new` 54 → 62 post-B1 (more walls formed/stood
  during the episode), while per-window owner counts shrank
  (3,169 → 3,056 total owner entries). The `w4` input size
  vs the pre-B1 w4 fire (939 owners → −84 nets, K5 failed on
  gcd at `G4/G3 ≈ 0.18`) is the marginal-landscape read;
  record it in results.md either way.

## Branches

- **D0 — anomaly stop.** `NW|` census missing/mis-summed,
  `missing > 0`, any covered pin's final outcome not
  `PreAttachFailure`, `r.iterations > 64`, or Phase-A legs
  moved any route literal → stop; the records are wrong, not
  the router. Fix the census; do not pick a branch on bad
  data.
- **D1 — measurement-only (named residual).**
  `pocket_geometric + unattributed >=
  ripupable + window_exhausted` (non-actionable classes
  dominate — immovable walls or no wall evidence), **or**
  actionable classes dominate but `NW| w4 owners == 0` on
  both displacer postures **and** `ripupable == 0` (only
  `window_exhausted` pins whose covered walls already spent
  their rip-up chances — iterations, not mechanisms, ran
  out). Land the `NW|` census + docs naming the residual
  composition; no router change beyond Phase A. This is the
  expected honest outcome if the grown `neg_wave` is
  pocket/geometric or window-saturated.
- **D2 — B1 w4 re-measure.** `window_exhausted` is the
  dominant class **and** `NW| w4 owners > 0` on ≥1
  displacer posture **and** `NW| wex w4cov` is a meaningful
  share of the residual (the surviving-wall/attach-pool
  owners a 4th window would actually re-queue — per
  model.md §5's coverage theorem, `ripupable` pins are
  w4-invisible by construction, so a ripupable-dominant
  residual never selects this branch). Ship
  `ATTACH_EXT_MAX_WINDOWS` 3 → 4 and measure under the
  **w4 K1–K5 gate verbatim** (`drt-blocker-ext-w4/design/
  decision.md`): K1 unrouted non-increasing everywhere, K2
  strict gain on a fired posture, K3 `Δroute_ms ≤ 50%` per
  s4 posture, K4 DRC/antenna, K5 `G4_p ≥ G3_p/4` on **every**
  firing posture vs the committed w3 `G3_p` table
  (picorv32 ≈ 0.193, gcd ≈ 3.88 nets/s — pre-B1 provenance
  disclosed). Keep-4 or revert-to-3 are both valid outcomes;
  revert leaves routing byte-identical to v0.18.16 and the
  ticket still lands the Phase-A census (measurement-only
  with the K-gate numbers recorded).
- **D3 — B2 pocket-wall owner union.** `ripupable` is
  the dominant class (uncovered kind-2 walls — w4 cannot
  see them by construction, and coverage theorem 2 says
  `pocketwall` is the only wall read that can produce
  them). Ship model.md §7-B2: union kind-2 committed
  `pocket_walls.wall` owners into the wave-side `ext`
  input at fire iters (frontier-clean's unshipped C2
  shape); still ≤ 3 windows, same retain rule — input
  widening, not a 4th window.
- **D4 — B3 wave-side retry/ordering.** Only if Phase A
  names a concrete ordering defect the census can bound
  (e.g. `att` histogram shows pins systematically first
  dying post-window, or `died_win == 0` across the
  population — windows never got a live wall to move).
  Shape fixed only this far — Phase A must name the defect;
  if it can't be bounded, fall through to D5.
- **D5 — fallthrough.** Actionable classes split with no
  majority, or a named defect that can't be bounded → D1
  measurement-only with the split named.

## Kill conditions (any Phase-B branch)

- `unrouted` net count increases on **any** measured posture
  vs its Step-0 baseline.
- Any `BothParties` leg moves a single pre-existing literal.
- Determinism fails (two separate-process digests differ).
- DRC findings or antenna metrics regress vs baseline DEFs
  (same-rule instance deltas disclosed per the card-#135
  standard).
- `route_ms` grows beyond the ticket's reporting tolerance —
  for D2 the w4 K3 bound (`≤ 50%` per s4 posture) is the
  pre-registered gate; for D3 no hard bound — a large
  regression (> ~10% on picorv32 s4) requires justification
  in results.md or reverts to D1.

On kill: revert the mechanism commit, keep Phase A, land
D1 with the kill evidence recorded.

## What Phase B may never do

- Touch `BothParties` behavior (no ungated mechanism).
- Read census fields on the routing path (records stay
  observational; `route_digest` must not hash them).
- Ship more than one mechanism.
- For D2: keep 4 on fired-but-flat, fired-but-regressing, or
  fired-but-inefficient outcomes — the w4 K-clauses make
  churn-without-cheap-gain a revert, not a judgment call;
  `MAX_WINDOWS > 4` is a separate ticket.
- For D3: add windows, widen beyond kind-2 owners, or drop
  the committed-retain rule.
