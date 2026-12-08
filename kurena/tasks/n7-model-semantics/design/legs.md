# legs — model-variant leg matrix

Every leg is a **measurement leg**, not a commit. All run on the same
ephemeral `GRUS_*` patch described in `phase-a.md`, on picorv32
(primary) and gcd (control), debug build, sequential runs, each
`power --json` twice for the `cmp` determinism check. Numbers land in
`docs/results.md`; the verdict rule is in `decision.md`.

Baseline constants (shipped code): `CYCLIC_MAX_SWEEPS = 512`, order =
comb candidates in comb→comb topo order then all other `in_set`
candidates in `NetId` order, undamped Gauss-Seidel, init = grounded
leftovers reset to `{0,0}`, `ff` seq outputs clip copied density at
`f_clk` (`seq_clip_eff = f_clk × window_s`; picorv32 `f_clk = 1.25e8`
from the 8 ns SDC period, `window_s = 1.0`), `Unknown`-origin inputs
supply their stored `{P=0.0, d=0}` in both phases.

## Env knobs (ephemeral patch; unset = shipped)

| knob | accepted values | element |
|---|---|---|
| `GRUS_SEQ_CLIP` | unset/`ship` → `min(d_D, seq_clip_eff)`; `off` → verbatim `d_D` (equivalent to `seq_clip_eff = ∞`); `<k>` positive f64 → `min(d_D, k·seq_clip_eff)` | (a) seq-copy clip |
| `GRUS_UNKNOWN_SUPPLY` | unset/`zero` → stored `{0,0}`; `fair` → `{P=0.5, d=0}`; `seed` → `{P=0.5, d=f_clk/10}` (the effective input seed) | (c) unknown-supplies-`{0,0}` |
| `GRUS_CYCLIC_ORDER` | unset/`topo-then-netid`; `jacobi` → evaluate every candidate from the previous-sweep snapshot | O-jacobi |
| `GRUS_CYCLIC_MAX_SWEEPS` | positive integer; unset → 512 | persistence discriminator only |
| `GRUS_MODEL_DUMP` | path prefix → census artifacts (`*.census.tsv`, `*.summary.txt`) | instrumentation |
| `GRUS_MODEL_COMB` | `1` → comb reconvergence census + sampled exact-enumeration probe | (b) comb map |

Invalid knob values **panic** with the offending value (a silent
fallback to shipped behavior would corrupt the experiment).

## Required legs

