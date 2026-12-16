# Census — `min_period` section schema

The committed `tests/designs/gf180mcu/reader_probe_census.json`
keeps its existing top-level shape (`ticket` updated to
`pdk-gf180-min-period-recheck`, all prior blocks unchanged) and gains
one top-level `"min_period"` object. Everything large stays under
gitignored `runs/reader-probe/`; the emitter degrades to
`null`/`ran:false`/`possible:false` for missing inputs — it never
crashes on absent probe or reference output.

```jsonc
"min_period": {
  "scope_note": "measurement only — no production change, no gf180mcu/multi-PDK claim; the 5 ns run is a count/independence measurement (OpenSTA cannot enumerate MET rows)",

  "normal_run": {              // from sta_zero_wire sta_report (5 ns SDC)
    "ran": true,
    "rows": 35,                // len(min_period_checks); null when report absent
    "violating": 0,            // count slack_ns < 0
    "met": 35,                 // rows - violating (derived, recorded)
    "distributions": {
      // per field actual_ns / required_ns / slack_ns:
      "actual_ns":   {"count": 35, "min": 5.0, "max": 5.0,
                      "distinct_count": 1, "distinct_values": [5.0]},
      "required_ns": {"count": 35, "min": …, "max": …,
                      "distinct_count": …, "distinct_values": [… ≤20 sorted…]},
      "slack_ns":    {…}
    },
    // distinct_values sorted ascending, capped at 20 with
    // "distinct_truncated": true when more exist
    "representative_rows": [
      {"pin": "_…_/CLK", "actual_ns": 5.0, "required_ns": 1.058,
       "slack_ns": 3.942},
      // ≤20 rows, sort key (slack_ns asc, pin asc) — worst-first,
      // deterministic tiebreak; sort key recorded as "sort": "slack_ns,pin"
    ]
  },

  "skip_accounting": {         // strict-relevant fields of sta.skipped
    "unsupported_arcs": {"Other": 70},        // expected {} post-change
    "recognized_check_arcs": {},
    "min_period_unsupported": {},
    "latch_arcs_dropped": {},
    "unresolved_arcs": 0, "incomplete_checks": 0, "unreached_endpoints": 0,
    "cross_domain_endpoints": 0, "undeclared_endpoints": 0,
    "unmapped_cells": 0, "unmodelled_latch_cells": 0,
    "cell_driven_clock_nets": 0, "unresolved_driving_cells": 0,
    "unsupported_multicycle_endpoints": 0, "unsupported_path_delay_endpoints": 0,
    "unresolved_exception_selectors": 0, "unresolved_load_selectors": 0,
    "false_path_endpoints": 0,
    "sdc_ignored_options": {}, "sdc_ignored_commands": {},
    "skipped_endpoints_count": 0,   // len(skipped_endpoints)
    "skipped_endpoints_by_kind": {},// {"check": n, "min_period": n, …} when non-empty
    "total_arcs": 2060,
    "note": "exactly the SkipReport::is_clean inputs plus arc-family maps — what --strict judges"
  },

  "endpoint_accounting": {     // raw arithmetic, no inference
    "total_endpoints": 228,                  // skipped.total_endpoints verbatim
    "ordinary_endpoints": 53,                   // len(endpoints)
    "pulse_width_rows": 140,                    // len(pulse_width_checks)
    "min_period_rows": 35,                      // len(min_period_checks) — evaluated
    "residual": …,              // total - (ordinary + pulse + min_period_rows)
    "residual_components": {    // skip categories that can explain it
      "skipped_endpoints_count": 0,
      "false_path_endpoints": 0,
      "unsupported_multicycle_endpoints": 0,
      "unsupported_path_delay_endpoints": 0,
      "undeclared_endpoints": 0
    },
    "note": "total_endpoints = endpoint_pins + pulse_row_count + min_period_candidates (analysis.rs); residual = candidates that produced no reported row — compare against residual_components, do not infer"
  },

  "strict": {                  // mirrors probes.sta_zero_wire_strict
    "ran": true, "exit_code": 0,           // or 1 + first_error
    "runtime_ms": …, "elapsed_ms_reported": …,
    "first_error": null,                   // "Error: strict: …" when nonzero
    "json_written": true                   // --json lands before the bail
  },

  "sdc_transform": {           // runs/reader-probe/sdc-transform.json
    "status": "ok",            // or "failed" + error
    "source_path": "runs/probe/final/sdc/gcd.sdc",
    "source_sha256": "…",
    "transformed_path": "runs/reader-probe/sdc/gcd.1ns.sdc",
    "transformed_sha256": "…",
    "replacements": 1,
    "period_from": "5.0000", "period_to": "1.0000"
  },

  "enumerating_run": {         // sta_min_period_1ns probe record summary
    "ran": true, "exit_code": 0, "runtime_ms": …,
    "min_period_rows": 35, "min_period_violating": 35,
    "json_path": "runs/reader-probe/probes/sta_min_period_1ns.sta.json",
    "note": "ordinary endpoint slacks on this run are NOT a regression baseline — different constraints"
  },

  "independence": {            // measured-JSON evidence, 5 ns run
    "endpoint_minperiod_pin_overlap": 0,        // endpoints[].pin ∩ min_period_checks[].pin
    "slack_histogram_total": 53,                // Σ slack_histogram.count — equals endpoints len iff rows stay out
    "endpoints_reported": 53,
    "critical_paths_requested": 100,
    "critical_paths_emitted": …,
    "critical_path_endpoint_minperiod_overlap": 0, // critical_paths[].endpoint ∩ min_period pins
    "critical_path_stage_note": "launch-anchor clock pins legitimately appear in stages[]; the check is on the endpoint field only",
    "report_counts": {"wns_max_ns": …, "tns_max_ns": …,
                      "setup_violations": …, "hold_violations": …,
                      "domains_endpoints_sum": …}
  },

  "reference": {               // min-period leg of the ref phase
    "ran": true, "exit_code": 0, "runtime_s": …,
    "command": "openroad -no_init -no_splash …/dump_min_period_ref.tcl",
    "tcl_path": "runs/reader-probe/ref/dump_min_period_ref.tcl",
    "report_txt_path": "runs/reader-probe/ref/min_period_violators.txt",
    "json_path": "runs/reader-probe/ref/min_period_reference.json",
    "log_path": "runs/reader-probe/ref/openroad_minperiod.log",
    "skip_reason": null,      // or min_period_skipped.txt content
    "parse_status": {"rows_parsed": 35, "unmatched_lines": 0,
                     "status": "ok"}   // "failed" when txt missing/unparsable
  },

  "comparison": {              // 1 ns row-set comparison (rules in reference.md)
    "possible": true,
    "blocker": null,           // transform_failed | ours_probe_missing |
                             // ours_report_missing | ref_capture_missing |
                             // ref_openroad_failed | ref_report_missing |
                             // ref_parse_failed — classified, never implied agreement
    "tolerance_ns": 1e-6,
    "row_set": {"ours": 35, "ref": 35, "common": 35,
                "ours_only_count": 0, "ref_only_count": 0,
                "ours_only": [… ≤20], "ref_only": [… ≤20]},
    "fields": {
      "actual_ns":   {"compared": …, "within_tolerance": …,
                      "max_abs_diff_ns": …, "max_rel_diff": …},
      "required_ns": {…}, "slack_ns": {…}
    },
    "sign_mismatches": {"count": 0, "rows": [… ≤20 {pin, ours_slack, ref_status, ref_slack}]},
    "met_findings": {
      "ref_rows_status_met": 0,       // MET inside -violators output — always a finding
      "ours_only_met_rows": {"count": 0, "pins": [… ≤20]},  // ours slack>=0 absent from ref
      "note": "…"
    },
    "top_divergences": [ {"pin": …, "field": …, "ours": …, "ref": …,
                          "abs_diff_ns": …} ×≤20 ]
  }
}
```

