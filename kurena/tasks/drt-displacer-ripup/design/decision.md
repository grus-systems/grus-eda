# decision — ship posture (data-backed, card's call)

The spec is explicit: "Gate decision is the card's, not yours" and
"Do not silently change default routing." This file frames the
options and the decision rule; `docs/results.md` supplies the
numbers; the card picks.

**Data observed at resume (2026-12-01, mechanism already landed at
checkpoint `5c65084` with default `BothParties`):**

- gcd is a clean win on both measured legs so far: s0 unrouted
  80→78 with zero regressions; s4 `iter_prov` tail descending
  (7165→5628→4622 partial) where both-parties *rose* to 9788.
- picorv32 s0 is a net win with a stranding signature: unrouted
  2137→2113 but **36 individual regressions** against 60 rescues;
  `iter_prov` drops ~29 % onto a new ~269–270k plateau (vs flat
  378248) rather than descending to 0.
- picorv32 s4 (the triggering leg) is only partially measured:
  `prov` 378248→329408→386294 — still rising at iter 3 under
  displacer; both-parties s4 was already infeasible.

Emerging shape: **always-on is unlikely to clear its bar** ("no
measured regression anywhere" — picorv32 s0 has 36 stranded
nets), **res-hist-only is weakened but not dead** (step-0 stays
bit-identical by construction, and gcd s4 — the leg that actually
completed — improves; the picorv32 s4 counter-evidence is partial
and both-parties-infeasible). **flag** (keep `BothParties` default,
mechanism opt-in via `--ripup-mode`) is the fallback if the card
wants the A/B surface without a posture commitment. The final
recommendation waits on the gcd s4 re-run and the picorv32 s4
state at finalize — `steps.md` Steps 1–4.

## Postures

| posture | `MazeConfig::default().ripup` | step-0 route | step-4 route | CLI |
|---|---|---|---|---|
| **not at all** | `BothParties` (revert mechanism or leave flag unused) | unchanged | unchanged | flag stays, documented as experimental |
| **flag** | `BothParties` | unchanged | unchanged unless `--ripup-mode` passed | `--ripup-mode {both-parties,displacer,res-hist}` |
| **res-hist-only** | `ResHistOnly` | **unchanged** (`res_hist_step=0` → both-parties) | displacer | same flag; default couples to `--res-hist-step` |
| **always-on** | `Displacer` | **changes** (gcd digest moves) | displacer | flag becomes documentation of the default |

This ticket ships the **flag** posture by construction: default
`BothParties`, all three modes reachable. The card decides whether
to flip `MazeConfig::default().ripup` (and the CLI
`default_value_t`) to `ResHistOnly` or `Displacer` after the A/B
tables exist — a one-line change plus a digest re-pin if step-0
moves.

## Decision rule (what the data must show)

Pick **res-hist-only** if:

- gcd step-4 `iter_prov` tail flattens or drops vs both-parties
  (the §2.4 trigger symptom improves), AND
- unrouted does not regress on any measured leg, AND
- step-0 is bit-identical under `ResHistOnly` (it is by
  construction — `res_hist_step=0` resolves to both-parties; the
  pin in `tests.md` §3c proves it).

This is the attractive posture: it targets exactly the leg that
motivated the ticket (step-4 picorv32/gcd) while leaving the
shipped step-0 route untouched — "default routing not changed"
satisfied *and* the mechanism lands where the problem is.

Pick **always-on** if:

- displacer improves or matches both-parties at **step-0** too
  (unrouted ≤, `iter_prov` tail no worse, `route_ms`/RSS not
  regressed), AND
- the step-0 digest move is accepted as a legitimate re-pin
  (goldens regenerate via committed scripts).

Always-on is a bigger claim — it changes every route, not just
res-hist ones — so the bar is "no measured regression anywhere,"
not "step-4 improved."

Pick **flag** (keep `BothParties` default, mechanism opt-in) if:

- displacer helps step-4 but the help is modest or design-specific
  (gcd improves, picorv32 step-0/step-4 does not), OR
- victim-stranding shows up as unrouted regressions on some legs
  but not others — the mechanism is real but not a clear win, so
  it stays available without becoming the default.

Pick **not at all** if:

- displacer is strictly worse (victim-stranding dominates: unrouted
  rises, `iter_prov` tail does not improve, or `route_ms`/RSS
  regress) on the legs that could be measured, OR
- picorv32 step-4 remains infeasible under both modes so the
  triggering symptom cannot be re-measured — then the honest
  outcome is "mechanism implemented, measured where possible,
  insufficient evidence to flip; stays opt-in or is dropped."

## What "honest negative" looks like here

The spec allows it: "If measurements show the displacer posture is
strictly worse (victim-stranding dominates), report that and leave
it unmerged-by-default — an honest negative is a valid outcome."
Concretely: keep `RipupMode`/`--ripup-mode` (the A/B surface is
already built and pinned), record the regression in
`docs/results.md`, recommend **flag** or **not at all** in the card
memo, and let the card decide whether the enum stays as dead
opt-in code or is reverted. Do not delete the mechanism to make
the negative look cleaner — the pins prove it works; the data says
whether it should ship.

## Default-routing invariant

Whatever the card picks, this ticket's *merged* state must satisfy:

- `MazeConfig::default().ripup == RipupMode::BothParties` **unless**
  the card explicitly approves a posture flip in the same change —
  and then only `ResHistOnly` (which cannot move step-0) or
  `Displacer` (which re-pins `GCD_ROUTE_DIGEST` via the committed
  scripts).
- `OccMode::Disabled` byte-identity under every `RipupMode`
  (`tests.md` §3b).
- `cargo test --workspace --profile verify` + clippy `-D warnings`
  green (`workflow.toml`).

## Files

- `docs/results.md` (the A/B tables this decision reads — `measurement.md`)
- `kurena/tasks/drt-displacer-ripup/design/decision.md` (this file)
- `crates/grus-eda-core/src/drt/maze.rs` (`MazeConfig::default` — only if the card flips posture)
- `crates/grus-eda/src/main.rs` (CLI `default_value_t` — same condition)
