# drt-neg-attach-residual — Tests

## Phase A invariants (must hold on every leg, asserted in `AR|` census)

- `AR| census-missing == 0` — every `neg_attach_stub` probe pin
  found its `AttachPinRecord` (the `attach_crosstab_lines`
  precedent).
- `AR| pins == xt.cells[("neg_attach_stub","empty")]` on legs
  where that cell is nonzero — the census covers exactly the
  residual population.
- Every residual record: `rec.hard == true`,
  `matches!(rec.outcome, Refused(_))`, `rec.iter` = final iter.
- `skip_dom` is `Some` for every record (all `Empty` refusals
  carry a nonempty-enough histogram — assert at least one
  `counts()` entry > 0).
- New-field invariants (model.md §3): `first_attach_iter == 0`
  iff no `Attached`/`Refused` outcome ever folded;
  `0 < first_attach_iter <= rec.iter` when set;
  `n_pre_attach_fail <= n_notatt`.
- Classification is total: `retryable + structural + migrant
  == AR| pins`, each ≥ 0; `migrant == 0` whenever
  `blocker_ext.is_none()` or `windows.is_empty()`.
- Determinism of the census itself: `AR|` aggregates are pure
  functions of `(rep, leg.attach, leg.route.blocker_ext)` —
  the `route_fresh` double run must produce identical `AR|`
  lines.

## Phase A non-regression (the output-invariance proof)

On all four probe legs, every line that existed before this
ticket must be **byte-identical** to the Step-0 baseline:
`route_digest`, unrouted/net/pin counts, all `xt.cells`,
`refusal_skips`, `refusal_pin_skips`, `offer_dominant`,
`offer_node_counts`, `offer_blk`, `traj`, `wb|`/`wx|`/`we|`/
`wd|`/`wp|` lines, DEF xxh3 literals. Only `AR|` lines are new.
Asserted by keeping every existing `assert_eq!` untouched —
any Phase-A leak onto the routing path turns the suite red
without a single new assert.

## Re-pin rules (Phase B only)

If a mechanism ships:

- Re-pin `unrouted`/cells/skips/offer/blk/traj/wall literals
  on the **displacer** legs (picorv32 s4, gcd s4) to the
  post-fix measured values; each re-pin commit message names
  the mechanism and the prove-red evidence.
- `BothParties` legs keep **every** pre-existing literal —
  the `displacer` gate must hold byte-identical; a moved
  `BothParties` literal is a gate violation, not a re-pin.
- New literals must come from a committed green run's `.log`
  extract, never hand-transcribed (AGENTS §7.1/7.2).
- `unrouted` net count must be **non-increasing** on every
  measured posture vs its Step-0 baseline; an increase is a
  kill condition (decision.md), not a re-pin.

## Suite gates

- `cargo test --workspace --profile verify` green.
- `cargo clippy --workspace --all-targets -- -D warnings`
  green.
- The four `#[ignore]`d probe legs are run explicitly (they
  are the measurement, not part of `verify`).

## Prove-red

- Phase A: neuter `first_attach_iter`/`n_pre_attach_fail`
  (e.g. skip the fold updates) → `AR| class`/`migrant` lines
  shift while all route literals hold → proves the new
  records carry the attribution.
- Phase B: disable the mechanism → all post-fix digests
  revert to Step-2 values → proves the fix caused the move;
  restore and re-verify.

## Determinism

- `route_fresh` double-run already asserts in-process
  determinism; Phase B additionally requires **two
  separate-process** invocations of each changed posture with
  identical `route_digest` (the ticket's determinism bar,
  matching the w3/w4 precedent).
