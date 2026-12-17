# Census — `placement_probe_census.json` schema

Committed compact census at
`tests/designs/gf180mcu/placement_probe_census.json`, written by
`python3 emit_placement_probe.py census`. Everything large (Tcl,
DEFs, OpenROAD/grus logs, per-run JSONs) stays under gitignored
`tests/designs/gf180mcu/runs/placement-probe/`. The emitter degrades
to `null`/`ran:false` for missing inputs — it never crashes on absent
probe output, and every block records *what ran* vs *what did not*.
Target size: well under 1 MB (compact JSON, capped excerpts).

```jsonc
{
  "ticket": "pdk-gf180-placement-probe",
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
      "build_log": "runs/placement-probe/probe/cargo-build.log"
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
      "source_census": "tests/designs/gf180mcu/census.json",
      "decision": "reused | regenerated | mismatch",
      "flow_rerun": {"phases_run": ["env","flow"],
                     "post_regen_all_match": true,
                     "env_exit": 0, "flow_exit": 0},
      "files": [
        {"logical_path": "runs/probe/21-openroad-ioplacement/gcd.def",
         "bytes": 81496, "sha256": "4b8f4cbd…",
         "expected_sha256": "4b8f4cbd…", "expected_bytes": 81496,
         "match": true},
        {"logical_path": "runs/probe/final/sdc/gcd.sdc",
         "bytes": 8503, "sha256": "c01130eb…",
         "expected_sha256": "c01130eb…", "expected_bytes": 8503,
         "match": true}
      ]
    }
  },

  "canonicalization": {
    "ran": true,
    "command": "openroad -no_init -no_splash <canonical/make_canonical.tcl>",
    "tcl_path": "runs/placement-probe/canonical/make_canonical.tcl",
    "exit_code": 0,
    "runtime_s": 1.2,
    "log_path": "runs/placement-probe/canonical/openroad_canonical.log",
    "output_path": "runs/placement-probe/canonical/gcd.floorplan.def",
    "output_bytes": 77071,
    "output_sha256": "<sha256>",
    "counts_json_path": "runs/placement-probe/canonical/canonical_counts.json",
    "counts_parse_status": "ok | missing | invalid",
    "marked_core": 255,
    "pre_counts": {"CORE|PLACED": 255, "CORE_WELLTAP|FIRM": 99,
                   "ENDCAP_PRE|FIRM": 62},
    "post_counts": {"CORE|UNPLACED": 255, "CORE_WELLTAP|FIRM": 99,
                    "ENDCAP_PRE|FIRM": 62},
    "def_counts": {
      "units_dbu_per_micron": 2000,
      "die_area_dbu": [0, 0, 273430, 309270],
      "rows": 31,
      "row_sites": ["GF018hv5v_mcu_sc7"],
      "row_step_dbu": 1120,
      "tracks_statements": 10,
      "pins": 56,
      "components": 416,
      "nets": 291,
      "special_nets": 2
    },
    "container_reexec": {"exit_code": 0, "runtime_s": 3.4,
                         "log_path": "runs/placement-probe/ref/container_reexec.log"}
  },

  "reference": {
    "ran": true,
    "command": "openroad -no_init -no_splash <ref/make_ref.tcl>",
    "tcl_path": "runs/placement-probe/ref/make_ref.tcl",
    "exit_code": 0,
    "runtime_s": 8.7,
    "log_path": "runs/placement-probe/ref/openroad_ref.log",
    "version_path": "runs/placement-probe/ref/openroad.version.txt",
    "def_path": "runs/placement-probe/ref/gcd.ref.def",
    "def_bytes": 81621,
    "def_sha256": "<sha256>",
    "gp_iterations": 363,
    "target_density": 0.55,
    "dpl": {
      "total_displacement_um": 676.2,
      "average_displacement_um": 1.6,
      "max_displacement_um": 7.0,
      "original_hpwl_um": 6222.0,
      "legalized_hpwl_um": 6808.0,
      "delta_hpwl_percent": 9.0,
      "parse_status": "ok"
    },
    "hpwl_ref": {
      "json_path": "runs/placement-probe/ref/hpwl_ref.json",
      "hpwl_dbu": 13616047,
      "signal_nets": 291, "special_nets": 2,
      "connected_net_pins": 970,
      "parse_status": "ok"
    },
    "container_reexec": {"exit_code": 0, "runtime_s": 12.1,
                         "log_path": "runs/placement-probe/ref/container_reexec.log"}
  },

  "grus_eda": {
    "build": {"exit_code": 0,
              "log_path": "runs/placement-probe/probe/cargo-build.log"},
    "probe": {
      "ran": true,
      "argv": ["grus-eda", "place", "--tlef", "pdk/…/…__nom.tlef",
               "--lef", "pdk/…/gf180mcu_fd_sc_mcu7t5v0.lef",
               "--def", "runs/placement-probe/canonical/gcd.floorplan.def",
               "--out-def", "runs/placement-probe/probe/gcd.ours.def",
               "--target-density", "0.55"],
      "exit_code": 0,
      "runtime_ms": 12.0,
      "stdout_log": "runs/placement-probe/probe/place.stdout.log",
      "stderr_log": "runs/placement-probe/probe/place.stderr.log",
      "record_path": "runs/placement-probe/probe/place.json",
      "completed": true,
      "metrics": {
        "load": {"design": "gcd", "cells": 416, "movable": 255,
                 "nets": 291, "rows": 31, "elapsed_ms": 2.06,
                 "parse_status": "ok"},
        "global_placement": {"converged": true, "iterations": 91,
                             "initial_overflow": null,
                             "final_overflow": 0.0976,
                             "final_hpwl_um": 6189.9,
                             "elapsed_ms": 3.02,
                             "us_per_iter": 33.2,
                             "parse_status": "ok"},
        "legalization": {"pre_legal_hpwl_dbu": 12379733,
                         "post_abacus_hpwl_dbu": 13572650,
                         "final_hpwl_dbu": 13337635,
                         "final_hpwl_um": 6668.8,
                         "avg_disp_um": 2.57, "max_disp_um": 9.18,
                         "elapsed_ms": 0.67, "parse_status": "ok"},
        "write": {"elapsed_ms": 0.26, "total_runtime_ms": 3.69,
                  "parse_status": "ok"}
      },
      "warnings": ["lef: skipped 27 statements (…)"],
      "first_error": null,
      "out_def": {"present": true,
                  "path": "runs/placement-probe/probe/gcd.ours.def",
                  "bytes": 79351, "sha256": "<sha256>"}
    }
  },

  "validation": {
    "check_placement": {
      "ran": true,
      "command": "openroad -no_init -no_splash <validate/check_hpwl.tcl>",
      "tcl_path": "runs/placement-probe/validate/check_hpwl.tcl",
      "exit_code": 0,
      "runtime_s": 1.4,
      "log_path": "runs/placement-probe/validate/openroad_check.log",
      "violations": 0,
      "violations_parsed": true,
      "failure_lines": 0,
      "parse_status": "ok"
    },
    "detailed_placement": {
      "ran": true,
      "command": "openroad -no_init -no_splash <validate/dpl_validate.tcl>",
      "tcl_path": "runs/placement-probe/validate/dpl_validate.tcl",
      "exit_code": 0,
      "runtime_s": 1.3,
      "log_path": "runs/placement-probe/validate/openroad_dpl.log",
      "total_displacement_um": 0.0,
      "average_displacement_um": 0.0,
      "max_displacement_um": 0.0,
      "original_hpwl_um": 6668.8,
      "legalized_hpwl_um": 6668.8,
      "delta_hpwl_percent": 0.0,
      "moved": false,
      "dpl_accepted": true,
      "parse_status": "ok",
      "note": "post-validation mutated placement is not the grus-eda output"
    },
    "hpwl_ours": {
      "json_path": "runs/placement-probe/validate/hpwl_ours.json",
      "hpwl_dbu": 13337635,
      "signal_nets": 291, "special_nets": 2,
      "connected_net_pins": 970,
      "parse_status": "ok"
    },
    "container_reexec": {"exit_code": 0, "runtime_s": 4.1,
                         "log_path": "runs/placement-probe/validate/container_reexec.log"}
  },

  "hpwl_comparison": {
    "possible": true,
    "blocker": null,
    "ours_hpwl_dbu": 13337635,
    "ref_hpwl_dbu": 13616047,
    "diff_dbu": -278412,
    "diff_percent": -2.0447,
    "abs_percent": 2.0447,
    "within_5pct": true,
    "measuring_stick": "E2 5% HPWL criterion — measuring stick only, not a support claim",
    "net_counts_match": true
  },

  "stdout_hpwl": {
    "parse_status": "ok",
    "reason": null,
    "grus_final_hpwl_dbu": 13337635,
    "openroad_recompute_hpwl_dbu": 13337635,
    "diff_dbu": 0,
    "match": true
  },

  "first_blocking_class": {
    "class": "none | environment_or_artifact_acquisition | canonicalization | reference_generation | grus_eda_load_parse | global_placement | legalization | def_write | openroad_legality_validation | comparison_impossibility",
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
    "congestion/global routing", "placement-RC STA", "SPEF",
    "routing/DRT", "DRC", "CTS", "power", "IR-drop",
    "multi-corner measurements", "picorv32 scaling",
    "production Rust / Cargo.toml / Cargo.lock changes",
    "multi-PDK abstraction", "PDK data or large artifacts committed",
    "gf180mcu/sg13g2/multi-PDK support claims",
    "OpenSTA (not required; GPL source never read)",
    "LibreLane final placed DEF as primary reference"
  ]
}
```

