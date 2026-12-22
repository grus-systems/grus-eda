# placement-rc-model — steps

Strict ordering: measure → decide → implement. Steps 0–1 run with NO
production change; if step 1 acquits, stop and write the negative
result (measurement.md §negative-result branch).

## Step 0 — prerequisites

- Confirm inputs exist: `gcd.placed.def`/`gcd.rcx.spef` (committed),
  `picorv32.placed.def`/`picorv32.rcx.spef` (gitignored — regenerate
  via `tests/designs/picorv32/generate_ref.sh` if absent),
  `jpeg.placed.def` + jpeg.sdc (gitignored/committed) and the
  guide-accuracy-probe surfaces
  `../jpeg-guide-accuracy-probe/tests/designs/jpeg/runs/
  guide-accuracy-probe/surfaces/jpeg/{ours,ref}/routed/
  routed.parasitics.spef` (regenerate via
  `tests/designs/jpeg/guide_accuracy_probe.sh artifacts guide-spef
  surfaces` if absent — container).
- `cargo build --release -p grus-eda`.

## Step 1 — baseline measurement (no production change)

1. Write `tests/designs/emit_placement_rc_probe.py` per
   measurement.md (spef/join/sta phases, reuse-by-import).
2. Run `spef` + `join` for jpeg (ours surface primary, ref secondary),
   gcd, picorv32. Record per-class medians, totals, fanout-bucket
   table.
3. **Decision gate:** does the two-error composition exist?
   - Convicted → continue to step 2.
   - Acquitted → write the negative result into
     `docs/results/2026-12.md` + index, commit measurement script +
     shard entry only, close.

## Step 2 — skeleton at NEUTRAL (bit-exact)

1. `gcell.rs`: extract `grid_geometry` helper; `GCellGrid::build`
   calls it.
2. `parasitics.rs`: `PlacementCapModel` + `PlacementDensity` +
   `NetWork` + two-pass `estimate_placement_parasitics_with_tree_model`;
   `CALIBRATED = NEUTRAL = {1.0, 0.0}` initially.
3. Re-point the three equivalence tests to NEUTRAL (tests.md).
4. **Gate:** full verify lanes green with zero behavioral diff —
   `git diff` on goldens empty; this proves the refactor is
   behavior-preserving before any constant moves.

## Step 3 — calibrate α (κ = 0)

Sweep `wire_cap_scale` on the jpeg join; pick the value landing the
sparse/class median at ~1.0 without uniform inflation. Record all
legs.

## Step 4 — calibrate κ

With α fixed, sweep `coupling_kappa` to close the dense-region gap;
check the fanout-bucket table shows shaping (correction concentrated
on high-fanout/dense nets, fanout-2 nearly untouched). Lock
`CALIBRATED`.

## Step 5 — transfer check + shaping evidence

- `spef`+`join` gcd and picorv32 with locked constants — no
  regression beyond noise (acceptance).
- Before/after table for the shard: cap_ratio medians by class,
  totals, fanout buckets, STA-level deltas if the `sta` phase ran.

## Step 6 — tests + goldens

1. New unit tests (tests.md) + fail-proof breaks.
2. `generate_placement_ours_spef.sh` → gcd committed goldens,
   picorv32 local.
3. Re-pin moved tolerations/goldens (analysis/tests.rs `*_PLACEMENT`,
   CTS ours DEF if decisions moved, power/irdrop if moved) — same
   commit, measured justification.

## Step 7 — docs + commit

1. `docs/e3-sta.md` — dated subsection under the placement-RC
   documentation: model, constants, calibration record pointer,
   intentional divergence from OpenROAD's placement estimate, which
   tests were re-pinned and why.
2. `docs/results/2026-12.md` entry + `docs/results.md` index row;
   `docs/status.md` E3 note only if the pass/fail story changes.
3. `Cargo.toml` patch bump in the same commit.
4. Verify lanes green; commit per repo conventions
   (`feat:`/`fix:` + agent trailer).

## Step 8 — negative-result path (if taken at step 1)

Commit only: the measurement script, the results-shard entry with
tables + reasoning, `docs/results.md` index row. No `parasitics.rs`,
no `gcell.rs`, no test changes, no version bump (measurement-only —
judge whether a `docs:`/`test:` commit needs the bump per repo
convention; the shard is the deliverable).

## Step 9 — review revision 2 (bookkeeping, post-ship)

The implementation shipped and human review rejected on bookkeeping
only — no re-measurement. Execute `revision-2.md` exactly:

1. `docs/results.md`: month count 112 → 113 (verify with
   `rg -c "^#{2,3} 2026-" docs/results/2026-12.md`) + prepend the
   latest-entry bullet verbatim from the shard heading.
2. Comment/doc hygiene: fix the `test_placement_vs_spef_sta_agree`
   doc comment and the same-class stale claims enumerated in
   revision-2.md item 2 (analysis/tests.rs + e3-sta.md Section 4
   table). Numbers come from the `Tol` doc comments — nothing new is
   measured.
3. `pd_check_failed_nets`: restore pre-refactor counting semantics
   per revision-2.md item 3 (dedicated pass-1 counting only driven
   nets; shared tail + dispatch helpers; field doc updated).
4. `Cargo.toml` patch bump 0.18.29 → 0.18.30 in the same commit
   (`Cargo.lock` syncs).
5. Verify lanes green; `git diff` shows only the revision-2.md
   Files list — no golden, census, probe-harness, or shard-entry
   churn.
