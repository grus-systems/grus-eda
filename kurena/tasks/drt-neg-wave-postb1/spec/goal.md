# drt-neg-wave-postb1: re-attribute neg_wave on the post-B1 route state

`drt-neg-attach-residual` (v0.18.16) shipped `extend_clean_miss`
— picorv32 s4+displacer unrouted fell 790 → **752 nets**, but
`neg_wave` pins grew 1,325 → **1,524** (surviving nets now fail
more wave pins after the extension changes tree shapes). The
wave-side census (`WX|`/`WB|`/`WE|` records, wave-death
postmortem, blocker-extension windows) was last attributed on
the pre-B1 tree; every prior wave mechanism (owner union,
windows 1–3, w4 revert) was tuned against that state.

This ticket re-runs the wave attribution on the **current**
route state before proposing any mechanism — the same
Phase-A-then-bounded-fix shape as the attach arc.

## Phase A — attribution (required first)

1. Re-run the wave-death census on picorv32 s4+displacer at
   HEAD: `WX|` bucket split (`neg_wave` /
   `neg_wave_unattributed` / `neg_wave_obs_frontier` /
   `pocket_clean` / `frontier_true`), `WB|` blocker-owner
   composition, `WE|` window outcomes.
2. For the grown `neg_wave` population record per pin: death
   class (`Exhausted` / backtrack / budget), `wall_hops`,
   primary-wall owner kind (`Net` / `Pin` / `Obs` / `ObsPin`),
   whether the owner net sits inside any rip-up universe
   (attach blockers, wave blockers, extension re-queue set),
   and whether the pin's net attempted during/after the last
   extension window.
3. Compare against the pre-B1 census (v0.18.13 numbers in
   `docs/results.md`): which buckets grew, which mechanism
   inputs cover the new deaths, and whether the w4-rejected
   marginal-efficiency landscape shifted (would a 4th window
   now pass K5 on the new tree?).
4. Classify the residual: **rip-up-able** (named `Net`/`Pin`
   owners outside current universes), **window-exhausted**
   (owners inside universes but iterations ran out),
   **pocket/geometric** (immovable walls), or **unattributed**.

## Phase B — bounded fix (conditional)

At most one mechanism justified by Phase A, e.g.:

- a 4th extension window re-measured on the post-B1 tree
  against the same pre-registered K5 gate (the state changed —
  the w4 revert does not bind a new measurement);
- extension-universe widening for a named subclass;
- wave-side retry/ordering change;
- or **no fix** — if the grown `neg_wave` is pocket/geometric
  or window-saturated, record the named residual and land
  measurement-only (the `drt-blocker-ext-w4` precedent).

## Measurement

- picorv32 s4+displacer (primary), gcd s4+displacer,
  picorv32 steered default non-regression.
- Report `neg_wave`/`neg_attach_stub`/total unrouted
  nets+pins, `route_ms`, DRC findings + antenna, `WX|`/`WB|`/
  `WE|` deltas.
- Determinism: 2 separate-process runs, identical digests.
- Long legs in main checkout `tests/designs/*/runs/` only.

## Hard constraints

- Displacer-gated: BothParties postures byte-identical unless
  Phase A justifies otherwise.
- Unrouted nets must not increase on any measured posture.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green; re-pinned literals with prove-red.

## Files

- `crates/grus-eda-core/src/drt/maze.rs`,
  `crates/grus-eda-core/src/drt/probe.rs`
- `crates/grus-eda-core/tests/drt.rs`
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`,
  `docs/e6-negotiation.md`
- `tests/designs/*/runs/` gitignored; commit `.log` extracts
- `Cargo.toml` only if version bump applies
