# tests — pins, prove-it-red, regression surface

Unit pins live in `maze.rs` `mod tests` (the `test_try_pin_paint_*` /
`test_route_one_net`-adjacent convention); integration pins in
`crates/grus-eda-core/tests/drt.rs`. Design-time line numbers drift;
fixture/helper names are the anchors.

## 1. `try_pin_paint`-level pins (`attach_fx` / `fx_paint`)

`fx_paint` gains a `census: &mut AttachAttemptCensus` param (tests
create `AttachAttemptCensus::default()` per call — the map is the
assertion surface: `census[&PinId(0)]`).

- **`test_try_pin_paint_census_attached`** — baseline
  `attach_fx(true)`, both nodes in-tree: returns `Some` → outcome
  `Attached { kind: Proj|Access (the fixture's winner), provisional:
  false }`, `consumed_reject == consumed_immovable == 0`.
- **`test_try_pin_paint_census_empty_immovable`** — `attach_fx(false)`
  (no access arcs) with an `Obs`/`ObsPin` mark across the Proj
  stub's scan window → `None` → `Refused(Empty)` with
  `skips.immovable == 1`, `tally.immovable == 1`; assert the §4
  invariant `skips.tried + skips.immovable == consumed_reject +
  consumed_immovable` (here `0 + 1 == 0 + 1`).
- **`test_try_pin_paint_census_gate_off`** — `attach_fx(false)`
  (Proj candidate only — `attach_fx(true)`'s Access arc would
  survive as a clean fallback) with one foreign `Net(7)` mark
  across the Proj stub's scan window (the window
  `test_try_pin_paint_provisional_gate` already uses):
  - `hard = true` (and separately `hard = false,
    OccMode::Disabled`) → `Refused(Empty)` with
    `skips.foreign_gate_off == 1`, `consumed_* == 0` — the
    hard-iter/`Disabled` population, distinguished from soft-iter
    gate-off only via the record's `hard`/`prov_enabled` fields
    (asserted at `route_one_net`/`route_prepared` level, §2).
  - `hard = false, OccMode::Enabled` → pools provisionally →
    `Attached { kind: Proj, provisional: true }`.
- **`test_try_pin_paint_census_tried`** — after an `Immovable`
  consume, a second `fx_paint` call with the same tried sets →
  `Refused(Empty)` with `skips.tried == 1`, `skips.immovable == 0`
  (fresh), `tally.immovable == 1` — pins the `tried` bucket and
  the cross-call consume accounting.

## 2. `route_one_net`-level pins

- **`test_route_one_net_census_not_attempted`** — reuse an existing
  pre-extraction `Failed` fixture (the `!attachable` toy fixture
  ~L6063 and/or a wave-death fixture): every member pin's outcome
  is `NotAttempted` — `NoAttachWindow` where `topo.attachable`
  false, `PreAttachFailure` where true; `consumed_* == 0`.
- **`test_route_one_net_census_reject_exhausted`** — a fixture
  whose pin's candidates *all* die via `ClosureResult::Reject` →
  `NetOutcome::Failed` with `stub_blocked` → `Refused(
  RejectExhausted)`, `consumed_reject > 0`, `consumed_immovable
  == 0`. **Fixture search first**: the self-spacing `Reject`
  fixture (~L7248) drives `close_self_spacing` directly, and the
  provisional e2e (~L7951) ends `Routed` — check whether any
  existing `route_one_net` fixture already yields `stub_blocked`
  via Reject before building new geometry; if none, extend the
  Reject fixture into a full `route_one_net` drive or construct
  the minimal net (single attach candidate whose paint forms a
  self-notch `try_fill` cannot close). Record the fixture cost in
  the commit message either way.
- **`test_route_one_net_census_mixed_stays_empty`** — the
  prove-it-red partner: a pin with ≥1 immovable-consumed candidate
  AND ≥1 reject-consumed candidate → `Refused(Empty)`, NOT
  `RejectExhausted` (the `immovable == 0` conjunct). Same fixture
  family as above; may share construction with parameterization.
- **`test_route_one_net_census_last_wins`** — reuse the ~L7346
  fixture (pin3's first candidate `Reject`s, second survives →
  `Routed`): pin3's record is `Attached` with
  `consumed_reject == 1`, `consumed_immovable == 0` — pins
  last-call-wins and Reject-provenance on a surviving pin.
- **Iter-context fields** — the `hard`/`Disabled` loop already in
  `test_provisional_attach_records_collision` (~L8076) gains
  census asserts: under `hard`/`Disabled` the refused pin's record
  equivalent (attempt-local here) shows `foreign_gate_off` skips —
  at `route_one_net` level assert the tally/outcome kind; the
  `hard`/`prov_enabled` record fields themselves are pinned at
  `route_prepared` level (§3).

## 3. `route_prepared`-level pin

