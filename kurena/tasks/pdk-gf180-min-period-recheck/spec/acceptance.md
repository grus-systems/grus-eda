# Acceptance — pdk-gf180-min-period-recheck

- [ ] The existing artifact reuse/regeneration behavior still works: input
      sizes and sha256s are recorded and compared with the committed scoping
      census, and the census says whether artifacts were reused or
      regenerated.
- [ ] The existing independent Liberty, LEF, Yosys JSON, Verilog, DEF,
      floorplan, and zero-wire STA probes still run and their outcomes remain
      separately recorded; one probe failure does not erase the others.
- [ ] The normal 5 ns zero-wire STA census records min-period row count,
      violating count, compact actual/required/slack distributions, and up to
      20 deterministic representative rows.
- [ ] The census records `unsupported_arcs`, `recognized_check_arcs`,
      `skipped.min_period_unsupported`, unresolved/skip counts relevant to
      strict, and the endpoint-accounting arithmetic comparing
      `total_endpoints` with ordinary endpoints + pulse-width rows +
      min-period rows.
- [ ] `sta --strict` is rerun and its exit code, runtime, first error or
      explicit absence of error, and relevant stderr/stdout excerpts are
      recorded.
- [ ] The ordinary zero-wire endpoint comparison against the pinned
      OpenSTA/OpenROAD reference is rerun with endpoint-set differences,
      report-level differences, per-field `max(5 ps, 1%)` counts, maximum
      differences, and top divergences recorded. Any regression relative to
      the pre-change census is stated as a finding, not hidden.
- [ ] A scratch transformed SDC is generated under gitignored `runs/` by
      replacing exactly one 5 ns `create_clock` period with 1 ns; zero or
      multiple replacements fail loudly, and source/transformed paths plus
      hashes are recorded.
- [ ] A grus-eda zero-wire STA probe using the transformed SDC writes full
      JSON only under gitignored `runs/` and records the full min-period row
      set in the compact comparison path.
- [ ] The reference phase independently captures
      `report_check_types -min_period -violators -digits 6` on the same inputs
      and transformed SDC, parses the table into a small reference JSON under
      gitignored `runs/`, and records command, exit code, runtime, log path,
      and parse status.
- [ ] When both enumerating reports exist, the census compares full row sets:
      pin-name equality first, then actual/period, required/min-period, and
      slack within no looser than 1e-6 ns, including violation signs. Missing
      rows, extra rows, per-field maxima, counts within tolerance, and up to
      20 divergences are recorded.
- [ ] If either enumerating report is absent or unparsable, the census says
      no comparison was possible and classifies the blocker instead of
      implying agreement.
- [ ] Any MET row appearing in the 1 ns `-violators` comparison is reported
      as a finding rather than silently discarded.
- [ ] The normal 5 ns run is documented as a count/independence measurement
      only; no full MET-row equality is claimed.
- [ ] Min-period rows are shown not to enter ordinary endpoint rows, WNS/TNS,
      setup/hold violation counts, or critical paths in the measured JSON;
      the evidence is stated precisely.
- [ ] Full logs, full endpoint/row tables, generated netlists/DEF/SDC, and
      PDK content remain under gitignored `tests/designs/gf180mcu/runs/`;
      only the compact census and reproduction scripts are committed.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status multi-PDK or gf180mcu support claim is added.
- [ ] The monthly results-shard entry states exactly what ran, runtimes, row
      counts, comparison outcomes, and what was not run.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
