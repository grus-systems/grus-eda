# pico-placement-probe — harness

## Files created

| Path | Role |
|------|------|
| `tests/designs/picorv32/placement_probe.sh` | phase driver, Tcl writers, container re-exec, invalidation |
| `tests/designs/picorv32/emit_placement_probe.py` | `artifacts` / `place` / `compare` / `census` subcommands; all parsing + aggregation + census emission |
| `tests/designs/picorv32/placement_probe_census.json` | committed census (emitted, never hand-edited) |
| `tests/designs/picorv32/runs/placement-probe/` | gitignored working record |

Nothing else in `tests/` is created or modified; sibling emitters,
shell probes, and censuses are imported/read-only.

## Path constants (emitter)

```
HERE = Path(__file__).resolve().parent          # tests/designs/picorv32
DP   = HERE / "runs" / "placement-probe"
ART_DIR   = DP / "artifacts"
PLACE_DIR = DP / "place"          # host stage dir = stage record dir
CTS_DIR   = DP / "cts-p"
ROUTE_DIR = DP / "route-p"
QUAL_DIR  = DP / "quality"
QUAL_LEGS = {"ours": QUAL_DIR/"ours", "ref": QUAL_DIR/"ref"}
AN_DIR    = DP / "analyze";  AN_P_DIR = AN_DIR / "p"
CMP_DIR   = DP / "compare"
OUT_CENSUS    = HERE / "placement_probe_census.json"
ABLATION_CENSUS = HERE / "flow_ablation_probe_census.json"
```

Committed-file constants reuse `efi.*` (`CTS_SDC`, `FLOORPLAN_DEF`,
`PLACED_DEF`, `CTS_DEF_COMMITTED`, `REF_JSON`, `CTS_REF_JSON`,
`SIBLING_CENSUS` = integration census, `LIB/LEF/TLEF/RCX_RULES`,
`IMAGE`, `PDK_HOST_ROOT`, `GRUS`, `PROBE_TIMEOUT_S`,
`TARGET_DENSITY`) plus one new constant:

```
SDC = HERE / "picorv32.sdc"          # pre-CTS constraint set
PINNED_SDC_SHA256 = "9aec84e01c4fecbfa1587e4f0feb496346a116cdc20ffcfbd2862343f4f8a6a1"
```

`picorv32.sdc` is consumed by cts-p and both quality legs but appears
in **no** committed census `inputs.files[]` — the sha256 oracle is an
authoring-time pin recorded in the emitter with
`oracle_source: "authoring-time pin; picorv32.sdc is git-tracked —
regenerate/verify via git"`. This is the only hand-pinned hash; every
other oracle resolves from a committed census.

## Emit subcommands

```
emit_placement_probe.py artifacts   # pin + verify -> artifacts/artifacts.json
emit_placement_probe.py place       # cargo-build-gated grus-eda place stage
emit_placement_probe.py compare|comparison   # parse all captures
emit_placement_probe.py census      # emit placement_probe_census.json
```

Container phases (`cts-p`, `route-p`, `quality`, `analyze`) never call
the emitter — they are pure bash + openroad, same as the sibling
routing legs. `place` is the only host grus-eda stage.

## Phases (shell dispatch)

```
all → artifacts → place → cts-p → route-p → quality → analyze →
      compare → census
```

Each phase individually runnable:
`artifacts|place|cts-p|route-p|quality|analyze|compare|comparison|census`.
`all` invalidates everything first, then runs each phase via
`bash placement_probe.sh <phase>` so a phase failure does not abort
the rest (failure-shaped captures let `compare`/`census` classify).

## Container re-exec

Identical discipline to `flow_ablation_probe.sh`: on the host, the
four container phases re-exec just that phase inside
`ghcr.io/librelane/librelane:3.0.16` via docker-or-colima fallback
(`PROBE_DOCKER_ROUTE`, `PROBE_HOST_UNAME`, `PROBE_REPO_ROOT_HOST`,
`PROBE_MACHINE` env); `container_reexec.{exit,runtime_s,log}` land in
the phase dir. Inside the container (`/.dockerenv` or nix openroad
present) the phase body runs directly. Failure-shaped captures
(`openroad_*.log/.command/.exit/.runtime_s`) are written on re-exec
failure so the census classifies this attempt — never stale outputs.

