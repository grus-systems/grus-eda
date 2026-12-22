# Verification Results (`docs/results.md`)

Every comparison against the reference tools (`OpenROAD` and `OpenSTA` in `ghcr.io/librelane/librelane:3.0.16`) is recorded in this log, including runs that did **not** meet the target thresholds and the root cause identified.

## How this log is organized

The per-stage status (designs covered, tolerances actually used, known gaps) is in
[`status.md`](status.md), the single source for current status. The done criteria are in
`../README.md` and the Section 1 tables of `docs/e*-*.md`.

The chronological verification log is split by month so the index stays readable:

| month | entries | file |
|---|---:|---|
| 2026-11 | 169 | [`results/2026-11.md`](results/2026-11.md) |
| 2026-12 | 115 | [`results/2026-12.md`](results/2026-12.md) |

Rules for new entries:

- Append the entry to the file for its month, not to this index.
- Keep the date, design, reference-tool value, our value, difference, runtime, and what was
  not run. Failed or divergent runs stay in the log with their root cause.
- Update the month entry count and the latest-entry list below in the same commit
  (`rg -c "^#{2,3} 2026-" docs/results/YYYY-MM.md`).
- Ticket-level implementation detail belongs in `kurena/tasks/`; this log keeps the
  verification evidence and the decision needed to interpret current status.

## Latest dated entries

