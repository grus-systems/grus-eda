# pico-placement-probe — analysis

How captures become numbers: the Part-2 placement-quality aggregations
(per-net HPWL, bin density, congestion proxy), the placement main
effect, and the interaction arithmetic. All aggregation is Python in
`emit compare`; the only new in-container measurement Tcl is
`quality.tcl` (chains.md). The routed analysis surface is the sibling's
identical pair — no new parsing.

## Per-net HPWL distribution (`quality.per_net_hpwl`)

Input: `quality/{ours,ref}/nets.tsv` — `hpwl_dbu`, `nterms`,
`is_clock`, `net_name` per non-special net (6,811 expected each).

Join: inner join on `net_name` (verbatim odb `getName`; identical
netlist ⇒ identical names). Emit `compare/deltas.tsv`
(`net_name, nterms, is_clock, hpwl_ours, hpwl_ref, delta`) — the full
per-net table stays in `runs/` (gitignored); the census carries the
distribution summary plus the worst nets.

Recorded fields:

- `nets`: `{ours, ref, joined, only_in_ours, only_in_ref}` — a
  nonzero `only_in_*` count is a finding (name-mangling or netlist
  drift), never silently dropped.
- `hpwl_total_dbu` per leg + `delta_dbu` + `delta_percent` —
  cross-checked against the committed recompute values (202,260,808 /
  211,641,849) and `place_reproducibility`.
- `clock_signal_split`: for `is_clock ∈ {0,1}` —
  `{nets, hpwl_ours, hpwl_ref, delta_dbu, delta_percent}`. Answers
  whether the total delta concentrates on the clock distribution
  (pre-CTS: the direct clk→CK net(s) plus any gated/branching clock
  paths) vs signal nets.
- `distribution`: over `delta = hpwl_ours − hpwl_ref` —
  `{n, mean, min, max, sum_abs, sum_pos, sum_neg, median,
    p90_abs, p99_abs}` and `concentration`: the share of `sum_abs`
  carried by the top 1% / 5% / 10% of nets ranked by `|delta|` —
  directly answers Q4 (uniform vs concentrated).
- `worst_nets`: top 20 by `|delta|` —
  `{net_name, is_clock, nterms, hpwl_ours, hpwl_ref, delta}`.

## Bin-density comparison (`quality.bin_density`)

Input: `quality/{ours,ref}/insts.tsv` — `master, x1, y1, x2, y2,
inst_name` in DEF dbu (1 dbu = 1 nm; `def_units_dbu_per_micron` =
1000, read from each DEF's UNITS line).

Grid: **32×32 uniform bins over the core bbox**, computed per leg
from `quality_scalars.tcl` (`core_bbox` = union of `dbRow::getBBox`
over `[$block getRows]`; `core_bbox_basis` records `rows` |
`inst_union` fallback | `none`). Both placements share the same
floorplan so the two core bboxes must agree — recorded, and a mismatch
is a finding. Bins are half-open `[x0,x1) × [y0,y1)` over the core
bbox; edge bins clip at the bbox.

Per-bin utilization (overlap-weighted): for each instance, its placed
bbox area is distributed across bins proportional to overlap area;
`util[bin] = Σ overlap_area / bin_area`. Masters' bbox area is the
placed bbox itself (already includes orientation); no LEF lookup
needed. `insts_skipped` (empty/invalid bbox) is recorded per leg —
expected 0 on fully-placed DEFs.

Recorded fields per leg (`ours`, `ref`):

- `grid`: `{nx: 32, ny: 32, core_bbox_dbu, core_bbox_basis}`
- `utilization`: `{max, mean, p95, overall}` where `overall` =
  `Σ inst bbox area / core area` (sanity cross-check vs target
  density 0.55 — recorded, not asserted).
- `bins`: the full 1024-element per-bin utilization array (≈30 KB
  total for both legs — keeps the census self-contained).
- `top_bins`: top 10 bins by utilization `{ix, iy, util}`.

Comparison block:

- `bins_ours_above_ref_max`: count of bins where
  `util_ours > max(util_ref)` — the spec's "count of bins above
  reference maximum".
- `max_bin_delta`, `mean_abs_bin_delta`, `bins_ours_above_ref`:
  `util_ours > util_ref` count.
- `hotspot_shift`: top-10 bins of each leg — overlap count (same bin
  indices) quantifies whether hotspots coincide or relocate.

## Routability proxy (`quality.congestion` / `routing.p.congestion`)

Spec: "congestion-relevant numbers already produced by the chains
(global_route overflow / congestion report lines such as `GRT-0101`
where present) captured per chain." No new congestion analysis is
built — the proxy parses what `global_route -verbose` already emits
into `route-p/openroad_drt.log`.

New local parser `parse_grt_log(log_text)` (the sibling's
`warning_error_census` only covers WARNING/ERROR; GRT lines are INFO
level — this is new parsing, justified by the spec):

- `grt_code_census`: counts of every `GRT-\d{4}` code appearing in the
  GR window (between `DRT-BEFORE global_route` and
  `DRT-TIME detailed_route_ms` markers).
- `grt_0101_tables`: for each `[INFO GRT-0101]` occurrence, the
  verbatim following table lines (Layer / Resource / Demand /
  Usage(%) / Max H / Max V / Total Overflow rows) plus a tolerant
  best-effort row parse `{layer, resource, demand, usage_pct, max_h,
  max_v, total_overflow}` — `null` fields where the format deviates;
  the raw excerpt is always kept so a format surprise degrades to
  evidence, not silent loss.
- `overflow_lines`: all lines in the GR window matching
  `overflow` (case-insensitive), capped like sibling excerpts.

Recorded under `routing.p.congestion` (route-p leg record).

**Reference side asymmetry — recorded, not papered over.** The
committed ablation census proves chain-refval's GR emitted GRT-0101
(`routing.refval.phase_warnings.excerpts` /
`warning_error_census` carry the "global_route reported overflow"
excerpt) but its per-layer table is **not** in the committed census —
the runs logs are gitignored and baseline re-runs are a non-goal.
`congestion_reference` therefore records:

```
{grt_0101_present: true,
 evidence: "flow_ablation_probe_census.json routing.refval warning
            excerpt",
 grt_info_total_global_route: <committed INFO_total for the GR phase>,
 per_layer_table_available: false,
 note: "like-for-like limited to presence + this probe's absolute
        values; per-layer refval numbers would require a re-run
        (non-goal)"}
```

The like-for-like congestion comparison is therefore: chain-P's full
GRT-0101 table vs refval's recorded *presence* of overflow-driven
extra iterations. If chain-P's GR emits no GRT-0101, that is itself
the finding (no overflow iterations needed).

## Placement main effect (`comparison.metrics`)

Per metric, three numbers plus arithmetic:

```
p                        = this probe's measured value (chain-P leg)
refval_committed         = flow_ablation_probe_census.json value
                           (comparison.metrics.<surface>.<key>.refval,
                           routing.refval.wirelength_um)
placement_main_effect    = p - refval_committed
ablation_residual        = flow_ablation_probe_census.json
                           decomposition.metrics.<surface>.<key>.residual
                           (wirelength: decomposition.metrics.wirelength_um.residual)
interaction              = ablation_residual - placement_main_effect
delta_units              = committed units (ns / count / dbu / um)
```

Metric set = the sibling's `METRIC_KEYS` (9 per surface: skew
setup/hold, latency min/max, clock sinks, WNS/TNS setup/hold) ×
{placement_surface, routed_surface} + the DEF-level shared scalars
(def_components, def_signal_nets, clock_cell_instances,
clock_net_count, clock_net_hpwl_dbu, check_placement_violations) +
`wirelength_um` — identical coverage to the ablation decomposition.

