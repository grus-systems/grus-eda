# decision — ship posture (data-backed, card's call)

The spec is explicit: "Gate decision is the card's, not yours" and
"Do not silently change default routing." This file frames the
options and the decision rule; `docs/results.md` supplies the
numbers; the card picks.

**Data observed at resume (2026-12-01 pass 3, mechanism landed at
checkpoint `5c65084` + results draft `dde9e32`, default
`BothParties`):**

- gcd is a clean win on step-0 (unrouted 80→78, zero regressions)
  but step-4 is now **non-monotone under displacer too**:
  `iter_prov` 7165→5628→4622→**5412** — descended 35 % into iter 3
  then rose 17 % at iter 4 (iters 5–8 pending; leg alive). The
  both-parties tail rose every iteration to 9788.
- picorv32 s0 is a net win with a stranding signature: unrouted
  2137→2113 but **36 individual regressions** against 60 rescues;
  `iter_prov` drops ~29 % onto a new ~269–270k plateau (vs flat
  378248) rather than descending to 0.
- picorv32 s4 (the triggering leg) shows the same non-monotone
  shape: `prov` 378248→329408→**386294** — rose at iter 3 while
  `bad` fell; `failed` climbs 62→92→114. Both-parties s4 was
  already recorded infeasible; the leg is still running detached
  (~14.5 h, iter-4 search in progress).

Emerging shape — **the §2.4 trigger symptom is not resolved on
either step-4 leg so far**: `prov` rises mid-tail under displacer
on both designs (+17 % at the observed inflection on each),
while `bad` keeps shrinking — collisions migrate rather than
resolve. If the completed tails confirm non-convergence, the
honest verdict is that displacer rip-up does **not** fix the
herd oscillation it was designed for; the recommendation then
defaults to **flag** (mechanism stays opt-in, default unchanged)
— stated explicitly with the full vectors, per the review memo.
**always-on** remains ruled out by the picorv32 s0 stranded-victim
diff regardless. The final recommendation waits on the two
in-flight legs — `steps.md` Steps 1–3.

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

**Non-convergence branch (check first — the memo's explicit
ask).** If the completed step-4 `iter_prov` tails under
displacer are non-convergent on the measured designs — i.e. the
vector does not descend to ~0 / a clearly lower plateau, and the
observed mid-tail rises (gcd iter-4 4622→5412; picorv32 iter-3
329,408→386,294) are not reversed by iters 5–8 — then the §2.4
trigger symptom is *not* resolved by the mechanism. In that case
recommend **flag** and say so explicitly with the full vectors:
the displacer rule is real, pinned, and measurable, but it does
not fix the oscillation it was designed for; it stays opt-in via
`--ripup-mode` and the default stays `BothParties`. This branch
does not require unrouted to regress — non-convergence of the
trigger metric alone defeats the res-hist-only rationale.

Pick **res-hist-only** if (and only if the non-convergence branch
does not fire):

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

- the step-4 `iter_prov` tails are non-convergent under displacer
  (the non-convergence branch above — the expected outcome given
  the iter-4/iter-3 rises already recorded), OR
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
