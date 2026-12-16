# Acceptance — pdk-gf180-reader-probe

- [ ] The probe uses the pinned gf180mcuD revision, SCL, Liberty, tech LEF,
      cell LEF, and gcd artifacts named in the goal; input sizes and sha256s
      are recorded and compared with the committed scoping census.
- [ ] Artifact reuse/regeneration is explicit: the census says whether the
      existing artifacts matched the scoping hashes or the committed flow was
      rerun, and records any hash mismatch without hiding it.
- [ ] Independent outcomes are recorded for the current grus-eda Liberty,
      tech+cell LEF, Yosys JSON, gate-level Verilog, and placed DEF readers,
      including exit code, runtime, parsed counts where available, and the
      first error or diagnostic excerpt on failure.
- [ ] Cell-name resolution is measured rather than inferred: unmapped cells,
      unresolved arcs, unsupported arc kinds, endpoint skips, and representative
      `gf180mcu_fd_sc_mcu7t5v0__*` names are recorded when present.
- [ ] Zero-wire `grus-eda sta` outcomes are recorded both without `--strict`
      and, when meaningful, with `--strict`; endpoints, WNS/TNS, runtime, and
      skip-summary counts are included.
- [ ] An OpenSTA/OpenROAD zero-wire reference is generated from the same
      inputs, or its failure is classified with command, exit code, and error
      excerpt.
- [ ] When both reports exist, endpoint-set differences, report-level slack
      differences, per-field `max(5 ps, 1%)` counts, maximum absolute/relative
      differences, and the top divergences are recorded. When either report is
      absent, the census says no comparison was possible instead of implying
      agreement.
- [ ] The first blocking compatibility class is named, or the census states
      that no blocking class was encountered for the measured zero-wire path.
- [ ] Full logs, full endpoint tables, generated netlists/DEF/SDC, and PDK
      content remain under gitignored `tests/designs/gf180mcu/runs/`; only the
      compact census and reproduction scripts are committed.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status multi-PDK or gf180mcu support claim is added.
- [ ] The monthly results-shard entry states exactly what ran, runtimes, and
      what was not run.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
