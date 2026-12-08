# n7-activity-golden acceptance

## Required

- [ ] Design doc records the pin-sample selection rule
      (deterministic, reproducible) and the sample manifest
      (pin list committed or regenerable from a committed
      artifact).
- [ ] Sample covers: still-moving + converged candidates, comb +
      seq producers, topo-level spread, and the reconvergent
      subset flagged by the A-comb probe — ~32–64 pins total.
- [ ] Probe script reads the pin list (no hardcoded pin names
      beyond the existing probe's scope) and runs in the
      librelane container on `picorv32.placed.def` +
      `picorv32.sdc`.
- [ ] OpenSTA per-pin activity golden committed (<1 MB) with a
      documented regeneration command in `tests/designs/README.md`
      or the relevant `generate_*` script.
- [ ] Two container runs produce `cmp`-clean output (determinism
      recorded in `docs/results.md`).
- [ ] Ours-side `{prob_one, eff_toggles}` (or resolved activity)
      dumped at the same pins via ephemeral instrumentation,
      reverted before commit (`git status` clean of `crates/`).
- [ ] `docs/results.md` comparison table: per-pin ours vs
      OpenSTA density/P(1), aggregate divergence in-SCC vs
      out-of-SCC, and an explicit reading vs the reconvergent
      double-counting hypothesis.
- [ ] `docs/status.md` N7 row updated: golden exists + headline
      finding + next discriminating/fix ticket named.
- [ ] If the ours-side dump requires a committed diagnostic knob
      in `crates/`, the design doc justifies it and it is
      output-invariant (prove with digest/DEF or JSON `cmp`).

## Conditional

- [ ] No model fix in this ticket — Phase B explicitly out of
      scope; a later ticket is named instead.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] No GPL source read — OpenSTA used as a tool only; only its
      output is committed.
- [ ] Version bump iff shipped output changes (expected none —
      fixture/measurement only).
