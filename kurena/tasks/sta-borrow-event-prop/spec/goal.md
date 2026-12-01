# sta-borrow-event-prop: implement per-launch-event arrival state

`sta-latch-borrow-prop` localized the latch-Q borrow-launch bug and
landed the full design (`kurena/tasks/sta-latch-borrow-prop/design/`:
`mechanism.md` root cause, `api.md` code shape, `steps.md` plan,
`probe.md`/`probe_borrow.txt` evidence). The defect: `PinTimingState`
keeps two arrival extremes per pin, which is exact for combinational
logic but collapses per-launch-event state across a latch borrow
boundary — OpenSTA scores each startpoint path against its own
"time given to startpoint" budget, and the borrow clamp
`min(D_arr, open + pulse − unc − setup)` is non-monotone in the
extremes it reads. Measured on `latch_parasitic`: `u_la3/D` max
arrival ours 4.251 ns vs OpenSTA 2.130 ns (~2× late), strict golden
mismatches 27 fields (zero-wire) / 101 (SPEF), `wns_max` −0.70 vs
−0.31, SPEF `hold_violations` 2 vs 0.

## Scope

1. **Borrow-cone census first** (design `probe.md`/`steps.md` step
   1): instrument/count distinct arrival events per (pin,
   polarity) on the borrow cone for `latch_parasitic` (zero-wire +
   SPEF) and size the cone on `latchscale`; record the census in
   `docs/results.md`. This validates the cone bound and sizes
   `EVENT_CAP` before the restructure lands.
2. **Implement the design.** `ArrivalEvent` side table inside
   `eval_sta` on `borrow_cone` pins only (`api.md` §1-2): dense
   `origin` ids, `merge_event` same-origin reduction, `EVENT_CAP`
   per (pin, transition) with the deterministic worst-slack
   pruning that always retains numeric extremes. Borrow arm
   (~L3467-3584) iterates the arriving event set instead of the
   single max extreme; endpoint scoring consumes events on cone
   pins. Non-cone pins and every non-latch path stay on the
   scalar two-extreme state — no serialization, no public API
   change.
3. **Gate honestly.** Un-ignore the two `compare_sta_edge`
   strict tests if the fix lands inside fixture tolerance;
   otherwise re-pin with lineage and record before/after
   mismatch counts (baseline 27/101). `latch_borrow`,
   `non_dlxtn_latch`, `clock_gate`, `latch_parasitic`'s active
   `golden_subset`, and every other `sta_edge/*` fixture must
   stay green — moved fixtures are regressions to investigate.
   Also fix `eval_setup`'s min-extreme `late_time` slew reuse if
   it shares the root cause (named adjacent low in the spec).
4. **Measure.** Before/after field-mismatch counts, WNS/TNS/hold
   deltas vs OpenSTA, sta wall time (borrow iteration count if
   instrumented). If `EVENT_CAP` pruning loses accuracy on
   `latchscale`, say so with numbers rather than raising the cap
   silently.

## Hard constraints

- OpenSTA is the reference — no tuning to our own output.
- Determinism preserved; events are internal to `eval_sta`,
  never serialized.
- If the cone census shows the event count is unbounded in
  practice, land the smallest correct increment and name the
  residual — do not half-fix silently.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs` (PinTimingState
  consumers, borrow arm ~L3467-3584, `eval_seed_events`,
  `prepare_sta` cone computation)
- `crates/grus-eda-core/tests/` sta_edge wiring (un-ignore /
  re-pin)
- `tests/designs/sta_edge/latch_parasitic/` (reference stays
  OpenSTA-generated — never hand-edit)
- `docs/results.md`, `docs/e3-sta.md`, `docs/status.md` (E3 row)
