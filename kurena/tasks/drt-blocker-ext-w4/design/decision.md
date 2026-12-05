# drt-blocker-ext-w4 — keep-4-vs-revert decision gate

This document fixes the decision rule and the `route_ms`
budget **before** any measurement leg runs, so the outcome is
a rule application, not a post-hoc rationalization. The
Outcome section is filled from `measurement.md` legs.
"Named residual" (revert to 3) is a first-class outcome —
the spec makes either branch a valid ticket result.

## Inputs

Same-session pairs per s4 posture `p ∈ {picorv32-s4, gcd-s4}`:

- `nets_p^B`, `pins_p^B`, `ms_p^B` — main-checkout `dev`
  (v0.18.12, `ATTACH_EXT_MAX_WINDOWS = 3`) leg.
- `nets_p^N`, `pins_p^N`, `ms_p^N` — worktree (`= 4`) leg.
- `W4_p` — whether a fourth window fired:
  `blocker_ext.windows.len() == 4`, visible as `WE| windows=4`
  plus a fourth `WE| window fired_iter=…` line (expected
  `fired_iter=20` if the cadence holds: windows at iters
  8, 12, 16, then the window-3-end hard iter; a fire grants
  iters 21–24 and `iterations` goes 20 → 24).
- Controls (non-regression, not decision inputs): picorv32
  steered-default + gcd default must reproduce their pinned
  literals — the `displacer` gate makes `blocker_ext` stay
  `None` there by construction.

Attribution is exact: windows 1–3 are bit-identical under
both constants; the only divergence point is the hard
iteration ending window 3 (`it == 20`). A fourth fire — or
its absence — is the whole experiment.

## Window-3 marginal reference (pre-registered, committed)

`G3_p` — the window-3 marginal unrouted-net gain per added
route-second, from the w3 ticket's same-session pairs
(`drt-blocker-ext-w3/design/decision.md` Outcome):

| posture | Δnets (w3) | Δms (w3) | `G3_p` |
|---|---|---|---|
| picorv32-s4 | 892→790 = 102 | 2,250,244→2,780,106 = 529.862 s | ≈ 0.193 nets/s |
| gcd-s4 | 17→12 = 5 | 6,451→7,740 = 1.289 s | ≈ 3.88 nets/s |

These are cross-ticket numbers — `route_ms` has ~1.5×
cross-session spread — but they are deltas within one session
and are the only pre-registered reference available; w4's own
legs supply the same-session `G4_p`. Absolute per-window net
deltas decayed ~0.64× from window 2 to 3 (159→102 on
picorv32 s4) while per-window cost stayed ~+20–36%, so
per-second efficiency decayed at roughly the same rate.

## route_ms budget (justification, pre-measurement)

A fourth window costs **exactly** `ATTACH_EXT_SOFT_ITERS + 1`
= 4 iterations appended to an otherwise identical
trajectory, and only when the window-3-end hard census
re-arms (`ext` non-empty). Per-iteration cost is the same
work windows 1–3 performed — each window iteration re-routes
`failed ∪ ext` (hundreds of unrouted nets on picorv32 s4).

Reference points (committed `*.blocker-ext-w3.*.log` /
w3 decision table):

- picorv32 s4 `route_ms` read 2,031,709–3,080,895 ms across
  recorded sessions — ~1.5× spread from host contention
  alone. The 2→3 window transition was +529,862 ms (+23.5%);
  the 1→2 transition +824,844 ms (+36.5%) — same order as one
  window's 4 tail iterations.
- gcd s4 `route_ms` ≈ 6.5–12 s — the whole leg is cheaper
  than one picorv32 iteration.

**Budget**: `ms_p^N − ms_p^B ≤ 0.5 · ms_p^B` per s4 posture
(the standing 1.5× same-session gate precedent from
`drt-wave-steer-bounded`). This absorbs the observed
~1.5× cross-session noise while still catching a
non-converging tail: a pathological fourth window shows
`iterations ≫ 24` or `route_ms` multiples of baseline, not
+20–40%.

`route_ms` is single-process wall time of the **measure
legs** — the same-session pair, not an average across runs;
a borderline K3/K5 outcome is reported with both runs'
numbers, never smoothed.

## Decision rule — apply in order; first match wins

### D0 — vacuous (no fourth fire)

