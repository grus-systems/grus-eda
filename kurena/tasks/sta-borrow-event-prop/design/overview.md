# sta-borrow-event-prop — overview

## Status — base implementation committed, revision pending

The feature work of this design **already landed** on this branch in
`d23c086` (feat, v0.17.4), `ff583c1` (slack-tie fix + re-pin,
v0.17.5) and `ce2a6d2` (coverage/determinism/cap-sensitivity tests +
measurements): `borrow_cone`, `ArrivalEvent`/`merge_event`/
`EVENT_CAP = 8`, `eval_seed_events`, per-event propagation through
net wire shifts, ordinary arcs and the borrow arm, per-event endpoint
scoring with `Worst.ev`, partitioned `class_events`/`union_events`
trace plumbing, the `*_pinned` strict tests, and the
`docs/results.md`/`e3-sta.md` entries. The named symptom is fixed
exactly (`u_la3/D.max_arr_ns` 4.251 → 2.1301377 vs golden 2.130138)
and verify is green. The card was rejected on review — two mediums
plus lows. Everything marked **R1** below is the remaining work;
the original plan text is kept as the record of what landed.

## Review memo → revision items (R1)

1. **MEDIUM — net-stage event propagation gated on the scalar max
   corner** (`analysis.rs` ~L3749–3764): the driver-event shift sits
   inside `driver_state.reached(RISE) || reached(FALL)`, and
   `reached()` tests only `arrival_max`. A driver holding min-only
   events (`arrival_max = -INF`, `arrival_min` finite — reachable
   from port seeds with `-min`-only clock-row anchors) falls into the
   `slew_reached` slew-only branch and its events never cross the
   net, while arc legs propagate the same events before their
   `!reached` scalar gate. Fix: hoist the event shift above the
   `reached`/`slew_reached` split inside the same `pin_driver` +
   `!clock_net` guard; scalar branches unchanged. Evidence: a
   `min_only` event counter in the census (`mechanism.md` R1,
   `census.md`, `api.md` §4).
2. **LOW — `merge_event` cap contract violated for `cap < 6`**
   (~L306–356): the forced keep-set (≤6 arg-extremes) is retained
   before the ranked fill and never truncated, so a `(pin, pol)`
   slot can keep up to 6 events under `cap = 4` — the census's own
   cap-demand probe misreports. Fix: enforce `keep.len() <= cap`,
   truncating the keep-set in field order; the unconditional
   six-extreme guarantee is documented as requiring `cap >= 6`
   (`EVENT_CAP = 8` unaffected). Unit test at `cap = 4` (`api.md`
   §1, `tests.md`).
3. **LOW — census `borrow_src` class mislabeled** (~L14996–15001):
   `latch_borrow.keys().map(|&(_, q)| q)` yields the Q (dst) pin,
   not the D source — and latch-D check pins already cover D pins.
   Fix: classify on `latch-D` / `borrow-Q` / `other` and re-run the
   census (`census.md`).
4. **LOW — census entry in `docs/results.md` condensed**: missing
   mean/p50/p99, histogram, cap-demand `{4,8,16,32}` and
   uncapped-vs-capped `eval_ms` — all already printed by the census
   tests via `--nocapture`. Paste the complete tables, not a
   summary (`docs.md`, `census.md`).
5. **MEDIUM — `docs/status.md` stale**: the E3 row and the
   Last-updated chain still reflect v0.17.3; the landed work
   (v0.17.4–v0.17.5), the `*_pinned` strict-test status and the
   named residual must be recorded (`docs.md`).
6. **SPEF residual ruling**: the remaining strict fields are
   different root causes — min/hold-side launch pairing
   (`par_min`/`dom_min` fallback picks a different launch than
   OpenSTA per-path scoring) and the pre-existing SPEF gated-clock
   slew divergence — explicitly **not** this ticket's
   borrow-propagation scope. Name them as the follow-up in
   `docs/results.md` and the `status.md` E3 residual cell rather
   than letting them read as absorbed (`docs.md`).

## Revision decisions recorded

- **Events propagate across nets whenever they exist**, matching
  arc-leg semantics: the net-stage shift is gated on cone membership
  + non-empty driver events, never on the scalar `reached()` max-
  corner test. Scalar `sink_state_with_wire`/`slew_sink` branches
  are untouched — the scalar min-corner drop at net boundaries is
  pre-existing scalar behavior, out of scope; the event table is
  the refinement layer and must not inherit the scalar's gate.
- **`merge_event` keeps `cap` as a hard bound**: when `cap < 6` the
  forced keep-set is truncated in field order
  (`arrival_max, arrival_min, dly_max, dly_min, slew_max,
  slew_min` — arrival extremes outrank delay outrank slew); the
  unconditional all-six-extremes retention guarantee holds only for
  `cap >= 6`. `EVENT_CAP = 8` is unaffected.
- **Census classes reflect where events live**: `borrow-Q` (the
  `latch_borrow` dst pins) is the fan-in class; the D-source class
  is dropped as identical to `latch-D` (verified by a printed
  subset count).
- **Honest docs, not summary docs**: `results.md` gets the full
  census print and an itemized revision block; `status.md` gets the
  E3 row clause + Last-updated chain entry.
- **Version `0.17.5 → 0.17.6`** — patch, riding the first functional
  commit of the revision (AGENTS.md §5).

