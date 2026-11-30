# verification — identity, determinism, prove-it-red

The fix must leave every observable output bit-identical. The
battery below is the acceptance gate; run it on the fix binary, not
just the instrumentation binary.

## 1. Route-identity battery (must all hold)

- `cargo test --workspace --profile verify` — includes:
  - `GCD_ROUTE_DIGEST = 0xb5e6912dae8f0634` and
    `GCD_OCC_OFF_DIGEST = 0xb774792adf87d13e` pins
    (`tests/drt.rs:2362-2389`),
  - `test_e2e_ours_def_deterministic_gcd` (byte-equal DEF double-run),
  - `test_rayon_route_determinism` (route_digest identical at
    threads 1/8, collision-free end state),
  - `test_maze_determinism` (+ `_picorv32` leg if run),
  - `test_net_graph_rebuild_identity` (bulk ≡ streamed rebuild —
    guards the F1 pipeline's pure-rebuild assumption),
  - unrouted census literals (gcd 80 nets / 93 pins).
- `tests/designs/gcd/generate_drt_ours.sh` + `check_drt_ours.sh` —
  golden DEF sha unchanged (LibreLane container steps per
  `docs/e6-drt.md`; skip container steps only with the skip named).
- **jpeg probe-leg DEF identity (the jpeg-scale proof):** the L3
  probe leg emits `/tmp/jpeg.drt.probe.def` deterministically
  (ordered commit). sha256 it on the pre-fix and post-fix binaries —
  must match byte-for-byte. This is the strongest available jpeg
  identity check short of a 30 h real run, and it is *stronger*
  than a census compare: it covers geometry, not just counts.
- picorv32 golden `picorv32.drt.ours.reference.json` stays valid —
  any route-affecting slip shows up as a census/digest diff on the
  L1 leg before the golden is even consulted.

## 2. Determinism pins

- `RAYON_NUM_THREADS=1` vs default on the gcd CLI leg → `cmp` the
  two output DEFs (byte-equal).
- The probe mode itself must be deterministic: run L2 twice →
  identical `/tmp/picorv32.drt.probe.def` sha (cheap insurance that
  the parallel arm's ordered commit is truly order-stable).

## 3. Instrumentation inertness

- `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` unset → stderr carries no `drt:`
  phase lines (manual CLI check on the gcd leg; stdout census
  contract unchanged).
- `GRUS_DRT_TIMING=1` set → gcd output DEF still byte-identical to
  the unset run (timers must not perturb the route).
- `GRUS_DRT_HARD_PROBE` unset → the serial hard arm runs
  bit-identically (the same gcd DEF cmp covers this; probe mode is
  never set on any golden path — grep the test suite and scripts to
  prove it).

## 4. Prove-it-red (`AGENTS.md` §7.7)

For each shipped optimization, demonstrate the check actually
bites:

- **Route-affecting slip** (any candidate that accidentally changes
  semantics): digest pins + probe-DEF sha go red — show one
  deliberate break (e.g. perturb a PQ tie-break or commit order on a
  scratch build) produces a digest/cmp failure, then restore.
- **Perf-only change** (e.g. F2 stamp, F3 alloc): the route stays
  green by design, so the red-proof is the *measurement* — run the
  gcd route leg (or a `#[ignore]`d picorv32 leg) with the
  optimization disabled vs enabled and show `route_ms`/the relevant
  phase counter moves in the expected direction and the phase
  counter itself proves the new path engaged (e.g. F2: `hop_bfs`
  time drops while `rounds`/`pq_pops` are unchanged).
- **F1 prefetch:** prove the consumed `(graph, adj)` is identical —
  `test_net_graph_rebuild_identity` already pins rebuild ≡ bulk;
  add/extend an assertion that the prefetched value equals the
  inline-built one on a fixture if the windowing makes review
  non-obvious.

## 5. Gates

- `cargo clippy --workspace --all-targets -- -D warnings` clean.
- `cargo test --workspace --profile verify` green.
- L3 post-fix leg completes with the same probe-DEF sha; phase
  table shows the targeted row shrunk; `docs/results.md` entry
  records wall/route_ms deltas and residuals honestly — including
  "ran X, did not run Y" per `AGENTS.md` §2.
