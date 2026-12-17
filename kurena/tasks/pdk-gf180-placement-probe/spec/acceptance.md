# Acceptance — pdk-gf180-placement-probe

- [ ] `tests/designs/gf180mcu/placement_probe.sh` and
      `tests/designs/gf180mcu/emit_placement_probe.py` are committed,
      deterministic, stdlib-only on the Python side, and expose repeatable
      phases for artifacts, canonicalization/reference, grus-eda probe,
      validation, and census emission.
- [ ] Input pinning records presence, bytes, sha256, expected bytes/sha256,
      and match status for the tt Liberty, cell LEF, tech LEF, final SDC, and
      `runs/probe/21-openroad-ioplacement/gcd.def`; the census states whether
      artifacts were reused or regenerated.
- [ ] Missing or mismatched inputs trigger the existing committed
      `probe.sh env` + `probe.sh flow` regeneration path exactly once and are
      re-hashed afterward; `probe.sh census` is never used to rewrite the
      scoping census.
- [ ] Canonicalization runs inside the pinned LibreLane container, adapts
      sky130 `generate_ref.sh` step 3 by marking exactly OpenROAD master type
      `CORE` instances `UNPLACED`, writes a scratch canonical DEF under
      gitignored `runs/placement-probe/`, and records command, exit code,
      runtime, logs, output hash, and pre/post counts by master type and
      placement status.
- [ ] The grus-eda probe builds with `cargo build --release -p grus-eda`,
      then runs `grus-eda place --target-density 0.55` on the exact canonical
      DEF as a separate process; argv, exit code, runtime, stdout/stderr,
      parsed metrics, warnings, first error, output presence/hash, and build
      status are recorded.
- [ ] The census records global-placement iteration count, convergence,
      initial/final overflow when available, grus-eda HPWL values,
      legalization displacement, and whether each metric was parsed or
      unavailable; zero exit alone is never treated as success evidence.
- [ ] The OpenROAD reference runs inside the pinned container on the exact
      same canonical DEF with `global_placement -density 0.55` and
      `detailed_placement`; command, exit code, runtime, logs, version,
      output hash, and parse status are recorded.
- [ ] Prior canonical/reference/comparison captures are invalidated before
      each container handoff or regeneration, so a failed handoff cannot be
      compared against stale outputs.
- [ ] The grus-eda output DEF is independently read by OpenROAD;
      `check_placement -verbose` exit status, full relevant output, and a
      parsed violation count or explicit parse failure are recorded.
- [ ] A separate OpenROAD `detailed_placement` validation of the grus-eda
      output records total/average/max displacement and delta HPWL when
      printed, or explicitly records that they could not be parsed; the
      post-validation mutated placement is not used as the grus-eda output.
- [ ] Both grus-eda and reference HPWL values are independently recomputed
      with the same OpenROAD `getTermBBox` arithmetic. The census reports
      signed DBU gap, signed percent gap, absolute percent gap, and whether
      the absolute gap is within the existing 5% measuring stick.
- [ ] The exact integer DBU difference between grus-eda stdout
      `final_hpwl` and OpenROAD's recomputation on the grus-eda output is
      reported, or the missing parse is classified.
- [ ] If either independent HPWL recomputation or the reference output is
      absent/unparsable, the census says comparison was impossible and
      classifies the blocker instead of implying agreement or disagreement.
- [ ] `first_blocking_class` is one of the pre-registered categories or
      `none`, with supporting evidence; a quality gap is not mislabeled as a
      tool/environment blocker.
- [ ] The compact committed `placement_probe_census.json` is well under 1 MB
      and includes environment, input hashes, reuse/regeneration decision,
      canonicalization summary, grus-eda probe summary, reference summary,
      validation summary, HPWL comparison, first blocking class, up to 20
      warning/error excerpts, and explicit `not_run` entries.
- [ ] Full logs, Tcl, DEFs, large reports, generated artifacts, and PDK
      content remain under gitignored `tests/designs/gf180mcu/runs/`; only
      the compact census and reproduction scripts are committed.
- [ ] No production Rust files, `Cargo.toml`, or `Cargo.lock` are modified.
- [ ] No README/status multi-PDK or gf180mcu support claim is added.
- [ ] The design documents and monthly results-shard entry state exactly
      what ran, runtimes, counts, comparison outcomes, failures/findings,
      and what was not run.
- [ ] `cargo test --workspace --profile verify` and clippy `-D warnings`
      pass.
