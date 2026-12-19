# pico-placement-probe: measurement-only isolation of the placement main effect and placement-quality comparison on sky130 picorv32

The `pico-flow-ablation-probe` (committed
`tests/designs/picorv32/flow_ablation_probe_census.json`) decomposed the
+20,283 um wirelength gap between the full-grus-eda and pure-OpenROAD
chains into: guide effect -4,965 um (grus-eda's guides route shorter on
identical input), cts effect +1,616 um (8%), and a placement-plus-
interaction residual of +23,631 um (116.5%) — with the timing deltas
(WNS/TNS) showing the same structure. Guide generation and CTS are
exonerated; the gap lives in placement or its interactions with
downstream stages. This probe (a) isolates the placement main effect
with one more recombination chain, quantifying the interaction terms by
subtraction, and (b) compares the two placements directly on quality
metrics that precede routing. Measurement only: no production changes,
no tuning.

Public baseline facts:

- Committed artifacts: `picorv32.floorplan.def` (unplaced input),
  `picorv32.placed.def` (OpenROAD reference placement), `picorv32.cts.def`
  (TritonCTS post-CTS reference), `picorv32.cts.sdc`, plus the committed
  `flow_integration_probe_census.json` and `flow_ablation_probe_census.json`
  baselines.
- Byte-determinism of the comparison path is proven: chain-refval in the
  ablation probe reproduced the committed reference numbers down to the
  routed DEF sha256. Reusing committed baselines with provenance recorded
  is therefore justified — no baseline re-runs in this probe.
- The flow-integration/ablation harnesses are the structural template;
  reuse their capture discipline, container usage, and analysis surface.
  Do not modify existing harnesses or censuses.
- TritonCTS inside the pinned LibreLane container is a measurement
  instrument: running it on grus-eda's placement is the reverse-
  direction composition, never tested before — grus-eda CTS consuming
  grus-eda placement works, but whether the reference CTS accepts
  grus-eda's placement is itself an unanswered question.

## Design

**Part 1 — chain-P (placement main effect).** grus-eda `place` on
`picorv32.floorplan.def` → TritonCTS `clock_tree_synthesis` (sky130
defaults as the reference chain used) → one `detailed_placement` (with
displacement census) → OpenROAD `global_route` → `detailed_route` → the
identical post-route analysis surface. Placement main effect = chain-P
minus committed chain-refval (per metric). Interaction magnitude =
ablation residual minus placement main effect, reported per metric with
the caveat that this arithmetic assumes approximate additivity.

**Part 2 — placement-quality direct comparison.** On the two pre-CTS
placements (grus-eda place output vs committed `picorv32.placed.def`):

- Per-net HPWL distribution: totals, per-net deltas, the worst
  individual nets by absolute difference, clock-net versus signal-net
  split.
- Spatial structure: placement density in a uniform bin grid over the
  core area — per-bin utilization for both placements, max/mean bin
  density, and the count of bins above reference maximum.
- Routability proxy: congestion-relevant numbers already produced by the
  chains (global_route overflow / congestion report lines such as
  `GRT-0101` where present) captured per chain.

## Pre-registered questions

1. Does TritonCTS accept grus-eda's placement — the reverse-direction
   composition — and with what buffer census, depth, and tree structure?
2. Routed results of chain-P versus committed chain-refval: wirelength,
   DRC, antenna, WNS/TNS setup+hold, skew, runtimes — the placement main
   effect per metric.
3. How large are the interaction terms (ablation residual minus
   placement main effect) for wirelength, WNS, and TNS?
4. How do the two pre-CTS placements differ in per-net HPWL distribution
   — is the known small total-HPWL delta uniform across nets or
   concentrated in a minority of worst nets?
5. How do the placements differ in bin-density structure — does grus-eda
   produce denser hotspots (a routability hazard the HPWL total is blind
   to)?
6. Does `detailed_placement` displace anything on the chain-P post-CTS
   output?
7. Runtimes of every stage.

## Non-goals

- No production code changes, no tuning, no fixes for whatever the
  measurements reveal.
- No re-runs of the committed baseline chains (byte-determinism proven).
- No full-factorial interaction chains beyond chain-P; interaction terms
  come from subtraction with the additivity caveat.
- No new PDKs or designs; no modification of existing harnesses/censuses.

## Files

- `tests/designs/picorv32/emit_placement_probe.py`
- `tests/designs/picorv32/placement_probe.sh`
- `tests/designs/picorv32/placement_probe_census.json`
- `docs/results/` monthly shard update recording the measurement
- `tests/designs/README.md` index update if consistent with sibling probes
