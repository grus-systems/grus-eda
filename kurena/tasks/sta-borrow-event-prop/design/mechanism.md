# sta-borrow-event-prop — mechanism

Root-cause analysis and OpenSTA-path evidence live in
`kurena/tasks/sta-latch-borrow-prop/design/{mechanism,probe}.md` — this
document does not repeat them. It fixes the *implementation* decisions
that planning resolved against the current `analysis.rs` (line numbers
as of this branch, 15 126 lines).

## The model

`PinTimingState` keeps two arrival extremes per transition. On the
borrow cone a latch `Q` legitimately carries one arrival **per
enable-windowed launch** (one per upstream `D` arrival event that
survives the latch-open edge). OpenSTA evaluates every launch at the
`BorrowDelay` vertex; our scalar collapse keeps only the extremes, so
latch-`D` endpoint scoring sees at most two candidates where the golden
shows 4–8 (`probe_borrow.txt`).

`ArrivalEvent` is a per-`(pin, transition)` side table, populated only
on `borrow_cone` pins, carrying one record per distinct launch origin:

```text
ArrivalEvent { origin: u32, pol: u8,
    arrival_max, arrival_min, dly_max, dly_min: f32,
    slew_max, slew_min: f32,
    par_max, par_min, crpr_max, crpr_min, dom_max, dom_min: u8 }
```

- `origin` is a dense `u32` seed ordinal — port seeds, then launch
  seeds, then latch seeds, in `StaPrepared` field order — so
  `trace_path` decodes it back to a `TracePred` without a side map.
- Both arrival corners propagate: `arrival_max`/`dly_max`/`slew_max`/
  `par_max`/`crpr_max`/`dom_max` and the `*_min` mirrors. Borrow-born
  events are max-half only (`arrival_min = +INF`, min masks `0`) — a
  borrow launch has no early-side arrival, matching the scalar merge
  that passes `INFINITY` for the min side.
- `EVENT_CAP` bounds events per `(pin, pol)`; pruning keeps the
  per-field numeric extremes — for each of
  `{arrival, dly, slew}` × `{max, min}` the arg-extreme event (≤6,
  deduped) — then fills the rest by the deterministic ranking
  `(arr_max desc, arr_min asc, slew_max desc, slew_min asc, origin
  asc)` (`f32::total_cmp`). The unconditional six-extreme retention
  requires `cap >= 6`; `cap` is a hard per-`pol` bound for every
  value (Revision R1). Sized by `census.md`.

  Why per-field, not just arrival: after step 4 the scalar borrow merge
  consumes every surviving event launch and takes per-field extremes —
  `arrival_max`, `dly_max`, `slew_max` (the `*_min` sides are degenerate
  for borrow-born events). Keeping only arrival extremes could drop the
  launch holding `dly_max`/`slew_max`.

  Honest limit: the keep-set preserves extremes *locally* — an event
  dropped at pin A cannot propagate through A, so a downstream borrow
  src's launch set can still differ capped vs uncapped in principle
  (a locally-intermediate event can become a downstream extreme via
  slew-dependent delays). Exact capped==uncapped scalar equality is
  therefore a *tested gate*, not a proven invariant: on
  `latch_parasitic` the census is expected to show ≤ `EVENT_CAP`
  events per `(pin,pol)` (probe: 4–8 paths/endpoint), in which case no
  pruning fires and equality is trivial; if pruning does fire, the
  cap-retention test measures any scalar drift and it must be zero or
  named (`tests.md`, `steps.md` step 3).

`merge_event(dst, e)` dedups on `(origin, pol)`: same origin = same
launch reaching the same pin twice; merge per-corner extremes
(`max`/`min` respectively). Mask fields are inherited unchanged through
propagation and are identical for a shared origin by construction, so
the survivor keeps its masks.

## Decisions resolved at planning

1. **Boundary-stop cone is lossless for events.** `borrow_cone`
   reverse-BFS marks `launch_seeds.q` / `latch_seeds.q` / `port_seeds.pin`
   as cone members but does not expand through them. Sequential outputs
   have no combinational in-arcs, so a boundary pin's only event sources
   are its own seeds plus borrow arcs whose sources are themselves cone
   roots — stopping expansion loses no event predecessor. (`build_graph`
   registers latch arcs via `latch_opens`/`latch_borrow` at L1031/L1034,
   populated L1483/L1497.)