## Rules the emitter must honor

- `normal_run` describes the **5 ns** run only; it never claims
  MET-row equality (the reference cannot enumerate them). The
  `scope_note` says so.
- `endpoint_accounting.residual` is computed, not interpreted: the
  narrative explains it via `residual_components` and
  `skipped_endpoints_by_kind`.
- `independence` checks are set arithmetic on pin-name strings plus
  the histogram sum — measured JSON facts only. WNS/TNS/violation
  counts are echoed for the narrative's baseline comparison; the
  baseline values live in the prior committed census/docs, never
  hardcoded in the emitter.
- `comparison.blocker` is set whenever either enumerating report is
  absent or unparsable; `possible:false` must never read as
  agreement.
- `probes.sta_min_period_1ns` gets the standard probe-record shape
  (`sta_report` stripped from the committed copy like the others);
  its `min_period_checks` count survives via `sta_fields_from_json`.
- The rest of the census (`inputs`, `probes`, `sta`, `cell_names`,
  `reference`, `comparison`, `first_blocking_class`, `not_run`) is
  produced by the unchanged code paths — the ordinary endpoint
  comparison reruns verbatim so regressions stay visible.

---

# Measured results — 2026-12-16

Machine: Apple M4 (macOS 27.2.0 arm64), docker route `native`
(Colima context), image `ghcr.io/librelane/librelane:3.0.16`
(unchanged). Harness: `bash
tests/designs/gf180mcu/reader_probe.sh all` — `artifacts` reported
`reused` (`first_pass_all_match: true`, all 7 pinned inputs
byte-identical to `census.json`; no regen needed), `probes` (host
`cargo build --release -p grus-eda`, grus-eda 0.18.21; all 11
probes exit 0 — the three STA probes at 12–13 ms wall, readers at
5–18 ms), `ref` (openroad exit 0 in 0.413 s; the min-period leg a
second openroad process, exit 0 in 0.371 s), `census`. Full data:
`tests/designs/gf180mcu/reader_probe_census.json`; per-probe logs,
STA JSON reports, the transformed 1 ns SDC, the OpenROAD
min-period reference captures, and build logs stay under
gitignored `tests/designs/gf180mcu/runs/reader-probe/`.

