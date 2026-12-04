# drt-neg-attach-stub — Model

The mechanism model the attribution and fix are built on. All line
references are `crates/grus-eda-core/src/drt/maze.rs` unless noted;
the file is ~14k lines and drifts — function names are the stable
anchors.

## 1. Attempt anatomy (`route_one_net` ~4301)

1. **Eager census marks**: every member pin gets
   `AttachPinOutcome::NotAttempted` up front (~4327).
2. **Seed**: the driver pin's `topo.attach` set goes `in_tree`
   (~4412–4432); `absorb_taps` then connects every pin whose
   attach set already touches the tree — *including incidental
   contact*: a pin connects the moment **any** of its attach nodes
   enters the tree, with no regard for whether that node offers a
   legal attach candidate.
3. **Wave**: `extend_once` rounds grow the tree toward
   unconnected attachable pins' attach sets until all connect or
   the wave dies (`None` → `fail` before extraction, ~4704).
   `attach_offers` (when built) prices each round's attach-entry
   surcharge; `absorb_taps` runs after every round.
4. **Extraction** `'outer` loop (~4824): `try_pin_paint` per
   connected pin paints the best pooled candidate;
   `close_self_spacing` may `Reject` an element (consumes its
   `tried_*` entry, pin retries next candidate). Pins still
   unpainted at loop end land in `stub_blocked` →
   `NetOutcome::Failed` (~4915) — these are the pins the probe
   later classifies `neg_attach_stub`.
5. **Commit** (soft arm, `route_prepared` ~7660): `attach_probes`
   + edge probes replay via `probe_collisions` against live
   occupancy → `prov`/`prov_pins`/`res_demand`/`displacers`.

## 2. Refusal anatomy (`try_pin_paint` ~5358)

Candidates, in evaluation order:

- **Proj arm** (~5420): for each `(shape si, attach node v)` with
  `topo.projected[pi]` — skips `layer_mismatch`, then
  **`not_in_tree`** (`!run.in_tree[v]`, ~5430), then `tried`,
  `nonadjacent`; then `scan_stub` + `attach_verdict`:
  `Immovable` → consumes `tried_proj`, `Foreign(k)` →
  `foreign_gate_off` under `!prov_enabled`, `Clean` → pools with
  `score = (OCC_PENALTY + hist·HIST_STEP)·k_foreign + res_term`.
- **Access arm** (~5516): same shape over `topo.access[pi]` arcs
  whose landing `av.b` is in-tree — `not_in_tree` at ~5517,
  `foreign_gate_off` at ~5581.

`cands` sorts `(foreign > 0, score, class, seq)` — clean strictly
precedes provisional. Empty → `Refused(Empty)` (or
`RejectExhausted`), absorbing for the attempt.

**Key structural facts:**

- `in_tree` is **frozen** once the wave ends — nothing grows the
  tree during extraction. A `not_in_tree` candidate can *never*
  become paintable later in the same attempt; "retryable" can only
  mean a different attempt/iteration or a tree that reached the
  node during the wave.
- `not_in_tree` is checked **before** `scan_stub` — out-of-tree
  candidates' cleanliness is never evaluated by `try_pin_paint`.
- `foreign_gate_off` fires only for **in-tree** candidates whose
  stub verdict is `Foreign` while `prov_enabled` is false — i.e.
  the hard iteration (or `OccMode::Disabled`).
- On soft `Enabled` iterations `Foreign` candidates **pool**, so
  these pins attach *provisionally* — the refusal exists only on
  the terminal hard attempt.

## 3. The offer table — the attribution instrument

`attach_offers` (~4444) is built once per attempt when
`wave_steer && mode == Enabled` (every measured posture): for each
`(pi, v ∈ topo.attach[pi])`, `attach_offer` (~5168) runs the same
candidate evaluation `try_pin_paint` would at node `v` alone —
Proj arm restricted to `v`'s layer, Access arm restricted to
`av.b == v` — and returns the cheapest admissible candidate's
score, or `attach_block_price` when none is admissible.

