# drt-unrouted-analysis-s4 — Overview

> Analysis-only E6 ticket. `drt-unrouted-analysis` (v0.16.1) built
> `drt::probe::probe_unrouted` and decomposed the **steered-default**
> unrouted residual (picorv32 1,814 nets / 3,188 pins; gcd 70 / 84).
> The quality frontier has since moved: `--res-hist-step 4
> --ripup-mode displacer` (the "s4" posture) routes picorv32 to
> **unrouted=1,452** (−19.9 % vs the steered default,
> `docs/results.md` 2026-12-04 `perf-drt-closure-pairs` entry) and
> gcd to **53** (vs 70 steered / 80 OFF, 2026-12-03
> `drt-displacer-ripup` re-measurement). This ticket decomposes
> *that* residual: which root-cause classes the res-hist/displacer
> posture already rescued, which persist as the true floor, and
> which mechanism family each dominant residual argues for — the
> input to the next negotiation-vs-geometry ticket.

## What exists (verified against code on this HEAD)

- `probe_unrouted(db, tech, tracks, join, opts, vias, route_db,
  threads, wave_steer, attach_block_price, steer_surcharge)`
  (`src/drt/probe.rs` ~333) — post-pass only; `route_nets` never
  calls it. Rebuilds `premark_marks(.., io_pin_marks = false)`
  occupancy, re-runs one `route_one_net` per `route_db.unrouted`
  net, classifies every `u.failed` pin into one of 13 `RootCause`
  classes. `ProbeReport::{class_counts, net_counts}` carry all 13
  keys including zeros.
- `attach_crosstab(report, census)` (`probe.rs` ~632) joins the
  decomposition with the route's `AttachCensus`; the test helper
  `attach_crosstab_lines` prints cells/skips and asserts
  `census_missing == 0`, cells sum = `u.failed` total, and every
  joined record has `hard == true` (`tests/drt.rs` ~2769).
- `probe_report_lines(name, rep, db)` (`tests/drt.rs` ~2632) —
  the class table + per-net pin lines + bridged-union and
  `region_escape` anchors the results entry transcribes.
- `assert_probe_coverage(rep, db, r)` (`tests/drt.rs` ~2689) —
  positional mirror of `route_db.unrouted`, class-sum = pin
  census, residual buckets = 0, `geom_met3_bridge ⊆ bridged`,
  bridged-net pins ∈ {`GeomMet3Bridge`} ∪ non-geometric.
- `shared_leg_cfg(name, cfg, &OnceLock)` (`tests/drt.rs` ~1474) —
  resolves a `RoutedLeg` once per process via
  `route_nests_with_progress(.., LOADED_OPTS, .., &cfg, None)`,
  returning `(RouteGraphs, RouteDb, AttachCensus)` — the census is
  required for the crosstab, so the s4 legs MUST go through this
  (plain `route_nets`, used by `test_displacer_ripup_divergence`,
  does not return it).
- `MazeConfig` (`src/drt/maze.rs` ~104): `res_hist_step` (shipped
  default `RES_HIST_STEP_DEFAULT = 0`; the opt-in K2 pick
  `RES_HIST_STEP = 4`, line 45) and `ripup: RipupMode`
  (`BothParties` default; `Displacer` at line 79).
  The s4 posture is exactly
  `MazeConfig { res_hist_step: 4, ripup: RipupMode::Displacer,
  ..MazeConfig::default() }` — field name is `ripup`, the spec's
  "ripup_mode" is the CLI spelling (`--ripup-mode`,
  `main.rs` ~2901-2910 maps it verbatim).
- Emit path for the output-invariant: `emit_leg(&leg)` +
  `write_routed_def(&db, &tech, &placed_def(name), &out, 0)`
  (`tests/drt.rs` ~3981-3991, ~4148) — the same
  `apply_routes` + NETS-splice the CLI `grus-eda drt --out-def`
  runs; `xxhash_rust::xxh3::xxh3_64` is already a dependency
  (`route_digest` uses it, `maze.rs` ~29).
- Measured s4 anchors already in the tree: picorv32 s4 DEF
  sha256 `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
  (seeded `tests/designs/picorv32/runs/drt-res-hist-mem-fix2/
  picorv32.drt.s4.mem.def`, re-hashed at planning time — matches
  the spec), unrouted=1,452, guided=6,744, iterations=8,
  route_ms=993,871 post-`drt-closure-pairs` (~16.6 min);
  gcd s4 DEF sha256 `facb82e3…`, unrouted=53, guided=269,
  route_ms≈3.2 s.

## Key finding that shapes the design — the probe is posture-agnostic

`probe_net` re-attempts each unrouted net with
`route_one_net(.., hist = 0, hard = false, OccMode::Enabled,
&ResHist::default(), .., wave_steer, attach_block_price,
steer_surcharge, ..)` (`probe.rs` ~438-471). Neither
`res_hist_step` nor `ripup` reaches that call:

- `ripup` is bad-set construction across rip-up iterations
  (`maze.rs` ~7167-7174) — a single-net re-attempt has no
  iteration context; it cannot apply.
- `res_hist_step`/`ResHist` price wave cells from demand
  accumulated at commit time out of provisional (`k_foreign > 0`)
  collisions. The probe occupancy carries no `Net`/`Pin` marks,
  so `k_foreign` is structurally 0, no demand can accumulate,
  and `ResHist::default()` + `hist = 0` make the term inert —
  already documented in `docs/e6-drt.md` ("class-count movement
  reflects only the changed unrouted input set").

So `probe.rs` needs **no change**: the s4 legs differ from the
existing probe legs only in the `MazeConfig` that produces
`leg.route`/`leg.attach`. The only probe-side inputs that must
match the route leg are `wave_steer`/`attach_block_price`/
`steer_surcharge`, which the s4 cfg inherits from
`MazeConfig::default()` unchanged. (Spec allows a `probe.rs`
touch "only if a small observational gap exists" — none was
found at planning; if implementation surfaces one it must stay
observational and must not alter `route_db`/occupancy inputs.)

## Decisions

1. **Two new `#[ignore]`d release legs**, same shape as
   `test_unrouted_probe_picorv32`/`_gcd`: route once via a new
   `OnceLock` leg, `probe_unrouted` + `probe_report_lines` +
   `assert_probe_coverage` + `attach_crosstab_lines`, then
   literal-pin every measured count (all 13 classes including
   zeros, nets/pins totals, crosstab cells/skips, route digest,
   DEF content digest). Spec says "`--ignored` release legs" —
   both are ignored even though gcd s4 is only ~5 s, because the
   s4 posture is an opt-in sweep config, not the shipped default
   (same treatment as the `*_steer`/`*_bounded` measurement legs).
