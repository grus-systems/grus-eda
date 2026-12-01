# api — signatures and plumbing

Target state, pre-implementation. All changes in
`crates/grus-eda-core/src/drt/maze.rs` unless noted; propagation
touches `probe.rs` and `main.rs`. Line numbers are design-time and
will drift — names do not.

## 1. Constants and config (maze.rs)

```rust
/// Attach-entry surcharge for a node offering no admissible
/// candidate — last-resort, never unreachable (`model.md` §2).
pub const ATTACH_BLOCK_PRICE: u32 = 1 << 16;
```

`MazeConfig` gains one field:

```rust
pub struct MazeConfig {
    pub occ: OccMode,
    pub max_iters: u32,
    pub threads: usize,
    pub res_hist_step: u32,
    /// Attach-cost-aware wave steering (`docs/e6-negotiation.md`
    /// §3.4): price each attach node's entry by its cheapest
    /// §3.2 attach offer inside `extend_once`. `false` is the
    /// shipped default — opt-in pending the measurement card.
    pub wave_steer: bool,
}
```

`MazeConfig::default()` sets `wave_steer: false`. The struct is
`Clone, Copy` — every existing literal gains the field; the two
construction sites (`main.rs` `MazeConfig { .. }` literal and the
default impl) are the only ones outside tests.

## 2. `attach_offer` — the price function (maze.rs)

```rust
/// Cheapest §3.2 attach score `v` alone could commit for pin `pi`,
/// or `ATTACH_BLOCK_PRICE` when `v` offers no admissible candidate
/// (`model.md` §1). Pure/read-only: no paint, no tried-set
/// mutation, no stats — the wave-side projection of
/// `try_pin_paint`'s candidate evaluation restricted to one node.
#[allow(clippy::too_many_arguments)]
fn attach_offer(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    topo: &NetTopo,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    pi: usize,
    v: u32,
    hist: u32,
    hard: bool,
    mode: OccMode,
    res_hist: &ResHist,
    hits: &mut Vec<Hit>,
    keys: &mut Vec<ResKey>,
) -> u32
```

Body mirrors `try_pin_paint`'s two candidate arms for the single
node `v` (full enumeration rules in `model.md` §1):

- `v ∈ g.pin_nodes[pi].1` (strict list) → `0`.
- `topo.projected[pi]` → for each `(si, (lid, r))` in
  `pin_shapes(db, tech, pin)` with `g.nodes[v].layer == lid`:
  adjacency → `scan_stub` → `attach_verdict` → `seg_allowed` →
  `res_term` → score; track the min over admissible candidates.
- `topo.access[pi]` arcs with `av.b == v` → default-pair via-rect
  scans + `exempt_obs` + `scan_stub` → same verdict/score path.
- `prov_enabled`/`res_active` gates identical to `try_pin_paint`.
- No admissible candidate → `ATTACH_BLOCK_PRICE`.

`hits`/`keys` are caller-supplied scratch (same discipline as
`edge_cost`) so the per-attempt build allocates two buffers once.

## 3. `route_one_net` — attempt-constant price table

```rust
pub(crate) fn route_one_net(
    // …unchanged params…
    stats: &mut AttachStats,
    wave_steer: bool,   // new, trailing
) -> NetOutcome
```

After `NetRun::new` / seed / `absorb_taps`, before the connect
`while` loop:

```rust
let attach_offers: Option<Vec<Vec<u32>>> =
    (wave_steer && mode == OccMode::Enabled).then(|| {
        let mut hits = Vec::new();
        let mut keys = Vec::new();
        topo.attach
            .iter()
            .enumerate()
            .map(|(pi, ids)| {
                ids.iter()
                    .map(|&v| attach_offer(db, tech, tracks, g, topo,
                                          vias, occ, mask, pi, v,
                                          hist, hard, mode, res_hist,
                                          &mut hits, &mut keys))
                    .collect()
            })
            .collect()
    });
```

`attach_offers[pi][k]` is parallel to `topo.attach[pi][k]`;
non-attachable pins produce empty inner vecs (their `attach` lists
are empty or skipped — either way the `attach_w` build's
`topo.attachable[pi]` gate keeps them out). Each connect-loop call
passes `attach_offers.as_deref()` → `Option<&[Vec<u32>]>`.

The `mode == OccMode::Enabled` conjunct is the **single gate site**
for Disabled byte-identity: under `Disabled` the table stays empty
and `extend_once` sees `None` — the relaxation is bit-identical by
construction, not by argument.

## 4. `NetRun::extend_once` — the surcharge

```rust
fn extend_once(
    &mut self,
    // …unchanged params…
    res_hist: &ResHist,
    attach_offers: Option<&[Vec<u32>]>,   // new, trailing
    stats: &mut AttachStats,               // new — steer census only
) -> Option<usize>
```

Two changes, both gated on `attach_offers.is_some()`:

**(a) `attach_w` build** — after the existing `hop` BFS, before the
PQ loop (`model.md` §3):

```rust
let attach_w = attach_offers.map(|offers| {
    let mut w = vec![u32::MAX; g.nodes.len()];
    for (pi, ids) in topo.attach.iter().enumerate() {
        if self.connected[pi] || !topo.attachable[pi] {
            continue;
        }
        for (k, &v) in ids.iter().enumerate() {
            w[v as usize] = w[v as usize].min(offers[pi][k]);
        }
    }
    for x in &mut w {
        if *x == u32::MAX {
            *x = 0;
        }
    }
    w
});
```