- Occupancy, `hist`, `hard`, `mode`, `res_hist`, `mask` are all
  attempt-fixed → the table is **exact for the whole attempt**,
  extraction included.
- Under `hard`: `prov_enabled = false` → `Foreign`/`Immovable`
  are inadmissible, `res_active = false` → a `Clean` candidate
  scores `0`. So `offer == 0` ⟺ **a clean attach exists at `v`**;
  `offer == attach_block_price` ⟺ **no clean attach exists**
  (foreign, immovable, or no candidates).
- Under soft: `Foreign` is admissible and scores
  `(8 + hist·8)·k + res_term` — `offer == 0` then means "clean
  *and* zero res-term", still a clean-existence signal but not a
  clean/blocked partition. Interpretation is per the record's
  `hard`/`prov_enabled` flags.
- `topo.attach[pi]` already contains every candidate node:
  projected attach nodes **plus** access landing nodes `av.b`
  (pushed at ~3472), so the table covers the Access arm too.
- Today the table is consumed by `attach_surcharge_table` +
  `extend_once` and **dropped** — surfacing it into the census is
  the Phase-A change.

### The three-way split it yields

For each pin on an attempt with offers present:

| class | definition | meaning |
|---|---|---|
| `clean_in_tree` | `offer == 0` ∧ `v ∈ in_tree` | clean candidate the extraction could paint — must be 0 for a `Refused` pin (consistency check) |
| `clean_unreached` | `offer == 0` ∧ `v ∉ in_tree` | **retryable-ordering**: a clean attach point exists the wave never reached |
| `blocked` | `offer == block_price` | **blockers-must-move / geometric**: no clean candidate at the node |

`blocked` still mixes foreign vs immovable vs empty — resolved by
the verdict-class flags below and by `blk_net`/`blk_pin`.

## 4. Negotiation context — why the plateau is structural

- Soft iterations: foreign attach candidates pool → provisional
  paint → `attach_probes` → `probe_collisions` at commit records
  `prov` (foreign `Net` marks) / `prov_pins` (foreign `Pin`
  marks). `displacers` = the *committing* net.
- Bad-set (~7934): `Displacer` → `failed ∪ displacers` — **only
  the committer re-queues**. The foreign party keeps its route
  forever unless it independently fails or commits over someone
  else. A blocker that routed cleanly on iteration *k* is
  immortal: its marks stand for the rest of the run.
- The provisional attacher re-queues every iteration (failed or
  displacer), re-hits the same immortal marks, re-attaches
  provisionally at the same cheapest node → identical
  `prov_collisions` → the documented `iter_prov` plateau
  (`docs/e6-negotiation.md` §1.1) → hard iteration refuses.
- `res_hist` demand pricing already accumulates on attach-stub
  collisions (`record_hits` feeds `res_demand` for every
  committed paint class), but prices only re-order candidates —
  foreign stays admissible under `prov_enabled`; admissibility
  never changes.
- `BothParties` re-queues both `prov` parties — attach `Net`
  blockers already get re-route chances there; `Pin` owners never
  do (fixed premarks — io ports / pin metal, not committed
  routes).

## 5. Phase A — attribution instrumentation (observational)

Goal: per-pin, per-iteration numbers naming the dominant
mechanism. All additions are census-side; `route_digest` and the
DEF must stay **bit-identical** (existing pins prove it).

### 5.1 Offer-class table

Extend the per-attempt offer build to carry verdict classes, not
just price. `attach_offer` already computes every candidate's
`AttachVerdict`; aggregate per node into flags:

```text
AttachOffer { price: u32, cls: u8 }
cls bits: HAS_CLEAN | HAS_FOREIGN | HAS_IMMOVABLE | HAS_NONE
```

