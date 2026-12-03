# perf-activity-cyclic — mechanism options and dispositions

Selection rule: the spec freezes iterates ("anything that changes
converged values is out of scope"), so every option is judged on
(bit-identity, expected win, evidence required). The profile
([`profile.md`](profile.md)) supplies the change-density and level-width
data the contingent options need; the choice is pre-registered in
[`decision.md`](decision.md).

## O1 — compiled Shannon evaluators — CHOSEN (primary)

Precompute `prob`/`sensitivity` recursion per unique gate function;
evaluate as an allocation-free arena walk. Bit-identical by
construction ([`mechanism.md`](mechanism.md)). Wins regardless of
change density — it attacks the ~7 µs/eval constant, not the eval
count. No dependence on profile outcome beyond confirmation.

## O2 — input-version eval elision — CONTINGENT (expected rejected)

Per-net `version: u64` bumped on every stored-value write *and* on
`failed` transition; each candidate snapshots dep versions at its last
eval and skips `eval_producer` when all match. Sweep order, change
test, `changes_this`, `cyclic_unconverged` all preserved — a skipped
eval provably reproduces the stored record (same inputs, same pure
function). Cost per candidate per sweep drops to O(#deps) integer
compares.

- Win requires sparse per-sweep change sets. Evidence against:
  `cyclic_unconverged = 5922` is literally `changes_this` on sweep
  512 — ~90% of the live set changed on the *last* sweep, and the
  iterate drift is ~6e-6 relative/sweep (four orders above the 1e-9
  change-test floor), so density is expected flat-high throughout.
- Gate ([`profile.md`](profile.md) rule 2): ships only if
  `mean(dirty_next/live) < 0.3` over the last 100 sweeps **and** O1
  alone misses the wall-time bar. Otherwise rejected by measurement.
- Note: this is *not* the naive worklist — it preserves the fixed
  sweep order and the one-eval-per-candidate-per-sweep bound; the
  gcd >262k regression came from event-driven re-evaluation, which
  this does not do.

## O3 — level-parallel comb eval — CONTINGENT (expected unnecessary)

Comb candidates form a DAG (DEF levelization rejects comb loops). The
existing `order` prefix is a topo order; assign longest-path levels
once, evaluate each level with `rayon` (`par_iter` over level
members), apply results level-by-level in the fixed order.

- Bit-identity: same-level candidates have no dep path between them
  (longest-path leveling), so their inputs are all strictly-lower-level
  (already applied this sweep) or seq/static (untouched during the
  comb phase). `failed[]` propagation matches sequential order because
  a candidate's deps are always in earlier levels. `changes_this` is
  summed deterministically. Seq copies and comb stragglers stay
  serial after the comb region, preserving the comb→seq sweep
  boundary (comb reads previous-sweep seq values — unchanged).
- `rayon` is already a workspace dep — no new dependency.
- Risks: per-level `par_iter` overhead × 512 sweeps in a *debug*
  build; narrow level widths on deep cones; borrow discipline on
  `nets`/`failed` (eval into buffers, apply in order).
- Gate: ships only if post-O1 cyclic wall is still above the agreed
  bound **and** the level-width histogram shows width ≳ cores.
  Otherwise rejected.

## O4 — per-sweep change-density early exit — REJECTED (a priori)

Stopping sweeps when the change fraction/magnitude drops below a bound
changes the iterate at exit ⇒ changes outputs ⇒ spec-out. A bound
tight enough to keep `inst_feed_total_w` inside the N7 tolerances is
the existing `changes_this == 0` test; anything looser needs an
error-propagation argument through `min(d_D, f_clk)` clipping,
`bool_expr` sensitivities, and group totals — none exists, and the
measured drift (~6e-6/sweep, decaying ~1%/64 sweeps) offers no cheap
certificate. The profile's `max_rel_dd` curve documents the decay for
the record; no implementation.

## O5 — naive change-driven worklist — REJECTED (measured)

Already measured **worse**: >262k evals on gcd vs bounded sweeps
(`activity.rs` ~L618 comment, recorded in `docs/results.md` N7). The
event-driven shape re-evaluates a candidate once per input-change
event, so on large cones a candidate is evaluated O(changes) times —
~30× the sweep bound on gcd. This ticket does not re-litigate it;
O1 wins by making each eval cheaper inside the *same* bounded sweep
structure, so the >262k shape never arises.

## O6 — per-candidate eval budget / iterate extrapolation — REJECTED (spec)

Changes converged values (and on picorv32 the sweep-512 iterate *is*
the output) ⇒ explicitly out of scope per `spec/goal.md`. No
implementation; the 20k-sweep overshoot measurement in
`docs/results.md` N7 already showed the iterates' fixed point is *not*
the OpenSTA answer, so extrapolation would also degrade accuracy.

## Summary table

| option | bit-identical | expected win | status |
|---|---|---|---|
| O1 compiled evaluators | by construction | ~5–20× on eval cost | **ship** |
| O2 version elision | yes | ~0–90% of evals, density-dependent | contingent, gate <0.3 |
| O3 level-parallel | yes (level-sync) | ≤ cores× on comb evals | contingent, residual-gated |
| O4 early exit | **no** (iterates move) | n/a | rejected |
| O5 worklist | yes but slower | negative (measured) | rejected |
| O6 extrapolation | **no** | n/a | rejected |
