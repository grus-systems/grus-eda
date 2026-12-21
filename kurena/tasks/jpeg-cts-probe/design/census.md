# jpeg-cts-probe — Comparison + census

`emit_cts_probe.py compare` (alias `comparison`) reads
every stage/capture record under `runs/cts-probe/` and
writes `compare/comparison.json` — degrade-never-fail:
missing legs become `null` + reason, never exceptions.
`emit_cts_probe.py census` projects it into the committed
`cts_probe_census.json`. All parsing is pure stdlib,
same discipline as `emit_flow_probe.py` /
`emit_cts_quality_probe.py`.

## Leg graph

```
artifacts (verdict gates everything)
  └─ <d>/ours/<d>.cts.ours.def  (+ ours/<d>/<d>.cts.json
       stage record; product written by the grus-eda argv)
       └─► analyze/<d>/ours/   (staged copy of ours def)
  └─ <d>/ref/{<d>.cts.def, cts_census.txt, cts_scalars.tcl}
       (+ ref/<d>/openroad_cts_ref.* captures; products
        written by the committed Tcl's /work paths)
       └─► analyze/<d>/ref/    (staged copy of ref def)
```

Tool-written products live design-first at
`runs/cts-probe/<d>/{ours,ref}/`; probe-side captures live
phase-first at `runs/cts-probe/{ours,ref}/<d>/` (the hybrid
layout — harness.md "Run layout").

`d ∈ {jpeg, picorv32}`, `engine ∈ {ours, ref}` → four
analysis legs. Each analysis leg is `ok` per
`analysis.md`'s criteria (exit 0 + all `ANALYZE-TIME`
markers + required scalars parsed).

## `comparison.json` top level

```json
{
  "generated_at": "…",
  "probe": "jpeg-cts-probe",
  "container_image": "ghcr.io/librelane/librelane:3.0.16",
  "artifacts_verdict": "ok|missing|mismatch",
  "tcl_identical_modulo_def_path": true,
  "designs": {
    "jpeg":      { …per-design block… },
    "picorv32":  { …per-design block… }
  },
  "cross_design": { …Q6 flip summary… },
  "drift":      { …informational baseline comparisons… },
  "reference_recheck": { …in-CTS vs analysis-surface deltas… },
  "first_blocking_class": "none|<class>",
  "warnings":  [ … ],
  "not_run":   [ … ]
}
```

### Per-design block

```json
"jpeg": {
  "inputs": { "placed_def_sha256": "…", "sdc_sha256": "…",
              "composition_link_ok": true },
  "engines": {
    "ours": { "stage": {…grus-eda cts record…},
              "out_def": {"path","bytes","sha256"} },
    "ref":  { "stage": {…openroad_cts_ref quartet +
                         parsed cts_census/scalars/report
                         surface…},
              "out_def": {…}, "census": {…} }
  },
  "analysis": {
    "ours": { "ok": true, "stage": {…markers, exit,
               runtime_s, parse_status…},
               "scalars": {…}, "skew_tables": {…},
               "metrics": {…normalized surface…},
               "arrival_stats": {…}, "level_loads": […],
               "buffer_mix": {…}, "check_placement": {…} },
    "ref":  { …same shape… }
  },
  "comparison": { "metrics": { "wcs_setup": {"ours":…,
                 "ref":…,"delta_ours_minus_ref":…}, … },
                 "arrival": {…}, "engine_mix": {…} }
}
```

`metrics` normalized keys (all in ns unless noted):
`wcs_setup`, `wcs_hold`, `lat_min`, `lat_max`,
`lat_spread = lat_max − lat_min`, `sink_pins`,
`wns_setup_ns`, `tns_setup_ns`, `wns_hold_ns`,
`tns_hold_ns`, `clock_net_hpwl_dbu`,
`clock_net_count`, `clock_cell_instances`,
`def_components`, `def_signal_nets`. `delta_ours_minus_ref`
is computed only when both legs are `ok`; otherwise
`null` + the missing leg named.

`composition_link_ok` = sha256(`--def` arg) ==
sha256(pinned `<d>.placed.def`) recorded in the ours stage
— the identical-input proof. The ref leg's link is
implicit: its committed Tcl `read_def`s the same pinned
path; the Tcl file's sha256 is stamped in the leg record.

### `tcl_identical_modulo_def_path`

The four generated `analyze/<d>/<e>/analyze.tcl` files are
diffed pairwise after blanking every line containing
`/work/` (the DEF + SDC input-path tokens); result is a
single bool + per-leg sha256s. `false` is a
probe bug, recorded as a warning — the comparison is
still emitted (the surface may still be identical in
practice; the check exists to *prove* it).

## Arrival-distribution statistics (`arrival_stats`)

Computed in Python from `sink_arrivals.tsv` (columns
`pin \t arrival_max_rise \t net_name`). Population over
the leg's own sink set — never pooled across legs or
designs.

```json
"arrival_stats": {
  "count": 4375, "min": …, "max": …, "spread": …,
  "mean": …, "stdev": …, "p50": …, "p90": …, "p99": …
}
```

