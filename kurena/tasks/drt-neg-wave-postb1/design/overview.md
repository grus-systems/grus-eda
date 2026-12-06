# drt-neg-wave-postb1 — Overview

> Attribution ticket with a conditional bounded fix — the wave-side
> mirror of `drt-neg-attach-residual`: **Phase A is
> output-invariant by construction** (two observational bitmask
> fields on `AttachPinRecord` + a test-side `NW|` census join —
> nothing on the routing path reads them); a Phase-B mechanism, if
> the measurement earns one, is bounded, displacer-gated, and
> expected to move `displacer`-posture routes.
>
> `drt-neg-attach-residual` (v0.18.16) shipped `extend_clean_miss`:
> picorv32 s4+displacer unrouted fell **790 → 752 nets**, but
> `neg_wave` pins grew **1,325 → 1,524** — surviving nets now fail
> more wave pins after the extension changes tree shapes. Every
> prior wave mechanism (owner union, windows 1–3, the w4 revert)
> was tuned against the **pre-B1** route state; this ticket
> re-attributes `neg_wave` on the current tree before proposing
> any mechanism.

## Baseline reconciliation (read first)

The spec cites "v0.18.13 numbers in `docs/results.md`" as the
pre-B1 census. The committed extracts carry both sides:

- **Pre-B1** (`tests/designs/picorv32/
  picorv32.drt.neg-attach-residual.baseline.s4.log`, code
  v0.18.15): unrouted **790 nets / 2,431 pins**;
  `neg_wave` **1,325**, `neg_wave_obs_frontier` 90,
  `neg_wave_unattributed` 19, `neg_attach_stub` 458.
- **Post-B1** (`tests/designs/picorv32/
  picorv32.drt.neg-attach-residual.s4.log` + the pinned literals
  at `tests/drt.rs` ~4775–4934, code v0.18.16 = this worktree's
  HEAD): unrouted **752 / 2,536**; `neg_wave` **1,524**,
  `neg_wave_obs_frontier` 79, `neg_wave_unattributed` 17,
  `neg_attach_stub` 377.

Post-B1 census aggregates already pinned (the Phase-A re-run
must reproduce them byte-identically — they are the Step-0
gate):

- `WB|`: paired 325 / unpaired 427; `nw_paired` 472,
  `nw_kind2_owners` 318, `nw_overlap` 111; `ext_owners` 875 /
  `ext_entries` 1301 / `attach_universe` 1021; records 1,793 =
  k0 457 + k1 24 + k2 1301 + k3 11.
- `WE|`: windows 3 (iters 8/12/16), owners 3,056, moved 2,426,
  recommitted 530, failed 100; `wall_classes` =
  `[502, 222, 0, 62, 0, 89]` (ext_moved/ext_recommitted/
  ext_failed/window_new/window_recommit/standing).
- `WX|`: buckets `[1793, 78, 0, 0, 0, 288, 0, 0]`,
  `nopath0` 313, `partial` 91, `unattributed_pins` 366.
- `WD|`: deaths 439 all `Exhausted`; pockets 686; pocket walls
  k0 564 / k1 2 / k2 120; `wall_owners` 110.
- gcd s4 (secondary): unrouted 10 / 12 pins; `neg_wave` 4,
  `neg_wave_obs_frontier` 1, `neg_attach_stub` 3,
  `geom_pocket` 4; `WE| windows=3` owners 63; `WD| deaths=8`.

**Pre-B1 → post-B1 deltas that frame the question** (picorv32
s4): `neg_wave` +199 pins, ~all inside the `attributed` bucket
(1,607 → 1,793, +186) — pins carrying their own kind-2/3
blocker evidence (`Net`/`Pin` owners); `pocket_clean` is
**flat at 288**. Kind-2 record entries grew 1,103 → 1,301 and
the extension input 744 → 875 owners, yet `surviving_walls`
`standing` grew 34 → 89 and `window_new` 54 → 62 — more walls
formed or stood during the episode than before. The grown
population is therefore **attributed pins walled by named
owners**, not pocket-interior pins — the open question is
whether those owners sit inside any rip-up universe (window
exhausted) or outside all of them (rip-up-able / a 4th-window
input).

## What exists (verified against code on this HEAD)

