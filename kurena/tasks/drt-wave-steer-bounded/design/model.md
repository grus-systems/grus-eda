# model — relative-min attach surcharge and the structural cost bound

Mechanism of record. All changes in
`crates/grus-eda-core/src/drt/maze.rs` unless noted; design-time
line numbers drift, names do not. This file specifies the bounded
variant; `kurena/tasks/drt-wave-steer/design/model.md` remains the
spec for `attach_offer` itself (the `try_pin_paint` mirror is
unchanged).

## 1. What is already there (unchanged)

- `attach_offer(pi, v)` → `0` for strict/clean admissible, the §3.2
  score for foreign-admissible, `attach_block_price` when no
  admissible candidate exists. Computed once per attempt into
  `attach_offers[pi][k]` parallel to `topo.attach[pi][k]`, gated on
  `wave_steer && mode == OccMode::Enabled`.
- `extend_once` rebuilds `attach_w` per round: `w[v] = min` offer
  over the round's unconnected attachable member pins (`0` on
  non-targets), then relaxes `nd = d + ec + attach_w[to]` with PQ
  key `f = nd + hop[to]`; `hop` is the unweighted BFS distance to the
  nearest unconnected attachable attach node.
- `steer_paid`/`steer_blocked` record the winning node's raw
  `attach_w` (`== attach_block_price` counts blocked).

## 2. Root cause (why the price level is not the bound)

Let `T_r` be the round's target set (nodes with `hop == 0` — the
attach nodes of unconnected attachable pins), `P_r(t)` the minimum
edge-cost path from the tree to `t` **excluding** attach-entry
charges, and `o_r(t)` the raw aggregated offer. A goal's total cost
is `P_r(t) + o_r(t)`; the wave stops at the first target pop, i.e.
at `argmin_t (P_r(t) + o_r(t))`.

When `o_r(t) = B` for every reachable `t` (the hard iteration's
all-`ATTACH_BLOCK_PRICE` frontier), the argmin is `argmin_t P_r(t)`
— identical to unsteered — but the stopping threshold is
`min_t P_r(t) + B`. The A* frontier is `{u : dist(u) + hop(u) <
threshold}`; raising the threshold by `B` settles the reachable
graph even though no routing decision changed. The gcd sweep
{4096…1048576} was flat because the blocked set — and therefore the
*flood* — is price-invariant: `steer_paid` scaled ∝B while census
and iter series did not move.

## 3. Chosen mechanism: relative-min normalization

`SteerSurcharge::RelativeMin` (the shipped steered mode) subtracts
the round's minimum offer inside the `attach_w` build:

```
m_r = min_{v ∈ T_r} o_r(v)          // over unconnected attachable targets only
o'_r(v) = o_r(v) − m_r   for v ∈ T_r      // saturating_sub; ≥ 0
attach_w[v] = o'_r(v)            // non-targets stay 0
```

`SteerSurcharge::Absolute` is `m_r = 0` — byte-for-byte the shipped
unbounded semantics, kept as an explicit reproduction/A-B escape.

### Why the winner cannot move

