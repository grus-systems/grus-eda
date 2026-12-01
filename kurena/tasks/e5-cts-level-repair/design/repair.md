# e5-cts-level-repair — Level repair mechanism

Chosen **after** the diagnosis entry lands (see `diagnosis.md`).
This document specifies the `repair_clock_levels` pass: physical
model, algorithm, per-root scoping, interaction with the
constructor and §2.8, determinism, cost model.

**Revision 2** (review feedback): added §"Per-root scoping" — the
unscoped `plan_dummies` could let one clock root's adopt commit
dummy inserts on another root's tree; added the unit-test surface
this machinery requires (`tests.md`). Names below match the landed
implementation (`buffer_output_cap`, `plan_dummies`, `apply_dummy`,
`repair_key`, `DummyInsert`, `DummyCand`).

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
as-is and returns `RootMeasure { delays, sinks, spread,
min_arrival, median_arrival }`:

```
let initial = measure_root(…)?;                 // skips cell-driven
                                               // roots, <2 sinks, and
                                               // spread <= REPAIR_SKIP_NS
let baseline_spread = initial.spread;
let initial_key = repair_key(initial.spread, initial.min_arrival,
                             baseline_spread);
let scope = &initial.delays.nets;               // this root's tree nets —
                                               // pass-invariant (dummies
                                               // add cells, never nets)
let mut best_key = initial_key;
let mut best_db = db.clone();
let mut best_inserted = inserted.clone();
let mut trial = db.clone();
let mut trial_inserted = inserted.clone();
let mut dctr = 0usize;
for _pass in 0..REPAIR_MAX_PASSES {               // ≤ 6, same as §2.8
    let plan = plan_dummies(&trial, tech, lib, sdc, scope,
                            &trial_inserted, &candidates);
    if plan.is_empty() { break }
    // Any apply/legalize/measure failure abandons this root's
    // repair only — the §2.8 result stands.
    let mut failed = false;
    for ins in &plan {
        let name = format!("clkdmy_{dctr}_{root_name}");
        dctr += 1;
        if apply_dummy(&mut trial, tech, lib, ins, &name,
                       &mut trial_inserted).is_err()
        {
            failed = true;
            break;
        }
    }
    if failed
        || legalize_inserted_only(&mut trial, tech, &trial_inserted)
            .is_err()
    {
        break;
    }
    let Ok(m) = measure_root(&trial, tech, lib, sdc, rc, root,
                             &trial_inserted) else { break };
    let key = repair_key(m.spread, m.min_arrival, baseline_spread);
    if key < best_key {
        best_key = key;
        best_db = trial.clone();
        best_inserted = trial_inserted.clone();
    }
}
if best_key < initial_key { *db = best_db; *inserted = best_inserted; }
```

Any per-pass failure (plan/apply/legalize/measure error) abandons
that root's repair only — the §2.8 result stands, same refusal
posture as `balance_clock_trees`.

