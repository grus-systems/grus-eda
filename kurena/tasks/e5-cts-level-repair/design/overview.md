# e5-cts-level-repair — Overview

E5 follow-up to `cts-pin-balance` (`v0.17.2`). Criterion 1 (skew) is
closed — picorv32 spread **38.343 ps** vs reference **36.209 ps**,
inside `max(25 ps, 25%)`. What `docs/e5-cts.md` still names:

- **Per-pin level shift.** Our insertion-delay range is
  0.719–0.758 ns vs reference 0.758–0.794 ns; the whole distribution
  sits ~36 ps low. Worst per-pin clock-latency diff ~68 ps at the
  fast end (`clknet_50_clk` sinks). The §2.8 retarget pass already
  proved the skew *shape* is reachable; the *level* is not.
- **Criterion-3 endpoint fields** still outside their floors:
  worst abs slack `mem_wdata[11].max_slack_ns` 72.5 ps
  (`PICORV32_CTS.slack_abs_ns = 0.073`), `tns_max` diff 2.52 ns
  (`tns_abs_ns = 2.6`). gcd: 42/424 fields, all `min_req` (~9.5 ps
  early) + 6 `min_arr`, `GCD_CTS.arr_abs_ns = 0.016`.
- **Dummy-load repair unimplemented.** `dummy_loads` is always `{}`;
  the reference DEF carries 56 real dummy cells on leaf clock nets.

Out of scope (named, not fixed): the `_1145x`/`_0998x`
`resetn`-launched engine axis (≤ ~94 ps, E3.5 cell-stage regime —
`docs/e5-cts.md` §6 decomposition already attributes it to the
engine, not the tree).

**Revision 2** (design-review feedback, both mediums addressed):

1. `tests.md` commit-2 coverage was mostly unspecified — it now
   names the unit tests (`test_cts_repair_key`,
   `test_cts_plan_dummies_gcd`, `test_cts_plan_dummies_scope`,
   `test_cts_apply_dummy`), the exact `test_cts_census_picorv32`
   dummy assertions, the `pub(super)` visibility/refactor surface
   they need, and the prove-it-red breaks per AGENTS §7.7.
2. `plan_dummies` had no per-root scoping — `repair.md` gains a
   "Per-root scoping" section: the latent multi-clock defect, the
   `scope_nets` fix (the repaired root's `delays.nets`), the
   code-comment contract, and the residual that remains named in
   `docs/e5-cts.md` §5. The `arr_abs_ns` 0.095 → 0.096 re-pin is
   accepted as-is (same class as the `slack_abs_ns` precedent).

## Work phases (per goal.md)

1. **Diagnose before fixing.** Extend the committed test-only
   decomposition to attribute criterion-3 field diffs to the
   per-pin clock map: for the worst endpoint fields, print launch /
   capture clock-pin arrival diffs (ours − ref) vs the field diff.
   This proves *before any code changes* how much of the slack/tns
   residual is clock-map-exposed vs data-path/slew residual, and
   quantifies the level-vs-shape split of the per-pin deltas
   (`diagnosis.md`). Numbers land in `docs/results.md` in the same
   commit as the instrument. *(Landed: `cts_level_diagnosis`,
   results.md 2026-12-02 — mean Δ −37.2 ps level, ~8 ps shape;
   req fields ~fully clock-explained.)*
2. **Implement the repair the diagnosis supports.** Default plan:
   a `repair_clock_levels` pass after `balance_clock_trees` that
   ports the *semantics* of TritonCTS's `computeIdealOutputCaps` /
   `writeDummyLoadsToDb` — per-sibling-group output-cap equalization
   via dummy-load cells on deficient buffers' output nets
   (`repair.md`). No topology change, no cell removal, bounded
   passes, adopt-on-objective, per-root scoped planning.
   Constructor and §2.8 stay untouched.
3. **Measure against the gates.** picorv32 + gcd criterion-3 fields
   before/after (worst abs slack, `tns_max`, `mem_wdata[11]`, the
   `min_req`/`min_arr` clusters); criteria 1 and 2 re-verified;
   census/HPWL informational lines; `cargo test --workspace
   --profile verify` + clippy `-D warnings`. Floor constants
   re-pinned only downward-with-lineage (plus the accepted
   `arr_abs_ns` exception); residuals named honestly.
   *(Landed: 6 dummies, mean level −37.2 → −28.2 ps, criterion-3
   fields improved, residual named — see results.md.)*

## Key decisions

- **Physical model = TritonCTS dummy-load semantics, not a new
  invention.** The reference tree's 56 dummy cells sit on leaf
  `clknet_*__leaf_clk` nets, one per deficient buffer output. The
  upstream algorithm (read from OpenROAD `src/cts`, BSD-3; semantics
  re-implemented, not copied): for each clock-buffer sibling group
  sharing a parent net, `idealOutputCap = max(outputCap)`; every
  sibling below ideal gets a dummy sized to the deficit. Dummy caps
  only ever *add* delay to the fast/deficient side — "fast sinks
  need more delay" falls out structurally, bounded by measured cap
  imbalance, with no external level target. OpenROAD's
  `-repair_clock_nets` command is a different mechanism (buffers on
  long wires); the spec's "`repair_clock_nets`-class work" names
  this dummy-load class.
- **Why this and not the alternatives.**
  - *Detour/buffer-count rebalancing*: rejected for v1 — it changes
    tree depth/topology (breaks the T2 depth-uniformity invariant the
    constructor guarantees), costs real buffers against the census
    bound, and the delay it buys is what a dummy buys without
    topology change.
  - *`clkbuf_16`-class sizing breadth*: §2.8 already retargets for
    spread; upsizing *lowers* arrival (faster arc) — anti-level for
    the sinks it touches. Its one level-relevant side effect (a
    bigger child input cap loads the parent net) is real but second
    order; noted as a follow-up lever, not v1.
  - *Uniform top-net padding*: raises level but not shape, needs an
    arbitrary stop rule, and does nothing for skew. The
    equalization mechanism subsumes the useful part of it.
- **Post-pass, not construction change.** Same skeleton as
  `balance_clock_trees`: measure → plan → apply → legalize →
  re-measure → adopt-best, per root, on a `DesignDb` clone, bounded
  passes, early exit. The constructor's depth-balance invariant and
  the untouched-DEF byte-identity contract are untouched.
- **Adopt objective protects criterion 1 by construction.** A trial
  is admissible only while `spread ≤ baseline_spread +
  SPREAD_GUARD_NS` (baseline = post-§2.8 state); among admissible
  states the pass maximizes the low-arrival envelope (`min_arrival`,
  tie-break lower spread). Level is bought only inside a bounded
  skew budget — criterion 1 cannot regress silently.
- **Per-root scoping (revision 2).** `plan_dummies` must see only
  the repaired root's tree: its sibling groups key on input-pin
  nets, and `measure_root`'s `delays.nets` is exactly that root's
  net set. Without the filter, root A's adopt could commit dummy
  inserts on root B's buffers unmeasured — latent today (no
  multi-clock fixture) but a real corruption path. The global
  `legalize_inserted_only` interaction is the named residual;
  `docs/e5-cts.md` §5 records it.
