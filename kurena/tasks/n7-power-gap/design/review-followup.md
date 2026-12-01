# n7-power-gap — Review follow-up disposition

This file maps the rejected-review memo to the exact design decisions and
the evidence each one must produce. The estimator implementation is
already landed; this revision is deliberately small: one test-gate
bound, two measurements, and the docs that record them.

## Feedback 1 — `PICORV32_VGND_PIN_FLOOR_V` disposition

**Finding.** picorv32 VGND `over_strict` went 146 → 0 after the N7 fix,
so the named 3.2 mV floor now absorbs nothing and the strict 1 mV bound
passes everywhere. The design rule is tighten-when-earned, never widen.

**Decision.** Remove the special case entirely:

- Delete `PICORV32_VGND_PIN_FLOOR_V` and `pin_floor_v` from
  `crates/grus-eda-core/tests/irdrop.rs`.
- Every per-pin bound becomes `max(5% |V_ref|, 0.001 V)` — the same strict
  rule the power axis already uses.
- Update the constant's doc comment and the module doc so no text still
  describes a named floor.

**Why no other change.** The solve, the ours CSVs, and the OpenSTA
reference JSON are untouched, so the emitted voltage maps stay
byte-identical; only the gate bound tightens. The four
`*.ours.vgnd.csv`/`vdd.csv` files must not be regenerated.

**Evidence required in `docs/results.md`.**

- The lineage: earned 2026-11-23 (`e8-e2e` — 146/10,205 VGND rows over
  strict, max 3.164 mV, floor set to 0.0032 V); retired now because
  `over_strict=0`.
- The post-change `test_irdrop_matches_reference` stats lines showing
  `over_strict=0` and `over_tol=0` on all four maps.
- An explicit statement that this is a tightening, not a tolerance
  widening, and that no CSV/reference file changed.

## Feedback 2 — VCD-annotated gcd `report_power` re-measurement

**Finding.** `design/docs.md` Entry 2 made the ~2 % annotated-VCD claim a
required output; the previous design recorded the intent but the run was
not executed before review.

**Decision.** Run it now, on this branch, and record the result — do not
assume bit-identical.

- Ours: release `grus-eda power` with the gcd PDK/DEF/SDC inputs and
  `--vcd tests/designs/gcd/power/gcd.vcd` (zero-wire, same inputs as the
  OpenROAD Tcl). Capture stdout group table plus the `activity:` /
  `power:` stderr diagnostics and the `--json` diagnostics object.
- Reference: the committed `tests/designs/gcd/power/power_vcd_check.tcl`
  inside `ghcr.io/librelane/librelane:3.0.16` (start Colima first if
  Docker is not running).
- Compare three ways and record all three:
  1. ours vs the OpenSTA `report_power` group table (~2 % claim —
     re-verify or correct);
  2. ours vs the ours table already recorded for the same command
     (`docs/results.md` AP4/VCD entries — expect bit-identical printed
     `%.6e` values; if not, record the actual deltas and investigate);
  3. phase-2 early-out evidence: `activity_origin_counts` must contain
     only `annotated`/`clock` (the recorded expectation is
     `annotated=268 clock=1`), with no `propagated`/`unknown`/`default`
     origins and `cyclic_unconverged=0`. Every gcd net resolves before
     `propagate`, so `is_candidate` is empty and `cyclic_fixed_point`
     exits at the `!leftover.any` guard. If any non-annotated/non-clock
     origin appears, the expectation failed — record what actually
     happened instead of asserting parity.

**Evidence required in `docs/results.md`.** The exact commands, the
verbatim OpenROAD Tcl output and our `power` output (group table,
`activity:`/`power:` lines, JSON diagnostics), the three comparisons
above, and an explicit statement of whether the ~2 % claim is re-verified
or corrected.

## Feedback 3 — picorv32 cyclic-iteration runtime

**Finding.** The reviewer accepts the seconds-scale `estimate_power`
regression on picorv32 (512 sweeps × ~6.6k candidates, ~23 s standalone
debug `grus-eda power`) for this ticket **if** the measurement is
documented; a worklist/early-exit iteration follow-up should be named
rather than blocking here.

**Decision.** Do not change the iteration in this ticket. Document the
measured cost and name the follow-up.

- `docs/results.md` already carries the decomposition diagnostic timing
  (41.5 s for both designs). The follow-up entry restates the picorv32
  standalone figure, the sweep/candidate counts, and the fact that
  microbenchmarks are unaffected.
- `docs/status.md` N7 residuals and `docs/roadmap.md` N8 name the
  follow-up: worklist/early-exit iteration (evaluate only candidates
  whose inputs changed, with a per-candidate budget). It is a candidate,
  not a committed ticket.

## Acceptance mapping

| acceptance item | where this revision satisfies it |
|---|---|
| gap decomposition table BEFORE fixes | already recorded (`docs/results.md` 2026-12-01); unchanged |
| ≥1 residual closed/reduced + `inst_feed_total_w` deltas | already recorded; this revision does not move the estimator |
| E8 `irdrop.rs` gate re-run, before/after deltas | new: strict-bound gate re-run after floor removal; results entry records stats lines |
| remaining gap honestly named | results/status/roadmap entries name the cyclic fixed-point overshoot and the iteration-performance follow-up |
| `cargo test --workspace --profile verify` + clippy | `steps.md` Step 3 runs both after the edits |
