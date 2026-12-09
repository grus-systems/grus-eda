# drt-met1-hull-penalty acceptance

## Phase A (required)

- [ ] Design doc pre-registers the ship gate (unrouted ≤ 1,814,
      met2+ share delta threshold, antenna ≤ 119, findings,
      gcd control, determinism) **before** arm results are
      examined.
- [ ] Bounded site implemented: met1 hull-interior legal-but-
      costly (mask lifted for met1 only, penalty priced); li1
      mask unchanged. Site choice + rationale recorded.
- [ ] ≥3 penalty magnitudes swept on gcd + aes + picorv32
      default posture; per-arm routed/unrouted/WL/met1 share/
      met2+ share/antenna count table committed.
- [ ] Verdict recorded: `shipped` / `penalty-insufficient` /
      `penalty-futile` with numbers.
- [ ] Every probe leg `cmp`-deterministic across two runs;
      runtimes recorded.

## Phase B (conditional on `shipped`)

- [ ] Winning penalty is the shipped default posture.
- [ ] `picorv32.drt.ours.routed.def` + reference JSON
      regenerated via `generate_drt_ours.sh`; `check_drt_ours.sh`
      verify lanes green; goldens updated with prove-red.
- [ ] All ship-gate invariants hold on the regenerated artifacts
      (not just probe emits).
- [ ] Version bump in the same commit as the functional change.
- [ ] `docs/results.md` dated entry (arm table + shipped
      numbers + runtimes); `docs/e6-drt.md` + `docs/status.md`
      updated.

## Measurement-only landing (if no arm ships)

- [ ] Arm table + verdict in `docs/results.md`; `e6-drt.md`
      follow-up note records which penalty outcomes were
      tested.
- [ ] No `crates/` src diff, no version bump, committed DEFs and
      goldens untouched.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
