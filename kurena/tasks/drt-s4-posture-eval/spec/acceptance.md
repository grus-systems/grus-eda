# acceptance: drt-s4-posture-eval

- [ ] Every routed test design (gcd, picorv32, aes, ibex, jpeg) has
      a measured leg under **both** postures: shipped default and
      `--res-hist-step 4 --ripup-mode displacer`, with unrouted
      nets/pins, `route_ms`, iterations fired, and DRC/antenna
      counts recorded.
- [ ] jpeg legs state their `--max-iters` cap explicitly and the
      comparison labels capped vs uncapped legs.
- [ ] At least one s4 leg is re-run and produces a byte-identical
      DEF (determinism spot-check).
- [ ] `docs/results.md` contains the per-design decision table:
      unrouted Δ, route_ms ratio, DRC/antenna Δ, and a per-design
      recommendation (keep opt-in / preset / default-candidate)
      with reasoning recorded **before** any code change is
      proposed.
- [ ] If the data supports a posture change, the recommendation
      names the concrete follow-up ticket; if not, the named
      residual explains why the posture stays opt-in.
- [ ] No routing-code changes: diff touches only test legs,
      extract `.log` commits, and docs.
- [ ] Long legs ran in the main checkout `tests/designs/*/runs/`
      (gitignored), never `.kurena/wt/`.
- [ ] `cargo test --workspace --profile verify` + clippy
      `-D warnings` green.
