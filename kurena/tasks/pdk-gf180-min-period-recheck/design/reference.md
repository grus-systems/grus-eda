# Reference — OpenSTA `report_check_types -min_period` capture

Same container, same inputs as the endpoint reference
(`ghcr.io/librelane/librelane:3.0.16`, `openroad -no_init -no_splash`,
Tcl file argument — never stdin). OpenSTA is GPL: **command output
only**, no source reading. The measured report surface comes from
`sta-min-period-reference/design/probe.md`: the user-facing row
report is `report_check_types -min_period`; `-violators` prints only
VIOLATED rows and no flag enumerates MET rows — which is why the
comparison runs on the 1 ns transformed SDC where every expected row
violates.

## Inputs (container paths)

Identical to the endpoint reference — tt Liberty, nom tech LEF, cell
LEF, `runs/probe/final/def/gcd.def` — except the SDC:

- SDC: `/work/tests/designs/gf180mcu/runs/reader-probe/sdc/gcd.1ns.sdc`
  (the transformed scratch file; `set_propagated_clock` retained —
  min-period `actual` is the clock-domain *period*, which measured
  propagation-invariant on the sky130 fixture).

## Capture (`runs/reader-probe/ref/`, all gitignored)

| file | writer | content |
|---|---|---|
| `dump_min_period_ref.tcl` | `phase_ref` heredoc | read_* + `report_check_types` redirect |
| `min_period_violators.txt` | the Tcl `>` redirect | raw report table — authoritative |
| `openroad_minperiod.command` | phase_ref | exact command line |
| `openroad_minperiod.exit` / `.runtime_s` / `.log` | phase_ref | exit code, wall s, full log |
| `min_period_skipped.txt` | phase_ref | reason when the leg cannot run |
| `min_period_reference.json` | `emit_reader_probe.py census` | parsed rows (below) |

The Tcl body is minimal — no JSON emission inside Tcl (unlike the
endpoint reference, which needs `sta::` path queries). Row parsing
is deliberately host-side in the census emitter so the raw text stays
the single authoritative capture and parse status is recorded where
the comparison is built:

```tcl
read_liberty "<tt lib>"
read_lef "<nom tlef>"
read_lef "<cell lef>"
read_def "<gcd.def>"
read_sdc "<gcd.1ns.sdc>"
report_check_types -min_period -violators -digits 6 > "<ref_dir>/min_period_violators.txt"
exit
```

`!` is avoided per repo convention (the file-argument form already
sidesteps history expansion; the habit stays).

## Row format and parse rule

`-digits 6` table lines look like (measured on the fixture):

```
                                                       Min
Pin                                   Period      Period       Slack
------------------------------------------------------------------------
u_lt/GATE_N                         0.600000    2.400000   -1.800000 (VIOLATED)
```

Parser (Python, `emit_reader_probe.py`, stdlib `re` only):

- Match `^\s*(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+\((MET|VIOLATED)\)\s*$`
  per line → `{pin, period_ns, min_period_ns, slack_ns, status}`.
- Header, dash-rule, blank, and trailer lines simply don't match.
- Any other **non-empty** line that fails the regex increments
  `unmatched_lines` in `parse_status` — nothing drops silently; a
  pin name containing whitespace would surface here rather than
  corrupt a row (gf180 `inst/pin` names are whitespace-free).
- Rows sorted by pin for the written JSON (the report itself is
  slack-ordered; the golden convention from `generate_ref.sh` is
  name-order).
- `min_period_reference.json` shape mirrors the fixture golden's
  per-run block: `{design, pdk, corner, sdc, report_command,
  rows: [...]}` plus `parse_status`. Values are the parsed report
  text verbatim — no recomputation, no rounding.

## Comparison rules (`min_period.comparison`, 1 ns enumerating run)

Both enumerating reports must exist and parse; otherwise
`possible:false` + a classified `blocker` (see `census.md`). When
both exist:

- **Row sets first.** Ours = `sta_min_period_1ns` report
  `min_period_checks[]`; ref = parsed `min_period_reference.json`
  `rows[]`. Pin names compared as **exact strings** (ours
  `inst/pin` vs the report's `Pin` column — the endpoint comparison
  showed spellings already agree). Record `ours`, `ref`, `common`,
  `ours_only_count`/`ref_only_count`, and capped (20) name lists
  **before** any numeric comparison.
- **Field mapping.** ref `period_ns` → ours `actual_ns`; ref
  `min_period_ns` → ours `required_ns`; `slack_ns` → `slack_ns`.
- **Tolerance.** `|Δ| <= 1e-6 ns` absolute per field — "no looser
  than 1e-6" per spec. Per field record `compared`,
  `within_tolerance`, `max_abs_diff_ns` (and `max_rel_diff` for
  context). No pass/fail gate — counts are the measurement.
- **Violation signs.** For each common pin: ours violated =
  `slack_ns < 0`; ref violated = `status == "VIOLATED"` (fall back
  to `slack_ns < 0` if status absent). `sign_mismatches` count +
  capped rows.
- **MET findings.** Any ref row parsed with `status == "MET"` in the
  `-violators` output is a finding (the flag should never emit one).
  Ours rows with `slack_ns >= 0` absent from the ref set are counted
  under `ours_only_met_rows` — consistent with MET invisibility, not
  silently dropped; ours-MET rows *matched* to a ref row land in
  `sign_mismatches` instead.
- **Divergences.** Candidate rows = compared (pin, field) cells;
  sort by max per-pin abs diff descending; keep top 20 as
  `{pin, field, ours, ref, abs_diff_ns}`.

## What is NOT claimed

- No MET-row equality anywhere: the 5 ns run is a count/independence
  measurement; the reference exposes only violated rows even at
  1 ns (a row MET at 1 ns would be invisible — the
  `ours_only_met_rows` bucket is the honesty valve).
- No endpoint-slack comparison on the 1 ns run — different
  constraints; only the min-period row family is compared.
- If OpenSTA emits zero rows (e.g., its own carrier rules reject the
  gf180 arc shapes), that is `possible:true` with `ref:0` and every
  ours row `ours_only` — recorded as data, and the narrative says
  what it means. If the command itself fails, `openroad_minperiod.exit
  != 0` → `blocker:"ref_openroad_failed"`.
