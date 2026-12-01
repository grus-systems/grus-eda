# sta-latch-borrow-prop — API / code shape

All changes are inside `crates/grus-eda-core/src/sta/analysis.rs` unless
noted; no public API or Liberty changes. `PinTimingState` stays the
scalar two-extreme state every non-cone consumer already reads — events
are an internal side channel inside `eval_sta`, never serialized.

## 1. Event state on the borrow cone

- `ArrivalEvent` as specified in `mechanism.md` (one launch's arrival
  state at one `(pin, transition)`, both corners, `origin` seed ordinal).
- Side table `events: Vec<Vec<ArrivalEvent>>` indexed like `state`
  (`Vec<PinTimingState>` parallel), built and owned inside `eval_sta`.
  Non-cone pins keep an empty `Vec`; cone pins hold at most `EVENT_CAP`
  (start 8) events **per transition** — enforce the cap on insert,
  pruning by the deterministic worst-slack-potential ranking in
  `mechanism.md`, always retaining the numeric `arrival_max` and
  `arrival_min` events so the cap can never hide an extreme.
- Same-`origin`+`pol` events at a pin merge by per-corner extreme
  (`merge_event`): one startpoint keeps its worst arrival/slew per
  corner, matching OpenSTA's per-vertex-per-path reduction. Different
  `origin`s never merge before the cap.
- `origin` is a dense `u32` assigned in `eval_seed_events` by iterating
  `port_seeds`, `launch_seeds`, `latch_seeds` in that fixed order; borrow
  and arc propagation inherit it unchanged, so identity survives the
  whole cone. It is internal bookkeeping only — not serialized, not
  part of any mask.

## 2. Borrow-cone membership

- `borrow_cone: Vec<bool>` in `StaPrepared` (~L2673-2698), computed in
  `prepare_sta` after `levelized` and the seed vectors exist (just
  before `Ok(StaPrepared { .. })` ~L3244): reverse BFS from
  - every latch-D check pin (`graph.checks` entries with
    `check.latch`, set in `build_graph` ~L1424-1431), and
  - every `latch_borrow` source pin (the `D` of each `(D, Q)` key,
    ~L1031/~L1494),
  following `levelized.pin_driver` (sink → net driver) and
  `levelized.incoming_to` (pin → arc source pins) — i.e. exactly the
  predecessor edges `eval_pin` consumes. Traversal keeps `eval_pin`'s
  `!graph.clock_net[..]` guards so clock-network state never enters the
  cone.
- Expansion stops **at** boundary pins — `launch_seeds.q`,
  `latch_seeds.q`, `port_seeds.pin` — but marks them `true`: they are
  the startpoints whose seed events the cone propagates. Pins with no
  predecessors are likewise marked and stop. A latch `Q` that feeds a
  downstream latch-D lands in the cone through this rule; a latch `Q`
  feeding only flip-flop endpoints does not (monotone consumers need
  only the correct scalar max, which the borrow arm still produces).

## 3. Seed + propagate

- `eval_seed_events(prepared, allowed) -> Vec<Vec<ArrivalEvent>>`:
  mirrors `eval_seed_state`'s `allowed` filter source-for-source
  (`None` seeds everything, `Some(keys)` keeps the same
  `pin.0`/`seed.q.0` membership test) so the two can never drift —
  factor the per-seed `(pin, pol, merge args, ok)` enumeration into one
  helper both call. For each reached `(pin, pol)` on a cone pin, push
  one event carrying the seed's own per-corner arrival/dly/slew and
  `par/crpr/dom` masks (port seeds keep their per-corner `dom` masks and
  `par_min = 0` quirk verbatim, ~L3276-3290; launch/latch seeds keep
  `1 << seed.par` / `seed.tag` / `dom_bit(seed.dom)`, ~L3315-3329).
  `slew_eval` does not call it.
- `eval_pin` (~L3380-3588) gains `events: &[Vec<ArrivalEvent>]` and
  returns `Option<(usize, PinTimingState, Vec<ArrivalEvent>)>`; the
  level loop collects `(p, next, next_events)` for both the serial and
  `par_iter` paths exactly like `updates` today (~L3591-3605).
  `next_events` starts from `events[p]` — the seed events on boundary
  pins must survive the walk untouched, and a latch `Q` keeps its
  open-edge seed event while borrow launches append beside it — then
  merges the propagated events below.
- **Net stage** (~L3385-3411): when `p` is in the cone and its driver
  `drv` has events, each driver event produces a sink event with the
  same `origin`/`pol`, `arrival_*`/`dly_*` shifted by this sink's wire
  delay (`sink_state_with_wire` formulas ~L1884-1906, per corner) and
  `slew_*` degraded per `is_port` (`+ degrade` vs `hypot`). The scalar
  `next = sink_state_with_wire(..)` path is unchanged.
- **Arc stage, non-borrow** (~L3449-3465, ~L3549-3582): when `src_pin`
  has events, each source event propagates through each arc leg —
  `driver_response` is evaluated per event at `event.slew_max`/
  `event.slew_min` (delay is slew-dependent, so the scalar call cannot
  be reused) — inheriting `origin` and masks, then `merge_event` into
  the dst event set when `dst` is in the cone. The existing scalar
  `next.merge` still runs untouched for every arc, borrow or not, so
  `state` remains the global extreme view.
