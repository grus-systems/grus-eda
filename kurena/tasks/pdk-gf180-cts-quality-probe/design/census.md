# Census — `cts_quality_probe_census.json`

Committed compact census, written by
`emit_cts_quality_probe.py census` after a real run.
Every number traces to a capture under
`runs/cts-quality-probe/` (or is explicitly labeled with
its committed-oracle source); nothing is hand-computed.
Degrade-not-fail throughout: missing evidence → `null` +
reason + `ran:false`, never a fabricated value.

## Schema

```
{
  "probe": "cts-quality-probe",
  "generated_at": "<iso8601>",
  "environment": {
    "python": "<ver>", "platform": "<uname-ish>",
    "container_image": "ghcr.io/librelane/librelane:3.0.16",
    "container_image_pin": "...",
    "openroad_version": "<from analyze/openroad.version.txt>",
    "pdk": {"root": "...", "variant": "gf180mcuD",
            "lib": {"path","bytes","sha256"},
            "lef": {...}, "tlef": {...}},
    "grus_eda_version": "<cargo pkg>",
    "grus_build": {"status","exit_code","binary"}
  },
  "inputs": { <artifacts.json contents verbatim:
               decision, regen record, per-file
               {group, logical_path, present, bytes,
                sha256, expected_sha256, match}> },
  "ours_leg": { <ours_leg projection — argv verbatim,
                exit_code, runtime_ms, timed_out,
                completed, metrics.cts_line,
                load_phases, warnings, first_error,
                out_def/report {present,bytes,sha256}> },
  "analysis": {
    "ref":  <analysis.ref leg block>,
    "ours": <analysis.ours leg block>,
    "tcl_identical_modulo_def_path": true|false|null
  },
  "comparison": {
    "metrics": <two-sided table from comparison.json>,
    "reference_recheck": <in-CTS vs analysis-only deltas>,
    "buffer_census": <per-master ref/ours/delta + dummies>,
    "ours_construction": <cts.report.json counts>
  },
  "substitutions": [
    {"parameter":"root_buf",
     "default":"sky130_fd_sc_hd__clkbuf_16",
     "value":"gf180mcu_fd_sc_mcu7t5v0__clkbuf_16"},
    {"parameter":"buf_list",
     "default":"sky130 clkbuf_{8,4,2}",
     "value":"gf180 clkbuf_{8,4,2}"},
    {"parameter":"wire_layer",
     "default":"met2","value":"Metal2"},
    {"parameter":"dummy_cells",
     "default":"sky130 clkbuf_{1,2,4,8,16}+clkinv_2+inv_6",
     "value":"gf180 clkbuf_{1,2,4,8,16}+clkinv_2+inv_4",
     "note":"inv_4 substitutes for sky130's inv_6, which
             gf180mcuD does not carry; inv_4 is the
             strongest inverting dummy candidate in the
             pinned LEF/Liberty (clock_cell_family census)"}
  ],
  "clock_cell_family": {
    "macros": ["clkbuf_1","clkbuf_2","clkbuf_4","clkbuf_8",
               "clkbuf_16","clkinv_2","inv_4"],
    "lef":  {macro: {present:bool}},
    "lib":  {macro: {present:bool}},
    "all_present": bool
  },
  "first_blocking_class": "none|def_parse|placement_illegal|
                           analysis_crash|output_parse",
  "blocking_evidence": ["<verbatim evidence strings>"],
  "warnings": ["<cap 20>"],
  "not_run": [ ... ]
}
```

## Field notes

- `environment.openroad_version` — `openroad -version`
  captured inside the pinned container during `analyze`
  (`analyze/openroad.version.txt`).
- `inputs` — `artifacts.json` embedded verbatim so the
  census is self-contained on input provenance (the
  `regen` record shows whether the upstream cascade ran
  and each subprocess exit/runtime).
- `ours_leg.argv` — the full flag surface verbatim; the
  `substitutions` block explains each delta vs
  `CtsConfig::default()`.
- `analysis.{leg}` — the per-leg block from
  `comparison.json` (`ran`, `skipped_reason`,
  `staged_def`, `tcl`, `openroad_analysis`, `stages`,
  `check_placement`, `clock_skew`, `insertion_latency`,
  `wns_tns`, `census`, `clock_net`, `def_stats`,
  `warnings`, `ok`). Both legs always present as keys;
  a skipped/failed leg carries `ran:false`/`ok:false` +
  reason, not absence.
- `comparison.metrics` — the spec's Q-table: worst skew
  setup/hold, latency min/max, WNS/TNS setup+hold, plus
  legality/census/HPWL/def-stats rows; each `{ours, ref,
  delta, delta_units}`.
- `comparison.reference_recheck` — Q4: committed
  `cts_probe_census.json` `reference.metrics.golden`
  values vs this run's `analysis.ref` scalars, per-field
  deltas. `source` names the oracle file.
- `substitutions` — every `CtsConfig` delta the argv
  encodes; the `dummy_cells` entry carries the required
  **`inv_4`-for-`inv_6`** record verbatim (spec-mandated).
- `clock_cell_family` — extends `emit_cts_probe.
  buffer_family_census`'s LEF+Liberty presence check to
  all 7 flag-surface macros (`clkinv_2`, `inv_4`
  included); verifies the substituted `inv_4` and every
  `--dummy-cells`/`--buf-list`/`--root-buf` name actually
  exists in the pinned PDK — the substitution record's
  evidence. `all_present:false` is a finding, not a
  blocker.
- `first_blocking_class` + `blocking_evidence` — the
  ordered classifier in `comparison.md`; evidence is
  verbatim capture strings (exit codes, `first_error`,
  last completed stage, violation counts, parse_status
  reasons) with capture paths.
- `warnings` — capped at 20, each prefixed with its
  source (`ours:`, `analysis.ref:`, `analysis.ours:`,
  `compare:`).
- `not_run` — explicit list (below).

## `not_run` (fixed list)

```
production_rust_changes
cts_algorithm_or_parameter_tuning
cts_probe_harness_or_census_modification
reference_cts_construction_rerun
routed_def_analysis
multi_corner_analysis
picorv32
other_pdk
gf180mcu_other_variants
sg13g2
multi_pdk_support_claims
opensta
pdk_data_or_large_artifacts_committed
committed_post_cts_def
input_mutation
extra_cli_flags_beyond_spec_surface
other_probe_census_phases
```

## Post-run appendix

At implement time, `census.md` gains a
`## Measured results (run of <date>)` section recording
the actual numbers — both legs' skew/latency/WNS/TNS/
legality, the deltas, the reference recheck deltas, and
the `first_blocking_class` outcome — plus the
`docs/results/2026-12.md` entry pointer. The census JSON
is the machine-readable record; the appendix is the
human-readable summary. No numbers are pre-filled —
the appendix is written from captures, not expectations.
