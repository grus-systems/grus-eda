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
                        "runtimes_s": {...}} | []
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

---

# Measured results — 2026-12-18

Machine: Apple M4 (macOS 27.2.0 arm64), docker route `native`
(Colima context), image `ghcr.io/librelane/librelane:3.0.16`
(unchanged from scoping/reader/placement/congestion/drt probes).
openroad `dcf36133a369abc8f3c5e5738cd4d82e4903c0e0`, grus-eda
0.18.21 (workspace version; `grus-eda --version` confirms).
Harness: `bash tests/designs/gf180mcu/cts_probe.sh all`.
Full data: `tests/designs/gf180mcu/cts_probe_census.json`;
Tcl, DEFs, census/scalar files, and logs stay under gitignored
`tests/designs/gf180mcu/runs/cts-probe/`.

## Inputs — placement artifacts regenerated once, then all five matched

`artifacts.decision = regenerated`, `first_pass_all_match =
false`: this worktree had `runs/probe/` and
`runs/reader-probe/` but no `runs/placement-probe/`, so the
first pass found `runs/placement-probe/ref/gcd.ref.def`
missing. The harness ran the committed `placement_probe.sh
artifacts` (exit 0) then `placement_probe.sh ref` (exit 0 —
its own container re-exec produced the canonical + reference
placed DEFs) **exactly once each** — never any census
subcommand — and re-hashed: all five inputs match their
oracles (`post_regen_all_match = true`). Hashes: tt Liberty
20,122,761 B `330aa943…`; cell LEF 671,072 B `47dadf84…`;
nom TLEF 33,043 B `1e15a88b…`; final SDC 8,503 B `c01130eb…`;
`gcd.ref.def` 81,621 B `04772711…` (identical to the
placement-probe oracle). A verification re-run of the
`artifacts` phase then reported `decision = reused`,
`first_pass_all_match = true`, `direct_inputs[0].decision =
reused` — that steady-state verdict is what the committed
census records.

## Reference leg — OpenROAD TritonCTS completed on gf180mcuD

Container re-exec exit 0 (2.291 s wall incl. docker); one
`openroad -no_init -no_splash cts.tcl` process, exit 0,
2.006 s. All seven marker-bracketed stages completed:
`clock_tree_synthesis` 1645 ms, `repair_clock_nets` 5 ms,
`set_wire_rc` 1 ms, `estimate_parasitics` 3 ms,
`report_surface` 8 ms, `cts_census` 7 ms, `write_def` 2 ms.
All 18 cross-checks pass (`inserted == buffers + dummys`,
census tree/dummy == report_cts cells/dummys, dummy total ==
CTS-0207, STA sink pins == report sinks, wcs == report skew
setup+hold).

Golden summary (`reference.metrics.golden`): clock `core_clk`,
root buffer `gf180mcu_fd_sc_mcu7t5v0__clkbuf_16`, buf_list
`clkbuf_8 clkbuf_4 clkbuf_2`, wire_unit 40000 dbu (20 µm).
**6 instances inserted** — 5× `clkbuf_16` tree buffers
(fanout 5–10, mean 9.0) + 1× `clkbuf_2` dummy load (fanout 0);
1 clock root, 5 clock subnets, **35 sinks** (sink-pin sweep
count also 35). Tree depth **2**; avg sink wirelength
200.52 µm; setup/hold worst skew both −0.002444 ns;
insertion latency min 0.539190 / max 0.541634 ns; clock-net
HPWL **1,227,598 dbu** (613.799 µm at the DEF-declared 2000 dbu/µm over 6 clock nets);
`write_def` output 422 components / 296 signal nets. Output
hashes: `gcd.cts.def` `4acc2daf…`, `cts_census.txt`
`100b9033…`, `cts_scalars.tcl` `73a9cce7…`, `cts.tcl`
`c05eb85c…`.

## grus-eda leg — fails at buffer-macro resolution