- **Dummies are first-class census citizens.** They join `inserted`
  (legalized, excluded from clock sinks), populate the existing
  `dummy_loads` report field via `is_dummy_cell`, and get their own
  `clkdmy_<n>_<root>` names. `tree_buffers` census excludes
  dummy-shaped cells — and `test_cts_census_picorv32` now asserts
  the partition at cell level (`clkdmy_*` count == `dummy_loads`
  total; `tree_buffers + dummy_loads == inserted_instances`).
- **Determinism is contractual.** Sorted iteration everywhere
  (`BTreeMap`, sort by deficit then `CellId`), fixed candidate
  order, sequential `clkdmy_` counter, no `HashMap`-order
  dependence; emit-twice and committed-`gcd.cts.ours.def` tests are
  the contract. Deficits re-measured each pass so inserts are
  self-limiting (a dummy's own input cap counts toward the next
  pass's `outputCap`).
- **Unit tests are part of the machinery, not an afterthought
  (revision 2).** `plan_dummies`/`apply_dummy`/`repair_key` mutate
  or gate the tree — they get named unit tests with prove-it-red
  breaks, and the test surface they need (`pub(super)` visibility,
  `dummy_candidates` extraction, scalar `repair_key`) is spec'd in
  `tests.md` rather than discovered during implementation.
- **Honest expectation, stated up front.** The equalization raises
  the *deficient* side toward each sibling max — a partial level
  repair bounded by real imbalance, not a guaranteed +36 ps.
  *(Measured: ~9 ps of ~37 ps bought; residual named.)*

## Files

- `crates/grus-eda-core/src/cts/tree.rs` — `repair_clock_levels`
  pass + helpers (`buffer_output_cap`, sibling grouping,
  `plan_dummies`/`apply_dummy`, `dummy_candidates`, `repair_key`),
  call site in `run_cts`, `tree_buffers` census exclusion of
  dummy-shaped cells, `pub(super)` visibility + `repair_key`
  scalar signature + `plan_dummies` `scope_nets` param (revision
  2).
- `crates/grus-eda-core/src/cts/delay.rs` — `sink_cap_rise`
  promoted `pub(crate)` (cap lookup reuse); `buffer_shape`
  already `pub(crate)`; `ClockPinDelays.nets` loses its
  test-only `allow(dead_code)` — production `plan_dummies` scoping
  reads it (revision 2). No behavior change to the delay walk.
- `crates/grus-eda-core/src/cts/mod.rs` — constants
  (`REPAIR_MAX_PASSES`, `REPAIR_SKIP_NS`, `SPREAD_GUARD_NS`,
  `DUMMY_*`), `clkdmy_` naming, T2 assertion update
  (`clkbuf_` → `clkbuf_`|`clkdmy_`), unit tests
  (`test_cts_repair_key`, `test_cts_plan_dummies_*`,
  `test_cts_apply_dummy`, `cts_inserted_cells` helper), census
  assertions in `test_cts_census_picorv32` + gcd
  `dummy_loads`-empty assertion, floor constants + doc-comment
  lineage, `cts_level_diagnosis` decomposition extension.
- `crates/grus-eda-core/tests/` — CTS e2e/decomposition test updates
  if signatures change.
- `tests/designs/gcd/gcd.cts.ours.def` + `.report.json` —
  regenerated **only if** the gcd tree actually changes (dummies
  land); `tests/designs/README.md` row updated with the diff.
  *(Landed: not needed — `REPAIR_SKIP_NS` held.)*
- `Cargo.toml` — workspace version bump rides the implementation
  commit (0.17.2 → 0.17.3, patch per 0.x rules; landed).
- `docs/e5-cts.md` — §2.9 pass description (incl. scoping), §3
  schema (`dummy_loads` populated), §4 test table (new unit
  tests), §5 gaps update incl. the named multi-clock residual,
  §6 residual numbers.
- `docs/results.md` — diagnosis numbers + before/after criterion-3
  table + runtime + unit-test prove-it-red record.
- `docs/status.md` — E5 row residual update.
- `kurena/tasks/e5-cts-level-repair/design/` — these documents.
