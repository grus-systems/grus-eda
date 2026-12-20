# place-penalty-regime — Implementation finding: ticket is infeasible as specified

**Verdict: FAIL per the spec's own escape clause.** The fixed-penalty
regime was implemented exactly as `regime.md` specifies (verified
compiling), then swept over `DENSITY_PENALTY_FACTOR` on all six test
designs. **No single factor both converges every design to
`stop_overflow = 0.10` and keeps legalized HPWL within the 5%
OpenROAD-reference bound.** jpeg does not converge at *any* tested
factor even with 5x the iteration budget; every design that does
converge does so only at a penalty that collapses HPWL far outside
the bound. Per `regime.md`'s tuning protocol ("if no factor
converges, the ticket fails and the finding is reported, not patched
around"), the code was reverted and this document records the
evidence. The attempted diff is preserved at
`/tmp/nesterov-fixed-penalty-attempt.patch` (session artifact).

## What was implemented (then reverted)

- `const DENSITY_PENALTY_FACTOR: f64` replacing `lambda_k`; penalty
  computed once pre-loop as `factor * norm_wl / norm_force` (L1 norms
  at `v_0 = u_0`, per spec).
- Removed `lambda_k`, `mu_k`/`mu_max`/`exponent`, `hpwl_cur`,
  `est_hpwl_um`, `tau_k`-fed penalty update, and the per-iteration
  `compute_hpwl_um` pass.
- `NesterovConfig::default().max_iters` 300 -> 1000.
- Temporary env hooks `GRUS_EDA_DENSITY_PENALTY_FACTOR` /
  `GRUS_EDA_MAX_ITERS` used for the sweep; both removed on revert.
- `cargo check` clean; `test_gcd_nesterov_global_placement` fails at
  the spec factor (see below).

## Sweep evidence

`grus-eda place` (release build of the attempted regime) on each
`tests/designs/<d>/<d>.floorplan.def`; legalized `final_hpwl` is the
`place` stdout DBU figure; reference is `*.reference.json`
`placed_hpwl_dbu`. "no converge" = `final_overflow > 0.10` at the
iteration limit.

| design | spec factor 8e-5 | sweep outcome (factor -> result) | best-case legalized vs ref |
| --- | --- | --- | --- |
| gcd | ovf 0.46 @1000 iters, no converge | 30 -> no converge @5000 (0.1675); 50 -> no converge @5000 (0.1245); **70 -> converged, legal 4,387,062 dbu (-3.1%)**; 90/100/300/1000 -> converge 6-9 iters but hpwl ~5,000 um (worse) | **PASS only at factor ~70** |
| aes | no converge | 20k/40k/80k/120k -> plateau ovf ~0.11-0.36; 140k -> ovf 0.1047, legal 359,888,058 (+7.1%); **160k -> converged 795 it, legal 367,585,698 (+9.3%)**; 180k -> converged 447 it, +14.0%; 200k -> converged 371 it, +18.0% | **FAIL: converge needs >=~150k, HPWL then >= +9.3%** |
| jpeg | no converge | 20k -> ovf 0.3618, legal 1,031,589,706 (-0.005%); 150k -> ovf 0.2319, legal 1,296,201,148 (+25.7%); 300k -> ovf 0.1902 @1000 it AND **ovf 0.1889 @5000 it**, legal 1,225,218,803 (+18.8%) | **FAIL: never converges (5000-iter plateau ~0.19); HPWL also fails at converging-adjacent factors** |
| ibex | no converge | 20k -> ovf 0.2324, legal 436,217,109 (+4.2%); 150k -> ovf 0.1270; **300k -> converged 1329 it @5000 budget, ovf 0.0993, legal 536,044,256 (+28.1%)** | **FAIL** |
| picorv32 | no converge | 20k -> ovf 0.1506, legal 230,247,933 (+13.8%); **100k -> converged 45 it, legal 514,129,157 (+154%)**; 300k -> converged 17 it, legal 941,811,532 (+365%) | **FAIL catastrophically** |
| latchscale_s1 | n/a (own golden) | 20k -> converged 10 it, ovf 0.0785, legal 22,327,750 dbu (**+36.7% vs golden 16,332,783**) | **FAIL vs golden** |

