# Acceptance — drt-attach-probes

- [ ] Every committed non-edge paint class emits probes: `ProjStub`
      legs, `Access` via footprints + stubs, and accepted
      `close_self_spacing` fills (via the new `EdgeProbe::Rect`).
- [ ] Prove-it-red: a `ClosureResult::Reject` retry leaves zero
      probes for the rejected candidate — no phantom `prov`
      collisions, no `ResHist`-relevant records for uncommitted
      metal.
- [ ] `prov_collisions` counts include attach/closure hits — the
      per-iteration delta vs the pre-change baseline is recorded in
      the results entry for gcd and picorv32.
- [ ] Routed output moves are measured, not assumed: gcd/picorv32
      unrouted census and self-DRC findings recorded before/after;
      self-DRC findings must not increase. Goldens/digests
      regenerated via the committed scripts.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
- [ ] `docs/results.md` dated entry + `docs/e6-drt.md` /
      `docs/status.md` in step.
