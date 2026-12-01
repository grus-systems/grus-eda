# drt-res-hist-read-cost — overview

> **Status (post-review resume):** the first implement run
> profiled, chose, and implemented the fix, then timed out
> mid-verification. `fd108d0 kurena: wip checkpoint` contains the
> instrumentation, the profile entry, and the R2b+R1 fix — all
> verified compiling/test-green. `resume.md` is the authoritative
> remaining-work plan; this file keeps the original rationale.

Make `--res-hist-step 4` viable at picorv32 scale, or prove honestly
that it is not. `drt-res-hist` (merged `c2862b6`, opt-in, shipped
default `RES_HIST_STEP_DEFAULT = 0`) showed the mechanism works on
gcd — unrouted 80 → 57 at step 4 on the pre-attach-probes base — but
the picorv32 step-4 leg was infeasible there: iteration-1 commit
7.7× base (`commit=3,799 ms` vs `493 ms`) and iteration-2 search
>55 min vs ~255 s base (`docs/results.md` 2026-11-30). Those numbers
are also **pre-attach-probes evidence** — the merged tree's opt-in
behavior was never measured (named residual of `drt-res-hist`), so
every step-4 number this ticket produces is the first post-merge
measurement.

The suspected cost is the **read side**: `ResHist::cells()` +
`sort`/`dedup` + per-key `get()` inside `edge_cost` on every
non-blocked candidate in soft iterations ≥2, the same trio in
`try_pin_paint`, plus `stub_committed_rect` recomputation — not the
serial commit-side `demand(h)` accumulation (which is bounded by
committed-route volume and already measured at 7.7× on a ~0.5 s
base).

## Strategy: profile first, fix by measurement, gate honestly

1. **Instrument, then profile.** Add a `ResStats` census (the
   `ScanStats` pattern — per-worker TLS slots, unconditional
   counting, `GRUS_DRT_TIMING`-gated emission) that quantifies the
   read side *and* the search volume it may be inflating. Run three
   legs: gcd step-4 to completion (fast, validates the counters),
   picorv32 step-0 to completion (base counts + the acceptance
   baseline), picorv32 step-4 bounded + `sample`d (the profile —
   iter-2 need not finish; kill criteria in `profile.md`). Record
   the split in `docs/results.md` **before** choosing the fix.
2. **Pick the fix from the profile** (`options.md` decision
   matrix): per-call enumeration/lookup cost, search-space
   expansion, write-side volume, and attach-side volume are
   distinguishable observables; the candidate fixes address
   different ones and combinations are allowed.
3. **Re-measure** `--res-hist-step 4` on gcd AND picorv32:
   `route_ms`, unrouted census, `iter_prov` tail, peak RSS vs the
   step-0 leg. If the cost model moved, a gcd-only step sweep
   {2,4,8}.
4. **Gate.** Defensible bound ≈ ≤ ~3× step-0 picorv32 wall AND good
   unrouted/`iter_prov` evidence → the default flip is presented as
   a decision card with the data, never taken silently.
   Otherwise `RES_HIST_STEP_DEFAULT = 0` stands and `results.md`
   says why with numbers.

## What the profile must distinguish

The >55 min iter-2 is consistent with **two different diseases**,
and the fixes differ:

- **Per-call cost**: `cells()` enumeration + `get()` hash lookups +
  `sort`/`dedup` per priced edge. If `pops`/`ecalls` stay near the
  step-0/iter-1 level, cheapening the read closes the gap.
- **Search expansion**: the res term can reach `step ·
  cells · RES_HIST_CAP`-scale prices per edge, drowning the
  hop-count heuristic signal — the wave then explores far more of
  each ~300 K-node graph. If `pops`/`ecalls` balloon, per-call
  fixes cannot meet the bound; the cost *shape* must change
  (term cap, coarser quantum, contested-region restriction).

Both can be true. The counters separate them; `sample` attributes
wall time inside the iteration that never finishes.

## Hard constraints (from the spec)

- Step-0 (`--res-hist-step` unset/0) stays **byte-identical**:
  digests, goldens, `GCD_OCC_OFF_DIGEST`; determinism preserved.
  Every fix lives behind the existing `enabled()`/`pricing()`/
  `res_active` gates or is provably output-invariant (the
  per-attempt `edge_cost` memo is the one exception — it changes
  step-0 *wall time*, never output; recorded honestly).
- Any cost-model change stays deterministic and thread-count
  independent (same snapshot discipline: `&ResHist` read-only
  inside `par_iter`, mutated only in the serial commit tail).
- `docs/e6-negotiation.md` §2 constants table + §6 knobs updated if
  knobs move; `docs/e6-drt.md` §7 res-hist paragraph if the cost
  model or read path changes.

## Key decisions

1. **Counters ride `ResHist`, not new parameters.** Every hot call
   site (`edge_cost`, `extend_once`, `try_pin_paint`,
   `record_hits`/`cells_sorted`) already holds `&ResHist`; a
   `stats: ResStats` field gives the census zero signature churn
   and the same `Sync`/per-route lifetime. Search-volume counters
   (`pops`, `ecalls`) live there too — they are only meaningful
   beside the res read volume they contextualize.
2. **The killed leg still yields data.** Per-iteration deltas
   cover completed iterations; cumulative totals appended to the
   existing `drt:   net[…]` timing prints give kill-time counter
   state; `sample` gives wall-clock attribution for the
   non-terminating iteration. This is the `drt-occupancy-ds`
   protocol, extended with counters.
3. **No fix is pre-chosen.** `options.md` ranks candidates by the
   observables above; the profile picks, combinations allowed.
   The per-attempt `edge_cost` memo is the exception that proves
   the rule — it is output-invariant on *both* step values, so it
   may land early if re-evaluation volume justifies it.
4. **The gate is a decision card, not a commit.** Flipping
   `RES_HIST_STEP_DEFAULT` is the user's call with the measured
   table in hand.

## Files

Superset of paths the implementation may touch.

- `crates/grus-eda-core/src/drt/maze.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `crates/grus-eda/src/main.rs` (only if a knob is added — current
  plan adds none)
- `Cargo.toml` (workspace version bump on the functional commit)
- `docs/results.md`
- `docs/e6-negotiation.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `kurena/tasks/drt-res-hist-read-cost/` (profiling script, if
  committed — `perf-profile/measure.sh` precedent)
- `kurena/tasks/drt-res-hist-read-cost/design/`
