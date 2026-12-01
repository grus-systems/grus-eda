# e5-cts-level-repair — Tests

## Must stay green (regression contract)

- `test_cts_untouched_def_identical` — dummies add components but
  no nets; non-clock DEF byte-identity preserved.
- `test_cts_tree_structure_gcd` — updated `A`-member assertion
  accepts `clkdmy_` inserted cells; depth/census/subnet invariants
  unchanged.
- `delay_replay_check` — exact replay on trees that now contain
  dummy loads (the reference tree already proves the walk
  handles them).
- `test_gcd_cts_ours_def_deterministic` — emit-twice
  byte-identical; committed `gcd.cts.ours.def` regenerated iff the
  tree changed, diff reviewed.
- `cargo test --workspace --profile verify` + `cargo clippy
  --workspace --all-targets -- -D warnings`.

## New / updated coverage (commit 2)

- **Dummy census**: report's `dummy_loads` non-empty on picorv32
  (count printed; expected order ~10–200), empty-or-small on gcd;
  `tree_buffers` excludes dummy-shaped cells (assert a `clkdmy_`
  cell's macro does not appear under `tree_buffers` while its
  `dummy_loads` entry does).
- **DEF round-trip**: `clkdmy_` components survive
  `write_def_full` → `parse_def` (unconnected output pin
  round-trips — same shape as reference DEF).
- **Sibling-group equalization unit test** (synthetic or gcd):
  construct/identify a sibling group with known cap deficit,
  assert plan produces deficit-covering dummy set, assert
  `output_cap` increases by ≈ dummy input cap after apply.
- **Adopt guard**: a trial that would push spread beyond
  `baseline + SPREAD_GUARD_NS` is not adopted — provable by
  construction (guard is in the adopt key); if a cheap synthetic
  case exists, assert it; otherwise the guard's presence +
  criterion-1 re-measurement is the evidence.
- **Self-limiting**: second pass's `output_cap` includes pass-1
  dummy caps → deficits shrink; pass loop terminates (empty plan
  or pass cap) — assert termination on both designs.
- **Fail-proof** (AGENTS §7.7): disable dummy insertion (plan →
  empty) → criterion-3/census numbers revert to pre-change values
  → relevant assertions go red; restore.

## Measurement gates (commit 2, recorded in results.md)

- **Criterion 1 (skew)**: picorv32 spread must stay within
  `max(25 ps, 25%)` of ref 36.209 ps — target: unchanged ~38.3 ps
  (guard makes regression structurally hard; re-measure anyway).
  gcd ~2.15 ps unchanged.
- **Criterion 2 (insertion delay)**: picorv32 insertion must stay
  ≤ ref 0.793474 ns (currently 0.757638 — headroom ~36 ps; level
  repair *consumes* some of it — watch it doesn't cross).
  **This is the key tension**: raising level toward ref's
  0.758–0.794 range helps criterion 3 but eats criterion-2
  headroom. If repair pushes insertion over ref, that's a real
  trade-off to name — possibly bound repair by remaining
  criterion-2 margin.
- **Criterion 3**: before/after per-endpoint fields — worst abs
  slack (`mem_wdata[11].max_slack_ns` 72.5 ps today), `tns_max`
  (2.52 ns), `min_req`/`min_arr` clusters; floors re-pinned
  downward-with-lineage only.
- **Informational**: buffer census (tree_buffers + dummy_loads
  separately), `def_components`, `def_signal_nets`, HPWL proxies,
  `grus-eda cts` wall time before/after.

## Honest-outcome branches (pre-registered)

- **Full/partial close**: fields improve, floors re-pinned down,
  residual named.
- **Mechanism works, criterion-3 flat**: diagnosis showed
  slew/topology dominance → dummy repair still lands (it fixes a
  real named gap — `dummy_loads` was `{}`) but criterion-3
  residual is named as engine/slew/topology, not clock map.
- **Criterion-2 conflict**: level repair meets criterion-3 but
  breaks insertion-delay criterion → reduce repair aggressiveness
  (higher `DUMMY_MIN_DEFICIT_PF`, lower pass cap) until both hold,
  or name the trade-off; never widen a bound.
