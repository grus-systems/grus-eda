# place-penalty-regime — Documentation updates

## `docs/e2-placement.md`

The E2.3 section describes the old regime and must be brought in step
with the code (repo rule: docs and code move together).

- **Done-criteria table, E2.3 row (~line 13)**: "Converges to overflow
  τ ≤ 0.10 in < 300 iterations" → update the iteration bound to the new
  default budget (e.g. "within the configured `max_iters` budget",
  naming the shipped value).
- **Init bullet (~line 177–178)**: replace
  `λ₀ = 0.15 · ‖∇W(x₀)‖₁ / ‖F(x₀)‖₁` with the fixed-regime formula
  `densityPenalty = factor · ‖∇W(x₀)‖₁ / ‖F(x₀)‖₁` (factor = the
  shipped `DENSITY_PENALTY_FACTOR`, default the RePlAce 0.00008), and
  state that the penalty is **fixed for the whole run** — RePlAce
  regime, Cheng et al. TCAD 2019.
- **Iteration-step bullets**: the preconditioned-gradient formula's
  `λ_k` becomes the fixed `densityPenalty`; **delete** the "Update
  λ_{k+1} using RePlAce Eq. 11 …" bullet entirely (the geometric
  `λ *= μ` machinery no longer exists) and replace it with one line
  noting convergence is driven by the overflow-adaptive γ schedule.
- **Stop bullet (~line 193)**: "or at `max_iters = 300`" → the new
  default value.
- No other sections move: E2.1/E2.2 algorithms, E2.4 legalizer, and the
  `--diag-json` phase descriptions are unchanged (the
  `cg_initial_place`/`global_placement` boundaries and schema are
  stable; only the numbers they report change).

## `docs/results/2026-12.md`

New dated entry at the end of the file, same shape as the
`place-b2b-initial` entry: regime description (fixed RePlAce penalty,
factor value used and why, `max_iters` value), the per-design
before/after table (iterations, GP HPWL, legalized HPWL, runtime,
final overflow), the golden-regeneration note, the byte-determinism
sha256 pair, the terminal-gamma sharpness numbers, and the verify-lane
results. Record failed/divergent tuning attempts too if the factor
sweep ran (repo rule: keep failed runs in the log with root cause).

## `docs/status.md`

- E2 "PASS" paragraph (~lines 54–61): update only if the measured
  legalized-HPWL numbers move the recorded figures (picorv32 +4.46%,
  jpeg +0.54%, the B2B-era wording). Fill from actual runs — do not
  pre-write. If the fixed regime improves picorv32's high-fanout gap,
  say so with the measured number; the detailed per-net probe
  measurement is explicitly post-merge.
- If any design's legalized gap lands within ~0.5pt of the 5% bound,
  note it as a watch item rather than editing the bound.

## Commit message

Conventional `feat:` (algorithm-regime replacement, matching the
`place-b2b-initial` precedent). Body must contain:

- bullet list of what changed (fixed penalty init formula + factor,
  removed geometric growth, new `max_iters`, dead-code removal);
- the before/after table (iterations, GP HPWL, legalized HPWL, runtime,
  final overflow per design);
- `DENSITY_PENALTY_FACTOR` final value + tuning rationale if ≠ 0.00008;
- golden regeneration note (`latchscale_s1.placed.def` before/after
  HPWL);
- byte-determinism sha256 evidence;
- agent trailer per repo convention.