## Field rules

- `inputs.*.match` is true only when present bytes **and** sha256 equal
  the scoping census expectation; `decision` is `reused` only when all
  5 matched up front.
- `canonicalization.pre_counts`/`post_counts` keys are
  `<OPENROAD_MASTER_TYPE>|<PLACEMENT_STATUS>`; `marked_core` counts
  instances whose `getType eq "CORE"` were set `UNPLACED`.
- `grus_eda.probe.completed` = exit 0 AND `out_def.present` AND
  `metrics.legalization.final_hpwl_dbu` non-null AND the write-stage
  regex matched (`metrics.write.parse_status` is `"ok"` or `"partial"`).
  Zero exit alone never sets it.
- Unavailable metrics are `null` with the group's `parse_status` set
  to `"unavailable"`; a matched group whose numeric token sanitizes to
  null is `"partial"` (grus-eda prints no initial overflow, so
  `global_placement.initial_overflow` is expected `null` without making
  the group partial).
- `validation.check_placement.violations` is `null` when
  `violations_parsed=false`; `validation.detailed_placement.moved` is
  a finding, not a blocker.
- `hpwl_comparison.possible=false` requires `blocker` to name the
  missing/unparsable evidence; never imply agreement or disagreement.
- `stdout_hpwl.match` is exact integer equality; a small nonzero diff
  is recorded, not rounded away.

