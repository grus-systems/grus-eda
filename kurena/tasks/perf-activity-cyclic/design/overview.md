# perf-activity-cyclic — cut cyclic_fixed_point sweep cost: overview

> Status: implemented 2026-12-03 — O1 (compiled Shannon evaluators)
> shipped; O2 rejected by measurement (`dirty/live` ~0.93), O3
> unnecessary. Outcome and numbers: [`decision.md`](decision.md) and
> `docs/results.md` 2026-12-03.

## Problem

The N7 cyclic-activity phase on picorv32 costs **512 sweeps × ~6.6k
candidates ≈ 23 s** standalone debug `grus-eda power`
(`docs/results.md` 2026-12-01, "picorv32 cyclic-iteration runtime —
accepted residual"; gcd+picorv32 `test_n7_power_decomposition` measured
41.5 s debug, gcd converging in 34 sweeps). `docs/roadmap.md` names the
follow-up: worklist/early-exit iteration — but the in-code note
(`activity.rs` ~L618) records that a naive change-driven worklist was
measured **worse** (>262k evals on gcd vs bounded sweeps), so the
mechanism must be chosen by measurement, not assumption.

## Cost model (code-read)

`cyclic_fixed_point` (`crates/grus-eda-core/src/activity.rs` ~L539)
iterates grounded leftover candidates in a fixed order — comb
candidates in comb→comb dependency-topological order, then everything
else (seq `Q=D` copies) in `NetId` order — one `eval_producer` per live
candidate per sweep, up to `CYCLIC_MAX_SWEEPS = 512`.

Per comb eval (`eval_producer` ~L437, `bool_expr::prob` /
`bool_expr::sensitivity`):

- gather `p_in` (prob + density per input net),
- `prob(&cand.expr, &p)` — Shannon expansion; every recursion node
  runs `lowest_var` + two `cofactor` calls, each `cofactor`
  *allocating a fresh `BoolExpr` tree*,
- one `sensitivity(&cand.expr, i, &p)` **per input** — two more
  cofactors of the whole expr, an `Xor` fold, then another full
  `prob` Shannon expansion on the diff expr.

So one comb eval ≈ `(k+1)` Shannon expansions + `2k` whole-expr
cofactors for a `k`-input gate, all allocating. Seq-copy evals are a
single record copy — effectively free. At ~3.3M comb evals
(512 × ~6.5k) the ~23 s debug figure implies **~7 µs per comb eval**,
consistent with allocation-dominated recursive evaluation in a debug
build. The per-sweep scan over `order` (6.6k cheap checks × 512) is
negligible (~ms).

## Why the obvious mechanisms lose — pre-registered reasoning

The spec freezes iteration semantics: *"anything that changes
converged values is out of scope"* and *"if a mechanism legitimately
changes iterates, it is out of scope for this ticket."* picorv32 does
not converge — the sweep-512 iterate **is** the output
(`cyclic_unconverged = 5922`, the stored last iterates feed
`inst_feed_total_w`). That kills most of the spec's candidate list
*a priori*; [`profile.md`](profile.md) must still measure to confirm:

- **Naive change-driven worklist (spec option a)** — already measured
  **worse**: >262k evals on gcd. Event-driven re-evaluation violates
  the sweep bound (one eval per candidate per lap) because each input
  change re-triggers dependents immediately, cascading O(changes)
  evals per candidate on large cones.
- **Dirty-set / input-version elision** — *probably* dead by
  arithmetic: `unconverged = changes_this` at the cap means **5922
  candidates changed on sweep 512 alone** — ~90% of the live set
  changes *every* sweep (the iterates drift geometrically,
  |Δd|/d ~ 6e-6/sweep, far above the 1e-9 change-test floor). If
  nearly every candidate has a changed input each sweep, elision
  skips <10% of evals while adding per-edge bookkeeping. Kept as a
  **contingent** mechanism gated on the profile's per-sweep change
  counts ([`options.md`](options.md) O2).
- **Per-sweep change-density early exit (spec option b)** — changes
  the sweep count ⇒ changes iterates ⇒ out of scope. An exit bound
  tight enough to preserve the N7 goldens is the existing
  `changes_this == 0` test; anything looser needs an
  error-propagation argument through `min(d_D, f_clk)` clipping and
  the group totals that does not exist. Rejected unless the profile
  surprises.
- **Per-candidate eval budget / iterate extrapolation (spec option d)**
  — changes converged *and* unconverged iterates ⇒ out of scope.
- **Fewer sweeps / reordered iteration (Jacobi, seq-only iteration)**
  — changes iterates ⇒ out of scope.

What remains inside the bit-identity fence: **make each eval cheaper
without changing any arithmetic**, or **skip evals that provably
reproduce the stored value**, or **evaluate independent candidates in
parallel with identical inputs**.

## Chosen mechanism — compiled Shannon evaluators (primary)

Precompute, once per unique gate `function`, the exact recursion tree
`bool_expr::prob` / `bool_expr::sensitivity` would walk — then evaluate
it as an allocation-free arena walk producing **bit-identical f64
results**.

`prob(e, p)` is deterministic Shannon expansion:
`prob_rec` picks `lowest_var(e)`, cofactors on it, and returns
`px * p1 + (1.0 - px) * p0`. `cofactor`, `lowest_var`, `const_prob`
are pure functions of the expr — so the entire recursion tree is a
pure function of `e`. Compiling it once and evaluating the same
arithmetic in the same order yields identical bits; the f64 expression
at every node is unchanged. `sensitivity(e, i, p)` = `prob(diff_i, p)`
where `diff_i = fold(Xor(cofactor(e,i,0), cofactor(e,i,1)))` is likewise
fixed per `(e, i)` — compile each `diff_i` to its own tree.

