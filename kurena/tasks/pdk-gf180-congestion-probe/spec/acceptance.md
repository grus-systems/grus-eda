# Acceptance — pdk-gf180-congestion-probe

- [ ] `tests/designs/gf180mcu/congestion_probe.sh` and
      `tests/designs/gf180mcu/emit_congestion_probe.py` are committed,
      deterministic, stdlib-only on the Python side, and expose repeatable
      phases for artifacts, reference generation, grus-eda probes, readback
      validation, comparison, and census emission.
- [ ] Input pinning records presence, bytes, sha256, expected bytes/sha256,
      and match status for the tt Liberty, cell LEF, tech LEF, final SDC,
      `runs/probe/21-openroad-ioplacement/gcd.def`, and
      `runs/placement-probe/ref/gcd.ref.def`; the census states whether the
      direct routing input was reused or regenerated.
- [ ] A missing or mismatched direct routing input triggers exactly one
      committed `placement_probe.sh artifacts` phase and one
      `placement_probe.sh ref` phase, followed by re-hashing;
      `placement_probe.sh census` and `probe.sh census` are never used to
      rewrite committed censuses. A still-missing or mismatched input is
      classified as artifact acquisition failure rather than substituted.
- [ ] Relevant generated captures are invalidated before each regeneration
      or container handoff, so a failed handoff cannot be compared against
      stale outputs.
- [ ] The OpenROAD reference runs inside the pinned LibreLane container on
      the exact direct input with `set_routing_layers -signal Metal2-Metal5`,
      `set_global_routing_layer_adjustment Metal2-Metal5 0.3`, and
      `global_route -verbose -allow_congestion -guide_file`; command, exit
      code, runtime, logs, version, guide hash, usage-dump hash, and parse
      status are recorded.
- [ ] The reference usage dump uses the committed sky130 H/V edge accounting
      method, sums horizontal signal layers into H edges and vertical signal
      layers into V edges over `Metal2`-`Metal5`, and carries
      `origin_x_dbu`, `origin_y_dbu`, `tile_dbu`, `nx`, `ny` headers plus
      `H|V x y usage capacity` rows.
- [ ] The census records reference grid origin, tile width/height, nx, ny,
      total and per-direction capacity/usage/overflow, total wirelength,
      routed net count, runtime, warnings, and parse status; zero exit alone
      is never treated as success evidence.
- [ ] The grus-eda probes build with `cargo build --release -p grus-eda`,
      then run `grus-eda congestion --layer-adjust 0.3 --heatmap` and
      `grus-eda route --layer-adjust 0.3 --guide-out` as separate host-side
      processes on the exact same DEF without `--gcell-tracks`; argv, exit
      code, runtime, stdout/stderr, parsed metrics, warnings, first error,
      output presence/hash, and build status are recorded.
- [ ] The census records grus-eda grid origin/tile/nx/ny when available,
      total capacity, total demand, total overflow, maximum edge overflow,
      overflow GCell count, load/estimation runtime, guide net count, guide
      box count, guide layer histogram, and whether each metric was parsed or
      unavailable.
- [ ] Grid comparison reports exact equality or mismatch for origin, tile
      width/height, nx, and ny. Total capacity, demand, and overflow report
      signed integer gaps `(ours - reference)`, signed percent gaps, and
      absolute percent gaps, or comparison impossibility is classified.
- [ ] Guide comparison uses a stdlib-only parser, strict-positive interior
      overlap, and same-net matching. It reports reference/ours box counts,
      signed count delta and percent, box-weighted overlap, layer-aware
      weighted overlap, per-net median/minimum share, number of nets below
      0.70, missing/extra net counts, and up to 10 worst nets with counts.
- [ ] OpenROAD readback validation runs in separate container processes for
      the reference guide and the grus-eda guide with `set_wire_rc -layer
      Metal2`, `read_guides`, and `estimate_parasitics -global_routing
      -spef_file`; command, exit code, runtime, log, SPEF presence/hash,
      warning counts, errors, and parse status are recorded.
- [ ] Readback comparison separately counts `GRT-0234` unknown-net warnings,
      `EST-0026` missing-route warnings, and other errors for reference and
      grus-eda guides. The stale `GRT-0008` warning is not treated as a
      failure by itself.
- [ ] If the reference route, grus-eda route, guide parse, usage-dump parse,
      or readback capture is absent/unparsable, the census says comparison
      was impossible and classifies the blocker instead of implying agreement
      or disagreement.
- [ ] `first_blocking_class` is one of the pre-registered categories or
      `none`, with supporting evidence; a quality gap is not mislabeled as a
      tool/environment blocker.
- [ ] The compact committed `congestion_probe_census.json` is well under
      1 MB and includes environment, input hashes, reuse/regeneration
      decision, reference summary, grus-eda congestion summary, grus-eda
      route summary, aggregate comparison, guide comparison, readback
      comparison, first blocking class, up to 20 warning/error excerpts, and
      explicit `not_run` entries.
- [ ] Full logs, Tcl, guides, SPEFs, usage dumps, generated artifacts, and
      PDK content remain under gitignored `tests/designs/gf180mcu/runs/`;
      only the compact census and reproduction scripts are committed.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status multi-PDK or gf180mcu support claim is added.
- [ ] The design documents and monthly results-shard entry state exactly
      what ran, runtimes, counts, comparison outcomes, failures/findings,
      and what was not run.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
