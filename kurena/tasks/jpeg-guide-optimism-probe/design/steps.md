# jpeg-guide-optimism-probe — Implementation steps

Ordered for the implementer. Each step is independently
verifiable; the probe lands as one logical unit (script +
emitter + committed census + docs/results entry + README
lines), per kurena convention.

## 1. `emit_guide_optimism_probe.py` — skeleton + paths

- Module docstring (measurement-only framing, sibling style),
  `HERE`/`REPO_ROOT`/`GF180_DIR` sys.path bootstrap copying
  `emit_flow_probe.py`'s import block; import gf180 helpers
  (`emit_reader_probe`: `iso_now`, `sha256_file`, `read_json`,
  `read_text`, `logical_path`; `emit_congestion_probe`:
  `parse_guide_file`, `unescape_guide_name`; `emit_drt_probe`:
  `nets_entries`, `def_units`, `PATH_KEYWORDS`, `_def_fail`) and
  `emit_flow_probe` itself for `def_metrics_sky130` (the DEF
  totals cross-check — import is side-effect free, its path
  constants bind to this same `tests/designs/jpeg` dir).
- Path constants: `DP = HERE/"runs"/"guide-optimism-probe"`,
  `ART_DIR`, `UPSTREAM_DIR`, `EXTRACT_DIR`, `CMP_DIR`,
  `OUT_CENSUS = HERE/"guide_optimism_probe_census.json"`,
  `JPEG_FLOW_CENSUS`, `JPEG_ACCURACY_CENSUS`, PDK TLEF path
  (same `resolve_pdk` layout as siblings — locate
  `sky130_fd_sc_hd__nom.tlef`, stamp `{path, bytes, sha256}`).
- `main()` argparse subcommands: `artifacts`, `extract`,
  `compare` (+`comparison` alias), `census`. All
  `main()`-guarded, import side-effect free. **No docker,
  no cargo, no openroad/sta subprocesses anywhere** — the only
  subprocess is `git worktree list --porcelain` inside
  upstream resolution.

## 2. Emitter — committed inputs + upstream manifests

- `input_specs()` for committed files (upstream.md tables):
  the two census JSONs are presence+parse oracles (they ARE the
  sha256 oracles — resolved via `dig(census, path)` at
  artifacts time, no duplicated constants); TLEF stamped.
- `UPSTREAM_MANIFEST`: two groups (`flow`, `accuracy`), each a
  list of `{staged_rel, upstream_rel, census_json_path,
  sha_field}` exactly per upstream.md tables — 6 + 4 files.
- `candidate_roots()`: `$GUIDE_OPTIMISM_UPSTREAM_ROOT` first,
  then `git worktree list --porcelain` paths (host-side
  subprocess, no timeout), dedup, self included.
- `resolve_upstream()`: **per group** score every candidate
  root — presence of all manifest files, then sha256 of each
  present file vs the census oracle (hash only roots with the
  complete set present; short-circuit on first mismatch).
  First fully-matching root wins per group (the two groups may
  resolve to different roots — record each independently);
  `shutil.copyfile` into `upstream/<group>/<chain>/…`; re-hash
  staged copies; record `{source_root, source_worktree,
  files: [{staged, upstream, bytes, sha256_expected,
  sha256_source, sha256_staged, match}], rejected_roots}`.
- Cross-check: `guide_accuracy_probe_census.json`
  `inputs.upstream.jpeg.files[]` sha256s must agree with the
  flow census fields for the same six files — disagreement →
  `mismatch` verdict (recorded, not fatal to copying).
- `cmd_artifacts` → `artifacts/artifacts.json` with `verdict`,
  `generated_at`, per-input records, both upstream manifests;
  nonzero exit on `missing`/`mismatch`.
- **Verify step**: run `python3 emit_guide_optimism_probe.py
  artifacts` on this host — expect `verdict: ok`, `flow` →
  `jpeg-flow-probe` worktree, `accuracy` →
  `jpeg-guide-accuracy-probe` worktree, all 10 staged sha256s
  matching. This is the spec's survival check made real.

## 3. Emitter — extract parsers

Four pure parsers, each emitting per-net JSON + a phase record.
Write them test-first against the staged files (step 2 output)
— every parser has a known-good input available locally.

- `parse_routed_def(path, chain)` → `extract/def/<chain>.json`:
  - record splitting via `drt.nets_entries` (count-verified);
    `COMPONENTS` pass → clock-cell instance set
    (`*clkbuf*|*clkinv*|*clkinvlp*|*bufinv*` celltype match);
    per-entry parse per metrics.md §1 — decl region →
    `fanout_pins` + `is_clock` (any pin group naming a
    clock-cell instance), statement region → per-statement
    layer-tracked WL/via walk with `TAPER` attribute handling
    and `*` last-point semantics.
  - `GCELLGRID` → grid record; statement reconciliation.
  - Self-checks recorded in `extract.json`:
    `def_crosscheck.<chain>` vs `emit_flow_probe.
    def_metrics_sky130` totals (wl/via/via_names — exact
    integer equality, metrics.md §1);
    `clock_net_count` vs `flow_probe_census.json`
    `comparison.metrics.clock_net_count.<chain>` (629/608
    expected — warning on mismatch, not block);
    `total_wl_dbu` recorded (planning values 1,445,072,645
    ours / 1,446,467,720 ref — the cross-check makes these
    exact, not approximate).
