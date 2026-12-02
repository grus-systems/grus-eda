# invariants — identity, determinism, rayon contracts

Rev 1. Every optimization candidate in
[`stragglers.md`](stragglers.md) is **output-invariant by
construction** — same computed values, faster or on more threads.
This doc pins what "invariant" must mean measurably, and the
battery that proves it. A candidate that cannot meet these does
not ship; it becomes a named residual instead.

## Contracts

### C1 — `--no-wave-steer` byte-identical

The OFF route must be bit-identical to the pre-change OFF route on
every design. Our changes are mode-independent pure-function
speedups, so OFF identity follows from general output-invariance —
but it is verified, not assumed:

- B0-vs-B1 `--no-wave-steer --max-iters 2` jpeg leg → DEF sha256
  equal (R2 anchors B0; each B1 leg re-proves).
- Existing pins stay green: `GCD_OCC_OFF_DIGEST`,
  `test_e2e_ours_def_deterministic_gcd`, the
  `drt-wave-steer-default` M2 opt-out leg (`--no-wave-steer` gcd
  DEF `cmp`-identical to `gcd.drt.ours.routed.def`).

### C2 — `OccMode::Disabled` byte-identical

`--occ disabled` is the fail-proof knob — Disabled-on-B1 must equal
Disabled-on-B0. Specific watch-points for this ticket:

- `attach_offers` stays gated on `mode == OccMode::Enabled` — the
  parallel offers path must preserve the `None` under Disabled
  (no table, no surcharge, no `steer_*` counters moving).
- `prov_enabled`/`res_active` conjuncts unchanged; `edge_cost`
  behavior under Disabled identical (stats batching changes only
  *where* counters accumulate, not their sums or any priced value).
- Verification: `GCD_OCC_OFF_DIGEST`-class pins + a gcd CLI
  Disabled leg B0-vs-B1 (`cmp`); jpeg Disabled leg optional
  (R4).

### C3 — determinism + rayon contracts

- **Thread-count determinism:** `RAYON_NUM_THREADS=1` vs default
  on the gcd CLI leg → `cmp` DEFs; the jpeg B1 leg's DEF must
  equal R1's regardless of pool size. Every parallel section must
  produce identical *values* at any thread count — BFS distances
  are unique, `par_iter().collect()` on indexed iterators
  preserves order, atomic min-reduces/scatter-claims are
  order-free, stats folds are commutative sums.
- **Per-call pools:** all intra-attempt parallelism runs inside
  `drt_pool(cfg.threads)` — soft arm already inside
  `pool.install`; the serial hard arm wraps each attempt in
  `pool.install` so nested `par_iter`s join the configured pool,
  never the global one. `cfg.threads` semantics unchanged.
- **No new ambient state:** no `static mut`, no env-var behavior
  changes (`GRUS_DRT_TIMING`/`GRUS_DRT_MEM`/`GRUS_DRT_HARD_PROBE`
  semantics preserved — HARD_PROBE stays a measurement artifact).

### C4 — counter semantics

Counters are observational; identity is proven by DEF/digest/
census, not counters. Allowed deltas, each documented per commit:

| counter | allowed change | reason |
|---|---|---|
| `pq_pops`, `deaths`-path exploration | may **decrease** | seed-skip removes MAX-hop entries that only drained on wave-death; successful rounds unchanged |
| `res_hist.stats` totals (`pops`, `cost_calls`, `cost_hits`, `gets`, `cells_*`, `keys_*`, `ecalls*`, `fhits`, `demand_keys`, `attach_cands`) | **bit-identical sums** | batching folds per-attempt locals once — commutative addition; the `drt: res iter=`/`totals` lines must print identical values |
| `phases.*` wall times, `route_ms`, RSS | expected to **drop** | the point of the ticket; reported, not gated |
| `ec_memo_hit`/`ec_memo_miss`, `rounds`, `cl_*`, `steer_*`, `marks+=`/`marks-=`, census counts | **bit-identical** | same work, same decisions — any drift is a bug, stop and diagnose |
| `RoutePhases` new fields (`offers`, `surcharge`, `seeds`, SlowNet `graph`/`adj`) | new columns only | appended to `drt:` lines; existing fields keep meaning |

### C5 — output surfaces

- Emitted DEF byte-identical B0-vs-B1 on every leg design (jpeg
  R1 anchor + gcd/picorv32 goldens via `generate_*_ours.sh` +
  `check_*_ours.sh` where regenerated fixtures apply).
- Route digest pins unchanged (`GCD_ROUTE_DIGEST`,
  `GCD_OCC_OFF_DIGEST`, picorv32 census literals).
- `unrouted` census, `unrouted_kinds`, `unrouted_blockers`,
  `drt:` line *formats* preserved (new fields appended only).
- `RouteDb`/report JSON contents unchanged — no new serialized
  fields unless a knob ships (none planned).

## Verification battery (per optimization commit)

0. **Port/compile gate:** `cargo check --all-targets` clean;
   `cargo clippy --workspace --all-targets -- -D warnings` clean.
1. **Unit pins:** new tests prove each mechanism on fixtures —
   parallel-BFS `hop[]` == serial BFS `hop[]` (incl. MAX regions);
   stats-fold sums == direct bumps; seed-skip leaves successful
   `found`/`parent`/`dist` untouched; offers table identical
   serial-vs-parallel; graph/adj cache hit returns identical
   structures. `cargo test -p grus-eda-core drt` green.
2. **Small-design identity:** gcd + picorv32 steered/OFF/
   Disabled legs B0-vs-B1 — DEF `cmp`/sha256, digest pins,
   census literals (the `drt-wave-steer-default` M1/M2 pattern).
3. **Determinism:** `RAYON_NUM_THREADS=1` vs default gcd CLI leg
   → `cmp`; B1 jpeg leg DEF == R1 sha256.
4. **Full gate:** `cargo test --workspace --profile verify`
   (workflow.toml verify command) green before the commit is
   considered done.
5. **jpeg A/B leg** per candidate batch ([`measurement.md`](measurement.md)
   B-legs): B1 steered `--max-iters 2`, same-session vs R1 — DEF
   sha equal, counters equal-or-explained-lower, wall delta
   reported with contention caveat.

## Prove-it-red spot checks

- Parallel BFS: temporarily serialize one level's claim path (or
  run the serial BFS and diff `hop[]` in a debug assert on a
  fixture) — the pin must fail if values diverge.
- Stats batching: a test that bumps via local+fold and asserts
  `res_hist.stats.totals()` equals the direct-bump totals.
- Seed-skip: fixture where a MAX-hop seed exists — assert the
  wave result and `found` are unchanged vs unskipped.
- Graph cache: assert a cache hit returns `NetGraph`/`NetAdj`
  field-equal to a fresh build (or reuse the existing
  `test_net_graph_rebuild_identity` pattern).

## Files

- `crates/grus-eda-core/tests/drt.rs` — new unit/integration pins
- `tests/designs/gcd/`, `tests/designs/picorv32/` — identity-leg extracts (only if legs run)
- `docs/results.md` — battery outcomes per commit
