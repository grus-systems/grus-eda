# drt-provisional-attach — overview (rev 2, post-review)

Spec of record: `docs/e6-negotiation.md` §3.2–3.4 — Mechanism B of
the negotiated-congestion design. **The mechanism is already
implemented and verified** — commit `39e4065` on this branch landed
`try_pin_paint` pooling, the `!hard && OccMode::Enabled` gate,
tried-set discipline, and the unit/integration pins; gcd and
picorv32 route digests are byte-identical before/after and every
verify leg is green.

This revision scopes the remaining work: the human review rejected
the *record*, not the mechanism ("implementation itself is sound —
keep it as is"). Three doc/test-precision fixes plus one optional-
but-cheap instrumentation that converts the inert result into real
evidence.

## Review memo → work items

1. **MEDIUM — overclaim in `docs/results.md` + `tests/drt.rs`.**
   Both say the foreign-`Net`/`Pin`-only attach-candidate population
   is *empty* on the measured designs. `iter_prov` bit-identity and
   byte-identical route digests prove only that **no provisional
   attach reached commit** — a candidate pooled provisionally and
   then `Reject`-consumed, or pooled and always outscored by a
   clean one, leaves no trace in `RouteDb`. Restate precisely, and
   add the attach-pool census (`stats.md`) so the pool side is
   actually measured on the next census legs.
2. **LOW — three `docs.md`-requested `e6-drt.md` updates missing.**
   Constants-table note, probe-paragraph occupancy-marks
   consequence, unrouted-taxonomy `Unattachable` narrowing —
   enumerated exactly in `docs.md`.
3. **LOW — provisional-ordering unit pin dropped.** `tests.md`
   (rev 1) specified "two foreign-blocked candidates `k_foreign`
   1 vs 2 → `k_foreign = 1` wins"; the landed suite covers
   clean-beats-provisional, Proj-tie, gate, and tried-set but no
   provisional-vs-provisional ordering pin. Add it as a named test
   (`tests.md` §1).

## What the census must answer

The safety invariant (every provisional attach records ≥1
`prov`/`prov_pins` collision at commit ⇒ `iter_prov` moves) makes
`prov_committed == 0` a *falsifiable prediction*: the census
printing `prov_committed > 0` on a run whose `iter_prov` stayed
flat would be an invariant violation, not a rounding issue. The
interesting unknowns are `foreign_pooled` / `prov_painted` /
`prov_rejected`:

- all zero ⇒ the provisional candidate class never arises on these
  designs — Mechanism B is inert *because the population is empty*;
- `foreign_pooled > 0`, `prov_painted == 0` ⇒ foreign-only
  candidates exist but cleans always win;
- `prov_painted > 0`, `prov_rejected > 0`, `prov_committed == 0` ⇒
  pool-then-`Reject` confirmed — Mechanism B fires and the
  fill-level edge case (§3.2) is the residue mechanism.

## Honesty contract (carried + tightened)

- Route behavior is unchanged by this revision: `AttachStats` is
  observational only — never read by a routing decision, never
  serialized into `RouteDb`/`route_digest`. `GCD_OCC_OFF_DIGEST`,
  `GCD_ROUTE_DIGEST`, and every committed golden stay put.
- `docs/results.md` wording states exactly what was measured:
  "no provisional attach committed" — never "the candidate
  population is empty" unless the census prints
  `foreign_pooled == 0`.
- The census counts *events* (a re-pooled candidate counts per
  `try_pin_paint` call), not distinct candidates — documented on
  the struct.
- No version bump: the branch is unmerged, `v0.17.1` has not
  shipped, and this diff is instrumentation + docs + one test —
  no functional/routing change (AGENTS.md §5 bumps on functional
  change; rationale goes in the commit message).

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `AttachStats`,
  `route_one_net`/`try_pin_paint` param plumbing, per-iteration
  aggregation + `drt: attach` timing emission, unit pins.
- `crates/grus-eda-core/src/drt/probe.rs` — `route_one_net` call
  site + `AttachStats` import (throwaway stats; probe occupancy
  carries no `Net`/`Pin` marks so all counters stay 0).
- `crates/grus-eda-core/tests/drt.rs` — the overclaiming doc
  comment reworded; literals unchanged (route is byte-identical).
- `docs/results.md` — the 2026-11-30 entry revised in place
  (unmerged branch): precise claims + census numbers.
- `docs/e6-drt.md` — the three missing updates (`docs.md`).
- `docs/status.md` — verify only; touch only if wording drifted.

Out of scope: any change to the landed mechanism (pooling, gate,
ordering, tried-set, probes); wave-side attach steering (§3.4);
`neg_attach_port`; `geom_*`; `MAX_ITERS`; `Cargo.toml`/goldens
(nothing routed moves).
