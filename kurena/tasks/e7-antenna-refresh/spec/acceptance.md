# e7-antenna-refresh acceptance

## Required

- [ ] `gcd.drt.ours.routed.def` regenerated at HEAD; if bytes
      differ from the committed file, the diff is explained
      (which routing change moved it) and the committed file +
      dependent goldens are updated consistently.
- [ ] `picorv32.drt.ours.routed.def` regenerated at HEAD
      (release binary, default posture, detached multi-hour leg
      completed or its status honestly recorded).
- [ ] `check_drt_ours.sh gcd` and `check_drt_ours.sh picorv32`
      both run to completion in the container; their assertions
      green or every delta explained per-rule/per-net.
- [ ] `<d>.drt.ours.reference.json` files regenerated and
      committed where tracked.
- [ ] `docs/results.md` entry: date, design, ours antenna
      net/pin violations vs OpenROAD committed numbers, Magic
      `lef_expressible` surface delta, runtimes — including the
      multi-hour picorv32 emit leg.
- [ ] `docs/e7-drc.md` §20 updated: the "antenna surface
      untested" residual replaced with measured numbers; stale
      spec-text counts corrected.
- [ ] `docs/status.md` E7 row updated if the antenna surface
      status changed.
- [ ] If picorv32 emit cannot complete in the run: land gcd +
      document the picorv32 leg as pending with the exact
      reproduction command — do not fake the surface.

## Conditional

- [ ] No router/DRC code changes — artifact + docs refresh only.
      A correctness finding is recorded and named, not fixed.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] Determinism evidence: gcd `--verify` byte-equal, or the
      reason it was not run recorded.
- [ ] Version bump iff shipped output changes (expected none).
