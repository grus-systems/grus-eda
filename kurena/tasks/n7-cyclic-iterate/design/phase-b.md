# Phase B — conditional bounded fix

Phase B runs **only** on an `iteration-semantics` verdict (or `mixed`
with a qualifying mechanism — `preregistration.md` §6). It ships
exactly **one** bounded change to the cyclic iteration — no
combination of legs, no model-semantics change (`bool_expr` map, seq
clip rule, unknown-supply rule stay untouched), no new CLI surface.

## What the trajectory data must name first

Before any candidate is legged, the Phase-A rollup must identify a
concrete mechanism. Examples of what would qualify, and what each
implies:

- a dominant `k*` cluster (e.g. most on-trajectory pins cross the band
  at `k ≈ 100–200`) → OpenSTA ≈ our iterate truncated at ~k* sweeps →
  **B1 effective-cap**;
- on-trajectory share differs sharply by update order in the
  evaluation legs → OpenSTA's effective ordering → **B2 order**;
- seq pins' `k*` clusters away from comb pins' → the flop cut /
  seq-copy timing is implicated → **B3 cycle-handling**;
- damping trajectory crosses the band where undamped does not →
  **B4 damping** (still subject to the persistence discriminator —
  see below).

If the verdict is `fixed-point-gap` (or `mixed` with no mechanism),
Phase B does not run: measurement-only landing per
`preregistration.md` §7's fallback.

## Candidate changes

| id | change | site | qualifying evidence | shipped form |
|---|---|---|---|---|
| B1 | effective sweep cap | `CYCLIC_MAX_SWEEPS` (`activity.rs` ~L463) | a cap in the pre-registered candidate set moves `inst_feed_total_w` toward OpenSTA with `s ≥ 0.20` and per-pin on-trajectory share improves vs L0 | const bump to the best qualifying cap; comment records the k* evidence |
| B2 | update order | `order` construction (`activity.rs` ~L682–726) | an order leg's trajectory census beats shipped order's on-trajectory share at the same cap **and** `s ≥ 0.20` | reorder `order` construction; comment updated |
| B3 | cycle handling | seq-copy / back-edge treatment in `eval_producer`/`cyclic_fixed_point` | trajectory data localizes a specific cycle mechanism (e.g. clip timing, flop-cut position) whose bounded variant clears `s ≥ 0.20` | the single named variant; comment updated |
| B4 | damping | update store in the sweep loop (`activity.rs` ~L762–768) | damped trajectory's on-trajectory share beats undamped at the same cap **and** `s ≥ 0.20` **and** the gain survives the leg's own extended cap (the D05-S2048 discriminator re-applied: under iteration-semantics a damped cap-k point is legitimate only if it is *the* OpenSTA-equivalent point, not a waypoint to the same high fixed point) | `α·new + (1−α)·old` on `prob_one`/`eff_toggles`, `α` a named const |

**B1 candidate caps** (pre-registered bound): the quartiles of `k*`
over on-trajectory still-moving pins — `snap(K, Q1)`, `snap(K,
median)`, `snap(K, Q3)` where `snap` rounds to the nearest `K`
member not exceeding the value, clamped to `[32, 2048]`. At most 3
cap legs; the winner is the one with largest `s` among qualifiers.

**Explicitly out of scope** (model elements, not iteration
semantics): the comb prob/sensitivity map, the `min(d_D, f_clk)`
clip rule itself, the unknown-supplies rule, per-gate power
attribution, `when`-weighting. A `fixed-point-gap` verdict names one
of these as the residual instead.

## Evaluation legs (ephemeral, before shipping)

All on the same instrumented binary (`/tmp/n7it-instr.patch`),
`GRUS_MODEL_DUMP` on, two-process `cmp` per leg:

