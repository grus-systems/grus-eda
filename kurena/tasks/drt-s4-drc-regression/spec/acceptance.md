# acceptance: drt-s4-drc-regression

- [ ] Phase A diff complete on aes: per-rule, per-net,
      per-bbox finding diff between default and s4 DEFs;
      antenna violating-net diff; committed `.log`/extract
      evidence in `docs/results.md`.
- [ ] Each new/regressed finding classed: s4-only-routed net,
      extension-window re-queued net, region/layer cluster,
      or same-net intra-net artifact — with counts.
- [ ] Hypothesis verdict recorded: mechanism-attributable
      (named mechanism + measurable footprint) or diffuse
      (named residual, measurement-only landing).
- [ ] If Phase B ships: one bounded fix, unrouted nets
      non-increasing on every measured posture, picorv32/gcd
      posture numbers non-regressed, BothParties byte-identical
      unless justified.
- [ ] jpeg legs run only if Phase A motivates them; cap and
      cost stated explicitly either way.
- [ ] Determinism: identical digests across 2 processes per
      changed posture.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green.
- [ ] Long legs in main checkout `runs/` only.
