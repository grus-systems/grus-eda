# steps — implementation order and gates

Ordered so the mechanism lands before pins, pins before long
measurement, and measurement before any posture/doc claim. Each step
is a commit-sized unit; long legs commit artifacts incrementally
(`measurement.md` §5).

## Step 0 — preconditions (no code)

- Confirm worktree clean; `cargo test -p grus-eda-core --test drt`
  non-ignored baseline green.
- Record parity targets (not suite pins): unbounded steered
  picorv32 `0x8d2f2d7cd8944174` / 1,814; gcd `0x9e55ce1b47630d34` /
  199 routed / 70 unrouted.
- Confirm `GRUS_DRT_TIMING`/`GRUS_DRT_BLOCK_PRICE` env paths still
  exist as prior legs used.

## Step 1 — mechanism + plumbing (one commit, patch bump)

`maze.rs`: `SteerSurcharge` enum, `MazeConfig.steer_surcharge`
(default `RelativeMin`), `attach_surcharge_table`, `extend_once`/
`route_one_net`/`route_prepared` threading, `SlowNet.pops`.
`probe.rs`: `probe_unrouted`/`probe_net` param + forward.
`main.rs`: `SteerSurchargeArg`, `--steer-surcharge`, `MazeConfig`
literal. `Cargo.toml`/`Cargo.lock` patch bump (same commit).

Gate: `cargo check --workspace`, `cargo clippy --workspace --
-D warnings`, existing steer unit tests compile/pass with updated
signatures (behavior unchanged while fixtures have `base==0`).

## Step 2 — unit pins

`attach_surcharge_table` direct pins (mixed/uniform/non-target/
empty) and `extend_once` uniform-offer degeneration pin
(`tests.md` §1). Gate: `cargo test -p grus-eda-core maze::` green.

## Step 3 — integration pins + call sites

`tests/drt.rs`: `steer_surcharge` arg on all leg/probe call sites;
`test_steer_surcharge_inert_without_steer`; `test_wave_steer_disabled_inert`
now covers `Absolute` and `RelativeMin`; determinism/divergence
updated for bounded default; optional ignored gcd absolute-parity
test. Doc comments on steered legs say "bounded". Gate: non-ignored
`cargo test -p grus-eda-core --test drt` green; digest pins hold.

## Step 4 — measurement legs (detached, incremental commits)

1. BG gcd bounded smoke (census+probe, one process) → commit log +
   `docs/results.md` entry. Check digest parity vs `0x9e55…` **first**
   — a mismatch stops the card before picorv32.
2. BP picorv32 bounded ON (census+probe, one process,
   `GRUS_DRT_TIMING=1`) → commit on completion; kill at 6 h.
3. BO picorv32 OFF control (same build/session) → commit.
4. Conditional BA parity / contingency hard-off only per
   `measurement.md` §2–4.

## Step 5 — docs

`docs/e6-negotiation.md` §3.4: bounded variant landed + measured
outcome; `docs/e6-drt.md`: `SteerSurcharge`/CLI/constants;
`docs/results.md`: per-leg dated entries (already incremental);
`docs/status.md`: posture line only if a default changes.

## Step 6 — verify

`cargo test --workspace --profile verify` and
`cargo clippy --workspace -- -D warnings` green; digest pins and
rayon determinism tests pass.

## Step 7 — close-out

Commit audit (explicit paths, no `git add -A`), `kurena show` card
prep, hand to review. No default flip without the
`decision.md` §1 default-on row being fully green.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — mechanism + pins
- `crates/grus-eda-core/src/drt/probe.rs` — probe param
- `crates/grus-eda/src/main.rs` — CLI knob
- `crates/grus-eda-core/tests/drt.rs` — integration pins/call sites
- `Cargo.toml`, `Cargo.lock` — patch bump
- `tests/designs/gcd/`, `tests/designs/picorv32/` — leg log extracts
- `docs/results.md`, `docs/e6-negotiation.md`, `docs/e6-drt.md`,
  `docs/status.md` — measurement + posture records
- `kurena/tasks/drt-wave-steer-bounded/design/` — this file set
