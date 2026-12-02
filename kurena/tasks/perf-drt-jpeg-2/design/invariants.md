# invariants — identity, determinism, rayon contracts

Rev 2. The shipped candidates (S1 parallel hop BFS, S2 ResStats
batching, S5b attempt-pair cache, S6a seed heapify,
instrumentation) are **output-invariant by construction** — same
computed values, faster or on more threads. This doc pins what
"invariant" means measurably and records the evidence that now
exists. A candidate that cannot meet these does not ship; it
becomes a named residual instead (stragglers.md §residuals).

## Contracts

### C1 — `--no-wave-steer` byte-identical

The OFF route must be bit-identical to the pre-change OFF route on
every design. Evidence on record:

- **jpeg B0 steered identity is proven; jpeg B1-OFF leg is
  optional** — `r1.steer`/`r3.steer.i3`/`b1.steer` DEFs share
  sha256 `43f146a1…13e64`; `r2.off` (`fc191d61…`) is the B0 OFF
  anchor. A B1 `--no-wave-steer` leg (sha must equal `fc191d61…`)
  is spec'd budget-gated in measurement.md §optional legs; if
  skipped, OFF identity rests on (a)–(c) below.
- (a) Every shipped change is mode-independent: `wave_steer`
  only gates `attach_offers`/`attach_surcharge_table`
  construction — OFF never builds the table, so the parallel
  BFS / stats fold / attempt cache / heapify paths execute
  identically under either mode.
- (b) The steered B0-vs-B1 identity exercises the same machinery
  end-to-end at jpeg scale.
- (c) Existing pins green on B1 in `cargo test --workspace
  --profile verify`: `GCD_OCC_OFF_DIGEST`,
  `test_e2e_ours_def_deterministic_gcd`, the
  `drt-wave-steer-default` M2 opt-out leg (`--no-wave-steer` gcd
  DEF `cmp`-identical to `gcd.drt.ours.routed.def`).

### C2 — `OccMode::Disabled` byte-identical

`--occ disabled` is the fail-proof knob — Disabled-on-B1 must
equal Disabled-on-B0. Watch-points held:

- `attach_offers` stays gated on `mode == OccMode::Enabled` —
  the instrumentation did not add an offers/surcharge path under
  Disabled (no table, no surcharge, no `steer_*` movement).
- `prov_enabled`/`res_active` conjuncts unchanged; `edge_cost`
  behavior under Disabled identical (stats batching changes only
  *where* counters accumulate, not their sums or any priced
  value — the fold is a commutative sum).
- Verification: `GCD_OCC_OFF_DIGEST`-class pins + gcd CLI
  Disabled leg B0-vs-B1 (`cmp`) via the verify suite; jpeg
  Disabled leg not run (R4 descoped — digest pins +
  mode-independence carry it; recorded in results.md).

### C3 — determinism + rayon contracts

- **Thread-count determinism:** `RAYON_NUM_THREADS=1` vs default
  pins hold via the verify suite; the jpeg B1 leg's DEF equals
  R1's sha256 regardless of pool size (the parallel BFS produces
  identical `hop[]` at any thread count — BFS levels are unique,
  each distance claimed exactly once; `par_iter().fold/reduce`
  collects are order-preserving where order matters).
- **Per-call pools:** all intra-attempt parallelism runs inside
  `drt_pool(cfg.threads)` — the serial hard arm wraps each
  attempt in `pool.install` so the gated hop BFS joins the
  configured pool, never the global one. `cfg.threads`
  semantics unchanged.
- **No new ambient state:** no `static mut`, no env-var behavior
  changes (`GRUS_DRT_TIMING`/`GRUS_DRT_MEM`/
  `GRUS_DRT_HARD_PROBE` semantics preserved — HARD_PROBE stays a
  measurement artifact). `AttemptCache` is per-`route_prepared`
  call state, not ambient.

### C4 — counter semantics

Counters are observational; identity is proven by DEF/digest/
census, not counters. **Measured on the legs:** every work
counter is bit-identical B0-vs-B1 — `pq_pops`, `rounds`,
`deaths`, `paint`, `closure_calls`, `cl_*`, `ec_memo_hit`/
`ec_memo_miss`, `steer_paid`/`steer_blocked`, `marks+=`/`marks-=`,
census counts, and the `drt: res` totals (`cost_calls`=15.86 G,
`cost_hits`=15.63 G identical across R1/R2/R3/B1 iter-1).

| counter | allowed change | status on jpeg legs |
|---|---|---|
| `pq_pops`, `deaths`-path exploration | may **decrease** (seed-skip) | **unchanged** — S6b was rejected; heapify preserves the pop sequence exactly |
| `res_hist.stats` totals | **bit-identical sums** | **verified** — `drt: res iter=`/`totals` print identical values; fold is a commutative per-round sum |
| `phases.*` wall times, `route_ms`, RSS | expected to **drop** (RSS may rise — `cache=`) | reported, not gated; `route_ms` −40 % with contention caveat |
| `RoutePhases` new fields (`offers`, `surcharge`, `seeds`, `seeds_max`, SlowNet/hard-top `graph`/`adj`, mem `cache=`) | new columns only | appended; existing fields keep meaning; B0 logs simply lack the columns |

