# pdk-gf180-min-period-recheck — Overview

Measurement-only recheck: what does the merged `minimum_period` STA
implementation (`StaReport::min_period_checks`, v0.18.21) change on
the **public gf180mcuD gcd artifacts**? This is the third bounded
step toward a second public PDK, after `pdk-gf180-scoping` and
`pdk-gf180-reader-probe`. It is measurement only: **no production
Rust changes, no PDK abstraction, no gf180mcu/multi-PDK support
claim**. Every outcome — including failures — is recorded with exit
codes, runtimes, counts, and excerpts; nothing is inferred from a
zero exit code.

The work extends the committed `tests/designs/gf180mcu/reader_probe.sh`
+ `emit_reader_probe.py` harness rather than adding a parallel one:
artifact reuse/regeneration, the independent reader probes, the
ordinary zero-wire STA probe pair, and the OpenSTA/OpenROAD endpoint
reference all keep running unchanged. The additions are: a
single-occurrence SDC transform (5 ns → 1 ns clock period), a second
grus-eda zero-wire STA probe on the transformed SDC for min-period
enumeration, a second OpenROAD capture of
`report_check_types -min_period -violators -digits 6` on the same
transformed SDC, and a compact `min_period` section in
`reader_probe_census.json`.

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Do `unsupported_arcs["Other"]` and `skipped.min_period_unsupported` become empty on the real gf180mcuD input? | `min_period.skip_accounting` (arc-family maps + strict-relevant skip counts) |
| Q2 | How many min-period rows at 5 ns, how many violate, compact actual/required/slack distributions, representative rows? Do rows stay out of endpoints/WNS/TNS/violation counts/critical paths? | `min_period.normal_run` + `min_period.independence` |
| Q3 | Does endpoint accounting include min-period rows as candidates (`total_endpoints` vs ordinary + pulse-width + min-period rows)? | `min_period.endpoint_accounting` (raw arithmetic + skip-category components) |
| Q4 | Does `sta --strict` now exit 0? If not, first error + skip counts. | `min_period.strict` (exit code, runtime, first error or null) — same run as `probes.sta_zero_wire_strict` |
| Q5 | Does the ordinary zero-wire endpoint comparison vs the pinned reference regress vs the pre-change census? | existing `comparison` block (regenerated); regression stated as a finding in the results narrative |
| Q6 | On the 1 ns enumerating copy, does the full grus-eda min-period row set match the reference `-violators` row set within 1e-6 ns? | `min_period.comparison` (row sets, per-field maxima, sign checks, MET findings, ≤20 divergences) |

## Verified starting facts (planning-stage inspection, 2026-12-16)

- The pinned SDC `runs/probe/final/sdc/gcd.sdc` (sha256 `c01130eb…`
  per `census.json`) contains **exactly one** `create_clock`, at
  line 8: `create_clock -name core_clk -period 5.0000 [get_ports
  {clk}]`. The token `5.0000` occurs nowhere else in the file;
  `set_propagated_clock [get_clocks {core_clk}]` follows at line 9.
  The transform is therefore unambiguous on the pinned input; any
  regeneration that changes the shape makes it fail loudly by design.
- gf180mcuD tt Liberty (`…__tt_025C_5v00.lib`, 20,122,761 B
  `330aa943…`): 36 cells carry a pin-level `min_period` attribute
  (all values ≥ 0.92 ns); the `dff*`/`sdff*` families carry 2 (plain
  dff) or 8 (sdff) `timing_type : minimum_period` arcs. The gcd DEF
  uses only `dffq_1` ×34 and `dffq_2` ×1 = **35 flip-flops**, matching
  the pre-change `unsupported_arcs["Other"] = 70` = 2 arcs × 35 clock
  pins.
- On `dffq_1`/`CLK`: `min_period : 1.107` attr; two self-related arcs
  `when:"!D"` rise 1.107 (library-first) and `when:"D"` rise 1.058.
  On `dffq_2`/`CLK`: attr 1.118; arcs `when:"!D"` rise 1.113,
  `when:"D"` rise 1.118. Under the committed selection rule (first
  arc per exact `when` group; first arc of the **last** distinct
  group wins; arc beats attr) the predicted rows are required
  **1.058 ns** (34× dffq_1) and **1.118 ns** (1× dffq_2) — a
  planning derivation from `select_min_period_required`, to be
  confirmed or refuted by the run, not a claim.
