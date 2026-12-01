# sta-borrow-event-prop — api / code shape

All changes are in `crates/grus-eda-core/src/sta/analysis.rs` unless
noted. Line numbers are current-branch (15 126 lines). Public API is
unchanged; everything below is `pub(crate)` or private.

## 1. `ArrivalEvent` + helpers (near `PinTimingState`, ~L98)

```rust
/// One launch's arrival at a borrow-cone pin, per transition.
/// `origin` is the seed ordinal (port, then launch, then latch seeds).
#[derive(Clone, Copy, Debug)]
pub(crate) struct ArrivalEvent {
    pub origin: u32,
    pub pol: u8, // RISE | FALL — the transition at this pin
    pub arrival_max: f32, pub arrival_min: f32,
    pub dly_max: f32, pub dly_min: f32,
    pub slew_max: f32, pub slew_min: f32,
    pub par_max: u8, pub par_min: u8,
    pub crpr_max: u8, pub crpr_min: u8,
    pub dom_max: u8, pub dom_min: u8,
}
```

Sentinels mirror `PinTimingState`: `arrival_min`/`dly_min` unreached =
`+INF`, `arrival_max`/`dly_max` unreached = `-INF`; slews follow the
scalar convention. Borrow-born events: `arrival_min = dly_min = +INF`,
`par_min = crpr_min = dom_min = 0`.

```rust
/// Insert `e` into `events`, merging same-(origin, pol) per-corner
/// extremes; enforce EVENT_CAP per `e.pol` keeping numeric extremes.
fn merge_event(events: &mut Vec<ArrivalEvent>, e: ArrivalEvent, cap: usize);
```

Cap enforcement (`mechanism.md`): when the `(pin, pol)` count reaches
`cap`, compute the forced keep-set — the arg-extreme event for each of
`{arrival_max, arrival_min, dly_max, dly_min, slew_max, slew_min}`
(dedup, ≤6) — then fill remaining slots by ranking `(arr_max desc,
arr_min asc, slew_max desc, slew_min asc, origin asc)` with
`f32::total_cmp`. The per-field keep-set preserves every extreme the
scalar borrow merge can consume at that pin; capped-vs-uncapped scalar
equality is still only *likely* (upstream pruning is lossy
downstream) — it is enforced by the cap-retention test on
`latch_parasitic`, where the census is expected to show no pruning at
all. `cap = usize::MAX` disables pruning (census).

`EVENT_CAP: usize` constant beside `PinTimingState` — initial 8,
final value from `census.md`, comment cites census date + observed max.

## 2. `StaPrepared.borrow_cone` + `prepare_sta` (~L2679, L2720–3265)

```rust
pub(crate) struct StaPrepared {
    // ... existing fields ...
    /// Pins whose arrival set must keep per-launch events: the reverse
    /// cone of latch-D checks and latch_borrow sources, stopping at
    /// launch/latch seed Q pins and input port seeds (marked members).
    pub borrow_cone: Vec<bool>,
}
```

Computed at the end of `prepare_sta`, after `launch_seeds`/`latch_seeds`
are built (L3200–3247 — they are the BFS boundary set) and after
`levelized` exists (built L2828):

- Roots: `graph.checks` entries with `check.latch == true` (latch-`D`
  pins, `RegisterCheck.latch` at L79) **plus** every
  `graph.latch_borrow` key's source pin (`BTreeMap<(u32,u32),u32>`
  keyed `(D, Q)` at L1034).
- Reverse BFS using `levelized.incoming_to(pin)` (combinational-arc
  predecessors, incl. borrow `D→Q` arcs — L1712) plus the
  `levelized.pin_driver[p]` driver hop (net predecessors), with the
  same `!graph.clock_net[out_net.0]` guard the forward walk applies at
  L3422–3423. Do **not** expand through a pin that is a
  `launch_seeds.q`, `latch_seeds.q`, or `port_seeds.pin` — mark it
  `true` and stop (sequential outputs have no combinational in-arcs,
  so no event predecessor is lost — `mechanism.md` decision 1).
- Latch-open (`latch_opens`) and launch arcs are seeds, not graph
  edges — they never appear in `incoming_to`, so the BFS needs no
  special-casing for them.

`borrow_cone.len() == num_pins`; non-cone pins never allocate events.

## 3. Seed events — `eval_seed_events` + shared enumeration

Factor the seed enumeration so origin ids and `eval_seed_state`
agree — note `eval_seed_state(prepared, allowed)` takes no
`skipped_seed` (that `SkipReport` is an `eval_sta` input forwarded to
`collect_endpoints`):

