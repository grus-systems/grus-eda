# drt-neg-wave-postb1 — Docs

## docs/results.md

One entry dated at completion, containing:

- **Phase A tables** (the deliverable): `NW|` aggregates —
  class split (`ripupable`/`window_exhausted`/
  `pocket_geometric`/`unattributed`) overall and per
  `neg_wave*` cause, wall-kind histograms (`pinwall`/
  `pocketwall`), ext/surv/att coverage, `WallClass`
  multiset, attempt-status histogram, `ripup src`/`wex cov`/
  `wex w4cov` sub-axes, and the `NW| w4` census — with sums
  checked against the `neg_wave*` cells.
- **Phase A non-regression statement**: all four legs
  reproduced Step-0 literals byte-identically except added
  `NW|` lines on the s4 legs (digests + DEF xxh3 + every
  census line).
- **Pre-B1 vs post-B1 comparison**: `WX|` bucket split,
  `WB|` owner composition, `WE|` window outcomes — which
  classes grew (`neg_wave` +199, attributed bucket +186,
  `pocket_clean` flat at 288) and which mechanism inputs
  cover them.
- **The w4/K5 answer, explicit**: `NW| w4` would-fire census
  per displacer posture; if D2 shipped, the K1–K5 clause
  results and keep/revert outcome; if not, the Phase-A
  marginal-landscape read and why w4 was/wasn't justified.
- **Decision**: which `decision.md` branch fired and the
  numbers that selected it.
- **Phase B outcome** (if shipped): mechanism name, bounded
  shape, per-posture before/after for `neg_wave*`/
  `neg_attach_stub` pins/nets, total unrouted, `route_ms`
  delta, `WE|`/`WX|` deltas, DRC + antenna deltas (same-rule
  instance deltas disclosed per the card-#135 standard),
  determinism result — or the named residual + kill
  evidence if D1.
- Explicit "what was run" list (leg names, serial order,
  prove-red steps) per AGENTS §7.9.

## docs/e6-drt.md §7 (census fields)

Add the two `AttachPinRecord` fields (`attempt_iters`,
`pre_attach_fail_iters`) and the `NW|` wave-neg census to
the observational-records paragraph — same write-only,
never-in-`RouteDb`, never-hashed contract as the existing
attach census. If Phase B ships, add the mechanism in the
same style as the ext-window/`extend_clean_miss` entries.

## docs/e6-negotiation.md

- Phase A: one paragraph naming the residual composition
  (rip-up-able / window-exhausted / pocket-geometric /
  unattributed split + dominant wall kind/source + the w4
  census) — this is the negotiation-loop evidence the doc
  exists to accumulate.
- Phase B (if shipped): mechanism paragraph — what moves,
  the displacer gate, the budget, measured deltas (for D2:
  the K1–K5 table). If D1: named-residual paragraph
  instead.

## docs/status.md

Update the E6 residual line: `neg_wave*` counts and
composition on picorv32 s4+displacer at the new HEAD; note
whether a bounded mechanism shipped, the w4 question's
answer, or the residual is named.

## Committed extracts

- `tests/designs/picorv32/picorv32.drt.neg-wave-postb1.baseline.s4.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-postb1.s4.log`
- `tests/designs/picorv32/picorv32.drt.neg-wave-postb1.default.log`
- `tests/designs/gcd/gcd.drt.neg-wave-postb1.baseline.s4.log`
- `tests/designs/gcd/gcd.drt.neg-wave-postb1.s4.log`
- `tests/designs/gcd/gcd.drt.neg-wave-postb1.default.log`

(plus `*.neg-wave-postb1.w4.*.log` variants if D2 ships and
is kept or reverted-with-evidence — the `= 4` legs' extracts
are the K-gate record either way.)

Extracted from green runs only (probe report + `AR|` sections
on all legs; `WB|`/`WX|`/`WE|`/`WD|`/`NW|` sections on the s4
legs + leg summary); `runs/` scratch never committed.

## Version

`Cargo.toml` `[workspace.package] version` `0.18.16 →
0.18.17` (patch — observational records + at most one
bounded mechanism) in the last code commit, per the
standing versioning rule. Exception: a D2 revert leaves
routing byte-identical but Phase-A census code still ships
→ the bump still applies (code changed).