- Compile lives in `bool_expr.rs` as `pub(crate)` API
  (`CompiledExpr` + `compile_prob`/`compile_sensitivity`-equivalent)
  because it must mirror `prob_rec`/`cofactor`/`lowest_var`/
  `const_prob` exactly — same module, same invariants. Only
  `activity.rs` consumes `prob`/`sensitivity` today (liberty.rs uses
  `parse` only), so blast radius is two files.
- Per-`CombFunc` storage: `Option<Rc<CompiledFunc>>` where
  `CompiledFunc { prob: CompiledExpr, sens: Vec<CompiledExpr> }`
  (`sens[i]` for var `i`), built in `comb_function_table` and shared
  across nets via an `Rc` cache keyed on the interned function symbol —
  thousands of `and2_1`/`mux2_1` instances share one compile.
- Budget/fallback: compile counts nodes exactly as `prob_rec` counts
  `ops` (one per var-ful recursion call, budget `MAX_OPS`). On exceed,
  store `None` and `eval_producer` falls back to the existing
  `bool_expr` calls — which then return `None` → `Unresolvable`
  exactly as today. Compile-success ⇒ runtime-`prob`-success (same
  count, same `p` length), so the `CandEval::Unresolvable` surface is
  unchanged in both directions.
- `eval_producer`'s comb branch tries the compiled path first, keeps
  the `p_in` gather and the `d_out += d_i * s` accumulation order
  identical, and falls back per-candidate on `compiled: None`.
  Kahn phase, cyclic sweeps, and final labeling all share
  `eval_producer` → all get faster with zero semantic change.

Expected: comb eval drops from ~7 µs (debug, allocation-bound) to a
few-hundred-ns arena walk; cyclic phase ~23 s → low single-digit
seconds debug, likely better. Exact factor is measured, not promised
— see [`measurement.md`](measurement.md).

## Contingent mechanisms (profile-gated)

- **O2 input-version elision** — per-net version counters bumped on
  every stored-value write/fail; a candidate re-evals only when a
  dep's version advanced since its last eval. Bit-identical (skipped
  eval provably reproduces the stored record), preserves sweep order.
  Ships **only if** the profile shows persistently sparse per-sweep
  change sets *and* compiled evals alone miss the wall-time bar.
  Expected dead: 5922/6600 candidates changed on the last sweep.
- **O3 level-parallel comb eval** — comb candidates form a DAG;
  evaluate per longest-path level with `rayon` (already a workspace
  dep), apply results level-by-level in the fixed order so
  `failed[]`/value propagation matches sequential Gauss-Seidel
  exactly. Bit-identical by the same-level-independence argument.
  Ships **only if** compiled evals still leave the phase above the
  agreed bound and the level-width histogram shows parallel headroom.
  Expected unnecessary; debug-build rayon overhead is the risk.

Full option analysis: [`options.md`](options.md). Instrumentation and
decision rules: [`profile.md`](profile.md). Mechanism detail:
[`mechanism.md`](mechanism.md).

## Equivalence bar

- Bit-identical activity/power outputs on every committed fixture:
  `mb`/`mbw`/`mba`/`mbs` microbenchmarks (incl. `cyclic_unconverged ==
  0` assertions), `cp.def` constant-cone golden, gcd/picorv32 N7
  comparisons — `grus-eda power --json` `cmp`-clean pre/post is the
  strongest check (the report serializes no wall time).
- `cyclic_unconverged` semantics preserved: same convergence test,
  same cap, same count — picorv32 5922 / gcd 0 before and after,
  reported in `docs/results.md`.
- Determinism preserved; no new dependencies (`rayon` already in the
  workspace, unused by this path unless O3 ships).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Documents

- [`profile.md`](profile.md) — ephemeral instrumentation spec, what
  to count, decision rules.
- [`mechanism.md`](mechanism.md) — compiled-evaluator design,
  bit-identity argument, fallback, unit-test spec.
- [`options.md`](options.md) — candidate mechanisms, rejected and
  contingent, with reasons.
- [`measurement.md`](measurement.md) — before/after protocol and the
  `docs/results.md` entry skeleton.
- [`verification.md`](verification.md) — equivalence battery,
  fail-proof, unconverged-count checks.
- [`steps.md`](steps.md) — implementation order and gates.
- [`decision.md`](decision.md) — pre-registered outcome table.

## Files

Expected touch set (implementation stage; nothing outside
`kurena/tasks/perf-activity-cyclic/design/` is written in this stage):

- `crates/grus-eda-core/src/bool_expr.rs` — `CompiledExpr`,
  `compile_*` API mirroring `prob_rec`, `#[cfg(test)]` equivalence
  tests
- `crates/grus-eda-core/src/activity.rs` — `CombFunc` compiled field,
  `comb_function_table` `Rc` cache, `eval_producer` dispatch,
  contingent O2/O3 code only if the profile gates them in
- `docs/results.md` — profile actuals + before/after numbers +
  residual re-statement
- `docs/status.md` — N7 residual/performance follow-up update
- `docs/roadmap.md` — retire `perf-activity-cyclic` candidate
- `Cargo.toml`, `Cargo.lock` — patch bump (`0.18.3` → `0.18.4`) in the
  functional commit
- `kurena/tasks/perf-activity-cyclic/design/` — this file set

Contingent-only paths (not expected to be touched):
`crates/grus-eda-core/src/power.rs` (only if a diagnostic counter must
surface there — none planned), `crates/grus-eda-core/tests/` (in-file
`bool_expr`/`activity` tests preferred), `crates/grus-eda/src/main.rs`
(no CLI surface planned).
