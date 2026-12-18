# Comparison — `compare/comparison.json` semantics

`emit_cts_quality_probe.py compare` assembles
`runs/cts-quality-probe/compare/comparison.json` from the
ours captures (`ours/cts.json`, `ours/cts.stdout.log`,
`ours/cts.stderr.log`, `ours/cts.report.json`,
`ours/gcd.cts.ours.def`) and the two analysis capture
sets (`analyze/ref/`, `analyze/ours/`). Degrade-not-fail:
every block carries `parse_status`/`ran`/`ok` flags; a
missing or unparsable capture yields `null` + a reason —
never an implied agreement, disagreement, or fabricated
number. `compare` runs even when a leg was skipped or
failed; `census` consumes this file plus the raw
captures.

## Ours leg projection (`ours_leg`)

Same projection as the cts probe's census
`ours_leg`/`probe` block (the same `cts.json` schema):
`ran`, `build.status`/`exit_code`, `argv` verbatim,
`exit_code`, `runtime_ms`, `timed_out`, `completed`,
`metrics.cts_line`, `load_phases` (`observed` + phases),
`warnings`, `first_error` + `first_error_source`,
`out_def`/`report` presence+bytes+sha256, `files`
(`cts.stdout.log`, `cts.stderr.log`, `cts.report.json`,
`gcd.cts.ours.def`). Reuses `emit_cts_probe`'s
`parse_cts_stdout`, `parse_load_phases`,
`parse_report_json`, `cts_first_error`.

## Analysis legs (`analysis.ref`, `analysis.ours`)

Per leg:

- `ran`, `skipped_reason` (`skipped.txt` verbatim when
  present), `staged_def` `{path, bytes, sha256,
  source_path, source_sha256, matches_source}`.
- `tcl` `{path, sha256}` + `tcl_identical_modulo_def_path`
  (both files read; the DEF-path line blanked; byte
  equality asserted at compare time and recorded in the
  census — see below).
- `openroad_analysis` `{command, exit_code, runtime_s,
  ok}` + `stages` — ordered `ANALYZE-BEFORE`/`ANALYZE-TIME`
  marker pairs with per-stage elapsed ms and
  `last_completed_stage`.
- `check_placement` — `violations` (sum of
  `check failed (N)` via `emit_placement_probe.
  parse_check_placement` on the CHECK_BEGIN..END block),
  `violation_lines` capped, `parse_status`, bounded
  `check_block_excerpt` (~2 KB) for the per-kind detail
  Q2 asks for.
- `clock_skew` — `wcs_setup`, `wcs_hold` scalars +
  `setup_table`/`hold_table` parsed from
  `report_clock_skew` output via `emit_cts_probe.
  RE_SKEW_TABLE`/`master_table` (same parse as the cts
  probe's `skew_tables` block — master-sorted skew rows,
  `n`, `min`, `max`, `mean`, `worst`).
- `insertion_latency` — `lat_min`, `lat_max`, `sink_pins`
  scalars (ns, rise arrival at propagated `core_clk`).
- `wns_tns` — `wns_setup_ns`, `tns_setup_ns`,
  `wns_hold_ns`, `tns_hold_ns` scalars (ns).
- `census` — `parse_status`, per-master `{count,
  fanout_min, fanout_max, fanout_mean}` via
  `emit_cts_probe.parse_census_file`, `clock_cell_
  instances` total, dummy-bucket fanout-≤1 split.
- `clock_net` — `clock_net_count`, `clock_net_hpwl_dbu`,
  `def_units_dbu_per_micron`, `clock_net_hpwl_um`.
- `def_stats` — `def_components`, `def_signal_nets`,
  `def_units_dbu_per_micron`.
- `warnings`/`errors` — `emit_drt_probe.code_census` on
  the log (cap 20).
- `ok` — `exit_code == 0` **and** all required
  `ANALYZE-TIME` markers completed **and** scalars parsed
  with `wcs_setup`/`lat_min`/`lat_max`/`sink_pins`
  present. Zero exit alone is never `ok:true`.

## Two-sided metrics (`metrics`)

