# drt-antenna-attrib acceptance

## Phase A (required)

- [ ] Design doc pre-registers the verdict gate (dominant
      mechanism >50% share required for `mechanism-named`;
      otherwise diffuse → measurement-only) **before**
      decomposition tables are examined.
- [ ] 119 violating nets decomposed: violated-layer/rule
      distribution, wire-vs-gate area ratio distribution, net-class
      and layer correlations — table committed to the design doc
      or `docs/results.md`.
- [ ] Same decomposition run on OpenROAD's `picorv32.routed.def`
      (19 violations) for comparison.
- [ ] Diode census: antenna-diode cell counts in both DEFs;
      whether OpenROAD's route inserts them and ours never does
      is answered explicitly.
- [ ] All four mechanism hypotheses evaluated with numbers;
      verdict recorded (`mechanism-named` with the dominant
      class + share, or diffuse residual).
- [ ] Every probe leg `cmp`-clean across two runs where the
      tool permits; runtimes recorded.

## Phase B (conditional — only on `mechanism-named`)

- [ ] One bounded fix ships for the named mechanism.
- [ ] `drc::antenna` join stays exact vs `check_antennas` on the
      regenerated DEF (per-net join, not just totals).
- [ ] picorv32 default-posture routed nets do not regress
      (unrouted ≤ 1,814; `lef_expressible` findings ≤ pinned
      residuals); gcd control green.
- [ ] Determinism `cmp`-clean; golden changes carry prove-red.
- [ ] Version bump in the same commit as the functional change.
- [ ] If no bounded fix qualifies: measurement-only landing —
      decomposition + sharpened residual; no `crates/` change,
      no version bump.

## Always

- [ ] `cargo test --workspace --profile verify` green;
      `cargo clippy --workspace --all-targets -- -D warnings`
      clean.
- [ ] `docs/results.md` entry: date, design, ours vs OpenROAD
      antenna numbers, decomposition shares, runtimes.
- [ ] `docs/e7-drc.md` §20 and `docs/status.md` E7 row updated
      with the attribution outcome.
