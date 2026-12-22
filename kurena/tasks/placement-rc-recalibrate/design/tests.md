# placement-rc-recalibrate — test plan (revision 2)

Docs/comments-only follow-up: no tolerance values, constants,
goldens, or test logic change. The test work is (a) prove the
`*_PLACEMENT` comments' new provenance numbers are the same numbers
the tests measure, and (b) confirm the workspace stays green.

## Affected-test inventory

| Test | File | Disposition |
|---|---|---|
| `test_{gcd,picorv32,aes,ibex}_placement_rc_matches_opensta` | `sta/analysis/tests.rs` | **Run + cross-check, no re-pin.** `cargo test -p grus-eda-core --lib placement_rc_matches_opensta -- --nocapture`; expect green inside existing `*_PLACEMENT` floors. Printed `max relative diff per field` must match the host-side comparator's relative maxima (evidence.md B.3). jpeg's `test_jpeg_placement_rc_matches_opensta` stays `#[ignore]`d (OpenSTA #582). |
| `test_placement_vs_spef_sta_agree` and NEUTRAL-equivalence suite | `sta/analysis/tests.rs`, `sta/parasitics.rs` | **Unchanged.** No code path moves; verify lanes cover them. Any red is a real regression, not a comment issue. |
| `test_{gcd,picorv32}_placement_parasitics_match_model_caps` | `sta/parasitics.rs` | **No regeneration.** Committed caps goldens stay byte-identical; `git status` under `tests/designs/` must show no tracked diffs. |
| CTS e2e / DEF determinism | `cts/mod.rs` | **No regeneration.** The follow-up does not touch CTS; prior entry's audit stands. |
| `placement_tree_probe_dump` / `placement_tree_probe_emit` | `sta/analysis/tests.rs` | `#[ignore]`d probes. `emit` is used once for the argmin audit leg against gitignored `runs/` SPEFs; it is not a verify gate and writes no tracked files. |
| Power / irdrop / CLI tests | `main.rs`, `crates/grus-eda/src/tests.rs` | **Verify only.** No `--parasitics placement` golden consumers are touched by comments. |

## Golden / artifact policy

- **Committed goldens: zero regeneration.** No
  `generate_placement_ours_spef.sh`, no `generate_cts_ours.sh`, no
  caps.txt/SPEF/DEF/reference-JSON edits.
- **Gitignored probe artifacts may change** (`runs/placement-tree-
  probe/*`): argmin `pd` SPEFs, rewritten `sta.*.pd.json`, restored
  `calibration.json`. Preserve shipped-fit summaries before
  overwrite (sweep.md) and restore `calibration.json` ×3 after.
- Final `git status`/`git diff` must show only
  `docs/results/2026-12.md` and comment hunks in
  `crates/grus-eda-core/src/sta/analysis/tests.rs`.

## Comment-update specification

Two comment sites quote the stale `(1.4, 3e-5)` residuals; both get
the fresh `(1.04, 5.7e-5)` numbers (`JPEG_PLACEMENT` aliases
`GCD_PLACEMENT`; jpeg's test stays `#[ignore]`d):

1. **`Tol` doc comments** — `GCD_PLACEMENT`, `PICORV32_PLACEMENT`,
   `AES_PLACEMENT`, `IBEX_PLACEMENT` (tests.rs ~193–279).
2. **`placement_rc` test-fn doc comments that quote numbers** —
   `test_aes_placement_rc_matches_opensta` (~511–515: max |arr|
   2.00, |slack| 2.01, slew 1.36, |TNS| 276) and
   `test_ibex_placement_rc_matches_opensta` (~566–570: max |arr|
   6.11, |slack| 6.08, slew 2.01, TNS rel 0.42). The gcd/picorv32
   test-fn bodies carry no residual numbers; leave them unless the
   pointer wording needs the `placement-rc-recalibrate` entry name.

For each:

- Replace the stale "Measured 2026-12-23" residuals with the fresh
  `(1.04, 5.7e-5)` measurements from evidence.md B, stamped with the
  actual measurement date used in the shard entry.
- Keep the intentional-divergence explanation and the pointer to
  `docs/results/2026-12.md`; update the calibration pointer to the
  `placement-rc-recalibrate` entry where it still says only
  `placement-rc-model`.
- `PICORV32_PLACEMENT` also carries "vs routed extraction our slack
  delta is ~0.26 ns median" — update to the shipped-fit ~0.145 ns
  median (0.144971) or the precise measured value.
- Do **not** change any `arr_abs_ns` / `slack_abs_ns` /
  `slew_rel` / `tns_*` value. If a fresh residual exceeds its floor,
  that is a real regression — stop and escalate; a docs follow-up
  must not loosen tolerances.

## Verify lanes

Run the configured lanes for the final commit (comment-only diff —
expect all green, no golden movement):

- `cargo test --workspace --profile verify`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo test -p grus-eda-core --lib placement_rc_matches_opensta
  -- --nocapture` (targeted cross-check above)

Fail-proof breaks and byte-determinism reruns are **not** required:
they proved the constant flip, which is unchanged. Cite the existing
shard entry's determinism/fail-proof records instead of re-running
them.

## Commit contents checklist

- `docs/results/2026-12.md`: amended `placement-rc-recalibrate`
  entry only.
- `crates/grus-eda-core/src/sta/analysis/tests.rs`: `*_PLACEMENT`
  doc comments only.
- No `Cargo.toml`/`Cargo.lock` version bump (no behavior change),
  no golden/test-logic/probe-script changes.
