# sta-latch-borrow-prop — Tests

## Strict golden tests (the gate)

- `test_sta_edge_latch_parasitic_zero_wire` and
  `test_sta_edge_latch_parasitic_spef`
  (`analysis.rs` ~L13334-13368) currently carry
  `#[ignore = "latch-Q borrow-launch propagation diverges from OpenSTA
  (docs/results.md)"]` with docstrings naming the residual.
- Un-ignore both if the fix lands inside `Tol::STRICT`; otherwise keep
  them ignored and extend
  `test_sta_edge_latch_parasitic_golden_subset` (~L13370+) with the
  newly-agreeing `(endpoint, field-set)` rows, recording before/after
  mismatch counts (baseline 27 zero-wire / 101 SPEF).
- The `pulse_width` count residual (we emit 22 rows vs OpenSTA's 21) is
  a separate named residual: fix only if the probe shows it shares the
  borrow-propagation root cause; otherwise keep it named in the test
  docstring and `docs/results.md`.

## Regression matrix (must stay green, unmodified goldens)

- `sta_edge/latch_borrow`: `latch_borrow_ideal`, `latch_borrow_propagated`,
  `delay_max`, `delay_min`, `delay_ln`, `delay_from`, `delay_allregs`,
  `delay_prop` (~L12935-13030) — the borrow engine's own fixture; any
  movement here is a regression.
- `sta_edge/non_dlxtn_latch`, `clock_gate` (ideal+propagated),
  `min_pulse_width` (ideal+propagated+viol), `async_reset` (all
  `delay_*`), `async_fall`, `async_fall_chain`, `async_arcs`,
  `propagated_clock`, `hold_violation`, `timing_derate`,
  `resistor_loop`, `clock_uncertainty`.
- `test_sta_edge_latch_parasitic_icg_latches_spef` and
  `test_sta_edge_latch_parasitic_golden_subset` stay active; update the
  subset lists only with measured evidence.
- Workspace: `cargo test --workspace --profile verify`,
  `cargo clippy --workspace -- -D warnings`.

## New coverage to add (small, in `analysis.rs` tests)

- A unit-level determinism check that the event cap overflow policy is
  order-independent (same fixture run twice -> byte-identical report).
- If the probe finds a minimal reproducer smaller than
  `latch_parasitic` (e.g. two latches + one FF), add it as a
  `sta_edge/` case with its own `generate_ref.sh` golden — only if it
  isolates the bug; otherwise rely on the existing fixture.

## Files

- `crates/grus-eda-core/src/sta/analysis.rs`
- `tests/designs/sta_edge/latch_parasitic/`
- `kurena/tasks/sta-latch-borrow-prop/design/`
