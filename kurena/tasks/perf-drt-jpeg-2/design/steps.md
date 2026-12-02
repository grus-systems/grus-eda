# steps — commit sequence and gates (rev 2: record/close-out pass)

Rev 1's sequence already ran: design `8a84e82`, implement
`1f11c8c` (v0.18.1 — instrumentation + S1 + S2 + S5b + S6a),
legs R1/R2/R3/B1 all completed. Review rejected for the unlanded
measurement record + three lows. This rev sequences the finish.

Commit discipline unchanged: each completed unit lands as its own
commit; nothing here may change what the default route produces
(test/comment/docs only — no functional diff permitted).

## Commit 1 — `kurena: design for perf-drt-jpeg-2` (rev 2)

This file set — pipeline-committed by the planning stage.

## Commit 2 — lows: shared-sink BFS fixture + res-lag note

`test:`/`chore:`-class commit, maze.rs only:

- **Diamond/shared-sink fixture** for the parallel hop BFS pin
  (`maze.rs mod tests`, next to
  `test_compute_hop_serial_parallel_identical`): today's fixture
  is a tree — every node has exactly one BFS parent, so the CAS
  never contends. New fixture requirements:
  - level-1 frontier ≥ `PAR_BFS_LEVEL_MIN` (512) so `par_iter`
    engages;
  - ≥2 frontier nodes sharing ≥1 unclaimed out-neighbor (a
    diamond/shared sink) so same-level claimants race the CAS;
  - assert serial `hop[]` == parallel `hop[]` and spot-check
    minimal distances on shared sinks.
  - Honest scope (invariants.md §prove-it-red): `hop[]` values
    are CAS-independent — the pin guards fold/reduce frontier
    collection + level correctness under the contended shape,
    not CAS dedup itself.
- **`res_hist` mid-iter lag note**: extend the S2 comment at the
  `extend_once` fold site — `res_hist.stats.totals()` may
  under-report `pops`/`cost_calls`/`cost_hits` by up to one
  in-flight wave per worker; iteration-end `drt: res` lines are
  exact; observational only (invariants.md C4 addendum has the
  wording).

Gate: `cargo test -p grus-eda-core drt` green (the new fixture
runs in ms); clippy clean. No DEF/leg re-run needed — test +
comment only.

## Commit 3 — the record: extracts + results.md entries

`docs:`-class commit (may split per leg if preferred — all legs
are already complete, so one commit is acceptable; the
incremental rule was for in-flight legs):

- Four extracts per measurement.md §extract contract:
  `tests/designs/jpeg/jpeg.drt.perf-jpeg-2.{r1-steer,r2-off,
  r3-steer-i3,b1-steer}.log` — filtered verbatim `drt:`/census
  lines; spot-check against the pinned numbers in
  measurement.md §per-leg data.
- `docs/results.md`: one dated entry per leg (R1, R2, R3, B1)
  with the metrics tables (route_ms, phase sums, `cl_*`,
  `steer_paid`, `pq_pops`, RSS/`cache=`, DEF sha256) + closing
  summary entry carrying the B0-vs-B1 delta table, the
  contention caveat verbatim-level, stall verdict (resolved by
  closure fix), tail verdict (plateau/fixed-point), and named
  residuals. Follow the JS/JO entry style.
- Record explicitly: skipped mechanism-isolation legs
  (`--ripup-mode`, `--res-hist-step`) and skipped R4/P-leg with
  reasons (tail.md §knobs, measurement.md §optional legs).

This commit is the review-memo fix — nothing merges without it.

## Commit 4 — docs close-out

`docs:`-class commit:

- `docs/e6-drt.md`: extend the §7 phase-instrumentation
  paragraph (or add a short perf-drt-jpeg-2 subsection) with:
  new `RoutePhases` fields (`offers`/`surcharge`/`seeds`/
  `seeds_max`), `SlowNet`/`hard top` `graph`/`adj` columns,
  `mem iter=` `cache=` column, the parallel hop BFS + its three
  gates, the ResStats fold + the mid-iter lag note (C4
  addendum), the `AttemptCache` gates/cap, seed heapify, and
  the jpeg measured outcome pointer to results.md.
- `docs/e6-negotiation.md`: tail attribution subsection —
  plateau/fixed-point verdict, `BothParties` re-queue volume
  mechanism, foreign-metal reach floor, steer-on-soft-arm
  negligibility (`steer_paid`=3,296 vs 533.5 M).
- `docs/status.md`: "Last updated" header + E6 row — v0.18.1
  perf-drt-jpeg-2 outcome (−40 % `route_ms` w/ caveat,
  DEF-identical, stall resolved, tail attributed) + residuals
  (sequential `wave`, `_40362_`-class closure, cap-overflow
  rebuilds).

## Optional legs (budget-gated — each its own extract+entry commit)

Slot anywhere after commit 3; skip is the default. Raw logs under
`tests/designs/jpeg/runs/perf-jpeg-2/` (gitignored).

- **Adjacent B0+B1 steered pair** — same-session `--max-iters 2`
  legs for a clean wall ratio (measurement.md §optional legs
  decision rule). Only if budget allows AND the wall claim needs
  it; the counter+sha identity may already suffice.
- **`b1.off`** — B1 `--no-wave-steer --max-iters 2`; DEF sha256
  must equal R2's `fc191d61…`. Direct jpeg-scale OFF proof.

If an optional leg runs, its extract + results.md entry land in
the same commit before any further leg starts (the IB-leg rule —
legs must not outrun their own merge).

## Gates (pipeline verify — must be green at merge)

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

No `Cargo.toml` bump needed — v0.18.1 already shipped in
`1f11c8c`; this pass is test/comment/docs only.

## Fallbacks

- **Budget short:** commits 2–4 are all required for merge —
  they are the review memo. Optional legs are the only
  descopable items; record skips explicitly.
- **Extract mismatch:** if a filtered extract doesn't reproduce
  a pinned number, stop — the raw log is authoritative; fix the
  filter, never the number.
- **Worktree loss:** the raw logs/DEFs are gitignored — commit 3
  must land before anything else long-running; do not start
  optional legs before commit 3 is committed.

## Files

- `kurena/tasks/perf-drt-jpeg-2/design/` — this file set (rev 2)
- `crates/grus-eda-core/src/drt/maze.rs` — lows only (fixture +
  comment)
- `tests/designs/jpeg/` — extracts
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md` — records
