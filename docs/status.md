# Status (`docs/status.md`)

The single source for the current status of each stage: what passes, what is partial, and
what is failing with a named cause. Detailed tolerances and mechanisms live in the stage
documents (`docs/e*-*.md`); measurement evidence lives in the monthly logs indexed by
[`results.md`](results.md).

Last updated: 2026-12-15. This is a documentation restatement of evidence already recorded
through 2026-12-10 / v0.18.20; no new measurements were run for this rewrite.

## State definitions

- **PASS** — the current reference-check criteria pass on every in-scope input. Explicit
  scope exclusions are allowed only when they are named here and in the stage document.
- **PARTIAL** — a useful subset passes, but at least one input, criterion, or test remains
  unmet or ignored with a named residual.
- **FAIL(named)** — a required criterion or the stage's practical purpose is not met. The
  cause may be understood and named, but the stage is not done.

A named residual is evidence, not a completion state. Do not use “DONE with named residuals”
as a status. When updating this file, keep each stage to a few lines and put ticket-level
detail in the relevant monthly results shard or `kurena/tasks/`.

## Reference-check criteria

| stage | what | checked against | pass criterion |
|---|---|---|---|
| E0 | core readers for Liberty (NLDM tables), LEF, DEF, Yosys JSON (preferred) and gate-level Verilog; shared writers for DEF, SPEF, and route guides | OpenROAD and OpenSTA reports on the same files | cell, net, pin and row counts match on every test design |
| E1 | global-routing congestion estimate (usage ratio per GCell edge, from placed DEF) | OpenROAD `global_route` GCell usage map | per-edge usage-ratio map vs OpenROAD: Spearman ρ ≥ 0.60 and ≥ negative-control null + 0.15, hot-set (ratio ≥ 0.9) overlap ≥ 0.45; the gcd rank-order test stays as a smoke test |
| E2 | global placement (wirelength plus a density penalty) and Abacus legalization with local refinement | OpenROAD `global_placement` | OpenROAD's legalizer accepts the result; HPWL within 5% |
| E3 | static timing: arrival, slew, setup and hold — zero-wire, placement-based RC estimation, guide parasitics, and SPEF | OpenSTA | worst slack and every endpoint's arrival within 1% or 5 ps, with documented per-design floors |
| N7 | power estimation from VCD/SAIF switching activity | OpenROAD/OpenSTA `report_power` | microbenchmark and gcd group totals match within documented tolerances; unsupported annotation/`when` cases are counted |
| E4 | global routing to OpenROAD-format route guides, plus guide parasitics | OpenROAD `global_route` and `estimate_parasitics -global_routing` | guide overlap, per-net capacitance, and end-to-end guide STA meet the documented bounds |
| E5 | clock-tree synthesis | TritonCTS plus OpenSTA propagated-clock STA | insertion delay, skew, endpoint timing, and buffer census meet the documented bounds |
| E6 | guide-bounded detailed routing and routed DEF emission | Magic `drc(full)`, OpenROAD detailed routing, and antenna reports | routed DEF re-parses and is deterministic; every guided net is routed or proven impossible by OpenROAD on the same input; violations are zero or reproduced from the reference output; gcd has zero LEF-expressible violations |
| E7 | LEF-expressible DRC subset checker | Magic `drc` rule taxonomy and mutation fixtures | zero violations on clean public routed DEFs across the implemented rules; mutations flag exactly the expected rules |
| E8 | IR drop on extracted PDN meshes | PDNSim `analyze_power_grid` and OpenSTA per-instance power feeds | worst drop/bounce and per-instance voltages meet the documented bounds |
| E9 | reporting and usability: critical paths, clock-domain summaries, slack histograms, `--top` ergonomics | OpenSTA `report_checks` and endpoint goldens | path sequences, timing fields, partitions, and histograms match the documented goldens |

## Current status

### E0 — Readers — **PASS**

Cell, net, pin, row, and orientation-sensitive pin-position checks pass on the public test
designs; malformed-input strictness landed in F6. Named reader fallbacks remain documented
in `docs/e0-readers.md`; `picorv32` is used as an STA fixture rather than a full E0 design.

### E1 — Congestion — **PASS**

The per-edge usage-map gate passes on `aes`, `ibex`, `jpeg`, and `picorv32`; gcd remains a
rank-order smoke test. The picorv32 hot-set criterion is the recorded R9-relaxed 0.45 bound
(0.4698 measured), not the original 0.50 target.

### E2 — Placement — **PASS**

