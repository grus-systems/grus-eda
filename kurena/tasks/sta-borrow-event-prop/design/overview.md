# sta-borrow-event-prop — overview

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

- `crates/grus-eda-core/src/sta/analysis.rs` — all code and unit tests.
- `Cargo.toml`, `Cargo.lock` — workspace version bump `0.17.3` →
  `0.17.4` (patch; bug fix, per AGENTS.md §5) in the functional commit.
- `docs/results.md` — census table, per-fixture deltas, wall time,
  residual lineage.
- `docs/e3-sta.md`, `docs/status.md` — latch/borrow paragraph and E3
  row updates (`docs.md`).
- `tests/designs/latchscale/` — census reads the committed
  `s1.placed.def` + `measure.sh`; no fixture edits expected.
- `tests/designs/sta_edge/latch_parasitic/` — read-only reference;
  `probe_borrow.txt` already committed by the prior task.
- `kurena/tasks/sta-borrow-event-prop/design/` — these documents.
