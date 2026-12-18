# Acceptance: cts-dummy-params

- [ ] `CtsConfig` has a `dummy_cells: Vec<String>` field whose `Default` is exactly the previous seven `DUMMY_CANDIDATES` entries in order (`clkbuf_1/2/4/8/16`, `clkinv_2`, `inv_6` with the `sky130_fd_sc_hd__` prefix).
- [ ] `dummy_candidates` resolves the caller-supplied list; no code path still reads a hardcoded sky130 dummy list.
- [ ] `grus-eda cts --help` shows `--dummy-cells` with the default and the ordering/tie-break contract.
- [ ] Empty `--dummy-cells` is a CLI usage error; unknown or wrong-shaped cells remain loud runtime errors naming the macro.
- [ ] With no flags, the constructed `CtsConfig` is field-for-field identical to the previous default — existing CTS tests and goldens pass byte-identically, unmodified.
- [ ] Evidence exists that a non-default `--dummy-cells` value reaches candidate resolution.
- [ ] `cargo test --workspace --profile verify` passes; clippy lane passes with `-D warnings`.
- [ ] `[workspace.package] version` is `0.18.23`, bumped in the same commit as the functional change; `Cargo.lock` agrees.
- [ ] No changes outside the declared `## Files` list.
- [ ] No PDK inference, prefix magic, or dummy-list derivation from `--buf-list` anywhere in the change.