| leg | env | semantic delta | element |
|---|---|---|---|
| L0 | `GRUS_MODEL_DUMP` only | baseline re-measure; produces `ours_base`, census | — |
| A-clip-off | `GRUS_SEQ_CLIP=off` | `ff` seq outputs copy `d_D` verbatim — no `f_clk` bound | (a) |
| A-clip-k8 | `GRUS_SEQ_CLIP=8` | clip bound relaxed to `8·f_clk` — "much larger bound" bracket | (a) |
| A-jacobi | `GRUS_CYCLIC_ORDER=jacobi` | previous-sweep snapshot eval; removes within-sweep Gauss-Seidel coupling (deferred leg from run #131) | update order |

A-clip runs **both** sub-legs regardless of the clip-bite census: if
the clip never binds on picorv32 the legs are provable no-ops
(bit-identical JSON, `s = 0`) — that null result is itself the
attribution evidence. If the census shows bindings, the off/k8 pair
brackets the sensitivity.

## Conditional legs

### A-unknown (skip rule pre-registered)

Run the L0 census first. Skip **both** U legs iff
`candidates_reading_unknown == 0` — no `eval_producer` input read ever
sees an `Unknown`-origin net, so the variant is a provable no-op; the
census counts are the recorded reason. Otherwise run both:

| leg | env | semantic delta |
|---|---|---|
| A-unknown-fair | `GRUS_UNKNOWN_SUPPLY=fair` | Unknown supplies `{P=0.5, d=0}` — isolates the **probability channel** (shipped `P=0` is a constant-0 bias; `0.5` is the neutral alternative) with zero density |
| A-unknown-seed | `GRUS_UNKNOWN_SUPPLY=seed` | Unknown supplies `{P=0.5, d=f_clk/10}` — full input-port-like activity; the "OpenSTA resolves them differently" upper-bound probe |

`fair` vs `seed` decomposes the variant's effect into prob-channel vs
density-channel. The substitution applies uniformly to every
`eval_producer` input read of an `Unknown`-origin net — comb
`input_nets` and seq `data_net` alike, in both the Kahn and cyclic
phases. It does **not** touch the stored record: `when`-literal power
weighting and `net_prob_one` consumers still see `{0,0}` — the variant
is scoped to the propagation map only.

Even a single reader justifies the run (legs are ~5 s); the census
records the reader count split by {kahn-only, cyclic-resolved,
cyclic-still-moving, cyclic-giant-SCC} across **both** phases for the
attribution record (`phase-a.md` §1.2).

### Persistence discriminators (fire per qualifying leg)

For every leg reaching `s(512) ≥ 0.20`:

| leg | env | purpose |
|---|---|---|
| V-`<name>`-S2048 | winner env + `GRUS_CYCLIC_MAX_SWEEPS=2048` | required: `s(2048) ≥ 0.20` to qualify (`decision.md`) |
| V-`<name>`-S8192 | winner env + `GRUS_CYCLIC_MAX_SWEEPS=8192` | tie-break only when `0.10 ≤ s(2048) < 0.20` |

For legs with `s(512) ≤ −0.20` (markedly *worse*), one optional S2048
confirmation is permitted to check fixed-point direction — recorded as
exploratory, never a qualifier (max 2 such legs).

### A-comb probe (conditional — the (b) element)

Runs **iff** legs a–c (clip, unknown, jacobi) leave the gap unexplained
— i.e. no leg reaches the `element-named` bar. Read-only
measurement; does not redesign the Boolean activity algebra.

Two stages, both under `GRUS_MODEL_DUMP` + `GRUS_MODEL_COMB=1`:

- **C1 reconvergence census** (always with the probe): for every comb
  candidate in `in_set`, compute its in-set comb-ancestor set in topo
  order (bitset DP; ~4,973 comb candidates × ~78 words — a few MB).
  Per gate record the reconvergent-input-pair count
  `ρ(n) = #{(i,j) : anc(d_i) ∩ anc(d_j) ≠ ∅}` over its comb inputs.
  Output: histogram of `ρ` over still-moving comb candidates +
  share with `ρ > 0`. This quantifies how much independence-
  violating structure the map actually contains.
- **C2 sampled exact-enumeration probe**: deterministically sample
  `K = 16` comb candidates from the giant SCC's still-moving set
  (net-id stride). For each, extract the fanin cone back to boundary
  leaves (seq-copy Q nets, resolved non-candidate nets, constants —
  leaves carry their final resolved `{P, d_rate}`). Enumerate all
  `2^L` leaf assignments for `L ≤ 18` leaves (skip gates whose cone
  exceeds the cap — record the skip count); per assignment evaluate
  the cone in topo order via `bool_expr::const_eval` on concrete
  values. Exact outputs per gate:
  - `P_exact(out)` vs model `prob_one` (stored final iterate);
  - per direct input `i`: `S_i^exact = P_joint(f(x_i⊕1) ≠ f(x_i))`
    vs model `bool_expr::sensitivity(expr, i, p_inputs)` recomputed
    at the stored marginals;
  - implied `d_out^exact = Σ_i d_i·S_i^exact` vs stored
    `eff_toggles/window_s` (input densities taken as given — the
    seq-feedback correlation channel is *not* probed; named residual).
  
  Output `*.comb_probe.tsv`: per gate — net, `ρ`, leaf count, cone
  size, `P_exact`, `P_model`, `ΔP`, `d_exact`, `d_model`, `Δd/d`,
  per-input `ΔS_i` summary. Deterministic (no PRNG — full
  enumeration); debug-build budget ~5 min.

C2-lite fallback (record which ran): if cone extraction or enumeration
proves too costly in the ephemeral patch, run the **P-channel only**
variant (drop the per-input sensitivity half) — the prob comparison
alone still bounds the independence error.

## gcd control

Every leg runs on gcd as well (`power --json` ×2, `cmp`). gcd has
`unknown = 0`, converges in 34 sweeps, `cyclic_unconverged = 0` — clip
and jacobi legs are real controls there; U legs are expected
bit-identical (no Unknown nets) which the `cmp` proves. Expected gcd
`inst_feed_total_w` stays in the +0.5 %-class of OpenSTA
(`1.036152e-3 W`; L0 measured `1.030454e-3`, ours −0.55 % vs
OpenSTA).

## Leg budget

Timings from the previous ticket's legs table (same debug regime,
this machine): cap-512 picorv32 legs ~4–5 s warm wall / ~17 s cold
(first leg pays the liberty parse), cyclic phase ~1.8 s; S2048
~15–17 s, S8192 ~59 s.

Required picorv32 legs: L0, A-clip-off, A-clip-k8, A-jacobi (4 × 2
reps, ~5–20 s each debug). Conditional: ≤2 U legs, ≤3 persistence
legs per qualifier (typically 1–2 qualifiers → 1–2 S2048 legs at
~15–17 s, rare S8192 at ~59 s), A-comb ~1 leg + probe (~5 min). gcd
on every leg (<1 s each). Total well under an hour of wall time.

## Files

- `kurena/tasks/n7-model-semantics/design/` — this document set.
- `crates/grus-eda-core/src/activity.rs` — ephemeral patch site
  (reverted; Phase B re-implements the winner).
- `crates/grus-eda-core/src/bool_expr.rs` — probe call site only
  (`const_eval`, `prob`, `sensitivity` — read-only).
