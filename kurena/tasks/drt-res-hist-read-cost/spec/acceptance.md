# Acceptance — drt-res-hist-read-cost

- [ ] Profile split recorded in `docs/results.md` BEFORE the fix
      is chosen: where the step-4 picorv32 read-side time goes.
- [ ] `--res-hist-step 4` picorv32 route completes; `route_ms`,
      unrouted census, `iter_prov` tail, peak RSS recorded vs the
      step-0 leg. gcd step-4 leg re-run too (unrouted gain
      preserved or honestly regressed — numbers either way).
- [ ] If a defensible bound is met (≤ ~3× step-0 picorv32 wall)
      AND evidence is good, default-flip is presented as a
      decision, not taken silently; otherwise
      `RES_HIST_STEP_DEFAULT = 0` stands and results.md says why.
- [ ] Step-0 output byte-identical (digests, goldens,
      `GCD_OCC_OFF_DIGEST`); determinism preserved.
- [ ] `cargo test --workspace --profile verify` and clippy
      `-D warnings` pass.
