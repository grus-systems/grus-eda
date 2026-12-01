# decision — the honest gate and the default-flip card

> **Status @ `fd108d0`:** gate inputs now exist (`resume.md` §2).
> Step-0 identity is DEF-proven (gcd golden equality); the
> picorv32 step-4 leg is still running at >3.8× the step-0 wall
> with the bound already exceeded — expected outcome is the
> honest negative below, with the `close_self_spacing` residual
> named. The procedure is unchanged; only the data arrived.

This file defines the gate, not the outcome. The spec's rule:
flip `RES_HIST_STEP_DEFAULT` only on a defensible bound **and**
good evidence, and even then as a presented decision — never a
silent commit. Everything below is decided *procedure*; the data
that feeds it is in `resume.md` §2 / the upcoming results.md
entry 2 (`measurement.md`).

## 1. The gate — three conditions, all required

For `RES_HIST_STEP_DEFAULT = 4` (or any nonzero default) to even
reach the card:

1. **Bound**: picorv32 `--res-hist-step 4` completes, with
   `route_ms` ≤ ~3× the Leg-B step-0 `route_ms` on the same
   binary/host. "~3×" is the spec's target, not a hard constant —
   the card states the measured ratio and lets the user judge;
   a ratio of 3.2× with dramatically better unrouted is a
   different card than 2.9× with none.
2. **Evidence**: step-4 unrouted census and `iter_prov` tail are
   *good* — operationally: unrouted improves vs step-0 (the gcd
   gain's analog at scale), and the `iter_prov` tail does not
   show the §2.4 rising-plateau escalation signature beyond what
   step-0 already shows. If step-4 routes *worse* or the tail
   oscillates, the mechanism is not ready regardless of wall
time.
3. **Identity**: step-0 output byte-identical (digests + DEF
   diff) and determinism pins green — a precondition for any
   posture, checked in `tests.md`.

Any condition failing → `RES_HIST_STEP_DEFAULT = 0` stands; the
results.md entry records which condition failed and the numbers.

## 2. What the card presents (if the gate passes)

A `kurena` decision card / results.md section with:

- **Data table**: picorv32 step-0 vs step-4 — `route_ms`,
  search/commit split per iteration, unrouted census, `iter_prov`
  tail-3, peak RSS; gcd step-0 vs step-4 same fields (gain
  preserved? §2.4 tail?); step sweep {2,4,8} if the cost model
  moved.
- **Cost of the win**: the wall-time ratio, RSS delta, and any
  step-0 wall-time change the R1 memo introduced (output-invariant
  but not free — record it).
- **Options**: (a) flip default to 4; (b) keep 0, leave opt-in;
  (c) flip to a different step if the sweep shows a better
  trade; (d) defer pending the §2.4 displacer-rip-up follow-up
  (`drt-res-hist` decision.md §2 already named it — a rising
  `iter_prov` tail at scale strengthens that case).
- **Recommendation** with reasoning; the user decides.

## 3. Pre-decided sub-questions

- **The fix itself needs no card** — it is internal to the
  opt-in path (or output-invariant); the profile→fix choice is
  engineering judgment recorded in results.md, per spec scope 2.
- **gcd-only step sweep** if the cost model moved: run {2,4,8},
  report the trade curve; the default candidate stays step 4
  unless the curve clearly favors another value *and* the gate
  passed at that value on picorv32 (a sweep point never measured
  on picorv32 cannot be the default — feasibility is per-step).
- **Partial-leg honesty**: if picorv32 step-4 still cannot
  complete within a bounded extension of the attempt (the spec's
  "defensible bound" fails on feasibility alone), that is a
  negative result — record it, keep default 0, done. Do not
  extend legs indefinitely chasing the bound.
- **Attach-probes caveat**: all step-4 numbers are first
  post-merge measurements; if Leg B's step-0 wall differs
  materially from the frozen ~255 s iter-2 figure, the 3× bound
  is computed against the *fresh* Leg B number, and the frozen
  table is quoted as historical context only.

## 4. If the gate fails — what "done" looks like

- `RES_HIST_STEP_DEFAULT = 0` unchanged; `RES_HIST_STEP = 4`
  stays the discoverable K2 pick.
- results.md entry 2 has: profile split, fix chosen + why,
  before/after numbers (including "still infeasible at bound X"),
  which gate condition failed.
- e6-drt §7 / status.md reflect the measured posture (e.g.,
  "read-side cost profiled and reduced N×; picorv32 step-4 still
  exceeds bound — residual named").
- The card (if the run reaches `kurena approve`) presents the
  negative result as the deliverable.

## Files

- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `Cargo.toml` + `crates/grus-eda/src/main.rs` + `maze.rs`
  (only if the approved card flips the default — `RES_HIST_STEP_DEFAULT`
  is the single const both default sites read)
- `kurena/tasks/drt-res-hist-read-cost/design/`