(`net_unclassified`/`malformed`/`parse_status` are
`sink_arrivals` sibling fields in `comparison.json`, not
inside `stats`; the census projects `stats` →
`arrival_stats.<engine>` and the per-level table →
`arrival_per_level.<engine>`.) The per-level rows carry
the same stat fields plus `level`/`sinks`:

```json
"arrival_per_level": [ {"level": 0, "sinks": n,
  "min":…,"max":…,"spread":…,"mean":…,"stdev":…,
  "p50":…,"p90":…,"p99":…}, … ]
```

Definitions (fixed, recorded in census `methods`):

- `spread = max − min` (same quantity as `lat_spread`).
- `stdev` = **population** standard deviation
  (`statistics.pstdev`).
- Percentiles p50/p90/p99: linear-interpolation method —
  sort values, rank `q·(n−1)`, interpolate between floor
  and ceil (the `numpy default`/`statistics.quantiles`
  `inclusive` equivalent, implemented in ~6 lines of
  stdlib; documented so results are reproducible without
  numpy).
- `per_level` uses the BFS reconstruction below; level 0
  = sinks driven directly by the root buffer's output
  net. Sinks whose net has no `clk*` driver (shouldn't
  happen — recorded count `unclassified_drivers`) are
  excluded from `per_level` but **included** in the
  overall stats; `net_unclassified` counts TSV rows with
  `net_name == "-"`.

## Tree-level reconstruction (`level_loads`, Q3/Q4)

Built per leg from `clk_cells.tsv` + `sink_arrivals.tsv`:

1. Parse `clk_cells.tsv` → cells `{iname: {master,
   in_nets[], out_nets[], out_fanouts[]}}`; dummy =
   `out_nets == ["-"]` or all `out_fanouts <= 1`
   (reference `fanout <= 1` convention; `out_fanouts`
   entries correspond 1:1 to `out_nets` entries).
2. **Root** = the `clk*` cell whose every `in_nets`
   entry is not any other `clk*` cell's `out_nets`
   entry. Expected exactly 1 (the `clkbuf_16` root both
   engines emit); 0 or >1 → recorded `root_anomaly`
   with the candidate list, BFS proceeds from all
   candidates and the anomaly is a census warning.
3. **BFS levels**: `level(root) = 0`; for each other
   cell, `level(c) = 1 + min(level(d) for d in drivers)`
   where `drivers(c)` = `clk*` cells whose `out_nets`
   intersect `c.in_nets`. Nets may be shared names —
   join on net-name strings (both TSVs come from the
   same DEF so names are unique per net).
4. **Sink level** = `level(driver_of(sink_net)) + 1`;
   sinks on the root's *input* net or with no `clk*`
   driver → `unclassified`.
5. **Dummy level** = `level(driver_of(dummy.in_net)) +
   1`.
6. `level_loads` rows: `{level, buffers, sinks, dummies,
   fanout_min, fanout_max, fanout_mean}` where fanout is
   the out_fanouts of that level's buffers (dummies
   contribute their `<=1` fanout, recorded separately
   via `dummies` count — fanout stats over buffers only,
   matching how the reference reports load).

Sanity cross-checks recorded per leg: `clock_cell_
instances` (Tcl) == `len(clk_cells.tsv)` (Python);
`sink_pins` (Tcl) == `count` (TSV); dummy count vs the
engine's own report (`ours.report.dummy_loads`, ref
`cts_census` fanout≤1 count); `tree_depth` (report) ==
max BFS level + 1 within ±1 (BFS counts buffer levels;
report depth convention may count sink hops — record
both, never force equality).

**The two level-numbered tables use different
conventions — do not compare their `level` fields
directly.** `level_loads` places each sink at
`level(driver) + 1` (it "hangs below" its driving
cell), while `arrival_per_level[].level` is the
*driving cell's own* BFS level (level 0 = sinks on the
root buffer's output net). The same sink population
therefore appears one level lower in
`arrival_per_level` than in `level_loads` — e.g. the
measured jpeg ours tree shows arrival level 4 and a
`level_loads` sink row at level 5. `level_loads` is
the table for "how many buffers/sinks/dummies sit at
each depth"; `arrival_per_level` is the table for
"arrival stats of sinks driven from each depth".

`buffer_mix` per leg: `{master: count}` over `clk_cells`
split into `tree` (out_fanouts > 1 or has out_nets) vs
`dummy` classes, plus `{tree: {…}, dummy: {…}}` — the
Q5 evidence next to the skew deltas.

## `cross_design` (Q6)

```json
"cross_design": {
  "wcs_setup_delta": {"jpeg": ours-ref, "picorv32": ours-ref},
  "lat_spread_delta":  {…},
  "verdict_hint": "free-text one-liner computed from
                    sign flips — evidence, not a gate"
}
```

Free-text only; the interpretation lives in the results
shard.

## `drift` + `reference_recheck` (informational, never gating)

- `drift.ours_picorv32`: fresh ours DEF sha256 vs stale
  `picorv32.cts.ours.def` sha256; `identical: bool`;
  when different, first-diff note = expected cause
  (`repair_clock_levels` dummy pass postdates the stale
  artifact — recorded, not asserted).
