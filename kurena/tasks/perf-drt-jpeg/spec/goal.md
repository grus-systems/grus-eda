# perf-drt-jpeg: make the jpeg-scale route tractable

The jpeg baseline (`61,569` cells / `46,568` nets, placed DEF +
SDC + LEF/Liberty on sky130) routes in **~30.5 h** single-rep
(measured 2026-11, `docs/results.md`/`docs/benchmarks.md`):
`route_ms` ≈ 109.7 M ms, peak RSS 2.33 GB, unrouted 13,493
(29 %), `iter_prov` plateau ~968 K. The wall is not uniform —
the serial hard arm (iter 8, single-threaded re-route of the
frozen bad set) spends hours inside the high-fanout cluster
(`clk` 4,376 pins, `ena` 3,357, `_41211_` 2,149, `ddin[*]` /
`fdct_doe` hundreds each) while the ~3,800 small nets behind it
finish quickly. This is a scale/perf problem, separate from the
negotiation-quality work — but it gates any future jpeg-scale
measurement (probe legs, sweeps) being feasible at all.

## Scope

1. **Profile first, on the real run.** Reproduce enough of the
   jpeg route to name the phase split with numbers: graph
   build, soft iters 1–7 (per-iter `search+commit` from
   `GRUS_DRT_TIMING`), the hard arm (serial re-route of the bad
   set — currently emits no `drt: iter` line, use the residual
   method from prior entries), emit/self-DRC. If a full 30 h
   re-run is impractical, a truncated/instrumented run or the
   recorded timing lines suffice — say which and why.
2. **Name the top sink(s) with evidence.** Expected suspects,
   to be confirmed not assumed: hard-arm serial re-route of
   ~41 K bad nets; per-net `pins × graph` search on the
   thousand-pin nets; `close_self_spacing`/`probe_collisions`
   on huge committed sets; occupancy scan cost at jpeg scale.
3. **Implement the best bounded fix.** Candidates (pick by the
   profile): instrument the hard arm's per-net timing to find
   whether the fanout cluster dominates; bound or batch the
   hard arm's per-pin work; cache/reuse per-net graph or
   topo structures across hard-arm attempts; early-exit or
   cap work for nets already proven unroutable. **Do not**
   change routing semantics to buy speed — determinism and
   output identity are the contract; a fix that changes the
   route is a different ticket.
4. **Measure honestly.** Before/after wall time on whatever
   leg is feasible (full jpeg re-run only if the fix plausibly
   cuts hours — otherwise gcd/picorv32 regression checks plus
   the jpeg profile delta). Record what ran, what didn't, and
   the remaining bottleneck.

## Hard constraints

- **Byte-identical output**: route digests, goldens, unrouted
  census unchanged on every design the fix touches. Speed must
  come from doing the same work cheaper, not different work.
- Determinism preserved (fixed thread count ⇒ identical).
- If the honest conclusion is "the serial hard arm is
  irreducible without a semantics change", report that with
  the profile — it redirects effort to negotiation quality
  (fewer bad nets) rather than micro-optimization.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (hard arm, per-net
  loop), `drt/graph.rs`, `drt/access.rs` (as profiled)
- `crates/grus-eda-core/tests/drt.rs`
- `docs/results.md`, `docs/benchmarks.md`
