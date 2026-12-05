# drt-blocker-ext-w4: measure the fourth-window marginal gain

`drt-blocker-ext-w3` (v0.18.12) kept `ATTACH_EXT_MAX_WINDOWS = 3`
on measured gain: picorv32 s4 unrouted 892 → 790 nets (window 3
at iter 16, 912 owners → 636 moved / 234 recommitted / 42
failed), gcd s4 17 → 12. Marginal gains are shrinking but not
exhausted: window deltas were −159 (w1→w2) then −102 nets
(w2→w3) on picorv32 s4, at +23.5% `route_ms` per added window.

This ticket repeats the pre-registered experiment for window 4:
bump `ATTACH_EXT_MAX_WINDOWS` 3 → 4, measure the marginal
unrouted gain per added `route_ms`, and keep or revert on data.
Window 3's owner outcomes (636 moved) say churn remains; the
question is whether it still converts to nets cheaply enough.

Either outcome is valid: keep-4 with measured justification, or
revert-to-3 with "3 is the measured sweet spot" recorded as the
named residual conclusion.

## Scope

1. Bump `ATTACH_EXT_MAX_WINDOWS` 3 → 4 (and every derived
   consumer — iteration-cap arithmetic, any literal pins).
2. Measure picorv32 s4 + gcd s4 (confirm a fourth fire at
   iter 20 actually happens; vacuous fire = the finding).
   picorv32 steered-default + gcd default non-regression
   controls (must stay byte-identical).
3. Record per-window `WE|` outcomes, `window_new`/
   `window_recommit` wall classes, unrouted nets/pins,
   `route_ms`, DEF xxh3 before/after.
4. Decide keep-4 vs revert-to-3 on measured marginal
   gain-per-route-ms; the decision rule is fixed in
   `design/decision.md` before legs run.

## Hard constraints

- Output may change on displacer postures; `BothParties` must
  stay byte-identical (gate untouched).
- Determinism: double-run byte-identical DEF on at least one
  posture.
- Unrouted nets must not increase on any measured posture;
  no new DRC/antenna findings vs same-posture pre-change DEF
  (same-rule instance growth on legitimately changed routes
  acceptable if disclosed).
- Probe legs keep passing — class recounts are evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`ATTACH_EXT_MAX_WINDOWS`,
  cap arithmetic, ext fire loop)
- `crates/grus-eda-core/tests/drt.rs` (literals if routes move)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