- `UnroutedNet` (`maze.rs` ~438–470): `failed`, `blockers`
  (per-`NoPath`-pin `WaveBlocker` when paired),
  `wave_pins: Vec<WavePinDiag>` (per-pin postmortem: `pin`,
  `attach_seen`/`attach_unreached`/`attach_frontier`,
  `arcs_eval`/`arcs_blocked`, `attributed`, `wall_hops`,
  `pocket`), `wave_death: Option<WaveDeath>` (`kind`,
  partition counters, `pocket_walls: Vec<PocketWall>` —
  per-component `wall: Option<WaveBlocker>`).
- `WaveDeathKind` = `Exhausted` | `BacktrackOverflow` — there
  is **no budget/cap death kind**: `extend_once` drains the PQ
  (`Exhausted`) or trips the backtrack guard; iteration count
  is not a wave-death input. The spec's "budget" class maps to
  nothing — `WD| deaths` shows 439/439 `Exhausted`,
  `backtrack=0` on both s4 legs.
- Probe classification (`probe.rs` ~517–571): `paired =
  nopath > 0 && u.blockers.len() == nopath`; `wave_evidence` is
  the pin's own `u.blockers[rank]` slot iff paired. Causes:
  `NegWave` = real `NoPath` + probe `Connected` + kind-2/3
  evidence (pin's own when paired, net-level set when
  unpaired); `NegWaveObsFrontier` = non-kind-2/3 evidence;
  `NegWaveUnattributed` = empty evidence.
- `AttachCensus`/`AttachPinRecord`/`fold_attach_census`
  (`maze.rs` ~665–976): per-pin last-attempt-wins outcome +
  offer/blocker fields + trajectory counters
  (`n_clean`/`n_prov`/`n_refused`/`n_notatt`) +
  `first_attach_iter`/`n_pre_attach_fail` (the B1 Phase-A
  fields); `blockers: BTreeMap<PinId, BTreeSet<u32>>` is the
  attach-side ext input. Observational only — never in
  `RouteDb`, never hashed by `route_digest`.
- Extension windows (`route_prepared` ~9398–9472): each hard
  iter under `displacer`, `ext` = attach-side refused-pin
  `census.blockers` owners (∪ wave-side kind-2 `u.blockers`
  owners), `ext.retain(committed)`, fires while
  `ext_windows < ATTACH_EXT_MAX_WINDOWS (3)` — windows at iters
  8/12/16, each granting `ATTACH_EXT_SOFT_ITERS + 1 = 4` iters
  (cap 8 → 20). `ExtFire`/`ExtWindowReport`/`ExtOwnerOutcome`
  (`attach_src`/`wave_src`/`pre_hash`/`commit_iter`/`outcome`)
  + `surviving_walls` `WallClass` (`ExtMoved`/`ExtRecommitted`/
  `ExtFailed`/`WindowNew`/`WindowRecommit`/`Standing`).
  `RouteDb.blocker_ext: Option<BlockerExtReport>` — `None` on
  `BothParties`.
- Census machinery (`tests/drt.rs`): `wave_blocker_census`
  `WB|` (~2912), `WP_BUCKETS`/`wave_pin_bucket` 8-bucket
  taxonomy (~3009–3040), `wave_residual_census` `WX|`/`WE|`
  (~3107–3385), `wave_death_census` `WD|`/`WI|` (~3418+),
  `attach_residual_census` `AR|` (~3713–4033), the four
  `#[ignore]`d probe legs (gcd s4 ~4492, picorv32 s4 ~4708,
  defaults ~4070/4155/4359/4475) pinning every literal + DEF
  xxh3.
- `route_fresh` (~1592): the independent second
  `route_nets_with_progress` execution every determinism check
  compares — now also returns the `AttachCensus`.

## The question Phase A must answer

For each of the 1,524 grown `neg_wave` pins (plus the shrunk
`neg_wave_obs_frontier`/`neg_wave_unattributed` populations,
censused under the same join): **how did the wave die, how far
was the attach set from the frontier, which wall owner kinds
stop it, did those owners ever enter a rip-up universe, and
did the pin's net keep dying through the last extension
window?** The aggregate `WX|`/`WB|`/`WE|`/`WD|` lines say *that*
the attributed bucket grew; only a per-pin join against
`wave_pins`/`wave_death`/`blocker_ext`/`AttachCensus` says
*which mechanism input* covers the new deaths — and whether a
4th window would even have input to re-queue.