OpenROAD legality and HPWL within 5% pass on all five public designs. Initial
placement is iterative bound2bound (`placement::b2b`, RePlAce/ePlace-family)
since 0.18.26, replacing the star model that collapsed high-fanout nets onto
their centroid. picorv32 is inside the bound at +4.46% legalized HPWL versus
OpenROAD placement; aes and latchscale improved versus the star-model
baseline while jpeg sits at +0.54% (see `docs/results/2026-12.md`).

### E3 — Static timing — **PARTIAL**

Zero-wire STA passes on all five designs. SPEF and placement-RC STA pass on `gcd`,
`picorv32`, `aes`, and `ibex` within their documented floors. `jpeg` SPEF/placement-RC stays
ignored because the residual is the out-of-table extrapolation case confirmed upstream as
OpenSTA #582; that is a named scope exclusion, not a pass on jpeg.

2026-12-23 (`placement-tree-accuracy`, measurement-only): the placement-parasitics
per-net cap-ratio spread was tested against RSMT-greedy and RSMT-precise tree
constructors at per-constructor `(α, κ)` refits — Steiner topology is worse on every
measured surface, so the residual is now *measured* irreducible by constructor choice
at this modeling level (and the earlier "PD ≈1.44× routed wirelength" note was
corrected to ≈1.02). PD stays shipped; details in `docs/results/2026-12.md`.

2026-12-23 (`placement-rc-recalibrate`, v0.18.31): `CALIBRATED` re-fit on the
committed probe harness — shipped (α=1.04, κ=5.7e-5), the box-grid winner
re-confirmed inside the fine grid, chosen over the strict fine-grid argmin
(1.076, 5.9e-5) on a documented minimax + STA tie-break (score tied to 2e-6);
STA slack delta vs routed improves gcd 8.8→4.2 ps, picorv32 261→145 ps
median. Floors re-pinned only where measured residuals crossed (`GCD_CTS`
slack 0.34, `PICORV32_CTS` slew 0.36); `*_PLACEMENT` floors unchanged.

### N7 — Power estimation — **PARTIAL**

Microbenchmark, SAIF/VCD, and gcd group-total evidence passes; picorv32 total power at the
shipped 96-sweep operating point is within −0.11% of the OpenSTA feed. The estimator still
has named model residuals: zero-wire switching is low by about 1.7–2.1% on gcd, several cap-96
per-pin activity misses remain, cyclic fixed-point semantics diverge on the large picorv32
SCC, and non-driver `-pins` activity is per-net in our model but per-pin in OpenSTA.

### E4 — Route guides and guide parasitics — **PARTIAL** (E4.4 **FAIL(named)**)

Guide emission, overlap, capacitance, and OpenROAD read-back pass their documented gates, and
the delegation path into OpenROAD (`read_guides`, `estimate_parasitics`, `detailed_route`) is
verified. End-to-end guide STA still does **not** meet the strict criterion. After the island
and topology fixes the measured worst total guide-STA arrival error was 232.75 ps on gcd and
2.512 ns on picorv32; after the 2026-12-22 guide-rc-model recalibration below it reads
640.8 ps on gcd and 4.678 ns on picorv32 — larger against the OpenROAD reference precisely
because our guide RC now tracks routed extraction while the reference under-models it. The
regression floors (0.7/0.65 ns gcd, 4.8 ns picorv32) are guards, not passes. The remaining
cause is route-topology/guide-coverage divergence plus, since the recalibration, the
intentional RC-model divergence: our fully connected guide emission carries live distributed
RC where OpenROAD's guide leaves detour branches dead or lumped.

2026-12-22 (`guide-rc-model`, v0.18.28): the guide-parasitics cap model was recalibrated from
OpenROAD's `-global_routing` reproduction to routed extraction — `α = 0.36` isolated-wire
scale plus a `κ = 1.15e-4` per-(layer, GCell) density-coupling term, all resistors/topology
unchanged. Fresh accuracy-probe legs: median |max-slack error| vs our own routed STA improved
jpeg 41.55 → 18.98 ns and picorv32 0.919 → 0.210 ns; the OpenROAD-chain controls are
bit-identical. The `*_GUIDE` STA floors widened because our guide RC now intentionally
diverges from OpenROAD's `-global_routing` estimate (which under-models routed caps) — the
E4.4 gate compares against that reference, so the residual grew even as routed-extraction
accuracy improved. Evidence: `docs/results/2026-12.md` `guide-rc-model`.

### E5 — Clock-tree synthesis — **PARTIAL**

