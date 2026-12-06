# drt-neg-wave-postb1 — Steps

Ordered; each step names its gate. Long legs run **serial**
(`route_ms` is single-process wall time) and only in the main
checkout's `tests/designs/*/runs/` dirs for baselines
(kurena#39); post-change legs run attended in the worktree.

## Step 0 — Baseline legs in the main checkout (before any code change)

In the main checkout on `dev` (same routing tree as this
worktree's HEAD — spec commit only):

1. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
   → expect the pinned literals verbatim: `unrouted=752`,
   pins 2,536, `neg_wave` cells 1,524 /
   `neg_wave_obs_frontier` 79 / `neg_wave_unattributed` 17 /
   `neg_attach_stub` 377, `WB|`/`WE|`/`WX|`/`WD|` aggregates
   per measurement.md. Tee to `tests/designs/picorv32/runs/
   picorv32.drt.neg-wave-postb1.baseline.s4.log`.
2. `test_unrouted_probe_gcd_s4` → `unrouted=10`, pins 12,
   `neg_wave` 4; tee to `tests/designs/gcd/runs/
   gcd.drt.neg-wave-postb1.baseline.s4.log`.
3. `test_unrouted_probe_picorv32` (steered default) and
   `test_unrouted_probe_gcd` → non-regression anchors;
   extract the probe/census sections into
   `tests/designs/*/picorv32.drt.neg-wave-postb1.default.log`
   and `gcd.drt.neg-wave-postb1.default.log` (the `NW|`
   census does not exist yet — these are the pre-change
   reference extracts; post-change extracts are re-taken in
   Step 6).

Gate: every literal reproduces; any drift stops the ticket
and is reported (baseline moved under us — re-derive, don't
re-pin).

## Step 1 — Phase A records (one commit, output-invariant)

- `maze.rs`: add `attempt_iters: u64` and
  `pre_attach_fail_iters: u64` to `AttachPinRecord`;
  initialize in the `fold_attach_census` `unwrap_or` literal;
  set bit `iter - 1` on every fold (`attempt_iters`) and on
  `NotAttempted(PreAttachFailure)` folds
  (`pre_attach_fail_iters`), guarded `iter <= 64`, per
  model.md §3.
- `tests/drt.rs`: `wave_neg_census` + `NW|` lines + asserts
  per model.md §4–§6, called from the **two s4 probe legs**
  after `wave_death_census` (the `WB|`/`WX|`/`WE|`/`WD|`
  call-site convention — wave-side censuses are
  displacer-context records; the default legs keep only
  `AR|`).
- `probe.rs`: no change expected — every joined field is
  already `pub`; touch only if a visibility gap appears.

Gate: `cargo test --workspace --profile verify` + clippy
`-D warnings` green; unit-level census asserts pass; a quick
`test_unrouted_probe_gcd_s4` rerun shows **zero** diffs vs
the Step-0 baseline except added `NW|` lines (the
output-invariance proof on the cheap leg before committing
to the 45-min one).

## Step 2 — Phase A measurement (attended, serial)

1. picorv32 s4 worktree leg →
   `tests/designs/picorv32/runs/
   picorv32.drt.neg-wave-postb1.s4.log`; confirm every
   pre-existing line matches the Step-0 baseline
   byte-for-byte (only `NW|` additions).
2. gcd s4 worktree leg → same treatment.
3. picorv32 steered default + gcd default → extract census +
   `NW|` sections.

Gate: `route_digest`/DEF xxh3/`unrouted` identical to Step 0
on all four postures (Phase A moves nothing — if anything
moved, the records leaked onto the routing path: stop).

## Step 3 — Decision gate

Apply `decision.md` first-match-wins to the Step-2 `NW|`
tables **and write the w4/K5 answer explicitly** (would-fire
census + marginal-landscape read + whether D2 was selected to
answer it). Record the chosen branch (D1/D2/D3/D4/D5) and
the numbers that selected it in the commit message and
`docs/results.md`. **D1 (measurement-only) is a legitimate
outcome** — the w4 precedent.

## Step 4 — Phase B (only if D2/D3/D4 selected)

Implement the single selected mechanism per its model.md §7
shape, displacer-gated, observational records untouched.
Commit separately from Phase A (bisectable). For D2 the
change is `ATTACH_EXT_MAX_WINDOWS` 3 → 4 plus comment/doc
touch-ups (the w4 precedent — audit the generalized
boundary predicates, don't rewrite).

## Step 5 — Post-fix measurement (only if Phase B shipped)

Re-run all four legs serially; re-pin literals per
tests.md rules; `route_ms` deltas reported. For D2, the
same-session pair is Step-0 baseline vs these worktree legs
— apply K1–K5 verbatim and record keep-4 or revert-to-3.
BothParties legs must reproduce Step-0/Step-2 literals
**exactly**.

## Step 6 — Determinism + DRC/antenna (only if Phase B shipped)

- Two separate-process runs of each changed posture →
  identical `route_digest` (the `route_fresh` precedent;
  extend to a second process invocation, not just a second
  in-process call).
- DRC findings + antenna report on changed DEFs vs baseline
  DEFs (`tests/designs/*/runs/*.def`), per the standing
  E6 measurement convention; same-rule instance deltas
  disclosed.

## Step 7 — Prove-red

- Phase A: neuter `attempt_iters`/`pre_attach_fail_iters`
  (e.g. skip the fold updates) → `NW| att`/`class` lines
  shift while every route literal holds → proves the
  records carry the attribution.
- Phase B (if shipped): disable the mechanism → digests
  revert to Step-2 values → proves causation; restore.
  For D2-revert specifically, the revert leg reproducing
  the v0.18.16 literals doubles as the vacuous-fire proof
  when `NW| w4 owners == 0`.

## Step 8 — Docs + extracts + final gates

- `docs/results.md` entry (Phase-A tables + pre-B1/post-B1
  comparison + w4/K5 answer + Phase-B before/after or named
  residual), `docs/e6-drt.md` §7 census fields,
  `docs/e6-negotiation.md` mechanism paragraph (or residual
  note), `docs/status.md` E6 residual line.
- Commit `.log` extracts from green runs only; `runs/` stays
  gitignored.
- Version bump `0.18.16 → 0.18.17` (patch) rides in the
  **last code commit** — the Phase-B commit if a mechanism
  ships, else the Phase-A commit (code ships either way).
- Final `cargo test --workspace --profile verify` + clippy
  `-D warnings` on the finished tree.
