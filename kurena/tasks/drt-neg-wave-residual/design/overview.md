# drt-neg-wave-residual — Overview

> Quality ticket: **Phase A is output-invariant by construction**
> (observational records only — nothing on the attribution path
> reads them); a Phase-B fix, if the measurement earns one, is
> **expected to move routes** on `displacer` postures.
> `drt-neg-wave-blockers` (v0.18.10) unioned wave-death kind-2
> blocker owners into the one-shot displacer-gated rip-up
> extension (`blocker-ext`, `ATTACH_EXT_SOFT_ITERS` = 3 soft + 1
> hard). Result on picorv32 s4: unrouted 1,091 → 1,051 nets,
> `neg_wave` 1,499 → 1,406 pins. The extension fires **once** and
> nothing records what it accomplished: the surviving residual is
> **1,051 unrouted nets / 2,674 failed pins**, `neg_wave` =
> **1,406 pins / 442 nets**, and **637/1,051 nets are unpaired**
> (blocker census ≠ `NoPath` pin count, so per-pin wall evidence
> is the coarse net-level fallback). This ticket (1) instruments
> the wave-death postmortem and the extension window often enough
> to name the mechanism with numbers, (2) measures, and (3)
> ships a bounded fix only if the numbers point at one —
> "named residual, mechanism X exhausted" is an acceptable
> conclusion.

## What exists (verified against code on this HEAD)

- Rip-up loop `route_prepared` (`maze.rs` ~7460): state —
  `net_idx: BTreeMap<u32, usize>` (~7480), `routes:
  Vec<Option<NetRoute>>` (~7486), `marks` (~7488), `hist`
  (~7489), `bad` (~7503), `unrouted` (~7508),
  `attach_ext_done` (~7526), `cap` (~7522); loop `while it < cap
  && !bad.is_empty()` (~7542), `hard = it == cap` (~7546).
- Commit sites: serial hard arm `commit_route` +
  `routes[i] = Some(route)` (~7718–7721); soft-parallel arm
  (~8022–8025). Rip-ups set `routes[i] = None` at the per-iter
  `bad` rebuild (~8394) and inside the extension arm (~8336).
- Blocker rip-up extension (~8287–8341), inside `if hard` after
  `unrouted = failed...` (~8231): gated `!attach_ext_done &&
  displacer`; `ext` = attach-census refused-pin blocker owners
  (~8289–8297) ∪ wave-death kind-2 `WaveBlocker.owner` nets
  resolved via `net_idx` (~8302–8312); `ext.retain(routes[i]
  .is_some())` (~8317); on non-empty: latch, `cap +=
  ATTACH_EXT_SOFT_ITERS + 1`, `unrouted.clear()`, `bad =
  failed_idx ∪ ext`, unmark + `routes[i] = None` + `hist += 1`,
  `continue`.
