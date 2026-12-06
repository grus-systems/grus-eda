# acceptance: drt-quality-preset

- [ ] `grus-eda drt` accepts a named preset selecting
      `res_hist_step=4` + `ripup_mode=displacer`; `--help`
      documents it.
- [ ] Preset argv produces a DEF **byte-identical** to the
      explicit `--res-hist-step 4 --ripup-mode displacer` argv
      on at least gcd and picorv32 (committed leg pair or test
      assertion with recorded sha256).
- [ ] Interaction with explicit `--res-hist-step` /
      `--ripup-mode` is defined, documented, and tested.
- [ ] Default and BothParties postures are untouched (existing
      digest/xxh3 pins still pass unmodified).
- [ ] `docs/e6-drt.md` + `docs/status.md` record the preset
      name, its measured basis (link to the eval table), and
      the aes/jpeg keep-opt-in caveat.
- [ ] Version bumped in `Cargo.toml` in the same commit.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green.
