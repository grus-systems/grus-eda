# Census — `congestion_probe_census.json` schema

Committed compact census at
`tests/designs/gf180mcu/congestion_probe_census.json`, written by
`python3 emit_congestion_probe.py census`. Everything large (Tcl,
guides, SPEFs, usage dumps, OpenROAD/grus logs, per-run JSONs)
stays under gitignored `tests/designs/gf180mcu/runs/congestion-probe/`.
The emitter degrades to `null`/`ran:false` for missing inputs —
it never crashes on absent probe output, and every block records
*what ran* vs *what did not*. Target size: well under 1 MB
(compact JSON, capped excerpts, ≤10 worst nets).

```jsonc
{
  "ticket": "pdk-gf180-congestion-probe",
  "generated_at": "<UTC ISO>",

  "environment": {
    "host": "<uname -srm>",
    "docker": "<docker --version or null>",
    "colima": "<colima version or null>",
    "image": "ghcr.io/librelane/librelane:3.0.16",
    "openroad": "<openroad -version first line from ref phase, or null>",
    "grus_eda": {
      "binary": "target/release/grus-eda",
      "version": "<--version output>",
      "git_rev": "<git rev-parse HEAD>",
      "build_profile": "release",
      "binary_present": true,
      "build_exit": 0,
      "build_log": "runs/congestion-probe/probe/cargo-build.log"
    }
  },

  "inputs": {
    "pdk": {
      "repo": "https://github.com/google/open_pdks",
      "open_pdks_rev": "54435919abffb937387ec956209f9cf5fd2dfbee",
      "scl": "gf180mcu_fd_sc_mcu7t5v0",
      "variant": "gf180mcuD",
      "pdk_root": "<resolved host path>",
      "files": [
        {"logical_path": "libs.ref/.../__tt_025C_5v00.lib",
         "container_path": "/pdk/ciel/.../__tt_025C_5v00.lib",
         "bytes": 20122761, "sha256": "330aa943…",
         "expected_sha256": "330aa943…", "expected_bytes": 20122761,
         "match": true}
        // … cell LEF, nom tlef — same shape
      ]
    },
    "artifacts": {
      "source_censuses": [
        "tests/designs/gf180mcu/census.json",
        "tests/designs/gf180mcu/placement_probe_census.json"],
      "decision": "reused | regenerated | mismatch",
      "first_pass_all_match": true,
      "direct_routing_input": {
        "logical_path": "runs/placement-probe/ref/gcd.ref.def",
        "decision": "reused | regenerated | unavailable",
        "bytes": 81621, "sha256": "04772711…",
        "expected_sha256": "04772711…", "expected_bytes": 81621,
        "match": true},
      "placement_rerun": {
        "phases_run": ["artifacts", "ref"],
        "artifacts_exit": 0, "ref_exit": 0,
        "artifacts_runtime_s": 0.4, "ref_runtime_s": 1.1,
        "log_paths": ["runs/congestion-probe/artifacts/placement_artifacts.log",
                      "runs/congestion-probe/artifacts/placement_ref.log"]},
      "files": [
        // all 6 pinned inputs, {group, logical_path, host_path,
        // container_path?, present, bytes, sha256, expected_sha256,
        // expected_bytes, match}
      ]
    }
  },

  "reference": {
    "ran": true,
    "command": "openroad -no_init -no_splash <ref/make_route.tcl>",
    "tcl_path": "runs/congestion-probe/ref/make_route.tcl",
    "exit_code": 0,
    "runtime_s": 3.2,
    "log_path": "runs/congestion-probe/ref/openroad_route.log",
    "version_path": "runs/congestion-probe/ref/openroad.version.txt",
    "openroad_version": "<first line or null>",
    "guide": {"path": "runs/congestion-probe/ref/gcd.ref.guide",
              "bytes": null, "sha256": null, "parse_status": "ok|missing|invalid"},
    "usage_dump": {
      "path": "runs/congestion-probe/ref/gcd.ref.usage.txt",
      "bytes": null, "sha256": null, "parse_status": "ok|missing|invalid",
      "grid": {"origin_x_dbu": 0, "origin_y_dbu": 0,
               "tile_dbu": 2240, "nx": 17, "ny": 19},
      "totals": {"capacity": 0, "usage": 0, "overflow": 0, "row_count": 0},
      "per_direction": {"H": {"capacity": 0, "usage": 0, "overflow": 0, "rows": 0},
                        "V": {"capacity": 0, "usage": 0, "overflow": 0, "rows": 0}}},
    "log_metrics": {
      "min_routing_layer": {"value": "Metal2", "parse_status": "ok"},
      "max_routing_layer": {"value": "Metal5", "parse_status": "ok"},
      "layer_adjustment": {"value": 0.3, "parse_status": "ok"},
      "grid_origin": {"value": null, "parse_status": "unavailable"},
      "total_wirelength_um": {"value": 0.0, "parse_status": "ok"},
      "routed_nets": {"value": 0, "parse_status": "ok"},
      "final_congestion_total": {"value": null, "parse_status": "unavailable"}},
    "container_reexec": {"exit_code": 0, "runtime_s": 5.0,
                         "log_path": "runs/congestion-probe/ref/container_reexec.log"}
  },

  "grus_eda": {
    "build": {"exit_code": 0,
              "log_path": "runs/congestion-probe/probe/cargo-build.log"},
    "congestion": {
      "ran": true,
      "argv": ["grus-eda", "congestion", "--tlef", "pdk/…/…__nom.tlef",
               "--lef", "pdk/…/gf180mcu_fd_sc_mcu7t5v0.lef",
               "--def", "runs/placement-probe/ref/gcd.ref.def",
               "--layer-adjust", "0.3", "--heatmap"],
      "exit_code": 0,
      "runtime_ms": 8.0,
      "timed_out": false,
      "stdout_log": "runs/congestion-probe/probe/congestion.stdout.log",
      "stderr_log": "runs/congestion-probe/probe/congestion.stderr.log",
      "record_path": "runs/congestion-probe/probe/congestion.json",
      "completed": true,
      "metrics": {
        "grid": {"nx": 0, "ny": 0, "tile_w_dbu": 0, "tile_h_dbu": 0,
                 "origin_x_dbu": null, "origin_y_dbu": null,
                 "parse_status": "ok"},
        "totals": {"total_capacity": 0, "total_demand": 0,
                   "total_overflow": 0.0, "parse_status": "ok"},
        "congestion_metrics": {"max_edge_overflow": 0.0,
                               "top_05pct_overflow": 0.0,
                               "overflow_gcells": 0, "grid_cells": 0,
                               "parse_status": "ok"},
        "runtime": {"load_ms": 0.0, "estimation_ms": 0.0,
                    "parse_status": "ok"}},
      "warnings": ["lef: skipped 27 statements (…)"],
      "first_error": null,
      "first_error_stream": null
    },
    "route": {
      "ran": true,
      "argv": ["grus-eda", "route", "--tlef", "pdk/…/…__nom.tlef",
               "--lef", "pdk/…/gf180mcu_fd_sc_mcu7t5v0.lef",
               "--def", "runs/placement-probe/ref/gcd.ref.def",
               "--guide-out", "runs/congestion-probe/probe/gcd.ours.guide",
               "--layer-adjust", "0.3"],
      "exit_code": 0,
      "runtime_ms": 40.0,
      "timed_out": false,
      "stdout_log": "runs/congestion-probe/probe/route.stdout.log",
      "stderr_log": "runs/congestion-probe/probe/route.stderr.log",
      "record_path": "runs/congestion-probe/probe/route.json",
      "completed": true,
      "metrics": {
        // same grid/totals/congestion_metrics/runtime groups as
        // `congestion`, plus:
        "guide": {"nets": 0, "boxes": 0,
                  "parse_status": "ok"}},
      "out_guide": {"present": true,
                    "path": "runs/congestion-probe/probe/gcd.ours.guide",
                    "bytes": 0, "sha256": "<sha256>"},
      "warnings": [],
      "first_error": null,
      "first_error_stream": null
    }
  },

  "readback": {
    "ref": {
      "ran": true,
      "skip_reason": null,
      "command": "openroad -no_init -no_splash <readback/ref/readback.tcl>",
      "tcl_path": "runs/congestion-probe/readback/ref/readback.tcl",
      "exit_code": 0,
      "runtime_s": 1.1,
      "log_path": "runs/congestion-probe/readback/ref/openroad_readback.log",
      "spef": {"present": true,
               "path": "runs/congestion-probe/readback/ref/gcd.ref.guide.spef",
               "bytes": 0, "sha256": "<sha256>"},
      "warnings": {"grt_0234": 0, "est_0026": 0, "grt_0008": 1,
                   "error_lines": 0, "other_errors": 0,
                   "warning_lines": 0},
      "estimate_completed": true,
      "parse_status": "ok"
    },
    "ours": { /* same shape, ours guide/spef paths */ },
    "container_reexec": {"exit_code": 0, "runtime_s": 2.9,
                         "log_path": "runs/congestion-probe/readback/container_reexec.log"}
  },

  "comparison": {
    "path": "runs/congestion-probe/compare/comparison.json",
    "parse_status": "ok|missing|invalid",
    "grid_comparison": {
      "possible": true,
      "blocker": null,
      "fields": {
        "origin_x_dbu":  {"reference": 0, "ours": null, "status": "unavailable"},
        "origin_y_dbu":  {"reference": 0, "ours": null, "status": "unavailable"},
        "tile_width_dbu":  {"reference": 2240, "ours": 2240, "status": "equal"},
        "tile_height_dbu": {"reference": 2240, "ours": 2240, "status": "equal"},
        "nx": {"reference": 17, "ours": 17, "status": "equal"},
        "ny": {"reference": 19, "ours": 19, "status": "equal"}},
      "all_available_fields_equal": true,
      "grid_geometry_match": false,
      "meaningfulness": "<note when grids differ>"},
    "aggregate_comparison": {
      "possible": true,
      "blocker": null,
      "capacity":  {"reference": 0, "ours": 0, "diff": 0,
                    "diff_percent": 0.0, "abs_percent": 0.0, "status": "ok"},
      "demand":    {"reference": 0, "ours": 0, "diff": 0,
                    "diff_percent": 0.0, "abs_percent": 0.0, "status": "ok"},
      "overflow":  {"reference": 0, "ours": 0.0, "diff": 0.0,
                    "diff_percent": null, "abs_percent": null,
                    "status": "undefined_zero_reference"},
      "grid_note": "<echo of grid_comparison summary>"},
    "guide_comparison": {
      "possible": true,
      "blocker": null,
      "ref_boxes": 0, "ours_boxes": 0,
      "box_delta": 0, "box_delta_percent": 0.0,
      "box_weighted_overlap": 0.0,
      "layer_aware_weighted_overlap": 0.0,
      "median_share": 0.0, "min_share": 0.0,
      "nets_below_070": 0, "ref_nets": 0,
      "missing_nets": 0, "ours_only_nets": 0,
      "over": 0, "under": 0,
      "worst_nets": [{"name": "…", "share": 0.0,
                      "ref_boxes": 0, "ours_boxes": 0}],
      "layer_histogram": {"reference": {"Metal2": 0},
                          "ours": {"Metal3": 0}},
      "e41_weighted_ok": false, "e42_box_count_ok": false},
    "readback_comparison": {
      "possible": true,
      "blocker": null,
      "reference": {"exit_code": 0, "grt_0234": 0, "est_0026": 0,
                    "other_errors": 0, "estimate_completed": true},
      "ours":       {"exit_code": 0, "grt_0234": 0, "est_0026": 0,
                    "other_errors": 0, "estimate_completed": true},
      "deltas": {"grt_0234": 0, "est_0026": 0, "other_errors": 0}}
  },

  "first_blocking_class": {
    "class": "none | environment_or_artifact_acquisition | reference_generation | grus_eda_load_parse | congestion_estimation | guide_emission | readback_validation | comparison_impossibility",
    "side": "ours | reference | none",
    "stage": "<stage name>",
    "basis": "<short evidence / log excerpt pointer>"
  },

  "warnings": [
    {"stage": "probe", "stream": "stderr",
     "excerpt": "lef: skipped 27 statements (…)"}
    // up to 20 {stage, stream, excerpt} entries total
  ],

  "not_run": [
    "detailed routing", "guide-parasitics STA", "placement/routed-RC STA",
    "SPEF extraction beyond readback", "antenna checks", "DRC", "CTS",
    "power", "IR-drop", "multi-corner measurements", "picorv32 scaling",
    "production Rust / Cargo.toml / Cargo.lock changes",
    "per-edge congestion vector output or test-only instrumentation",
    "multi-PDK abstraction", "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA (not required; GPL source never read)",
    "--gcell-tracks override", "-congestion_iterations override",
    "sky130 layer names or non-0.3 adjustment substitution"
  ]
}
```

