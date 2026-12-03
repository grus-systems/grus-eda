# tests — invariance pins and prove-it-red

## Existing pins that must stay green (the regression net)

From `crates/grus-eda-core/tests/drt.rs` and `maze.rs` unit tests:

- `GCD_ROUTE_DIGEST` (`0x9e55ce1b47630d34`) — steered default
  route digest; any semantic drift fails here.
- `GCD_ROUTE_DIGEST_OFF` — unsteered digest.
- Picorv32 recorded digests (s0 arms) — same role at scale.
- `test_displacer_ripup_*` family — displacer-mode outcome pins.
- `test_net_graph_rebuild_identity` — attempt-cache rebuild ≡
  bulk identity; any cache change must keep this green.
- AttemptCache unit tests (maze.rs ≈L13190+) — admission gates,
  cap, first-come.
- Res-hist unit pins (`res_hist_step` determinism tests ≈L12964+:
  `route_digest(&rh0) == route_digest(&bp)` etc.).
- Rayon determinism tests — parallel collect order pins.

A fix that keeps all of these green **and** reproduces the gcd s4
census/`route_ms` parity leg is presumed output-invariant; the
leg is the real gate because unit fixtures are small.

## New pins per fix family (write before implementing)

- **A1 (drop per-hit `d`)**: unit test on a synthetic `ResCtx` +
  foreign `PaintLine` fixture asserting `record_hits` produces the
  identical `demand` `BTreeSet` and identical fallback decisions
  (`own_cell` fallback fires iff both intersections are empty) as
  the pre-change computation. Cheapest form: keep a private
  `record_hits_slow_reference` behind `#[cfg(test)]` for one
  release, assert equality on randomized fixtures, then delete the
  reference in a follow-up — **or** keep it permanently if it's
  small; decide at implementation, record in commit.
- **A2 (`cells_sorted` vec-merge)**: same pattern — property test
  that the emitted pair stream equals the BTreeSet version on
  randomized bboxes/cell grids.
- **A3 (scratch reuse)**: no new semantics — a test that
  `record_hits` called twice on the same `ResCtx` yields identical
  demand to two fresh contexts (catches stale-buffer bugs).
- **B1 (`ResHist.map` repr)**: iteration-order + `stats()`
  equality test — `res_hist.stats()` totals and `apply` results
  bit-identical on a synthetic demand sequence.
- **B2 (cache tuning)**: extend existing AttemptCache tests for
  whatever admission rule changes; `test_net_graph_rebuild_identity`
  is the load-bearing pin.
- **B3 (chunked commit)**: this is the highest-risk invariance
  change — pin it with a **medium-size integration test**: run
  `route_prepared` (or `route_nets`) on a synthetic multi-net
  fixture with forced `bad` set > chunk size, assert `route_digest`
  identical to the unchunked path (keep both paths behind a cfg or
  a `MazeConfig` test hook — decide seam at implementation; the
  cleanest is `chunk_size: usize` internal with `usize::MAX` =
  current behavior, test asserts `chunk=∞` ≡ `chunk=k` on fixtures
  where searches are snapshot-pure). **Precondition to verify in
  code first**: no search path reads live `occ` mid-iteration —
  grep the `route_one_net`/`extend_once`/`attach` call graph for
  `occ.` reads outside the graph/adj build; if any exist, B3 is a
  residual, full stop.
- **B4 (HashSet)**: only if selected — per-consumer order audit
  documented in the commit; digest pins are the gate.
- **D1 (allocator)**: no semantic pin needed; the whole suite +
  legs are the gate. Note in commit that `mimalloc` version must be
  ≥7 days old.

## Prove-it-red (AGENTS §2 rule 7)

For each landed fix, deliberately break the invariant once and
confirm a test/leg goes red:

- A-family: reintroduce the per-hit `d` allocation or swap the
  intersection order → the demand-equality test (or gcd digest on
  the M0 leg) must fail; restore.
- B3: set chunk size to 1 and, if the snapshot-purity audit found
  any live-`occ` read, show the digest test go red — that red IS
  the evidence B3 is unsafe; if audit was clean, prove red by
  temporarily making chunk commits visible to searches (e.g.
  pass live `occ` instead of snapshot) and confirm the digest
  moves, then restore.
- B2: flip admission to LRU-evict-without-identity-check →
  `test_net_graph_rebuild_identity` or digest must catch it if the
  invariant is real; if nothing goes red, the cache isn't actually
  load-bearing for identity and the change is safe anyway —
  record which.

## Verify commands (final gate, run on the merged tree)

```
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
cargo build --release -p grus-eda
```

Plus the leg gates from steps.md (M0 gcd parity is mandatory
after every fix commit; picorv32 post-fix leg is mandatory before
docs claim a bound).