- **`test_route_prepared_attach_census`** — the `square_graph`
  fixture pattern (`test_min_area_patch_in_route_nets` ~L6509):
  `route_prepared` returns `(route_db, census)`; assert the
  census covers every `pin_nodes` member pin, outcomes are
  `Attached`, and record fields are coherent — under
  `MazeConfig::default()` (`max_iters = MAX_ITERS = 8`, `occ =
  Enabled`) the square routes on iter 1 which is *soft*
  (`it=1 < cap=8`), so `iter == 1`, `hard == false`,
  `prov_enabled == true`.
- **Fold/last-wins across attempts** — if a cheap multi-iteration
  fixture exists (rip-up re-queue), assert the later attempt's
  record overwrites; otherwise the merge is a plain
  `BTreeMap::insert` and coverage is pinned by the integration
  tests — note the choice in the commit.

## 4. `tests/drt.rs` integration pins

- **`RoutedLeg.attach: AttachCensus`** — `shared_leg` switches
  `route_nets` → `route_nests_with_progress(…, None)` and stores
  `graphs`-free third tuple element. `route_fresh` unchanged
  (`route_nets` → `RouteDb`); the census test does its own fresh
  `route_nests_with_progress` for the determinism compare.
- **`attach_census_lines(name, rep, census, db)`** — print helper
  beside `probe_report_lines`: the `cells` cross-tab
  (`{cause} × {outcome} = n`), the `refusal_skips` breakdown
  (`{cause} × {skip} = n`), `census_missing`, and per-`neg_attach_stub`
  reason fractions — the exact text `docs/results.md` transcribes.
- **`test_attach_census_gcd`** (new, non-ignored):
  ```rust
  let leg = gcd_leg();
  let rep = probe_unrouted(&leg.db, &leg.tech, &leg.tracks,
      &leg.join, LOADED_OPTS, &leg.vias, &leg.route, 0);
  let ct = attach_crosstab(&rep, &leg.attach);
  ```
  Asserts:
  - `ct.census_missing == 0` — coverage invariant.
  - Every `u.failed` pin's `leg.attach.pins[pin].hard == true`
    (unrouted nets' last attempt is always the hard iter).
  - `ct.cells` values sum to the `u.failed` pin total (93 on gcd);
    `neg_attach_stub` row pinned to **measured literals** (fill
    after step 3 of `steps.md`, same convention as the probe class
    counts).
  - `route_digest(&leg.route) == GCD_ROUTE_DIGEST` (unchanged —
    the census cannot move it).
  - Determinism: a fresh `route_nests_with_progress` on leg inputs
    yields `census2 == leg.attach` (`AttachCensus: PartialEq`).
  - Prints via `attach_census_lines`.
- **`test_unrouted_probe_picorv32`** (ignored): after the existing
  asserts, add the same join + print + `census_missing == 0` +
  `hard`-flag sweep + `neg_attach_stub` row literals (measured).
  The shared leg already routes once — the census is free.
- **`test_rayon_route_determinism`** — extend its `route` closure
  to `route_nests_with_progress` and assert the three runs'
  `AttachCensus`es are equal (thread-count invariance pin; gcd is
  seconds, three extra routes are cheap — or fold into the census
  test if runtime matters; pick one, don't duplicate).

## 5. Prove-it-red checklist (E0 rule 7)

- **Refusal-kind boundary**: flip `tally.reject > 0 &&
  tally.immovable == 0` to `tally.reject > 0` → the mixed fixture
  (§2) must go red (`RejectExhausted` where `Empty` expected).
  Record the flip in the commit message.
- **Skip attribution**: misattribute one skip site (e.g. count
  `foreign_gate_off` skips as `mask_skip`) → the §1 histogram
  asserts go red.
- **Last-wins**: make the merge first-wins (`entry().or_insert`)
  → the multi-attempt/integration literal pins go red (if a
  cheap fixture exists; else the unit-level overwrite is
  self-evident and noted).
- **Coverage**: skip the eager `NotAttempted` mark →
  `census_missing > 0` on pre-extraction-failure nets → §2
  `NotAttempted` pin and the integration `census_missing == 0`
  assert go red.

## 6. Regression surface — verify, don't re-derive

Must stay green unchanged (observational diff):

- `GCD_ROUTE_DIGEST`, `GCD_OCC_OFF_DIGEST`,
  `test_rayon_route_determinism` RouteDb asserts,
  `test_maze_determinism`, `test_maze_occupancy`,
  `test_res_hist_step_divergence`, e2e DEF determinism,
  `test_unrouted_probe_gcd` literals, `test_maze_census` counts.
- picorv32 ignored-leg literals: unchanged; only the census join
  is added.
- Goldens: `generate_drt_ours.sh gcd` + `check_drt_ours.sh gcd`
  must produce an empty `git diff`.
