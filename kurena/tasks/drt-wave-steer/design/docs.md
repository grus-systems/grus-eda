# docs — record spec for the implementation

Written pre-implementation; every edit below is conditional on the
measurement outcome (`decision.md`) — the "what to write" depends
on which posture the card picks. Nothing here lands before Step-5.

## `docs/results.md` — new dated entry

Append a `drt-wave-steer` entry recording, honestly:

- **Mechanism**: attach-offer price table per attempt →
  `attach_w` per-round surcharge in `extend_once`'s relaxation →
  wave picks `argmin(path + attach price)`; `ATTACH_BLOCK_PRICE`
  last-resort semantics; probe mirrors the flag.
- **Cost model**: the §3.2 formula verbatim, gates
  (`prov_enabled`/`res_active`), named approximations
  (`tried_*`-blind, pooled-vs-per-node, scalar-min vs clean-first
  under res-hist opt-in, `min` aggregate over member pins).
- **Measurement tables** per design: unrouted census before/after,
  `route_ms` ratio, `iter_prov`/`iter_progress` tails, peak RSS,
  `drt: attach` steer counters, probe class-count deltas.
- **Posture outcome**: default-on / opt-in / unmerged — with the
  `decision.md` §1 criteria evaluated explicitly, numbers cited.
- **Negative result, if that's what happened**: route_ms blowup
  or zero census benefit → say so plainly with the numbers; the
  opt-in flag and design docs remain as the record of the attempt
  (spec: "negative result is valid").
- **Residuals**: picorv32 probe-leg runtime, `ATTACH_BLOCK_PRICE`
  sweep status, res_hist×steer interaction caveat (scalar-min vs
  clean-first divergence under opt-in res-hist — `model.md` §4),
  any new probe residual classes named not smoothed.

## `docs/e6-drt.md` §7

- **Search paragraph** (~L546–568): add the attach-steering
  sentence — the wave's edge relaxation gains `attach_w[to]`, the
  per-round min-offer surcharge over unconnected attachable
  member pins; first-target-pop now means cheapest *path+attach*,
  not cheapest path. Note `hop`/found/backtrack/absorb unchanged.
- **Constants table** (~L572–580): add `ATTACH_BLOCK_PRICE` row —
  "attach-entry surcharge when a node offers no admissible
  candidate (last-resort, never unreachable)". The existing note
  about Mechanism B reusing constants stays accurate; add that
  attach-offer scoring reuses the same formula.
- **Attach paragraph** (~L480–504): cross-reference — the wave
  now *prefers* attach nodes whose paint is cheap; `try_pin_paint`
  pooling unchanged.
- **Occupancy/`hit_verdict` sections**: no change — `attach_w` is
  post-`edge_cost`, census untouched.

## `docs/e6-negotiation.md` §3.4

The "deepest known limit" paragraph → landed-design note: name the
mechanism (per-attach-node entrance price in `extend_once`), the
cost model pointer (`model.md`), and the measured outcome
(default-on/opt-in/negative with numbers). If unmerged, mark it
"designed and measured — not landed" with the reason. §3.2/§3.3
text unchanged (Mechanism B interaction is descriptive, already
accurate).

## `docs/status.md`

Only if posture ships default-on or the ticket merges at all:
header "Last updated" line naming `drt-wave-steer` + posture +
one-line evidence pointer; `Previous:` chain carries the prior
entry verbatim. If the outcome is unmerged/opt-in-only, the header
either stays or gets a "measured, opt-in" clause — decide at
Step-5 with the numbers in hand.

## `tests/drt.rs` comments

Literal-carrying doc comments (`test_unrouted_probe_*`,
`test_maze_census*`) update **only if literals re-pin** — each
re-pin names its measurement run. If `wave_steer` stays opt-in,
the shipped-default literals never move and comments stay.

## Verify checklist before commit

- [ ] Every `docs.md` bullet verified against the actual file —
      cite line ranges in the commit message (the rev-1
      provisional-attach miss was an unverified checklist; do not
      repeat it).
- [ ] `docs/results.md` numbers transcribed from actual runs, not
      memory.
- [ ] No doc claims a measurement that didn't run.
