# drt-wave-steer-default: flip `--wave-steer` to default-on

All pre-registered gates are green and the jpeg scale evidence
landed (results.md, legs JS/JO):

- picorv32 CS/CO same-session `route_ms` **1.092×** ≤ 1.5× bound,
  steered census benefit retained (unrouted 1,814 vs 2,137, digest
  `0x8d2f2d7cd8944174` pinned)
- gcd digest/census parity (`0x9e55ce1b47630d34` / 199 / 70)
- jpeg `--max-iters 2` same-session: `route_ms` **1.103×**,
  unrouted **−7.7 %** (12,647 vs 13,707), `steer_paid`=533 M —
  steer engages and helps at 43 k-net scale
- closure fix (`drt-closure-cost`) removed the residual cost
  center; OFF byte-identical pins hold

`docs/status.md` / `decision.md` mark default-on as *eligible*;
this ticket makes the flip. The shipped steered mode is the
bounded `RelativeMin` surcharge (already the `--steer-surcharge`
default) — `Absolute` stays available for reproducing the
unbounded route.

## Scope

1. **CLI**: `grus-eda drt` with no steer flags routes steered.
   Provide an opt-out (`--no-wave-steer` or equivalent — pick the
   clap-idiomatic shape and keep `--wave-steer` working or fold
   it cleanly; design doc decides, record the choice). The
   `steer_surcharge` default stays `relative-min`.
2. **Library default**: decide and record whether
   `MazeConfig::default()` flips too or stays conservative with
   the CLI owning the default — either is acceptable if the
   user-facing default is steered and every test pin is
   explicit about which route it expects.
3. **Test pins**: audit `tests/drt.rs` and any digest/census
   assertions. Tests that pin the *unsteered* route must pass
   `wave_steer=false` (or the opt-out) explicitly; tests of the
   default path get the steered digests — update them from
   measured values only (run the leg, never hand-write).
   `wave_steer=false` / `OccMode::Disabled` byte-identical
   constraints are unchanged — the opt-out must reproduce the
   old OFF digests exactly (`0x1fd7693db8b786c4` picorv32,
   `0x9e55ce1b47630d34` gcd).
4. **Docs**: `docs/status.md` posture line → default-on with
   the evidence pointer; `docs/e6-drt.md` / `docs/e6-negotiation.md`
   steer sections updated to match shipped behavior; a dated
   `docs/results.md` entry recording the flip and the JS/JO +
   CS/CO numbers it rests on. Known limitation stays named:
   jpeg evidence is `--max-iters 2` (early-iteration picture).
5. **Smoke legs** (cheap, commit extracts): gcd steered-default
   digest = `0x8d2f2d7cd8944174`-class parity check and one
   picorv32 default-path leg if runtime allows — incremental
   commits per leg, same rule as before.

## Hard constraints

- Opt-out path byte-identical to pre-flip OFF (digest pins
  hold); `OccMode::Disabled` unaffected.
- Determinism + rayon contracts intact; no route change beyond
  the default selection itself.
- `cargo test --workspace --profile verify` and clippy
  `-D warnings` pass.
