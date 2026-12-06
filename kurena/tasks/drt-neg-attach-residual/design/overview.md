# drt-neg-attach-residual — Overview

> Attribution ticket with a conditional bounded fix: **Phase A is
> output-invariant by construction** (observational census fields +
> a test-side join — nothing on the routing path reads them); a
> Phase-B mechanism, if the measurement earns one, is bounded,
> displacer-gated, and expected to move `displacer`-posture routes.
> `drt-blocker-ext-w3` (v0.18.12, kept at `ATTACH_EXT_MAX_WINDOWS =
> 3` after w4 measured and reverted 4) plus `drt-neg-wave-frontier-clean`
> (v0.18.13, census correction only) left picorv32 s4+displacer at
> **790 unrouted nets / 2,431 failed pins**, of which
> `neg_attach_stub` is the largest negotiation class at **458 pins /
> 360 nets**. The wave side is window-exhausted; the attach side has
> not been re-attributed per-pin since the windows started moving
> routes — pins that used to die at the wave now reach extraction
> and die there for reasons the aggregate crosstab only hints at.

## Baseline reconciliation (read first)

The spec cites "the pinned literals in `tests/drt.rs` ~3676" as
pre-extension. That line reference is stale: the live pins sit at
`tests/drt.rs` ~4407–4448 and already reflect the **post-w3,
post-w4-revert, post-frontier-clean** state (`ATTACH_EXT_MAX_WINDOWS
= 3`, three fired windows at iters 8/12/16, `wave_death`/
`wave_pins`/`blocker_ext.windows` records all shipped). The current
baseline is:

- `leg.route.unrouted.len() == 790`, `rep.nets` pins sum 2,431.
- `xt.cells[("neg_attach_stub","empty")] == 458` (all `Refused
  (Empty)` on the final hard iter, `rec.hard == true`).
- `refusal_skips`: `not_in_tree` = 2,782, `foreign_gate_off` = 882;
  every other token 0. `refusal_pin_skips`: `not_in_tree` = 456,
  `foreign_gate_off` = 458 (every pin carries both).
- `offer_blk blk_net` = 471 summed distinct foreign `Net` owners.
- Committed extract `tests/designs/picorv32/
  picorv32.drt.neg-wave-frontier-clean.s4.log` already prints the
  **aggregate** offer/trajectory read: `offer-dominant clean_miss =
  458` (every residual pin), `offer-nodes clean_miss = 1118 /
  foreign = 1946 / clean_tree = 0 / immovable = 0 / none = 0`,
  `traj n_clean = 6288 / n_prov = 1058 / n_refused = 1387 /
  n_notatt = 266`.

So the offer-class aggregate exists; what Phase A must add is the
**per-pin** read the spec names: dominant `AttachSkips` token per
pin, the extension-universe intersection per pin, and the
retryable/structural/migrant split — none of which any committed
record carries today.

## What exists (verified against code on this HEAD)

- `route_one_net` (`maze.rs` ~4922): seed → wave
  (`extend_once`/`absorb_taps`) → extraction `'outer` loop
  (`try_pin_paint` per connected pin, `close_self_spacing` may
  `Reject`-retry) → `NetOutcome::Routed` or
  `Failed{unrouted, stub_blocked}` (~5946). `stub_blocked` pins
  are the `neg_attach_stub` population after the probe re-routes
  the net clean (`probe.rs` ~540–549: real `Unattachable` +
  probe `Connected` + pin ∈ `stub_outside_cover`).
- `try_pin_paint` (~6481): skip order `layer_mismatch` →
  `not_in_tree` → `tried` → `nonadjacent` → verdict
  (`Immovable` consumes, `Foreign(k)` → `foreign_gate_off` under
  `!prov_enabled`, `Clean` pools). `prov_enabled = !hard &&
  mode == Enabled` (~6521). `in_tree` is frozen once the wave
  ends — a `not_in_tree` candidate can never become paintable
  later in the same attempt.
- `attach_offers`/`attach_offer` (~5080/~6255): per-attempt
  `(pin, attach-node)` offer table built when `wave_steer &&
  Enabled`; post-wave fold (~5710–5747) splits each pin's offer
  nodes into `offer_clean{,_tree,_miss}`/`offer_foreign`/
  `offer_immovable`/`offer_none` and unions wall-capable
  (`in_tree` ∧ non-`OFFER_CLEAN`) foreign `Net` owners into
  `blk_net`/`blk_pin`/`blk_nets` (`drt-attach-blocker-scope`).
- `AttachCensus`/`AttachPinRecord`/`fold_attach_census`
  (~650–936): per-pin last-attempt-wins outcome + offer/blocker
  fields, sum-merged `n_clean`/`n_prov`/`n_refused`/`n_notatt`
  trajectory counters; `blockers: BTreeMap<PinId, BTreeSet<u32>>`
  is the attach-side ext input. Observational only — never
  serialized into `RouteDb`, never hashed by `route_digest`.
- `AttachSkips`/`AttachRefusal` (~768–840): last-call skip
  histogram with fixed `counts()` order; `Empty` vs
  `RejectExhausted` split.
