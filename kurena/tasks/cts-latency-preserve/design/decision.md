# cts-latency-preserve — Decision rule

Applied to the completed Phase-B table. Two outcomes: a production
change (only on a dominating configuration) or a documented negative
result. Both are acceptable ticket outcomes; shipping a non-dominating
change is not.

## Dominance criteria (pre-registered)

All comparisons are against **V0** — the fresh v0.18.27 re-measure on
identical hash-pinned inputs (not the gitignored previous legs and not
the committed census, which is the pre-change baseline).

A candidate configuration C **dominates** iff all of:

1. **jpeg stdev not regressed**: `stdev_C(jpeg) ≤ stdev_V0(jpeg) +
   0.3 ps` (13.352 + 0.3 = 13.652 ps). The band absorbs legalization
   chaos between mixes; runs are deterministic so exceedances are real
   signal, and the actual value is recorded either way.
2. **jpeg slope not regressed**: `slope_C(jpeg) ≤ slope_V0(jpeg) +
   0.02 ps/µm` (0.17276 + 0.02 = 0.19276 ps/µm).
3. **picorv32 lat_min materially recovered**: `lat_min_C(picorv32) ≤
   0.7373 ns` — at least half of the 25.3 ps regression
   (0.724697 → 0.750003) recovered toward the pre-change value.
   ≥ 75% recovery (≤ 0.7310 ns) is "strong"; between 50–75% is
   adoptable only if no better configuration exists — the decision
   card sees the full table.
4. **No structural guardrail break**:
   - `dummy_loads` total does not explode — the mixed-strength failure
     signature was ~90 dummies vs ~52 baseline-era on jpeg; treat
     > ~1.5× V0's dummy count on either design as a break.
   - `inserted_instances` growth < ~5% vs V0 on either design.
   - picorv32 stdev/slope/spread/wcs movements are *reported*, not
     gated — the spec's tradeoff explicitly prices picorv32 variance
     against its latency — but a picorv32 stdev regression > +1.0 ps
     vs V0's 8.755 ps must be named in the results entry as the cost
     being paid.
   - No e2e floor (`CtsTol::GCD_CTS`, `PICORV32_CTS`,
     `PICORV32_CTS_SKEW_ABS_NS`) needs *loosening*; tightening or
     holding is fine and is re-measured, not assumed.
   - gcd tree unchanged or golden regeneration justified by the
     before/after evidence in the same commit.

If several configurations qualify, the **simplest rule wins**:
const retune < wirelength gate < any deeper mechanism; on a tie within
a shape, the configuration with the better combined surface (lat_min
recovery first, then jpeg margins) wins. The choice and its rationale
are recorded in the results entry and the e5-cts.md rule text.

If **no** configuration qualifies → negative result (below). A
configuration that wins on latency but loses the jpeg win is *not* a
candidate — that is the tradeoff the ticket exists to avoid.

## Production-change shapes (only if dominance is met)

### Shape T — threshold retune

The winning leg is expressible as new values for
`LEAF_UPGRADE_TAU_NS` / `TRUNK_UPGRADE_TAU_NS` (or one gate at
`f32::INFINITY`-equivalent expressed as a documented "closed" value —
prefer a real calibrated const over `INFINITY` in shipped code; e.g.,
a trunk threshold above every observed trunk severity with the
histogram cited, or restructure so the closed side is simply not
admitted). Diff: the two consts + their doc comments citing the
results entry. No signature or helper changes; existing
`pick_buffer` tests pass thresholds explicitly and stay green.

### Shape W — wirelength-gated leaf severity

The winning leg is the scratch wirelength gate promoted:

- New pure helper beside `group_wire_tau_ns` — e.g.
  `group_mean_branch_um(members, dbu_per_micron) -> f32` — unless the
  winning statistic is the bbox half-perimeter `pick_buffer` already
  computes for `c_est` (then no helper is needed; prefer that on
  ties).
- `pick_buffer` learns which severity applies per call: a small enum
  (e.g. `UpgradeGate { TauNs(f32), SpanUm(f32) }`) or equivalent —
  `run_cts` passes the leaf gate at `level == 0` and the trunk tau
  gate above, keeping `pick_buffer` level-agnostic and
  gate-explicit in tests, same convention as the `upgrade_tau_ns`
  parameter today.
- New const(s) in µm with doc comments citing the calibration dump
  and results entry — named tuning consts, not `CtsConfig` knobs
  (same rule as `BALANCE_*`/`REPAIR_*`).
- Unit tests mirroring the `group_wire_tau_ns` suite (exact /
  degenerate / monotone) plus `pick_buffer` gate tests for the new
  dimension — see `tests.md`.

### Either shape also requires

- `[workspace.package]` patch bump in `Cargo.toml` (0.18.27 →
  0.18.28; behavioral fix under the 0.x rule).
- `generate_cts_ours.sh gcd` re-run; `git diff` decides golden
  regeneration (gcd's segments are tiny — a leaf-wirelength gate *can*
  move it where a tau gate could not; check, don't assume).
- e2e floor re-measure via `cargo test --workspace --profile verify`
  on `cts_e2e`/`cts_decomposition`; re-pin only where measured values
  improve or hold — never loosen; each moved const's comment cites
  the new results entry (named-residual protocol).
- picorv32 ours artifacts regenerated locally via
  `generate_cts_ours.sh picorv32` (gitignored — drift freshness for
  the probe's informational comparison only).
- Determinism: two `grus-eda cts` runs on the same input → identical
  SHA-256, recorded in the results entry.

## Negative-result criteria

Close as a documented negative result iff no configuration dominates.
The record must contain, in `docs/e5-cts.md` (a §2.5 addendum or §5
gap bullet — implementer's choice, keep it tight) and the results
entry:

- **The intrinsic tradeoff, stated mechanistically**: strong buffers
  buy arrival-variance reduction (jpeg stdev/slope) at the price of
  input-capacitance loading that every tree level above pays in
  insertion latency; leaf strength must stay uniform per level
  (mixed leaf measurably worse), so the only remaining degrees of
  freedom — level-uniform strength per design-agnostic geometry gate —
  were measured and none separated jpeg's win from picorv32's cost.
- **The full experiment table** (spec acceptance): latency
  decomposition by level (Q1), the threshold/wirelength scan evidence
  on both designs (Q2), leaf-only/trunk-only/both latency cost and
  jpeg-win attribution (Q3), and the per-configuration net assessment
  (Q4) — including every negative leg.
- **What was ruled out and why**: e.g., "no tau threshold separates
  the leaf distributions (overlap table); no µm statistic separates
  them either (separability table); the 2×2 factorial shows the
  jpeg win is leaf-driven while picorv32's latency cost is
  [level]-driven, so no level-uniform rule recovers both" — filled
  from the actual measurements, not anticipated here.
- Explicit statement that production code is unchanged and why that
  is the honest outcome (the tradeoff is measured, not assumed).
