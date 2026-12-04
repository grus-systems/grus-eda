# drt-neg-wave-blockers: attribute and attack the neg_wave residual

`drt-neg-attach-stub` + `drt-attach-blocker-scope` (v0.18.8–v0.18.9)
cut picorv32 s4 `neg_attach_stub` from 941 → 590 pins. The largest
remaining negotiation class is now **`neg_wave`: 1,499 pins / 521
nets** on picorv32 s4 (gcd s4: 33 pins post-scope). The probe
decomposition already classifies these pins: `NoPath` failures the
probe rescues once `Net`/`Pin` marks drop — wave expansion died on
foreign routing metal (`u.blockers` kinds 2/3 evidence).

**The missing attribution**: the wave-death postmortem
(`maze.rs` ~4764–4840) records `blockers: Vec<(u8, u8)>` —
`(layer, kind)` only. `Occupant::Net(m)` / `Pin(m)` carries the
owner net id `m` at the hit site but it is discarded, so we know
*that* foreign marks kill the wave but not *which nets own the
walls*. `drt-neg-attach-stub` Phase A showed the identical
structure for attach: clean offers existed but every in-tree
candidate was foreign-walled by committed `Net` routes that are
**immortal under `Displacer`** — they never fail, never become
displacers, so their marks stand for the whole run.

This is a **quality ticket — output is expected to change**
(fewer unrouted, same determinism, no new DRC findings).

## Scope

1. **Attribute first (Phase A, observational)**: carry the owner
   net id through the wave-death blocker record (extend the
   `blockers` tuple or a parallel structure — probe pairing at
   `probe.rs` ~513 must keep working). Census per `neg_wave` pin:
   which nets own the blocking marks, whether those owners are
   committed routes (immortal under `Displacer`) vs soft-iteration
   routes, and the overlap with `AttachCensus.blockers` owner sets.
   Name the dominant mechanism with per-pin numbers before any
   routing change.
2. **Bounded fix (Phase B)** — candidates the design phase weighs:
   generalize the attach-blocker rip-up extension to wave-death
   blocker owners (re-queue the nets whose marks killed the wave
   for a bounded soft window); res-hist demand pricing on the
   contested arcs; rip-up prioritization. Whatever ships must be
   deterministic, bounded (no unbounded fixpoint), and gated so
   `BothParties` postures stay byte-identical unless measurement
   justifies otherwise.
3. **Measure**: picorv32 s4 (primary), picorv32 steered-default,
   gcd s4 + default — unrouted census, `neg_wave` class recount
   via the probe legs, route digests / DEF xxh3 before/after
   (they *will* differ; state it).

## Hard constraints

- **Not output-invariant** — routing decisions may change; what
  must hold: determinism (double-run byte-identical DEF on at
  least one posture), unrouted nets must not increase on any
  measured posture (pins churn is acceptable if documented —
  nets is the completeness metric), and no new DRC/antenna
  findings vs the same-posture pre-change DEF.
- The probe decomposition legs (`test_unrouted_probe_*`) must
  keep passing — class recounts after the fix are the evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` for detached legs (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (wave-death blocker
  record ~4764–4840, rip-up loop, attach-ext precedent ~40)
- `crates/grus-eda-core/src/drt/probe.rs` (blocker pairing/class
  cascade ~480–603 — keep 1:1 pairing intact)
- `crates/grus-eda-core/tests/drt.rs` (probe legs, literals)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