Constants (as landed): `REPAIR_MAX_PASSES = 6`,
`REPAIR_SKIP_NS = 0.015` (15 ps — gcd's ~2 ps exits here),
`SPREAD_GUARD_NS = 0.005`, `DUMMY_MIN_DEFICIT_PF = 0.0005`,
`DUMMY_OVERSHOOT_PF = 0.001`, `MAX_DUMMIES_PER_NET_PER_PASS = 3`,
`MAX_DUMMIES_PER_PASS = 64`.

`DUMMY_CANDIDATES` is a fixed-order const —
`[clkbuf_1, clkbuf_2, clkbuf_4, clkbuf_8, clkbuf_16, clkinv_2,
inv_6]` — resolved up front by `dummy_candidates(tech, lib)` into
`Vec<DummyCand { macro_id, cap_pf }>` under the same loud-error
rule as `buf_list` (each must exist in the tech DB with exactly
one non-power input and output; input-pin `cap_rise` from the
Liberty cell, unmapped lib → 0 → never picked). `clkdlybuf*`
excluded (multi-pin/non-buffer shape). The `clkbuf` family gives
fine granularity; `clkinv_2`/`inv_6` cover large deficits the way
the reference's mix did.

### `buffer_output_cap` computation

For each buffer-shaped inserted cell `B` (the `buffer_shape`
predicate from `delay.rs` — 1 non-power in / 1 non-power out,
output connected): `buffer_output_cap(out_pin)` = Σ over
non-driver member pins of the net `out_pin` drives of that pin's
input capacitance via `sink_cap_rise` with identity `cap_scale`:

- cell pin with `pin_lib_pins` → Liberty `cap_rise`;
- port non-driver pin → `sdc.output_load_pf` (same arm as
  `sink_cap_rise`);
- unmapped pin → 0.

**Wire caps excluded** — mirrors upstream's `// TODO: include wire
caps?`. Named limitation; leaf-net wire cap is small vs pin caps
and including it would couple the equalization to placement
estimates asymmetrically.

Dummy input pins already on the net count automatically (they are
non-driver members with lib pins) → self-limiting across passes.

### Sibling grouping and `plan_dummies`

Group buffer-shaped inserted cells by the `NetId` of their input
pin's net (the parent net), **restricted to the repaired root's
tree nets** — see "Per-root scoping" below. For each group with
≥ 2 members: `ideal = max(buffer_output_cap)`; each member's
`deficit = ideal − cap`. The root buffer's input sits alone on
the port net → group of 1 → never deficient. Register clock pins
on leaf nets are not buffer inputs → never group members
(matches upstream).

Per deficient buffer per pass (`plan_dummies` → `Vec<DummyInsert
{ buffer, macro_id, net }>`):

- `deficit > DUMMY_MIN_DEFICIT_PF` (0.5 fF — below the smallest
  useful candidate, filters float noise only).
- Greedy picks while `remaining > 0`: each pick = candidate
  minimizing `|cap − remaining|` subject to `cap ≤ remaining +
  DUMMY_OVERSHOOT_PF`, candidate order breaking exact ties;
  at most `MAX_DUMMIES_PER_NET_PER_PASS` per net. No fitting
  candidate → residual left for the next pass's re-measure;
  structural leftovers below `clkbuf_1` cap are accepted and
  named.
- All picks across groups are ranked `deficit desc, then
  CellId, then pick seq` and capped at `MAX_DUMMIES_PER_PASS`.

### `apply_dummy`

Per planned insert, in plan order:

- `insert_cell("clkdmy_<dctr>_<root_name>", macro_id, …)` — own
  counter per root, distinct namespace from `clkbuf_<ctr>`;
  `root_name` is the root net's name.
- Seed position = the deficient buffer's current `(x, y)` —
  deterministic, near the net it loads; `legalize_inserted_only`
  then moves it like any inserted cell (dummies are in
  `inserted`).
- `connect_pin(dummy_input_pin, ins.net)` — input joins the
  buffer's output net (the `clknet` it loads); **output left
  unconnected** → `is_dummy_cell` classifies it (1-in/1-out,
  output dangling or driving ≤1-pin net), `buffer_shape` rejects
  it (output has no net) → the delay walk treats the input as a
  terminal sink pin, excluded from `is_clock_sink` because the
  cell is in `inserted`. Exactly the reference DEF's shape.
- No `create_net` — unconnected output needs none (ref DEF
  precedent; `write_def_full`/`parse_def` already round-trip it).
- Returns the new `CellId`; the cell is added to the passed
  `inserted` set inside `apply_dummy`.

### Adopt rule — `repair_key`

```
key = (spread <= baseline_spread + SPREAD_GUARD_NS ? 0 : 1,
       -(min_arrival * 1e6) as i64,
       (spread * 1e6) as i64)
adopt trial iff key(trial) < key(best)   // strict
```

Concretely: among measured states whose spread stays within 5 ps
of the post-§2.8 baseline, maximize `min_arrival` (the level
floor — raising the fastest sinks is exactly the repair goal);
tie-break lower spread; a strict spread improvement is always
admissible. If no trial beats the baseline key, `*db` keeps the
§2.8 result — a no-op is an honest outcome, not a failure.

`REPAIR_SKIP_NS`: skip the whole pass when baseline spread is
already ≤ 15 ps (gcd's ~2 ps → skipped, zero cost, zero DEF
diff — protects `gcd.cts.ours.def` byte-identity; measured:
`dummy_loads: {}`, all gcd floors unchanged).

The key is a pure function of `(spread, min_arrival,
baseline_spread)` — scalar args, no `RootMeasure` — so the adopt
rule is unit-testable without a measurement fixture (tests.md).

## Per-root scoping

**The defect (latent, named by review).** `plan_dummies` iterates
every `inserted` buffer-shaped cell in the whole db. Sibling
groups cannot span roots — they key on input-pin nets, and nets
belong to exactly one tree — but the *plan* aggregates deficits
across **all** roots' trees while `measure_root`/`repair_key`
judge only the `root` under repair. On a multi-clock design,
root A's pass would `apply_dummy` onto root B's buffers; if A's
key improved, `*db = best_db` would commit those B-tree inserts
without B's adopt check ever running — and B's later baseline
would already contain them. No committed fixture has more than
one design clock, so this is latent, not observed — but it must
not silently corrupt a future multi-clock run.

**The fix.** Scope planning to the repaired root's tree:

- `measure_root` already computes `RootMeasure.delays.nets` —
  the `BTreeSet<NetId>` of every net whose canonical driver the
  single-root `clock_pin_delays` walk reached: the root net plus
  all `clknet_*` of *this* tree only (the walk is seeded with
  `std::slice::from_ref(root)`). That is exactly the scope.
  The field's `#[cfg_attr(not(test), allow(dead_code))]` comes
  off — production code now reads it.
- `plan_dummies` gains `scope_nets: &BTreeSet<NetId>`; a buffer
  enters consideration only when its **input pin's net** is in
  scope — the same net that keys its sibling group (a tree
  buffer's output net is same-tree by construction, so input-net
  membership is the complete test). The scope is computed once
  per root from `initial.delays.nets` and reused across passes —
  pass-invariant because dummy inserts add cells, never nets.
- With scoped planning, a trial's mutations touch only the
  repaired root's nets, so the wholesale `*db = best_db` commit
  cannot carry unmeasured changes into another root's tree.

**Code-comment contract.** `plan_dummies`' doc comment states the
invariant: *scope_nets must be the repaired root's tree nets —
planning outside the scope would let one root's adopt commit
another root's mutations.* `repair_clock_levels`' comment notes
that `legalize_inserted_only` remains global (below).

**Residual even after scoping — named, not fixed:**

- `legalize_inserted_only` legalizes **all** `inserted` cells
  (shared placement grid). Root A's dummies can in principle
  shift root B's buffer positions; the effect is bounded by
  Abacus gap-filling and B's own repair pass re-measures
  afterward. Same exposure class as any shared-placement
  interaction; unexercised — no multi-clock fixture exists.
- Scoping is verified by unit test only (empty-scope and
  single-group-scope cases in `tests.md`); there is no e2e
  multi-clock CTS design to prove it on. Named in
  `docs/e5-cts.md` §5.

Considered and rejected: skipping repair entirely when
`roots.len() > 1` — a guard that disables a correct-per-root
pass on a whole design class; scoping costs one set-membership
filter and keeps the feature honest on multi-clock designs.

## Interaction with constructor and §2.8

- **Constructor**: untouched. Tree depth, buffer count, partition,
  naming all as today. Repair is strictly post-build.
- **§2.8 `balance_clock_trees`**: runs first, unchanged. Its
  retargets alter child input caps → parent `output_cap` values →
  repair sees the *final* macro mix (correct ordering: repair must
  measure caps after retargets settle). Repair's adopt guard uses
  §2.8's output spread as baseline — criterion 1 is protected by
  construction.
- **Census**: `tree_buffers` excludes `is_dummy_cell`-shaped
  cells so dummies land only in `dummy_loads`;
  `inserted_instances`, `def_components`, DEF emit all flow
  through existing paths. `clock_subnets + dummy_loads ==
  inserted_instances` is asserted in tests.
- **T2 structure test**: `clkdmy_` cells put `A`-named input pins
  on clknet members; the existing assertion accepts both
  `clkbuf_` and `clkdmy_` inserted cell names.
- **Delay replay**: dummy input pins are walk terminals; replay
  stays exact. `delay_replay_check` stays green on the new trees
  (it validates against STA's own numbers, so any mismatch is a
  real bug, not tolerance).

## Determinism

- All iteration sorted: sibling groups via `BTreeMap<NetId,…>`,
  deficits sorted `(deficit desc, CellId, pick seq)`, candidates
  fixed-order with index tie-break.
- Float caps: sums in `net_pins` order (deterministic); the same
  epsilon rules everywhere.
- Sequential `dctr` counter per root; cell names unique by
  construction (`insert_cell` errors on dup — a dup would be a
  bug, not silent).
- Legalization is the existing deterministic `legalize_inserted_only`.
- Contract tests: emit-twice byte-identical DEF, committed
  `gcd.cts.ours.def` diff review, `test_cts_untouched_def_identical`
  (dummies add no nets → unaffected).

## Cost model

Per pass = 1 parasitics rebuild + 1 `clock_pin_delays` walk +
O(pins) cap computation + ≤ `MAX_DUMMIES_PER_PASS` inserts + 1
legalize — same shape as a §2.8 pass (~sub-second on picorv32;
§2.8's ≤6 passes already fit the runtime budget). Early exits:
skip threshold, empty plan, adopt convergence. Measured on
picorv32: 6 inserts total across the pass loop (3×`clkbuf_1`,
3×`clkbuf_16`), `cts::` suite 28/28 in ~5 s `--profile verify`
including the diagnosis tests — details in `docs/results.md`.

## Named limitations / residuals (pre-registered)

- Wire caps excluded from `outputCap` (upstream parity).
- Level repair is bounded by real cap imbalance — measured:
  ~9 ps of the ~37 ps mean level gap bought; the remaining
  ~28 ps needs a different operator (uniform level padding cannot
  move slack fields — same-clock launch/capture shift together —
  or a construction-time sizing change). Named in results.md.
- Multi-clock: planning is per-root scoped (above); global
  legalization interaction + unit-test-only verification named.
- `_1145x`/`_0998x` reset-launched engine axis: out of scope,
  unchanged (~95 ps worst field; `arr_abs_ns` re-pin accepted).
- Overshoot below `clkbuf_1` granularity or beyond
  `DUMMY_OVERSHOOT_PF` is left as residual deficit — accepted,
  small.
