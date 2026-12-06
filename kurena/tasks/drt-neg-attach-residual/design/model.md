# drt-neg-attach-residual — Model

## 1. Attempt anatomy (what a residual pin's record spans)

A `neg_attach_stub` pin sits on a net whose wave **completed** —
all attachable pins connected into the steered tree — but whose
extraction refused it on the final hard iteration
(`AttachPinOutcome::Refused(Empty)`, `rec.hard == true`,
`rec.iter == 20` on picorv32 s4). Between rip-up iterations the
pin's record accumulates:

- **Trajectory counters** (`n_clean`/`n_prov`/`n_refused`/
  `n_notatt`): sum-merged across every attempt; `n_notatt`
  lumps `NoAttachWindow` (never attachable that attempt) and
  `PreAttachFailure` (wave died before extraction).
- **Last-attempt fields**: outcome + `AttachSkips` histogram,
  offer-class node counts (`offer_clean{,_tree,_miss}`,
  `offer_foreign`, `offer_immovable`, `offer_none`), blocker
  owner counts (`blk_net`/`blk_pin`) and the owner set itself
  (`AttachCensus.blockers[pin]`, `NetId.0` u32s).
- **Extension episodes**: `RouteDb.blocker_ext.windows[]` —
  each fired window's owner list with `attach_src`/`wave_src`
  flags and per-membership `ExtOutcome`
  (`Moved`/`Recommitted`/`FailedReroute`); `surviving_walls`
  `WallClass` for kind-2 owners still walling the final
  iteration's wave-death records.

## 2. What exists vs. what Phase A adds

| Spec record | Status |
|---|---|
| dominant `AttachSkips` token **per pin** | missing — only aggregate `refusal_skips`/`refusal_pin_skips` |
| offer class CLEAN/FOREIGN/IMMOVABLE/NONE per pin | aggregate `offer_dominant` exists; per-pin class derivable from record fields via `offer_dominant_class` (currently private in `probe.rs`) |
| extension-universe intersection per pin | missing — needs join `census.blockers[pin]` × `blocker_ext` owners + `surviving_walls` |
| retryable/structural/migrant classification | missing — needs trajectory timing the record does not carry |

Two gaps need **new census fields**; everything else is
test-side.

## 3. New `AttachPinRecord` fields (observational, output-invariant)

Both are computed inside `fold_attach_census` (`maze.rs` ~880)
from `(outcome, iter)` alone — no `AttachPinTally` or
`route_one_net` change, so nothing on the routing path can
observe them:

- `first_attach_iter: u32` — rip-up iter of the pin's **first**
  `Attached`/`Refused` outcome; `0` = never reached extraction.
  Set once, first-wins (folds arrive in iter order).
- `n_pre_attach_fail: u32` — count of
  `NotAttempted(PreAttachFailure)` outcomes occurring **before**
  `first_attach_iter` was set — i.e., wave deaths the pin
  suffered while still attach-invisible. `NoAttachWindow`
  outcomes never count (the pin genuinely had no attach
  candidates that attempt — a different absence).

Invariants (asserted test-side): `first_attach_iter == 0` iff
the pin never Attached/Refused; `0 < first_attach_iter <=
rec.iter`; `n_pre_attach_fail <= n_notatt`; `n_pre_attach_fail
> 0` implies `n_notatt > 0`.

`AttachPinRecord` stays `Copy` (two `u32`s); `AttachCensus`
`PartialEq` gains deterministic fields — the determinism double
run still compares equal.

## 4. Test-side residual census (`attach_residual_census`)

New helper in `tests/drt.rs`, run inside each `*_unrouted_probe_*`
leg after `attach_crosstab_lines`. For every probe pin whose
`cause == RootCause::NegAttachStub` (~540–549 classification),
join three sources already in scope:

- `rep.nets[i].pins[pi]` → `(net, pin)` → `PinId` (the census
  join key, `db.pin_nets` single-valued);
- `leg.attach.pins[pin]` → `AttachPinRecord` (last-attempt
  outcome/skips/offers/blockers);
- `leg.attach.blockers[pin]` → `BTreeSet<u32>` foreign `Net`
  owners on wall-capable offer nodes (last attempt);
- `leg.route.blocker_ext` → per-window owner records
  (`net.0`, `attach_src`, `wave_src`, `outcome`) +
  `surviving_walls` `WallClass`.

Per-pin record (computed, printed, asserted):

- `skip_dom`: argmax over `skips.counts()` — fixed field order
  is the tie-break (first maximum wins). Defined only for
  `Refused`; all 458 residual pins are `Empty` so it always
  exists. Ties are real (e.g. `not_in_tree` vs
  `foreign_gate_off` per-candidate), the fixed order makes the
  choice deterministic and documented.
- `offer_cls`: `offer_dominant_class(rec)` — expose it `pub`
  in `probe.rs` (one-word change) rather than duplicating the
  six-class precedence; the existing aggregate keeps calling
  the same function.
- `ext_hit`: `blockers[pin] ∩ ⋃_windows {o.net.0 :
  o.attach_src || o.wave_src}` — the attach+wave re-queue
  universes (post-retain committed owners). Split recorded:
  `ext_attach` (owner had `attach_src` in ≥1 window),
  `ext_wave` (`wave_src` only), and per-intersecting-owner
  episode outcome collapsed as `ext_moved` (any membership
  `Moved`) > `ext_recommitted` > `ext_failed` precedence.
