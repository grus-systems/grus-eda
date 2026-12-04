# drt-neg-wave-blockers — Overview

> Quality ticket: the routing output is **expected to change** on
> `displacer` postures (the opt-in s4 legs); `BothParties` postures
> must stay byte-identical. After `drt-neg-attach-stub` +
> `drt-attach-blocker-scope` (v0.18.8–v0.18.9), the largest
> remaining negotiation class on picorv32 s4 is **`neg_wave`: 1,499
> pins / 521 nets** (gcd s4: 33 pins) — `NoPath` failures the probe
> rescues once foreign `Net`/`Pin` marks drop, i.e. wave expansion
> died on committed routing metal. The wave-death postmortem
> (`maze.rs` ~4764–4860) records `UnroutedNet.blockers:
> Vec<(u8, u8)>` — `(layer, kind)` only; the occupying mark's owner
> `NetId` is discarded at the hit site even though
> `Occupant::Net(m)`/`Pin(m)`/`ObsPin(m)` carries it. This ticket
> (1) carries owner identity through the record and attributes the
> `neg_wave` walls per pin, (2) ships one bounded deterministic fix
> against the dominant mechanism, and (3) re-measures all four
> postures.

## What exists (verified against code on this HEAD)

- `route_one_net` (`crates/grus-eda-core/src/drt/maze.rs` ~4428):
  seed → wave (`extend_once` + `absorb_taps` until every attachable
  pin is `connected`) → post-wave offer fold → extraction
  (`try_pin_paint` per connected pin) → `NetOutcome`.
- Wave-death postmortem (~4764–4860): when the wave loop exits with
  attachable pins still unconnected, every pocket-reachable
  (`seen[]`) attach arc is re-priced via `edge_cost`; the **first**
  blocking hit per pin pushes `(h.layer, kind)` onto `blockers`
  (kind: 0=`Obs` 1=`ObsPin` 2=`Net` 3=`Pin`, ~4849) and the pin
  loop `break`s — at most one record per `NoPath` pin, empty when
  no mark attributed. `h.iv.who` at that site holds the owner
  (`Net(m)`/`Pin(m)`/`ObsPin(m)` → `m = NetId.0`; `Obs(_)` → a cell
  index or `u32::MAX`, no net owner) — currently discarded.
- `fail` closure (~4485) builds `NetOutcome::Failed{unrouted:
  UnroutedNet{..}}`; `UnroutedNet.blockers` (~243) is the only
  persisted wave-death evidence — written once, on the hard
  iteration (`route_db.unrouted` is assigned inside `if hard`,
  ~8226).
- Probe pairing (`src/drt/probe.rs` ~505–565): `paired =
  nopath > 0 && u.blockers.len() == nopath` (1:1 with the `NoPath`
  subsequence of `u.failed`, in order); `wave_evidence` is
  `Option<(u8,u8)>` per pin; classification reads kinds 2/3 →
  `NegWave`, kinds 0/1-only → `NegWaveObsFrontier`, empty →
  `NegWaveUnattributed`. Unpaired nets degrade to the net-level
  `u.blockers` set.
- Attach-blocker rip-up extension (~8258–8302, gated
  `!attach_ext_done && displacer`, `ATTACH_EXT_SOFT_ITERS = 3`):
  on the hard iteration, `Refused` pins' `AttachCensus.blockers`
  sets (in-tree non-`OFFER_CLEAN` offer-node foreign `Net` owners,
  `drt-attach-blocker-scope`) union through `net_idx` into `ext`;
  `failed_idx ∪ ext` re-queues for one bounded soft window
  (`cap += 4`), `unrouted` clears, `attach_ext_done` latches.
  picorv32 s4 fired it once at iter 8 with 631 blocker nets
  (`docs/results.md` 2026-12-05).
- Wave-dead pins contribute **nothing** to that set:
  `AttachPinOutcome::NotAttempted(PreAttachFailure)` is not
  `Refused`, and the post-wave offer fold that fills `blk_*`
  (~4886–4945) is skipped by the `fail()` return — their
  `AttachCensus.blockers` entries are empty.
- `AttachCensus.blockers` (~406): `BTreeMap<PinId,
  BTreeSet<u32>>` of foreign `Net` owners (`NetId.0`), populated
  per attempt by `fold_attach_census` (~628) from
  `AttachPinTally.blk_nets`; consumers: the extension and
  (indirectly) nothing else — `attach_crosstab` reads only the
  `blk_net`/`blk_pin` counts.
- Occupant semantics (~951): `Net(m)` = committed route paint —
  soft-priced in soft iterations, hard block on the last;
  `Pin(m)` = io-port placed metal — **the port cannot move**
  (wire-side-only re-queue by design); `ObsPin(m)` = instance-pin
  metal inside a hull — hard block always; `Obs(c)` = fixed
  blockage.
