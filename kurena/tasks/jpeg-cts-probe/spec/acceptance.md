# Acceptance

- [ ] `cts_probe.sh` + `emit_cts_probe.py` run, per design (jpeg and
  picorv32), BOTH CTS engines on the identical committed input
  placement DEF: grus-eda cts on the host, TritonCTS in the pinned
  LibreLane container from exactly one committed Tcl script per design,
  with sha256 verification of every committed input.
- [ ] Both post-CTS DEFs per design are scored on the identical
  OpenROAD STA surface in the pinned container: `estimate_parasitics`
  placement surface, propagated clock, worst clock skew setup/hold,
  latency min/max/spread over register clock pins.
- [ ] `cts_probe_census.json` is committed and contains, per design per
  engine: the full skew/latency surface, inserted-instance and buffer
  mix censuses, sink-arrival distribution statistics (spread,
  percentiles, per-level breakdown where measurable), load/fanout
  distribution evidence for the dummy-load question, and
  first_blocking_class with evidence if any stage fails.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  divergent or unexpected values.
