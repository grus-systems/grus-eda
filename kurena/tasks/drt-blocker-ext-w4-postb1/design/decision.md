# drt-blocker-ext-w4-postb1 — keep-4-vs-revert decision gate

This document fixes the decision rule, the `G3_p` reference
derivation, and the `route_ms` budget **before** any
measurement leg runs, so the outcome is a rule application,
not a post-hoc rationalization. The Outcome section is filled
from `measurement.md` legs. "Named residual" (revert to 3)
is a first-class outcome — the spec makes either branch a
valid ticket result.

Template: `drt-blocker-ext-w4/design/decision.md` — the same
K1–K5 clauses re-based on the post-B1 route state. What
changed: the baseline is v0.18.17 (not v0.18.12), the
`G3_p` reference is re-derived on this tree via `= 2` legs
(not carried from the pre-B1 w3 ticket), and the `NW|`
census now exists as fire-prediction evidence.

## Inputs

Three constant states, all measured **same-session, serial**
in one attended session (`measurement.md` for the leg order):

- `nets_p^B3`, `pins_p^B3`, `ms_p^B3` — main-checkout `dev`
  (v0.18.17, `ATTACH_EXT_MAX_WINDOWS = 3`) leg — the
  post-B1 baseline.
- `nets_p^W2`, `pins_p^W2`, `ms_p^W2` — worktree scratch
  `= 2` leg (never committed) — supplies the post-B1
  window-3 marginal.
- `nets_p^N`, `pins_p^N`, `ms_p^N` — worktree `= 4` leg.
- `W4_p` — whether a fourth window fired:
  `blocker_ext.windows.len() == 4`, visible as `WE| windows=4`
  plus a fourth `WE| window fired_iter=…` line (expected
  `fired_iter=20` if the cadence holds: windows at iters
  8, 12, 16 — confirmed post-B1 — then the window-3-end hard
  iter; a fire grants iters 21–24 and `iterations` goes
  20 → 24).
- Fire prediction (not a decision input): the postb1 `NW|`
  census computed the exact would-be window-4 ext input at
  the final hard iter under `= 3` — `w4 owners=1030`
  (picorv32 s4) / `7` (gcd s4) — so `W4_p` is expected true
  on both postures; D0 is kept for completeness.
- Controls (non-regression, not decision inputs): picorv32
  default(+steer) + gcd default must reproduce their pinned
  literals / `blocker_ext.is_none()` — the `displacer` gate
  makes the constant unreachable there by construction.

Attribution is exact: under `= 3` vs `= 4`, windows 1–3 are
bit-identical; the only divergence point is the hard
iteration ending window 3 (`it == 20`). Under `= 2` vs
`= 3`, windows 1–2 are bit-identical; the divergence is the
hard iter ending window 2 (`it == 16`). A fourth fire — or
its absence — is the whole `= 4` experiment; the `= 2` leg
isolates window 3's post-B1 marginal the same way.

## `G3_p` reference — post-B1 derivation (pre-registered)

`G3_p` — the window-3 marginal unrouted-net gain per added
route-second **on the post-B1 route state**:

```
G3_p = (nets_p^W2 − nets_p^B3) / ((ms_p^B3 − ms_p^W2) / 1000)
       nets per second, per posture p ∈ {picorv32-s4, gcd-s4}
```

`nets` are unrouted **net** counts (the K-gate's unit; pins
are disclosed alongside). `ms` is `route_ms` in
milliseconds; the `/1000` puts `G` in nets/second to match
the w3/w4 convention.

Sources, in precedence order (fixed now):

1. **Primary — this ticket's `= 2`/`= 3` same-session pair.**
   Both legs run serially in the same attended session as
   the `= 4` legs, so `ms_p^B3 − ms_p^W2` is a same-session
   delta (the `route_ms` ~1.3× cross-session spread cannot
   contaminate it).
2. **Fallback — committed w3 numbers**, only if the `= 2`
   legs cannot run: picorv32-s4 `G3 ≈ 0.193` nets/s
   (892→790 nets, +529.862 s), gcd-s4 `G3 ≈ 3.88` nets/s
   (17→12 nets, +1.289 s) — `drt-blocker-ext-w3/design/
   decision.md` Outcome. **Cross-state caveat, stated in
   `docs/results.md` either way**: those numbers describe
   the pre-B1 route state; `extend_clean_miss` changed every
   displacer route since. The fallback is a pre-registered
   degradation, not a post-hoc escape.
3. **Cross-check (reported, never gating)**: the pre-B1 w4
   window-4 marginal `G4_p` (picorv32 ≈ 0.0879, gcd ≈ 0.703
   nets/s) and this ticket's post-B1 `G4_p` are both
   reported so the pre/post-B1 marginal shift is visible.

