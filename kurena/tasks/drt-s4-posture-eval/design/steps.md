# steps — ordered work packages and commit plan

One ticket ≈ small commits; each design's legs+extracts+results
entry is one commit so partial progress survives a stall on a
later (jpeg) leg.

## WP0 — prep (no commit)

- Verify main checkout clean on `dev` @ `5f572a0`,
  `cargo build --release -p grus-eda`, PDK files present,
  `runs/drt-s4-posture-eval/` dirs created (measurement.md
  Step 0).
- Sanity: `gcd.default` leg first — its census must hit the
  70/84 anchor before any s4 leg runs (cheap pipeline proof).

## WP1 — gcd (~minutes) → commit 1

`default` → `s4` → `s4-det` route legs; DRC ×2; `cmp` the two s4
DEFs; write extracts; dated results.md entry incl. anchor check +
determinism sha256.

Commit: `test: drt-s4-posture-eval gcd posture pair + determinism spot-check`
(files: `tests/designs/gcd/*.drt.s4-posture-eval.*.log`,
`*.drc.s4-posture-eval.*.log`, `docs/results.md`)

## WP2 — picorv32 (~1.5 h serial) → commit 2

`default` → `s4` → DRC ×2 → extracts → entry. Watch the s4 leg's
`drt: blocker-ext window=` lines — expect 3 fires (iters
8/12/16 → `iterations`≈20) matching the pinned literals; any
divergence from the 1,814/3,188 and 790/2,431 anchors stops the
ticket for investigation.

Commit: `test: drt-s4-posture-eval picorv32 posture pair`

## WP3 — aes (~0.5–1.5 h) → commit 3

`default` → `s4` → DRC ×2 → extracts → entry. First s4 run on
aes — extension windows likely fire (foreign-`Net` blockers
dominate); record `iterations` + window fires honestly. No
same-head anchor — the entry says so.

Commit: `test: drt-s4-posture-eval aes posture pair`

## WP4 — ibex (~1–3 h) → commit 4

Same shape as WP3.

Commit: `test: drt-s4-posture-eval ibex posture pair`

## WP5 — jpeg (~2 h + s4 extension risk) → commit 5

`default-i2` (`--max-iters 2`) → `s4-i2` → DRC ×2 → extracts →
entry. The s4-i2 leg is the long pole: label `capped@2` + fired
windows explicitly per acceptance. If `default-i2` diverges from
the R1 anchor (33,921/12,647), record the actuals and name the
divergence in the entry before running s4-i2 — a changed default
route invalidates the posture comparison's baseline.

Commit: `test: drt-s4-posture-eval jpeg capped posture pair`

## WP6 — close-out → commit 6

- Decision table + recommendation entry in `docs/results.md`
  (decision.md schema); per-design recommendation with reasoning.
- `docs/e6-drt.md` posture paragraph + `docs/status.md` E6 row /
  Last-updated line updated per the recommendation.
- Version bump decision recorded (patch only if shipped behavior
  or documented defaults change; pure keep-opt-in measurement
  likely none — w4 precedent).
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green in the worktree (no code changes expected;
  this is the regression gate, not a measurement).

Commit: `docs: drt-s4-posture-eval cross-design posture decision`

## Failure / stall protocol

- Any leg that errors, non-converges, or diverges from a
  pre-registered anchor: keep the raw log in `runs/`, record the
  failure + root cause in `docs/results.md` (AGENTS §2 — failed
  runs stay in the log), and surface via the kurena card rather
  than silently re-running or skipping.
- jpeg s4 exceeding a sane budget: same — surface, don't kill.
- All legs detached-friendly: each `tee`s its own log; polling
  the log file is sufficient progress monitoring
  (`kurena wait --stall-after 900` pattern).

## Files

- `docs/results.md`
- `docs/e6-drt.md`
- `docs/status.md`
- `Cargo.toml` (workspace version — conditional, WP6 only)
- `tests/designs/gcd/*.drt.s4-posture-eval.*.log`
- `tests/designs/gcd/*.drc.s4-posture-eval.*.log`
- `tests/designs/picorv32/*.drt.s4-posture-eval.*.log`
- `tests/designs/picorv32/*.drc.s4-posture-eval.*.log`
- `tests/designs/aes/*.drt.s4-posture-eval.*.log`
- `tests/designs/aes/*.drc.s4-posture-eval.*.log`
- `tests/designs/ibex/*.drt.s4-posture-eval.*.log`
- `tests/designs/ibex/*.drc.s4-posture-eval.*.log`
- `tests/designs/jpeg/*.drt.s4-posture-eval.*.log`
- `tests/designs/jpeg/*.drc.s4-posture-eval.*.log`
- `tests/designs/*/runs/drt-s4-posture-eval/` (gitignored — not committed)
- `crates/grus-eda-core/tests/drt.rs` — not expected to change
