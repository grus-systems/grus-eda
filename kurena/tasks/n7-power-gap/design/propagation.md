# n7-power-gap — Cyclic-cone activity propagation

All changes are inside `crates/grus-eda-core/src/activity.rs`;
`resolve_activity`'s signature, seed order, and `ActivityOverrides`
contract are unchanged (VCD/SAIF/annotation CLI contract untouched).

## Measured model (fixture.md pins every clause)

For a `Default`-origin net with a resolved producer:

- **Combinational** (unchanged): `P_out = bool_expr::prob(expr, P_in)`,
  `d_out = Σ_i d_i · sensitivity_i` — verified bit-exact against
  OpenSTA on the probe (`u_xg/X = 5.5e7`, `u_xh/X = 2.75e7`).
- **Sequential `ff` output** (changed): `P_Q = P_D` verbatim
  (`1−P_D` on `state_var_n` outputs), but
  `d_Q = min(d_D, f_clk)` with `f_clk = 1e9 / period_ns` —
  `sdc.period_ns()`, the same first-clock-row source the existing seeds
  use. Applies in both the Kahn pass and the iteration (mba's
  `d_D = 5e6 < f_clk` makes it inert on every existing golden).
- **Sequential `latch`-only cells**: verbatim `{P, d}` copy kept —
  unmeasured either way, named residual (a transparent latch's output
  can legitimately toggle faster than a clock).
- **Iteration**: cyclic leftovers iterate `{P, d}` to a fixed point.
  Converged → `Propagated` (including `{0,0}` — measured on `u_f1`).
  Ungrounded (cone reaches no resolved seed) → `Unknown {0,0}`
  (measured on toggle/mutual/buf loops). Budget-exhausted
  (non-convergent) → `Unknown {0,0}`.

## Algorithm — `propagate` becomes two phases

```
phase 1 (unchanged): Kahn pass over candidates — resolves every
  acyclic Default candidate exactly as today, seq copies now with the
  ff clip. Leftover Default candidates = members of / downstream of
  sequential cycles (comb graphs are DAGs post-levelization).

phase 2 (new): cyclic_fixed_point(leftover candidates)
  a. grounded[n] for each leftover candidate n: true iff some
     dependency path from n reaches a net whose origin is NOT
     `Default` — i.e. a seed, a Kahn-`Propagated` net, `Constant`,
     `Annotated`, etc. Deps that are `Default` but *not* candidates
     (unresolvable/`function: None`/seq-expression-driven nets —
     doomed to `Unknown`) are neither exits nor continuations.
     Computed by monotone propagation over the same dep edges Kahn
     used (comb → input_nets; seq → data_net), continuing only
     through leftover candidates. Iterated to fixpoint — the graph
     is small (≤ ~7k on picorv32) and the pass is cheap.
  b. Every ungrounded leftover → ResolvedActivity{Some(0.0), 0.0,
     Unknown} immediately: they taint dependents through the normal
     eval-blocking rule, matching OpenSTA's unknown-cone semantics.
  c. Remaining (grounded) leftovers: init {prob_one: Some(0.0),
     eff_toggles: 0.0, origin: Default} — "state starts unknown".
     Converged fixed points are init-independent for the contracting
     maps involved (f0/f1/f3 verified by hand-simulation); {0,0} is
     the conservative choice that cannot fabricate activity.
  d. Worklist iteration (replaces per-sweep full scans). Every
     iterating candidate keeps `origin: Default` — origin flips to
     `Propagated` only in the final sweep, so a cone touched by a
     late `Unknown` can never keep a stale `Propagated` label:
     - queue seeded with all grounded leftovers;
     - pop m, evaluate its producer against CURRENT input values.
       The input rule is relaxed vs Kahn but not fully open: an input
       supplies a value iff `prob_one.is_some()` AND `origin !=
       Unknown` AND (`origin != Default` OR the input is itself a
       leftover candidate — `Default`-in-iteration entries carry live
       iterates; this is the whole point: `u_f0`'s XOR reads `Q`'s
       current `{P,d}`). `Unknown`, `prob_one: None`, `Default`-
       non-candidate (doomed), and unresolvable/eval-`None` functions
       all block;
     - eval failure is *permanent* (Unknown is monotone, prob_none and
       function resolvability are static) → leave value, do not
       re-enqueue; m stays `Default` → `Unknown` via the post-pass;
     - eval success → compare `{P, d}` against the stored iterate;
       on change beyond eps, write and enqueue `dependents[m]`;
     - per-candidate eval budget (below): on exhaustion set
       `{Some(0.0), 0.0, Unknown}` — permanent taint for downstream.
  e. Final sweep: after the queue drains, evaluate every remaining
     `Default` candidate once more. Success → write the value with
     `origin: Propagated`; failure → stays `Default` → the existing
     post-pass converts it to `Unknown {0,0}`. This is where the
     origin label is assigned — never earlier — and it gives cones
     whose inputs settled late (or were budget-exhausted) one last
     consistent read.
```

