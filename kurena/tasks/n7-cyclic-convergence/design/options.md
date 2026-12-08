# Options — bounded iteration-semantics legs

Every leg below is a **measurement leg**, not a commit. All run on the
same ephemeral `GRUS_CYCLIC_*` patch described in `phase-a.md` §1.2,
on picorv32 (primary) and gcd (control), debug build, sequential runs,
each `power --json` twice for the `cmp` determinism check. Numbers land
in `docs/results.md`; the verdict rule is in `decision.md`.

Baseline constants (shipped code): `CYCLIC_MAX_SWEEPS = 512`, order =
comb candidates in comb→comb topo order then all other `in_set`
candidates in `NetId` order, update = undamped Gauss-Seidel
(`x_{k+1} = f(x_k)` in place), init = grounded leftovers reset to
`{0,0}`, change test = `|ΔP| > 1e-12` or `|Δd| > 1e-9·max(1, d_new)` in
density units.

## L0 — baseline re-run (required)

`GRUS_CYCLIC_DUMP` on, all overrides unset. Produces the per-sweep
table, candidate census, SCC census, and the `inst_feed_total_w`
baseline (`1.689834e-2 W` expected; re-measure, do not assume). This is
the reference every leg's `s` share is computed against.

## Sweep-count legs (acceptance-required ≥2)

| leg | `GRUS_CYCLIC_MAX_SWEEPS` | purpose |
|---|---|---|
| S1024 | 1024 | first bounded step past the cap |
| S2048 | 2048 | second bounded step; brackets the trend |
| S8192 | 8192 | optional third point toward the known 20k result (`1.9727e-2 W`, pre-compiled code — same map, compiled evals are bit-identical) |

For each: sweeps actually run, `cyclic_unconverged`, ours
`inst_feed_total_w`, `s = (ours_base − ours_leg)/gap`, wall time,
`power.activity.cyclic` phase ms. **Read-out**: `s < 0` and growing
`|s|` with cap ⇒ iterates rise away from OpenSTA (fixed-point
direction confirmed on current code); `s ≈ 0` plateau ⇒ cap is not the
lever; `s > 0` ⇒ cap truncation was hurting (unexpected given the 20k
point — would be a real finding, investigate before trusting).

## Update-order legs

The shipped order solves the comb DAG exactly each sweep (any comb
topo order gives identical comb values given the seq iterates — the
comb subgraph is acyclic), so the only order degrees of freedom that
can move the fixed point are **where seq copies sit relative to comb**
and **seq-internal order**:

| leg | `GRUS_CYCLIC_ORDER` | semantics |
|---|---|---|
| O-base | `topo-then-netid` | shipped: all comb (topo) then all seq/stragglers (`NetId`) |
| O-seqfirst | `seq-then-topo` | all seq copies (`NetId`) then all comb (topo): seq reads previous-sweep comb, comb reads this-sweep seq — the opposite flop cut |
| O-netid | `netid` | every `in_set` candidate in `NetId` order: comb no longer solved exactly per sweep; information diffuses ~one hop per sweep (the order the code comment measured as pathologically slow on picorv32 — expected to be *worse*, run once to confirm direction, not as a fix candidate) |
| O-jacobi | `jacobi` | evaluate every candidate from the previous-sweep snapshot, then apply all updates: removes within-sweep Gauss-Seidel coupling entirely. Costs one extra `nets` snapshot per sweep (temporary — a few hundred KB for picorv32's net count, not cumulative). Only run if O-seqfirst/O-netid show the coupling direction matters |

For each: same columns as the sweep legs. **Read-out**: an order leg
with `s > 0.20` *and* `cyclic_unconverged` not blown up is a Phase-B
candidate (`phase-b.md` B2). O-netid is a direction check, not a fix
candidate — if it paradoxically moves toward OpenSTA, that itself is
the finding (diffusion-limited iterates were closer), and it still
needs the gcd + runtime controls before it can be a fix.

## Damping legs

`GRUS_CYCLIC_DAMP = α`: after `eval_producer` returns
`{prob_one, eff_toggles}`, the stored update becomes
`α·new + (1−α)·old` on **both** `prob_one` and `eff_toggles`
(window-scaled counts; `d` damping is equivalent since `window_s` is
constant). The change test then compares the damped candidate against
the old stored value exactly as shipped. `α = 1.0` is the shipped
undamped update.

| leg | α | purpose |
|---|---|---|
| D05 | 0.5 | first under-relaxation probe |
| D025 | 0.25 | second point if D05 moves toward OpenSTA |
| D05-S2048 | 0.5 + cap 2048 | **discriminator**: if D05's `s > 0` at 512 is only slower approach to the same fixed point, the gain evaporates at 2048 (`s → ≤ 0`). If it persists, damping changed the effective map's attractor |

**Read-out**: damping that only slows convergence to the *same*
fixed point is cap-truncation cosmetics, not a scheme fix — the
D05-S2048 leg exists precisely to catch that. Damping counts as a
Phase-B candidate only if `s > 0.20` at the leg's own cap **and** the
gain survives the second-cap discriminator (or the leg converges —
`cyclic_unconverged = 0` — inside the cap).

## Init / seed legs

| leg | change | purpose |
|---|---|---|
| I-keepfill | skip the grounded-reset loop (grounded leftovers keep the interim input-seed fill `{P=0.5, d=f_clk/10·window}` instead of `{0,0}`) | tests init-dependence: contracting maps are init-independent (comment claims, measured on `mbs`); a ratchet map may not be. One leg only — if `s` is large, init is a real axis and deserves a second point |

## Characterized-but-not-legged axes

- **Unknown-supplies-`{0,0}`**: counted, not varied. Phase A records
  how many still-moving candidates read `Unknown`-origin inputs (the
  64 genuinely ungrounded nets are already known to match OpenSTA's
  `unknown` cones — parity, not gap). If the census shows the
  unconverged set is *dominated* by Unknown-input readers, that is
  evidence for `model-mismatch` naming the unknown-input rule, not an
  iteration leg.
- **`min(d_D, f_clk)` clip ratchet**: inside `eval_producer`'s seq-copy
  arm — a model element, not iteration scheme. Not legged in Phase A;
  if the verdict is `model-mismatch`, this is a named candidate class.
- **Per-gate prob/sensitivity map** (`bool_expr::prob`/`sensitivity`,
  compiled evals bit-identical): model element. Same disposition.

## Leg budget

Required by acceptance: S1024, S2048 (≥2 sweep legs). Recommended
matrix: picorv32 runs L0, S1024, S2048, S8192, O-seqfirst, O-netid,
D05, D05-S2048, I-keepfill (9 legs × 2 reps for `cmp`, each ~1.5–20 s
debug); gcd runs L0 + S2048 (cap legs are no-ops on a 34-sweep
control — S2048 once proves it) + whatever leg Phase B might ship.
O-jacobi and D025 are conditional (only if their trigger leg shows
promise). Every leg — including divergent/failed ones — is recorded
in `docs/results.md`.
