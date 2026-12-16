# Test design — parser units, selection units, fixture integration

Scope: `crates/grus-eda-core/src/readers/liberty.rs` test module,
`crates/grus-eda-core/src/sta/analysis/tests.rs`, and the
`interner.rs`/`analysis/tests.rs` struct-literal field additions.

## Struct-literal ripples (compile-forced)

- `interner.rs` ~L166–212: add `min_period: None` to `LibPin`
  literals, `when: None` to `LibTimingArc` literals.
- `analysis/tests.rs` ~L4620: add `min_period: None` to the `LibPin`
  literal.

## Selection-rule unit tests (`analysis/tests.rs`)

`select_min_period_required`, `min_period_usable_rise`, and
`min_period_arc_has_non_scalar` are pure functions over `&LibDb` +
arc indices. Build a `LibDb` per case with
`parse_liberty_bytes` on a minimal library string (an `ff()`-style
sequential cell with `clock()` pins and `timing()` blocks — mirror
the shapes `patch_min_period.py` emits). Locate arc indices via
`lib.cells[..].arc_offset..+arc_count`. Cases:

1. **Arc beats larger attr**: pin `min_period : 0.7`, one self-related
   arc `rise_constraint` scalar 0.5 → `Some(0.5)`.
2. **`when` grouping**: arcs 2.950@`!D`, 2.900@`D`, 2.850@`!D` (in
   library order) → `Some(2.9)`; and 0.950@`!D`, 0.900@`D` →
   `Some(0.9)` — first arc of last distinct group.
3. **First-per-group**: two arcs with identical `when` text
   (0.950@`!D` then 0.900@`!D` — probe-measured mechanics, not
   committed-fixture evidence) → `Some(0.95)`; document in the test
   comment that this corner is unmeasured.
4. **Empty `when` group**: arcs with no `when` plus a `when:"D"` arc —
   unconditional arcs form one group keyed `None`; last group wins by
   first-occurrence order.
5. **Attr fallback**: only `fall_constraint` arcs + `min_period :
   1.1` → `Some(1.1)` (rise table absent → attr).
6. **No usable rise, no attr**: fall-only arcs, `min_period` absent →
   `None`.
7. **Both-table arc**: `rise_constraint` 0.9 + `fall_constraint` 0.8 +
   attr 1.0 → `Some(0.9)` — rise table wins; the test comment notes
   rise-vs-max(rise,fall) is not distinguished by the fixture.
8. **Non-scalar rise excluded**: `rise_constraint(lut)` multi-value →
   not usable → attr fallback; `min_period_arc_has_non_scalar`
   returns true.
9. **Non-scalar fall counted, rise still usable**: scalar rise +
   non-scalar fall → usable, `has_non_scalar` true.

`min_period_arc_has_non_scalar` cases fold into 8–9.

## Fixture integration tests (`analysis/tests.rs`)

### Helpers

```rust
/// Run `patch_min_period.py --variant <v>` against the committed
/// sky130 library into a per-variant tempdir; returns the patched
/// `.lib` path. Cached in a `OnceLock<Mutex<BTreeMap<String,
/// PathBuf>>>` so the 16 runs share 4 patched libraries.
fn min_period_lib(variant: &str) -> PathBuf

