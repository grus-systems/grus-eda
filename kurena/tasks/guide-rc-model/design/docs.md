# guide-rc-model — Documentation checklist

## `docs/e4-guides.md` — substantive rewrite (AGENTS.md §7.8: rule in
docs first, then code — the doc must match the shipped model exactly)

§10 currently documents the OpenROAD `-global_routing` reproduction
(topology claims remain true). Add a dated subsection (e.g. "§10.1
Routed-extraction-calibrated cap model, measured 2026-12-XX"):

- The three cap terms with formulas: `α·isolated-wire` (wire segs +
  pin stubs), `C_via` per implied cross-layer via (graph vias
  half/half, pin-attach conn→conn+1 vias on `cap_node`), and
  `κ·len·ρ̂(layer, cell)` density coupling with leave-one-out and
  per-layer die-mean normalization.
- The density field construction: shared `guide_box_segs` helper,
  `len/2` per endpoint cell, `gcell_xy` indexing, accumulation
  order.
- The calibrated constant values with one-line rationale each and
  the census numbers they were fit against (cite the results entry).
- Explicit statement: cap *values* now intentionally diverge from
  OpenROAD's `-global_routing` (which reproduces its own guide-RC
  model); the topology/segment/via/pin-attach semantics in §10 are
  unchanged. The e2e `guide_caps_match` gate is superseded by
  model-invariant bands + the probe harnesses.
- Note `lumped_flag` may flip on marginal nets (dead-cap fraction
  shifts) — approximation drift, same class as before.
- §11's "vs `guide_ours_spef` the RC model (e4-2)" axis description
  stays accurate; add a sentence that the RC axis now measures the
  corrected model.

## `docs/results/2026-12.md` — dated entry

`## 2026-12-XX — guide-rc-model:` in the established verbose format:

- Model summary + calibrated constants table (value, unit, what it
  was fit against).
- Before/after tables: accuracy medians (jpeg.ours 41.549684 → ?,
  picorv32.guide_iso 0.919488 → ?, ref chains as controls), optimism
  ratios (cap_ratio clock/signal/all, res_ratio, via_ratio/delta,
  wl_ratio), per-class and all-rows.
- Calibration iteration record: candidate constants tried → ratios
  (the failed legs stay in the log per AGENTS.md).
- Shaping evidence: per-net cap_ratio vs density bucket, or the
  correlation number — the demonstration that the correction is not
  uniform inflation.
- Explicit acceptance verdicts (all six criteria, pass/fail/named
  residual).
- What was not run / runtime notes (container surfaces ~80 s, inner
  loop timings).
- Fail-proof breaks performed.

## `docs/results.md` — index

- Month table: 2026-12 entries 111 → 112.
- Prepend the latest-entry bullet for `guide-rc-model`.

## `docs/status.md` — E4 row (conditional)

The E4.4 verdict is the user's call; add at most a factual line under
the E4 section recording that the guide RC model was recalibrated to
routed extraction on <date> with the measured slack-error delta —
only if it changes how the named residual reads. Do not flip stage
verdicts unilaterally.

## Code comments (parasitics.rs)

- Const doc comments cite the results entry date + the census fields
  they calibrate against.
- The density pass and leave-one-out get *why* comments (self-
  coupling is zero; density approximates neighbor coupling).
- `guide_caps_match` rewrite comment names the supersession and cites
  the results entry.

## Not touched

- Probe harnesses (`*.sh`, `emit_*.py`), committed `*_census.json`,
  `runs/` artifacts — spec non-negotiables.
- `tests/designs/README.md` — only if a regenerated artifact's
  documented counts/sizes change (check whether `guide.ours.spef`
  rows exist; SPEF content changed but file role didn't — likely no
  edit needed).