## Field rules

- `inputs.artifacts.decision` is `reused` only when all 6 inputs
  matched on the first pass; `regenerated` when they matched only
  after the one-shot `placement_probe.sh artifacts`+`ref` path;
  `mismatch` when any input is still missing/mismatched.
  `direct_routing_input.decision` reports the same lifecycle for
  `gcd.ref.def` specifically (`unavailable` when it never
  materialized).
- `reference.ran` requires the `openroad_route` capture to exist;
  `guide.parse_status`/`usage_dump.parse_status` come from the
  compare phase (`ok|missing|invalid`). A nonzero route exit with
  a partial guide is recorded, not hidden.
- `grus_eda.*.completed` per `harness.md` — exit 0 AND required
  parsed metrics AND (route) guide file present. Zero exit alone
  never sets it.
- Unavailable metrics are `null` with the group's
  `parse_status: "unavailable"`; ours grid origins are always
  `null`/`unavailable` (not printed by the CLI).
- `comparison.*.possible=false` requires `blocker` naming the
  missing/unparsable evidence; never imply agreement or
  disagreement. Quality outcomes (grid mismatch, capacity gap,
  overlap <0.70, readback warnings) are findings, not blockers.
- `aggregate_comparison.*.diff` = ours − reference (signed);
  `diff_percent`/`abs_percent` are `null` with
  `status:"undefined_zero_reference"` when the reference value is
  0. Overflow `diff` may be fractional (ours prints `{:.1}`) —
  recorded, not rounded.