```rust
/// Dense origin id for seed `i` in (port_seeds, launch_seeds,
/// latch_seeds) order — class-independent (ignores `allowed`).
/// Launch and latch seeds enumerate via
/// `launch_seeds.iter().chain(&latch_seeds)` exactly as
/// eval_seed_state does at L3316.
fn seed_origin(...) -> u32;
```

`eval_seed_state` (~L3271) keeps its signature and behavior; add:

```rust
/// Per cone pin, one ArrivalEvent per reached seed corner.
/// Mirrors eval_seed_state's `allowed` filter exactly — disallowed
/// seeds produce NO events (scalar still merges slew/sentinels).
fn eval_seed_events(prepared: &StaPrepared,
                    allowed: Option<&HashSet<u32>>) -> Vec<Vec<ArrivalEvent>>;
```

Field mapping — copy the exact merge arguments at L3282–3296 and
L3321–3335 so events and scalar agree per corner:

- **Port seed**, per `pol` where the corner has ≥1 finite arrival
  (`arr_max > -INF || arr_min < +INF`): `dly_* = arr_*` (ports pass
  arrival as delay), `par_max = crpr_max = u8::from(arr_max.is_finite())`,
  `par_min = 0`, `crpr_min = u8::from(arr_min.is_finite())`,
  `dom_max = seed.dom[0]`, `dom_min = seed.dom[1]` — the asymmetric
  `par_min = 0` / `crpr_min = finite(arr_min)` split is deliberate;
  copy it verbatim.
- **Launch/latch seed**, per `pair` with `pair.arr_max >
  f32::NEG_INFINITY`: `par_max = par_min = 1 << seed.par`,
  `crpr_max = crpr_min = seed.tag`, `dom_max = dom_min =
  dom_bit(seed.dom)`, `pol = pair.dst_pol`, fields from `pair`.
- `slew_max`/`slew_min` from the same tuples; `origin` = ordinal;
  events only on `borrow_cone` pins.

## 4. `eval_sta` event plumbing (~L3368–3634)

- Signature: `eval_sta(prepared, allowed, disabled_borrow,
  skipped_seed, event_cap: usize)` — `event_cap` threaded to every
  `merge_event` call; production callers pass `EVENT_CAP`, census and
  the cap-sensitivity test pass `usize::MAX`/overrides (`tests.md`).
  `run_sta_detail`/`run_sta_partitioned` pass it through — the
  partitioned per-class `eval_sta` calls share one cap.
- `EvalOutcome` (~L2706) gains `pub events: Vec<Vec<ArrivalEvent>>`.
- Local `let mut events = eval_seed_events(...)` beside
  `eval_seed_state`; the level walk carries it.
