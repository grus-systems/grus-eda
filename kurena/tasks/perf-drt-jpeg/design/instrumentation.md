# instrumentation — what to measure and how

Goal: every row of the phase split and every named sink must come
from a counter or a timer in this diff — nothing inferred from wall
time alone. All printing stays on stderr under the existing
`GRUS_DRT_TIMING` gate (stdout census lines are a contract); all
*collection* is cheap enough to run unconditionally (~20
`Instant::now()` per attempt plus 2 per `extend_once` round —
negligible against ms-scale attempts), which keeps the hot path free
of env checks.

## 1. `RoutePhases` — per-attempt phase record

New `pub(crate)` struct in `maze.rs` (next to `AttachStats`,
`maze.rs:261`):

```text
RoutePhases {
    // durations — caller fills graph/adj/commit_*, route_one_net fills the rest
    graph: Duration,      // mk_graph / build_net_graph
    adj: Duration,        // NetAdj::new
    commit_probe: Duration,   // probe_collisions replay (soft arm only)
    commit_route: Duration,   // commit_route rasterize
    hop_bfs: Duration,    // extend_once goal-direction BFS
    wave: Duration,       // extend_once weighted PQ + edge_cost
    death: Duration,      // wave-death reachability BFS + blocker attribution
    extract: Duration,    // used_edges -> hlines/vlines/vplaced
    attach: Duration,     // try_pin_paint calls (all 'outer passes)
    closure: Duration,    // close_self_spacing + close_voids fixpoint
    geom: Duration,       // wires/vias/fills assembly -> NetOutcome::Routed
    // counters
    rounds: u64,          // extend_once calls (= wave rounds attempted)
    pq_pops: u64,         // PQ pops inside extend_once
    deaths: u64,          // wave-death postmortems run
    paint_calls: u64,     // try_pin_paint calls
    closure_calls: u64,   // close_self_spacing calls
}
```

`route_one_net` gains a `phases: &mut RoutePhases` parameter after
`stats` (`maze.rs:3078`). Internal timing points:

- `extend_once` (`maze.rs:2942`): time the `hop` fill+BFS block
  (`2957-2983`) into `hop_bfs`, the PQ loop (`2985-3050`) into `wave`;
  `rounds += 1` per call, `pq_pops += 1` per pop.
- Wave-death block (`3190-3389`): `death` around the reachability BFS
  + blocker attribution; `deaths += 1`.
- Extraction (`3403-3477`): `extract`.
- `'outer` attach loop (`3500-3536`): `attach` accumulated per
  `try_pin_paint` call; `paint_calls += 1` per call.
- `close_self_spacing` call (`3537-3547`): `closure` per call;
  `closure_calls += 1`.
- Geometry assembly (`3590` to the `NetOutcome::Routed` return):
  `geom`.

Callsite updates (7): `route_prepared` hard arm (`5290`) and
soft-arm `map_init` (`5354`), `probe.rs:428`, and the in-file
test/helper calls (`maze.rs:6181`, `7346`, `8013`, `8078`). Tests/
probe pass `&mut RoutePhases::default()` — the probe leg is not a
phase-attribution target.

Caller side (`route_prepared`): time `mk_graph` → `graph`,
`NetAdj::new` → `adj` at both arm callsites; in the soft-arm commit
loop time `probe_collisions` → `commit_probe` and `commit_route` →
`commit_route` separately (today they share `tc.elapsed()`,
`maze.rs:5385-5440`); the hard arm times `commit_route` per commit
(`5296`). The min-area patch pass (`5539-5554`) splits `mk_graph`
(`patch_graph`) from `patch_net_min_area` (`patch_net`) — extend the
existing `drt: min-area patch` line rather than adding a new one.
RouteDb tail: wrap `overlap_census` and `pin_overlap_census`
(`5597-5605`) in separate `Instant`s → `drt: census` line.

## 2. Reporting (all `GRUS_DRT_TIMING`-gated, stderr only)