`None` (steering off) allocates nothing; `Some` costs one
`n_nodes` memset plus `O(Σ |attach[pi]|)` min-ops per round — no
occupancy scans.

In the edge relaxation:

```rust
let surcharge = attach_w.as_ref().map_or(0, |w| w[to as usize]);
let nd = d.saturating_add(ec).saturating_add(surcharge);
```

`map_or(0, …)` on `None` yields the exact pre-change `nd` — one
extra branch + array read per edge relaxation when on, one `None`
check when off. That is the entire hot-loop delta.

**(b) steer census** — after `found` resolves `(v, pi)`, before
backtrack:

```rust
if let Some(w) = &attach_w {
    stats.steer_paid += w[v as usize] as u64;
    if w[v as usize] == ATTACH_BLOCK_PRICE {
        stats.steer_blocked += 1;
    }
}
```

`attach_w[v]` is exactly the charge `dist[v]` carried — the wave's
actual attach spend this round.

Everything else — `hop` BFS, seed PQ, stale check, member-pin find,
backtrack bound, blocker-attribution census — is untouched.

## 5. `AttachStats` — two observational counters

```rust
pub(crate) struct AttachStats {
    // …existing four fields…
    /// Σ `attach_w` of each successful `extend_once` round's winning
    /// node — how much attach price the steered wave actually paid
    /// (`wave_steer` on only; 0 otherwise).
    pub steer_paid: u64,
    /// Rounds whose winning node carried `ATTACH_BLOCK_PRICE` —
    /// the wave settled for a no-admissible-candidate attach.
    pub steer_blocked: u64,
}
```

`AddAssign` gains both fields; the `drt: attach iter=…` timing line
(`route_prepared`, `GRUS_DRT_TIMING`-gated) prints them alongside
the existing four. Never read by a routing decision, never
serialized — same observational contract as the Mechanism-B
counters.

## 6. Call-site updates

| site | change |
|---|---|
| `route_prepared` hard arm (~L5290) | trailing arg `cfg.wave_steer` |
| `route_prepared` soft arm (~L5354) | trailing arg `cfg.wave_steer` |
| `probe.rs` `probe_net` (~L428) | `wave_steer` param → trailing arg — see below |
| `probe.rs` `probe_unrouted` (~L332) | gains trailing `wave_steer: bool`, forwarded to `probe_net` |
| tests/drt.rs probe call sites (~L2726, L2765, L2803, L2833, L2878, L2907) | pass the flag the route leg ran under (`false` while the shipped default is off) |
| maze.rs unit tests (~L6181, L7346, L8013, L8078) | trailing arg `false` except the new steering pins |
| `fx_paint`/`NetRun::new` test helpers | unchanged — `extend_once` is not exercised there |

**Probe mirrors the route's steering flag** — rationale: the probe's
contract is "would this net route against occupancy *without*
foreign `Net`/`Pin` marks" **under the same algorithm**. Steering
is part of the algorithm now; an unsteered probe would answer a
different question and could inflate or deflate the `neg_*` classes
for reasons unrelated to negotiation — exactly the smudging the
spec forbids. With `wave_steer` plumbed through, the only variables
between real and probe remain the foreign marks (and the already-
zeroed `hist`/`ResHist`) — clean isolation. Probe occupancy carries
no `Net`/`Pin` marks, so offers degenerate to `0`/`ATTACH_BLOCK`
(clean-vs-immovable steering still applies — meaningful: it
measures whether clean-room attach geometry exists at all).
While the shipped default is `false`, every probe call site passes
`false` → probe output byte-identical to today.

## 7. CLI (`main.rs`)

```rust
#[arg(
    long,
    help = "Attach-cost-aware wave steering — price attach-node \
            entry inside the maze wave (docs/e6-negotiation.md §3.4)"
)]
wave_steer: bool,
```

`DrtArgs` gains `wave_steer: bool` (default `false` via clap);
the `MazeConfig` literal at ~L2161 gains `wave_steer:
args.wave_steer`.

## 8. What does NOT change

- `NetAdj` / `graph.rs` — occupancy-free by contract; member-pin
  CSR and attach sets already carry everything the price table
  needs. `test_net_graph_rebuild_identity` unaffected.
- `NetTopo` — frozen per net at post-premark occupancy; offers are
  per-attempt, computed in `route_one_net`, never stored in topo.
- `edge_cost`, `hit_verdict`, the wave-death blocker census —
  `attach_w` is added in `extend_once`'s relaxation, *after*
  `edge_cost` returns; the census keeps pricing pure edge cost.
- `try_pin_paint`, `AttachElem`, `tried_*` sets, `'outer` loop,
  `close_self_spacing`, `commit_route`/`probe_collisions`,
  `RouteDb`/`NetRoute`/`route_digest` coverage, `IterStat`.
- `hop` BFS, found check, backtrack, `absorb_taps`, seed logic.
- `MAX_ITERS`, iteration structure, `bad`-set construction.
- `OccMode::Disabled` output — `wave_steer` is inert there by the
  §3 gate.
