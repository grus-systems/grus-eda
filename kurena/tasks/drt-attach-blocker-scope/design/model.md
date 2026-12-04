# drt-attach-blocker-scope — Model

Line numbers are this HEAD's `crates/grus-eda-core/src/drt/maze.rs`
unless noted.

## 1. Offer-table anatomy

`attach_offers` (~4574) builds once per `route_one_net` attempt
under `wave_steer && mode == OccMode::Enabled`:

```rust
let attach_offers: Option<(Vec<Vec<AttachOffer>>, Vec<AttachBlockers>)>
```

- `offers[pi][k]` ↔ `topo.attach[pi][k]` — one `AttachOffer
  { price, cls }` per attach node.
- `blk[pi]` — **one `AttachBlockers { net, pin }` per pin**,
  accumulated across *all* of that pin's nodes: the build loop
  creates `let mut b = AttachBlockers::default()` per pin row
  (~4584) and passes `&mut b` into every `attach_offer` call for
  that row (~4606), pushing it once at row end (~4610).

`attach_offer` (~5395) evaluates a single node `v` for pin `pi`:

- `strict.contains(&v)` → early `OFFER_CLEAN`/price 0 (~5416) —
  mirrors `try_pin_paint`'s Strict attach.
- Proj arm (~5441, gated `topo.projected[pi]`): `pin_shapes ×
  nodes-on-v's-layer`, adjacency check, `scan_stub`,
  `attach_verdict`.
- Access arm (~5500): `topo.access[pi]` arcs with `av.b == v`,
  default via pair, `occ.scan_rect` + `scan_stub`, same verdict.
- On `AttachVerdict::Foreign(k)`: `saw_foreign = true` then
  `collect_foreign_owners(hits, g.net.0, blk)` (~5462/~5537) —
  **before** `if !prov_enabled { continue }`, so hard-iteration
  verdicts collect. `prov_enabled = !hard && mode ==
  OccMode::Enabled` (~5427).
- `cls` at ~5579: `saw_clean → OFFER_CLEAN`, else `saw_foreign →
  OFFER_FOREIGN`, else `saw_immovable → OFFER_IMMOVABLE`, else
  `OFFER_NONE`.

`collect_foreign_owners` (~5368) inserts every foreign
`Occupant::Net(m)`/`Occupant::Pin(m)` (`m != own`) on the verdict's
`hits` into the two `BTreeSet<u32>`s.

## 2. Refusal anatomy (`try_pin_paint` ~5621)

The extraction-time evaluator pools candidates per call:

- `Strict`: any `strict` node in-tree → `Attached` immediately.
- `Proj`: `pin_shapes × in-tree attach node`, `x == cx || y == cy`
  adjacency, `mask.seg_allowed` — **`not_in_tree` skip at
  ~5694 precedes the occupancy scan**.
- `Access`: `topo.access[pi]` arcs, `av.b` in-tree —
  **`not_in_tree` skip at ~5781 likewise precedes the scan**.
- Verdicts: `Immovable` consumes `tried_*`; `Foreign(k)` →
  `foreign_gate_off` skip when `!prov_enabled` (~5724/~5845);
  `Clean` pools. Pool order: clean strictly precedes provisional
  regardless of score; `ClosureResult::Reject` consumes the try
  and retries.
- Empty pool → `Refused(Empty)` → `stub_blocked` → the
  `neg_attach_stub` population after probe re-route.

Every `av.b` is appended to `topo.attach[pi]` at `NetTopo` build
(~3576–3579), so the offer table's node set is a superset of every
node `try_pin_paint` can evaluate — with two gaps handled below:
strict nodes (early return both sides) and the `in_tree` filter
(the offer table evaluates nodes the wave never reached).

## 3. The over-collection

`blk[pi]` unions owners across the pin's **entire** offer row.
Three populations inflate it beyond the actual walls:

1. **`OFFER_CLEAN` nodes.** A node with ≥1 clean verdict always
   contributes a clean candidate to `try_pin_paint`'s pool (clean
   sorts first). For a `Refused` pin, getting past that node
   required `ClosureResult::Reject` to consume the try —
   self-spacing, which foreign marks cannot influence. Foreign
   owners recorded on the node's *other* candidates are marks the
   refusal never hit.
2. **Out-of-tree nodes.** `not_in_tree` skips precede every
   occupancy scan in `try_pin_paint`; those marks were never
   evaluated as walls for this pin. (Phase-A attribution: the
   dominant offer class on `neg_attach_stub` pins was
   `clean_miss` — clean offers on unreached nodes — exactly this
   population's sibling.)
3. **`OFFER_FOREIGN` nodes' non-wall candidates.** Within a
   genuinely foreign node, `attach_offer` evaluates every
   `(shape, node)`/arc candidate `try_pin_paint` *could* evaluate;
   tried-set consumption and per-call pooling mean some recorded
   owners sat on candidates the refused pin never reached. This
   residual is inherent to node-level scoping (see §4.4).

## 4. The scoping criterion and its coverage

**Criterion.** A foreign owner enters the pin's kept blocker set
iff it was recorded on a `Foreign` verdict at node `v` with
`run.in_tree[v]` (post-wave, final) **and**
`offers[pi][k].cls != OFFER_CLEAN`.

For any node that contributed owners, `saw_foreign` was set, so
`cls ∈ {OFFER_CLEAN, OFFER_FOREIGN}` — the `!= OFFER_CLEAN`
conjunct is exactly `cls == OFFER_FOREIGN`. Kept nodes are
therefore precisely the **in-tree foreign-walled nodes** — the
`foreign_gate_off` population of the hard attempt.

**Measured-population check (committed s4 extracts).** Both s4
legs show refused `neg_attach_stub` pins with **`clean_tree = 0`
and `tried = 0`** — picorv32 s4: 588 pins, offer-nodes
`clean_miss=1476 / clean_tree=0 / foreign=2481` (log lines
1158–1162), refusal-skips `not_in_tree=3580 /
foreign_gate_off=1124 / tried=0` (lines 1130–1141) in
`tests/designs/picorv32/picorv32.drt.neg-attach-stub.s4.log`;
gcd s4: 10 pins, `clean_miss=16 / clean_tree=0 / foreign=44`
(lines 197–201), `not_in_tree=61 / foreign_gate_off=19 /
tried=0` (lines 176–185) in
`tests/designs/gcd/gcd.drt.neg-attach-stub.s4.log`.
Every clean offer sits on an out-of-tree node and no refused
pin's hard attempt painted a candidate (`tried = 0` — nothing was
ever consumed, so the pool was empty on the first call) — so on
the measured postures the
`cls != OFFER_CLEAN` conjunct is **vacuous** for the refused
population, and the kept set is exactly the owners behind the
`foreign_gate_off` skips: every wall the pins hit, nothing else.
The conjunct remains as the general-case guard (§4.2 edge case).

### 4.1 Why out-of-tree owners cannot be walls

`try_pin_paint` checks `run.in_tree[v]` before scanning occupancy
on both arms. A `Refused` pin's last call evaluated only in-tree
nodes; marks on out-of-tree nodes never entered its candidate
verdicts. Excluding them removes owners that cannot have caused
*this* refusal. (They could matter only indirectly — freeing
marks that re-price the wave toward a `clean_miss` node — a
second-order effect the four-posture measurement gates.)

### 4.2 Why `OFFER_CLEAN`-node owners are excluded — and the edge case

An `OFFER_CLEAN` node has ≥1 clean candidate that pools ahead of
every foreign candidate on it (clean strictly precedes
provisional). For a `Refused` pin, reaching that node's foreign
candidates requires every clean candidate — there and on every
other in-tree node — to have been painted and
`ClosureResult::Reject`-consumed: a **self-spacing** failure of
the attach element against the net's own route, which foreign
`Net`/`Pin` marks cannot influence and ripping up cannot fix.
Foreign owners on the node's remaining candidates are therefore
not what walled the pin — the pin was walled by its own geometry.

