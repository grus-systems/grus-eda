# e5-cts-level-repair — Level repair mechanism

Chosen **after** the diagnosis entry lands (see `diagnosis.md`).
This document specifies the `repair_clock_levels` pass: physical
model, algorithm, interaction with the constructor and §2.8,
determinism, cost model.

## Physical model

**What "level shift" is.** Every clock pin's insertion delay is
`seed(port→root) + Σ buffer arcs + Σ wire Elmore`. Our tree's
per-pin arrivals sit ~36 ps below the reference's *uniformly* —
the shape (spread 38.3 vs 36.2 ps) is already matched by §2.8, the
level is not. "Fast sinks need more delay" is the repair
requirement.

**Why dummy loads are the right instrument.** A dummy cell is a
real library cell (input pin on the clock net, output dangling)
whose input capacitance loads the driving buffer's output net.
Adding cap to a net raises the *driver's* arc delay (NLDM
load-dependent) and its wire Elmore — every sink downstream of
that driver arrives later by the same amount. It is:

- **bounded** — the added delay is a measured function of added
  cap, not an open-ended detour;
- **local** — one net, one subtree, no topology change;
- **monotone-ish** — caps only add delay; overshoot is the only
  failure mode and is bounded by candidate selection + adopt rule;
- **exactly what the reference did** — 56 dummy cells on leaf
  `clknet_*__leaf_clk` nets, outputs dangling, input `A` on the
  leaf net.

**The reference algorithm (semantics, re-implemented).** OpenROAD
TritonCTS `writeDummyLoadsToDb`/`computeIdealOutputCaps`
(`src/cts/src/TritonCTS.cpp`, BSD-3 — semantics only, our own
code):

1. `outputCap(buffer)` = Σ input-pin caps of the sinks on the net
   the buffer drives (pin caps only; wire caps are a `// TODO` in
   upstream — we mirror that, named limitation).
2. Sibling group = clock buffers whose input pins share one parent
   net. `idealOutputCap` = **max** `outputCap` among siblings.
3. Every sibling below ideal gets a dummy on **its own output net**,
   sized to `ideal − outputCap` (`findBestDummyCell` picks the
   candidate minimizing |inputCap − deltaCap|).