Gradient-norm ratios measured at `v_0` (for the record): gcd
~1.4e-3, picorv32 ~3.5e-6, aes ~5.8e-6 — the spec factor 8e-5 maps
to penalties spanning ~1e-7 (aes) to ~1e-4 (gcd), i.e. 3-4 orders of
magnitude below what convergence requires on the large designs.

## Root cause

1. **Missing mechanism, not missing magnitude.** Our density model
   (`compute_density_and_forces`) produces only the smooth global
   electrostatic field. RePlAce's published fixed-penalty regime
   co-evolved with its *local per-bin overflow repulsion* term —
   targeted spreading of over-full bins. Without it, wirelength and
   the global density field reach a force equilibrium that plateaus
   above `stop_overflow` (jpeg ~0.19, ibex ~0.10, aes ~0.105-0.11,
   picorv32 ~0.15 at moderate factors). The plateau is stationary —
   jpeg shows zero descent over 5000 iterations.
2. **Breaking the equilibrium destroys HPWL.** The only way a fixed
   penalty reaches tau <= 0.10 is to make density dominate absolutely
   (aes >= ~1.0 effective penalty, picorv32 >= ~0.35, ibex ~1.0,
   latchscale ~8.5). At that point the placement converges to a
   near-uniform spread: picorv32 legalized HPWL is 2.5-4.6x the
   reference, aes +9-18%, ibex +28%, latchscale +37%.
3. **The old regime worked by temporal separation.** `lambda_k`
   started at `0.15 * ratio` (~1e-7..1e-4 — wirelength-dominated, so
   the placement built a good WL scaffold early) and compounded by
   `mu_k <= 1.09` per iteration to O(0.1-1) by convergence — density
   cleanup happened *after* WL structure existed. A fixed penalty
   cannot reproduce two-phase dynamics: it is either too weak
   (equilibrium plateau) or too strong (immediate density
   domination).
4. **The spec's premise about the reference is inaccurate.** Current
   OpenROAD does *not* keep the density penalty fixed. In
   `src/gpl/src/nesterovBase.cpp`, `initDensity2` sets
   `densityPenalty_ = (wireLengthGradSum_ / densityGradSum_) *
   initDensityPenalty` once (matching our new init formula), but
   `updateNextIter` then applies `densityPenalty_ *= phiCoef` every
   iteration, where `phiCoef = getPhiCoef(scaledDiffHpwl)` is bounded
   by `minPhiCoef`/`maxPhiCoef` (~0.95/1.05 per PlaceOptions) and
   responds to the HPWL trend — an overflow-adaptive multiplicative
   schedule, not a constant. OpenROAD also has machinery we lack:
   backtracking line search on the step, divergence snapshot/revert
   (`guardIncrementalDensityPenalty`), routability inflation, and
   region decomposition.

## Options for respec (not chosen here — ticket decision needed)

- **(a) Reframe, don't remove:** keep a multiplicative penalty
  update but replace the geometric `mu_k` schedule with an
  OpenROAD-style `phiCoef` driven by scaled HPWL delta (bounded
  ~[0.95, 1.05]). Smallest delta from current code; directly mirrors
  the actual reference behavior the ticket cites.
- **(b) Scope expansion:** add RePlAce's local overflow-bin
  repulsion to the density solver, then re-evaluate the fixed
  penalty. This is the mechanism the paper's regime actually
  assumes; largest change, touches "no changes to density solver".
- **(c) Per-design or auto-tuned factor:** violates the "one global
  constant" requirement; listed only for completeness.

## Verification status of this finding

- Attempted implementation compiled clean (`cargo check`); gcd test
  fails at spec factor as predicted by the sweep.
- All sweep numbers above are from actual `place` runs on the
  attempted build (release profile), not estimates.
- Working tree reverted to the spec base: `nesterov.rs` and
  `latchscale_s1.placed.def` restored; `git status` clean.