- Bad-set construction (~8320): soft iterations end `bad =
  failed ∪ displacers` under `RipupMode::Displacer` (s4), `failed ∪
  prov parties ∪ prov_pins wire side` under `BothParties`.
- Test harness (`tests/drt.rs`): `s4_leg_for` (~1566) /
  `route_fresh` (~1588) / `probe_unrouted` call shape (~3425) /
  `probe_report_lines` / `attach_crosstab_lines`; probe legs
  `test_unrouted_probe_{gcd,picorv32}{,_s4}` pin every class and
  crosstab literal plus DEF xxh3.

## Phase A attribution (measured this planning pass)

A scratch instrumentation (parallel `blocker_owners: Vec<u32>` on
`UnroutedNet`, reverted after measurement — the committed shape is
`model.md` §1) ran the s4+displacer legs and joined each paired
`NoPath` pin's blocker record with the probe class and the
attach-census owner universe. gcd s4 (`iterations=12` — the
extension fired):

- **29 of 33 `neg_wave` pins carry kind-2 (`Net`) blocker
  evidence**; the other 4 sit on unpaired nets (net-level set
  evidence only). Every attributed `neg_wave` blocker is a
  committed `Net` route — `routed=true` for all 21 distinct
  owners; zero `Pin`/`ObsPin`/`Obs` owners among them.
- **Only 4 of 21 wave-death `Net` owners appear in
  `AttachCensus.blockers`' owner universe** (39 owners over 931
  blocker-carrying pins) — the wave walls are mostly *different*
  nets than the attach walls the existing extension re-queues.
  Full extension input across all 28 unrouted nets' records:
  24 distinct kind-2 owners / 32 entries.
- The remaining paired evidence is `Obs`-only: 1
  `neg_wave_obs_frontier` pin (kind-0) + 4 `GeomPocket` pins
  (kind-0) — matching the pinned class counts; the other 4
  `neg_wave` pins ride unpaired nets' net-level sets.

picorv32 s4 (`iterations=12`, extension fired): **749 of 1,499
`neg_wave` pins pair** with blocker evidence — 743 kind-2
(`Net`) + 6 kind-3 (`Pin`); the other 750 ride unpaired nets'
net-level sets (the unpaired split reconciles exactly with every
pinned class count). **524 distinct committed-route owner nets**
wall those pins — every owner `routed=true` — and only **174
(33%) overlap the attach-census owner universe** (915 owners):
~2/3 of the wave walls are nets the current extension never
re-queues. Top owners wall 4–14 pins each — heavy-hitter walls,
not a long tail.

**Mechanism named**: `neg_wave` pins die because foreign committed
`Net` routes — mostly owners the attach-blocker extension never
re-queued (different pins wall the wave than wall attach offers) —
stand immovably through the hard iteration under `Displacer`. The
probe rescues them with foreign marks gone, so the failure is
negotiation ordering, not geometry.

## The criterion (decision)

Phase B generalizes the existing rip-up extension rather than
inventing a new mechanism:

> On the hard iteration, the re-queue set `ext` additionally
> unions every kind-2 (`Net`) owner recorded in
> `unrouted[*].blockers` — the nets whose committed marks the
> wave-death postmortem named — resolved through `net_idx`,
> retained to committed routes, under the **same** one-shot
> `attach_ext_done` window and `displacer` gate.

Rationale:

- The measured owner sets are disjoint enough (gcd 4/21 overlap)
  that the attach census alone cannot cover the wave walls.
- `u.blockers` owners are the *direct* evidence — the first
  blocking hit on each dead pin's pocket-reachable attach arcs —
  vs the offer-blk sets, which wave-dead pins never populate
  (post-wave fold skipped).
- Only kind-2 owners are actionable: `Pin`/`ObsPin` marks are
  fixed premarks (re-queueing their nets cannot move the mark —
  the same wire-side-only rule `prov_pins` already encodes), and
  `Obs` has no net owner.
- Bounded by construction: same `ATTACH_EXT_SOFT_ITERS` window,
  same one-shot latch, same `cap` arithmetic, same
  `routes[i].is_some()` retain, `BTreeSet` union → deterministic.
- `BothParties` byte-identical: the whole block stays gated on
  `displacer`; under `BothParties` the extension never runs
  (unchanged). Note the gate is *not* free coverage there: the
  attach-ext's BothParties argument ("blockers already re-queue
  through `prov` collisions") relies on a prov edge between the
  refused pin's net and the blocker — a wave-dead net never
  commits, so no `prov(F, B)` edge exists and a cleanly-routed
  blocker is immortal under `BothParties` too. picorv32
  steered-default carries 1,477 `neg_wave` pins that this ticket
  deliberately leaves alone — a BothParties wave-ext is a named
  follow-up candidate (model.md §5), not a silent omission.

