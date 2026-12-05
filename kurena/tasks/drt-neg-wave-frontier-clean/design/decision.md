# drt-neg-wave-frontier-clean — Phase B decision gate

Phase A produces numbers; this document pre-registers how they
map to a branch **before** the measurement legs run, so the
decision is a rule application, not a post-hoc
rationalization. "Named residual" and "census correction
only" are first-class outcomes (acceptance).

## The axes Phase A measures

1. **Death outcomes** (`WD|` / `IterStat.wave`): counts of
   `Exhausted` vs `BacktrackOverflow` wave deaths per
   iteration and overall. `Exhausted` ≈ all deaths confirms
   "PQ drained, no target" — budget/cap/round-limit excluded
   by construction and by counter.
2. **Partition sizes**: `reached_nodes` / `seen_nodes` /
   `unreached_seen` / `boundary_nodes` per death — proves
   `U ≠ ∅` (a real unreached pocket exists behind the wave
   frontier) vs `U = ∅` (wave reached everything yet missed
   attach nodes → member-CSR anomaly).
3. **Per-pin reachability** (`WX|` re-bucketed): the 288-pin
   `frontier_clean` population must land in `pocket_clean`
   with `attach_frontier == 0`, `wall_hops ≥ 2`,
   `attach_reached == 0`; `frontier_clean` (redefined)
   collapses to its anomaly residue; `reached_attach` stays 0.
4. **`wall_hops` distribution** on `pocket_clean` pins — how
   far upstream the wall sits (2, 3, …). A wall at `wall_hops
   == 2` is one intermediate node away; large values mean
   deep pockets.
5. **Pocket walls** (`PocketWall.wall` kinds + owner
   `NetId`s): what actually blocks each pocket — `Obs` /
   `ObsPin` (immovable), `Pin` (fixed premark), or `Net`
   (committed route — rip-up candidate). Join against the
   existing ext/attach owner universe: are these walls
   already named by `blockers`/attach census on *other*
   pins/nets, or genuinely unattributed?

## Decision rule

Apply in order; first matching branch wins. Record numbers +
branch in `docs/results.md`.

### C0 — anomaly stop *(investigate, do not ship a fix)*

**Trigger** (any): `backtrack > 0`; `reached_attach` pins > 0;
`unreached_seen == 0` on deaths with `NoPath` pins;
`frontier_clean`-bucket (redefined) pins > 0 (by construction
these have `wall_hops == 1` — nonzero count is itself the
anomaly); `attach_frontier > 0 && arcs_blocked == 0`
violations; `reached ⇏ seen` violations.

**Meaning**: the partition model is wrong somewhere —
member-pin CSR, `edge_cost` direction asymmetry, stamp
aliasing, or the backtrack guard actually firing. These are
bugs, not attribution gaps. **Shape**: stop Phase B; document
the anomaly with per-pin records; the fix (if any) is a
separate bounded ticket. C1 census fields still ship (they
are what surfaced the anomaly).

### C1 — census correction *(default ship)*

**Trigger**: the mechanism confirms as pocket-interior —
`Exhausted` ≈ all deaths, `pocket_clean` absorbs the
288-pin population with `wall_hops ≥ 2`, `frontier_clean`
residue ≈ 0, `reached_attach == 0`, `backtrack == 0`.

**Shape**: Phase-A records + 8-bucket census only. No routing
change; `route_digest`/DEF xxh3/`unrouted` totals byte-identical
to baseline (the strongest possible non-regression). This is
the acceptance's "postmortem miscount → census corrected +
`WX|` before/after buckets" branch: the corrected census
shows the wave died on **upstream pocket walls**, not on the
pins' own frontier arcs.

### C2 — pocket-wall rip-up attribution *(conditional)*

**Trigger** (ALL required):
- C1's mechanism confirmed.
- `PocketWall` census shows a **non-trivial unattributed
  `Net`-owner population**: kind-2 (`Net`) pocket walls whose
  owner `NetId`s are **not** already in the run's ext/attach
  owner universe (the `blocker_ext` window inputs +
  `AttachCensus.blockers` sets the census already joins).
  Threshold: the unattributed kind-2 pocket-wall owners must
  cover a measurable share of `pocket_clean` pins — e.g.
  ≥10% of pocket-clean pins' primary pocket wall is an
  unattributed `Net` owner. If walls are `Obs`/`ObsPin`/
  `Pin`-dominant or ~fully overlapped with existing ext
  inputs, the walls are either immovable or already
  negotiated → fall through to C3.
- A bounded shape exists (below).

**Shape**: extend the wave-side ext union — today
`route_prepared` (~8530) unions kind-2 `WaveBlocker.owner`s
from `unrouted[*].blockers`; C2 additionally unions kind-2
owners from `unrouted[*].wave_death.pocket_walls[*].wall`
(dedup via the same `BTreeSet`, same `ext.retain(routes[i]
.is_some())`, same `ATTACH_EXT_MAX_WINDOWS` cap, same
`displacer` gate — `BothParties` untouched). `ExtFire.wave`
already records the wave-side set; `attach_src`/`wave_src`
flags keep their meaning (a pocket-wall owner is `wave_src`).
Optionally record a `pocket_src` flag on `ExtOwnerOutcome`
for census continuity — decide at implement; keep it
additive and deterministic.

**Bounded**: one extra owner set per hard iteration, same
window size, same iteration cap (`max_iters +
ATTACH_EXT_MAX_WINDOWS·(ATTACH_EXT_SOFT_ITERS+1)`); no new
mechanism, no unbounded rip-up.

**Kill conditions** (any ⇒ revert C2, keep C1, C3 residual):
- picorv32 s4 unrouted nets **increase** above 790, or
  `pocket_clean`/`neg_wave` recounts regress on any measured
  posture.
- gcd s4 or either default posture regresses (unrouted nets,
  class counts, or literals move without justification).
- `BothParties` output moves at all (the displacer gate must
  make C2 unreachable there — a move means the gate leaked).
- Determinism fails (two post-change runs diverge).
- DRC/antenna findings increase vs same-posture pre DEF
  beyond disclosed same-rule instance growth on legitimately
  changed routes.

### C3 — named residual

**Trigger** (any): C0 anomaly unresolved within ticket scope;
C2 trigger unmet (walls immovable or already covered); or C2
shipped and failed a kill condition.

**Shape**: no routing change beyond C1. `docs/results.md`
names the mechanism with the Phase-A numbers — "wave deaths
on picorv32 s4 are `Exhausted` PQ drains whose true frontier
is the `R→U` pocket boundary `wall_hops ≥ 2` arcs upstream of
each failed pin's attach set; the 1-hop attach-centric
postmortem cannot see it; pocket walls are `<kind/owner
overlap>`" — and `docs/status.md` E6 records the residual.

## What Phase B may never do

- Read Phase-A records (`wave_death`, `last_round`, the new
  `WavePinDiag` fields, `IterStat.wave`, `pocket_walls`) from
  any routing decision **in Phase A**. C2 is the sole
  exception and consumes them only as *rip-up input* on the
  existing displacer-gated ext path — the same way
  `unrouted.blockers` already feeds it — never as prices,
  orderings, or wave guidance.
- Fire on `BothParties` — the `displacer` gate stays.
- Grow the window or iteration cap — `ATTACH_EXT_MAX_WINDOWS`
  stays 3 (w4 measured and reverted 4).
- Increase unrouted nets on any measured posture.
- Reclassify buckets test-side only while leaving the
  router-side records inconsistent — the census and the
  records must tell the same story (the structural
  invariants in `tests.md` enforce it).