Implement per-launch-event arrival state on the STA borrow cone, per the
design committed under `kurena/tasks/sta-latch-borrow-prop/design/`
(`mechanism.md`, `api.md`, `steps.md`, `probe.md`). That task localized the
`latch_parasitic` latch-`D` launch-latency residual to the single-extreme
scalar arrival collapsing multiple latch-enable launch events into one
vertex, and specified the fix: an `ArrivalEvent` side table on cone pins
that keeps per-launch arrivals, consumed by borrow-arm propagation and
latch-`D` endpoint scoring. This ticket lands that design.

New versus the prior plan: the borrow-cone **census runs first** and
sizes `EVENT_CAP` from measured data (`census.md`), and the strict
`latch_parasitic` tests are un-ignored or honestly re-pinned against the
OpenSTA golden (`tests.md`).

## Why a side channel, not a wider state

`PinTimingState` keeps two extremes per transition. On the borrow cone a
latch `Q` carries one arrival per latch-enable launch (one per `D`
arrival event), and OpenSTA's `BorrowDelay` vertex evaluates every one —
the golden `probe_borrow.txt` shows 4–8 distinct startpoint paths per
`u_la3/D`-class endpoint that our scalar collapse merges into two
extremes, producing the phantom `-0.701 ns` slack and the `u_la3/D`
`4.251 ns` vs `2.130 ns` arrival gap. `ArrivalEvent` records
`(origin, pol)`-keyed arrivals so endpoint scoring and the borrow arm
see the same launch set OpenSTA does.

## Approach: census → propagation → consumers → gates

1. **Census + propagation, scalar-invariant** (`steps.md` steps 1–3).
   Build `borrow_cone`, `ArrivalEvent`, `eval_seed_events`, and event
   propagation through arcs, nets, and the borrow arm — while every
   scalar consumer still reads `PinTimingState`. The borrow arm's
   scalar merge stays the collapsed single-launch form, so all outputs
   are byte-identical to today and every gate stays green. This commit
   is also the census instrument: `eval_sta` takes an `event_cap`
   parameter so the census can run uncapped.
2. **Consumers** (`steps.md` steps 4–6). Scalar borrow merge switches to
   per-event launches (scalar `arrival_max` becomes the true vertex
   max — required for non-cone consumers like FF-`D` endpoints);
   `collect_endpoints` scores per event on cone pins; `Worst.ev` +
   `trace_path` event replay; `run_sta_partitioned` carries
   `class_events`/`union_events`.
3. **Gates + measurement** (`steps.md` steps 7–8). Un-ignore or
   re-pin the strict `latch_parasitic` tests against residuals;
   record WNS/TNS/hold/endpoint deltas and wall time in
   `docs/results.md`; `cargo test --workspace --profile verify`,
   clippy `-D warnings`, all other `sta_edge` fixtures green.

Each numbered step is a committable unit; `steps.md` gives the gates
between them and the escalation rules (cap blowup, residual beyond the
named `eval_setup` slew reuse, determinism failures).

## What stays unchanged

- Public API: `run_sta*`, `sta_pin_slews`, `StaReport`, `StaDetail` —
  events are internal to `eval_sta`/`collect_endpoints`/`trace_path`.
- Scalar `PinTimingState` semantics everywhere outside the borrow arm;
  on cone pins the scalar state still merges *all* arrivals (it remains
  the true max/min over launches once step 5 lands).
- `slew_eval` — slew-only, borrow legs unchanged; events carry slew
  fields for endpoint constraint evaluation only.
- Non-cone pins take the identical scalar code path — the regression
  guard for every other `sta_edge` fixture.
- `tests/designs/sta_edge/latch_parasitic/reference.json` — OpenSTA
  output, never hand-edited; the strict tests either go green against
  it or the residual is re-pinned with lineage (`tests.md`).

## Acceptance mapping

- Census in `docs/results.md`: events per `(pin, pol)` on
  `latch_parasitic` zero-wire + SPEF, cone size on `latchscale`,
  `EVENT_CAP` justified by data — `census.md`, `steps.md` steps 1 and 3.
- `ArrivalEvent` side channel per prior `mechanism.md`/`api.md`:
  cone membership, origin ids, `merge_event`, cap pruning retaining
  extremes; borrow arm and endpoint scoring consume events on cone
  pins only — `api.md`, `mechanism.md`.
- Strict `latch_parasitic` tests green or residual re-pinned with
  lineage; WNS/TNS/hold deltas + wall time recorded; all other
  `sta_edge/*` fixtures + `cargo test --workspace --profile verify` +
  clippy `-D warnings` green — `tests.md`, `docs.md`.

## Files

Revision (R1) touches a subset of the original set:

- `crates/grus-eda-core/src/sta/analysis.rs` — `merge_event` cap
  truncation, net-stage event hoist, census class split + `min_only`
  counter, `merge_event` cap=4 unit test.
- `Cargo.toml`, `Cargo.lock` — `0.17.5` → `0.17.6` with the first
  functional commit.
- `docs/results.md` — full census tables (uncapped + capped wall
  time), itemized revision block, SPEF residual named as follow-up.
- `docs/status.md` — E3 row clause + Last-updated chain (R1 item 5).
- `docs/e3-sta.md` — touch only if R1 changes recorded behavior.
- `kurena/tasks/sta-borrow-event-prop/design/` — these documents.

Original plan files (all landed, listed for the record):
`crates/grus-eda-core/src/sta/analysis.rs`, `Cargo.toml`,
`Cargo.lock`, `docs/results.md`, `docs/e3-sta.md`,
`docs/status.md`, `tests/designs/latchscale/`,
`tests/designs/sta_edge/latch_parasitic/` (reference + pinned files,
read-only), `kurena/tasks/sta-borrow-event-prop/design/`.
