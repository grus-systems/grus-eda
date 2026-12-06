# drt-neg-wave-postb1 — Model

## 1. Attempt anatomy (what a `neg_wave` pin's record spans)

A `neg_wave*` pin sits on a net whose **wave died** —
`extend_once` ended `Exhausted` (PQ drained, every `R→U`
boundary arc priced `None`) or `BacktrackOverflow` — so
`route_one_net` returned `Failed` before extraction and every
member pin folded `NotAttempted(PreAttachFailure)`. On the
final hard iteration (`rec.iter == r.iterations == 20`,
`rec.hard == true`) all 1,524 `neg_wave` + 79
`neg_wave_obs_frontier` + 17 `neg_wave_unattributed` pins on
picorv32 s4 carry exactly that outcome (pinned crosstab cells
`("neg_wave*", "not_attempted_pre_attach")` — the census
asserts it). Between rip-up iterations the pin's record
accumulates:

- **Trajectory counters** (`n_clean`/`n_prov`/`n_refused`/
  `n_notatt`): sum-merged across every attempt the net ran —
  including iters where the wave succeeded and the pin
  attached before the net failed elsewhere (migrant
  trajectories).
- **Last-attempt fields**: outcome + offer/blocker fields —
  all zero/`None`-equivalent on a wave death (no offer table
  is built when the wave fails before the post-wave fold).
- **Wave-death records** (net-level, final iter only):
  `u.wave_death` (`kind`, `R`/`seen`/`U` partition, per-pocket
  `PocketWall.wall`) + `u.wave_pins` (`WavePinDiag` per
  `NoPath` pin: `attach_*` counters, `arcs_*`, `attributed`,
  `wall_hops`, `pocket`) + `u.blockers` (`WaveBlocker` per
  `NoPath` pin when `paired`).
- **Extension episodes**: `RouteDb.blocker_ext` — per-window
  `ExtOwnerOutcome` (`attach_src`/`wave_src`/`pre_hash`/
  `commit_iter`/`outcome`) + `surviving_walls` `WallClass`.

## 2. What exists vs. what Phase A adds

| Spec record | Status |
|---|---|
| death class per pin | exists — `u.wave_death.kind` (`Exhausted`/`BacktrackOverflow`); **"budget" has no router death kind** — `extend_once` has no iteration budget; documented exclusion, `WD|` shows 439/439 `Exhausted` |
| `wall_hops` per pin | exists — `WavePinDiag.wall_hops` (+ `pocket` component id) |
| primary-wall owner kind per pin | partial — `pp.wave_evidence` (pin-adjacent, paired nets only) + `pocket_walls[pocket].wall` (component wall) both exist; the census joins both and picks `primary` |
| rip-up-universe membership per owner | exists as aggregates (`WB|`/`WE|`); per-pin owner-level join is new (test-side) |
| post-window attempt status | **missing** — no record says *which iterations* the pin's net attempted or wave-died; `rec.iter`/`n_pre_attach_fail` are scalars without timing. Needs the bitmask fields (§3) |
| residual classification | missing — new (§5) |
| w4-input census | missing — computable test-side by mirroring the router's ext computation at the final iter (§6) |

## 3. New `AttachPinRecord` fields (observational, output-invariant)

Two `u64` bitmasks on `AttachPinRecord`, set inside
`fold_attach_census` (`maze.rs` ~905) from `(outcome, iter)`
alone — no `AttachPinTally` or `route_one_net` change, so
nothing on the routing path can observe them:

- `attempt_iters: u64` — bit `iter - 1` set on **every** fold:
  the rip-up iterations the pin's net attempted (folds arrive
  in iter order; a net in `bad` folds once per iter, routed or
  failed). Bit `k` ⇔ the net attempted iter `k + 1`.
- `pre_attach_fail_iters: u64` — bit `iter - 1` set on
  `NotAttempted(PreAttachFailure)` folds only: the iters the
  attempt died before extraction (wave `NoPath`, empty region,
  seed failure). `NoAttachWindow` never sets it — a different
  absence, same rule as `n_pre_attach_fail`.

