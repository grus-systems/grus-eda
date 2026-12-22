# jpeg-guide-accuracy-probe — Comparison + census

`emit_guide_accuracy_probe.py compare` (alias `comparison`)
reads every capture under `runs/guide-accuracy-probe/` and writes
`compare/comparison.json` — degrade-never-fail: missing legs
become `null` + reason, never exceptions. `emit census`
projects it into the committed `guide_accuracy_probe_census.json`.
All parsing is pure stdlib, same discipline as
`emit_flow_probe.py` / `emit_cts_probe.py`.

## Leg graph

```
artifacts (verdict gates everything)
  ├─ derived/jpeg.cts.sdc           (hash-checked vs flow census)
  ├─ upstream/<design>/…            (11 hash-verified copies)
  └─ committed inputs               (sha256-pinned)
       ├─ guide-spef/<d>.<c>.guide.spef        (grus chains only:
       │                                        jpeg.ours,
       │                                        picorv32.guide_iso)
       └─ surfaces/<d>/<c>/<stage>/            (8 openroad legs)
            guide  = pre-route DEF + guide parasitics
            routed = routed DEF + OpenRCX parasitics
```

## `comparison.json` top level

```json
{
  "generated_at": "…",
  "probe": "jpeg-guide-accuracy-probe",
  "container_image": "ghcr.io/librelane/librelane:3.0.16",
  "artifacts_verdict": "ok|missing|mismatch",
  "tcl_identical_modulo_paths": {
    "guide_ours_spef": true, "guide_ref": true, "routed": true
  },
  "environment": { "openroad_version": "…", "grus_eda_version": "…",
                   "python": "…", "platform": "…" },
  "inputs": { "committed": […], "upstream": {"jpeg": {…},
              "picorv32": {…}}, "derived": {…} },
  "guide_spef": { "jpeg.ours": {…}, "picorv32.guide_iso": {…} },
  "designs": {
    "jpeg":      { …per-design block… },
    "picorv32":  { …per-design block… }
  },
  "cross_design": { …Q5 summary… },
  "routed_recheck": { …per-leg routed-surface deltas vs source
                       censuses… },
  "guide_overlap_context": { …quoted source-census overlap
                       values… },
  "first_blocking_class": "none|<class>",
  "warnings":  [ … ],
  "not_run":   [ … ]
}
```

### Per-design block

```json
"jpeg": {
  "chains": {
    "ours":     { "guide_engine": "grus",
                  "guide":   {…surface record…},
                  "routed":  {…surface record…},
                  "guide_vs_routed": {…error distributions…} },
    "ref":      { "guide_engine": "openroad", …same… }
  },
  "cross_prediction": {
    "ours_guide_vs_ref_routed":   {…error distributions…},
    "ref_guide_vs_ours_routed":   {…error distributions…}
  },
  "sdc": {"path": "…/derived/jpeg.cts.sdc", "sha256": "…"}
}
```

A *surface record* = `{ok, parse_status, exit, runtime_s,
stage_times {read_inputs_ms, parasitics_ms, metrics_ms,
endpoints_ms}, scalars {wcs_setup, wcs_hold, lat_min, lat_max,
sink_pins, wns_setup_ns, tns_setup_ns, wns_hold_ns,
tns_hold_ns}, endpoint_counts {max, min, missing_min},
spef {path, bytes, sha256} | null, tcl_sha256, def_sha256,
sdc_sha256, warnings}`.

## Endpoint pairing + error distributions (Q1/Q2)

`endpoints.tsv` rows join **by pin name** (`get_full_name`
output — instance-path pin names, identical convention across
all surfaces because all DEFs derive from the same netlist).
For each ordered pair `(estimate_surface, routed_surface)`:

- `paired` = pins present in both TSVs with non-`-` values for
  the metric; `estimate_only`/`routed_only` counts recorded
  (expected ≈ 0 within a chain — same DEF lineage; nonzero
  across chains is data, e.g. constant-propagation endpoint
  differences).