`W4_p` false on **both** s4 postures. Expect bit-identical
`route_digest` + DEF `xxh3` to the pinned v0.18.12 literals
— verify this; it is the proof, not an assumption (the
constant's only consumer is the fire gate).

**Outcome: revert to `= 3`.** Record "3 is the measured
sweet spot": the window-3-end hard census never re-armed a
fourth extension on either measured posture, so `= 4` is
untested headroom — keeping it would export an unmeasured
churn bound to unmeasured displacer postures (jpeg legs
exist). Zero measured gain, zero measured need.

### D1 — fired on ≥1 posture: evaluate K1–K5

**KEEP 4** iff **all** hold:

- **K1 (hard constraint)**: unrouted nets non-increasing on
  every measured posture. Any increase → revert (spec hard
  constraint; also a correctness smell to report).
- **K2 (gain)**: unrouted nets strictly below `nets_p^B` on
  ≥1 posture where `W4_p` fired. Fired-but-flat (churn
  exhausted, same failures) → revert. Fired-and-worse is
  already excluded by K1.
- **K3 (budget)**: `ms_p^N − ms_p^B ≤ 0.5 · ms_p^B` on each
  s4 posture (per-posture, not aggregate — a cheap gcd leg
  must not subsidize an over-budget picorv32 leg).
- **K4 (DRC/antenna)**: no new findings vs the same-posture
  pre-change DEF; same-rule instance growth on legitimately
  changed routes is disclosable per the card-#135
  precedent, a new rule/family is not.
- **K5 (marginal efficiency — the w4 clause)**: on **every**
  posture where `W4_p` fired,
  `G4_p = (nets_p^B − nets_p^N) / (ms_p^N − ms_p^B)` (nets per
  added route-second, ms in seconds) satisfies
  `G4_p ≥ G3_p / 4` — the fourth window still converts at
  ≥25% of that posture's window-3 per-second yield.

  Rationale for the floor: w3 kept 3 on "any nonzero verified
  gain at bounded cost" because the marginal was still
  double-digit nets on picorv32 s4. For w4 the spec makes
  marginal gain-per-route-ms the decision variable; a
  relative floor is the minimal scale-free threshold that
  does so — absolute net counts do not transfer across
  design sizes (gcd's whole residual is 12 nets; picorv32's
  is 790). 25% retention tolerates the observed ~0.64×
  per-window geometric decay for several more windows while
  rejecting a fourth window that buys crumbs relative to
  its cost. It applies to **every** firing posture, not
  the best one: `MAX_WINDOWS` is a single global bound that
  exports the churn budget to every displacer posture —
  including unmeasured ones — so a posture where window 4
  churns expensively is evidence the bound overshoots even
  if another posture converts cheaply.

**REVERT to `= 3`** if any clause fails; record which clause
and the numbers. On revert the tree's routing code is
byte-identical to v0.18.12 — the s4 literals need no
re-pin, and the prove-red leg (`steps.md` Step 7) doubles
as the confirmation that `= 3` reproduces them.

## Reported metrics (either outcome, `docs/results.md`)

Per s4 posture, before → after:

- unrouted nets **and** pins (nets gate K1/K2; pins
  disclosed — the v0.18.11 `neg_wave` +4-pin precedent
  applies);
- `route_ms` absolute + ratio, the marginal gain
  `(nets^B − nets^N) / (ms^N − ms^B)` in nets per added
  second stated numerically per fired posture, **and** the
  `G4_p / G3_p` efficiency ratio against the w3 reference;
- `WE|` per-window lines: `fired_iter`, `owners`,
  `moved`/`recommitted`/`failed` for windows 1–4, plus the
  `walls` class lines (`ext_*`/`window_*`/`standing`,
  overall and `nw=`);
- `route_digest`, DEF `xxh3`, `iterations` (20 → 24 iff
  window 4 fired), DRC/antenna deltas.

## What this gate may never do

- Read `blocker_ext`/`wave_pins`/probe records from any
  routing decision — they stay attribution-only (unchanged
  from v0.18.12; this ticket adds no record types).
- Fire on `BothParties` postures — the `displacer` gate is
  untouched; control legs prove byte-identity.
- Grow the bound beyond 4 — `MAX_WINDOWS > 4` is a separate
  ticket with its own measurement.
- Keep 4 on a fired-but-flat, fired-but-regressing, or
  fired-but-inefficient outcome — K1/K2/K5 make
  churn-without-cheap-gain a revert, not a judgment call.
- Re-derive `G3_p` post-hoc from different inputs — the
  reference is the committed w3 same-session table above.

## Outcome (filled after measurement)

**D1 fired on both s4 postures → K1–K5 evaluated → REVERT to
`= 3` (K5 fails on gcd-s4).**

| posture | nets^B → nets^N | pins^B → pins^N | ms^B → ms^N | Δms | `G4_p` | `G3_p` | `G3_p/4` | `G4/G3` |
|---|---|---|---|---|---|---|---|---|
| picorv32-s4 | 790 → 706 | 2,431 → 2,300 | 2,773,460 → 3,729,412 | +955.952 s (+34.5%) | 84/955.952 ≈ 0.0879 nets/s | ≈ 0.193 | ≈ 0.0481 | ≈ 0.456 |
| gcd-s4 | 12 → 11 | 23 → 22 | 7,636 → 9,058 (run 2: 8,950) | +1.422 s (+18.6%) | 1/1.422 ≈ 0.703 nets/s (run 2: 1/1.314 ≈ 0.761) | ≈ 3.88 | ≈ 0.970 | ≈ 0.181 (run 2: ≈ 0.196) |

Clause results:

- **K1** pass — unrouted nets non-increasing on both postures
  (790→706, 12→11; pins also fell 2,431→2,300 / 23→22).
- **K2** pass — strictly below baseline on both fired
  postures.
- **K3** pass — per-posture Δ`route_ms` ≤ 50% of baseline
  (+34.5% picorv32, +18.6%/+17.2% gcd — inside the standing
  1.5× same-session budget on both runs).
- **K4** pass — gcd s4 `grus-eda drc` on the =4 CLI-emitted
  DEF vs the =3 pre DEF: 0 findings / antenna 0→0. picorv32
  =4 DEF was not emitted (literal asserts fire before
  `emit_leg`); its route was never shipped — the revert
  leaves shipped DEFs byte-identical to v0.18.12.
- **K5 FAIL on gcd-s4** — `G4 = 0.703` (run 2: `0.761`)
  nets/s < `G3/4 = 0.970` nets/s. picorv32-s4 passes
  (`0.0879 ≥ 0.0481`, `G4/G3 ≈ 0.456`), but K5 applies to
  **every** firing posture: `MAX_WINDOWS` is one global
  bound exported to all displacer postures, and gcd's
  fourth window bought a single net for ~1.4 s of route
  time — 18% of its own window-3 per-second yield.

Fourth-window fires (both postures, `fired_iter=20` as
predicted; `iterations` 20 → 24, `commit_iter` 9..24):

- picorv32-s4: 939 owners → 630 moved / 264 recommitted /
  45 failed; episode totals 4,108 owners → 3,269 moved /
  670 recommitted / 169 failed.
- gcd-s4: 15 owners → 11 moved / 4 recommitted / 0 failed;
  episode totals 106 owners → 97 moved / 6 recommitted /
  3 failed.

Windows 1–3 fired at identical iters (8, 12, 16) with
identical owner sets under both constants; their
moved/recommitted/failed tallies are episode-final
(`ExtOutcome` is evaluated at loop exit) and shift under
=4 because the episode runs iters 21–24 — expected
semantics, not a trajectory divergence through iter 20.

**Shipped state: `ATTACH_EXT_MAX_WINDOWS = 3` — "3 is the
measured sweet spot."** The fourth window still converted
on picorv32-s4 (−84 nets, the largest absolute marginal of
the series) but its per-second yield fell below the
pre-registered floor on gcd-s4, and the bound is global.
Reverting leaves the routing tree byte-identical to
v0.18.12: gcd s4 revert leg reproduced
`route_digest=0xb3eefae28e7839d1`, unrouted 12/23,
`WE| windows=3` (iters 8, 12, 16) and DEF xxh3
`0x98ecdd548d243e1f` byte-identical to the pre-change DEF;
the picorv32 s4 revert leg reproduced
`route_digest=0x563453930385593c`, unrouted 790/2,431,
`WE| windows=3` (iters 8, 12, 16) and DEF xxh3
`0x8e0e722dd396bd71` byte-identical to the pre-change DEF.
No version bump — the shipped diff carries no functional
change.
