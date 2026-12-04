# Acceptance — perf-drt-closure-pairs

- [ ] Design/measurement names the dominant pair-eval term with
      numbers (expected: `LayerPieces::add` full-map scan per
      fill; confirm or correct with per-net attribution).
- [ ] picorv32 s4 iter-6 (the straggler iter) re-measured:
      `closure=`/`cl_pairs`/iter `search=` reduced; full-leg
      route_ms + unrouted=1452 + DEF sha256
      `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
      recorded in `docs/results.md` (full leg if feasible,
      straggler-iter A/B acceptable with rationale).
- [ ] Output-invariant proven: gcd s4 parity legs byte-identical
      res lines + DEF digest; picorv32 DEF sha256 identical;
      routing-decision counters identical.
- [ ] `cand` set + pop order + `PieceKey.next` sequence argued
      identical in design doc (not just asserted).
- [ ] No regression on legs that already worked (gcd s4
      unrouted ~53; steered-default picorv32 posture untouched
      or re-verified).
- [ ] `cargo test --workspace --profile verify` + clippy pass.
