# E6 — Negotiated congestion in detailed routing (design proposal)

**Status: proposal, not implemented.** This document designs the
negotiation-side fix for the unrouted residue measured by
`drt-unrouted-analysis` (v0.16.1) and the DRT scale baselines
(`docs/results.md` 2026-11-28/29). It changes no behavior by itself;
implementation lands as kurena tickets against this spec.

The current mechanism is documented in `docs/e6-drt.md` §7; this
document only describes the delta.

## 1. Problem

Two measured facts motivate the design:

1. **Negotiation, not geometry, dominates the unrouted residue.**
   The probe decomposition (`drt::probe`) classifies every unrouted
   pin: gcd 80 nets / 93 pins = 96 % negotiation; picorv32 1,731
   nets / 3,083 pins = 83 % negotiation (`neg_attach_stub` 1,230,
   `neg_wave` 1,206; `geom_met3_bridge` 466 is the largest geometric
   class). The negotiation classes are `neg_attach_stub`,
   `neg_attach_port`, `neg_wave`, `neg_wave_obs_frontier`,
   `neg_wave_unattributed` — pins that route once foreign `Net`/`Pin`
   marks are absent.

2. **Rip-up negotiation reaches a literal fixed point at scale.**
   `iter_stats.prov_collisions` (deduped provisional `Collision`s)
   plateaus bit-identical across soft iterations on every design
   dense enough to congest:

   | design | iter_prov tail | unrouted |
   |---|---|---|
   | gcd | → 0 (converges) | 80 nets |
   | picorv32 | 2,238 → 1,099 (converging) | 1,731 nets |
   | aes | 680,430 ×5 identical | 3,267/9,039 guided |
   | ibex | 621,771 ×4 identical | 3,694/12,129 guided |
   | jpeg | 968,786 ×3 identical | 13,493/46,568 guided |

   `iter_progress` shows the same freeze — jpeg's bad set goes
   `46,568 → 42,053 → … → 41,342 → 41,342`, ~89 % of all nets
   collision-involved through every soft iteration, then mass-fails
   in hard mode.

### 1.1 Why the plateau is structural

The soft-iteration cost of a foreign hit is
`(OCC_PENALTY + hist[i]·HIST_STEP) · k` where `hist[i]` is the
**searching net's** re-queue counter and `k` the distinct foreign
nets on the edge (`hit_verdict`, `docs/e6-drt.md` §7 cost table).
Escalation is per-net, never per-resource: a track segment contested
by fifty nets costs a traversing net exactly what a segment
contested by two costs, and — the plateau mechanism — when ~89 % of
nets sit in `bad` together, every `hist[i]` increments in lockstep
each iteration, so *relative* prices never change, searches replay
identically, and the same collisions reproduce forever. There is no
Pathfinder-style signal that says "this resource is over-demanded";
only "this net keeps losing".

### 1.2 The second gap: attach has no soft pass at all

`neg_attach_stub` (the largest single class on both measured
designs) is not a wave failure — it is `try_pin_paint` refusing
every attach candidate whose access stub or via footprint touches
*any* foreign mark. The comment at the call site is explicit:
"unlike `edge_cost`, emit never gets a soft pass". A corridor
sealed by one foreign net is as final as one sealed by OBS, even
though rip-up could free it next iteration. There is no provisional
attach, no collision record, no re-queue — the pin simply dies
`Unattachable`.

### 1.3 A latent coverage gap this design must close first

Committed metal that is **not a graph edge escapes the
provisional-collision scan entirely**. `probe_collisions` replays
`EdgeProbe`s built from `run.used_edges` — tree wires, via edges,
relaxed vias. The attach/closure paints (`PaintSrc::ProjStub`,
`PaintSrc::Access`, and the `close_self_spacing` fills) merge into
`NetRoute.wires`/`fills` and commit as `Net(own)` marks, but emit
no probes. In soft iterations `try_pin_paint`'s hard check scans
the *iteration-start snapshot*, so two nets can paint the same
attach corridor against the same stale occupancy, both commit, and
the overlap is never recorded — a silent emit-time spacing
violation. This is a live correctness gap independent of the
negotiation work (consistent with the nonzero self-DRC findings on
the aes/ibex/jpeg baselines) and mechanism B below cannot land
without closing it.

## 2. Mechanism A — per-resource history cost

Pathfinder-style negotiated congestion: congestion price lives on
the **resource**, accumulates every iteration the resource stays
contested, and is read by every searching edge that touches it.

### 2.1 Resource identity

The contested resource is already named by the collision record.
`Collision { a, b, layer, line, lo, hi }` identifies a same-line
interval overlap; `prov`/`prov_pins` dedupe on it. At search time
the same geometry is visible on every `Hit` (`layer`, `x_axis`,
`line`, `lo`, `hi` — the overlap of candidate edge and mark along
the line). The history key is therefore

```
ResKey { layer: u8, x_axis: bool, line: i32, lo: i32, hi: i32 }
```