`resolve_pdk`, `run_openroad`, `write_tcl`, `artifacts_verdict`,
`skip_unless_artifacts_ok` are copied verbatim (they are shell
helpers, not importable).

## Invalidation sets

```
invalidate_artifacts()  -> rm -rf place cts-p route-p quality analyze compare
invalidate_place()      -> place/* (keep container_reexec.* n/a — host),
                           cts-p route-p quality/ours analyze compare
invalidate_cts_p()      -> cts-p/* (keep container_reexec.*),
                           route-p analyze compare        (quality unaffected:
                           it consumes place.def directly)
invalidate_route_p()    -> route-p/* (keep container_reexec.*), analyze compare
invalidate_quality()    -> quality/* (keep container_reexec.*), compare
invalidate_analyze()    -> analyze/* (keep container_reexec.*), compare
invalidate_compare()    -> compare/*
invalidate_all_outputs()-> rm -rf runs/placement-probe
```

`container_reexec.*` is excluded from every container-side find-delete
(the host docker run writes it through the bind mount) — the sibling's
exact rule.

## Emitter reuse map

Imported via `import emit_flow_integration_probe as efi` (which itself
imports the gf180 `emit_*_probe` modules — `efi.drt`, `efi.cts`,
`efi.congestion`, `efi.placement`, `efi.quality` reachable):

**Reused verbatim (pure/path-parameterized):**
`rel_design`, `logical_path`, `container_path` (via `efi.placement`),
`sha256_file`, `read_text`, `inum`, `cap_exit`, `reexec_block`,
`_input_stamp`, `_input_stamp_public`, `_output_stamp`,
`_not_ran_stage`, `_stage_rec`, `_run_grus`, `logical_argv`,
`probe_warnings`, `first_error_with_stream`, `parse_place_metrics`,
`parse_load_phases`, `cts_first_error`, `_classify_grus_failure`-style
helpers as needed, `METRIC_KEYS`, `ANALYZE_STAGES`, `_surface_value`,
`_wns_field`, path constants listed above.

**Reimplemented locally (path/leg-table-bound, sibling pattern):**
`input_specs`/`content_check`/`cmd_artifacts` (new pin table),
`_run_place`-equivalent `cmd_place` (new dirs), `parse_cts_p`
(step-B regexes re-targeted), `parse_routing_leg_p`,
`build_analysis_leg_p`, `parse_quality_leg`,
`aggregate_per_net_hpwl`, `aggregate_bin_density`, `parse_grt_log`,
`build_surface_metrics_p` (single-leg vs committed baseline),
`build_place_reproducibility`, `build_tritoncts_acceptance`,
`first_blocking_class` ordering, `cmd_compare`, `cmd_census`.

**Never modified:** `emit_flow_integration_probe.py`,
`emit_flow_ablation_probe.py`, gf180 `emit_*_probe.py`, all `.sh`
probes, all committed censuses/reference JSONs.

## Environment pins (recorded in `environment`)

- image `ghcr.io/librelane/librelane:3.0.16`
- openroad version captured per container phase
  (`openroad.version.txt`)
- grus-eda: `cargo build --release -p grus-eda`, `GRUS_BIN` env
  fallback (`efi.GRUS` resolution), version from `grus-eda --version`
  or build record
- python `platform` string; PDK path stamps only (never committed)

## `## Files`

- `tests/designs/picorv32/placement_probe.sh`
- `tests/designs/picorv32/emit_placement_probe.py`
- `tests/designs/picorv32/placement_probe_census.json`
- `tests/designs/picorv32/runs/placement-probe/` (gitignored)
- `kurena/tasks/pico-placement-probe/design/` (these documents)