Every path to a target carries **exactly one** attach-entry charge:
goals are never expanded (the member-pin check fires on pop, before
relaxation), and the winning path contains no intermediate unclaimed
attach node (a prior `model.md` §6 invariant — such a node would
pop first). Non-target relaxations are untouched, so `P_r(t)` and
every non-target `dist`/`parent` are identical under both modes.
Goal `t`'s total is `P_r(t) + o_r(t) − m_r = (P_r(t) + o_r(t)) −
m_r`; `m_r` is constant across goals, so `argmin` and the winner's
parent chain are identical. Heuristic consistency is preserved:
`s_r(v) ≥ 0`, base edge cost `≥ PREF_COST = 1`, and a goal's
predecessor has `hop ≤ 1`, so `hop(u) ≤ ec + s_r(t) + hop(t)` still
holds. Therefore **RelativeMin produces bit-identical routes to
Absolute** — the census benefit of unbounded steering is retained
by construction; only the settled frontier shrinks.

### The structural bound (not a price level)

Per `extend_once` round, settled nodes are exactly the A* frontier
`{u : dist(u) + hop(u) < C_r}` with `C_r = min_t(P_r(t)+o_r(t)) −
m_r`. Two named consequences:

1. **Uniform offers ⇒ unsteered frontier.** If `o_r` is constant on
   `T_r` — the measured flood (all `ATTACH_BLOCK_PRICE`, or all
   clean `0`) — then `s_r ≡ 0` and the steered settle set is
   *identical* to `wave_steer=false` for that round, independent of
   `ATTACH_BLOCK_PRICE`. This is the bound the ticket exists to
   name: cost follows the **relative** frontier, and a frontier
   with no offer signal has no surcharge at all.
2. **General case.** `U_r = min_t P_r(t) ≤ C_r ≤ P_{t_m}` where
   `t_m` is a cheapest-offer target (`o = m_r`, surcharge 0). The
   attach term enters only as the spread `o_r − m_r`; for a
   non-minimum-offer target to win, its path advantage must exceed
   that spread, so the effective inflation is bounded by the
   path-cost difference the surcharge is actually buying — never
   by `ATTACH_BLOCK_PRICE` magnitude. Measured settle count is
   `phases.pq_pops` per round/iteration (and per-net `SlowNet.pops`
   under `GRUS_DRT_TIMING`).

`steer_paid`/`steer_blocked` keep their raw meaning: the helper
returns `(attach_w, base)` with `base = m_r` (0 for `Absolute`),
and the found-node census charges `paid = attach_w[v] + base`,
`blocked = paid == attach_block_price` — identical values to the
unbounded build for the same winner.

## 4. Where the bound lives (implementation shape)

`attach_w` construction moves into a pure helper so the bound is
testable without a `NetRun`:

```rust
fn attach_surcharge_table(
    topo: &NetTopo,
    connected: &[bool],
    offers: &[Vec<u32>],
    n_nodes: usize,
    mode: SteerSurcharge,
) -> (Vec<u32>, u32)   // (normalized attach_w, base)
```

It performs today's min-aggregation over unconnected attachable
member pins, computes `m_r` over exactly those target offers
(`u32::MAX` if none → base 0), maps non-targets to 0, and for
`RelativeMin` stores `raw.saturating_sub(base)` on targets
(non-target `0` is unaffected: `0.saturating_sub(base) == 0`).
`Absolute` returns `(raw_w, 0)`. `extend_once` calls it once per
round where it inlined the build; cost stays `O(Σ|attach|)` plus one
`n_nodes` fill — no occupancy scans, no new hot-loop work beyond
the existing `Option` check.

## 5. Alternatives evaluated

| variant | structural bound? | census-benefit risk | verdict |
|---|---|---|---|
| **Relative-min surcharge (chosen)** | Yes — settle set = A* frontier to `min(path+offer)−min_offer`; uniform offers ⇒ exactly unsteered pops | None by construction (argmin/winner/routes identical to unbounded) | **Implement** |
| Absolute price cap / saturating add / quantized tiers | No — still a price level; a uniform cap C inflates the threshold by C exactly like B (sweep: price-invariant flood) | Low, but does not bound frontier unless C ≈ path-cost scale, which then mis-orders vs admissible scores | Rejected as sole mechanism |
| Windowed steering (spatial/graph window around attachable region) | Indirect — bounds radius only if window ≪ graph; choosing window = graph radius reintroduces size-proportional cost | High — can exclude the far clean attach that produces the benefit; arbitrary boundary | Deferred (revisit only if RelativeMin still misses bound) |
| Iteration scoping (soft-only / reduced-price hard) | Yes for hard-off (hard cost → 0) but forfeits the pass that decides `neg_attach_stub` | High — hard iteration is where final unrouted/attach refusals are decided | Contingency only, measured not assumed |

## 6. Constants and config

| name | value | meaning |
|---|---|---|
| `ATTACH_BLOCK_PRICE` | `1 << 16` (unchanged) | raw last-resort offer; still the `steer_blocked` threshold via `paid` |
| `SteerSurcharge::RelativeMin` | default | subtract per-round min offer (bounded) |
| `SteerSurcharge::Absolute` | opt-in escape | shipped unbounded semantics (`m_r = 0`) |
| (reused) `OCC_PENALTY`, `HIST_STEP`, res-hist term | existing | offer scores unchanged; normalization is downstream of `attach_offer` |

`MazeConfig.steer_surcharge` defaults to `RelativeMin` and is dead
config unless `wave_steer == true` (the offer table gate is
unchanged). `wave_steer` itself stays `false` by default; posture
is decided by `decision.md`, not by this file.

## 7. Determinism and rayon contracts

- `m_r`/`base` are `min` over a fixed set — order-independent;
  `attach_offers` is still computed once per attempt in pin order.
- No new tie-breaks: PQ key `(nd + hop, node)` is unchanged; only
  `nd`'s surcharge term differs by a per-round constant on goals.
- Soft parallel arm: `attach_surcharge_table` is pure per attempt;
  snapshot `&Occupancy` reads only; commit order still `bad` order.
- `wave_steer=false` ⇒ `attach_offers == None` ⇒ helper never runs
  ⇒ byte-identical; `OccMode::Disabled` ⇒ same gate ⇒ byte-identical.
- Probe occupancy has no `Net`/`Pin` marks, so offers degenerate to
  `0`/`block_price`; `RelativeMin` makes all-block probe rounds
  unsteered-cost too, mirroring the route leg's mode via the new
  `probe_unrouted`/`probe_net` param.

## 8. Named approximations (carried, not new)

All `drt-wave-steer` `model.md` §4 approximations stand unchanged
(`tried_*` populated post-wave, pooled paint vs per-node offer,
clean-first vs scalar min under opt-in `res_hist_step`, frozen
per-attempt prices). Normalization adds none: it is a pure function
of the same `attach_offers`. The res-hist opt-in caveat (a clean
candidate can outscore a cold provisional one numerically) is
unchanged and still bounded to that opt-in path.

## Files

- `crates/grus-eda-core/src/drt/maze.rs` — `SteerSurcharge`,
  `MazeConfig.steer_surcharge`, `attach_surcharge_table`,
  `extend_once`/`route_one_net`/`route_prepared` threading,
  `SlowNet.pops`
- `crates/grus-eda-core/src/drt/probe.rs` — `probe_unrouted`/
  `probe_net` mirror param
- `crates/grus-eda/src/main.rs` — `--steer-surcharge` knob
- `crates/grus-eda-core/tests/drt.rs` — pins and call sites
