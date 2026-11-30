# docs — record spec for the implementation

The 2026-11-30 `drt-res-hist` entry in `docs/results.md` and the
`docs/e6-drt.md`/`docs/status.md` text are committed measurement
history — the sweep tables and plateau numbers are immutable. This
revision adds the ship-posture record on top; it does not rewrite
what was measured.

## `docs/results.md` — append, don't rewrite

Keep the existing entry intact (plateau table, K2 sweep, picorv32
infeasibility, `fcache`, determinism, step-4 goldens, deferrals).
Append a **ship-posture paragraph** at the end of the entry (same
date, clearly marked) recording:

- **Card outcome**: option B — disabled-by-default
  (`RES_HIST_STEP_DEFAULT = 0`; `RES_HIST_STEP = 4` stays the
  discoverable K2 pick via `--res-hist-step`).
- **Dev-merge note**: `drt-attach-probes` (v0.16.2) landed on dev
  mid-ticket; the branch merged it before the posture flip, so the
  shipped tree is attach-probes + res-hist@step-0.
- **Step-0 re-capture numbers** (from `steps.md` §4, proven by run):
  `GCD_ROUTE_DIGEST` vs dev's `0xb5e6912dae8f0634`, probe literals
  80/93 (53/36/4), routed DEF byte-diff vs dev's golden (empty),
  `GCD_OCC_OFF_DIGEST` result, `reference.json` regeneration note.
- **§2.4 escalation**: the accepted gcd `iter_prov` tail rise is
  recorded as the trigger; the **displacer rip-up is named as
  follow-up scope** (`docs/e6-negotiation.md` §2.4, ~50-line
  `bad`-construction change + tests) — explicitly not implemented.
- **Residuals carried**: picorv32 sweep legs infeasible (recorded);
  picorv32 golden takes dev's attach-probes version at merge while
  the `#[ignore]`d probe literals remain the v0.16.1 measurement
  (stale-but-labeled on dev too — attach-probes moved picorv32
  unrouted 1731 → 2137 without re-running the probe leg);
  post-merge opt-in (step > 0) numbers unmeasured — the sweep is
  pre-attach-probes-base evidence.
- **Quantum disposition**: per-axis fix landed (or, if deferred,
  named here as follow-up with the medium's evidence — never
  silently).

Never remove or soften the picorv32 infeasibility record or the §2.4
trigger note.

## `docs/e6-drt.md`

§7's res-hist paragraph and the cost-table row (`RES_HIST_STEP`)
currently say step 4 is the value. Update to the shipped posture:

- Cost-table row: `RES_HIST_STEP | 4 (opt-in K2 pick; shipped
  default 0) | added per demanded committed cell, soft iterations`
  — also fixes the review's cosmetic note (the term is
  `step · Σ stored demand over the edge's cells`, not "per demanded
  cell").
- §7 paragraph: mechanism description unchanged (formula, gating,
  demand, apply); the constants sentence becomes "`RES_HIST_STEP =
  4` is the K2 sweep pick (`docs/results.md`), shipped **off** by
  default (`RES_HIST_STEP_DEFAULT = 0`) — opt in via
  `--res-hist-step N`; `RES_HIST_CAP = 1 << 20`". Mention the
  per-axis quantum if Step 2 lands it.
- Merge may also bring dev's attach-probes edits to neighboring
  sections — union, don't drop either.

## `docs/status.md`

The "Last updated" header line conflicts at merge; resolution:

- First sentence: `v0.17.0` `drt-res-hist` — mechanism landed
  **opt-in** (`--res-hist-step`, default off pending picorv32-scale
  viability), gcd sweep evidence recorded, §2.4 trigger accepted
  with displacer rip-up named as follow-up, picorv32 legs
  infeasible.
- `Previous:` chain: dev's `v0.16.2` `drt-attach-probes` sentence
  verbatim (it already carries the v0.16.1-and-earlier chain — do
  not duplicate or drop entries). Only the header line conflicts;
  no table rows were touched by either side.

## `docs/e6-negotiation.md`

Stays "proposal, not implemented" — Mechanisms B/C
(`drt-attach-probes` landed on dev but `drt-provisional-attach` is
still a sibling worktree; flipping the shared header would misstate
them). The §2.4 displacer remains proposal scope; this ticket only
names it as the escalation follow-up. No edit.
