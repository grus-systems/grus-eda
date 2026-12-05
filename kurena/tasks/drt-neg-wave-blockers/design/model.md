# drt-neg-wave-blockers — Model

Line numbers are this HEAD's `crates/grus-eda-core/src/drt/maze.rs`
/ `src/drt/probe.rs` unless noted.

## 1. The wave-death record today

`UnroutedNet.blockers: Vec<(u8, u8)>` (~243) is written once, on
the hard iteration, by the wave-death postmortem inside
`route_one_net` (~4764–4868):

```rust
let mut blockers = Vec::new();
for (pi, ids) in topo.attach.iter().enumerate() {
    if run.connected[pi] || !topo.attachable[pi] { continue; }
    'nodes: for &v in ids {
        if !seen[v as usize] { continue; }
        for pos in adj.adj_start[v]..adj.adj_start[v+1] {
            let to = adj.adj_to[pos];
            if !seen[to as usize] { continue; }
            // edge_cost(...) -> hits/keys; skip when it prices the arc
            let h = hits.iter().find(|h| match h.iv.who {
                Occupant::Obs(_) => true,
                Occupant::ObsPin(m) => m != g.net.0,
                _ => false,
            }).or_else(|| hits.iter().find(|h| {
                hard && matches!(h.iv.who,
                    Occupant::Net(m) | Occupant::Pin(m) if m != g.net.0)
            }));
            let Some(h) = h else { continue; };
            blockers.push((h.layer, match h.iv.who {
                Occupant::Obs(_) => 0,
                Occupant::ObsPin(_) => 1,
                Occupant::Net(_) => 2,
                Occupant::Pin(_) => 3,
            }));
            break 'nodes;   // first hit per pin, then next pin
        }
    }
}
```

Properties that constrain the design:

- **At most one record per `NoPath` pin** — the `break 'nodes`
  exits after the first attributed hit; a pin whose arcs show no
  qualifying hit contributes nothing, so
  `blockers.len() ≤ #NoPath-failed` and `paired` (probe.rs ~513)
  requires exact equality.
- **First-hit, not all-hits** — `hits` is the `edge_cost` hit
  list for one arc; the `find` prefers `Obs`/foreign `ObsPin`
  over `Net`/`Pin`, and arcs iterate in `adj` order. The record
  names *a* wall, not *the* wall set.
- **Hard-mode only for kinds 2/3** — the second `find` is gated
  `hard &&`; on soft iterations `Net`/`Pin` hits are soft-priced
  (edge_cost returns `Some`), so only `Obs`/`ObsPin` can be
  recorded there. Persisted records are hard-iteration anyway.
- **`h.iv.who` carries the owner** — `Occupant::Net(m)` /
  `Pin(m)` / `ObsPin(m)` all store `NetId.0` in `m`; `Obs(c)`
  stores a cell index or `u32::MAX` (no net owner). The census
  match discards `m` today.
- **`fail()` callers**: five sites (~4504, ~4542, ~4568, ~4864,
  ~4877) plus the `stub_blocked` early return (~5139) — only the
  wave-death site passes a non-empty `blockers`.

## 2. Phase A record shape

```rust
/// Wave-death blocker record (`drt-neg-wave-blockers`):
/// `(layer, kind)` plus the occupying mark's owner net.
/// `kind`: 0=`Obs` 1=`ObsPin` 2=`Net` 3=`Pin` (unchanged).
/// `owner`: `Some(NetId)` for kinds 1–3 — the mark's owning net
/// (`ObsPin`/`Pin` carry their pin's net, `Net` the committed
/// route's); `None` for `Obs` (cell blockage, no net owner).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WaveBlocker {
    pub layer: u8,
    pub kind: u8,
    pub owner: Option<NetId>,
}
```

`UnroutedNet.blockers: Vec<WaveBlocker>`; the census push becomes

```rust
blockers.push(WaveBlocker {
    layer: h.layer,
    kind,
    owner: match h.iv.who {
        Occupant::Obs(_) => None,
        Occupant::ObsPin(m) | Occupant::Net(m) | Occupant::Pin(m) => {
            Some(NetId(m))
        }
    },
});
```

Chose a named struct over `(u8, u8, u32)`: the third element's
meaning is kind-dependent (`NetId` vs cell index vs sentinel),
which a bare tuple cannot express; `Option<NetId>` makes "no net
owner" unrepresentable-as-a-bug rather than `u32::MAX` convention.
`WaveBlocker` is `Copy` — the vec stays cheap (`unrouted_bytes`
estimate grows by `size_of` delta only).

### Probe side (`probe.rs`)

- `ProbePin.wave_evidence: Option<(u8, u8)>` →
  `Option<WaveBlocker>` — the pin's own census slot, owner
  included (paired path only).
