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

# Measured results — (filled at implement)

Append the dated narrative here after a real `reader_probe.sh all`
run, mirroring `pdk-gf180-reader-probe/design/census.md`: what ran,
headline numbers per pre-registered question, the 1 ns row-set
comparison outcome, any MET findings, strict outcome, endpoint
regression statement, runtimes, and the explicit not-run list.
Numbers come from the emitted census — never hand-written.