## `first_blocking_class` selection (deterministic pipeline order)

First blocker in this order wins; `class` names *what* blocked,
`side` names *whose* evidence is at fault:

1. `environment_or_artifact_acquisition` — artifacts `decision` is
   `mismatch`/env unavailable, docker/colima missing, container
   re-exec failure for `ref`/`validate`, PDK or pinned run inputs still
   missing after `probe.sh env`+`flow`, or `cargo build` failed /
   `grus-eda` binary absent. Side `ours`, stage `artifacts`/`probe_build`.
2. `canonicalization` — canonical OpenROAD exit nonzero, canonical DEF
   or `canonical_counts.json` missing/unparsable while inputs were
   present. Side `reference`, stage `canonicalization`.
3. `reference_generation` — `openroad_ref.exit != 0` or
   `ref/gcd.ref.def` absent. Side `reference`, stage `reference`.
4. `grus_eda_load_parse` — probe ran but exited nonzero before/at the
   `Loaded design` line, DEF/LEF parse failed, or `movable == 0`
   (cell-classification compatibility). Side `ours`, stage `probe`.
5. `global_placement` — exit nonzero after `Running global placement`
   but before a `Global placement:` result line. Side `ours`.
   (`did not converge` with later stages present is **not** a blocker;
   it is recorded telemetry.)
6. `legalization` — exit nonzero after the GP result but before the
   `Legalization:` line, or `legalize_placement` errored. Side `ours`.
7. `def_write` — exit nonzero after `Legalization:` but before
   `Wrote placed DEF`, or exit 0 with `out_def` absent. Side `ours`.
8. `openroad_legality_validation` — ours DEF absent/unreadable by
   OpenROAD, or `openroad_check`/`openroad_dpl` exited nonzero before
   producing parseable evidence. Side `ours`. **Not** triggered by
   parsed `violations > 0` or `moved == true` — those are Q3 findings.
