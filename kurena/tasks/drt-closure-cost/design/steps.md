# steps — implementation order and gates

Ordered so instrumentation lands and is trusted before any fix,
the fix is chosen by numbers before picorv32 gating legs, and
each leg's artifacts commit before the next long leg starts.

## Step 0 — preconditions (no code)

- Worktree clean; `cargo test -p grus-eda-core --test drt`
  non-ignored baseline green.
- Parity targets recorded (not suite pins): picorv32 steered
  `0x8d2f2d7cd8944174` / 1,814 unrouted; picorv32 OFF
  `0x1fd7693db8b786c4` / 2,137; gcd steered
  `0x9e55ce1b47630d34` / 199 routed / 70 unrouted; gcd OFF
  `GCD_ROUTE_DIGEST 0xb5e6912dae8f0634`.
- Confirm `GRUS_DRT_TIMING`/`GRUS_DRT_MEM` env paths unchanged.

## Step 1 — instrumentation (one commit, patch bump 0.17.9)

`maze.rs` only:

- `RoutePhases`: `cl_*` counter block + `cl_build_ns`/`cl_fill_ns`/
  `cl_void_ns` durations; `AddAssign` arms.
- `AttachStats`: `cand_evals`/`stub_scans`/`verdicts`; `AddAssign`.
- `close_self_spacing`/`close_voids`/`try_fill`: `&mut RoutePhases`
  param + counter/timer bumps per `attribution.md` §1. Five test
  call sites (~8305–8628) pass `RoutePhases::default()`.
- `try_pin_paint`: three counter bumps per `attribution.md` §2.
- Emission: `drt: phases`/`drt: hard done` closure block,
  `SlowNet`+`drt: hard top` fields, `drt:   net` per-attempt
  fields (both arms), `drt: attach iter=` fields — all inside
  existing `if timing` blocks.
- `Cargo.toml`/`Cargo.lock` patch bump in the same commit.

Gate: `cargo check --workspace`, `clippy -D warnings`,
non-ignored `cargo test -p grus-eda-core --test drt` green
(counters must not perturb output — digest pins are the proof).

## Step 2 — attribution legs (detached, incremental commits)

1. IA gcd steered → verify counters reproduce on the cheap leg +
   digest `0x9e55…` holds → commit log + `results.md` entry.
2. IB picorv32 steered (start detached immediately after IA
   validates; ~70–80 min) + IC picorv32 OFF (may overlap IB) →
   commit each on completion.
3. Analyze per `attribution.md` §5 → record the named disease +
   chosen `options.md` row in `results.md` **before** writing fix
   code.

## Step 3 — fix (one commit per fix, patch already bumped)

Implement the chosen option; if route-affecting, add the
`MazeConfig` field + `main.rs` flag + `probe.rs` threading
defaulting to current behavior. Unit pins per `tests.md`.

Gate: `cargo check`, `clippy -D warnings`, non-ignored drt suite
green — OFF/Disabled digest pins hold unconditionally; steered
digests hold iff the fix is output-invariant.

## Step 4 — gcd smoke (fast gate before picorv32)

CG gcd steered + fix → digest `0x9e55…` parity FIRST; mismatch
stops the card. Green → commit log + `results.md`.

## Step 5 — picorv32 gating legs (sequential, detached)

1. CS steered + fix → commit on completion.
2. CO OFF + fix build, same session → commit.
3. CB only if `decision.md`/measurement requires it.

## Step 6 — docs

`docs/results.md` entries per leg (incremental through steps
2–5); `docs/e6-drt.md` closure-cost section (counters + fix +
knobs if any); `docs/status.md` posture line only if a default
changes; `docs/e6-negotiation.md` only if steer posture moves.

## Step 7 — verify + close-out

`cargo test --workspace --profile verify`,
`cargo clippy --workspace -- -D warnings` green; commit audit
(explicit paths); `kurena show` card prep. No default flip
without `decision.md` §Q2 fully green.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — instrumentation + fix
- `crates/grus-eda-core/src/drt/probe.rs` — knob threading (opt)
- `crates/grus-eda/src/main.rs` — CLI flag (opt)
- `crates/grus-eda-core/tests/drt.rs` — leg configs / pins (opt)
- `Cargo.toml`, `Cargo.lock` — patch bump
- `tests/designs/gcd/`, `tests/designs/picorv32/` — leg extracts
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md` — records
- `kurena/tasks/drt-closure-cost/design/` — this file set
