# drt-blocker-ext-w4-postb1 — Overview

> Bounded measurement experiment, second edition: re-run the
> `drt-blocker-ext-w4` keep-4-vs-revert experiment on the
> **post-B1** tree. `ATTACH_EXT_MAX_WINDOWS` 3 → 4 is measured
> against the v0.18.17 routing state — the tree on which
> `drt-neg-attach-residual` shipped `extend_clean_miss` and
> `drt-neg-wave-postb1` shipped the `NW|` census — then kept
> or reverted by the same pre-registered K1–K5 gate shape,
> with the `G3_p` marginal-efficiency reference **re-derived
> on the post-B1 state** via `= 2` legs (`decision.md`).
> Either outcome is a valid ticket result; the measurement
> table is the deliverable.

## Why re-measure — the w4 question postb1 left open

`drt-blocker-ext-w4` (v0.18.12, pre-B1 tree) measured
`ATTACH_EXT_MAX_WINDOWS` 3→4: window 4 fired on both s4
postures at `fired_iter=20` (`iterations` 20→24) and still
bought unrouted nets — picorv32 s4 790→706, gcd s4 12→11 —
but the pre-registered K5 marginal-efficiency gate failed on
gcd (`G4 ≈ 0.70 nets/s < G3/4 ≈ 0.97`; picorv32 passed at
`G4/G3 ≈ 0.46`) → reverted to 3, "the measured sweet spot."

Two changes then moved the route state under that verdict:

- `drt-neg-attach-residual` (v0.18.16) shipped
  `NetRun::extend_clean_miss` — a bounded post-wave tree
  extension toward clean-miss `OFFER_CLEAN` attach nodes,
  displacer-gated (`wave_steer && OccMode::Enabled`). Every
  route on the displacer postures changed: picorv32 s4
  unrouted 790 → **752 nets** / 2,431 → 2,536 pins,
  `neg_attach_stub` 458 → 377 pins; gcd s4 12 → **10 nets** /
  23 → 12 pins.
- `drt-neg-wave-postb1` (v0.18.17) re-ran the wave census on
  the new tree (Phase-A `NW|` records, proven
  output-invariant) and answered everything **except** the w4
  question, explicitly by design (its decision gate selected
  D1 measurement-only — `pocket_geometric` +
  `unattributed` dominated the residual). Its §6 w4-input
  census computed the exact would-be window-4 owner set at
  the final hard iteration:

  | posture | `NW| w4 owners` | `w4 attach` / `wave` | `wex w4cov` |
  |---|---|---|---|
  | picorv32 s4 | **1,030** | 235 / 875 | 461 |
  | gcd s4 | **7** | 3 / 4 | 4 |

  A 4th window *would* fire on both postures — but the
  marginal landscape shifted: `surviving_walls` `standing`
  nearly tripled (34 → 89), `window_new` grew (54 → 62), and
  per-window owner counts shrank every window
  (−42/−37/−34). Whether window 4 still converts churn into
  nets cheaply enough is exactly the unmeasured question this
  ticket answers. The w4 revert does not bind a new
  measurement on a different route state.

## The experiment is still strictly additive

`ATTACH_EXT_MAX_WINDOWS` has exactly one behavioral consumer:
the fire gate `ext_windows < ATTACH_EXT_MAX_WINDOWS &&
displacer` (`maze.rs` ~9427). While `ext_windows ≤ 2` the
predicate is identical under 3 and 4; the first divergence is
the hard iteration that ends window 3 (`it == 20`,
`ext_windows == 3`): under `= 3` the loop breaks; under `= 4`
it re-derives the owner union from that iteration's fresh
failure census and fires iff non-empty. The post-B1 changes
do not touch this machinery — `extend_clean_miss` is a
per-net post-wave pass inside `route_one_net`, the `NW|`
records are observational-only (never in `RouteDb`, never
hashed). Therefore:

- **Windows 1–3 trajectories are bit-identical** to
  v0.18.17. Any output divergence *is* window 4 — attribution
  is exact, no confounds.
- **`BothParties` postures can never reach the gate** — the
  `displacer` conjunct (`MazeConfig::displacer()`,
  `maze.rs` ~192) is unchanged, so picorv32 default(+steer)
  and gcd default stay byte-identical by construction;
  `test_unrouted_probe_picorv32`'s `blocker_ext.is_none()`
  assert plus the pinned literals are the evidence.
