# placement-rc-model — documentation checklist

## `docs/e3-sta.md`

The E3.2 section documents the placement-RC rules and the status
table. Add a dated subsection (mirror `docs/e4-guides.md` §10.1's
shape) recording — shipped; revision-2.md item 2 also requires
correcting the Section 4 status-table rows that still describe
pre-calibration tolerances (`AES_PLACEMENT = AES_SPEF` etc.):

- The calibrated model: `α` isolated-wire scaling + `κ`
  density-proportional coupling over the leave-one-out per-GCell PD
  density field, with the final constants and the calibration record
  pointer (`docs/results/2026-12.md`).
- That the model is fitted to routed extraction, NOT to OpenROAD's
  `estimate_parasitics -placement` — `*.routed.spef` is the
  placement estimate (the filename lies); divergence from it is
  intentional.
- Which equivalence tests moved to `NEUTRAL` and which `*_PLACEMENT`
  tolerances were re-pinned, with the measured justification.
- If negative result: a short paragraph stating the measurement
  outcome and that the estimator is unchanged.

## `docs/results/2026-12.md` + `docs/results.md`

Full entry mirroring the guide-rc-model record (date, model,
constants, failed calibration legs, before→after tables, goldens,
determinism, fail-proof, acceptance verdicts, caveats) + index row.
Negative result gets the same structure minus the model/golden
sections.

Index mechanics (the rule that was missed — see revision-2.md item
1): the month-table entry count must equal
`rg -c "^#{2,3} 2026-" docs/results/YYYY-MM.md`, and a latest-entry
bullet for the new shard entry must be prepended in the **same
commit** as the shard entry. Shipped state: shard entry at
`docs/results/2026-12.md:14015` (2026-12-23), index still reads 112 —
must become 113 with the bullet.

## `docs/status.md`

E3 row: update only if the placement-RC story changes — e.g., if the
calibrated model measurably improves the placement-RC-vs-routed
residual, say so; if tolerances widened, the "within documented
floors" phrasing already covers it but the floor values' provenance
should be traceable to the shard.

## `tests/designs/README.md`

Only if the new script/goldens need a provenance line — check whether
it catalogs per-design artifacts; add `*.placement.ours.spef` /
`*.placement.model.caps.txt` if the file enumerates them.

## `Cargo.toml`

`[workspace.package] version` patch bump in the same commit as the
behavior change (0.x convention). Measurement-only negative result:
no functional change → no bump unless the shard commit convention
says otherwise.
