# n7-model-semantics acceptance

## Phase A (required)

- [ ] Design doc pre-registers the verdict gate and the `s`
      metric (same gap = ours_L0 − OpenSTA = 2.50252e-3 W
      convention as n7-cyclic-convergence, or an explicitly
      re-derived equivalent) **before** any leg runs.
- [ ] A-clip leg measured and recorded (clip disabled/relaxed;
      `inst_feed_total_w`, `s`, group feed, `cyclic_unconverged`,
      wall).
- [ ] A-unknown leg measured and recorded, or explicitly skipped
      with the reason (affected input set empty/small on
      picorv32).
- [ ] A-jacobi leg measured and recorded (the deferred
      conditional leg from run #131).
- [ ] A-comb probe measured if a–c leave the gap unexplained;
      skipped with reason otherwise.
- [ ] Every leg's `power --json` produced by two separate
      processes, `cmp`-clean (or the leg recorded as failed).
- [ ] gcd control checked on every shippable-candidate leg:
      `cmp`-clean or provably equivalent, `inst_feed_total_w`
      delta within +0.5 %-class.
- [ ] Verdict recorded: `element-named` (which element, which
      variant, `s` value) or `model-mismatch-deepened` (sharpened
      residual naming the surviving carrier + the measurement
      that would discriminate next).
- [ ] Ephemeral instrumentation reverted; `git status` clean of
      `crates/` unless Phase B is entered.

## Phase B (conditional — only on `element-named`)

- [ ] One bounded model change ships; picorv32
      `inst_feed_total_w` moves toward 1.439582e-2 W by a real
      margin (pre-registered threshold).
- [ ] gcd `inst_feed_total_w` delta +0.5 % does not regress;
      E8 `irdrop.rs` gate green on both designs.
- [ ] Golden changes carry prove-red evidence; determinism
      `cmp`-clean across 2 processes.
- [ ] Version bump in the same commit as the functional change.
- [ ] If no variant qualifies: measurement-only landing —
      `docs/results.md` legs table + sharpened named residual in
      `docs/status.md`; no `crates/` change, no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` entry: date, design, reference value,
      our value, delta, runtime — including failed/divergent
      legs.
- [ ] `docs/status.md` N7 row updated to reflect the outcome.
