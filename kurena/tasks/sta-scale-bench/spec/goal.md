# sta-scale-bench: STA wall-time vs cell count on latch-heavy designs

The STA stage targets ~100k cells eventually. sys-scale designs
(~0.9 mm², tens of thousands of cells) are plausibly in range —
but the timing graph's latch-borrowing iteration is a suspected
hotspot that no public design exercises (real designs carry ~1
latch total; see `sta-latch-parasitic`). Before claiming a
scale bound, measure `grus-eda sta` on latch-heavy netlists at
increasing size and name where the wall actually goes.

## Scope

1. **Generate latch-heavy netlists at scale.** Synthesize via
   the repo's existing flow (yosys → `*.synth.json` → DEF —
   check `tests/designs/*/generate_ref.sh` / synth artifacts for
   the committed path) a family of designs that are
   latch-dominated: e.g., `always_latch` arrays / latch-chain
   pipelines / register-file-style cells mapped to
   `dlxtp`/`dlxtn`/`dlxb*`. Sizes spanning ~1k → ~50k+ cells if
   synthesis permits; record the actual counts achieved.
   Placement can stay ideal/legalized-cheap — this is an STA
   bench, not a P&R bench; state the DEF provenance honestly.
2. **Measure.** `grus-eda sta` wall time + peak RSS per size,
   zero-wire first (SPEF optional second leg if cheap). Phase
   split if the code has timers (`GRUS_*` env timing or add
   temporary instrumentation — commit it only if generally
   useful): graph build / arrival propagation / borrowing
   re-convergence / endpoint check.
3. **Identify the scaling law.** Is wall ~linear in cells,
   superlinear in latch count (borrowing iteration), or
   dominated by something else (net count, endpoint count,
   Liberty arcs)? Fit or name the exponent honestly; extrapolate
   to ~100k cells and state whether the target is in range —
   with the caveat that extrapolation is extrapolation.
4. **Borrowing hotspot check.** If latch-D re-convergence
   iterates, count iterations vs latch count; a per-iteration
   cost × iteration-count blowup is the failure mode to name.
5. **Record in `docs/results.md` + `docs/benchmarks.md`** —
   the scale table becomes the referenced bound for roadmap
   planning.

## Hard constraints

- Honest measurement: every number from an executed run;
  contended legs labeled; no extrapolated number presented as
  measured.
- Synthesized fixtures are test artifacts — commit the small
  ones, describe regeneration for large ones; do not commit
  50k-cell DEFs if a script reproduces them.
- If synthesis can't reach latch-heavy scale with sky130
  cells, say what blocked it and use the largest achievable —
  do not fake the ratio with non-latch cells.

## Files

- `tests/designs/` new synth fixture(s) + generation script
- `crates/grus-eda-core/src/sta/` only if a generally-useful
  timing/counter lands (else untouched)
- `docs/results.md`, `docs/benchmarks.md`
