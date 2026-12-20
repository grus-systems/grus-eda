# place-b2b-initial — B2B algorithm mechanics

Replacement for the star-model `cg_initial_place`. Solves, per axis, the
quadratic

```
min_x  sum_e  sum_{(p,q) in B_e}  w_{pq} * ((x_{c(p)} + o_p) - (x_{c(q)} + o_q))^2  +  REG * ||x - x0||^2
```

where `B_e` is the set of pin pairs on net `e` that involve at least one
axis-boundary pin (the strict min/max pins), and `w_{pq} =
net_w_e / max(|coord_p - coord_q|, min_diff)`. `x_{c}` is the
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
| `B2B_REG` | 3e-4 | **deviation** — see below |
| `B2B_MIN_DIFF_DBU` | 1500 | OpenROAD `initialPlaceMinDiffLength` (dbu) |
| `B2B_MAX_FANOUT` | 200 | OpenROAD `initialPlaceMaxFanout` (net escape) |
| `NET_WEIGHT_SCALE` | 1.0 | `net_w = 1.0 / (degree - 1)`, preserving the current fanout scaling |

`min_diff` is converted per design: `min_diff_um = 1500.0 /
design_db.dbu_per_micron` (sky130: 1.5 µm). The solve works in microns
throughout, matching `cg_initial_place`.

**`B2B_REG` deviation.** The spec planned `1e-6` (purely numerical).
A REG sweep on the six-design suite (corrected matvec) shows jpeg's
legalized-HPWL gap vs the OpenROAD reference is bistable: 1e-6..2e-3
all pass (1e-6: jpeg -3.57%/picorv32 +4.16%; 1e-4: +2.48%; 3e-4:
+0.54%; 1e-3: +2.83%; 2e-3: +2.33%), >= 3e-3 fails (3e-3: +4.93%;
1e-2: +7.41%; 3e-2: +8.98%; 1e-1: +6.19%), and picorv32 stays
+4.2..+5.0% throughout. Because every movable cell enters coincident
at the core center, the anchor doubles as a centering prior; `3e-4`
measured best on jpeg (+0.54%) with picorv32 at +4.46% and every other
design improved or neutral. OpenROAD has no explicit REG (its entry
keeps placed positions and BiCGSTAB tolerates the singular null
space); ours is a documented stabilizer, not a copied parameter.

## Per-round pipeline

Positions are read through the same convention as the existing HPWL code:
for a pin `p` on cell `c`, axis coordinate is `u_axis[c] + pin_d{axis}_um[p]`
(`u_axis[c]` is the current iterate for movable cells and the fixed DEF
position for non-movable cells); for a primary I/O pin (`pin_cells[p] ==
None`) it is `pin_d{axis}_um[p]` absolute.

1. **Boundary marking.** For each net `e` with `2 <= degree <
   B2B_MAX_FANOUT`, for each axis independently, scan `net_pin_ids[s..en]`
   in order and take the first pin attaining the strict minimum and the
   first attaining the strict maximum coordinate (`<` / `>` comparisons
   only — ties keep the earliest scanned pin, deterministic). Nets with
   `degree < 2` or `degree >= B2B_MAX_FANOUT` are skipped entirely
   (OpenROAD escapes huge fanout nets; our emission is O(degree) per net
   so the escape is a modeling choice, not a runtime requirement).
2. **Spring assembly (per axis).** For each net `e`: resolve every pin
   to an endpoint and its absolute axis coordinate:
   - movable cell `c` → `Movable(c, offset = pin_d{axis}_um[p])`,
     coordinate `u_axis[c] + offset`
   - non-movable cell → `Fixed(abs = u_axis[c] + pin_d{axis}_um[p])`
   - I/O pin → `Fixed(abs = pin_d{axis}_um[p])`
   Then emit a spring for **every unordered pin pair involving at least
   one boundary pin** — all `(min, k)` pairs (which includes `(min,
   max)`) plus all `(max, k)` pairs with `k` outside `{min, max}`; when
   `min == max` only the `(min, k)` set is emitted. For each pair:
   - `w = net_w_e / max(|coord_a - coord_b|, min_diff_um)` with
     `net_w_e = 1.0 / (degree - 1)` — the weight uses the *pair's* span,
     not the net span (OpenROAD `initialPlace.cpp`).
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
   the existing code. Matvec iterates the spring `Vec` in build order
   applying only the off-diagonal terms `av[i] -= w*v[j]`,
   `av[j] -= w*v[i]` — the `w` diagonal contribution already sits in
   `diag` — then `av[c] += diag[c]*v[c]`; no per-net rescans.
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

## Deviation from the literal spec — implemented

The spec/goal text describes the minimal reading: "link boundary pin
pairs", "interior pins carry no quadratic term" — i.e. one spring per
net per axis between the two extreme pins. That literal version was
implemented first and measured: it collapsed interior spread on
single-net-dominated regions and regressed jpeg legalized HPWL to
+8.9% vs the star baseline (GP +9.5%), failing the 5% bound. Per this
document's own fallback clause, spring emission was upgraded to the
**boundary-involving predicate** — the fuller Kraftwerk2/OpenROAD B2B
model verified against `src/gpl/src/initialPlace.cpp` at the pinned
revision: every pin pair with at least one boundary endpoint, weight
`netWeightScale/(deg-1) / max(pair_diff, minDiffLength)` (per-pair
span, not net span), `initialPlaceMaxFanout=200` net escape, 20 rounds
with `error <= 1e-5 && iter >= 5` exit. With that topology plus the
`B2B_REG` stabilizer above, all six designs land within the 5%
legalized-HPWL bound (see `docs/results/2026-12.md`). The goal.md
phrasing "interior pins carry no quadratic term" is therefore
superseded: interior pins couple to the boundary pins, which is what
preserves net span structure — the star model's centroid collapse is
still fixed (unit test + red proof in `b2b.rs`).

## Determinism

- Boundary marking scans pins in `net_pin_ids` order with strict
  comparisons — first-wins ties are order-deterministic.
- Springs are appended in net order; `diag`/`b`/`av` accumulate in that
  order. No hash-based iteration anywhere in the solve.
- CG is sequential f64 arithmetic identical in structure to the existing
  solver; results are reproducible bit-for-bit across runs and platforms
  modulo the same FP caveats as today.
