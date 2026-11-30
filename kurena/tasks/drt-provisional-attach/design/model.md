# model — candidate lifecycle inside `try_pin_paint`

**Status: landed** in `39e4065` — this file documents the
as-built mechanism (the sections below were written against the
pre-change tree; line numbers are design-time and have drifted).
The post-review revision adds only the observational
`AttachStats` census — specified in `stats.md`; nothing in the
mechanism described here changes.

All changes in `crates/grus-eda-core/src/drt/maze.rs` unless noted.
Design-time line numbers (`try_pin_paint` L3695–3854, `'outer`
loop L3459–3510, `route_one_net` L3042–3614).

## 1. Signature plumbing

`route_one_net` already carries everything (`hist: u32`,
`hard: bool`, `mode: OccMode`, `res_hist: &ResHist`, L3042–3056);
both call sites (`route_nets` hard arm L5017, soft arm L5080) and
`probe_net` (`probe.rs` L428) already pass them. Only
`try_pin_paint` gains parameters:

```rust
fn try_pin_paint(
    db: &DesignDb,
    tech: &TechDb,
    tracks: &[LayerTracks],
    g: &NetGraph,
    topo: &NetTopo,
    vias: &ViaTable,
    occ: &Occupancy,
    mask: &HullMask,
    run: &NetRun,
    debug: bool,
    pi: usize,
    hist: u32,          // new — the net's re-queue counter
    hard: bool,         // new
    mode: OccMode,      // new
    res_hist: &ResHist, // new
    hlines: &mut PaintLines,
    vlines: &mut PaintLines,
    vplaced: &mut BTreeMap<(u8, i32, i32), PaintSrc>,
    tried_proj: &mut BTreeSet<(usize, u32)>,
    tried_arc: &mut BTreeSet<usize>,
) -> Option<AttachElem>
```

`#[allow(clippy::too_many_arguments)]` is already on the fn.
`AttachElem`, `PaintSrc`, `ClosureResult`, the `'outer` loop, the
`Reject` arm's tried-set inserts, `remove_paint`, `attach_probes`,
and the `stub_blocked → Failed` path are **unchanged**.

## 2. Candidate struct and gather order

```rust
/// One pooled attach candidate: `elem` is the identity the
/// `Reject` arm and `attach_probes` already understand; `foreign`
/// is `k_foreign` (0 = clean); `score` the §3.2 formula; `seq` the
/// gather counter — assigned Proj-loop-first then Access-loop, so
/// it folds the spec's `Proj-before-Access` + `original order` tail
/// keys into one monotone value.
struct AttachCand {
    elem: AttachElem,
    foreign: u32,
    score: u32,
    seq: u32,
    class: u8, // 0 = Proj, 1 = Access — kept explicit for the sort key
}
```

Gather replaces the two early-return loops. Per pin, in today's
enumeration order (`topo.projected[pi]` gate → `pin_shapes ×
topo.attach[pi]` with `si` outer, `v` inner → `topo.access[pi]`
with `ai` order), each candidate passes:

**Proj** (`(si, v)`, `lid`/`r` from `pin_shapes`):

1. skip `g.nodes[v].layer != lid || !run.in_tree[v] ||
   tried_proj.contains(&(si, v))` — unchanged;
2. `(x, y) = node_xy(g, tracks, v)`, `(cx, cy) =
   (x.clamp(r.xl, r.xh), y.clamp(r.yl, r.yh))` — unchanged;
3. **adjacency** `x == cx || y == cy` — checked *before* the scan:
   `scan_stub` provably emits nothing for a non-adjacent node
   (both `nx == x`/`ny == y` arms fail), so today's fall-through
   `continue` is reproduced exactly, cheaper. No consume either
   way;
4. `scan_stub(g, tracks, occ, &topo.cover, v, lid.0, cx, cy,
   &mut hits)` — unchanged scan;
5. **classify** hits (§3) — `Immovable` → `tried_proj.insert(
   (si, v))`, skip; `Foreign(k)` → pool iff `prov_enabled`, else
   skip; `Clean` → pool;
6. **geometry admissibility**: degenerate (`x == cx && y == cy`,
   zero-length stub — `scan_stub` emitted nothing, always
   `Clean`) pools directly; otherwise require
   `mask.seg_allowed(&topo.cover, lid.0, x, y, cx, cy)` — failure
   skips with **no** consume, matching today's `continue`.
   Ordering note: the occupancy classification runs *before* the
   `seg_allowed` check, preserving today's precedence — an
   immovable-refused candidate consumes its try even when its stub
   would also fail the mask.

