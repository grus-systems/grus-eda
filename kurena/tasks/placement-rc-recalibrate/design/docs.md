# placement-rc-recalibrate — documentation checklist (revision 2)

## `docs/results/2026-12.md` (only tracked doc)

Amend the existing `placement-rc-recalibrate` entry in place — same
dated entry, no new monthly entry, no `docs/results.md` index change
(count and latest bullet already cover it).

Required content (details in evidence.md):

- Sweep provenance: fine-grid top-15 audit table (rank, `(α, κ)`,
  score, worst-case term + case) and the explicit definitions of
  case-score term / committed score / worst-case term. State that the
  follow-up did not re-run the sweep.
- Shipped point and tie-break: filled STA cells for the strict
  argmin `(1.076, 5.9e-5)`, score #2 `(1.014, 5.56e-5)`, and shipped
  `(1.04, 5.7e-5)`; exact emitted/STA'd list; corrected old-point
  worst-case term under the four-surface definition.
- Coupling share: aggregate estimated-cap share
  `Σ κ·c_pf / Σ(α·w_pf + κ·c_pf)` per case-surface, old → new
  ≈ 0.245–0.269 → 0.453–0.485 (verify against joined JSONLs).
- Goldens/regression: short review-follow-up note with the fresh
  `placement_rc` residuals quoted in the `*_PLACEMENT` comments;
  floors/goldens unchanged; low-item dispositions (top-15 table,
  axis-guard rationale).
- Not run / caveats: actual emitted STA set; jpeg/no-STA and
  gitignored `runs/` caveats preserved.

Historical entries (`placement-rc-model`, `placement-tree-accuracy`,
etc.) stay append-only — do not rewrite them.

## `crates/grus-eda-core/src/sta/analysis/tests.rs`

Doc comments only, no tolerance/test-logic changes:

- `GCD_PLACEMENT`, `PICORV32_PLACEMENT`, `AES_PLACEMENT`,
  `IBEX_PLACEMENT` `Tol` doc comments: replace stale measured
  residuals with the fresh `(1.04, 5.7e-5)` values; keep floors;
  point the calibration record at `placement-rc-recalibrate` where
  it still cites only `placement-rc-model`.
- `test_aes_placement_rc_matches_opensta` and
  `test_ibex_placement_rc_matches_opensta` doc comments: same stale
  residual numbers quoted again — update to the fresh values.
- `PICORV32_PLACEMENT`: update the routed-extraction slack-delta
  clause from ~0.26 ns to the shipped-fit ~0.145 ns median.
- `JPEG_PLACEMENT` aliases `GCD_PLACEMENT`; jpeg's test stays
  `#[ignore]`d — no separate comment needed beyond what the alias
  inherits.

## Explicit non-changes

- `crates/grus-eda-core/src/sta/parasitics.rs` — constants and
  comments untouched (coupling share is clarified in the shard, not
  here).
- `tests/designs/emit_placement_tree_probe.py` — no `sweep` guard
  patch; the axis-guard disposition is documented in the shard.
- `Cargo.toml` / `Cargo.lock` — no version bump (docs/comments only,
  no behavior change).
- All golden/test data — no regeneration.
- `docs/e3-sta.md`, `docs/status.md`, `tests/designs/README.md` —
  no status/tolerance/catalog change; revisit only if the shard edit
  makes an existing sentence false (none expected).
