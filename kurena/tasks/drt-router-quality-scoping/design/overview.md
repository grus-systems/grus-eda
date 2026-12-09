# drt-router-quality-scoping — overview

Measurement-only scoping: decompose the gap between our detailed
router's quality and OpenROAD's into named mechanism classes
(`layer-allocation` / `detour-quality` / `ripup-churn` /
`floor-is-real` / `diffuse`) so the next fix ticket has a target.
**No `crates/` routing change in Phase A**; Phase B (one bounded
fix) is conditional on a named dominant class.

**Constraint interpretation (flagged for review):** the
acceptance escape clause says "no `crates/` change" while the
goal says "no `crates/` routing change". This design reads it as
the latter: the two new `#[ignore]`d dump tests live in
`crates/grus-eda-core/tests/drt.rs` — test-side observational
folds, the `drt-jpeg-residual-census` precedent — and touch no
`src/` code, no routing behavior, no goldens, no version. They
are the only way to produce the per-net commit-iteration census
(leg 3) and the default-posture pocket-wall population (leg 4);
without them those spec legs cannot be measured. If the strict
reading is intended instead, legs 3–4 degrade to the committed
log + trajectory DEFs only and `floor-is-real` becomes
unmeasurable — recorded here so the gate decides knowingly.

Three completed arcs left this shared root (`spec/goal.md`):

- **Geometric floor** (`drt-jpeg-residual-census`): 63–77% of
  failed-pin *wall mass* is `pocket_geometric`/`geom_*`.
- **Antenna tail** (`drt-antenna-attrib`, verdict `diffuse`):
  ours violates on *shorter* wire per violating pin but with
  **98.7% of wire on met2+ vs oroute's 62.4%**, and 23.6% of
  violated cells off-guide vs 0.0%.
- **Unrouted residual**: ours `routed=4930 unrouted=1814` of
  `guided=6744` at the v0.18.20 default posture vs OpenROAD's
  `signal_nets_routed=6744` (zero unrouted).

## Design doc map

- `decision.md` — **the pre-registered verdict gate** (written
  before any decomposition table is examined): gap faces, the
  four class metrics + thresholds, the dominance rule, hypothesis
  verdict lines, Phase-B eligibility. Authoritative.
- `legs.md` — the four Phase-A legs: per-layer wire/via census,
  detour/HPWL census, rip-up/iteration census, geometric-floor
  spot check — concrete instruments, scripts, and test-side
  dumps.
- `measurement.md` — captures, joins, cmp-clean protocol,
  runtimes, docs surfaces.
- `probes.md` — artifact bootstrap: which committed/sibling
  artifacts are the measured DEFs/logs, sha verification,
  fallback re-emit.
- `phase-b.md` — conditional fix: candidate boundedness
  assessment + invariants.
- `steps.md` — ordered work packages + commit plan.
- `docs.md` — `docs/` update spec.

## Measured state (verified on this worktree, 2026-12-10)

| surface | value | source |
|---|---|---|
| workspace version | `0.18.20` | `Cargo.toml` |
| ours DEF (`picorv32.drt.ours.routed.def`) | **absent here** (gitignored); sibling worktree `.kurena/wt/e7-antenna-refresh` holds the measured artifact, sha256 `cc96fe38a035446d…`, 5,380,125 B — == committed `picorv32.drt.ours.reference.json` `input_def_sha_prefix`/`size` | verified this session |
| ours emit log | `…/e7-antenna-refresh/tests/designs/picorv32/runs/drt-ours/picorv32.drt.ours.log` (188,529 B) — carries `wirelength_um ours=159381.276 delegated=313416.220`, `via.{mcon,via,via2,via3,via4} ours=…`, `iter_progress=`, `iter_prov=`, `unrouted_kinds`, `unrouted_blockers` | verified this session |
| OpenROAD DEF (`picorv32.routed.def`) | on disk, sha256_16 `9f5bf14bee45454a`, 7,021,765 B — == `picorv32.drc.reference.json` `input_def_sha_prefix`/`size`; the `variants.baseline` routed DEF of `picorv32.drt.reference.json` (`total_wirelength_um=320162.155`, `via_count_total=60028`, `vias_per_cut_layer` committed) | verified this session |
| guide / placed | `picorv32.guide` committed (sha256_16 `7c3d09779b8fc58e`), `picorv32.placed.def` present (1,738,906 B) | verified this session |
| unrouted census | committed `ours_router.unrouted` = 1,814 names; kinds `NoPath=2111 Unattachable=1077`; probe classes (default leg, literal-pinned): `neg_attach_stub` 1,077 / `neg_wave` 1,477 / `neg_wave_obs_frontier` 51 / `neg_wave_unattributed` 44 / `geom_met3_bridge` 466 / `geom_pocket` 73 pins | `picorv32.drt.ours.reference.json`, `tests/drt.rs` |
| s4 census | `picorv32.drt.neg-wave-postb1.s4.log` committed: `NW| class ripupable=39 window_exhausted=559 pocket_geometric=1022 unattributed=0` over 1,620 `neg_wave*` pins; s4 route `route_ms=3,079,742` (~51 min), `iterations=20` (3 ext windows) | committed extract |
| router internals (cost model) | `edge_cost` base = `PREF_COST`/`OFF_AXIS_COST`/`VIA_COST` only — **no per-layer term exists**; congestion = `OCC_PENALTY + hist·HIST_STEP` per foreign net + `res_hist` resource pricing; routing is guide-bounded (`HullMask`) | `crates/grus-eda-core/src/drt/maze.rs` |
| retained per-iteration records | `RouteDb.iter_stats` (`attempted`/`routed`/`prov_collisions`/`wave` per pass), `AttachPinRecord.iter`/`attempt_iters`/`first_attach_iter`/`pre_attach_fail_iters`, `UnroutedNet.wave_death.pocket_walls` (`component`/`boundary_nodes`/`arcs_eval`/`arcs_blocked`/`truncated`/`wall{layer,kind,owner}`) — all observational, none hashed into `route_digest` | `maze.rs`, `tests/drt.rs` |
| test legs | `test_unrouted_probe_picorv32` (default, ~12 min route) and `test_unrouted_probe_picorv32_s4` (~51 min route) are `#[ignore]`d and share `OnceLock` legs via `leg_for`/`s4_leg_for` — new dump tests reuse the same legs | `tests/drt.rs` |
| emit cost | `generate_drt_ours.sh picorv32` ≈ 12 min at v0.18.20 (`route_ms=713898`); trajectory legs `--max-iters {1,2,4}` are strictly cheaper | e7 run-record |