- `ProbeNet.probe_blockers: Vec<(u8, u8)>` → `Vec<WaveBlocker>` —
  probe-side `u2.blockers` clone; probe occupancy holds no
  `Net`/`Pin` marks so owners are `ObsPin`'s pin-net or `None`.
- Pairing unchanged: `paired = nopath > 0 &&
  u.blockers.len() == nopath`; `wave_rank` walk identical.
- Classification unchanged: `ev.iter().any(|b| b.kind == 2 ||
  b.kind == 3)` → `NegWave`; non-empty otherwise →
  `NegWaveObsFrontier`; empty → `NegWaveUnattributed`. Class
  counts are preserved by construction — the record widened, the
  decision reads the same field.
- Unpaired fallback `unwrap_or(&u.blockers)` — same net-level
  set, wider element type.

### CLI surface (`main.rs` ~3076)

`for &(l, k) in &u.blockers` → `for b in &u.blockers` with
`blk.entry((b.layer, b.kind))` — the `unrouted_blockers
l{layer}{Kind}={n}` line is **byte-identical**; reference JSONs
and `check_drt_ours.sh` parsing are untouched.

## 3. Phase B — the extension union

Extension site (~8258–8302), inside `if hard`, after
`unrouted = failed.into_iter()...` (~8226):

```rust
if !attach_ext_done && displacer {
    let mut ext: BTreeSet<usize> = BTreeSet::new();
    // (a) attach-refused pins' census blocker sets — unchanged
    for (pin, rec) in &attach_census.pins {
        if rec.iter == it && rec.hard
            && matches!(rec.outcome, AttachPinOutcome::Refused(_))
            && let Some(bs) = attach_census.blockers.get(pin)
        {
            ext.extend(bs.iter().filter_map(|&m| net_idx.get(&m).copied()));
        }
    }
    // (b) NEW: wave-death Net-kind owners on this hard iteration's
    //     unrouted nets — paired or not, the owner set is what
    //     re-queues.
    for u in &unrouted {
        for b in &u.blockers {
            if b.kind == 2 && let Some(owner) = b.owner {
                if let Some(&i) = net_idx.get(&owner.0) {
                    ext.insert(i);
                }
            }
        }
    }
    ext.retain(|&i| routes[i].is_some());
    if !ext.is_empty() { /* unchanged: latch, cap += 4, requeue */ }
}
```

Notes:

- `unrouted` is read **before** `unrouted.clear()` inside the
  `!ext.is_empty()` arm — ordering is free since `ext` is fully
  built first.
- `owner.0` is `NetId.0` (u32) — `net_idx: BTreeMap<u32,
  usize>` keys join-order indices exactly like the census path.
- `net_idx.get` returns `None` for nets outside `join.nets`
  (unguided io-only nets can own `Pin` marks but never `Net`
  marks — a `Net(m)` mark implies a committed route implies
  guided; the lookup is still total).
- `ext.retain(routes[i].is_some())` is belt-and-braces: a `Net`
  mark can only exist for a committed route, and `bad` nets are
  unmarked at iteration start — every kind-2 owner already
  satisfies it.
- **Why kind 2 only**: `Pin(m)`/`ObsPin(m)` marks are fixed
  premarks — the port/pin cannot move, so re-queueing the owner
  net cannot remove the wall (the `prov_pins` wire-side-only rule
  at ~8318 encodes the same asymmetry). `Obs` has `owner: None`.
  Kind-3 (`Pin`) blockers still classify their pins `NegWave` —
  the class count is honest; the fix simply cannot move those
  walls, and the post-fix recount measures the residual.
- **Unpaired nets contribute**: `u.blockers` is the net-level
  record regardless of probe pairing; every kind-2 entry on every
  hard-iter `UnroutedNet` joins `ext`. This is a superset of the
  per-pin paired evidence — correct for a set-union consumer.
- **Soft-iteration deaths contribute nothing**: `unrouted` holds
  only hard-iteration failures; soft-iteration wave deaths
  re-queue via `failed` anyway.

### Boundedness / determinism / gating

- One-shot: `attach_ext_done` latches on the first non-empty
  `ext`, covering both sources — no second window, `cap`
  arithmetic unchanged (`+ ATTACH_EXT_SOFT_ITERS + 1`).
- Deterministic: `unrouted` order is `failed` order (serial hard
  arm, `bad` order); `u.blockers` order is pin/arc order;
  `BTreeSet` union is order-free; `net_idx` lookups are total.
- `displacer` gate unchanged → `BothParties` never enters the
  block → byte-identical routes on default postures. (The gate
  is a scope decision, not a coverage claim — see §5's
  `BothParties` row: wave-death owners have no `prov` edge, so
  they are *not* already re-queued there.)
