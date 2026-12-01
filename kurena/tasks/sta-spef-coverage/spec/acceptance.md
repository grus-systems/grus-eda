# Acceptance — sta-spef-coverage

- [ ] Construct census table in `docs/results.md`: units,
      `*D_NET` features, coupling caps, name escapes across all
      committed SPEFs (jpeg/ibex/picorv32 rcx+guide included).
- [ ] Parse smoke coverage: every committed `.spef` under
      `tests/designs/` parses (or each failure is a named,
      fixed bug); per-file result + timing recorded.
- [ ] Coupling-cap half-to-owner verified on a real
      hierarchical/bus SPEF with a spot-check number.
- [ ] Reader fixes pinned by unit tests per construct; existing
      SPEF gates (gcd/picorv32/aes/ibex) unchanged.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
