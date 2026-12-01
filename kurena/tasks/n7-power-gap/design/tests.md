# n7-power-gap — Test & verification plan (revision 2)

This revision adds no new Rust tests and changes no estimator code. The
verification surface is: one tightened IR-drop gate, the existing
diagnostics/microbench guards, one manual VCD measurement, and the
workspace gates.

## Changed gate — `test_irdrop_matches_reference`

`crates/grus-eda-core/tests/irdrop.rs` drops the named
`PICORV32_VGND_PIN_FLOOR_V` special case; every per-pin bound is
`max(5% |V_ref|, 1 mV)`.

- Run: `cargo test -p grus-eda-core --test irdrop -- --nocapture`
- Expected: PASS. The printed stats lines must show `over_strict=0` and
  `over_tol=0` on all four maps (gcd VDD/VGND, picorv32 VDD/VGND). The
  row-set byte check still enforces that ours CSVs match the committed
  goldens exactly — the solve did not move.
- Red-proof: the strict path is already proven — the same rule counted
  146/10,205 over-bound rows on 2026-11-23 before the floor was earned.
  `over_strict` stays in `map_stats` so the diagnostic remains visible;
  no new mutation test is needed for a bound removal.
- If it fails: do not widen or regenerate CSVs. Record the failing rows
  as the residual and re-open the floor question (see `steps.md`
  Failure handling).

## Diagnostics (unchanged, still required)

- `test_irdrop_reference_power_axis` — keeps the strict `0.001` literal
  on all three axes; confirms the estimator axis carries the named
  residual while the mesh axis stays inside bound on the OpenSTA feed.
  No edit expected beyond the `deviations` signature cleanup.
- `test_n7_power_decomposition` — diagnostic only (structural asserts).
  Run it once with `--nocapture` if the results entry needs the AFTER
  group table or the picorv32 runtime figure; it is not a gate.

## Microbenchmark guards (must not regress)

Existing goldens are the strict fixtures; they must pass unchanged:

- `mb`, `mbw`, `mba` — combinational/activity goldens (~0.4 % total,
  ~2 % group tolerances).
- `mbs` — `test_seqcone_activity_mbs_matches_opensta` pins the cyclic
  rules and asserts `cyclic_unconverged == 0`.

Because the only code edit is inside `tests/irdrop.rs`, these outputs are
bit-identical by construction; any movement means an unintended edit —
investigate, do not retune tolerances.

## VCD-annotated gcd measurement (manual, not a cargo test)

Commands are in `docs.md` §2. Treat it as a measurement task with an
explicit evidence checklist:

- ours `power --vcd` group table vs OpenSTA `report_power` (re-verify or
  correct ~2 %);
- ours vs the recorded ours VCD table (expect bit-identical `%.6e`
  values);
- `activity_origin_counts` only `annotated`/`clock` (expected
  `annotated=268 clock=1`), no `propagated`/`unknown`/`default`,
  `cyclic_unconverged=0` — the empirical proof of the phase-2 early-out.

Record commands + verbatim outputs in `docs/results.md`; a missing run is
a blocker, not a pass.

## Workspace gates

```sh
cargo test --workspace --profile verify
cargo clippy --workspace --all-targets -- -D warnings
```

Both must pass before the follow-up commit. The version bump
(`0.17.2 → 0.17.3`) rides with the `irdrop.rs` gate change.
