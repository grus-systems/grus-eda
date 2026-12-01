# sta-latch-borrow-prop — Mechanism

## What is missing

`PinTimingState` (`analysis.rs` ~L94-220) stores two arrival extremes per
pin per polarity (`arrival_max`, `arrival_min`) plus winner-replace /
tie-union masks for parity (`par_*`), CRPR tag (`crpr_*`) and clock
domain (`dom_*`). `merge` (~L156-199) keeps the numerically latest
arrival's identity for `max` and the earliest for `min`; `merge_all`
(~L204-219) unions extremes across exception-signature classes.

That is exact for combinational logic: delay and slew are monotone in
input arrival/slew, so only extremes can win downstream of a merge.
It is **not** exact across a latch borrow boundary, because OpenSTA
scores *each startpoint path* against its own "time given to startpoint"
budget (measured on `tests/designs/sta_clocks/probe_t2_latch.txt` /
`probe_t2_xlat2.txt`: `time given to startpoint` 0.17/0.21 ns,
`time borrowed from endpoint` 0.32 ns = pulse − setup). Slack at a
latch-D endpoint is non-monotone in arrival: an early arrival inside
the transparent window borrows to slack 0, a later one can land in the
gap before the next open edge and report positive slack
(`docs/results.md` 2026-12-01 entry; `collect_endpoints` latch comment
~L7351-7358). The same non-monotonicity applies to the borrow clamp
itself: `min(D_arr, cap)` is monotone in `D_arr` but `cap` depends on
the event's own slew (setup constraint) and domain (uncertainty), so
the largest launch at Q need not come from the largest `D_arr`.

## Where the collapse happens

`eval_sta`'s borrow arm (~L3467-3584), reached when
`graph.latch_borrow.get(&(src_pin.0, p))` hits a `(D, Q)` pair recorded
in `build_graph` (~L1467-1501):

- reads only `src.arrival_max[src_pol]` / `src.dly_max[src_pol]` at the
  latch D pin — the single latest arrival, whichever launch event
  produced it;
- derives the window from `en.arrival_min[open_pol]` /
  `en.arrival_min[close_pol]` (~L3492-3497) — the *earliest* enable
  edges, one fixed window regardless of the arriving event's clock
  cycle or launch identity;
- computes `setup` at `s_max`/`en.slew_max[close_pol]` and `unc` from
  `src.dom_max[src_pol]` vs the enable domain — again the winning
  extreme's identity, not the arriving path's;
- emits one launch `min(D_arr, open + pulse − unc − setup) + clk2q`
  merged into `arrival_max` with `par = 1 << open_par`, `crpr = 1`,
  `dom = enable domain`; the min side contributes `INFINITY` (early Q
  arrivals come only from the `latch_opens` clock-to-Q seed,
  ~L3223-3241).

So intermediate-window launch events — arrivals that borrow to slack 0
inside the transparent phase, or that belong to a different launch
parity/domain/slew than the max extreme — are invisible downstream. On
the fixture this compounds through the latch chains: our `--paths`
trace shows `u_la0` open-edge launch 2.271 ns → `u_la1/Q`
borrow-clamped 2.313 ns → `u_la2/Q` 3.023 ns → `u_la3/D` 4.251 ns,
while the golden reports `u_la3/D` max_arr 2.130 ns and `u_la2/D`
max_arr 1.487 ns / slack +0.684. The propagated borrow launch is not a
valid OpenSTA max path; per-launch-event state is what distinguishes
it. The same collapse explains the SPEF `wns_min` divergence
(ours −0.128 vs ref +0.234, `probe.md`): min-side arrivals at latch-D
endpoints also come from multiple launch events whose extremes are not
sufficient for the latch hold/setup windows.

**Probe-confirmed on `latch_parasitic` (2026-12-01,
`tests/designs/sta_edge/latch_parasitic/probe_borrow.{tcl,txt}`).**
`find_timing_paths -path_delay max` per latch-D returns several
`(arrival, required)` candidate pairs whose slack is non-monotone in
arrival — the reported worst is *not* the max-arrival path:

- `u_lc3/D`: `arr 1.381 → slack 0`, `arr 1.227 → slack 0`
  (borrow-saturated), `arr 3.367 → slack +0.314` (req 3.681, next
  window), `arr 2.703 → +0.978`. Worst reported slack is 0, not the
  largest arrival.
