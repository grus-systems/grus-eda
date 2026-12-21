# jpeg-cts-variance-probe — Comparison + census

`emit_cts_variance_probe.py compare` (alias
`comparison`) reads every stage/capture record
under `runs/cts-variance-probe/` plus the four
`geometry/<d>.<e>.json` files and writes
`compare/comparison.json` — degrade-never-fail:
missing legs become `null` + reason, never
exceptions. `emit_cts_variance_probe.py census`
projects it into the committed
`cts_variance_probe_census.json`. All parsing is
pure stdlib, same discipline as the sibling
emitters.

## Leg graph

```
artifacts (verdict gates everything)
  └─ <d>/ours/<d>.cts.ours.def  (+ ours/<d>/<d>.cts.json)
       └─► analyze/<d>/ours/   (staged copy + analyze.tcl
            → sink_arrivals/clk_cells/node_pins/scalars)
  └─ <d>/ref/{<d>.cts.def, cts_census.txt, cts_scalars.tcl}
       (+ ref/<d>/openroad_cts_ref.* captures)
       └─► analyze/<d>/ref/
  └─ analyze/<d>/<e>/ + committed LEF
       └─► geometry/<d>.<e>.json   (host phase)
  └─ everything above
       └─► compare/comparison.json → census
```

`d ∈ {jpeg, picorv32}`, `engine ∈ {ours, ref}`
→ four analysis legs, four geometry legs.

## `comparison.json` top level

```json
{
  "generated_at": "…",
  "probe": "jpeg-cts-variance-probe",
  "container_image": "ghcr.io/librelane/librelane:3.0.16",
  "artifacts_verdict": "ok|missing|mismatch",
  "tcl_identical_modulo_input_paths": true,
  "tcl_inheritance": { "jpeg": "path_comment_only",
                       "picorv32": "path_comment_only" },
  "designs": { "jpeg": {…}, "picorv32": {…} },
  "cross_design": {…},
  "determinism": {…},
  "reference_recheck": {…},
  "first_blocking_class": "none|<class>",
  "warnings": […],
  "not_run": […]
}
```

### Per-design block

```json
"jpeg": {
  "inputs": { "placed_def_sha256": "…", "sdc_sha256": "…",
              "composition_link_ok": true },
  "engines": { "ours": {stage, out_def},
               "ref":  {stage, out_def, census} },
  "analysis": {
    "ours": { "ok": true, "stage": {…}, "scalars": {…},
              "skew_tables": {…}, "metrics": {…},
              "arrival_stats": {…}, "arrival_per_level": […],
              "level_loads": […], "buffer_mix": {…},
              "node_pins": {rows, arrivals_resolved, …},
              "check_placement": {…} },
    "ref":  { …same shape… }
  },
  "geometry": {
    "ours": { "ok": true, "nets": n, "resolved_nets": n,
              "unresolved_nets": n, "edges": n,
              "sink_points_resolved": n,
              "excluded_input_nets": ["clk"],
              "unresolved": {…counts…} },
    "ref":  { …same shape… }
  },
  "measurement": {
    "ours": { "wire_segments": {…Q1…},
              "slope_evidence": {…Q2…},
              "variance_decomposition": {…Q3…},
              "residual_structure": {…Q4…} },
    "ref":  { …same shape… }
  },
  "comparison": {
    "metrics": { "wcs_setup": {ours, ref,
                 delta_ours_minus_ref}, … },
    "arrival": {…},
    "wire_segments": { per-level delta table },
    "slope_evidence": { ours/ref/delta per granularity },
    "variance_decomposition": { share deltas },
    "residual_structure": { stat deltas },
    "engine_mix": {…}
  }
}
```

`metrics`/`arrival`/`engine_mix` blocks reuse the
sibling's normalized keys verbatim (same stat
definitions — `arrival_stats` is the same
function). **Non-goal guard:** the spec forbids
re-measuring the committed head-to-head census
scalars as this probe's output — they are
inputs. These blocks are retained ONLY as
surface-identity context: they exist so
`reference_recheck.surface_identity` can prove
the identical STA surface reproduces the
committed values field-for-field, and so the
results shard can quote arrival context next to
the Q1–Q4 evidence. The probe's deliverable
blocks are the four `measurement.*` ones per
design plus `cross_design`; no block re-derives
a head-to-head scalar as a finding of its own.
The four `measurement.*` blocks carry the
spec's Q1–Q4 evidence; field-level schemas are
in `measurement.md` and echoed in census
`methods`.

## `determinism` (all four DEFs vs committed oracles)

Per leg `{fresh_def_sha256, oracle_sha256,
oracle_source, identical}`:

| leg | oracle |
|---|---|
| jpeg/ours | `cts_probe_census.json` `drift.ours_jpeg.fresh_def_sha256` (`f441b222…`) |
| jpeg/ref | same census `drift.ref_jpeg.fresh_def_sha256` (`7ef405eb…`; cross-check `flow_probe_census.json` `chains.ref.cts_generation.out_def.sha256` — same value) |
| picorv32/ours | `drift.ours_picorv32.fresh_def_sha256` (`afe5f8ca…`) |
| picorv32/ref | `drift.ref_picorv32.fresh_def_sha256` (`59556c0c…`) + byte-compare vs committed `picorv32.cts.def` |

`reference_measured` — identical expected while
`crates/` is untouched; a diff is a recorded
finding + warning, never a silent substitute
(the fresh DEF is still what gets measured).

## `reference_recheck` (surface identity + scalars)

Two sections:

- `surface_identity`: per design per engine —
  our `arrival_stats`, `arrival_per_level`,
  `level_loads`, `buffer_mix`, `engine_mix`,
  `sink_pins`, `wcs_*`, `lat_*` vs the committed
  `cts_probe_census.json` values, field-by-field
  deltas. Expected **identical** (same DEF bytes
  + same Tcl surface + same metric stages); any
  nonzero delta is a finding — it would mean the
  surface silently diverged. Tolerance: exact
  equality on counts/structure; `<= 1e-6` ns on
  floats (same rounding path ⇒ expect 0.0;
  sibling measured delta = 0.0 everywhere).
- `in_cts_vs_analysis`: same shape as the
  sibling's — ref legs have in-CTS scalars
  (`cts_scalars.tcl` fresh + committed
  `picorv32.cts.reference.json` /
  `flow_probe_census.json`); ours legs record
  `no_in_cts_oracle`.

## `first_blocking_class` taxonomy

Sibling order preserved; one new class inserted
after `analysis_crash`:

| class | condition |
|---|---|
| `artifact_acquisition` | artifacts verdict ≠ `ok` |
| `binary_missing`/`build_failed` | ours phase cargo build failed / binary absent |
| `grus_cts` | ours stage nonzero exit / missing def-out / report parse failure |
| `def_parse` | analysis leg failed at/before `read_inputs`, or DEF parse ERROR |
| `tritoncts` | ref stage nonzero exit / missing `<d>.cts.def` / unparsable census |
| `clock_identification` | analysis completed but `sink_pins == 0` or no `core_clk` |
| `placement_illegal` | `check_placement` violations > 0 on any leg (metrics still recorded — expect on ref legs per sibling) |
| `analysis_crash` | analysis nonzero exit / missing `ANALYZE-TIME` at a later stage |
| `def_geometry` | **NEW** — geometry phase leg failed (DEF/LEF parse error, missing clk TSVs, unresolved driver map) — Q1–Q4 for that leg become `null`+reason, other legs still score |
| `output_parse` | clean run but scalars/TSV/skew tables unparsable |
| `none` | all legs `ok` and census emitted |

`skipped.txt` legs inherit the upstream class —
an ours failure blocks only `analyze/<d>/ours`
+ `geometry/<d>.ours`, a ref failure only the
ref pair; the other design's legs still run.

## Committed `cts_variance_probe_census.json` schema (compact)

```json
{
  "probe": "jpeg-cts-variance-probe",
  "generated_at": "…",
  "container_image": "…",
  "environment": { "openroad_version": "…",
                   "grus_eda_version": "…",
                   "python": "…" },
  "methods": {
    "wire_segment": "pin-position geometric estimate — no routed wires in post-CTS DEFs (CTS_NDR_0); star_um/hpwl_um/edge_um in um via route_quality_census.cell_pin_point (LEF mean-rect-center + orient, pin_pos_dbu convention); wire RC ∝ length under set_wire_rc met2",
    "slope_evidence": "dev = arrival − leg mean; pin_level OLS+Pearson+Spearman over sink edges; leaf_net over leaf-net aggregates; slope_ps_per_um",
    "variance_decomposition": "nested ANOVA exact telescoping SS_total = SS_within_leaf + Σ_k SS_between_k; uniform sink-driver level required",
    "residual_structure": "leaf-demeaned residuals; 8x8 grid between-cell SS share + 200-permutation seeded test (seed 20261221) + 4-NN correlation; structural by_leaf_master/by_level/corr_fanout",
    "arrival_stats": "<sibling definition verbatim>",
    "per_level": "<sibling definition verbatim>",
    "dummy_classifier": "<sibling definition verbatim>"
  },
  "inputs": { "verdict": "ok", "files": […] },
  "designs": {
    "<d>": {
      "comparison": {…per-design comparison block…},
      "stage_summaries": { "ours_cts": {…}, "ref_cts": {…},
        "analysis_<engine>": {…}, "geometry_<engine>": {ok, nets, …} },
      "arrival_stats": { "ours": {…}, "ref": {…} },
      "wire_segments": { "ours": {per_level:[…], totals:{…}},
                         "ref": {…} },
      "slope_evidence": { "ours": {pin_level:{…}, leaf_net:{…}},
                          "ref": {…} },
      "variance_decomposition": { "ours": {…}, "ref": {…} },
      "residual_structure": { "ours": {…}, "ref": {…} }
    }
  },
  "cross_design": {…},
  "determinism": {…},
  "reference_recheck": {…},
  "first_blocking_class": "…",
  "first_blocking_evidence": "…",
  "warnings": […],
  "not_run": […]
}
```

Size discipline: per-net edge lists and pin
points stay in `runs/` — the census carries
per-level distribution tables (≤ ~10 rows/leg),
scalar slopes/decomposition shares/residual
stats, deltas, stage summaries. Target < 1 MB.

Every committed input in `inputs.files[]`
carries non-null `expected_sha256` + `match`
(same acceptance rule as the sibling — jpeg.sdc
via flow-census oracle, picorv32.sdc via the
reused authoring-time pin).

## `warnings` + `not_run`

`warnings`: every degrade event — leg skipped +
cause, `root_anomaly`, `multi_driver_nets`,
`unclassified_drivers`/`unclassified_loads` > 0,
`unresolved_nets` > 0, `depth_nonuniform`,
`parent_anomaly`, `node_pins` unavailable/misses,
`tcl_identical` false, `tcl_inheritance` diff,
determinism diffs, oracle-miss fields,
`report_missing_fields`, `ss_sum_check` breach,
perm-test degenerate cases (zero-variance
population → stat `null`+reason).

`not_run`: the full explicit non-goal list
(overview) plus any phase skipped by verdict —
verbatim strings, never implied.
