# place-b2b-initial — B2B algorithm mechanics

Replacement for the star-model `cg_initial_place`. Solves, per axis, the
quadratic

```
min_x  sum_e  w_e * ((x_{c(p)} + o_p) - (x_{c(q)} + o_q))^2  +  REG * ||x - x0||^2
```

where the sum runs over nets `e` and, per net per axis, `(p, q)` is the
single boundary pair (min-boundary pin, max-boundary pin). `x_{c}` is the
movable cell's coordinate, `o_p` the pin's offset within its cell
(`WaWirelengthPrecomp::pin_d{axis}_um`), and `x0` the entry position
(core center for movable cells). Fixed cells and primary I/O pins are not
variables: their pin positions are constants folded into the right-hand
side.

## Constants

| name | value | reference mapping |
| --- | --- | --- |
| `B2B_MAX_ROUNDS` | 20 | OpenROAD `initialPlaceMaxIter` |
| `B2B_MIN_ROUNDS` | 5 | spec: "minimum of 5 rounds" |
| `B2B_RESIDUAL_TOL` | 1e-5 | spec/reference residual exit |
| `B2B_CG_MAX_ITERS` | 100 | OpenROAD `initialPlaceMaxSolverIter` (inner budget per axis per round) |
| `B2B_REG` | 1e-6 | existing `REG`, anchor to entry positions |
| `B2B_MIN_DIFF_DBU` | 1500 | OpenROAD `initialPlaceMinDiffLength` (dbu) |
| `NET_WEIGHT_SCALE` | 1.0 | `net_w = 1.0 / (degree - 1)`, preserving the current fanout scaling |

`min_diff` is converted per design: `min_diff_um = 1500.0 /
design_db.dbu_per_micron` (sky130: 1.5 µm). The solve works in microns
throughout, matching `cg_initial_place`.

## Per-round pipeline

Positions are read through the same convention as the existing HPWL code:
for a pin `p` on cell `c`, axis coordinate is `u_axis[c] + pin_d{axis}_um[p]`
(`u_axis[c]` is the current iterate for movable cells and the fixed DEF
position for non-movable cells); for a primary I/O pin (`pin_cells[p] ==
None`) it is `pin_d{axis}_um[p]` absolute.

1. **Boundary marking.** For each net `e` with `degree >= 2`, for each axis
   independently, scan `net_pin_ids[s..en]` in order and take the first pin
   attaining the strict minimum and the first attaining the strict maximum
   coordinate (`<` / `>` comparisons only — ties keep the earliest scanned
   pin, deterministic). Store `min_pin`/`max_pin` per net per axis. Nets
   with `degree < 2` are skipped entirely.
2. **Spring assembly (per axis).** For each net `e` (`degree >= 2`):
   - Let `p_min`, `p_max` be the axis extremes. If `p_min == p_max` (all
     pins coincident on that axis) skip.
   - `span = |coord(p_min) - coord(p_max)|` (equals the net's axis span by
     construction); `w = net_w_e / max(span, min_diff_um)` with
     `net_w_e = 1.0 / (degree - 1)`.
   - Resolve each extreme pin to an endpoint:
     - movable cell `c` → `Movable(c, offset = pin_d{axis}_um[p])`
     - non-movable cell → `Fixed(abs = u_axis[c] + pin_d{axis}_um[p])`
     - I/O pin → `Fixed(abs = pin_d{axis}_um[p])`
   - Emit:
     - `Movable(i, o_i)`–`Movable(j, o_j)`, `i != j`: append spring
       `(i, j, w)` to the flat spring `Vec`; `diag[i] += w`, `diag[j] += w`;
       `b[i] += w * (o_j - o_i)`, `b[j] += w * (o_i - o_j)`.
     - `Movable(i, o_i)`–`Fixed(pF)`: `diag[i] += w`;
       `b[i] += w * (pF - o_i)`.
     - `Fixed`–`Fixed`, or both ends on the same movable cell: skip.
   - Accumulate in net order so FP summation order is fixed.
3. **Regularization.** For every movable cell: `diag[c] += REG`,
   `b[c] += REG * x0[c]` where `x0` is the position at function entry.
4. **Solve.** Jacobi-preconditioned CG, warm-started at the current
   `u_axis` (the `solveWithGuess` analogue), at most `B2B_CG_MAX_ITERS`
   iterations, same `rz_old < 1e-12` early stop and `pap <= 1e-20` guard as
   the existing code. Matvec iterates the spring `Vec` in build order:
   `av[i] += w*(v[i]-v[j])`, `av[j] += w*(v[j]-v[i])`, then
   `av[c] += diag[c]*v[c]` — no per-net rescans.
5. **Update.** Write the solution back into `u_axis[c]` for movable cells
   and clamp to `[lo, hi - cell_size]` per axis (same clamp as today).
   Non-movable `u` entries are never written.
6. **Residual / termination.** After both axes are solved, compute per-axis
   relative residual `rel_a = ||b - A x||_2 / (||b||_2 + 1e-30)` with one
   extra matvec; `round_err = max(rel_x, rel_y)`. Continue while
   `round < B2B_MAX_ROUNDS` and not (`round >= B2B_MIN_ROUNDS` and
   `round_err <= B2B_RESIDUAL_TOL`). Round counting starts at 1.

Both axes are marked and assembled from the same round-start position
snapshot (equivalent to the reference's single `updatePinInfo` per
iteration); X and Y solves are independent linear systems.

## Considered alternative — rejected

Kraftwerk2/OpenROAD B2B links **every pin pair involving at least one
boundary pin** (interior↔boundary springs included; O(degree²) assembly,
`initialPlaceMaxFanout=200` escape, `netWeightScale=800` in dbu units).
That is the fuller published model and would likely place slightly better.
It was rejected here because the spec text is explicit — "link boundary
pin pairs", "interior pins are free", "interior pins carry no quadratic
term" — and the literal reading is also the cheapest correct implementation
of the stated goal (interior pins of high-fanout nets receive zero pull
from that net and position via their other nets). Known risk, accepted per
spec: on an all-movable net whose extremes are unanchored, the extreme pair
can ratchet inward over rounds; bounded by `B2B_MIN_ROUNDS`, cross-net
springs, and fixed-pin extremes in real designs. If measurement shows this
hurts, upgrading spring emission to the boundary-involving predicate is a
localized change confined to `b2b.rs`.

## Determinism

- Boundary marking scans pins in `net_pin_ids` order with strict
  comparisons — first-wins ties are order-deterministic.
- Springs are appended in net order; `diag`/`b`/`av` accumulate in that
  order. No hash-based iteration anywhere in the solve.
- CG is sequential f64 arithmetic identical in structure to the existing
  solver; results are reproducible bit-for-bit across runs and platforms
  modulo the same FP caveats as today.
