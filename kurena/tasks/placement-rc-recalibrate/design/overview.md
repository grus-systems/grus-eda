# placement-rc-recalibrate — design overview

Ship the better PD `(α, κ)` optimum that `placement-tree-accuracy`
found but correctly did not ship: the committed wider-grid sweep
scores `pd @ (1.04, 5.7e-5)` at 0.1383 vs the shipped
`CALIBRATED = (1.4, 3e-5)` at 0.1468 on the identical score and
population, and the Q3 STA leg already measured the consequence —
picorv32 median slack error 0.145 ns vs 0.261 ns
(`docs/results/2026-12.md` `placement-tree-accuracy`, 2026-12-23
entry). This ticket refines the sweep around that valley, ships the
winner as `PlacementCapModel::CALIBRATED`, regenerates the pinned
goldens, and records before/after evidence. Topology stays PD
(measured closed); no estimator-structure, density-field, guide, or
census changes.

## Evidence

- `PlacementCapModel::CALIBRATED`
  (`crates/grus-eda-core/src/sta/parasitics.rs:194`) is the single
  constant site: `{wire_cap_scale: 1.4, coupling_kappa: 3e-5}`.
  `estimate_placement_parasitics` (`parasitics.rs:469`) feeds it to
  `estimate_placement_parasitics_kind` with
  `PlacementTreeKind::SHIPPED = Pd`. `NEUTRAL = {1.0, 0.0}` is
  `#[cfg(test)]`-only and untouched.
- Consumers of the shipped constants: `grus-eda sta|power|irdrop
  --parasitics "placement RC"` (`crates/grus-eda/src/main.rs:1519,
  2534, 2703`) and CTS `measure_root`
  (`crates/grus-eda-core/src/cts/tree.rs:463`).
