# pico-placement-probe — implementation steps

Ordered so each step is independently verifiable. Design references:
overview.md (premises/questions), chains.md (stages/Tcl),
analysis.md (aggregations), census.md (schemas), harness.md (mechanics).

## Step 1 — `emit_placement_probe.py` skeleton + `artifacts`

- Module docstring, `HERE`/`sys.path` insert, `import
  emit_flow_integration_probe as efi`, path constants, pin table
  (`input_specs`), `content_check`, `cmd_artifacts` →
  `artifacts/artifacts.json` with `{verdict, generated_at, files[]}`.
- Reuse `efi` helpers for stamping/hashing; `PINNED_SDC_SHA256`
  constant for `picorv32.sdc`.
- **Verify:** `python3 emit_placement_probe.py artifacts` → verdict
  `ok` on this machine (all inputs present in the worktree —
  `picorv32.placed.def`/`floorplan.def`/`cts.def` are gitignored but
  seeded; confirm presence first, `ls` the four DEFs). Deliberately
  corrupt-check: temporarily point one spec at a wrong expected hash
  in a scratch copy? — cheaper: unit-check `content_check` returns
  `match:false` for a fabricated spec in a python REPL; do NOT modify
  committed files.

## Step 2 — `placement_probe.sh` skeleton + `place` phase

- Header comment (chain description, phases, usage), constants,
  invalidation functions, container re-exec block (4 container
  phases), shared helpers (`run_openroad`, `write_tcl`,
  `resolve_pdk`, `artifacts_verdict`, `skip_unless_artifacts_ok`),
  `phase_artifacts`, `phase_place` (cargo build + `emit place`),
  dispatch `case`.
- `emit place` in the emitter: `_run_place`-equivalent with
  `PLACE_DIR`-bound paths, `efi.parse_place_metrics`, sibling
  `completed` condition.
- **Verify:** `bash placement_probe.sh artifacts && bash
  placement_probe.sh place` → `place/place.json` `completed:true`,
  `picorv32.place.def` present, `legalization.final_hpwl_dbu` =
  211,641,849 iff deterministic (compare vs committed
  `hpwl.ours.stage_reported`). Requires `cargo build --release -p
  grus-eda` to succeed — it is a host phase, no container needed.
  If the build is slow, run once and reuse `GRUS_BIN`.

## Step 3 — `cts-p` phase + `write_cts_p_tcl` + `parse_cts_p`

- Shell: `phase_cts_p` (container body): mkdir, invalidate, pdk
  resolve, artifacts gate, missing-input check
  (`picorv32.place.def` staged copy, `picorv32.sdc`, PDK trio),
  `cp` stage, `openroad -version`, write Tcl, `run_openroad
  openroad_cts`.
- Tcl writer: `generate_cts_ref.sh` step-A body verbatim modulo
  `@CTS_DEF@`/`@SDC@`/output tokens + `CTS-BEFORE`/`CTS-TIME`
  markers around the 7 stages.
- Emitter `parse_cts_p`: port the step-B regexes (root buffer,
  clock binding, buf_list, wire_unit, report_cts counts, master
  tables, skew tables, path depth, avg sink WL, dummy count,
  census cross-checks) reading `cts-p/` paths; produce the
  `picorv32.cts.reference.json` field set + `tritoncts_acceptance` +
  `cts_comparison` vs committed `picorv32.cts.reference.json`.
- **Verify:** `bash placement_probe.sh cts-p` (re-execs into the
  container) → `picorv32.cts.p.def` exists; `parse_cts_p` (via a
  `compare`-less debug call or after step 6) yields `accepted:true`.
  **Acceptance-critical:** inspect `openroad_cts.log` — if
  `clock_tree_synthesis` errors on the grus DEF, that IS the Q1
  answer; the census must record `accepted:false` +
  `first_blocking_class: tritoncts_cts` + verbatim evidence, and
  downstream phases must skip cleanly.

## Step 4 — `route-p` phase + `write_route_p_tcl`

- Shell: `phase_route_p` mirroring `phase_chain_refval` (staged copy
  of `cts-p/picorv32.cts.p.def`, missing-input gate, version stamp).
- Tcl: copy `write_chain_refval_tcl`'s heredoc with tokens
  `CTS_DEF=<route-p staged>`, `SDC=picorv32.cts.sdc`, outputs
  `picorv32.{legalized,p.guide,drt.p.def,drt.p.drc.rpt,
  antenna.p.rpt}`.
- Emitter `parse_routing_leg_p` + `parse_grt_log`: adapt
  `efa.parse_routing_leg` to the single-leg `ROUTING_LEGS` table
  (leg `p`, dp_markers on, guide role `produced`); add the GRT
  INFO-level census + GRT-0101 table parse on the GR window.
- **Verify:** `bash placement_probe.sh route-p` → `picorv32.drt.p.def`
  + guide + reports exist; leg record `ran:true`, `wirelength_um`
  parsed, `dp_markers` present, `phases_completed` covers
  detailed_placement→write_def. **Tcl-identity check:** generate
  `route_p.tcl` and diff its command stream against the sibling's
  `write_chain_refval_tcl` output (mask `@...@`-resolved paths) —
  commands must be identical.

## Step 5 — `quality` phase + `write_quality_tcl` + leg parser

- Shell: `phase_quality` — container body; per-leg staging
  (`ours` ← `place/picorv32.place.def`, `ref` ← committed
  `picorv32.placed.def`), per-leg `skipped.txt` on missing input,
  one `run_openroad openroad_quality` per leg.
