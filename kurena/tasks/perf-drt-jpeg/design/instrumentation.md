# instrumentation — merged target state on dev HEAD

Rev 2: this file now specifies the instrumentation surface **as it
must exist after the semantic port** onto dev `97108db` — not the
old-base `d8c34dd` build. The old-base record (what was built and
verified green there) is superseded by [`port.md`](port.md); the
harvested artifacts and numbers live in
[`measurement.md`](measurement.md).

## 1. `RoutePhases` — per-attempt phase record (unchanged design)

`pub(crate) struct RoutePhases`, threaded as `&mut RoutePhases`
through `route_one_net` (last param) and `extend_once` (last
param), carried out of the parallel arm inside `ArmOutcome.phases`.
Durations: `graph`, `adj`, `commit_probe`, `commit_route`,
`hop_bfs`, `wave`, `death`, `extract`, `attach`, `closure`, `geom`,
`route` (caller-side). Counters: `rounds`, `pq_pops`, `deaths`,
`paint_calls`, `closure_calls`, `ec_memo_hit`, `ec_memo_miss`.
`AddAssign` folds per-attempt records into `phases_iter`.

On the merged tree it coexists with dev's `res_hist.phase`
(`PhaseStats`: wave/extract/attach/close/tail ns, global atomic
sums powering `drt: phase iter=`/`drt: phase totals`) and
`res_hist.stats` (`ResStats`: pops/ecalls/gets/cost_calls/
cost_hits/…, powering `drt: res iter=`/`drt: res totals` and the
enriched per-net eprintln). All three are observational; none
feeds a decision.

## 2. Memo counters — two views of the same event

- `res_hist.stats`: `cost_calls` bumps per arc examination,
  `cost_hits` per memo hit (dev semantics, kept verbatim around
  the Vec lookup).
- `RoutePhases`: `ec_memo_miss` per real `edge_cost` call,
  `ec_memo_hit` per served repeat.

Invariant: per attempt, `ec_memo_hit + ec_memo_miss ==
cost_calls`-share of that attempt — a free engagement cross-check
between the two counter families.

## 3. Reporting (all `GRUS_DRT_TIMING`-gated, stderr only)

Merged surface = dev's lines **plus** ours:

- Dev (kept): `drt: iter`, `drt: attach iter=`, `drt: res iter=`
  (per-iter deltas via `prev_res`), `drt: phase iter=` (via
  `prev_phase`), `drt: attach-census`, `drt: min-area patch`,
  `drt: occ-scan totals`, `drt: res totals`, `drt: phase totals`,
  `drt: mem …`, enriched per-net `drt:   net[…]` lines with res +
  phase fields.
- Ours (added): `drt: phases iter=N graph=… adj=… hop=… wave=…
  death=… extract=… attach=… closure=… geom=… route=…
  commit_probe=… commit_route=… rounds=… pq_pops=… deaths=…
  paint=… closure_calls=… ec_memo_hit=… ec_memo_miss=…
  threads=N`; serial-arm cumulative `drt: hard bi/N …` every
  1,000 nets; `drt: hard done bad=N <phase sums> elapsed=…`;
  bounded top-24 `drt: hard top bi=… net=… pins=… nodes=…
  edges=… elapsed=… hop=… wave=… death=… attach=… closure=…`
  (fed by `SlowNet`/`note_slow` in both arm shapes).
- `drt: HARD-PROBE` banner prints unconditionally when the env var
  is set.

## 4. `GRUS_DRT_HARD_PROBE` — snapshot-hard iteration (unchanged)

Read once in `route_prepared`. When set, the hard iteration runs
the parallel arm's structure with `hard=true`:

- Arm selection: serial hard arm gated by `if hard && !hard_probe`;
  the parallel arm passes `hard` through to `route_one_net`.
