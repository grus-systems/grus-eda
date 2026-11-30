# docs — documentation updates

## `docs/results.md`

Append a dated entry (same shape as the `drt-attach-probes` /
`drt-res-hist` entries) recording:

- Mechanism summary: Mechanism B landed — `try_pin_paint` pools
  `Proj`+`Access` candidates, foreign `Net`/`Pin`-only refusals
  become provisionally attachable under `!hard &&
  OccMode::Enabled`, ordered `(k_foreign > 0, score,
  Proj-before-Access, original order)`; `Obs`/`ObsPin` stay hard;
  tried-set discipline per spec.
- **Probe re-measurement** (the acceptance headline): picorv32
  `drt::probe` before/after — `neg_attach_stub` count, total
  negotiation share, full class table; name any new residual
  classes. State explicitly which legs actually ran vs. deferred.
- **Census**: unrouted nets/pins gcd + picorv32 before/after.
- **Cost**: `route_ms`, peak RSS (`GRUS_DRT_MEM=1`), and
  hard-iteration wall time (`GRUS_DRT_TIMING=1`, serial arm) on
  both designs.
- **Moves**: `GCD_ROUTE_DIGEST` old→new, `GCD_OCC_OFF_DIGEST`
  unchanged (the byte-identity proof), probe literals, golden
  DEF delta class.
- **Residuals**: the named `close_self_spacing` foreign-blocked
  fill edge case if observed; §3.4 wave steering and §2.4
  displacer fallback carried as follow-ups; picorv32 literal
  staleness if legs were infeasible.

## `docs/e6-drt.md` §7

- **Attach paragraph** (~L496–503): the "`try_pin_paint` re-scans
  against live occupancy … the strict `fill_blocked` verdict …
  refusing any candidate" text is now stale — rewrite for the
  soft/hard contract: foreign `Net`/`Pin`-only refusals pool as
  provisional candidates in soft `Enabled` iterations (gated
  `!hard && mode == Enabled`), `Obs`/`ObsPin` remain immovable,
  candidate order `(k_foreign > 0, score, Proj-before-Access,
  original order)`, score = `(OCC_PENALTY + hist·HIST_STEP)·
  k_foreign + res_hist.step·Σcells`, tried-set discipline, and
  the commit-time `probe_collisions` → re-queue safety invariant.
- **New Mechanism B paragraph** beside the Mechanism A
  (`ResHist`) paragraph (~L713–737): name `docs/e6-negotiation.md`
  §3 as the spec, state the gate, pooling, scoring, tried-set,
  and invariant; note attach demand feeds the same `ResHist`
  through `record_hits → demand(h)`.
- **Constants table** (~L578): no new constants — the score
  reuses `OCC_PENALTY`, `HIST_STEP`, `res_hist.step`; add a row
  or note only if the table enumerates per-mechanism knobs.
- **Probe paragraph** (~L786–804): add one sentence — the probe
  occupancy carries no `Net`/`Pin` marks, so `k_foreign` is
  always 0 and provisional attach never engages there; probe
  `route_one_net` output is byte-identical and class movement
  reflects only the changed unrouted input set.
- **Unrouted taxonomy** (~L771): `Unattachable`'s meaning narrows
  to "no candidate cleared even provisionally" — update the
  parenthetical if it claims the old semantics.

## `docs/status.md`

- `Last updated` header → `v0.17.1` `drt-provisional-attach`:
  one-paragraph summary in the established style (mechanism,
  gate, ordering, invariant, headline measured numbers,
  byte-identity pins, deferred items); prepend to the `Previous:`
  chain.
- E6 table row: update the unrouted/residual wording with the
  post-change census and named residuals — keep the "research
  router, not production sign-off" framing.

## `docs/e6-negotiation.md`

- Status header (currently "proposal, not implemented — rev 5"):
  update to reflect landed state — Mechanism A shipped opt-in
  (`RES_HIST_STEP_DEFAULT = 0`), Mechanism B + the §3.1 probe
  prerequisite landed as `drt-provisional-attach`; §2.4
  displacer fallback and §3.4 wave-side attach steering remain
  the named follow-ups. Keep the rev history; do not renumber —
  the spec text (§3.2–3.4) is unchanged and stays the contract.
- Note the `goal.md` "rev 4" vs doc "rev 5" citation drift in the
  results entry or commit message, not by editing history.

## `Cargo.toml`

- `[workspace.package] version` 0.17.0 → 0.17.1 — same commit as
  the functional change (AGENTS.md §5; patch bump: feature in
  0.x).
