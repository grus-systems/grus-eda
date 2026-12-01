# model — the read-side cost model

> **Status @ `fd108d0`:** the profile validated the two-disease
> framing — picorv32 showed per-call read cost (no expansion)
> *plus* a `close_self_spacing` fixpoint the model did not
> enumerate; both are named in results.md. The R2b+R1 fix
> attacked exactly the per-call term described here.

What one priced edge actually pays today, in enumerable units, so
the `profile.md` counters and the `options.md` matrix have precise
referents. The mechanism of record is `docs/e6-negotiation.md` §2
and `drt-res-hist/design/model.md`; this file adds only the
read-side volume model the profile measures against. All line
numbers are `maze.rs` @ `9319326` and move, names do not.

## 1. Where the read side runs

Three sites rasterize committed geometry into `ResKey`s and sum
`res_hist.get(k)`:

| site | trigger | geometry enumerated | term use |
|---|---|---|---|
| `edge_cost` (~1258) | `res_active = !hard && mode==Enabled && res_hist.pricing()` (~1277) | wire: `span_rect` of the edge (~1313); relaxed via: two `stub_committed_rect` legs (~1331–1339); strict via: every routing rect of the default candidate (~1355–1360) | `step · Σ get(k)` over `sort_unstable`+`dedup`ed keys (~1361–1372), added to `extra` |
| `try_pin_paint` Proj arm (~3930–3950) | same `res_active` (~3874, gated on `prov_enabled && pricing()`) | one `stub_committed_rect` per candidate | `res_term` into `score` (~3939–3948) |
| `try_pin_paint` Access arm (~4028–4053) | same | every routing rect of the via candidate + one upper stub leg | same `res_term` shape (~4046–4053) |

`edge_cost` is reached once per adjacency entry per PQ pop that
survives the `dstamp` check — i.e. once per *edge relaxation
attempt*, which is `Σ out-degree` over popped nodes, times
`extend_once` rounds (one per pin connected). `try_pin_paint` runs
once per unconnected pin per attempt, enumerating its whole
candidate pool.

The write side (`record_hits` ~1541, `cells_sorted` ~1463,
`fallback_line_keys` ~1485, `ResCtx`, `CellPairCache` ~1515) runs
in `probe_collisions` during the serial commit — once per
committed probe per re-queued net per iteration. It is bounded by
committed volume, not search volume; iter-1's 7.7× `commit=` is
its measured ceiling on this design.

## 2. Enumeration volume per `cells()` call

`cells(occ, layer, r, out)` (~910) emits, per axis arm:

```
lines  = #{coords_axis[l] ∩ (r.min - w2 - s, r.max + w2 + s)}   // strict band
segs   = (r.extent - 1).div_euclid(q) - r.extent.div_euclid(q) + 1
keys   = lines × segs      per arm; two arms per call
```

- `q = quantum[l][axis]` = min positive track gap (~340–460 DBU on
  sky130 li1) — **per-axis since the `drt-res-hist` fix**.
- A wire edge's `span_rect` is `w` wide × `|c..d|` long: the band
  catches ~1–3 track lines per arm, `segs ≈ length / pitch`.
  A 50 µm wire at 340 DBU pitch ≈ **~150 keys per arm, ~300 per
  edge** before dedup; longer edges scale linearly.
- A via's routing rects are small (~1–2 µm): tens of keys each,
  but a strict via enumerates *every* rect of the default
  candidate, and the Access arm adds stub legs.
- `stub_committed_rect` legs are node→via spans — same
  length-scaling as wires.

So `keys_edge` ≈ `edges_priced × O(edge length / pitch)`, and the
`get()` fold is one `HashMap` probe (SipHash over a 16-byte key)
per *distinct* key. `sort_unstable`+`dedup` on the same vector is
O(K log K) with K in the hundreds — non-trivial but secondary to
the hash probes if `gets` profiles hot.

## 3. The two diseases, as cost identities