- The committed harness is `tests/designs/emit_placement_tree_probe.py`:
  `join` produces per-net `{wl_dbu, w_pf, c_pf}` + routed-truth joins
  (`joined.*.jsonl`); `calibrate` scores the fixed coarse+refine
  grid; `report` prints Q2 cap-ratio spreads at own-fit and
  `pd@shipped`; `sta <design> <ctor>` diffs per-endpoint slack of an
  emitted SPEF vs routed SPEF (gcd + picorv32 only — jpeg stays
  excluded, OpenSTA #582). The score is `_case_score`: mean over the
  four case-surfaces {gcd, picorv32, jpeg.ours, jpeg.ref} of
  `|ln median| + |ln total|` on `routed_cap/(α·w_pf + κ·c_pf)`.
- `w_pf`/`c_pf` are α/κ-free coefficients — the estimate dump
  (`placement_tree_probe_dump`) is constant-independent, so the
  joined population is identical before and after the flip.
- The emit test (`placement_tree_probe_emit`,
  `sta/analysis/tests.rs:8468`) writes `<d>.<ctor>.placement.spef`
  at `calibration.json`'s per-ctor fit **plus** `pd-shipped` at Rust
  `CALIBRATED` — running it *before* the flip yields both the
  before (`pd-shipped` = old constants) and after (`pd` = promoted
  refined winner) SPEFs from one invocation.
- Prior-ticket anchors that must reproduce: `pd @ shipped`
  slack deltas gcd 0.008755 / picorv32 0.261224 ns; join counts
  gcd 269 / picorv32 6,744 / jpeg 46,568; calibrate's pd winner
  (1.04, 5.7e-5) @ 0.1383.
- Inputs verified present in this worktree (worktree_seed copies
  `tests/designs/`): gcd/picorv32/jpeg placed DEFs + SDCs,
  `*.rcx.spef`, `*.routed.def`; jpeg routed surfaces + upstream
  routed DEFs under sibling `../jpeg-guide-accuracy-probe/`.
  `runs/placement-tree-probe/` artifacts are gitignored and absent
  here — the dump→join→calibrate chain must be rerun.

## Key design drivers

1. **The score and population are already committed — reuse them
   verbatim.** The refined sweep calls the same `_case_score` over
   the same `joined.*.jsonl` cases; only the grid bounds are new.
   The sweep driver is added as a `sweep` subcommand to the
   committed probe (additive — `join`/`calibrate`/`report`/`sta`
   behavior and artifacts unchanged) so the constants' provenance
   is rerunnable "as written" per AGENTS.md §7.
2. **Ordering constraint: emit before flip.** `pd-shipped` SPEFs
   read Rust `CALIBRATED` at emit time; the before/after STA and
   cap-spread evidence must be captured while `CALIBRATED` still
   holds the old constants. Everything else (dump/join/calibrate/
   sweep/report/sta-on-SPEF) is constant-independent or
   Python-only.
3. **Winner = argmin of the committed score**, promoted into
   `calibration.json` so `emit`/`report`/`sta` consume it — unless
   the per-case guardrail (jpeg/gcd non-regression) forces a
   documented divergence, which acceptance explicitly allows.
4. **Goldens move only where caps are pinned.** The caps.txt
   goldens and `gcd.placement.ours.spef` pin exact cap values and
   must regenerate in the flip commit. `*_PLACEMENT`/`*_CTS`
   tolerances and possibly `gcd.cts.ours.def` move only if
   measured residuals/decisions move — re-pin to measured values,
   never loosen without a named cause.

## Direction

- **Step A (harness, no production change):** add `sweep`
  subcommand to `emit_placement_tree_probe.py`; regenerate the
  gitignored probe artifacts (dump → join ×4 → calibrate); run the
  refined PD sweep; promote the winner into `calibration.json`.
- **Step B (evidence, still no production change):** `emit` →
  `sta`/`report` before/after legs; collect the shard tables.
- **Step C (ship):** flip `CALIBRATED` (+ probe mirror constant),
  `Cargo.toml` patch bump, regenerate placement goldens, run
  verify lanes, re-pin what measurably moved, fail-proof breaks,
  determinism check — one commit; docs/shard in the same or a
  paired commit per steps.md.

## Scope decisions

- **PD stays shipped.** `PlacementTreeKind::SHIPPED`, topology,
  resistors, pin-attach, density field, and estimator structure
  are untouched — only two f32 literals and their comments move.
- **`emit_placement_tree_probe.py` is extended, not
  invalidated.** New `sweep` subcommand + the `CALIBRATED` mirror
  constant update (required for `report`'s `pd@shipped` column to
  keep meaning "actually shipped"). `join`/`calibrate`/`report`/
  `sta` semantics and the committed join anchors are unchanged;
  `emit_placement_rc_probe.py`/`emit_flow_probe.py`/census JSONs
  are not touched.
- **jpeg has no STA leg** (OpenSTA #582, same exclusion as every
  prior ticket): jpeg non-regression evidence is the cap-ratio
  spread/median/total columns, stated as such in the shard.
- **No CLI/env-var knob.** The refined constants ship as literals;
  the sweep tooling stays probe-side.
- **NEUTRAL bit-exact.** `#[cfg(test)]`-only constant; none of the
  OpenROAD-equivalence tests (`*_vs_spef_*`, cap arm of
  `test_pd_edge_multiset_vs_placement_spef`,
  `test_placement_vs_spef_sta_agree`) change behavior.

## Doc map

- `sweep.md` — refined-sweep design: harness reuse, `sweep`
  subcommand spec, grids, promotion, winner/guardrail rule.
- `evidence.md` — before/after measurement plan and the shard
  table requirements.
- `tests.md` — affected-test inventory, golden regeneration,
  re-pin policy, fail-proof, verify lanes, determinism.
- `docs.md` — documentation checklist.
- `steps.md` — ordered work sequence with gates and commit plan.

## Files

Expected implementation touch set (repo-relative):

- `crates/grus-eda-core/src/sta/parasitics.rs` — `CALIBRATED`
  constants + doc comments.
- `tests/designs/emit_placement_tree_probe.py` — `sweep`
  subcommand + `CALIBRATED` mirror update.
- `Cargo.toml` — `[workspace.package]` patch bump (same commit as
  the behavior change).
- `docs/results/2026-12.md` — dated `placement-rc-recalibrate`
  entry (refined sweep table + before/after + verdicts).
- `docs/results.md` — month count + latest-entry bullet (same
  commit as the shard entry).
- `docs/e3-sta.md` — cap-model constants text + calibration record
  pointer + status-table rows if tolerances re-pin.
- `docs/status.md` — E3 dated note.
- `crates/grus-eda-core/src/sta/analysis/tests.rs` — `*_PLACEMENT`
  `Tol` re-pins/comments **only if** measured residuals move.
- `crates/grus-eda-core/src/cts/mod.rs` — `CtsTol` /
  `*_CTS_SKEW_ABS_NS` / `CLK_PIN_SANITY_*` re-pins **only if**
  measured.
- `tests/designs/gcd/gcd.placement.ours.spef` — regenerated.
- `tests/designs/gcd/gcd.placement.model.caps.txt` — regenerated.
- `tests/designs/picorv32/picorv32.placement.model.caps.txt` —
  regenerated.
- `tests/designs/gcd/gcd.cts.ours.def` +
  `tests/designs/gcd/gcd.cts.ours.report.json` — regenerated
  **only if** CTS decisions move.
- `tests/designs/README.md` — verify only; expected no change.
