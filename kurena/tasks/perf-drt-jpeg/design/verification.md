# verification — merged-tree identity, determinism, prove-it-red

Rev 2. The port must leave every observable output bit-identical
**on the merged tree** — dev's features (wave_steer, census,
res_hist pricing, cost_cache→ecost) plus our observational layer.
The battery runs on the B1 build; B0 (dev HEAD) legs supply the
same-base delta comparators where timing is claimed.

## 0. Port gate (before any measurement leg)

Per the review memo, the port is not done until:

- `cargo check --all-targets` clean.
- `cargo test -p grus-eda-core drt` green — covers the maze.rs
  test module (steer tests, census tests, digest pins) and the
  drt integration tests on the merged signatures.
- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --profile verify` green (full gate,
  `workflow.toml` verify commands).

## 1. Route-identity battery (must all hold on B1)

- Digest pins in `tests/drt.rs` (present on both sides, identical
  values): `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634`,
  `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e`.
- `test_e2e_ours_def_deterministic_gcd`, `test_rayon_route_determinism`,
  `test_maze_determinism`, `test_net_graph_rebuild_identity`,
  unrouted census literals (gcd 80 nets / 93 pins) — all inside
  `cargo test --workspace --profile verify`.
- **gcd golden**: `tests/designs/gcd/generate_drt_ours.sh` +
  `check_drt_ours.sh` — golden DEF sha unchanged.
- **Merged-base CLI legs** (Epoch B, measurement.md):
  - picorv32 L1 real → DEF sha256 must equal dev-HEAD B0's output
    *and* the Epoch-A anchor `e545e380…f6e427` if inputs are
    unchanged (wave_steer off ⇒ they should be; a mismatch is a
    merge bug, not a tolerance question — stop and diagnose).
  - picorv32 L2 probe → `d2996604…f292840` likewise.
  - jpeg L3′ probe → `f305b93f…f45b6494` likewise (if run).
- **B0-vs-B1 work-counter identity**: `rounds`, `pq_pops`,
  `deaths`, `paint_calls`, `closure_calls`, `marks+=`/`marks-=`,
  census counts bit-identical between the HashMap and Vec builds —
  the same-work proof on the new base.
- picorv32 golden `picorv32.drt.ours.reference.json` stays valid.

## 2. Determinism pins

- `RAYON_NUM_THREADS=1` vs default on the gcd CLI leg → `cmp` the
  two DEFs. `ecost` is per-attempt state; thread count cannot
  change its contents. The parallel arm's ordered commit is
  unchanged by the port.
- Probe-mode determinism: B1's L2 rerun DEF sha matching its own
  anchor doubles as the second-run check.
- `wave_steer` stays default-off; no test or golden path sets it —
  grep proves it (`cfg.wave_steer` only via CLI flag).

## 3. Instrumentation / memo inertness

- `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` unset → no `drt:` phase/res/
  hard lines; stdout census contract unchanged.
- `GRUS_DRT_TIMING=1` set → gcd output DEF still byte-identical to
  the unset run (both builds).
- `GRUS_DRT_HARD_PROBE` unset → serial hard arm bit-identical
  (gcd DEF cmp covers).
- `RoutePhases`/`SlowNet`/`ArmOutcome`/`note_slow`, `ec_memo_*`,
  and the added `drt:` lines are write-only diagnostics — same
  inertness argument as `AttachStats`/`AttachAttemptCensus`.
- Counter cross-check: per iteration, `ec_memo_hit + ec_memo_miss`
  equals that iteration's `cost_calls`-share; `cost_hits` on B1
  equals `ec_memo_hit`. A mismatch means a lookup path bypassed
  the memo — investigate before trusting any timing delta.

## 4. Prove-it-red (`AGENTS.md` §7.7)

- **Route-affecting slip:** digest pins + DEF-sha comparisons go
  red — demonstrate one deliberate break on a scratch build
  (e.g. serve a stale cached cost, or drop the `u64::MAX-1`
  blocked encoding) produces a digest/cmp failure, then restore.
  Never ship the break.
- **Perf-only change (Vec vs HashMap):** route stays green by
  design; the red-proof is measurement:
  - `ec_memo_hit ≫ ec_memo_miss` on the picorv32/jpeg legs —
    proves engagement (old base: 96–98.9 %);
  - `cost_hits`/`ec_memo_hit` volume ≈ B0's `cost_hits` — proves
    the Vec serves the same hit set the HashMap did;
  - occ-scan totals (`ivs_visited`, `wire_calls`, `rect_calls`)
    **equal** B0's (both memos eliminate the same recomputes) while
    `wave=`/wall moves — proves same scans-avoided, cheaper lookup;
  - work counters bit-identical B0 vs B1 (above).
- **Merge-correctness red-proof:** the strongest cheap check is
  the DEF-sha battery — any dropped `census`/`wave_steer`/
  `fold_attach_census`/`res_hist` call that *does* affect output
  shows up as a census/digest diff, not silently. Two dedicated
  checks on the merged signatures:
  - `test_wave_steer_disabled_inert` + `test_wave_steer_divergence`
    in `tests/drt.rs` (dev's suite, runs under the verify profile)
    exercise `attach_offers`/`attach_w`/`stats.steer_*` through the
    ported `extend_once`/`route_one_net` — a broken
    `attach_offers`/`phases`/`census` arg order fails here.
  - One gcd CLI leg with `--wave-steer` on, B0-vs-B1 → outputs
    must still match (steering is algorithmic, not observational;
    a port that broke `attach_offers` threading diverges here).

## 5. Memory gate

- `GRUS_DRT_MEM` markers B0-vs-B1 on picorv32 legs (and jpeg if
  run): `attempt_hi` unchanged (it censuses `(NetGraph, NetAdj)`
  only); `post_route` peak RSS delta ≈ `ecost` footprint
  (≤ ~8 B × edge_space × in-flight attempts). Old-base jpeg
  measured −1 GB vs pre-memo; vs B0's HashMap expect a modest
  increase bounded by ~1.6 GB worst case. A breach beyond that →
  packed-cell fallback per candidates.md, re-measure.

## 6. Gates

- `cargo check --all-targets` + `cargo test -p grus-eda-core drt`
  green at the end of the port commit — the review memo's
  pre-resubmit check for the rebased branch.
- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --profile verify` green.
- Epoch B legs complete with DEF-sha identity and recorded
  B0-vs-B1 deltas; `docs/results.md` gets a new dated section
  naming what ran, what didn't, and residuals — including an
  explicit "jpeg Vec-vs-HashMap delta unmeasured" line if B-jpg
  doesn't run.
- `docs/benchmarks.md` jpeg scale-marker row updated only with
  measured numbers.