Width guard: `iter <= 64` sets the bit; `iter > 64` cannot be
represented (all shipped postures cap at `iterations ≤ 24` —
`max_iters 8 + MAX_WINDOWS·4`; the census asserts
`r.iterations <= 64` on covered legs so an over-wide posture
fails loudly instead of silently truncating).

`AttachPinRecord` stays `Copy` (+16 B/pin); `AttachCensus`
`PartialEq` gains deterministic fields — the `route_fresh`
double run still compares equal.

## 4. Test-side wave census (`wave_neg_census` → `NW|`)

New helper in `tests/drt.rs`, run inside the **two s4 probe
legs** after `wave_death_census` — the same call-site
convention as `WB|`/`WX|`/`WE|`/`WD|` (wave-side censuses
are displacer-context records; the default legs keep only
`AR|` and prove output-invariance through their pinned
literals). `blocker_ext` is `Some` iff ≥1 window fired
(`!ext_fires.is_empty()`), which holds on both s4 legs —
the census asserts it like `wave_residual_census`'s
`expect_ext`. For every
probe pin whose `cause ∈ {NegWave, NegWaveObsFrontier,
NegWaveUnattributed}` — the whole wave-death population, 1,620
pins on picorv32 s4 — join five sources already in scope:

- `pn.pins[j]` / `pp.pin` → `PinId`; `u = r.unrouted[i]` via
  `rep.nets.iter().zip(&r.unrouted)` (order mirrors, the
  `wave_blocker_census` precedent);
- `u.wave_pins` → `WavePinDiag` by `d.pin == pp.pin` (the
  `pin` field makes the join assertable — `diag_missing`
  counts diag-absent pins, expected 0);
- `pp.wave_evidence` → the pin's `WaveBlocker` (`Some` iff
  paired ∧ `NoPath`; `None` on unpaired nets — net-level
  evidence only, recorded as `paired=0`);
- `u.wave_death.pocket_walls[diag.pocket].wall` → the
  component-level `WaveBlocker` (`diag.pocket != u32::MAX`
  required; `pocket_walls` is component-ordered, index by
  `component` id not vec position — assert the lookup);
- `leg.attach.pins[pp.pin]` → `AttachPinRecord` (`missing`
  counts record-absent pins, expected 0 — the `AR|`
  precedent); `leg.attach.blockers` /
  `leg.route.blocker_ext` → the rip-up universes.

Per-pin record (computed, printed as one `NW| pin` line,
asserted):

- `net`, `pin` labels; `cause` name; `paired` flag.
- `death`: `u.wave_death.kind` → `exhausted` /
  `backtrack` / `none` (`wave_death == None` on a `neg_wave*`
  pin is a census anomaly — counted in `missing_viol`).
- `bucket`: `wave_pin_bucket(diag)` name (the `WX|` 8-bucket
  taxonomy — self-consistency cross-check vs `cause_buckets`).
- `hops`: `diag.wall_hops` (`u32::MAX` → `none`), `pocket` id.
- `pinwall`: `pp.wave_evidence` → `k{kind}` + owner name or
  `-`; `pocketwall`: `PocketWall.wall` → same shape.
- `primary`: `pinwall` when `Some`, else `pocketwall` — the
  pin-adjacent record is the pin's own evidence; the pocket
  wall is the fallback the pin-centric scan could not name.
  Both are always recorded; classification (§5) reads the
  **union** of wall records, not just `primary`.