- `eval_pin` closure (~L3386) becomes `|state, events, pin| ->
  Option<(usize, PinTimingState, Vec<ArrivalEvent>)>`:
  - `next_events` starts as `events[p].clone()` (seed events survive).
  - **Arc legs** (~L3442–3590): the leg loop already computes
    `driver_response` per `(src_pol, dst_pol)` at L3459–3467. Event
    propagation splits by arc kind:
    - *Non-borrow arcs*: placed **before** the
      `borrow_disabled || !reached → merge_slew; continue` branch at
      L3468 — that branch `continue`s on `!reached`, but a src pin can
      be scalar-`!reached(src_pol)` while holding min-only events
      (`arrival_max = -INF`, `arrival_min` finite), whose early corner
      must still propagate. When `p` is in `borrow_cone`, for each src
      event `e` with `e.pol == src_pol` (non-cone srcs have empty event
      lists, so gating on dst alone suffices) compute
      `driver_response(out_net, dst_pol, delay_table, slew_table,
      e.slew_max)` / `(…, e.slew_min)` with the scalar early-reuse rule,
      then build the dst event with the scalar merge formulas verbatim
      (L3564–3588): both arrival corners advance unconditionally
      (sentinels survive), `dly_*` same pattern; `slew_max =
      late_slew`, `slew_min = early_slew`; masks, `origin` inherited;
      `pol = dst_pol`. `merge_event(&mut next_events, ev, event_cap)`.
    - *Borrow arcs* (`graph.latch_borrow` hit): event launches live
      inside the borrow branch beside the scalar merge (post-`continue`
      placement is safe — `!reached` srcs have only min-corner events,
      which the unc gate below kills anyway). Window `(open, close,
      pulse, en_clk, en_dom, en slew, open_par)` is src_pol-independent
      → hoist once per borrow arc; per leg `setup_table =
      constraint_table(&lib.arcs[info.setup_arc], src_pol)` once; per
      src event `e` (`e.pol == src_pol`):
      `unc_e = unc_worst(sdc, e.dom_max, en_dom as usize, false)`,
      `setup_e = eval_nldm_constraint(setup_table, e.slew_max,
      en.slew_max[close_pol]) * sdc.derate(true, DERATE_CHECK, false,
      check_transition(&lib.arcs[info.setup_arc as usize]))`,
      gate `e.arrival_max <= open - unc_e → skip`,
      `K_e = open + pulse - unc_e - setup_e`, launch
      `arr = min(e.arrival_max, K_e) + late_delay_e *
      sdc.derate(true, DERATE_CELL, false, src_pol)`,
      `dly = min(e.dly_max, K_e) + late_delay_e * derate` — mirroring
      `cap()` at L3532–3534 applied per event. `late_delay_e` is the
      per-event `driver_response` at `e.slew_max` (same
      `out_net`/`dst_pol`/tables). Dst event: `arrival_min = dly_min =
      +INF`, `par_max = 1 << open_par`, `crpr_max = 1`, `dom_max =
      dom_bit(en_dom as usize)`, min masks `0`, `slew_max = late_slew`,
      `slew_min = early_slew` (both `driver_response` lookups at the D
      event's slews), `origin`/`pol` inherited/`dst_pol`.
      **Scalar side unchanged this phase** — still the single collapsed
      merge at L3564–3588 fed by `cap(src.arrival_max[src_pol])`.
      Window detail (L3497–3503): `open = en.arrival_min[open_pol]`,
      `close = en.arrival_min[close_pol]` (+ `en_clk.period_ns` when
      `close <= open`), `pulse = close - open` — the enable's
      **min-corner** arrivals, not max.
  - **Net stage** (top of `eval_pin`, L3391–3418 — confirmed: the
    `pin_driver`/`sink_state_with_wire` block runs before the arc
    loop): when `p` is in cone and `levelized.pin_driver[p]` resolves
    with `!graph.clock_net[net_idx]`, shift each `events[drv]` event
    per `sink_state_with_wire`'s formulas (port `LN_2*elmore` vs cell
    `elmore`, `is_port` from `pin_cells[drv].is_none()`), pol
    unchanged, `merge_event` into `next_events`. The slew-only
    `slew_sink` branch needs no event work (no arrivals to carry).
    Ordering is automatic: `eval_pin(p)` runs after the driver's level
    finalized `events[drv]`.
- Level<32 serial path assigns `events[p] = next_events` beside
  `state[p] = next`; `par_iter` path collects the triple and reduces
  identically. `state`/`events` are read-only inputs to `eval_pin`.

`eval_state_full` / `slew_eval_state` / `sta_pin_slews` ignore
`outcome.events` — dropped, zero cost beyond propagation.

## 5. Scalar borrow merge flip (consumer step)

In the borrow arm, replace the single collapsed scalar merge with a
merge per surviving event launch: for each event that passes the
`arrival_max <= open - unc_e` gate, `next.merge(dst_pol,
launch_arr_e, INFINITY, dly_e, INFINITY, late_slew_e, early_slew_e,
par_m, 0, crpr_m, 0, dom_m, 0)` — same enable masks on every launch,
so merge order is irrelevant. `arrival_max` becomes the true vertex
max; `arrival_min` stays `+INF`.

Scope of the scalar change: the borrow arm runs inside `eval_pin` for
every pin with `latch_borrow` in-arcs, but events exist only on cone
pins — and every borrow src is a cone root, every borrow dst (latch
`Q`) is a cone member. The flip therefore moves only latch-`Q`
arrivals; downstream cone pins inherit via normal propagation, and
non-cone consumers fed by latch `Q` (FF-`D` endpoints, delay checks —
latch-`D` checks are cone members but FF-`D` checks are not) see the
corrected scalar state. Expected movers: `latch_parasitic` (both
modes), `latch_borrow`, `latchscale` — deltas recorded in
`docs/results.md`, not gated to zero. All other fixtures must not
move.

## 6. `collect_endpoints` per-event scoring (~L7176–7634)

Signature gains `events: &[Vec<ArrivalEvent>]`; call site passes
`&outcome.events`.

