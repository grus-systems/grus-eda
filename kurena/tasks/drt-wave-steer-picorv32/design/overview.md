# drt-wave-steer-picorv32 — overview

Spec of record: `kurena/tasks/drt-wave-steer-picorv32/spec/{goal,acceptance}.md`.

Measurement + bounded-tuning ticket. `drt-wave-steer` (§3.4
attach-cost-aware wave steering) merged **opt-in** at v0.17.2 on
gcd-only evidence: +10 routed nets (199/70 vs 189/80) at ≥16×
`route_ms`, with the entire effect and cost concentrated in the
hard iteration (`steer_paid=steer_blocked=0` on every soft iter —
offers uniform-clean where the wave actually chooses; the
all-`ATTACH_BLOCK_PRICE` hard-iter frontier forces full-graph
settles). The picorv32 leg was honestly disclosed as not run.
`drt-attach-refusal-census` then showed the picorv32 residue is
exactly what steering targets: every `neg_attach_stub` pin (1,539)
refuses `empty` with `not_in_tree` (9,213 summed skips, 74.8 %) +
`foreign_gate_off` (3,099, 25.2 %) — tree/wave reach plus hard-iter
foreign gating, i.e. upstream of attach-candidate selection.

This ticket answers the gating unknown: **does wave steering pay at
picorv32 scale, and at what `route_ms`?** Three workstreams, in
order:

1. **A/B legs (picorv32).** `--wave-steer` off vs on, same build,
   same host session where possible: unrouted census, `route_ms`,
   `iter_prov`/`iter_progress` tails, peak RSS, `drt::probe`
   negotiation-share delta, `steer_paid`/`steer_blocked` engagement.
   Legs take hours — run detached, commit each finished leg's
   artifacts before starting the next (`measurement.md`).
2. **Conditional sweep.** Only if the A/B shows census signal:
   sweep `ATTACH_BLOCK_PRICE` on gcd (cheap steered legs via the
   CLI surface), pick on evidence, confirm on picorv32. No new
   mechanism variants — bounded/capped surcharge and windowed
   steering stay named follow-ups, not this scope.
3. **Posture decision.** Recorded in `design/decision.md` +
   `docs/results.md` + `docs/e6-negotiation.md` §3.4. Default stays
   `false` unless the picorv32 numbers clearly justify flipping.

## What already exists (do not rebuild)

- `--wave-steer` CLI flag + `MazeConfig.wave_steer` (default
  `false`); `ATTACH_BLOCK_PRICE = 1 << 16` const — **not** a knob.
- `test_maze_census_steer_{gcd,picorv32}` — `#[ignore]`d steered
  census legs (fresh `route_nets`, prints census + iter series).
- `test_unrouted_probe_gcd_steer` — `#[ignore]`d steered gcd probe.
- **No** steered picorv32 probe leg; **no** shared steered
  `RoutedLeg` — today each steer test pays its own route, which at
  picorv32 scale (potentially 15–48 h steered) is unaffordable.
  `tests.md` specs the shared-leg refactor so census + probe share
  ONE route execution per design.
- Unsteered picorv32 pins (regression floor): 2,137 unrouted nets /
  3,489 pins; classes `neg_attach_stub` 1,539, `neg_wave` 1,312,
  `geom_met3_bridge` 466, `geom_pocket` 73, `neg_wave_obs_frontier`
  51, `neg_wave_unattributed` 48; `iter_prov`
  349821,263770,235911,233745×4,0; recorded `route_ms` ≈ 3.27M ms
  (nice-0) / 4.13M ms (earlier build); peak RSS ≈ 1,032 MB.
- `GRUS_DRT_TIMING=1` streams `drt: iter`/`drt: attach` (incl.
  `steer_paid`/`steer_blocked`)/`drt: attach-census` lines;
  `GRUS_DRT_MEM=1` streams `drt: mem … rss=` incl. `post_route`.
  Both work under `cargo test --release -- --ignored --nocapture`.

## Leg inventory and cost model

| leg | command shape | est. wall | produces |
|---|---|---|---|
| gcd steer smoke | `test_maze_census_steer_gcd` + `test_unrouted_probe_gcd_steer`, one process | ~30–50 min | proves shared-leg refactor + probe mirror end-to-end before committing picorv32 hours |
| picorv32 ON (steered) | `test_maze_census_steer_picorv32` + `test_unrouted_probe_picorv32_steer`, one process | **unknown — hours; gcd ratio ⇒ ~15–24 h, hard-iter flood could exceed** | census, route_ms, iter tails, RSS, steer counters, probe classes, crosstab |
| picorv32 OFF (control) | `test_unrouted_probe_picorv32` + `test_maze_census_picorv32`, one process | ~50–95 min | same-session route_ms/RSS baseline + literal re-verification on this tree |
| gcd sweep ×N | `grus-eda drt --wave-steer --attach-block-price N` | ~10–20 min each | routed/unrouted, route_ms, iter series per price |
| picorv32 confirm @B* | sweep leg test at picked price (conditional) | hours | census/route_ms at chosen knob |

Ordering: **ON first** (the long pole — every hour of delay risks
the pipeline window), then OFF, then the conditional sweep. Legs
are sequential, never concurrent — both are all-core rayon jobs;
concurrency halves throughput and doubly-contends `route_ms`.

## Honesty contract

- Deterministic counts (census, probe classes, digests, iter
  series) are exact regardless of host contention; `route_ms`, RSS,
  and wall times carry the contended-host caveat — recorded, never
  smoothed (`docs/results.md` precedent).
- Artifacts commit **per completed leg**: filtered leg log under
  `tests/designs/picorv32/` + a dated `docs/results.md` subsection.
  A driver timeout loses at most the in-flight leg; finished legs
  are already committed.
- If the ON leg exceeds the checkpoint bound (`measurement.md` §6)
  the partial iter-level progress is recorded and the leg killed —
  "infeasible at shipped price" is a valid, named result.
- No silent test skips; no golden regeneration unless output
  legitimately moves (default stays `false` ⇒ unsteered output is
  byte-identical by construction — `test_wave_steer_disabled_inert`
  and the literal pins prove it each run).
- Version bump: workspace `patch` (0.17.2 → 0.17.3) in the knob
  commit — new CLI/config surface is a backward-compatible feature.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `MazeConfig.
  attach_block_price`, `attach_offer`/`route_one_net`/`extend_once`
  plumbing, unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — `probe_unrouted`/
  `probe_net` mirror param
- `crates/grus-eda/src/main.rs` — `--attach-block-price` flag
- `crates/grus-eda-core/tests/drt.rs` — shared steered legs, new
  picorv32 steer probe, sweep leg (conditional)
- `Cargo.toml`, `Cargo.lock` — version bump
- `tests/designs/picorv32/` — committed leg log extracts (new
  files; `runs/` stays gitignored for full logs)
- `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`,
  `docs/status.md`
- `kurena/tasks/drt-wave-steer-picorv32/design/` — these docs;
  `decision.md` receives the posture outcome
