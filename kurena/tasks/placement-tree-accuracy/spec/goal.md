# placement-tree-accuracy: measure whether Steiner topology closes the residual placement-parasitics error

The placement-rc-model calibration closed the capacitance LEVEL error
but explicitly named the residual: per-net cap-ratio spread correlates
0.67 with the wire-length ratio — the PD-tree topology error is now
the dominant residual error axis of the placement-stage estimate. This
ticket measures whether switching the tree constructor reduces that
spread, and ships the switch plus mandatory recalibration only if the
measurement justifies it.

Public baseline facts (all committed in this repository):

- `docs/results/2026-12.md` placement-rc-model entry: after
  calibration (alpha=1.4, kappa=3e-5 over PD trees), picorv32 STA
  residual median is 261 ps and is explicitly attributed to
  PD-length error, "the topology guardrails freeze" it. Per-net
  spread is wide (jpeg p90 1.96 vs median 0.88 on cap_ratio).
- PD trees run ~1.44x LONGER than routed wire (routed/PD ratio
  ~0.69). Rectilinear Steiner minimum trees are by construction
  shorter than or equal to PD trees on the same points. Where routed
  length actually sits relative to RSMT length is unmeasured — that
  relationship decides everything in this ticket.
- Tree constructors ALREADY EXIST in the tree:
  `crates/grus-eda-core/src/congestion/rsmt.rs` implements
  `build_precise_rsmt_points` (optimal up to EXACT_MAX_DEGREE — the
  same guarantee class FLUTE provides, per the code comments) plus
  greedy/heuristic variants; `pdr.rs` implements the shipped PD
  constructor. `estimate_placement_parasitics_with_tree` (currently
  cfg(test)) already parameterizes the estimator over the tree
  builder for exactly this comparison.
- CRITICAL INTERACTION: the shipped cap calibration (alpha=1.4,
  kappa=3e-5) was fitted ON PD-TREE LENGTHS. Any topology switch
  changes lengths systematically (RSMT <= PD always) and therefore
  invalidates the calibration — recalibration against routed truth
  is a mandatory part of shipping a topology change, not an optional
  follow-up.
- RUNTIME CONSTRAINT: `estimate_placement_parasitics` is called
  per-trial inside CTS `measure_root`. Exact RSMT construction cost
  grows steeply with net degree (EXACT_MAX_DEGREE exists precisely
  because of this). Any topology switch must measure its runtime
  effect on the CTS-driven flows.
- E1 congestion ranking deliberately uses the greedy tree for
  OpenROAD-agreement reasons (documented E3.4 tie in the utilisation
  sweep) — the parasitics estimator choice is INDEPENDENT of that
  decision; do not touch E1.
- Measurement harness reuse: `tests/designs/emit_placement_rc_probe.py`
  (committed by placement-rc-model) is the calibration/comparison
  harness — reusable, not to be edited in ways that invalidate its
  prior outputs.

## Pre-registered questions (measurement first, no production change)

1. Per-net wirelength: distributions of PD/routed, RSMT-greedy/routed,
   RSMT-precise/routed length ratios on jpeg + picorv32 + gcd. Which
   constructor tracks routed length best, and does the answer depend
   on fanout bucket?
2. Cap-ratio spread: with the calibrated cap model re-centered per
   constructor (same alpha/kappa FITTED SEPARATELY for each, since the
   level is free to move), which topology minimizes per-net spread
   (p90/median, tail behavior) against routed extraction?
3. STA effect: placement-estimate-vs-routed slack error per
   constructor, same harness as placement-rc-model.
4. Runtime cost: wall-clock of each constructor in the estimator,
   including inside a CTS-driven flow.
5. The null hypothesis is live: if routed topology diverges from ALL
   Steiner-family trees because congestion detours dominate, no
   constructor wins and the correct outcome is a documented negative
   result — the residual is then irreducible at this modeling level
   and that fact is worth more than a forced switch.

## Direction (if measurement convicts)

- Switch `estimate_placement_parasitics` to the winning constructor
  (or a degree-dependent hybrid), recalibrate alpha/kappa against
  routed truth using the committed harness, document both the
  constructor choice and the new constants with rationale in the
  relevant docs.
- The parameterized-with-tree test infrastructure may be promoted or
  extended as needed.
- Implementations must be our own (OpenROAD BSD reading permitted;
  do not copy FLUTE or OpenROAD code).

## Pre-registered success criteria

1. The measurement (questions 1-4) is answered with numbers in
   docs/results monthly shard regardless of outcome.
2. If a switch ships: per-net cap-ratio spread AND slack-error spread
   improve materially at unchanged-or-better median level after
   recalibration; runtime cost in CTS-driven flows is measured and
   justified; gcd/picorv32 do not regress beyond noise.
3. If no switch ships (negative result): the evidence and reasoning
   are recorded, and the ticket closes measurement-only.
4. All regression tests pass; golden regeneration justified by
   before/after evidence; byte-determinism preserved.

## Non-goals

- No changes to E1 congestion tree choice or congestion ranking.
- No changes to guide-stage parasitics.
- No PD/RSMT constructor algorithm changes beyond what the switch
  requires (this is not a tree-algorithm-improvement ticket).
- No edits to committed census JSONs or invalidating edits to
  existing probe harnesses.

## Files

- `crates/grus-eda-core/src/sta/parasitics.rs` (estimator switch +
  recalibration if convicted)
- `crates/grus-eda-core/src/congestion/rsmt.rs` / `pdr.rs` (only if
  the switch requires constructor surface changes)
- `docs/results/` monthly shard (measurement tables)
- relevant docs (`docs/e3-sta.md` or wherever placement parasitics is
  documented)
- golden test data regeneration as needed
