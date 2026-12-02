# Acceptance — sta-spef-strict

- [ ] Design doc derives OpenSTA's min/hold launch-selection
      rule from observable outputs (no GPL source reading) and
      specifies the corrected `par_min`/`dom_min` pairing plus
      the gated-clock slew fix.
- [ ] Strict residual reduced: `latch_parasitic` zero_wire/spef
      pinned field counts reported before/after (baseline 19/98);
      every moved field root-caused in `docs/results.md`.
- [ ] `hold_violations` ours-vs-ref gap (1 vs 0) resolved or
      re-attributed with evidence; `pulse_width` row count and
      `required_ns` ~2× divergence explained/fixed.
- [ ] No regression: all `sta_edge/*` fixtures, `latchscale`/
      `latch_parasitic` census tests, and the design-level STA
      goldens (gcd/picorv32/aes/ibex/jpeg) unchanged or improved.
- [ ] Goldens untouched (`reference*.json` regenerated only via
      committed OpenSTA scripts if a re-pin is genuinely needed,
      with the reason recorded).
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
