# perf-activity-cyclic — decision (pre-registered)

Two questions, both answered with measured numbers in
`docs/results.md` and this file's outcome section.

## Q1 — which mechanisms ship

| profile outcome | posture |
|---|---|
| O1 compiled evaluators preserve bit-identity (expected — the argument is constructive; goldens verify) | **O1 ships unconditionally.** It is the only mechanism that wins independent of change density. |
| `mean(dirty_next/live) < 0.3` over last 100 sweeps **and** post-O1 cyclic wall still above the bar | **O2 ships** as a second increment (separate commit), after O1's numbers are recorded. |
| `mean(dirty_next/live) ≥ 0.3` (expected — `unconverged=5922` already implies ~90% last-sweep density) | **O2 rejected by measurement** — recorded in results.md with the curve. |
| Post-O1 wall above bar **and** level-width median ≳ cores | **O3 ships** (rayon already a dep), with the `RAYON_NUM_THREADS` `cmp` gate. |
| Post-O1 wall above bar **and** levels too narrow | **O3 rejected** — record residual wall honestly. |
| `evals_total` ≪ 512 × live (cost model wrong) | **Stop and re-open** — the 23 s is not sweep-eval-bound; find the real center before coding. |

The wall-time "bar" is set at Step 0/1 from the baseline: O1 must
deliver a *meaningful* reduction (target ≥ ~4× on the cyclic phase;
the acceptance floor is simply "reduced vs ~23 s"). If O1 alone
clears the bar comfortably, O2/O3 stay unimplemented regardless of
their gates — simplest correct increment wins.

## Q2 — residual re-statement

- `cyclic_unconverged` semantics: **unchanged** — same test, same
  cap, same counts (picorv32 5922, gcd 0). Reported before/after.
- The **−17.4 % picorv32 `inst_feed_total_w` overshoot**: **stays a
  named residual, re-stated unchanged** — this ticket freezes
  iterates, so the accuracy gap neither improves nor regresses. It
  is a *model/iteration* issue (the clip-ratchet fixed point), not a
  performance one; a future ticket owns it.
- The **runtime residual**: retires if the phase lands under an
  agreed bound; otherwise re-stated at the new measured wall with
  the dominant remaining cost named (e.g. "compiled-eval sweep loop,
  ~X s debug").

## Outcome

Filled 2026-12-03 during implementation; full numbers in
`docs/results.md` ("perf-activity-cyclic: compiled activity
evaluators").

**Profile actuals** (ephemeral `GRUS_CYCLIC_PROFILE`, debug, this
machine): picorv32 `in_set=6538` live every sweep (4,973 comb /
1,565 seq), 512 sweeps, `evals_total=3,347,456` (2,546,176 comb /
801,280 seq) — cost model confirmed (rule 1 did not fire).
`dirty_next/live` ≈ **0.93** over the last 100 sweeps (last sweep
alone changed 5,922/6,538) → **O2 rejected by measurement** (gate
0.3). Unique expr shapes among comb candidates: **62** — the `Rc`
compile cache is tiny. Level widths 38–973 over 23 levels. gcd
control: 232 candidates, 34 sweeps, ~7.9k evals, 23.4 ms.

**Shipped**: **O1 only** — `bool_expr::CompiledExpr` arena-compiled
Shannon evaluators, bit-identical by construction, one compile per
interned `function` string, `MAX_OPS`-budget fallback to the runtime
calls. O1 cleared the bar comfortably (~13.7× on the cyclic phase),
so O3 stayed unimplemented regardless of its gate.

**Wall before/after** (debug, same machine, sequential):

| run | before | after |
|---|---|---|
| picorv32 `power` wall | 16.13 s | 1.46 s |
| picorv32 `power.activity.resolve` | 15,278.80 ms | ~1,127 ms |
| picorv32 cyclic phase | ~15.3 s | ~1.11 s |
| gcd `power.activity.resolve` | 19.41 ms | ~3.5 ms |

**Identity evidence**: `power --json` `cmp`-clean on picorv32 (×3
after-reps vs both before outputs), gcd, mb/mbw/mba/mbs;
`cyclic_unconverged` 5922/0 unchanged; `inst_feed_total_w` −17.4 %
unchanged; `cargo test --workspace --profile verify` 763/0, clippy
`-D warnings` clean; then/els-swap mutation → red → restored.

**Residual disposition**: the −17.4 % picorv32 `inst_feed_total_w`
overshoot stays a named residual **unchanged** (iterates frozen —
accuracy issue, separate ticket). The runtime follow-up **retires**:
cyclic phase ~15.3 s → ~1.1 s debug on this machine; dominant
remaining `power` cost is `power.cells` + the shared
`sta.slew.*`/`power.slews` path.
