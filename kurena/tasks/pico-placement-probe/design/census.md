# pico-placement-probe — census

Two artifacts: `runs/placement-probe/compare/comparison.json` (full
working record, gitignored) and the committed
`tests/designs/picorv32/placement_probe_census.json` (compact
projection, < 1 MB). Field names mirror the sibling censuses so the
three probes read alike.

## `inputs` (both artifacts share the `artifacts` verdict block)

`artifacts/artifacts.json` → `inputs` in comparison + census:
`{verdict, generated_at, files[]}` where each file =
`{group, key, logical_path, host_path, container_path, present, bytes,
sha256, sha256_oracle, content, match}`.

Pin table (`input_specs()`):

| group | key | consumed by | sha256 oracle | content check |
|-------|-----|-------------|---------------|---------------|
| pdk | `sky130_fd_sc_hd__tt_025C_1v80.lib` | all container legs | stamped | — |
| pdk | `sky130_fd_sc_hd.lef` | all container legs + place | stamped | — |
| pdk | `sky130_fd_sc_hd__nom.tlef` | all container legs + place | stamped | — |
| pdk_stamped | `rules.openrcx.sky130A.nom.calibre` | analyze_b | stamped | — |
| committed_oracle | `flow_integration_probe_census.json` | baseline + reproducibility | self | — |
| committed_oracle | `flow_ablation_probe_census.json` | driving baseline | self | — |
| committed_oracle | `picorv32.reference.json` | DEF content oracle | self | — |
| committed_oracle | `picorv32.cts.reference.json` | cts_comparison target | self | — |
| committed | `picorv32.sdc` | cts-p, quality ×2 | **authoring-time constant** `9aec84e0…` (no census records it; `oracle_source` says so) | — |
| committed | `picorv32.cts.sdc` | route-p, analyze | sibling census `inputs.files[]` | — |
| direct_input | `picorv32.floorplan.def` | place | sibling census | vs `reference.json` {components 10205, nets 6811, special 2, pins 411} |
| direct_input | `picorv32.placed.def` | quality ref leg | sibling census | vs `reference.json` (same expected) |
| reference_def | `picorv32.cts.def` | provenance only | sibling census | vs `cts.reference.json` {components 10458, nets 7008} |

`picorv32.guide` / `picorv32.drt.ours.reference.json` are **not**
pinned — nothing in chain-P consumes them (unlike the ablation probe,
which needed the guide oracle for its guide-iso content check).

## `comparison.json` top level

```
probe, generated_at, environment {python, platform, image,
  openroad_version per phase, grus_eda {version, build}},
inputs            <- artifacts verdict block
chains            <- per-stage records (below)
routing {p}        <- parse_routing_leg_p record (sibling shape:
                       ran/exit/times/stage_statuses/dp_markers/
                       surface/antenna/drc/vias/wirelength_um/
                       warning_error_census/phase_warnings/outputs)
displacement {p}   <- DP_BEGIN/DP_END census (sibling shape)
quality {per_net_hpwl, bin_density, congestion}
analysis {p}       <- build_analysis_leg_p record
comparison {
  completion_matrix {place, cts_p, route_p, quality_ours,
                     quality_ref, analyze_p},
  metrics {placement_surface, routed_surface, wirelength_um}
    -> per metric {p, refval_committed, placement_main_effect,
                   ablation_residual, interaction, delta_units,
                   caveat},
  skew_shift {p},
  runtimes {...flat stage->seconds map...}
}
place_reproducibility {...}
tritoncts_acceptance {...}        (also under chains.cts_p)
cts_comparison {...}              (chains.cts_p.cts vs
                                   picorv32.cts.reference.json)
congestion_reference {...}        (committed refval GRT evidence)
driving_baseline "..."
first_blocking_class, blocking_evidence, blocking_leg
warnings[], not_run[]
```

### `chains` records

- `chains.place` = the `place/place.json` stage record verbatim
  (argv, exit, runtime_ms, timed_out, metrics{legalization,
  global_placement, write, ...}, logs, out_def stamp,
  container_reexec n/a — host stage).
- `chains.cts_p` = `{staged_input, tcl, openroad_cts {command, exit,
  runtime_s, log_path, log_present}, openroad_version,
  container_reexec, stages {CTS-TIME parsed -> per-stage ms},
  tritoncts_acceptance, cts (parsed record), cts_comparison,
  outputs {cts_def, census, scalars}, fatal[], parse_status}`.
- `chains.route_p` = routing-leg-shaped record keyed `p`
  (`parse_routing_leg_p`): input_def staged stamp, guide_produced
  (`picorv32.p.guide`), legalized_def, dp_markers, stage_statuses,
  times/times_ms, buckets, warning_error_census, phase_warnings,
  surface parse, drc_violations, antenna, signal_nets, vias,
  wirelength_um, outputs.
- `chains.quality` = `{ours: leg record, ref: leg record}` where each
  leg = `{ran, skip_reason, staged_def, tcl, openroad_quality
  {command,exit,runtime_s,log}, nets_path/sha256, insts_path/sha256,
  scalars, nets_summary {count, hpwl_total_dbu, clock_nets,
  signal_nets}, insts_summary {count, skipped}, parse_status}`.
- `chains.analyze` = `{p: build_analysis_leg_p record}`.

## Committed census (`placement_probe_census.json`)

Same top-level shape as `flow_ablation_probe_census.json`:

