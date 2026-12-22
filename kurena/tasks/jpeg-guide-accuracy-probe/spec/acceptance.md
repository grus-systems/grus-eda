# Acceptance

- [ ] `guide_accuracy_probe.sh` + `emit_guide_accuracy_probe.py`
  capture per-chain guide-stage STA estimates (grus guide SPEF path
  for chain-ours, OpenROAD `estimate_parasitics -global_routing` for
  chain-ref) AND final routed STA surfaces on the identical OpenROAD
  analysis setup in the pinned container, with sha256 verification of
  every committed input.
- [ ] Reused routed artifacts are hash-verified against the committed
  flow-probe census before use; any re-run stage records its runtime
  and hash provenance.
- [ ] `guide_accuracy_probe_census.json` is committed and contains, per
  chain per design (jpeg primary, picorv32 control): guide-vs-routed
  endpoint error distributions (median/p90/worst, signed and
  absolute), WNS/TNS deltas, the cross-prediction matrix of question
  3, and first_blocking_class with evidence if any stage fails.
- [ ] No production code changes (`crates/`, `Cargo.*` untouched);
  existing probe harnesses and censuses unmodified.
- [ ] `docs/results/` monthly shard records the measurement including
  divergent or unexpected values.
