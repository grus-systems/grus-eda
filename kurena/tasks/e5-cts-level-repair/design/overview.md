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

## Work phases (per goal.md)

1. **Diagnose before fixing.** Extend the committed test-only
   decomposition to attribute criterion-3 field diffs to the
   per-pin clock map: for the worst endpoint fields, print launch /
   capture clock-pin arrival diffs (ours − ref) vs the field diff.
   This proves *before any code changes* how much of the slack/tns
   residual is clock-map-exposed vs data-path/slew residual, and
   quantifies the level-vs-shape split of the per-pin deltas
   (`diagnosis.md`). Numbers land in `docs/results.md` in the same
   commit as the instrument.
2. **Implement the repair the diagnosis supports.** Default plan:
   a `repair_clock_levels` pass after `balance_clock_trees` that
   ports the *semantics* of TritonCTS's `computeIdealOutputCaps` /
   `writeDummyLoadsToDb` — per-sibling-group output-cap equalization
   via dummy-load cells on deficient buffers' output nets
   (`repair.md`). No topology change, no cell removal, bounded
   passes, adopt-on-objective. Constructor and §2.8 stay untouched.
3. **Measure against the gates.** picorv32 + gcd criterion-3 fields
   before/after (worst abs slack, `tns_max`, `mem_wdata[11]`, the
   `min_req`/`min_arr` clusters); criteria 1 and 2 re-verified;
   census/HPWL informational lines; `cargo test --workspace
   --profile verify` + clippy `-D warnings`. Floor constants
   re-pinned only downward-with-lineage; residuals named honestly.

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
- **Dummies are first-class census citizens.** They join `inserted`
  (legalized, excluded from clock sinks), populate the existing
  `dummy_loads` report field via `is_dummy_cell`, and get their own
  `clkdmy_<n>_<root>` names. `tree_buffers` census must exclude
  dummy-shaped cells (they are not tree buffers) — one-line fix,
  spec'd in `repair.md`.
- **Determinism is contractual.** Sorted iteration everywhere
  (`BTreeMap`, sort by deficit then `CellId`), fixed candidate
  order, sequential `clkdmy_` counter, no `HashMap`-order
  dependence; emit-twice and committed-`gcd.cts.ours.def` tests are
  the contract. Deficits re-measured each pass so inserts are
  self-limiting (a dummy's own input cap counts toward the next
  pass's `outputCap`).
- **Honest expectation, stated up front.** The equalization raises
  the *deficient* side toward each sibling max — a partial level
  repair bounded by real imbalance, not a guaranteed +36 ps. The
  diagnosis commit quantifies how much criterion-3 can move at all;
  whatever remains is named with numbers, per the spec.

## Files

- `crates/grus-eda-core/src/cts/tree.rs` — `repair_clock_levels`
  pass + helpers (output-cap computation, sibling grouping, dummy
  plan/apply), call site in `run_cts`, `tree_buffers` census fix.
- `crates/grus-eda-core/src/cts/delay.rs` — possibly export a
  pin-input-cap helper (`pin_cap_rise`) reusing `sink_cap_rise`
  logic; no behavior change to the delay walk.
- `crates/grus-eda-core/src/cts/mod.rs` — tests: level-repair unit
  coverage, updated census/depth assertions for `clkdmy_` cells,
  floor constants + doc-comment lineage, decomposition extension
  for the diagnosis.
- `crates/grus-eda-core/tests/` — CTS e2e/decomposition test updates
  if signatures change.
- `tests/designs/gcd/gcd.cts.ours.def` + `.report.json` —
  regenerated **only if** the gcd tree actually changes (dummies
  land); `tests/designs/README.md` row updated with the diff.
- `Cargo.toml` — workspace version bump rides the implementation
  commit (0.17.2 → 0.17.3, patch per 0.x rules).
- `docs/e5-cts.md` — §2 pass description, §3 schema (`dummy_loads`
  no longer always empty), §5 gaps update, §6 residual numbers.
- `docs/results.md` — diagnosis numbers + before/after criterion-3
  table + runtime.
- `docs/status.md` — E5 row residual update.
- `kurena/tasks/e5-cts-level-repair/design/` — these documents.
