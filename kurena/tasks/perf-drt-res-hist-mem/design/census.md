# census — new `GRUS_DRT_MEM` fields

All additions are observational: printed to stderr under
`GRUS_DRT_MEM`, never read by a routing decision (the `AttachStats`
precedent). Every new field must also appear on the gcd M0 smoke
leg with sane values before M1 runs.

## Helpers (`drt/mem.rs`)

Existing: `enabled()`, `peak_rss_bytes()`, `vec_bytes(cap, elem)`,
`BTREE_NODE_EST = 80`, `btreemap_est(len)`-style estimates already
used for `NetTopo.cover`.

Add (names indicative; keep the `drt: mem` style):

- `btreeset_est(len)` / reuse the BTree estimate — `BTreeSet<T>`
  has the same node layout as `BTreeMap<T,()>`; document the
  assumption in one comment.
- `hashmap_est(len, cap_hint)` — `HashMap`/`HashSet` bytes ≈
  `cap × (size_of::<(K,V)>() + control)`; use `std::mem::size_of`
  on the actual key/value types at the call site.
- `reskey_est()` — `size_of::<ResKey>() + size_of::<u32>()` for
  `ResHist.map` value-inclusive estimate.
- `edgeprobe_est()` / `netroute_est(&NetRoute)` — per-element
  `size_of` sums over `wires`/`vias`/`fills`/`connected`/
  `projected`/`failed`, plus `probes.len() × size_of::<EdgeProbe>()`.
  EdgeProbe is an enum — use `size_of::<EdgeProbe>()` directly.
- `collision_est()` — `size_of::<Collision>()` for `prov`/
  `prov_pins` entries.
- `netrun_bytes(n_nodes, n_pins, edge_space)` — analytic estimate
  of `NetRun`'s ~7 node-sized vecs + `ecost` (`edge_space × 8 B`);
  call it where `NetRun::new` args are in scope (attempt census),
  not inside `route_one_net`.
- `iter_stats`/`attach_census`/`hist`/`res_of`/`stub_outside_cover`
  lengths → `len × size_of::<T>()` prints (they're `Vec`s/`HashMap`s
  already; a `len=` field suffices — do not over-build).

## Fields on `drt: mem iter=N` (the per-iteration line, ≈L7449)

Keep every existing field; append:

| field | source | question it answers |
|---|---|---|
| `bad=` | `bad.len()` | search cohort size |
| `outcomes_r=` / `outcomes_f=` | split `outcomes` by `NetOutcome` variant: `Routed` count + `netroute_est(route)` + `probes.len() × size_of::<EdgeProbe>()`; `Failed` count + `size_of::<UnroutedNet>()` | is S1 the giant? |
| `resmap=` | `res_hist.map.len()` entries → `btreemap_est` bytes | is S4 growing? |
| `demand=` | `res_demand.len()` → `btreeset_est` | S5 size |
| `prov=` / `prov_pins=` | set lens → `btreeset_est` + elem | S5 size |
| `displacers=` | set len | S5 size |
| `routes=` / `marks=` / `res_of=` / `hist=` / `unrouted=` | lens × `size_of` | resident accumulator drift (S7 check) |
| `topos=` / `attach_census=` / `iter_stats=` | bytes via helpers | resident drift |
| `attempt_hi_run=` | max over attempts of `netrun_bytes(...)` (track alongside existing `attempt_hi`) | S6 bound |

`outcomes`/`res_demand`/`prov` are consumed inside the commit loop;
snapshot their lens **before** the loop starts (same place the
existing `iter=` mem line already computes `outcomes=`) and print
the line **again** after the loop with a `phase=commit_end`
suffix — the delta between search-end and commit-end `rss=` shows
whether the commit path itself ratchets memory.

## Fields on `drt: mem commit i/N` (new, throttled)

Inside the serial commit loop, every `max(1, bad.len()/16)` commits
print one line: `drt: mem commit i/N rss=… prov=… demand=…`.
Cheap (peak_rss is a syscall, lens are O(1)) and gives the
within-iteration growth curve that distinguishes "commit churn
retained" from "live set grew".

## Fields on `drt: res iter=N` (≈L7638)

Already prints `map_len`; add `map_est=` (the `btreemap_est`
bytes) so the res line and mem line agree on S4 sizing.

## Attempt-side (`attempt_hi` extension)

`attempt_hi` currently tracks `net_graph_bytes + net_adj_bytes`
hi-water. Extend the tracked tuple to include `netrun_bytes` and
the `attach_offers`/PaintLine-map estimate where cheaply available
(at the same site that already computes pair bytes). Report as
`attempt_hi=` (pair, unchanged meaning) plus `attempt_hi_run=` —
do **not** redefine `attempt_hi` (results.md history depends on it).

## What NOT to add

- No per-net mem lines — the `drt: net[…]` debug prints already
  cover attribution; per-net census is noise at 4 K bad nets.
- No heap profiling hooks — `vmmap -summary` externally covers the
  allocator-level question; in-process malloc introspection is not
  portable and not needed for the decision table.
- No timing fields — `GRUS_DRT_TIMING`/`drt: phases` already cover
  wall attribution.
