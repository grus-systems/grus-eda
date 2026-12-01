# tests — pins and verification

Three layers: maze.rs `#[cfg(test)]` unit pins, `tests/drt.rs`
integration pins, and the step-0 identity proofs. The instrumentation
commit must not move any pin; fix commits move only the pins their
mechanism touches, with the cause named.

## 1. What must NOT move (step-0 identity — the hard constraint)

- `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634` —
  `test_maze_census` / `test_unrouted_probe_gcd` /
  `test_maze_determinism` / `test_rayon_route_determinism`.
- `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` — occupancy fail-proof.
- `test_unrouted_probe_gcd` literals: 80 nets / 93 pins =
  53 `neg_attach_stub` + 36 `neg_wave` + 4 `geom_pocket`.
- `test_res_hist_step_divergence` — explicit `RES_HIST_STEP` (4) vs
  explicit `0` digests differ on gcd; explicit-0 == shipped default.
- `test_e2e_ours_def_deterministic_gcd` — byte-equal re-emit.
- Routed-DEF digest / `gcd.drt.ours.routed.def` golden — a release
  `generate_drt_ours.sh gcd` + `git diff` spot check on the final
  binary (the verify suite covers the digest pins; the DEF diff is
  the byte-level proof).

If any of these moves under step-0, it is a leak — find it in the
gates (`enabled()`/`pricing()`/`res_active`), never re-pin to match
a leak (the `drt-res-hist` tests.md §4 triage applies verbatim).

## 2. Instrumentation commit — pins

- `assert_sync_send::<ResHist>()` must still hold (`ResStats` is
  atomics — `Sync` preserved); `test_rayon_route_determinism`
  covers the parallel read path.
- No new route-level pins: counters are observational, never read
  by a routing decision, never serialized into `RouteDb` (the
  `AttachStats` precedent — same docstring discipline).
- Unit-level: if `ResStats::totals()`/delta logic is non-trivial,
  one small pin on the accumulator mechanics (environment-free,
  like the `timing.rs` test) — optional, skip if the code is
  trivial field sums.

## 3. Fix-dependent pins (add only for the mechanism that lands)

> **Status @ `fd108d0`:** the landed fix is R2b + R1 only. The
> R2b read/write-agreement pin exists
> (`test_cells_nonzero_read_write_agreement`, green); R1 needs no
> pin per below. Remaining work is the verify suite itself
> (`steps.md` R2) — no new pins are expected.

- **R1 memo**: correctness is purity — the existing divergence +
  determinism pins cover output identity. Add `cost_calls`/
  `cost_hits` counters; a unit pin is *not* required (the cache is
  per-attempt internal). Prove-it-red (AGENTS §7 rule 7): disable
  the memo lookup → `cost_hits` stays 0 and route output is
  unchanged (it is a pure speed change — the "red" here is the
  counter, not a digest; record that honestly). The real proof is
  step-0/step-4 digests identical with and without the memo —
  run the focused `tests/drt.rs` legs both ways if cheap, else
  argue from purity + the digest suite.
- **R2a quantum / R3a cap**: opt-in cell geometry/cost moves —
  `test_res_hist_step_divergence` must stay green (step-4 ≠ step-0
  still holds; if a cap makes them coincide on gcd, that is
  evidence *for* the cap being too weak — investigate, don't
  re-pin blindly). Add/adjust a unit pin asserting the exact
  term/cell math on the toy fixture (`test_edge_cost_res_hist`
  pattern) so the new constant is pinned, not just exercised.
- **R2b dense store**: the existing `test_res_hist_*` pins
  (`quantum_per_axis`, `demand_and_apply`, `fallback`,
  `shape_cells_*`, `edge_cost_res_hist`) are the semantic contract
  — they must pass against the new storage, updating only the
  `.map`-direct fixture inserts to the new accessor. Add one pin
  asserting read/write agreement: a `cells`-enumerated key set
  sums identically under old-vs-new storage on a fixture with
  sparse + dense regions (prove the nonzero-only enumeration
  equals full enumeration + zero gets).
- **R2c/R3b region gate**: unit pin that a `cells()` call on a
  zero-demand layer/line emits nothing *on the read path* while
  `cells_sorted` (write path) still enumerates — the asymmetry
  trap in `options.md` R2c must be pinned, not just commented.
- **Any fix**: `cargo test --workspace --profile verify` +
  clippy `-D warnings` green; `test_maze_determinism` /
  `test_rayon_route_determinism` green (thread-count independence).

## 4. Measurement legs are not tests — but they are evidence

- The legs in `profile.md`/`steps.md` are recorded in
  `docs/results.md` with machine context, commands, kill times,
  and what was *not* run. A leg killed mid-iteration is labelled
  partial — never rounded up to "completed".
- Determinism spot-check if wall permits: gcd step-4 DEF sha256 at
  `--threads 1` vs `--threads 8` (the `drt-res-hist`
  `measurement.md` §5 precedent) — only if a fix touches shared
  state; the memo is per-attempt so this is likely unnecessary,
  decide by what changed.
- Goldens: step-0 routed DEF must remain byte-identical — if a
  fix is output-invariant by construction this is a confirmation
  run, not a regeneration. **Never** regenerate goldens to match
  a step-4 route unless the default flips (and then it is the
  card's decision, with `generate_drt_ours.sh`/`check_drt_ours.sh`
  run as written).

## 5. Verify-failure triage

- Step-0 digest/literal red → gate leak; find it, never re-pin.
- `test_res_hist_step_divergence` red → the term went inert
  (cap too tight? gate wrong? store empty?) — check
  `pricing()` reachability on iter 2+ and nonempty demand.
- Determinism red → shared mutable state snuck in (memo must stay
  per-attempt; dense store must stay behind `&ResHist` snapshot
  discipline).
- Counter anomalies (e.g., `cost_hits == 0` always, `gets == 0`
  at step-4) → instrumentation bug or gate bug — the profile
  decision consumed bad data; re-profile before choosing a fix.
- picorv32 step-4 leg still infeasible after the chosen fix →
  honest negative: `RES_HIST_STEP_DEFAULT = 0` stands, numbers in
  `results.md`, card presents the failure as the result.