Effect: within each sibling group all buffers end at max-cap →
their arc delays equalize at the *high* end → sibling subtree
arrivals compress upward. This reduces skew contributors AND
raises the level of every deficient (fast) subtree — bounded by
the actual imbalance, self-limiting (dummies' own caps count in
the next pass's `outputCap`), no external target needed.

Note: upstream only equalizes *buffer* siblings — leaf nets'
register sinks are not buffers, so no ideal is computed there.
But a *leaf buffer* is itself a sibling (its input sits on a
level-above net), and its output net IS the leaf net — which is
why all 56 reference dummies landed on `__leaf_clk` nets. Our
mapping reproduces this exactly.

## Algorithm — `repair_clock_levels`

Placement in `run_cts` (tree.rs), after `balance_clock_trees`:

```
build tree → legalize → verify_legality          (unchanged)
→ balance_clock_trees                            (§2.8, unchanged)
→ repair_clock_levels(db, tech, lib, sdc, cfg, &mut inserted)  # NEW
→ verify_legality (re-check)
→ report + DEF emit                              (unchanged paths;
                                                 dummy_loads populated,
                                                 tree_buffers excludes
                                                 dummy-shaped cells)
```

Per clock root (loop mirrors `balance_clock_trees`), on a clone —
`measure_root(db, tech, lib, sdc, rc, root, inserted)` is reused
as-is:

```
let initial = measure_root(…)?;                 // RootMeasure:
                                               // delays, sinks, spread,
                                               // min_arrival, median_arrival
let baseline_spread = initial.spread;
if baseline_spread <= REPAIR_SKIP_NS { return }   // already tight → skip
let mut trial = db.clone();
let mut best_db = trial.clone();
let mut best_key = adopt_key(&initial);
for pass in 0..REPAIR_MAX_PASSES {               // ≤ 6, same as §2.8
    let plan = plan_dummies(&trial, tech, lib, sdc, root, cfg)?;
    if plan.is_empty() { break }
    apply_dummies(&mut trial, plan, …)?;         // insert + connect
    legalize_inserted_only(&mut trial, tech, &inserted)?;
    let m = measure_root(&trial, tech, lib, sdc, rc, root, &inserted)?;
    if adopt_key(&m) < best_key {                // see Adopt rule
        best_key = adopt_key(&m);
        best_db = trial.clone();
    }
}
if best_key < adopt_key(&initial) { *db = best_db; }
```

### `output_cap(cell)` computation

For each buffer-shaped inserted cell `B` (same `buffer_shape`
filter §2.8 uses — 1 non-power in / 1 non-power out, both
connected): `output_cap(B)` = Σ over non-driver member pins of
`B`'s output net of that pin's input capacitance:

- cell pin with `pin_lib_pins` → Liberty `cap_rise` (reuse the
  `sink_cap_rise` lookup; export a `pin_cap_rise` helper from
  delay.rs or replicate the ~10-line match in tree.rs — pick one,
  don't duplicate);
- port non-driver pin → `sdc.output_load_pf` (same arm as
  `sink_cap_rise`);
- unmapped pin → 0 (consistent with `pick_buffer`'s max_cap rule).

**Wire caps excluded** — mirrors upstream's `// TODO: include wire
caps?`. Named limitation; leaf-net wire cap is small vs pin caps
and including it would couple the equalization to placement
estimates asymmetrically.

Dummy input pins already on the net count automatically (they are
non-driver members with lib pins) → self-limiting across passes.

### Sibling grouping

Group buffer-shaped inserted cells by the `NetId` of their input
pin's net (the parent net). For each group with ≥ 2 members:
`ideal = max(output_cap)`; each member's `deficit = ideal −
output_cap`. The root buffer's input sits alone on the port net →
group of 1 → never deficient. Register clock pins on leaf nets are
not buffer inputs → never group members (matches upstream).

### Dummy planning (`plan_dummies`)

- `deficit > DUMMY_MIN_DEFICIT_PF` (0.0005 pF ≈ 0.5 fF — below the
  smallest useful candidate, filters float noise only).
- Candidate masters: internal const `DUMMY_CANDIDATES` ordered by
  measured input `cap_rise`: `[clkbuf_1, clkbuf_2, clkbuf_4,
  clkbuf_8, clkbuf_16, clkinv_2, inv_6]` — all 1-in/1-out
  non-power shape (validated against tech DB at `run_cts` start,
  same loud-error rule as `buf_list`). clkbuf family gives fine
  granularity (2.2 fF steps); `clkinv_2`/`inv_6` cover large
  deficits the way the reference's mix did. `clkdlybuf*` excluded
  (multi-pin/non-buffer shape).
- Per deficient buffer per pass: greedily add candidates while
  `remaining_deficit > 0`, each pick = candidate minimizing
  |cap − remaining| subject to `cap ≤ remaining +
  DUMMY_OVERSHOOT_PF` (1 fF); at most `MAX_DUMMIES_PER_NET_PER_PASS`
  (3) per net. If no candidate fits within overshoot, leave the
  residual — next pass re-measures; structural leftovers below
  `clkbuf_1` cap are accepted and named.
- Global per-pass cap `MAX_DUMMIES_PER_PASS` (64) ranked by
  `deficit desc, then CellId` — bounds runtime and DEF growth;
  picorv32 estimate ~100–200 total dummies across passes, inside
  the census bound (verify; tighten `DUMMY_MIN_DEFICIT_PF` or the
  per-net cap if it exceeds — tuning point, not a redesign).

### Dummy application (`apply_dummies`)

Per planned insert, in plan order:

- `insert_cell("clkdmy_<dctr>_<root>", macro_id, …)` — own counter
  per root, distinct namespace from `clkbuf_<ctr>`.
- Seed position = the deficient buffer's current `(x, y)` —
  deterministic, near the net it loads; `legalize_inserted_only`
  then moves it like any inserted cell (dummies are in `inserted`).
- `connect_pin(dummy_input_pin, child_output_net)` — input joins
  the existing clknet; **output left unconnected** →
  `is_dummy_cell` classifies it (1-in/1-out, output dangling),
  `buffer_shape` rejects it (output has no net) → the delay walk
  treats the input as a terminal sink pin, excluded from
  `is_clock_sink` because the cell is in `inserted`. Exactly the
  reference DEF's shape.
- No `create_net` — unconnected output needs none (ref DEF
  precedent; `write_def_full`/`parse_def` already round-trip it).

### Adopt rule

```
key(m) = (spread_admissible ? 0 : 1, -(min_arrival * 1e6) as i64,
          (spread * 1e6) as i64)
adopt trial iff key(trial) < key(best) AND trial.spread <=
             baseline_spread + SPREAD_GUARD_NS (5 ps)
```

Concretely: among measured states whose spread stays within 5 ps of
the post-§2.8 baseline, maximize `min_arrival` (the level floor —
raising the fastest sinks is exactly the repair goal); tie-break
lower spread; a strict spread improvement is always admissible.
If no trial beats the baseline key, `*db` keeps the §2.8 result —
a no-op is an honest outcome, not a failure.

`REPAIR_SKIP_NS`: skip the whole pass when baseline spread is
already ≤ ~15 ps (gcd's ~2 ps → skipped, zero cost, zero DEF
diff — protects `gcd.cts.ours.def` byte-identity unless dummies
are genuinely needed; if gcd's ~9.5 ps `min_req` cluster wants
repair anyway, lower the skip after measuring — decision recorded
in results.md).

## Interaction with constructor and §2.8

- **Constructor**: untouched. Tree depth, buffer count, partition,
  naming all as today. Repair is strictly post-build.
- **§2.8 `balance_clock_trees`**: runs first, unchanged. Its
  retargets alter child input caps → parent `output_cap` values →
  repair sees the *final* macro mix (correct ordering: repair must
  measure caps after retargets settle). Repair's adopt guard uses
  §2.8's output spread as baseline — criterion 1 is protected by
  construction.
- **Census**: `tree_buffers` currently counts every `inserted`
  cell by macro — fix to exclude `is_dummy_cell`-shaped cells so
  dummies land only in `dummy_loads`. `inserted_instances`,
  `def_components`, DEF emit all flow through existing paths.
- **T2 structure test**: `clkdmy_` cells put `A`-named input pins
  on clknet members; the existing assertion requires cell names
  `starts_with("clkbuf_")` — update to also accept `clkdmy_`
  (inserted clock cells, dummy or buffer — the invariant
  "A-member ⇒ inserted CTS cell" is preserved).
- **Delay replay**: dummy input pins are walk terminals; replay
  stays exact. `delay_replay_check` must stay green on the new
  trees (it validates against STA's own numbers, so any mismatch
  is a real bug, not tolerance).

## Determinism

- All iteration sorted: sibling groups via `BTreeMap<NetId,…>`,
  deficits sorted `(deficit desc, CellId)`, candidates fixed-order.
- Float caps: sums in `net_pins` order (deterministic); comparisons
  use the same epsilon everywhere.
- Sequential `dctr` counter per root; cell names unique by
  construction (`insert_cell` errors on dup — a dup would be a bug,
  not silent).
- Legalization is the existing deterministic `legalize_inserted_only`.
- Contract tests: emit-twice byte-identical DEF, committed
  `gcd.cts.ours.def` diff review, `test_cts_untouched_def_identical`
  (dummies add no nets → unaffected).

## Cost model

Per pass = 1 parasitics rebuild + 1 `clock_pin_delays` walk +
O(pins) cap computation + ≤ `MAX_DUMMIES_PER_PASS` inserts + 1
legalize — same shape as a §2.8 pass (~sub-second on picorv32;
§2.8's ≤6 passes already fit the runtime budget). Early exits: skip
threshold, empty plan, adopt convergence. Expected +1–3 passes on
picorv32 (deficits are structural, mostly resolved in pass 1–2),
0 on gcd if skip holds. `grus-eda cts` wall time measured before/
after in results.md — must stay practical (current e2e ~5 s; budget
+~50%).

## Named limitations / residuals (pre-registered)

- Wire caps excluded from `outputCap` (upstream parity).
- Level repair is bounded by real cap imbalance — if diagnosis
  shows criterion-3 needs more than equalization buys, the
  residual is named (likely candidates: ref's different buffer
  count/positions → wire-term shape; engine slew terms).
- `_1145x`/`_0998x` reset-launched engine axis: out of scope,
  unchanged.
- Overshoot below `clkbuf_1` granularity or beyond
  `DUMMY_OVERSHOOT_PF` is left as residual deficit — accepted,
  small.