**Access** (`ai`, `av = &topo.access[pi][ai]`):

1. skip `!run.in_tree[av.b] || tried_arc.contains(&ai)` —
   unchanged;
2. `pair.default == None` → skip, no consume — unchanged;
3. scans unchanged: `occ.scan_rect` + `exempt_obs` per
   `DrcLayer::Routing` rect of the default via candidate, then
   `scan_stub(av.b, av.lower + 1, av.x, av.y)` — all hits land in
   one `Vec<Hit>`;
4. **classify** — `Immovable` → `tried_arc.insert(ai)` (**new**,
   spec §3.2) + the existing `debug` eprintln, skip; `Foreign(k)`
   → pool iff `prov_enabled`; `Clean` → pool.

`seq` increments per *pooled* candidate in gather order; `class`
is 0 for Proj, 1 for Access.

## 3. Hit classification

```rust
/// The attach-stage verdict — `hit_verdict`'s three-way split
/// specialized for extraction: `Obs`/foreign `ObsPin` are
/// immovable; foreign `Net`/`Pin` are negotiable *only* under the
/// soft-enabled gate; everything else is clean. Own-net marks of
/// every kind are free, matching `fill_blocked`.
enum AttachVerdict {
    Immovable,
    Foreign(u32), // k_foreign — distinct foreign Net|Pin nets
    Clean,
}
```

```rust
fn attach_verdict(hits: &[Hit], own: u32) -> AttachVerdict {
    for h in hits {
        match h.iv.who {
            Occupant::Obs(_) => return AttachVerdict::Immovable,
            Occupant::ObsPin(m) if m != own => {
                return AttachVerdict::Immovable;
            }
            _ => {}
        }
    }
    let mut foreign: Vec<u32> = Vec::new();
    for h in hits {
        let m = match h.iv.who {
            Occupant::Net(m) | Occupant::Pin(m) if m != own => m,
            _ => continue,
        };
        if !foreign.contains(&m) {
            foreign.push(m);
        }
    }
    if foreign.is_empty() {
        AttachVerdict::Clean
    } else {
        AttachVerdict::Foreign(foreign.len() as u32)
    }
}
```

