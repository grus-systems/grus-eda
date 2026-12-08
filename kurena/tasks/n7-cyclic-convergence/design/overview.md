# n7-cyclic-convergence — overview

Task: `n7-cyclic-convergence` · Stage: PLANNING · Workspace `0.18.17`.

## Problem

N7 power estimation leaves picorv32's sequential-feedback cones at an
unconverged 512-sweep iterate: `cyclic_unconverged = 5922`, and the
golden `inst_feed_total_w` overshoots OpenSTA by ~17.4 %
(ours `1.689834e-2 W` vs OpenSTA `1.439582e-2 W`). gcd is the closed
control — 34 sweeps, `cyclic_unconverged = 0`, delta +0.5 %. The open
question is whether the overshoot is an **iteration-scheme** difference
(sweep cap, update order, damping, seed/init, unknown-input treatment)
or a **model-mismatch** (the per-gate map itself differs from OpenSTA's
published semantics, e.g. the `min(d_D, f_clk)` clip ratchet or the
`{0,0}` unknown-supplies rule).

## Phase A — attribution (measurement only)

Phase A characterizes the residual before any estimator change ships:

1. **Per-sweep delta/dirty characterization** of the cyclic set on
   picorv32 (and gcd as control) — see `phase-a.md` §1. Records
   `delta_p`, `delta_d`, dirty-fraction, and per-candidate change
   classes (monotone / oscillating / plateaued) at sweep-level and
   per-candidate resolution.
2. **Unconverged-candidate census** — identity / topo-level / layer mix
   of the ~5,922 `cyclic_unconverged` candidates, plus which instances
   and nets they feed (`phase-a.md` §2).
3. **Iteration-semantics comparison** against the OpenSTA golden
   outputs within the GPL boundary — sweep-count legs (≥2, e.g.
   1024/2048), update-order variants, damping variants, and the
   fixed-point-vs-cap question (`phase-a.md` §3, `options.md`).
4. **Verdict gate** — `iteration-scheme` iff a bounded sweep-count or
   order/damping variant moves picorv32 `inst_feed_total_w` toward the
   OpenSTA feed by a pre-registered share of the gap **and** gcd stays
   bit-identical-or-equivalent **and** the E8 IR-drop gate stays green
   (`decision.md`). Otherwise `model-mismatch`.

## Phase B — conditional bounded fix

Only if Phase A lands `iteration-scheme`: ship **one** bounded change
that moves picorv32 `inst_feed_total_w` toward OpenSTA without
regressing gcd or the E8 gate (`phase-b.md`). If the verdict is
`model-mismatch`, Phase B is a **measurement-only landing**: no
estimator output change, no version bump, and a sharpened named
residual recording the candidate mechanism class.

## Docs of record

- `docs/results.md` — the N7 entries (2026-12-01 cyclic propagation,
  2026-12-03 compiled evaluators) and every Phase-A leg must land here.
- `docs/status.md` — the N7 row; updated only if the residual text
  changes.
- `docs/roadmap.md` — the N8 `perf-activity-cyclic` item this work
  feeds; no separate power doc of record exists (`docs/e9-reporting.md`
  covers `sta --paths`/`domains`/`slack_histogram`, not power).
- `kurena/tasks/n7-cyclic-convergence/spec/{goal,acceptance}.md` —
  the contract this design implements.

## Files

Design-doc scope only (implementation touches are declared per-file in
the sibling docs):

- `kurena/tasks/n7-cyclic-convergence/design/` — this document set.
- `crates/grus-eda-core/src/activity.rs` — Phase-A ephemeral
  instrumentation (reverted) and the conditional Phase-B fix site
  (`cyclic_fixed_point`, `eval_producer`, `CYCLIC_MAX_SWEEPS`).
- `crates/grus-eda-core/src/power.rs` — diagnostics surface only if a
  bounded fix needs a new counter; otherwise untouched.
- `crates/grus-eda-core/tests/` — microbench/golden updates only if a
  Phase-B fix moves a golden (prove-red required).
- `docs/results.md`, `docs/status.md`, `docs/roadmap.md` — record
  updates; `docs/results.md` always, the others only when their text
  changes.
- `Cargo.toml` / `Cargo.lock` — **only** if a Phase-B output change
  ships (same-commit patch bump); a measurement-only landing does not
  touch them.
- `tests/designs/**` — **only** if a Phase-B fix regenerates committed
  `*.irdrop.voltage.ours.*.csv` / `*.irdrop.summary.ours.json`
  artifacts; Phase-A legs write to `/tmp` or `docs/results.md` text,
  never committed fixtures.