2. **Propagation mirrors the scalar leg arithmetic unconditionally.**
   Sentinels survive `± delay` (`-INF + d = -INF`, `+INF + d = +INF`),
   exactly as `PinTimingState::merge` already relies on — so arc legs
   copy the scalar formulas verbatim per event, no per-corner reach
   gates in propagation. Every event has ≥1 finite arrival corner by
   construction (seeds guarantee it; borrow-born events are max-only).
   Slew lookups run per corner with the scalar rule `slew_min ==
   slew_max → reuse late result`; the slew invariant is that events
   never carry sentinel slews (seeds provide finite slews,
   `driver_response` outputs are finite, borrow-born sets both from
   `driver_response`), which keeps `sink_state_with_wire`'s
   unconditional `hypot` safe on the net stage. Per-corner reach
   gating lives at *endpoint scoring* (decision 4), not propagation.

3. **Scalar borrow arm becomes per-event in step 4, not before.** In
   the scalar-invariant phase the arm keeps today's collapsed merge
   (single `min(arrival_max, K)` launch at L3556–3588) while *also*
   emitting per-event launches into the event table. Step 4 flips the
   scalar side to merge every surviving launch, making scalar
   `arrival_max` the true vertex max — required because non-cone
   consumers (FF-`D` endpoints, delay checks) read only the scalar
   state. `arrival_min` stays `+INF` on both sides.

4. **Endpoint scoring uses a 12-field view, not a trait.** The
   per-polarity candidate block in `collect_endpoints` (~L7316–7587)
   reads exactly `arrival_{max,min}`, `dly_{max,min}`, `slew_{max,min}`,
   `par_{max,min}`, `crpr_{max,min}`, `dom_{max,min}` — all present on
   both `PinTimingState` (indexed by `pol`) and `ArrivalEvent` (flat).
   A `CornerView` struct built per `(state, pol)` or per event feeds one
   shared scoring helper. Reached gating differs deliberately: the
   scalar view reproduces today's single `reached(pol)` gate bit-exact
   (today `arrival_min` is finite on every reached check pin, so the
   ungated min side never sees a sentinel); the event view gates each
   corner on its own finiteness — required because borrow-born events
   carry `arrival_min = +INF`, and feeding that into the latch
   `eval_setup` re-check would produce `req - (+INF) = -INF` slack,
   a false worst. Per-corner gating is the per-launch semantics
   OpenSTA applies.

5. **`Worst.ev` disambiguates trace replay.** `Worst` gains
   `ev: u32` (`0` = scalar, else `index + 1` into `events[pin]`). All
   19 existing `Worst {` literals set `ev: 0`; only event-produced
   latch-check candidates set it. `trace_path` walks event predecessors
   when `ev > 0`, scalar predecessors otherwise — a cone endpoint's
   event chain terminates at a seed event decoded via `origin`
   (decision 1's ordinal encoding).

6. **Partitioned compose carries events per class.** `class_events[ci]`
   parallels `class_states[ci]`; a `union_events` table is merged next
   to `merged` (~L5745) via `merge_event` so `u16::MAX`-tagged traces
   resolve. Origins are class-independent (seed enumeration ignores
   `allowed`), so cross-class `merge_event` dedup is exact.

7. **`xdomain_defer` runs per event.** For each event, materialize a
   `PinTimingState` holding only that event's `(pin, pol)` fields and
   call `xdomain_defer` — deferring events contribute no candidates.
   This is *more* precise than today's whole-state defer (which unions
   foreign bits across both polarities); on cone pins the per-launch
   pairing is the intended `mc-xdomain` semantics. Non-cone endpoints
   keep the scalar call.

8. **`eval_setup` slew reuse stays as-is.** The latch non-monotone
   re-check at ~L7357 already reuses `s.slew_*` per corner; per-event
   scoring feeds each event's own slews into the same helper — no new
   slew plumbing. The v0.17.2-rev-2 slew-reuse fix named in the spec is
   already landed; verify, don't redo.

