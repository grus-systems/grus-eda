# sta-scale-bench — instrumentation (conditional)

Default: **no functional code changes.** Existing `timing::phase`
scopes + `GRUS_PHASE_TIMING` cover the bench. The one exception found
in recon is generally useful enough to commit; anything beyond it needs
a measurement that demands it.

> **Landed (6951c06)**: the parity scope went in as exactly **+2
> lines** (`let t_cpar = timing::phase(...)` + `drop(t_cpar)`), not
> the ~3 estimated below; version bumped 0.17.1 → 0.17.2 in the same
> commit. Post-measurement residue check: untimed residue is a flat
> ~5–35 ms across all sizes (<1.5% of wall at s3/s4) → decision rule
> resolved as "done, no more instrumentation" (see
> `measurement.md` for the revision-2-corrected figures).

## Commit: `sta.prepare.clock.parity` phase scope

`crates/grus-eda-core/src/sta/analysis.rs` ~line 2918:

```rust
let (ideal_par, clock_domain) = ideal_clock_parity(&cx, &levelized);
```

`ideal_clock_parity` walks every level × every incoming arc — an
O(V+E) pass comparable to `sta.eval.walk` itself, currently invisible in
the phase report. On 50k-cell designs this could be a real untimed
share, which would corrupt the "where does wall go" answer.

Change: wrap the call in `timing::phase("sta.prepare.clock.parity")`
(same pattern as neighboring scopes). ~3 lines. Generally useful —
every STA run benefits from the visibility, not just this bench.

If this lands: bump workspace `version` patch (0.17.1 → 0.17.2) in the
same commit per AGENTS §5. `Cargo.lock` follows.

## Decision rule for anything further

After the first measurement pass on s3/s4, check untimed residue =
wall − Σphases:

- residue < 5 % of wall → done, no more instrumentation.
- residue ≥ 5 % → identify the untimed block (likely suspects in
  order: DEF→`DesignDb` conversion inside `prepare_sta`,
  `collect_endpoints` setup outside `sta.eval.endpoints`, SDC
  application, report assembly outside `sta.assemble`). Add ONE
  `timing::phase` scope per identified block — same bar: the scope must
  be a reusable stage boundary, not a bench-only hack. Record each
  addition in `phases.md` inventory style and results.md.

## Explicitly rejected

- **Per-borrow-arc counters** (e.g. counting borrow evaluations inside
  `eval_sta`'s hot loop): hot-loop instrumentation for a one-off bench
  question; the answer is already structural (1 eval × N borrow arcs).
  Revisit only if the scaling fit shows a latch-superlinear term that
  phase times can't explain.
- **Iteration counters on the usefulness fixpoint**: it's inside
  `sta.prepare.graph`; if that phase dominates, dig then — don't
  pre-instrument.
- **Env-gated debug dumps of the timing graph**: `latch_borrow.len()`
  is derivable from the DEF census; no new dump needed.
