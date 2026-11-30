# sta-latch-parasitic — Test wiring (no new library API)

All changes land in the `#[cfg(test)]` module of
`crates/grus-eda-core/src/sta/analysis.rs` next to the existing
`test_sta_edge_latch_borrow_*` block (~line 12988). Reused helpers:
`design_dir`, `sky130_hd`, `load_liberty`, `load_tech_db`,
`parse_def`, `load_sdc`, `crate::readers::load_spef`,
`crate::sta::spef_parasitics`, `run_sta_detail`, `within_tolerance`,
`compare_sta_edge`, `Tol::STRICT`.

## 1. Golden comparisons (2 tests)

```rust
#[test]
fn test_sta_edge_latch_parasitic_zero_wire() {
    compare_sta_edge(
        "latch_parasitic",
        "latch_parasitic/latch_parasitic.def",
        "propagated.sdc",
        None,
        "zero_wire",
        Tol::STRICT,
    );
}

#[test]
fn test_sta_edge_latch_parasitic_spef() {
    compare_sta_edge(
        "latch_parasitic",
        "latch_parasitic/latch_parasitic.def",
        "propagated.sdc",
        Some("latch_parasitic.spef"),
        "spef",
        Tol::STRICT,
    );
}
```

`compare_sta_edge` already asserts endpoint-count equality, all eight
per-endpoint fields at the strict tolerances, `setup_violations`/
`hold_violations` exactly, and `pulse_width` rows when the golden
carries the key.

## 2. Dedicated checks test

`test_sta_edge_latch_parasitic_icg_latches_spef` — loads the same
inputs the way `compare_sta_edge` does, runs `run_sta_detail` twice
(with and without `spef_parasitics`), and asserts:

- **dlclkp mapped & modeled**: `report.skipped.unmapped_cells == 0` and
  `unmodelled_latch_cells == 0` (every instance including `u_icg` and
  all five latch shapes resolved). `cell_driven_clock_nets == 0` under
  the propagated clock (the `gclk_net` branch propagated).
- **No unexplained arc loss**: `unsupported_arcs`,
  `latch_arcs_dropped`, `recognized_check_arcs` are empty — or, if a
  residual appears, the test names it via `skipped.nonzero()` in the
  failure message and the count is recorded in `docs/results.md`
  (adjust the assert to the measured, named set — never silently).
- **Latch-dominant census**: ≥10 golden endpoint pins match `u_l*/D`
  (borrow-active endpoints), ≥2 match `*/RESET_B`, ≥1 matches `*/Q_N`
  driven latch — proves borrowing is the common case, not an edge case.
- **`u_icg/GATE` present** in `report.endpoints` (the ICG enable check
  timed, not skipped).
- **Coupling-cap nonzero proof** on the designated victim endpoint
  (e.g. `u_lc/D` — final name fixed by the DEF):
  - ours: `|max_arr_ns(spef) − max_arr_ns(zero)| > 0.02`;
  - golden: same-field delta between the `spef` and `zero_wire` modes
    of `latch_parasitic.reference.json` has the same sign and exceeds
    `0.02` — i.e. OpenSTA's own numbers show the coupling firing, so
    the strict comparison is honest;
  - the actual deltas (ours + OpenSTA) get written into
    `docs/results.md`.

## 3. Iteration/wall-time record (not a test)

Measured once via the CLI per `probe.md` P5
(`GRUS_PHASE_TIMING=1 … sta --spef …`): record wall ms and the
`sta.eval.walk` phase `x<count>` (expected `x1` — no latch-D
re-convergence iteration exists; the levelized walk handles borrow
edges inline and `D -> Q` cycles are rejected). Numbers go in
`docs/results.md` only — no timing assert in the test suite.

## 4. `pulse_width` fallback

If P2 shows OpenSTA emits pulse rows our model doesn't reproduce (or
vice versa), the descope path is: drop the `pulse_width` array from
`generate_ref.sh`'s emit (or emit `[]`), regenerate the golden, and
name the uncovered family + counts in `docs/results.md`. The endpoint
comparison is unaffected. Do NOT keep a divergent `pulse_width` golden
— an uncompared family is honest only when named.
