# drt-blocker-ext-w3 — keep-3-vs-revert decision gate

This document fixes the decision rule and the `route_ms`
budget **before** any measurement leg runs, so the outcome is
a rule application, not a post-hoc rationalization. The
Outcome section is filled from `measurement.md` legs.
"Named residual" (revert to 2) is a first-class outcome —
the spec makes either branch a valid ticket result.

## Inputs

Same-session pairs per s4 posture `p ∈ {picorv32-s4, gcd-s4}`:

- `nets_p^B`, `pins_p^B`, `ms_p^B` — main-checkout `dev`
  (v0.18.11, `ATTACH_EXT_MAX_WINDOWS = 2`) leg.
- `nets_p^N`, `pins_p^N`, `ms_p^N` — worktree (`= 3`) leg.
- `W3_p` — whether a third window fired:
  `blocker_ext.windows.len() == 3`, visible as `WE| windows=3`
  plus a third `WE| window fired_iter=…` line (expected
  `fired_iter=16` if the cadence holds: windows at iters
  8, 12, then the window-2-end hard iter).
- Controls (non-regression, not decision inputs): picorv32
  steered-default + gcd default must reproduce their pinned
  literals — the `displacer` gate makes `blocker_ext` stay
  `None` there by construction.

Attribution is exact: windows 1–2 are bit-identical under
both constants; the only divergence point is the hard
iteration ending window 2. A third fire — or its absence —
is the whole experiment.

## route_ms budget (justification, pre-measurement)

A third window costs **exactly** `ATTACH_EXT_SOFT_ITERS + 1`
= 4 iterations appended to an otherwise identical
trajectory, and only when the window-2-end hard census
re-arms (`ext` non-empty). Per-iteration cost is the same
work windows 1–2 performed — each window iteration re-routes
`failed ∪ ext` (~892 unrouted nets on picorv32 s4).

Reference points (committed `*.neg-wave-residual.*.log`):

- picorv32 s4 `route_ms` read 2,031,709 ms in the committed
  final-green leg and 3,080,895 ms in the results.md
  cross-session record — a ~1.5× spread from host contention
  alone. The 1→2 window transition was recorded at
  +824,844 ms (+36.5%) — same order as one window's 4 tail
  iterations.
- gcd s4 `route_ms` = 12,195 ms — the whole leg is cheaper
  than one picorv32 iteration.

**Budget**: `ms_p^N − ms_p^B ≤ 0.5 · ms_p^B` per s4 posture
(the standing 1.5× same-session gate precedent from
`drt-wave-steer-bounded`). This absorbs the observed
~1.5× cross-session noise while still catching a
non-converging tail: a pathological third window shows
`iterations ≫ 20` or `route_ms` multiples of baseline, not
+30–40%.

The keep/revert rule does **not** gate on a nets-per-ms rate
threshold — any nonzero verified net gain at bounded cost is
a router win, and the marginal rate is *reported* (below),
not thresholded. `MAX_WINDOWS > 3` is out of scope: this is
a bounded experiment; a fourth window is a new ticket.

## Decision rule — apply in order; first match wins

### D0 — vacuous (no third fire)

`W3_p` false on **both** s4 postures. Expect bit-identical
`route_digest` + DEF `xxh3` to the pinned v0.18.11 literals
— verify this; it is the proof, not an assumption (the
constant's only consumer is the fire gate).

**Outcome: revert to `= 2`.** Record "2 is the measured
sweet spot": the hard-iteration failure census never
re-armed a third extension on either measured posture, so
`= 3` is untested headroom — keeping it would export an
unmeasured churn bound to unmeasured displacer postures
(jpeg legs exist). Zero measured gain, zero measured need.

### D1 — fired on ≥1 posture: evaluate K1–K4

**KEEP 3** iff **all** hold:

- **K1 (hard constraint)**: unrouted nets non-increasing on
  every measured posture. Any increase → revert (spec hard
  constraint; also a correctness smell to report).
- **K2 (gain)**: unrouted nets strictly below `nets_p^B` on
  ≥1 posture where `W3_p` fired. Fired-but-flat (churn
  exhausted, same failures) → revert. Fired-and-worse is
  already excluded by K1.
- **K3 (budget)**: `ms_p^N − ms_p^B ≤ 0.5 · ms_p^B` on each
  s4 posture (per-posture, not aggregate — a cheap gcd leg
  must not subsidize an over-budget picorv32 leg).
- **K4 (DRC/antenna)**: no new findings vs the same-posture
  pre-change DEF; same-rule instance growth on legitimately
  changed routes is disclosable per the card-#135
  precedent, a new rule/family is not.

**REVERT to `= 2`** if any clause fails; record which clause
and the numbers. On revert the tree's routing code is
byte-identical to v0.18.11 — the s4 literals need no
re-pin, and the prove-red leg (`steps.md` Step 7) doubles
as the confirmation that `= 2` reproduces them.

## Reported metrics (either outcome, `docs/results.md`)

Per s4 posture, before → after:

- unrouted nets **and** pins (nets gate K1/K2; pins
  disclosed — the v0.18.11 `neg_wave` +4-pin precedent
  applies);
- `route_ms` absolute + ratio, and the marginal gain
  `(nets^B − nets^N) / (ms^N − ms^B)` in nets per added
  second, stated numerically per fired posture;
- `WE|` per-window lines: `fired_iter`, `owners`,
  `moved`/`recommitted`/`failed` for windows 1–3, plus the
  `walls` class lines (`ext_*`/`window_*`/`standing`,
  overall and `nw=`);
- `route_digest`, DEF `xxh3`, `iterations` (16 → 20 iff
  window 3 fired), DRC/antenna deltas.

## What this gate may never do

- Read `blocker_ext`/`wave_pins`/probe records from any
  routing decision — they stay attribution-only (unchanged
  from v0.18.11; this ticket adds no record types).
- Fire on `BothParties` postures — the `displacer` gate is
  untouched; control legs prove byte-identity.
- Grow the bound beyond 3 — `MAX_WINDOWS > 3` is a separate
  ticket with its own measurement.
- Keep 3 on a fired-but-flat or fired-but-regressing
  outcome — K2/K1 make churn-without-gain a revert, not a
  judgment call.

## Outcome (filled after measurement)

<!-- implementer: branch taken (D0 / keep-3 / revert+clause),
     the K-input numbers, and the marginal gain-per-route-ms
     figures go here and into docs/results.md -->