(`HAS_NONE` = no candidate evaluated at all — distinct from
all-blocked.) Verdicts are computed regardless of the
`prov_enabled` gate so classes are gate-independent; `price`
keeps today's admissibility semantics **bit-identical** — the
wave's surcharge sees the same `u32`s.

Container: `attach_offers: Option<Vec<Vec<AttachOffer>>>`
(parallel to `topo.attach`); `attach_surcharge_table` and
`extend_once` read `.price`. `attach_offers_bytes` accounts the
`u8` column. Ripples: `attach_offer` signature/return,
`attach_surcharge_table` param, `extend_once` param type,
`route_one_net` table build, maze unit tests that call these
(~11850–12050).

### 5.2 Per-pin census fields

`AttachPinTally` (attempt-local, stays `Copy` — `u32`s only) and
`AttachPinRecord` (folded, last-wins + accumulators) gain:

- `offer_clean`, `offer_clean_tree`, `offer_clean_miss` —
  counts of attach nodes with `HAS_CLEAN` (any price — under
  `hard` this equals `price == 0`), split by `run.in_tree`.
- `offer_foreign`, `offer_immovable`, `offer_none` — counts of
  nodes whose *only* admissible-under-hard class is foreign /
  immovable / none (i.e. `!HAS_CLEAN` partitioned by flags).
  Computed post-wave for every pin when offers exist; zeros
  mean "no table" (steering off / `Disabled` / wave death) or
  empty attach set — disambiguated by the record's
  `hard`/`prov_enabled`/`iter` fields.
- `blk_net`, `blk_pin` — distinct foreign `Net`/`Pin` owners seen
  across the pin's `Foreign` verdicts this attempt (per-pin
  owner sets alongside `tried_proj`/`tried_arc`, counts into the
  tally — the `tried_*` pattern). Records *who* walls the attach
  region, split by occupant kind (`Net` = committed route,
  movable by rip-up; `Pin` = fixed premark).
- Outcome-kind accumulators `n_clean`, `n_prov`, `n_refused`,
  `n_notatt` — **sum-merged** across attempts in
  `fold_attach_census` (the only merge-semantics change: outcome
  fields stay last-wins, counters add). Per pin this yields the
  trajectory, e.g. "provisional-attached iters 1–7, refused iter
  8" vs "never attached".

`fold_attach_census` switches from `insert`-overwrite to
`entry()` merge for the counter fields — deterministic (fold
order is `bad` order per iteration, iterations sequential).

### 5.3 Attribution readout

`attach_crosstab_lines` (or a sibling printer) emits per leg:

- offer-class census over `neg_attach_stub` pins joined from the
  probe report: pins by `(offer_clean_miss > 0)` ×
  `(offer_foreign-only vs immovable-only vs none)` — the
  retryable-ordering vs blockers-must-move vs geometric split.
- `blk_net`/`blk_pin` distributions (distinct movable vs fixed
  blockers per pin).
- outcome-trajectory histogram (`n_prov`/`n_refused`/`n_clean`
  across the 941).
- per-iteration attach stats already exist under
  `GRUS_DRT_TIMING` (`foreign_pooled`, `prov_painted`,
  `steer_blocked`) — quoted in results.md, not new code.

## 6. Phase B — the bounded fix

### 6.1 Primary: attach-collision blocker rip-up

**Mechanism.** Under `Displacer`, a net that commits cleanly is
never re-queued; when a later committer's attach stub hits its
marks, only the committer re-queues — the blocker is frozen and
the pair sits at the plateau. Re-queue the *blocker* for
attach-element collisions specifically.

**Plumbing.**

1. `route_one_net` builds `probes` as today (edge probes from
   `used_edges`, then `attach_probes` output: surviving attach
   elements + closure fills) and returns the boundary:
   `NetOutcome::Routed(NetRoute, CommitProbes, ClosureResiduals)`
   with `CommitProbes { all: Vec<EdgeProbe>, attach_from: u32 }`
   (`attach_from` = `probes.len()` before the `attach_probes`
   call). Probe *order* is unchanged; `Routed(..)` patterns in
   `probe.rs` and tests keep compiling via `..` or field access.
