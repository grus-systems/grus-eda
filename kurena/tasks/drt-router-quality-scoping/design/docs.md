# docs — documentation updates at landing

Phase A updates three doc surfaces; Phase B (if it ships) may
add a fix note. All numbers come from `design/run-record.md`
and the cmp-clean script/test outputs — nothing hand-derived.

## `docs/results.md` — dated scoping entry

New dated entry for 2026-12-10 (adjust to actual date):

- Header: design picorv32 (+ gcd control), ours routed DEF
  sha `cc96fe38…` vs OpenROAD `picorv32.routed.def` sha
  `9f5bf14b…`, inputs (placed DEF sha, guide sha).
- Per-axis tables, ours vs OpenROAD:
  - **layer-allocation** — C1 per-layer wire/via table (both
    DEFs), C4 met2+-share overall + violating/non-violating
    split (119 ours vs 19 oroute), C5 off-guide-layer census,
    C6 routed-status table.
  - **detour-quality** — detour = `wirelength/hpwl` per
    common-set net, deciles + median/p90 + **top-decile share
    of Σ(wirelength−hpwl)**, ours vs oroute side-by-side,
    pin_coverage note.
  - **ripup-churn** — L3a committed census
    (`iterations=8`, `iter_progress`, `iter_prov`,
    `unrouted_kinds`, `unrouted_blockers`, wirelength/via
    ours vs delegated vs baseline); L3b `IS|`/`CQ|` per-pass
    commit counts + per-net commit-iteration census (C7
    commit_iter bucket × wirelength/met2+ share); L3c
    `--max-iters {1,2,4}` trajectory on the always-routed set
    (negotiated-vs-final wirelength + layer mix).
  - **floor-is-real** — L4 spot-check tally: 20-pin s4
    `pocket_geometric` frame + default analog frame, class
    counts (`immovable_seal`/`self_inflicted`/
    `oroute_through`/`inconclusive`), the per-sample evidence
    table reference, `spot_frac` per frame.
- **diffuse** — stated as the residual only if no class
  dominates (the verdict gate output).
- Verdict line: the pre-registered class-test outcomes +
  `mechanism-named:<class>` or measurement-only outcome;
  Phase-B result if any (fix, invariant gates, new numbers).
- Runtimes: each script leg wall time, each test leg
  `route_ms`/wall/RSS, trajectory legs — per AGENTS §2 honest
  runtime measurement.
- Divergences/findings: any cmp divergence, anchor mismatch,
  probe-sha mismatch, route drift — recorded with root cause
  (AGENTS lesson: keep failed runs + root cause in results).

## `docs/e6-drt.md` — outcome section

Extend the DRT residual discussion with the scoping verdict:
which of the five mechanism classes the gap decomposes into,
the dominant-class numbers, and (if measurement-only) the
explicit statement that no bounded fix site survived the
pre-registered disqualifiers — the E6 residual is now *named*,
which is what this ticket exists to produce. If Phase B ships,
record the mechanism + its measured delta.

## `docs/status.md`

- E6 row: update the residual line to name the dominant
  mechanism class and the verdict (e.g. "picorv32
  unrouted/wirelength gap decomposed: <class> dominant
  (<numbers>); <fix shipped | measurement-only>").
- Numbered item 1 (the open item this ticket resolves): mark
  scoping complete with verdict + pointer to results.md entry.
- `Last-updated:` prepend a 2026-12-10 line naming this task.

## `design/run-record.md` (created during implementation)

The working record — commands, wall times, sha256s, the
sampled-pin lists (both frames), per-class test outcomes,
hypothesis verdict lines, Phase-B decision + any failed arm,
deviations. Committed with C4/C6; it is the audit trail for
every number in results.md.

## What is NOT updated

- No `README.md` change (no stage criterion moves).
- No `docs/e*.md` for earlier stages.
- No golden/reference JSON regeneration in Phase A (Phase B
  only, via `check_drt_ours.sh` if a fix ships).

## Files

- `docs/results.md` — dated scoping entry
- `docs/e6-drt.md` — outcome section
- `docs/status.md` — E6 row + item 1 + Last-updated
- `kurena/tasks/drt-router-quality-scoping/design/run-record.md`
  — created during implementation, committed with C4/C6