- **B1**: `GRUS_CYCLIC_MAX_SWEEPS=<candidate>` × ≤3 — `power --json`
  + `.traj.tsv`; recompute per-pin classification on the truncated
  trajectory (the table builder re-run with the leg's own finals).
- **B2**: `GRUS_CYCLIC_ORDER=<variant>` at cap 512 (and 2048 for the
  promising variant) — recount on-trajectory hits per pin vs golden.
  The base patch ships only `jacobi` as the non-default order;
  `seq-then-topo` / `netid` legs require the `n7-cyclic-instr.patch`
  port (`instrumentation.md` §1) — port once, up front, if the
  Phase-A rollup shows order is the live axis.
- **B4**: port `GRUS_CYCLIC_DAMP` from `/tmp/n7-cyclic-instr.patch`;
  `α ∈ {0.5}` first (0.25 only if 0.5 shows promise), at cap 512 +
  the D05-S2048-style persistence leg.

## Selection rule

1. Among legs with `s ≥ 0.20` (`preregistration.md` §7), prefer the
   largest `s`.
2. Vetoes (any failure disqualifies unless it is the *only*
   qualifier — then the equivalence must be argued in
   `docs/results.md`):
   - **gcd control**: `power --json` `cmp`-clean across 2 processes;
     `inst_feed_total_w` delta stays in the +0.5 % class;
     `cyclic_unconverged=0`, ~34-sweep convergence unchanged;
   - **runtime**: `power.activity.cyclic` phase growth > 2× the L0
     leg's measured cyclic ms (this session's Phase-A baseline, ~1.2 s
     expected) needs written justification; > 4× disqualifies (a
     *lower* cap is faster — the veto binds only upward);
   - **E8 gate**: `cargo test -p grus-eda-core --test irdrop` green
     on both designs;
   - **microbenches**: `cargo test -p grus-eda-core --lib power`
     green; `mbs` still asserts `cyclic_unconverged == 0`.
3. If the winner changes shipped output, golden re-pins carry
   prove-red evidence (`verification.md`).

## Landing shape

- Code change in `crates/grus-eda-core/src/activity.rs` only —
  `power.rs` untouched unless a diagnostic is strictly unavoidable
  (avoid; `cyclic_unconverged` already surfaces).
- `[workspace.package] version` patch bump in `Cargo.toml` +
  `Cargo.lock` **in the same commit** (0.18.17 → 0.18.18 expected).
- If the feed moved: regenerate the E8 ours artifacts with the
  release binary per `kurena/tasks/e8-solve/design/cli.md`
  (`grus-eda irdrop --reference <design>.irdrop.reference.json
  --out-dir tests/designs/<design>`, no activity file, no
  parasitics) and commit them in the same commit; the test's
  byte-identity check is the proof.
- `docs/results.md`: before/after `inst_feed_total_w` both designs,
  `s`, all Phase-A legs + Phase-B evaluation legs including
  divergent ones, prove-red evidence, runtimes.
- `docs/status.md` N7 row: residual text updated (gap shrinks or is
  renamed); `docs/roadmap.md` only if its text changes.

## Measurement-only landing (`fixed-point-gap`, `mixed`-no-mechanism,
or no qualifier)

No `crates/` change, no version bump, no fixture regeneration. The
landing is: `trajectory.tsv` + `classification.md` + leg numbers +
verdict in `docs/`, and a sharpened named residual in
`docs/status.md` — the dominant class/stratum names the SCC-internal
map element (per `preregistration.md` §6), and the per-pin golden
becomes the standing discriminator for any future model ticket.
Verify gates still run green to prove the tree is clean.

## Files

Conditional on verdict:

- `crates/grus-eda-core/src/activity.rs` — the one bounded change.
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, only
  if a Phase-B change moves a microbench/gcd golden.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated E8
  ours artifacts, Phase-B feed-move only.
- `Cargo.toml`, `Cargo.lock` — patch bump, Phase-B output change only.
- `docs/results.md` — always. `docs/status.md` — always.
  `docs/roadmap.md` — only if its text changes.
- `kurena/tasks/n7-cyclic-iterate/design/` — verdict recorded in
  `classification.md`.
