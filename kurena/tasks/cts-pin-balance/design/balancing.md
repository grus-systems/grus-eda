# cts-pin-balance — Latency-equalization pass

Chosen **after** the diagnosis entry lands (see `diagnosis.md`). The
spec's candidate fixes — per-sink load-aware sizing, post-build
latency equalization, sink clustering by estimated RC — are not
equals; this document defines the pass skeleton plus the operator
menu, and the selection rule that picks the smallest operator set the
measurement indicts.

## Placement in `run_cts`

```
build tree (unchanged) → legalize_inserted_only (unchanged)
→ verify_legality (unchanged)
→ balance_clock_trees(db, tech, lib, sdc, cfg, &mut inserted)   # NEW
→ verify_legality (re-check; reparents/dummies mutated the db)
→ report + DEF emit (unchanged paths; dummy_loads now populated)
```

`balance_clock_trees` runs **per clock root** (committed designs have
one; the loop is per-root so multi-clock stays correct). It works on a
clone:

```rust
let initial = clock_pin_delays(db, …, roots, &|_| 1.0)?;
if spread(initial) <= BALANCE_SKIP_PS { return Ok(stats) }   // gcd path
let mut trial = db.clone();
let mut best = trial.clone();
let mut best_spread = spread(initial);
for pass in 0..BALANCE_MAX_PASSES {
    apply_plan(&mut trial, plan_from(&trial, …)?);   // operators below
    legalize_inserted_only(&mut trial, …, &inserted)?; // new cells only
    let d = clock_pin_delays(&trial, …, roots, &|_| 1.0)?;
    let s = spread(d);
    if s < best_spread { best_spread = s; best = trial.clone(); }
    if s <= BALANCE_TARGET_PS || plan_was_empty { break }
}
if best_spread < spread(initial) { *db = best; }
```

The `?`s in the sketch are per-*root* skips in the implementation, not
`run_cts` failures: cell-driven roots are skipped before measuring
(`clock_pin_delays` only replays port seeds), a root with <2 sinks or
unmeasurable delays keeps its built tree, and any plan/apply/measure
failure abandons that pass's trial while the best spread so far stays
adoptable. The pass must be conservative — an input that built a legal
tree without balancing is never made worse by it.

- **Adopt-if-better** on the *estimated* spread (the breakdown replay
  == STA arrivals to ~1e-6, validated in diagnosis). If no pass
  improves, `db` keeps the pre-balance tree byte-for-byte — the gcd
  non-regression is structural, not tuned.
- **Early skip**: spread ≤ `BALANCE_SKIP_PS` (≈10 ps) → no parasitics
  rebuild at all beyond the first measurement; gcd's ~2 ps exits here.
- One `DesignDb` clone per trial + one for `best` — bounded memory;
  picorv32's db is large but this is a handful of clones, not per-pin.

## Per-pass loop

1. `par = estimate_placement_parasitics(db, tech, wire_rc)` — the same
   `WireRc` `run_cts` already builds for `c_pf_per_um`; keep the
   struct, not just the scalar.
2. `delays = clock_pin_delays(db, tech, lib, sdc, &par, roots,
   &|_| 1.0)` → per-sink `(arrival, wire, cell, slew)`.
3. `spread = max − min` over the root's sink pins (the same sink set
   construction snapshotted — reparents move pins between nets, never
   change the set).
4. Build a **plan**: at most one correction per sink and per leaf net
   per pass (bounds interaction); operators applied in a fixed order;
   whole plan applied, then one parasitics rebuild next pass measures
   the batch.
5. New cells (dummies, split buffers) join `inserted` and are seeded
   at their target position → `legalize_inserted_only` once per pass
   (signature: `(db, tech, &HashSet<CellId>)` — tree.rs:226).

## Operator menu — pick by diagnosis

Each operator maps to a diagnosed term. Implement **only the set the
numbers indict**; record the choice in the results.md entry.

| Diagnosed dominant term | Operator | Mechanism |
|---|---|---|
| dummy-load / fast tail | **dummy insert** | add `cap_scale`-equivalent real pin cap on a below-target leaf net (see below) |
| wire-RC / slow tail | **sink reparent** | move a slow sink pin to a spatially-near leaf net whose mean delay is lower |
| buffer-delay / load | **buffer resize** | swap a buffer's macro to a stronger `buf_list`/`root_buf` member (contingent — see risks) |
| grouping / partition | **construction change** | fall back to weighting the median-bisection partition by estimated RC — *only if* the post-pass cannot reach the bound; this changes `tree.rs` construction and re-opens T2's exact-depth assertion |

### Dummy insert (conditional on diagnosis)

Reference `repair_clock_nets` adds load to *fast* clock nets. Ours:

- Candidate nets: leaf `clknet_*` nets whose mean sink arrival is
  below `median − BALANCE_OUTLIER_TOL_PS`.
