# drt-router-quality-scoping acceptance

## Phase A (required)

- [ ] Design doc pre-registers the verdict gate (dominant class
      definition + thresholds) **before** decomposition tables
      are examined.
- [ ] Per-layer wire/via census for both DEFs committed
      (picorv32 ours vs OpenROAD), including met2+-share split
      violating vs non-violating nets.
- [ ] Detour-ratio distribution (actual vs Manhattan/HPWL lower
      bound) for both DEFs, with top-decile share.
- [ ] Rip-up/iteration census: pass counts, negotiated-vs-final
      wirelength delta, late-pass upper-layer concentration.
- [ ] Geometric-floor spot check: ~20 `pocket_geometric` walls
      classified as genuinely-immovable vs self-inflicted-by-
      early-routing, with the sample listed.
- [ ] Verdict recorded: one of `layer-allocation` /
      `detour-quality` / `ripup-churn` / `floor-is-real` /
      `diffuse`, with the numbers behind it.
- [ ] Every leg `cmp`-clean across two runs where the tool
      permits; runtimes recorded.

## Phase B (conditional — only on a named dominant class)

- [ ] One bounded fix ships for the named class.
- [ ] picorv32 default posture non-regression: unrouted ≤ 1,814,
      `lef_expressible` findings ≤ pinned residuals; antenna
      join stays exact vs `check_antennas`.
- [ ] gcd control green; determinism `cmp`-clean; prove-red on
      any golden change.
- [ ] Version bump in the same commit as the functional change.
- [ ] If no bounded fix qualifies: measurement-only landing —
      decomposition + sharpened residual; no `crates/` change,
      no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` entry: date, design, ours vs OpenROAD
      numbers per axis, runtimes.
- [ ] `docs/e6-drt.md` + `docs/status.md` updated with the
      scoping outcome.
