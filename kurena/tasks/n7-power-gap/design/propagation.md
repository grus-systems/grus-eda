# n7-power-gap — Cyclic-cone activity propagation (as landed)

This file now documents the algorithm that actually landed in
`crates/grus-eda-core/src/activity.rs` (the earlier draft described a
worklist + per-candidate eval budget; the implementation uses bounded
Gauss-Seidel sweeps and a `cyclic_unconverged` diagnostic instead). The
review follow-up does **not** change this code; it only tightens the E8
gate and re-measures the annotated path.

`resolve_activity`'s signature, seed order, and `ActivityOverrides`
contract are unchanged — the VCD/SAIF/annotation CLI contract is intact.

## Measured model (fixture.md pins every clause)

For a `Default`-origin net with a resolved producer:

- **Combinational**: `P_out = bool_expr::prob(expr, P_in)`,
  `d_out = Σ_i d_i · sensitivity_i` — bit-exact vs OpenSTA on feedforward
  cones (`mba`, `mbs` comb values).
- **Sequential `ff` output**: `P_Q = P_D` verbatim (`1−P_D` on
  `state_var_n`), `d_Q = min(d_D, f_clk)` with `f_clk = 1e9 /
  period_ns` (`Sdc::period_ns`, the same first-clock-row source the seeds
  use). Applies in both phases; inert wherever `d_D ≤ f_clk` (all `mba`
  values).
- **Sequential `latch`-only cells**: verbatim `{P, d}` copy — unmeasured
  either way, named residual.
- **`Unknown` inputs supply `{0,0}`**, they do not taint the gate —
  measured on picorv32 (`_08242_/X` reports `propagated` while its
  `cpuregs[0]`-sourced `A0` is `unknown`). Only `prob_one: None` and
  non-viable `Default` inputs block.

## Algorithm — `propagate` = two phases

**Phase 1 (Kahn, unchanged order/rules + clip).** Candidates are
`Default` nets with a resolved producer (`comb_funcs` or `seq_funcs`).
`indeg` counts candidate→candidate deps only; the `BTreeSet` queue pops in
`NetId` order. `eval_producer` uses the strict input rule (`origin !=
Default` supplies; `Unknown` supplies its stored `{0,0}`). Success writes
`Propagated`; `Unresolvable` counts once per candidate in
`unresolvable_functions`; `Blocked` stays `Default`.

**Phase 2 (`cyclic_fixed_point`).** Leftover `Default` candidates after
Kahn are members of/downstream of sequential feedback loops (comb graphs
are DAGs post-levelization).

1. **Groundedness fixpoint** — `grounded[n]` iff some dep path reaches a
   non-`Default` origin, continuing only through leftover candidates.
   `Default` deps that are not candidates (doomed to `Unknown`) are
   neither exits nor continuations.
2. **Ungrounded → `Unknown {0,0}`** immediately (autonomous toggle /
   `Q→D` / buf loops), matching OpenSTA's unknown-cone semantics.
3. **Grounded → reset to `{0,0}`** ("state starts unknown"); converged
   fixed points of the contracting maps are init-independent (measured on
   `mbs`).
4. **Gauss-Seidel sweeps** in comb→comb dependency-topological order
   first, then `NetId` order — comb logic is a DAG, so each sweep solves
   comb logic exactly given current sequential iterates (the flop-cut
   fixed point). `NetId`-only order diffused ~1 hop/sweep on picorv32.
   Per sweep: one `eval_producer` per live candidate with the relaxed
   input rule (`Default` supplies iff it is a non-failed candidate —
   live iterates). Change test in density units: `|ΔP| > 1e-12 ||
   |Δd| > 1e-9·max(1, d_new)` (`window_s` kept out of the eps). Stop on a
   no-change sweep or at `CYCLIC_MAX_SWEEPS = 512`.
5. **Cap behavior** — candidates still moving at the cap keep their last
   iterate and are counted in `cyclic_unconverged` (not zeroed, not
   `Unknown`: OpenSTA resolves these cones; zeroing would fabricate a
   result). gcd converges in 34 sweeps (`unconverged=0`); picorv32 hits
   the cap with `unconverged=5922`.
6. **Final labeling fixpoint** — `doomed` = sweep-loop permanent
   failures ∪ candidates whose producer can never supply a value
   (broken function, `prob_none`, or doomed `Default` input), propagated
   along `dependents` to a fixed point. Doomed candidates keep `Default`
   for the post-pass `Unknown` fill; every survivor evaluates once more
   and takes `Propagated`. No `Propagated` label survives on a cone that
   lands `Unknown`.

Post-pass: every remaining `Default` → `Unknown {0,0}`
(`prob_one: Some(0.0)` — matches the golden's printed `0.000` and keeps
`when` literals expressible at weight 0).

## Diagnostics (landed)

- `ActivityResolution.cyclic_unconverged` → `PowerDiagnostics.
  cyclic_unconverged` → CLI `power:` stderr line (`... {} cyclic
  activity candidates unconverged at the sweep cap`) and `--json`.
- `origin_counts` shifts `unknown → propagated` on grounded cones; gcd
  AFTER `propagated=233 unknown=0`, picorv32 `propagated=6539
  unknown=64` (the 64 genuinely ungrounded `cpuregs[0]`/`_00098_`–
  `_00129_` autonomous hold loops — parity with OpenSTA, not a gap).
- `driven_nets_without_activity` drops correspondingly (picorv32 = 64).

## Measured residual (named, not fixed here)

picorv32's cyclic cones converge geometrically but too slowly for the
512-sweep cap, and their iterates **rise** with sweep count: a
20,000-sweep experiment totalled `1.9727e-2 W` vs the 512-sweep
`1.6898e-2 W` and OpenSTA `1.4396e-2 W`. The overshoot is a property of
the iterated map's fixed point (the `min(d_D, f_clk)` clip ratchet), not
cap truncation; the cap keeps the smaller (closer) iterate. This is the
remaining `−17.4 %` `inst_feed_total_w` term. Closing it needs a
different iteration/model, sequenced as a follow-up — not this ticket.

## Performance note (accepted residual)

The picorv32 cyclic phase costs seconds-scale time: ~512 sweeps × ~6.6k
candidates, ~23 s standalone debug `grus-eda power` (the
`test_n7_power_decomposition` diagnostic measured 41.5 s for both
designs). This is acceptable for the ticket because correctness gates
are green and microbenchmarks are unaffected, **provided** the number is
documented in `docs/results.md`. Follow-up named: worklist/early-exit
iteration (evaluate only candidates whose inputs changed, with a
per-candidate budget) under N8/performance — see `steps.md`/`docs.md`.

## Explicitly out of scope (named residuals)

- Multi-clock `f_clk` per cell (v1 uses the SDC first period).
- `QN`/`latch` clip semantics (unmeasured; latch keeps verbatim).
- `P ≠ 0.5` clipped-case formula (unconstructed; `min(d_D, f_clk)` is the
  measured rule).
- Comb cycles (impossible post-levelization).
- The picorv32 cyclic fixed-point overshoot and the sweep-cap runtime —
  both named above, both follow-ups.
