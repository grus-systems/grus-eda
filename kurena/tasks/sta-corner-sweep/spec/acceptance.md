# Acceptance — sta-corner-sweep

- [ ] Corner-sweep mechanism implemented (CLI subcommand or
      committed thin script — choice justified in commit).
- [ ] Corner table schema documented; per-corner WNS setup/hold,
      TNS, violation + endpoint counts, wall time emitted.
- [ ] Validated on ≥2 real sky130 corners (or the availability
      limit named) with the aggregate table in `docs/results.md`.
- [ ] Each corner's numbers come from a real `sta` run; worst-
      corner summary present.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass; existing `sta` behavior unchanged.
