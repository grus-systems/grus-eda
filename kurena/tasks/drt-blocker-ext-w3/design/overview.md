# drt-blocker-ext-w3 — Overview

> Bounded measurement experiment: bump `ATTACH_EXT_MAX_WINDOWS`
> 2 → 3 and measure whether a third blocker rip-up window still
> buys unrouted nets on the s4+displacer postures, at what
> `route_ms` cost — then keep 3 or revert to 2 by a
> **pre-registered rule** (`decision.md`), not post-hoc taste.
> Either outcome is a valid ticket result.

`drt-neg-wave-residual` (v0.18.11) capped the displacer-gated
blocker rip-up extension at `ATTACH_EXT_MAX_WINDOWS = 2`
after Phase-A showed the single window's walls churn. Measured
end state: picorv32 s4 unrouted 1,051 → 892 nets, gcd s4 24 →
17. But window 2's owner outcomes still show live churn —
picorv32 s4 window 2 (`WE| window fired_iter=12`): 1,129
owners, **796 moved / 275 recommitted / 58 failed**; surviving
walls still classify 371 `ext_moved` + 105 `ext_recommitted` +
83 `window_new` + 138 `standing`. The question this ticket
answers: does a *third* fire buy anything more, or is the
churn exhausted?

## The change is strictly additive — the experiment is clean

`ATTACH_EXT_MAX_WINDOWS` has exactly one behavioral consumer:
the fire gate `ext_windows < ATTACH_EXT_MAX_WINDOWS &&
displacer` (`maze.rs` ~8514). While `ext_windows ≤ 1` the
predicate is identical under 2 and 3; the first divergence is
the hard iteration that ends window 2 (`ext_windows == 2`):
under `= 2` the loop breaks; under `= 3` it re-derives the
owner union from that iteration's fresh failure census and
fires iff non-empty. Therefore:

- **Windows 1–2 trajectories are bit-identical** to v0.18.11.
  Any output divergence *is* window 3 — attribution is exact,
  no confounds.
- **No third fire ⇒ bit-identical output.** `route_digest`
  hashes `iterations`/`iter_stats` (`maze.rs` ~9233), so even a
  fired-but-inert window-3 changes the digest; conversely a
  posture whose digests/DEF xxh3 reproduce the pinned
  v0.18.11 literals proves no third window fired there.
- **`BothParties` postures can never reach the gate** — the
  `displacer` conjunct is unchanged, so picorv32 steered-default
  and gcd default stay byte-identical by construction; the
  pinned literals are the evidence.

## What exists (verified against code on this HEAD)

- Constant `ATTACH_EXT_MAX_WINDOWS: u32 = 2`
  (`maze.rs` ~59); `ATTACH_EXT_SOFT_ITERS = 3` — each fire
  grants 3 soft + 1 new hard (`cap += 4`,
  `cap.saturating_add` ~8551), so `iterations ≤
  max_iters + MAX_WINDOWS · (SOFT_ITERS + 1)` = 8 + 12 = 20
  under `= 3`.
- Fire arm ~8549–8587: `ext_windows += 1`, `ExtFire` snapshot
  (`iter`, `owners`, `attach`/`wave` sets, `pre_hash` per
  committed route), `unrouted.clear()`, `bad = failed_idx ∪
  ext`, marks unmarked, `routes[i] = None`, `hist += 1`,
  `continue`.
- `BlockerExtReport.windows: Vec<ExtWindowReport>` (~969) is
  already N-ary — a third fire needs **no record-schema
  change**: `fired_iter`, `soft_iters`, per-owner
  `attach_src`/`wave_src`/`pre_hash`/`commit_iter`/`outcome`
  (`Moved`/`Recommitted`/`FailedReroute`, episode-final
  semantics), plus `surviving_walls` `WallClass` census
  (`Ext*`/`Window*`/`Standing`).
- `WE|` census (`tests/drt.rs` `wave_residual_census`
  ~3086–3270) already prints one `WE| window fired_iter=…
  owners=… moved=… recommitted=… failed=…` line **per fired
  window** plus aggregate owner/wall-class lines — a third
  window shows up as `WE| windows=3` and a third window line,
  no test-code change needed for the record itself.
- `route_ms` is `RoutedLeg.route_ms` — wall time of
  `route_nets_with_progress`, printed as `route_ms=` by both
  s4 probe legs (`tests/drt.rs` ~3712, ~3895).
- Pinned v0.18.11 literals (`tests/drt.rs` ~2499–2502):
  `GCD_S4_ROUTE_DIGEST = 0xbf6fb55ad20e38f6`,
  `GCD_S4_DEF_XXH3 = 0xc969eb9e5131cf57`,
  `PICORV32_S4_ROUTE_DIGEST = 0x6c6e0093b0d4849f`,
  `PICORV32_S4_DEF_XXH3 = 0x0e8709d559019274`.
  Committed-log cross-check (`tests/designs/*/*.neg-wave-
  residual.*.log`): gcd s4 `route_ms=12195`, picorv32 s4
  `route_ms=2031709` (that session; cross-session spread is
  ~1.5× — hence same-session baselines, `measurement.md`).

## Plan

- **Step 0 — baselines** in the **main checkout** `dev`
  (v0.18.11 code, identical routing tree): gcd s4 + picorv32
  s4 legs, serial (route_ms honesty), artifacts into
  `tests/designs/<d>/runs/drt-blocker-ext-w3/` — never
  `.kurena/wt/` (kurena#39).
- **Step 1 — the bump**: `ATTACH_EXT_MAX_WINDOWS` 2 → 3 +
  comment/doc touch-ups + the generalized test boundary
  predicate (`tests.md`). Quick gates.
- **Step 2 — measurement legs** (worktree, serial): gcd s4
  ×2 (determinism), picorv32 s4, picorv32 default+steer
  controls, gcd default extract.
- **Step 3 — decision gate** (`decision.md`, pre-registered):
  keep 3 or revert to 2.
- **Step 4 — conditional re-pin / revert**, prove-red,
  DRC/antenna on changed DEFs only, docs + `.log` extracts +
  version.

## Constraints

- `BothParties` byte-identical (gate untouched) — pinned
  literals prove it.
- Unrouted nets must not increase on any measured posture;
  no new DRC/antenna findings vs same-posture pre-change DEF
  (same-rule instance growth on legitimately changed routes
  disclosable per the card-#135 precedent).
- Determinism: double-run byte-identical DEF on ≥1 posture.
- Long legs serial — `route_ms` is single-process wall time;
  concurrent picorv32-scale routes inflate it (the
  `drt-wave-steer-bounded` baseline was once contention-
  inflated ~4×).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.
