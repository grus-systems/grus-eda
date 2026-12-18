# Census — `flow_integration_probe_census.json`

Committed compact census, written by
`emit_flow_integration_probe.py census` after a real
run. Every number traces to a capture under
`runs/flow-integration-probe/` (or is explicitly
labeled with its committed-oracle source); nothing is
hand-computed. Degrade-not-fail throughout: missing
evidence → `null` + reason + `ran:false`, never a
fabricated value.

## Schema

```
{
  "probe": "flow-integration-probe",
  "generated_at": "<iso8601>",
  "environment": {
    "python": "<ver>", "platform": "<uname-ish>",
    "container_image": "ghcr.io/librelane/librelane:3.0.16",
    "container_image_pin": "...",
    "openroad_version": "<from the three
      openroad.version.txt captures — must agree;
      disagreement recorded>",
    "pdk": {"root": "...", "variant": "gf180mcuD",
            "lib": {"path","bytes","sha256"},
            "lef": {...}, "tlef": {...},
            "openrcx_rules": {"path","bytes","sha256",
              "note":"stamped, not hash-pinned —
                no committed oracle"}},
    "grus_eda_version": "<cargo pkg>",
    "grus_build": {"status","exit_code","binary"}
  },
  "inputs": { <artifacts.json contents verbatim:
               decision, regen record, per-file
               {group, logical_path, present, bytes,
                sha256, expected_sha256, match}> },
  "chains": {
    "ours": {
      "stages": {"place": <place.json record>,
                 "cts":   <cts.json record>,
                 "guide": <route.json record>},
      "completion": {"place": "completed|failed|…",
                     "cts": …, "guide": …},
      "composition_hashes": {
        "canonical_def": {"sha256": …},
        "place_out_def": {"sha256": …},
        "cts_input_sha256": …, "cts_out_def": {…},
        "route_input_sha256": …,
        "guide": {"sha256": …},
        "note": "each stage's recorded input hash vs
          upstream stage's output hash — the
          composition evidence"},
      "guide": {"path","bytes","sha256"}
    },
    "ref": {
      "input_def": {"path","bytes","sha256",
                    "matches_source": true},
      "provenance": "committed cts_probe ref DEF;
        construction not re-measured"
    }
  },
  "routing": {
    "ours": <variant record>, "ref": <variant record>,
    "comparison": <deltas>
  },
  "guides": {
    "ours": {nets,boxes,bytes,sha256,layer_histogram},
    "ref":  {…},
    "no_cts_committed": {<verbatim from
      congestion_probe_census.json>},
    "comparison": {<deltas + overlap flags>}
  },
  "analysis": {
    "ours": <leg record>, "ref": <leg record>,
    "tcl_identical_modulo_def_path": true|false|null,
    "parasitics_commands": {
      "placement": "set_wire_rc -layer Metal2;
        estimate_parasitics -placement",
      "routed": "define_process_corner
        -ext_model_index 0 X;
        extract_parasitics -ext_model_file
        <rules> -lef_res; write_spef …;
        read_spef …"}
  },
  "comparison": {
    "completion_matrix": {<phase.stage → status>},
    "metrics": {
      "placement_surface": <two-sided table>,
      "routed_surface":   <two-sided table>},
    "skew_shift": {<per chain + quality committed>},
    "first_blocking_class": …,
    "blocking_leg": …, "blocking_evidence": …
  },
  "substitutions": [
    {"parameter":"root_buf", …},
    {"parameter":"buf_list", …},
    {"parameter":"wire_layer", …},
    {"parameter":"dummy_cells", …,
     "note":"inv_4 substitutes for sky130's inv_6"}
    — copied verbatim from cts_quality_probe_census
  ],
  "clock_cell_family": "gf180mcu_fd_sc_mcu7t5v0",
  "first_blocking_class": "…",
  "blocking_evidence": "<verbatim, truncated>",
  "blocking_leg": "ours|ref|both|null",
  "warnings": [...],
  "not_run": [...]
}
```

## Null-with-reason discipline

Every optional block follows the sibling-probe rule:
absent evidence → the key present with `null`/empty
plus a `reason`/`ran:false`/`skip_reason`/`parse_
status` field naming why. Specifically:

- A chain stage that never ran → its record exists
  with `ran:false, reason:"upstream_<stage>_
  not_completed"` — visible in `chains.ours.
  stages`, not omitted.
- A routing leg with no staged DEF → `ran:false,
  skip_reason:"input_def_absent"` + `skipped.txt`
  path.
- An analysis leg skipped → same, plus
  `analysis.tcl_identical_modulo_def_path:null`.
- A DEF that fails `def_metrics` → `parse_status:
  "def_parse_error"` + `DefParseError` message; wire
  length/via census null, DRC/antenna/runtime still
  reported.
- Guide files absent → `guides.<leg>` null +
  reason; `no_cts_committed` still populated (it is
  a committed oracle, independent of this run).
- `first_blocking_class:"none"` requires every
  completion-matrix cell `completed` — any
  `failed`/`skipped`/`not_run` must surface as a
  class or `output_parse`; `none` with gaps is a
  census bug, caught by the emitter's own
  consistency check.

## `not_run` (verbatim spec list)

Production Rust/Cargo changes; tuning; modification
of existing probes/censuses; reference
placement/CTS re-measurement; native grus-eda DRT;
hold repair; timing-driven; multi-corner; picorv32/
larger; multi-PDK/other variants; OpenSTA; PDK data
or large artifacts committed; committed routed or
post-CTS DEFs; SPEF commits; input mutation; extra
CLI flags; other probes' census phases.

## Measured-results appendix

At implement time, after the real run, `census.md`
gains an appendix recording — per the AGENTS.md
verification discipline — what actually ran vs. what
is untested: per-stage completion matrix, the
`first_blocking_class` verdict with evidence, both
parasitic surfaces' skew/WNS/TNS ours-vs-ref deltas,
the routed-vs-placement skew shift vs the quality
probe's committed values, guide/DRT/wirelength/via
censuses, and every null-with-reason. Failed or
divergent legs are recorded as-is with root cause —
they are the deliverable, not noise to fix.