The **w4/K5 question** gets a two-tier answer: the census
computes the exact would-be window-4 input (the ext union the
router would evaluate at the final hard iter under `= 4` —
windows 1–3 are bit-identical, so the final-iter census *is*
the decision point). Non-empty ⇒ window 4 would fire and only
the `= 4` legs answer K5 — that measurement is itself the
bounded Phase-B candidate (D2). Empty ⇒ answered "vacuous,
`= 3` stays" without spending a leg.

## Plan

- **Phase A (observational, output-invariant)** — two `u64`
  bitmask fields on `AttachPinRecord` set inside
  `fold_attach_census` (`attempt_iters`,
  `pre_attach_fail_iters`; model.md §3) plus a test-side
  `wave_neg_census` joining probe report + `RouteDb` +
  `AttachCensus` + `blocker_ext` into the spec's per-pin
  record, the rip-up-able/window-exhausted/pocket-geometric/
  unattributed classification, and the w4-input census
  (model.md §4–§6). `probe.rs` needs no change — every field
  the join reads is already `pub`.
- **Measurement** — picorv32 s4+displacer primary, gcd
  s4+displacer, picorv32 steered-default + gcd default
  non-regression; baseline legs in the **main checkout**
  `runs/` dirs first (kurena#39), post-change legs attended in
  the worktree, serial (`route_ms` is single-process wall
  time).
- **Phase B (conditional, `decision.md`)** — at most one
  bounded displacer-gated mechanism selected by the dominant
  residual class: the w4 re-measure (`= 4` under the
  pre-registered K1–K5 gate — the state changed, the w4
  revert does not bind a new measurement), extension-universe
  widening for a named subclass (the pocket-wall kind-2 union,
  frontier-clean's unshipped C2 shape), a wave-side
  retry/ordering change for a named defect — or **no fix**,
  landing the named residual per the `drt-blocker-ext-w4`
  precedent.

## Constraints

- Phase A records are **write-only on the attribution path** —
  `route_digest`, DEF emission, `unrouted` totals, and every
  existing literal hold byte-identical (the strongest possible
  non-regression; pinned literals prove it).
- Phase B: `BothParties` postures byte-identical (the
  `displacer` gate precedent); unrouted nets must not increase
  on any measured posture; determinism = two separate-process
  identical digests; DRC findings + antenna reported with
  same-rule deltas.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; re-pinned literals carry prove-red
  evidence; long legs in main checkout `tests/designs/*/runs/`
  only.
- Version bump only if code ships (Phase A ships census code →
  patch bump `0.18.16 → 0.18.17` in the last code commit).

## Risks

- **picorv32 s4 legs are ~45 min each** — serial, attended,
  output teed to `runs/`; committed `.log` extracts come from
  green-proof runs only. Budget: 2 baseline + 2 Phase-A +
  optional 2–4 Phase-B legs.
- **Unpaired nets blur per-pin walls** — 427/752 nets are
  unpaired post-B1; their `neg_wave` pins classify from
  net-level evidence (no `wave_evidence`). The census records
  `paired` per pin and the classification treats unpaired
  pins' pin-wall as absent — pocket walls still apply. If
  unpaired `neg_wave` pins dominate `unattributed`, that is
  itself the finding (the pin-centric scan found nothing).
- **`Pin`-kind walls are fixed premiffs** — spec wording lists
  `Net`/`Pin` owners under rip-up-able, but the ext gate's own
  rationale excludes kind-3 (`Pin`) because the port cannot
  move. model.md §5 classifies kind-3 with the immovable
  kinds; the per-pin records still name the owner so the
  decision gate sees the split.
- **The w4 question may be vacuous** — if the final-iter ext
  input is empty, `= 4` cannot fire and K5 is moot; that is a
  legitimate Phase-A answer, not a failure.
- **Phase-B cost** — a 4th window adds 4 iterations of
  hundreds-of-nets rip-up on displacer postures; the w4 K3
  budget (`Δroute_ms ≤ 50%`) is the pre-registered bound.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (two
  `AttachPinRecord` bitmask fields + `fold_attach_census`
  updates; Phase-B mechanism if earned — `= 4` is a
  one-constant change, widening touches the ext input)
- `crates/grus-eda-core/src/drt/probe.rs` (listed per spec;
  expected untouched — all joined fields are already `pub`)
- `crates/grus-eda-core/tests/drt.rs` (`wave_neg_census`,
  `NW|` lines, asserts, re-pinned literals, determinism)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/{gcd,picorv32}/*.drt.neg-wave-postb1.*.log`
  (committed extracts; `runs/` scratch stays gitignored)
- `Cargo.toml` only if the version bump applies
