# drt-neg-attach-stub — Docs

## `docs/results.md` — appended entry (chronological, end of file)

Follow the `drt-unrouted-analysis-s4` entry shape:

- **Attribution section**: the offer-class split over the 941
  `neg_attach_stub` pins (clean_unreached vs foreign-only vs
  immovable-only vs none; in-tree vs not), `blk_net`/`blk_pin`
  distributions, outcome-trajectory histogram — per-pin/per-iteration
  numbers naming the dominant mechanism (the acceptance item).
- **Before/after class tables**: pins + distinct nets per
  `RootCause` class for all four postures — picorv32 s4
  (baseline 941/836 pins-nets, unrouted 1,452), picorv32
  steered-default (1,077 baseline), gcd s4 (35/31, unrouted 53),
  gcd default (40 baseline, unrouted 70).
- **Output-invariant record**: Phase A digest/xxh3 pins held
  (proof the census is observational); Phase B — s4
  `route_digest`/DEF sha256/xxh3 before→after, default postures
  byte-identical statement with the pins that prove it.
- **What was run**: exact commands, run counts, detached vs
  foreground, prove-red record, what was NOT run.

## `docs/e6-drt.md` §7 — mechanism paragraph

Short amendment in the maze-search section beside the
provisional-attach / wave-steering paragraphs:

- attach-collision blocker rip-up: commit probes split at the
  attach/edge boundary; foreign `Net` owners of attach-element
  collisions join `bad` each soft iteration — a `BothParties`
  no-op by construction, the `Displacer`-mode unfreezing of
  immortal blockers.
- census additions if Phase A lands: offer-class fields +
  outcome-trajectory counters on `AttachPinRecord`.
- `NetOutcome::Routed` probe-vec shape change if §6.1 lands.

## `docs/status.md` — E6 row

Update the E6 "Known gaps" negotiation residual numbers
(`neg_attach_stub` share) to the post-fix measured values; keep
the geometric-floor statement (posture-invariant, out of scope)
intact.

## Committed extracts (`.log` convention)

Raw `--nocapture` cargo-test output, named per existing
convention (confirm exact slug at implementation — candidates
`*.drt.neg-attach-stub.{s4,default}.log` / attribution vs
post-fix variants). Each committed extract corresponds to a
green-proof run; measure-run output stays in `runs/` scratch.
DEFs themselves stay uncommitted (>1 MB); sha256/xxh3 recorded in
results.md.
