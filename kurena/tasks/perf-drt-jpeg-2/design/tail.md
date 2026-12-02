# tail — negotiation-tail attribution (`bad`/`failed` on the steered baseline)

Rev 2. R3 (`--max-iters 3`, steered, B0) **completed** — the tail
is attributed: a **plateau/fixed-point**, not iteration-starved
convergence and not growing oscillation. Spec clause satisfied:
the mechanism owning `bad` volume and the blocker class owning
the residual are both named below with R3 evidence.

## What the legs show

### Iter-1 is steer-inert (all legs, bit-identical)

`attach iter=1 … steer_paid=0 steer_blocked=0` on steered and OFF
alike; every iter-1 counter (`rounds=116515`,
`pq_pops=2,039,091,198`, `deaths=1707`, `cl_*`, `ec_memo_*`, res
totals) is bit-identical across R1/R2/R3/B1. Structural reasons
(verified in code, rev 1): iter-1's snapshot is premarks —
`attach_verdict` counts `Foreign` only for `Occupant::Net|Pin`
marks that cannot exist before any commit, and `res_hist_step=0`
(shipped default) leaves offers all-zero where a clean candidate
exists. Steer's entire measured benefit is an iter≥2-hard-arm
effect.

### R3 series — the plateau

| iter | arm | `bad` | `failed` | `prov` | `pq_pops` | `steer_paid` | `foreign_pooled` |
|---|---|---|---|---|---|---|---|
| 1 | soft | 43,142 | 1,707 | 1,326,557 | 2,039,091,198 | 0 | 0 |
| 2 | soft | **43,142** | **1,707** | **1,326,557** | 2,791,229,127 | **3,296** | **80** |
| 3 | hard | 43,142 | — | — | 5,034,403,215 | 533,528,576 | 0 |

- iter-2 soft reproduced iter-1's `bad`/`failed`/`prov` census
  **exactly** while doing different work (`pq_pops` +37 %,
  `marks+=` 23.86 M vs 18.66 M, `marks-=` 10.40 M vs 5.20 M,
  `rounds` 112,705 vs 116,515) — the collision census is a
  structural fixed point, not a random draw.
- iter-3 hard reproduced R1's iter-2 hard **counter-for-counter**
  (`rounds`/`pq_pops`/`deaths`/`cl_*`/`steer_paid` all identical)
  and the DEF **byte-identical** (sha256 `43f146a1…13e64`, the
  same digest as `r1.steer.def` and `b1.steer.def`). Mechanism: at
  iter-3 start the same
  43,142-net bad set is ripped and re-attempted serially; the
  ~3,426 non-bad nets kept iter-1 routes (never re-attempted), so
  the hard arm saw identical foreign occupancy → identical
  deterministic serial routes. Iter-2's soft commits were fully
  transient.
- Final census identical across `--max-iters 2` and `3`:
  `routed=33921 unrouted=12647`, same `unrouted_kinds`
  (`NoPath=16613 Unattachable=6106`) and `unrouted_blockers`
  (`l1Net=8361 l2Net=1474` dominant).

## Attribution (the named mechanisms)

1. **`bad` volume owner: `RipupMode::BothParties` re-queue.**
   Iter-1's snapshot searches cannot see same-iteration commits;
   `probe_collisions` catches them at commit → `prov`=1,326,557
   provisional collisions → both parties of every collision
   re-queue → 43,142 of 46,568 guided nets (92.6 %) enter `bad`
   **every** iteration. The identical census iter-1→iter-2 shows
   the re-queue regenerates the same set — `BothParties` is the
   volume mechanism, and on jpeg it is also the plateau mechanism
   (no decay: the same structural collisions recur under snapshot
   occupancy).
2. **Residual owner: foreign-metal reach floor.** The 12,647-net
   residual is predominantly nets whose wave died against
   committed foreign `Net` marks on met1/met2
   (`unrouted_blockers l1Net=8361 l2Net=1474` vs Obs/ObsPin
   ≈2.6 K) — congestion negotiated as far as hard pricing + steer
   allowed, i.e. a **reach floor under final occupancy**, not
   geometric seal and not attach-window failure
   (`Unattachable`=6,106 pins is the smaller class).
3. **Steer on the soft arm is real but negligible.** Iter-2 soft
   shows `foreign_pooled=80`, `steer_paid=3,296`,
   `steer_blocked=0`, `cand_evals=215,534` — nonzero (foreign
   marks exist) but ~5 orders below the hard arm's
   `steer_paid`=533.5 M. Confirms rev-1 mechanism 1: offers
   degenerate under snapshot occupancy — few attach candidates
   see foreign `Net` marks, so steering cannot prevent the
   provisional collisions that generate `bad`.
4. **Verdict: iteration-starved? No. Plateau? Yes — at a
   fixed point reached after iter-1.** A third soft iteration
   would reproduce the same census (iter-2 already did); the
   hard-arm finish is deterministic given the bad set. The tail
   is "reach floor + `BothParties` mass re-queue", owned by the
   mechanisms above — **not** rip-up oscillation (no growth, no
   decay, byte-identical finish).

## What this means for knobs (no default changes — spec constraint)

- `--ripup-mode displacer` / `--res-hist-step 4` isolation legs
  were budget-gated in rev 1 and **not run** — the plateau
  verdict does not need them: the question "does the tail keep
  shrinking" is answered (it does not — identical census), and
  "which mechanism owns `bad`" is answered (`BothParties` +
  snapshot-blind provisional collisions). Recorded as skipped
  with reason in results.md.
- The residual stands as: *jpeg's 12,647-net unrouted tail is a
  foreign-metal reach floor; soft iterations past iter-1 are
  census-inert on this design; further reduction needs either
  more iterations of a different negotiation regime (opt-in
  knobs, unmeasured here) or router-capability work, not more
  of the same loop.*

## Files

- `tests/designs/jpeg/` — R3 extract
  (`jpeg.drt.perf-jpeg-2.r3-steer-i3.log`)
- `docs/results.md` — R3 entry + closing tail verdict
- `docs/e6-negotiation.md` — attribution subsection (§4 area)
- `crates/grus-eda-core/tests/drt.rs`, `src/drt/probe.rs` —
  untouched (P-leg not needed; attribution complete without it)
