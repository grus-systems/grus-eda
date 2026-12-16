# Acceptance — sta-min-period-checks

- [ ] `timing_type : minimum_period` parses as a distinct timing type, not
      `Other`.
- [ ] Pin-level `min_period` is retained on `LibPin` with correct Liberty
      time-unit scaling.
- [ ] Exact `when` expression text, or an equivalent order-preserving
      grouping key, is retained on `LibTimingArc`; the implementation does
      not evaluate the Boolean expression.
- [ ] The Liberty cache format version is bumped and cache round-trip
      coverage proves the new fields survive serialization.
- [ ] Row selection implements the measured rule: scalar rise arc beats even
      a larger pin attribute; first arc per exact-`when` group and last
      distinct group wins; pin attribute is the fallback; fall-only arcs do
      not create a row without the attribute; a selected both-table arc uses
      its rise table.
- [ ] Non-scalar `minimum_period` constraints are counted loudly as an
      unsupported shape rather than silently evaluated.
- [ ] Only self-related clock-pin arcs (target pin and resolved
      `related_pin` are the same scanned clock pin) participate in row
      selection; target/related mismatches and other carrier shapes are
      counted loudly rather than evaluated with invented semantics.
- [ ] Supported `minimum_period` arcs no longer appear in
      `unsupported_arcs` merely because their type is unrecognized;
      unsupported non-scalar or carrier shapes remain separate named counts,
      and min-period rows/candidates are included in endpoint accounting.
- [ ] `StaReport` exposes an independent sorted min-period report family
      with pin, actual, required, and slack. The rows do not enter ordinary
      endpoints, WNS/TNS, setup/hold violation counts, or critical paths.
- [ ] The period comes from the check pin's clock-domain annotation. A pin
      with no clock-domain annotation produces no row and a named skipped
      candidate rather than silently using the first SDC clock.
- [ ] Actual equals the clock period and slack equals `actual - required`;
      clock uncertainty, propagated clock-network delay, slews, and derates
      do not affect the rows.
- [ ] Corner merge matches row sets by pin, keeps the smaller-slack row, and
      errors loudly on mismatched row sets.
- [ ] Integration coverage uses `patch_min_period.py` to generate patched
      sky130hd libraries into test scratch, fails loudly when its inputs are
      missing, and commits no patched library content.
- [ ] For all 12 violating variant/scenario combinations in
      `min_period.reference.json`, the full row set, pin names,
      actual/required/slack values, and signs match the golden within no
      looser than 1e-6 ns.
- [ ] For all 4 nonviolating `ideal` combinations, the visible worst-row pin
      and values match the golden within the same tolerance and no row is
      violating; the test documents that full MET-row equality is not
      claimed because OpenSTA does not enumerate MET rows.
- [ ] Fixture tests prove uncertainty and propagated-clock scenarios do not
      change the min-period rows relative to the no-uncertainty ideal-clock
      scenario.
- [ ] Fixture tests prove ordinary endpoint counts/slacks, WNS/TNS, and
      setup/hold violation counts are unchanged by the min-period rows.
- [ ] Existing STA endpoint/reference tests continue to pass without
      tolerance loosening or deleted assertions.
- [ ] `docs/e3-sta.md` documents the implemented measured semantics and
      exclusions without claiming Boolean `when` evaluation, unconditional
      duplicate evidence, non-scalar support, generated-clock support,
      multi-clock support, scan-specific coverage, or multi-PDK support.
- [ ] The monthly results-shard entry states exact commands, runtime, row
      counts, fixture comparison result, and what was not run.
- [ ] The workspace patch version is bumped in the same commit as the
      functional change.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
