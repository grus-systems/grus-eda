# attribution — what can hold the memory, and how to name it

## The failure signature

2026-12-03 leg, v0.18.4, main checkout, picorv32 `--res-hist-step 4
--ripup-mode displacer`: iters 1–5 completed (`bad` 6,744→4,778→
4,087→3,700→3,457; unrouted-per-iter 62→95→110→118→124), killed
~1 h 42 m into iter 6 at 53.0 GB physical footprint (peak 55.7 GB)
with sustained swap. `sample` showed rayon workers idle in
`wait_until_cold` — the parallel search is **not** the live phase;
the serial commit path is. The memory grew monotonically across
iterations.

Two structural facts narrow the search:

- RSS growth is **per-iteration**, not a single giant allocation.
  Whatever dominates accumulates (or fails to be returned) across
  iterations.
- Live-set candidates are all bounded except a few accumulators —
  so the two live hypotheses are (a) a resident accumulator that
  is larger than estimated, or (b) per-iteration transient churn
  that the allocator retains (macOS malloc zones return memory
  lazily; fragmentation across mixed-size allocations ratchets the
  footprint up even when the live set is small).

## Suspect inventory (ranked by prior evidence)

All line refs are `crates/grus-eda-core/src/drt/maze.rs` unless
noted; census helpers in `drt/mem.rs`.

### S1 — `outcomes: Vec<ArmOutcome>` (search→commit handoff)

`route_prepared` collects **every** bad net's `ArmOutcome` before
the serial commit loop runs (`bad.par_iter()…collect()` ≈ L7198).
Each `Routed` outcome carries `route: NetRoute` (wires/vias/fills)
and `probes: Vec<EdgeProbe>` — one probe per committed paint
(stub legs, access footprints, tree edges, closure fills), per the
drt-scale-memory design. With ~3.5–4.7 K bad nets/iter and
monster nets routing tens of thousands of segments, `outcomes`
could plausibly hold several GB transiently. It is freed per
iteration — contributes to peak, not to cross-iter growth, unless
fragmentation retains it.

### S2 — write-path churn inside `record_hits`

`record_hits` (≈L2369–2449) runs per committed paint and, **per
call**:

- builds `fcache: CellPairCache` — a fresh `HashMap` per call;
- builds `own_cells` — two `BTreeSet<ResKey>` per call;
- per overlapping hit allocates `d: BTreeSet<ResKey>` (two
  intersection enumerations) then `rctx.demand.extend(d)` — the
  per-hit `d` is redundant because `demand` is itself a
  `BTreeSet` and dedups globally;
- `cells_sorted` (≈L2289) builds a `Vec` → `BTreeSet` pair set per
  unique paint bbox.

Measured volume (post-read-cost leg, iter 1): `cells_write =
867,804` calls, `keys_write = 250,434,289` key pushes, `fhits =
409,147` per-hit intersections, `demand_keys = 481,971`. That is
~250 M `ResKey` (12 B) pushes plus ~400 K transient `BTreeSet`
allocations **per iteration**, on the serial commit path — exactly
the phase `sample` showed live. If the allocator retains even a
fraction of this churn, footprint ratchets per iter.

### S3 — `AttemptCache` (resident, capped)

`AttemptCache` (`≈L6823–6890`) retains `(NetGraph, NetAdj)` pairs
keyed by net index, first-come, no eviction, capped at
`ATTEMPT_CACHE_CAP_BYTES = 1536 MiB` **of accounted bytes**
(`net_graph_bytes + net_adj_bytes` when `mem_on`). Created once per
`route_prepared` — persists across all iterations. Bounds say ≤
~1.5 GiB + `HashMap`/`Arc` overhead — contributes, cannot alone
explain 53 GB, **unless** `bytes` undercounts real heap (e.g.
`Vec` capacities inside `NetGraph`/`NetAdj` fields not walked).
Engages on picorv32: `net[4980]` has 1,192,719 nodes ≥
`ATTEMPT_CACHE_MIN_NODES` (250 K); `attempt_hi` was 217.5 MB on
picorv32 s0.

### S4 — `ResHist.map` (resident, monotonic)

`BTreeMap<ResKey,u32>` (`ResHist`, ≈L1505), `apply`ed once per soft
iteration, never reset. `map_len` measured 481,971 → 846,791 →
1,155,415 over iters 1–3 → order ~2–2.5 M entries by iter 8. At
~40–80 B/entry (BTree node overhead + key+value) ≈ 100–200 MB.
Real but small; census does not currently walk it.

### S5 — per-iteration sets on the commit path

`res_demand: BTreeSet<ResKey>` (~325–480 K/iter), `prov` +
`prov_pins: BTreeSet<Collision>` (~300–500 K/iter combined),
`displacers`, `failed: Vec<NetId>` — all live simultaneously during
the commit loop alongside `outcomes`. Tens of MB each live; their
**construction** is `extend()` over ~400 K hits/iter — churn again.

### S6 — per-attempt transients (parallel phase)

`NetRun` (≈L3715) allocates ~7 `Vec`s sized `n_nodes` plus
`ecost: Vec<u64>` sized `edge_space`; `attach_offers`
(`Vec<Vec<u32>>`, wave_steer is default-on), `hlines`/`vlines`/
`vplaced` PaintLine maps, `tried_*`, `elem`/`fills`, and inside
`close_self_spacing` the `LayerPieces` `map`/`cand` BTreeSets per
layer per `'outer` round. For `net[4980]` (1.19 M nodes) one
attempt's `NetRun` alone is plausibly 0.5–1 GB; with `threads`
in flight plus the cache, the parallel phase peaks high — but
`sample` says workers were idle at kill time, so this bounds the
peak, not the growth.