- Per iteration, both arms and probe mode — one line:
  `drt: phases iter=N graph=.. adj=.. hop=.. wave=.. death=..
   extract=.. attach=.. closure=.. geom=.. route=.. commit_probe=..
   commit_route=.. rounds=.. pq_pops=.. deaths=.. paint=..
   closure_calls=.. threads=N`
  (`route` = `route_one_net` wall per attempt summed; cross-checks
  against the sum of inner fields). The existing `drt: iter` line is
  unchanged — `search=`/`commit=` keep their current meaning; for the
  hard arm `commit=` still carries the whole serial arm (documented
  quirk), the new line carries the real split.
- Hard arm / probe arm progress: cumulative line every 1,000 nets —
  `drt: hard bi/N graph=.. adj=.. route=.. commit=.. elapsed=..` —
  so a killed/truncated run still yields rates. Per-net sparse lines
  (`drt:   net[bi/N] ...`, `5320-5332`) stay as-is.
- Hard arm end: `drt: hard done bad=N <phase sums> ` plus a bounded
  **top-24 slowest-net table** — `(bi, net name, pins, nodes,
  edges, elapsed, hop, wave, death, attach, closure)`. Keep a
  min-heap of 24 entries keyed on elapsed; net name resolved via
  `db.strings` only for candidates that enter the heap (check
  elapsed against the current min first — no per-net allocation on
  the common path). Same table printed by probe mode.
- Probe mode banner (always, not timing-gated):
  `drt: HARD-PROBE — hard iteration runs snapshot-parallel hard-priced
   search + serial commit; output is a measurement artifact`.

## 3. `GRUS_DRT_HARD_PROBE` — snapshot-hard iteration

Env-gated diagnostic, read once in `route_prepared` beside `timing`
(`5216`). When set, the hard iteration (`it == cap`) runs the
**parallel arm's structure with `hard=true`**:

- Arm selection becomes `if hard && !probe { serial } else {
  parallel }`; the parallel arm passes `hard` (not literal `false`)
  to `route_one_net` — soft iterations are unaffected (`hard` is
  false there), the probe iteration passes `true`.
- The commit loop is the soft arm's minus `probe_collisions`: hard
  mode records no provisionals, so `prov`/`prov_pins`/`res_demand`
  stay empty and `res_hist.apply` is unreachable anyway (the `if
  hard` break at `5456` fires first). Guard the
  `probe_collisions` call with `&& !hard` — today it is unreachable
  under `hard` only because the serial arm is a different branch;
  probe mode makes the parallel branch serve `hard`, so the guard
  must be explicit.
- Everything else is identical: `commit_route`, `marks`, `routes`,
  `res_of`, `failed`, `stub_outside_cover`, `iter_stats`
  (`prov_collisions = 0`, honest), `unrouted = failed`, `break`.
  The resulting `RouteDb` is a coherent "hard-priced routing against
  the iteration-entry occupancy snapshot" — patch pass, collision
  censuses, emit all run normally and produce a deterministic DEF.
  It is a **measurement artifact, never a golden**: searches cannot
  see same-iteration commits, so contested nets may overlap — the
  `collisions` census reports that honestly.

Determinism: identical contract to the soft arm — pure searches
against a shared snapshot + ordered commit ⇒ output is a function of
inputs at any thread count. The probe leg's emitted DEF sha256 is
therefore a valid before/after identity check at jpeg scale
([`verification.md`](verification.md)).

Semantics note for the docs: probe-mode per-net search cost is the
**entry-occupancy** cost. The real serial arm lets later nets see
earlier commits — more foreign blocks (hard-prunes the wave sooner)
but also more commits to rasterize and more wave-deaths to
postmortem. The picorv32 real-vs-probe pair measures that delta
directly; jpeg reports both numbers and the calibrated bound.

## 4. Why each piece is output-inert

- `RoutePhases` is write-only observational state threaded by
  `&mut`; no read feeds back into any decision. `AttachStats`
  precedent (`maze.rs:5252-5255`).
- `Instant::elapsed()` sums are printed, never compared.
- Probe mode changes *which* iteration shape runs only under an env
  var no test or golden path sets; unset ⇒ the serial arm runs
  bit-identically (proved by the gcd DEF cmp leg,
  [`verification.md`](verification.md)).
- No `route_one_net` behavior, edge order, PQ key, occupancy
  mutation, or commit order is touched.