- `OccMode::Disabled`: kind-2 records cannot exist (foreign
  `Net`/`Pin` hits never block under `Disabled` —
  `hit_verdict`-equivalent early return in `edge_cost`), so the
  new loop is inert; `attach_offers`/`AttachCensus.blockers` are
  already empty there.
- `hard_probe` (`GRUS_DRT_HARD_PROBE`): measurement artifact,
  never a golden — the union may fire there too; documented.

## 4. Data flow after the change

```
wave-death postmortem (~4764)
  per pin: WaveBlocker{layer, kind, owner}  →  UnroutedNet.blockers
probe_unrouted (~505)
  pairing (len == #NoPath) → wave_evidence: Option<WaveBlocker>
  classification on .kind → unchanged class counts
route_nets hard iter (~8226)
  unrouted = failed.map(unrouted)
  ext = attach-census Refused blockers            (unchanged)
      ∪ { net_idx[owner] | u ∈ unrouted,
          b ∈ u.blockers, b.kind == 2,
          owner = b.owner }                        (new)
  retain committed → one-shot window → requeue
main.rs census print (~3076)
  (layer, kind) aggregates — byte-identical output
```

## 5. Alternatives weighed

| candidate | verdict |
|---|---|
| **Union wave-death `Net` owners into the one-shot extension** | ships — direct evidence, bounded, gated, precedent mechanism |
| res-hist demand pricing on contested arcs | rejected — `res_demand` is fed by *committed-route* collisions at commit time; wave-death hits happen inside `route_one_net` against an `occ` snapshot and produce no demand cells. Plumbing wave hits into `res_demand` is a new mechanism (new signal path, new pricing surface on every soft iteration), not a bounded fix; also only helps if the wall owners re-route, which is what the extension already does |
| rip-up prioritization (order `bad` so blocker owners route first/last) | rejected — `bad` order drives commit order in the parallel snapshot arm; reordering changes routes on every posture including `BothParties`, violating byte-identity without a comparably strong justification; also unbounded blast radius vs the one-shot window |
| second extension window for wave owners (`wave_ext_done`) | fallback only — if post-change measurement shows wave owners arriving *after* the attach window's hard iteration (i.e. new walls formed during the window), a second bounded window is the documented next step; not the default because it doubles the worst-case iteration budget for a population the first window may already cover |
| include kind-3 `Pin` owners | rejected — io-port metal cannot move; re-queueing the pin's net cannot remove the mark (the `prov_pins` directed wire→pin rule exists for exactly this reason). Measured share reported in §6 so the residual is named |
| fold wave-dead pins' offer-blk sets into `AttachCensus.blockers` | rejected for this ticket — the post-wave offer fold is skipped on `fail()`, so those sets don't exist in the census; threading the dropped `attach_offers` table through `NetOutcome::Failed` is a larger observational change, and `u.blockers` owners are the more direct evidence anyway |
| extend the union to `BothParties` postures | deferred, named — the attach-ext's BothParties-safety argument does **not** transfer: it rests on a `prov` collision edge between the refused net and the blocker, but a wave-dead net never commits so no `prov(F,B)` edge exists; a cleanly-routed blocker is immortal under `BothParties` exactly as under `Displacer`. picorv32 steered-default carries 1,477 `neg_wave` pins — real residual headroom — but flipping the shipped default's routes is a deliberate-change decision needing its own measurement cycle and spec cover, not a rider on this ticket |

## 6. Measured attribution (Phase A)

Scratch instrumentation (parallel `blocker_owners`, reverted)
+ probe join, s4+displacer legs. **Iteration basis**: blocker
records persist only from the hard iteration (`route_db.unrouted`
is written once, inside `if hard`); soft-iteration wave deaths
re-queue via `failed` and leave no record. "Per-iteration"
numbers below are therefore the terminal hard iteration's
postmortem plus the run's iteration count (`iterations=12` on
gcd s4 = the one-shot extension window fired: 8 + 3 soft + 1
hard).

### gcd s4 (`iterations=12` — extension fired)

- unrouted 28 nets / 45 failed pins; probe `neg_wave` = 33 pins
  (matches the pinned `test_unrouted_probe_gcd_s4` literals).
- **29/33 `neg_wave` pins paired** with kind-2 (`Net`) blocker
  evidence — every attributed `neg_wave` blocker is a committed
  route (`routed=true` for all owners). The other 4 `neg_wave`
  pins sit on unpaired nets (8 of 28 unrouted nets have
  `blockers.len() != #NoPath` — classified via the net-level
  set, which also holds kind-2 owners). Paired-kind census:
  `NegWave k2` = 29, `NegWaveObsFrontier k0` = 1, `GeomPocket
  k0` = 4 — the only non-`Net` wave evidence is `Obs`.