- Commit loop is the soft arm's minus `probe_collisions`
  (`&& !hard` guard), so `prov`/`res_demand`/`res_hist.apply` stay
  empty and the fold's `prov_enabled` arg is `false` under probe.
- Result: coherent "hard-priced routing against the
  iteration-entry occupancy snapshot" — patch pass, collision
  censuses, emit all run normally and produce a deterministic DEF.
  **Measurement artifact, never a golden**: searches cannot see
  same-iteration commits, so contested nets may overlap; the
  `collisions` census reports that honestly.
- Determinism: same contract as the soft arm — pure searches
  against a shared snapshot + ordered commit ⇒ output is a
  function of inputs at any thread count.

## 5. `NetRun.ecost` — dense per-attempt memo (replaces
`cost_cache`)

`ecost: Vec<u64>` sized `g.edges.len() + g.via_edges.len() +
adj.relax.len()` — the unified `adj_eidx` space — allocated once
per attempt in `NetRun::new` (new `edge_space` param), shared
across the attempt's `extend_once` rounds, dropped with it. This
is the same memoization dev shipped as
`cost_cache: HashMap<u32, Option<u32>>` — identical purity argument
(`occ` is `&Occupancy` until the post-search commit;
`hist`/`hard`/`mode`/`res_hist`/`attach_offers`-derived surcharge
inputs are per-attempt constants; the surcharge itself is applied
*after* the memo lookup and is not cached) — with O(1) index
lookup instead of hash+probe. Encoding: `u64::MAX` unevaluated,
`u64::MAX - 1` blocked (`None`), else the `u32` cost. Scoped to
`NetRun`: never shared across attempts or iterations.

Call sites for `NetRun::new` (all gain `edge_space`):
`route_one_net`, the paint fixture (~maze.rs:9193 on dev), and
`steer_run` (~maze.rs:10021).

## 6. Output-inertness argument (merged tree)

- `RoutePhases`, `SlowNet`, `ArmOutcome` fields, `note_slow` heap:
  write-only observational state; nothing reads them back into a
  decision (`AttachStats`/`AttachAttemptCensus` precedent).
- `Instant::elapsed()` sums and `res_hist.stats`/`phase` bumps:
  printed/counted, never compared.
- `ecost` hit returns the bit-identical `Option<u32>` the
  recompute would — same purity proof dev used for `cost_cache`;
  the only observable deltas are fewer occ-scan counter
  increments and less wall time.
- Probe mode changes iteration shape only under an env var no
  test/golden path sets; unset ⇒ serial arm bit-identical.
- No edge order, PQ key, `attach_w` surcharge, occupancy mutation,
  commit order, or census content is touched by the port.

## 7. Old-base artifacts (preserved, pre-merge measurements)

Measured on `d8c34dd`/`8133650` (base `9319326` — **before**
`cost_cache`, `wave_steer`, and the census existed):

- jpeg L3′ probe: `/tmp/jpeg.l3probe.{err,out}`,
  `/tmp/jpeg.drt.probe.def` sha256
  `f305b93f7c88f29e553792a522368f2a61cec54d1cbf73bbed5f57b2f45b6494`;
  post-fix `/tmp/jpeg.drt.probe.fix.def` — **same sha**.
- picorv32 L1 real: `/tmp/picorv32.l1.{err,out}`,
  `/tmp/picorv32.drt.timing.def` sha256 `e545e380…f6e427`;
  post-fix `/tmp/picorv32.drt.timing.fix.def` — same sha.
- picorv32 L2 probe: `/tmp/picorv32.l2.{err,out}`,
  `/tmp/picorv32.drt.probe.def` sha256 `d2996604…f292840`;
  post-fix `/tmp/picorv32.drt.probe.fix.def` — same sha.

These anchors remain the identity references for the merged-base
legs **only where the inputs are unchanged** — wave_steer off +
census observational means the routed DEF should be identical, but
the merged tree must re-earn that claim with fresh shas on the
merged build (verification.md).
