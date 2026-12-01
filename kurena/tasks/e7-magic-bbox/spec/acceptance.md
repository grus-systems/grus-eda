# Acceptance — e7-magic-bbox

- [ ] Findings merge into per-rule error regions with documented
      connectivity semantics; per-region records emitted.
- [ ] Region-level join vs Magic `drc listall` on gcd + picorv32:
      per-rule count delta, bbox overlap statistics, unmatched-
      region examples — table in `docs/results.md` from runs
      actually executed.
- [ ] Real divergences (checker bugs or merge-semantics gaps)
      named explicitly; none smoothed.
- [ ] Finding-level gate and goldens unchanged; gate posture
      (region-level citation vs named residual) stated.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
