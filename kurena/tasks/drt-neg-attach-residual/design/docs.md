# drt-neg-attach-residual — Docs

## docs/results.md

One entry dated at completion, containing:

- **Phase A tables** (the deliverable): per-pin `AR|`
  aggregates — `skip_dom` histogram, `offer_cls` histogram,
  `ext_hit`/`ext_moved`/`wall_cls` distributions, and the
  `retryable`/`structural`/`migrant` class counts with their
  sum checked against the 458-pin `neg_attach_stub` cell.
  Include the migrant `first_attach_iter` distribution.
- **Phase A non-regression statement**: all four legs
  reproduced Step-0 literals byte-identically except added
  `AR|` lines (digests + DEF xxh3 + every census line).
- **Decision**: which `decision.md` branch fired and the
  numbers that selected it.
- **Phase B outcome** (if shipped): mechanism name, bounded
  shape, per-posture before/after for `neg_attach_stub`
  pins/nets, total unrouted, `route_ms` delta, `WE|`/`WX|`
  deltas, DRC + antenna deltas (same-rule instance deltas
  disclosed per the card-#135 standard), determinism result
  — or the named residual + kill evidence if D1.
- Explicit "what was run" list (leg names, serial order,
  prove-red steps) per AGENTS §7.9.

## docs/e6-drt.md §7 (census fields)

Add the two `AttachPinRecord` fields (`first_attach_iter`,
`n_pre_attach_fail`) and the `AR|` residual census to the
observational-records paragraph — same write-only,
never-in-`RouteDb`, never-hashed contract as the existing
attach census. If Phase B ships, add the mechanism in the
same style as the ext-window entries.

## docs/e6-negotiation.md

- Phase A: one paragraph naming the residual composition
  (retryable/structural/migrant split + dominant skip/offer
  class) — this is the negotiation-loop evidence the doc
  exists to accumulate.
- Phase B (if shipped): mechanism paragraph — what moves,
  the displacer gate, the budget, measured deltas. If D1:
  named-residual paragraph instead.

## docs/status.md

Update the E6 residual line: `neg_attach_stub` count and
composition on picorv32 s4+displacer at the new HEAD; note
whether a bounded mechanism shipped or the residual is named.

## Committed extracts

- `tests/designs/picorv32/picorv32.drt.neg-attach-residual.s4.log`
- `tests/designs/picorv32/picorv32.drt.neg-attach-residual.default.log`
- `tests/designs/gcd/gcd.drt.neg-attach-residual.s4.log`
- `tests/designs/gcd/gcd.drt.neg-attach-residual.default.log`

Extracted from green runs only (`attach crosstab` + `AR|` +
leg summary sections); `runs/` scratch never committed.

## Version

`Cargo.toml` `[workspace.package] version` `0.18.14 →
0.18.15` (patch — observational records + at most one bounded
mechanism) in the last code commit, per the standing
versioning rule.
