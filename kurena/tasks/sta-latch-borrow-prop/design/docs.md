# sta-latch-borrow-prop — Docs updates

- `docs/results.md`: new dated entry recording (a) probe transcripts and
  census numbers, (b) before/after strict `failures` counts (baseline
  27 zero-wire / 101 SPEF), (c) WNS/TNS/hold deltas vs OpenSTA per mode,
  (d) `u_la3/D`-class arrival before/after, (e) `sta.eval.walk` timing
  and borrow iteration count (x1 expected), (f) the named residual if
  the strict tests stay ignored.
- `docs/e3-sta.md`: update the latch/borrow paragraph — per-launch-event
  arrival state on the borrow cone replaces the single-extreme clamp;
  note the `eval_setup` min-extreme slew pairing is retained.
- `docs/status.md`: E3 row — move the `latch_parasitic` strict-test
  residual from "open" to "fixed" if un-ignored, or keep it open with
  the narrowed residual and before/after counts.
- `kurena/tasks/sta-latch-borrow-prop/design/`: these docs are the
  design record; no other files under `kurena/` are touched.

## Files

- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `kurena/tasks/sta-latch-borrow-prop/design/`
