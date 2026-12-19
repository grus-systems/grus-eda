# pico-flow-ablation-probe — Comparison, drift & census design

`emit compare` → `runs/flow-ablation-probe/compare/
comparison.json`; `emit census` → committed
`tests/designs/picorv32/flow_ablation_probe_census.json`.
Both **degrade, never fail**: every section is built
defensively — missing captures produce `null`/absent
fields plus a `warnings[]` entry, and `first_blocking_
class` still resolves. The committed census is the
deliverable; `comparison.json` is the full working record.

The sibling census (`flow_integration_probe_census.json`)
is read at compare time as the **baseline oracle** for
both the drift comparison and the decomposition `total`
terms — labeled `committed_reference`, never silently
merged into this probe's measured fields.

## comparison.json shape (top level)

```
probe, generated_at, environment,
inputs            # artifacts.json content verbatim
chains            # refval {input_def, provenance, stages},
                  #   guide_iso {stages:{guide}},
                  #   cts_iso {stages:{cts}, composition_hashes}
routing           # {refval, guide_iso, cts_iso} per-variant
                  #   records (same schema as sibling
                  #   routing.{ours,ref})
guides            # {refval, guide_iso, committed_reference}
                  #   + guide_comparison (overlap, descriptive)
displacement      # {refval, cts_iso} parsed Placement
                  #   Analysis blocks; guide_iso = null+reason
cts_comparison    # cts-iso grus report.json vs
                  #   picorv32.cts.reference.json (descriptive)
analysis          # {refval, guide_iso, cts_iso} leg records
comparison        # completion_matrix, metrics
                  #   {placement_surface, routed_surface}
                  #   each {<metric>: {refval, guide_iso,
                  #   cts_iso, guide_effect, cts_effect,
                  #   delta_units}}, skew_shift, runtimes
decomposition     # the arithmetic below — per metric:
                  #   {total, guide_effect, cts_effect,
                  #    residual, pct_of_total?, caveat}
drift             # chain-refval vs committed sibling census
driving_baseline  # provenance note: which committed census
                  #   fields fed total/drift
first_blocking    # {class, leg, evidence}
warnings, not_run
```

## Required census contents → where they live

| acceptance item | census path |
|---|---|
| per-chain stage completion | `comparison.completion_matrix` — rows per stage id (`chain-refval.{read_inputs,detailed_placement,global_route,detailed_route,check_antennas,write_def}`, `chain-guide-iso.guide`, `route-guide-iso.{read_inputs,read_guides,detailed_route,check_antennas,write_def}`, `chain-cts-iso.cts`, `route-cts-iso.{read_inputs,detailed_placement,global_route,detailed_route,check_antennas,write_def}`, `analyze.<leg>.{analyze_a,analyze_b}`), sibling matrix shape |
| per-stage runtimes | stage records' wall `runtime_s`/`runtime_ms` + marker ms; `comparison.runtimes` flat map `chain.stage → seconds` for all three chains + analyze legs (sibling `runtimes` shape, legs renamed) |
| wirelength | `routing.<chain>.wirelength_um` (DEF-derived, surface-independent) + `routing.comparison` pairwise table extended to three chains |
| DRC census | `routing.<chain>.drc_violations` (non-blank `-output_drc` report lines; empty = 0) + `warning_error_census`/`code_census` DRT-#### histogram + verbatim excerpts |
| antenna census | `routing.<chain>.antenna` `{net_violations, pin_violations, violations, report_lines}` + `antenna_probe` |
| routed skew/latency | `analysis.<leg>.routed_surface.{clock_skew, insertion_latency}` + `comparison.metrics.routed_surface` |
| WNS/TNS setup+hold | `analysis.<leg>.{placement_surface,routed_surface}.wns_tns` + `comparison.metrics.*` |
| decomposition | `decomposition` — see below |
| DP displacement on grus CTS output | `displacement.cts_iso` — `{total, average, max, original_hpwl_um, legalized_hpwl_um, delta_hpwl_percent, …}` parsed between `DP_BEGIN`/`DP_END`; `displacement.refval` for the same-input reference; `displacement.guide_iso = null` + reason |
| drift vs committed census | `drift` — see below |
| input provenance hashes | `inputs[]` + `chains.*.composition_hashes`/`input_def` link records + `environment` versions |

## Decomposition arithmetic

For every metric `m` in the union of:

- `routing.*.wirelength_um` (surface: `routing`), and
- every key of the committed census's
  `comparison.metrics.placement_surface` and
  `.routed_surface` (15 keys each, identical key sets —
  `wns_setup_ns`, `tns_setup_ns`, `wns_hold_ns`,
  `tns_hold_ns`, `worst_clock_skew_{setup,hold}_ns`,
  `insertion_latency_{min,max}_ns`, `clock_sinks`,
  `def_components`, `def_signal_nets`,
  `clock_cell_instances`, `clock_net_count`,
  `clock_net_hpwl_dbu`, `check_placement_violations`;
  surface: `placement_surface`/`routed_surface`),