### S7 — resident baseline (measured, excluded)

`topos` (~8 MB picorv32 post-drts-scale-memory), `occ`, `marks`,
`routes`, `res_of`, `hist`, `attach_census`, `iter_stats`,
`unrouted`, `stub_outside_cover`, plus `join`/`graphs`/`hull`/
`vias`/`tracks`/`tech`/`db`. All already walked by the existing
`post_*` census — confirm they stay flat across iters (they should;
none accumulate per iteration except `marks`/`routes`/`res_of`
which grow only with committed nets and are already printed).

## Measurement protocol

### M0 — census smoke (gcd, ~20 s, run first)

```
TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  target/release/grus-eda drt \
  --tlef $TLEF --lef $LEF \
  --def tests/designs/gcd/gcd.placed.def \
  --guide tests/designs/gcd/gcd.guide \
  --out-def tests/designs/gcd/runs/drt-res-hist-mem/gcd.drt.s4.def \
  --reference tests/designs/gcd/gcd.drt.reference.json \
  --no-self-drc \
  --res-hist-step 4 --ripup-mode displacer
```

Validates every new census field parses and is sane before burning
a picorv32 leg. Parity targets: `unrouted=53 routed=216
route_ms≈4578`, DEF identical to the committed-extract baseline.

### M1 — picorv32 attribution leg (the long leg)

Run in the **main checkout** with the worktree-built binary,
detached, outputs under `tests/designs/picorv32/runs/drt-res-hist-mem/`:

```
cd /Users/q0tzly/dev/github.com/grus-systems/grus-eda
TLEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
LEF=$HOME/.ciel/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
GRUS_DRT_MEM=1 GRUS_DRT_TIMING=1 \
  nohup <worktree>/target/release/grus-eda drt \
  --tlef $TLEF --lef $LEF \
  --def tests/designs/picorv32/picorv32.placed.def \
  --guide tests/designs/picorv32/picorv32.guide \
  --out-def tests/designs/picorv32/runs/drt-res-hist-mem/picorv32.drt.s4.mem.def \
  --reference tests/designs/picorv32/picorv32.drt.reference.json \
  --no-self-drc \
  --res-hist-step 4 --ripup-mode displacer \
  > tests/designs/picorv32/runs/drt-res-hist-mem/route.log 2>&1 &
```

`--no-self-drc` matches the killed leg's effective post-route work
(it used `--self-drc-tolerance`; the DRC pass is post-census and
irrelevant to the memory question — if strict argv parity with the
killed leg is wanted, swap in `--self-drc-tolerance 3` and note it).
The binary path is the worktree's `target/release/grus-eda`; cwd
must be the main checkout so `tests/designs/…` resolves there.

External samplers, started alongside, appended to the run dir:

- `vmmap -summary <pid>` every 60 s — splits phys_footprint into
  MALLOC zones vs. large VM regions. **This is the discriminator
  between S2/S5 churn-hoarding (MALLOC_* zones balloon) and S1/S3/S6
  live giants (few huge regions).**
- `sample <pid> 5 -file <dir>/sample-N.txt` at each iter boundary
  (watch the log for `drt: res iter=`/`drt: mem iter=` lines).
- `memory_pressure` + `vm_stat` snapshots at the same cadence.
- `ps -o rss,vsz` is not sufficient — use `footprint`/`vmmap`
  phys_footprint (the 53 GB number came from phys_footprint, not RSS).

Stop conditions (whichever first): iter-8 census line appears (full
curve — best outcome), phys_footprint > ~14 GB (document the floor),
or iter-6 search exceeds ~2 h. Always preserve the last
`drt: mem iter=` lines and the vmmap series.

### M2 — control leg (only if M1 is ambiguous)

picorv32 s4 **without** `--ripup-mode displacer` is not a useful
control (different `bad` set each iter). The useful second control
is picorv32 **s0** displacer if the question becomes "does s4's
res-hist demand path specifically blow up vs. baseline rip-up" —
only run if M1's census doesn't already name the term.

## Decision table

| M1 observation | Named term | Fix family (options.md) |
|---|---|---|
| MALLOC zones dominate vmmap; `outcomes=`/`demand=`/`prov=` bytes large; rss climbs during commit, flat during search | S1+S2+S5 transient churn | A (record_hits), B3 (chunked commit) |
| `cache=` approaches 1536 MiB and `outcomes=`/`attempt_hi` stay modest; few huge VM regions | S3 AttemptCache | B2 (admission/eviction) |
| `resmap=` bytes in the 100s of MB and growing; everything else flat | S4 ResHist.map | B1 (map representation) |
| `attempt_hi` or per-attempt `run=` bytes ≫ pair bytes; monster nets in `bad` every iter | S6 per-attempt | C (probably residual — document) |
| `outcomes=` alone ≳ several GB | S1 | B3 (chunked commit) — primary fix |
| Nothing above explains it; footprint grows with **no** census field moving | allocator retention of churn | D (allocator swap) |

Multiple rows can fire; fixes are independent and each gets its own
commit + invariance gate.