2. **New leg cells** `GCD_S4_LEG`/`PICORV32_S4_LEG` +
   `s4_leg_for(name)` beside `steer_leg_for`, calling
   `shared_leg_cfg` with the literal s4 `MazeConfig`. The
   `OnceLock` costs nothing for a single consumer and keeps the
   route shareable if a determinism leg is added later.
   `res_hist_step: 4` is written as a **literal** (the test name
   says s4; it must not silently track `RES_HIST_STEP` if that
   const is ever re-picked).
3. **Output-invariant inside the test**: after the probe asserts,
   `emit_leg(leg)` + `write_routed_def` to `tmp_def`, read the
   bytes, print path/len/`xxh3_64`, and literal-pin the xxh3 —
   a permanent in-test byte-identity guard needing no new deps
   and no gitignored inputs. The spec-named **sha256**
   `3804c7bf…` is verified once at measurement time by
   `shasum -a 256` on the printed temp path and recorded in
   `docs/results.md` (the DEF itself stays uncommitted — 6 MB >
   the 1 MB golden threshold, AGENTS §2).
4. **Pin-after-measure, two picorv32 runs**: run 1 prints every
   pinned quantity (class table, crosstab, digests); literals are
   transcribed; run 2 proves green. ~21 min per run
   (route ≈16.6 min + probe ≈3 min + emit ≈1 min), so the picorv32
   measure run launches detached immediately after the test
   binary builds; gcd s4 (~10 s) measures in the foreground.
5. **`.log` extracts committed** per the convention:
   `tests/designs/gcd/gcd.drt.unrouted-analysis.s4.log` and
   `tests/designs/picorv32/picorv32.drt.unrouted-analysis.s4.log`
   — full `--nocapture` output of the green runs (existing logs
   are raw cargo-test output, e.g. `picorv32.drt.wave-steer.on.log`
   at 335 KB; the s4 probe log lands ~300 KB, under 1 MB).
6. **`docs/results.md` entry** appended chronologically at the
   end: s4 decomposition tables (pins + distinct nets per class)
   for both designs, the shrank/persisted/grew comparison vs the
   steered-default pins, true-floor candidates, per-class
   next-mechanism recommendations, the output-invariant record,
   and "What was run". `docs/e6-drt.md`'s probe paragraph gets a
   short amendment naming the s4 legs and the posture-agnosticism
   argument above.

## Risks

- **picorv32 leg wall time ≈ 21 min × 2 runs** — the long pole.
  Mitigate: build first (`cargo test --release --no-run`), launch
  the measure run detached with output teed to a scratch path
  (the committed `.log` is written by the green-proof run),
  commit wip checkpoints before/after so a driver timeout loses
  nothing (the `drt-attach-refusal-census` resume pattern).
  Post-`drt-closure-pairs` memory is ~1.3 GiB RSS — no swap risk.
- **Literal pins are unknown until measured** — expected; the
  measure run prints everything. If run 2 diverges from run 1
  that is itself a finding (route determinism is pinned across
  thread counts; the probe is a pure function of `RouteDb`).
- **`attach_crosstab_lines`' `hard == true` assert under
  displacer** — argued to hold structurally: `failed ⊆ bad` every
  iteration under both `RipupMode`s, `hard ⟺ it == cap`, and
  `unrouted > 0` implies the loop ran to `cap`, so every
  `u.failed` pin's last attempt is the hard iteration
  (`maze.rs` ~7211-7215). Verified on the gcd measure run before
  the picorv32 pins are trusted.
- **In-process route vs the committed CLI s4 DEF** — expected
  byte-identical (same `LOADED_OPTS` = CLI `GraphOpts`,
  `threads = 0` vs CLI threads is pinned route-identical,
  `write_routed_def` output is thread-count independent). If the
  emitted DEF's xxh3/sha256 differs from `3804c7bf…`, that is a
  named residual to investigate — not something to re-baseline
  silently.
- **`unguided` / golden-name join on picorv32 s4** — `unguided`
  is join/db-derived (`absent_expected` ∩ io-pin-only),
  posture-free, so 67 + golden equality should hold unchanged;
  asserted, verified on measure.
- **`emit_leg`/`write_routed_def` on the s4 route** — same emit
  path `emit_gate` already runs on the default leg; an emit
  error would be a route-quality finding, not a probe artifact.

## Files

- `crates/grus-eda-core/tests/drt.rs` (s4 leg cells + helper + two
  probe legs + literal pins + DEF xxh3 pin)
- `crates/grus-eda-core/src/drt/probe.rs` (only if an observational
  gap surfaces — none expected; route path must not change)
- `docs/results.md`
- `docs/e6-drt.md`
- `tests/designs/gcd/gcd.drt.unrouted-analysis.s4.log`
- `tests/designs/picorv32/picorv32.drt.unrouted-analysis.s4.log`
