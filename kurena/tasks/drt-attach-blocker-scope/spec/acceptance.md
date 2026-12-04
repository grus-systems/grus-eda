# Acceptance — drt-attach-blocker-scope

- [ ] Design doc names the scoping criterion (which offer nodes'
      foreign owners enter `AttachBlockers`) and argues why the
      narrowed set still covers every wall a refused pin hits.
- [ ] `collect_foreign_owners` no longer records owners on
      `OFFER_CLEAN`-classified or out-of-tree offer nodes (or the
      documented equivalent); measured blocker counts before/after
      are recorded.
- [ ] picorv32 s4 + gcd s4 re-measured: unrouted totals do not
      increase vs the v0.18.8 post-fix baselines (1,094 nets /
      2,732 pins; 30 nets) and `neg_attach_stub` class recounts
      are recorded.
- [ ] picorv32 steered-default + gcd default non-regression:
      unrouted totals recorded; BothParties postures stay
      byte-identical if the gate already covers them.
- [ ] Determinism proven: identical DEF on a repeated run of at
      least one posture.
- [ ] No new DRC/antenna findings vs the same posture pre-change.
- [ ] `docs/results.md` entry with before/after numbers;
      committed extracts per the `.log` convention.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