Alternatives weighed and rejected (model.md §5): res-hist demand
pricing on wave-death arcs (no demand signal exists — wave hits
aren't commits; plumbing one in is a new mechanism, not a bounded
fix), rip-up prioritization (reorders `bad` → commit-order churn
on every posture, unbounded blast radius), a second extension
window (only if measurement shows wave owners arriving after the
attach window — documented fallback, not the default).

## Decisions

1. **Record shape**: `UnroutedNet.blockers` becomes
   `Vec<WaveBlocker>` where `WaveBlocker { layer: u8, kind: u8,
   owner: Option<NetId> }` — `Some` for kinds 1–3 (the mark's
   owning net), `None` for `Obs`. Probe `wave_evidence` /
   `probe_blockers` carry the same record; pairing and
   classification read `.kind` only — class counts preserved.
   (`model.md` §1–2.)
2. **Extension input**: kind-2 `u.blockers` owners of hard-iter
   `unrouted` nets — all of them, paired or not (pairing is a
   per-pin nicety; the extension needs the owner *set*). Unpaired
   nets' net-level blocker lists contribute their kind-2 owners
   too. Measured input on picorv32 s4: **953 distinct owners /
   1,417 entries** (vs 524 for the paired-`neg_wave` subset) —
   wide but one-shot; fallback ladder in model.md §6 if unrouted
   nets regress.
3. **One window, one latch**: wave owners union into the same
   `ext` set under `attach_ext_done`; no second window, no
   per-source latch.
4. **CLI surface unchanged**: `unrouted_blockers` keeps printing
   `(layer, kind)` aggregates only — golden `cli_lines` and
   reference JSONs do not churn; owner detail lives in `RouteDb`
   and the probe census prints.
5. **Measurement**: picorv32 s4 + gcd s4 re-measure (primary —
   the postures where the extension fires), picorv32
   steered-default + gcd default non-regression (byte-identical
   routes; only record shape moves), determinism double-run, DRC
   + antenna on pre/post s4 DEFs, `.log` extracts committed per
   convention, `docs/results.md` before/after entry.

## Hard constraints carried from the spec

- Determinism: double-run byte-identical DEF on ≥1 posture.
- Unrouted nets must not increase on any measured posture
  (picorv32 s4: 1,091 nets / 2,726 pins; `neg_wave` 1,499 pins /
  521 nets baseline; gcd s4: 28 nets / 33 `neg_wave` pins).
- Pins churn is acceptable if documented — nets is the
  completeness metric.
- No new DRC/antenna findings vs the same posture pre-change.
- `BothParties` postures byte-identical.
- `test_unrouted_probe_*` legs keep passing — class recounts are
  the evidence.
- Long legs: baseline in the **main checkout** `runs/` dirs;
  post-change legs **attended in the worktree** (kurena#39).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings`.

## Risks

- **Under-coverage → unrouted regression.** Re-queued owners can
  themselves fail to re-route inside the window and join
  `unrouted` — the named regression risk of the v0.18.8 extension,
  unchanged in kind but wider in scale: the wave union's measured
  input is 953 owners on picorv32 s4 (~1/6 of routed nets), so the
  window re-queues roughly the failed set's size again. The
  four-posture measurement gates it; fallback ladder (paired-only
  records → frequency threshold → drop) is in model.md §6.
- **`u.blockers` records only the FIRST hit per pin** — one owner
  per pin, not the full wall set. The union over ~950 owner nets'
  records still names the dominant owners; residual walls surface
  as surviving `neg_wave` pins, measured honestly.
- **Unpaired nets contribute owners without per-pin pairing** —
  correct for the extension (set union), and the probe's
  net-level evidence path already treats them the same way.
- **Record-shape ripple is small but real**: `probe.rs`
  `wave_evidence`/`probe_blockers` types, `main.rs` print loop,
  `tests/drt.rs` tuple asserts (`u.blockers.contains(&(0,3))`,
  `wave_evidence == Some((0,3))`) — all enumerated in `steps.md`.
- **picorv32 legs are ~20–35 min each** — attended, teed, extracts
  committed before merge can fire.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`WaveBlocker` record,
  census owner capture, extension union, mem estimate, unit tests)
- `crates/grus-eda-core/src/drt.rs` (`WaveBlocker` pub use)
- `crates/grus-eda-core/src/drt/probe.rs` (record type through
  `wave_evidence`/`probe_blockers`, `.kind` reads)
- `crates/grus-eda/src/main.rs` (`unrouted_blockers` print —
  output-identical)
- `crates/grus-eda-core/tests/drt.rs` (probe legs, literals,
  owner-census assertions)
- `docs/results.md`, `docs/e6-drt.md`, `docs/e6-negotiation.md`,
  `docs/status.md`
- `Cargo.toml` (workspace version bump, same commit)
- `tests/designs/{gcd,picorv32}/*.drt.neg-wave-blockers.*.log`
  (committed extracts, `.log` convention)
