# cts-pin-balance: close the picorv32 skew residual (E5)

E5 CTS is closed with named residuals (`v0.5.1`): picorv32 skew
70.563 ps vs reference spread 36.209 ps — **+34.4 ps over the
`max(25 ps, 25%)` bound** — plus per-endpoint STA residuals
(3,068/14,384 fields, max 94.4 ps) and missing `repair_clock_nets`
dummy loads (reference `inserted_instances` counts them; ours
does not). The named cause is **tree-shape**: the depth-balanced
tree (`cts/tree.rs`) equalizes buffer *count* per sink, not
per-pin RC/latency — pins at different wire lengths and
capacitive loads get different insertion delays.

## Scope

1. **Diagnose before fixing.** Decompose the +34.4 ps: how much
   is per-pin wire-RC spread, how much is buffer-delay/load
   spread, how much is the missing dummy-load effect on pin
   capacitance → delay. The committed references
   (`<d>.cts.def`, `<d>.cts.reference.json`,
   `<d>.cts.sta.reference.json`) and the existing STA
   residual fields are the instruments — produce the split in
   `docs/results.md` before choosing the fix.
2. **Implement the balancing the diagnosis supports.**
   Candidate directions (pick by measurement): per-sink load
   aware buffer sizing/level assignment, a post-build
   latency-equalization pass (swap/re-level sinks whose
   insertion delay is an outlier), or sink clustering by
   estimated RC rather than pure count. Dummy-load repair is in
   scope only if the diagnosis shows it moves the skew number —
   it is a separate named residual and may be its own ticket.
3. **Measure against the gate.** picorv32 skew within
   `max(25 ps, 25%)` of the reference spread; gcd must not
   regress (it currently meets at 2.150 vs 1.372 ps). Per-pin
   insertion-delay spread before/after; buffer census;
   `avg_sink_wirelength_um` proxy vs reference; STA
   per-endpoint residuals re-measured (the tree-shape floor
   `PICORV32_CTS_SKEW_ABS_NS` may need re-pinning — record the
   lineage honestly).
4. **Honest residuals.** Whatever remains named in
   `docs/status.md`/`docs/results.md` with numbers — do not
   widen tolerances to pass.

## Hard constraints

- CTS output must stay deterministic (fixed input ⇒ identical
  tree); the existing `e5-cts-*` tests and goldens
  (`generate_cts_ours.sh` / reference JSONs) are the contract.
- `grus-eda cts`/`sta` CLI behavior unchanged unless the spec
  surface requires it.
- Library/Liberty timing must not be edited to fit — the fix is
  in tree construction, not the models.

## Files

- `crates/grus-eda-core/src/cts/tree.rs`, `cts/mod.rs`
- `crates/grus-eda-core/tests/` cts fixtures
- `docs/results.md` dated entry, `docs/status.md` E5 row,
  `docs/e5-cts.md` if the mechanism description changes
