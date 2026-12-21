# jpeg-guide-optimism-probe: decompose the systematic guide-vs-routed optimism

Measure WHERE the systematic optimism of guide-stage STA estimates
comes from, by confronting per-net guide assumptions with per-net
routed reality on sky130 jpeg. The guide-accuracy probe established
that both engines' guide-stage estimates are systematically optimistic
(routed is worse than estimated; grus-eda less so) — but not why. This
probe decomposes the bias into wirelength, via/layer, and RC-model
components using the routed DEF as geometric ground truth. Measurement
only: no production changes.

Public baseline facts:

- `tests/designs/jpeg/guide_accuracy_probe_census.json`: guide-stage
  lat_min/lat_max shift by -0.164/-0.204 ns on the clock network after
  routing (chain-ours jpeg) while worst-clock-skew barely moves
  (-0.028 ns) — clock wires are uniformly underestimated ~15%.
  Endpoint max-arrival errors are systematically negative (estimate
  earlier than routed).
- The routed DEF is geometric ground truth: actual wire segments,
  vias, and layers per net are directly parseable. Guide files carry
  the per-net guide boxes the estimate was built from. Both artifacts
  exist per chain in the flow-probe runs; hash-verify reused artifacts
  against committed censuses.
- docs/e4-guides.md documents the guide RC construction (met1/met2
  strip coverage, via-stack assumptions, dead-island semantics). The
  detailed router is free to use upper layers and detour around
  obstacles — the divergence candidates are known, the magnitudes are
  not.

## Pre-registered questions

1. Wirelength ratio: per-net distribution of routed-actual wirelength
   versus guide-implied wirelength, broken down by net class (fanout
   bucket, length bucket, clock versus signal). Is routed wire
   systematically longer, and by how much?
2. Layer divergence: what metal layers do routed nets actually use
   versus what the guide model assumes (per-layer routed wirelength
   shares)? Do long nets migrate to upper layers (faster, opposite of
   optimistic bias) or does met1/met2 congestion force detours
   (slower)?
3. Via contribution: routed via counts per net versus guide-model
   assumptions — does via resistance explain a systematic RC delta?
4. RC comparison: per-net total capacitance/resistance in the
   guide-stage SPEF versus the routed extraction SPEF, per chain —
   how much of the endpoint arrival error is explained by RC
   underestimation versus topology difference?
5. Clock versus signal decomposition: is the optimism concentrated in
   the clock network (uniform ~15% latency growth) or in signal nets
   (the endpoint arrival spread)?
6. Engine contrast: same measurements on chain-ref — does OpenROAD's
   larger optimism correlate with larger wirelength/RC divergence?

## Non-goals

- No production changes, no router or parasitics changes.
- No re-running of detailed routing where hash-verified artifacts
  exist.
- No changes to existing probe harnesses or committed censuses.

## Files

- `tests/designs/jpeg/emit_guide_optimism_probe.py`
- `tests/designs/jpeg/guide_optimism_probe.sh`
- `tests/designs/jpeg/guide_optimism_probe_census.json`
- any committed Tcl the analysis requires
- `docs/results/` monthly shard update
