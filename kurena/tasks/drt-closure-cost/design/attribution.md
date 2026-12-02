# attribution — instrumentation spec

What to measure inside `close_self_spacing`, with what mechanism,
and how each observable feeds the `options.md` decision matrix.
Counters are per-attempt plain fields on `RoutePhases` (the
`AttachStats` precedent: observational only, never read by a routing
decision, never serialized). No atomics, no TLS — `route_one_net`
is single-threaded per attempt and `RoutePhases: Copy` already flows
through both arms (`phases_iter += ph`, `ArmOutcome.phases`), so new
fields propagate to iteration sums and the hard-top table for free.

## 1. Counters — `RoutePhases` closure block

`close_self_spacing` gains a `phases: &mut RoutePhases` parameter
(five test call sites pass a local `RoutePhases::default()`; the
production call at `maze.rs` ~4496 passes the attempt's `phases`).
`phases.closure` stays caller-timed; the fields below are bumped
inside.

Build phase (piece-set construction, ~5373–5435):

| field | incremented at | question |
|---|---|---|
| `cl_lines` | per `(l,t)` entry in `hlines`+`vlines` | paint-line count per call |
| `cl_intervals` | `ivs.len()` summed per line | clone/sort input volume |
| `cl_pieces` | `pieces.entry(l)` push sites + final `ps.len()` sum per layer | piece-set size (the O(p²) driver) |
| `cl_build_ns` | `Instant` around the whole build block | build share of `closure` |

`'fix`/`'fp` fixpoint (~5439–5523), per layer:

| field | incremented at | question |
|---|---|---|
| `cl_fix_rounds` | each `'fix` iteration | fill-cascade length |
| `cl_fp_rounds` | each `'fp` iteration | void-cascade length |
| `cl_pair_evals` | inner `j` loop body (post x-break) | rescan volume — the O(rounds×pairs) term |
| `cl_notch_pairs` | `notch_axis` → `Some` | adjudication candidates |
| `cl_seen_skips` | `seen.insert` → `false` | re-walked adjudicated pairs |
| `cl_try_fills` | `try_fill` call | per-notch probe volume |
| `cl_fills` | `try_fill` → `Some` | notch fills committed (= `cl_fix_rounds − 'fp rounds` roughly) |
| `cl_rejects` | `ClosureResult::Reject` return | `'outer` repaint multiplier |
| `cl_res_notch` / `cl_res_hole` | residual pushes | named-residual volume |

`close_voids` (~5566–5664):

| field | incremented at | question |
|---|---|---|
| `cl_void_calls` | `close_voids` invocation | void-pass frequency |
| `cl_void_progress` | `close_voids` → `true` | `'fp` re-trigger count |
| `cl_components` | drawn components evaluated | per-pass component count |
| `cl_solid` | `solid.len()` summed over components | foreign-occupancy volume per window |
| `cl_holes` | `enclosed_voids` output count | void candidates |
| `cl_void_fills` | fill rects committed inside `close_voids` | void-fill volume |
| `cl_void_ns` | `Instant` around each `close_voids` call | void share of `closure` |

`try_fill`/`fill_admitted` (~5718–5821):

| field | incremented at | question |
|---|---|---|
| `cl_fill_ns` | `Instant` around each `try_fill` call | per-notch probe cost |
| `cl_scan_rects` | `occ.scan_rect` calls inside `try_fill` + `fill_admitted` + `close_voids` window scan | occupancy-query volume |

`'fix`-loop residual time = `closure − cl_build_ns − cl_void_ns −
cl_fill_ns` (pair walk + `notch_axis` + `seen`) — derived, no extra
timer needed. Sum check: `cl_build_ns + cl_void_ns + cl_fill_ns +
residual ≈ closure` per call.

## 2. Attach-side counters — `AttachStats`

`attach=` already exonerates `try_pin_paint` (~30 ms/iter), but the
acceptance asks for the breakdown with numbers. Three cheap fields
on `AttachStats` (per-attempt, `AddAssign` exists, printed on
`drt: attach iter=` lines):

| field | incremented at |
|---|---|
| `cand_evals` | per candidate pushed into `cands` in `try_pin_paint` (projected + access arms) |
| `stub_scans` | per `scan_stub` call |
| `verdict_calls` | per `attach_verdict` call |

`probe_collisions` is commit-side (`commit_probe`, soft arm only —
0 on hard rows); no new counters, the existing phase time answers
it. Candidate sort volume ≈ `cand_evals` (one `sort_unstable` per
non-empty `cands`).

## 3. Plumbing

- `RoutePhases`: add the `cl_*` fields + three `Duration`s
  (`cl_build_ns`, `cl_fill_ns`, `cl_void_ns`); extend `AddAssign`.
  All `pub(crate)` — no `RouteDb`/digest surface.
- `close_self_spacing(..., phases: &mut RoutePhases)`;
  `close_voids`/`try_fill` take `&mut RoutePhases` (or a
  `&mut` reborrow of the same) for the deepest splits. `try_fill`
  is called only from the `'fix` loop — one call site.
- `AttachStats`: three `u64` fields + `AddAssign` arms.
- Timing overhead: `Instant::now()` once per build, once per
  `try_fill` call, once per `close_voids` call — all ≪ the work
  they bound (try_fill ≈ µs–ms; void pass ≈ ms+). Counters are
  plain `+= 1` — below timer noise per the `ScanStats` rule.
- Determinism/rayon: fields live on the per-attempt `RoutePhases`;
  the parallel arm's `ArmOutcome.phases` carries them; no shared
  mutable state → contracts untouched.

## 4. Emission — three channels (all `GRUS_DRT_TIMING`-gated)

1. **Iteration sums.** Extend the `drt: phases iter={it}` and
   `drt: hard done` lines with a compact closure block:
   `cl_build={:?} cl_fill={:?} cl_void={:?} cl_pairs={} cl_fills={}
   cl_rejects={} cl_fixr={} cl_fpr={} cl_voids={} cl_solid={}`.
   Per-iteration deltas are exact.
2. **Per-net.** `SlowNet` gains `closure_calls`, `cl_fills`,
   `cl_rejects`, `cl_pair_evals` (the four numbers that separate
   the diseases); `drt: hard top` rows print them. The serial-arm
   `drt:   net[bi/N]` print (fires >500 ms — every pathological net
   qualifies) gains per-attempt `ph.closure`/`closure_calls`/
   `cl_fills`/`cl_rejects`; the parallel arm's matching print gets
   the same fields.
3. **Attach census.** `drt: attach iter=` lines already print
   `AttachStats` — append `cand_evals={} stub_scans={} verdicts={}`.

No new env knobs; `GRUS_DRT_TIMING=1` gates everything, matching
existing convention.

## 5. What each observation decides

| observation | reading | points to |
|---|---|---|
| `cl_rejects` ≫ 1 per net, per-call cost ~uniform | `'outer` repaint multiplier — each Reject rebuilds pieces + reruns fixpoint | `options.md` O2 (batch/incremental `'outer`) |
| `cl_fix_rounds`/`cl_fills` large, `cl_pair_evals` ≫ `cl_pieces²` | fill cascade — O(fills × pairs) rescan | O1 (incremental `'fix` adjudication) |
| `cl_pair_evals` huge, `cl_notch_pairs`/`cl_try_fills` small | dense pair walk dominated by `notch_axis`+`seen` | O1 variant / spatial pre-filter (order-preserving) |
| `cl_fill_ns`/`cl_try_fills` dominant | per-notch probe cost (`scan_rect`×2–3 + mask + `rect_minus`) | O4 (`fill_admitted` early-exit / scan reuse) |
| `cl_void_ns`/`cl_fp_rounds`/`cl_solid` dominant | `close_voids` per-component window scan + `enclosed_voids` | O3 (void gating/caching) |
| `cl_build_ns` dominant | piece rebuild per `'outer` pass | O5 (incremental pieces) — unlikely given attach≈0 |
| all counters small but wall huge | uninstrumented residue | `sample`-assisted leg (res-hist leg-C precedent) |
| `cand_evals`/`stub_scans`/`verdicts` ≫ `attach=` share | attach enumeration genuinely hot | O6 (`try_pin_paint` pruning) — expected: refuted |

Cross-checks: gcd leg I1 must show the same *shape* on
`dpath.a_lt_b$in1[12]` (cl_fix/cl_void dominant) — a sanity check on
the instrumentation itself, per the res-hist profile precedent. OFF
leg I3 shows whether `cpuregs[5][7]`'s 79 s is the same disease
(same counters hot) — expected yes.

## 6. Files

- `crates/grus-eda-core/src/drt/maze.rs` — all of §1–§4
- `crates/grus-eda-core/tests/drt.rs` — leg config plumbing only if
  a new `MazeConfig` field lands (instrumentation needs none)

## 7. Measured attribution

Leg logs: `tests/designs/{gcd,picorv32}/runs/leg-{ia,ib,ic,cs,co,co2}-*.log`
(gitignored raws; committed extracts per `results.md`). All legs
`GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 cargo test --release -p
grus-eda-core --test drt -- <filters> --ignored --nocapture`.

### gcd steered — leg IA (instrumented, pre-fix)

`test_maze_census_steer_gcd test_unrouted_probe_gcd_steer`,
wall 159.9 s. Hard iter 8: `route=`157.42 s of which
**`closure=`156.66 s** — `cl_build`=714.5 µs, `cl_fill`=13.36 ms,
`cl_void`=55.99 ms, so the residual ~156.6 s is the `'fix` pair
walk itself. Iter totals: `cl_pairs`=16,060,589,840 pair evals,
`cl_fills`=6,081, `cl_rejects`=0, `cl_fixr`=6,794, `cl_fpr`=713,
`cl_voids`=713, `cl_solid`=10,683.

Concentration is total: `bi=187 dpath.a_lt_b$in1[12]` —
`closure_calls=1`, `cl_fills=5,159`, `cl_rejects=0`,
`cl_pair_evals=16,058,152,016` in ONE `close_self_spacing` call
(~2,200 pieces on the hot layer ⇒ ~3.1 M pairs/round × ~5,200
fill-cascade rounds). Every other net: `cl_fills` ≤ 320,
`cl_pair_evals` ≤ 2.4 M, closure ≤ 7 ms. Identity check:
`cl_fixr = cl_fills + cl_fpr` (6,794 = 6,081 + 713) — one `'fix`
round per admitted fill plus the closing pass, as designed.

Attach side refuted: `drt: attach iter=` shows
`cand_evals = stub_scans = verdicts` (1,413–1,450/iter) — every
enumerated candidate is scanned and verdicted once; `attach=`
stays ~1 ms/iter. No `try_pin_paint` pruning applies (O6 dead).

### gcd steered + fix — leg CG (same leg, fix build)

Same filters, wall 3.4 s. Hard iter 8: `route=`1.336 s,
`closure=`**672 ms** (156.66 s → 0.67 s, ~233×). `cl_pairs`
(candidate pops) = 2,274,638 vs 16.06 G evals;
`cl_fills`/`cl_fixr`/`cl_fpr`/`cl_voids`/`cl_solid`/
`closure_calls` all **identical** to IA. Digest
`0x9e55ce1b47630d34`, census 199 routed / 70 unrouted —
bit-identical output, wall-only change ⇒ **O1 confirmed and the
order-preserving frontier fix is output-invariant on gcd**.

### picorv32 — legs IC/CS/CO (+IB pending)

**OFF pre-fix (IC)**: hard iter-8 `cl_pairs`=14,154,665,338 evals,
`cl_fills`=46,171, `cl_fixr`=64,134, `cl_fpr`=17,963,
`closure_calls`=5,468 → `closure=`106.67 s. Soft iters ~465 M
evals each. `cl_rejects`=0 on every iter — O2 refuted here too.

**Steered post-fix (CS)**: iter-8 `cl_pairs`=33,650,361 pops,
`cl_fills`=60,912 — fills are a superset of OFF's (steered
attaches commit more paint ⇒ more pieces ⇒ deeper notch
cascades; that is the mechanism by which steering inflates
closure). `hard top`: `cpuregs[16][14]` `cl_fills`=15,850 in one
call; `cpuregs[5][7]` `cl_fills`=5,367. `clk` (`bi=4593`) has
`closure_calls=0` — its 117 s is wave/hop, not closure.

**OFF post-fix (CO)**: iter-8 `cl_pairs`=2,645,448 pops,
`cl_fills`=46,171 — identical fills to IC; `closure=`1.009 s.
CO's incidental steered block reproduces CS's counters exactly
(`cl_pairs`/`cl_fills`/`cl_fixr`/`cl_fpr`/`cl_voids`/`cl_solid`/
`pq_pops` all identical) — cross-leg determinism of the frontier.

**Leg IB** (steered pre-fix, full instrumentation): still running
at doc time — its iter-8 `cl_pairs` total quantifies the exact
eval volume the frontier removed on the steered route; the
per-net fill census is already known identical from CS/CO.
