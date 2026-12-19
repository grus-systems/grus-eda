# pico-flow-integration-probe — Comparison & census design

`emit compare` → `runs/flow-integration-probe/compare/
comparison.json`; `emit census` → committed
`tests/designs/picorv32/flow_integration_probe_census.json`.
Both **degrade, never fail**: every section is built
defensively — missing captures produce `null`/absent
fields plus a `warnings[]` entry, and `first_blocking_
class` still resolves. The committed census is the
deliverable; `comparison.json` is the full working
record.

## comparison.json shape (top level)

```
probe, generated_at, environment,
inputs            # artifacts.json content verbatim
chains            # ours {stages:{place,cts,
                  #   detailed_placement,guide},
                  #   composition_hashes, input_def}
                  # ref   {input_def, provenance}
routing           # {ours, ref} per-variant records
                  #   (routing.md)
guides            # {ours, ref, committed_reference}
displacement      # {ours, ref} parsed Placement
                  #   Analysis blocks
hpwl              # {ours, ref_recomputed,
                  #   reference_oracle, match}
cts_comparison    # ours report.json vs
                  #   picorv32.cts.reference.json
analysis          # {ours, ref} leg records
comparison        # completion_matrix, metrics
                  #   {placement_surface, routed_surface}
                  #   each {ours, ref, delta},
                  #   skew_shift {ours, ref}
first_blocking    # {class, leg, evidence}
warnings, not_run
```

## Required census contents → where they live

| acceptance item | census path |
|---|---|
| completion matrix | `comparison.completion_matrix` — rows per stage id (`chain-ours.place`, `chain-ours.cts`, `chain-ours.detailed_placement`, `chain-ours.guide`, `route-ours.{read_inputs,read_guides,detailed_route,check_antennas,write_def}`, `chain-ref.{read_inputs,detailed_placement,global_route,detailed_route,check_antennas,write_def}`, `analyze.{ours,ref}.{analyze_a,analyze_b}`), cols `{ours_done, ref_done, ours_runtime, ref_runtime}` style — adapt gf180's exact matrix shape |
| per-stage runtimes | stage records' `runtime_ms`/`runtime_s` + marker ms; census keeps a flat `runtimes{}` map stage→seconds for both chains |
| HPWL comparison | `comparison.hpwl` — ours getTermBBox recompute (dbu + µm), ref recompute, `picorv32.reference.json placed_hpwl_dbu` oracle, signed delta + % — plus place-stage self-reported HPWL kept separate (labeled `stage_reported`, different accounting surface) |
| CTS census vs committed reference | `cts_comparison` — fields: `inserted_instances` (ours vs ref 253 = 197 tree + 56 dummy), `tree_buffers` per-master map, `dummy_loads`, `sinks` (1597), `tree_depth` (4), `skew_setup/hold` (−0.034165), `latency_min/max` + spread ps (ours prior run: 38.343 ps vs ref 36.209 ps), `def_components` (10458), `def_signal_nets` (7008), `clock_net_hpwl`. Each `{ours, ref, delta}`; masters present in one side only listed verbatim |
| displacement censuses | `displacement.{ours,ref}` — `{total, average, max, moved?, log_excerpt}` parsed between `DP_BEGIN`/`DP_END`; `null` + warning when the leg never reached DP |
| DRC/antenna/via/wirelength per chain | `routing.{ours,ref}.{drc_violations, antenna, vias, wirelength_um, signal_nets, runtime_s}` |
| skew + WNS/TNS deltas | `comparison.metrics.routed_surface.{ours,ref,delta}` for `skew_setup`, `skew_hold`, `wns_setup`, `wns_hold`, `tns_setup`, `tns_hold` (whatever keys the metrics block emits — name them after the Tcl report fields verbatim) |
| skew shift per chain | `comparison.skew_shift.{ours,ref}` = `routed_surface.skew_setup − placement_surface.skew_setup` per chain (routed parasitics vs placement-estimate parasitics on the *same* DEF — isolates the CTS/routing parasitic delta) |
| `first_blocking_class` + verbatim evidence | `first_blocking.{class, leg, evidence}` — see classifier below |
| input provenance hashes | `inputs[]` — every pinned file `{path, group, bytes, sha256, expected?, match?}` + `chains.*.input_def`/`composition_hashes` link records + `environment` versions |

## Honesty rules (spec-mandated, enforced in emission)

- Every number traces to a capture under
  `runs/flow-integration-probe/` — no hand-copied
  values; the committed oracle JSONs are *inputs* to
  comparisons, labeled `reference_oracle`, never
  silently merged into ours/ref fields.
- DEF `UNITS` come from the file being analyzed —
  `def_metrics` reads each DEF's own UNITS line; dbu→µm
  conversions never assume 1000.
- Deltas are emitted **only where both chains produced
  the quantity**; single-sided quantities (e.g. the
  committed `picorv32.guide` census on a different
  design state) are labeled `committed_reference` /
  `single_sided` and never appear in a `delta` field.
- Missing sides are `null` **with a `reason` string**
  (which stage/class blocked) — never a fabricated
  agreement, never an omitted key.