- `ext`: per wall owner (dedup by `NetId.0`), universe tags —
  `hitA`/`hitW` (`attach_src`/`wave_src` in ≥1 fired window),
  collapsed episode outcome `m`/`r`/`f` (`Moved` >
  `Recommitted` > `FailedReroute`, the `AR|` precedence);
  `surv:<WallClass>` for `surviving_walls` members;
  `att` for `U_att`-only members (in the attach blocker
  pool, never rip-up'd); `none` for uncovered. Pin-level tag
  = the "most covered" owner status (`hit*` > `surv:*` >
  `att` > `none`), full multiset in the aggregate
  histograms.
- `att`: attempt status vs the **last fired window**
  (`ext.windows.last()` → `fired_iter F`, granted iters
  `F+1..=F+soft_iters+1`; always present on the s4 legs):
  - `in_win` — `attempt_iters` has a bit in the window's
    granted range (the net attempted during the window);
  - `post_win` — `attempt_iters` has a bit beyond the
    window's last granted iter (post-window regime — empty
    under both `= 3` and `= 4`: under `= 4` the last window
    fires at iter 20 and its granted range `21..=24` covers
    every remaining iteration, so nothing lies beyond it;
    the window-4 regime instead shows up in `in_win`/
    `died_win`);
  - `died_win` — `pre_attach_fail_iters` has a bit in the
    granted range (the wave kept dying while the window's
    soft iters ran — the sharpest "window had its chance"
    evidence; under `= 4` this is also where post-window-3
    deaths land, since window 4's granted range is the tail
    of the run);
  - `died_post` — `pre_attach_fail_iters` bit beyond the
    window (empty under both `= 3` and `= 4` for the same
    reason as `post_win` — the last window's granted range
    always reaches the final iteration on these postures).
- `class`: §5 rule.

Aggregates (`NW|` lines, asserted totals):

- `NW| pins={} missing={} diag_missing={} death_none={}` —
  census coverage; `pins ==` the three `neg_wave*` class
  counts summed.
- `NW| death exhausted={} backtrack={} none={}`.
- `NW| pinwall k0={} k1={} k2={} k3={} none={} unpaired={}`
  and `NW| pocketwall k0=…k3={} none={}` — wall-kind
  histograms over the two wall reads.
- `NW| ext hit={} attach={} wave={} surv={} att_only={} miss={}`
  — pin-level universe coverage (a pin counts in every
  category it touches; `miss` = no wall owner in any
  universe).
- `NW| walls <WallClass multiset>` — `surviving_walls`
  classes over wall owners (the `WE| walls` precedent).
- `NW| att in_win={} post_win={} died_win={} died_post={} winless={}`
  — attempt-status histogram.
- `NW| class ripupable={} window_exhausted={} pocket_geometric={} unattributed={}`
  — total by construction; per-cause split lines
  (`NW| class neg_wave ripupable=…` etc.).
