# drt-neg-wave-residual: attribute the post-extension neg_wave residual

`drt-neg-wave-blockers` (v0.18.10) unioned kind-2 wave-death
blocker owners into the one-shot displacer-gated rip-up extension
(`blocker-ext`, `ATTACH_EXT_SOFT_ITERS` = 3 soft + 1 hard). Result
on picorv32 s4: unrouted 1,091 → 1,051 nets, `neg_wave` 1,499 →
1,406 pins (521 → 442 nets). The extension fires **once**; the
post-change `WB|` census still shows 536 paired `neg_wave` pins
backed by 371 kind-2 owner nets, and 637 of 1,051 unrouted nets
are *unpaired* (blocker census not 1:1 with `NoPath` pins).

Two open questions decide the next mechanism:

1. **Did the walls move?** The extension re-queues owner nets for
   one bounded window — but nothing records whether a re-queued
   owner's route actually changed during the window, or it
   re-committed identically (wall stands). If owners mostly
   recommit, a second identical window buys nothing; if they
   churn (different walls each window), iterated windows or
   rip-up priority is the lever.
2. **Why unpaired?** 637/1,051 unrouted nets have a blocker
   census that does not pair 1:1 with their `NoPath` pins —
   multiple pins per wave death, zero attributed marks, or
   cross-iteration mixing. The probe falls back to the net-level
   set, so these pins classify but their per-pin wall evidence
   is coarse.

This is a **quality ticket — output is expected to change** if a
fix ships; Phase A alone may legitimately conclude "named
residual, mechanism X exhausted".

## Scope

1. **Phase A (observational)**: per extension-input owner net,
   record whether its committed route changed during the window
   (route hash/shape compare before vs after the soft window) —
   moved / recommitted-identical / failed-to-reroute. Census the
   remaining `neg_wave` pins by (a) owner-moved vs
   owner-recommitted, (b) paired vs unpaired. Explain the
   unpaired-net blocker-census gap with numbers.
2. **Phase B (bounded fix)** — weighed after Phase A: a second
   extension window *only if* walls demonstrably churn; rip-up
   ordering/priority among ext-input owners; attach-stage
   coverage for pins migrating `neg_wave` → `neg_attach_stub`
   (626 pins post-v0.18.10); or a documented named-residual
   conclusion. Deterministic, bounded, `BothParties` byte-identical
   unless measurement justifies otherwise.
3. **Measure**: picorv32 s4 (primary), picorv32 steered-default,
   gcd s4 + default — unrouted census, `neg_wave` /
   `neg_attach_stub` class recounts, digests/xxh3 before/after.

## Hard constraints

- **Not output-invariant** — routing may change; determinism
  (double-run byte-identical DEF), unrouted nets must not
  increase on any measured posture, no new DRC/antenna findings
  vs same-posture pre-change DEF (same-rule instance growth on a
  legitimately changed route acceptable if disclosed).
- Probe legs (`test_unrouted_probe_*`) keep passing — class
  recounts are the evidence.
- Long legs in the **main checkout** `runs/` dirs — never
  `.kurena/wt/` (kurena#39).
- `cargo test --workspace --profile verify` + clippy `-D warnings`.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` (blocker-ext site ~8320,
  rip-up loop, `WaveBlocker` census)
- `crates/grus-eda-core/src/drt/probe.rs` (pairing/class cascade)
- `crates/grus-eda-core/tests/drt.rs` (probe legs, literals)
- `docs/results.md`, `docs/e6-drt.md`, `docs/status.md`
- `tests/designs/*/runs/` outputs gitignored — commit extracts
  per the `.log` convention
