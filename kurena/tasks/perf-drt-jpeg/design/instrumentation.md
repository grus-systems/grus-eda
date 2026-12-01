# instrumentation — as built at `d8c34dd`

This file is now a record of what the wip checkpoint contains, not a
plan. Everything below is committed on `kurena/perf-drt-jpeg` at
`d8c34dd`; the verify suite (`cargo test --workspace --profile verify`
+ clippy `-D warnings`) was green on it, and gcd DEF output was
byte-identical with `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` on vs off
(`/tmp/perf-drt-jpeg/STATUS.md`).

## 1. `RoutePhases` — per-attempt phase record

`pub(crate) struct RoutePhases` at `maze.rs:297`, threaded as
`&mut RoutePhases` through `route_one_net` (`maze.rs:3154`) and
`extend_once` (`maze.rs:3011`). Durations: `graph`, `adj`,
`commit_probe`, `commit_route`, `hop_bfs`, `wave`, `death`, `extract`,
`attach`, `closure`, `geom`. Counters: `rounds`, `pq_pops`, `deaths`,
`paint_calls`, `closure_calls`.

Timing points (all `Instant::elapsed()` sums — printed, never read
back into a decision):

- `extend_once`: hop fill+BFS → `hop_bfs`; PQ loop → `wave`;
  `rounds`/`pq_pops` incremented per call/pop (`maze.rs:3029-3126`).
- Wave-death reachability BFS + blocker attribution → `death`
  (`maze.rs:3270-3464`).
- Extraction / `'outer` attach loop / `close_self_spacing` /
  geometry assembly → `extract` / `attach` / `closure` / `geom` in
  `route_one_net` after the extend loop.
- Caller side in `route_prepared` (`maze.rs:5357`): `mk_graph` →
  `graph`, `NetAdj::new` (`maze.rs:2681`) → `adj`, soft-arm commit
  split into `commit_probe` (`probe_collisions`) vs `commit_route`,
  hard arm `commit_route` per commit; min-area patch splits
  `patch_graph`/`patch_net`; RouteDb tail times `overlap_census` and
  `pin_overlap_census` separately.

## 2. Reporting (all `GRUS_DRT_TIMING`-gated, stderr only)

- `drt: phases iter=N graph=.. adj=.. hop=.. wave=.. death=..
  extract=.. attach=.. closure=.. geom=.. route=.. commit_probe=..
  commit_route=.. rounds=.. pq_pops=.. deaths=.. paint=..
  closure_calls=.. threads=N` — per iteration, both arms and probe.
- `drt: hard bi/N …` cumulative progress every 1,000 nets; sparse
  per-net lines unchanged.
- `drt: hard done bad=N <phase sums> elapsed=…` plus a bounded
  top-24 slowest-net table (`drt: hard top bi=… net=… pins=…
  nodes=… edges=… elapsed=… hop=… wave=… death=… attach=…
  closure=…`).
- `drt: HARD-PROBE` banner (always printed) when the env knob is set.
- `drt: iter` line unchanged — `search=`/`commit=` keep prior
  meaning; for the hard arm `commit=` still carries the whole serial
  arm (documented quirk), `drt: phases`/`drt: hard done` carry the
  real split.

## 3. `GRUS_DRT_HARD_PROBE` — snapshot-hard iteration

Read once in `route_prepared` (`maze.rs:5379`). When set, the hard
iteration runs the parallel arm's structure with `hard=true`:

- Arm selection: serial hard arm gated by `if hard && !hard_probe`
  (`maze.rs:5451`); the parallel arm passes `hard` through to
  `route_one_net`. Soft iterations unaffected (`hard` is false).
- Commit loop is the soft arm's minus `probe_collisions`, which is
  guarded `&& !hard` — hard mode records no provisionals, so
  `prov`/`res_demand`/`res_hist.apply` stay empty.
- Result: a coherent "hard-priced routing against the
  iteration-entry occupancy snapshot" — patch pass, collision
  censuses, emit all run normally and produce a deterministic DEF.
  **Measurement artifact, never a golden**: searches cannot see
  same-iteration commits, so contested nets may overlap; the
  `collisions` census reports that honestly.
- Determinism: same contract as the soft arm — pure searches against
  a shared snapshot + ordered commit ⇒ output is a function of
  inputs at any thread count. The probe DEF sha256 is a valid
  before/after identity check at jpeg scale.

Semantics note: probe per-net search cost is the *entry-occupancy*
cost. The real serial arm lets later nets see earlier commits — more
foreign blocks but also more commits to rasterize and more
wave-deaths. The picorv32 L1-vs-L2 pair measured that delta
([`measurement.md`](measurement.md)).

## 4. Output-inertness argument (why the checkpoint is safe)

- `RoutePhases` is write-only observational state threaded by
  `&mut`; no read feeds back into any decision (`AttachStats`
  precedent).
- `Instant::elapsed()` sums are printed, never compared.
- Probe mode changes which iteration shape runs only under an env
  var no test or golden path sets; unset ⇒ serial arm bit-identical
  (proved by the gcd DEF cmp leg).
- No `route_one_net` behavior, edge order, PQ key, occupancy
  mutation, or commit order is touched.

## 5. Harvested artifacts (inputs to measurement.md)

- jpeg L3′ probe: `/tmp/jpeg.l3probe.{err,out}`,
  `/tmp/jpeg.drt.probe.def` sha256
  `f305b93f7c88f29e553792a522368f2a61cec54d1cbf73bbed5f57b2f45b6494`.
- picorv32 L1 real: `/tmp/picorv32.l1.{err,out}`,
  `/tmp/picorv32.drt.timing.def` sha256
  `e545e3803ba40cc4d2d4d15a862189447d37620dc4e6be6b1f8f9c7246f6e427`.
- picorv32 L2 probe: `/tmp/picorv32.l2.{err,out}`,
  `/tmp/picorv32.drt.probe.def` sha256
  `d2996604cd726690b70b0d344df1f3d329f2ddff15cd6dd17b5c80281f292840`.
- Watcher/STATUS: `/tmp/perf-drt-jpeg/{watch.sh,watch.log,STATUS.md}`.
