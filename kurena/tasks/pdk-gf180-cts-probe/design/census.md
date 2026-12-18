# Census — `cts_probe_census.json`

Committed compact census written by
`emit_cts_probe.py census` →
`tests/designs/gf180mcu/cts_probe_census.json`. Target well
under 1 MB: metrics, hashes, short excerpts only — full
logs/Tcl/DEFs/reports stay under gitignored
`tests/designs/gf180mcu/runs/cts-probe/`.

## Top-level schema

```json
{
  "task": "pdk-gf180-cts-probe",
  "generated_at": "<iso>",
  "environment": {
    "python": "<ver>", "platform": "<uname>",
    "container_image": "ghcr.io/librelane/librelane:3.0.16",
    "openroad_version": "<from openroad.version.txt or null>",
    "pdk_root": "...", "pdk_variant": "gf180mcuD",
    "scl": "gf180mcu_fd_sc_mcu7t5v0",
    "grus_eda": {"build_exit": 0|null, "binary": "target/release/grus-eda"}
  },
  "inputs": {
    "artifacts_decision": "reused|regenerated|mismatch|...",
    "files": [ {group, logical_path, present, bytes, sha256,
                expected_sha256, expected_bytes, match,
                decision} x5 ],
    "placement_rerun": {"phases_run": [...], "exits": {...},
                        "runtimes_s": {...}} | null
  },
  "reference": { "...": "block from reference.md — ran,
                  command, exit_code, runtime_s, version,
                  outputs{hashes}, metrics{...},
                  warning_error_census, parse_status, ok" },
  "grus_eda":   { "...": "block from probe.md — ran, argv,
                  exit_code, runtime_ms, timed_out, build,
                  logs, first_error, load_phases, metrics,
                  out_def, report, completed" },
  "buffer_family": { "...": "block from comparison.md" },
  "comparison":    { "parse_status": "...", "shared": {...},
                     "single_sided": {...} } | {"parse_status":"missing"},
  "first_blocking_class": "<one of 12>|none",
  "blocking_evidence":    "<verbatim excerpt ≤ ~400 chars>",
  "warnings": [ "<≤20 WARNING/ERROR excerpts, [LEVEL CODE-] first>" ],
  "not_run": [ "<explicit list — see below>" ]
}
```

## `first_blocking_class` — pre-registered categories

Exactly one of (spec-fixed set; order below is the
**evaluation order**, first match wins):

1. `artifact_acquisition` — any pinned input still
   missing/mismatched after the single regen pass, or the
   regen subprocesses themselves failed
   (`placement_artifacts.exit != 0` /
   `placement_ref.exit != 0` with inputs still bad), or
   `artifacts.json` records `decision:"mismatch"`.
2. `container_handoff` — `ref/container_reexec.exit != 0`
   or the re-exec log shows docker/colima failure before
   `openroad` ran (no `openroad_cts.exit` produced).
3. `reference_cts` — the container ran but
   `clock_tree_synthesis` (or a required follow-on:
   `repair_clock_nets`, `set_wire_rc`,
   `estimate_parasitics`, `write_def`) failed:
   `openroad_cts.exit != 0` with the failing marker
   identified, **and** the grus leg did not fail earlier.
   (Reference failure does not mask a grus-side earlier
   blocker only when the grus leg never ran — see rule 8.)
4. `grus_input_load` — grus leg nonzero/`not_ran` where the
   failure is at/before input reading: cargo build failed
   or binary missing (`not_ran` reasons
   `cargo_build_*`/`binary_missing` map here — the leg
   never reached any `cts:` stage), OR the anyhow chain /
   stderr shows a reader-stage error (`lef:`, `def:`,
   `liberty:`, `sdc:` context or file-open error) before
   any `cts:` context, OR `lef: skipped` line absent while
   a `cts.load.*` failure is indicated.
5. `grus_buffer_resolution` — error chain contains
   `cts: buffer macro` / `cts: buffer list is empty` /
   `cts: max_loads` / buffer-macro-not-in-tech-DB context.
   **Expected first hit**: `CtsConfig::default()` sky130
   names vs gf180 tech DB — but the class is assigned only
   from captured text, never from this expectation.
6. `grus_wire_layer` — `cts: sizing wire layer` /
   `WireRc::from_layer` / unknown-layer context
   (`met2` vs `Metal2`).
7. `grus_clock_identification` — `cts: clock` /
   `cts: no design clock` / `clock_roots` context
   (port-not-io-port, no driver, multiple drivers,
   virtual clock only).
