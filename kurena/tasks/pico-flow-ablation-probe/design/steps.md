# pico-flow-ablation-probe — Implementation steps

Order chosen so each step is independently verifiable and
the harness can be exercised incrementally. All work stays
inside `tests/designs/picorv32/` + the doc files; no
production Rust.

## Step 0 — prerequisites check (host, no code)

Confirm the gitignored inputs exist in this worktree
(`worktree_seed` should have copied them):

```
ls -la tests/designs/picorv32/{picorv32.floorplan.def,
  picorv32.placed.def, picorv32.cts.def,
  picorv32.cts.sdc, picorv32.guide,
  picorv32.reference.json, picorv32.cts.reference.json,
  picorv32.drt.ours.reference.json,
  flow_integration_probe_census.json}
ls ~/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/{lib,lef,techlef}/
```

If DEFs are absent: `bash tests/designs/picorv32/
generate_ref.sh` then `bash tests/designs/
generate_cts_ref.sh picorv32` (documented prerequisite —
the probe itself never regenerates). Record sha256
prefixes for the results entry.

## Step 1 — `emit_flow_ablation_probe.py` skeleton + `artifacts`

- Path constants, local `rel_design`/`container_path`/
  `file_stamp`-style helpers.
- `sys.path` sibling import (`import
  emit_flow_integration_probe`) — audit each reused symbol
  for purity (harness.md); fall back to gf180 imports per
  the sibling's allowed list, then to local copies.
- Subcommand dispatch: `artifacts`, `cts-iso`, `guide-iso`,
  `compare`, `census` — stubs first.