```rust
/// The 12 per-corner fields both PinTimingState (indexed) and
/// ArrivalEvent (flat) expose to endpoint scoring.
struct CornerView { arrival_max, arrival_min, dly_max, dly_min,
                    slew_max, slew_min: f32,
                    par_max, par_min, crpr_max, crpr_min,
                    dom_max, dom_min: u8,
                    has_max: bool, has_min: bool }
```

- `CornerView::from_state(&PinTimingState, pol)` — `has_max =
  has_min = s.reached(pol)` (bit-exact today's gate).
- `CornerView::from_event(&ArrivalEvent)` — per-corner reach:
  `has_max = arrival_max > f32::NEG_INFINITY`,
  `has_min = arrival_min < f32::INFINITY` (the `PinTimingState::reached`
  sentinel convention, L154–156).
- Extract the per-polarity candidate block (~L7316–7587: late/early
  arrival, `eval_setup` max+min picks, latch non-monotone re-check,
  `cands.max[pol]`/`cands.min[pol]`, `min_pick`/`max_pick`) into
  `fn score_polarity(...) -> PolarCandidates` taking `&CornerView`.
  Guard each side on `view.has_max`/`view.has_min` where today the code
  implicitly assumes both — for the scalar view this reduces to today's
  single gate (verify bit-exact on all non-latch fixtures).
- Endpoint loop: `let evs = &events[data.0]`; if `evs.is_empty()` →
  scalar path verbatim. Else → for each event (already `(pin,pol)`-
  partitioned; iterate all, group candidates by `e.pol` into
  `cands.max[e.pol]`/`min[e.pol]` by slack), `xdomain_defer` per event
  (mechanism decision 7 — materialize single-pol `PinTimingState`),
  latch re-check uses the event's own `arrival_min`/slews. Produced
  `Worst` literals set `ev = idx + 1`.
- `EndpointPolarities`/`StaDetail`/`endpoint_report` unchanged —
  `Worst` gains the field, readers unaffected.

`Worst` (~L6054) gains `pub ev: u32` — update all 19 literals + the
test helper at ~L11246 to `ev: 0` except event-produced candidates.

## 7. Partitioned compose + trace

- `run_sta_partitioned` eval loop (~L4811–4848): collect
  `class_events.push(outcome.events)` beside `class_states`.
- Union table next to `merged` (~L5745): per pin, fold class event
  lists with `merge_event` (cap `EVENT_CAP`) → `union_events`.
- `trace_critical_paths` (~L6129) and both call sites (~L2606 single-
  state, ~L6037 partitioned) gain `union_events: &[Vec<ArrivalEvent>]`
  and `class_events: &[Vec<Vec<ArrivalEvent>>]` params; `trace_path`
  (~L6191) gains the same plus the current `Worst`'s `(class, ev)`:
  - `ev == 0` → existing scalar `TracePred` walk verbatim.
  - `ev > 0` → event replay: at each cone pin, predecessor candidates
    are (a) per incoming arc/leg, src events with `e.pol == src_pol`
    shifted by `driver_response` inverse… — concretely mirror
    `borrow_arrival` (~L6223) and the scalar predecessor search but
    iterate `events[src]` instead of reading extremes; (b) net-driver
    events via `sink_state_with_wire` inverse; terminate when the
    current event's `origin` decodes to a seed → emit
    `TracePred::Port/Launch/Latch`. `borrow` legs replay through the
    same enable-window math as `borrow_arrival`, selecting the src
    event whose launch reproduces the recorded arrival (match on
    `origin` first — the dst event's `origin` IS the src event's
    origin, so replay is deterministic: follow `origin`-equal events).
  - `disabled_borrow` masks apply identically.
- `EndpointReport`/JSON output unchanged — `ev` is internal.

## 8. Version + lint

`Cargo.toml` `[workspace.package] version` `0.17.3` → `0.17.4` in the
first functional commit (AGENTS.md §5: same commit as the change;
`Cargo.lock` regenerated). `GRUS_PHASE_TIMING`: reuse `sta.eval.seeds`
(seed events) and `sta.eval.walk` (propagation) — add `sta.eval.events`
only if the census shows event propagation is a measurable phase.

## Non-goals

- No changes to `slew_eval`, `propagate_clock`, delay-check scoring,
  `sta_pin_slews`, or any public signature.
- No event tables on non-cone pins; no events in `StaDetail`/reports.
- `latch_parasitic/reference.json` untouched.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (all sections above)
- `Cargo.toml`, `Cargo.lock` (version bump per §8)
- `kurena/tasks/sta-borrow-event-prop/design/`
