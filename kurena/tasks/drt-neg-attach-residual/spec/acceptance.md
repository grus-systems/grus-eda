# acceptance: drt-neg-attach-residual

- [ ] Phase A crosstab re-measured on picorv32 s4+displacer at
      HEAD: per-pin dominant `AttachSkips` reason, offer class,
      and extension-universe intersection recorded in
      `docs/results.md` (committed `.log` extracts).
- [ ] Every residual `neg_attach_stub` pin classified
      retryable / structural / migrant with counts; the
      classification rule is stated before any fix is chosen.
- [ ] Phase B applies at most one bounded mechanism, justified
      by the Phase A dominant class — or lands measurement-only
      with a named residual if structural/migrant dominates.
- [ ] picorv32 s4+displacer: `neg_attach_stub` pins and total
      unrouted nets reported before/after; unrouted nets must
      not increase on any measured posture.
- [ ] gcd s4+displacer and picorv32 steered default measured
      for non-regression.
- [ ] BothParties postures byte-identical (digests/xxh3 pins
      unmodified) unless the design doc justifies a change.
- [ ] Determinism: 2 separate-process runs reproduce identical
      digests on every changed posture.
- [ ] DRC findings + antenna reported; same-rule instance
      deltas disclosed per the card-#135 standard.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green; any re-pinned literals have
      prove-red evidence.
- [ ] Long legs ran in main checkout `runs/` dirs only.
