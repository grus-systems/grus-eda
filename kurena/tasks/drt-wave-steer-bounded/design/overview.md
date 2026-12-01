# drt-wave-steer-bounded — overview

Spec of record: `kurena/tasks/drt-wave-steer-bounded/spec/{goal,acceptance}.md`.

`drt-wave-steer` (§3.4 attach-cost-aware wave steering) proved the
mechanism works — picorv32 unrouted 2,137 → 1,814 nets (−15.1 %),
`neg_attach_stub` probe pins 1,539 → 1,077 — but shipped **opt-in**
at 2.89× `route_ms` (9,795,082 vs 3,392,226 ms same-session). The
gcd `attach_block_price` sweep {4096, 16384, 65536, 1048576} was
flat: identical census and iter series, `route_ms` within
−6.4 %/+2.2 %, `steer_paid` scaling ∝B while the blocked set stayed
price-invariant. `docs/e6-negotiation.md` §3.4 names the follow-up:
a bounded-surcharge or windowed-steering variant.

This ticket implements the bounded variant and decides posture with
data. It is a **measurement + bounded-mechanism** ticket, not a new
routing paradigm: the wave, offer table, attach mirror, occupancy
modes, and iteration structure are unchanged.

## Root cause being bounded

The cost is structural, not price-proportional. In `extend_once`
the PQ key is `dist + hop`; `attach_w[to]` is added to `dist` on
entry to an attach node. When every remaining attach offer is
`ATTACH_BLOCK_PRICE` (the hard iteration's all-blocked frontier),
every target's goal cost is inflated by the same huge constant.
That constant does **not** change which target is cheapest — it only
raises the A* stopping threshold, so the wave settles the reachable
graph before the first target pops. Evidence: picorv32 hard-iter
`net[4958]` (1,853 nodes / 3,467 edges / 4 pins) cost 4,318.9 s and
`net[4593]` (1,192,719 nodes) 1,157.5 s — frontier dynamics, not
graph size; the gcd sweep showed the blocked set is
price-invariant.

## Chosen mechanism (summary — `model.md` is the spec)

**Relative-min attach surcharge** (`SteerSurcharge::RelativeMin`,
the shipped steered mode): each `extend_once` round subtracts the
round's minimum attach offer before charging `attach_w`. Uniform
offer rounds — including the measured all-`ATTACH_BLOCK_PRICE`
flood — then carry **zero** surcharge and degenerate to the
unsteered frontier node-for-node. Because the subtraction is a
per-round constant, `argmin(path + offer)` is unchanged: the wave
connects the same pin through the same attach node, so the routed
output is bit-identical to unbounded `wave_steer` while the
settle count is bounded by the *relative* frontier. The structural
bound is a frontier/settle bound (`phases.pq_pops`, the A* ball to
`min_t(path_t + offer_t − min_offer)`), not a price-level tweak.

`SteerSurcharge::Absolute` preserves the shipped unbounded
semantics as an explicit escape for reproduction/A-B; it is never
the default. `wave_steer=false` and `OccMode::Disabled` stay
byte-identical (the offer table is never built; the new knob is
dead config without `wave_steer`).

## Alternatives evaluated (detail in `model.md` §5)

- **Absolute price cap / bounded surcharge literal** — still a
  price level: a uniform cap C inflates the threshold by C exactly
  like B; the sweep already showed the blocked set is
  price-invariant. Rejected as the sole mechanism.
- **Windowed steering** — an arbitrary spatial/graph boundary that
  can exclude the far clean attach that produces the census
  benefit, and does not by itself bound settle count. Deferred.
- **Iteration scoping** (soft-only or reduced-price hard) — the
  hard iteration is where `neg_attach_stub` is decided; soft-only
  steering forfeits the measured benefit. Kept only as a named
  contingency if the bounded variant still misses the cost bound.

## Leg inventory and cost model

| leg | command shape | est. wall | produces |
|---|---|---|---|
| gcd bounded smoke | `test_maze_census_steer_gcd` + `test_unrouted_probe_gcd_steer`, one process | tens of minutes if the bound holds (unbounded was ~15×) | digest-parity vs unbounded steered, census, `pq_pops`, route_ms |
| picorv32 bounded ON | `test_maze_census_steer_picorv32` + `test_unrouted_probe_picorv32_steer`, one process | expected ≈ OFF + offer-table build (OFF ~50–95 min); **6 h kill bound** | census, route_ms, iter tails, RSS, `pq_pops`, probe classes, crosstab |
| picorv32 OFF control | `test_unrouted_probe_picorv32` + `test_maze_census_picorv32`, one process | ~50–95 min | same-session denominator; literals re-verify |
| conditional parity/absolute | gcd/picorv32 `Absolute` vs `RelativeMin` | only on mismatch or residual cost | falsifies the route-identity proof |
| contingency hard-off | soft-only steer variant | only if bounded still >1.5× | evaluates iteration scoping with data |

Ordering: bounded ON first (the gating leg), then OFF — sequential,
never concurrent. Artifacts commit **per completed leg** (filtered
log + dated `docs/results.md` subsection) so a driver timeout loses
at most the in-flight leg.

## Falsifiable prediction

If the route-identity argument in `model.md` §3 is correct, the
bounded steered route is **bit-identical** to the recorded
unbounded steered route:

- picorv32 `digest=0x8d2f2d7cd8944174`, unrouted 1,814;
- gcd steered test leg `digest=0x9e55ce1b47630d34`, routed 199 /
  unrouted 70.

A digest mismatch is not a re-pin — it means the normalization
changed a winner and the design must be corrected before any
posture decision. `route_ms`, RSS, and `pq_pops` are expected to
move; deterministic counts must not.

## Honesty contract

- Deterministic counts (census, probe classes, digests, iter
  series) are exact regardless of host contention; `route_ms`,
  RSS, and wall times carry the contended-host caveat — recorded,
  never smoothed (`docs/results.md` precedent).
- No silent test skips; no golden regeneration while the default
  stays `wave_steer=false` — `test_wave_steer_disabled_inert` and
  the inertness pins prove byte-identity each run.
- Version bump: workspace `patch` in the knob commit — a
  backward-compatible opt-in mechanism change.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `SteerSurcharge`,
  `MazeConfig.steer_surcharge`, `attach_surcharge_table`,
  `extend_once`/`route_one_net`/`route_prepared` plumbing,
  `SlowNet.pops`, unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — `probe_unrouted`/
  `probe_net` mirror param
- `crates/grus-eda/src/main.rs` — `--steer-surcharge` flag +
  `MazeConfig` literal
- `crates/grus-eda-core/tests/drt.rs` — shared steered legs now
  measure the bounded variant, inertness/parity pins, probe call
  sites
- `Cargo.toml`, `Cargo.lock` — version bump
- `tests/designs/gcd/`, `tests/designs/picorv32/` — committed leg
  log extracts (`runs/` stays gitignored for full logs)
- `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`,
  `docs/status.md`
- `kurena/tasks/drt-wave-steer-bounded/design/` — these docs;
  `decision.md` receives the posture outcome
