# n7-cyclic-iterate acceptance

## Phase A (required)

- [ ] Design doc pre-registers: checkpoint sweep set, the
      on-trajectory band (e.g. `r_d ∈ [0.67, 1.5]`), and the
      per-pin classification rules (`on-trajectory` /
      `asymptote-above` / `asymptote-below` / `non-monotone`)
      **before** any trajectory data is examined.
- [ ] Checkpoint dumps cover all 48 golden pins (plus in_set
      ancestors as needed) at the pre-registered sweep
      checkpoints; extended-cap legs (1024/2048) cover the
      still-moving set.
- [ ] Per-pin trajectory table committed to the design doc or
      `docs/results.md`: `r_d(k)` and `ΔP(k)` vs OpenSTA golden
      density/`P(1)` at every checkpoint.
- [ ] Per-pin classification recorded for all 48 pins; stratum
      rollup (in-SCC vs ctrl, comb vs seq, rho_pos vs rho_zero,
      still-moving vs converged).
- [ ] Verdict recorded: `iteration-semantics` (OpenSTA values
      lie on our trajectories — name the effective sweep/order)
      or `fixed-point-gap` (trajectories asymptote away from
      OpenSTA — residual stays model-semantics, sharpened per-pin).
- [ ] Every dump/JSON leg `cmp`-clean across two processes;
      gcd control checked on shippable-candidate legs.
- [ ] Ephemeral instrumentation reverted; `git status` clean of
      `crates/` unless Phase B is entered.

## Phase B (conditional — only on `iteration-semantics`)

- [ ] One bounded change ships; picorv32 `inst_feed_total_w`
      moves toward 1.439582e-2 W by a real margin
      (pre-registered threshold).
- [ ] gcd `inst_feed_total_w` delta +0.5 % does not regress;
      E8 `irdrop.rs` gate green on both designs.
- [ ] Golden changes carry prove-red; determinism `cmp`-clean.
- [ ] Version bump in the same commit as the functional change.
- [ ] If no bounded change qualifies: measurement-only landing —
      trajectory table + sharpened named residual; no `crates/`
      change, no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` entry: date, design, reference value,
      our value, delta, runtime — including failed/divergent
      legs.
- [ ] `docs/status.md` N7 row updated to reflect the outcome.