- `wall_cls`: `blockers[pin] ∩ surviving_walls.keys()` →
  `WallClass` multiset (`ExtMoved`/`ExtRecommitted`/`ExtFailed`/
  `WindowNew`/`WindowRecommit`/`Standing`) — the "is the wall
  still standing" read for owners that survived to the final
  iteration's wave-death census.
- `class`: §5 rule.

## 5. Classification rule (stated before any fix)

Precedence order — **first match wins**:

1. **`migrant`** — `first_attach_iter > first_fired_iter`
   **and** `n_pre_attach_fail > 0`, where `first_fired_iter =
   blocker_ext.windows[0].fired_iter` (8 on s4; `None` →
   migrant impossible). The pin wave-died at least once while
   attach-invisible and only reached extraction in the
   post-window regime — it exists as `neg_attach_stub` because
   the extension windows extended the run past its wave-death
   iterations and moved walls. Operational, not causal: the
   window is the only mechanism that extends `cap`, so
   "post-window first visibility + prior wave death" is the
   sharpest observable proxy for "became attach-visible because
   a window moved its wave wall".
2. **`structural`** — not migrant, and either
   `skip_dom ∉ {not_in_tree, foreign_gate_off}` (tried-set,
   immovable, mask/geometry exhaustion, empty windows — no
   negotiation mechanism reaches it), or `offer_cls ∈
   {immovable, none, no_offers, clean_tree}` (no movable wall
   and no clean off-tree offer to grow toward; `clean_tree`
   with `Empty` refusal is tried/reject exhaustion), or
   `outcome == RejectExhausted`.
3. **`retryable`** — remainder: `skip_dom ∈ {not_in_tree,
   foreign_gate_off}` with `offer_clean_miss > 0` (clean
   offers on nodes the wave never grew to — ordering/tree
   extension could serve them) or `offer_foreign > 0` with
   `blk_net > 0` (in-tree foreign walls, rip-up-movable in
   principle).

Sub-axes recorded for the Phase-B gate (not separate classes):
`skip_dom`, `offer_cls`, `ext_hit`/`ext_moved`, `wall_cls`,
`n_prov`, `n_clean`, `first_attach_iter`.

## 6. Phase-B candidate mechanisms (shapes bounded here; gate in `decision.md`)

All displacer-gated (`BothParties` byte-identical by
construction, the ext-window precedent), all observational
records stay write-only:

- **B1 — bounded post-wave tree extension to clean-miss attach
  nodes** (the `drt-neg-attach-stub` model §6.2 deferred
  candidate, now earned-or-not by data): after the wave loop,
  before extraction, for each connected pin with
  `offer_clean_miss > 0` and `offer_clean_tree == 0`, run a
  bounded best-first extension from `tree_nodes`/`in_tree` over
  `adj` edges priced by the attempt's `edge_cost` (same
  `prov_enabled`/`res_hist`/`wave_steer` gate), targets = that
  pin's clean-miss attach nodes in `topo.attach[pi]` order,
  pins processed in `pin_nodes` order, **one shared budget of
  `g.nodes.len()` pops per attempt** (the `backtrack` guard
  precedent — graph-bounded, no arbitrary constant). Reached
  nodes join `in_tree`/`tree_nodes`/`used_edges` so
  `try_pin_paint` finds a `Clean` candidate in-tree and the
  pin attaches clean instead of refusing/provisional. This is
  the mechanism the `RelativeMin` surcharge starves: uniform
  rounds price at zero so distant clean offers lose to nearer
  foreign-walled ones; the wave already *connected* every
  pin, so nothing re-opens their targets.
- **B2 — extension-input widening for a named subclass**: only
  if Phase A shows retryable pins whose `blockers[pin]` never
  intersected any window universe (`ext_hit == false`) — walls
  that never got a rip-up chance. Shape: union the named
  subclass's blocker owners into the existing attach-side `ext`
  input (e.g. blockers of pins whose last outcome was
  provisional-`Attached` rather than `Refused`), still bounded
  by `ATTACH_EXT_MAX_WINDOWS = 3` — input widening, **not** a
  4th window (w4 measured and reverted that).
- **B3 — deferred attach retry for a named skip class**: only
  if Phase A shows `foreign_gate_off` dominance on pins with
  prov-capable trajectories (`n_prov > 0` or soft-iter
  refusals). Shape: one deferred soft attach pass over the
  named subclass after the hard iter's `stub_blocked`
  decision, same `prov_enabled` pool semantics. No further
  shape is pre-committed — Phase A must name the class.

Exactly one of B1/B2/B3 may ship, chosen by `decision.md`;
otherwise the ticket lands measurement-only with the named
residual (the `drt-blocker-ext-w4` precedent).

## 7. Invariants

- Phase A: `route_digest`, DEF bytes, `unrouted` totals, every
  pinned literal — byte-identical. Proof = the four probe legs
  reproduce pinned literals with zero diffs except the new
  `AR|` lines.
- Phase B: `BothParties` legs (`picorv32` steered default,
  `gcd` default) byte-identical; unrouted nets non-increasing
  on every measured posture; `neg_wave*` classes may shrink or
  grow but total unrouted nets must not increase.
- Census correctness: `AR|` aggregates must sum to the
  `neg_attach_stub` pin count; `census_missing == 0`; every
  `AR|` record's `rec.hard == true`.
