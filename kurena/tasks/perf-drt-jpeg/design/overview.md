# perf-drt-jpeg — make the jpeg-scale route tractable: overview

**Status: second design pass.** The first implement attempt timed out
mid-run; the wip checkpoint `d8c34dd` on `kurena/perf-drt-jpeg` is the
resume point and is *not* restarted. That checkpoint already contains
the full instrumentation diff (`RoutePhases`, `GRUS_DRT_HARD_PROBE`,
`docs/e6-drt.md` knob docs, version 0.17.2) and the verify suite was
green on it. Since then **all measurement legs have completed and been
harvested** — this revision records the profile as fact and narrows
the plan to the one bounded fix it selects plus verification.

## What the profile now says (evidence in [`measurement.md`](measurement.md))

Machine: Apple M4 Mac mini (10 cores, 16 GB), heavily contended —
absolute walls are inflated, phase *shares* and per-net costs carry.

jpeg L3′ probe leg (`--max-iters 3`, `GRUS_DRT_HARD_PROBE=1`):
`route_ms = 33,125,481` (~9.2 h wall on this host). Phase split:

- premark + topos + graphs: ~477 s (1.4 %)
- soft iter 1: search wall 21,488 s — `wave` alone 42,067 CPU-s
- soft iter 2: search wall 5,766 s — `wave` 15,227 CPU-s
- probe iter 3 (hard arm, parallel snapshot): wall 5,348 s —
  `wave` 14,522 CPU-s (70 % of attempt CPU), `closure` 4,372 (21 %)
- patch + census + emit + residual: ~36 s

The wall is **not** the serial hard arm — soft iterations 1–2 are
~82 % of `route_ms`, and inside every leg the dominant phase is the
same: `extend_once`'s weighted wave, whose every arc relaxation pays
`edge_cost` → `Occupancy::scan_wire`/`scan_rect`
(`maze.rs:1327`, call site `maze.rs:3091`). Occupancy interval visits
reach 1.5 T (iter 1) and 3.5 T (iter 2) — the same edge is re-priced
on every `extend_once` round and every PQ re-pop because nothing
memoizes it, even though `edge_cost` is a pure function of inputs
that are fixed for the whole attempt (`occ` is `&Occupancy` —
immutable until the post-search commit; `hist`/`hard`/`mode`/
`res_hist` are per-attempt constants).

Second sink, also measured: `closure` (`close_self_spacing` /
`close_voids` fixpoint, `maze.rs:4247`/`4452`) — 19,359 CPU-s in soft
iter 1, and at probe scale a handful of small nets (`_35540_` 3 pins,
`_29851_`, `_07559_`, `coef[24]`, …) each burn 140–2,500 s inside the
fixpoint while their `wave` is ~1 ms. Deferred — see
[`candidates.md`](candidates.md).

## The plan from here

1. **Profile: done.** All legs ran; numbers and leg justification are
   recorded in [`measurement.md`](measurement.md) and will be
   transcribed into `docs/results.md` by the implement stage.
2. **One bounded fix: per-attempt `edge_cost` memoization** — cache
   the `Option<u32>` result per `eidx` inside `NetRun` (one per
   `route_one_net` attempt, shared across its `extend_once` rounds).
   Byte-identical by purity; the win is measured by the existing
   occ-scan counters plus new memo hit/miss counters. Full argument
   and memory bound in [`candidates.md`](candidates.md).
3. **Verify to completion** — identity battery, determinism pins,
   prove-it-red, clippy + `cargo test --workspace --profile verify`,
   after-fix measurement legs ([`verification.md`](verification.md),
   [`steps.md`](steps.md)).
4. **Honest negative result stays valid** — if the memo's measured
   delta is noise, the deliverable is the profile + irreducible
   verdict redirecting effort to negotiation quality (fewer bad nets),
   per the spec's honesty clause.

## Invariants (unchanged from spec)

- **Byte-identical output** on every touched design: route digests,
  goldens, unrouted census, emitted DEF sha. Speed comes from doing
  the same work cheaper — never different work.
- **Determinism preserved**: fixed thread count ⇒ identical output.
- **Honest measurement**: every number names its leg; probe legs are
  marked as artifacts; failed/divergent runs stay in the log.
- **No semantics change to buy speed.**
- Version bump per repo rule (`[workspace.package]` patch — internal
  perf change, no API break; `GRUS_DRT_HARD_PROBE` already shipped in
  the checkpoint).

## Documents

- [`instrumentation.md`](instrumentation.md) — what the `d8c34dd`
  checkpoint built (as-built record, not a plan).
- [`measurement.md`](measurement.md) — completed legs, commands,
  harvested numbers, calibration, and the `docs/results.md` skeleton.
- [`candidates.md`](candidates.md) — profile → decision: the selected
  memo fix with its determinism/memory argument, deferred and
  rejected options.
- [`verification.md`](verification.md) — identity battery,
  determinism pins, prove-it-red, gates.
- [`steps.md`](steps.md) — remaining commit sequence and gates,
  including incremental-commit discipline so a later timeout loses
  nothing.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (the memo + counters)
- `crates/grus-eda-core/tests/drt.rs` (only if a focused memo test is
  warranted — the digest battery already covers identity)
- `docs/e6-drt.md` (memo counter documentation beside the timing
  knobs, if added to the `drt: phases` line)
- `docs/results.md`
- `docs/benchmarks.md`
- `Cargo.toml`
- `Cargo.lock`