`x_axis` is included even though `Collision` drops it: `lines_x`
and `lines_y` on one layer share the `(line, lo, hi)` coordinate
space, so the bare `Collision` tuple can alias two distinct
resources. `record_hits`/`probe_collisions` see `Hit.x_axis`, so
the demand side can key correctly without changing the public
`Collision` shape.

`lo`/`hi` are the raw overlap extents. Two nets marking the same
physical stretch with different wire extents produce different
keys — history fragments rather than merges. That is acceptable
for v1 (the signal is statistical, not accounting); if measurement
shows fragmentation, quantize `lo`/`hi` to a per-layer quantum
(named constant, candidate: the layer's minimum track pitch) —
recorded as tuning knob K1 in §6.

### 2.2 The store

```rust
struct ResHist {
    // read-only & shared during parallel search, like &Occupancy;
    // mutated only in the serial commit/update phase
    map: HashMap<ResKey, u32>,   // or BTreeMap — measure
}
```

- **Update rule**: at the end of each *soft* iteration, collect the
  set of `ResKey`s appearing in that iteration's provisional
  collisions — net×net (`prov`) and directed wire→pin
  (`prov_pins`) alike; pin resources are immovable but pricing them
  still pushes *wires* off port corridors, which is the movable
  side. Each distinct key increments by 1. Failed nets contribute
  nothing (their desired resources are unobservable — recorded
  limitation).
- **Read rule**: `hit_verdict` adds, per foreign `Net`/`Pin` hit,
  `RES_HIST_STEP · res_hist.get(key).unwrap_or(0)` to the edge's
  extra cost. Hits against `Obs`/`ObsPin` never reach the lookup
  (they block first), and `OccMode::Disabled` early-returns before
  any foreign scan, so the lookup rides exactly the existing
  foreign-hit path — overhead proportional to hits already found.
- **Saturation**: `hist` values cap at `RES_HIST_CAP` (initial
  1<<20) so `RES_HIST_STEP · hist` cannot overflow `u32` cost.
- **Hard iteration**: foreign hits block regardless of price, so
  `res_hist` is neither read nor updated there (it is the last
  iteration anyway).

### 2.3 Cost formula

```
extra(edge) = (OCC_PENALTY + hist_net·HIST_STEP) · k_foreign
            + RES_HIST_STEP · Σ_{foreign hits h} res_hist[key(h)]
```

`k_foreign` and the per-net term are unchanged — per-net history is
retained (it still breaks two-net ping-pong and stays the fairness
signal for persistent losers); resource history is additive. Initial
`RES_HIST_STEP = HIST_STEP = 8`; sweep {4, 8, 16, 32} on gcd +
picorv32 (K2).

### 2.4 Determinism and memory

- The demand set is built during the serial commit phase from
  `BTreeSet<Collision>`s — sorted iteration, deterministic
  increments. Searches in iteration *k* read the map frozen after
  iteration *k−1*, identical in spirit to the iteration-start
  occupancy snapshot: parallel-safe (`&HashMap` is `Sync`),
  thread-count-independent.
- Memory is O(distinct contested resources) ≈ O(|prov|) — the
  jpeg-scale worst case is ~1 M keys × ~40 B ≈ 40 MB, small next to
  the 1–2 GB route budgets.
- `route_digest` will move (prices change routes); goldens
  regenerate through the committed scripts per AGENTS.md §2.

### 2.5 Expected dynamics and risks

- Contested segments get strictly more expensive every iteration
  they appear in `prov`, so nets with any alternative migrate off;
  claimants per resource fall toward one, `prov` shrinks, `bad`
  shrinks — the fixed point becomes escapable by construction.
- **No present-factor**: Pathfinder decays present congestion each
  iteration; here history only grows. A resource contested early
  but resolved keeps its price forever, which can over-detour
  later unrelated nets and lengthen routes. Accepted for v1
  (Pathfinder itself runs history-dominated); a decay or
  present-cost term is recorded future work, not this ticket.
- **Uniform-price symmetry**: resource history prices a segment
  identically for every claimant, so it cannot by itself decide
  *which* net stays — it only makes staying expensive enough that
  the net with the cheapest alternative leaves. Ties where two
  nets have identical alternatives can still oscillate; per-net
  `hist` remains the tie-breaker.

## 3. Mechanism B — provisional attach

Gives the attach stage the same soft/hard contract the wave
already has: foreign `Net`/`Pin` marks are a *price*, `Obs`/
`ObsPin` remain hard blocks.

### 3.1 Probe coverage first (prerequisite)

Extend probe extraction so every committed non-edge paint emits
`EdgeProbe`s: attach elements (`ProjStub` legs, `Access` via
footprints + stubs — the geometry `try_pin_paint` already computes
for its hard check maps onto `EdgeProbe::Stub`/`ViaFp`), and the
`close_self_spacing`/min-area `fills`. Without this, provisional
attaches commit silently and mechanism B emits real violations —
and today's soft-mode attach overlaps (the §1.3 gap) stay invisible.
This is a correctness fix on its own and lands first, independently
verifiable: after it, `prov_collisions` counts include attach/closure
hits and `RouteDb.collisions`/self-DRC findings should drop or stay
flat while `iter_stats` accounts for the newly visible demand.

### 3.2 The provisional rule

`try_pin_paint` gains the iteration's `hard`/`mode` context (today
it hard-blocks unconditionally — signature change through
`route_one_net`, which already carries both). In **soft**
iterations:

- A candidate refused *only* by foreign `Net`/`Pin` hits becomes
  **provisionally attachable**: paint it, emit its probes, mark the
  pin connected.
- Candidates refused by `Obs`/`ObsPin` are still skipped — immovable
  blockage is not negotiable.
- When several candidates are provisionally attachable, pick the
  one minimizing `Σ res_hist[key]` over its foreign hits (mechanism
  A's store, read-only); ties and the empty-history case fall back
  to current first-untried order — deterministic either way.
- `stub_blocked` now means "no candidate cleared even provisionally"
  (all `Obs`/`ObsPin`-refused or empty) — `Unattachable` keeps its
  meaning; foreign-seal deaths move to the negotiation classes by
  construction.

In the **hard** iteration nothing changes: foreign marks block,
provisional attach does not exist, unresolved pins fail named.

### 3.3 The safety invariant

Every provisional attach must record ≥1 provisional `Collision`
against live occupancy at commit — the same `probe_collisions`
path as edge probes. `prov` then places **both** parties in `bad`
(net×net canonical order), so the foreign net rips up next
iteration and the corridor is genuinely re-contested under
`res_hist` pressure. A provisional attach can therefore never
survive to emit unresolved: either negotiation clears it, or the
hard iteration blocks it and the pin lands in the unrouted report.
This invariant is also what makes §3.1 mandatory, not optional.

### 3.4 Interplay with `close_self_spacing`

Attach paints already participate in the self-spacing closure
(they are in `hlines`/`vlines`/`vplaced`), so provisional attaches
get notch/void handling for free. A closure `Reject` targeting a
provisional attach's `PaintSrc` removes it and re-tries the pin —
the existing `elem`/`tried_*` machinery applies unchanged; the pin
simply has one fewer candidate.

## 4. Interaction and sequencing

- **A before B.** Mechanism A is self-contained (store + cost term
  + iteration-end update) and immediately attacks the measured
  plateau. B's candidate scoring wants `res_hist`, and B's probe
  extension is independently valuable — but B's negotiation benefit
  is largest once contested corridors actually get expensive.
- Both feed the same `ResHist`: attach-provisional collisions and
  wave collisions are the same demand signal on the same resources.
- `neg_attach_port` (topo-stage refusal by a foreign io-port `Pin`
  band, 0 pins on both measured designs) is **out of scope** — it
  would need `project_attach`-time negotiation, a third site.
  `geom_*` classes are geometry and untouched by this design.

## 5. Verification plan

Per AGENTS.md §2 — reference comparison and honest measurement:

1. **Unit/integration**: existing `tests/drt.rs` legs on gcd and
   picorv32. Expected moves, recorded not assumed: `unrouted` nets
   and per-pin `RootCause` decomposition shift from
   `neg_wave`/`neg_attach_stub` toward geometric/residual; pinned
   digests and goldens regenerate via `generate_drt_ours.sh` /
   `check_drt_ours.sh`; `OccMode::Disabled` path must stay
   byte-identical (no foreign checks ⇒ no history reads).
2. **Plateau metric**: `iter_stats.prov_collisions` per iteration —
   the acceptance signal is a *descending* tail where aes/ibex/jpeg
   currently print identical values.
3. **Scale baselines**: rerun the committed invocation on aes
   (~22 min) and ibex (~63 min); jpeg (~30 h) optional — its
   plateau is already documented. Record `route_ms`, peak RSS,
   unrouted census, self-DRC findings in `docs/results.md`.
4. **Probe re-run**: `drt::probe` on picorv32 before/after — the
   negotiation share should fall; any *new* residual classes are
   named, not smoothed.

## 6. Constants and knobs

| name | initial | meaning |
|---|---|---|
| `RES_HIST_STEP` | 8 (= `HIST_STEP`) | cost added per unit of resource history per foreign hit |
| `RES_HIST_CAP` | 1<<20 | saturation bound on stored history |
| K1 `RES_HIST_QUANTUM` | none (exact `lo`/`hi`) | optional quantization of overlap extents |
| K2 step sweep | {4, 8, 16, 32} | pick on gcd + picorv32 unrouted/route_ms |

## 7. Open questions

- Does per-resource history need a present-cost analog
  (`pres_fac · current_occupants`) to avoid over-detour on
  resolved-early resources? Defer until K2 sweep shows the shape.
- Should `res_hist` also price `Pin(foreign)` (io-port) hits in the
  wave? Spec says yes (uniform rule); measure whether it moves
  `neg_attach_port`-adjacent pins or just adds noise.
- Attach candidate ordering beyond res_hist score — e.g.
  prefer candidates whose foreign owner is itself in `bad`
  (already re-queued, cheaper to displace)? Recorded, not
  designed.
- `Collision`'s missing `x_axis` aliases two resources on one
  layer in the *report*; harmless for counts, noted for anyone
  keying off `RouteDb.collisions` later.
