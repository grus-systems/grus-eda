# decision — ship posture and §2.4 escalation carry-over

This file exists so the checkpoint review's two items are explicit
card questions, not silent choices. Nothing here is implemented until
the card decides.

## 1. Ship posture for `res_hist`

Evidence of record (`docs/results.md` 2026-11-30 entry,
`measurement.md`):

- **gcd**: K2 sweep complete. Step 4 is the best deterministic point —
  unrouted 80 → 57, routed 189 → 212, bad-set still descending
  (end 140 vs base frozen 227) — but `route_ms` roughly doubles
  (~112k → ~222–228k, contended caveat applies) and the `iter_prov`
  tail *rises* above the pre-change plateau (4578/5099/4531 vs
  4438×3), which is the literal §2.4 trigger.
- **picorv32**: base leg complete and matching baseline (1,731
  unrouted; `iter_prov` …233745×4). Step 4 iteration 1 is
  bit-identical (`pricing()` false on an empty map), then `commit=`
  is 7.7× base and iteration 2 exceeds 55 min with no completion vs
  base `search=` 255 s. Steps 8/16/32 were not run — the read-side
  cost perturbation makes guided search expand ~10×+ at this scale.

Options for the card:

| option | posture | evidence for | evidence against / cost |
|---|---|---|---|
| A. Keep `RES_HIST_STEP = 4` default | checkpoint state | gcd unrouted −29 %, bad-set still descending; K2 pick honored; no code churn | default router regresses gcd `route_ms` ~2× and picorv32 becomes infeasible at iter 2; §2.4 trigger already fired |
| B. Disabled-by-default | `res_hist_step` default `0`; `--res-hist-step N` opt-in | default route output/time returns to pre-change baseline; mechanism stays available for evaluation and follow-up; safest given picorv32 is unmeasured at any nonzero step | feature off by default; gcd digest/probe literals/golden must be re-captured for the step-0 Enabled route (expected = pre-res-hist base, proven by run); plateau/K2 evidence remains gcd-only |
| C. Coarser quantum / cost cap first | change cell granularity or bound the per-edge/per-cell price, then re-sweep | might reduce both cell count and search perturbation | unmeasured; picorv32 legs are already infeasible, so a cap cannot be validated at scale in this ticket — follow-up scope, not a silent change |

**Recommendation for the card: B** — ship the mechanism opt-in. The
gcd gain is real but the picorv32 infeasibility is a default-routing
regression, and the §2.4 trigger says the current price signal is not
yet the convergent mechanism the spec hoped for. A keeps a measured
win at the cost of a known scale regression; C is the right next
engineering step but needs its own sweep before it can be a posture.
Final authority is the card, not this document.

If B is chosen, the implementation must keep the K2 pick `4`
discoverable (const or doc) for `--res-hist-step 4` opt-in and must
update `test_res_hist_step_divergence` to compare an explicit enabled
step vs `0` — see `steps.md` §5 and `tests.md` §5.

## 2. `e6-negotiation.md` §2.4 escalation — name the follow-up

The recorded gcd after-tail rising above the before-plateau is the
herd-oscillation signal §2.4 names as the displacer-rip-up trigger.
This ticket does **not** implement the displacer; the card should
name it as follow-up scope (a ~50-line `bad`-construction change plus
tests, per `e6-negotiation.md` §2.4) alongside any cost-cap/quantum
work from §1 option C. The picorv32 after-tail is unknown because the
leg was infeasible; if a future feasible leg shows a rising tail, the
same trigger applies.

## Card checklist

- [ ] Ship posture decided (A / B / C-or-follow-up) and recorded.
- [ ] §2.4 displacer rip-up named as follow-up, not implemented here.
- [ ] picorv32 sweep infeasibility and deferred golden/probe literals
      carried as named residuals.
- [ ] Verify trio results attached (`test-workspace`, `clippy`,
      `sta-regression`).