9. `comparison_impossibility` — `hpwl_ours` or `hpwl_ref` missing/
   unparsable, or the reference DEF was never produced, so Q4 cannot
   be answered. Side by missing evidence (`ours`/`reference`).
10. `none` — all evidence present; `hpwl_comparison.possible` may be
    true or false only via rule 9, so reaching here means comparison
    was possible. Quality outcomes (HPWL gap >5%, violations, nonzero
    displacement, stdout HPWL mismatch) are findings under `none`, not
    blockers.

## What the census deliberately does NOT contain

- Full Tcl/DEF/log bodies, per-net geometry, OpenROAD iteration
  tables — all under `runs/placement-probe/` (gitignored).
- Any pass/fail verdict on grus-eda correctness — this is a
  compatibility/quality measurement for the next ticket.
- PDK content or design data beyond hashes/counts.

---

# Measured results — 2026-12-17

Machine: Apple M4 (macOS 27.2.0 arm64), docker route `native`
(Colima context), image `ghcr.io/librelane/librelane:3.0.16`
(unchanged from scoping/reader-probe). openroad
`dcf36133a369abc8f3c5e5738cd4d82e4903c0e0`, grus-eda 0.18.21 measured at
`2067f9f` (the census `environment.grus_eda.git_rev`). Harness: `bash
tests/designs/gf180mcu/placement_probe.sh all`. Full data:
`tests/designs/gf180mcu/placement_probe_census.json`; Tcl scripts,
canonical/reference/ours DEFs, OpenROAD logs, HPWL JSONs, and
`place.json` stay under gitignored
`tests/designs/gf180mcu/runs/placement-probe/`.

## Inputs — reused, all five matched

`artifacts.decision = reused`, `first_pass_all_match = true`: the
tt Liberty (20,122,761 B), cell LEF (671,072 B), nom TLEF
(33,043 B), `runs/probe/21-openroad-ioplacement/gcd.def`
(81,496 B, `4b8f4cbd…`), and `runs/probe/final/sdc/gcd.sdc`
(8,503 B, `c01130eb…`) all hash-match the committed scoping
census; no `probe.sh env`/`flow` rerun was needed.

## Q1 — canonicalization succeeded (sky130 step-3 method)

One container re-exec (0.884 s wall) ran three OpenROAD legs.
Canonicalization (`openroad_canonical`, exit 0, 0.105 s): read
TLEF+LEF+ioplacement DEF, marked every instance whose master
`getType eq "CORE"` `UNPLACED` — **255 of 416** — wrote
`canonical/gcd.floorplan.def` (77,071 B, sha256 `605e875f…`)
plus `canonical_counts.json`. Pre→post counts by
`<type>|<status>`: `CORE|PLACED` 255 → `CORE|UNPLACED` 255;
`CORE_WELLTAP|FIRM` 99 and `ENDCAP_PRE|FIRM` 62 unchanged — only
movable logic was unplaced, matching the sky130 transformation.
DEF census of the canonical file: `UNITS DISTANCE MICRONS 2000`,
`DIEAREA (0 0 273430 309270)` (136.7 × 154.6 µm), 31 ROW
statements all site `GF018hv5v_mcu_sc7` step 1120 dbu, 10 TRACKS
statements, 56 pins, 416 COMPONENTS, 291 signal nets + 2 special
nets (293 total). grus-eda later independently reports the same
shape: 416 cells / 255 movable / 291 nets / 31 rows.

## Q2 — grus-eda place completed end-to-end

`cargo build --release -p grus-eda` exit 0; one
`grus-eda place --tlef … --lef … --def canonical/gcd.floorplan.def
--out-def probe/gcd.ours.def --target-density 0.55` subprocess,
exit 0, **353 ms wall** (11.88 ms tool-reported total). stdout:

- load: `gcd`, 416 cells (255 movable), 291 nets, 31 rows — 10.17 ms
- global placement: **converged in 91 iters**, final_overflow
  0.0976, final_hpwl 6189.9 µm — 9.87 ms (108.4 µs/iter);
  no initial-overflow figure exists in the output (recorded null)
- legalization: pre_legal 12,379,733 → post_abacus 13,572,650 →
  final **13,337,635 dbu (6,668.8 µm)**, avg_disp 2.57 µm,
  max_disp 9.18 µm — 2.01 ms
