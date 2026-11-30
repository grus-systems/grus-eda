# candidates — fix menu keyed to profile rows

Selection rule: the L3 phase split + L1/L2 calibration name which
row dominates; ship the cheapest candidate that attacks it. Every
candidate below is argued byte-identical **before** implementation;
if the argument has a hole, the candidate is rejected regardless of
expected gain. One fix per commit; the profile, not enthusiasm,
decides which ships. If no candidate survives, the deliverable is
the profile + an honest irreducible verdict (F8).

## F1 — hard-arm (graph, adj) prefetch pipeline

**Profile trigger:** `graph + adj` share of the hard/probe arm is
material (> ~15 % of arm wall) — i.e. `build_net_graph` +
`NetAdj::new` rebuild per attempt is a real fraction, as the
drt-scale-memory trade predicts.

**Idea:** both rebuilds are pure functions of `(net, boxes, topo,
tech, tracks, vias, hull)` — they never read `occ`
(`graph.rs:1278`, `maze.rs:2612-2710`). In the serial hard arm,
overlap them with the serial search+commit of the *previous* net:
a bounded lookahead window `W` of `(NetGraph, NetAdj)` pairs built
on `drt_pool` while the main thread runs `route_one_net` +
`commit_route` for `bad[bi]`; consume in `bad` order. Applies
identically to the min-area patch pass (`5539-5554`) if its
`mk_graph` share is material (same pure function, same serial
consumer).

**Determinism:** graphs/adjs are pure values; consumption order is
`bad` order; `route_one_net` sees bit-identical inputs ⇒ identical
routes. Thread count changes only *when* builds run, never their
content.

**Memory bound — the constraint that decides W:** each in-flight
attempt costs `attempt_hi` (GRUS_DRT_MEM already tracks the max).
`W = threads` can mean `10 × attempt_hi`; picorv32's `attempt_hi`
was ~217 MB ⇒ ~2 GB extra. Rule: measure `attempt_hi` on the L3
probe leg first; pick `W = min(threads, byte_cap /
attempt_hi_estimate)` with `byte_cap ≈ 1.5 GB`, floor 1 (W=1 ⇒
prefetch still overlaps build with the previous net's tail —
partial win). Record peak RSS before/after; a regression beyond the
cap is a reject.

**Expected shape of win:** arm wall ≈ max(serial route+commit,
parallel build feed rate). With `route+commit` ≈ build CPU and a
10-thread pool, builds keep up ⇒ arm wall ≈ route+commit only —
the build share is hidden almost entirely.

## F2 — `hop` stamp instead of per-round fill

**Profile trigger:** `hop_bfs` is a material share of `route_one_net`
(the BFS runs once per pin per extend round — high-pin nets like
`clk` pay it ~4,376 × rounds times).

**Idea:** `hop` (`maze.rs:2957-2983`) is `fill(u32::MAX)` + BFS per
round over `g.nodes`. Replace with `(stamp: u32, value: u32)`
entries: a cell is "this round" iff `stamp == round_id`; value read
only then. Same BFS order, same distances, ~half the per-round
memory traffic (no full-array fill; stamps write only on visit).
`round_id` wraps — guard with a `u64`/reset path (or u32 rounds
count is ≪ 2^32; a wrap resets the array once, still identical).

**Determinism:** BFS visitation and `hop` values bit-identical ⇒
PQ keys identical ⇒ identical routes. Counter `rounds` already
exists for the wrap guard.

## F3 — `exempt_obs` / `edge_cost` allocation removal

**Profile trigger:** `wave` share material **and** allocator/
`hits_pushed`/`rect_lines_visited` census suggests per-call Vec
churn — `exempt_obs` (`maze.rs:1382-1394`) allocates a `kept` Vec
per `edge_cost` call, i.e. per arc relaxation.

**Idea:** compact in place (retain + write index) or reuse a
scratch buffer passed down from `extend_once`'s per-round Vecs
(`hits`/`keys` already persist per round). Bit-identical hit list —
the filter predicate is unchanged, only the container moves.

**Determinism:** identical hits ⇒ identical cost ⇒ identical PQ
order. Cheap, low-risk; ship if the profile row exists even at
modest share — it is the smallest diff on the menu.

## F4 — `absorb_taps` incremental update

**Profile trigger:** `attach`+round overhead material on
high-pin nets — `absorb_taps` (`maze.rs:2916-2925`) is O(pins ×
attach) per round, re-scanning all member pins every round.

