# jpeg-guide-accuracy-probe — Implementation steps

Ordered for the implementer. Each step is independently
verifiable; commit only at the end (one probe = one logical
unit, per kurena convention the design docs stay committed and
the code lands in the implement phase).

## 1. `emit_guide_accuracy_probe.py` — skeleton + paths

- Module docstring (measurement-only framing, sibling style),
  `HERE`/`REPO_ROOT`/`GF180_DIR` sys.path bootstrap copying
  `emit_flow_probe.py`'s import block; import the same gf180
  helper modules (`emit_reader_probe`, `emit_placement_probe`,
  `emit_cts_probe`, `emit_cts_quality_probe`) for the pure
  functions listed in harness.md.
- Path constants: `DP = HERE/"runs"/"guide-accuracy-probe"`,
  `ART_DIR`, `DERIVED_DIR`, `UPSTREAM_DIR`, `SPEF_DIR`,
  `SURF_DIR`, `CMP_DIR`, `OUT_CENSUS =
  HERE/"guide_accuracy_probe_census.json"`, `IMAGE`,
  `PDK_HOST_ROOT`, PDK file paths (same `resolve_pdk` layout),
  `JPEG_SDC`, `PICORV32_CTS_SDC`, both source census paths,
  `GRUS` binary resolution (`GRUS_EDA_BIN` env →
  `target/release/grus-eda`).
- `main()` argparse subcommands: `artifacts`, `guide-spef`,
  `surfaces-meta` (internal — emits the surface manifest the
  shell consumes), `compare`, `census`. All `main()`-guarded,
  import side-effect free.

## 2. Emitter — committed inputs + derived SDC

- `input_specs()` for committed files (upstream.md table) with
  oracle resolution: jpeg.sdc sha vs flow census
  `inputs.files[key=jpeg.sdc]`; picorv32.cts.sdc sha vs ablation
  census `inputs.files[key=picorv32.cts.sdc]`; census JSONs
  presence+parse; reference JSONs presence; PDK stamped.
- `_derive_cts_sdc()` — re-implement the flow probe recipe
  (`jpeg.sdc` + `set_propagated_clock [get_clocks core_clk]\n`,
  idempotent if the line already exists); `measure`/`verdict`
  for the derived file vs `inputs.derived.sha256`.
- `cmd_artifacts` part 1 → writes `artifacts/artifacts.json`
  with `verdict`, `generated_at`, per-input records.

## 3. Emitter — upstream manifest + resolution

- `UPSTREAM_MANIFEST`: per design, list of
  `{staged_rel, upstream_rel, census_json_path, sha_field}`
  exactly per upstream.md tables. JSON paths resolved by a
  tiny `dig(census, "a.b.c")` helper.
- `candidate_roots()`: `$GUIDE_ACCURACY_UPSTREAM_ROOT` first,
  then `git worktree list --porcelain` paths (host-side
  subprocess, no timeout), dedup, self included.
- `resolve_upstream()`: per design score every candidate root —
  presence of all manifest files, then sha256 of each present
  file vs the census oracle (hash only roots that have the
  complete set present; short-circuit on first mismatch).
  First fully-matching root wins; copy its files via
  `shutil.copyfile` into `upstream/<design>/…`; re-hash staged
  copies; record `{source_root, source_worktree, files:
  [{staged, upstream, bytes, sha256_expected, sha256_source,
  sha256_staged, match}], rejected_roots: […]}` per upstream.md
  verdict rules.
- Merge into `artifacts.json` → final verdict
  (`missing`/`mismatch`/`ok`); nonzero exit on non-ok.
- **Verify step**: run `python3 emit_guide_accuracy_probe.py
  artifacts` on this host — expect `verdict: ok` with both
  source roots resolved (jpeg-flow-probe, pico-flow-ablation-
  probe worktrees). This is the spec's survival check made
  real.

## 4. `guide_accuracy_probe.sh` — phases + re-exec

- Copy `flow_probe.sh`'s skeleton: `SCRIPT_DIR`/`REPO_ROOT`/
  `CONTAINER_IMAGE`/`PDK_HOST_ROOT`/`DP` constants, the
  container re-exec guard for `surfaces` only (docker →
  colima/mise fallback, same mounts/env/workdir), `run_openroad`,
  `write_tcl`, `artifacts_verdict`, `skip_unless_artifacts_ok`,
  per-phase invalidators.