Let `P` = PQ pops per iteration, `D̄` = mean out-degree of popped
nodes, `E` = `extend_once` rounds (= pins connected), `A` =
attach candidates scored.

- **Per-call cost**: iteration wall ≈ `P·D̄·E · (cells + sort +
  gets)` + `A · (cells + gets)`. Everything is linear in the
  *existing* search volume; cheapening the read closes the gap
  proportionally.
- **Search expansion**: the res term is unbounded —
  `step · Σ get(k)` with `get ≤ RES_HIST_CAP = 1<<20` per key and
  ~300 keys per edge means a single contested edge can price at
  `4 · 300 · 2^20 ≈ 1.3·10^9`, dwarfing `hist·HIST_STEP` and the
  hop heuristic's `g`-scale. `f = g + hop` ordering degrades to
  near-arbitrary; `P`/`ecalls` grow toward graph size
  (~300 K nodes × degree). No per-call fix recovers this — only
  changing the term's *shape* (cap, coarser cells, sparse
  regions) does.

The counters in `profile.md` §1 separate these: `pops`/`ecalls`
measure the expansion; `gets`/`keys_*`/`cells_*` measure the
per-call volume; their ratio (`gets / ecalls_res`) is the
per-priced-edge read price.

## 4. What is already bounded

- `res_hist` is frozen during an attempt: `apply` runs once per
  soft iteration in `route_prepared`'s serial tail (~5463);
  `par_iter` holds `&ResHist` read-only. Any fix must preserve
  this — no per-pop mutation, no cross-attempt caching of priced
  sums (values depend on `occ`/`hist`/`mode` which change between
  attempts *within* an iteration? — no: `occ` is the iteration
  snapshot, `hist`/`mode`/`hard`/`own` are per-attempt constants;
  the only per-attempt inputs are the edge identity and the
  attempt's own pin set via `extend_once` rounds — see R1).
- `keys`/`hits` buffers are per-`extend_once` locals reused across
  pops — allocation is already amortized; the cost is
  enumeration + hashing, not malloc.
- Iteration 1 pays nothing on the read side (`pricing()` false
  until `apply` fills the map) — the 7.7× iter-1 `commit=` was
  *write*-side `record_hits`/`cells_sorted`, already partially
  tamed by `CellPairCache` (its doc cites the >2× pre-cache
  measurement).

## 5. Candidate data-model deltas (mechanics only — selection in `options.md`)

- **R1 memo**: `edge_cost(eidx)` is pure within one
  `route_one_net` attempt — `occ` snapshot, frozen `res_hist`,
  per-attempt constants. A per-attempt `HashMap<u32, Option<u32>>`
  on `NetRun` (or a `cost_cache` param threaded like `keys`)
  removes repeat evaluations; `extend_once` rounds re-price the
  same `eidx` every round.
- **R2a quantum scale**: `quantum[l][axis] *= k` (or a floor)
  divides `segs` by ~k — fewer keys per rect, coarser price
  field. One const + one line in `ResHist::new`; changes opt-in
  outputs only.
- **R2b dense store**: `map: HashMap<ResKey,u32>` →
  per-`(layer, axis)` line-indexed segment stores; read side
  iterates nonzero cells in the window instead of emit-all +
  lookup-each. Same key space, same sums (zeros contribute
  nothing) — value-identical if dedup semantics preserved.
- **R2c/R3b region gate**: per-layer (or per-line) nonzero index;
  `cells()` on the *read* path emits nothing where demand is zero.
  Must NOT gate `cells_sorted` (write side) — demand discovery
  needs full enumeration (`options.md` R2c trap).
- **R3a term cap**: `extra += min(step·Σ, RES_TERM_CAP)` — bounds
  per-edge perturbation; changes opt-in outputs.

Determinism: all deltas are pure functions of the same frozen
inputs; iteration order of `apply` (`BTreeSet`) unchanged; no new
shared mutable state inside `par_iter`.
