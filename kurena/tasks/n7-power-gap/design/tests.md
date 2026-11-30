# n7-power-gap — Tests

## New

- `power.rs::tests::test_seqcone_activity_mbs_matches_opensta` —
  per-pin `{density, prob, source}` + `origin_counts` + `report_power`
  group totals vs `mbs.activity.reference.json` (fixture.md). Red before
  the fix, green after; lands with step 3.
- `irdrop.rs::test_n7_power_decomposition` — diagnostic print of the
  ours-vs-OpenSTA group/component table + top-10 per-instance
  divergences (decomposition.md). Structural asserts only.

## Must-not-regress (guards, no edits)

- `power.rs` mba golden (`test_activity_defaults_mba_matches_opensta`,
  all 12 sessions, `EXPECTED_DIVERGENT` empty), `mb`/`mbw` VCD+SAIF
  goldens, `cp.def` constant-marking pins.
- `irdrop.rs::test_irdrop_matches_reference` — after step 3 the ours
  CSVs are stale by construction; step 4 regenerates them via
  `grus-eda irdrop` and the gate re-measures. `PICORV32_VGND_PIN_FLOOR_V`
  is re-justified or tightened, never widened.
- `cargo test --workspace --profile verify`, `cargo clippy
  --workspace --all-targets -- -D warnings` — the spec's verify pair.

## Prove-it-red (AGENTS.md §7 rule 7)

- Disable the phase-2 call → `mbs` golden red (whole cone `unknown`).
- Drop the `min(d_D, f_clk)` clip → `u_f0`/`u_f4`/`u_f5` density pins red
  (`5.5e7` vs `5.0e7`).
- Mark ungrounded cones `Propagated` instead of `Unknown` →
  `u_f2`/`u_fw`/`u_fc`/`u_fb` source pins red.

## Regression surface to watch

- `estimate_power` callers: `grus-eda power`, `grus-eda irdrop`,
  `pdn/solve.rs` — all flow through `resolve_activity`; no signature
  changes.
- Annotated (VCD/SAIF) paths on real designs shift where cones are
  cyclic — expected and correct (same model OpenSTA applies under
  annotation); the gcd VCD-annotated ~2 % claim is re-measured in
  step 4 and the results entry updated honestly.
- `timing.rs` STA path does not consume `resolve_activity` for delays —
  no timing impact.
