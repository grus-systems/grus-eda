# jpeg-flow-probe: measurement-only end-to-end flow composition at 61k-cell scale on sky130 jpeg

Measure whether the grus-eda flow composes end-to-end at 6x the picorv32
scale: grus-eda placement → grus-eda CTS → grus-eda global-route guides →
OpenROAD detailed routing on sky130 jpeg (61,569 cells), against a
pure-OpenROAD reference chain, both routed outputs scored on the
identical analysis surface. The picorv32 flow-integration probe proved
composition at 10k cells; nothing is proven beyond that. jpeg is the
interesting scaling step: 6x cells, a design the placement penalty sweep
showed is convergence-sensitive, and a large runtime jump in the
dominant detailed-routing stage. Measurement only: no production
changes, no tuning.

Public baseline facts:

- The `pico-flow-integration-probe` harness (`flow_integration_probe.sh`
  + `emit_flow_integration_probe.py` + committed census) is the
  structural template: chained stage captures, completion matrix,
  first_blocking_class, identical-analysis comparison, hash pinning.
  Reuse its architecture; do not modify the picorv32 harness or census.
- Committed jpeg artifacts: `jpeg.floorplan.def`, `jpeg.placed.def`
  (OpenROAD reference placement), `jpeg.sdc`, `generate_ref.sh`. There
  is NO committed reference post-CTS DEF for jpeg — unlike picorv32.
  This probe must generate the reference CTS output deterministically:
  TritonCTS (`clock_tree_synthesis`) on the committed `jpeg.placed.def`
  inside the pinned LibreLane container, exactly one committed Tcl
  script, its output hash-recorded in the census. If TritonCTS itself
  fails on jpeg, that is a measured finding (first_blocking_class on
  the reference leg), not a probe failure.
- Both chains get exactly one `detailed_placement` legalization step
  between CTS and routing (the gf180/picorv32 lesson), with per-chain
  displacement measured.
- sky130 needs no grus-eda CTS flag overrides.
- Runtime is a first-class question: at 6x picorv32, grus-eda stage
  runtimes test scaling behavior, and detailed routing will dominate
  wall time (picorv32 DRT was ~6 minutes per chain; expect much longer
  here — the harness must not impose timeouts that miscategorize slow
  success as failure).

## Pre-registered questions

1. Does `grus-eda place` complete and converge on jpeg's floorplan, and
   what is its runtime scaling versus picorv32 (684 ms at 10k cells)?
2. Does `grus-eda cts` accept the placement — sink count, buffer census,
   depth, runtime scaling?
3. Is the post-CTS output still legalization-free at this scale
   (displacement census)?
4. Does grus-eda guide generation complete, and its runtime/output size?
5. Does OpenROAD detailed routing complete on both chains — exit, DRC,
   antenna, wirelength, runtime?
6. On the identical analysis surface: routed skew/latency, WNS/TNS
   comparison versus the reference chain?
7. Does TritonCTS complete on the reference placement at all?
8. first_blocking_class — where, if anywhere, does either chain stop?

## Non-goals

- No production changes, no tuning, no fixes for whatever is measured.
- No aes/ibex (1.3-1.6x picorv32 — low marginal information); jpeg only.
- No ablation chains — composition scaling only; attribution probes are
  follow-ups if this one completes.
- No committed reference CTS artifact — the generated TritonCTS output
  is captured under `runs/` with its hash recorded, not committed.

## Files

- `tests/designs/jpeg/emit_flow_probe.py`
- `tests/designs/jpeg/flow_probe.sh`
- `tests/designs/jpeg/flow_probe_census.json`
- `tests/designs/jpeg/flow_probe_cts_ref.tcl` or equivalent committed Tcl
  for the deterministic TritonCTS generation
- `docs/results/` monthly shard update recording the measurement
