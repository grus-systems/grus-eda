# jpeg-cts-variance-probe: decompose clock arrival variance into wire-geometry versus buffering mechanisms

Measure WHERE the clock arrival-time variance enters the grus-eda tree
versus the TritonCTS tree on sky130 jpeg, using correlation evidence
between clock-net segment geometry and per-sink arrival deviations.
Measurement only: no production changes, no tuning experiments.

Public baseline facts (committed in `tests/designs/jpeg/cts_probe_census.json`):

- On the identical input placement, grus-eda cts produces arrival
  stdev 16.7 ps versus TritonCTS 9.1 ps at jpeg (4,375 sinks), while
  global spread stays close (71.2 vs 56.4 ps). Worst clock skew on
  real timing paths is correspondingly worse (+0.116 ns).
- Both trees enforce uniform sink depth (ours: 5 buffer levels, fanout
  tightly uniform 8-9 per buffer; ref: deeper tree with dummy loads),
  so fanout/load imbalance is already excluded as the variance source.
- The buffer mixes are radically different: ours 612x clkbuf_8 +
  16x clkbuf_16, ref 513x clkbuf_16 + 94x clkbuf_8 plus ~400 dummy
  loads. Ref tree is deeper (7 levels vs 5).
- Two candidate mechanisms, both consistent with everything measured
  so far: (a) wire-geometry — depth-balance-first construction forces
  unequal wire segment lengths across regions of varying sink density,
  and buffer-strength retargeting cannot compensate wire RC variation;
  (b) buffering — weaker drivers (clkbuf_8) and fewer/shorter segments
  make arrival times more sensitive to whatever wire variation exists,
  independent of whether the variation itself is larger.

## Pre-registered questions

1. Wire-segment geometry per engine: distribution (mean, stdev,
  percentiles) of clock-net segment wirelengths per tree level,
  computed from the post-CTS DEF geometry, jpeg, both engines. Is the
  wire variation itself larger in the grus-eda tree?
2. Slope evidence: per-leaf-segment correlation between segment
  wirelength (or estimated wire RC) and the arrival-time deviation of
  the sinks behind it (deviation from the per-engine mean arrival).
  A materially steeper slope for grus-eda at comparable wire variation
  is buffering-mechanism evidence; comparable slopes with larger wire
  variation is geometry-mechanism evidence.
3. Level-by-level variance decomposition: how much of each engine's
  total arrival variance is attributable to each tree level (variance
  of conditional means or an equivalent documented decomposition)?
4. Does the balance pass leave systematic structure? Compare the
  arrival-deviation correlation patterns against tree position — are
  residuals random or spatially/structurally clustered?
5. Control design: the same measurements on picorv32 (where grus-eda
   wins skew) — does the wire-geometry/slope relationship invert
   there?

## Non-goals

- No production changes, no CTS parameter or algorithm tuning, no
  retargeting experiments.
- No detailed routing; placement-surface parasitics only.
- No re-measurement of the head-to-head census scalars already
  committed (they are inputs, not outputs, of this probe).

## Files

- `tests/designs/jpeg/emit_cts_variance_probe.py`
- `tests/designs/jpeg/cts_variance_probe.sh`
- `tests/designs/jpeg/cts_variance_probe_census.json`
- any committed Tcl the analysis requires
- `docs/results/` monthly shard update recording the measurement
