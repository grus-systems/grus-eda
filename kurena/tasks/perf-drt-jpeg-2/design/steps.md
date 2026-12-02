# steps — commit sequence and gates

Rev 1. Commit discipline: each completed unit lands as its own
commit *before* starting the next long leg, so a driver timeout
loses nothing. Long legs commit artifacts incrementally — a
leg's extract + `docs/results.md` entry lands before the next
leg starts (the IB-leg lesson: legs must not outrun their own
merge; detached-leg ownership recorded explicitly). Build once
per stage-build; running legs keep their loaded binary — later
commits do not disturb in-flight legs.

## Commit 1 — `kurena: design for perf-drt-jpeg-2`

This file set (pipeline-committed).

## Commit 2 — re-baseline legs R1+R2 (B0 = HEAD)

No code change — legs only. Build B0 once (release profile, same
as JS/JO legs — record the exact binary path/profile in the
results entry). Run R1 steered and R2 `--no-wave-steer`,
`--max-iters 2`, same-session parallel where the host allows
(JS/JO precedent: 2 legs in parallel, wall inflated, ratios and
counters meaningful).

Per leg, commit immediately on completion:

- extract `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.r1-steer.log`
  / `.r2-off.log` (the `drt:` lines + census + blockers, per
  measurement.md's extract contract)
- `docs/results.md` dated entry: build commit, command, wall
  `route_ms`, per-iter phase split, `cl_*`/`steer_*`/`pq_pops`,
  `hard done` + `hard top`, RSS, DEF sha256 — and the explicit
  **stall verdict** (expected: resolved by `LayerPieces`; any
  recurrence names its `hard top` row)

**Gate:** both legs done, extracts committed, stall verdict
written — this satisfies acceptance items 1–2's baseline half.

## Commit 3 — R3 tail leg (detached; may overlap later commits)

`--max-iters 3` steered on B0, detached with a watcher; commit
its extract + results entry (bad/failed/prov series, iter-3
hard-arm outcome, tail verdict per tail.md §Step 1) the moment
it finishes — before or alongside whichever optimization commit
is in flight. Mechanism-isolation legs (`--ripup-mode displacer`,
`--res-hist-step 4`, `--max-iters 3 --no-wave-steer`) only as
budget allows, each its own extract commit. P-leg probe only if
tail.md §Step 1 leaves the mechanism ambiguous.

## Commit 4 — instrumentation (no behavior change)

`RoutePhases` += `offers`, `surcharge`, `seeds` (+ `seeds_max`
counter); `SlowNet` += `graph`/`adj` columns; `drt:` fields
appended; unit pins for counter sanity. Verify: `cargo test -p
grus-eda-core drt` + clippy green; gcd smoke DEF unchanged.
B1 legs inherit these timers — they are the attribution surface
for S3/S4/S5/S6 gates.

## Commit 5 — S2 `ResStats` batching

Per-attempt stats locals + single fold; `drt: res` totals must
print bit-identical values (prove-it-red: totals-equality unit
test). Gate: full battery (invariants.md §battery).

## Commit 6 — S1 parallel `hop` BFS

`hop: Vec<AtomicU32>` + level-synchronous par BFS, size-gated,
serial fallback; `pool.install` around the hard-arm attempt if
nested parallelism needs the configured pool. Gate: full battery
+ BFS-equivalence pins.

## Commit 7 — S5b graph+adj cache **or** S5a parallel build

Decided by commit-4's `SlowNet.graph/adj` columns and
`GRUS_DRT_MEM` RSS: S5b if the byte cap holds the giants
(preferred — simpler, bigger, helps every iteration); S5a
otherwise. Gate: full battery + cache-identity / build-identity
pins.

## Commit 8 — S3/S4/S6 (only where timers justify)

Each its own commit, same gate. Skipping a sub-threshold
candidate IS the design working — record the timer evidence in
results.md.

## Commit 9 — B1 jpeg A/B + close-out

B1 steered `--max-iters 2` (+ `--no-wave-steer` B1 leg if wall
claims need the OFF pairing; same-session vs a fresh B0 leg if
R1 is too stale for a fair wall claim — JS/JO precedent: report
phase shares + counters as primary, wall ratio with the
contention caveat). Optional second B1 leg per shipped candidate
batch only if a claim needs isolation.

Then: `docs/results.md` entries per leg (incremental commits
already landed per leg); `docs/e6-drt.md` instrumentation +
parallelism notes; `docs/e6-negotiation.md` tail attribution;
`docs/status.md` residual updates; `Cargo.toml`/`Cargo.lock`
patch bump (0.18.0 → 0.18.1) in the last functional commit.
Named residuals for whatever didn't ship, with per-net
`hard top` evidence.

## Fallbacks

- **Leg budget short:** R1+R2 required; R3 required unless
  explicitly descoped — if it can't run, the tail verdict is
  tail.md's named residual, recorded as pending, never
  silently dropped.
- **Candidate fails invariance or shows no win:** revert its
  code hunks (keep instrumentation), record the failed
  mechanism + evidence in results.md; the residual stands.
- **Host contention:** never compare walls across sessions —
  same-session pairs or phase-share/counter evidence only.

## Files

- `kurena/tasks/perf-drt-jpeg-2/design/` — this file set
- implementation stage touches the set declared in
  `overview.md` §Files
