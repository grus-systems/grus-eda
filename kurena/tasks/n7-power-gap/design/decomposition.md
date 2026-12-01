# n7-power-gap — Gap decomposition (landed + remaining measurement)

The decomposition instrument landed with the estimator change and the
BEFORE/AFTER tables are recorded in `docs/results.md` 2026-12-01. This
file is kept as the record of what the instrument measures; the only
remaining measurement work in this revision is the **annotated-path**
re-check (review feedback item 2) and the post-tightening E8 gate re-run.

## What the decomposition showed (already recorded)

For `gcd` and `picorv32`, ours vs OpenSTA `report_power` / the committed
`inst_power.components.tsv` feed:

1. **Group split** — Sequential / Combinational / Clock ×
   internal / switching / leakage / total. BEFORE the fix the gap was
   carried by unresolved cyclic cones (`unknown=232` gcd / `6602`
   picorv32 → switching ≈ 0 and combinational internal ≈ 0). AFTER the
   fix gcd is `+0.5 %` and picorv32 is `−17.4 %` on
   `inst_feed_total_w` (delta = OpenSTA feed − ours).
2. **Component attribution** — the named residual that carried the gap
   was *unknown-net semantics / sequential-feedback propagation*, now
   narrowed to the picorv32 cyclic fixed-point overshoot
   (`cyclic_unconverged=5922` at the 512-sweep cap; iterates rise with
   sweep count, so the remainder is a fixed-point property, not cap
   truncation).
3. **Top instance divergences** — `test_n7_power_decomposition` joins
   ours `report.instances` to the components TSV by DEF cell name and
   prints the top-10 `|Δtotal|` rows. AFTER, picorv32's top divergences
   are overshoots from the unconverged iterates (e.g. `_05231_` ours
   `3.67e-5` vs OpenSTA `2.10e-6`).

## Instrument (landed, unchanged by this revision)

- `tests/designs/generate_irdrop_ref.sh` step B parses the
  `report_power -digits 6` group table into `power_groups` and emits
  `inst_power.components.tsv` (`name⇥int⇥sw⇥leak⇥total`, <1 MB assert);
  step D publishes both into `<design>.irdrop.reference.json`.
- `crates/grus-eda-core/tests/irdrop.rs::test_n7_power_decomposition`
  prints the markdown-ready group table and top-10 divergences. It is a
  diagnostic (structural asserts only), not a gate.

## Remaining measurement — annotated path

The no-annotation regime is fully decomposed above. The VCD-annotated
gcd path is a different regime: dump seeds claim nets before the
`Default` fill, so the cyclic phase should early-out. That claim is
**not** assumed — review feedback requires an actual run. Protocol and
evidence requirements are in `docs.md` §VCD re-measurement; the short
version is:

- Run `grus-eda power --vcd tests/designs/gcd/power/gcd.vcd` (zero-wire,
  same inputs as `power_vcd_check.tcl`) and the committed OpenROAD Tcl
  in `librelane:3.0.16`.
- Record the group table, the `activity:`/`power:` diagnostic lines, and
  the JSON `activity_origin_counts` / `cyclic_unconverged`.
- Expect `annotated=268 clock=1` and **no** `propagated`/`unknown`/
  `default` origins: every net is non-`Default` before `propagate`, so
  `is_candidate` is empty and `cyclic_fixed_point` returns at the
  `!leftover.any` early-out. `cyclic_unconverged=0` corroborates but is
  not by itself proof of the early-out — the origin split is the
  evidence.
- Compare watt columns to the recorded AP4/VCD table (~2 % claim). If
  they are bit-identical to that record, state it; if they move, record
  the actual deltas and investigate before claiming parity.

## Post-tightening gate re-run

Removing `PICORV32_VGND_PIN_FLOOR_V` does not change any solve input, so
the four ours CSVs stay byte-identical. The gate re-run exists to prove
the strict bound now passes: expect `over_strict=0` on all four maps
(it already printed 0 while the floor was in place) and `over_tol=0`.
Record the printed stats lines in the results entry; do not regenerate
the CSVs unless the byte-check says they are stale.