**Idea:** maintain the connected set incrementally via a member-pin
CSR: a tap is absorbable iff its pin's attach is already routed —
newly-connected taps only appear when a pin attaches, so per-round
work drops to the delta. **Proof obligation before coding:** the
fixpoint must yield the identical `connected[]` set — absorb only
ever *adds* connectivity, and the loop runs to fixpoint every
round, so the final set is order-independent; an incremental version
must reproduce that fixpoint exactly (test: pin the connected set
on a synthetic multi-pin fixture).

**Determinism:** same fixpoint ⇒ same seed for `extend_once` ⇒
identical. Moderate diff; only if measured.

## F5 — `close_self_spacing` candidate indexing

**Profile trigger:** `closure` share material — concentrated on
die-spanning nets (`clk` 4,376 pins ⇒ pieces lists are large; the
`'fp`/`'fix` pair loop at `maze.rs:4153-4323` is the suspect).

**Idea options, in increasing risk:**
(a) `seen: BTreeSet<(RectDbu, RectDbu)>` → the set is only a dedup
    filter, iteration order unobserved ⇒ `HashSet` is safe and
    cheap.
(b) Pre-filter candidate pairs by a cheap necessary condition
    before `notch_axis` — **only** with a proof that the first
    `(i,j)`-ordered notch found is unchanged; the fixpoint's
    first-found semantics make this the dangerous part.
(c) Per-layer spatial index returning `(i,j)` candidates in order —
    largest win, largest proof burden.

Start at (a); escalate only with the ordering proof written down.

## F6 — soft-arm commit / patch / census rows

If L3 shows `commit_probe`/`commit_route` (soft iters), `patch_net`
(min-area), or `overlap_census`/`pin_overlap_census` dominating
instead of the hard arm:

- `commit_route` rasterize (`4617-4643`): interval-level batching —
  same cells painted, fewer per-wire calls. Verify against
  `wire_calls`/`rect_calls`/`ivs_visited` counters.
- `probe_collisions` replay: spatial pre-filter before per-net
  replay — must produce identical collision lists (order matters:
  `prov` order feeds `res_demand` ⇒ negotiation ⇒ routes).
- `patch_net_min_area`: same F1 prefetch shape applies to its
  `mk_graph`.
- Census sweeps: index or fuse the two passes — pure read-only
  diagnostics, output-inert by construction (only printed).

Each is independent; ship per measured row.

## F7 — emit / residual

`apply_routes` + `write_routed_def` + self-DRC are wall residual,
not `route_ms`. Only if the residual dominates wall (unlikely at
jpeg scale — route_ms ≈ 30 h vs emit minutes) — out of scope
otherwise; record the number and move on.

## F8 — the honest irreducible verdict

If the profile shows the hard arm's wall inside `route_one_net`
(`wave`/`edge_cost`/`hop_bfs`) — work that is already minimal per
attempt and serial by contract — and every F1–F6 candidate is
either immaterial or unprovable, the deliverable is:

- the full phase split + top-sink table in `docs/results.md`,
- the probe-vs-real calibration quantifying what parallelism could
  *never* buy (the serial interleave is semantics, not accident),
- a named redirect: the jpeg route wall is a **negotiation-quality**
  problem (13,493 unrouted ⇒ more rip-up rounds or a displacer
  pass — both are separate tickets that change routes by design,
  not perf), not a micro-optimization target.

This is a success outcome per the ticket's honesty clause, not a
failure.

## Rejected options (recorded so they stay rejected)

- **Parallelize the hard arm / speculative commit** — violates the
  live-occupancy-blocks-during-search contract; produces different
  routes. The probe mode exists precisely to *measure* this gap,
  not to ship it.
- **Resident (graph, adj) cache across attempts** — the
  drt-scale-memory regression; LRU thrashes on a ~41 K bad set
  anyway (working set ≫ any feasible window).
- **Cross-iteration memoization of (graph, adj)** — same memory
  wall; rebuild-per-attempt was the deliberate trade.
- **Skip "proven unroutable" nets** — only topo-static early-gate
  failures are occupancy-free; wave-death/attach outcomes depend
  on live occupancy. If the profile shows early-gate failures are
  material, caching *that bit* per net is legitimate (pure function
  of topo) — a narrow exception, not a general skip.
- **Reorder `bad` / chunked commit** — commit order is the output.
- **Approximate/quantized structures anywhere** — determinism
  contract (`AGENTS.md` §2).
