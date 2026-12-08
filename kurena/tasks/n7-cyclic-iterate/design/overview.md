# n7-cyclic-iterate — overview

Task: `n7-cyclic-iterate` · Stage: PLANNING · Workspace `0.18.17`.

## Problem

`n7-activity-golden` (merged) landed rubric **H3**: the ours-vs-OpenSTA
per-pin divergence on picorv32 tracks the sweep-cap-unconverged set —
the 32 still-moving in-SCC golden pins skew upward (in-SCC median
+0.85 log10 `r_d`, seq +1.00, 19/32 diverged) while every converged pin
sits at parity. `n7-cyclic-convergence` measured our iterated map's
*fixed point* at an estimated ~+37 % over OpenSTA (iterates still
rising at cap 8192, tail ratio 0.99983/sweep — extrapolated, not
measured at convergence). `n7-model-semantics` then exonerated the
seq-copy clip, the unknown-supplies rule, and O-jacobi as carriers and
left the comb prob/sensitivity map's local-marginal independence
assumption as the surviving model-semantics candidate class.

The question this ticket answers: **for each golden pin, where does
OpenSTA's `{density, P(1)}` sit relative to our `{prob_one,
eff_toggles}` iterate trajectory across sweep checkpoints?**

- If OpenSTA's value lies *on* our trajectory at some sweep k (our
  iterate passes through it on the way up), OpenSTA's effective result
  corresponds to a truncation/ordering point — the gap is an
  **iteration-semantics** difference and the fix is matching that
  semantics (bounded iteration count, update order, cycle handling),
  not the map.
- If our trajectories asymptote strictly away from OpenSTA's values,
  the iterated map's fixed point genuinely differs inside the SCC —
  **fixed-point-gap**, the residual stays model-semantics sharpened
  per-pin by the golden.
- Mixed patterns are recorded per-pin; the SCC is heterogeneous.

## What this ticket produces

**Phase A — trajectory census (required).** Ephemeral checkpoint
instrumentation (same pattern as runs #131–#133, reverted before
commit) emits `{prob_one, eff_toggles}` for every `in_set` cyclic
candidate at a pre-registered sweep-checkpoint set through cap 2048.
The 48 golden pins' trajectories join against
`picorv32.activity.reference.json` into a committed per-pin trajectory
table (`trajectory.tsv`) with `r_d(k)` / `ΔP(k)` at every checkpoint,
per-pin classification, stratum rollups, and a verdict-of-record
(`preregistration.md`, `measurement.md`).

**Phase B — bounded fix (conditional).** Only on an
`iteration-semantics` verdict: at most one bounded change —
effective-iteration matching, an update-order variant, or a
cycle-handling variant — gated on picorv32 `inst_feed_total_w` moving
toward `1.439582e-2 W` by the pre-registered margin, gcd control green,
E8 `irdrop.rs` gate green on both designs, prove-red golden evidence,
determinism `cmp`-clean, same-commit version bump (`phase-b.md`). If no
bounded change qualifies: measurement-only landing — trajectory table
+ sharpened named residual, no `crates/` change, no version bump.

## Non-goals

- **No committed `crates/` change from Phase A.** The instrumentation
  is ephemeral and reverted; `git status` must be clean of `crates/`
  unless Phase B ships.
- **No OpenSTA source.** GPL boundary: golden outputs and published
  descriptions only; the probe ran inside the librelane container in
  `n7-activity-golden` — nothing here re-probes.
- **No estimator change in Phase A**, and at most one bounded change
  in Phase B.
- **No version bump** unless Phase B ships output changes.

## Docs of record

- `kurena/tasks/n7-cyclic-iterate/design/preregistration.md` — the
  pre-registered checkpoint set, band, classification rules, and
  verdict gate. **Committed before any trajectory data is examined.**
- `kurena/tasks/n7-cyclic-iterate/design/trajectory.tsv` — the
  committed per-pin × checkpoint trajectory table (48 pins).
- `kurena/tasks/n7-cyclic-iterate/design/classification.md` — the
  48-row per-pin classification table + stratum rollups.
- `docs/results.md` — leg numbers, join commands, aggregates, verdict.
- `docs/status.md` — N7 row: residual updated to the outcome.
- `kurena/tasks/n7-activity-golden/` — the golden this joins against.
- `kurena/tasks/n7-cyclic-convergence/design/` — the leg/`s`-metric
  conventions reused here.

## Files

Design-doc scope; per-file implementation touches are declared in the
sibling docs:

- `kurena/tasks/n7-cyclic-iterate/design/` — this document set plus
  `trajectory.tsv` and `classification.md` (committed data records).
- `crates/grus-eda-core/src/activity.rs` — Phase-A ephemeral
  instrumentation (reverted before commit); Phase-B fix site
  (`cyclic_fixed_point`, `CYCLIC_MAX_SWEEPS`, `order` construction)
  only on an `iteration-semantics` verdict.
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, Phase
  B only.
- `docs/results.md` — always (legs + trajectory summary + verdict).
- `docs/status.md` — N7 residual text.
- `Cargo.toml`, `Cargo.lock` — Phase-B version bump only.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated E8
  ours artifacts (`*.irdrop.voltage.ours.*.csv`,
  `*.irdrop.summary.ours.json`) **only** if a Phase-B change moves the
  feed; Phase-A legs write to `/tmp`, never committed fixtures.
