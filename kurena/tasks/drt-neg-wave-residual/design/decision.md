# drt-neg-wave-residual — Phase B decision gate

Phase A produces numbers; this document pre-registers how they
map to a Phase-B branch **before** the measurement runs, so the
decision is a rule application, not a post-hoc rationalization.
"Named residual" is a first-class outcome (acceptance).

## The axes Phase A measures

1. **Ext-owner outcomes** (`blocker_ext.owners`): counts of
   `Moved` / `Recommitted` / `FailedReroute`, pin-weighted by
   how many surviving `neg_wave` records name each class, and
   `commit_iter` spread (did movers need the whole window?).
2. **Surviving-wall classes** (`blocker_ext.surviving_walls`):
   kind-2 owners still walling final `unrouted` records,
   partitioned `ExtMoved / ExtRecommitted / ExtFailed /
   WindowNew / WindowRecommit / Standing` — overall and
   restricted to owners named by paired `neg_wave` pins'
   `wave_evidence` (the actionable subset).
3. **Unpaired-gap decomposition**: the 637 unpaired nets split
   `nopath0 / all-unattributed / partial`, and per-pin
   `wave_pins` buckets × probe cause — especially how many
   `neg_wave` pins are `AttachUnseen` / `NoFrontierArc` /
   `FrontierClean` / `BlockedNoHit`.
4. **Migration check**: `neg_attach_stub` (626 pins) offer-
   class crosstab (existing `offer-blk` lines) joined against
   whether their blocker owners moved — does the attach-stage
   residual share the wave walls' fate?

## Decision rule

Apply in order; first matching branch wins. Record the
numbers and the branch taken in `docs/results.md`.

### B1 — second extension window *(only if walls churn)*

**Trigger**: surviving `neg_wave` walls are dominated by
`ExtMoved` + `WindowNew` (walls that *did* change during the
window) AND `ExtRecommitted` is a minority — i.e. rip-up
works, the window is just too short / fires too late. Also
requires `FailedReroute` not dominant (owners must be able to
re-route at all).

**Shape**: `attach_ext_done: bool` → window counter
(`ext_windows < 2`); on each window's final hard iteration,
recompute the same ext union from the *new* `unrouted`
records (attach census is per-iteration already; wave side
reads the fresh `u.blockers`) and fire again if non-empty —
`cap += ATTACH_EXT_SOFT_ITERS + 1` per window. Same displacer
gate, same `BTreeSet` discipline. Bounded: ≤ 2 windows →
`iterations ≤ max_iters + 8`.

**Kill condition**: if `ExtRecommitted` dominates surviving
walls, owners re-choose identical routes — a second identical
window re-queues the same walls into the same outcome.
Documented non-starter, no code.

### B2 — rip-up ordering among ext-input owners

**Trigger**: `ExtRecommitted` dominates surviving `neg_wave`
walls (walls stand *despite* being ripped — they re-win the
same resources) AND `ExtMoved`/`WindowNew` are non-trivial —
i.e. rip-up reaches the walls but commit order decides who
re-claims space. The window's `bad` is `BTreeSet` join-order —
arbitrary w.r.t. negotiation.

**Shape**: retain the ext set for the window's duration and
order each window iteration's `bad` deterministically —
either ext-owners-first (owners re-claim before victims
search → victims route around them) or victims-first (failed
nets claim first → owners must move aside). Exactly one
ordering rule, fixed; the alternative is the control. Bounded:
same window size, one extra `BTreeSet` retained, ordering is
a sort key — no new mechanism. Displacer-gated by
construction (window exists only post-ext).

**Honest uncertainty**: which direction helps is not decidable
from Phase-A records alone — `commit_iter` + moved/recommit
split narrows it but the fix is a bounded experiment measured
on picorv32 s4. If neither ordering reduces `neg_wave` without
regressing unrouted nets, fall through to B4.

### B3 — attach-stage coverage for `neg_attach_stub`

**Trigger**: the migration census shows `neg_attach_stub`
pins (626) whose attach-census blocker owners *did* move
(`ExtMoved`/`WindowNew`) yet the pins still refuse — i.e. the
wall moved but the attach offer still fails, pointing at the
attach evaluation itself (offer classes `foreign` /
`clean_miss` / `prov_*` from the existing crosstab) rather
than rip-up coverage. If their owners mostly `ExtRecommit`,
the wall problem is B1/B2's, not attach-stage's.

**Shape**: depends on the dominant offer class — candidates
bounded to the attach path only: e.g. attach-blocker census
scope already covers `OFFER_FOREIGN` nodes; a fix might extend
the ext union to offer classes currently excluded, or adjust
`attach_block_price` for the dominant class. **No fix is
pre-designed** — Phase A must name the class first; if the
dominant class is `prov_*`/`clean_miss` (not wall-rip-up at
all), this branch collapses to B4 for that population.

### B4 — named residual

**Trigger** (any of):
- `ExtRecommitted`/`Standing` dominate surviving `neg_wave`
  walls *and* unpaired `neg_wave` pins are dominated by
  `AttachUnseen`/`NoFrontierArc`/`FrontierClean` — walls are
  stable attractors and the unattributed pins have no
  postmortem-visible wall at all (structural: the 1-hop
  attribution horizon cannot see them).
- Every bounded branch above fails its measurement gate
  (unrouted nets increase, or `neg_wave` does not fall).
- Phase A shows the residual is already minimal: e.g. most
  surviving `neg_wave` pins are `BlockedNoHit`/`AttachUnseen`
  anomalies or geom-floor-adjacent, leaving no rip-up lever.

**Shape**: no code change beyond Phase A. `docs/results.md`
names the mechanism with the Phase-A numbers; `docs/status.md`
E6 row records the residual; the ticket concludes.

## What Phase B may never do

- Read Phase-A records (`wave_pins`, `blocker_ext`,
  `last_commit`, `pre_hash`) from any routing decision —
  they are attribution-path only. A Phase-B fix consumes the
  *conclusions*, implemented as ordinary routing logic.
- Fire on `BothParties` postures without a separate
  justification — the displacer gate stays (the prior
  ticket's argument: a cleanly-committed wave blocker is
  immortal under `BothParties`' `prov`-driven `bad`).
- Grow the window unboundedly — B1 caps at 2 windows; B2
  keeps window size fixed.
- Increase unrouted nets on any measured posture — hard
  constraint from the spec; a fix that trades `neg_wave`
  pins for unrouted nets is a regression, not a win.
