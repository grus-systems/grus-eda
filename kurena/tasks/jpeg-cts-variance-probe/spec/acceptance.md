# Acceptance

- [ ] `cts_variance_probe.sh` + `emit_cts_variance_probe.py` regenerate
  the per-design post-CTS DEFs deterministically (grus-eda cts on the
  host, TritonCTS in the pinned LibreLane container from exactly one
  committed Tcl per design — reuse or verbatim-inherit the existing
  committed recipes where possible), with sha256 verification of every
  committed input.
- [ ] Per-sink clock arrival times are captured per engine per design
  from the identical OpenROAD STA surface used by the jpeg CTS probe
  (placement parasitics, propagated clock).
- [ ] `cts_variance_probe_census.json` is committed and contains, per
  design per engine: per-level wire-segment length distributions, the
  slope/correlation evidence of question 2, the level-by-level variance
  decomposition of question 3 with its method documented, the
  residual-structure evidence of question 4, and first_blocking_class
  with evidence if any stage fails.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  divergent or unexpected values.