## Q1 — skip accounting is clean on gf180mcuD

`min_period.skip_accounting` on the 5 ns run: `unsupported_arcs
{}`, `recognized_check_arcs {}`, `min_period_unsupported {}`,
`latch_arcs_dropped {}`, `sdc_ignored_options {}`,
`sdc_ignored_commands {}`, `skipped_endpoints_count 0` (so
`skipped_endpoints_by_kind {}`), and every scalar skip counter
(`unresolved_arcs`, `incomplete_checks`, `unreached_endpoints`,
`cross_domain_endpoints`, `undeclared_endpoints`, `unmapped_cells`,
`unmodelled_latch_cells`, `cell_driven_clock_nets`,
`unresolved_driving_cells`, `unsupported_multicycle_endpoints`,
`unsupported_path_delay_endpoints`,
`unresolved_exception_selectors`, `unresolved_load_selectors`,
`false_path_endpoints`) = 0 over `total_arcs` 2060.

The pre-change census (`pdk-gf180-reader-probe`, 2026-12-16) had
`unsupported_arcs {"Other": 70}` — the 2 self-related
`minimum_period` arcs on each of the 35 flip-flop clock pins
(`dffq_1` ×34 + `dffq_2` ×1). Those arcs are now consumed by the
min-period family; nothing remains unclassified.

## Q2 — 35 rows at 5 ns, all MET, and fully independent

`min_period.normal_run` (5 ns SDC, `sta_zero_wire` report):
`rows 35`, `violating 0`, `met 35`. Distributions: `actual_ns` is
a single value 5.0 on all rows; `required_ns` takes exactly two
values — **1.058 ns ×34** (`dffq_1` clock pins) and **1.118 ns
×1** (`_455_/CLK`, the `dffq_2`) — matching the planning
derivation from the committed selection rule (arc beats pin
attr; last `when`-group wins) pin-for-pin. `slack_ns` mirrors
that: 3.942 ×34 and 3.882 ×1 (`_455_/CLK`, worst-first
representative rows recorded, ≤20).

`min_period.independence` (measured JSON set arithmetic, 5 ns):
`endpoints[].pin ∩ min_period_checks[].pin` = **0**;
`slack_histogram` sum 53 = `endpoints` 53; `--paths 100` emitted
106 critical paths (53 endpoints × max/min corners) with **0**
overlap between `critical_paths[].endpoint` and the min-period
pin set (launch-anchor clock pins appear in `stages[]` — the
check is on the endpoint field only, per the recorded note).
Report-level counts echoed unchanged vs the pre-change baseline:
WNS_max −1.5699134 ns, TNS_max −47.394142 ns, setup violations
45, hold violations 0, `domains_endpoints_sum` 53. The min-period
family does not leak into endpoints, WNS/TNS, violation counts,
or critical paths.

