# perf-drt-jpeg-2: jpeg route cost on the steered + closure-fixed baseline

`perf-drt-jpeg` (v0.17.7) profiled jpeg DRT and named the residual
sinks — but its profile predates two merges that changed the
terrain:

- **`drt-closure-cost` (v0.17.9)**: the `close_self_spacing`
  piece-pair rescan — jpeg iter-1's top per-net cost
  (`closure=`5,145 CPU-s vs `wave=`992) and the suspected cause of
  the serial hard-arm stall — is replaced by `LayerPieces`.
  jpeg iter-1 `cl_fills`=301,596 was exactly the blowup shape.
- **`drt-wave-steer-default` (v0.18.0)**: steered RelativeMin is
  now the default route; unrouted −7.7 % on jpeg
  (`--max-iters 2`, legs JS/JO).

Meanwhile the JS/JO legs completed both iterations in ~1.3 h each
under contention — versus the old L3' probe leg's 9.2 h for
`--max-iters 3`. The stall may already be gone; the straggler
makespan bound is the surviving named problem: jpeg iter wall is
set by a handful of giant single-threaded cluster attempts
(clk-scale nets inside one rayon task), not aggregate CPU — the
Vec memo's −28 % wave-CPU produced ~0 % wall for exactly this
reason.

This ticket re-baselines jpeg on v0.18.0 and attacks the
surviving cost centers in order of measured size.

## Scope

1. **Re-baseline first** (`kurena/tasks/perf-drt-jpeg-2/design/` +
   legs): on the current dev build, measure jpeg with the
   established bounds (`--max-iters 2` minimum; a longer detached
   leg if budget allows — commit each completed leg's extracts
   incrementally). Record: per-iter `RoutePhases` split
   (wave/hop/closure/attach), `cl_*` counters, `steer_paid`,
   `pq_pops`, per-net `hard top` table, peak RSS, and whether the
   old serial-hard-arm stall reproduces at all. Compare against
   the JS/JO numbers already in results.md.
2. **Attacking the straggler bound** — the design doc must pick
   from measured evidence, candidates include: splitting giant
   cluster nets across rayon tasks, intra-net parallelism for
   the attach/closure phases, or bounding per-attempt work.
   Whatever ships must be output-invariant (digest/census pins)
   or gated opt-in with same-session A/B.
3. **Negotiation tail** — `bad=43,142` frozen from iter-1,
   `failed=1,707` constant iters 1–3 (pre-steer numbers; recheck
   on the steered baseline). If the tail is rip-up/oscillation
   rather than reach, name which mechanism owns it.
4. **Honesty rules carry over**: same-session A/B for any
   route-affecting change; `--no-wave-steer` and
   `OccMode::Disabled` byte-identical; determinism + rayon
   contracts; results.md entry per leg, committed per leg.

## Hard constraints

- No default flip without same-session measured evidence —
  steer is already default-on; this ticket may not silently
  change what the default route produces unless a fix is
  provably output-invariant.
- Long legs commit artifacts incrementally (the IB-leg lesson:
  legs must not outrun their own merge — prefer legs that
  finish inside the run, or record detached-leg ownership
  explicitly in results.md).
- `cargo test --workspace --profile verify` and clippy
  `-D warnings` pass.