`cargo build --release -p grus-eda` exit 0; exactly one
as-is `grus-eda cts --tlef … --lef … --lib … --def
gcd.ref.def --sdc gcd.sdc --def-out … --report …`
(`GRUS_PHASE_TIMING=1`), exit **1** after 336 ms,
`completed=false`, no DEF/report produced. stderr:
`lef: skipped 27 statements (…)` (LEF load completed — all
five inputs opened; a `cts:`-context error can only come
from `run_cts`, which runs after every load) then verbatim
first error:

```
Error: cts: buffer macro `sky130_fd_sc_hd__clkbuf_8` not in the tech DB
```

`CtsConfig::default()` still carries the sky130 buffer names
(`sky130_fd_sc_hd__clkbuf_{16,8,4,2}`) and `wire_layer:
"met2"`; the gf180 tech DB has none of them. This is the
pre-registered expected blocker — recorded, not fixed (no
CTS parameterization in scope).

## Buffer-family census — all eight gf180 clkbuf masters present

Stdlib parse of the pinned cell LEF + tt Liberty: every
`gf180mcu_fd_sc_mcu7t5v0__clkbuf_{1,2,3,4,8,12,16,20}`
exists as a `MACRO` in the LEF and a `cell(...)` in the
Liberty (`parse_status: ok` on both files). `clkbuf_2`
detail: LEF pins `I`/`Z` (input/output); Liberty pins `I`
(input) / `Z` (output), output function `"I"` →
`non_inverting`. The reference leg used only `clkbuf_16`
(tree) + `clkbuf_2` (dummy) of the available family.

## Comparison + blocking class

`comparison.parse_status = ok`; `inputs_loaded.agreement =
both_loaded` (reference reached `CTS-BEFORE
clock_tree_synthesis` ⇒ all `read_*` succeeded; grus reached
`run_cts` ⇒ all inputs opened). All other shared
quantities are reference-only by evidence — the grus leg
never produced a tree. `single_sided.reference_only`
carries the golden scalars (skew, latency, HPWL, DEF
counts, per-master census, warning/error census);
`single_sided.grus_only` carries blocker evidence
(`first_error`, `load_phases`, `build_status`, `argv`,
`lef_skipped_statements`).

**`first_blocking_class: grus_buffer_resolution`** —
evidence is the verbatim anyhow line quoted above
("Error: cts: buffer macro `sky130_fd_sc_hd__clkbuf_8`
not in the tech DB"). Evaluation order: artifacts all matched (no
`artifact_acquisition`), container re-exec exit 0 (no
`container_handoff`), reference exit 0 with all markers
completed (no `reference_cts`), grus leg ran and failed →
stage patterns resolve to buffer resolution before wire
layer / clock identification / tree construction.

## Deviation recorded — LEF read order

`reference.md`'s read-phase listing showed cell LEF before
nom TLEF; the committed `generate_cts_ref.sh` (and the
doc's own "identical to the sky130 template" clause) uses
nom TLEF then cell LEF. A probe run with the swapped order
made OpenROAD discard the TLEF (`ODB-0292`, undefined
Metal4/Metal5 VIA layers) and drop to an interactive REPL
that still exited 0 — exactly the "zero exit is never
success" case the `reference.ok` gate exists for (it
recorded `ok:false`, all markers absent). The committed
Tcl keeps the sky130 order; `reference.md` is corrected in
this change.

## Not run

Per the spec boundary (`not_run` in the census): post-CTS
STA endpoint golden, STA any corner, routing/DRT, DRC,
antenna check, IR-drop, multi-corner, picorv32 scaling,
production Rust changes, CTS parameterization, renamed
cell/layer inputs, input mutation, extra CLI flags,
committed post-CTS DEF, PDK data or large artifacts,
`generate_cts_ref.sh` modification, any existing probe
modification, any probe `census` phase, other gf180mcu
variants, sg13g2, multi-PDK support claims, OpenSTA.
