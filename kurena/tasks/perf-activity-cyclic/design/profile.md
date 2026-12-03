# perf-activity-cyclic — profiling plan (acceptance item 1)

The acceptance gate requires the design to profile the 23 s cyclic
phase — eval distribution, change-rate decay, per-sweep change counts —
and justify the mechanism against the measured naive-worklist
regression (>262k evals on gcd). This file is the instrumentation spec;
the actuals land back into `overview.md` / `decision.md` and
`docs/results.md` during implementation (same convention as
`perf-dmp-hotloop`'s counts and `drt-closure-cost`'s attribution).

## What to measure and why

| quantity | answers |
|---|---|
| per-sweep `evals` split comb vs seq | is the ~7 µs/eval estimate comb-dominated? (seq copies are O(1) — expected ≳95% comb) |
| per-sweep `changes_this` (have it) + split comb/seq | change-rate decay curve across the 512 sweeps; the density argument for/against elision |
| per-sweep `failed` transitions | how much of the candidate set is permanently tainted mid-run |
| per-sweep elapsed ms | where the 23 s sits inside the sweep loop vs setup/labeling |
| candidate census: in_set/grounded/comb/seq counts, dep-count histogram, comb-topo level-width histogram | eval-cost model input; O3 parallelism headroom |
| `dirty_next` estimate: \|∪ dependents(changed) ∩ live\| per sweep | upper bound on what a dirty-set worklist/version-skip would evaluate — the direct test of O2 |
| Kahn-phase evals + labeling-pass evals | confirm they are negligible vs the sweep loop |
| unique `function` symbol count among comb candidates | `Rc` compile-cache size estimate |

## Instrumentation (ephemeral — never committed)

Patch `crates/grus-eda-core/src/activity.rs` locally, gated by env
`GRUS_CYCLIC_PROFILE=<path>` (append-mode file or stderr — file
preferred, 512+ lines):

- In `cyclic_fixed_point`, before the sweep loop: census —
  `in_set`/`grounded` totals, comb vs seq candidate counts, dep-count
  histogram (`input_nets.len()` for comb, 1 for seq), and a
  longest-path level assignment over the existing comb-topo `order`
  (level-width histogram for O3).
- Inside the sweep loop, per sweep: `sweep`, `live` (non-failed
  in-order candidates), `evals_comb`, `evals_seq`, `changes`,
  `changes_comb`, `changes_seq`, `fail_new`, `dirty_next` (computed
  after the sweep from `dependents` of this sweep's changed set),
  `max_rel_dd` = max `|Δd| / max(1, d_new)` over changed candidates,
  `mean_rel_dd`, `sweep_ms` (per-sweep `Instant`).
- After the loop: totals — `evals_total`, `sweeps_run`, wall ms of the
  whole `cyclic_fixed_point` call, and the same for the Kahn pass and
  labeling pass if cheap to bracket (two `Instant`s).
- Eval-kind attribution: at the `eval_producer` call site,
  `comb_funcs[n].is_some()` splits comb vs seq — no signature changes.

The patch is reverted after recording (`git checkout` the file; keep
the patch at `/tmp/cyclic-profile.patch` until the results entry is
written — `perf-dmp-hotloop` convention).

## Commands (debug build — the recorded baseline regime)

```sh
cargo build -p grus-eda            # debug, target/debug/grus-eda
PDK="$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd"
GRUS_CYCLIC_PROFILE=/tmp/cyc-picorv32.txt \
  target/debug/grus-eda power \
  --lib "$PDK/lib/sky130_fd_sc_hd__tt_025C_1v80.lib" \
  --tlef "$PDK/techlef/sky130_fd_sc_hd__nom.tlef" \
  --lef "$PDK/lef/sky130_fd_sc_hd.lef" \
  --def tests/designs/picorv32/picorv32.placed.def \
  --sdc tests/designs/picorv32/picorv32.sdc
# same for gcd (34-sweep control; also the >262k-worklist-regression design)
GRUS_CYCLIC_PROFILE=/tmp/cyc-gcd.txt target/debug/grus-eda power ... gcd.placed.def gcd.sdc
```

Zero-wire parasitics, no annotation — the regime the ~23 s figure was
recorded in. `tests/designs/picorv32/picorv32.placed.def` is a seeded
worktree artifact (gitignored); it exists in this worktree — if missing,
run `tests/designs/picorv32/generate_ref.sh` first (loud-fail rule).

## Decision rules (pre-registered — see `decision.md`)

Let `live_s` = live candidates, `chg_s` = `changes_this`, `dirty_s` =
`dirty_next` on sweep `s`.

1. **Mechanism sanity** — if `evals_total` ≪ 512 × live (e.g. massive
   `failed` attrition), the cost model is wrong: re-open mechanism
   choice before implementing; record actuals.
2. **O2 elision gate** — compute `mean(dirty_s / live_s)` over the
   last 100 sweeps. If **< 0.3**, version-skip is a candidate *if*
   compiled evals alone miss the wall-time bar; if **≥ 0.3** it is
   rejected by measurement (expected: ~0.9 — `unconverged = 5922`
   already implies the last sweep changed ~90% of the live set).
   A dirty-set *worklist* (spec option a) is rejected regardless of
   this number — the gcd >262k regression stands and reordering
   evals is what made it lose.
3. **O3 parallelism gate** — only if post-compiled-eval cyclic wall
   is still above the agreed bound **and** the level-width histogram
   shows enough width (e.g. median level width ≳ cores). Otherwise
   rejected.
4. **Early-exit / extrapolation** — rejected *a priori* (iterates
   change ⇒ spec-out); the profile's `max_rel_dd` decay curve is
   recorded to document *why* no safe early bound exists (the
   change-test floor is 1e-9 relative and the drift is ~6e-6 —
   four orders above it, decaying too slowly to bound).

## Recording

- Per-sweep tables → summarized (deciles + first/last sweeps) into
  `decision.md`'s outcome section and the `docs/results.md` entry —
  the full 512-line logs stay in `/tmp` (not committed; reproducible
  via the patch recipe).
- The naive-worklist regression citation (>262k evals on gcd,
  `activity.rs` ~L618 comment) is quoted verbatim in `overview.md`'s
  rejection list — no re-measurement needed (it is the recorded
  baseline this ticket must beat by *not* reordering).