- `guide_comparison` metrics mirror `guide.rs` exactly
  (`comparison.md`): strict interior overlap, upper-median share,
  missing nets counted as share 0.0 in `nets_below_070`, over/under
  counting missing/extra nets per the Rust convention.
- `readback` warning counts are informational unless a leg's
  `estimate_completed` is false or the process errored before
  producing parseable evidence — those feed
  `first_blocking_class`.

## `first_blocking_class` selection (deterministic pipeline order)

First blocker in this order wins; `class` names *what* blocked,
`side` names *whose* evidence is at fault:

1. `environment_or_artifact_acquisition` — docker/colima missing,
   container re-exec failure for `ref`/`readback`, PDK or pinned
   inputs still missing/mismatched after the one-shot
   `placement_probe.sh artifacts`+`ref` (including
   `direct_routing_input.decision == "unavailable"`/`mismatch`),
   or `cargo build` failed / `grus-eda` binary absent. Side
   `ours`, stage `artifacts`/`probe_build`.
2. `reference_generation` — `openroad_route.exit != 0`, or the
   usage dump / guide missing while inputs were present. Side
   `reference`, stage `ref`.
3. `grus_eda_load_parse` — either probe ran but failed at/before
   its load stage (LEF/DEF parse error, `movable`-equivalent
   load failure), on either the congestion or route command.
   Side `ours`, stage `probe` (disambiguated by which record).
