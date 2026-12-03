# overview — perf-drt-res-hist-mem

Attribute and bound the picorv32 `--res-hist-step 4 --ripup-mode
displacer` memory blow-up: 53.0 GB physical footprint (peak 55.7 GB)
on a 16 GB host by iter 6 of the 2026-12-03 re-measurement
(`docs/results.md`), vs ~5 s `route_ms` for the same config on gcd.
Memory — not wall time, not routing semantics — is the binding
constraint on whether s4+displacer can become a default posture.

## What this ticket is

Two phases, in order:

1. **Attribute** — extend the existing `GRUS_DRT_MEM` capacity-walk
   census (`drt/mem.rs`, emitted as `drt: mem …` lines) until the
   per-iteration resident set and the per-iteration transient peak
   are decomposed by structure, then run the picorv32 s4 leg far
   enough to name the dominant term(s) with numbers. Suspect
   inventory and the measurement protocol live in `attribution.md`;
   the exact new census fields in `census.md`.
2. **Bound** — apply output-invariant fixes only (candidate families
   in `options.md`), re-run the leg, and either reach iter-8 +
   census on the 16 GB host or document a measured RAM floor.

## What this ticket is not

- Not a routing-semantics change. `ResHist` demand sets, edge costs,
  commit order, `bad`-set construction, and iteration count must
  all produce bit-identical routing decisions. A fix that changes
  routed output is a named residual, not a fix.
- Not a wall-time ticket. `drt-closure-cost` already removed the
  closure fixpoint objection; `route_ms` is recorded for regression
  only.
- Not a default-posture decision. Whether s4+displacer ships as a
  default is a later card; this ticket only removes (or measures)
  the memory blocker.

## Hard constraints (from spec/goal.md)

- Output-invariant: DEF digest / unrouted census / work counters
  (`drt: res`, `drt: phases` fields) identical before/after on gcd;
  on picorv32 for every iteration both legs complete.
- Determinism preserved — no `HashMap` iteration order may leak
  into routing decisions.
- Long legs run in the **main checkout**
  (`/Users/q0tzly/dev/github.com/grus-systems/grus-eda`,
  `tests/designs/*/runs/` is gitignored there) — never inside
  `.kurena/wt/` (kurena#39). The release binary may be built in this
  worktree; invoke it with cwd = main checkout and absolute or
  checkout-relative input paths, exactly as the 2026-12-03 legs did.
- `cargo test --workspace --profile verify` +
  `cargo clippy --workspace --all-targets -- -D warnings` green.
- Commit extracts per the established `.log` convention (small
  committed logs under `tests/designs/<d>/`; raw run outputs stay in
  gitignored `runs/`).

## Known anchors (measured, `docs/results.md`)

- Killed leg (v0.18.4, main checkout): picorv32 s4 displacer —
  `bad` 6,744→4,778→4,087→3,700→3,457 over iters 1–5, unrouted-per-iter
  62→95→110→118→124, iter-5 search ≈1,311 s, killed ~1 h 42 m into
  iter 6; phys_footprint 53.0 GB, peak 55.7 GB, 223 k pageouts,
  rayon workers idle in `wait_until_cold` → memory-bound, and the
  serial commit path is the live suspect window.
- gcd same config completes: unrouted 53, `guided=269 routed=216`,
  `route_ms=4578`, ~20 s wall, DEF at
  `tests/designs/gcd/runs/drt-displacer/gcd.drt.displacer.s4.def`
  (main checkout, gitignored).
- Prior picorv32 s4 leg (pre-`drt-closure-cost`, different ripup
  posture, killed iter-4 for wall time): iter-3 `drt: mem`
  `rss=835,207,168` — i.e. the blow-up is new on the v0.18.x build,
  which added the `AttemptCache` (v0.18.1), default-on wave steer
  (v0.18.0), and `LayerPieces` closure (v0.17.9).
- Res-hist write-side volume (post-read-cost leg, iters 1–3):
  iter-1 `cells_write=867,804 keys_write=250,434,289 fhits=409,147
  demand_keys=481,971` → `map_len=481,971`; iter-2 `demand_keys=
  377,270` → `map_len=846,791`; iter-3 `demand_keys=324,831` →
  `map_len=1,155,415`. `ResHist.map` grows ~0.3–0.5 M entries/iter —
  order ~100 MB by iter 8, **not** a 53 GB explanation by itself.
- Monster nets exist on picorv32 and engage the attempt-cache gates:
  `net[7]` 296,848 nodes / 257 pins, `net[1571]` 159,035 nodes,
  `net[4980]` 1,192,719 nodes / 1,598 pins (drt-res-hist-read-cost
  `net[…]` prints). `attempt_hi` measured 217.5 MB on picorv32 s0
  (drt-scale-memory).

## File map

- `crates/grus-eda-core/src/drt/mem.rs` — census helpers (new
  structure byte estimators alongside `vec_bytes`/`BTREE_NODE_EST`).
- `crates/grus-eda-core/src/drt/maze.rs` — census emission sites +
  whichever output-invariant fix(es) `options.md` selects.
- `crates/grus-eda-core/src/drt/graph.rs` — only if a fix touches
  `net_graph_bytes`/`NetGraph` (not expected).
- `crates/grus-eda-core/tests/drt.rs` — new pins for the chosen fix.
- `Cargo.toml`, `Cargo.lock` — workspace patch bump (0.18.4 →
  0.18.5); a new allocator dependency only if `options.md` D-family
  is selected (justify in the commit message).
- `tests/designs/gcd/`, `tests/designs/picorv32/` — committed leg
  extracts per the `.log` convention.
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` — records.
- `kurena/tasks/perf-drt-res-hist-mem/design/` — this file set.
