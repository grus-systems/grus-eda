# Acceptance — pdk-gf180-scoping

- [ ] The exact gf180mcuD acquisition path, tool versions, hashes, and file
      locations are recorded; no PDK data is committed.
- [ ] The gf180mcu probe's acquisition path and Apache-2.0 license are
      documented in `tests/designs/README.md` per the provenance rule.
- [ ] The default standard-cell library selected by the tested LibreLane
      environment is recorded, including whether
      `gf180mcu_fd_sc_mcu7t5v0` is available.
- [ ] The public `gcd.v` RTL synthesis/floorplan probe either produces
      gf180mcuD artifacts or fails with the blocking step and error
      classified.
- [ ] Generated artifact paths, sizes, and hashes are recorded for use by a
      follow-up reader/STA probe; large generated artifacts are not committed.
- [ ] Reader/parser outcomes, zero-wire STA comparison, production-source
      inventory, and multi-PDK implementation are explicitly reported as not
      run in this ticket.
- [ ] No production Rust behavior changes are included.
- [ ] No multi-PDK support claim appears in README or status docs.
- [ ] The monthly results-shard entry says exactly what ran and what was not
      run.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