Degenerate cases, also fixed now:

- **`G3_p ≤ 0`** (the post-B1 window-3 marginal bought no
  nets — possible in principle): the K5 floor `G3_p/4` is
  non-positive and the clause reduces to K1–K4; both `G3_p`
  references are still reported. K1/K2 carry the absolute
  gate.
- **`ms_p^N − ms_p^B3 ≤ 0`**: `G4_p` is unbounded — K3
  passes trivially and K5 passes; recorded numerically as
  "∞" with both `ms` values, never smoothed.
- **`= 2` fired fewer than 2 windows** (`WE| windows < 2`):
  the window-3 marginal is then not isolated — treat as the
  fallback case (committed w3 `G3_p` + caveat).

## `route_ms` budget (justification, pre-measurement)

A fourth window costs **exactly** `ATTACH_EXT_SOFT_ITERS + 1`
= 4 iterations appended to an otherwise identical
trajectory, and only when the window-3-end hard census
re-arms (`ext` non-empty — near-certain: `NW| w4 owners`
1,030/7). Per-iteration cost is the same work windows 1–3
performed — each window iteration re-routes `failed ∪ ext`
(hundreds of unrouted nets on picorv32 s4).

Reference points (committed logs):

- picorv32 s4 `route_ms` read 2.03M–4.11M ms across recorded
  sessions (pre-B1 w3/w4 legs and post-B1 postb1 legs) —
  ~1.5–2× spread from host contention alone. The pre-B1
  2→3 window transition cost +529,862 ms (+23.5%) and the
  measured 3→4 transition +955,952 ms (+34.5%) — same order
  as one window's 4 tail iterations.
- gcd s4 `route_ms` is seconds-scale — the whole leg is
  cheaper than one picorv32 iteration.

**Budget**: `ms_p^N − ms_p^B3 ≤ 0.5 · ms_p^B3` per s4
posture (the standing 1.5× same-session gate precedent from
`drt-wave-steer-bounded`). This absorbs the observed cross-
session noise while still catching a non-converging tail: a
pathological fourth window shows `iterations ≫ 24` or
`route_ms` multiples of baseline, not +20–40%.

`route_ms` is single-process wall time of the **measure
legs** — the same-session pair, not an average across runs;
a borderline K3/K5 outcome is reported with both runs'
numbers, never smoothed.

## Decision rule — apply in order; first match wins

### D0 — vacuous (no fourth fire)