4. `congestion_estimation` — the `congestion` probe exited
   nonzero after load but before a complete parsed summary, or
   its required metrics are unparsable. Side `ours`, stage
   `congestion`.
5. `guide_emission` — the `route` probe exited nonzero after the
   congestion summary stage, or `gcd.ours.guide` is absent, or
   the `Guide:` line is unparsable. Side `ours`, stage `route`.
6. `readback_validation` — a readback leg's OpenROAD process
   exited nonzero or errored at Tcl level before
   `estimate_parasitics`, making "does `read_guides` accept" 
   unanswerable for that guide. Side by leg
   (`ours`/`reference`). Parsed warning counts (GRT-0234,
   EST-0026) and `estimate_completed:false` with exit 0 are
   **findings**, not this blocker.
7. `comparison_impossibility` — usage dump missing/unparsable,
   either guide missing/unparsable, or the ref DEF never
   produced, so Q4/Q6 cannot be answered. Side by missing
   evidence (`ours`/`reference`).
8. `none` — all evidence present; comparisons may still report
   `possible:false` only via rule 7, so reaching here means the
   asked comparisons were possible. Quality outcomes (grid
   mismatch, capacity/demand gaps, overlap <0.70, nonzero
   overflow, readback warning counts) are findings under
   `none`, not blockers.

## What the census deliberately does NOT contain

- Full Tcl/guide/SPEF/usage-dump/log bodies, per-edge grids,
  per-net box lists beyond the ≤10 worst nets — all under
  `runs/congestion-probe/` (gitignored).
- Any pass/fail verdict on grus-eda correctness — this is a
  compatibility/quality measurement for the next ticket.
- PDK content or design data beyond hashes/counts.

---

# Measured results — 2026-12-17