- `parse_guide_file`-based `parse_guide(path, chain, grid)` →
  `extract/guide/<chain>.json`: per-net `boxToGlobalRouting`
  segment emission (metrics.md §2.1) + `updateVias` pairing
  (§2.2) → `implied_wl_dbu_total/by_layer`,
  `implied_via_count`, `implied_via_pairs`,
  `implied_stub_selfloops`. Layer rank map from stamped TLEF
  (`LAYER`+`TYPE ROUTING` order → li1..met5). **Self-check**:
  ours total must equal 1,400,555,100 DBU (planning-verified);
  record `implied_wl_selfcheck` per chain — mismatch is
  warning evidence (grid/rule drift), not silent pass.
- `parse_spef(path, chain, stage)` → `extract/spef/
  <chain>.<stage>.json`: unit headers, NAME_MAP (routed only),
  per-`D_NET`-block state machine (metrics.md §3.1) →
  `{name, cap_pf, res_kohm_sum, cap_entries,
  coupling_cap_entries, res_entries}`.
- `cmd_extract`: guard verdict `ok`; run all 8 parses; write
  `extract/extract.json` with per-source `parse_status`,
  counts, selfchecks, runtimes; degrade-per-source (a parse
  error marks that record, others continue).
- **Verify step**: run `extract`; expect 8 records all
  `parse_status: ok`, `nets_parsed` == header counts
  (47,196 ours / 47,175 ref on every source — DEF, guide, and
  all four SPEFs verified at planning),
  `def_crosscheck` wl/via/via_names all `true` on both chains,
  `implied_wl_selfcheck` ours == 1,400,555,100, clock counts
  629/608. Spot-check one net's routed WL by hand against the
  DEF record.

## 4. `guide_optimism_probe.sh` — phase driver

- Thin shell, host-only (harness.md): `SCRIPT_DIR`/`REPO_ROOT`/
  `DP` constants; `artifacts_verdict` +
  `skip_unless_artifacts_ok` guards; per-phase invalidators
  (`artifacts` clears everything downstream; `extract` clears
  `extract/`+`compare/`); phase dispatch to `python3
  emit_guide_optimism_probe.py <phase>`; `all` chains
  artifacts→extract→compare→census.
- No container re-exec block, no `run_openroad`, no `write_tcl`
  — nothing here touches a container.
- **Verify step**: `bash -n`; run `./guide_optimism_probe.sh
  all` end-to-end.

## 5. Emitter — join + `compare`

- Load the 8 extract products; join per chain on canonical name
  (metrics.md §4): DEF geometry × guide implied × guide SPEF ×
  routed SPEF. `join_coverage` per source + `def_only`/
  `guide_only`/`spef_only` holes; `net_class`/`fanout_bucket`/
  `wl_bucket` assignment.
- Emit `compare/per_net.<chain>.jsonl` (full joined records,
  file order) + `compare/comparison.json` (census.md schema):
  per-chain `coverage`, `grid`, `q1`–`q5` blocks, global
  `engine_contrast`, `optimism_context` quotes from the
  accuracy census, `extract` selfcheck echoes, `warnings`,
  `not_run`, `first_blocking_class`.
- Distribution helper: `{n, min, median, p90, max, mean}` over
  linear-interpolation percentiles — re-implement locally
  (cts-probe precedent; ~30 lines, no numpy).
- Degrade-never-fail: missing/broken extract product → `null`
  + reason per chain.
- **Verify step**: run `compare`; inspect `comparison.json` —
  `join_coverage.joined` ≈ 47k per chain, `q1` medians are
  finite positive numbers (expect > 1 — routed WL exceeds
  guide-implied; the sign itself is the headline finding),
  `optimism_context` populated.

## 6. Emitter — `census`

- Project `comparison.json` → committed
  `guide_optimism_probe_census.json` per census.md schema
  (compact — per-scope stat blocks only; per-net JSONL stays
  in `runs/`). Size-check < 1 MB.
- Refuse (`compare/skipped.txt` + exit 1, committed census
  untouched) when `comparison.json` is absent/unparsable or its
  recorded `artifacts_verdict` differs from the current one —
  `first_blocking_class` is never invented without a fresh
  comparison.
- `first_blocking_class` ordered first-match per census.md.
- **Verify step**: run `census`; `python3 -m json.tool` the
  output; confirm every acceptance-required field present
  (per chain: wirelength-ratio distributions by net class,
  layer-usage divergence, via evidence, RC comparison,
  clock-vs-signal decomposition, engine contrast,
  `first_blocking_class`).

## 7. Docs + results entry

- `docs/results/<YYYY-MM>.md` dated `###` entry: what ran (all
  phases, real numbers), headline distributions per question,
  divergent/unexpected values verbatim with root-cause notes,
  runtimes (cold = cache-free by construction — `runs/` is
  gitignored scratch; state what was timed).
- `docs/results.md` index line.
- `tests/designs/README.md` jpeg section: the two scripts +
  census + upstream-hash-pin prerequisites, sibling entry
  style.

## 8. Final verification before commit

- `bash -n` the shell script; `python3 -m py_compile` the
  emitter; `all` end-to-end once; census valid + < 1 MB;
  `git status` shows only spec `## Files` paths + design docs;
  no `crates/`/`Cargo.*`/existing probe files touched; the two
  upstream worktrees untouched (read-only access — verify no
  writes landed there).
