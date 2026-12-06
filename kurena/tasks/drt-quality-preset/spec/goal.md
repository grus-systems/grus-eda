# drt-quality-preset: ship the measured s4+displacer posture as a named preset

`drt-s4-posture-eval` (v0.18.13, `docs/results.md` 2026-12-06)
measured the opt-in posture `--res-hist-step 4 --ripup-mode
displacer` on all five routed designs and recommended a **preset**:
unrouted nets fall everywhere (−35% to −83%) at 3.6–7.3×
`route_ms`, with per-design keep-opt-in calls for aes/jpeg.
Today the posture is reachable only by knowing two flags; users
have no named, documented way to ask for "the quality posture".

This ticket adds a **named preset** that expands to exactly the
measured argv — sugar, not a new routing behavior. The emitted
routes must be byte-identical to passing the underlying flags
explicitly.

## Scope

1. **CLI surface**: add a preset selector to `grus-eda drt`
   (e.g. `--quality <name>` or `--preset <name>` — pick one,
   document the choice). At minimum one preset name bound to
   `res_hist_step=4` + `ripup_mode=displacer`. Keep the name
   posture-agnostic (`quality`/`high`), not `s4` — `s4` is an
   internal iteration parameter.
2. **Precedence/conflict rules**: define and document what
   happens when the preset is combined with explicit
   `--res-hist-step`/`--ripup-mode` (recommend: explicit flags
   win, or hard error — pick one, test it).
3. **Byte-identity proof**: a test (or committed leg pair)
   showing preset argv produces a DEF byte-identical to the
   explicit-flag argv on at least gcd and picorv32.
4. **Docs**: `docs/e6-drt.md` + `docs/status.md` record the
   preset name, its measured basis (point at the eval table),
   and the per-design keep-opt-in caveat for aes/jpeg. CLI
   `--help` text updated.
5. Version bump per repo rules (functional CLI addition →
   patch while 0.x).

## Hard constraints

- **No routing-behavior change**: preset must expand to the
  existing flags; `MazeConfig`/router internals untouched.
- BothParties/default postures unchanged; preset is opt-in.
- `cargo test --workspace --profile verify` + clippy
  `-D warnings` green.
- Determinism: preset leg DEF byte-identical to explicit-flag
  leg DEF (same binary, same inputs).

## Files

- `crates/grus-eda/src/main.rs` (CLI flag + expansion + tests)
- `crates/grus-eda-core/` only if the posture knobs need a
  named entry point (prefer keeping expansion in the CLI layer)
- `crates/grus-eda-core/tests/drt.rs` (byte-identity leg if
  added there instead of CLI tests)
- `docs/e6-drt.md`, `docs/status.md`, `docs/results.md`
- `Cargo.toml` (version bump)
