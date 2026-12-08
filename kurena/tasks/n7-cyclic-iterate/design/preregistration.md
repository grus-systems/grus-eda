# Pre-registration — checkpoint set, band, classification, verdict gate

Everything in this file is fixed **before any trajectory data is
examined**. The design docs (including this file) are committed at
plan approval; the first `GRUS_MODEL_DUMP` trajectory run happens only
after that commit. Deviations discovered during implementation are
recorded as amendments at the bottom, never silently.

## 1. Trajectory legs

Three picorv32 legs on the instrumented binary (`instrumentation.md`),
all at shipped semantics (order `topo-then-netid`, undamped,
`{0,0}` grounded reset) differing only in `GRUS_CYCLIC_MAX_SWEEPS`:

| leg | cap | role |
|---|---|---|
| L0 | 512 | shipped operating point; its `.nets.tsv` values must reproduce `picorv32.activity.ours.tsv` `prob_one`/`density` for all 48 pins |
| S1024 | 1024 | extended-cap leg; `.nets.tsv` final = shipped-at-1024 point |
| S2048 | 2048 | longest trajectory; supplies every checkpoint `k ≤ 2048` and the final-at-2048 point |

Gauss-Seidel iterates are cap-independent prefixes: sweeps `1..cap`
execute identically under any cap (same `order`, same in-place
updates), so the three `.traj.tsv` files must agree row-for-row on
overlapping `(net, sweep)` pairs — an explicit consistency gate
(`measurement.md` §3). One gcd leg (cap 512, converges at 34 sweeps)
runs once as the control.

## 2. Checkpoint set K (fixed)

Sweep checkpoints emitted by the dump, by sweep number `k`:

```
K = { 1, 2, 4, 8, 16,
      32, 48, 64, 96, 128, 160, 192, 256, 320, 384, 448, 512,
      576, 640, 704, 768, 832, 896, 960, 1024,
      1152, 1280, 1536, 1792, 2048 }
```

- `{1,2,4,8,16}` — geometric early spacing resolves the fast transient
  out of the `{0,0}` grounded reset, where per-sweep deltas are
  largest.
- `32..512` at ≤64 spacing — dense coverage through the shipped cap;
  band-crossing brackets resolve to ≤64 sweeps.
- `576..2048` — extended legs; coarser late spacing is sufficient
  because the iterate tail moves slowly (tail ratio 0.99983/sweep).

A leg with cap `C` emits the checkpoints `k ∈ K` whose sweep actually
ran (`k ≤ min(C, sweeps_run)` — a leg that converges early, e.g. gcd
at 34, emits only `k ≤ 32`), recorded **after** sweep `k`'s candidate
loop completes (post-sweep state; under the jacobi order variant,
after the deferred `pending` drain — the same logical point). The
post-sweep-loop **labeling pass** is not a sweep and is not a
checkpoint: it re-evaluates every survivor once more in `NetId`
order before taking `Propagated`, so each leg's shipped values —
from that leg's `.nets.tsv`, written at the end of
`resolve_activity` **after** the post-pass `Unknown` fill, i.e. the
state `estimate_power` consumes — sit one eval round past the last
sweep checkpoint. They are recorded as trajectory points
`final@512`, `final@1024`, `final@2048` — band members of the
trajectory point set (§4); being a NetId-order eval round rather
than a topo-then-netid sweep, only `final@2048` additionally
terminates the §4 direction sequence, the other legs' finals are
band members, not sequence points.

Pins not in `in_set` (never iterated — Kahn-resolved or non-candidate)
have no trajectory rows; their point set is the single shipped value
(`checkpoint = shipped`), flagged `single_point`.

## 3. Per-pin metrics

For golden pin `p` with OpenSTA golden `(d_sta, P_sta)`
(`picorv32.activity.reference.json`; `d` = density transitions/s,
`P` = `P(1)`) and ours trajectory point `(d_ours(k), P_ours(k))`:

- `r_d(k) = d_ours(k) / d_sta` when `d_sta > 0`. Zero handling per
  the `n7-activity-golden/design/comparison.md` §3 convention
  (record `inf`/`nan` literally), made concrete: `d_sta = 0 ∧
  d_ours = 0` → `0/0`; `d_sta = 0 ∧ d_ours > 0` → `inf`;
  `d_sta > 0 ∧ d_ours = 0` → `0`. (9 of the 48 goldens have
  `d_sta = 0` — the degenerate case is live, not hypothetical.)