#### C4 addendum — `res_hist.stats` mid-iteration lag (review low)

S2 batches the wave's three hot bumps (`pops`, `cost_calls`,
`cost_hits`) into per-`extend_once` locals folded once per round
(`maze.rs` fold site). Consequence for **observers**:
`res_hist.stats.totals()` may under-report those three fields by
up to one in-flight wave per worker — mid-iteration readers (the
`drt: net[…]` debug prints on the >500 ms / every-500th path,
any future mid-attempt diagnostic) see pre-fold values. This is
documented at the fold site and mirrored in `docs/e6-drt.md`.
It is **not** a correctness issue: no routing decision reads
stats mid-attempt (`res_hist.get`/`cells` read the price map,
`pricing()` reads config), and every iteration-end print
(`drt: res iter=`, `drt: res totals`) runs after all folds →
exact. The other stat fields (`ecalls`, `edges_priced`, `gets`,
`cells_*`, `keys_*`, `fhits`, `demand_keys`, `attach_cands`)
stay direct bumps and never lag.

### C5 — output surfaces

- Emitted DEF byte-identical B0-vs-B1: **verified on jpeg** —
  `r1.steer`/`r3.steer.i3`/`b1.steer` sha256
  `43f146a1e7038d85aa18dd35145f6869b7aa8fb27126b7e5905de36f3cd13e64`;
  gcd/picorv32 goldens via the verify suite.
- Route digest pins unchanged (`GCD_ROUTE_DIGEST`,
  `GCD_OCC_OFF_DIGEST`, picorv32 census literals).
- `unrouted` census, `unrouted_kinds`, `unrouted_blockers`,
  `drt:` line *formats* preserved (new fields appended only —
  `hard top` gained `graph=`/`adj=` columns; `mem iter=` gained
  `cache=`).
- `RouteDb`/report JSON contents unchanged — no new serialized
  fields (no knob shipped).

## Verification battery — status on record

0. **Port/compile gate:** `cargo check --all-targets` + clippy
   `-D warnings` — green at implement; re-run by the pipeline
   verify stage after this pass's lows.
1. **Unit pins** (`maze.rs mod tests` — rev-1 §Files said
   `tests/drt.rs`; corrected): `compute_hop` serial-vs-parallel
   identity on a ≥`PAR_BFS_LEVEL_MIN` frontier fixture;
   stats-fold totals == per-event counts; all-MAX-hop seed drain
   semantics; `AttemptCache` node/byte/cap gates. **Low added
   this pass:** diamond/shared-sink fixture so the parallel BFS
   pin exercises real CAS contention (today's fixture is a tree —
   every node has exactly one BFS parent, zero contention).
2. **Small-design identity:** gcd + picorv32 steered/OFF/
   Disabled legs via verify-suite digest pins — green on B1.
3. **Determinism:** jpeg B1 DEF == R1 sha256 (the strongest
   possible pin — 32 MB routed DEF identical); `RAYON_NUM_THREADS`
   invariance via suite pins.
4. **Full gate:** `cargo test --workspace --profile verify` +
   `cargo clippy --workspace --all-targets -- -D warnings` —
   pipeline verify commands; must be green at merge.
5. **jpeg A/B leg:** B1 steered `--max-iters 2` vs R1 — DONE:
   DEF sha equal, counters bit-identical, wall delta reported
   with contention caveat (measurement.md).

## Prove-it-red spot checks (status)

- Parallel BFS: serial-vs-parallel `hop[]` pin exists; the new
  shared-sink fixture extends it to the contended shape. Honest
  note: `hop[]` values are CAS-independent (all same-level
  claimants write the same `level`), so the pin guards the
  fold/reduce frontier collection and level correctness, not the
  CAS itself — CAS's job is frontier dedup (efficiency), which
  value-tests cannot observe.
- Stats batching: `test_extend_once_stats_fold_totals` pins
  fold == direct counts; the jpeg `drt: res` totals provide the
  15.8 G-scale real-data proof.
- Seed heapify: `test_extend_once_all_max_hop_returns_none`
  pins the drain semantics C4 protects.
- Attempt cache: `test_attempt_cache_gates` pins the
  node/byte/cap gates; cache-hit identity is structural (pure
  function of inputs) + proven by the jpeg DEF sha.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `mod tests` unit pins
  (corrected path — rev 1 declared `tests/drt.rs`), fold-site
  res-lag comment
- `crates/grus-eda-core/tests/drt.rs` — untouched this ticket
  (only the optional P-leg would add here; not planned)
- `tests/designs/jpeg/` — leg extracts
- `docs/results.md` — battery outcomes per leg
