# guide-rc-model — Overview

Correct the E4.4 guide-stage RC estimator
(`estimate_guide_parasitics` in
`crates/grus-eda-core/src/sta/parasitics.rs`) so per-net capacitance
matches routed-extraction reality instead of the LEF isolated-wire
formula alone. One production change in the guide path only, plus
calibration evidence from the committed probe harnesses on jpeg and
picorv32.

## Evidence (committed, this repo + probe runs)

The convicted defect is clock-capacitance under-modeling. Committed
census baselines:

- `tests/designs/jpeg/guide_optimism_probe_census.json` (ours chain,
  n=629 clock / ~42k signal nets): **cap_ratio_median 1.306 clock vs
  0.880 signal** — the guide overestimates signal caps and
  underestimates clock caps simultaneously, so no uniform inflation
  can fix it. res_ratio ~0.65–0.73 and via_ratio ~1.5–1.8 on both
  classes (topology residuals, not this ticket's target).
- `tests/designs/jpeg/guide_accuracy_probe_census.json`: jpeg.ours
  max-slack |error| median **41.55 ns** (n=4467); picorv32 guide_iso
  **0.919 ns** vs refval 1.877 ns.
- Routed SPEF decomposition (scratch analysis during planning on the
  sibling probe worktree's
  `tests/designs/jpeg/runs/guide-accuracy-probe/surfaces/jpeg/ours/routed/routed.parasitics.spef`,
  OpenRCX output — the same file step 0 of `steps.md` regenerates
  here): `*D_NET` caps split into node caps + coupling
  caps. Coupling is **~55% of routed cap** (clock 5.48/11.11 pF,
  signal 77.7/141.5 pF on the name-joined subset), and the share is
  **flat vs fanout** (~0.54–0.57 across all buckets) — fanout cannot
  shape the term; local wire density must. Routed **node** caps are
  only 0.55× (signal) / 0.72× (clock) of our guide caps — the LEF
  isolated-wire area+edge formula overestimates extracted ground cap
  by ~30–45%.
- Guide SPEFs emit **zero** coupling entries; vias contribute
  resistance only (no via-cap term exists anywhere in the estimator).

## Chosen direction (detail in `model.md`)

Replace the single isolated-wire cap term inside `guide_net_tree`
with three physically-shaped terms:

1. **Scaled isolated-wire cap** — `α · (cap_per_sq_um·w + 2·edge) ·
   len` on wire segments and pin-wire stubs, α ≈ 0.6–0.75 calibrated
   to extracted node caps (α < 1 is the measured correction, not a
   fudge: isolated-wire LEF values assume no neighbors).
2. **Via capacitance** — a fitted `C_via` per cross-layer via segment
   (post-`updateVias` zero-length segs) and per pin-attach conn→conn+1
   via, split half/half to endpoint nodes under the existing pi
   convention. Calibrated per *implied* via — the ~1.8× via-count
   undercount is absorbed into the constant on the cap side; the R
   side and topology are untouched (res_ratio guardrail preserved by
   construction).
3. **Density-proportional coupling cap** — `κ · len_um · ρ̂(l, cell)`
   per wire segment, where `ρ̂` is a leave-one-out local wire-density
   field computed in a pre-pass over **all** nets' guide boxes
   rasterized onto (layer, GCell). This is the shaping term: it adds
   cap where routing is dense (clock trunks, congested channels) and
   ~nothing in sparse regions — exactly the asymmetry the census
   demands. Fanout was ruled out by the flat coupling-share data.

Cap-only change: `edge_r_kohm`, self-loops, dead-component/lumped
semantics, `pin_node`, segment/via topology, SPEF writer, and the
placement-stage estimator (`build_net_tree` / `estimate_placement_
parasitics`) are all untouched. res_ratio and via-count ratio are
unchanged by construction; the results shard records them to prove
it.

## Scope decisions

- `estimate_guide_parasitics` signature unchanged — the density field
  is computed internally from the `net_boxes` argument already passed
  for all nets.
- No new `TechDb` fields: via cap and coupling are fitted model
  constants (LEF has no via-cap field); `tech_db.rs` stays untouched.
- Constants live as private consts/a small struct in `parasitics.rs`
  with doc comments citing the calibration record, matching
  `SPEF_STUB_RES_KOHM` precedent.
- The OpenROAD `-global_routing` per-net cap-equivalence gate
  (`guide_caps_match` tests) is **intentionally superseded** — see
  `tests.md` for the replacement invariants.

## Probe-oracle tension (resolved in `measurement.md`)

`emit_guide_optimism_probe.py` verifies the fresh guide SPEF
sha256 against `designs.jpeg.chains.*.surfaces.*.spef_sha256` recorded
in the committed `guide_accuracy_probe_census.json`. The spec forbids
changing probe harnesses and committed census JSONs, yet fresh
optimism legs require the new SPEF hash. Resolution: the accuracy
probe's `census` phase runs locally during measurement — it rewrites
the census **on disk** (uncommitted) with the fresh `spef_sha256`,
which the optimism probe then accepts as oracle. Before commit the
census file is restored (`git checkout --`), so the committed census
stays the "before" record and `git status` shows no census changes.
This mirrors the cts-drive-strength census-skip precedent; only the
*committed* file is protected, not the working copy during
measurement.

## Doc map

- `model.md` — the RC model: term formulas, density-field
  construction, leave-one-out rule, constant semantics, placement in
  `guide_net_tree`, edge cases.
- `measurement.md` — scratch calibration loop, probe run protocol
  (accuracy census → optimism artifacts/extract/compare), before/after
  metric extraction, results-shard entry contents.
- `tests.md` — unit/e2e test changes, golden regeneration inventory,
  tolerance re-pin rules.
- `steps.md` — ordered work sequence with per-step gates.
- `docs.md` — documentation checklist (e4-guides.md §10 rewrite is the
  substantive one).

## Expected touched paths

- `crates/grus-eda-core/src/sta/parasitics.rs` — density pre-pass,
  cap-term rewrite in `guide_net_tree`, calibrated constants, tests.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — `GCD_GUIDE` /
  `PICORV32_GUIDE` floor re-pins only if re-measured values require.
- `Cargo.toml` — workspace version patch bump (0.18.27 → 0.18.28).
- `docs/e4-guides.md` — §10 model description + calibration record.
- `docs/results/2026-12.md` + `docs/results.md` — before/after entry.
- `docs/status.md` — E4 row note (verdict stays user's call).
- `tests/designs/gcd/gcd.guide.ours.spef` +
  `tests/designs/gcd/gcd.guide.sta.reference.json` — regenerate and
  commit. The picorv32 counterparts
  (`picorv32.guide.ours.spef`, `picorv32.guide.sta.reference.json`)
  are **git-ignored** — regenerate locally for test freshness, they
  commit nothing (verified via `git check-ignore`/`git ls-files`).

Explicitly NOT touched: `tests/designs/*/guide_*_probe*.sh`,
`emit_*_probe.py`, any committed `*_census.json`, `runs/` artifacts,
`tech_db.rs` (unless calibration unexpectedly demands a tech
constant — record why if so).
