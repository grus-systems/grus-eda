# Acceptance — pdk-gf180-scoping

- [ ] The exact gf180mcuD acquisition path, tool versions, and file
      locations are recorded; no PDK data is committed.
- [ ] The public `gcd.v` RTL synthesis/floorplan probe either produces
      gf180mcuD artifacts or fails with the blocking step and error
      classified.
- [ ] Reader/parser outcomes for the resulting Liberty, LEF, DEF, and
      netlist are recorded per file, with failures classified by the
      pre-registered categories.
- [ ] Zero-wire STA is attempted against OpenSTA on the smallest viable
      gcd artifact; the first concrete divergence is measured and named,
      or the earlier blocker is named.
- [ ] The sky130-assumption inventory includes file/line references and
      covers CLI defaults/text, CTS cell names, DRC taxonomy, DRT layer
      assumptions, power/IR-drop assumptions, and the fitted-driver-model
      context.
- [ ] No production Rust behavior changes are included.
- [ ] No multi-PDK support claim appears in README or status docs.
- [ ] The monthly results-shard entry says exactly what ran and what was
      not run.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