`W4_p` false on **both** s4 postures. Expect bit-identical
`route_digest` + DEF `xxh3` to the pinned v0.18.17 literals
— verify this; it is the proof, not an assumption (the
constant's only consumer is the fire gate). The `NW| w4`
census says this is unlikely (owners 1,030/7), but the
measurement decides.

**Outcome: revert to `= 3`.** Record "3 is the measured
sweet spot on the post-B1 tree": the window-3-end hard
census never re-armed a fourth extension on either measured
posture, so `= 4` is untested headroom — keeping it would
export an unmeasured churn bound to unmeasured displacer
postures. Zero measured gain, zero measured need.

### D1 — fired on ≥1 posture: evaluate K1–K5

**KEEP 4** iff **all** hold:

- **K1 (hard constraint)**: unrouted nets non-increasing on
  every measured posture — `= 4` candidate vs `= 3`
  baseline. Any increase → revert (spec hard constraint;
  also a correctness smell to report). The `= 2` leg is
  reference-only and exempt by construction: removing
  window 3 is *expected* to raise unrouted nets — that gap
  IS the `G3_p` numerator.
- **K2 (gain)**: unrouted nets strictly below
  `nets_p^B3` on ≥1 posture where `W4_p` fired.
  Fired-but-flat (churn exhausted, same failures) → revert.
  Fired-and-worse is already excluded by K1.
- **K3 (budget)**: `ms_p^N − ms_p^B3 ≤ 0.5 · ms_p^B3` on
  each s4 posture (per-posture, not aggregate — a cheap gcd
  leg must not subsidize an over-budget picorv32 leg).
- **K4 (DRC/antenna)**: no new findings vs the same-posture
  `= 3` baseline DEF; same-rule instance growth on
  legitimately changed routes is disclosable per the
  card-#135 precedent, a new rule/family is not.
- **K5 (marginal efficiency — the w4 clause, re-based)**:
  on **every** posture where `W4_p` fired,
  `G4_p = (nets_p^B3 − nets_p^N) / (ms_p^N − ms_p^B3)`
  (nets per added route-second, ms in seconds) satisfies
  `G4_p ≥ G3_p / 4` — the fourth window still converts at
  ≥25% of that posture's window-3 per-second yield **on the
  post-B1 state** (the `= 2`/`= 3` reference above, or the
  pre-registered fallback).

  Rationale carried from w4: the spec makes marginal
  gain-per-route-ms the decision variable; a relative floor
  is the minimal scale-free threshold — absolute net counts
  do not transfer across design sizes (gcd's whole residual
  is 10 nets; picorv32's is 752). 25% retention tolerates
  the observed ~0.64× per-window geometric decay for
  several more windows while rejecting a fourth window that
  buys crumbs relative to its cost. It applies to **every**
  firing posture, not the best one: `MAX_WINDOWS` is a
  single global bound that exports the churn budget to every
  displacer posture — including unmeasured ones — so a
  posture where window 4 churns expensively is evidence the
  bound overshoots even if another posture converts cheaply.

  **What is new vs the pre-B1 gate**: `G3_p` is measured on
  the same route state as `G4_p` (both post-B1), removing
  the cross-state caveat that qualified the pre-B1 K5
  verdict. The clause text is otherwise identical — the w4
  revert does not bind a new measurement.

**REVERT to `= 3`** if any clause fails; record which clause
and the numbers. On revert the tree's routing code AND test
literals are byte-identical to v0.18.17 — no re-pin, no
version bump; the `= 3` legs' literal reproduction is the
proof the shipped state is the measured baseline.

## Reported metrics (either outcome, `docs/results.md`)

Per s4 posture, all three states (`= 2` / `= 3` / `= 4`)
before → after:

- unrouted nets **and** pins;
- `route_ms` absolute + ratios; the post-B1 `G3_p`
  (window-3 marginal, `= 2`→`= 3`) and `G4_p` (window-4
  marginal, `= 3`→`= 4`) in nets per added second, stated
  numerically per posture, **plus** the `G4_p / G3_p`
  efficiency ratio and the pre-B1 committed references for
  cross-state comparison;
- `WE|` per-window lines: `fired_iter`, `owners`,
  `moved`/`recommitted`/`failed` for every fired window,
  plus the `walls` class lines (`ext_*`/`window_*`/
  `standing`, overall and `nw=`);
- `NW|` deltas — including the `w4_*` census lines, whose
  meaning shifts with the constant (under `= 4` they report
  the would-be *5th*-window input; disclosed, not hidden);
- `route_digest`, DEF `xxh3`, `iterations` (16 under `= 2`,
  20 under `= 3`, → 24 iff window 4 fired), DRC/antenna
  deltas.

## What this gate may never do

- Read `blocker_ext`/`wave_pins`/`NW|` records from any
  routing decision — they stay attribution-only (unchanged
  from v0.18.17; this ticket adds no record types).
- Fire on `BothParties` postures — the `displacer` gate is
  untouched; control legs prove byte-identity.
- Grow the bound beyond 4 — `MAX_WINDOWS > 4` is a separate
  ticket with its own measurement. (The `NW| w4`/`w5`-input
  numbers this ticket produces are evidence for that future
  ticket, not a license.)
- Keep 4 on a fired-but-flat, fired-but-regressing, or
  fired-but-inefficient outcome — K1/K2/K5 make
  churn-without-cheap-gain a revert, not a judgment call.
- Re-derive `G3_p` post-hoc from different inputs — the
  reference is the committed `= 2`/`= 3` same-session table
  (or the pre-registered w3 fallback), fixed above.
- Commit the `= 2` state — it is scratch measurement input
  only; the shipped constant is 3 or 4.

## Outcome (filled after measurement)

**Outcome: revert to `= 3`** — the post-B1 tree's measured
sweet spot is unchanged. Window 4 fired on both s4
postures at `fired_iter=20` (`iterations` 20→24, commit
span 9..24): picorv32 s4 752→659 nets / 2,536→2,343 pins
(two identical-digest runs), gcd s4 flat at 10/12 with
composition churn only. `G3_p` measured in-session via the
scratch `= 2` legs (never committed): gcd 4.321 nets/s,
picorv32 0.1030 nets/s. `G4_p`: gcd 0.000 (both runs —
+55%/+93% `route_ms` for zero nets), picorv32 unbounded on
run 1 (`Δms` −19,275 ≤ 0, degenerate case) / 0.220 nets/s
on run 2. Gate: K1 pass, K2 pass, **K3 fail** (gcd
+4,509 ms > +4,105.5 ms budget run 1; +7,617 ms run 2),
**K4 fail** (picorv32 antenna violating nets 110→117 with
12 new net names; `findings_total` 4→3 `met1.2` improved —
gcd 0→0/0→0 pass), **K5 fail** (gcd 0.000 < 1.080;
picorv32 pass). Three clauses fail → revert; shipped tree
byte-identical to v0.18.17, no version bump. Full table in
`docs/results.md` 2026-12-07 `drt-blocker-ext-w4-postb1`
entry.