- Tcl `write_quality_tcl`: sketch in chains.md — clk_pin set,
  nets.tsv, insts.tsv, quality_scalars.tcl (core bbox via
  `[$row getBBox]` catch-ladder, die area, counts, totals).
- Emitter `parse_quality_leg` + `aggregate_per_net_hpwl` +
  `aggregate_bin_density` (32×32 overlap-weighted grid, inst-union
  fallback) + integrity cross-checks vs committed HPWL values.
- **Verify:** `bash placement_probe.sh quality` → both legs produce
  nets.tsv/insts.tsv; ref-leg total == 202,260,808 dbu; ours-leg
  total == 211,641,849 dbu iff place reproduced; `signal_nets` ==
  6,811 both; `insts_skipped` == 0; `core_bbox_basis` recorded.
  If `dbRow::getBBox` doesn't exist in this odb, the catch-ladder
  yields `core_bbox_basis: inst_union` — acceptable, recorded.

## Step 6 — `analyze` phase (leg `p`)

- Shell `phase_analyze` + `write_analysis_tcls` copied verbatim from
  the sibling (single leg dir `analyze/p`).
- Emitter `build_analysis_leg_p` (adapted `efa.build_analysis_leg`).
- **Verify:** `bash placement_probe.sh analyze` →
  `analysis_scalars.tcl` has both `_placement` and `_routed` keys;
  `build_analysis_leg_p` parses all 15 metrics/surface; skew_shift
  computed. **Tcl-identity check:** `analyze_a.tcl`/`analyze_b.tcl`
  must be byte-identical to the sibling's modulo the `@DEF@` path.

## Step 7 — `compare` + Part-2 aggregations + baseline arithmetic

- Emitter `cmd_compare`: assemble `comparison.json` — chains records,
  routing.p, displacement.p, analysis.p, quality aggregations,
  `comparison.metrics` (p vs refval_committed + main_effect +
  residual + interaction + caveat), `place_reproducibility`,
  `tritoncts_acceptance`, `cts_comparison`, `congestion_reference`,
  runtimes, `first_blocking_class`/`blocking_leg`/`blocking_evidence`,
  `warnings`, `not_run`, `driving_baseline`.
- **Verify:** `bash placement_probe.sh compare` →
  `compare/comparison.json` parses; spot-check: wirelength
  `placement_main_effect` = `p.wirelength_um − 325,997.28` (committed
  chain-refval value from the ablation census — confirm the exact
  committed number at implementation time); interaction =
  `23,631.31 − main_effect` for wirelength; null-propagation correct
  on any missing leg.

## Step 8 — `census` + committed JSON

- Emitter `cmd_census`: project comparison.json →
  `placement_probe_census.json` per census.md (compact, < 1 MB,
  bins arrays + worst_nets + distribution kept, logs/Tcl excluded).
- **Verify:** JSON valid; `jq`/`python -m json.tool` clean; size
  check; every acceptance-required field present (checklist below);
  `first_blocking_class` consistent with stage records.

## Step 9 — docs

- `docs/results/2026-12.md` (current month shard): measurement entry —
  date, design, chain-P results vs committed baselines, Part-2
  findings, Q1–Q7 answers, runtimes, failures/divergence if any.
- `docs/results.md` index line; `docs/benchmarks.md` runtime rows if
  consistent with sibling entries; `tests/designs/README.md`
  picorv32 paragraph (probe list + one-line description).
- **Verify:** shard renders, index count consistent, README paragraph
  matches sibling style.

## Step 10 — self-review against acceptance.md

- [ ] `placement_probe.sh` + `emit_placement_probe.py` implement
  chain-P + Part-2 in the pinned container; sha256 verification of
  every committed input with hard failure — check `input_specs`
  covers all 13 rows of census.md's table and `cmd_artifacts` fails
  hard.
- [ ] TritonCTS acceptance answered explicitly with evidence —
  `tritoncts_acceptance` populated on both outcomes; blocking class
  `tritoncts_cts` on failure.
- [ ] Census contains: per-stage completion, runtimes, wirelength,
  DRC/antenna, skew/latency, WNS/TNS; placement main effect per
  metric vs committed chain-refval (provenance); interaction
  arithmetic + additivity caveat; Part-2 HPWL distribution +
  bin-density comparisons.
- [ ] `detailed_placement` displacement census on chain-P post-CTS —
  `displacement.p` parsed from DP_BEGIN/DP_END.
- [ ] No production changes; siblings unmodified — `git status` shows
  only the new files + docs; `git diff` on sibling files empty.
- [ ] Monthly shard records the measurement incl. failures.

## Self-review checklist (before commit)

- Tcl identity: `route_p.tcl` ≡ `chain_refval.tcl` modulo paths;
  `analyze_{a,b}.tcl` ≡ sibling legs modulo `@DEF@`; `cts_p.tcl` ≡
  `generate_cts_ref.sh` step A modulo paths/SDC/markers.
- SDC correctness: cts-p reads `picorv32.sdc` (NOT `picorv32.cts.sdc`);
  route-p/analyze/quality read the right files per chains.md.
- Marker grammar: `== 0` not `![]`; one physical line per Tcl command;
  no `\`-continuations inside heredocs.
- No baseline re-runs: census arithmetic reads only committed census
  JSONs; `runs/` of sibling probes never touched.
- `not_run`/`warnings`/`driving_baseline` populated; census < 1 MB.
- Docs updated in the same commit set; commit message lists what was
  measured vs untested.