- Per metric `m ∈ {max_arr_ns, max_slack_ns, min_arr_ns,
  min_slack_ns}` (`max_req`/`min_req` are carried in the TSV for
  debugging but not scored — slack already encodes
  arrival−required):
  - `err = estimate − routed` (signed; positive = guide
    over-estimates delay / under-estimates slack).
  - `signed`: `{n, min, max, median, p90}` — p90 of signed
    errors = "90% of endpoints err by at most this much in
    the pessimistic direction" is NOT what p90-of-signed means;
    the census records the raw distribution and the results
    shard interprets. Definitions fixed in `methods`:
    median/p90 = linear-interpolation percentiles
    (sort, rank `q·(n−1)`, interpolate floor/ceil — the
    cts-probe documented convention, ~6 lines stdlib, no
    numpy).
  - `abs`: `{n, median, p90, max}` over `|err|`.
  - `worst`: `{pin, estimate, routed, err}` = argmax `|err|`
    for `max_slack_ns` (the decision metric) — plus the same
    record for `max_arr_ns`.
- `wns_tns_deltas`: `{wns_setup_ns, tns_setup_ns, wns_hold_ns,
  tns_hold_ns}` = estimate scalars − routed scalars, plus
  `wcs_setup`/`wcs_hold`/`lat_min`/`lat_max` deltas as context.

`guide_vs_routed` (Q1) pairs a chain's `guide` surface with its
own `routed` surface. `cross_prediction` (Q3) pairs
`<chainA>.guide` with `<chainB>.routed` for A≠B — the full
2×2 per design is `{own, cross}` per chain, emitted as the two
off-diagonal cells plus the diagonal for completeness:

```
            routed=<chainA>   routed=<chainB>
guide=<chainA>    own (Q1)      cross (Q3)
guide=<chainB>    cross (Q3)      own (Q1)
```

(`chainA`/`chainB` = `ours`/`ref` for jpeg, `refval`/`guide_iso`
for picorv32.) Emitted per design under
`chains.<c>.guide_vs_routed` (diagonal) and
`cross_prediction` (off-diagonal).

## `cross_design` (Q5) + `guide_overlap_context` (Q4)

`cross_design` = compact per-design summary:
`{design: {guide_engines: {chain: engine},
median_abs_err_max_slack: {chain: value},
p90_abs_err_max_slack: {chain: value},
worst_abs_err_max_slack: {chain: value},
wns_setup_delta_ns: {chain: value}},
verdict_hint: free-text}` — evidence, not a gate.

`guide_overlap_context` quotes (never recomputes) the source
censuses' overlap values for Q4:
`{jpeg: {"ours_vs_ref_box_weighted_overlap": 0.031973,
"layer_aware": 0.020361, "source": "flow_probe_census.json
#guides.comparison.ours_vs_ref"}, picorv32: {"refval_vs_
guide_iso_box_weighted_overlap": 0.959968, …}}`.

## `routed_recheck`

Per `<design>.<chain>`: our routed surface's scalars minus the
source census's routed-surface scalars (jpeg:
`flow_probe_census.json analysis.<leg>.routed_surface.wns_tns`
+ `clock_skew`/`insertion_latency`; picorv32:
`flow_ablation_probe_census.json analysis.<leg>` same shape).
All deltas recorded verbatim; `max_abs_delta_ns` summarises.
Expected ≈ 0 (same image, same DEF bytes, same SDC) — nonzero
is a finding.

## `first_blocking_class` taxonomy

Ordered first-match across the pipeline (same discipline as
sibling probes — the class names *where* it stopped; leg
records carry detail):

| class | condition |
|---|---|
| `artifact_acquisition` | artifacts verdict ≠ `ok` (committed input missing/mismatched, or no complete upstream root) |
| `guide_spef` | `grus-eda sta --parasitics guide` nonzero exit / missing `--spef-out` / SPEF sha absent — grus-guide chains only |
| `def_parse` | surface failed at/before `read_inputs` completed, or DEF parse ERROR in log |
| `parasitics` | surface failed inside the `parasitics` stage (SPEF read error, `read_guides` failure, `estimate_parasitics`/`extract_parasitics` error) |
| `analysis_crash` | nonzero exit / missing `SURFACE-TIME` at `metrics`/`endpoints` |
| `endpoint_dump` | clean run but `endpoints.tsv` missing/empty or `ENDPOINTS_MAX == 0` |
| `output_parse` | clean run but scalars/TSV unparsable |
| `none` | all present legs `ok` and comparison emitted |

