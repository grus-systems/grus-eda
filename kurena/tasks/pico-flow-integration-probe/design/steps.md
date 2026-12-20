# pico-flow-integration-probe — Implementation steps

Order chosen so each step is independently verifiable
and the harness can be exercised incrementally. All
work stays inside `tests/designs/picorv32/` + the doc
files; no production Rust.

## Step 0 — prerequisites check (host, no code)

Confirm the gitignored inputs exist in this worktree
(`worktree_seed` should have copied them):

```
ls -la tests/designs/picorv32/{picorv32.floorplan.def,
  picorv32.placed.def, picorv32.cts.def,
  picorv32.cts.sdc, picorv32.guide,
  picorv32.reference.json, picorv32.cts.reference.json}
ls ~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{lib,lef,techlef}/
```

If DEFs are absent: `bash tests/designs/picorv32/
generate_ref.sh` then `bash tests/designs/
generate_cts_ref.sh picorv32` (documented prerequisite —
the probe itself never regenerates). Record sha256
prefixes for the results entry.

## Step 1 — `emit_flow_integration_probe.py` skeleton

- Path constants, `rel_design`/`container_path`/
  `file_stamp`-style local helpers.
- `sys.path` import of the verified-pure gf180 helpers
  (list in harness.md); fall back to local copies for
  anything non-pure.
- Subcommand dispatch: `artifacts`, `chain-pre`,
  `chain-post`, `compare`, `census` — each a stub
  writing its output path.
- `artifacts` fully implemented first (it's the gate):
  input table, sha256, oracle checks
  (`picorv32.cts.reference.json` def counts vs cts.def
  header parse; `picorv32.reference.json` counts vs
  placed/floorplan.def; `picorv32.guide` sha256_16 vs
  `picorv32.drt.ours.reference.json`), verdict
  `ok|missing|mismatch`.

Verify: `python3 emit_flow_integration_probe.py
artifacts` → inspect `runs/flow-integration-probe/
artifacts/artifacts.json`.

## Step 2 — `flow_integration_probe.sh` skeleton + chain-ours host stages

- Header/usage/phase dispatch mirroring gf180;
  `write_tcl` helper with `@TOKEN@` substitution;
  container re-exec guard list =
  `{chain-ours-dp,route-ours,chain-ref,analyze}`.
- `phase_artifacts`: docker not needed — pure host;
  refuse downstream on verdict ≠ ok.
- `phase_chain_ours`: cargo build → `emit chain-pre`
  → (dp leg stub: `mkdir` + skipped.txt for now) →
  `emit chain-post`.
- `emit chain-pre`: `place` then `cts` stage runners —
  subprocess with wall-time capture, argv/exit/stdout/
  stderr/stamp records, `parse_place_metrics` +
  cts parsers, composition-hash link checks,
  short-circuit on first incomplete.
- `emit chain-post`: `route --guide-out` runner,
  guarded on dp completion (stub: legalized DEF
  presence).

Verify: `bash flow_integration_probe.sh chain-ours`
completes place+cts on this worktree (expect minutes,
not hours — grus-eda place ~sub-second at this size per
prior profiles; cts seconds). Inspect stage records.

## Step 3 — container leg `chain-ours-dp`

- `dp_ours.tcl` + `hpwl_{ours,ref}.tcl` writers
  (`write_tcl` tokens for DEF paths).
- Phase function: stage copies not needed (Tcl reads
  run-dir paths directly); run three openroad
  invocations with the standard capture set; parse
  `DP_BEGIN/DP_END` Placement Analysis block +
  `CHECK_PLACEMENT` line into `dp.json`; HPWL JSONs
  parsed into `hpwl.{ours,ref_recomputed}`.
- Invalidation set per harness.md.

Verify: `bash flow_integration_probe.sh chain-ours-dp`
→ legalized DEF exists, displacement block parsed,
hpwl_ref ≈ 202260808 dbu (sanity — mismatch is a
warning, not a stop).

## Step 4 — `route-ours` phase

- `route_ours.tcl` (routing.md), staged DEF copy,
  guide-path token, DRT markers around every stage.
- Compare-side parsing can come later; first get the
  raw captures + exit codes.

Verify: `bash flow_integration_probe.sh route-ours`
→ routed DEF + drc/antenna reports exist (empty
reports = clean, still a result).

## Step 5 — `chain-ref` phase

- `chain_ref.tcl` full text (chain.md): prelude +
  adjustments + DP block + GR + identical DRT tail.
- Staged `picorv32.cts.def` copy + hash-match record.

Verify: `bash flow_integration_probe.sh chain-ref` →
ref guide + routed DEF + reports; DP displacement
block present in log.

## Step 6 — `analyze` phase

- `analyze_{a,b}.tcl` pair with `@DEF@`/`@LEG@`
  tokens; leg loop ours→ref; staged
  `picorv32.routed.def` copies; marker-bracketed stage
  timing; `ANALYZE-BEFORE/TIME` names identical to
  gf180.
- Parse metrics blocks into leg records (defer full
  schema to step 7 — capture raw first).

Verify: both legs produce `analyze_{a,b}.log` with
metrics output; check_placement verdicts captured.

## Step 7 — `emit compare`

- All parsers: stage records → chains; DRT markers →
  routing variants; guide files → guides; DP blocks →
  displacement; DEF metrics → wirelength/vias;
  analysis logs → surfaces + metrics; HPWL + cts
  comparisons; completion matrix; skew_shift;
  classifier → first_blocking; warnings; not_run.
- `comparison.json` written; degrade-not-fail
  throughout.

Verify: `python3 emit_flow_integration_probe.py
compare` on whatever completed → comparison.json
populated, `first_blocking_class` sane for the
partial state.

## Step 8 — `emit census` + committed census

- Assemble `flow_integration_probe_census.json` per
  census.md; write only after a **full real run**
  (`all`) so the committed artifact reflects actual
  evidence — if a leg blocks, the census records the
  block (that IS the deliverable per spec).

## Step 9 — docs

- `docs/results/2026-12.md`: dated entry — date,
  machine/env, inputs (sha256 prefixes), per-phase
  outcomes, blocking class + verbatim evidence,
  not_run, verification lanes.
- `docs/results.md`: index line.
- `docs/benchmarks.md`: runtimes **only if captured**
  (they will be — every stage records wall time);
  follow the established per-stage format.
- `tests/designs/README.md`: picorv32 section — add
  the probe scripts + census to the committed list,
  the regeneration prerequisite sentence, scope
  statement mirroring the gf180 entry.

## Step 10 — verify lanes

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

No Rust changed, so both should pass untouched — run
to prove it. The probe's own correctness evidence is
the census + results entry.

## Step 11 — self-review checklist before done

- [ ] Six spec phases exist; `chain-ours-dp` documented
      as chain-ours' container leg.
- [ ] Exactly one `detailed_placement` per chain,
      between CTS and routing; displacement census on
      both.
- [ ] Both routed outputs on identical analysis Tcl
      (diff the two files with path token masked).
- [ ] Committed census emitted by a real `all` run;
      every acceptance field present or explicitly
      null+warning.
- [ ] No production files touched (`git status` clean
      outside tests/designs/picorv32 + docs +
      kurena/tasks).
- [ ] gf180 probe files untouched.
- [ ] `not_run` complete; failed legs logged with root
      cause in results entry.
