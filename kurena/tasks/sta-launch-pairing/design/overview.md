# sta-launch-pairing — overview

Close the last named `sta_edge/latch_parasitic` strict residual:
the **launch-pairing family** left after `sta-borrow-event-prop`
(per-launch `ArrivalEvent` table, v0.17.4–v0.17.6) and the
`sta-spef-strict` SPEF coupling-cap fix (v0.18.2). Baseline vs the
OpenSTA golden (`assert_sta_edge_reference`, `Tol::STRICT`):
**19 field mismatches in each of zero_wire and spef** — the spef
set is now the same family as zero-wire.

This is workstream A of `sta-spef-strict`, split out when B became
`sta-pulse-width-row` and C resolved as the coupling-cap fix. The
analysis inherited from `sta-spef-strict/design/{mechanism,probe,
steps}.md` §A stands; this task adds the missing piece — the
our-side event dump that was planned but never run.

## Residual inventory (authoritative)

From `tests/designs/sta_edge/latch_parasitic/PINNED.md` and
`docs/results.md` 2026-12-03 (v0.18.2 entry):

- **zero_wire (19)**: `u_fa0/D`, `u_fa1/D`, `u_fb0/D` max
  arr/slack; `u_la2/D` max arr/req/slack; `u_lb3/D` max
  arr/req/slack + min arr/slack; `u_lc4/D` max arr/slack;
  `wns_max`/`tns_max`; `pulse_width` count 22 vs 21.
- **spef (19)**: `u_fa1/D` max arr/slack; `u_fb0/D` max slack;
  `u_la2/D` + `u_lb3/D` + `u_lc4/D` max rows; `u_lb1/D` + `u_lb3/D`
  min rows; `wns_*`/`tns_*`; same `pulse_width` count.
- `hold_violations` and `wns_min`/`tns_min` already match at
  STRICT — acceptance requires them verified/re-attributed after
  the fix, not assumed.

The `pulse_width` 22-vs-21 row count is owned by the separate
`sta-pulse-width-row` ticket — **not this task's scope**. If it
lands first the baseline is 18; either way the re-pin records
whatever the tree produces.

## Two endpoint classes, possibly two mechanisms

The diverging endpoints split structurally:

- **Cone endpoints** (latch-`D` pins `u_la2/D`, `u_lb3/D`,
  `u_lc4/D`, `u_lb1/D`): scored per `ArrivalEvent` through
  `score_view`/`CornerView::from_event` (`analysis.rs` ~L8510,
  ~L8690).
- **Off-cone endpoints** (`u_fa0/D`, `u_fa1/D`, `u_fb0/D` — FF-`D`
  checks not upstream of any latch-`D`): scored on the scalar
  `CornerView::from_state`, but their arrivals are *produced* by
  borrow-cone launches merged into scalar state — divergence here
  is upstream, not at the scorer.

Observed patterns (pinned-vs-golden, `docs/results.md`):