Insertion delay and skew pass on gcd and picorv32 after clock-tree balancing and
wire-severity drive-strength sizing (v0.18.27 — jpeg arrival stdev 16.69 → 13.35 ps,
slope 0.298 → 0.173 ps/µm; picorv32 spread 42.2 → 35.3 ps, inside the reference's own
36.2 ps). Per-endpoint propagated STA is still outside the strict bound on part of the
endpoint set; the residual is the named tree-shape latency-level shift (~17 ps mean on
picorv32, was ~28 ps) plus a smaller engine axis on picorv32 resetn-launched paths.
The drive-strength tradeoff is now fully priced (`cts-latency-preserve`,
2026-12-21): the ~25 ps picorv32 `lat_min` cost is leaf-input capacitance loading
trunk outputs, jpeg's win needs leaf+trunk strong while picorv32's latency needs
leaf weak, and no level-uniform geometry gate separates the two designs' leaf
groups — strength-selective refinement measured closed, rule unchanged.

### E6 — Detailed routing — **FAIL(named)**

The emitted DEF is deterministic and gcd is clean across the implemented LEF-expressible DRC
subset, but the router does not meet its practical purpose. Default picorv32 routing leaves
1,814 of 6,744 guided nets unrouted (about 27%); the quality posture leaves 752 nets
unrouted in the post-B1 measurement of its explicit-flag equivalent (`--preset quality` is
sugar for those flags), at 3.6–7.3× runtime, and jpeg remains thousands of nets unrouted even
after long runs. Recent
measurement tickets found zero unrouted headroom and a structural met1-access/hull-mask cause;
there is currently no evidence-backed incremental fix.

### E7 — DRC subset — **PASS** (subset scope only)

The implemented 50-rule LEF-expressible subset has zero violations on clean public routed DEFs
and mutation fixtures flag exactly the expected rules. `magic_only` rules remain explicitly
out of scope. Antenna checking is an additive sibling report, not part of the subset pass
claim; the antenna gap on our E6 output is diffuse and remains named.

### E8 — IR drop — **PASS**

The PDN mesh/sparse-solve gate passes on gcd and picorv32, including the strict per-pin bound
on both rails when fed the OpenSTA per-instance power map. End-to-end accuracy still depends
on the N7 power estimator; that residual is tracked under N7 rather than hidden in E8.

### E9 — Reporting / usability — **PASS**

Critical-path traces, per-clock summaries, slack histograms, `--top` ergonomics, and the SDC
example surface match their documented OpenSTA goldens.

## Current follow-ups

1. **E6 freeze**: the supported routed-DEF path is explicit guide delegation into
   OpenROAD `detailed_route` (not a single bundled `grus-eda` subcommand). The native
   router remains a frozen research implementation; any future rebuild needs a separately
   approved, deadline-bounded architecture decision.
2. **E4 gate reframing decision**: the 2026-12-21/22 probe series falsified the original
   framing — guide overlap with OpenROAD is orthogonal to predictive accuracy (jpeg
   overlap 0.032 while our guide predicts routed slack ~2x better than OpenROAD's own
   guide, `guide-accuracy-probe`), and the capacitance optimism is fixed (`guide-rc-model`,
   v0.18.28). What remains is not topology convergence but two named open items: (a) the
   E4.4 gate still compares against OpenROAD's `-global_routing` estimate, which is now
   measured to under-model routed caps worse than ours does — decide whether the gate
   should be rebased onto routed-extraction agreement or stay a documented intentional
   divergence; (b) the residual accuracy axes against routed truth: resistance
   under-modeling (routed/guide res ratio ~0.65, upper-layer escape unmodeled) and the
   per-net tail on dense large nets. The placement-side parasitics arc is closed:
   capacitance calibrated (v0.18.30/31), constructor choice measured irreducible
   (`placement-tree-accuracy`), constants level declared exhausted — further gains there
   require congestion-aware length modeling, not better constants.
3. **E3 jpeg**: decide whether the OpenSTA #582 out-of-table class is a permanent documented
   exclusion or whether a bounded model-extension experiment is justified.
4. **E5 latency level**: construction-time *drive-strength* sizing shipped in v0.18.27
   (wire-severity gate admits `root_buf` for long segments; uniform strong leaf drive —
   bought ~11 ps of the picorv32 level shift, 28 → 17 ps mean). `cts-latency-preserve`
   priced the cost side: ~25 ps of picorv32 `lat_min` is strong-leaf input capacitance
   (7.9 fF vs 4.2 fF) loading trunk outputs, non-additive with trunk strength; jpeg's
   stdev needs trunk strong and slope needs leaf strong, picorv32 latency needs leaf
   weak — and no level-uniform tau/µm gate separates the designs' leaf groups, so
   strength-selective refinement is measured closed. The remaining level shift is a
   different operator — uniform level padding or topology work; sibling dummy
   equalization is self-limiting.
5. **N7 activity model**: the large-SCC combinational probability/sensitivity model and the
   per-pin versus per-net activity-override difference remain open.