A skipped surface inherits the class of whatever blocked its
inputs (upstream gap → `artifact_acquisition`; missing grus SPEF
→ `guide_spef`). Per-surface independence: one failed leg never
blocks the other seven — pairwise comparisons that need the
failed leg emit `null` + reason. `first_blocking_class` is the
earliest-stage failure among all attempted-or-skipped legs;
`none` requires every one of the 8 surfaces `ok` (a phase-level
skip counts as its legs being skipped, not as `none`).

## Committed `guide_accuracy_probe_census.json` schema (compact)

Written by `census` after a real run; committed (< 1 MB — the
per-pin TSVs and SPEFs stay in `runs/`). Shape:

```json
{
  "probe": "jpeg-guide-accuracy-probe",
  "generated_at": "…",
  "container_image": "…",
  "environment": { "openroad_version": "…",
                   "grus_eda_version": "…", "python": "…",
                   "platform": "…" },
  "methods": { "endpoint_error": "estimate − routed, paired by
               pin name; signed {min,max,median,p90} + abs
               {median,p90,max}; percentiles = linear
               interpolation rank q·(n−1)",
               "worst_metric": "max_slack_ns argmax |err|",
               "wns_tns_delta": "estimate scalars − routed
               scalars",
               "guide_coverage": "guide net counts differ by
               engine (source censuses' guides.*.nets); clock-
               net parasitic modeling may differ between the
               grus-SPEF and OpenROAD-guide paths — exposed via
               surface lat_*/wcs_*/sink_pins scalars, recorded
               not corrected" },
  "inputs": { "verdict": "ok",
              "committed_files": [ {key, sha256, oracle,
               match} … ],
              "upstream": { "jpeg": {"source_root": "…",
               "files": [{staged, upstream, sha256,
               match} …]}, "picorv32": {…} },
              "derived": {"jpeg.cts.sdc": {sha256, match}} },
  "designs": {
    "<d>": {
      "chains": { "<c>": {
        "guide_engine": "grus|openroad",
        "surfaces": { "guide": {ok, runtime_s, wns_setup_ns,
         tns_setup_ns, wns_hold_ns, tns_hold_ns, endpoint_count,
         spef_sha256}, "routed": {…same…} },
        "guide_vs_routed": { "max_slack_ns": {signed:{…},
         abs:{…}, worst:{…}}, "max_arr_ns": {…},
         "min_slack_ns": {…}, "min_arr_ns": {…},
         "wns_tns_deltas": {…} } } },
      "cross_prediction": { "<a>_guide_vs_<b>_routed":
        {…same distribution shape, max_slack_ns only to keep
        size down; full 4-metric detail stays in
        comparison.json…} },
      "guide_overlap_context": {…quoted…}
    }
  },
  "cross_design": {…},
  "routed_recheck": { "<d>.<c>": {deltas…, max_abs_delta_ns} },
  "first_blocking_class": "…",
  "warnings": [ … ],
  "not_run": [ … ]
}
```

Size control: the committed census carries the full 4-metric
distributions for the two `guide_vs_routed` (Q1) pairs per
design — those are the spec's required "guide-vs-routed error
distributions" — plus `max_slack_ns`-only summaries for the
cross-prediction cells (Q3 needs the matrix, not four metrics
per cell). Everything else stays in `comparison.json`.

## `warnings` + `not_run`

`warnings`: every degrade event — skipped legs + cause,
`missing_min` counts per surface, `estimate_only`/`routed_only`
pin counts, any `tcl_identical_modulo_paths.<mode> == false`,
`routed_recheck` nonzero deltas, oracle-miss fields, grus
`sta` stderr anomalies (skipped cells/arcs — grus reports them
on stdout; parsed into `guide_spef.<leg>.skipped_summary`).

`not_run`: the full explicit non-goal list (overview
"Explicitly not run") plus any phase skipped by verdict —
verbatim strings, never implied.
