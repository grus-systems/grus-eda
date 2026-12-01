# docs — documentation updates

Each item lands in the commit that produces its evidence — leg
logs and `results.md` subsections commit per completed leg;
prose updates land once at the end (or with the leg that decides
them).

## `docs/results.md` — dated entries, appended per leg

One `### <date> — drt-wave-steer-picorv32: <leg>` subsection per
completed leg, committed immediately:

- **Leg G** (gcd smoke): shared-leg proof, steer counters, any
  divergence from the recorded gcd steered shape.
- **Leg ON** (picorv32 steered): full A/B table vs §1 baseline —
  unrouted census, `route_ms`, `iter_prov`/`iter_progress` tails,
  peak RSS, `steer_paid`/`steer_blocked` per iter, probe class
  counts + negotiation-share delta, crosstab cells, digest.
  Name any new residual classes; do not smooth.
- **Leg OFF** (picorv32 control): same-session route_ms/RSS/iter
  series + literal-match statement.
- **Legs S/C** (conditional): sweep table (price → routed,
  unrouted, route_ms, iter tails, steer sums) + pick rationale +
  confirm numbers.
- Final posture paragraph: decision vs `decision.md` §1,
  residuals (48 h bound outcome, determinism scope, res_hist×steer
  caveat carried over).

## `docs/e6-negotiation.md` §3.4 — landed-design update

Extend the "Measured outcome" paragraph: picorv32 A/B numbers,
sweep pick (or "sweep not run — no signal"), posture. If negative:
say plainly the mechanism does not pay at picorv32 scale and name
the bounded-cost follow-up. Keep the gcd paragraph as history.

## `docs/e6-drt.md`

- Constants table `ATTACH_BLOCK_PRICE` row → note the shipped
  default is `1<<16` and `--attach-block-price` overrides it for
  sweeps (pick in `docs/results.md` if one landed).
- The "Attach-cost-aware steering" paragraph (~L570) → add the
  picorv32 outcome sentence + knob mention; update "Measured on
  gcd" phrasing to reflect both designs measured.

## `docs/status.md`

Last-updated prepend per convention, only once posture is
recorded — name the outcome (opt-in confirmed / default moved /
negative) and the headline numbers.

## `kurena/tasks/drt-wave-steer-picorv32/design/decision.md` §4

Posture outcome + evidence pointers — the task decision doc the
spec requires.

## Not touched

- `README.md` / crate READMEs — `--wave-steer` was never listed;
  `--attach-block-price` is likewise `--help`-discoverable.
- Goldens (`*.reference.json`, routed DEFs) — default stays off ⇒
  unsteered output byte-identical; regenerate via committed
  scripts only if posture flips the default (then
  `generate_drt_ours.sh` legs + probe literal re-pins per
  `drt-provisional-attach` precedent).