- **21 distinct kind-2 owner nets among the paired `neg_wave`
  pins; only 4 ∈ the attach-census owner universe** (39 owners /
  931 blocker-carrying pins) — ~81% of the wave walls are nets
  the current extension never re-queues.
- **Full extension input** (all kind-2 entries on all 28
  unrouted nets' records, paired or not, any cause): **24
  distinct owners / 32 entries**, 4 overlapping the attach
  universe — the unpaired + non-`neg_wave` records add 3 owners
  beyond the paired-`neg_wave` set.
- No kind-1/3 owners among `neg_wave` pins on this posture —
  the committed-vs-fixed split is 100% committed `Net` routes
  here (all `routed=true`).

### picorv32 s4 (`iterations=12` — extension fired, `route_ms`≈1.62 M)

- unrouted 1,091 nets / 2,726 failed pins (matches pinned
  literals); attach census: 26,834 blocker-carrying pins, 915
  distinct owner nets.
- **503 unrouted nets paired / 588 unpaired**; 1,059 `NoPath`
  pins ride unpaired nets' net-level evidence. The unpaired
  split reconciles exactly with the pinned class counts:
  `neg_wave` 1,499 = 749 paired + 750 unpaired;
  `geom_met3_bridge` 466 = 222 + 244; `geom_pocket` 73 = 22 +
  51; `neg_wave_unattributed` 14 = 14 + 0;
  `neg_wave_obs_frontier` 84 = 84 + 0 (every obs-frontier pin
  paired).
- Paired (cause × kind): `NegWave` k2=**743**, k3=6;
  `NegWaveObsFrontier` k0=71, k1=13; `GeomMet3Bridge` k0=183,
  k2=39; `GeomPocket` k0=17, k1=1, k2=4.
- **Committed-vs-soft split**: of the 749 paired `neg_wave`
  pins, 743 (99.2%) name kind-2 committed `Net` routes, 6 (0.8%)
  kind-3 io-port `Pin` premarks — and **every** owner resolves
  `routed=true` (all committed routes; the fixed-premark classes
  contribute only the 6 `Pin` pins). The actionable population
  is ~99% committed-route walls.
- **524 distinct kind-2 owner nets** wall the paired `neg_wave`
  pins (530 incl. the 6 `Pin` owners); **only 174 ∈ the
  attach-census owner universe** — ~67% (350 nets) are walls the
  current extension never re-queues. Top owners wall 4–14 pins
  each (`_01632_` 14, `_01589_` 10, `_02705_`/`_01570_`/
  `_02657_` 7–8 …) — a heavy-hitter distribution, not a
  long tail of one-off walls.
- **Full extension input** (all kind-2 entries on all 1,091
  unrouted nets' records, paired or not, any cause): **953
  distinct owners / 1,417 entries** — nearly double the
  paired-`neg_wave` set, because geom-class and unpaired records
  contribute kind-2 owners too. Only **246 overlap the
  attach-census owner universe** → the union adds ~700 nets the
  current extension never re-queues. Record-kind census across
  all entries: k0=442, k1=27, k2=1,417, k3=10 (1,896 total).
- **Boundedness check**: 953 committed-route owners is ~1/6 of
  the routed population — a wide window, though still one-shot
  and `BTreeSet`-canonical. If the union regresses unrouted nets,
  the documented fallback ladder is (a) restrict wave owners to
  records of *paired* nets (`u.blockers.len() == #NoPath` —
  computable in `route_prepared` from `u.failed`, no probe
  dependency), cutting input toward the ~524-owner paired set;
  (b) frequency-threshold the owners (the top-40 table shows a
  heavy-hitter tail — single-record walls are the long tail);
  (c) drop the union. Decide from Step-6 evidence.

## 7. Invariants the design must preserve

- `route_digest` / DEF xxh3 move **only** where the extension
  legitimately fires (s4 postures); default postures
  byte-identical.
- `unrouted_blockers` CLI line and `unrouted_blockers` JSON field
  byte-identical (aggregate `(layer, kind)` only).
- Probe pairing rule and all `RootCause` class counts preserved —
  re-pinned only where the route legitimately moved.
- `AttachCensus` semantics untouched — the extension reads
  `blockers` exactly as before; wave owners come from `RouteDb`,
  not the census.
- Determinism: `WaveBlocker` records are per-attempt
  deterministic (serial hard arm, `adj` order, first-hit `find`
  order); extension union is `BTreeSet`-canonical.
- Memory proxies (`unrouted_bytes`, `net_outcome_bytes`) updated
  for the wider element — `~` estimates, honest comments.
