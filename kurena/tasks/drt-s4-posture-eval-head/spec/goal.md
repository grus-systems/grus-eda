# drt-s4-posture-eval-head: re-measure jpeg on HEAD and refresh the preset verdict

`drt-s4-posture-eval` (v0.18.13/14) returned the cross-design
posture verdict **preset** with per-design calls — including
"aes keep opt-in" and "jpeg (capped@2) keep opt-in" — measured
on the **pre-B1** tree. Two later tickets changed the picture:

- `drt-neg-attach-residual` (v0.18.16) shipped
  `extend_clean_miss`; `drt-neg-wave-postb1` (v0.18.17)
  re-attributed the residual.
- `drt-s4-drc-regression` (measurement-only, HEAD) showed the
  aes s4 DRC surface is **flat vs default on HEAD** (findings
  3→3; the eval-era 3→9 regression does not reproduce) —
  antenna growth is route *composition*, not degradation.

The preset verdict's keep-opt-in calls for aes and jpeg are
therefore stale. This ticket re-measures **jpeg** on HEAD
(the only unrouted large design left unverified) and updates
the decision table + per-design recommendations. Measurement
only — no routing-code changes.

## Scope

1. **jpeg legs on HEAD**: `grus-eda drt --max-iters 2` under
   shipped default and `--res-hist-step 4 --ripup-mode
   displacer`, serial, same session. The s4 leg is ~3.8 h —
   run it attended in the main checkout; if a session restart
   kills it, restart from scratch and keep the partial log
   (the eval's attempt-1/attempt-2 precedent).
   Record unrouted nets/pins (`unrouted_kinds` split),
   iterations + extension windows, `route_ms`, DEF sha256.
2. **DRC + antenna** on both emitted DEFs (`grus-eda drc`,
   committed extract convention). Compare against the eval's
   recorded jpeg numbers AND, if cheap, run
   `tests/designs/drc_posture_diff.py` on the new pair for
   the per-net/per-rule diff the regression ticket built.
3. **aes row refresh**: fold the `drt-s4-drc-regression`
   HEAD numbers (probe leg: unrouted 1,923 nets / 4,199
   pins, findings 3→3 flat, antenna 205→225 nets /
   214→258 pins) into the decision table as a dated
   correction — the eval row stays as history.
4. **Verdict update**: re-issue per-design recommendations.
   jpeg keep-opt-in stands only if its HEAD DRC/antenna
   still regresses on every axis *and* the pin yield stays
   weak; otherwise the verdict may move to preset for jpeg
   too. State the reasoning before any follow-up is named.
5. Determinism spot-check: repeat the jpeg s4 leg once if
   wall-time permits, else the cheaper gcd s4 leg — record
   which and why.

## Hard constraints

- **No routing-code changes** — measurement + docs only.
- Long legs in main checkout `tests/designs/*/runs/` only
  (gitignored); commit `.log` extracts per convention.
- jpeg `--max-iters 2` cap on both postures, stated
  explicitly (eval convention).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green (test-side additions allowed).

## Files

- `crates/grus-eda-core/tests/drt.rs` (only if a jpeg
  posture-pair probe leg is needed — prefer CLI legs +
  committed scripts)
- `tests/designs/drc_posture_diff.py` (reuse, don't fork)
- `docs/results.md` (decision table update — the deliverable)
- `docs/e6-drt.md`, `docs/status.md` (verdict refresh)
- `tests/designs/jpeg/`, `tests/designs/aes/` `.log` extracts
