# Acceptance — perf-activity-cyclic

- [ ] Design doc profiles the 23 s cyclic phase (eval distribution,
      change-rate decay, per-sweep change counts) and justifies the
      chosen mechanism against the measured naive-worklist
      regression (>262k evals on gcd).
- [ ] picorv32 standalone `grus-eda power` cyclic-phase wall time
      reduced vs the recorded ~23 s debug baseline; before/after
      numbers in `docs/results.md`.
- [ ] Bit-identical activity/power outputs on `mb`/`mbw`/`mba`/`mbs`
      and the gcd/picorv32 N7 golden comparisons (or deltas inside
      existing tolerances, itemized).
- [ ] `cyclic_unconverged` semantics preserved — no silent
      convergence-test weakening; counts reported before/after.
- [ ] `docs/roadmap.md` / `docs/status.md` updated; named residual
      retired or re-stated with the new bound.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