- **No fourth fire ⇒ bit-identical output.** `route_digest`
  hashes `iterations` + `iter_stats` (`maze.rs` ~10146–10152),
  so even a fired-but-inert window-4 changes the digest;
  conversely reproducing the pinned v0.18.17 literals proves
  no fourth window fired there. (The `NW| w4 owners` census
  makes a fire near-certain on both postures — see
  `decision.md` D0.)

Expected cadence if the pattern holds: windows fire at hard
iters 8, 12, 16 (confirmed post-B1 — `WE| windows=3`,
`commit_iter` 9..20), then **20**; each fire grants
`ATTACH_EXT_SOFT_ITERS + 1 = 4` iterations, so a fired window
4 runs iters 21–24, `iterations` goes 20 → 24 and commits
span 9..24.

## The `= 2` reference legs — G3_p re-derived on post-B1 (decided)

K5's floor is `G4_p ≥ G3_p/4` where `G3_p` is the
window-3 marginal unrouted-net gain per added route-second.
The spec offers two options: re-derive on the post-B1 state
via `= 2` legs **if affordable**, else carry the committed
w3 numbers with a cross-state caveat. **Decision: run the
`= 2` legs on both s4 postures.**

Justification:

- Every route on the displacer postures changed under B1 —
  the pre-B1 `G3_p` (picorv32 ≈ 0.193, gcd ≈ 3.88 nets/s)
  describes a route state that no longer exists. A keep-4
  decision resting on it would repeat the exact cross-state
  assumption this ticket was created to eliminate — and K5 is
  the clause that decided the pre-B1 outcome.
- Cost is bounded: gcd s4 `= 2` is seconds-scale; picorv32 s4
  `= 2` runs 16 iterations instead of 20 (~35–50 min vs
  ~50–65) — one extra serial leg inside an already
  ~4-hour serial leg budget. There is no cheaper instrument:
  the marginal needs real counterfactual routes.
- Same-session pairing is preserved by ordering all three
  states serially in one attended session: `= 3` baselines
  (main checkout `dev`, identical routing tree) → `= 2` legs
  → `= 4` legs (worktree). `route_ms` deltas for both `G3_p`
  and `G4_p` are then same-session, the standing
  `drt-wave-steer-bounded` precedent.

The `= 2` legs are **scratch measurement state, never
committed** — windows 1–2 are bit-identical across
`= 2`/`= 3`/`= 4`, so the `= 2` leg isolates window 3's
post-B1 marginal exactly (`nets(=2) − nets(=3)` over
`ms(=3) − ms(=2)`). Pre-registered fallback (decision.md):
if the `= 2` legs cannot run, carry the committed w3 `G3_p`
with the cross-state caveat stated — decided now, not
post-hoc.

## What exists (verified against code on this HEAD, v0.18.17)

- Constant `ATTACH_EXT_MAX_WINDOWS: u32 = 3`
  (`maze.rs` ~60); `ATTACH_EXT_SOFT_ITERS = 3` — each fire
  grants 3 soft + 1 new hard (`cap += 4`, ~9464), so
  `iterations ≤ max_iters + MAX_WINDOWS · (SOFT_ITERS + 1)`
  = 8 + 16 = 24 under `= 4`.
- Fire arm ~9427–9500: `ext_windows += 1`, `ExtFire` snapshot
  (`iter`, `owners`, `attach`/`wave` sets, `pre_hash`),
  `unrouted.clear()`, `bad = failed_idx ∪ ext`, marks
  unmarked, `routes[i] = None`, `hist += 1`, `continue`.
- `BlockerExtReport.windows: Vec<ExtWindowReport>` — already
  N-ary; a fourth fire needs **no record-schema change**
  (`fired_iter`, `soft_iters`, per-owner
  `attach_src`/`wave_src`/`pre_hash`/`commit_iter`/`outcome`,
  plus `surviving_walls` `WallClass` census).
- Census machinery (`tests/drt.rs`): `wave_blocker_census`
  `WB|`, `wave_residual_census` `WE|`/`WX|` (per-window lines
  in a loop — a fourth fire prints `WE| windows=4` plus a
  fourth `WE| window fired_iter=…` line, no census-code
  change), `wave_death_census` `WD|`, and postb1's
  `wave_neg_census` `NW|` (~3743) with the §6 w4-input mirror
  (~3796–3825). **Semantic note**: the `NW| w4_*` fields
  mirror the router's ext computation at the *final* rip-up
  iteration — under `= 3` that is the would-be window-4
  input; under `= 2` it is the would-be window-3 input; under
  `= 4` it is the would-be window-5 input. The fields are
  observational and re-pinned either way; the stale "4th
  window" wording is corrected in the keep-4 commit
  (`tests.md`).
