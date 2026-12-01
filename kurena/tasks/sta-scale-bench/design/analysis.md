# sta-scale-bench — analysis & deliverables

> **Status**: landed in `6951c06`; the results.md entry implements this
> method (linear-to-mildly-sublinear wall, borrowing structurally `x1`,
> labelled 100k extrapolation). Revision 2 (`review-fixes.md`) corrects
> two figures in that entry — the scaling-law conclusions are
> unaffected.

## What the numbers must answer

1. **Where does wall go at scale?** Phase split per size
   (`measurement.md`). Expected candidates, in suspicion order:
   `sta.eval.walk` (arc evals incl. borrow), `sta.prepare.graph`
   (build_graph + usefulness fixpoint), `sta.prepare.levels` (Kahn),
   `sta.load.def` + untimed DEF→graph glue, `collect_endpoints`
   (inside `sta.eval.endpoints`).
2. **What is the scaling law?** Fit wall vs each candidate independent
   variable — cells, latches, nets, endpoints, pins — not just cells.
   Method: sizes are ~4× apart, so per-step ratio `t(i+1)/t(i)` vs
   size ratio gives a local exponent `log(ratio_t)/log(ratio_size)`;
   report it per step and the log-log slope across all sizes. State
   the law as e.g. "linear in endpoints+arcs (exponent ≈1.0)" or
   "superlinear in latch count (≈1.4)" — whichever the data says.
   A single-exponent fit hides mixed drivers; if wall ≈ a·cells +
   b·endpoints fits better than a·cells^p, say that instead.
3. **Borrowing-iteration evidence.** By construction (verified in
   recon): `eval_sta` is one levelized pass; latch `D→Q` borrow is
   inline per-arc work, not iteration; `run_sta_partitioned` gives
   exactly 1 eval class for our SDC. Evidence to cite in results.md:
   - `sta.eval.walk x1` (and `x1` on all eval phases) in every run's
     phase report — the iteration count is literally 1.
   - `graph.latch_borrow.len()` ≈ latch count — borrow arcs processed
     once each inside the single walk; per-arc cost is constant, so
     borrow work scales linearly with latches *by construction*, and
     the measured phase times confirm no superlinear term appears.
   - The only real iteration (`build_graph` usefulness fixpoint) is
     bounded by clock-net depth, not latch count — its share shows in
     `sta.prepare.graph`, flat-ish vs latch count.
   - Honest caveat to write down: this measures *borrow arc
     throughput*, not cyclic latch re-convergence — our engine rejects
     cyclic latch logic (`topological_levels` bail), so "iterations"
     in the OpenSTA sense do not exist here. If a reviewer expects an
     iteration count, the answer is "structurally 1; see code refs".
4. **~100k-cell extrapolation** — labelled *extrapolation*, never
   presented as measured. Use the fitted law (or the most conservative
   of {linear-in-arcs, best-fit-power}) to predict wall + RSS at
   100k cells; also compare against the jpeg anchor (61,569 cells,
   ~1 latch — `docs/benchmarks.md`) as a same-scale sanity point.
   State assumptions (same cell mix, same SDC shape, warm cache,
   release binary, no swap).

## benchmarks.md section

Add a compact "STA scale — latch-heavy" block to `docs/benchmarks.md`:

- Table mirroring the results.md numbers (size/cells/latches/endpoints/
  wall/RSS) — benchmarks.md links back to the results.md entry for
  provenance (its rule: every number traces to a results entry).
- One-line scaling-law statement + the labelled 100k extrapolation.
- Note the fixture provenance (synthesized vs generated) and that
  zero-wire is the measured mode.
- Keep it small — this is a bound for planning, not a regression table.
  The per-design test table above it stays untouched.

## results.md entry

Per `measurement.md` skeleton. Additionally record:

- Probe outcome (Path A vs Path B, exact blocker if B).
- The untimed-residue number and what was done about it.
- Any divergence between achieved and target sizes.
- Explicit "what was not run" list (SPEF s2–s4, control leg, cold
  cache) — AGENTS verification discipline.

## Non-goals (state in results.md)

- No OpenSTA golden comparison — bench, not correctness.
- No cyclic latch structures — engine rejects them; feed-forward only.
- No placement-parasitic or SPEF scaling claims beyond the optional
  s1 leg — zero-wire is the headline.
- No multi-corner / partitioned-path coverage — single ideal clock,
  single eval class by design.