- **Borrow arm** (~L3467-3584): when `borrow.is_some()` and the src pin
  has events, replace the single `cap(src.arrival_max[src_pol])`
  computation with the per-event loop from `mechanism.md`. The enable
  window (`open/close/pulse`, `en_clk`, `setup_table`, `open_par`,
  `en_dom`) is computed once per arc — it reads only scalar enable
  state — while `unc`, `setup`, `late/early_delay`/`slew` and the cap
  are per event. Every surviving launch still merges into `next`
  (scalar `arrival_max` becomes the true max over launches); events are
  appended at `dst` only when `dst` is in the cone. `borrow_disabled`
  and the `!reached` slew-only path (~L3462-3465) are unchanged — they
  skip event propagation too. If a borrow src ever has an empty event
  set, fall back to today's scalar arm verbatim (defensive; the cone
  seeds make this unreachable in practice).

## 4. Endpoint scoring

- `collect_endpoints` (~L7170-7496) gains `events: &[Vec<ArrivalEvent>]`.
  Introduce a small view (`EndpointView` or equivalent) exposing exactly
  the twelve fields the per-polarity block reads today
  (`arrival_{max,min}`, `slew_{max,min}`, `par_{max,min}`,
  `crcr_{max,min}`, `dom_{max,min}`); implement it for `PinTimingState`
  (indexing `[pol]`) and for `ArrivalEvent` (scalar fields). The
  existing ~L7310-7560 candidate computation becomes generic over the
  view, so scalar endpoints and event endpoints share one code path.
- For `graph.checks` entries with a non-empty event set at `data`
  (latch-D cone endpoints): evaluate **every** event for both the max
  (setup) and min (hold) picks, with `late_time`/`early_time` computed
  per event from that event's own slews — the slew-dependent constraint
  is why the scalar `late_time` cannot be reused. `credit_for`, the
  `(domain, parity)` candidate loop, and the latch `arrival_min`
  re-check inside `max_pick` all operate on the view unchanged; the
  rev-2 `(slew_min, clk slew_min)` pairing is preserved per event.
- `xdomain_defer` is likewise evaluated per event (materialize a
  single-event `PinTimingState` or generalize it to the same view): an
  event whose launch domain cannot pair contributes no candidates; the
  endpoint is skipped only when *every* event defers, reporting the
  first deferral's reason — same `SkipReason` semantics as today.
- `Worst` gains `ev: u32` (`0` = scalar candidate, else event index +
  1); every existing `Worst { .. }` literal (~L5342-7960) sets
  `ev: 0`, event candidates set their index. `pick_worst_polarity`,
  `resolve_tied_polarity` and `EndpointReport` are unchanged — `ev` is
  `#[serde(skip)]`-style internal bookkeeping like `class`/`from_pin`.
- Scalar endpoints (empty event set) take the identical code path as
  today — this is the regression guard for every non-latch fixture.

## 5. Reporting / replay

- `EvalOutcome` gains `events: Vec<Vec<ArrivalEvent>>`; `eval_sta`
  returns it, `collect_endpoints` consumes it, and `run_sta_detail` /
  `run_sta_partitioned` plumb it through. `eval_state_full` /
  `sta_pin_slews` keep returning `Vec<PinTimingState>` — they drop the
  event table (scalar state is already correct there).
- `run_sta_partitioned`: `class_events: Vec<Vec<Vec<ArrivalEvent>>>`
  rides beside `class_states`/`class_borrows` (~L4805-4842); a
  `union_events` table (per-pin concatenation of class event lists) is
  built next to `merged` (~L5739-5744) for `u16::MAX`-tagged traces.
- `trace_critical_paths` (~L6123-6168) gains `union_events` and
  `class_events` parameters; `trace_path` (~L6185-6490) gains the
  chosen class's `&[Vec<ArrivalEvent>]` and tracks the current event
  index seeded from `worst.ev`. At each cone pin the predecessor search
  iterates `(arc/net predecessor, src event)` pairs — borrow legs reuse
  the per-event window computation, ordinary legs read the event's own
  arrival/slew — picking the same `(arrival, corner-best, deterministic
  tie)` winner rule as today; non-cone pins fall back to the scalar
  `state` reads verbatim. `TracePred::Arc` carries the chosen event
  index so the next hop matches that event, not the scalar extreme.
- `EndpointReport` fields and JSON schema are unchanged — events are
  internal to eval, never serialized.

## 6. Gates / knobs

- `EVENT_CAP` constant (start 8) and the pruning ranking live next to
  `ArrivalEvent`; ranking is `(arr_max desc, arr_min asc, slew_max
  desc, slew_min asc, origin asc)` — deterministic, bit-stable.
- `GRUS_PHASE_TIMING`: add `sta.eval.events` (seed + walk) if the probe
  shows event propagation is measurable; record `sta.eval.walk`
  before/after — borrowing stays x1 (no re-convergence iteration; `D -> Q`
  cycles are rejected outright, `docs/results.md` cost note).
- Version: `[workspace.package] version` `0.17.2` → `0.17.3` (patch —
  internal STA correctness fix, no API/CLI change), `Cargo.lock`
  regenerated, same commit as the functional change.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `Cargo.toml`
- `Cargo.lock`
- `kurena/tasks/sta-latch-borrow-prop/design/`