2. `probe_collisions` gains `blockers: &mut BTreeSet<NetId>` —
   `record_hits` inserts `NetId(m)` for `Occupant::Net(m)` hits
   only (`Pin`/`ObsPin` are fixed premarks — re-queueing their
   net cannot move the mark). The edge-probe call passes a
   scratch/ignored set; the attach-probe call passes the real
   `attach_blockers`.
3. Soft commit arm calls `probe_collisions` twice — edge slice,
   then attach slice — into the **same** `prov`/`prov_pins`/
   `res_demand` sets. Per-probe processing order is preserved, so
   every existing output is bit-identical; `hit` = OR of both;
   `displacers.insert(own)` semantics unchanged.
4. Bad-set: after the `failed ∪ displacers|bothparties` merge,
   `next ∪= { net_idx[n] | n ∈ attach_blockers }`.

**Why it's a no-op under `BothParties`.** Every `Net`-occupant
attach collision already lands in `prov` (canonical net×net);
`BothParties` inserts *both* parties of every `prov` entry → the
blocker is already in `next` → the union changes nothing →
shipped-default routes stay **byte-identical** (the existing
digest pins are the proof). Under `Displacer`/`ResHistOnly(step>0)`
it adds exactly the frozen foreign parties. `OccMode::Disabled`
never runs `probe_collisions` → empty set → identical.

**Boundedness.** Soft iterations only (`hard` skips
`probe_collisions` by construction); `attach_blockers ⊆` distinct
foreign nets per iteration; `next ⊆ 0..n`; `cap = 8`. No
fixpoint — each iteration either resolves the contest or the
hard iteration lands the same refusal as today.

**Named risk.** A re-queued blocker that fails its re-route
joins `unrouted` — the total can rise even while attach pins
rescue. Gate: four-posture measurement; fallback = restrict the
blocker insert to `it == cap - 1` (single re-route chance) or
ship Fix B instead.

### 6.2 Conditional: bounded tree extension to clean attach nodes

Build **only if** attribution shows `clean_unreached` material
*and* §6.1's measured residual still argues for it.

After the wave loop, before extraction: for each connected pin
with `offer_clean_miss > 0` and no clean in-tree node, run a
bounded best-first extension from `tree_nodes` over `adj` edges
priced by the attempt's `edge_cost` (same `hard`/`prov_enabled`/
`res_hist` gate), targets = that pin's clean-unreached attach
nodes, processed in pin order then node order, under a fixed
pop/node budget. Reached nodes join `in_tree`/`tree_nodes`/
`used_edges` so `try_pin_paint` finds the clean candidate
in-tree. Deterministic (fixed order, fixed budget, same cost
function); bounded (budget × qualifying pins per attempt);
converts provisional→clean on soft iters (fewer collisions) and
refuse→attach on hard.

Rejected alternatives: reordering `bad`/seed pins (cost-emergent
target choice, not list order); provisional attach over
`ObsPin`/`Obs` (hard blocks by design); unbounded rip-up
fixpoint.

## 7. Invariants the design must preserve

- **Phase A output-invariant**: `route_digest`, DEF xxh3/sha256,
  unrouted census — all existing pins hold. Census is
  observational (`AttachCensus` never enters `RouteDb`).
- **Phase B determinism**: `attach_blockers`/`next` are
  `BTreeSet`s folded in `bad` order; parallel search is
  snapshot-based; commit order is `bad` order — the existing
  thread-count determinism contract is untouched.
- **Probe legs keep passing**: `assert_probe_coverage`,
  `census_missing == 0`, `hard == true` on `u.failed` records,
  class sums = pin census — new fields are additive.
- **No new DRC/antenna findings**: committed geometry only
  changes through the same `edge_cost`/`try_pin_paint` legality
  gates; `emit_gate`'s `firing.is_empty()` assert plus the
  antenna join are the gate.
