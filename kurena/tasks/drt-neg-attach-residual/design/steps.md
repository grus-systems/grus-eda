# drt-neg-attach-residual — Steps

Ordered; each step names its gate. Long legs run **serial**
(`route_ms` is single-process wall time) and only in the main
checkout's `tests/designs/*/runs/` dirs (kurena#39).

## Step 0 — Baseline legs in the main checkout (before any code change)

In the main checkout on `dev` (same routing tree as this
worktree's HEAD `9e9113e` — spec commit only):

1. `cargo test --release -p grus-eda-core --test drt
   test_unrouted_probe_picorv32_s4 -- --ignored --nocapture`
   → expect the pinned literals verbatim: `unrouted=790`,
   pins 2,431, `neg_attach_stub` cells 458, skips
   `not_in_tree` 2,782 / `foreign_gate_off` 882, pin-skips
   456 / 458, `blk_net` 471, `offer-dominant clean_miss` 458,
   `offer-nodes` 1,118/1,946/0/0/0, traj 6,288/266/1,058/1,387.
   Tee to `tests/designs/picorv32/runs/
   picorv32.drt.neg-attach-residual.baseline.s4.log`.
2. `test_unrouted_probe_gcd_s4` → `unrouted=10`,
   `neg_attach_stub` cells = 3, `blk_net` = 3; tee to
   `tests/designs/gcd/runs/
   gcd.drt.neg-attach-residual.baseline.s4.log`.
3. `test_unrouted_probe_picorv32` (steered default) and
   `test_unrouted_probe_gcd` → non-regression anchors; extract
   `== picorv32 attach crosstab ==` sections into
   `tests/designs/*/picorv32.drt.neg-attach-residual.default.log`
   and `gcd.drt.neg-attach-residual.default.log` (the census
   does not exist yet — these are the pre-change reference
   extracts; post-change extracts are re-taken in Step 6).

Gate: every literal reproduces; any drift stops the ticket and
is reported (baseline moved under us — re-derive, don't
re-pin).

## Step 1 — Phase A records (one commit, output-invariant)

- `maze.rs`: add `first_attach_iter: u32` and
  `n_pre_attach_fail: u32` to `AttachPinRecord`; initialize in
  the `fold_attach_census` `unwrap_or` literal; update both in
  the fold per model.md §3 (first `Attached`/`Refused` sets
  `first_attach_iter`; `NotAttempted(PreAttachFailure)` before
  that increments `n_pre_attach_fail`).
- `probe.rs`: `offer_dominant_class` → `pub`.
- `tests/drt.rs`: `attach_residual_census` + `AR|` lines +
  asserts per model.md §4–§5, called from all four probe legs
  (the classification is posture-agnostic; `blocker_ext ==
  None` on `BothParties` → `ext_hit`/`wall_cls`/`migrant` all
  empty/false by construction).

Gate: `cargo test --workspace --profile verify` + clippy
`-D warnings` green; unit-level census asserts pass; a quick
`test_unrouted_probe_gcd_s4` rerun shows **zero** diffs vs the
Step-0 baseline except added `AR|` lines (the output-invariance
proof on the cheap leg before committing to the 45-min one).

## Step 2 — Phase A measurement (attended, serial)

1. picorv32 s4 worktree leg →
   `tests/designs/picorv32/runs/
   picorv32.drt.neg-attach-residual.s4.log`; confirm every
   pre-existing line matches the Step-0 baseline byte-for-byte
   (only `AR|` additions).
2. gcd s4 worktree leg → same treatment.
3. picorv32 steered default + gcd default → extract crosstab +
   `AR|` sections.

Gate: `route_digest`/DEF xxh3/`unrouted` identical to Step 0
on all four postures (Phase A moves nothing — if anything
moved, the records leaked onto the routing path: stop).

## Step 3 — Decision gate

Apply `decision.md` first-match-wins to the Step-2 `AR|`
tables. Record the chosen branch (B1/B2/B3/B4) and the
numbers that selected it in the commit message and
`docs/results.md`. **B4 (measurement-only) is a legitimate
outcome** — the w4 precedent.

## Step 4 — Phase B (only if B1/B2/B3 selected)

Implement the single selected mechanism per its model.md §6
shape, displacer-gated, observational records untouched.
Commit separately from Phase A (bisectable).

## Step 5 — Post-fix measurement (only if Phase B shipped)

Re-run all four legs serially; re-pin literals per
tests.md rules; `route_ms` deltas reported. BothParties legs
must reproduce Step-0/Step-2 literals **exactly** (digest +
DEF xxh3 + every census line except `AR|` per-pin fields that
depend on moved routes — on `BothParties` nothing moves, so
even those hold).

## Step 6 — Determinism + DRC/antenna (only if Phase B shipped)

- Two separate-process runs of each changed posture →
  identical `route_digest` (the `route_fresh` precedent;
  extend to a second process invocation, not just a second
  in-process call).
- DRC findings + antenna report on changed DEFs vs baseline
  DEFs (`tests/designs/*/runs/*.def`), per the standing
  E6 measurement convention.

## Step 7 — Prove-red

- Phase A: break `first_attach_iter`/`n_pre_attach_fail`
  updates (e.g. never set) → `AR|` migrant/classification
  lines change while every route literal holds → proves the
  records carry the classification, not the routes.
- Phase B (if shipped): disable the mechanism → digests
  revert to Step-2 values → proves causation; restore.

## Step 8 — Docs + extracts + final gates

- `docs/results.md` entry (Phase-A tables + Phase-B
  before/after or named residual), `docs/e6-drt.md` §7 census
  fields, `docs/e6-negotiation.md` mechanism paragraph (or
  residual note), `docs/status.md` E6 residual line.
- Commit `.log` extracts from green runs only; `runs/` stays
  gitignored.
- Version bump `0.18.14 → 0.18.15` (patch) rides in the
  **last code commit** — the Phase-B commit if a mechanism
  ships, else the Phase-A commit (code ships either way).
- Final `cargo test --workspace --profile verify` + clippy
  `-D warnings` on the finished tree.