Two structural facts constrain the hypothesis space (recorded
so the pre-registration is honest about what it prices):

1. **Ours routes ~half OpenROAD's wirelength** (`ours=159,381`
   vs baseline `320,162` µm) but on **fewer nets** (4,930 vs
   6,744). Totals are not comparable — every wire-quality
   comparison joins on the common routed set.
2. **`pocket_geometric` is a wall-attribution class, not a
   floor proof.** The `NW|` classifier reads ≤2 recorded walls
   per pin (pin-scan first-hit + argmin pocket component's
   first-hit); `pocket_geometric` = no recorded wall is a
   kind-2 (`Net`) owner. All 1,022 such pins are `neg_wave*`
   pins — they **route under clean (probe) occupancy**, so the
   pocket is *not* proven immovable. The true immovable floor
   on the default posture is the `geom_*` probe classes
   (`geom_pocket` 73 + `geom_met3_bridge` 466 — the latter a
   guide-shape residual, not a wall). Leg 4 exists to test
   whether the recorded walls correspond to genuinely immovable
   geometry or to a seal our own early routes helped form.

## Verdict gate (pre-registered — decision.md §1)

- Two gap faces: **wire quality** on the common routed set
  (layer mix, detour, negotiation damage) and **unrouted
  residual** (1,814 vs 0).
- Four class tests with fixed metrics + thresholds; a class
  `PASS`es on its primary metric; dominance = unique passer,
  or top normalized score ≥1.5× runner-up; otherwise `diffuse`.
- `floor-is-real` is expected to be hard to pass honestly:
  `geom_floor_pins` is pinned at 73 by the committed census
  (`geom_met3_bridge` excluded by definition) and the analog
  population caps at 1,528 — even a perfect spot check tops
  out near 50.2% (decision.md §1.2) — the gate says so before
  the tables exist.

## Phase B decision rule (decision.md §2, phase-b.md)

Ships only on `mechanism-named:<class>` AND a bounded site
(`drt/maze.rs` edge-cost layer term, guide-layer penalty, or a
rip-up ordering change — ~50–150 lines, deterministic,
prove-red carried). `floor-is-real`/`diffuse` → measurement-only:
decomposition + sharpened residual, no `crates/` change, no
version bump.

## Risks / stop conditions

- Sibling artifacts missing/sha-mismatched AND re-emit cannot
  complete → ours-side legs pending with repro commands; never
  fabricate numbers.
- Re-emitted DEF sha ≠ `cc96fe38a035446d…` → route-drift stop.
- Census integrity anchor fails (wirelength/via totals vs logs
  and committed references, violating-net sets vs
  `antenna_per_net`, unrouted list vs `ours_router.unrouted`)
  → parser/drift finding: stop before committing tables.
- Test-leg route divergence (route_digest / literal asserts) →
  determinism finding: stop.
- Phase B invariant breach (unrouted >1,814, lef_expressible
  > pinned, antenna join not exact, gcd red) → revert to
  measurement-only, record the failed arm.
- s4 leg exceeds window (~51 min route + probe) → the leg is
  detached; if it cannot complete, leg 4 falls back to the
  default-posture analog sample with the limitation recorded —
  never a silent scope shrink.

## Files

- `tests/designs/route_quality_census.py` (new — legs 1–3
  tables + integrity gates; imports `antenna_decompose`)
- `tests/designs/floor_spotcheck.py` (new — leg 4 geometric
  classifier)
- `crates/grus-eda-core/tests/drt.rs` (test-side `IS|`/`CQ|`/
  `PQ|`/`PQW|`/`PW|` dumps in two new `#[ignore]`d tests — no
  `src/` change, no version bump)
- `tests/designs/picorv32/picorv32.drt.ours.routed.def`
  (gitignored — copied after sha check, or regenerated)
- `tests/designs/picorv32/runs/drt-quality-scoping/` (gitignored
  probe/trajectory artifacts)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `kurena/tasks/drt-router-quality-scoping/design/`
- Phase B only: `crates/grus-eda-core/src/drt/` (fix site TBD by
  verdict), `Cargo.toml` (version bump, same commit),
  `crates/grus-eda-core/tests/drt.rs` (pins only if they move),
  `tests/designs/picorv32/picorv32.drt.ours.reference.json`
  (regenerated by `check_drt_ours.sh` if a fix ships)
