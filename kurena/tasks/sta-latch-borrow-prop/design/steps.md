# sta-latch-borrow-prop — Steps

> **Status (2026-12-01, IMPLEMENTATION):** steps 1–2 done — probe
> transcripts committed (`latch_parasitic/probe_borrow.{tcl,txt}`),
> baseline + root cause in `docs/results.md` (2026-12-01 entry). Step 3
> escalated per step 7: the fix is per-launch-event arrival state
> through the borrow cone (propagation + endpoint scoring + partitioned/
> trace plumbing, ~`ArrivalEvent` design in `mechanism.md`/`api.md`) —
> larger than one ticket. No code landed; strict tests stay `#[ignore]`d.
> A follow-up ticket should implement `mechanism.md`'s fix shape against
> the now-confirmed semantics.

1. **Probe** (`probe.md`): run the OpenSTA `report_checks` /
   `report_pulse_width_checks` transcripts and the our-side borrow-edge
   census on `latch_parasitic` (zero-wire + SPEF) and size the cone on
   `latchscale`. Commit transcripts under
   `tests/designs/sta_edge/latch_parasitic/probe_*.txt`.
2. **Baseline measurement**: record the current strict `failures`
   counts (27 zero-wire / 101 SPEF — re-measure, do not trust the
   summary), WNS/TNS/hold deltas vs golden, `u_la3/D`-class arrivals,
   and `sta.eval.walk` timing for both modes. Store in
   `docs/results.md` as the "before" row.
3. **Implement** per `api.md`, smallest correct increment first:
   - event state + borrow-cone mask;
   - per-event borrow arm;
   - endpoint scoring through `eval_setup`;
   - `trace_path`/`class_states` plumbing.
   If the probe says mask-keyed extremes (`(par, dom)` or
   `(par, crcr, dom)`) suffice, take that smaller representation
   instead of full `ArrivalEvent` records (`mechanism.md` fallback).
4. **Fixture gate**: run the two `#[ignore]`d strict tests
   (`test_sta_edge_latch_parasitic_zero_wire`,
   `test_sta_edge_latch_parasitic_spef`). If green inside `Tol::STRICT`,
   remove the `#[ignore]`s and update their docstrings. If a small
   residual remains, re-pin via the named-subset mechanism used by
   `test_sta_edge_latch_parasitic_golden_subset` and record before/after
   field-mismatch counts with lineage — never edit
   `latch_parasitic.reference.json` by hand.
5. **Regression gate**: `latch_borrow` (all `delay_*.sdc` variants),
   `non_dlxtn_latch`, `clock_gate`, `min_pulse_width`, `async_*`,
   `propagated_clock`, `hold_violation`, `timing_derate`,
   `resistor_loop`, `clock_uncertainty` — every `sta_edge/*` fixture must
   stay green; a moved golden is a regression to investigate, not
   re-pin. Then `cargo test --workspace --profile verify` and
   `cargo clippy --workspace -- -D warnings`.
6. **Measure + record**: after counts, WNS/TNS/hold deltas,
   `u_la3/D`-class arrival check (must no longer be ~2x late), wall time
   and borrow iteration count (`sta.eval.walk` x1 expected). Update
   `docs/results.md` (dated entry), `docs/e3-sta.md` latch section, and
   the E3 row in `docs/status.md`.
7. **Escalation**: if step 3 cannot land inside this ticket (event state
   cannot be bounded, or the probe shows a required-time pull model),
   stop with the census/probe evidence, land only the smallest correct
   increment, name the residual precisely, and re-pin the strict tests
   with lineage rather than half-fixing silently.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `tests/designs/sta_edge/latch_parasitic/`
- `docs/results.md`
- `docs/e3-sta.md`
- `docs/status.md`
- `Cargo.toml`
- `Cargo.lock`
- `kurena/tasks/sta-latch-borrow-prop/design/`
