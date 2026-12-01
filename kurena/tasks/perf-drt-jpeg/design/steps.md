# steps — commit sequence and gates (rev 2)

Resume point: `kurena/perf-drt-jpeg` @ `8133650`, base `9319326`.
Epoch-A measurement legs are **all complete and recorded** in
`docs/results.md` — nothing left to profile on the old base.
Remaining work: the semantic port onto dev HEAD, the merged-base
measurement legs, the Vec-vs-HashMap decision, and docs close-out.
Commit discipline: each completed unit lands as its own commit
*before* starting the next long leg, so a driver timeout loses
nothing.

## Commit 1 — `kurena: design for perf-drt-jpeg (rev 2)`

This revision — already on the branch when the implement stage
starts (design docs are committed by the pipeline).

## Commit 2 — `refactor:` semantic port onto dev HEAD

Rebase `kurena/perf-drt-jpeg` onto `dev` (`fafd34d`) and resolve
per [`port.md`](port.md) — or, if rebase conflict resolution
proves messier than a fresh apply, re-implement the deltas on the
new base; the end state is identical either way. The port commit
must contain **both** feature sets:

- dev's: `wave_steer`/`attach_offers`/`attach_w`/`steer_*`,
  `AttachAttemptCensus`/`fold_attach_census`/`AttachCensus`,
  `res_hist.stats` bumps + `PhaseStats` + `drt: res`/`drt: phase`
  lines, `cost_cache` **replaced by** `ecost` Vec (not kept
  alongside).
- ours: `RoutePhases` + all `phases.*` counters, `SlowNet`/
  `note_slow`, `ArmOutcome` (+`census` field), `GRUS_DRT_HARD_PROBE`,
  `drt: phases`/`drt: hard done`/`drt: hard top` lines,
  `ec_memo_hit`/`ec_memo_miss`.
- Docs in the same commit: `docs/e6-drt.md` merged instrumentation
  text (`cost_cache` → `ecost` wording), `docs/results.md` Epoch-A
  entry with the base annotation, `docs/benchmarks.md` context
  row. `Cargo.toml` → `0.17.4` + `Cargo.lock`.

**Gate (the review memo's check):**
`cargo check --all-targets` clean;
`cargo test -p grus-eda-core drt` green;
then `cargo clippy --workspace --all-targets -- -D warnings` +
`cargo test --workspace --profile verify` green before this
commit is considered done. A semantic slip (dropped census arg,
`attach_offers` mis-ordered, `prov_enabled` wrong under probe)
shows up here — the steer/census tests exercise exactly those
paths.

## Commit 3 — `test:`/`docs:` merged-base identity + baseline legs

1. **B-gcd** (cheap, both builds): gcd CLI DEF byte-identical B0
   vs B1, with and without `GRUS_DRT_TIMING`; `--wave-steer` leg
   B0-vs-B1 identical; `RAYON_NUM_THREADS=1` vs default `cmp`.
   Memo counters engaged (`cost_hits` on B0, `ec_memo_*` on B1).
2. **B-pic1** picorv32 L1 real on B0 (dev worktree) then B1 —
   DEF shas vs the `e545e380…` anchor; record `route_ms`,
   `drt: phase`/`drt: res`/`drt: phases` deltas, occ-scan totals,
   RSS. Commit numbers before starting B-pic2.
3. **B-pic2** picorv32 L2 probe, same pattern → `d2996604…`
   anchor.

**Gate per leg:** DEF sha matches anchor; work counters
(`rounds`/`pq_pops`/`deaths`/`paint`/`closure_calls`) bit-identical
B0 vs B1; `cost_hits`(B0) ≈ `ec_memo_hit`(B1); occ-scan totals
 equal (both memos skip the same recomputes).

## Commit 4 — `perf:`/`docs:` Vec-vs-HashMap decision + jpeg leg

- If B-pic delta is ambiguous **or** budget allows: run **B-jpg**
  (jpeg L3′ probe, detached + watcher pattern) on B0 and B1 →
  `f305b93f…` anchor both sides. ~1.7 h per leg post-memo.
- Decide per [`candidates.md`](candidates.md) gate:
  - Vec wins → keep; `docs/results.md` new dated section with
    B0-vs-B1 tables.
  - Noise even at jpeg scale, or RSS breach → revert the
    `ecost` hunks to dev's `cost_cache` (keep everything else),
    record the honest "absorbed by R1" verdict with the profile.
- `docs/benchmarks.md` jpeg row updated with measured numbers
  only.

## Commit 5 — `docs:` close-out

- `docs/results.md`: Epoch-B section — legs table, phase split on
  merged base, Vec-vs-HashMap delta (or honest residual),
  identity evidence summary, named follow-up (closure fixpoint
  F5 if it is the top residual row; negotiation quality
  otherwise).
- `docs/status.md` only if a stage-status line is affected.

## Decision points (recorded, not silent)

- **Rebase vs re-implement:** either is acceptable; the end state
  is port.md's contract. Prefer whichever produces fewer semantic
  slips — if `git rebase dev` conflict markers exceed comfortable
  semantic resolution, re-apply deltas on a fresh dev base and
  carry the design/results docs over (they are additive files).
- **B0 build:** dev HEAD in a separate `git worktree` — never
  build B0 inside the task worktree (would contaminate the diff).
- **B-jpg budget:** detached run; if the driver times out, Epoch-B
  picorv32 numbers + explicit residual are already committed —
  `kurena resume` continues at Commit 4/5, not from scratch.
- **Vec memory:** `GRUS_DRT_MEM` `post_route`/`attempt_hi` B0-vs-B1;
  breach → packed 5 B/entry fallback, re-run cheap legs only.
- **Closure becomes top residual row:** named follow-up ticket —
  do not scope-creep the fixpoint indexing into this one.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs` (only if a focused test is
  warranted)
- `docs/e6-drt.md`
- `docs/results.md`
- `docs/benchmarks.md`
- `docs/status.md` (conditional)
- `Cargo.toml`
- `Cargo.lock`