Machine: Apple M4 (macOS 27.2.0 arm64), docker route `native`
(Colima context), image `ghcr.io/librelane/librelane:3.0.16`
(unchanged from scoping/reader/placement probes). openroad
`dcf36133a369abc8f3c5e5738cd4d82e4903c0e0`, grus-eda 0.18.21
measured at `3147519` (the census `environment.grus_eda.git_rev`).
Harness: `bash tests/designs/gf180mcu/congestion_probe.sh all`.
Full data: `tests/designs/gf180mcu/congestion_probe_census.json`;
Tcl scripts, guides, SPEFs, usage dumps, and phase logs stay under
gitignored `tests/designs/gf180mcu/runs/congestion-probe/`.

## Inputs — direct routing input regenerated once, then all six matched

`artifacts.decision = regenerated`, `first_pass_all_match = false`:
in this worktree `runs/placement-probe/` did not exist, so the
first pass found `gcd.ref.def` missing. The harness ran the
committed `placement_probe.sh artifacts` (0.051 s) then
`placement_probe.sh ref` (0.968 s) **exactly once each** — never
any census subcommand — and re-hashed: all six inputs now match
their oracles, `post_regen_all_match = true`. The regenerated
`gcd.ref.def` is 81,621 B, sha256 `04772711…`, identical to the
committed `placement_probe_census.json` oracle (Q1 answered:
regeneration path works; reuse was impossible here only because
the worktree lacked the placement-probe scratch tree).

## Q2 — OpenROAD reference routed the exact DEF

`ref` phase container re-exec, one OpenROAD process, exit 0,
0.131 s wall. Tcl: read pinned tlef+lef+`gcd.ref.def`,
`set_routing_layers -signal Metal2-Metal5`,
`set_global_routing_layer_adjustment Metal2-Metal5 0.3`,
`global_route -verbose -allow_congestion -guide_file`, then the
sky130 step-7f `dbGCellGrid` H/V usage dump in the same process.

- Guide `gcd.ref.guide` 75,279 B, sha256 `89079d5f…`, P-GR parse ok.
- Usage dump 6,902 B, sha256 `b6c2710d…`: grid origin (0,0) dbu,
  tile 16,800 dbu, **nx=16, ny=18**; 542 nonzero rows (270 H / 272 V).
  Totals: capacity **15,016**, usage **6,227**, overflow **0**
  (H 6,720/2,812/0; V 8,296/3,415/0).
- GRT-XXXX metrics: min layer Metal2 / max Metal5 (GRT-0020/0021);
  GRT-0022 prints `0%` global adjustment — **not** the 0.3
  per-layer adjustment, so `layer_adjustment` is recorded
  `unavailable` with a note; the real derating shows in GRT-0053:
  5 layers, original resource 14,739 → derated **9,845**
  (−33.2044 %); GRT-0018 wirelength **14,952.0 µm**; GRT-0014
  routed nets **291**; GRT-0096 total congestion resource 9,845,
  demand 1,056, usage 10.73 %, max H/V overflow 0, total overflow 0.

## Q3/Q5 — both grus-eda probes completed

`probe` phase: `cargo build --release -p grus-eda` exit 0, then two
separate host subprocesses on the same `gcd.ref.def`, no
`--gcell-tracks`:

- `grus-eda congestion --layer-adjust 0.3 --heatmap`: exit 0,
  5 ms wall (load 2.07 ms, estimation 0.18 ms), `completed=true`.
- `grus-eda route --layer-adjust 0.3 --guide-out`: exit 0,
  5 ms wall (load 2.02 ms, estimation 0.77 ms), `completed=true`;
  guide `gcd.ours.guide` 75,972 B, sha256 `2998747f…`.

Both print grid 16×18, tile 16,800×16,800 dbu (origin not printed
→ `unavailable`), totals capacity **9,933**, demand **1,027**,
overflow 0.0; congestion metrics max_edge_overflow 0.0,
top_05pct 0.0, overflow_gcells 0/288. stderr carries only
`lef: skipped 27 statements` (same unmodeled tech-LEF constructs
as prior probes). `--version` reports grus-eda 0.18.21.

## Q4 — grid geometry equal on all printed fields; capacity/demand diverge

`grid_comparison`: tile width/height 16,800 dbu, nx 16, ny 18 —
**all available fields equal**; both origins unavailable-or-zero
(ours origin is not printed by the CLI, ref origin is (0,0) dbu),
so `all_available_fields_equal=true`, `grid_geometry_match=false`
(exact equality not confirmable), comparison remains meaningful.

`aggregate_comparison` (mandated usage-dump vs stdout totals):

| metric | reference (dump) | ours (stdout) | diff | diff % |
|---|---|---|---|---|
| capacity | 15,016 | 9,933 | −5,083 | −33.8506 % |
| demand | 6,227 | 1,027 | −5,200 | −83.5073 % |
| overflow | 0 | 0.0 | 0.0 | undefined (zero ref) |

