# docs — record spec for the continuation

The 2026-11-30 `drt-res-hist` entry in `docs/results.md`, the
`docs/e6-drt.md` §7 paragraph, and the `docs/status.md` line are
already written at checkpoint `0686813`. This file says what may still
need to change — and what must not be rewritten.

## `docs/results.md` — do not rewrite the measurement entry

The dated entry already records: plateau before/after, the gcd K2
sweep table and the step-4 pick, the picorv32 base leg + infeasible
step-4 leg, the `fcache` fallback, the default-config record,
determinism, goldens, and the named picorv32 deferral. Treat it as
immutable measurement history.

Allowed additions only:

- A short **verify addendum** if Step 1–3 of `steps.md` fixes
  something that changes a recorded claim (name the fix and the new
  run; do not silently edit the table).
- A **ship-posture decision paragraph** after the card decides
  `decision.md` §1 — chosen option, one-line rationale, and any
  contingent step-0 re-capture numbers if disabled-by-default was
  chosen.

Never remove or soften the picorv32 infeasibility record or the §2.4
trigger note.

## `docs/e6-drt.md`

§7 already describes Mechanism A as implemented (`RES_HIST_STEP = 4`,
`RES_HIST_CAP = 1 << 20`, `--res-hist-step`). Update only if the card
changes the shipped default:

- Keep step 4 → no change needed; optionally add the ship-posture
  decision pointer to `docs/results.md`.
- Disabled-by-default → the cost-table row and paragraph must say the
  shipped default is `0` (mechanism inert unless `--res-hist-step N`
  is passed), while `4` remains the recorded K2 sweep pick for opt-in.
  Keep the formula and gating text unchanged — the mechanism is the
  same, only the default differs.

## `docs/status.md`

The E6 row already names Mechanism A at v0.17.0, the gcd unrouted
improvement, the rising prov tail / §2.4 trigger, and the picorv32
infeasibility + deferred golden. Update only if the card changes the
posture:

- Keep step 4 → likely no change; the residuals are already named.
- Disabled-by-default → rewrite the clause to "mechanism landed
  opt-in (`--res-hist-step`), default off pending picorv32-scale
  viability" and keep the §2.4/displacer follow-up named.

## `docs/e6-negotiation.md`

Stays "proposal, not implemented" — decided at the checkpoint because
Mechanisms B/C (`drt-attach-probes`, `drt-provisional-attach`) are
sibling tickets not yet landed; flipping the shared header now would
misstate them. The §2.4 displacer remains proposal scope; this ticket
only names it as the escalation follow-up.
