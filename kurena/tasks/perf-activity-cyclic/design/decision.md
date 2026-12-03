# perf-activity-cyclic — decision (pre-registered)

Two questions, both answered with measured numbers in
`docs/results.md` and this file's outcome section.

## Q1 — which mechanisms ship

| profile outcome | posture |
|---|---|
| O1 compiled evaluators preserve bit-identity (expected — the argument is constructive; goldens verify) | **O1 ships unconditionally.** It is the only mechanism that wins independent of change density. |
| `mean(dirty_next/live) < 0.3` over last 100 sweeps **and** post-O1 cyclic wall still above the bar | **O2 ships** as a second increment (separate commit), after O1's numbers are recorded. |
| `mean(dirty_next/live) ≥ 0.3` (expected — `unconverged=5922` already implies ~90% last-sweep density) | **O2 rejected by measurement** — recorded in results.md with the curve. |
| Post-O1 wall above bar **and** level-width median ≳ cores | **O3 ships** (rayon already a dep), with the `RAYON_NUM_THREADS` `cmp` gate. |
| Post-O1 wall above bar **and** levels too narrow | **O3 rejected** — record residual wall honestly. |
| `evals_total` ≪ 512 × live (cost model wrong) | **Stop and re-open** — the 23 s is not sweep-eval-bound; find the real center before coding. |

The wall-time "bar" is set at Step 0/1 from the baseline: O1 must
deliver a *meaningful* reduction (target ≥ ~4× on the cyclic phase;
the acceptance floor is simply "reduced vs ~23 s"). If O1 alone
clears the bar comfortably, O2/O3 stay unimplemented regardless of
their gates — simplest correct increment wins.

## Q2 — residual re-statement

- `cyclic_unconverged` semantics: **unchanged** — same test, same
  cap, same counts (picorv32 5922, gcd 0). Reported before/after.
- The **−17.4 % picorv32 `inst_feed_total_w` overshoot**: **stays a
  named residual, re-stated unchanged** — this ticket freezes
  iterates, so the accuracy gap neither improves nor regresses. It
  is a *model/iteration* issue (the clip-ratchet fixed point), not a
  performance one; a future ticket owns it.
- The **runtime residual**: retires if the phase lands under an
  agreed bound; otherwise re-stated at the new measured wall with
  the dominant remaining cost named (e.g. "compiled-eval sweep loop,
  ~X s debug").

## Outcome

_Filled during implementation — profile actuals, shipped
mechanism(s), before/after wall table, identity evidence, residual
disposition._