- 2026-12-23 — placement-rc-recalibrate: `PlacementCapModel::CALIBRATED` re-fit on the committed probe harness — refined-sweep winner (α=1.04, κ=5.7e-5) replaces (1.4, 3e-5), shipped over the strict fine-grid argmin on a minimax + STA tie-break; score 0.1468→0.1383, STA slack delta gcd 8.8→4.2 ps / picorv32 261→145 ps median (v0.18.31) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-23 — placement-tree-accuracy: PD vs RSMT-greedy vs RSMT-precise placement-parasitics constructors vs routed truth — Steiner topology does not close the cap-ratio spread (worse on all four surfaces), negative result, PD stays shipped; also corrects the "PD ≈1.44× routed WL" claim (measured ≈1.02) (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-23 — placement-rc-model: placement-parasitics cap model recalibrated to routed extraction — class-total cap ratio gcd 1.90→1.00, picorv32 2.17→1.13, jpeg-ours 1.95→1.05; STA slack delta gcd 151→9 ps, picorv32 1396→261 ps (v0.18.29) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-22 — guide-rc-model: guide-parasitics cap model recalibrated to routed extraction (α=0.36 wire scale + κ=1.15e-4 density coupling) — slack error jpeg 41.5→19.0 ns, picorv32 0.92→0.21 ns; clock cap ratio converges 1.31→1.03 while signal holds ~0.87 (v0.18.28) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-08 — n7-activity-golden: first per-pin OpenSTA activity golden on picorv32 — divergence tracks `still_moving` (H3), measurement-only ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-08 — n7-cyclic-iterate: OpenSTA per-pin activity lies on our iterate trajectory — `iteration-semantics`, `CYCLIC_MAX_SWEEPS` 512→96 ships (v0.18.18) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-08 — n7-residual-sweep: seven named N7 residuals measured against goldens — one bounded fix ships (activity seed precedence), v0.18.20 ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-09 — e7-antenna-refresh: ours routed DEFs regenerated at v0.18.20 — antenna surface measured, no version bump ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-09 — drt-antenna-attrib: picorv32 antenna gap decomposed per net — verdict diffuse, measurement-only ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-09 — drt-router-quality-scoping: picorv32 ours-vs-OpenROAD routing gap decomposed per mechanism class — verdict mechanism-named:layer-allocation, Phase B arms breach unrouted gate, measurement-only ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-10 — drt-met1-underuse: why ours underuses met1 vs OpenROAD — verdict mechanism-named:structural, Phase-B hull-unmask arm breaches unrouted gate, measurement-only ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-10 — `drt-met1-hull-penalty` — hull-interior met1 legal-but-costly penalty sweep (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — code-test-module-extract: CLI test module moved to `src/tests.rs` (structural only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — pdk-gf180-scoping: gf180mcuD tooling probe — acquisition + gcd synthesis/floorplan succeed end-to-end on branch A1 (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — pdk-gf180-reader-probe: grus-eda readers + zero-wire STA on gf180mcuD artifacts — all probes parse, STA endpoint set identical to OpenSTA (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — sta-analysis-test-extract: STA analysis test module moved to `sta/analysis/tests.rs` (structural only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — sta-min-period-reference: OpenSTA `minimum_period` fixture on patched sky130hd Liberty (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — sta-min-period-checks: Liberty `minimum_period` evaluated as an independent STA report family (v0.18.21) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-16 — pdk-gf180-min-period-recheck: gf180mcuD min-period row set matches OpenSTA `-violators` at 1 ns; strict is clean (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-17 — pdk-sky130-assumption-inventory: production sky130-assumption census — 566 production code hits all row-covered, 14 blocker rows named (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-17 — pdk-gf180-placement-probe: grus-eda `place` on gf180mcuD gcd completes; OpenROAD check_placement 0 violations, DPL no-op, HPWL −2.04% vs reference (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-17 — pdk-gf180-congestion-probe: `grus-eda congestion`/`route --layer-adjust 0.3` on the gf180mcuD gcd reference DEF vs OpenROAD `global_route` — grids match on all printed fields, guide overlap 0.949, ours guide carries 17 EST-0026 missing-route warnings (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-17 — pdk-gf180-drt-delegation-probe: OpenROAD `read_guides`+`detailed_route` on the grus-eda guide vs `global_route` baseline on gf180mcuD gcd — both exit 0, 291/291 nets, 0 DRC/antenna; delegated wirelength −2.13 %, vias −7 (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-18 — pdk-gf180-cts-probe: OpenROAD `clock_tree_synthesis` completes on gf180mcuD gcd (6 instances, 35 sinks, depth 2); as-is `grus-eda cts` exits 1 at buffer-macro resolution — `grus_buffer_resolution` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-18 — pdk-gf180-cts-quality-probe: both post-CTS DEFs through one identical analysis-only OpenROAD surface — skew −0.002251 vs −0.002444 ns, latency ~0.014 ns lower, TNS setup +2.72; ours DEF fails `check_placement` (DPL-0386, pins lack shapes) — `placement_illegal` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-18 — pdk-gf180-flow-integration-probe: maximal grus-eda chain place→cts→route→OpenROAD DRT vs pure-OpenROAD reference on gf180mcuD gcd — ours chain routes clean end-to-end (297/297 nets, 0 DRC/antenna, wirelength 9,043.1 µm), reference chain dies at `detailed_route` DRT-0073 — `drt_run` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-19 — pico-flow-integration-probe: maximal grus-eda chain place→cts→detailed_placement→guide→OpenROAD DRT vs pure-OpenROAD reference on sky130 picorv32 — both chains route end-to-end (6974/7041 and 6941/7008 nets, 0 DRC), `first_blocking_class: none`, ours DP displacement 0.0 µm vs ref 1704.3 µm (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-19 — pico-flow-ablation-probe: per-stage ablation of the picorv32 +20,282.66 µm wirelength gap via three recombined chains — grus guide *reduces* wirelength −4,965.145 µm, grus CTS costs +1,616.495 µm, placement+interaction residual +23,631.31 µm dominates; chain-refval drift 0/65 (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-19 — pico-placement-probe: chain-P (grus `place` → TritonCTS → OpenROAD DP/GR/DRT) on sky130 picorv32 — TritonCTS **accepts** the grus placement (`accepted: true`), place DEF reproduces byte-identically, routed wirelength main effect **+25,810.13 µm** vs committed chain-refval, pre-CTS per-net HPWL **+4.64 %** (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-20 — place-b2b-initial: iterative bound2bound initial placement replaces the star model (v0.18.26) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-20 — place-penalty-regime: RePlAce-style fixed density penalty evaluated and rejected — no factor converges all designs within the 5% HPWL bound, reverted (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-20 — jpeg-flow-probe: maximal grus-eda chain place→cts→detailed_placement→guide→OpenROAD DRT vs pure-OpenROAD reference on sky130 jpeg — both chains route end-to-end at 61,569 cells, `first_blocking_class: none` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — jpeg-cts-probe: grus-eda `cts` vs TritonCTS on identical committed inputs (sky130 jpeg + picorv32) scored on one `estimate_parasitics -placement` surface — ours builds shallower uniform-fanout trees with ~zero dummy loads and loses the arrival-spread comparison on both designs; skew delta sign-flips (+0.116 jpeg / −0.008 picorv32); `estimate_parasitics` proven propagation-state sensitive (in-CTS recheck delta=0.0 after fix); `first_blocking_class: placement_illegal` on ref legs only (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — jpeg-cts-variance-probe: WHERE clock arrival variance enters — wire geometry vs buffering, ours vs TritonCTS on identical inputs (sky130 jpeg + picorv32 control) — jpeg wire↔arrival coupling (edge stdev 1.27×, pin slope 4.8×) is design-specific and inverts on the control; all four DEFs byte-identical to sibling oracles, `first_blocking_class: placement_illegal` on ref legs only (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — cts-drive-strength: wire-severity interior buffer sizing ships (v0.18.27) — jpeg stdev 16.69→13.35 ps, slope 0.298→0.173 ps/µm; picorv32 spread 42.2→35.3 ps inside ref's own 36.2 ps; mixed leaf strengths measured harmful, uniform strong leaf drive is the keeper ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — cts-latency-preserve: insertion-latency/drive-strength tradeoff measured via 2×2 strength factorial + threshold scan on both probes — jpeg win needs leaf+trunk strong, picorv32 latency needs leaf weak, no level-uniform gate separates the leaf distributions; no dominating configuration, production code unchanged (negative result) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — jpeg-guide-accuracy-probe: guide-stage STA vs routed STA on hash-verified upstream routed artifacts (sky130 jpeg + picorv32) — grus guide+RC→SPEF predicts its own routed outcome better on both designs (median 41.6 vs 67.8 ns jpeg / 0.919 vs 1.877 ns picorv32) and even the other chain's routed outcome; 100% endpoint pairing, `first_blocking_class: none` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))
- 2026-12-21 — jpeg-guide-optimism-probe: guide-stage optimism decomposed into wirelength/vias/layer/RC on hash-verified upstream routed artifacts (sky130 jpeg, ours=grus vs ref=OpenROAD) — per-net WL ratio identical across engines (0.9386/0.9391) but ours guide implies met1/met2 only while routed escapes to met3+ (+0.0315 share); cap_ratio 0.888 vs 1.025; `first_blocking_class: none` (measurement-only) ([`results/2026-12.md`](results/2026-12.md))

## Older entry lookup

Use `rg "2026-MM-DD" docs/results/` or search for the ticket slug when looking for a specific
entry. Date prefixes are stable; entries were moved verbatim during the 2026-12-15 split.
