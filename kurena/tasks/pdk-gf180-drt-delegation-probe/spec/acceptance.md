# Acceptance — pdk-gf180-drt-delegation-probe

- [ ] `tests/designs/gf180mcu/drt_probe.sh` and
      `tests/designs/gf180mcu/emit_drt_probe.py` are committed,
      deterministic, stdlib-only on the Python side, and expose repeatable
      phases for artifacts, baseline, delegated, comparison, and census
      emission.
- [ ] Input pinning records presence, bytes, sha256, expected bytes/sha256,
      and match status for the tt Liberty, cell LEF, tech LEF, final SDC,
      `runs/placement-probe/ref/gcd.ref.def`, and
      `runs/congestion-probe/probe/gcd.ours.guide`; the census states
      whether each direct input was reused or regenerated.
- [ ] A missing or mismatched direct input triggers exactly one committed
      `congestion_probe.sh artifacts` phase and one `congestion_probe.sh
      probe` phase, followed by re-hashing; no probe's `census` phase is
      ever used to rewrite committed censuses. A still-missing or mismatched
      input is classified as artifact acquisition failure rather than
      substituted.
- [ ] Relevant generated captures are invalidated before each regeneration
      or container handoff, so a failed handoff or a variant rerun cannot be
      compared against stale outputs; invalidating one variant also
      invalidates the comparison capture.
- [ ] Both variants run inside the pinned LibreLane container as separate
      clean-state OpenROAD processes with the identical prelude: pinned tech
      LEF, cell LEF, reference placed DEF, final SDC, `set_routing_layers
      -signal Metal2-Metal5`, `set_global_routing_layer_adjustment
      Metal2-Metal5 0.3`; command, exit code, runtime, logs, version, and
      output hashes are recorded per variant.
- [ ] The baseline variant runs `global_route -verbose -allow_congestion
      -guide_file` before `detailed_route`; the delegated variant runs
      `read_guides` on the exact pinned grus-eda guide instead; both then
      run `detailed_route -output_drc ... -verbose 0`, `check_antennas
      -report_file`, and `write_def`, with millisecond phase markers
      recorded per phase.
- [ ] Command-surface probes and the pre-routing bare `check_antennas`
      catch probe are recorded verbatim per variant, mirroring the sky130
      harness.
- [ ] The census records per variant: openroad exit code, per-phase
      seconds, DRC violation count (committed non-blank-lines convention),
      antenna net/pin violation counts, total routed wirelength in microns,
      via counts per cut layer and total, signal nets routed vs present,
      routed-DEF bytes/sha256, warning/error code census, and parse status;
      zero exit alone is never treated as success evidence.
- [ ] Wirelength and via arithmetic follow the committed sky130 golden
      method (Manhattan point-chain parse, `*` axis-repeat across NEW
      breaks, grammar surprise aborts), with via-def-to-cut-layer mapping
      parsed from the gf180 tech LEF `VIA` blocks rather than hardcoded.
- [ ] The comparison reports delegated-minus-baseline signed deltas for DRC
      violations, antenna violations, total wirelength (microns and
      percent), total vias, per-cut-layer vias, and the runtime ratio; if
      either variant lacks a parseable routed DEF, the census classifies
      comparison impossibility instead of implying agreement or
      disagreement.
- [ ] `read_guides`-time and `detailed_route`-time warnings/errors on the
      delegated leg (including pin-access or guide-coverage complaints) are
      counted and excerpted separately from baseline warnings.
- [ ] `first_blocking_class` is exactly one of the pre-registered categories
      or `none`, with supporting evidence; a quality gap (nonzero DRC,
      wirelength regression, unrouted nets) is recorded data, not
      mislabeled as a tool/environment blocker.
- [ ] The compact committed `drt_probe_census.json` is well under 1 MB and
      includes environment, input hashes, reuse/regeneration decisions,
      per-variant summaries, the comparison table, first blocking class, up
      to 20 warning/error excerpts, and explicit `not_run` entries.
- [ ] Full logs, Tcl, guides, routed DEFs, DRC/antenna reports, and PDK
      content remain under gitignored `tests/designs/gf180mcu/runs/`; the
      committed census carries only compact metrics, hashes, and short
      excerpts. Routed DEFs are never committed.
- [ ] `docs/results/2026-12.md` gains one dated entry and `docs/results.md`
      one index line recording what ran, the headline per-variant numbers,
      the comparison deltas, and the blocking class; the gf180mcu scope
      statement in `tests/designs/README.md` is updated in the established
      style.
- [ ] No production Rust, `Cargo.toml`, `Cargo.lock`, or CI configuration
      changes; no native detailed routing implementation; no STA on routed
      output; no multi-PDK support claims.
- [ ] `cargo test --workspace --profile verify` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass.
