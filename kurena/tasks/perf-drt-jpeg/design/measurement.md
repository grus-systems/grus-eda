# measurement — old-base record + merged-base plan

Rev 2. Two measurement epochs:

- **Epoch A (recorded, done):** legs on `d8c34dd`/`8133650`,
  base `9319326` — *before* dev's `cost_cache`, `wave_steer`, and
  attach census existed. Full numbers are already transcribed
  into `docs/results.md` (2026-12-01 perf-drt-jpeg entry); this
  file keeps the leg table and adds the base annotation.
- **Epoch B (to run):** legs on the merged build — dev HEAD +
  ported instrumentation, `ecost` Vec vs dev's `cost_cache`
  HashMap as the only functional variable.

Machine for both epochs: Apple M4 Mac mini (Mac16,10), 10 cores,
16 GB, macOS 27.2.x, contended — absolute walls inflated; phase
CPU-s shares, counter volumes, and DEF shas are the comparators.
`route_ms` covers `route_nets_with_progress` only; emit and
self-DRC sit outside (legs use `--no-self-drc`).

```sh
PDK_TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
PDK_LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
```

## Epoch A — recorded findings (base `9319326`, pre-`cost_cache`)

| leg | command essence | route_ms | status |
|---|---|---|---|
| L1 picorv32 real | `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 drt --def picorv32.placed.def --guide picorv32.guide --out-def /tmp/picorv32.drt.timing.def --no-self-drc` | 12,081,958 pre → **1,605,869 post** | done |
| L2 picorv32 probe | L1 + `GRUS_DRT_HARD_PROBE=1` | 10,548,026 → **1,543,004** | done |
| L3′ jpeg probe | `GRUS_DRT_TIMING=1 GRUS_DRT_MEM=1 GRUS_DRT_HARD_PROBE=1 drt --def jpeg.placed.def --guide jpeg.guide --out-def /tmp/jpeg.drt.probe.def --no-self-drc --max-iters 3` | 33,125,481 → **6,122,973** | done |

All post-fix DEF sha256 **byte-identical** to pre-fix anchors;
`rounds`/`pq_pops`/`deaths`/`paint`/`closure_calls` bit-identical
on every iteration; memo hit rates 96–98.9 %
(`ec_memo_hit`/`miss` on `drt: phases`); occ-scan `ivs` totals
dropped 33.6× (picorv32 L1) / 78.5× (jpeg L3′); `post_route` RSS
−26.6 % on jpeg, +14.5 %/+145 MB on picorv32 legs.

Phase split of record (jpeg L3′, pre-fix): soft iters 1–2 ≈ 82 %
of `route_ms`; `wave` top row everywhere (60–80 % of route CPU);
`closure` second (19,359 CPU-s iter-1; ~10 tiny nets × 138–2,501 s
in the probe arm). Top-sink table (`drt: hard top`) and occ-scan
totals are verbatim in `docs/results.md` — not duplicated here.

**Base annotation (required reading):** these numbers were measured
with **no** `edge_cost` memo at all. Dev HEAD already ships the
same memo as `cost_cache: HashMap` — so Epoch A measures the
*mechanism* (repeat evaluation dominates; memoizing it is the
win), not our branch's delta over dev. Epoch B measures what is
actually left: HashMap probe vs Vec index.

## Epoch B — merged-base legs (to run on the ported build)

Two builds, same host, same session where deltas are claimed:

- **B0 baseline:** dev HEAD plain — has `cost_cache` HashMap, no
  `RoutePhases`. Build in a separate worktree (`git worktree
  add` off `dev`); do not disturb the task worktree. Its
  `drt: phase`/`drt: res`/`drt: iter` lines already give the
  coarse split — that *is* the baseline profile. **Rev 3:** dev
  HEAD is now `d577aae` (`drt-wave-steer-picorv32` +
  `drt-displacer-ripup` on top of `fafd34d`); an earlier Epoch-B
  pass measured against `fafd34d` and those numbers are superseded
  — B0 must be `d577aae` for the delta claim to hold on mergeable
  code.
- **B1 candidate:** the ported branch — `ecost` Vec +
  `RoutePhases`/`GRUS_DRT_HARD_PROBE`/`SlowNet`. Identical commands.

