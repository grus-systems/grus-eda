# n7-cyclic-convergence acceptance

## Phase A (required)

- [ ] Per-sweep delta/dirty characterization of the picorv32 cyclic
      set committed to the design doc: monotone vs oscillating vs
      plateaued; identity/topo-level/layer mix of the ~5,922
      `cyclic_unconverged` candidates.
- [ ] Iteration-semantics comparison vs OpenSTA golden outputs
      (published-description boundary respected — no GPL source).
- [ ] At least two bounded sweep-count legs (e.g. 1024/2048) measured
      and recorded: does `inst_feed_total_w` move toward
      1.439582e-2 W or plateau?
- [ ] Verdict recorded: `model-mismatch` (→ measurement-only
      landing, named residual) or `iteration-scheme` (→ Phase B
      authorized with the named cause).

## Phase B (conditional — only on `iteration-scheme`)

- [ ] One bounded change moves picorv32 `inst_feed_total_w` toward
      the OpenSTA feed; the delta is reported before/after with the
      same session/conditions.
- [ ] gcd control unchanged or provably equivalent
      (`inst_feed_total_w` delta +0.5 % class, determinism).
- [ ] E8 `irdrop.rs` gate green on both designs.
- [ ] If no bounded change qualifies: ticket lands measurement-only
      with the named residual sharpened (which candidates, which
      mechanism class).

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings` clean.
- [ ] Golden changes carry prove-red evidence.
- [ ] `docs/results.md` entry: date, design, reference value, our
      value, delta, runtime — including failed/divergent legs.
- [ ] `docs/status.md` N7 row updated; version bump iff output
      changes (same commit as the functional change).
