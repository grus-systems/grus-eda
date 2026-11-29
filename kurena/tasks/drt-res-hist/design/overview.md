# drt-res-hist — overview

Pathfinder-style per-resource history cost for the E6 maze router
(`docs/e6-negotiation.md` §2, rev 5 — Mechanism A). Rip-up
negotiation today escalates only per-net (`hist[i]`); when ~89 % of
nets sit in `bad` together every `hist` increments in lockstep and
`iter_stats.prov_collisions` reaches a literal fixed point on
aes/ibex/jpeg. This ticket adds a congestion price that lives on the
**occupancy-grid resource**: cells contested during the serial commit
phase accumulate history, and every soft-iteration edge pays
`RES_HIST_STEP · Σ res_hist[cell]` for the cells its committed shape
covers — occupied or not.

## Scope

In scope (the spec's contract, `spec/goal.md`):

- `ResKey` / `ResHist` / `shape_cells` per `e6-negotiation.md` §2.1–2.2.
- Read side: unconditional `res_hist` term in `edge_cost`, gated
  `!hard && mode == OccMode::Enabled`, after `hit_verdict` returns
  `Some`; blocked edges skip the lookup; `OccMode::Disabled` output
  byte-identical.
- Write side: `demand(h)` cell-intersection formula per foreign `Hit`,
  deterministic `BTreeSet` dedup, +1 per key per soft iteration; hard
  iteration neither reads nor updates.
- K2 sweep {4, 8, 16, 32} on gcd + picorv32, plateau-metric
  before/after, determinism pin, goldens via committed scripts, docs.

Out of scope (named in the spec): provisional attach
(`drt-provisional-attach` / `drt-attach-probes` — the probe set this
ticket reads demand from grows later; store and cost term are
identical either way); displacer rip-up (§2.4 fallback — only if the
plateau metric shows a *rising*/non-monotone tail); present-cost
analog; `MAX_ITERS` changes unless K2 proves ≤6 readable units
insufficient (then record, do not silently change).

## Key decisions

1. **Resource = occupancy cell, not overlap tuple.** `ResKey
   { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }` selects one
   `lines_x`/`lines_y` slot (`x_axis` convention identical to `Mark`:
   `true` = `lines_x`/`coords_x`, vertical lines, along-coordinate y)
   plus an along-line bucket at per-layer quantum. `shape_cells`
   enumerates exactly the cells `Occupancy::rasterize` would project
   a committed rect onto: track lines inside the strict `w/2 + s`
   band on both axes × half-open `div_euclid` bucket range.
   `model.md` has the exact arithmetic.

2. **Committed rects only.** Wires/stubs use the ±`w/2` square-endcap
   rect (`span_rect`, the same formula `commit_route` rasterizes);
   via edges use each pair-default routing rect shifted to the
   placement, plus the `RelaxedVia` implied stub legs. The
   un-endcapped `exempt_obs` paint rect is never used for cells.
   Probe-side (`EdgeProbe`) and search-side (`edge_cost`) geometry
   resolve to the same rects — `api.md` §3 pins the invariant.

3. **`ResHist` lives in `maze.rs`**, beside `Occupancy` (it reads
   `occ.coords_*`/`halfw`/`spc`). `HashMap<ResKey, u32>` capped at
   `RES_HIST_CAP = 1<<20` per cell; `&ResHist` is shared read-only
   during parallel search (same snapshot discipline as `&Occupancy`),
   mutated only in the serial commit tail of `route_prepared`.

4. **Step is a `MazeConfig` field, not a bare const.** K2 requires
   sweeping {4, 8, 16, 32} without rebuilding per value; the step
   rides inside `ResHist` (`ResHist::new(tech, tracks, step)`),
   `MazeConfig.res_hist_step` defaults to `RES_HIST_STEP = 8`, and
   `grus-eda drt` gains `--res-hist-step` for the sweep legs —
   matching the `--occ`/`--max-iters` precedent. `api.md` §5.

5. **Quantum from the merged track grid, not LEF pitch.** Per-layer
   `quantum[l]` = minimum positive consecutive spacing across
   `tracks_x[l]`/`tracks_y[l]` (the grid the router actually walks;
   DEF `TRACKS` can override LEF `PITCH`), falling back to
   `min(pitch_x_dbu, pitch_y_dbu).max(1)` when a layer has <2 coords
   total. `model.md` §2 records the choice and fallback chain.

6. **Fallback demand rule (spec edge case).** When both
   `demand(h)` intersections are empty — possible only for a hit on a
   track exactly at the strict/inclusive window edge — `demand(h)`
   additionally unions the ResKeys on the hit's own scanned line
   (`Hit.line` → `line_idx` via `coords_*` `partition_point`,
   `Hit.x_axis` selects the array) covering the clamped along-overlap
   interval `[min(h.lo,h.hi), max(h.lo,h.hi)]` bucketed half-open.
   Every hit then records ≥1 key. This is the literal reading of
   `e6-negotiation.md` §2.2 ("For that case, `demand(h)` additionally
   unions …"); the alternative always-union reading was rejected —
   it would charge the detection line on every hit and inflate demand
   beyond the spec'd intersections.

7. **`route_one_net`/`edge_cost`/`extend_once`/`probe_collisions`/
   `record_hits` gain parameters.** `probe.rs` and `main.rs` are
   touched for signature/CLI propagation — outside the spec's
   `## Files` list, justified in `api.md` §6. Internal
   `route_one_net` test callers pass `&ResHist::default()`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `ResKey`, `ResHist`,
  `shape_cells`, quantum table, `edge_cost` read term,
  `probe_collisions`/`record_hits` write side, iteration-end update
  in `route_prepared`, `MazeConfig.res_hist_step`, cost consts,
  internal unit pins
- `crates/grus-eda-core/src/drt/probe.rs` — pass an empty
  `ResHist::default()` at the `route_one_net` call (probe occupancy
  has no negotiable marks; keeps probe output unchanged)
- `crates/grus-eda-core/tests/drt.rs` — integration pins (divergence,
  Disabled byte-identity, digest re-pin)
- `crates/grus-eda/src/main.rs` — `--res-hist-step` arg +
  `MazeConfig` literal field
- `Cargo.toml` — `[workspace.package]` version bump (pub config
  surface change → minor: 0.16.1 → 0.17.0)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` — dated
  entry, §7 cost/mechanism text, status row
- `tests/designs/gcd/gcd.drt.ours.reference.json`,
  `tests/designs/gcd/gcd.drt.ours.routed.def` — regenerated via
  `tests/designs/generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd`
  (route digest moves by design)
- `kurena/tasks/drt-res-hist/design/` — these documents

`tests/designs/picorv32/picorv32.drt.ours.reference.json` regen is
attempted (~1 h+ route); if deferred it is named in `docs/results.md`
exactly as `drt-unrouted-analysis` named the same deferral — the
picorv32 golden was already stale at v0.16.1.

## Verification summary

- `cargo test --workspace --profile verify` + clippy `-D warnings`
  (workflow.toml pair) after every commit.
- Prove-it-red pins in `tests.md` §3 — a contested resource's
  history must increment and price a later edge; break the term and
  the test must go red.
- Plateau metric, K2 sweep, census/RSS, determinism, goldens per
  `measurement.md`; doc text per `docs.md`.
