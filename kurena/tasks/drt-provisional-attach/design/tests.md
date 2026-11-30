# tests — pins, prove-it-red, regression surface

## 1. Helper-level pins (`maze.rs` `mod tests`)

`attach_verdict`/`AttachVerdict` are private — tests live in the
same file's `mod tests` (the `test_route_one_net_attach_probe_reject`
pattern: hand-built `NetGraph`/`NetTopo`/`NetAdj`/`Occupancy`/
`HullMask`/`ViaTable`, `route_one_net` or direct helper calls;
`NetTopo` fields are same-module visible).

`test_attach_verdict_classes` — pure hits→verdict pins:

- `Obs(_)` alone, foreign `ObsPin`, and `Obs` + foreign `Net`
  mixed → `Immovable` (immovable dominates).
- `Net(7)` + `Pin(9)` foreign → `Foreign(2)` — `Net`/`Pin` pool
  into one distinct-net count.
- `Net(own)`, `Pin(own)`, `ObsPin(own)` → `Clean` — own marks of
  every kind are free.
- empty hits → `Clean`.

`test_attach_candidate_ordering` — `try_pin_paint`-level, literal
`NetTopo` with two admissible candidates per class split:

- **Clean-beats-provisional (prove-it-red)**: pin with a
  provisional `Proj` candidate (foreign `Net` mark across its
  stub, committed via `commit_wire`) enumerated *before* a clean
  `Access` candidate → returns `AttachElem::Access`. Then inflate
  the clean candidate's `res_hist` score past every provisional
  score (`ResHist::new(step = RES_HIST_STEP)` + direct
  `hist.map.insert(key, RES_HIST_CAP)` on the cells
  `stub_committed_rect`/via rects produce — `map`/`cells` are
  same-module visible) → the clean candidate *still* wins:
  `k_foreign > 0` dominates score. Red-check: flipping the sort
  key to score-first must fail this test.
- **Proj wins ties**: one clean `Proj` + one clean `Access`,
  `ResHist::default()` (all scores 0) → `AttachElem::Proj`.
- **Provisional ordering**: two foreign-blocked candidates with
  `k_foreign` 1 vs 2 → the `k_foreign = 1` candidate's elem
  returns (score `8·k` ordering, `hist = 0`).

`test_attach_gating` — same foreign-blocked-only fixture, three
contexts:

- `hard = false, mode = Enabled` → `Some(elem)` — the pin
  attaches provisionally.
- `hard = true` → `None` → the caller's `stub_blocked` path.
- `mode = Disabled` (soft) → `None` — `Disabled` keeps the
  unconditional block even though `probe_collisions` is off.

`test_attach_tried_set_discipline` — `try_pin_paint` called
repeatedly against the same `tried_*` sets (the `Reject`-advance
simulation the `'outer` loop performs):

- Pin whose only candidates are `Obs`-blocked → first call
  `None` **and** `tried_proj`/`tried_arc` non-empty — immovable
  refusals consumed.
- Pin whose only candidate is foreign-blocked, gate open →
  `Some(provisional)` **and** both tried sets still empty —
  foreign evaluation consumed nothing. Manually insert the
  returned elem's key (simulating `ClosureResult::Reject`), call
  again → `None` — Reject-consumption advances to exhaustion.
- Mixed fixture: `Obs`-blocked `Proj` + foreign `Access` →
  `Some(Access)` with `tried_proj` holding the `Obs` entry and
  `tried_arc` empty.

`test_provisional_attach_records_collision` — the §3.3 safety
invariant, end-to-end at `route_one_net` granularity:

- Fixture: a net whose only attach path crosses a committed
  foreign `Occupant::Net(7)` wire (`commit_wire` into `occ`
  before `route_one_net`), `hard = false`,
  `mode = OccMode::Enabled`, `hist = 0`, `ResHist::default()`.
- Assert `NetOutcome::Routed(..)` — the pin attached
  provisionally (pre-change this fixture returns `Failed`).