**Caveat (per metric, verbatim-adapted):**

```
additivity_assumed: interaction = ablation_residual -
placement_main_effect assumes stage effects add. chain-P measures the
placement main effect under the OpenROAD downstream tail (TritonCTS +
detailed_placement + global_route + detailed_route), not under
grus-eda CTS/guides — cross-tool interaction terms remain unmeasured.
```

`driving_baseline` records `flow_ablation_probe_census.json` +
`flow_integration_probe_census.json` paths, `generated_at`, and this
run's `artifacts.json` sha256 stamps — provenance, never merged.

## Place reproducibility (`place_reproducibility`)

`emit place` re-runs the sibling's exact argv; grus-eda place may or
may not be byte-deterministic. Recorded:

- `place_def.sha256` vs committed `hpwl.ours.def.sha256`
  (`a6d00d56f7908f49…`) → `def_identical`
- `place.metrics.legalization.final_hpwl_dbu` vs committed
  `hpwl.ours.stage_reported.legalization_final_hpwl_dbu` (211,641,849)
- quality-ours nets total vs committed `hpwl.ours.hpwl_dbu`
  (211,641,849)
- verdict: `identical` | `hpwl_drift` | `def_drift` | `not_run`

Drift does **not** invalidate chain-P — it measures *a* grus
placement; the refval baseline is unaffected. It is recorded as a
finding because it bounds how literally "the same placement" the
comparison represents.

## Analyze-surface reuse

`analysis.p` is parsed by the local `build_analysis_leg_p` — the
`efa.build_analysis_leg` body adapted to the single-leg table
(`AN_LEGS = {"p": ...}`). All 15 surface metrics per parasitic surface
+ def census + check_placement + warning census parse identically to
the sibling legs; `skew_shift` (placement→routed WCS delta) is computed
for leg `p` with the same formula.

## Files

- `tests/designs/picorv32/emit_placement_probe.py` —
  `parse_grt_log`, `aggregate_per_net_hpwl`, `aggregate_bin_density`,
  `build_surface_metrics_p`, `build_place_reproducibility`,
  `parse_cts_p`, `parse_quality_leg`, leg parsers.
- `tests/designs/picorv32/runs/placement-probe/compare/` —
  `comparison.json` (full working record incl. `deltas.tsv` input and
  per-bin arrays), `deltas.tsv`.
- `tests/designs/picorv32/placement_probe_census.json` — committed
  projection (census.md).