- `artifacts` fully implemented first (it's the gate):
  oracle resolution from the committed sibling census
  `inputs.files[*].sha256`, input table, content checks
  (DEF header counts vs oracle JSONs), verdict
  `ok|missing|mismatch`, **nonzero exit on non-ok**.

Verify: `python3 emit_flow_ablation_probe.py artifacts` →
inspect `runs/flow-ablation-probe/artifacts/
artifacts.json`; then tamper-test one sha256 expectation
in a scratch copy path resolution (or temporarily point at
a wrong oracle) to prove `mismatch` fails loudly — restore
afterwards. (Prove-the-test-fails discipline.)

## Step 2 — `flow_ablation_probe.sh` skeleton + `chain-refval`

- Header/usage/phase dispatch mirroring the sibling;
  `write_tcl` helper with `@TOKEN@` substitution;
  container re-exec guard list = `{chain-refval,
  route-guide-iso, route-cts-iso, analyze}`.
- `phase_artifacts`: host-only; refuses downstream on
  verdict ≠ ok.
- `phase_chain_refval`: stage the `picorv32.cts.def`
  byte-copy + sha256 match record → docker re-exec →
  `chain_refval.tcl` (chains.md text) → captures.

Verify: `bash flow_ablation_probe.sh chain-refval` →
legalized DEF + refval guide + routed DEF + reports
exist; DP/GR/DRT markers parse; runtimes recorded. This
leg alone takes ~6 min container time (sibling ref DRT
was ~355 s).

## Step 3 — `chain-guide-iso` + `route-guide-iso`

- `emit guide-iso`: guard on refval legalized DEF →
  `grus-eda route --guide-out` stage record + composition
  link.
- `phase_route_guide_iso`: stage the legalized DEF copy +
  sha256 match → container → `route_guiso.tcl` →
  captures.

Verify: `bash flow_ablation_probe.sh chain-guide-iso`
(host stage completes, guide written) then `bash
flow_ablation_probe.sh route-guide-iso` → routed DEF +
reports; `read_guides` accepted the grus guide (GRT-0008
notice expected, sibling-recorded).

## Step 4 — `chain-cts-iso` + `route-cts-iso`

- `emit cts-iso`: `grus-eda cts` on `picorv32.placed.def`
  stage record + composition link + report.json parse.
- `phase_route_cts_iso`: stage the grus CTS DEF copy +
  sha256 match → container → `route_ctsiso.tcl` →
  captures incl. the spec-required displacement census.

Verify: `bash flow_ablation_probe.sh chain-cts-iso` then
`route-cts-iso` → routed DEF + reports; Placement
Analysis block parsed; compare `displacement.cts_iso`
vs committed `displacement.ours` (all-zeros expectation
on grus CTS output — a nonzero result is a finding, not
a failure).

## Step 5 — `analyze`

- `analyze_{a,b}.tcl` writers with `@DEF@`/`@LEG@`
  tokens — bodies copied from the sibling emitter's
  `write_analysis_tcls` (or reimplemented identically);
  assert cross-leg textual identity modulo the DEF path.
- Leg loop refval → guide-iso → cts-iso; staged
  `picorv32.routed.def` copies; per-leg `skipped.txt`
  guards; marker-bracketed stage timing.

Verify: all three legs produce `analyze_{a,b}.log` with
metrics output; check_placement verdicts captured; legs
with missing routed DEFs skip cleanly (test by running
`analyze` before step 4 if desired — degrade, don't fail).

## Step 6 — `emit compare`

- All parsers: stage records → chains; DRT markers →
  routing variants; guide files → guides; DP blocks →
  displacement; DEF metrics → wirelength/vias; analysis
  logs → surfaces + metrics; cts report → cts_comparison;
  completion matrix; runtimes; **drift** (committed
  census vs refval captures, incl. artifact sha256s);
  **decomposition** arithmetic per census.md; classifier
  → first_blocking; warnings; not_run.
- `comparison.json` written; degrade-not-fail throughout.

Verify: `python3 emit_flow_ablation_probe.py compare` on
whatever completed → comparison.json populated,
`first_blocking_class` sane for the partial state,
decomposition terms null+reason where legs missing.

## Step 7 — `emit census` + committed census

- Assemble `flow_ablation_probe_census.json` per
  census.md; write only after a **full real run**
  (`all`) so the committed artifact reflects actual
  evidence — if a leg blocks, the census records the
  block (that IS the deliverable per spec).

## Step 8 — docs

- `docs/results/<YYYY-MM>.md`: dated entry — date,
  machine/env, inputs (sha256 prefixes), per-phase
  outcomes, drift findings verbatim, decomposition
  numbers, blocking class + evidence, not_run,
  verification lanes. Failed/divergent legs logged with
  root cause.
- `docs/results.md`: index line.
- `docs/benchmarks.md`: per-chain/per-stage runtimes in
  the established format (all captured).
- `tests/designs/README.md`: picorv32 section — scripts +
  census, hash-pin prerequisite sentence, scope statement
  mirroring the sibling entry.

## Step 9 — verify lanes

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`

No Rust changed, so both should pass untouched — run to
prove it. The probe's own correctness evidence is the
census + results entry.

## Step 10 — self-review checklist before done

- [ ] Nine spec phases exist; `route-guide-iso`/
      `route-cts-iso` documented as container legs.
- [ ] chain-refval Tcl is the sibling chain-ref Tcl
      verbatim modulo run-dir/output names (diff to prove).
- [ ] chain-guide-iso consumes chain-refval's legalized
      DEF byte-identically (sha256 link recorded at all
      three joints: write_def → route --def → staged copy).
- [ ] chain-cts-iso runs grus-eda `cts` on
      `picorv32.placed.def` with zero flag overrides;
      DP→GR→DRT in ONE openroad process like refval.
- [ ] Displacement census recorded for refval AND
      cts-iso; guide-iso explicitly null+reason.
- [ ] sha256 oracles resolve from the committed sibling
      census; mismatch → nonzero exit + downstream refusal
      (prove with a tamper test).
- [ ] All three routed DEFs analyzed on textually
      identical Tcl (diff with path token masked).
- [ ] Committed census emitted by a real `all` run; every
      acceptance field present or explicitly null+reason.
- [ ] Decomposition has total/guide/cts/residual for
      wirelength + all analysis metrics both surfaces,
      with the main-effects-only caveat verbatim.
- [ ] Drift section covers artifact hashes + routing
      scalars + both analysis surfaces + displacement;
      runtimes context-only.
- [ ] No production files touched (`git status` clean
      outside tests/designs/picorv32 + docs +
      kurena/tasks).
- [ ] Sibling + gf180 probe files untouched.
- [ ] `not_run` complete; failed legs logged with root
      cause in results entry.