- write: `probe/gcd.ours.def` 79,351 B, sha256 `9c289bd8…` —
  0.53 ms

stderr carries only `lef: skipped 27 statements` (VIARULE ×16,
BUSBITCHARS/DIVIDERCHAR/VERSION ×2 each, +5 singles) — the same
unmodeled tech-LEF constructs the reader probe recorded; `warnings`
holds the single excerpt, `first_error` null. `completed=true`
requires parsed legalization+write metrics, not just exit 0.

## Q3 — OpenROAD accepts the output: 0 violations, DPL no-op

Validate re-exec (0.457 s wall) ran two legs on
`probe/gcd.ours.def`:

- `check_hpwl.tcl` (exit 0, 0.111 s): `check_placement -verbose`
  inside CHECK_BEGIN/CHECK_END printed **nothing** →
  `violations=0`, `violations_parsed=true`. The zero is accepted only
  because the CHECK block is empty, exit is 0, and no ERROR/FATAL lines
  appear in the captured log.
- `dpl_validate.tcl` (exit 0, 0.107 s): separate process,
  `detailed_placement` then `DPL_END`, **no write_def** (the
  mutated placement is not the grus-eda output). Placement
  Analysis: total/average/max displacement **0.0 µm**, HPWL
  6668.8 → 6668.8 µm, delta 0.0 % — OpenROAD detailed placement
  accepts the grus-eda legalized placement without moving a single
  cell (`moved=false`, `dpl_accepted=true`).

## Q4 — HPWL within the 5% measuring stick; ours is lower

Both sides recomputed with the identical `getTermBBox` loop
(skip special nets; Σ(xMax−xMin)+(yMax−yMin) in integer DBU;
`generate_ref.sh` step-9 arithmetic):

| side | hpwl_dbu | µm | nets/pins |
|---|---|---|---|
| grus-eda ours | 13,337,635 | 6,668.82 | 291/2/970 |
| OpenROAD ref | 13,616,047 | 6,808.02 | 291/2/970 |

`hpwl_comparison`: diff **−278,412 dbu = −2.0447 %** (ours lower),
abs 2.0447 % ≤ 5 % → `within_5pct=true`, `net_counts_match=true`.
Cross-checks: OpenROAD's own DPL report says ref legalized HPWL
6808.0 µm and ours-original 6668.8 µm — both match the
independent recomputes to printed precision. `stdout_hpwl`:
grus-eda's stdout `final_hpwl_dbu` 13,337,635 equals the
OpenROAD recompute on its DEF **exactly** (`diff_dbu=0`,
`match=true`) — the printed HPWL is the legalized DEF's true
getTermBBox HPWL, not an internal estimate.

Reference leg (`openroad_ref`, exit 0, 0.358 s): read_liberty +
TLEF+LEF+canonical DEF+final SDC, `global_placement -density
0.55` (log confirms `Placement target density: 0.5500`) finished
at **iteration 363**, then `detailed_placement`: total
displacement 676.2 µm, avg 1.6 µm, max 7.0 µm, HPWL 6222.0 →
6808.0 µm (+9.0 %). `ref/gcd.ref.def` 81,621 B, sha256
`04772711…`. Note the comparison is ours-final-DEF vs
ref-final-DEF after each tool's own legalization — the same
quantity the E2 criterion measures.

`first_blocking_class: none` — every stage produced parseable
evidence. Quality outcomes recorded as findings, not blockers:
ours GP converged in 91 iters vs ref 363, final_overflow 0.0976,
HPWL −2.04 % vs ref, zero check_placement violations, zero DPL
movement. None of this is a gf180mcu support claim — single
design, single corner, measurement only.

## Not run

Per spec boundary and census `not_run`: congestion/global routing,
placement-RC STA, SPEF, routing/DRT, DRC, CTS, power, IR-drop,
multi-corner measurements, picorv32 scaling, production Rust /
Cargo.toml / Cargo.lock changes, multi-PDK abstraction, PDK data
or large artifacts committed, gf180mcu/sg13g2/multi-PDK support
claims, OpenSTA (GPL — not needed, source never read), and the
LibreLane final placed DEF as primary reference (the clean
OpenROAD rerun on the canonical DEF is the reference).