- Wave-death postmortem (~4786–4875): when `extend_once`
  returns `None`, `seen[]` is an **occupancy-blind** BFS over
  `adj.adj_to` from `run.tree_nodes` (~4681–4694) — graph
  reachability, not wave reachability. Per unconnected
  attachable pin (`!connected[pi] && attachable[pi]` — exactly
  the attempt's `NoPath` set, in `pin_nodes` order), the scan
  walks `topo.attach[pi]` nodes with `seen[v]`, their arcs to
  `seen` targets, re-prices each via `edge_cost`, and pushes
  **at most one** `WaveBlocker` per pin — the first blocked arc
  with a qualifying hit — then `break 'nodes`. A `NoPath` pin
  with no qualifying hit contributes **zero** records.
- `UnroutedNet.blockers` (~261) is written on the hard
  iteration only; probe pairing (`probe.rs` ~505–565):
  `paired = nopath > 0 && u.blockers.len() == nopath`; unpaired
  nets fall back to the net-level `u.blockers` set for
  kind-2/3 → `NegWave`.
- `NetRoute` (~203) is `PartialEq`; `route_digest` (~8764)
  hashes nets/unrouted/collisions/iter_stats — **not**
  `blockers`; `patch_net_min_area` (~8513) mutates
  `route.wires`/fills **after** the loop, so route-identity
  compares must run before it.
- Pinned post-v0.18.10 literals (`tests/drt.rs` ~3614–3679,
  `#[ignore]` s4 legs): picorv32 s4 — 1,051 unrouted / 2,674
  pins; paired 414 / unpaired 637; `neg_wave` 1,406 pins (531
  kind-2 + 5 kind-3 paired); `neg_attach_stub` 626;
  `neg_wave_obs_frontier` 80; `neg_wave_unattributed` 23;
  geom floor 466+73; WB census ext_owners=832 / entries=1220 /
  committed=832 / attach_overlap=222 / attach_universe=1012,
  nw_kind2_owners=371 / nw_overlap=135,
  rec_kind=[443,22,1220,11]. gcd s4 (~3431–3472): 24 unrouted,
  `neg_wave` 18 pins, ext_owners=14/entries=16.
- `wave_blocker_census` helper (~2873–2997) prints `WB|` lines;
  committed extracts `tests/designs/{gcd,picorv32}/*.drt.neg-
  wave-blockers.*.log`.

## The two questions

1. **Did the walls move?** The extension re-queues ~832 owner
   nets (picorv32 s4) for one bounded window, but nothing
   records whether a re-queued owner's committed route actually
   changed. Owners that recommit-identical are walls that stood
   despite the rip-up — a second identical window buys nothing.
   Owners that churn argue for iterated windows or rip-up
   ordering; mass failed-to-reroute argues the window is too
   small or mis-sequenced.
2. **Why unpaired?** 637/1,051 unrouted nets have
   `blockers.len() != #NoPath`. The postmortem emits ≤1 record
   per `NoPath` pin and zero when no `seen`-arc yields a
   qualifying hit — the gap decomposes into pins whose attach
   nodes were all outside the tree's graph pocket, pins whose
   examined frontier arcs all price clean (the wall is ≥2 hops
   from the pin's attach set), and the rare blocked-but-
   unattributed case. Phase A measures the distribution.

## Plan

- **Phase A (observational, output-invariant)** — two record
  sets (model.md):
  - `UnroutedNet.wave_pins: Vec<WavePinDiag>` — per-`NoPath`-pin
    postmortem detail (attach/arc counters + attributed flag),
    explaining the unpaired gap pin-by-pin.
  - `RouteDb.blocker_ext: Option<BlockerExtReport>` — per
    extension-input owner: moved / recommitted / failed-to-
    reroute across the window, plus surviving kind-2 wall
    owners classified against the window.
  - A test-side census (`tests/drt.rs`) joins them with the
    probe causes into the acceptance numbers.
- **Measurement** — picorv32 s4 + gcd s4 legs (attended,
  worktree) produce the owner split and the unpaired-gap
  decomposition; steered-default + gcd default confirm no
  regressions.
- **Phase B (conditional, decision.md)** — pre-registered gate:
  second extension window (only if walls churn), rip-up
  ordering among ext-input owners, attach-stage coverage for
  the `neg_wave` → `neg_attach_stub` migration (626 pins), or
  a documented named residual.

## Constraints

- Phase-A records are **write-only on the attribution path** —
  no routing decision reads them (acceptance). `route_digest`,
  DEF emission, and the `unrouted_blockers` CLI/JSON surface
  stay byte-identical.
- Determinism: all new state derives from deterministic order
  (`BTreeSet`/`BTreeMap`, serial hard arm, `adj` arc order).
- `BothParties` postures never fire the extension →
  `blocker_ext` stays `None`, `wave_pins` stays empty on
  non-wave-death paths → routes byte-identical (pinned
  literals prove it).
- Baseline legs run in the **main checkout** `runs/` dirs
  (kurena#39); post-change legs attended in the worktree;
  picorv32 s4 ~20–35 min; committed `.log` extracts per
  convention; version bump rides the last code commit.