- The gf180 arcs carry `sdf_cond : "ENABLE_* === 1'b1"` in addition to
  `when`. The Liberty reader does not parse `sdf_cond` at all (no
  reference in `crates/`), so it cannot affect the measured outcome —
  but OpenSTA *does* see the raw Liberty text, so `sdf_cond`
  handling is a live difference the 1 ns comparison may expose.
- Both predicted required values exceed the 1 ns transformed period,
  so every expected row violates and `report_check_types -min_period
  -violators` can enumerate the full set — the reason the transform
  exists (OpenSTA cannot enumerate MET rows; see
  `sta-min-period-reference/design/probe.md`).
- `StaReport.min_period_checks` rows are `{pin, actual_ns,
  required_ns, slack_ns}`; `skipped.min_period_unsupported` is a
  `BTreeMap<String, usize>`; `skipped.total_endpoints =
  endpoint_pins + pulse_row_count + min_period_candidates`
  (`analysis.rs:6558`). `is_clean` fails on
  `min_period_unsupported` but exempts `recognized_check_arcs`.
- `--strict` writes `--json` before bailing (`main.rs:2194`), so the
  strict probe's report is data even on exit 1.
- This worktree already has `runs/probe/` artifacts and the host PDK
  (`~/.ciel`); `runs/` is gitignored
  (`tests/designs/gf180mcu/runs/`).

## What runs vs what does not

**Runs** (all inside the existing `reader_probe.sh` phases):

1. `artifacts` — unchanged: hash the 7 pinned inputs vs the scoping
   census; reuse or `probe.sh env`+`flow` regeneration.
2. `probes` — unchanged ten probes, plus:
   - `emit_reader_probe.py transform-sdc` first: deterministic
     single-occurrence rewrite of the pinned SDC into
     `runs/reader-probe/sdc/gcd.1ns.sdc` with a provenance/hash
     capture; zero or multiple matches fail loudly.
   - `sta_min_period_1ns`: `grus-eda sta` on the transformed SDC,
     `--parasitics none`, **no `--strict`, no `--paths`**, full JSON
     under `runs/` only. Its ordinary endpoint slacks are **not** a
     regression baseline (different constraints).
   - `--paths 100` added to the two existing zero-wire STA probes so
     `critical_paths` is populated in the measured JSON — the
     independence evidence requires it (see `harness.md`).
3. `ref` (container) — unchanged endpoint reference, plus a second
   OpenROAD process on the same inputs + transformed SDC emitting
   `report_check_types -min_period -violators -digits 6` to a raw
   text file; the census emitter parses it into a small JSON under
   `runs/`.
4. `census` — unchanged blocks plus a compact top-level
   `min_period` section (schema in `census.md`).

**Explicitly not run** (unchanged `not_run` list): placement/guide
RC, SPEF, routing/DRT, DRC, power/CTS/IR-drop, multi-corner STA,
production Rust changes, multi-PDK abstraction, sky130-assumption
inventory, PDK data committed, gf180mcu/sg13g2/multi-PDK support
claims, OpenSTA source reading (GPL — command output only), and any
full MET-row equality claim for the 5 ns run (OpenSTA cannot
enumerate MET rows).

## Files

- `tests/designs/gf180mcu/reader_probe.sh` — phase orchestration:
  stale-capture lists, container `ref` min-period leg
- `tests/designs/gf180mcu/emit_reader_probe.py` — transform-sdc,
  new probe, count regexes, `min_period` census section, row-set
  comparison, reference-table parser
- `tests/designs/gf180mcu/reader_probe_census.json` — committed
  compact census (regenerated by a real run)
- `tests/designs/README.md` — gf180mcu entry: add the ticket slug to
  the measurement-only list (precise cross-reference only)
- `kurena/tasks/pdk-gf180-min-period-recheck/design/` — these
  documents plus `census.md` measured-results appendix (filled at
  implement)
- `docs/results/2026-12.md` — dated verification entry

`docs/results.md` is deliberately **not** in the spec's Files list,
so the "Latest dated entries" pointer line is omitted; the shard
entry stands alone. Flagged here so the reviewer can decide.