- `ΔP(k) = P_ours(k) − P_sta`.
- `window_s = 1.0` on every leg (no VCD/SAIF), so dumped
  `eff_toggles_rate` is directly comparable to `d_sta`.

**On-trajectory band** `in_band(k)`:

- `d_sta > 0`: `0.67 ≤ r_d(k) ≤ 1.5` (the diverged-band complement
  already used in `comparison.md` §4).
- `d_sta = 0` (degenerate golden — OpenSTA reports a quiescent pin):
  `d_ours(k) ≤ 1.0` transitions/s, i.e. numerically zero activity
  (≤ 1 toggle over the 1 s window). `r_d`/`ΔP` are still recorded
  literally; the band test uses the absolute rule because a ratio to
  zero has no direction.

**Strict joint reading** `dp_ok(k)`: `|ΔP(k)| ≤ 0.05` (the
`|ΔP| > 0.05` threshold already used in `comparison.md` §4). Recorded
at every checkpoint; `on-trajectory-2d` = some checkpoint with
`in_band(k) ∧ dp_ok(k)`.

**Closest approach** `k*`: among trajectory points with
`in_band(k)` (sweep checkpoints and leg finals), the one minimizing
`|log10 r_d(k)|`; ties break to the earliest `k`.
(For degenerate rows `k*` = `final@512`, the shipped point.) Recorded
with `r_d(k*)`, `ΔP(k*)`, `dp_ok(k*)`, and the in-band interval
`[k_first, k_last]`.

## 4. Classification rules (decision order, per pin)

Trajectory direction is computed on `d_ours` over the **S2048 leg's**
coherent trajectory: sweep checkpoints `k ∈ K, k ≤ 2048` in order,
then `final@2048`. (The other legs' finals are alternative
truncations of the same path — band members, not sequence points.)

- **Step direction**: between consecutive trajectory points,
  `Δd_rate = d(k+1) − d(k)` in density units (transitions/s). A step
  is *flat* when `|Δd_rate| ≤ 1e-9 · max(1, d(k+1))` — the shipped
  change-test normalization (`activity.rs` sweep loop). Non-flat
  steps are `+`/`−`.
- **`non-monotone` input**: the non-flat direction sequence contains
  at least one `+` and one `−` (≥1 reversal). The raw direction
  string and reversal count are recorded literally.
- **P-direction** sign changes are recorded as an informational
  column only — classification runs on `d` (the primary iterate;
  `prob_one` on seq copies is slaved to `P_D`).

Decision order — first match wins:

1. **`on-trajectory`**: some trajectory point (any sweep checkpoint
   `k ∈ K` on any leg — they are prefix-identical — or any leg final)
   satisfies `in_band(k)`.
   - *Degenerate exception* (`d_sta = 0`): the `{0,0}`-reset origin
     is trivially "on" OpenSTA's quiescent point at sweep 0, so for
     these rows `on-trajectory` requires `in_band` at **final@512**
     (the shipped point) — i.e. our iterate returned to / stayed at
     quiescence. A trajectory that leaves quiescence and never
     returns is *not* on-trajectory; it classifies by rule 3/4.
2. **`non-monotone`**: not on-trajectory, and the direction sequence
   has ≥1 reversal.
3. **`asymptote-above`**: monotone (or flat), not on-trajectory, and
   `r_d(final@512) > 1.5` — or, for degenerate rows, `final@512`
   density `> 1.0` transitions/s.
4. **`asymptote-below`**: monotone (or flat), not on-trajectory, and
   `r_d(final@512) < 0.67`.

Notes fixing apparent gaps:

- A pin whose trajectory enters the band, leaves, and re-enters is
  `on-trajectory` (any hit); `k_first`/`k_last`/`k*` record where.
- `r_d(final@512)` in `[0.67, 1.5]` implies `in_band(final@512)` ⇒
  rule 1 already fired — rules 3/4 only see finals outside the band,
  so the four classes are exhaustive. (For degenerate rows the same
  holds via the `d ≤ 1.0` rule.)
- A flat trajectory (empty direction sequence — converged pins) is
  monotone by definition; it classifies `on-trajectory` iff its
  constant value sits in band, else above/below by that value.