- Per net per pass: **one** dummy cell. Master from a small
  `dummy_buf` candidate set ordered by input `cap_rise`
  (`sky130_fd_sc_hd__clkbuf_1` finest … `clkbuf_2`), validated like
  `buf_list` (one non-power in, one non-power out). Default single
  `dummy_buf: clkbuf_1` unless diagnosis shows the cap step is too
  coarse/fine.
- `insert_cell` + `connect_pin` on the **input** pin only; output
  stays unconnected (census rule: output net absent or ≤1 pin ⇒
  `dummy_loads`). Position: leaf-net sink centroid → legalized with
  the pass's inserted cells.
- **Overshoot bound**: estimate the delay shift *before* inserting —
  recompute that one net's `pi_model`/`elmore_ns` with `cap +
  dummy_cap_rise` (cheap: per-net call-time caps, no rebuild) →
  `solve_dmp` → predicted uniform shift `Δ`. Insert only if
  `Δ <= deficit + BALANCE_DUMMY_SLACK_PS`; cap dummies per net at 3.
  No removal API exists, so an overshooting dummy is permanent —
  this estimate is the guard, the next pass's adopt-check the
  backstop.

### Sink reparent (conditional on diagnosis)

For slow sinks (`arrival > median + tol`):

- Candidates: the `K=4` spatially nearest *other* leaf-net drivers
  (Manhattan on legalized positions) whose net-mean arrival is below
  the sink's by `> BALANCE_REPARENT_MARGIN_PS`.
- `connect_pin(sink, target_net)` auto-disconnects from the source
  net (one direction only — `disconnect_pin`+`connect_pin` is the
  move; verify the API order in `design_db.rs`).
- At most one reparent *into* a given net per pass; process slow
  sinks in descending excess, ties by `PinId`.
- Source net loses a load (speeds up), target gains one (slows
  slightly) — direction is known; margin guards oscillation; the
  per-pass adopt-best bounds the rest. Reparents per pass capped at
  `sinks/20`.

### Buffer resize (only if diagnosis indicts buffer-delay term)

Swap `cell_macros`/`cell_lib_ids` on an existing buffer to a stronger
allowed master **only if** pin layouts are identical (same pin names
— verify `clkbuf_*`/`clkbuf_16` pin sets match before relying on it;
otherwise remove+insert is not available ⇒ this operator may be
impossible → record and fall back). Re-legalize after swaps.

### What is deliberately out

- **Extra tree levels / sink splits** — changes depth, breaks the
  depth-balance invariant T2 asserts, adds buffers the census
  didn't budget. Last resort only; if diagnosis demands it, that is
  a construction-time redesign ticket, not this pass.
- **Moving buffers** — legalization already placed them at group
  centroids; post-hoc moves fight the placer.

## Determinism contract

- All collections iterated in sorted order: sinks by `(arrival desc,
  PinId)`; nets by `NetId`; dummy candidates by mean-then-`NetId`.
- No randomness, no wall-clock, no `HashMap` iteration affecting
  output (`BTreeMap` for any keyed accumulation).
- `estimate_placement_parasitics` is already deterministic
  (rayon per-net, index-collected).
- Contract tests unchanged: DEF emit-twice identical;
  `gcd.cts.ours.def` byte-identical **if** adopt-check keeps the
  original (expected — verify with `git diff` after regen; if it
  changed, the pass found a real improvement on gcd → regenerate +
  record, still fine).

## Runtime honesty

Each pass = one full `estimate_placement_parasitics` (all nets,
rayon) + one breakdown (trivial) + legalize. Expect ~0.3–2 s per
pass on picorv32, ≤ `BALANCE_MAX_PASSES` (6) — record the measured
`grus-eda cts` wall time before/after in results.md. If it blows up,
reduce passes or scope parasitics to clock nets (named follow-up,
not silent).

## Report / census updates

- `dummy_loads`: populate from the census rule (inserted cell, no
  net-driving output) — the field exists, currently always `{}`.
- `inserted_instances`: tree buffers + dummies (update the doc
  comment; `clock_subnets`/`def_components` arithmetic in tests
  already derive from it).
- `tree_depth`, `avg_sink_wirelength_um`, `clock_net_wirelength_um`:
  recomputed at end as today (reparents/dummies don't change depth;
  wirelength proxy moves — that's the point).
- No new `CtsReport` fields unless the pass needs to expose stats;
  if added (e.g. `balance_passes`), it's additive and documented.

## Fallback ladder (record which rung was taken)

1. Post-pass operators above → meets bound: done.
2. Post-pass improves but not enough → tighten operator set / more
   passes within runtime budget; re-measure; if still short →
3. Construction-time change: RC-weighted partition or
   `root_buf`-eligible `pick_buffer` — new ticket scope, this pass's
   breakdown becomes its evaluation instrument.
4. Still short → honest named residual with the measured floor
   (e.g. "tree-shape floor ≈ X ps given buf_list/RC model"), floors
   re-pinned, status.md updated. **Never widen a tolerance.**
