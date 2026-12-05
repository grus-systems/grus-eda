# drt-blocker-ext-w4 — Overview

> Bounded measurement experiment: bump `ATTACH_EXT_MAX_WINDOWS`
> 3 → 4 and measure whether a fourth blocker rip-up window still
> buys unrouted nets on the s4+displacer postures, at what
> `route_ms` cost — then keep 4 or revert to 3 by a
> **pre-registered rule** (`decision.md`), not post-hoc taste.
> Either outcome is a valid ticket result.

`drt-blocker-ext-w3` (v0.18.12) kept `ATTACH_EXT_MAX_WINDOWS = 3`
on measured gain: picorv32 s4 unrouted 892 → 790 nets (window 3
at iter 16, 912 owners → 636 moved / 234 recommitted / 42
failed), gcd s4 17 → 12. But marginal gains are shrinking while
per-window cost stays ~constant: window deltas were −159 nets
(w2) then −102 nets (w3) on picorv32 s4 at +19.9–23.5%
`route_ms` per added window. The question this ticket answers:
does a *fourth* fire still convert churn into nets cheaply
enough to justify exporting one more bounded rip-up window to
every displacer posture?

## The change is strictly additive — the experiment is clean

`ATTACH_EXT_MAX_WINDOWS` has exactly one behavioral consumer:
the fire gate `ext_windows < ATTACH_EXT_MAX_WINDOWS &&
displacer` (`maze.rs` ~8515). While `ext_windows ≤ 2` the
predicate is identical under 3 and 4; the first divergence is
the hard iteration that ends window 3 (`it == 20`,
`ext_windows == 3`): under `= 3` the loop breaks; under `= 4`
it re-derives the owner union from that iteration's fresh
failure census and fires iff non-empty. Therefore:

- **Windows 1–3 trajectories are bit-identical** to v0.18.12.
  Any output divergence *is* window 4 — attribution is exact,
  no confounds.
- **No fourth fire ⇒ bit-identical output.** `route_digest`
  hashes `iterations`/`iter_stats` (`maze.rs` ~9234–9240), so
  even a fired-but-inert window-4 changes the digest; conversely
  a posture whose digests/DEF xxh3 reproduce the pinned
  v0.18.12 literals proves no fourth window fired there.
- **`BothParties` postures can never reach the gate** — the
  `displacer` conjunct is unchanged, so picorv32 steered-default
  and gcd default stay byte-identical by construction; the
  pinned literals are the evidence.

Expected cadence if the pattern holds: windows fire at hard
iters 8, 12, 16, then **20**; each fire grants
`ATTACH_EXT_SOFT_ITERS + 1 = 4` iterations, so a fired window 4
runs iters 21–24 and `iterations` goes 20 → 24, commits spanning
9..24. A vacuous fire (empty `ext` census at iter 20) is itself
the finding — see `decision.md` D0.

## What exists (verified against code on this HEAD)

- Constant `ATTACH_EXT_MAX_WINDOWS: u32 = 3`
  (`maze.rs` ~60); `ATTACH_EXT_SOFT_ITERS = 3` — each fire
  grants 3 soft + 1 new hard (`cap += 4`,
  `cap.saturating_add` ~8552), so `iterations ≤
  max_iters + MAX_WINDOWS · (SOFT_ITERS + 1)` = 8 + 16 = 24
  under `= 4`.
- Fire arm ~8515–8589: `ext_windows += 1`, `ExtFire` snapshot
  (`iter`, `owners`, `attach`/`wave` sets, `pre_hash` per
  committed route), `unrouted.clear()`, `bad = failed_idx ∪
  ext`, marks unmarked, `routes[i] = None`, `hist += 1`,
  `continue`.
- `BlockerExtReport.windows: Vec<ExtWindowReport>` (~973) is
  already N-ary — a fourth fire needs **no record-schema
  change**: `fired_iter`, `soft_iters`, per-owner
  `attach_src`/`wave_src`/`pre_hash`/`commit_iter`/`outcome`
  (`Moved`/`Recommitted`/`FailedReroute`, episode-final
  semantics), plus `surviving_walls` `WallClass` census
  (`Ext*`/`Window*`/`Standing`).
- `WE|` census (`tests/drt.rs` `wave_residual_census`
  ~3086–3270) already prints one `WE| window fired_iter=…
  owners=… moved=… recommitted=… failed=…` line **per fired
  window** plus aggregate owner/wall-class lines — a fourth
  window shows up as `WE| windows=4` and a fourth window line,
  no test-code change needed for the record itself.
- `route_ms` is `RoutedLeg.route_ms` — wall time of
  `route_nets_with_progress`, printed as `route_ms=` by both
  s4 probe legs (`tests/drt.rs` ~3712, ~3899).
- Pinned v0.18.12 literals (`tests/drt.rs` ~2499–2502):
  `GCD_S4_ROUTE_DIGEST = 0xb3eefae28e7839d1`,
  `GCD_S4_DEF_XXH3 = 0x98ecdd548d243e1f`,
  `PICORV32_S4_ROUTE_DIGEST = 0x563453930385593c`,
  `PICORV32_S4_DEF_XXH3 = 0x8e0e722dd396bd71`.
  Committed-log cross-check (`tests/designs/*/*.blocker-ext-w3.*.log`):
  gcd s4 `route_ms=10905` (repin run), picorv32 s4
  `route_ms=2615679` (final green; the decision-table pair read
  6,451→7,740 and 2,250,244→2,780,106 — cross-session spread is
  ~1.5× — hence same-session baselines, `measurement.md`).

## Plan

- **Step 0 — baselines** in the **main checkout** `dev`
  (v0.18.12 code, identical routing tree): gcd s4 + picorv32
  s4 legs, serial (route_ms honesty), artifacts into
  `tests/designs/<d>/runs/drt-blocker-ext-w4/` — never
  `.kurena/wt/` (kurena#39).
- **Step 1 — the bump**: `ATTACH_EXT_MAX_WINDOWS` 3 → 4 +
  comment/doc touch-ups. The w3-generalized boundary predicates
  already scale symbolically — audit, don't rewrite
  (`tests.md`). Quick gates.
- **Step 2 — measurement legs** (worktree, serial): gcd s4
  ×2 (determinism), picorv32 s4, picorv32 default+steer
  controls, gcd default extract.
- **Step 3 — decision gate** (`decision.md`, pre-registered):
  keep 4 or revert to 3 — this time the marginal-gain-per-
  route-ms clause is a real gate, not just a reported number.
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