The spec's comparison table — each row `{ours, ref,
delta}` where `delta = ours − ref` (signed; `null` when
either side is `null`):

| Key | Ours source | Ref source |
|---|---|---|
| `worst_clock_skew_setup_ns` | `analysis.ours.clock_skew.wcs_setup` | `analysis.ref.clock_skew.wcs_setup` |
| `worst_clock_skew_hold_ns` | `analysis.ours.clock_skew.wcs_hold` | `analysis.ref.clock_skew.wcs_hold` |
| `insertion_latency_min_ns` | `analysis.ours.insertion_latency.lat_min` | ref same |
| `insertion_latency_max_ns` | `analysis.ours.insertion_latency.lat_max` | ref same |
| `clock_sinks` | `analysis.ours.insertion_latency.sink_pins` | ref same |
| `wns_setup_ns` | `analysis.ours.wns_tns.wns_setup_ns` | ref same |
| `tns_setup_ns` | `analysis.ours.wns_tns.tns_setup_ns` | ref same |
| `wns_hold_ns` | `analysis.ours.wns_tns.wns_hold_ns` | ref same |
| `tns_hold_ns` | `analysis.ours.wns_tns.tns_hold_ns` | ref same |
| `check_placement_violations` | `analysis.ours.check_placement.violations` | ref same |
| `clock_cell_instances` | `analysis.ours.census.total` | ref same |
| `clock_net_hpwl_dbu` | `analysis.ours.clock_net.hpwl_dbu` | ref same |
| `def_components` | `analysis.ours.def_stats.components` | ref same |

Each delta carries `delta_units` (ns / count / dbu) and a
`sign` note; percentages are not computed (different
quantities, not always comparable scales — the raw
delta + both values is the honest record).

## In-CTS reference re-measurement (`reference_recheck`)

The committed `cts_probe_census.json` →
`reference.metrics.golden` block holds the values
captured **inside** the CTS process; this block compares
them against the **analysis-only** re-measurement of the
same DEF (`analysis.ref`):

```
reference_recheck = {
  source: "tests/designs/gf180mcu/cts_probe_census.json",
  in_cts: {skew_setup_ns, skew_hold_ns, latency_min_ns,
           latency_max_ns, clock_cell_instances,
           clock_net_hpwl_dbu, clock_net_hpwl_um,
           def_components, def_signal_nets, sinks,
           tree_depth},
  analysis_only: {same keys from analysis.ref},
  deltas: {same keys, analysis_only − in_cts},
  parse_status
}
```

Q4's question — does the analysis-only surface reproduce
the in-CTS numbers — is answered by the deltas, recorded
verbatim. Any divergence (e.g. `set_wire_rc`/`estimate_
parasitics` state differences between the CTS process
and a fresh process) is data, named in the results entry
if material.

## Buffer censuses (`buffer_census`)

Both legs' `analysis.{leg}.census` per-master breakdowns
side by side (master → `{ref_count, ours_count,
delta}`), plus each leg's dummy bucket (fanout ≤ 1) and
the ours leg's `cts.report.json` construction counts
(`inserted_instances`, `tree_buffers`, `dummy_loads`)
recorded as a separate `ours_construction` block —
report-vs-DEF-census agreement/divergence is itself
recorded, never merged.

## `single_sided` / degradation rules

- `analysis.ref` missing/unparsable → `metrics.*.ref =
  null`, `delta = null`, `parse_status` names it; ours
  metrics still recorded.
- `analysis.ours` skipped (no ours DEF) →
  `metrics.*.ours = null`; the ours-leg `not_ran`/failure
  evidence stands alone.
- `check_placement` unparseable → `violations = null`,
  `parse_status` recorded; does not by itself set
  `placement_illegal` (no evidence of illegality — see
  `first_blocking_class` below).
- Tcl identity: both `analyze.tcl` files hashed; if the
  DEF-path-blanked bodies differ →
  `tcl_identical_modulo_def_path:false` — a harness bug,
  recorded as a `warnings` entry (the comparison's
  like-for-like premise is broken; metrics still
  recorded).

## `first_blocking_class` (Q6 — evaluated by `census`)

One of `none | def_parse | placement_illegal |
analysis_crash | output_parse`, plus `blocking_evidence`
(verbatim strings + capture paths). Ordered
evaluation — **ours leg first**, then reference leg
(the spec's phrasing is "the first stage at which the
grus-eda leg cannot be compared"; a reference-leg
failure that blocks comparison is classified with
`leg:"reference"` in the evidence):

1. **`def_parse`** — ours DEF absent (ours CTS leg
   failed/not_ran → evidence quotes `ours/cts.json`
   `first_error`/`exit_code`), OR ours analysis failed
   at/before `read_inputs` completed / DEF parse ERROR
   in log (evidence: `last_completed_stage`, log
   excerpt). Ref-leg DEF absent or ref `def_parse`
   failure → same class, `leg:"reference"`.
2. **`placement_illegal`** — ours `check_placement`
   parsed with `violations > 0` (evidence: violations +
   bounded CHECK excerpt). This class means the ours
   tree's placement is illegal — its timing metrics are
   still recorded in `metrics`, but the leg cannot be
   compared *as a legal CTS output*; the class names
   the disqualifier. Ref-leg violations > 0 do **not**
   block (the reference's legality is its own finding,
   recorded in metrics).
3. **`analysis_crash`** — ours `openroad_analysis.exit
   != 0` or required `ANALYZE-TIME` markers missing
   (evidence: exit + last completed stage + log tail);
   then ref-leg same → `leg:"reference"`. Includes the
   container-handoff failure shape (both legs'
   `openroad_analysis.*` written by the host guard).
4. **`output_parse`** — both legs ran clean
   (`exit 0`, markers complete) but required scalars /
   census / skew tables / WNS-TNS unparsable, or
   `compare/comparison.json` itself missing/malformed.
5. **`none`** — ours leg produced the full metric set
   with `check_placement` violations == 0 and the ref
   leg is comparably complete (or its gaps are
   `output_parse`-class on the ref side only — recorded,
   ours still `none`-eligible only when *both* sides
   have the metrics the comparison needs; a ref-side
   output_parse gap with ours clean → `output_parse`,
   `leg:"reference"`).

Rationale for the ordering: DEF readability precedes
legality precedes analysis completion precedes metric
extraction — the pipeline's dependency order. Documented
interpretation for review: `placement_illegal` fires on
`violations > 0` because the spec's class names "the
first stage at which the leg cannot be compared", and
an illegally-placed tree's timing numbers cannot be
compared as a legal CTS product — while all produced
metrics remain recorded as data.
