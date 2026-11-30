# steps — commit sequence and gates

Detached long legs (L1–L3) run in the background while later
commits proceed only where they do not depend on the profile — in
practice the profile *does* gate the fix, so the order below keeps
each commit independently green.

## Commit 1 — `feat:` DRT phase instrumentation + hard-probe mode

- `RoutePhases` struct + `route_one_net`/`extend_once` plumbing +
  all callsites (`maze.rs`, `probe.rs`, in-file tests).
- Caller-side timers: graph/adj/commit split, patch split, census
  split; `drt: phases`/`drt: hard`/top-24 reporting under
  `GRUS_DRT_TIMING`.
- `GRUS_DRT_HARD_PROBE` parallel-hard arm + banner; `probe.rs`
  doc note that probe occupancy has no marks (already documented).
- `docs/e6-drt.md`: document `GRUS_DRT_HARD_PROBE` beside the
  existing `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` section — semantics,
  artifact warning, determinism contract.
- Version bump (patch).

**Gate:** `cargo test --workspace --profile verify` + clippy;
gcd CLI leg with and without `GRUS_DRT_TIMING` → byte-identical
DEF; grep proves no test/script sets `GRUS_DRT_HARD_PROBE`.

## Commit 2 — `docs:` jpeg phase split (L1–L3 legs)

- Run L1/L2 (picorv32, ~1 h each) and L3 (jpeg probe, detached).
- Fallback to L3′ (`--max-iters 3`) only if L3's soft phase
  overruns budget — record the decision.
- `docs/results.md` dated entry: phase-split table, top-24 sink
  table, occ-scan counters, leg justification, L1-vs-L2
  serial-interleave calibration, machine context.
- `docs/benchmarks.md` scale-marker row (jpeg baseline context,
  probe-leg numbers marked as artifacts).

**Gate:** every number in the entry names its leg; no inferred
figures; failed/divergent observations kept in the log.

## Commit 3 — `perf:`/`fix:` the selected optimization (or verdict)

- Implement the single candidate the profile selects (F1–F6) or,
  if F8, this commit is docs-only: results.md gains the irreducible
  verdict + redirect note, benchmarks.md unchanged.
- If multiple rows are material and fixes are independent, one
  commit per fix — each with its own measured delta.
- Version bump (patch) in the same commit.

**Gate:** full verification.md battery — identity (digests,
golden DEF, probe-DEF sha), determinism pins, prove-it-red,
timing-off proof, clippy + verify suite, post-fix L3 leg.

## Commit 4 — `docs:` close-out

- results.md final entry: before/after wall + phase deltas,
  identity evidence summary, honest residual and named follow-up.
- benchmarks.md updated row.

## Decision points (recorded, not silent)

- **After L3 iter-1/2 lines:** if projected soft-phase wall exceeds
  the session budget → kill, restart L3′.
- **F1 memory:** if `attempt_hi × W` threatens the 16 GB host →
  reduce W per the byte-cap rule; W=1 still ships a partial win.
- **Profile ambiguity** (two rows within noise): prefer the
  candidate with the smallest diff and strongest determinism
  argument (F3 > F2 > F1 > F5 > F4); record the tie-break.
- **F8 trigger:** hard-arm wall inside `route_one_net` with no
  provable candidate ⇒ verdict commit, no forced fix.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/graph.rs` (as profiled)
- `crates/grus-eda-core/src/drt/access.rs` (as profiled)
- `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `docs/e6-drt.md`
- `docs/results.md`
- `docs/benchmarks.md`
- `Cargo.toml`
- `Cargo.lock`