- Extension windows (`route_prepared` ~9155–9229): each hard
  iter, `ext` = attach-side refused-pin `census.blockers` owners
  (∪ wave-side kind-2 `u.blockers` owners), `ext.retain(committed)`,
  fires while `ext_windows < ATTACH_EXT_MAX_WINDOWS (3) &&
  displacer`, grants `ATTACH_EXT_SOFT_ITERS + 1 = 4` iters.
  `ExtFire` snapshots owners/`attach`/`wave` sets + `pre_hash`;
  exit-time `blocker_ext` (~9380–9474) emits per-window
  `ExtWindowReport`s (owner `attach_src`/`wave_src`/
  `pre_hash`/`commit_iter`/`outcome`) + `surviving_walls`
  `WallClass` census. `BothParties` never fires → `None`.
- `attach_crosstab` (`probe.rs` ~680–754): aggregates cells,
  `refusal_skips`/`refusal_pin_skips`, `offer_dominant`,
  `offer_node_counts`, `offer_blk`, `traj`. `offer_dominant_class`
  (~661) is private — the six-class precedence
  (`clean_miss` > `foreign` > `immovable` > `none` > `clean_tree`
  > `no_offers`) the new census must reuse, not duplicate.
- Test harness (`tests/drt.rs`): `s4_leg_for` (~1567),
  `shared_leg_cfg`/`route_fresh` (~1478/~1589),
  `attach_crosstab_lines` (~2819), `wave_blocker_census` /
  `wave_residual_census` / `wave_death_census` (~2909–3550),
  the four `#[ignore]`d probe legs (~4045–4513) pinning every
  literal + DEF xxh3.

## The question Phase A must answer

For each of the 458 residual pins: **what actually refused it on
the last attempt, what did its attach offers offer, did its
blocker owners ever get a rip-up window, and is it retryable,
structural, or a window migrant?** The aggregate crosstab already
says every pin is `clean_miss`-dominant with `not_in_tree` +
`foreign_gate_off` skips — but "clean_miss" lumps "clean offers on
nodes the wave never reached" (ordering-retryable) together with
pins whose only path forward is more wall negotiation. The
per-pin join against `blocker_ext` separates "walls that moved"
from "walls never re-queued" from "no movable walls at all" —
which is exactly the input the Phase-B gate needs.

## Plan

- **Phase A (observational, output-invariant)** — two small
  `AttachPinRecord` fields computed inside `fold_attach_census`
  (`first_attach_iter`, `n_pre_attach_fail`; model.md §3) plus a
  test-side `attach_residual_census` joining probe report +
  `AttachCensus` + `RouteDb.blocker_ext` into the spec's per-pin
  record and the retryable/structural/migrant classification
  (model.md §4–§5). `probe.rs` exposes `offer_dominant_class`
  rather than duplicating its precedence.
- **Measurement** — picorv32 s4+displacer primary, gcd
  s4+displacer, picorv32 steered-default non-regression; baseline
  legs in the **main checkout** `runs/` dirs first (kurena#39),
  post-change legs attended in the worktree, serial (route_ms is
  single-process wall time).
- **Phase B (conditional, `decision.md`)** — at most one bounded
  displacer-gated mechanism selected by the dominant class:
  bounded post-wave tree extension toward clean-miss attach
  nodes (the `drt-neg-attach-stub` §6.2 deferred candidate,
  refined), extension-input widening for a named subclass, a
  deferred attach retry for a named skip class — or **no fix**,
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
  identical digests; DRC findings + antenna reported.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; re-pinned literals carry prove-red
  evidence; long legs in main checkout `tests/designs/*/runs/`
  only.
- Version bump only if code ships (Phase A ships census code →
  patch bump in the last code commit).

## Risks

- **picorv32 s4 legs are ~45 min each** — serial, attended,
  output teed to `runs/`; committed `.log` extracts come from
  green-proof runs only.
- **`clean_miss` may be a wave-steering artifact** — the
  `RelativeMin` surcharge deliberately prices uniform-offer
  rounds at zero, so clean-but-distant attach nodes can lose to
  foreign-walled nearer ones. If Phase A shows the clean offers
  are unreachable *because* of steering, the bounded fix is tree
  extension, not rip-up widening — the decision gate encodes
  this fork.
- **Migrant pins are window-created** — pins that only became
  attach-visible because a window moved their wave wall may
  migrate back to `neg_wave` under any fix; they are counted
  separately so a fix that merely reshuffles classes is visible.
- **Phase-B cost** — a post-wave tree extension adds search work
  per qualifying attempt; the budget is fixed and the route_ms
  delta is a reported metric, gated like prior tickets.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (two
  `AttachPinRecord` fields + `fold_attach_census` updates;
  Phase-B mechanism if earned)
- `crates/grus-eda-core/src/drt/probe.rs` (`offer_dominant_class`
  visibility; Phase-B only if the fix touches probe paths)
- `crates/grus-eda-core/tests/drt.rs` (`attach_residual_census`,
  `AR|` lines, asserts, re-pinned literals, determinism)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `tests/designs/{gcd,picorv32}/*.drt.neg-attach-residual.*.log`
  (committed extracts; `runs/` scratch stays gitignored)
- `Cargo.toml` only if the version bump applies
