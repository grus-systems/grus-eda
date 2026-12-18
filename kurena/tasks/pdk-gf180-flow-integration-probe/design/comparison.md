# Compare — `compare/comparison.json` + `first_blocking_class`

Host-side `emit_flow_integration_probe.py compare`
(degrade-not-fail: every block nulls-with-reason on
missing evidence, never aborts). The census projects
the interesting slices; `comparison.json` is the full
record.

## Top-level shape

```
{parse_status, generated_at,
 inputs: <artifacts.json verbatim>,
 chains: {
   ours: {stages: {place, cts, guide} — full records,
          completion: {place, cts, guide} →
            completed|failed|skipped|not_run + reason,
          post_cts_def: {path,bytes,sha256},
          guide: {path,bytes,sha256}},
   ref:  {input_def: staged gcd.cts.def stamp,
          provenance: "committed cts_probe ref DEF —
            construction not re-measured"}
 },
 routing: {
   ours: <variant record — routing.md>,
   ref:  <variant record>,
   comparison: <deltas: runtime_ms, wirelength_um,
     vias.per_cut_layer, vias.total, drc_violations,
     signal_nets routed/unrouted — ours − ref, each
     with both raw values; null where either side
     missing>
 },
 guides: {
   ours: {nets, boxes, bytes, sha256, layer_histogram},
   ref:  {…same…},
   no_cts_committed: {<congestion_probe_census.json
     guide + route metrics, verbatim>},
   comparison: {<parse_guide_file census deltas +
     compare_guides overlap ours↔ref and
     ours↔no_cts where applicable; per-key nulls>}
 },
 analysis: {
   ours: <leg record — analysis.md>,
   ref:  <leg record>,
   tcl_identical_modulo_def_path: true|false|null,
   parasitics_commands: {placement: "<verbatim>",
                         routed: "<verbatim>"}
 },
 metrics: {
   placement_surface: <two-sided table: wcs_setup,
     wcs_hold, wns/tns setup+hold, lat_min/max,
     sink_pins — ours vs ref + delta>,
   routed_surface:   <same keys, surface B>
 },
 skew_shift: {
   ours: {placement_wcs_setup, routed_wcs_setup,
          shift_ns = routed − placement},
   ref:  {…same…},
   quality_probe_committed: {ours: -0.00225103275724229,
     ref: -0.0024437119686153263,
     source: "cts_quality_probe_census.json
       comparison.metrics.wcs_setup",
     note: "different DEFs (post-CTS, unclocked-
       placement probes) — context, not a delta"},
   note: "shift is routed-minus-placement on the SAME
     DEF per chain; the quality values are a separate
     probe's -placement measurement on different DEFs"
 },
 completion_matrix: {
   "chain-ours.place": "completed|failed|…",
   "chain-ours.cts": …, "chain-ours.route": …,
   "route-ours.read_inputs": …, "route-ours.read_guides": …,
   "route-ours.detailed_route": …, "route-ours.check_antennas": …,
   "route-ours.write_def": …,
   "chain-ref.global_route": …, "chain-ref.detailed_route": …,
   "chain-ref.check_antennas": …, "chain-ref.write_def": …,
   "analyze.ours.<stage>" ×7, "analyze.ref.<stage>" ×7
 },
 first_blocking_class, blocking_leg, blocking_evidence,
 warnings, not_run
}
```

`completion_matrix` is the spec's per-stage completion
matrix flattened to `phase.stage → status` — derived
from `phases_completed`/stage records, `not_run` where
a phase never executed, `skipped` where
`skipped.txt` exists.

## Metric extraction

- Routing legs: `parse_log` gives `times`,
  `phases_completed`, `drc_violations`, `antenna`,
  `fatal`, `buckets`; DEF arithmetic on the routed
  output gives `wirelength_um`, `vias.*`;
  `signal_nets_in_def` on each staged input DEF.