**Divergence note (metric-definition caveat):** the usage-dump
`usage`/`capacity` columns are per-edge sums over H+V edges, while
OpenROAD's own GRT-0096 final-congestion row reports demand 1,056
— within 2.8 % of ours 1,027 — and GRT-0053's derated resource
9,845 is within 0.9 % of ours capacity 9,933. The mandated
dump-vs-stdout comparison therefore shows large gaps that are at
least partly definitional (edge-summed usage vs congestion-pass
demand), not necessarily routing-quality gaps. Both sides cover
Metal2–Metal5 only: OpenROAD via `set_routing_layers -signal
Metal2-Metal5`; grus-eda because `GCellGrid::build` skips
`routing_layers[0]` (Metal1 — gf180 has no li1).

## Q6 — guide comparison passes both measuring sticks

`guide_comparison` (stdlib P-GR parser, strict-interior overlap
`a.xl<b.xh && b.xl<a.xh && a.yl<b.yh && b.yl<a.yh`, same arithmetic
as `guide.rs`):

- ref 2,118 boxes / 291 nets; ours 2,145 / 291 → box delta **+27
  (+1.2748 %)** ≤ 15 % → e42 ok.
- **box_weighted_overlap 0.948536** ≥ 0.70 → e41 ok;
  layer_aware_weighted_overlap 0.909348.
- per-net share: median 1.0, min 0.3333; nets_below_070 **7**;
  missing_nets 0, ours_only_nets 0; per-net over/under 91/54.
- worst nets: `_153_` share 0.3333 (6→5 boxes), `_127_` 0.5,
  `req_msg[18]`/`req_msg[25]` 0.5, `_012_`/`_086_`/`_192_` 0.667.
- layer histograms: ref Metal1 808 / Metal2 962 / Metal3 347 /
  Metal4 1; ours Metal1 813 / Metal2 841 / Metal3 490 / Metal4 1 —
  ours shifts boxes from Metal2 to Metal3.

## Q7 — read_guides accepts both guides; ours emits 17 EST-0026

`readback` phase: two separate OpenROAD processes in the pinned
container (`read_liberty` + tlef+lef+DEF + `set_wire_rc -layer
Metal2` + `read_guides` + `estimate_parasitics -global_routing
-spef_file`), container re-exec 0.959 s:

- reference guide: exit 0, 0.363 s, grt_0234=0, **est_0026=0**,
  grt_0008=1 (informational, both legs), error_lines=0,
  estimate_completed=true; SPEF 212,652 B sha256 `16684b87…`.
- ours guide: exit 0, 0.353 s, grt_0234=0, **est_0026=17**,
  grt_0008=1, error_lines=0, estimate_completed=true; SPEF
  214,669 B sha256 `7a9f1555…`.

The 17 `EST-0026 Missing route to pin` warnings on the ours leg
(e.g. `_341_/A2` in `req_msg[18]`, `_362_/A2` in `req_msg[25]`,
`_395_/A1` in `req_rdy`) mean `estimate_parasitics` had to stub
pin routes the guide does not contain — a real guide-completeness
finding consistent with the 7 sub-0.70 nets above, not a
readback failure (exit 0, SPEF written). SPEFs differ (~8.9 k
diff lines) — guide-derived parasitics differ as expected.

`first_blocking_class: none` — every stage produced parseable
evidence. Findings under `none`, not blockers: the mandated
capacity/demand gaps (−33.9 %/−83.5 % vs the usage dump, though
much smaller vs GRT-0053/GRT-0096 figures), 7 nets below 0.70
overlap, and 17 EST-0026 missing-route warnings on the ours
guide. None of this is a gf180mcu support claim — single design,
single corner, measurement only.

## Not run

Detailed routing, SPEF-based or placement/routed-RC STA,
antenna checks, DRC, CTS, power, IR-drop, multi-corner
measurements, picorv32 scaling, any production Rust /
`Cargo.toml` / `Cargo.lock` change, multi-PDK abstraction, PDK
data or large artifacts committed, any gf180mcu/sg13g2/multi-PDK
support claim, OpenSTA (GPL — not needed), per-edge congestion
vectors or test-only production instrumentation, `--gcell-tracks`
or `-congestion_iterations` overrides, sky130 layer names or a
different adjustment, and `placement_probe.sh census` /
`probe.sh census` (committed censuses are never rewritten).
