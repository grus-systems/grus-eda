# cts-pin-balance — Documentation plan

Every number in docs comes from a committed test run or script
output, pasted verbatim (E0 lessons 1–2, AGENTS §2). Dates use the
actual run date.

## `docs/results.md`

Two entries (they may share a date; keep them separate for lineage):

1. **"cts-pin-balance — skew-gap decomposition"** (commit 1, *before*
   fix selection — acceptance ordering):
   - date, designs, inputs (DEF/SDC SHA prefixes or file mtimes for
     gitignored picorv32 fixtures + regeneration command)
   - instrument validation: max |replay − STA| per tree
     (ours-gcd, ours-picorv32, ref-gcd, ref-picorv32)
   - the `A B C D S_r` table, both orderings, interaction, `D − S_r`
   - extreme-pin table; per-pin `ΔW`/`ΔC` stats
   - explicit sentence: which term(s) dominate ⇒ which operators
     commit 2 implements (or "none — residual stands")
   - runtime of the breakdown itself

2. **"cts-pin-balance — balancing result"** (commit 2/3):
   - ours spread vs reference spread vs bound (`max(25 ps, 25%)`);
     verdict: met / named residual + measured floor
   - operators implemented, passes run, adopt-check outcome
   - gcd re-measurement (must not regress; record both spreads)
   - buffer census (`tree_buffers`/`dummy_loads` by master) +
     `avg_sink_wirelength_um` proxy vs reference's
   - per-endpoint STA residuals re-measured (the
     `collect_diffs`/`print_axis` tables or their summary numbers)
   - floor lineage: each changed constant — old value → new value →
     which measurement justifies it → date
   - `grus-eda cts` wall time before/after on both designs
   - regenerated artifact SHAs (`gcd.cts.ours.def` if changed)
   - fail-proof record (what was disabled, which test went red)
   - anything *not* run, stated plainly

## `docs/status.md`

- E5 row: skew verdict updated (met / residual), `dummy_loads`
  status (populated if implemented, else still named-absent),
  floor constants list refreshed.
- "Last updated" line.
- Next-step/roadmap pointer if the residual survives (e.g. split to
  its own ticket per goal.md).

## `docs/e5-cts.md`

- §2 algorithm: add the balance pass (one paragraph + pointer to
  `cts/delay.rs`); state it is adopt-if-better and per-root.
- §5 known gaps: `dummy_loads` row — no longer "always empty" if
  implemented; skew residual row — updated number/verdict.
- Header version/date note per the file's convention.

## `tests/designs/README.md`

- `gcd.cts.ours.def` / `.report.json` row: updated component/net/pin
  counts **iff** the file regenerated; otherwise untouched.
- picorv32 ours artifacts are gitignored — no row changes needed
  beyond what's already documented.

## Commit-message evidence

- Commit 1 body lists the validation max-diffs and the dominant
  diagnosed term.
- Commit 2 body lists operators implemented, floor re-pins, version
  bump rationale, regenerated artifacts.
- Commit 3 body lists doc files touched.
