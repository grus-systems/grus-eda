# perf-drt-jpeg — make the jpeg-scale route tractable: overview

The jpeg baseline (`61,569` cells / `46,568` guided signal nets, placed
DEF + committed `jpeg.guide` on sky130) routes in `route_ms =
109,729,497` (~30.5 h, single rep, M1 Pro — `docs/results.md`
2026-11-29 "jpeg DRT scale baseline"). `iter_progress` freezes at
~41.3 K bad nets from iteration 3 and `iter_prov` plateaus at
968,786 — the same negotiation fixed-point as aes/ibex/picorv32, but
at a scale where the **serial hard arm** (iteration 8: one thread,
live occupancy, ~41 K re-route attempts) is the wall. The recorded
run already shows the cost is not uniform: the high-fanout cluster at
bad position ~37,000 (`clk` 4,376 pins, `ena` 3,357, `_41211_` 2,149,
nine `fdct_zigzag.ddin[*]` nets of 487–804 pins) consumed ~8,400 s
alone.

This ticket is measure-first, fix-second, verdict-honest — the same
shape as `perf-dmp-hotloop` / `drt-scale-memory`:

1. **Instrument** the route loop deeply enough to name the phase
   split and the top sink(s) with numbers, not guesses
   ([`instrumentation.md`](instrumentation.md)).
2. **Run the legs that are feasible** — a parallel hard-mode probe on
   jpeg plus picorv32 real-vs-probe calibration
   ([`measurement.md`](measurement.md)). A second 30 h serial run is
   *not* the default plan; the probe leg measures the same searches
   at ~1/threads wall and the picorv32 pair bounds the
   serial-interleave residual.
3. **Ship the best bounded fix the profile selects** — every
   candidate must produce byte-identical routes; speed comes from
   doing the same work cheaper
   ([`candidates.md`](candidates.md)). If the profile says the serial
   hard arm is irreducible without a semantics change, that verdict
   *is* the deliverable and redirects effort to negotiation quality.

## What the code already tells us (hypotheses to confirm, not assume)

- The hard arm is serial **by contract**: foreign hits are live
  occupancy *blocks during* search (`maze.rs:5274-5334`), so the
  searches cannot be parallelized or snapshot without changing the
  route. What *can* overlap is everything that never reads `occ`:
  `build_net_graph` (`graph.rs:1278`) and `NetAdj::new`
  (`maze.rs:2612`) are pure functions of `(net, boxes, topo, tech,
  tracks, vias, hull)` — rebuilt identically every attempt purely to
  bound resident memory (drt-scale-memory).
- Per-attempt cost inside `route_one_net` (`maze.rs:3078`) splits
  into: seed → per-pin `extend_once` rounds (each = a full-graph
  `hop` BFS *plus* a weighted wave whose every arc pays
  `edge_cost` → `occ.scan_wire`/`scan_rect`) → on wave-death a
  reachability BFS + blocker attribution → extraction → per-pin
  `try_pin_paint` + `close_self_spacing`/`close_voids` fixpoint →
  geometry assembly. `close_self_spacing` (`maze.rs:4153`) builds a
  per-layer piece list and scans candidate pairs inside a fixpoint —
  plausibly quadratic on die-spanning nets like `clk`.
- The soft arm already has the snapshot-search / ordered-commit
  shape the probe needs; the hard arm differs only in `hard=true`
  pricing, live-occupancy commits, and no `probe_collisions`
  (`maze.rs:5387-5415` vs `5290-5310`).
- `hist`/`res_hist` cannot affect hard-mode results: `hit_verdict`
  returns `None` on any foreign hit before the cost term
  (`maze.rs:1242-1245`), and `res_active` is gated `!hard`
  (`maze.rs:1277`). A truncated `--max-iters N` run's hard arm is
  therefore per-net identical in kind to the real iter-8 arm — only
  the occupancy contents and bad-set membership differ slightly.

## Invariants

- **Byte-identical output** on every design the fix touches: route
  digests, committed goldens, unrouted census, emitted DEF sha. Speed
  comes from doing the same work cheaper — never different work.
- **Determinism preserved**: fixed thread count ⇒ identical output
  (cross-count identity is a named non-goal, `tests/drt.rs:3130`).
- **Honest measurement** (`AGENTS.md` §2): name the leg used for
  every number; record machine context; keep failed/divergent runs
  in `docs/results.md`.
- **No semantics change to buy speed.** If none exists, say so with
  the profile.
- Version bump per repo rule (`[workspace.package]` patch —
  internal perf/instrumentation, no API break unless the probe env
  forces one; it does not).

## Documents

- [`instrumentation.md`](instrumentation.md) — `RoutePhases`
  counters, reporting lines, the `GRUS_DRT_HARD_PROBE` snapshot-hard
  mode, and why each is output-inert.
- [`measurement.md`](measurement.md) — leg protocol, commands,
  machine context, leg justification, `docs/results.md` skeleton.
- [`candidates.md`](candidates.md) — fix menu keyed to profile rows,
  determinism argument per candidate, rejected options, pick rule.
- [`verification.md`](verification.md) — identity battery,
  determinism pins, prove-it-red, timing-off proof.
- [`steps.md`](steps.md) — commit sequence and gates.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/graph.rs` (as profiled)
- `crates/grus-eda-core/src/drt/access.rs` (as profiled)
- `crates/grus-eda-core/src/drt/probe.rs` (`route_one_net` callsite)
- `crates/grus-eda-core/tests/drt.rs`
- `docs/e6-drt.md` (new env knob documentation)
- `docs/results.md`
- `docs/benchmarks.md`
- `Cargo.toml`
- `Cargo.lock`
