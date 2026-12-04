# Acceptance — drt-unrouted-analysis-s4

- [ ] `test_unrouted_probe_picorv32_s4` + `test_unrouted_probe_gcd_s4`
      exist, run the s4+displacer posture, print the full
      probe report (class table + attach crosstab), and literal-pin
      the measured counts including zeros.
- [ ] `docs/results.md` entry: s4 decomposition table (pins +
      distinct nets per class) for picorv32 and gcd, vs the
      steered-default pins; committed extract(s) per the `.log`
      convention.
- [ ] Which classes shrank / persisted / grew under s4 is stated
      explicitly — the "true floor" candidates named.
- [ ] A next-mechanism recommendation per dominant class is
      recorded (named residuals, not implementation).
- [ ] Output-invariant: picorv32 s4 DEF sha256
      `3804c7bf94a113a3a58192cd96a91ad7d3f1b653ccdfc2cde9594bf5ce46cb6c`
      + unrouted=1452 unchanged; gcd s4 unrouted=53; probe is
      post-pass only.
- [ ] `cargo test --workspace --profile verify` + clippy pass.
