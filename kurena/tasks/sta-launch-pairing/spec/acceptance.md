# Acceptance — sta-launch-pairing

- [ ] Probe executed per `design/probe.md`; the firing candidate
      mechanism (parity realign / event-field / missing event)
      named with dumped evidence in `docs/results.md`.
- [ ] Fix implemented per the probe-selected fix shape;
      `latch_parasitic` strict residual reported before/after in
      both modes (baseline 19 zero_wire / 19 spef fields).
- [ ] `hold_violations` and `wns_min`/`tns_min` gaps resolved or
      re-attributed with evidence.
- [ ] No regression: all `sta_edge/*` fixtures and design-level
      STA goldens (gcd/picorv32/aes/ibex/jpeg) unchanged or
      improved — the both-parity change's added-candidate
      surface explicitly diffed.
- [ ] Goldens untouched; determinism preserved.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
