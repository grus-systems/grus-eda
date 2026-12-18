# Steps — implementation order

## 1. Emitter skeleton + artifacts phase

`emit_flow_integration_probe.py`:

- Path constants + `input_specs()`/`expected_for()`
  for the 7 pinned inputs (harness.md oracle map).
- `cmd_artifacts` adapted from
  `emit_cts_quality_probe.cmd_artifacts` — same
  records, same `--post-regen` + exit-passthrough
  args, same cascade subprocess list
  (`placement_probe.sh artifacts` →
  `placement_probe.sh ref` → `cts_probe.sh ref`).
- `environment`/`pdk` stamps incl. the unpinned
  `openrcx_rules` file.
- `artifacts` emits `artifacts.json` only.

`flow_integration_probe.sh`: header, phase dispatch,
`artifacts` phase with the invalidation set +
cascade invocation + `container_reexec`-style
capture helpers factored for reuse by the three
container phases.

Verify: `bash flow_integration_probe.sh artifacts`
→ `artifacts.json` written; on this worktree expect
`regenerated` (runs/placement-probe + runs/cts-probe
absent) — the designed cascade; Colima may be needed
for the upstream container phases
(`mise exec docker-cli@latest colima@latest lima@latest
-- colima start --memory 12 --cpu 8`).

## 2. `chain` subcommand + `chain-ours` phase

- `cmd_chain`: cargo build capture, then the three
  guarded subprocess stages per `chain.md` (place →
  cts → route), each writing its `<stage>.json` +
  logs; upstream-not-completed short-circuit records.
- Stage record shapes: place/cts reuse the quality
  probe's ours-leg parsers (`parse_place_metrics`,
  `parse_cts_stdout`, `parse_load_phases`,
  `parse_report_json`, `cts_first_error`,
  `_classify_grus_failure`-equivalent); route reuses
  `congestion.parse_congestion_stdout` +
  `probe_completed("route")`.
- `chains.ours` projection + `composition_hashes`.

Verify: `bash flow_integration_probe.sh chain-ours`
→ three records; inspect whether place→cts→route
completes on grus-eda's own outputs (Q1/Q2 — likely
the first real composition data point; record, don't
fix).

## 3. Container phases — `route-ours` + `chain-ref`

- Tcl writers (`write_route_ours_tcl`,
  `write_chain_ref_tcl`) per `routing.md`; staging
  `cp` + `matches_source` recording; `skipped.txt`
  paths.
- Host re-exec guard + `container_reexec.*` +
  failure-shaped `openroad_drt.*` captures (copy the
  drt_probe.sh guard verbatim, one per phase).
- Variant parser: adapt `emit_drt_probe.
  parse_variant` for this probe's paths/names +
  staged-input stamp; `parse_log` with
  `delegated`/`baseline` variants respectively.
- Guide outputs: `parse_guide_file` on both guides +
  `no_cts_committed` block.

Verify: `bash flow_integration_probe.sh route-ours`
then `chain-ref` → `openroad_drt.log` shows the full
DRT marker surface; routed DEFs + DRC/antenna
reports present (or `skipped.txt`/failure records —
either is data).

## 4. `analyze` phase

- `write_analysis_tcl` per `analysis.md` — tokens
  `LIB TLEF LEF DEF SDC RCX_RULES`; dual parasitic
  surfaces; `ANALYZE_STAGES` marker list; per-surface
  scalar suffixes; caught `check_placement`;
  `cd $out_dir` for totCap hygiene.
- Leg staging (`analyze/{ours,ref}/gcd.routed.def`)
  + `skipped.txt`.
- Leg parser: adapt `emit_cts_quality_probe.
  build_analysis_leg` — stages, scalars (both
  surfaces), positional skew tables, check_placement
  block, staged_def, reexec capture, warnings.
- `tcl_identical_modulo_def_path` assertion.

Verify: `bash flow_integration_probe.sh analyze` →
both legs' `analysis_scalars.tcl` +
`analysis_census.txt` + `gcd.routed.spef` present;
`openroad_analysis.log` shows all 7 ANALYZE-TIME
markers (or the recorded failure point).

## 5. `compare` + `census` + classifier

- `build_comparison` → `compare/comparison.json`:
  chains/routing/guides/analysis/metrics/
  skew_shift/completion_matrix projections.
- `first_blocking_class` ordered classifier per
  `comparison.md` (13 steps, first-hit, blocking_leg
  + verbatim evidence).
- `cmd_census` → committed census per `census.md`;
  consistency self-check (`none` ⇒ all cells
  completed).

Verify: `bash flow_integration_probe.sh compare`
then `census` → `comparison.json` + committed
`flow_integration_probe_census.json` written;
spot-check null-with-reason fields against the
actual run dir.

## 6. Real run + census.md appendix

- `bash flow_integration_probe.sh all` end-to-end
  (Colima up; expect the artifacts cascade on first
  pass in this worktree).
- Verify every capture claimed in the census exists
  under `runs/flow-integration-probe/`; re-run any
  phase whose captures look stale (invalidation
  sets handle it).
- Fill `census.md`'s measured-results appendix:
  completion matrix, blocking class + evidence,
  both surfaces' metrics, skew shift vs quality
  committed values, guide/DRT/via censuses, all
  nulls-with-reasons, and an explicit ran-vs-
  untested statement (AGENTS.md §2).

## 7. Docs updates (spec `## Files`)

- `docs/results/<implement-date>.md` — one dated
  entry in the established format: date, design,
  reference-tool values, our values, differences,
  runtime; **failed/divergent legs logged with root
  cause** (they are the deliverable).
- `docs/results.md` — one index line under the
  dated-entries list.
- `tests/designs/README.md` — gf180mcuD section:
  add the two scripts + census to the committed
  list, the `flow_integration_probe.sh all`
  regeneration command, and the scope sentence
  (maximal-chain composition probe; measurement
  only).

## 8. Verify lanes + commit

- `cargo test --workspace --profile verify` +
  clippy `-D warnings` (spec `## Verify` lanes) —
  this ticket adds no Rust, so these guard against
  accidental drift only.
- `git status` review: commit **explicit paths
  only** — the 6 spec `## Files` + the design docs.
  `runs/` is gitignored; nothing under it is
  staged. Never `git add -A`.
- Commit message: `test:`/`docs:`-style per repo
  convention, English, bullets of what+why, agent
  trailer.

## Untouched (spec non-goals — verify before commit)

No changes under `crates/`, `Cargo.toml`,
`Cargo.lock`; no edits to any existing
`*_probe.sh`/`emit_*_probe.py`/`*_census.json`;
no `runs/probe/` input mutation; no upstream
`census` subcommand invocations; no committed
DEFs/SPEFs/reports beyond the census JSON.
