# e5-cts-level-repair — Docs

## `docs/results.md` — two new dated entries

1. **Diagnosis entry** (commit 1): per-pin `Δarr` level/shape
   distribution on gcd + picorv32; worst-K endpoint-field
   launch/capture attribution table; interpretation per
   `diagnosis.md`'s guide; explicit statement of what was run
   (which tests, which fixtures, host vs container).
2. **Repair entry** (commit 2/3): criterion-3 before/after —
   worst abs slack field + value, `tns_max`, `mem_wdata[11]`,
   `min_req`/`min_arr` cluster sizes; criteria 1+2 re-verified
   values; dummy census counts; DEF/HPWL informational lines;
   `grus-eda cts` wall time before vs after (cold-cache rule per
   AGENTS §2.10 — delete cache before timing cold path); residual
   named with numbers and mechanism.

Keep failed/divergent runs in the log with root cause (AGENTS §2).

## `docs/status.md`

E5 row: criterion 1 closed (unchanged), criterion 2 status,
criterion 3 residual — updated numbers + what remains named
(e.g., "dummy-load equalization landed; residual X ps on fields
Y/Z is slew/topology — next ticket candidate"). Cross-stage table
stays consistent with `docs/e5-cts.md` §6.

## `docs/e5-cts.md`

- §2 pipeline: add `repair_clock_levels` stage description
  (post-§2.8, per-root, adopt-guarded).
- §3 report schema: `dummy_loads` — no longer always `{}`;
  document `clkdmy_` naming + census semantics (dummy-shaped =
  1-in/1-out, output unconnected).
- §5 known gaps: remove/adjust "no dummy-load repair"; keep
  wire-cap exclusion + bounded-level caveats; `_1145x` engine
  axis stays named out-of-scope.
- §6 residuals: update numbers; lineage comments on any re-pinned
  floor constants cross-reference the results.md entry.

## `tests/designs/README.md`

Only if `gcd.cts.ours.def` regenerated: update the row's diff
summary (e.g., "+N clkdmy_ dummy cells on clknet members").

## `kurena/tasks/e5-cts-level-repair/design/`

These files are pipeline artifacts — committed with the task.
Final pass in commit 3: no stale claims (e.g., if diagnosis
changes the operator choice, amend `repair.md` in commit 2 with
a short "decision log" note rather than rewriting history).
