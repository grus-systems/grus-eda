# verification — identity, determinism, prove-it-red

The fix must leave every observable output bit-identical. The
battery below is the acceptance gate; run it on the fix binary, not
the `d8c34dd` instrumentation binary. All legs run on the same M4
host, same-session where timing deltas are claimed.

## 1. Route-identity battery (must all hold)

- `cargo test --workspace --profile verify` — includes:
  - `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634` and
    `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` pins
    (`tests/drt.rs`),
  - `test_e2e_ours_def_deterministic_gcd` (byte-equal DEF double-run),
  - `test_rayon_route_determinism` (route_digest identical at
    threads 1/8, collision-free end state),
  - `test_maze_determinism` (+ `_picorv32` leg if run),
  - `test_net_graph_rebuild_identity` (guards the pure-rebuild
    assumption the memo relies on indirectly),
  - unrouted census literals (gcd 80 nets / 93 pins).
- `tests/designs/gcd/generate_drt_ours.sh` + `check_drt_ours.sh` —
  golden DEF sha unchanged.
- **jpeg probe-leg DEF identity (the jpeg-scale proof):** rerun the
  L3′ command on the fix binary → `/tmp/jpeg.drt.probe.def` sha256
  must equal the pre-fix anchor
  `f305b93f7c88f29e553792a522368f2a61cec54d1cbf73bbed5f57b2f45b6494`.
  Covers geometry, not just counts — the strongest available jpeg
  identity check short of a multi-hour real run.
- **picorv32 legs:** L1 real → `/tmp/picorv32.drt.timing.def` sha256
  must equal `e545e3803ba40cc4d2d4d15a862189447d37620dc4e6be6b1f8f9c7246f6e427`;
  L2 probe → `/tmp/picorv32.drt.probe.def` sha256 must equal
  `d2996604cd726690b70b0d344df1f3d329f2ddff15cd6dd17b5c80281f292840`.
  These are also the after-fix timing legs (same-leg deltas).
- picorv32 golden `picorv32.drt.ours.reference.json` stays valid.

## 2. Determinism pins

- `RAYON_NUM_THREADS=1` vs default on the gcd CLI leg → `cmp` the
  two output DEFs (byte-equal). The memo is per-attempt state; thread
  count cannot change its contents.
- Probe mode determinism: the L2 rerun's DEF sha matching its own
  pre-fix anchor (above) doubles as the second-run determinism check
  for the parallel arm's ordered commit.

## 3. Instrumentation / memo inertness

- `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` unset → no `drt:` phase lines;
  stdout census contract unchanged.
- `GRUS_DRT_TIMING=1` set → gcd output DEF still byte-identical to
  the unset run.
- `GRUS_DRT_HARD_PROBE` unset → serial hard arm bit-identical (gcd
  DEF cmp covers; grep proves no test/script sets it).
- Memo counters (`ec_memo_hit`/`ec_memo_miss` if added) are
  write-only diagnostics on the `GRUS_DRT_TIMING` path — same
  inertness argument as `RoutePhases`.

## 4. Prove-it-red (`AGENTS.md` §7.7)

- **Route-affecting slip:** digest pins + probe-DEF sha go red —
  demonstrate one deliberate break (e.g. return a stale/wrong cached
  cost on a scratch build) produces a digest/cmp failure, then
  restore.
- **Perf-only change (the memo):** the route stays green by design,
  so the red-proof is the *measurement*:
  - `ec_memo_miss` ≈ unique edge evaluations, `ec_memo_hit` ≫ miss
    on the jpeg/picorv32 legs — proves the new path engaged;
  - `wave=` CPU-s and occ-scan totals (`ivs_visited`, `wire_calls`,
    `rect_calls`) drop vs the `d8c34dd` anchors while `rounds`,
    `pq_pops`, `deaths`, `paint`, `closure_calls` stay identical —
    proves same work, fewer scans;
  - gcd route leg with memo enabled vs a build with the lookup
    bypassed (scratch `#[cfg]` or env gate *only on a scratch
    build*, never shipped) shows `route_ms`/`wave` moving in the
    expected direction.
- **Identity of the cache itself:** the strongest cheap check is the
  DEF-sha battery above (any stale-cost leak changes routes). If a
  focused unit test is cheap, assert `route_one_net` output equality
  with the memo forced to always-miss vs always-hit on a fixture —
  optional; the digest battery already covers it.

## 5. Memory gate

- `GRUS_DRT_MEM` markers before/after on the picorv32 L1/L2 legs and
  the jpeg L3′ leg: `attempt_hi` and peak RSS must not grow beyond
  the documented bound (~8 B × edge_space per attempt, ≤ ~1.6 GB
  worst-case concurrent). A breach → packed-cell fallback per
  candidates.md, re-measure.

## 6. Gates

- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --profile verify` green.
- After-fix L3′ jpeg probe leg completes with the same DEF sha;
  `drt: phases` shows `wave=` shrunk and memo counters engaged;
  `docs/results.md` records wall/route_ms deltas, occ-scan delta,
  memo hit rate, and residuals honestly — including "ran X, did not
  run Y" per `AGENTS.md` §2.
- If the after-fix jpeg leg is still multi-hour, it runs detached
  with incremental commits landing first (see steps.md) so a timeout
  loses nothing.
