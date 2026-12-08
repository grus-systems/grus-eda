# Phase B — conditional bounded fix

Phase B runs **only** on a `iteration-scheme` verdict (`decision.md`).
It ships exactly **one** bounded change to the cyclic iteration — no
combination of legs, no model-semantics change, no new CLI surface.

## Candidate changes (mapped to Phase-A legs)

| id | change | site | qualifying leg | shipped form |
|---|---|---|---|---|
| B1 | sweep-cap raise | `CYCLIC_MAX_SWEEPS` const (`activity.rs` ~L463) | S1024/S2048/S8192 with `s > 0.20` **and** `cyclic_unconverged` materially reduced or zero | const bump to the smallest qualifying cap; comment updated with the convergence evidence |
| B2 | update-order fix | `order` construction (`activity.rs` ~L682-726) | O-seqfirst or O-netid with `s > 0.20` and gcd-safe | reorder `order` construction; comment updated |
| B3 | damping / under-relaxation | update store in the sweep loop (`activity.rs` ~L762-768) | D05 (or D025) with `s > 0.20` **and** gain survives D05-S2048 or leg converges | `α·new + (1−α)·old` on `prob_one` and `eff_toggles`; `α` as a named const with the measured justification |
| B4 | init / seed fix | grounded-reset loop (`activity.rs` ~L649-664) | I-keepfill with `s > 0.20` | change the `{0,0}` reset to the qualifying init; comment updated |

**Explicitly out of scope for Phase B** (model elements, not iteration
scheme): the `min(d_D, f_clk)` seq-copy clip, the
unknown-supplies-`{0,0}` rule, the `bool_expr` prob/sensitivity map,
per-gate `internal_power`/`switching` attribution, `when`-weighting.
If Phase A isolates one of these as the cause, the verdict is
`model-mismatch` and Phase B does not run — the residual names the
mechanism class instead.

## Selection rule (when more than one leg qualifies)

1. Prefer the leg with the **largest** `s` (share of gap closed)
   among those with `s > 0.20`.
2. Tie-break / veto: a leg that leaves gcd `power --json` not
   `cmp`-clean **and** not provably equivalent (`inst_feed_total_w`
   delta stays in the +0.5 % class, deterministic across 2 processes)
   is disqualified unless it is the *only* qualifier — then the
   equivalence must be argued in `docs/results.md`.
3. Runtime veto: a qualifying leg whose `power.activity.cyclic` phase
   grows > 2× the v0.18.4 ~1.1 s debug baseline on picorv32 needs an
   explicit written justification in `docs/results.md`; > 4× is
   disqualified outright (the banked perf win is not traded silently).
4. If B1 (cap raise) qualifies it is preferred over B2–B4 **only** when
   it also reduces `cyclic_unconverged` — a cap raise that leaves
   5,922 candidates moving at a higher cap is not convergence
evidence.

## Controls every Phase-B candidate must pass

- **picorv32**: `inst_feed_total_w` before/after in the same session,
  same build profile, `s` recomputed against the L0 baseline; delta
  reported both ways (ours−OpenSTA and the docs convention
  OpenSTA−ours).
- **gcd**: `power --json` `cmp`-clean across 2 processes preferred;
  `inst_feed_total_w` delta stays +0.5 % class; `cyclic_unconverged=0`
  and 34-sweep convergence unchanged.
- **microbenches** (`mb`/`mbw`/`mba`/`mbs`): `cargo test -p
  grus-eda-core --lib power` green; `mbs` still asserts
  `cyclic_unconverged == 0`. Any golden movement is a re-pin with
  prove-red evidence (`verification.md`).
- **E8 IR-drop gate**: `cargo test -p grus-eda-core --test irdrop`
  green on both designs. If the feed moved, the committed
  `*.irdrop.voltage.ours.{vpwr,vgnd}.csv` +
  `*.irdrop.summary.ours.json` under `tests/designs/{gcd,picorv32}/`
  are stale — regenerate with the release binary per
  `kurena/tasks/e8-solve/design/cli.md` (`grus-eda irdrop --reference
  <design>.irdrop.reference.json --out-dir tests/designs/<design>`,
  no activity file, no parasitics) and commit the regenerated
  artifacts **in the same commit** as the code change; the test's
  byte-identity check is the proof they match.
- **Determinism**: identical `power --json` across 2 processes on
  both designs.

## Landing shape

- Code change in `crates/grus-eda-core/src/activity.rs` (the single
  site above) — `power.rs` only if a new diagnostic counter is
  strictly required (avoid; `cyclic_unconverged` already surfaces).
- `[workspace.package] version` patch bump in `Cargo.toml` +
  `Cargo.lock` **in the same commit** (output changes ⇒ version bump
  per repo rules; 0.18.17 → 0.18.18 expected).
- `docs/results.md` entry: date, both designs, reference vs our
  `inst_feed_total_w` before/after, delta, runtime, all Phase-A legs
  including divergent ones, prove-red evidence for any golden re-pin.
- `docs/status.md` N7 row: residual text updated (gap shrinks or the
  residual is renamed); `docs/roadmap.md` only if the N8 follow-up
  text changes.

## Measurement-only landing (model-mismatch verdict)

No `crates/` change, no version bump, no fixture regeneration. The
landing is: Phase-A numbers + verdict in `docs/results.md`, sharpened
named residual in `docs/status.md` (which candidates, which mechanism
class — e.g. "picorv32 cyclic fixed-point overshoot: 5,922
still-moving candidates concentrated in <N> SCCs of size <…>,
<comb/seq mix>; candidate mechanism classes: clip ratchet /
unknown-supplies / per-gate map"), and the design docs committed.
`cargo test --workspace --profile verify` + clippy still run green
(trivially — no code moved — but run them to prove the tree is clean).

## Files

Implementation touches, conditional on verdict:

- `crates/grus-eda-core/src/activity.rs` — the one bounded change.
- `crates/grus-eda-core/src/power.rs` — only if a new diagnostic is
  unavoidable.
- `crates/grus-eda-core/tests/` — golden re-pins with prove-red, only
  if a Phase-B change moves a microbench/gcd golden.
- `tests/designs/gcd/`, `tests/designs/picorv32/` — regenerated
  `*.irdrop.voltage.ours.*.csv` / `*.irdrop.summary.ours.json` **only**
  if the feed moved (Phase B); never touched by Phase A or by a
  measurement-only landing.
- `Cargo.toml`, `Cargo.lock` — patch bump, Phase B output change only.
- `docs/results.md` — always. `docs/status.md` — residual text.
  `docs/roadmap.md` — only if N8 text changes.
- `kurena/tasks/n7-cyclic-convergence/design/` — verdict recorded in
  `decision.md`.
