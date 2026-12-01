# e5-cts-level-repair — Tests

## Must stay green (regression contract)

- `test_cts_untouched_def_identical` — dummies add components but
  no nets; non-clock DEF byte-identity preserved.
- `test_cts_tree_structure_gcd` — `A`-member assertion accepts
  `clkdmy_` inserted cells; depth/census/subnet invariants
  unchanged; gains `assert!(report.dummy_loads.is_empty())` —
  the `REPAIR_SKIP_NS` path must stay a no-op on gcd (its ~2 ps
  spread never reaches the pass).
- `delay_replay_check` — exact replay on trees that now contain
  dummy loads (the reference tree already proves the walk
  handles them).
- `test_gcd_cts_ours_def_deterministic` — emit-twice
  byte-identical; committed `gcd.cts.ours.def` regenerated iff the
  tree changed, diff reviewed. (Landed: gcd spread 2.15 ps <
  `REPAIR_SKIP_NS` → pass skipped → DEF byte-identical, no
  regeneration needed.)
- `test_cts_def_roundtrip_picorv32` — now exercises `clkdmy_`
  cells end-to-end: unconnected output pin survives
  `write_def_full` → `parse_def` (same shape as reference DEF).
- `cargo test --workspace --profile verify` + `cargo clippy
  --workspace --all-targets -- -D warnings`.

## Test surface the machinery needs (visibility spec)

The repair functions are private to `tree.rs`; the unit tests
live in `mod.rs`'s existing `#[cfg(test)] mod tests` (all CTS
tests do — `tree.rs` has no test module). Commit 2 therefore
includes these visibility changes, all `pub(super)` matching the
`clock_roots`/`balance_clock_trees`/`repair_clock_levels`
precedent:

- `plan_dummies`, `apply_dummy`, `repair_key`,
  `buffer_output_cap`, `is_dummy_cell` → `pub(super)`.
- `DummyInsert` and `DummyCand` structs + fields → `pub(super)`
  (tests read `buffer`/`macro_id`/`net`/`cap_pf`).
- New `pub(super) fn dummy_candidates(tech, lib) ->
  Result<Vec<DummyCand>>` — the candidate validation +
  `cap_rise` resolution block extracted verbatim from
  `repair_clock_levels`' prologue so tests build the identical
  candidate list without running the pass.
- `repair_key` refactored to scalar args
  `repair_key(spread: f32, min_arrival: f32, baseline_spread:
  f32) -> (u8, i64, i64)` — the adopt rule is then testable
  without fabricating a `RootMeasure` (which wraps
  `ClockPinDelays`). Call sites pass `m.spread, m.min_arrival`.
- `plan_dummies` gains `scope_nets: &BTreeSet<NetId>`
  (`repair.md` "Per-root scoping").
- `delay.rs`: `buffer_shape` is already `pub(crate)` — add it to
  the tests' existing `use super::delay::{…}`; `sink_cap_rise`
  likewise if a test needs raw per-pin caps.
- `RootMeasure`/`measure_root` stay private: tests obtain a
  root's scope net set directly via `clock_pin_delays`
  (`roots[0]` only — already imported, along with
  `estimate_placement_parasitics`, `WireRc`, `clock_roots`).
- Test helper `cts_inserted_cells(db) -> HashSet<CellId>`:
  cells named `clkbuf_*`/`clkdmy_*` — the only prefixes the
  constructor and repair mint; doc-comment that this is how
  tests reconstruct the `inserted` set `run_cts` keeps internal.

## New unit tests (commit 2)

All deterministic, no STA run required beyond fixture load +
`run_cts` (gcd) — each is prove-it-red per AGENTS §7.7 (break
listed at the end).

### `test_cts_repair_key` — adopt-rule ordering (pure)

`repair_key` returns `(u8, i64, i64)`; assert tuple ordering:

- **Level first**: same admissible spread, higher `min_arrival`
  → strictly smaller key.
- **Guard boundary**: `spread == baseline + SPREAD_GUARD_NS`
  exactly → admissible (first element 0); `+ 1e-4 ns` beyond →
  inadmissible (first element 1).