- `u_lc4/D`: worst `slack −0.311` at `arr 2.094 / req 1.783` (past-cap);
  `arr 1.79/1.33/1.25` give slack 0.
- `u_la3/D`: worst `slack −0.141` is the `en`-port path `arr 2.130 /
  req 1.989` — *not* the latch chain; borrow-saturated paths
  (`arr = req`) give slack 0.
- `u_la2/D`: worst `slack +0.684` is again the `en`-port path
  `arr 1.487 / req 2.171`.

So OpenSTA keeps one arrival/required pair per launch event and reports
the min-slack one; our scalar `PinTimingState` keeps only the per-polarity
`arrival_max`/`arrival_min` (here `u_la3/D` collapses to the ~4.25 ns chain
arrival vs OpenSTA's reported 2.130 ns `en` path) and `eval_setup`'s
parity-mask cross-product can pair an arrival with a window no single
launch produces. Endpoint comparison isolates this to launch-event
*scoring*: `u_lc3/D`'s max side and the `u_lc2/D`/`u_fb0/D`/`u_lc4/D`
min sides already agree with the golden, while `u_lc4/D`'s reported
`max_slack` (−0.701) is a phantom pairing of the 2.484 ns arrival with
the current window — OpenSTA's true worst there is −0.311 at arr 2.094.
The missing state is the *per-launch-event* set, exactly the
`ArrivalEvent` side channel below.

## Why not just fix the endpoint check

`collect_endpoints` already runs the latch setup check at *both*
arrival extremes against the window each launch parity selects
(`eval_setup` ~L7364-7496) — that is why `u_lb2/D`/`u_lc3/D` max rows
match. It cannot help propagation: by the time `eval_sta` reaches the
borrow arc, the intermediate events are already gone from
`PinTimingState`. The missing state must exist *during* the levelized
walk, before `collect_endpoints`.

## Fix shape (bounded — probe-confirmed on `latch_parasitic`)

Keep `PinTimingState` as the two-extreme state for ordinary pins. Add a
side channel of per-launch *events* carried only on the latch-borrow
cone — pins that can reach a `latch-D` `graph.checks` entry or a
`latch_borrow` source without crossing a sequential launch, **plus the
boundary launch/latch-open/port pins that seed those cones** (they hold
the seed events the cone propagates; BFS marks them but does not expand
past them):

```rust
/// One launch's arrival state at one (pin, transition). Both corners are
/// carried because latch hold/setup scoring is per-path on both sides;
/// a borrow arc fills only the `*_max` half (arr_min/dly_min stay at the
/// unreached sentinels), exactly like today's scalar merge.
struct ArrivalEvent {
    /// Distinguishes startpoints that share `(par, crpr, dom)` masks —
    /// two flip-flops on the same clock edge have identical masks but are
    /// different OpenSTA startpoint paths. Assigned from the seed index at
    /// `eval_seed_state`; inherited unchanged through arcs and borrow arms.
    origin: u32,
    pol: usize,             // RISE | FALL — the transition this event is for
    arrival_max: f32,
    arrival_min: f32,
    dly_max: f32,
    dly_min: f32,
    slew_max: f32,
    slew_min: f32,
    par_max: u8, par_min: u8,
    crpr_max: u8, crpr_min: u8,
    dom_max: u8, dom_min: u8,
}
```

- Events are **not** collapsed by `(par, crpr, dom)`: same-clock
  startpoints share those masks, and the borrow clamp's slew/domain
  dependence means the worst launch need not be the max-arrival one.
  Different `origin`s never merge; same-`origin`+`pol` arrivals at a
  pin merge by per-corner extreme (one startpoint keeps its worst
  arrival per corner, OpenSTA's per-vertex-per-path reduction). A hard
  cap (target 8, probe-set) per (pin, polarity) bounds the set;
  overflow prunes by a deterministic worst-slack-potential ranking
  (`arr_max` desc, `arr_min` asc, `slew_max` desc, `slew_min` asc,
  `origin` asc) that always retains the numeric extremes, so reruns are
  bit-stable — never a hash-order-dependent subset.
- Net stage (`pin_driver`, ~L3385-3411): a cone sink inherits each driver
  event shifted by that sink's wire delay and slew degradation — the
  event analogue of `sink_state_with_wire` (~L1873-1909), per corner.
- Arc stage (~L3414-3584): each source event propagates through each
  arc leg with that leg's late/early delay and slew, inheriting `origin`
  and masks; same-`origin` arrivals at a pin merge by extreme (one
  startpoint keeps its worst arrival per corner, matching OpenSTA's
  per-vertex-per-path reduction).
- At a `latch_borrow` arc, iterate the D pin's events instead of
  `arrival_max`: for each event compute its own `open/close/pulse`
  window (enable state is still the two-extreme state — the enable is a
  clock pin, its earliest edges select the first window per the measured
  OpenSTA convention), its own `unc` from `event.dom_max[src_pol]` vs
  `en_dom`, and its own `setup` at `event.slew_max[src_pol]`; emit one
  borrow launch per event that survives `arr > open − unc`. Each
  emitted launch merges into the dst pin's scalar `PinTimingState`
  (so `arrival_max` stays the true max over launches for monotone
  downstream consumers) **and**, when the dst pin is itself in the cone,
  appends an event carrying the enable's open-edge `par`/`dom`/`crpr`
  masks with `origin` inherited from the D event (the data startpoint —
  the borrow is mid-path, not a new launch).
- At latch-D `graph.checks`, `collect_endpoints` scores each event
  through the same candidate logic the scalar extremes use today —
  per event, `late_time`/`early_time` are recomputed from that event's
  own `slew_max`/`slew_min` (the constraint is slew-dependent, so the
  scalar `late_time` cannot be reused across events). This subsumes the
  current two-extreme latch re-check and removes the residual where an
  intermediate event has the worst slack.
- Exception classes (`run_sta_partitioned` ~L4807-4842): events carry
  the same per-corner `par/crpr/dom` masks the extremes carry today, so
  `allowed`-source filtering (applied at seed time) and
  `disabled_borrow` silencing (applied per arc) need no new rule
  semantics. `EvalOutcome` gains the event table; `class_events` rides
  beside `class_states`/`class_borrows` so `--paths` replay sees the
  same per-class borrows `eval_sta` did; the union merge concatenates
  per-class event lists (a `Worst` tagged `u16::MAX` traces against the
  union, the same approximation the scalar union already makes).
- Slew stays physical: `merge_slew` behaviour is unchanged; events carry
  the slew pair that produced their arrival so `eval_setup`'s per-call
  constraint time keeps the fixed `(slew_min, clk slew_min)` pairing on
  the min side (already landed in `sta-latch-parasitic` rev 2).

## Rejected / fallback shapes

- **Full per-path state (OpenSTA GraphDelayCalc path enumeration):**
  correct but a rewrite of the whole analysis — out of scope per the
  spec's escalation rule; revisit only if the borrow cone cannot be
  bounded.
- **`(par, dom)`- or `(par, crpr, dom)`-keyed extremes instead of
  per-event records:** smaller diff, but collapses distinct startpoints
  that share clock identity and cannot represent the slew-dependent
  borrow cap — probe first; if the fixture's events never split inside
  a key *and* the cap never binds differently across same-key events,
  this is the smallest correct increment and preferred.
- **Required-time (pull) propagation of the borrow budget:** only if the
  probe shows OpenSTA's `time given to startpoint` is downstream-
  anchored; then the fix moves to `collect_endpoints`/required-time
  computation, not arrival state.

## Blast radius

Files/functions touched (details in `api.md`): `PinTimingState` /
`merge` (~L94-220) plus a new `merge_event` helper, `StaPrepared`/
`prepare_sta` (~L2673-2698, ~L2714-3259) including the new
`eval_seed_events` beside `eval_seed_state` (~L3265-3351), the
borrow arm of `eval_sta` (~L3467-3584), `collect_endpoints` latch check
scoring (~L7170-7496), `trace_path` borrow replay (~L6185-6490), the
partitioned-run plumbing that carries `class_states` (~L4805-4842,
~L6030-6044), and the `Worst`/`EndpointPolarities` candidate tags
(~L6047-6074). `eval_setup`'s min-extreme slew reuse is already fixed
(rev 2, byte-identical output) — this task only verifies it stays
fixed.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `kurena/tasks/sta-latch-borrow-prop/design/`
