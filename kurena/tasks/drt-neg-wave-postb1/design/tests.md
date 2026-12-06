# drt-neg-wave-postb1 — Tests

## Phase A invariants (must hold on every leg, asserted in `NW|` census)

- `NW| missing == 0` — every `neg_wave*` probe pin found its
  `AttachPinRecord` (the `attach_crosstab_lines` precedent);
  `NW| diag_missing == 0` — every pin found its `WavePinDiag`
  (by `d.pin == pp.pin`); `NW| death_none == 0` — every pin's
  net carries `wave_death`.
- `NW| pins ==` the summed `neg_wave` +
  `neg_wave_obs_frontier` + `neg_wave_unattributed` class
  counts on every leg.
- Every `neg_wave*` pin: `rec.hard == true`,
  `rec.outcome == NotAttempted(PreAttachFailure)`,
  `rec.iter == r.iterations` — the pinned crosstab cells
  (`("neg_wave*", "not_attempted_pre_attach")`) already
  assert the outcome names; the census asserts the record
  fields agree.
- `u.wave_death.is_some() == !u.wave_pins.is_empty()` per
  net (the `WX|` invariant, re-checked through the join);
  `diag.pocket != u32::MAX` ⇒
  `pocket_walls[component == diag.pocket]` resolves (index
  by `component` id, not vec position).
- Kind-2 wall owners are committed at exit: `owner.0 ∈
  r.nets[].net.0` — an uncommitted kind-2 owner is a
  census anomaly (it holds no marks and cannot wall).
- `r.iterations <= 64` wherever the census runs (the
  bitmask width guard — fails loudly instead of truncating).
- Bitmask consistency: `attempt_iters` has bit `rec.iter -
  1` set (the final attempt folded); `pre_attach_fail_iters`
  bit `rec.iter - 1` set iff the final outcome was
  `PreAttachFailure` (always true for `neg_wave*` pins);
  `pre_attach_fail_iters ⊆ attempt_iters` bitwise.
- Classification is total: `ripupable + window_exhausted +
  pocket_geometric + unattributed == NW| pins`, each ≥ 0.
  (`NW|` runs on the s4 legs only — `BothParties` postures
  never reach the ext gate, so the wave-side census
  convention keeps them out; their non-regression is the
  pinned-literal proof below.)
- Determinism of the census itself: `NW|` aggregates are
  pure functions of `(rep, leg.route, leg.attach)` — the
  `route_fresh` double run's `AttachCensus` equality (now
  including the bitmask fields) plus identical route
  digests cover it.

## Phase A non-regression (the output-invariance proof)

On all four probe legs, every line that existed before this
ticket must be **byte-identical** to the Step-0 baseline:
`route_digest`, unrouted/net/pin counts, all `xt.cells`,
`refusal_skips`, `refusal_pin_skips`, `offer_dominant`,
`offer_node_counts`, `offer_blk`, `traj`, `wb|`/`wx|`/`we|`/
`wd|`/`wi|`/`wp|`/`ar|` lines, DEF xxh3 literals. The s4
legs gain `NW|` lines; the default legs gain **no** new
lines at all. Asserted by keeping every existing
`assert_eq!` untouched — any Phase-A leak onto the routing
path turns the suite red without a single new assert.

## Re-pin rules (Phase B only)

If a mechanism ships:

- Re-pin `unrouted`/cells/skips/offer/blk/traj/wall/`wb|`/
  `wx|`/`we|`/`wd|`/`ar|` literals on the **displacer** legs
  (picorv32 s4, gcd s4) to the post-fix measured values;
  each re-pin commit message names the mechanism and the
  prove-red evidence.
- `BothParties` legs keep **every** pre-existing literal —
  the `displacer` gate must hold byte-identical; a moved
  `BothParties` literal is a gate violation, not a re-pin.
- New `NW|` aggregate literals (class split, w4 census) are
  pinned the same way — from a committed green run's `.log`
  extract, never hand-transcribed (AGENTS §7.1/7.2).
- `unrouted` net count must be **non-increasing** on every
  measured posture vs its Step-0 baseline; an increase is a
  kill condition (decision.md), not a re-pin.
- For D2 specifically: if K-gate says revert, the tree is
  byte-identical to v0.18.16 — **no re-pin at all**; the
  revert leg reproducing the Phase-A literals is the proof.

## Suite gates

- `cargo test --workspace --profile verify` green.
- `cargo clippy --workspace --all-targets -- -D warnings`
  green.
- The four `#[ignore]`d probe legs are run explicitly (they
  are the measurement, not part of `verify`).

## Prove-red

- Phase A: neuter `attempt_iters`/`pre_attach_fail_iters`
  (e.g. skip the fold updates) → `NW| att`/`class`/
  `died_win` lines shift while all route literals hold →
  proves the new records carry the attribution.
- Phase B: disable the mechanism → all post-fix digests
  revert to Step-2 values → proves the fix caused the move;
  restore and re-verify.

## Determinism

- `route_fresh` double-run already asserts in-process
  determinism (including `AttachCensus` equality — the new
  bitmask fields ride it); Phase B additionally requires
  **two separate-process** invocations of each changed
  posture with identical `route_digest` (the ticket's
  determinism bar, matching the w3/w4/B1 precedent).
