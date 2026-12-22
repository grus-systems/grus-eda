# placement-rc-recalibrate — documentation checklist

## `docs/results/2026-12.md` + `docs/results.md`

New dated entry in the established verbose format (mirror the
`placement-rc-model` / `placement-tree-accuracy` entries):

- Header line `### <date> — placement-rc-recalibrate: <summary>
  (v0.18.31)` — version from the flip commit.
- Refined sweep provenance: both `sweep` invocations verbatim,
  point counts, runtime, winner + committed score, top-10 tables,
  relation to the prior entry's (1.04, 5.7e-5) @ 0.1383 finding.
- Before/after tables per evidence.md: cap-ratio spread
  (`pd@new` vs `pd@old` per case-surface) and STA slack deltas
  (gcd/picorv32 `pd-shipped` vs `pd`), jpeg cap-only caveat.
- Goldens/regression paragraph: which goldens regenerated, which
  `*_PLACEMENT`/`*_CTS` tolerances re-pinned to what measured
  values (or "none moved"), CTS audit result, power/irdrop audit.
- Determinism hashes, fail-proof breaks, acceptance verdicts,
  caveats/what-was-not-run.

Index mechanics (the rule from placement-rc-model revision-2):
month-table count must equal
`rg -c "^#{2,3} 2026-" docs/results/2026-12.md` (currently 114 →
115) and a latest-entry bullet prepended — **same commit** as the
shard entry.

## `docs/e3-sta.md`

The E3.2 cap-model block (~lines 401–425) is living documentation —
update in the flip commit:

- `α = wire_cap_scale` / `κ = coupling_kappa` values → the shipped
  winner.
- "fitted by an in-process `(α, κ)` sweep … optimum 0.1468" →
  describe the committed-harness refined sweep and its score;
  calibration record pointer → the `placement-rc-recalibrate`
  shard entry (keep `placement-rc-model` as the model's origin
  record).
- The `α > 1` note stays true only if the winner keeps α > 1 —
  rewrite the sentence to match the shipped constants' actual
  regime (if α lands ≤ 1, say so; do not leave stale prose).
- The tree-constructor paragraph's tail ("the refit above already
  buys picorv32 STA 0.261→0.145 … a separate ticket's question")
  → update tense: the recalibration shipped; cite the new entry.
- Section-4 status-table rows (`*_placement RC` lines ~545–554):
  update only where a `Tol` was actually re-pinned — new values +
  re-pin date, same style as existing rows.

## `docs/status.md`

E3 section: add a dated note in the style of the
`placement-tree-accuracy` paragraph — constants recalibrated to
the refined-sweep optimum, picorv32 placement-RC slack residual
improved (measured numbers), pointer to the shard entry. Only if
the residual description changes; the "within documented floors"
phrasing already covers re-pins.

## Code comments (flip commit)

- `parasitics.rs` `PlacementCapModel` doc comment (~170–178) and
  the `CALIBRATED` const comment (~192–197): update the calibration
  record pointer to the `placement-rc-recalibrate` entry; keep the
  `placement-rc-model` provenance line (it is the model's origin).
- `emit_placement_tree_probe.py`: module docstring `sweep` usage
  line; `CALIBRATED` mirror comment stays accurate (it names
  `PlacementCapModel::CALIBRATED` — value updated to match).
- `analysis/tests.rs` / `cts/mod.rs` re-pinned `Tol` doc comments:
  measured date + values + shard pointer, per existing style.

## `Cargo.toml`

`[workspace.package] version` `0.18.30 → 0.18.31` (patch —
recalibration/bug-fix class, same convention as
placement-rc-model's 0.18.29) **in the flip commit**.

## `tests/designs/README.md`

Verify only — the regenerated goldens are not new artifacts and
the per-design catalog does not enumerate
`*.placement.model.caps.txt`; expected no change.

## Historical entries

`docs/results/2026-12.md`'s prior dated entries are an append-only
log — do **not** rewrite `placement-rc-model` or
`placement-tree-accuracy` entries; the new entry supersedes them
by date and citation.
