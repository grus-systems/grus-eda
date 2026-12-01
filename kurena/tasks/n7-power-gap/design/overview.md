# n7-power-gap — Overview (revision 2)

## Goal

Close the N7 power-estimator total gap that dominated the E8 IR-drop
residual. The estimator change and its fixtures have already landed on
this branch (`e210527`, `8e38998`, `9f26cec`); `docs/results.md`
2026-12-01 records the decomposition and the E8 before/after. This
revision is the **review follow-up**: it retires the now-unneeded
picorv32 VGND named floor, runs the VCD-annotated gcd `report_power`
re-measurement that Entry 2 required, and writes down the accepted
picorv32 cyclic-iteration performance residual as a follow-up instead of
blocking on it.

## Landed state (measured, do not re-derive)

- `activity.rs::propagate` is two-phase: Kahn pass (with the measured
  `ff` `d_Q = min(d_D, f_clk)` clip) then `cyclic_fixed_point`
  Gauss-Seidel sweeps over grounded cyclic leftovers, capped at
  `CYCLIC_MAX_SWEEPS = 512`, with `cyclic_unconverged` diagnostics.
- `inst_feed_total_w` delta (`OpenSTA feed − ours`, positive = ours
  below OpenSTA): gcd `+72.5 % → +0.5 %`; picorv32 `+43.5 % → −17.4 %`
  (ours above OpenSTA on the sweep-capped iterates).
- `test_irdrop_matches_reference` and `test_irdrop_reference_power_axis`
  pass; picorv32 VGND `over_strict` went 146 → 0, so the strict
  `max(5%, 1 mV)` bound now passes everywhere.
- Microbenchmarks `mb`/`mbw`/`mba`/`mbs` goldens are green; the mbs
  fixture pins the grounded-loop / autonomous-cone rules.

## Review feedback being addressed

1. **`PICORV32_VGND_PIN_FLOOR_V` disposition.** The named 3.2 mV floor
   was earned on 2026-11-23 (146/10,205 VGND rows over the strict rule,
   max 3.164 mV). After the N7 fix the same diagnostic prints
   `over_strict=0`; the floor now absorbs nothing. The design rule is
   tighten-when-earned, never widen: remove the special case so picorv32
   VGND uses the strict bound like every other map, and record the
   lineage in `docs/results.md` / `docs/status.md` / `docs/roadmap.md`.
2. **VCD-annotated gcd `report_power` re-measurement.** The ~2 % group
   claim from the AP4/VCD entry must be re-verified on this branch, not
   assumed. Expected: bit-identical to the recorded ours table because
   all 269 gcd nets resolve `annotated`/`clock`, leaving zero
   `Default` candidates and a phase-2 early-out. Verify empirically from
   the run's `activity:`/`power:` lines and JSON diagnostics; if any
   `propagated`/`unknown` origin appears, the expectation failed and the
   actual numbers are recorded instead.
3. **picorv32 cyclic-iteration runtime.** The seconds-scale
   `estimate_power` cost (512 sweeps × ~6.6k candidates, ~23 s debug
   standalone `grus-eda power`) is acceptable for this ticket **only if**
   documented in `docs/results.md`. A worklist/early-exit iteration
   follow-up is named under N8/performance; it does not block this ticket.

## What this revision changes

- `crates/grus-eda-core/tests/irdrop.rs`: delete
  `PICORV32_VGND_PIN_FLOOR_V` and `pin_floor_v`; every per-pin bound is
  `max(5% |V_ref|, 1 mV)`. No solve, CSV, or golden changes — the emitted
  voltage maps are byte-identical; only the gate bound tightens.
- `docs/results.md`: append a dated review-follow-up entry with the
  floor lineage/disposition, the VCD annotated re-measurement (commands,
  verbatim outputs, ours-vs-OpenSTA deltas, phase-2 early-out evidence),
  and the runtime/follow-up note.
- `docs/status.md`: N7 residuals keep the picorv32 cyclic fixed-point
  overshoot and add the iteration-performance follow-up; E8 row drops
  the named floor and states the strict bound passes on both rails.
- `docs/roadmap.md`: item 3 / N8 record the follow-up measurements and
  the `perf-activity-cyclic` candidate.
- `Cargo.toml` / `Cargo.lock`: patch bump `0.17.2 → 0.17.3` in the same
  commit (the E8 gate contract changes even though no library API does).

## Explicit non-goals

- No further estimator algorithm change in this revision. The picorv32
  `−17.4 %` remainder is a named residual (cyclic fixed-point overshoot:
  iterates rise with sweep count; a 20k-sweep run totalled 1.9727e-2 W
  vs OpenSTA 1.4396e-2 W), not something to hand-tune here.
- No tolerance widening anywhere. The only bound movement is the VGND
  floor tightening to the already-documented strict rule.
- No VCD/SAIF/annotation CLI contract change; the re-measurement uses
  the existing `--vcd` path unchanged.

## Files

- `crates/grus-eda-core/tests/irdrop.rs` — remove the named VGND floor;
  strict per-pin bound on all rails.
- `docs/results.md` — review-follow-up entry (floor lineage, VCD
  re-measurement, runtime/follow-up).
- `docs/status.md` — N7/E8 rows, `Last updated`, remaining follow-ups.
- `docs/roadmap.md` — N7 item-3 progress note and N8 performance
  candidate.
- `Cargo.toml` — workspace patch bump `0.17.2 → 0.17.3`.
- `Cargo.lock` — same version bump.
- `kurena/tasks/n7-power-gap/design/` — these revised design docs.
