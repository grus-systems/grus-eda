# docs — documentation updates required by the change

What each doc gains and when. `docs/results.md` entries are written
**per completed leg** during measurement, not batched at the end.

## `docs/e6-negotiation.md` §3.4

- Update the follow-up sentence: the bounded variant is implemented —
  **relative-min attach surcharge** (`SteerSurcharge::RelativeMin`),
  which subtracts the per-round minimum attach offer so uniform
  offer rounds (the all-`ATTACH_BLOCK_PRICE` hard-iter flood) carry
  zero surcharge and degenerate to the unsteered frontier.
- Name the structural bound explicitly: settle count per
  `extend_once` round = A* frontier to
  `min_t(path_t + offer_t − min_offer)` (`phases.pq_pops` /
  `SlowNet.pops`), not a price level.
- Record measured outcome (census, `route_ms` vs 1.5×, iter tails,
  probe share) and the posture decision once `decision.md` §4 is
  filled. Until measurement lands, mark the section "bounded variant
  implemented; measurement in progress" — never claim numbers early.

## `docs/e6-drt.md`

- Search/algorithm paragraph: mention `attach_surcharge_table`
  normalization under `wave_steer`; `SteerSurcharge::{Absolute,
  RelativeMin}`; `--steer-surcharge` CLI; `MazeConfig.steer_surcharge`
  (dead unless `wave_steer`).
- Constants table: `ATTACH_BLOCK_PRICE` unchanged; note the shipped
  steered mode is `RelativeMin` and `Absolute` is the reproduction
  escape.
- Timing/observability: `SlowNet.pops` under `GRUS_DRT_TIMING`.
- State `wave_steer` default status only after `decision.md`
  resolves (opt-in vs default-on).

## `docs/results.md`

Per leg (BG, BP, BO, conditional BA), dated subsection with: exact
test/CLI command, host + contended caveat, unrouted census,
`route_ms`, iter series, `pq_pops`/`SlowNet` settle evidence,
`steer_paid`/`steer_blocked`, peak RSS, probe class counts and
negotiation-share delta, route digest. Include the OFF literals
re-verified by BO and the unbounded-ON baselines for parity.

## `docs/status.md`

- Only if the default flips: update the DRT/steering status line and
  tolerance/gap notes.
- Otherwise: one line that opt-in `--wave-steer` now selects the
  bounded variant (no default change).

## `tests/designs/{gcd,picorv32}/`

- Commit filtered leg log extracts as
  `<design>.drt.wave-steer-bounded.<leg>.log` per completed leg
  (`measurement.md` §5); full logs stay gitignored under `runs/`.

## `kurena/tasks/drt-wave-steer-bounded/`

- `design/decision.md` §4 outcome filled from measured numbers.
- Design docs stay committed as pipeline artifacts.

## Files

- `docs/e6-negotiation.md` — §3.4 bounded-variant paragraph + outcome
- `docs/e6-drt.md` — mechanism/constants/CLI/timing updates
- `docs/results.md` — per-leg dated entries
- `docs/status.md` — posture line (conditional on default flip)
- `tests/designs/gcd/gcd.drt.wave-steer-bounded.*.log`,
  `tests/designs/picorv32/picorv32.drt.wave-steer-bounded.*.log`
- `kurena/tasks/drt-wave-steer-bounded/design/decision.md` — outcome