- **Guard dominates level**: an inadmissible state with *higher*
  `min_arrival` still loses to an admissible one with lower.
- **Spread tie-break**: equal admissibility + equal
  `min_arrival` → lower spread wins.
- Use deltas ≥ 1e-4 ns — the key quantizes `×1e6` (fs units), so
  ps-scale differences are exact.

### `test_cts_plan_dummies_gcd` — planner on the raw tree

Fixture: gcd `run_cts` output — repair skipped by
`REPAIR_SKIP_NS`, so `plan_dummies` sees the untouched post-§2.8
imbalance. `inserted` via `cts_inserted_cells`; `scope` =
`clock_pin_delays(…, &[roots[0]], …).nets`.

- **Guaranteed non-empty plan**: if the fixture's natural plan
  is empty, manufacture a deficit — `connect_pin` one
  lib-mapped non-driver cell input pin onto the output net of
  the sibling-group member with max `buffer_output_cap`
  (recomputed in-test via `pub(super)` helper + `buffer_shape`);
  every other member becomes deficient by ≈ that pin's cap
  (> `DUMMY_MIN_DEFICIT_PF`). Assert the plan then covers that
  group. (Any positive pin cap exceeds the 0.5 fF threshold.)
- **Well-formedness**: every `DummyInsert` — `buffer ∈
  inserted`, `buffer_shape(db, tech, buffer).is_some()`,
  `db.net_driver(ins.net)` is a pin of `ins.buffer` (the dummy
  joins the buffer's own output net), `ins.macro_id ∈
  candidates`.
- **Caps respected**: ≤ `MAX_DUMMIES_PER_NET_PER_PASS` inserts
  per output net, ≤ `MAX_DUMMIES_PER_PASS` total; picks respect
  `DUMMY_OVERSHOOT_PF` (each chosen `cap_pf ≤ remaining +
  overshoot` — recompute per-buffer remaining deficit in-test).
- **Determinism**: two `plan_dummies` calls on the same db →
  identical `Vec` (compare `(buffer, macro_id, net)` triples).
- **Self-limiting / convergence**: on picorv32's *post-repair*
  db (6 dummies already landed), `plan_dummies` returns empty —
  pass-1 caps counted toward `output_cap`, deficits resolved.
  *(Landed as its own test `test_cts_plan_dummies_picorv32` —
  the post-repair db needs a second `run_cts` fixture, too heavy
  to fold into the gcd test.)* If a straggler remains, assert
  instead that every entry's deficit ≤ `DUMMY_MIN_DEFICIT_PF +
  DUMMY_OVERSHOOT_PF` and record which in results.md.

### `test_cts_plan_dummies_scope` — per-root filter (the review fix)

Same gcd fixture; proves the `scope_nets` filter is load-bearing:

- **Empty scope** → empty plan (vacuous-truth guard: the filter
  is the only thing standing between "plan everything" and
  "plan nothing").
- **Single-group scope** → plan contains only inserts whose
  buffer's input-pin net == that one parent net. Construct: take
  a sibling group from the full-scope plan (group buffers by
  `buffer_shape` input-pin net), scope = `{parent_net}`; assert
  every returned insert's buffer has `pin_nets[in_pin] ==
  parent_net`, and the group's inserts equal the full-scope
  plan's entries for that group (per-group ideals are
  independent, so picks are identical).
- **Full scope == root scope** on single-clock gcd/picorv32:
  `scope = delays.nets` vs `scope = all db nets` → identical
  plans (documents that scoping is a no-op today and only bites
  on multi-clock).

Prove-it-red: delete the scope filter → empty-scope and
single-group-scope tests go red.

### `test_cts_apply_dummy` — insert shape

On a db clone (gcd fixture): take one `DummyInsert` from
`plan_dummies` (or construct one literally — fields are
`pub(super)`), call `apply_dummy(&mut db, &tech, &lib, &ins,
"clkdmy_0_clk", &mut inserted)`:

- New cell exists, name as given, `inserted` contains it.
- `is_dummy_cell(db, tech, cell)` → true; `buffer_shape(...)` →
  `None` (output unconnected).
- Input pin's `pin_nets` == `ins.net`; output pin's `pin_nets` is
  `None`.
- `db.cell_x_dbu/y_dbu` == the deficient buffer's position
  (pre-legalization seed).
- **Cap delta**: `buffer_output_cap` of the buffer's output pin
  before vs after ≈ the picked candidate's `cap_pf` (the dummy's
  Liberty input `cap_rise`) within float epsilon — proves the
  dummy actually loads the net it claims to.

Prove-it-red: `connect_pin` the output too → `is_dummy_cell` /
`buffer_shape` assertions and the census partition go red.

## Dummy-census assertions (commit 2)

`test_cts_census_picorv32` gains — macro names are shared between
tree buffers and dummy candidates (`clkbuf_1` is both), so the
assertion is at **cell level**, exactly as the design specifies:

```rust
let dummy_total: usize = report.dummy_loads.values().sum();
assert!(dummy_total > 0,
        "picorv32 level repair must land dummy loads");
let clkdmy_cells: Vec<CellId> = (0..db.num_cells())
    .map(|i| CellId(i as u32))
    .filter(|&c| db.strings
        .resolve(db.cell_names[c.0 as usize]).starts_with("clkdmy_"))
    .collect();
assert_eq!(clkdmy_cells.len(), dummy_total,
    "every clkdmy_ cell is dummy-censused; none leaks into tree_buffers");
assert_eq!(
    report.tree_buffers.values().sum::<usize>() + dummy_total,
    report.inserted_instances,
    "tree_buffers + dummy_loads partition inserted_instances"
);
// every clkdmy_ cell is_dummy_cell-classified (spot check all):
for &c in &clkdmy_cells { assert!(is_dummy_cell(&db, &tech, c)) }
```

(Exact iteration style is implementation's choice; the three
assertions — non-empty, `clkdmy_` count == `dummy_loads` total,
partition equality — are the contract.)

Prove-it-red: `plan_dummies` → `Vec::new()` (or `apply_dummy`
skipped) → `dummy_total > 0` goes red; `is_dummy_cell` made to
accept connected outputs → census partition / cell-level checks
go red.

## Measurement gates (commit 2, recorded in results.md)

Landed values in parentheses — the gates are the criteria, the
parenthesized numbers are what was measured:

- **Criterion 1 (skew)**: picorv32 spread must stay within
  `max(25 ps, 25%)` of ref 36.209 ps — landed 42.251 ps
  (guard traded ~4 ps of spread for level, inside the 5 ps
  adopt guard). gcd ~2.15 ps unchanged (pass skipped).
- **Criterion 2 (insertion delay)**: picorv32 max insertion must
  stay ≤ ref 0.793474 ns — landed 0.767281 ns, ~26 ps headroom
  remaining.
- **Criterion 3**: before/after per-endpoint fields — worst abs
  slack (`mem_wdata[11].max_slack_ns` 72.5 → **59.9 ps**),
  `tns_max` (2.52 → 2.36 ns), `min_req`/`min_arr` clusters;
  floors re-pinned downward-with-lineage only, except the
  accepted `arr_abs_ns` 0.095 → 0.096 (`_1145x` engine-axis
  drift, same class as the `slack_abs_ns` precedent).
- **Informational**: buffer census (`tree_buffers` 230 +
  `dummy_loads` 6 = `inserted_instances` 236 on picorv32 vs ref
  253), `def_components`, `def_signal_nets`, HPWL proxies,
  `grus-eda cts` wall time before/after.

## Honest-outcome branches (pre-registered; outcome recorded)

- **Full/partial close** — *this is what landed*: fields
  improved, floors re-pinned down/held, residual named (~28 ps
  mean level gap remains — equalization is self-limiting;
  `_1145x` engine axis out of scope).
- **Mechanism works, criterion-3 flat** — not the outcome; Q2
  showed req fields ~fully clock-explained, and the repair
  moved them as predicted.
- **Criterion-2 conflict** — did not trigger: insertion stayed
  ~26 ps inside the bound; the adopt guard + skip threshold
  remain the levers if a future design pushes level into
  criterion-2 headroom.