/// Load patched lib + `min_period.def` + one fixture SDC, run STA.
fn min_period_run(variant: &str, sdc_stem: &str) -> StaReport
```

Details:

- Fixture dir: `design_dir("sta_edge").join("min_period")` — same
  `require()`-style loud-failure convention as `sta_edge_run`
  (`patch_min_period.py`, `min_period.def`, the four `.sdc` files,
  and `min_period.reference.json` are all `require`d; missing inputs
  panic, never skip).
- `python3` is spawned via `Command`; a spawn failure or non-zero
  exit panics with the captured stderr — no silent fallback.
- Tempdir: `std::env::temp_dir().join(format!("grus-min-period-
  {}-{}", process::id(), variant))`; `create_dir_all`, output
  `<dir>/<variant>.lib`. Do **not** write into the repo — the spec
  forbids committing patched library content.
- `min_period_run`: `load_liberty(&patched_path)` (the lib-cache
  hashes content, so the 4 variants coexist), `load_tech_db` on the
  sky130 LEF/TLEF exactly as `sta_edge_run` does,
  `parse_def(design_dir("sta_edge").join("min_period/min_period.def"),
  &tech, Some(&lib))`, `load_sdc(case_dir.join(format!("{sdc_stem}.sdc")))`,
  `run_sta(&design, &lib, &sdc, None)` → `StaReport`.

### Golden comparison

Deserialize `min_period.reference.json` once (`OnceLock` or per
test — file is small). Its shape: `variants` metadata + `runs`
entries keyed `<variant>/<sdc-stem>` with `rows` (full OpenSTA
`-violators` rows) and `worst_row` (the single no-flag row).

For each of the 16 runs:

- **Violating scenarios** (`viol_unc`, `viol_nounc`, `viol_prop` —
  12 runs): golden `rows` is the complete violated-row set (OpenSTA
  prints every VIOLATED row under `-violators`, and every fixture row
  violates). Assert:
  - `report.min_period_checks.len() == rows.len()` and the pin-name
    sets are equal (no missing, no extra).
  - Per row: `actual_ns ≈ period_ns`, `required_ns ≈ min_period_ns`,
    `slack_ns ≈ slack_ns`, absolute tolerance **≤ 1e-6 ns** (values
    are exact decimals; 1e-6 is the ceiling, tighter is fine).
  - `slack_ns < 0.0` on every row (matches `status: VIOLATED`).
- **Non-violating scenario** (`ideal` — 4 runs): golden `rows` is
  empty and `worst_row` is OpenSTA's single worst row. Assert:
  - No `min_period_checks` row has `slack_ns < 0.0`.
  - Our min-slack row equals `worst_row`: pin name, `actual_ns ≈
    period_ns`, `required_ns ≈ min_period_ns`, `slack_ns ≈ slack_ns`
    within 1e-6, and `slack_ns > 0.0` (MET).
  - Test comment must state: full MET-row equality is **not**
    claimed — `report_check_types -min_period` without `-violators`
    prints only the worst row, so MET rows beyond the worst are not
    enumerable in the golden.

This yields 16 run comparisons: 12 full-row-set + 4 worst-row.

### Scenario invariance

For each variant, assert the `min_period_checks` vectors of
`viol_unc`, `viol_nounc`, and `viol_prop` are **exactly equal** on
`(pin, actual_ns, required_ns, slack_ns)` — f32 `==`, not tolerance:
actual is the bare SDC period (0.6 ns) in all three, uncertainty and
propagated delay must not leak in. This is the test that goes red if
someone "helpfully" feeds clock uncertainty or propagated arrival
into `actual_ns`.

### Unsupported-shape silence

For all 16 runs assert
`report.skipped.min_period_unsupported.is_empty()` — every arc/attr
the patcher emits is a supported shape (self-related, scalar,
sequential/latch carrier), so any count here is a classification bug.
Do **not** assert `is_clean()` — ideal-clock runs legitimately count
`cell_driven_clock_nets` for the buf-driven clock net.

### Ordinary-endpoint isolation

`min_period_isolation_endpoints_unchanged`: run `main` variant twice —
once with the patched lib, once with the unpatched `sky130_hd()` lib —
same DEF/SDC (`viol_unc`). Assert:

- `endpoints` identical: same length, and per-pin `max_slack_ns`,
  `min_slack_ns`, `max_arrival_ns`, `min_arrival_ns`, `max_required_ns`,
  `min_required_ns`, `max_slew_ns`, `min_slew_ns` all `==` (the
  arithmetic is literally the same code path; exact equality is the
  honest assertion).
- `wns_max_ns`, `tns_max_ns`, `wns_min_ns`, `tns_min_ns`,
  `setup_violations`, `hold_violations` all `==`.
- Base-lib report has `min_period_checks.is_empty()`; patched has the
  expected rows — the family exists only where Liberty declares it.
- Do not compare `skipped` wholesale (`unsupported_arcs["Other"]` and
  arc totals legitimately differ between the two libraries).

### Parser round-trip (already covered in liberty.md)

`test_cache_roundtrip_min_period` proves serde survival; no
integration-level cache assertion needed.

## Proving the tests can fail (AGENTS §7.7)

After green, deliberately break one rule and confirm red, then
restore:

- Flip the grouping winner (first arc of **first** group instead of
  last) → `when`-grouping unit test and `u_lt/GATE_N` rows go red.
- Feed `sdc.period_ns()` instead of the domain period → scenario
  invariance test goes red on `viol_unc`/`viol_prop`.
- Emit rows into `endpoints` instead of the new family → isolation
  test goes red.

Record which mutations were tried in the results entry.

## Existing-test impact

- `test_sta_edge_*` fixtures use unpatched sky130 — no `minimum_period`
  arcs/attrs exist there, so `min_period_checks` is empty and every
  existing assertion is untouched. `total_endpoints` gains `+0`.
- `unsupported_arcs` recount tests (`test_skip_report_*`) are
  unaffected — the new map is additive and sky130 emits none of these
  shapes.
- Any test constructing `StaReport` literals needs the new field —
  compiler will point them out (likely none; reports are produced by
  `assemble_sta_report`, not literals).

## Files

- `crates/grus-eda-core/src/sta/analysis/tests.rs`
- `crates/grus-eda-core/src/interner.rs` (test literals only)
- `crates/grus-eda-core/src/readers/liberty.rs` (test module)
