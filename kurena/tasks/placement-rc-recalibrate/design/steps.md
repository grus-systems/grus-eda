# placement-rc-recalibrate — steps (revision 2)

Docs/comments-only follow-up. Each step ends green before the next;
tracked diffs stay limited to the two files in overview.md `##
Files`.

## Step 0 — prerequisites (no edits)

- Confirm gitignored probe artifacts exist (do **not** regenerate):
  `calibration.pd.sweep.{box,fine}.jsonl`, `joined.*.jsonl`,
  `sta.<design>.pd.json` shipped-fit summaries, placed DEFs/SDCs,
  routed SPEFs.
- `cargo build --release -p grus-eda` and
  `cargo test --release -p grus-eda-core --no-run`.
- PDK at `$PDK_ROOT`/`~/.ciel` (`sky130_fd_sc_hd`).

## Step 1 — sweep audit tables (no emit yet)

- Run the committed-helper snippet in sweep.md: fine-grid top-15
  score/worst-case table + explicit terms for old `(1.4, 3e-5)`,
  score #2, strict argmin `(1.076, 5.9e-5)`, shipped `(1.04, 5.7e-5)`.
- **Gate:** shipped point is rank ~11 with the lowest worst-case term
  among the published ridge top under the defined four-surface
  metric; if the computed table contradicts the shard's current
  claims, fix the claims — do not rerun the sweep.

## Step 2 — argmin STA leg (gitignored artifacts only)

- Preserve shipped-fit `sta.gcd.pd.json` /
  `sta.picorv32.pd.json` aside; back up `calibration.json` ×3.
- Set `pd` = `(1.076, 5.9e-5)` in all three `calibration.json`;
  run `placement_tree_probe_emit` (release, ignored); run
  `sta gcd pd` + `sta picorv32 pd`.
- Restore `calibration.json` ×3. Optionally re-emit to leave `pd`
  SPEFs at the shipped fit — never re-run `sta` afterward.
- **Gate:** argmin `delta_max_slack_ns` medians recorded; if the
  argmin beats shipped on score **and** STA guardrails, stop and
  escalate (sweep.md decision rule).

## Step 3 — `placement_rc` residual provenance

- Run `grus-eda sta --parasitics placement --json` for
  gcd/picorv32/aes/ibex; compare to `placement_rc` reference blocks
  per evidence.md B.2.
- Cross-check relative diffs with
  `cargo test -p grus-eda-core --lib placement_rc_matches_opensta
  -- --nocapture` (all four green inside existing floors).
- **Gate:** every fresh residual is inside its current floor;
  otherwise stop — a docs follow-up must not re-pin.

## Step 4 — edit shard + comments

- `docs/results/2026-12.md`: apply evidence.md's required edits to
  the existing entry (top-15 table, tie-break table, coupling-share
  definition, review-follow-up note, caveat wording).
- `analysis/tests.rs`: update the four `*_PLACEMENT` `Tol` doc
  comments plus the aes/ibex `placement_rc` test-fn doc comments
  with the fresh `(1.04, 5.7e-5)` residuals; no value/logic changes.
- **Gate:** `git diff` shows docs + comment hunks only; no golden,
  constant, version, or probe-script diff.

## Step 5 — verify + commit

- Verify lanes: `cargo test --workspace --profile verify`,
  `cargo clippy --workspace --all-targets -- -D warnings`, plus the
  targeted `placement_rc_matches_opensta --nocapture` cross-check.
- Commit (English, Conventional Commits, agent trailer):
  `docs: Audit placement-rc tie-break and refresh placement
  tolerance provenance` — body lists the argmin STA leg, top-15
  audit table, fresh `*_PLACEMENT` comment residuals, and the
  explicit non-changes (no constants/goldens/version).
