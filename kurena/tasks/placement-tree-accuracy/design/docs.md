# placement-tree-accuracy — documentation checklist

## `docs/results/2026-12.md` — dated entry (unconditional)

`## 2026-12-XX — placement-tree-accuracy:` in the established
verbose format (mirror the `placement-rc-model` entry structure):

- Question restatement + constructor inventory (pd / rsmt-greedy /
  rsmt-precise; `RsmtPrecise` already exact ≤9 / heuristic above).
- **Q1 table**: per ctor × design × fanout bucket — n, median,
  mean, p10, p90 of `ctor_wl/routed_wl`; jpeg split ours/ref.
  Anchors: PD ≈ 1.44 committed fact; RSMT ≤ PD by construction.
- **Q2 table**: per ctor × design-surface cap_ratio distribution
  (median, p10, p90, max, p90/median) at per-ctor fitted (α,κ);
  plus `pd @ shipped CALIBRATED` and `pd @ own fit` reference
  columns; fanout-bucketed medians.
- **Calibration record**: fitted (α,κ) per ctor + score; grid
  provenance (ranges, refine steps); failed legs kept in the log.
- **Q3 table**: STA slack-error median/mean/p90 per ctor per
  design (gcd, picorv32); baseline anchor picorv32 PD median
  261 ps.
- **Q4 table**: estimator wall time per ctor (mean/p50/p99 per
  net, per design); `run_cts_with_tree` wall time per kind
  (gcd, picorv32) with `measure_root` call counts; shipped-path
  `cts.measure_root.parasitics` phase total.
- **Decision gate evaluation**: each of the four pre-registered
  criteria with measured values → verdict (switch / negative).
- If convicted: before/after spread + slack tables, runtime
  justification, golden-regeneration list.
- If acquitted: the negative-result statement — residual not
  reducible by constructor choice at this modeling level; what
  would be needed next (congestion-aware lengths, per-class
  models) as named follow-ups, not promises.
- What was not run (jpeg STA/CTS legs, jpeg ref surface if
  skipped), runtime notes, fail-proof breaks performed.

## `docs/results.md` — index

- Month table: 2026-12 entries count +1.
- Prepend latest-entry bullet for `placement-tree-accuracy`.

## `docs/e3-sta.md` — placement parasitics section (both branches)

- **Convicted**: document the shipped constructor, the new
  `PlacementTreeKind` mechanism (one `SHIPPED` const + kind-param'd
  engine), the recalibrated `CALIBRATED` values with fit
  provenance, and update the residual-error paragraph — the
  "PD-length error / topology guardrails freeze" language is now
  historical; state what the measurement showed and what residual
  remains.
- **Acquitted**: keep PD as shipped; rewrite the residual paragraph
  to record the measured negative result — all three constructors
  measured, spread/STA/runtime numbers summarized, conclusion that
  Steiner-family topology does not close the residual (points to
  the shard entry). The "topology guardrails freeze" claim becomes
  an evidenced statement, not an assumption.
- Either way: the cap-model formula section stays accurate
  (α·W + κ·C unchanged); add a sentence that W/C are per-constructor
  quantities and density is built over the emitted segments.
- `NetParasitics.pd_check_failed_nets` doc: PD-constructor-specific
  (0 under RSMT kinds) — code comment + any doc mention.
- `NetRcTree` W/C breakdown fields (if added): doc comment states
  they are the α-free/κ-free cap components (`total = α·wire +
  κ·coupling`) and that non-placement constructors (SPEF, guide)
  leave them at the analogous value or 0.

## `docs/status.md` — E3 row (conditional)

Factual line only, mirroring the guide-rc-model precedent: if the
verdict changes how the named placement-parasitics residual reads
(convicted → residual shrinks/recharacterizes; acquitted → residual
is now *measured* irreducible-at-this-level), add a dated sentence
under E3. Do not flip stage verdicts unilaterally.

## Code comments (parasitics.rs)

- `PlacementTreeKind` + `SHIPPED` + `estimate_placement_parasitics_kind`
  doc comments cite the shard entry date and the measurement that
  motivated the mechanism.
- `CALIBRATED` const comment: fit provenance (which ctor's lengths,
  which census fields) — update if constants change.
- `timing::phase("cts.measure_root.parasitics")` scope: one-line why
  (Q4 runtime attribution; no-op unless GRUS_PHASE_TIMING).

## Not touched

- `emit_placement_rc_probe.py`, `emit_flow_probe.py` — imports
  only, zero edits (spec: harnesses not invalidated).
- Committed census JSONs (`*_census.json`) — none.
- `congestion/` algorithm files — E1 untouched.
- `tests/designs/README.md` — only if a regenerated artifact's
  documented role/counts change (SPEF content changes but file
  role doesn't → likely no edit; check at implementation).
- `.github/workflows/`, `workflow.toml` — verify lanes unchanged.
