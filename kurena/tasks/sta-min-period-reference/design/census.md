# sta-min-period-reference — census: hypothesis verdicts

Filled in **after** the committed `generate_ref.sh` run. Every verdict
cites the committed `min_period.reference.json` — scenario name
(`<variant>/<sdc>`), patch variant, pin, and the measured
`min_period_ns`/`period_ns`/`slack_ns` values. Exploratory scratch
results (`probe.md`) are expectations only; where the committed run
disagrees, the committed numbers win and the divergence is stated
plainly.

## Verdict table (required shape)

| # | hypothesis (from spec) | verdict | evidence |
|---|---|---|---|
| 1 | Scalar `rise_constraint` on a `minimum_period` arc produces a check row and takes precedence over a contradictory pin-level `min_period` | confirmed / refuted / not measured | e.g. `main/viol_unc` `u_ff/CLK` `min_period_ns` = … vs attr 0.700; `arcs/*` rows prove arcs alone produce rows |
| 2 | Duplicate conditional (`when`) rise arcs on the same clock pin collapse to the later arc in library order | confirmed / refuted / not measured | `main/viol_unc` `u_lt/GATE_N` (3-arc: 2.950/2.900/2.850) and `u_ff/CLK` (2-arc: 0.950/0.900); state the measured winner and the rule it supports |
| 3 | Pin-level `min_period` produces a check row when no usable rise timing arc is present (negative-edge gf180 form) | confirmed / refuted / not measured | `main/viol_unc` `u_dfr/CLK_N` = attr 1.100 despite fall arcs; `noattr`/`arcs` `u_dfr` row absence |
| 4 | Scalar `fall_constraint`-only `minimum_period` arcs do not produce a row when the pin-level attribute is absent | confirmed / refuted / not measured | `noattr/viol_*` and `arcs/viol_*` `u_dfr/CLK_N` rows absent (full row set via `-violators`) |
| 5 | If one arc carries both rise and fall scalar tables, the rise table is reflected | confirmed / refuted / not measured | `both/viol_unc` `u_ff/CLK` = 0.900 (rise) vs 1.300 (fall) vs 0.700 (attr) |
| 6a | Reported actual is the clock period; clock uncertainty does not change it | confirmed / refuted / not measured | `viol_unc` vs `viol_nounc` `period_ns`/`min_period_ns`/`slack_ns` row equality |
| 6b | Propagated clock-network delay does not change the reported actual | confirmed / refuted / not measured | `viol_prop` `period_ns` vs `viol_unc` (real `clkbuf_2` delay in path) |
| 6c | Slack = `actual − required` | confirmed / refuted / not measured | per-row `slack_ns` == `period_ns − min_period_ns` at `-digits 6` precision, all 16 runs |

## Required content beyond the table

- **Measured duplicate-arc rule.** Whatever ordering rule the
  committed rows support, state it as measured (the exploratory
  group-by-`when`/last-group rule in `probe.md` is a hypothesis, not
  the answer). If OpenSTA behavior differs from the exploratory
  hypotheses, say so plainly.
- **Visibility limitation record.** Quote the JSON `visibility`
  field consequence: `-violators` enumerates only VIOLATED rows, the
  no-flag form shows only the worst row; MET rows are not enumerable.
  Cite the `ideal/*` runs' `worst_row` fields.
- **Reproduction check.** Record the byte-for-byte reproduction
  evidence: rerun of the exact committed `generate_ref.sh` inside the
  pinned image, `git diff --exit-code -- tests/designs/sta_edge/min_period/`
  clean and `git status --porcelain` empty for the fixture dir (the
  same check CI performs). Name the steps actually run (AGENTS §7.9).
- **Row counts.** Per run: number of `rows` entries + `worst_row`
  presence; total across the 16 runs.
- **What was not run.** Patched-lib content is never committed; no
  grus-eda STA evaluation of `minimum_period`; no gf180mcuD recheck;
  no multi-PDK; no `when` logic-state / `sdf_cond` / non-scalar-table /
  generated-clock / multi-clock coverage; no production Rust.
- **Fixture values.** Reference the fixture README's synthetic-value
  table (single source of truth for the numbers).
