# Acceptance — pdk-gf180-cts-probe

- [ ] `tests/designs/gf180mcu/cts_probe.sh` and
      `tests/designs/gf180mcu/emit_cts_probe.py` are committed,
      deterministic, stdlib-only on the Python side, and expose repeatable
      phases for artifacts, reference, grus-eda probe, comparison, and
      census emission.
- [ ] Input pinning records presence, bytes, sha256, expected bytes/sha256,
      and match status for the tt Liberty, cell LEF, tech LEF, final SDC,
      and `runs/placement-probe/ref/gcd.ref.def`; the census states whether
      each direct input was reused or regenerated.
- [ ] A missing or mismatched direct input triggers exactly one committed
      `placement_probe.sh artifacts` phase and one `placement_probe.sh ref`
      phase, followed by re-hashing; no probe's `census` phase is ever used
      to rewrite committed censuses. A still-missing or mismatched input is
      classified as artifact acquisition failure rather than substituted.
- [ ] Relevant generated captures are invalidated before each regeneration
      or container handoff, so a failed handoff or a leg rerun cannot be
      compared against stale outputs.
- [ ] The reference leg runs inside the pinned LibreLane container as one
      clean-state OpenROAD process with the spec-fixed invocation:
      `clock_tree_synthesis -root_buf gf180mcu_fd_sc_mcu7t5v0__clkbuf_16
      -buf_list "gf180mcu_fd_sc_mcu7t5v0__clkbuf_8 gf180mcu_fd_sc_mcu7t5v0__clkbuf_4 gf180mcu_fd_sc_mcu7t5v0__clkbuf_2"
      -wire_unit 20`, then `repair_clock_nets`, `set_wire_rc -layer Metal2`,
      `estimate_parasitics -placement`, the sky130 report surface, the
      inserted-instance census, clock-net HPWL arithmetic, and `write_def`;
      command, exit code, runtime, log, version, and output hashes are
      recorded.
- [ ] The reference census records per-master inserted-instance counts with
      output fanout, tree statistics parseable from the report surface,
      setup/hold worst skew, max/min insertion latency, sink-pin count,
      clock-net count, clock-net HPWL in DBU, DEF component/net counts,
      warning/error code census, and parse status; zero exit alone is never
      treated as success evidence, and every unmatched parse expectation
      degrades to an explicit record rather than a fabricated number.
- [ ] The grus-eda leg runs `cargo build --release -p grus-eda` then exactly
      one as-is `grus-eda cts` invocation with the documented CLI flags on
      the exact same inputs — no input mutation, no renamed cells or layers,
      no extra flags; argv, exit code, runtime, stdout/stderr, first error
      verbatim, per-load-phase completion evidence, output presence/hash,
      and build status are recorded.
- [ ] The buffer-family census covers `clkbuf_{1,2,3,4,8,12,16,20}` presence
      in the cell LEF and tt liberty plus `clkbuf_2` pin names and inversion
      behavior, parsed stdlib-only from the pinned inputs with absence or
      unparsable structure recorded rather than defaulted.
- [ ] The comparison never fabricates numeric agreement across a failed
      leg; quantities only one leg produced are recorded as single-sided.
- [ ] `first_blocking_class` is exactly one of the pre-registered categories
      or `none`, with the classifying evidence quoted from captured output;
      classification keys on captured evidence, not assumptions.
- [ ] The compact committed `cts_probe_census.json` is well under 1 MB and
      includes environment, input hashes, reuse/regeneration decisions, the
      reference golden summary, the grus-eda leg outcome, the buffer-family
      census, first blocking class, up to 20 warning/error excerpts, and
      explicit `not_run` entries.
- [ ] Full logs, Tcl, post-CTS DEFs, reports, and PDK content remain under
      gitignored `tests/designs/gf180mcu/runs/`; the committed census
      carries only compact metrics, hashes, and short excerpts. Post-CTS
      DEFs are never committed.
- [ ] `docs/results/2026-12.md` gains one dated entry and `docs/results.md`
      one index line recording what ran, the reference headline numbers, the
      grus-eda blocker evidence, and the blocking class; the gf180mcu scope
      statement in `tests/designs/README.md` is updated in the established
      style.
- [ ] No production Rust, `Cargo.toml`, `Cargo.lock`, or CI configuration
      changes; no CTS parameterization; no STA endpoint golden on post-CTS
      output; no multi-PDK support claims.
- [ ] `cargo test --workspace --profile verify` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass.