- Guides: `parse_guide_file` → `{nets, boxes, bytes,
  sha256, layer_histogram}`; `compare_guides`
  (congestion probe's E4.1/E4.2 box-weighted,
  layer-aware overlap) for ours↔ref where net names
  intersect — clock nets differ by construction;
  the function's own `subset`/`comparable` flags are
  recorded, never forced.
- Analysis legs: adapted quality-probe leg builder —
  `phases_completed`, `scalars` (per-surface
  suffixed), `skew_tables` (positional pair),
  `check_placement` block, `staged_def`,
  `warnings`/`first_error`, `exit_code`,
  `runtime_ms`, `openroad_version`, `container_
  reexec`.
- Metrics deltas: ours − ref per key per surface;
  `fnum`/`inum` coercion, `null` on either side
  missing — the quality probe's `build_metrics`
  discipline.

## `first_blocking_class` — ordered classifier

Returns the **first** stage where a chain cannot
continue, scanning in pipeline order. Classes:

```
none | artifact_acquisition | container_handoff |
place | cts | guide |
drt_input | drt_run | analysis | output_parse
```

Scan order (first hit wins; `blocking_leg` records
`ours`/`ref`/`both`):

1. `artifact_acquisition` — `artifacts.json`
   missing/empty, `decision` not in
   {reused, regenerated}, any pinned input
   `match:false`/`present:false` after regen, or a
   regen exit nonzero with inputs still bad.
   Evidence: the failing input record(s) verbatim.
2. `container_handoff` — any container phase's
   `container_reexec.exit` nonzero/missing, or its
   `openroad_*.exit` shows the re-exec never ran
   (route-ours → chain-ref → analyze order).
3. `place` — `chains.ours.stages.place.completed`
   false (ran:false reason, nonzero exit, missing
   out_def, unparseable metrics).
4. `cts` — place completed, cts not.
5. `guide` — cts completed, route/guide-out not.
6. `drt_input` — ours leg: staged DEF absent
   (`skipped.txt`), or `read_def`/`read_sdc`/
   `read_lef`/`read_guides` stage incomplete in
   `phases_completed`/markers.
7. `drt_run` — ours leg: inputs read but
   `detailed_route`/`check_antennas`/`write_def`
   incomplete, nonzero exit, or `DRT-FATAL`.
   (Ref leg `global_route` failure maps here too —
   it is inside the routing process after inputs;
   `blocking_leg:"ref"`, evidence names the stage.)
8. `analysis` — ours analyze leg failed
   (`phases_completed` short of `instance_census`,
   nonzero exit, Tcl error) — **but only when both
   routing legs produced DEFs**; a missing leg DEF
   was already caught at `drt_input`/`drt_run`.
9. `drt_input` (ref) — same input-stage check on
   chain-ref.
10. `drt_run` (ref) — same run-stage check on
    chain-ref.
11. `analysis` (ref) — same analysis check on
    analyze/ref.
12. `output_parse` — `comparison.json` itself
    malformed, or a **completed** leg has null
    metric extraction (e.g. DEF parse raised
    `DefParseError`, scalars.tcl missing keys) —
    evidence names the gap.
13. `none` — everything completed and parsed.

Rationale for ours-before-ref within shared classes:
the spec's subject is "the first stage where the
grus-eda chain cannot continue" — ours is scanned
first; a ref-only failure is still caught (steps
9–11) with `blocking_leg:"ref"`. A ref routing
failure also leaves `analyze/ref` skipped — but
step 10 fires before step 11, so the class names
the routing failure, not its downstream skip.

`blocking_evidence` = verbatim: the stage record's
`reason`/`first_error`/`exit_code`, the last
completed marker vs first missing marker, the
`DRT-FATAL`/`CHECK_TCL_ERROR`/Tcl-error line, or
the parse gap — whichever the classifier hit,
truncated per `stderr_excerpt`/`log_tail` rules.
