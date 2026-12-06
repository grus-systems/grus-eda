# drt-neg-attach-residual: attribute and attack the post-extension attach_stub residual

The negotiation arc (`drt-neg-attach-stub` → `drt-attach-blocker-scope`
→ `drt-neg-wave-blockers` → `drt-neg-wave-residual` →
`drt-blocker-ext-w3`, v0.18.8–v0.18.12) cut picorv32 s4+displacer
unrouted to **790 nets / 2,431 pins**. The largest remaining
negotiation classes are `neg_wave` (~1,325 pins / 359 nets) and
`neg_attach_stub` (**458 pins / 360 nets**). The wave side is
window-exhausted (`ATTACH_EXT_MAX_WINDOWS=3` measured sweet
spot); the attach side has not been re-attributed since the
extension windows started moving routes — pins that used to die
at the wave now reach the attach stage and die there for reasons
the old census (dominated by `not_in_tree` pre-extension) may no
longer describe.

This ticket re-attributes the residual `neg_attach_stub`
population on the current route state, then applies one bounded
fix selected by the dominant refusal class.

## Phase A — attribution (required first)

1. Re-run the attach refusal crosstab (`AttachSkips` field
   counts × `neg_attach_stub` class) on **picorv32 s4+displacer**
   at HEAD — the pinned literals in `tests/drt.rs` ~3676 are
   from the pre-extension state and must be re-measured, not
   assumed.
2. For each residual pin record: dominant skip reason
   (`tried` / `immovable` / `foreign_gate_off` / `mask_skip` /
   `nonadjacent` / `not_in_tree` / `layer_mismatch` / `no_arc` /
   `no_proj_window` / `no_access`), whether the pin's attach
   offers were `CLEAN`/`FOREIGN`/`IMMOVABLE`/`NONE` at last
   attempt, and whether any blocker owner intersected the
   attach+wave extension re-queue universes.
3. Classify each pin: **retryable** (a mechanism could plausibly
   reach it — e.g. `foreign_gate_off` on a prov-capable iter,
   `not_in_tree` where the tree later grew), **structural**
   (tried-set/shape exhaustion, immovable walls, empty windows),
   or **migrant** (the pin only became attach-visible because a
   window moved its wave wall — count these separately).

## Phase B — bounded fix (conditional)

Pick exactly one mechanism justified by Phase A, e.g.:

- attach retry/deferred pass for `foreign_gate_off`-dominant
  pins on prov-enabled iterations;
- attach-ordering or per-pin attempt-budget rebalance;
- widening `AttachBlockers`/extension inputs for a named
  subclass;
- or **no fix** — if Phase A shows the residual is
  structural/migrant-dominated, record the named residual and
  stop (measurement-only landing is a valid outcome, per the
  `drt-blocker-ext-w4` precedent).

## Measurement

- picorv32 s4+displacer (primary), gcd s4+displacer, picorv32
  steered default non-regression.
- Report `neg_attach_stub` pins/nets, total unrouted
  nets/pins, `route_ms`, DRC findings + antenna, `WE|`/`WX|`
  census deltas.
- Determinism: 2 separate-process runs, identical digests.
- Long legs in main checkout `tests/designs/*/runs/` only.

## Hard constraints

- Displacer-gated: BothParties postures must stay
  byte-identical unless Phase A proves the mechanism applies
  there too (justify either way in the design doc).
- Unrouted nets must not increase on any measured posture.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; stale pinned literals re-pinned with
  prove-red evidence.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/src/drt/probe.rs` (attribution/fix)
- `crates/grus-eda-core/tests/drt.rs` (crosstab pins, digests)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`,
  `docs/e6-negotiation.md`
- `tests/designs/*/runs/` outputs gitignored; commit `.log`
  extracts per convention
- `Cargo.toml` only if version bump applies