Per-candidate eval budget: a candidate exceeding it is set
`{Some(0.0), 0.0, Unknown}` mid-iteration — tainting downstream through
the normal eval-blocking rule — and counted in
`cyclic_budget_exceeded`.

## Convergence eps and budget

- Change test: `|ΔP| > 1e-12 || |Δd_per_s| > 1e-9·max(1, d_per_s)` —
  densities are ~1e6–1e8, probs in [0,1]; geometric convergence
  crosses this quickly. Values are stored as `eff_toggles` (= d·window);
  compare in density units to keep `window_s` out of the eps.
- Budget: per-candidate eval count cap. Convergent cones need
  O(cone_size × loop_laps); measure the max on gcd/picorv32 during
  implementation and set the cap ~10× above it (starting guess 4096 —
  a 32-bit pipeline ring needs far less). Budget hits are counted in a
  new `ActivityResolution` diagnostic (`cyclic_budget_exceeded`) and
  must be zero on the committed designs — a hit means the cap was set
  too low, not that the design is exotic.
- Worklist (not Jacobi sweeps) so feedforward tails of cyclic cones
  don't re-evaluate every iteration; total evals ≈ O(edges ×
lap-count), expected ≪ 1 % of runtime vs the 28 ms picorv32 baseline.
  Runtime is measured and recorded in results.md either way.

## Taint semantics (unchanged rule, new reach)

Iteration blocks on `Unknown`, `prob_one: None`, and `Default`-
non-candidate inputs — the same taint rule as Kahn, extended only to
let live iterates through. Because ungrounded cones are pre-marked
`Unknown` before iteration, autonomous logic taints its fanout exactly
like OpenSTA (the OR-gate-through-`{0,0}` divergence is impossible:
`{0,0}`-propagated only occurs for *converged grounded* cones, where
OpenSTA also reports `propagated`).

## Diagnostics

- `origin_counts` shifts `unknown → propagated` — the visible result.
- `unresolvable_functions`: count each candidate's eval failure **once**
  (first failure), not per iteration — keeps the counter meaningful.
- New `ActivityResolution.cyclic_budget_exceeded: usize` (mirrored into
  `PowerDiagnostics` only if the CLI/JSON surface wants it — decide at
  implementation; a zero on committed designs is the assertion either
  way).
- `driven_nets_without_activity` in `PowerDiagnostics` drops
  correspondingly — recorded in results.md.

## Edge cases pinned by fixture.md

- `f1`-type contraction → `propagated {0,0}` (not unknown).
- `f0`/`f4`/`f5` → converged values incl. the `f_clk` clip.
- `f2`/`fw`/`fc`/`fb` → `unknown` (ungrounded and/or non-convergent).
- `f3` → one-way dependent of a resolved loop resolves normally.
- `s_p40` → clip and seed both scale with `period_ns`.

## Explicitly out of scope (named residuals)

- Multi-clock `f_clk` per cell (v1 uses the SDC first period — same
  single-domain assumption the existing seeds already make).
- `QN`/`latch` clip semantics (unmeasured; latch keeps verbatim).
- `P ≠ 0.5` clipped-case formula (unconstructed; `min(d_D, f_clk)` is
  the measured rule).
- Comb cycles (impossible post-levelization).
- OpenSTA's mixed `input`/`propagated` labels on degenerate comb rings
  (unreachable for us).
