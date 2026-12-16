# drt-met1-underuse acceptance

## Phase A (required)

- [ ] Design doc pre-registers the verdict gate (bottleneck
      class definitions + thresholds) **before** probe results
      are examined.
- [ ] Met1 supply/demand table committed: track capacity,
      consumed-by-access vs through-route split, saturation
      regions; oroute comparison on the same regions.
- [ ] Access-stack census: fraction of endpoints with failed/
      expensive met1 access; whether met1 is offered for
      through-routing by construction (answered from code +
      track data, not assumption).
- [ ] Cost-term audit: every `edge_cost` term that
      discriminates by layer, listed with its met1 effect.
- [ ] Counterfactual probe(s) run on small design(s) (+ picorv32
      sampled-net probe if feasible): met1 WL share movement vs
      unrouted delta recorded.
- [ ] Verdict recorded: `access-stack` / `track-supply` /
      `cost-term` / `structural` / `diffuse` with numbers.
- [ ] Every leg `cmp`-clean where the tool permits; runtimes
      recorded.

## Phase B (conditional — only on `mechanism-named`)

- [ ] One bounded fix ships for the named bottleneck.
- [ ] picorv32 default posture non-regression: unrouted ≤ 1,814,
      `lef_expressible` findings ≤ pinned residuals; met2+ WL
      share moves toward oroute (target: measurable reduction,
      exact threshold pre-registered in design doc); antenna
      join stays exact.
- [ ] gcd control green; determinism `cmp`-clean; prove-red on
      golden changes.
- [ ] Version bump in the same commit as the functional change.
- [ ] If arms breach gates: arm results recorded, measurement-
      only landing, no `crates/` src change, no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` dated entry: design, ours vs OpenROAD
      per axis, runtimes.
- [ ] `docs/e6-drt.md` + `docs/status.md` updated.