9. **Version `0.17.3` → `0.17.4`.** `Cargo.toml` already reads
   `0.17.3` (the prior task's bump landed); this bug fix takes the next
   patch per AGENTS.md §5, in the same commit as the functional change.

## Revision R1 — corner completeness at net boundaries (review MEDIUM 1)

`PinTimingState::reached(pol)` tests only `arrival_max[pol] > -INF`
(~L154). The landed net stage (~L3749–3764) nests the driver-event
shift inside `driver_state.reached(RISE) || reached(FALL)`, so a
driver whose events are **min-only** — `arrival_max = -INF`,
`arrival_min` finite — takes the `slew_reached` slew-only branch and
its events never cross the net.

The case is reachable, not hypothetical: `prepare_sta`'s port seeds
compute `arr_max`/`arr_min` from separate clock-row anchor sets
(`anchors[1]`/`anchors[0]`, ~L3074–3091), so a `-min`-only
`set_input_delay`/clock anchoring yields `arr_max = -INF` with
`arr_min` finite, and `eval_seed_events` seeds that corner (its gate
at ~L3638 admits any corner with a finite side). Arc propagation then
carries it: both arrival corners advance unconditionally and
sentinels survive (`-INF + d = -INF`), and the arc-leg event loop
(~L3833) runs *before* the `borrow_disabled || !reached → merge_slew;
continue` scalar gate (~L3882) — a min-only src passes the earlier
`!reached && !slew_reached → continue` (~L3806) on `slew_reached`
(seeds merge slew unconditionally) and its events propagate. The net
stage was the only propagation point still gated on the scalar max
corner — asymmetric with arc legs.

Borrow arms need no change: the per-event launch gate
`e.arrival_max <= open - unc_e → continue` (~L3952) already skips
min-only events (`-INF <= finite`), which is correct — a borrow
launch is max-half by construction (`arrival_min = +INF` on the dst
event). Min-only events matter only as *through* arrivals feeding
downstream cone logic and min-side endpoint scoring.

**Fix (api.md §4):** hoist the driver-event shift above the
`reached`/`slew_reached` split, still inside the `pin_driver`
resolution + `!clock_net` guard, gated on `borrow_cone[p]` and a
non-empty `events[drv]`; `is_port` is computed once and shared with
the scalar branch. `events_changed` is set when the driver event
list is non-empty so a pin whose only update is events still writes
back. Scalar `sink_state_with_wire`/`slew_sink` are untouched — the
scalar min-corner drop at net boundaries is pre-existing scalar
behavior (the same `reached` gate), out of scope; the event table is
the refinement layer and must not inherit the scalar's gate.

**Evidence:** the census prints a `min_only` event count
(`arrival_max == -INF && arrival_min < +INF`) per fixture. If it is
nonzero on `latch_parasitic`/`latchscale`/`latch_borrow`, the fix is
exercised and any endpoint deltas are recorded; if zero everywhere,
the fix is named defensive-consistency-with-arc-legs, not a
measured correction (`census.md`, `results.md`).

## Revision R1 — `merge_event` cap bound for `cap < 6` (review LOW)

The forced keep-set collects the arg-extreme event of each of six
fields *before* the ranked fill, and the fill loop's
`keep.len() >= cap → break` can only stop *adding* — it never
shrinks. With `cap < 6` a `(pin, pol)` slot keeps up to 6 events,
violating the cap contract and making the census's cap=4 demand
probe over-report retention. Latent today (`EVENT_CAP = 8`, census
`usize::MAX`) but the contract must hold for every `cap`.

**Fix (api.md §1):** after the keep-set + ranked fill, truncate
`keep` to `cap` entries in construction order — the six field picks
in `{arrival_max, arrival_min, dly_max, dly_min, slew_max,
slew_min}` order first, then ranked-fill entries. Field order is
the priority: arrival extremes outrank delay extremes outrank slew
extremes, matching what the scalar borrow merge and endpoint scoring
consume most. Consequence, documented on the constant and in
`merge_event`'s doc comment: the *unconditional* all-six-extremes
retention guarantee holds only for `cap >= 6`; `EVENT_CAP = 8`
satisfies it, and the cap-retention test (which runs at
`EVENT_CAP`) is unaffected.

## Invariants the implementation must preserve

- Scalar outputs are bit-identical through the propagation phase
  (steps 1–3 gates): events are write-only side data until step 4.
- `events[p]` is seeded once in `eval_seed_events` and only ever grows
  by `merge_event`; per-pin visit order is the existing levelized
  walk, so event tables are deterministic.
- Cap pruning never drops a per-field extreme at the pin where it is
  extreme (the ≤6-event keep-set above). Capped vs uncapped scalar
  equality is verified by test on `latch_parasitic`, not assumed —
  see the honest limit above.
- Events are *not* expected to reproduce scalar extremes: scalar arc
  legs evaluate `driver_response` at the src pin's global `slew_max`,
  while each event evaluates at its own launch's slew — per-launch
  (arrival, slew) pairing is exactly the refinement events add. Do not
  assert `max(events.arrival_max) == state.arrival_max`; assert the
  cap-retention equality instead (`tests.md`).
- Every `sta_edge` fixture outside `latch_parasitic` is untouched:
  non-cone pins never allocate events; cone pins outside
  `latch_parasitic` (e.g. `latch_borrow`, `latchscale`) change only
  where the borrow cone exists — `latch_borrow`/`latchscale` deltas are
  expected and recorded, not gated to zero.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `kurena/tasks/sta-latch-borrow-prop/design/` (read-only prior design
  this implements)
- `kurena/tasks/sta-borrow-event-prop/design/`
