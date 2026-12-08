# n7-model-semantics — overview

Task: `n7-model-semantics` · Stage: PLANNING · Workspace `0.18.17`.

## Problem

`n7-cyclic-convergence` (merged 2026-12-08, measurement-only) proved
the picorv32 `inst_feed_total_w` overshoot is **not** an iteration-scheme
defect: the iterated `{prob_one, eff_toggles}` map's estimated fixed
point sits ~+37 % over OpenSTA, and every bounded iteration lever
(sweep cap, update order, damping, init) was measured and disqualified.
The residual was renamed to **model semantics inside the iterated map**
with three candidate mechanisms in suspicion order:

- **(a) seq-copy clip ratchet** — `eff_toggles.min(seq_clip_eff)` on
  `ff` sequential copies (`activity.rs` ~L549) clipping densities that
  then propagate around the 6,061-node seq-feedback SCC.
- **(b) comb prob/sensitivity map** — `bool_expr::prob` /
  `sensitivity` under input independence may over-count reconvergent
  activity inside the SCC (Combinational group feed is +44.7 % vs
  OpenSTA; Sequential only +5.9 %).
- **(c) unknown-supplies-`{0,0}` rule** — inputs with no resolved
  activity supply stored `{P=0, d=0}`; OpenSTA may resolve some of
  them differently.
- Also untested: **O-jacobi** update order (the deferred conditional
  leg from run #131 — its trigger never fired).

Power outputs alone cannot discriminate these — no per-pin OpenSTA
*activity* golden exists (per-instance *power* does:
`*.irdrop.inst_power.components.tsv`). This ticket runs bounded
**model-variant legs**: each variant changes exactly one model element,
everything else shipped, and reports whether `inst_feed_total_w` moves
toward OpenSTA by a pre-registered share of the gap.

## Phase A — discriminating legs (measurement only)

1. **Ephemeral instrumentation** — a `/tmp` patch to `activity.rs`
   adding env-gated model knobs (`GRUS_SEQ_CLIP`,
   `GRUS_UNKNOWN_SUPPLY`, `GRUS_CYCLIC_ORDER=jacobi`,
   `GRUS_CYCLIC_MAX_SWEEPS`, `GRUS_MODEL_DUMP`, `GRUS_MODEL_COMB`),
   reverted before commit. Spec: `phase-a.md`.
2. **L0 baseline** — re-measure `ours_base` and the candidate census
   (clip bindings, unknown readers, SCC membership, still-moving set).
   The census reproducing `cyclic_unconverged = 5,922` / giant SCC
   6,061 is the consistency gate.
3. **Model-variant legs on picorv32** — A-clip (off + relaxed bound),
   A-unknown (two supply semantics, gated on the census), A-jacobi,
   and A-comb (conditional probe) per `legs.md`.
4. **Verdict gate** — `element-named` iff a variant moves
   `inst_feed_total_w` toward OpenSTA with `s ≥ 0.20` *persistently*
   (survives the cap-2048 discriminator — the D05 trap guard) **and**
   gcd stays green. Otherwise `model-mismatch-deepened` with a
   sharpened named residual. Pre-registered in `decision.md` before
   any leg runs.

## Phase B — conditional bounded fix

Only on `element-named`: ship the single best variant as one bounded
model change in `activity.rs` (no env gate), with picorv32 feed moving
toward `1.439582e-2 W` by a real margin, gcd `+0.5 %`-class control,
E8 `irdrop.rs` gate green on both designs, golden re-pins with
prove-red, and a same-commit version bump. On `model-mismatch-deepened`
the landing is measurement-only: legs table in `docs/results.md`,
sharpened residual in `docs/status.md`, no `crates/` change.

## Docs of record

- `docs/results.md` — the N7 entries (2026-12-01 cyclic propagation,
  2026-12-03 compiled evaluators, 2026-12-08 cyclic-convergence
  attribution) and every leg of this ticket must land here.
- `docs/status.md` — the N7 row; updated to reflect the outcome.
- `kurena/tasks/n7-model-semantics/spec/{goal,acceptance}.md` — the
  contract this design implements.

## Files

Design-doc scope only (implementation touches are declared per-file in
the sibling docs):

- `kurena/tasks/n7-model-semantics/design/` — this document set.
- `crates/grus-eda-core/src/activity.rs` — Phase-A ephemeral
  instrumentation (reverted) and the conditional Phase-B fix site
  (`eval_producer` seq arm ~L539-556, unknown-supply reads ~L486-555,
  `cyclic_fixed_point` sweep loop ~L727-796).
- `crates/grus-eda-core/src/bool_expr.rs` — read-only reference for
  the comb-map element; Phase A probe may call `const_eval` /
  `prob` / `sensitivity`, never modifies.
- `crates/grus-eda-core/src/power.rs` — untouched unless Phase B needs
  a diagnostic (avoid).
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, Phase
  B only.
- `tests/designs/{gcd,picorv32}/` — regenerated E8 ours artifacts,
  Phase B feed-move only; Phase A writes to `/tmp`.
- `Cargo.toml`, `Cargo.lock` — Phase B version bump only.
- `docs/results.md` — always. `docs/status.md` — always (residual
  text). `docs/roadmap.md` — only if N8 text changes.