Mirrors `fill_blocked`/`hit_verdict` exactly: `Obs` always blocks
(own cell included — `exempt_obs` already removed own-cover `Obs`
inside the scans), `ObsPin(own)` free, `Net`/`Pin` pooled into one
distinct-net set (`hit_verdict`'s `foreign` vec, L1192–1205).
`hit_verdict` itself is **not** reused — its `Disabled → Some(0)`
and `hard → None`-on-foreign arms encode wave semantics attach
must not inherit.

`prov_enabled = !hard && mode == OccMode::Enabled` — computed
once per call.

## 4. Scoring

Per pooled candidate, after classification:

```rust
let res_active =
    !hard && mode == OccMode::Enabled && res_hist.pricing();
// identical gate expression to edge_cost (L1241)

let occ_term =
    (OCC_PENALTY + hist * HIST_STEP) * foreign as u32; // foreign = 0 → 0
let res_term = if res_active {
    // cells over the candidate's committed rects, deduped:
    //   Proj:   stub_committed_rect(g, tracks, occ, v, lid.0, cx, cy)
    //   Access: each Routing via rect (abs) + stub_committed_rect(
    //           g, tracks, occ, av.b, av.lower + 1, av.x, av.y)
    // keys.sort_unstable(); keys.dedup();
    // res_hist.step.saturating_mul(
    //     keys.iter().fold(0u32, |a, k| a.saturating_add(res_hist.get(k))))
} else { 0 };
let score = occ_term.saturating_add(res_term);
```

- `hist` is the net's re-queue counter (`route_one_net` param) —
  `hist_net` in the spec formula.
- `RES_HIST_STEP` in the spec formula is `res_hist.step` in code —
  the configured step (`RES_HIST_STEP = 4` is the K2 pick;
  `RES_HIST_STEP_DEFAULT = 0` ships off, making `pricing()` false
  and `res_term` structurally 0 by default).
- `shape_cells` uses `stub_committed_rect` (L1402 — the `± w/2`
  endcapped rect `commit_route` rasterizes) and the placed via
  rects, never the un-endcapped `exempt_obs` `paint` — same rule
  as `edge_cost`'s `span_rect`/via arms (L1277–1322) and
  `ResHist::cells`' doc (L865–873).
- Clean candidates score `0 + res_term`; provisional candidates
  score `occ_term + res_term` — a clean candidate spanning
  history-priced buckets can outscore a provisional one
  numerically, which is exactly why the `k_foreign > 0` flag, not
  the score, carries the clean-first guarantee.

## 5. Ordering, selection, paint

```rust
cands.sort_by_key(|c| (c.foreign > 0, c.score, c.class, c.seq));
let Some(w) = cands.first() else { return None; };
// paint `w` — today's Proj/Access paint blocks verbatim, now
// infallible (gather already enforced adjacency + seg_allowed +
// occupancy class):
match w.elem {
    AttachElem::Proj(si, v) => { /* vlines/hlines ProjStub push */ }
    AttachElem::Access(ai) => { /* vplaced + stub interval push */ }
    AttachElem::Strict => unreachable!(),
}
Some(w.elem)
```

- `(k_foreign > 0)` is `false` for clean → sorts first
  regardless of score.
- `class` (Proj=0 < Access=1) wins score ties — preserves today's
  Proj preference.
- `seq` is the within-class enumeration order — `si`-outer/`v`-
  inner for Proj, `ai` order for Access — today's "original
  order".
- With `res_hist` at its shipped default (`step = 0` →
  `pricing()` false) every score is 0 or `8·k_foreign`-shaped and
  clean candidates all tie at 0 → the order degenerates to
  exactly today's first-legal-Proj-else-Access pick. The only
  behavioral delta under defaults is provisional candidates
  surfacing after cleans exhaust.

The paint blocks move verbatim from today's early-return arms —
same `hlines`/`vlines`/`vplaced` mutations, same `PaintSrc`
tags. `pin_shapes(db, tech, pin)` is fetched once per call and
reused for both gather and the Proj paint re-derivation of
`(cx, cy)`.

## 6. `None` semantics — `stub_blocked`

`None` now means "no candidate cleared even provisionally" —
every admissible candidate was either immovably refused (and
consumed), geometrically inadmissible, already tried-and-
`Reject`ed, or foreign-blocked under a closed gate. The
`stub_blocked → Failed(Unattachable)` path (L3516–3534) is
unchanged; `stub_outside_cover`/probe classification are
unaffected because a pin that provisional-attached then
`Reject`-exhausted still lands `stub_blocked` exactly as a
clean-exhausted pin does today.

## 7. Tried-set discipline — refusal → consume table

| refusal | `tried_proj`/`tried_arc` |
|---|---|
| `Obs(_)` or foreign `ObsPin` hit | **insert** (Access: new) |
| foreign `Net`/`Pin` hit, gate open | none — candidate pools provisionally |
| foreign `Net`/`Pin` hit, gate closed (`hard`/`Disabled`) | none — candidate inadmissible, skipped |
| non-adjacent Proj node / `pair.default == None` / `seg_allowed` fail / layer-`!in_tree`-`tried` filters | none — never a candidate |
| `ClosureResult::Reject` on painted elem | insert via existing `AttachElem` arm (L3497–3508) |

Output-equivalence note: whether a permanently-blocked candidate
consumes its try cannot change *which* candidate paints —
occupancy is immutable across `'outer` iterations (paints live in
`hlines`/`vlines`/`vplaced`, not `occ`), so a foreign-blocked
candidate can never become paintable within the call. The
consume/no-consume choice for foreign hits is therefore
output-neutral; the spec's uniform "foreign-hit evaluation alone
consumes none" is adopted for all modes.

## 8. Byte-identity argument (`Disabled` + hard)

Under `hard = true` or `mode = Disabled`: `prov_enabled = false`
→ every `Foreign(k)` verdict is inadmissible → the pool holds
only `Clean` candidates, all with `score = 0` (`res_active`
requires `!hard && Enabled`). The sort degenerates to
`(false, 0, class, seq)` = all Proj candidates in enumeration
order followed by all Access candidates in `ai` order — the
first element is exactly today's first paintable candidate.
Tries, paints, `elem`, probes, and `RouteDb` are identical;
tried-set *contents* may differ (immovable consumption timing,
foreign non-consumption) but are internal to the call and cannot
reach `RouteDb`. `GCD_OCC_OFF_DIGEST` (`OccMode::Disabled` on
gcd) and the hard iteration's routed output are the pins.

## 9. Safety invariant argument

For a provisional attach to reach emit it must (a) be painted in
a `!hard && Enabled` iteration, (b) survive `close_self_spacing`
to `ClosureResult::Done`, (c) commit via the soft arm's
`probe_collisions` (gated `cfg.occ == OccMode::Enabled`, L5123 —
the same predicate as `prov_enabled`), and (d) record **zero**
collisions.

(d) is impossible: the candidate's eval-time foreign `Net`/`Pin`
hits were scanned against the iteration-start `occ` snapshot;
commit-time `occ` = snapshot + earlier same-iteration commits
(marks are only ever *added* during the commit phase — rip-up
`unmark` runs at iteration end, L5212–5218). The foreign marks
that made the candidate provisional are therefore still present
when `attach_probes`' `EdgeProbe::Stub`/`ViaFp` arms replay the
identical scans, and `record_hits` (L1505) emits `prov` for
`Net(m)` / `prov_pins` for `Pin(m)`, `m != own`. Scan parity is
already pinned by `drt-attach-probes`: `scan_stub` ≡
`EdgeProbe::Stub` (`exempt_obs` identical, and `exempt_obs` only
removes `Obs` hits `record_hits` ignores anyway); the Access
via-rect eval scan ≡ `ViaFp` replay modulo the same `Obs`-only
difference; `stub_committed_rect`/`span_rect` endcap parity is
the `ResHist::cells` contract.

≥1 `Collision` ⇒ `prov` re-queues both parties, `prov_pins`
re-queues the attaching wire net (L5194–5207) ⇒ the attaching net
re-enters `bad`, is ripped up, and re-routes — it cannot emit
with the provisional attach unresolved. If negotiation never
clears the corridor, `MAX_ITERS` ends in the hard iteration where
`prov_enabled = false` and the foreign marks block the candidate
outright → `Unattachable`/`NoPath` named. The invariant also
guarantees `res_hist.apply` sees the attach demand through the
same `record_hits → demand(h)` path as wave collisions (§4
interaction: both feed one `ResHist`).

## 10. Edge cases and interactions

- **Fill-level blockage (named, per spec)**: a pin whose only
  candidates are `Obs`-clean but whose `close_self_spacing`
  notch fill is foreign-blocked still dies `Unattachable` via
  `Reject` exhaustion — `fill_admitted`/`try_fill` keep
  `fill_blocked`'s unconditional verdict; provisional attach does
  not cover fills. No code change; the class stays named in
  `docs/results.md` if it appears.
- **`stub_blocked` duplicate pushes**: a `stub_blocked` pin is
  re-evaluated every `'outer` pass (`connected && elem.is_none()`)
  and can push twice into the vec — pre-existing, dedup'd
  downstream by `stub_outside_cover`'s `BTreeSet`; unchanged.
- **Probe occupancy**: `probe_unrouted` builds
  `premark_marks(.., io_pin_marks = false)` — no `Net`, no `Pin`
  marks — so `attach_verdict` can only return `Clean`/`Immovable`
  there; `k_foreign` is always 0, scores are 0
  (`ResHist::default()`), ordering degenerates to today's, and
  probe `route_one_net` output is byte-identical. Class-count
  movement in the re-measurement comes solely from the changed
  real-route unrouted input set.
- **`AttachElem::Strict`**: returned before pooling, unchanged —
  strict in-tree attach commits no paint and emits no attach
  probes.
- **`topo.projected[pi] == false`**: Proj gather skipped entirely
  (today's gate), Access gather still runs — pins reached only
  through access landings behave as today plus pooling.
- **Provisional `Access` via plate**: `k_foreign` pools hits
  across *all* routing-layer rects of the default via candidate
  plus the upper stub — one candidate, one foreign count, matching
  "the candidate's foreign hits".
- **Same-iteration commits**: a candidate clean at eval can still
  collide at commit against an earlier same-iteration commit —
  that is the ordinary wave provisional-collision path
  (`prov_collisions` counts it), not a provisional-attach event;
  no special handling.
- **Cost**: gather evaluates *every* admissible candidate per
  `try_pin_paint` call (vs today's early return) — bounded by
  attach-set sizes (~tens of scans per pin per `'outer` pass,
  once per pin plus once per `Reject`), negligible next to the
  wave search; `route_ms` and hard-iteration wall time are
  acceptance metrics and will confirm.

## 11. What does not change

- `route_one_net` signature and both `route_nets` call sites.
- `NetTopo`/`NetAdj`/`access_vias`/`project_attach` — topo stage
  untouched (`neg_attach_port` out of scope).
- `close_self_spacing`, `try_fill`, `fill_admitted`, `fill_blocked`
  — fills stay unconditional.
- `attach_probes`, `probe_collisions`, `record_hits`, the commit
  loop, the re-queue block — the entire probe/commit machinery is
  reused as landed by `drt-attach-probes`.
- `hit_verdict`, `edge_cost`, `ResHist` — wave side untouched;
  attach scoring *reads* `res_hist` through the same
  `cells`/`get`/`pricing`/`step` surface `edge_cost` uses.
