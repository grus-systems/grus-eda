# n7-power-gap — Steps (revision 2: review follow-up)

The estimator implementation, `mbs` fixture, decomposition instrument,
and the 2026-12-01 BEFORE/AFTER record are already landed. Remaining work
is three steps: retire the earned VGND floor, run the VCD-annotated gcd
re-measurement, then write the docs and verify. No `activity.rs` /
`power.rs` / `sta/` edits are expected.

## Step 0 — Preconditions

- Confirm the branch already contains `e210527`, `8e38998`, `9f26cec` and a
  clean `git status` except for these design docs.
- Confirm `tests/designs/gcd/power/gcd.vcd` exists. It is a seeded
  worktree artifact; if missing, regenerate it with the recipe recorded
  in `docs/results.md` / `tests/designs/README.md` before Step 2 — do not
  substitute a different dump.
- Do not regenerate `*.reference.json`, `inst_power.components.tsv`, or
  the four `*.ours.*.csv` IR-drop maps.

## Step 1 — Retire `PICORV32_VGND_PIN_FLOOR_V`

Edit `crates/grus-eda-core/tests/irdrop.rs` only:

1. Delete the `PICORV32_VGND_PIN_FLOOR_V` constant and its doc comment
   (currently ~lines 38–46).
2. Delete `pin_floor_v` (~lines 614–621) and make `deviations` use the
   strict bound directly: `tolerance_v = (0.05 * r.voltage_v.abs())
   .max(0.001)`. Simplest is to drop the `pin_floor_v` parameter and
   update all callers: the `test_irdrop_matches_reference` call (~line
   794) and the three `deviations(..., 0.001)` calls in
   `test_irdrop_reference_power_axis` (~lines 864–866). Keep the failure
   message honest — it can no longer print a `floor` value.
3. Keep `over_strict` in `map_stats` exactly as-is: it is the strict-rule
   diagnostic that proved the floor was earned and later unneeded.

Then run the gate:

```sh
cargo test -p grus-eda-core --test irdrop -- --nocapture
```

Expected: PASS, with `over_strict=0` and `over_tol=0` on all four maps
(gcd VDD/VGND, picorv32 VDD/VGND). If `over_tol > 0` appears, the
`over_strict=0` premise is false or the CSVs are stale — stop and
investigate; do **not** widen any bound or regenerate CSVs to force green.

Bump `[workspace.package] version` `0.17.2 → 0.17.3` in `Cargo.toml` and
`Cargo.lock` in the same commit as this gate change.

Commit message suggestion: `test: Retire earned picorv32 VGND floor in IR-drop gate` —
body notes the 146→0 `over_strict` lineage and that the change is a
tightening.

## Step 2 — VCD-annotated gcd `report_power` re-measurement

Run both sides and capture the outputs (commands in `docs.md` §2).

1. `cargo build --release -p grus-eda`, then `target/release/grus-eda
   power ... --vcd tests/designs/gcd/power/gcd.vcd --json
   /tmp/gcd.power.n7-review.json` with the gcd PDK/DEF/SDC inputs.
2. Run `tests/designs/gcd/power/power_vcd_check.tcl` inside
   `ghcr.io/librelane/librelane:3.0.16` (start Colima first if needed).
3. Verify, do not assume:
   - `activity:` shows only `annotated`/`clock` (expected
     `annotated=268 clock=1`), JSON `activity_origin_counts` likewise,
     `cyclic_unconverged=0`;
   - ours group table vs the recorded ours VCD table — expected
     bit-identical `%.6e` values;
   - ours vs OpenSTA `report_power` — re-verify or correct the ~2 %
     claim with actual deltas.
4. If any `propagated`/`unknown`/`default` origin appears, or watt values
   move, record the actual run in `docs/results.md` and treat the ~2 %
   claim as unverified until explained — do not assert parity.

This step produces measurements only; it commits nothing by itself.

## Step 3 — Docs, verify, commit

1. Append the `## 2026-12-01 — n7-power-gap: review follow-up` section to
   `docs/results.md` exactly as scoped in `docs.md` (floor lineage +
   gate stats, VCD commands/outputs/three comparisons, runtime +
   follow-up).
2. Update `docs/status.md` (N7 residuals + performance follow-up, E8
   strict-bound wording, `Last updated`, Remaining Follow-ups) and
   `docs/roadmap.md` (item-3 progress note, N8 `perf-activity-cyclic`
   candidate) per `docs.md`.
3. Run the acceptance gates:

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

4. Commit the docs (+ any remaining Step-1 files if not already
   committed) with the version bump riding the gate change. Do not commit
   `/tmp` JSON, `gcd.vcd`, or regenerated goldens.

## Failure handling

- **Floor gate fails after removal** → the strict bound is not actually
  met; record the failing rows in `results.md` as the new residual and
  re-open the floor question with the reviewer rather than re-adding a
  silent widening.
- **VCD run cannot execute** (missing `gcd.vcd`, no PDK, Docker down) →
  fix the environment or record the blocker explicitly; do not mark the
  ~2 % claim verified without a run.
- **Annotated origins are not only `annotated`/`clock`** → the phase-2
  early-out expectation failed; record the actual origin split and
  investigate before claiming the annotated path is unchanged.
