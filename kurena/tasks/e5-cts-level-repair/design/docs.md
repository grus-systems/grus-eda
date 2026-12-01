# e5-cts-level-repair — Docs

## `docs/results.md` — two new dated entries

1. **Diagnosis entry** (commit 1): per-pin `Δarr` level/shape
   distribution on gcd + picorv32; worst-K endpoint-field
   launch/capture attribution table; interpretation per
   `diagnosis.md`'s guide; explicit statement of what was run
   (which tests, which fixtures, host vs container).
   *(Landed in the 2026-12-02 entry.)*
2. **Repair entry** (commit 2/3): criterion-3 before/after —
   worst abs slack field + value, `tns_max`, `mem_wdata[11]`,
   `min_req`/`min_arr` cluster sizes; criteria 1+2 re-verified
   values; dummy census counts; DEF/HPWL informational lines;
   `grus-eda cts` wall time before vs after (cold-cache rule per
   AGENTS §2.10 — delete cache before timing cold path); residual
   named with numbers and mechanism; **prove-it-red record for
   each new unit test** (which break was applied, which test went
   red, restored green) per AGENTS §7.7 and `tests.md`.

Keep failed/divergent runs in the log with root cause (AGENTS §2).

## `docs/status.md`

E5 row: criterion 1 closed (unchanged), criterion 2 status,
criterion 3 residual — updated numbers + what remains named
(e.g., "dummy-load equalization landed; residual X ps on fields
Y/Z is slew/topology — next ticket candidate"). Cross-stage table
stays consistent with `docs/e5-cts.md` §6.

## `docs/e5-cts.md`

- §2 pipeline: §2.9 `repair_clock_levels` stage description
  (post-§2.8, per-root, adopt-guarded) **including the per-root
  `scope_nets` filter** — planning sees only the repaired root's
  `delays.nets`; `legalize_inserted_only` stays global.
- §3 report schema: `dummy_loads` — no longer always `{}`;
  document `clkdmy_` naming + census semantics (dummy-shaped =
  1-in/1-out, output unconnected or ≤1-pin fanout).
- §4 tests table: rows for `test_cts_repair_key`,
  `test_cts_plan_dummies_{gcd,scope}`, `test_cts_apply_dummy`;
  `test_cts_census_picorv32` row notes the dummy-census
  assertions; `test_cts_tree_structure_gcd` row notes the
  `dummy_loads`-empty (skip-path) assertion.
- §5 known gaps: remove/adjust "no dummy-load repair"; **add the
  multi-clock bullet explicitly naming the residual** —
  `plan_dummies` is scoped per root, but `legalize_inserted_only`
  is global so a root's dummies can shift sibling roots' buffer
  placements on a multi-clock design (bounded, each root's pass
  re-measures), and scoping is unit-test-verified only because no
  committed fixture has >1 design clock; keep wire-cap exclusion
  + bounded-level caveats; `_1145x` engine axis stays named
  out-of-scope.
- §6 residuals: update numbers; lineage comments on any re-pinned
  floor constants cross-reference the results.md entry (the
  accepted `arr_abs_ns` 0.095 → 0.096 included).

## `tests/designs/README.md`

Only if `gcd.cts.ours.def` regenerated: update the row's diff
summary (e.g., "+N clkdmy_ dummy cells on clknet members").
*(Not needed — `REPAIR_SKIP_NS` held on gcd.)*

## `kurena/tasks/e5-cts-level-repair/design/`

These files are pipeline artifacts — committed with the task.
Final pass in commit 3: no stale claims (e.g., if diagnosis
changes the operator choice, amend `repair.md` in commit 2 with
a short "decision log" note rather than rewriting history).
Revision 2's deltas are marked inline ("Revision 2" notes in
`overview.md`, `repair.md`, `steps.md`, `tests.md`).