Edge case, named: a pin *could* refuse with `reject_exhausted`
while an in-tree `OFFER_CLEAN` node still holds foreign
candidates; if those marks moved, a foreign-turned-clean
candidate (different shape/position → different self-spacing
geometry) might pass where the clean siblings failed. The
criterion excludes those owners — a speculative fallback, not a
wall the pin hit. It does not occur in the measured population
(`clean_tree = 0`, `tried = 0` on both s4 legs, §4); on
unmeasured postures it is bounded under-inclusion, the accepted
direction for a narrowing ticket (the extension stays a bounded
second chance, not a completeness proof).

### 4.3 Why the kept set still covers every wall

A `Refused` pin on the hard attempt had `prov_enabled == false`:
every foreign verdict became a `foreign_gate_off` skip. Its walls
are exactly the foreign owners on **in-tree nodes whose every
admissible candidate was foreign or immovable** — i.e. nodes
classifying `OFFER_FOREIGN` (foreign beats immovable/none in the
precedence; `OFFER_IMMOVABLE`/`OFFER_NONE` nodes produced no
foreign verdicts and contributed nothing anyway). The criterion
keeps precisely those nodes' owner sets, so every wall the refused
pin hit is still named — at node granularity.

Strict pins: `attach_offer` early-returns `OFFER_CLEAN` on strict
nodes without scanning, so they contribute nothing — mirroring
`try_pin_paint`, where an in-tree strict node means `Attached`,
never `Refused`. Strict pins' access-only landing nodes (in
`topo.attach[pi]` via the ~3576 append but not in `strict`)
evaluate fully, so their access walls stay covered — identical to
v0.18.8.

### 4.4 Residual over-inclusion (documented)

The kept set is per-node, not per-candidate: owners on candidates
`try_pin_paint` skipped (tried-set, or shapes/pairs the refused
call never reached) within a kept `OFFER_FOREIGN` node still
enter. This is bounded to one node's owner set per kept node —
the spec-sanctioned granularity ("the candidate's node must be
in-tree at extraction, and the node must not classify
`OFFER_CLEAN`"). Hard-vs-soft: the table builds on every gated
attempt; soft-attempt narrowing is harmless because the census is
last-attempt-wins and the refused pin's last attempt is the hard
one.

## 5. Data flow after the change

```
attach_offers build (~4574)
  per pin pi: Vec<AttachBlockers> parallel to offers[pi]
    attach_offer(..., v, ..., &mut blk_row[k])   // one node's owners
post-wave fold (~4869), in_tree + cls final:
  kept = union over k of blk_row[k]
         where run.in_tree[topo.attach[pi][k]]
           && offers[pi][k].cls != OFFER_CLEAN
  tally.blk_net = kept.net.len(); blk_pin = kept.pin.len()
  tally.blk_nets = kept.net
fold_attach_census (~619)  →  AttachCensus.blockers[pin]  (unchanged)
extension (~8203)         →  unchanged consumer, narrower input
```

`extend_once` reads only `offers[..].price` (~4637) — untouched.
`attach_offer`'s signature is unchanged; only what `blk` means
(one node's owners vs the pin row's) and where the per-pin union
happens (fold vs build) move.

## 6. Invariants the design must preserve

- `attach_offers` stays `None` under `!(wave_steer && Enabled)` —
  gate-off postures allocate nothing and census fields stay 0.
- Offer **prices** are bit-identical — `blk` is write-only
  observational; no routing decision reads it inside the attempt.
- `AttachCensus.blockers` remains last-attempt-wins, `PinId`-keyed,
  `NetId.0`-valued; the extension's `net_idx`/`routes[i].is_some()`
  filtering is unchanged.
- Determinism: kept-set union is a `BTreeSet` merge over nodes in
  `topo.attach` order — thread-count independent (the fold is
  already serial in `bad` order per `fold_attach_census`).
- `blk_pin` narrows symmetrically — counts and sets stay
  consistent for the crosstab.