## Q3 — endpoint accounting closes exactly

`min_period.endpoint_accounting`: `total_endpoints 228` =
`ordinary_endpoints 53` + `pulse_width_rows 140` +
`min_period_rows 35`; `residual 0`. All `residual_components`
(`skipped_endpoints_count`, `false_path_endpoints`,
`unsupported_multicycle_endpoints`,
`unsupported_path_delay_endpoints`, `undeclared_endpoints`) = 0 —
every min-period candidate produced a reported row; the
`total_endpoints = endpoint_pins + pulse_row_count +
min_period_candidates` arithmetic (`analysis.rs`) holds verbatim.

## Q4 — `sta --strict` now exits 0

`min_period.strict` (= `probes.sta_zero_wire_strict`): exit
**0**, 13 ms wall / 1.43 ms tool-reported, `first_error null`,
`json_written true`, `skipped: none` in stdout. Pre-change this
probe exited 1 on the 70 `Other` unsupported arcs; with the
min-period family consuming them, `skipped.is_clean()` passes.

## Q5 — ordinary endpoint comparison: no regression

The unchanged `comparison` block regenerated verbatim: endpoint
set identical to the OpenSTA reference (53 common, 0 ours-only,
0 ref-only); all 8 endpoint fields × 53 compared, zero nulls —
max abs diffs 0.0011 ps (slack/arrival), 0.2014 ps
(`max_slew_ns`), 0.1562 ps (`min_slew_ns`), every cell within
`max(5 ps, 1%·|ref|)`; report-level diffs ≤0.006 ps
(TNS −47.394142 vs −47.394136). Identical to the 2026-12-16
baseline — the min-period work did not perturb the ordinary
endpoint path.

## Q6 — 1 ns enumerating run: row sets identical to OpenSTA

`sdc_transform`: status `ok`, exactly **1** replacement —
`create_clock -period 5.0000` → `1.0000` in
`runs/probe/final/sdc/gcd.sdc` (source sha256 `c01130eb…`,
transformed sha256 `21bd4f37…`; the `5.0000` token occurs only on
that line, so the transform is unambiguous by construction).
`enumerating_run` (`sta_min_period_1ns`, `--paths 100`, exit 0,
12 ms): 35 min-period rows, **all 35 violating** (actual 1.0 ns;
slack = 1.0 − required → −0.058 / −0.118). Its ordinary endpoint
slacks are recorded but are not a regression baseline (different
constraints).

`reference`: second openroad process reading the same
lib/lef/def + transformed SDC, running `report_check_types
-min-period -violators -digits 6` →
`runs/reader-probe/ref/min_period_violators.txt`; exit 0, 0.371 s;
35 rows parsed, 0 unmatched lines →
`min_period_reference.json`.

`comparison`: `possible true`, `blocker null`. Row sets
identical — ours 35 / ref 35 / common 35, 0 ours-only, 0
ref-only. Per-field over the 35 common pins: `actual_ns` and
`required_ns` max abs diff **0.0**; `slack_ns` max abs diff
**3.0e-8 ns** (f32-vs-`%.6f` rounding, e.g. ours −0.11800003 vs
ref −0.118); all 35 cells within the 1e-6 ns tolerance.
`sign_mismatches` 0. `met_findings`: `ref_rows_status_met 0`,
`ours_only_met_rows 0` — consistent with the documented
`-violators` visibility limitation (MET rows are not enumerable;
that is why the 1 ns transform exists). The gf180mcuD arcs'
`sdf_cond` conditions are invisible to our reader and produced no
divergence here.

## Not run (spec boundary, unchanged)

placement/guide RC parasitics, SPEF, routing/DRT, DRC,
power/CTS/IR-drop, multi-corner STA, production Rust changes,
multi-PDK abstraction, sky130-assumption inventory, PDK data or
large artifacts committed, gf180mcu/sg13g2/multi-PDK support
claims, OpenSTA source reading (GPL — command output only). The
5 ns run is a count/independence measurement only — MET-row
equality cannot be enumerated by the reference tool.