- Sub-axes for the decision gate:
  - `NW| ripup src pinwall={} pocketwall={} both={}` — which
    wall read supplied the uncovered kind-2 owner;
  - `NW| wex cov ext={} surv={} att_only={} multi={}` —
    `window_exhausted` pins by coverage source, single
    label by precedence `ext > surv > att_only` (ext =
    ≥1 kind-2 owner was fired-window input; surv =
    surviving-wall member, no ext owner; att_only = only
    in the attach blocker pool, never rip-up'd); `multi`
    is an overlapping count — pins whose kind-2 owners
    span ≥2 distinct universes;
  - `NW| wex w4cov={} w4uncov={}` — `window_exhausted` pins
    with ≥1 wall owner inside the §6 w4-input set (the
    population a 4th window could actually reach) vs not.
- `NW| w4 attach={} wave={} owners={}` — §6.

## 5. Classification rule (stated before any fix)

Per pin, the **wall-evidence set** `W` =
`{pinwall if Some} ∪ {pocketwall if Some}` (both `WaveBlocker`
records; dedup not needed — classification reads presence).
For each `w ∈ W` with `w.owner = Some(net)`, universe
membership is checked against three sets:

- `U_ext` = `⋃ windows.owners` with `attach_src || wave_src`
  (the actually re-queued set, with collapsed outcome);
- `U_surv` = `surviving_walls.keys()` (final-iter kind-2
  owners classified against the episode);
- `U_att` = `attach_universe` = `⋃ census.blockers.values()`
  (the attach-side blocker pool — spec's "attach blockers"
  universe).

"Covered" = owner ∈ `U_ext ∪ U_surv ∪ U_att`; "uncovered" =
outside all three. `U_att` is the spec's "attach blockers"
universe realized as the whole `AttachCensus.blockers` pool
— broader than what windows actually sample (refused pins at
fire iters only), which is why `att_only` is its own
sub-axis: pool-named but never rip-up'd. Kind semantics
follow the router: **kind-2 (`Net`) is the only rip-up-movable
wall** — kinds 0 (`Obs`), 1 (`ObsPin`), 3 (`Pin`) are
immovable (fixed cell blockages / pin premiffs; the ext
gate's own comment: "a fixed premark cannot be ripped — the
port cannot move"). The spec's "`Net`/`Pin` owners" phrasing
maps to kinds 2/3; kind-3 is classified immovable here
because re-queueing the owner net cannot remove a pin mark —
recorded faithfully per-pin so the gate sees the split if
it disagrees.

**Coverage theorems (drive the gate):**

1. The §6 w4-input set is `w4input ⊆ U_surv ∪ U_att` — its
   wave side *is* (a subset of) the surviving-wall set and
   its attach side is a subset of the attach blocker pool.
   Therefore **`ripupable` owners are w4-invisible by
   construction**: a 4th window can only reach
   `window_exhausted` pins (via `surviving_walls` owners and
   attach-pool coincidences — the `wex w4cov` sub-axis).
2. A `pinwall` kind-2 owner is a `u.blockers` entry, hence a
   final-iter wave blocker, hence in `surviving_walls` ⊆
   `U_surv` — **covered by construction**. The only wall
   read that can supply an *uncovered* kind-2 owner is
   `pocketwall` (`pocket_walls` never feed `u.blockers` or
   the ext input). Expected: `NW| ripup src pinwall == 0`;
   a nonzero value is a census/model anomaly, not a
   mechanism signal.

**First match wins:**

1. **`ripupable`** — ∃ `w ∈ W`, `w.kind == 2`, owner
   **uncovered**: a named movable wall no rip-up universe
   ever saw. By coverage theorem 2 the only wall read that
   can supply this is `pocketwall` — `pocket_walls` never
   feed `u.blockers`/ext, so a committed `Net` owner named
   only there is invisible to every rip-up mechanism.
2. **`window_exhausted`** — else ∃ `w ∈ W`, `w.kind == 2`,
   owner covered: the wall entered a rip-up universe (was
   re-queued, survives at exit, or sits in the attach blocker
   pool) and the pin still wave-died on the final hard iter —
   iterations ran out while walled. `died_win` is the sub-axis
   evidence that the death persisted *through* the last
   window's granted iters.
3. **`pocket_geometric`** — else `W` nonempty with only
   immovable kinds {0,1,3}: cell blockages, foreign pin
   premiffs, fixed `Pin` marks — no movable wall exists.
4. **`unattributed`** — else: `W` empty — unpaired net with no
   pocket wall for the pin's component (the pin-centric scan
   and the component scan both found nothing), or
   `wave_death == None`/`pocket == u32::MAX` degenerates.

Sub-axes (not classes): `pinwall`/`pocketwall` source of the
class-defining owner, `ext`/`surv`/`att` coverage detail,
`died_win`/`post_win`, `bucket`, `hops`.

## 6. w4-input census (the "would window 4 fire" measurement)

Test-side mirror of the router's ext computation
(`maze.rs` ~9399–9432) evaluated at the **final** rip-up
iteration — under `= 3` the gate `ext_windows <
ATTACH_EXT_MAX_WINDOWS` is already false there, so this is
exactly the input `= 4` would see (windows 1–3 bit-identical;
the only divergence point is this evaluation):

- attach side: `census.pins` entries with
  `rec.iter == r.iterations && rec.hard &&
  matches!(rec.outcome, Refused(_))` →
  `census.blockers[pin]` owners (u32 `NetId.0`);
- wave side: `r.unrouted[*].blockers` entries with
  `kind == 2 && owner.is_some()` → `owner.0`;
- committed filter: owner ∈ `r.nets[].net.0` (the router's
  `ext.retain(routes[i].is_some())`);
- `w4 owners` = |union ∩ committed| — **nonzero ⇒ window 4
  would fire**; `attach`/`wave` are the committed-filtered
  per-side set sizes (like-for-like with `owners`; the
  router's own `attach_blk`/`wave_blk` tokens count
  pre-retain join indices — the committed split is the
  more informative read for the gate).

Printed as `NW| w4 attach={} wave={} owners={}` —
computed on the s4 legs where the question lives (the
census does not run on `BothParties` legs, where the
`displacer` conjunct makes any fire impossible by
construction).

## 7. Phase-B candidate mechanisms (shapes bounded here; gate in `decision.md`)

All displacer-gated (`BothParties` byte-identical by
construction), all observational records stay write-only:

- **B1 — w4 re-measure** (`ATTACH_EXT_MAX_WINDOWS` 3 → 4):
  the spec's named candidate. Windows 1–3 bit-identical; the
  only divergence is the final-hard-iter gate — `NW| w4`
  predicts `W4` firing exactly. Measured under the
  **pre-registered K1–K5 gate** of
  `drt-blocker-ext-w4/design/decision.md` verbatim — same
  clauses, same `G3_p` reference table (committed w3
  same-session numbers; the gate is relative-to-window-3 and
  the spec binds "the same pre-registered K5 gate" — G3's
  pre-B1 provenance is disclosed in results.md). Keep-4
  requires K1–K5 on **every** firing posture; revert leaves
  routing byte-identical to v0.18.16.
- **B2 — pocket-wall owner union** (frontier-clean's
  unshipped C2 shape): union `u.wave_death.pocket_walls[*]
  .wall` kind-2 committed owners into the wave-side `ext`
  input at fire iters — by coverage theorem 2 this is the
  *only* wall record class that can produce `ripupable`
  pins, so a ripupable-dominant residual has exactly this
  shape available. Bounded by the same
  `ATTACH_EXT_MAX_WINDOWS = 3` windows and retain rule;
  input widening, **not** a 4th window. (The
  `att_only`-flavored `window_exhausted` subclass —
  attach-pool walls never sampled by a fire — is a
  different, narrower widening; it is noted for the
  fallthrough, not pre-committed as a shape.)
- **B3 — wave-side retry/ordering change**: only if Phase A
  names a concrete ordering defect (e.g. `att` histogram
  shows a systematic pattern — pins first dying only in the
  post-window regime, or `extend_clean_miss` starving wave
  growth toward unreached pockets). No shape is
  pre-committed; Phase A must name the defect, else this
  branch cannot fire.
- **B0 — measurement-only**: the `drt-blocker-ext-w4`
  precedent — named residual, census + docs only.

Exactly one of B1/B2/B3 may ship, chosen by `decision.md`;
otherwise the ticket lands B0.

## 8. Invariants

- Phase A: `route_digest`, DEF bytes, `unrouted` totals,
  every pinned literal — byte-identical. Proof = the four
  probe legs reproduce pinned literals with zero diffs except
  the new `NW|` lines.
- Phase B: `BothParties` legs byte-identical; unrouted nets
  non-increasing on every measured posture; `neg_wave*`
  classes may shrink or grow but total unrouted nets must
  not increase.
- Census correctness: `NW| pins` == the three `neg_wave*`
  class counts; `missing == 0`; every census pin's
  `rec.outcome == NotAttempted(PreAttachFailure)` on the
  final hard iter (pinned crosstab cells); classification
  total (`ripupable + window_exhausted + pocket_geometric +
  unattributed == pins`); `w4 owners == 0` ⇒ `W4` cannot
  fire (the `= 4` legs must then reproduce digests
  byte-identically — the D0-vacuous proof).
