# Acceptance — e7-antenna

- [ ] Feasibility finding recorded: what antenna data the LEF/DEF
      inputs carry, what OpenROAD `check_antennas` consumes, and
      the chosen computation level — in `docs/results.md` or
      `docs/e7-drc.md`.
- [ ] Antenna ratios computed on routed DEFs for gcd + picorv32
      and reported (per-net/per-pin violations in the drc
      report); every approximation named.
- [ ] Comparison vs the recorded OpenROAD antenna counts
      (gcd 0/0, picorv32 106 net / 152 pin) with the semantic
      gap explained — numbers from runs actually executed.
- [ ] Gate posture decided honestly: correctness-gate only if
      precise enough; otherwise report-only, named.
- [ ] Existing 50-rule `lef_expressible` gate and goldens
      unchanged; `cargo test --workspace --profile verify` and
      clippy `-D warnings` pass.