- `route_ms` is `RoutedLeg.route_ms` — wall time of
  `route_nets_with_progress`, printed as `route_ms=` by both
  s4 probe legs.
- Pinned v0.18.17 literals (`tests/drt.rs` ~2502–2505):
  `GCD_S4_ROUTE_DIGEST = 0x85ac2f39ccdef8b8`,
  `GCD_S4_DEF_XXH3 = 0xd8e88abc9f07d2a6`,
  `PICORV32_S4_ROUTE_DIGEST = 0x3d563ebdfa3a9637`,
  `PICORV32_S4_DEF_XXH3 = 0x36a34e976aafe4e7`.
  Committed-log cross-check (`*.neg-wave-postb1.*.log`):
  picorv32 s4 `route_ms` 3,079,742–3,867,482 ms across
  sessions (~1.3× spread — hence same-session pairs);
  gcd s4 legs are seconds-scale.
- Probe legs (`tests/drt.rs`): `test_unrouted_probe_gcd_s4`
  ~5217 and `test_unrouted_probe_picorv32_s4` ~5488 — both
  `#[ignore]`d release legs with ~80 literal asserts each
  (digests, DEF xxh3, `WB|`/`WE|`/`WD|`/`NW|` aggregates, crosstab
  cells, class counts). Defaults:
  `test_unrouted_probe_gcd` ~4779 (**non-ignored** — runs in
  the verify suite), `test_unrouted_probe_gcd_steer` ~4862,
  `test_unrouted_probe_picorv32` ~5063,
  `test_unrouted_probe_picorv32_steer` ~5182 (all `#[ignore]`d;
  the picorv32 pair shares one `OnceLock` route — run both
  filters in ONE `--exact` invocation).

## Plan

- **Step 0 — baselines** in the **main checkout** `dev`
  (v0.18.17 code, identical routing tree): gcd s4 + picorv32
  s4 legs, serial, artifacts into
  `tests/designs/<d>/runs/drt-blocker-ext-w4-postb1/` —
  never `.kurena/wt/` (kurena#39).
- **Step 1 — `= 2` reference legs** (worktree, uncommitted
  scratch flip): gcd s4 + picorv32 s4 — the post-B1 `G3_p`
  numerator/denominator. Never committed.
- **Step 2 — the bump**: `ATTACH_EXT_MAX_WINDOWS` 3 → 4 +
  comment/doc touch-ups; audit the symbolic boundary
  predicates (`tests.md`). Quick gates; commit.
- **Step 3 — `= 4` measurement legs** (worktree, serial):
  gcd s4 ×2 (determinism), picorv32 s4 ×2 (measure +
  determinism/final-green), picorv32 default+steer controls,
  gcd default extract.
- **Steps 4–9 — decision gate and branch** (`decision.md`,
  pre-registered): keep 4 or revert to 3, then conditional
  re-pin/revert, prove-red, DRC/antenna on changed DEFs
  only, docs + `.log` extracts + version (`steps.md`).

## Constraints

- `BothParties` byte-identical (gate untouched) — pinned
  literals + `blocker_ext.is_none()` prove it.
- Unrouted nets must not increase on any measured posture;
  no new DRC/antenna findings vs same-posture baseline DEF
  (same-rule instance growth on legitimately changed routes
  disclosable per the card-#135 precedent).
- Determinism: two separate-process identical `route_digest`s
  per posture where `= 4` fired.
- Long legs serial — `route_ms` is single-process wall time;
  concurrent picorv32-scale routes inflate it.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; re-pinned literals carry prove-red
  evidence.
- Revert outcome: final code tree byte-identical to v0.18.17
  (routing code AND test literals — measurement is the
  deliverable either way).

## Files

- `crates/grus-eda-core/src/drt/maze.rs`
  (`ATTACH_EXT_MAX_WINDOWS`, comments)
- `crates/grus-eda-core/tests/drt.rs` (s4 literal re-pins —
  keep-4 branch only; `NW| w4_*` doc-comment touch-up)
- `Cargo.toml` — version bump **iff** keep-4 ships
- `docs/results.md`, `docs/e6-drt.md`,
  `docs/e6-negotiation.md`, `docs/status.md`
- `tests/designs/{gcd,picorv32}/*.drt.blocker-ext-w4-postb1.*.log`
  (committed extracts; `runs/` scratch stays gitignored)
- `kurena/tasks/drt-blocker-ext-w4-postb1/design/` — these docs