- The exact parasitics command is recorded verbatim per
  leg (`analysis.{leg}.parasitics_command` = the
  `estimate_parasitics`/`extract_parasitics` Tcl lines
  as written) — spec: "record the exact parasitics
  command".

## Metrics surfaces (what "identical analysis" yields)

Per leg, two surfaces (analysis.md):

- `placement_surface` — `estimate_parasitics
  -placement` + `set_wire_rc -layer met2`: the
  pre-route parasitic estimate *on the routed DEF*.
- `routed_surface` — OpenRCX `extract_parasitics
  -lef_res` + SPEF round-trip: the real extraction.

Comparison deltas are ours−ref **within each surface**
(never across surfaces); `skew_shift` is the
within-chain routed−placement difference. This mirrors
the gf180 `metrics.{placement_surface,routed_surface}`
split exactly.

## first_blocking_class classifier

Ordered checks — first match wins; `leg` ∈
`{ours, ref, both, null}`; `evidence` = verbatim log
lines (`log_tail`/`first_error_with_stream`/
`bucket_excerpts`, capped ~4 KB):

1. `artifact_acquisition` — artifacts verdict ≠ `ok`
   (missing/mismatch input; both legs, evidence = the
   artifacts.json mismatch list).
2. `container_handoff` — docker/colima/image failure on
   either container phase (evidence = re-exec capture).
3. `place` — ours place stage incomplete.
4. `cts` — ours cts stage incomplete (or place→cts
   composition link broken).
5. `detailed_placement` — ours `chain-ours-dp` dpl
   process failed, *or* ref chain's DP markers absent
   with nonzero chain-ref exit before GR.
6. `guide` — ours `route --guide-out` stage incomplete
   (or dp→route link broken).
7. `drt_input` — `route-ours` failed at
   `read_inputs`/`read_guides`; or chain-ref failed
   before `detailed_route` (DP/GR leg).
8. `drt_run` — `detailed_route`/`check_antennas`/
   `write_def` stage incomplete or nonzero exit on
   either leg (evidence = DRT-FATAL/DRT-#### lines).
9. `analysis` — either analyze leg's processes failed.
10. `output_parse` — captures exist but a required
    parse (guide file, DEF metrics, Placement Analysis
    block, metrics block) came back empty where the
    stage claimed success.
11. `none` — every stage completed on both chains
    (DRC/antenna *counts* never block; they are
    measurements).

`blocking_leg`: `ours` if only ours-side evidence,
`ref` if only ref-side, `both` if the same class hit
both (e.g. artifact_acquisition, container_handoff).

## not_run (verbatim categories)

```
production_rust_changes, parameter_or_algorithm_tuning,
existing_harness_or_golden_modification,
reference_artifact_regeneration (generate_ref.sh,
generate_cts_ref.sh, generate_drt_ref.sh,
generate_guide_ours_spef.sh never invoked),
native_grus_eda_detailed_routing, hold_repair,
timing_driven_steps, multi_corner, other_designs
(aes/ibex/jpeg), multi_pdk, opensta_invocation,
pdk_data_or_large_artifact_commits,
committing_routed_or_post_cts_def_artifacts,
spef_artifact_commits,
input_mutation, extra_cli_flags,
other_probe_census_subcommands
```

## warnings (non-fatal, always listed)

- composition link mismatch (sha256 chain broken).
- `check_placement` nonzero verdict on any DEF.
- guide comparison overlap far from gf180's 0.949
  reference band (context only — different PDK/grid).
- HPWL recompute ≠ `picorv32.reference.json` oracle.
- `-allow_congestion` GR finished with reported
  overflow (ref guide quality context).
- clock-cell family census boundary note (inv_6 edge).
- any `skipped.txt` upstream of a completed stage.

## census.json top-level shape (committed file)

```
{
  "probe": "pico-flow-integration-probe",
  "generated_at": <iso>,
  "environment": {python, platform, container_image,
    openroad_version{per phase}, pdk{root, variant,
    files[{path,bytes,sha256}]}, grus_eda{version,
    build}},
  "inputs": [...],
  "chains": {ours:{stages, composition_hashes},
             ref:{input_def, provenance}},
  "routing": {ours:{...}, ref:{...}},
  "guides": {ours, ref, committed_reference},
  "displacement": {ours, ref},
  "hpwl": {...},
  "cts_comparison": {...},
  "analysis": {ours:{placement_surface,
    routed_surface, runtimes}, ref:{...}},
  "comparison": {completion_matrix,
    metrics:{placement_surface, routed_surface},
    skew_shift, hpwl, cts_comparison — mirrors of the
    above, deduplicated by reference where the gf180
    census inlined them},
  "first_blocking_class": "...",
  "blocking_evidence": "...",
  "blocking_leg": "...",
  "warnings": [...],
  "not_run": [...]
}
```

Field-for-field parity with the gf180 census is *not*
required — the schema above is the contract; where a
gf180 field has a direct analog (environment, inputs,
chains, routing, guides, analysis, comparison,
first_blocking_class, warnings, not_run) keep the same
key names so downstream readers treat both probes
uniformly.