- Replay `probe_collisions(&occ, &vias, &topo.cover, &probes,
  g.net, &mut prov, &mut prov_pins, &mut hits,
  &ResHist::default(), &mut demand)` over the outcome's probes →
  assert `prov` (or `prov_pins` for a `Pin`-mark variant) is
  non-empty and contains a `Collision` naming the attaching net —
  ≥1 collision is exactly what `route_nets`' re-queue consumes.
- Companion pin: same fixture with `hard = true` → `Failed`
  (`Unattachable`), proving the hard iteration still names the
  seal.

## 2. `tests/drt.rs` integration pins

- `GCD_ROUTE_DIGEST` — re-pin to the post-change value **only
  after** triage: the digest may move (provisional attaches change
  soft-iteration outcomes); it must not move for `Disabled` or
  hard-iteration reasons.
- `GCD_OCC_OFF_DIGEST` — must remain `0xb774792adf87d13e`
  byte-identical; a move here is a gating bug, not a re-pin.
- `test_unrouted_probe_gcd` literals (nets/pins + per-class
  counts) — update to measured values; probe semantics are
  unchanged so movement reflects only the new unrouted input set.
- `test_maze_census` (gcd leg) — unrouted/routed counts and
  `iter_stats` expectations update to measured values;
  `prov_collisions` tail is the plateau metric to record.
- `test_res_hist_step_divergence` — re-verify the step-vs-0
  digest divergence still holds on the moved baseline (the test
  compares two explicit steps, so it should; if the digests
  coincide the mechanism's res-term path needs a second look).
- `test_rayon_route_determinism`, e2e DEF determinism — must
  stay green unchanged (determinism is structural).
- picorv32 ignored legs (`test_maze_census_picorv32`,
  `test_unrouted_probe_picorv32`, digest pins) — literals update
  **only if** the measurement legs actually run (they are
  `#[ignore]`d, ~hours each); otherwise deferred-and-labeled per
  the `drt-res-hist` precedent, with the staleness named in
  `docs/results.md`.

## 3. Measurement legs (acceptance)

- **`neg_attach_stub` before/after** — `drt::probe` on picorv32:
  the ignored `test_unrouted_probe_picorv32` leg (routes the
  design then probes every unrouted net; ~hours — run detached).
  BEFORE runs on the base commit before any source edit (build
  the release test binary first so later edits cannot contaminate
  it); AFTER runs on the merged tree. Record class counts and
  the negotiation share; name any new residual classes.
- **Unrouted census** — `test_maze_census` prints on gcd
  (seconds) and picorv32 (the ignored leg).
- **`route_ms` / peak RSS** — census-test `route_ms` plus
  `GRUS_DRT_MEM=1` RSS rows (`drt: mem` lines) on both designs.
- **Hard-iteration wall time** — `GRUS_DRT_TIMING=1` `drt: iter`
  lines give per-iteration `search=`/`commit=`; the hard arm is
  serial — record its wall time explicitly (spec §5.3 watch
  item).
- **Goldens** — `tests/designs/generate_drt_ours.sh gcd` then
  `check_drt_ours.sh gcd`; `git diff` the routed DEF — moves are
  expected and recorded; picorv32 golden stays deferred per
  precedent unless its leg runs.

## 4. Prove-it-red checklist

- Sort-key flip (`score` before `k_foreign > 0`) must fail
  `test_attach_candidate_ordering`'s inflated-clean case.
- Dropping the `prov_enabled` gate (provisional under `hard` or
  `Disabled`) must fail `test_attach_gating`.
- Removing the `tried_arc.insert` on immovable `Access` refusals
  must fail the mixed-fixture assertion (`tried_arc` stays empty
  → next call re-picks the same blocked arc → observable as a
  repeated `Some`/wrong-elem or, at route level, a hang — the
  unit pin asserts the set directly).
- Skipping `attach_probes` emission for provisional elems would
  fail `test_provisional_attach_records_collision` — already
  covered structurally by `drt-attach-probes`' pins; this test
  pins the *composition* (provisional paint → probes → recorded
  collision).
