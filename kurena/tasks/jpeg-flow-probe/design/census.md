# jpeg-flow-probe — Census and comparison

`emit compare` reads every stage record under
`runs/flow-probe/` and writes `compare/comparison.json`;
`emit census` projects it into the committed
`flow_probe_census.json`. The contract is the picorv32
probe's: **degrade, never fail** — every missing or
incomplete piece becomes `unavailable`/`null`/`skipped`
with a reason, and the census still emits.

## `comparison.json` shape (jpeg deltas vs picorv32 marked *)

```json
{
  "probe": "jpeg-flow-probe",
  "design": "jpeg",
  "inputs": { "<group>": {present, bytes, sha256,
                          expected, actual, match} },
  "chains": {
    "ours": {
      "stages": {
        "place":  {record_path, argv, exit_code, runtime_ms,
                   timed_out, metrics, inputs, outputs,
                   completed, first_error, warnings},
        "cts":    {…same shape + report metrics…},
        "detailed_placement": {dp.json record: dpl capture,
                   dp_markers, check_placement, input_def,
                   legalized_def, tcl, hpwl{ours,ref},
                   completed},
        "guide":  {route.json record}
      },
      "completion_matrix": {"chain-ours.place": …,
                            "chain-ours.cts": …,
                            "chain-ours.detailed_placement": …,
                            "chain-ours.guide": …},
      "composition_hashes": {…verified sha256 links…}
    },
    "ref": {
      "cts_generation": {          // * NEW vs picorv32
        "script": {path, sha256},
        "capture": {command, exit_code, runtime_s, log},
        "output_def": {path, bytes, sha256},
        "parsed": {sinks, depth, tree_buffers, dummy_loads,
                   per-master census, skew, latency_min/max,
                   def_components, def_signal_nets,
                   clock_net_hpwl_dbu, clock_net_count}
      },
      "stages": {"detailed_placement": {…inside chain_ref.tcl…},
                 "global_route": {…}, "detailed_route": {…}},
      "completion_matrix": {"chain-ref.tritoncts": …,
                            "chain-ref.read_inputs": …,
                            "chain-ref.detailed_placement": …,
                            "chain-ref.global_route": …,
                            "chain-ref.detailed_route": …,
                            "chain-ref.check_antennas": …,
                            "chain-ref.write_def": …},
      "composition_hashes": {…}
    }
  },
  "routing": { "ours": {…}, "ref": {…} },   // routing.md shape
  "guides":  { "ours": {…}, "ref": {…},
               "committed_reference": {…jpeg.guide…} },
  "displacement": { "ours": {…}, "ref": {…} },
  "hpwl": { "ours": {…}, "ref": {…},
            "oracle_placed_hpwl_dbu": 1031640516 },
  "cts_comparison": { … },        // * ours cts report vs
                                  //   in-probe TritonCTS parse,
                                  //   labelled reference_measured
  "guide_comparison": { … },
  "analysis": { "ours": {…}, "ref": {…},
                "tcl_identical_modulo_def_path": true,
                "parasitics_commands": […] },
  "completion_matrix": { …all legs… },
  "runtimes": { …per-stage wall times… },
  "metrics": { …paired deltas… },
  "skew_shift": { … },
  "first_blocking_class": {"class": …, "leg": …,
                           "evidence": …},
  "warnings": […],
  "not_run": […]
}
```

## Completion matrix (stage ids)

```
chain-ours.place
chain-ours.cts
chain-ours.detailed_placement
chain-ours.guide
route-ours.read_inputs
route-ours.read_guides
route-ours.detailed_route
route-ours.check_antennas
route-ours.write_def
chain-ref.tritoncts                # * new vs picorv32
chain-ref.read_inputs
chain-ref.detailed_placement
chain-ref.global_route
chain-ref.detailed_route
chain-ref.check_antennas
chain-ref.write_def
analyze.ours.analyze_a
analyze.ours.analyze_b
analyze.ref.analyze_a
analyze.ref.analyze_b
```

Statuses: `completed | failed | skipped | not_run |
unavailable` — derived from stage records +
`skipped.txt`/`container_reexec.*` captures, never
assumed.

## Required census contents (acceptance mapping)

Every spec-required datum appears in
`flow_probe_census.json` (or is explicitly
`null`/`unavailable`+reason):

- **input hashes** — `inputs.*` for all pinned + derived
  entries (full sha256 in comparison.json; census may
  carry sha256_16 prefixes for readability).
- **per-stage records** — `chains.*.stages.*` +
  `chains.ref.cts_generation` with argv/exit/runtime/
  log pointer/parsed metrics.
- **composition hashes** — every verified sha256 link
  (floorplan→place, place→cts, cts→dp `read_def` extracted
  from the generated Tcl, legalized→route, staged
  route-ours copy, placed→tritoncts→chain_ref→dp,
  routed→analyze staged copies with `matches_source`).
- **guide metrics** — `guides.*` parse +
  `guide_comparison` + `guides.committed_reference`
  (descriptive census of committed `jpeg.guide`).