8. `grus_tree_construction` — `cts: insert` /
   `cts: create` / `cts balance:` / `cts repair:` /
   `cts: post-build clock balancing` /
   `cts: post-build clock level repair` contexts, or any
   other `cts:`-prefixed anyhow error not matched above
   (the residual in-`run_cts` bucket).
9. `grus_legalization` — `cts: legalization of inserted
   clock buffers failed` / `cts: post-restore legality
   check failed`.
10. `grus_def_write` — leg reached `cts.write.def` /
    `CTS:` summary printed but exit nonzero, or
    `write_def`-stage error; report-JSON write failure
    also lands here (post-tree output stage).
11. `output_parse` — both legs ran (`exit_code == 0` /
    reference `ok`) but census/parse of outputs failed:
    `cts.json`/`cts.report.json` unparsable, scalars
    absent, DEF missing despite success exit. This is the
    "tool ran, harness can't read it" bucket.
12. `none` — no blocking class: reference `ok` **and**
    grus leg `completed` (exit 0 + outputs present +
    report parsed), or the run legitimately measured
    "grus succeeds as-is" (unexpected but recordable).

**Ordering rationale**: pipeline order — inputs →
container → reference → grus build/loads → grus
buffer/wire/clock → grus tree/legality/write → output
parse. The first class whose evidence is present wins;
`blocking_evidence` quotes the verbatim captured text
(stderr line, marker, `skipped.txt` entry) that fired the
rule — classification keys on captured evidence only.

Leg-parallel resolution: the legs run in parallel, so
"first" is defined by **dependency**, not wall time. The
reference leg produces the golden; without it there is
nothing to compare, so `artifact_acquisition` →
`container_handoff` → `reference_cts` are evaluated
first. Once the reference outcome is known (`ok` or
legitimately `skipped` without an upstream failure), the
class describes the **grus-eda compatibility blocker** —
the probe's purpose — evaluated in pipeline order
`grus_input_load` → `grus_buffer_resolution` →
`grus_wire_layer` → `grus_clock_identification` →
`grus_tree_construction` → `grus_legalization` →
`grus_def_write` → `output_parse`. A skipped reference
with a failed grus leg still classifies the grus blocker;
the reference absence is recorded in
`reference.ran=false`/`skipped_reason`, not as the
blocking class, unless it was caused by an
artifact/handoff failure (rules 1–2).

Remaining deterministic edge cases:

- Grus leg `not_ran` with reason `inputs_unavailable` →
  `artifact_acquisition` (an input pin failed; checked
  before `grus_input_load`).
- Grus leg `not_ran` with `cargo_build_*`/`binary_missing`
  → `grus_input_load` (build failure is recorded under
  `grus_eda.build.status`; there is no environment class
  in the pre-registered set and the leg never reached a
  `cts:` stage).
- Both legs clean but `comparison.json` absent/unparsable
  → `output_parse`.
- Reference `ok` + grus `completed` → `none` (the
  unexpected-success path is still recorded, never
  suppressed).

## `not_run` — required explicit entries

Always present (even when everything ran):

```
"sta_endpoint_golden_on_post_cts_def",
"sta_any_corner",
"routing_drt",
"drc",
"antenna_check",
"irdrop",
"multi_corner",
"picorv32_scaling",
"production_rust_changes",
"cts_parameterization",
"renamed_cell_or_layer_inputs",
"input_mutation",
"extra_cli_flags",
"committed_post_cts_def",
"pdk_data_or_large_artifacts",
"generate_cts_ref_sh_modification",
"existing_probe_modification",
"any_probe_census_phase",
"gf180mcu_other_variants",
"sg13g2",
"multi_pdk_support_claims",
"opensta"
```

## `warnings` — capped excerpt list

Up to 20 entries, format `[LEVEL CODE-] <first ~160 chars>`
from `openroad_cts.log` (via `drt.code_census` +
`bucket_excerpts`) and grus `cts.stderr.log` WARNING/ERROR
lines, deduplicated, deterministic order (reference first,
then grus). The full census stays in `runs/`.

## Measured-results appendix

At implement time, after the real run, `census.md` gains a
`## Measured results (<date>)` section recording: what ran
(phase exits), reference headline numbers (inserted count,
depth, skew, latency, HPWL, DEF counts), the grus blocker
evidence (first error verbatim, failing stage), and the
`first_blocking_class` — mirroring the appendix style of
the drt-delegation and congestion probe design docs. The
same numbers go to `docs/results/2026-12.md` +
`docs/results.md` + the `tests/designs/README.md` scope
line (`steps.md`).
