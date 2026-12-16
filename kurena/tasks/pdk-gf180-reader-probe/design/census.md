# Census — `reader_probe_census.json` schema

Committed compact census at `tests/designs/gf180mcu/reader_probe_census.json`,
written by `python3 emit_reader_probe.py census`. Everything large
(per-probe logs, STA JSON endpoint tables, the OpenROAD reference
JSON, floorplan byproduct DEFs) stays under gitignored
`tests/designs/gf180mcu/runs/reader-probe/`. The emitter degrades to
`null`/`ran:false` for missing inputs — it never crashes on absent
probe output, and every block records *what ran* vs *what did not*.

```jsonc
{
  "ticket": "pdk-gf180-reader-probe",
  "generated_at": "<UTC ISO>",
  "environment": {
    "host": "<uname -srm>",
    "docker": "<docker --version or null>",
    "colima": "<colima version or null>",
    "grus_eda": {
      "binary": "target/release/grus-eda",
      "version": "<--version output>",
      "git_rev": "<git rev-parse HEAD>",
      "build_profile": "release"
    },
    "openroad": "<openroad -version first line from ref phase, or null>",
    "image": "ghcr.io/librelane/librelane:3.0.16"
  },

  "inputs": {
    "pdk": {
      "repo": "https://github.com/google/open_pdks",
      "open_pdks_rev": "54435919abffb937387ec956209f9cf5fd2dfbee",
      "scl": "gf180mcu_fd_sc_mcu7t5v0",
      "variant": "gf180mcuD",
      "pdk_root": "<resolved host path, e.g. /Users/.../.ciel>",
      "files": [
        {"logical_path": "libs.ref/.../gf180mcu_fd_sc_mcu7t5v0__tt_025C_5v00.lib",
         "container_path": "/pdk/ciel/.../__tt_025C_5v00.lib",
         "bytes": 20122761, "sha256": "330aa943…",
         "expected_sha256": "330aa943…", "match": true}
        // … cell LEF, nom tlef — same shape
      ]
    },
    "artifacts": {
      "source_census": "tests/designs/gf180mcu/census.json",
      "decision": "reused | regenerated | mismatch",
      "flow_rerun": {"phases_run": ["env","flow"], "post_regen_all_match": true},
      "files": [
        {"logical_path": "runs/probe/final/def/gcd.def",
         "bytes": 90211, "sha256": "c583aa53…",
         "expected_sha256": "c583aa53…", "expected_bytes": 90211,
         "match": true}
        // … gcd.nl.v, gcd.sdc, gcd.nl.v.json
      ]
    }
  },

  "probes": {
    // one entry per probe name; absent probe → entry with ran:false
    "liberty":        {"…probe record…"},
    "lef":            {"…probe record…"},
    "yosys_json":     {"…probe record…"},
    "verilog":        {"…probe record…"},
    "def":            {"…probe record…"},
    "lef_def_nolib":  {"…probe record…"},
    "json_nolib":     {"…probe record…"},
    "verilog_nolib":  {"…probe record…"},
    "sta_zero_wire":  {"…probe record… + sta fields…"},
    "sta_zero_wire_strict": {"ran": false, "reason": "…"} // or record
  },

  "sta": {   // flattened convenience copy of sta_zero_wire outcome
    "ran": true,
    "exit_code": 0,
    "runtime_ms": 1234,
    "elapsed_ms_reported": 1180,   // tool's own elapsed= figure
    "endpoints": 53,
    "wns_max_ns": …, "tns_max_ns": …, "wns_min_ns": …, "tns_min_ns": …,
    "setup_violations": …, "hold_violations": …,
    "pulse_width_checks": …,
    "critical_paths": …, "domains": …,
    "skipped": { /* full StaReport.skipped object */ },
    "json_path": "runs/reader-probe/probes/sta_zero_wire.json"
  },

  "cell_names": {
    "def": {
      "source": "runs/probe/final/def/gcd.def COMPONENTS section",
      "distinct_cells": 12,
      "gf180_prefixed_cells": 12,
      "gf180_prefixed_names": ["gf180mcu_fd_sc_mcu7t5v0__dfrbpq_1", "…"],
      "non_gf180_names": []
    },
    "name_sets": {
      // distinct cell-type names per source, each {count, names_capped_at_50}
      "lef_macros":         {"count": …, "names": […]},   // MACRO lines, cell LEF + nom tlef
      "liberty_cells":      {"count": …, "names": […]},   // `cell (name)` lines, tt .lib
      "verilog_cell_types": {"count": …, "names": […]},   // instance type tokens in final/nl/gcd.nl.v
      "yosys_json_types":   {"count": …, "names": […]}    // modules.*.cells.*.type in gcd.nl.v.json
    },
    "resolution_diffs": {
      // names present in the netlist/DEF but absent from the library side —
      // the measured (not inferred) cell-name resolution gaps. Cap 50 each.
      "def_not_in_lef":         ["…"],
      "def_not_in_liberty":     ["…"],   // ≈ sta unmapped_cells drivers
      "verilog_not_in_lef":     ["…"],
      "verilog_not_in_liberty": ["…"],
      "json_not_in_lef":        ["…"],
      "json_not_in_liberty":    ["…"],
      "lef_not_in_liberty":     ["…"]    // LEF macros with no Liberty cell
    },
    "note": "unmapped_cells/arc counts live in sta.skipped — they are STA-time resolution results; the diffs above are the static name-level view across LEF/Liberty/Verilog/DEF/JSON"
  },

  // cell_names extraction rules (emit_reader_probe.py census):
  //   lef_macros        — `^MACRO\s+(\S+)` over cell LEF + nom tlef
  //   liberty_cells     — `^\s*cell\s*\(\s*(\S+)` over the tt .lib
  //   verilog_cell_types— distinct instance-type tokens in final/nl/gcd.nl.v
  //                       (leading `\` unescaped; tokens containing `__` plus
  //                       any token present in lef_macros)
  //   yosys_json_types  — modules.*.cells.*.type values in gcd.nl.v.json
  //                       (leading `\` unescaped)
  //   def cell types    — COMPONENTS `- <inst> <cell> + <STATUS> …` token 2
  // diffs are plain set differences on the unescaped names; empty diff
  // lists are recorded as [] — a clean result is data, not a missing block.

  "reference": {
    "tool": "openroad (OpenSTA inside ghcr.io/librelane/librelane:3.0.16)",
    "ran": true,
    "exit_code": 0,
    "runtime_s": 4.2,
    "command": "openroad -no_init -no_splash /work/.../dump_sta_ref.tcl",
    "tcl_path": "runs/reader-probe/ref/dump_sta_ref.tcl",
    "json_path": "runs/reader-probe/ref/sta_reference.json",
    "log_path": "runs/reader-probe/ref/openroad.log",
    "error_excerpt": null,
    "zero_wire": { /* copied headline: wns/tns + endpoint count */ }
  },

  "comparison": {
    "possible": true,
    "endpoint_set": {
      "ours": 53, "ref": 53, "common": 53,
      "ours_only": [], "ref_only": [],
      "name_normalization_diagnostic": {
        "label": "non-authoritative: [i]↔_i + backslash-unescape matching only",
        "matched_under_normalization": 0
      }
    },
    "fields": {
      "max_arr_ns":  {"compared": 53, "missing_or_null": 0,
                      "max_abs_diff_ps": …, "max_rel_diff": …,
                      "within_tolerance": 53},
      // … all 8 endpoint fields
    },
    "report_level": {
      "wns_max_ns": {"ours": …, "ref": …, "abs_diff_ps": …,
                     "rel_diff": …, "within_tolerance": true,
                     "missing_or_null": false},
      // tns_max_ns, wns_min_ns, tns_min_ns
    },
    "top_divergences": [
      {"pin": "…", "field": "max_slack_ns", "ours": …, "ref": …,
       "abs_diff_ps": …, "rel_diff": …}
      // top 20 by abs_diff_ps desc; slack/arrival fields only
    ],
    "tolerance": "per-field |Δ| <= max(5 ps, 1% of |ref|)"
  },

  "first_blocking_class": {
    "class": "none | liberty_construct | lef_construct | netlist_syntax | def_construct | sdc_command | sta_graph_construction | numeric_semantics | env_unavailable",
    "side": "ours | reference | none",
    "stage": "<probe name or 'comparison'>",
    "basis": "<short evidence string / error excerpt pointer>"
  },

  "probe_record": {   // shape of every probes.* entry
    "ran": true,
    "argv": ["grus-eda", "check-e0", "--lib", "…"],   // logical paths, not host abs
    "exit_code": 0,
    "runtime_ms": 812,
    "counts": {"cells": 53, "nets": 57, "…": "…"},     // parsed from stdout; {} when none
    "failed_stage": null,                             // liberty|lef|yosys_json|verilog|def|post_parse; null on success or no marker
    "first_error": null,                              // ≤20-line excerpt on failure
    "stderr_excerpt": null,                           // first ~10 stderr lines when non-empty (warnings on success too)
    "stdout_log": "runs/reader-probe/probes/<name>.stdout.log",
    "stderr_log": "runs/reader-probe/probes/<name>.stderr.log"
  },

  "not_run": [
    "placement/guide RC parasitics", "SPEF", "routing/DRT", "DRC",
    "power/CTS/IR-drop", "multi-corner STA",
    "production Rust changes", "multi-PDK abstraction",
    "sky130-assumption inventory", "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA source reading (GPL — command output only)"
  ]
}
```

## Blocking-class selection (deterministic order)

First failure in pipeline order wins; `class` names *what* blocked,
`side` names *whose* tool hit it:

Classification keys on `failed_stage` when present (a tier-1 probe
that died in `load_liberty` reports `failed_stage:"liberty"` and must
not count as a netlist failure) and on `first_error` text otherwise;
tier-2 probes have no stage markers, so their excerpt is
authoritative:

1. artifacts unobtainable after `probe.sh env`+`flow` (or docker/host
   missing) → `env_unavailable`, side `ours`.
2. `liberty` probe fails → `liberty_construct`.
3. `lef` probe fails, or `lef_def_nolib` fails at the LEF stage →
   `lef_construct`.
4. `yosys_json` fails at the JSON stage → `netlist_syntax`.
5. `verilog` fails at the Verilog stage → `netlist_syntax`.
6. `def` fails at the DEF stage, or `lef_def_nolib` fails past the LEF
   stage → `def_construct`.
7. `sta_zero_wire` fails → classify by error text: SDC command/option
   → `sdc_command`; graph/arc/endpoint construction →
   `sta_graph_construction`; else `sta_graph_construction` with the
   excerpt as basis (honest default, excerpt wins on review).
8. `sta_zero_wire` exits 0 but `endpoints == 0` while the DEF census
   shows sequential cells → `sta_graph_construction` (degenerate
   report), basis = endpoint/def counts.
9. Reference fails → `side:"reference"`, class by failing command
   (see `reference.md`), basis = log excerpt.
10. Both reports exist → `class:"none"`. Exception: ours endpoints=0
    XOR ref endpoints=0, or all compared fields null on one side →
    `numeric_semantics`, side `ours`/`reference` by which is empty.

`netlist_syntax` covers both JSON and Verilog netlist stages — the
`stage` field (`yosys_json`/`verilog`/`json_nolib`/`verilog_nolib`)
carries the distinction; splitting the enum would double-count one
compatibility class.

## What the census deliberately does NOT contain

- Full endpoint tables, full STA JSON, DEF/SDC/LEF/Liberty content —
  all under `runs/reader-probe/` and `runs/probe/` (gitignored).
- Per-net or per-pin geometry — not a reader/STA question.
- Any pass/fail verdict on grus-eda correctness — this is a
  compatibility measurement; divergences are data for the next
  ticket, not bugs to fix here.
