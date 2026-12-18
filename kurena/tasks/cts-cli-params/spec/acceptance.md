# Acceptance — cts-cli-params

- [ ] `grus-eda cts --help` documents `--buf-list`, `--root-buf`,
      `--wire-layer`, and `--max-loads`, each stating its default;
      `--buf-list` states the strongest-to-weakest ordering contract.
- [ ] With no new flags passed, the `CtsConfig` handed to `run_cts` is
      field-for-field identical to the previous `CtsConfig::default()`
      behavior: same buffer list, same root buffer, same wire layer, same
      max-loads.
- [ ] `--buf-list` accepts a single whitespace- or comma-separated value
      in the TritonCTS spelling; an empty list after splitting/trimming is
      a CLI usage error with a nonzero exit before any file loading, never
      a panic.
- [ ] Committed proof that non-default values reach the config: a test or
      recorded invocation demonstrating that a non-default macro or layer
      name is what `run_cts` sees (naming it in its own error is
      acceptable evidence).
- [ ] No existing test, golden file, or expectation is edited; the CTS
      test suite passes unchanged because defaults are unchanged.
- [ ] `[workspace.package] version` is `0.18.22` and `Cargo.lock` matches,
      in the same commit as the functional change.
- [ ] `docs/e5-cts.md` (or the file documenting the CLI surface) documents
      the four flags in the established style.
- [ ] No default behavior change, no PDK inference or prefix magic, no
      probe-harness changes, no other subcommands touched.
- [ ] `cargo test --workspace --profile verify` and
      `cargo clippy --workspace --all-targets -- -D warnings` pass.