- `drift.ref_jpeg`: fresh ref DEF sha256 vs
  `flow_probe_census.json` `chains.ref.cts_generation.
  out_def.sha256` (`7ef405eb…`); plus scalar recheck vs
  that census's `cts_scalars`/`cts_generation.scalars`
  fields (`reference_measured`).
- `drift.ref_picorv32`: fresh ref DEF sha256 vs the
  present `picorv32.cts.def` file (byte-compare) +
  field recheck vs committed `picorv32.cts.reference.json`.
- `drift.ours_jpeg`: `no_baseline` (the flow probe's
  ours leg ran on a different input DEF).
- `reference_recheck.analysis_vs_in_cts`: per design per
  engine where an in-CTS number exists (jpeg ref via
  flow census `chains.ref.cts_generation.scalars` +
  `cts_scalars`; picorv32 ref via
  `picorv32.cts.reference.json`; picorv32 ours has **no**
  committed in-CTS oracle — stale artifact excluded) —
  placement-surface `wcs/lat` deltas between the
  in-CTS process numbers and this probe's analysis
  process. Expected class: ~1 ps process-dependent STA
  deltas (the flow probe already measured this); larger
  diffs are findings.

## `first_blocking_class` taxonomy

Ordered first-match across the leg graph (same
discipline as sibling probes — the class names *where*
the pipeline stopped, the leg records carry the detail):

| class | condition |
|---|---|
| `artifact_acquisition` | artifacts verdict ≠ `ok` (missing/mismatched pinned input) |
| `binary_missing`/`build_failed` | ours phase cargo build failed / binary absent (ours legs only) |
| `grus_cts` | ours stage nonzero exit / missing def-out / report parse failure |
| `def_parse` | analysis leg failed at/before `read_inputs` completed, or DEF parse ERROR in log |
| `tritoncts` | ref stage nonzero exit / missing `<d>.cts.def` / unparsable census |
| `clock_identification` | analysis completed but `sink_pins == 0` or no `core_clk` clock found |
| `placement_illegal` | `check_placement` violations > 0 on any leg (metrics still recorded) |
| `analysis_crash` | analysis nonzero exit / missing `ANALYZE-TIME` at a later stage |
| `output_parse` | clean run but scalars/TSV/skew tables unparsable |
| `none` | all four legs `ok` and comparison emitted |

`skipped.txt` legs (source DEF absent) inherit the
upstream class — an ours failure blocks only
`analyze/<d>/ours`, a ref failure only
`analyze/<d>/ref`; the other design's legs still run and
score.

## Committed `cts_probe_census.json` schema (compact)

Written by `census` after a real run; committed
(< 1 MB — the per-pin TSVs stay in `runs/`). Shape:

```json
{
  "probe": "jpeg-cts-probe",
  "generated_at": "…",
  "container_image": "…",
  "environment": { "openroad_version": "…",
                   "grus_eda_version": "…" },
  "methods": { "arrival_stats": "…", "per_level": "…",
               "dummy_classifier": "…" },
  "inputs": { "verdict": "ok", "files": [ …pinned
               inputs with sha256 + oracle match… ] },
  "designs": {
    "<d>": {
      "comparison": { …the per-design comparison block… },
      "stage_summaries": { "ours_cts": {exit,runtime_ms,
        completed, sinks, tree_depth, inserted,
        first_error}, "ref_cts": {exit,runtime_s,
        sinks, inserted, first_error},
        "analysis_<engine>": {ok, runtime_s, wcs_setup,
        wcs_hold, lat_min, lat_max} },
      "balance_evidence": "report_fields_only",
      "arrival_stats": { "ours": {…overall…},
                         "ref": {…overall…} },
      "arrival_per_level": { "ours": […], "ref": […] },
      "level_loads": { "ours": […], "ref": […] }
    }
  },
  "cross_design": { … },
  "drift": { … },
  "reference_recheck": { … },
  "first_blocking_class": "…",
  "warnings": [ … ],
  "not_run": [ … ]
}
```

Every committed input in `inputs.files[]` carries
non-null `expected_sha256` + `match`: `jpeg.sdc` via
the flow-census oracle, `picorv32.sdc` via the
authoring-time pin (harness.md) — the acceptance
"sha256 verification of every committed input" is
mechanically checkable from this section alone.

The per-pin TSVs, staged DEFs, full skew-report tables,
and the large `comparison.json` stay in
`runs/cts-probe/` (gitignored); the census embeds the
compact per-level tables (`arrival_per_level`,
`level_loads` — a few rows per leg) plus overall stats,
deltas, and stage summaries — the committed record
answers "what ran, what it measured, where it stopped"
at review size.

## `warnings` + `not_run`

`warnings`: every degrade event — leg skipped + cause,
`root_anomaly`, `multi_net` TSV rows, `net_unclassified`
> 0, `unclassified_drivers` > 0, `tcl_identical` false,
drift diffs, oracle-miss fields, `report_missing_fields`.

`not_run`: the full explicit non-goal list (overview
"Explicitly not run") plus any phase skipped by verdict —
verbatim strings, never implied.