emit:

```
total          = committed_census.ours[m] − committed_census.ref[m]
                 (recomputed from the committed values; cross-
                 checked == committed delta field — mismatch is
                 a warning, the recomputed value is used)
guide_effect   = this_probe.chain-guide-iso[m] − this_probe.chain-refval[m]
cts_effect     = this_probe.chain-cts-iso[m] − this_probe.chain-refval[m]
residual       = total − guide_effect − cts_effect
                 (placement main effect + ALL interaction terms)
```

- Wirelength uses `routing.{ours,ref,guiso,ctsiso,refval}.
  wirelength_um`; analysis metrics use the corresponding
  `analysis.<leg>.<surface>` values via the same extraction
  the sibling's `comparison.metrics` uses.
- `pct_of_total` emitted for `guide_effect`, `cts_effect`,
  `residual` when `total != 0` (wirelength percent is the
  headline: spec's +6.2 %).
- Any leg missing the metric → that term is `null` +
  `reason`; `residual` is `null` unless all three terms
  exist. Never fabricate.
- **Caveat string, verbatim in every decomposition
  record**: `"main_effects_only: interaction terms
  (placement×guide, placement×cts, guide×cts, higher order)
  are unmeasured; chain-refval is a re-measurement and may
  drift from the committed reference baseline — see
  drift."`

## Drift comparison (chain-refval vs committed census)

Q1 asks whether the re-run reproduces the committed
chain-ref numbers. `drift` enumerates, per metric:

```
{metric, committed, rerun, delta, identical}
```

Coverage — every quantity the committed census recorded
for its ref leg that this probe re-measures:

- **Artifact hashes** (strongest determinism signal):
  `guide.sha256` vs `routing.ref.outputs.guide.sha256`
  (`9d61a228…`), `routed_def.sha256` vs
  `routing.ref.outputs.routed_def.sha256` (`64d76b6d…`),
  `drc_report.sha256`, `antenna_report.sha256` — all under
  `routing.ref.outputs.*`.
- **Routing scalars**: `wirelength_um`, `drc_violations`,
  `antenna.{net_violations,pin_violations,violations,
  report_lines}`, `signal_nets.{in_def,routed,unrouted}`,
  `vias.{total, per_cut_layer}`, `def_units_dbu`,
  `runtime_s`, `times.{detailed_placement_s, global_route_s,
  detailed_route_s, check_antennas_s, total_route_s}`.
- **Analysis surfaces**: every `comparison.metrics.
  {placement_surface,routed_surface}` key for the ref leg
  (the 15 keys above) + `skew_shift.ref`.
- **Displacement**: `displacement.ref.displacement.*`
  (total/average/max, HPWL before/after) vs
  `displacement.refval.displacement.*`.
- **Stage statuses / completion**: recorded as context,
  not drift metrics.

`identical` semantics: exact equality of the parsed values
(ints) / parsed floats. **No tolerance is invented** —
same image + same inputs + deterministic tool ⇒ identical
expected; `detailed_route` uses worker threads so genuine
nondeterminism is possible and is exactly what this check
exists to detect. Every `identical:false` entry is listed
verbatim in `drift.findings[]` and surfaced as a `warnings`
entry + results-entry finding. Runtimes are recorded but
**excluded from `identical`** (wall time is never
expected to reproduce); they appear in drift as
`{metric, committed, rerun}` context rows with
`identical: null`.

## Honesty rules (spec-mandated, enforced in emission)

- Every number traces to a capture under
  `runs/flow-ablation-probe/` or to the committed sibling
  census (labeled `committed_reference` / `driving_baseline`
  provenance). No hand-copied values.
- The committed census's chain-ours numbers enter **only**
  as `total`-term inputs with provenance — this probe never
  re-runs chain-ours (spec non-goal).
- DEF `UNITS` come from each DEF's own UNITS line;
  dbu→µm conversions never assume 1000.
- Deltas emitted **only where both sides produced the
  quantity**; single-sided quantities (committed
  `picorv32.guide` census on a different design state,
  sibling chain-ours values) are labeled and never appear
  in a `delta` field.
- Missing sides are `null` **with a `reason` string** —
  never fabricated agreement, never an omitted key.
- The exact parasitics command is recorded verbatim per
  leg (`analysis.<leg>.parasitics_command`).

## first_blocking_class classifier

Ordered checks — first match wins; `leg` ∈
`{refval, guide_iso, cts_iso, both, null}`; `evidence` =
verbatim log lines (capped ~4 KB):

1. `artifact_acquisition` — artifacts verdict ≠ `ok`
   (includes every sha256 mismatch — the spec's hard
   failure surfaces here first).
2. `container_handoff` — docker/colima/image failure.
3. `detailed_placement` — refval or cts-iso DP leg
   failed (refval DP failure also starves guide-iso).
4. `global_route` — refval or cts-iso GR stage failed.
5. `guide_iso` — `emit guide-iso` incomplete (grus route
   nonzero/timeout) or its guide missing/mismatched.
6. `cts_iso` — `emit cts-iso` incomplete.
7. `drt_input` — `read_inputs`/`read_guides`/`read_def`
   stage failure on any leg.
8. `drt_run` — `detailed_route`/`check_antennas`/
   `write_def` incomplete or nonzero on any leg.
9. `analysis` — any analyze leg's processes failed.
10. `output_parse` — captures exist but a required parse
    came back empty where the stage claimed success.
11. `none` — every stage completed on all three chains
    (DRC/antenna *counts* never block; they are
    measurements).

Ordering note: guide-iso/cts-iso host stages sit between
the refval container leg and the route legs in `all`, so
classes 5–6 follow the routing-input classes; a host-stage
failure still reports before `drt_input` because no DRT
leg could have consumed a missing artifact.

`blocking_leg`: the single chain if only one side has
evidence, `both` for shared causes (artifact_acquisition,
container_handoff, or refval DP starving guide-iso).

## not_run (verbatim categories)

```
production_rust_changes, parameter_or_algorithm_tuning,
existing_harness_or_census_modification (sibling probe +
gf180 probes untouched),
reference_artifact_regeneration (generate_ref.sh,
generate_cts_ref.sh, generate_drt_ref.sh,
generate_guide_ours_spef.sh never invoked),
chain_ours_rerun (committed census numbers reused with
provenance), interaction_term_chains (e.g. grus-place +
reference-CTS), native_grus_eda_detailed_routing,
hold_repair, timing_driven_steps, multi_corner,
other_designs (aes/ibex/jpeg), multi_pdk, opensta_invocation,
pdk_data_or_large_artifact_commits,
committing_routed_or_post_cts_def_artifacts,
spef_artifact_commits, input_mutation, extra_cli_flags,
other_probe_census_subcommands
```

## warnings (non-fatal, always listed)

- composition link mismatch (sha256 chain broken).
- `check_placement` nonzero verdict on any DEF.
- guide overlap far from the sibling's reference band
  (context only — different guide producers/inputs).
- any `drift.findings[]` entry (non-identical refval
  metric — the reproducibility finding itself).
- `displacement.cts_iso` materially different from
  `displacement.refval` (legalization-free property
  input-dependent — a finding, not a failure).
- `-allow_congestion` GR finished with reported overflow.
- HPWL/content oracle mismatch that sha256 did not already
  catch (defense in depth).
- any `skipped.txt` upstream of a completed stage.

## census.json top-level shape (committed file)

```
{
  "probe": "pico-flow-ablation-probe",
  "generated_at": <iso>,
  "environment": {python, platform, container_image,
    openroad_version{per phase}, pdk{root, variant,
    files[{path,bytes,sha256}]}, grus_eda{version, build}},
  "inputs": [...],
  "chains": {refval:{input_def, provenance, stages},
             guide_iso:{stages}, cts_iso:{stages,
             composition_hashes}},
  "routing": {refval:{...}, guide_iso:{...},
              cts_iso:{...}},
  "guides": {refval, guide_iso, committed_reference,
             comparison},
  "displacement": {refval, cts_iso, guide_iso:null},
  "cts_comparison": {...},
  "analysis": {refval:{placement_surface,
    routed_surface, runtimes}, guide_iso:{...},
    cts_iso:{...}},
  "comparison": {completion_matrix, metrics,
    skew_shift, runtimes},
  "decomposition": {...},
  "drift": {baseline, findings[], metrics[]},
  "driving_baseline": "flow_integration_probe_census.json
    @ <its generated_at> — committed ours/ref values used
    for total terms and drift comparison",
  "first_blocking_class": "...",
  "blocking_evidence": "...",
  "blocking_leg": "...",
  "warnings": [...],
  "not_run": [...]
}
```

Key names mirror the sibling census wherever an analog
exists (`environment`, `inputs`, `chains`, `routing`,
`guides`, `displacement`, `analysis`, `comparison`,
`first_blocking_class`, `warnings`, `not_run`) so
downstream readers treat both probes uniformly; chain
keys are `refval`/`guide_iso`/`cts_iso` (the spec's chain
names, snake_cased).