- `single_point` pins (not in `in_set`): `on-trajectory` iff the
  shipped value satisfies `in_band`; direction rules vacuous, and
  `asymptote-*` read the shipped value in place of `final@512`
  (cap-independent — every leg's final is the same point).
- **`crossed_between` flag** (informational, not a class): consecutive
  trajectory points bracket the band — `r_d` moves from `< 0.67` to
  `> 1.5` or the reverse between adjacent checkpoints — meaning the
  trajectory may have passed through OpenSTA's value at a sweep no
  checkpoint observed. Recorded per pin; it does not change the
  class (the band-membership test is checkpoint-literal) but flags
  resolution misses for Phase-B interpretation. For degenerate rows
  the flag compares `d` against the `1.0` threshold the same way.
- **`asymptote-*` on still-moving pins**: the class names where the
  monotone trajectory sits relative to OpenSTA at the shipped point
  and through 2048 — a still-rising pin below the band at every
  observed point is `asymptote-below` *as measured*, not a claim
  about its unreachable fixed point. The per-leg final `r_d` columns
  and `dirs` make "still approaching" vs "settled" readable; the
  rollup reports them separately rather than folding into the
  converged reading.

Every pin also records: `still_moving` (cap-512 census flag),
`kind`, `stratum`, `rho`, `scc_size`, `topo_level` (from the
manifest), `n_points`, `dirs` string, `n_rev`, `final` r_d/ΔP per
leg, and the `on-trajectory-2d` flag.

## 5. Stratum rollup (fixed groups)

Per group — `n`, class histogram
(`on-trajectory`/`asymptote-above`/`asymptote-below`/`non-monotone`),
on-trajectory share, median `k*` over on-trajectory pins, and the
`on-trajectory-2d` share:

- **in-SCC** = strata `sm_comb_rho_pos`, `sm_comb_rho_zero`, `sm_seq`,
  `cv_scc` (all giant-SCC members); **out-of-SCC** = `ctrl_outside`.
- **still-moving vs converged** = manifest `still_moving` flag.
- **comb vs seq** = manifest `kind`.
- **rho_pos vs rho_zero** = manifest `rho` (comb rows only).

## 6. Verdict gate (fixed thresholds)

**Primary population**: the 32 still-moving in-SCC golden pins
(`sm_comb_rho_pos` 12 + `sm_comb_rho_zero` 12 + `sm_seq` 8).
Converged (`cv_scc`) and control (`ctrl_outside`) pins are reported
in the rollup but do not drive the verdict — they are the parity
controls H3 already established.

- **`iteration-semantics`**: ≥ 60 % of the 32 classify
  `on-trajectory` (≥ 20 pins). OpenSTA's values lie on our iterate
  trajectories — the gap is a truncation/ordering point. The verdict
  record must name the effective sweep: the `k*` distribution
  (min/median/max, histogram over `K`) and, when Phase-B evaluation
  legs run, which update order maximizes the on-trajectory share.
- **`fixed-point-gap`**: < 40 % on-trajectory (≤ 12 pins).
  Trajectories asymptote away from OpenSTA — the residual stays
  model-semantics, sharpened per-pin: the dominant class + stratum
  names the SCC-internal map element to attack next.
- **`mixed`**: 40–60 % (13–19 pins). Recorded literally with the
  per-pin split; Phase B runs only if the on-trajectory subset shows
  a consistent effective-k mechanism **and** a bounded change clears
  the Phase-B gates below — otherwise measurement-only.

The strict joint reading (`on-trajectory-2d` share among
on-trajectory pins) is reported for every verdict: a dominant
`on-trajectory` with rare `dp_ok` means density trajectories cross
but `prob_one` does not — recorded as `iteration-semantics
(density-only)` in the verdict text, and Phase B must then target
the density semantics specifically.

## 7. Phase-B margin (fixed)

Same metric as `n7-cyclic-convergence`: `s = (ours_base −
ours_leg) / gap`, `ours_base` = picorv32 `inst_feed_total_w` at L0
(expected `1.689834e-2 W`, re-measured), OpenSTA feed
`1.439582e-2 W`, `gap = 2.50252e-3 W`. A Phase-B change ships only
with **`s ≥ 0.20`** measured in the same session/build, gcd control
green (+0.5 % class, `cmp`-clean), E8 `irdrop.rs` gate green on both
designs, golden re-pins with prove-red, determinism `cmp`-clean, and
a same-commit version bump. Below the bar or on any gate failure:
measurement-only landing.

## 8. Amendments

*(empty — recorded here if implementation forces a deviation, with
reason and date)*