```
probe: "pico-placement-probe"
generated_at, environment, inputs,
chains      — compact projections (stage completion, runtimes,
              acceptance verdicts, key outputs; NOT full logs)
routing {p + congestion}, displacement {p},
quality {per_net_hpwl summary + worst_nets + split + distribution +
         concentration, bin_density summary + bins arrays + top_bins
         + comparison, congestion_reference},
analysis {p surfaces},
comparison {completion_matrix, metrics (placement main effect +
            interaction per metric), skew_shift, runtimes},
place_reproducibility, tritoncts_acceptance, cts_comparison,
congestion_reference, driving_baseline,
first_blocking_class, blocking_evidence, blocking_leg,
warnings[], not_run[]
```

Census compaction rules (same discipline as siblings): logs, Tcl
bodies, per-pin/per-net full tables, and spef stay in `runs/`;
the census carries scalars, stamps, summaries, and top-N tables.
`quality.per_net_hpwl` keeps `distribution` + `concentration` +
`worst_nets` (top 20) — the complete `deltas.tsv` remains in
`compare/`.

## Placement main effect + interaction (per metric)

For each of the 31 metric slots (9 × 2 surfaces + 6 DEF-level +
wirelength):

```
p                        chain-P measured value
refval_committed         ablation census comparison.metrics.<s>.<k>.refval
                         (wirelength: routing.refval.wirelength_um)
placement_main_effect    p - refval_committed      (null if either missing)
ablation_residual        ablation census
                         decomposition.metrics.<s>.<k>.residual
interaction              ablation_residual - placement_main_effect
                         (null unless both present)
delta_units              committed units
caveat                   "additivity_assumed: ..." (analysis.md, verbatim)
```

Missing-value discipline: any `null` propagates; a metric is only
`interaction`-computed when both `p` and the committed residual exist.
The wirelength entry additionally carries `committed_delta_check`-
style self-verification: `p - refval_committed` must reproduce
arithmetic exactly (it is subtraction of recorded values — the check
is that both inputs were found, recorded as `baseline_found: true`).

## `first_blocking_class` ordering

Fixed precedence; first matching class wins:

1. `artifact_acquisition` — artifacts verdict != ok / pinned input
   missing or sha256/content mismatch.
2. `container_handoff` — container re-exec failed before any capture
   (docker/colima failure, image missing).
3. `place` — `emit place` incomplete (build missing/failed, binary
   missing, grus-eda nonzero/timeout, no place.def, metrics
   unparseable).
4. `tritoncts_cts` — cts-p openroad failure or `tritoncts_acceptance
   .accepted == false` (the reverse-composition blocker; evidence =
   last CTS-TIME marker + verbatim log error excerpt).
5. `detailed_placement` — route-p DP_BEGIN..DP_END incomplete or
   DRT-TIME detailed_placement_ms missing.
6. `global_route` — GR_BEFORE..GR_TIME incomplete.
7. `drt_input` — staged DEF/Tcl missing or DRT-FATAL command guard.
8. `drt_run` — detailed_route/check_antennas/write_def tail incomplete
   or no `picorv32.drt.p.def`.
9. `placement_quality` — either quality leg failed (independent
   deliverable; does not mask a healthy chain-P).
10. `analysis` — analyze leg p incomplete.
11. `output_parse` — captures exist but required parses failed
    (surface/scalars/census).
12. `none` — every required stage completed.

`blocking_leg` ∈ `{place, cts_p, route_p, quality_ours, quality_ref,
analyze_p, both, null}` — `both` when two legs block independently
(only possible for the quality pair).

`blocking_evidence` = verbatim excerpt(s): last completed stage
marker + the failing command's log tail (capped, sibling style).

## `not_run` (seed list — extend if implementation reveals more)

- `production_rust_changes` (crates/, Cargo.* untouched — acceptance)
- `parameter_or_algorithm_tuning`
- `existing_harness_or_census_modification` (sibling + gf180 probes
  untouched)
- `reference_artifact_regeneration` (generate_ref.sh,
  generate_cts_ref.sh, generate_drt_ref.sh never invoked)
- `baseline_chain_reruns` — chain-refval / chain-ours committed values
  reused; byte-determinism proven by the ablation probe
- `full_factorial_interaction_chains` — interaction terms come from
  subtraction with the additivity caveat only
- `grus_eda_cts_on_grus_placement` — already measured as chain-cts-iso
- `native_grus_eda_detailed_routing`
- `hold_repair`, `timing_driven_steps`, `multi_corner`, `multi_pdk`,
  `other_designs`, `opensta_invocation`
- `pdk_data_or_large_artifact_commits`, `committing_routed_or_post_cts_def_artifacts`,
  `spef_artifact_commits`, `input_mutation`, `extra_cli_flags`

## `warnings[]`

Sibling-style free-form findings: place drift
(`place_reproducibility.verdict != identical`), quality leg
skipped/missing nets join, `insts_skipped > 0`, core_bbox basis
fallback, GRT-0101 format-deviation notes, census cross-check
warnings (tree buffers vs report_cts, sink count vs STA, WCS vs
report_clock_skew — same checks as generate_cts_ref.sh step B).

## `## Files`

- `tests/designs/picorv32/emit_placement_probe.py` — census emitter +
  all parsers/aggregators.
- `tests/designs/picorv32/placement_probe.sh` — phase driver.
- `tests/designs/picorv32/placement_probe_census.json` — committed
  output.
- `tests/designs/picorv32/runs/placement-probe/compare/comparison.json`
  + `deltas.tsv` — working record (gitignored).
- `docs/results/<YYYY-MM>.md`, `docs/results.md`,
  `docs/benchmarks.md`, `tests/designs/README.md` — documentation
  updates.
- `kurena/tasks/pico-placement-probe/design/` — these documents.
