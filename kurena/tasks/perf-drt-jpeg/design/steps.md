# steps — remaining commit sequence and gates

Resume point: `d8c34dd` (instrumentation + probe mode, verify green).
Measurement legs are **all complete and harvested** — nothing left to
profile. Remaining work is one bounded fix, its verification, and the
after-fix measurement legs. Commit discipline per the rejection memo:
each completed unit lands as its own commit *before* starting the
next long leg, so a driver timeout loses nothing.

## Commit 1 — `docs:` jpeg phase split (measurement record)

- Transcribe [`measurement.md`](measurement.md) into `docs/results.md`
  as a dated entry: machine + legs table, phase-split table,
  top-sink table, occ-scan totals, L1-vs-L2 calibration, leg
  justification, honest residuals.
- `docs/benchmarks.md`: scale-marker context row (jpeg route wall,
  probe-leg numbers marked as artifacts) — before/after row comes in
  the close-out commit.

**Gate:** every number names its leg; no inferred figures; this commit
is pure docs and must not wait on any run.

## Commit 2 — `perf:` per-attempt `edge_cost` memoization

- `maze.rs` only (plus `tests/drt.rs` if a focused test is added):
  - `NetRun.ecost: Vec<u64>` sized `g.edges.len() +
    g.via_edges.len() + adj.relax.len()`; `NetRun::new` gains the
    edge-space param; both callsites updated (`route_one_net`
    `maze.rs:3233`, `fx_paint` fixture `maze.rs:7931`).
  - Wave loop (`maze.rs:3091` region): memo lookup/store per `eidx`;
    encoding `u64::MAX` unknown / `u64::MAX-1` blocked / else cost.
  - `RoutePhases` += `ec_memo_hit`, `ec_memo_miss`; printed on the
    `drt: phases` line.
  - `docs/e6-drt.md`: one line documenting the counters beside the
    timing knobs.
- Version bump (patch) in the same commit.

**Gate:** `cargo clippy --workspace --all-targets -- -D warnings` +
`cargo test --workspace --profile verify` green; gcd CLI DEF
byte-identical with/without `GRUS_DRT_TIMING`; quick gcd timing leg
shows memo counters engaged (`ec_memo_hit > 0`) — proves the path is
live before any long leg starts.

## Commit 3 — `test:`/`docs:` after-fix measurement legs

Run, in order, committing each completed leg's numbers before
starting the next (a timeout mid-leg loses only that leg):

1. **picorv32 L1 real** (~3.4 h): identity sha + `route_ms`/`wave`/
   occ-scan/memo-counter deltas vs the `d8c34dd` anchors.
2. **picorv32 L2 probe** (~2.9 h): same, plus probe-DEF sha.
3. **jpeg L3′ probe** (~9.2 h pre-fix; expected less post-fix —
   detached, watcher pattern from `/tmp/perf-drt-jpeg/watch.sh`):
   DEF sha identity + phase deltas. If projected wall still exceeds
   the session budget after the picorv32 deltas are known, record
   the decision and either run it detached past the stage or report
   the picorv32-calibrated delta — never claim an unrun number.
4. gcd regression legs per verification.md (cheap; can run any time).

**Gate per leg:** DEF sha matches its pre-fix anchor; `rounds`,
`pq_pops`, `deaths`, `paint`, `closure_calls` identical to the
anchor; `wave=`/occ-scan/memo counters show the expected direction.

## Commit 4 — `docs:` close-out

- `docs/results.md`: before/after wall + phase deltas, occ-scan delta,
  memo hit rate, identity evidence summary, honest residual and
  named follow-up (closure fixpoint indexing if it remains top row;
  negotiation quality if the memo delta is noise → F8 verdict).
- `docs/benchmarks.md`: updated jpeg scale-marker row.

## Decision points (recorded, not silent)

- **Memo memory:** if `GRUS_DRT_MEM` shows `attempt_hi`/peak RSS
  breaching the bound → packed 5 B/entry fallback, re-run the cheap
  legs, record the change.
- **Memo delta ≈ noise on picorv32:** do not burn the jpeg leg
  expecting a different answer at 5× scale — the hit-rate mechanism
  is scale-independent; report F8-style honest verdict with the
  profile instead.
- **jpeg leg budget:** after-fix L3′ runs detached; if the driver
  times out, the checkpoint + partial `docs/results.md` numbers are
  already committed — `kurena resume` continues from Commit 3/4,
  not from scratch.
- **closure becomes top row post-fix:** named follow-up ticket
  (F5 ordering proof first) — do not scope-creep it into this one.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/tests/drt.rs` (optional focused test)
- `docs/e6-drt.md`
- `docs/results.md`
- `docs/benchmarks.md`
- `Cargo.toml`
- `Cargo.lock`
