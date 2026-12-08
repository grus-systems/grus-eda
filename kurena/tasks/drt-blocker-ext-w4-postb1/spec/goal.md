# drt-blocker-ext-w4-postb1: re-measure a 4th extension window on the post-B1 tree

`drt-blocker-ext-w4` (v0.18.12) measured `ATTACH_EXT_MAX_WINDOWS`
3→4 on the **pre-B1** tree: window 4 fired on both s4 postures
and bought picorv32 s4 790→706 nets / gcd 12→11, but the
pre-registered K5 marginal-efficiency gate failed on gcd
(`G4/G3 ≈ 0.18` vs required ≥0.25) → reverted to 3.

`drt-neg-attach-residual` (v0.18.16) then shipped
`extend_clean_miss`, changing every route on displacer
postures. `drt-neg-wave-postb1` (v0.18.17) re-ran the wave
census on the new tree and found the w4 question **explicitly
unanswered**: `NW| w4 owners=1030` (picorv32 s4) / `7` (gcd s4)
means a 4th window *would* fire, `w4cov=461` says it would see
most `window_exhausted` pins — but `standing` walls nearly
tripled (34→89) and per-window owner counts shrank every
window (−42/−37/−34), so the marginal landscape may have
shifted either way.

This ticket re-runs the **same experiment** on the post-B1
tree: flip `ATTACH_EXT_MAX_WINDOWS` to 4, measure, apply the
K-gate, keep or revert. The w4 revert does not bind a new
measurement on a different route state.

## Scope

1. **Baseline legs at HEAD** (`= 3`, the v0.18.17 tree) and
   **candidate legs** (`= 4`) on picorv32 s4+displacer and
   gcd s4+displacer, serial, same session for `route_ms`
   pairing. picorv32 default + gcd default non-regression
   (BothParties byte-identical expected — extension is
   displacer-gated).
2. **Pre-registered decision gate** committed in the design
   doc *before* measuring: reuse the w4 K1–K5 clauses
   (`kurena/tasks/drt-blocker-ext-w4/design/decision.md` is
   the template). For K5's `G3_p` reference, re-derive the
   window-3 marginal on the post-B1 state if a `= 2` leg is
   affordable, else carry the w3/w4 committed numbers with
   the cross-state caveat stated — decide and justify in the
   design doc.
3. **Outcome**: keep-4 iff all K clauses pass on every fired
   posture; otherwise revert to 3 (final tree byte-identical
   to v0.18.17 — measurement is the deliverable either way).
4. Record `NW|`/`WE|`/`WB|` census deltas, per-window owner
   counts, `route_ms` ratios, DRC/antenna vs baseline DEFs.

## Hard constraints

- BothParties postures must stay byte-identical (digests/xxh3
  pins unmodified) — the extension is displacer-gated by
  construction; prove it.
- Unrouted nets non-increasing on every measured posture.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; re-pinned literals with prove-red.
- Determinism: 2 separate-process runs per changed posture.
- Long legs in main checkout `tests/designs/*/runs/` only.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (`ATTACH_EXT_MAX_WINDOWS`)
- `crates/grus-eda-core/tests/drt.rs` (literal re-pins if kept)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`,
  `docs/e6-negotiation.md`
- `tests/designs/*/runs/` gitignored; commit `.log` extracts
- `Cargo.toml` only if the outcome keeps the change
