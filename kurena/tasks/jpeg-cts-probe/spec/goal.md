# jpeg-cts-probe: controlled same-input CTS quality comparison on sky130 jpeg

Measure where the jpeg routed-skew regression comes from: run grus-eda cts
AND TritonCTS on the IDENTICAL input placement (committed
`jpeg.placed.def` + `jpeg.sdc`) and score both post-CTS DEFs on the
identical OpenROAD STA surface. Measurement only: no production changes.

Public baseline facts:

- The merged `jpeg-flow-probe` census (committed
  `tests/designs/jpeg/flow_probe_census.json`) showed routed worst skew
  0.182 ns (grus chain) versus 0.112 ns (reference chain) — the first
  scale at which grus-eda CTS loses the skew comparison (picorv32 was
  the reverse). The census's own skew-shift decomposition shows the gap
  exists on the placement-parasitics surface already (0.075 vs -0.049
  ns), but that comparison was confounded: the two trees were built on
  DIFFERENT placements (grus-eda place output vs committed
  jpeg.placed.def). This probe removes the confound.
- TritonCTS on jpeg inserted 1,040 instances versus grus-eda's 628,
  with a radically different buffer mix (513x clkbuf_16 + 94x clkbuf_8
  versus our 16x clkbuf_16 + 612x clkbuf_8) plus ~400 dummy-load
  inverters. grus-eda CTS is depth-balanced by construction with a
  post-build `balance_clock_trees` buffer-strength retargeting pass and
  no wirelength adjustment.
- The jpeg flow probe established the in-container TritonCTS generation
  pattern (`flow_probe_cts_ref.tcl`); the same pinned container and Tcl
  style applies. Post-CTS STA is seconds-scale — NO detailed routing in
  this probe.

## Pre-registered questions

1. On the identical input placement, what is grus-eda cts's worst
   clock skew (setup/hold), latency min/max/spread versus TritonCTS on
   the same OpenROAD STA surface (`estimate_parasitics` placement
   surface, propagated clock, register clock-pin arrivals)?
2. Sink-arrival distribution shape for our tree: spread, bimodality,
   per-level structure — is the spread concentrated in specific tree
   levels or regions of the die?
3. Does the `balance_clock_trees` pass measurably converge at jpeg
   scale (retarget count, spread before/after if emitted in the report
   JSON — read-only use of existing report fields, no new production
   instrumentation)?
4. Load imbalance: TritonCTS compensates with ~400 dummy loads — what
   does the per-level fanout/load distribution of the grus-eda tree
   look like at the same points?
5. Buffer-mix question: is the clkbuf_8-dominant mix a driver of the
   skew surface, or is skew insensitive to it at jpeg scale? (Answer by
   measurement correlation only — no retargeting experiments, no
   tuning.)
6. Does the answer flip between designs? Re-run the identical
   comparison on committed picorv32 artifacts (`picorv32.placed.def` —
   if present, otherwise the documented picorv32 reference placement)
   as the control point where grus-eda was previously winning.

## Non-goals

- No production changes, no CTS tuning, no retargeting experiments.
- No detailed routing — placement-surface parasitics only.
- No ablation of placement (both engines see the same input DEF per
  design; the placement question is already answered).

## Files

- `tests/designs/jpeg/emit_cts_probe.py`
- `tests/designs/jpeg/cts_probe.sh`
- `tests/designs/jpeg/cts_probe_census.json`
- `tests/designs/jpeg/cts_probe_ref.tcl` or equivalent committed Tcl
- `docs/results/` monthly shard update recording the measurement