- Phase dispatch: `artifacts` → `emit artifacts`; `guide-spef`
  → emit guard + cargo build + sta runs (or delegate the whole
  phase to `emit guide-spef` — prefer delegating: the emitter
  owns subprocess records; the shell just guards verdict +
  calls it); `surfaces` → container body generates Tcls via
  `write_tcl` + runs `run_openroad` per manifest entry emitted
  by `emit surfaces-meta`; `compare`/`census` → emit subcommands.
- `all` chains the phases in order.

## 5. Emitter — `guide-spef` host runner

- Guard: artifacts verdict `ok`.
- `cargo build --release -p grus-eda` (cwd `REPO_ROOT`, capture
  log, no timeout).
- For `jpeg.ours` and `picorv32.guide_iso`:
  `grus-eda sta --lib <LIB> --tlef <TLEF> --lef <LEF>
  --def <upstream legalized DEF> --sdc <design SDC>
  --parasitics guide --guide <upstream guide>
  --spef-out runs/guide-accuracy-probe/spef/<name>.spef`
  — argv/exit/runtime_s/log + spef `{bytes, sha256}` recorded
  to `guide-spef/guide_spef.json`.
- Parse grus stdout for the skipped-cells/arcs summary into
  `skipped_summary` (warning evidence — a partial STA is still
  a measurement, recorded).
- **Verify step**: run the phase; expect two SPEFs, nonzero
  sizes, exit 0. jpeg is unmeasured at this scale — a failure
  here is a legitimate `guide_spef` blocking class, recorded
  not fixed.

## 6. Surface Tcl generation + `surfaces` container phase

- `emit surfaces-meta` prints the 8-leg manifest (design,
  chain, stage, DEF/SDC/guide/SPEF/RCX container paths,
  out_dir) as JSON → `surfaces/manifest.json`, generated
  **host-side before the container re-exec** (keeps the
  container body python-free).
- `write_surface_tcl()` in the shell: one heredoc template,
  `SURFACE-BEFORE/TIME` markers, `set_propagated_clock` at end
  of `read_inputs`, the three mode blocks, metrics block
  (flow-probe verbatim, unqualified keys, `"w"` scalars),
  endpoint dump proc → `endpoints.tsv`.
- Container phase: for each manifest row → `write_tcl` →
  `run_openroad <surfdir> openroad_surface <tcl>`; missing
  upstream inputs → `skipped.txt`.
- **Verify step**: run `guide_accuracy_probe.sh surfaces`
  (container re-exec); expect 8 `openroad_surface.exit == 0`
  and populated `endpoints.tsv`/`analysis_scalars.tcl`. Spot-
  check `surfaces/jpeg/ours/routed/` scalars vs
  `flow_probe_census.json analysis.ours.routed_surface.wns_tns`
  (wns_setup −421.545378, tns −972011.736145) — should match
  to ~1e-6.

## 7. Emitter — parsers + `compare`

- `parse_surface_log` (SURFACE markers/times, ENDPOINTS_*
  counts, MISSING_MIN, DEF/SPEF parse ERRORs),
  `parse_endpoints_tsv`, reuse `parse_scalars`.
- `tcl_identical_modulo_paths`: within each parasitic mode,
  diff that mode's `surface.tcl` files blanking `/work/` lines
  → three bools (`guide_ours_spef`, `guide_ref`, `routed`) +
  per-leg sha256s.
- Pairing + distributions per census.md (signed/abs stats,
  linear-interpolation percentiles, worst records, WNS/TNS
  deltas, cross-prediction matrix, routed_recheck vs source
  censuses, guide_overlap_context quotes).
- `cmd_compare` → `compare/comparison.json`.

## 8. Emitter — `census`

- Project comparison.json → committed census schema (census.md);
  size-guard the cross-prediction detail (max_slack_ns only).
- `first_blocking_class` ordered first-match.
- **Verify step**: `emit census` → inspect
  `guide_accuracy_probe_census.json` (< 1 MB, all required
  acceptance fields present).

## 9. Docs/results + README

- `docs/results/<YYYY-MM>.md` dated entry: what ran (all 5
  phases, real numbers), per-design headline error
  distributions, divergent/unexpected values verbatim with
  root-cause notes, runtimes.
- `docs/results.md` index line.
- `tests/designs/README.md` jpeg section: the two scripts +
  census + hash-pin prerequisites, matching sibling entry
  style.

## 10. Final verification before commit

- `bash -n` the shell script; `python3 -m py_compile` the
  emitter; run `all` end-to-end once if not already done;
  confirm `git status` shows only the spec `## Files` paths
  plus design docs; confirm no `crates/`/`Cargo.*`/existing
  probe files touched; census JSON valid + < 1 MB.
