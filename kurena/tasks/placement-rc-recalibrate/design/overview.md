# placement-rc-recalibrate — design overview (revision 2)

Revision 2 scope: the recalibration itself already landed
(`5f87ad9` sweep subcommand, `a66de32` constants + goldens + shard
entry). Human review rejected only documentation/auditability
defects. This design covers the follow-up: make the non-argmin
shipment decision auditable, refresh stale tolerance-comment
provenance, and dispose of the low-severity review items — with **no
sweep re-run, no constant change, and no committed golden
regeneration**.

## Current state

- `PlacementCapModel::CALIBRATED` is already
  `{wire_cap_scale: 1.04, coupling_kappa: 5.7e-5}`; `NEUTRAL` is
  unchanged. The probe mirror `CALIBRATED` in
  `tests/designs/emit_placement_tree_probe.py` matches.
- The committed shard entry (`docs/results/2026-12.md`,
  `placement-rc-recalibrate`) records box/fine sweeps, the strict
  fine-grid argmin `(1.076, 5.9e-5)`, and the shipped box winner
  `(1.04, 5.7e-5)`. Its tie-break table leaves the argmin's STA
  columns blank while the prose is ambiguous about which candidates
  were emitted and STA'd — the review's Medium #1.
- `GCD_PLACEMENT` / `PICORV32_PLACEMENT` / `AES_PLACEMENT` /
  `IBEX_PLACEMENT` doc comments in `sta/analysis/tests.rs` — plus the
  aes/ibex `placement_rc` test-fn docs that quote the same numbers —
  still cite residuals measured under the old `(1.4, 3e-5)` constants
  — the review's Medium #2. Floors did not move; only the
  measured-value provenance is stale.
- Low items to dispose of in the same edit: coupling-share wording,
  `sweep` axis-guard robustness, and the top-10/top-15 audit table.

## Evidence

- Probe artifacts needed for the audit already exist under
  `tests/designs/*/runs/placement-tree-probe/` (gitignored):
  `joined.*.jsonl`, `calibration.pd.sweep.box.jsonl`,
  `calibration.pd.sweep.fine.jsonl`, emitted `*.placement.spef`, and
  `sta.*.json`. **Do not** rerun dump/join/calibrate/sweep.
- The fine-grid JSONL already contains every scored point; the
  top-15 table and per-case terms are derived from it plus the
  committed `_load_joined_cases` / `_ratio_stats` helpers — no new
  measurement infrastructure.
- The strict argmin `(1.076, 5.9e-5)` can be emitted/STA'd without
  code changes: temporarily point the gitignored `calibration.json`
  `pd` entries at that point, run the existing
  `placement_tree_probe_emit` test, run `sta gcd pd` / `sta
  picorv32 pd`, then restore `calibration.json` from backup. This is
  the review's preferred fix for Medium #1.
- `*_PLACEMENT` residuals can be re-measured host-side: release
  `grus-eda sta --parasitics placement --json` on each placed DEF,
  compared against the committed `<design>.sta.reference.json`
  `placement_rc` block. Cross-check the comparator's relative diffs
  against `cargo test -p grus-eda-core --lib
  placement_rc_matches_opensta -- --nocapture` so the comment numbers
  carry the same semantics as `compare_design_files`.

## Key design drivers

1. **Auditability over new measurement.** The only new runtime
   evidence is the missing argmin STA leg and the comment-provenance
   residuals. Everything else is formatting/correction of records
   already on disk.
2. **No behavior delta.** The committed diff must be docs + Rust
   doc comments only. `CALIBRATED`, tolerances, goldens, Cargo
   version, and probe script semantics stay untouched.
3. **Define the tie-break metric explicitly.** "Worst case term"
   means `max` over the four `_case_score` case-surfaces of
   `|ln median| + |ln total|`; state that in the shard and use it
   consistently for the old point, ridge top, argmin, and shipped
   point.
4. **Comments must match the shipped constants.** Every
   `*_PLACEMENT` measured-residual sentence names the constants it
   was measured under (`1.04, 5.7e-5`) or is rewritten; no floor
   changes.

## Direction

- **Step A (sweep audit):** derive the fine-grid top-15 score /
  worst-case table from existing JSONL; emit + STA the strict argmin
  through the gitignored `calibration.json` path; fill the tie-break
  table with no blank STA cells for emitted candidates.
- **Step B (STA residual provenance):** re-measure the four
  non-ignored `placement_rc` comparisons under the shipped constants,
  validate against the Rust test's printed relative diffs, and update
  the `*_PLACEMENT` doc comments.
- **Step C (docs commit):** amend the existing shard entry (same
  dated entry — no new monthly entry, no `docs/results.md` index
  change), fix the low items in prose, run verify lanes, commit.

## Scope decisions

- **Constants stay `(1.04, 5.7e-5)`.** This follow-up does not
  revisit the ship decision unless the new argmin STA leg contradicts
  the recorded rationale; if it does, stop and escalate rather than
  silently changing constants in a docs fix.
- **Goldens stay untouched.** `gcd.placement.ours.spef`,
  `*.placement.model.caps.txt`, CTS DEFs/reports, and all
  `*.reference.json` files are not regenerated. The argmin emit uses
  only gitignored `runs/` SPEFs.
- **jpeg stays excluded from STA** (OpenSTA #582). Its evidence
  remains cap-ratio/score terms; say so where the table could imply
  otherwise.
- **Sweep axis guard: document, don't patch.** `_grid_axis` rejects
  malformed arity, non-numeric bounds, non-positive step, and
  inverted ranges, and the 20k-point cap bounds the committed
  invocations — but it does not reject NaN (all comparisons false)
  and the cap is checked only after `_axis_values` materializes the
  axes, so a degenerate tiny step could still expand unboundedly.
  That residual gap is a probe-robustness nit on a manual internal
  harness, not an audit defect — record the disposition (including
  the gap) in the shard rather than expanding a docs follow-up into
  harness code.
- **Coupling share: define the metric in the shard.** Quote the
  aggregate estimated-cap share
  `Σ κ·c_pf / Σ(α·w_pf + κ·c_pf)` per case-surface (old → new
  ≈ 0.245–0.269 → 0.453–0.485) instead of the ambiguous "~25–27% →
  ~45–49%" phrasing; no `parasitics.rs` comment change required.
- **Top-10 → top-15 audit table.** The shard already claims the
  ridge top is within ~2e-6 for 15 points; publish the fine-grid
  top-15 with score + worst-case term so the minimax claim is
  checkable. STA columns appear only in the separate emitted-
  candidate table.

## Doc map

- `sweep.md` — audit-table derivation and the gitignored argmin
  emit/STA procedure.
- `evidence.md` — residual re-measurement plan and shard table
  requirements.
- `tests.md` — affected-test inventory, no-regen policy, verify
  lanes.
- `docs.md` — documentation checklist.
- `steps.md` — ordered work sequence with gates and commit plan.

## Files

Expected implementation touch set (repo-relative):

- `docs/results/2026-12.md` — amend the existing
  `placement-rc-recalibrate` entry only.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — `*_PLACEMENT`
  `Tol` doc comments and the aes/ibex `placement_rc` test-fn docs
  only; no tolerance values or test logic.
- `tests/designs/gcd/runs/` — gitignored probe artifacts only
  (transient argmin emit/STA; `calibration.json` restored after).
- `tests/designs/picorv32/runs/` — same.
- `tests/designs/jpeg/runs/` — gitignored `calibration.json` only.
