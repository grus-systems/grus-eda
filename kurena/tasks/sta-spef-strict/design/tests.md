# sta-spef-strict — tests & gates

## Strict `latch_parasitic` tests

Live tests (already `*_pinned` twins vs
`latch_parasitic.reference.pinned.json`):

- `test_sta_edge_latch_parasitic_zero_wire_pinned`
- `test_sta_edge_latch_parasitic_spef_pinned`
- `test_sta_edge_latch_parasitic_icg_latches_spef`
- `test_sta_edge_latch_parasitic_golden_subset`
  (`ZERO_WIRE_FULL`/`SPEF_FULL`/`MAX_ONLY` lists, `GATE_*`
  tolerances)
- `assert_u_la3_d_max_arr` — borrow-collapse guard, must stay exact.

Per-step gates are in `steps.md`. After each fix step, diff our
report against **both** `reference.json` (OpenSTA golden) and the
current pinned file: fields that move toward the golden are
progress; fields that move away are regressions to root-cause
before continuing.

## Field-count accounting (acceptance)

Baseline: **19 zero-wire / 98 SPEF** strict failures vs
`reference.json` (the `failures.len()` count from
`assert_sta_edge_reference`, including `pulse_width` count + rows,
`hold_violations`, aggregates). Report before/after per mode in
`docs/results.md`; every moved field gets a root-cause line. A
field that was pinned and now matches golden must be named as
fixed, not silently dropped.

## Census / determinism

- `borrow_cone_census*` tests (~L14981+): re-run after any
  `ArrivalEvent`/`merge_event`/seed-mask change; event counts,
  `EVENT_CAP` demand, and `min_only` counters must not regress.
  Cap-sensitivity probe (`cap = usize::MAX` vs `EVENT_CAP`) stays
  available.
- Determinism: existing determinism tests plus a twice-run diff of
  `run_sta_detail` on `latch_parasitic` both modes.

## Regression surface

- All `sta_edge/*` fixtures (`compare_sta_edge` STRICT/GCD/etc.
  tolerances) — especially anything with input-port-launched
  endpoints if `par_min`/`par_max` masks change, and anything with
  ICG cells if the pulse gate lands (row counts).
- Design-level STA goldens: gcd / picorv32 / aes / ibex / jpeg —
  SPEF and propagated variants. `par_min = 3` on port seeds is the
  widest-blast-radius change; treat a single moved field anywhere
  as a stop-and-diagnose, not a tolerance bump.
- `sta_pin_slews`/`slew_eval` paths ignore `outcome.events` but
  share `prepare_sta`/`propagate_clock` — the workstream-C fix must
  not move slew-parity fixtures (`assert_pin_slew_parity` cases).

## Verification commands

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- Fixture re-pin (only if residual genuinely remains):
  `tests/designs/sta_edge/latch_parasitic/generate_pinned.sh`
- OpenSTA reference (never regenerated unless inputs change):
  `generate_ref.sh` in the same dir.

## Probe-artifact hygiene

Step-1 instrumentation is temporary: revert before the first
functional commit; only the harvested tables persist, in
`docs/results.md`.
