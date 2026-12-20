# place-penalty-regime — Solver regime change

All line numbers refer to `crates/grus-eda-core/src/placement/
nesterov.rs` at the spec base (0.18.26). The change is confined to
`run_nesterov_placement_impl`; nothing before the density/WA gradient
evaluation at `v_0` moves.

## What stays identical

- B2B initial placement, the deterministic perturbation, `init_hpwl_um`,
  `init_tau` (first `compute_density_and_forces`), `gamma_0`, the
  `gamma_k = base_gamma * 10^(2*(tau_k - 0.10))` schedule evaluated at
  every `v_k`, the k==0 reuse of the initial WA gradient, the
  preconditioned-gradient formula shape
  `(wl_g - penalty * force) / denom`, the BB step-size rule and its
  `0.25/2.0 * alpha_prev` clamp, the Nesterov momentum update, core
  clamping, the `tau_k <= stop_overflow` early-exit, and the post-loop
  overflow recheck on `u`.
- `NesterovConfig` fields and their semantics; `stop_overflow = 0.10`,
  `target_density = 0.60`, `grid_m_override` plumbing.

## The change

### 1. Fixed density penalty (replaces geometric growth)

Add near the top of the file (with the other module constants):

```rust
/// RePlAce density-penalty factor (Cheng et al., TCAD 2019): the penalty
/// is set once from the gradient-norm ratio and never grows; overflow
/// convergence is driven by the WA gamma sharpening schedule instead.
const DENSITY_PENALTY_FACTOR: f64 = 0.00008;
```

Replace the current initialization (today: `0.15 * ratio`):

```rust
let density_penalty =
    (DENSITY_PENALTY_FACTOR * norm_wl / norm_force.max(1e-9)) as f32;
```

`density_penalty` is immutable for the whole run. In the loop, replace
every `lambda_k` use with `density_penalty`:

- denominator: `(pin_cnt[c] + density_penalty * cell_area[c]).max(1.0)`
- gradient: `(wl_gx[c] - density_penalty * force_x[c]) / denom` (and y)

### 2. Delete the per-iteration penalty update and its dead weight

Remove, in the loop tail after the Nesterov update:

- `let hpwl_next = compute_hpwl_um(...)` and `dhpwl`, `dhpwl_ref`,
  `exponent`, `mu_max`, `mu_k`, `lambda_k *= mu_k` — the entire
  "Update penalty multiplier lambda" block.
- `hpwl_cur` (init `init_hpwl_um`, updated per iteration) — dead once
  the block is gone.
- `est_hpwl_um` (computed before the loop from `num_nets` and core
  span) — only fed `dhpwl_ref`. Its removal also orphans the
  `let num_nets = design_db.num_nets();` binding at the top of the
  function (its only other use is inside `est_hpwl_um`); delete that
  binding too or clippy `-D warnings` fails on the unused variable.
- `iterations`/`converged`/`final_overflow` accounting is untouched.

Net effect per iteration: one fewer `compute_hpwl_um` pass (O(total
pins)) — iterations get cheaper even though there are more of them.

### 3. Iteration budget

`NesterovConfig::default()`: `max_iters: 300` → `1000` as the working
value. Rationale: the spec cites the reference architecture's
slow-ramp convergence at ~850 iterations; 1000 gives ~18% headroom over
that data point. After measuring all six designs (see `tests.md`), set
the final default to `ceil(worst_observed_iters * 1.25)` rounded up to
a hundreds value, clamped to at least 1000 — and record the per-design
iteration counts and runtimes in the commit message. If the worst
design converges in far fewer iterations, do not shrink the budget
below 1000 without noting why (the regime is deliberately slower per
the reference behavior).

## Expected numerical consequences (for interpreting results)

- `density_penalty` will be roughly `0.00008 / 0.15 ≈ 1/1875` of the
  old `lambda_0`, and — critically — it no longer grows by up to
  `1.09^k`. At old-regime convergence `lambda` had compounded to
  astronomical values; the fixed penalty keeps density ~orders of
  magnitude weaker relative to wirelength at the same overflow level.
  That is the intended mechanism: WA sharpening supplies the restoring
  force for stretched nets instead of density-force dominance.
- The preconditioner denominator `pin_cnt[c] + penalty * cell_area[c]`
  becomes ≈ `pin_cnt[c]` (penalty * area ≪ 1 for typical cell areas),
  i.e. the diagonal preconditioner effectively drops its density term.
  BB step sizes may grow; the existing `alpha_prev` clamp bounds the
  per-iteration change. If a design diverges or oscillates rather than
  converging slowly, that is a factor/regime finding — see the tuning
  protocol.
- `init_tau`, `initial_overflow`, `initial_hpwl_um`,
  `cg_initial_place` diag boundary, and the perturbation are all
  pre-loop and bit-identical to before. `iterations`,
  `final_overflow`, `final_hpwl_um`, and the returned coordinates all
  change.

## Tuning protocol (spec escape clause)

Convergence to `stop_overflow` on every test design is a hard
requirement. If `0.00008` leaves density too weak (a design stalls
above 0.10 or hits `max_iters` without converging):

1. Re-run `grus-eda place` on that design's floorplan DEF with
   `DENSITY_PENALTY_FACTOR` raised by decade steps (`8e-4`, `8e-3`,
   `8e-2`) until it converges; pick the smallest factor that converges
   on **all** designs with margin (not the per-design minimum — one
   global constant).
2. Record the sweep numbers (factor → per-design final_overflow /
   iterations) in the commit message and the `docs/results/2026-12.md`
   entry, per the spec's "tuning rationale and numbers documented"
   clause.
3. Do **not** compensate by raising `stop_overflow`, shrinking
   `max_iters`, or touching gamma/WA/density code — those are out of
   scope; if no factor converges, the ticket fails and the finding is
   reported, not patched around.

## Terminal-state sharpness check (spec requirement)

"Verify numerically that the schedule reaches a sharp terminal state
(final gamma small relative to net spans)." No new instrumentation is
needed: at the stop boundary `tau ≈ 0.10`, so
`gamma_final ≈ base_gamma = 0.25 * (bin_w_um + bin_h_um)`. For each
design record `base_gamma` (from the density grid geometry) next to a
typical net span (e.g. median per-net HPWL from a `--diag-json`
`global_placement` run, or the legalized DEF HPWL / net count as a
sanity scale). `gamma_final / span` should be ≪ 1 (for gcd, bin ≈ 5 µm
→ `base_gamma ≈ 2.5 µm` vs spans of tens of µm). Record the ratio per
design in the results entry; if it is not small, that is a schedule
finding for review, not something to fix by editing gamma in this
ticket.