- **Min side** (`u_lb3/D` both modes, `u_lb1/D` spef): golden's
  winner is a port-origin event (`en`, arr 1.135458 / slack
  0.521624 at `u_lb3/D`); ours reports the `u_lb2`-latch row
  (1.160173 / 0.546339 — golden's own #2 path, verbatim). Same
  `req` (0.613834) → the `en` event is absent at `u_lb3/D` or
  scores worse than 0.5463.
- **Max side**: ours reports borrow-saturated `arr == req`,
  slack-0 rows (`u_la2/D` 2.8856/0.0 vs golden 1.4874/2.1711/
  +0.684; `u_lb3/D` 2.5952/0.0 vs 1.9029/2.1711/+0.268) or simply
  late arrivals (`u_fa0/D` +58 ps, `u_fa1/D` +237 ps,
  `u_fb0/D` +173 ps, `u_lc4/D` slack −0.70 vs −0.31). Golden's
  `find_timing_paths` tables (`probe_borrow.txt`) show
  per-`(startpoint, transition)` paths our event set does not
  reproduce — extra *and* missing launch candidates on both sides.

## Candidate mechanisms (probe decides, per family)

Inherited from `sta-spef-strict/design/mechanism.md` §A, now with
the code-level map in `mechanism.md`:

1. **Parity/mask fallback** — `par_min = 0` on port seeds →
   `min_mask = 1` → only launch-edge parity `g = 0` tried
   (`score_view` ~L8549); the same-domain realign adds a full
   period when `edge_offset(c0) > edge_offset(g)` (~L8618).
   Leading fix shape: port seeds carry both parities
   (`par_min = 3`).
2. **Event-field divergence** — the `en`/borrow event exists but
   `arrival_min`, `slew_min` (→ `early_time` → `req`),
   `crpr_min`, `dom_min`, or the `(par, dom)` masks differ from
   OpenSTA's path state.
3. **Missing/wrong-origin event** — `merge_event` keep-set,
   propagation gates, or the borrow admission rule
   (`e.arrival_max <= open - unc_e → continue`, ~L3965) drops or
   admits the launch OpenSTA scores.

## Planning-stage deduction (recorded so the probe can falsify it)

The parity hypothesis as stated predicts a *pin-independent* realign
failure, but the fixture contradicts it: `u_la0/D.min` matches the
golden **exactly** on a port-launched winner (`d_a0`, arr
0.988834 unshifted), while `u_lb3/D.min` loses its port winner
(`en`). Both clock pins (`u_la0/GATE_N`, `u_lb3/GATE_N`) sit on
`gclk_net` — same driver, same check edge (`dlxtn` ⇒ `edge =
RISE`) — so `c0 = edge_parity(pin, RISE)` should be identical. If
`c0 = 0` the `par_min = 0 → g = 0` realign cannot fire at *either*
pin (no `+P`), and the `en` event should score 0.5216 and win —
contradiction ⇒ mechanism 1 is weakened; the `en` event is more
likely absent or field-diverged. The only escape is a per-pin
`clock_parity` split (propagated-parity walk vs `unwrap_or(pol)`
fallback), which the probe's `c0` dump settles first — it is the
cheapest decisive measurement.

Corollary for the max side: borrow-saturated phantom rows and
late FF-`D` arrivals point at the borrow-arm launch set or
upstream event propagation (mechanism 2/3 territory), not at
endpoint parity scoring. Expect **per-family mechanism
attribution**, not one mechanism for all 19.

## Scope

1. **Step-1 probe** (temporary instrumentation, uncommitted +
   OpenSTA scratch runs): dump `ArrivalEvent` fields +
   `score_view` picks at every diverging endpoint and the
   upstream latch-`Q` pins; `c0`/`clock_parity`/`check.edge` per
   check; borrow-arm per-event launches vs OpenSTA's vertex/path
   tables. Record findings in `docs/results.md`.
2. **Implement the probe-selected fix shape(s)** — possibly one
   per residual family. Leading candidate remains `par_min = 3`
   on port seeds *if* the dump vindicates parity; otherwise the
   named propagation/seed/borrow-arm divergence.
3. **Measure**: `*_pinned` strict residual before/after in both
   modes; per-endpoint movement; eval cost (`borrow_cone_census`
   timing). Gate: full `sta_edge/*` + design-golden diff — the
   both-parity change's added-candidate surface explicitly
   diffed.

## Hard constraints

- OpenSTA is GPL: rule derivation from tool output only; its
  source is never read (AGENTS.md §3).
- Goldens (`reference*.json`) never hand-edited; the pinned file
  regenerates only via `generate_pinned.sh`.
- A remaining residual must be a *different* named cause with
  evidence.
- Determinism preserved; `cargo test --workspace --profile
  verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (probe instrumentation
  temporary; fix sites per `api.md`)
- `Cargo.toml`, `Cargo.lock` (patch bump with first functional
  commit)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md`
- `tests/designs/sta_edge/latch_parasitic/` (`generate_pinned.sh`
  re-pin outputs; optional `probe_*.txt`/`probe_*.tcl` transcripts
  per the `probe_borrow.*` convention)
- `kurena/tasks/sta-launch-pairing/design/`