- **DRT metrics** — `routing.*`: exit, runtime_s, DRC
  violations, antenna verdicts, wirelength_um, vias,
  signal_nets, unrouted counts where emitted, per-stage
  `DRT-TIME` breakdown.
- **analysis results** — `analysis.*` both parasitic
  surfaces (placement-estimate + OpenRCX routed) +
  `metrics`/`skew_shift` deltas.
- **TritonCTS census** — `chains.ref.cts_generation.parsed`
  + `cts_comparison` pairing vs ours report.json
  (sinks, depth, tree vs dummy buffers per master,
  skew/latency, DEF counts, clock-net HPWL) — labelled
  `reference_measured`.
- **`first_blocking_class`** — class + leg + verbatim
  evidence.
- **`not_run`** — the explicit exclusion list (below).
- **warnings** — every degrade reason, hash-link break,
  parse gap, place non-convergence flag, guide warning
  count, DRC/antenna nonzero counts, Tcl-diff assertion
  failure, OOM-suspect exit — verbatim, none suppressed.

## `first_blocking_class` — ordered classifier

Picorv32's `BLOCKING_CLASSES` set, extended with the
jpeg-specific `tritoncts` class inserted between `guide`
and `drt_input` (it is the ref chain's composition gate —
upstream of every ref DRT input):

1. `artifact_acquisition` — pinned input missing/mismatch
   (artifacts verdict ≠ ok).
2. `container_handoff` — docker/colima re-exec failure
   (`container_reexec.*` nonzero / absent captures).
3. `place` — grus-eda place incomplete (nonzero exit, no
   DEF, unparseable metrics). **Non-convergence alone is
   NOT this class** — `converged=false` with complete
   DEF+metrics is a recorded measurement.
4. `cts` — grus-eda cts incomplete.
5. `detailed_placement` — dp leg incomplete (ours or
   ref; evidence names which).
6. `guide` — grus-eda route/guide-out incomplete.
7. `tritoncts` — **new**: `flow_probe_cts_ref.tcl` nonzero
   exit / Tcl error / missing `chain-ref/jpeg.cts.def`.
   Evidence: `chains.ref.cts_generation.{exit_code,
   runtime_s, log tail}`.
8. `drt_input` — routing leg missing staged DEF or guide
   (route-ours read_inputs/read_guides failure, or
   chain-ref pre-DRT stages after a tritoncts/dp/gr
   failure).
9. `drt_run` — openroad DRT process failed mid-run
   (DRT-FATAL, nonzero exit, OOM-suspect 137).
10. `analysis` — analyze_a/analyze_b process failure.
11. `output_parse` — outputs exist but required metrics
    unparseable.
12. `none` — every stage completed; differences are
    measurements, not blockers.

Evidence strings quote the stage record verbatim (exit
code, log tail, marker line) — a classifier hit must let
a reader find the failure without rerunning anything.

## Honesty rules (inherited verbatim from picorv32)

- Never fabricate: a stage that didn't run is
  `not_run`/`skipped`/`unavailable` with reason — never
  a guessed number.
- Never round: parsed values are verbatim tool output;
  deltas computed only from present pairs.
- Labels: `reference_measured` for the in-probe
  TritonCTS census (no committed oracle);
  `committed_reference` for `jpeg.guide` (committed but
  pre-CTS/no-tree state — descriptive only); `oracle`
  only for `jpeg.reference.json`-checked quantities
  (DEF counts, `placed_hpwl_dbu`).
- `warnings` collects: hash-link mismatches, parse gaps,
  place non-convergence, guide warnings count, DRC/
  antenna nonzero counts, tcl-diff assertion failures,
  OOM-suspect exits — all verbatim.

## `not_run` (picorv32 list, jpeg-adapted)

```
production_rust_changes,
parameter_or_algorithm_tuning,
existing_harness_or_golden_modification
  (picorv32 + gf180mcu probes unmodified),
reference_artifact_regeneration
  (generate_ref.sh / generate_cts_ref.sh /
   generate_drt_ref.sh / generate_guide_ref.sh /
   generate_guide_ours_spef.sh never invoked),
native_grus_eda_detailed_routing,
hold_repair,
timing_driven_steps,
multi_corner,
other_designs (aes/ibex),
multi_pdk,
opensta_invocation,
pdk_data_or_large_artifact_commits,
committing_routed_or_post_cts_def_artifacts,
spef_artifact_commits,
input_mutation,
extra_cli_flags,
other_probe_census_subcommands,
harness_imposed_timeouts
```

## `flow_probe_census.json` (committed, compact)

Top-level keys mirror `comparison.json` projected to
census scale (the picorv32 census shape): `probe`,
`design`, `inputs`, `chains.{ours,ref}` stage summaries +
composition hashes, `routing`, `guides`, `displacement`,
`hpwl`, `cts_comparison`, `guide_comparison`,
`analysis`, `metrics`, `skew_shift`,
`completion_matrix`, `runtimes`,
`first_blocking_class`, `warnings`, `not_run`.

Written only after a real run — a census emitted without
stage records would be fabrication; `emit census` emits
an all-`unavailable` skeleton loudly labelled when
`comparison.json` is absent.
