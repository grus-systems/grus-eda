# drt-res-hist: per-resource history cost (Pathfinder-style)

Design spec: `docs/e6-negotiation.md` §2 (rev 4) — Mechanism A.
Depends on nothing; lands after `drt-attach-probes` only because
the probe set it reads demand from is larger then (the store and
cost term are identical either way).

## Problem

Rip-up negotiation reaches a literal fixed point at scale:
`iter_stats.prov_collisions` plateaus bit-identical across soft
iterations on aes (680,430 ×5), ibex (621,771 ×4), and jpeg
(968,786 ×3), with ~89 % of nets collision-involved every soft
iteration. Cost escalation is per-net only (`hist[i]`); when ~89 %
of nets sit in `bad` together every `hist` increments in lockstep,
relative prices never change, and searches replay identically.
There is no signal that says "this resource is over-demanded".

## Required changes (per `docs/e6-negotiation.md` §2 — the doc is
the spec of record; this lists the contract)

1. `ResKey { layer: u8, x_axis: bool, line_idx: u32, seg: i32 }` —
   an occupancy-grid cell. `seg` buckets the along-line coordinate
   at `RES_HIST_QUANTUM` (initial: layer min track pitch), `i32`
   via `div_euclid`, half-open buckets
   `lo.div_euclid(q) ..= (hi - 1).max(lo).div_euclid(q)`.
2. `shape_cells(shape) -> ResKey set` — maps a committed rect to
   cells exactly as `Occupancy::rasterize` projects it: track lines
   inside the `w/2 + s` band on both axes × bucketed extents.
   **Committed rects only** — wires/stubs with ±`w/2` square
   endcaps, never the un-endcapped `exempt_obs` paint.
3. `ResHist` store (`HashMap<ResKey, u32>`, cap `RES_HIST_CAP` =
   1<<20), read-only/shared during parallel search, mutated only in
   the serial commit/update phase.
4. **Read side**: `edge_cost` computes `shape_cells` of the
   candidate's committed shape (wire rect; via rects + `RelaxedVia`
   implied stub legs) once per call and adds
   `RES_HIST_STEP · Σ res_hist[distinct keys]` to every candidate —
   occupied or not — gated on `!hard && mode == OccMode::Enabled`,
   after `hit_verdict` returns `Some`. `RES_HIST_STEP` initial 8
   (= `HIST_STEP`); sweep {4, 8, 16, 32} on gcd + picorv32 and
   record the pick.
5. **Write side**: during the serial commit phase,
   `probe_collisions`/`record_hits` compute per foreign `Hit`
   `demand(h) = (shape_cells(own ⊕ s) ∩ shape_cells(hit_bbox(h))) ∪
   (shape_cells(own) ∩ shape_cells(hit_bbox(h) ⊕ s))` where `⊕ s`
   expands by layer spacing `s` and `own` is the committing probe's
   committed rect. Keys collect into a deterministic
   `BTreeSet<ResKey>` per iteration, deduped across hits/edges/nets;
   each key increments by 1 at iteration end. `Hit.x_axis`/`Hit.line`
   are not used for keys.
6. Hard iteration: `res_hist` neither read nor updated. Hard-mode
   blocking semantics unchanged.
7. `Occupancy`-`Disabled`: byte-identical — no lookups, no updates.

## Verification contract

- `iter_stats.prov_collisions` tail on gcd and picorv32 recorded
  before/after — acceptance is a descending or shrinking tail;
  a rising/non-monotone tail is the herd-oscillation signal that
  escalates to the displacer rip-up fallback (`docs/e6-negotiation.md`
  §2.4) — report it, do not silently ship.
- Unrouted census, `route_ms`, peak RSS on gcd + picorv32 recorded
  in a dated `docs/results.md` entry; K2 sweep table included.
- Determinism: route digest thread-count independent.
- `route_digest` moves → goldens regenerate via committed scripts.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `ResKey`, `ResHist`,
  `shape_cells`, `edge_cost`, `probe_collisions`/`record_hits`,
  iteration-end update in `route_prepared`
- `crates/grus-eda-core/tests/drt.rs` — pins (incl. a prove-it-red:
  a contested resource's history increments and prices a later
  edge)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`

Out of scope: provisional attach (`drt-provisional-attach`);
displacer rip-up (fallback only if §2.4 trigger fires); present-cost
analog; `MAX_ITERS` changes unless K2 shows ≤6 readable units
insufficient (then record, do not silently change).