| leg | command essence | est. wall (post-memo) | purpose |
|---|---|---|---|
| B-gcd | gcd placed DEF + guide, `GRUS_DRT_TIMING=1`, both builds | seconds–minutes | cheap identity + engagement check (`cost_hits`/`ec_memo_*` both > 0); prove-it-red scratch leg lives here |
| B-pic1 | picorv32 L1 real command verbatim → `/tmp/picorv32.drt.timing.dev.def` / `.fix2.def` | ~27 min each | **primary delta leg**: `route_ms`, `drt: phase iter=` wave/extract/attach/close/tail, `drt: res` cost_calls/cost_hits, `drt: phases` wave + `ec_memo_*`, DEF sha, `GRUS_DRT_MEM` RSS |
| B-pic2 | picorv32 L2 probe command verbatim (B1 only — `GRUS_DRT_HARD_PROBE` does not exist on B0) | ~26 min | probe-DEF sha anchor + parallel-arm `ec_memo_*`/`cost_*` engagement; B0 has no probe arm to pair against |
| B-jpg | jpeg L3′ probe command verbatim, detached + watcher | ~1.7 h each | scale leg — only if picorv32 delta is ambiguous or budget allows; the ~20 G memo hits/iter is where Vec-vs-HashMap should show |

Ordering: B-gcd first (identity must hold before any long leg),
then B-pic1/B-pic2 interleaved or sequential same-session, B-jpg
last and detached — commit each completed leg's numbers before
starting the next (a driver timeout loses only that leg).

**What to record per leg pair:** `route_ms`; per-iter `search=`/
`commit=` walls; `drt: phase iter=` wave ns; `drt: phases iter=`
wave/hop/closure + `ec_memo_hit`/`miss` (B1) vs `cost_calls`/
`cost_hits` (both — B0's `cost_hits` ≈ B1's `ec_memo_hit`);
occ-scan totals; `post_route` RSS + `attempt_hi`; DEF sha256;
census line. Work counters (`rounds`, `pq_pops`, `deaths`,
`paint_calls`, `closure_calls`) must be **bit-identical between
B0 and B1** — that is the same-work-fewer-scans proof on the new
base.

Instrumentation overhead note: B1's `RoutePhases` `Instant`
timers sit at phase boundaries only (per `extend_once` round /
per pin / per commit) — never inside the PQ pop loop; the only
in-loop additions are `u64` counter increments (`pq_pops`,
`ec_memo_*`) beside the existing `res_hist.stats` bumps. B0-vs-B1
wall deltas are therefore the memo-structure delta plus
negligible boundary timing; this is stated so a small B1 penalty
is not misread as a Vec regression.

**Leg justification (acceptance item 1, Epoch B):** the phase
split on the merged tree comes from B0's own `drt: phase`/
`drt: res`/`drt: iter` lines (already on dev — no new
instrumentation needed for the coarse split) refined by B1's
`drt: phases`/`drt: hard top` (the fine split + per-net sinks).
B-pic legs are the feasible full runs; B-jpg is the truncated
probe (`--max-iters 3`) justified exactly as in Epoch A — frozen
bad set, inert `res_hist` under `hard`.

## Honest residuals

- Epoch A's jpeg numbers are pre-memo-base; they justify the
  mechanism, not the merged delta. Epoch B supplies the latter.
- The real serial jpeg hard arm has never been run on either
  base; the picorv32 real-vs-probe calibration (~1.6× CPU, ~3×
  wall on the old base — re-derive on Epoch B if quoted) bounds
  the serial-interleave residual.
- Machine contention inflates all walls; deltas must be
  same-leg, same-session, B0-vs-B1.
- If B-jpg cannot run inside the stage budget, the recorded
  fallback is: picorv32-calibrated delta + Epoch A's jpeg
  mechanism evidence + an explicit "jpeg Vec-vs-HashMap delta
  unmeasured" residual — never an inferred number. **Rev 3
  outcome:** the full B-jpg pair was infeasible (serial hard arm
  stalls identically on both builds — algorithmic, documented in
  `docs/results.md`), so the jpeg leg ran **truncated at iter-1**
  on `d577aae`: wave CPU −28.1 % but search wall −0.4 %
  (straggler-bound makespan), all counters bit-identical, RSS
  +130 MB. Delta beyond iter-1 and the real hard arm remain
  unmeasured — the recorded residual stands.
