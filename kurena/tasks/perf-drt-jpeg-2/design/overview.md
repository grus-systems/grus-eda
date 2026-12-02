# perf-drt-jpeg-2 — jpeg route cost on the steered + closure-fixed baseline: overview

**Status: first design pass.** `perf-drt-jpeg` (v0.17.7) profiled jpeg
DRT and named the residual sinks — but its profile predates two
merges that changed the terrain, and this ticket re-baselines and
attacks what survives.

## Terrain since `perf-drt-jpeg`

| merge | what changed for jpeg DRT |
|---|---|
| `drt-closure-cost` (v0.17.9, `956d558`) | `close_self_spacing` piece-pair rescan → `LayerPieces` candidate queue. jpeg iter-1 `cl_fills`=301,596 was exactly the blowup shape; the suspected serial-hard-arm stall cause is gone — JS leg iter-2 `hard done elapsed=2,918.4s` **completed** (old stall was killed before iter-2). |
| `drt-wave-steer-default` (v0.18.0, `e51336f`) | steered `RelativeMin` is the shipped default; `--no-wave-steer` opt-out reproduces OFF byte-identically. JS/JO legs measured the resolved steered config: unrouted −7.7 % (12,647 vs 13,707), `route_ms` 1.103×. |

Between the JS/JO build (`418003b`) and HEAD (`2556ae5`) the only
code change is the default flip itself (`02d6ce4` — `MazeConfig`
default + CLI plumbing; resolved steered config identical). **The
JS leg numbers are the v0.18.0 steered `--max-iters 2` baseline** —
this ticket verifies that on HEAD rather than assuming it.

## Evidence already in hand (JS leg, `tests/designs/jpeg/runs/drt-wave-steer/leg-js-steer.log`)

`--max-iters 2`, `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1`, steered:

- iter-1 (soft, snapshot arm): `bad=43142 failed=1707
  prov=1326557 search=1178.8s`; `route=2604.0` CPU-s
  (`graph=664.0 adj=133.0 hop=1711.3 wave=823.3 death=0.9
  extract=0.3 attach=1.4 closure=41.6 geom=0.2`);
  `rounds=116515 pq_pops=2,039,091,198 deaths=1707
  cl_fills=322903 cl_pairs=44.2M steer_paid=0`.
- iter-2 (hard, serial arm): `hard done elapsed=2918.4s`;
  `route=2426.6` CPU-s (`graph=445.6 adj=44.8 hop=1083.2
  wave=1280.2 death=0.9 extract=0.05 attach=0.3 closure=47.3
  geom=0.05`); `rounds=105990 pq_pops=5,034,403,215 deaths=7322
  cl_fills=301596 cl_pairs=169.0M steer_paid=533,528,576
  steer_blocked=8141`.
- `hard top` (iter-2): `clk` elapsed **1,257.2s** (hop 577.7 /
  wave 468.7 / pops 1.67 G / 4,376 pins / 3.40 M nodes),
  `ena` **848.3s** (hop 325.4 / wave 393.9 / 1.73 G pops),
  `_41211_` **414.7s** (hop 127.4 / wave 241.2 / 1.08 G pops) —
  top-3 = **2,520 s of the 2,918 s arm wall (86 %)**. Then a cliff:
  `_04443_` 44.0 s, `_40362_` 38.8 s (**all closure**: `cl_fills=30,612`,
  `cl_pair_evals=140.3 M` on a 2,524-node net), `_04450_` 30.5 s,
  `_41285_` 22.0 s, then a ≤16 s wave-bound cluster.
- Final: `guided=46568 routed=33921 unrouted=12647
  route_ms=4365711`, peak RSS 2,392,702,976 B;
  `unrouted_kinds NoPath=16613 Unattachable=6106`;
  `unrouted_blockers` dominated by foreign metal —
  `l1Net=8361 l2Net=1474` vs Obs/ObsPin ≈ 2.6 K.

**The straggler bound is confirmed on the new baseline, and it is
not closure.** Top-3 cluster nets spend 83–89 % of attempt elapsed
in `hop` (unweighted BFS, occupancy-blind) + `wave` (sequential
Dijkstra/A*); `closure` is 1.3 % of arm wall (`_40362_` is the only
closure straggler). The serial hard arm's wall ≈ its CPU — there is
no cross-net parallelism to reclaim; the only lever is
intra-attempt.

