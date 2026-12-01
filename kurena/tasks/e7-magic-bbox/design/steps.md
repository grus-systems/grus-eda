# e7-magic-bbox — implementation steps

One kurena ticket; steps are ordered commits within the run
(AGENTS §5/§6). Each step ends green on
`cargo test --workspace --profile verify` + clippy `-D warnings`
except step 2, which is script+artifact regen verified by its own
checks (Rust untouched). Version bump rides the first functional
commit.

## Step 1 — `drc::report::regions` merge + join module

- `crates/grus-eda-core/src/drc/report.rs`: add `pub mod regions;`
  (path `src/drc/report/regions.rs`).
- New `src/drc/report/regions.rs` per `api.md` + `merge.md`:
  `ErrorRegion`, `RuleRegions`, `RegionDelta`, `RegionReport`
  (derive `Serialize` on all four), `merge`, `merge_fragments`,
  `compare`; private `boxes_touch`, `components`, `iou`; reuse
  `report::first_paren_id`.
- `Cargo.toml` + `Cargo.lock`: workspace version `0.17.1 → 0.17.2`
  (patch — additive library feature on 0.x).
- Unit tests in `regions.rs` (`#[cfg(test)]`): see `tests.md` §unit.
- Commit: `feat: add per-rule DRC error-region merge and Magic join`
  with the trailer. This is the only step that bumps the version.

## Step 2 — regions reference artifact

- `tests/designs/generate_drc_ref.sh`: step-E `parse_magic` retains
  per-why bbox lists; emit `<design>.drc.regions.json` per
  `reference.md` (×5 conversion, `lef_expressible` filter, both run
  sections, plausibility assert); header comment documents it.
  **Do not touch the `out` dict** — golden bytes must not change.
- Seed `picorv32.routed.def` into the worktree (gitignored;
  copy from the main checkout — path in `reference.md`).
- Regenerate both designs with the committed script, exactly as
  written:
  - `tests/designs/generate_drc_ref.sh gcd tests/designs/gcd/gcd.routed.def`
  - `tests/designs/generate_drc_ref.sh picorv32 tests/designs/picorv32/picorv32.routed.def`
- Verify: `git diff` on both `*.drc.reference.json` **empty**;
  `git status` shows only the two new `*.drc.regions.json`; each
  artifact's `sanity_control` fragment count equals the golden's
  `sanity_control.magic_per_rule` for the same why.
- Commit: `test: emit per-rule Magic DRC region bboxes as reference
  artifact` — script + 2 JSONs. (The routed DEF stays untracked.)

## Step 3 — region join gate in `tests/drc.rs`

- New tests per `tests.md` §integration: clean-run all-zero join on
  both designs; `sanity_control` join on the replayed mutation
  (refactor the probe-DEF construction into a shared helper — the
  mutation block in `test_spacing_mutation_met2_probe` is the
  template); fragment-count cross-check vs golden; determinism;
  residual-class reporting printed for `docs/results.md`.
- Pin measured values after the first real run: `magic_regions`
  for `met2.2` is expected 2 (3 fragments → 2 components, verified
  by hand from the artifact); `ours_regions`/`matched`/IoU are
  measured then asserted with a comment naming the residual class
  per `join.md`. If measurement contradicts the +2-vs-3 evidence,
  that is a finding — stop and name it, do not adjust the merge to
  fit.
- Fail-proof: temporarily break `boxes_touch` (e.g., require strict
  overlap `a.xl < b.xh && ...`) → unit + integration tests red →
  restore (AGENTS E0 rule 7).
- Commit: `test: join per-rule DRC error regions against Magic
  listall artifact`.

## Step 4 — docs + close-out

- `docs/e7-drc.md`: new §19–§21 per `docs.md`.
- `docs/results.md`: dated entry with the real per-rule region
  table (copied from test output), residual classes named,
  runtimes.
- `docs/status.md`: E7 row — replace/extend the "bbox-level
  `drc listall` compare is the next step" note with what landed and
  the gate posture outcome.
- Commit: `docs: record DRC error-region join results`.

## Out of scope (named, not done)

- CLI `--json` region surface; mutation coverage beyond `met2.2`;
  `magic_only` region geometry; polygon-level (non-bbox) comparison;
  cross-design/per-OCC region joins.
