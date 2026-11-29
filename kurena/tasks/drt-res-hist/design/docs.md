# docs — record spec for the implementation commits

## `docs/results.md` — dated entry

Format per recent entries (`### YYYY-MM-DD — drt-res-hist: <desc>
(v0.17.0)`):

- **Machine-context block** — same fields the `drt-scale-memory`
  revision-2 entry required (host, rustc, profile, thread count) —
  copy the block format verbatim from the most recent drt entry.
- **What ran**: literal `grus-eda drt` invocations (flags including
  `--res-hist-step`), designs, thread counts, which legs were
  detached vs suite-run. Name every leg actually executed; anything
  not run is named as not run.
- **Plateau table**: `iter_stats.prov_collisions` full series +
  tail-3, before vs after, gcd + picorv32 (`measurement.md` §1).
  State monotone/rising verdict explicitly — a rising tail triggers
  the §2.4 escalation note.
- **K2 sweep table**: step ∈ {4,8,16,32} × {unrouted, route_ms,
  prov tail} per design + chosen value + one-line rationale.
- **Default-config record**: unrouted, route_ms, peak RSS (method
  named), `commit=` elapsed before/after (`measurement.md` §3).
- **Determinism**: the thread-count digest pair.
- **Honest residuals**: picorv32 golden regen status; any sweep leg
  that couldn't run; `MAX_ITERS` left at 8 unless K2 evidence forced
  a recorded change (spec: record, don't silently change).

## `docs/e6-drt.md`

- §7 cost table: add the res-hist term row/footnote —
  `+ RES_HIST_STEP · Σ res_hist[distinct ResKey]` on every
  `hit_verdict == Some` edge under `OccMode::Enabled`, soft iters
  only; `RES_HIST_STEP = 8`, `RES_HIST_CAP = 1<<20`.
- §7 or the negotiation subsection: short paragraph describing
  Mechanism A as implemented — `ResKey`/`ResHist`/`shape_cells`
  pointer to `maze.rs`, demand(h) write side in the serial commit
  phase, `--res-hist-step` knob. Cross-reference
  `docs/e6-negotiation.md` §2 (keep it the spec of record; this doc
  describes what the code does).
- Occupancy/cell section if one exists: one line noting `ResHist`
  re-implements the `rasterize` window math for keys (model.md §3
  is the design rationale — docs get the *what*, design docs keep
  the *why*).

## `docs/status.md`

- E6 row: update the router status line — Mechanism A landed, version
  token 0.17.0, plateau outcome in one clause (e.g. "res-hist
  negotiation active; prov tail X→Y on gcd/picorv32"), unresolved
  residuals named (picorv32 golden staleness if still deferred,
  displacer fallback status).

## `docs/e6-negotiation.md` (optional, decide at implementation)

The proposal's header says "Status: proposal, not implemented". If
the convention is to flip mechanism status on landing, update §2's
status line to implemented-at-v0.17.0 with a pointer to results.md —
small, keeps spec-of-record honest. If sibling mechanisms stay
"proposal" until all land, leave it. Either is defensible; pick one
and say which in the commit message.
