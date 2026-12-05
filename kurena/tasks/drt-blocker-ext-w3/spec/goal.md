# drt-blocker-ext-w3: measure the third-window marginal gain

`drt-neg-wave-residual` (v0.18.11) bounded the blocker rip-up
extension to `ATTACH_EXT_MAX_WINDOWS = 2` after Phase-A showed
extension walls churn. Measured: picorv32 s4 unrouted
1,051 → 892 nets (window 1 at iter 8, window 2 at iter 12), gcd
s4 24 → 17. But window 2 already shows diminishing returns —
`recommitted` owners rose 91 → 275 and `window_new` walls
appeared (83 entries / 42 nets on picorv32): the churn is
exhausting itself.

This ticket is a **bounded experiment**: bump
`ATTACH_EXT_MAX_WINDOWS` to 3 and measure whether a third
window still buys unrouted nets, at what `route_ms` cost, and
whether `BothParties` stays byte-identical (the gate is
unchanged — only the window count moves). Outcomes:

- If window 3 yields meaningful unrouted reduction per added
  route time → keep 3 (or argue for the count the data
  supports, up to a small bound).
- If it is flat or negative → revert to 2 and record "2 is the
  measured sweet spot" as the named residual conclusion.

Either outcome is a valid ticket result — this is a
measurement-gated decision, not a promised improvement.

## Scope

1. Bump `ATTACH_EXT_MAX_WINDOWS` 2 → 3 (and the iteration-cap
   arithmetic that derives from it — check every
   `ATTACH_EXT_MAX_WINDOWS` consumer).
2. Measure picorv32 s4 + gcd s4 (postures where the extension
   fires twice today — confirm a third fire actually happens;
   if the hard-iteration failure condition never re-triggers,
   the experiment is vacuous and that itself is the finding).
   picorv32 steered-default + gcd default as non-regression
   controls (must stay byte-identical).
3. Record per-window `WE|` owner outcomes (moved/recommitted/
   failed), `window_new`/`window_recommit` wall classes,
   unrouted nets/pins, `route_ms`, DEF xxh3 before/after.
4. Decide keep-3 vs revert-to-2 on the measured marginal
   gain-per-route-ms; document the decision rule *before*
   running the legs in the design doc.

## Hard constraints

- Output may change on displacer postures (that is the point);
  `BothParties` must stay byte-identical (gate untouched).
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
  cap arithmetic ~124/~933/~14066, ext fire loop)
- `crates/grus-eda-core/tests/drt.rs` (literals if routes move)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