## The plan

1. **Re-baseline on HEAD** ([`measurement.md`](measurement.md)):
   steered `--max-iters 2` (acceptance baseline + A/B anchor) and
   `--no-wave-steer` control, plus a detached `--max-iters 3` leg
   for the negotiation-tail series. JS/JO numbers carry over as
   prior evidence; HEAD legs confirm and supply the missing
   `hard top`/`cl_*` extracts as committed artifacts.
2. **Attack the straggler bound**
   ([`stragglers.md`](stragglers.md)): intra-attempt,
   output-invariant parallelism — parallel `hop` BFS, parallel
   `attach_offers`, parallel graph/adj build sections, per-attempt
   `ResStats` bump batching, and a size-gated graph+adj reuse
   cache — sequenced by measured share, each behind the identity
   battery. Net-splitting and per-attempt work bounds are
   evaluated and rejected for this ticket (they change output).
3. **Attribute the negotiation tail**
   ([`tail.md`](tail.md)): `bad`/`failed`/`prov` series across soft
   iterations, the steer-inert-on-iter-1 mechanism, the
   foreign-Net-dominated blocker census, and mechanism-isolation
   legs (`--max-iters 3`, optional `--ripup-mode`/`--res-hist-step`
   probes, optional jpeg unrouted probe).
4. **Hold the contracts** ([`invariants.md`](invariants.md)):
   `--no-wave-steer` / `OccMode::Disabled` byte-identical;
   determinism + rayon contracts; counters may only move where the
   work itself moved.

## Honest expectations (not promises)

- Iter-2 hard arm ≈ 2,918 s wall is ~86 % three attempts. Parallel
  `hop` (~1,030 CPU-s on top-3) + `ResStats` batching (~10–20 % of
  route CPU estimated from ~71 G atomic bumps/iter) + offers/graph
  work plausibly lands a **15–30 % `route_ms` win** on
  `--max-iters 2`; the sequential `wave` (~1,280 CPU-s iter-2) is
  the named floor unless a constant-factor PQ win measures up.
- Every shipped change must be **output-invariant** (DEF sha /
  digest / census identical B0-vs-B1) or it does not ship — the
  spec forbids silent default-route changes.
- Whatever the portfolio does not fix becomes a **named residual**
  with the per-net `hard top` evidence — that satisfies the
  acceptance clause honestly.

## Documents

- [`measurement.md`](measurement.md) — leg catalog, commands,
  per-leg record contract, incremental-commit rule.
- [`stragglers.md`](stragglers.md) — hard-top evidence, candidate
  evaluation, chosen portfolio, gates, rejected alternatives.
- [`tail.md`](tail.md) — negotiation-tail attribution plan and
  mechanism-naming rules.
- [`invariants.md`](invariants.md) — identity/determinism/rayon
  contracts and the verification battery.
- [`steps.md`](steps.md) — commit sequence and gates.

## Files

Expected touch set (implementation stage; nothing outside
`kurena/tasks/perf-drt-jpeg-2/design/` is written in this stage):

- `crates/grus-eda-core/src/drt/maze.rs` — `RoutePhases`/`SlowNet`
  fields, `NetRun` scratch (`hop` atomics, stats locals),
  `extend_once` BFS/seed/wave paths, `attach_offer` /
  `attach_surcharge_table` parallelization, `ResStats` batching,
  hard-arm `pool.install`
- `crates/grus-eda-core/src/drt/graph.rs` — `build_net_graph`
  ordered-parallel sections (only if the graph timer justifies)
- `crates/grus-eda-core/src/drt/probe.rs` — only if the optional
  jpeg probe leg ships
- `crates/grus-eda-core/tests/drt.rs` — unit pins + optional
  `#[ignore]`d jpeg probe test
- `crates/grus-eda/src/main.rs` — only if an opt-in knob ships
  (none planned — all candidates are output-invariant)
- `tests/designs/jpeg/` — committed leg-log extracts
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md` — records
- `Cargo.toml`, `Cargo.lock` — patch bump (0.18.0 → 0.18.1) in the
  functional commit
- `kurena/tasks/perf-drt-jpeg-2/design/` — this file set
