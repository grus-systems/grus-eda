# sta-min-period-reference — OpenSTA probe surface + exploratory results

Everything in this file was measured at planning time with **scratch**
patched libraries under `~/.cache/mp_probe/` (uncommitted, outside the
repo) against `min_pulse_width/mpw.def`, inside
`ghcr.io/librelane/librelane:3.0.16` (`openroad -no_init -no_splash`,
Tcl on stdin). It is exploratory evidence only — the committed
`generate_ref.sh` re-measures all of it on the committed DEF/variants,
and `census.md` records the committed numbers. OpenSTA is GPL: only
command output was used; no source was read.

## Report surface (measured)

- `info commands *min_period*` (top level): only
  `report_clock_min_period`. The check-row report lives in the `sta::`
  namespace: `::sta::report_min_period_checks` exists but its signature
  is `checks verbose` (internal, takes a `MinPeriodCheckSeq`) — not the
  user-facing row report.
- **User-facing row report: `report_check_types -min_period`.**
  Flags that exist: `-violators`, `-digits`, `-verbose` (others probed
  and rejected with `STA-0562`: `-all`, `-no_violators`,
  `-only_violators`, `-worst`, `-slack`, `-sort`, `-group`, `-to`,
  `-from`).
- Table format (`-digits 6`):

  ```
                                                       Min
  Pin                                   Period      Period       Slack
  ------------------------------------------------------------------------
  u_lt/GATE_N                         0.600000    2.400000   -1.800000 (VIOLATED)
  ```

  Columns: `Pin`, `Period` (the check's actual — the clock period),
  `Min Period` (required), `Slack`, `(MET|VIOLATED)`. Rows are
  slack-ordered, worst first.
- `report_check_types -min_period -verbose` prints a per-pin block for
  the worst row only (period / min period / slack lines) — not needed
  for the golden.
- `report_clock_min_period` prints `core_clk period_min = 0.00 fmax =
  inf` — a clock-bound report unrelated to the per-pin check rows.
- `sta::min_period_violations` exists; calling it printed nothing
  useful — not needed.

## Visibility model (measured — the spec's anticipated limitation)

- `report_check_types -min_period -violators`: prints **only rows with
  slack < 0**. Under `ideal.sdc` (period 5.0, all MET) it printed an
  empty table.
- `report_check_types -min_period` (no flag): prints **only the single
  worst-slack row** (one row total, MET or VIOLATED).
- No flag enumerates all rows including MET ones. Consequence, already
  built into the fixture design: violating scenarios use `-violators`
  for the full row set (all synthetic requireds > 0.6 period → every
  row violates); the nonviolating `ideal` runs record `worst_row` from
  the no-flag form and the limitation is documented in the fixture
  README + JSON `visibility` field.

## Exploratory variant results (scratch libs, mpw.def, viol.sdc period 0.6)

Patch notation: `attr` = pin-level `min_period`; arcs listed in library
order as `kind:value@when` (`r`=rise_constraint, `f`=fall_constraint,
`b`=both tables in one arc, `–`=no `when`). Reported `Min Period`
column per cell (`u_ff*`=dfxtp_1, `u_dfr`=dfrtn_1, `u_lt`=dlxtn_1).

| var | dfxtp_1/CLK content | → reported | dfrtn_1/CLK_N content | → reported | dlxtn_1/GATE_N content | → reported |
|---|---|---|---|---|---|---|
| A | attr .7; r.5@!D, r.9@D | 0.9 | attr 1.1; f1.3@D, r1.5@!D | 1.5 | — | — |
| B | attr .7; r.9@!D, r.5@D | (0.5 MET, hidden) | attr 1.1; r1.5@!D, f1.3@D | 1.5 | — | — |
| C | attr .7 only | 0.7 | attr 1.1 only | 1.1 | — | — |
| D | r.9@!D, r.5@D (no attr) | (0.5 MET, hidden) | f1.3@D, f1.5@!D (no attr) | *(no row)* | — | — |
| E | b(r.4/f.8)@D | (0.4 MET, hidden) | b(r1.4/f1.8)@!D | 1.4 | — | — |
| F | f.8@D, f.6@!D (no attr) | *(no row)* | attr 1.1; f1.3@D, f1.5@!D | 1.1 | — | — |
| G | r.9@!D, r.8@D | 0.8 | r1.5@!D, r1.4@D | 1.4 | r2.5@!D, r2.4@D | 2.4 |
| H | attr .7; f.9@!D, f.8@D | 0.7 | attr 1.1; f1.5@!D, f1.4@D | 1.1 | attr 2.0; f2.5@!D, f2.4@D | 2.0 |
| I | b(r.9/f1.3)@D | 0.9 | b(r1.5/f1.9)@!D | 1.5 | b(r2.5/f2.9)@!D | 2.5 |
| J | attr .7; b(r.9/f1.3)@D | 0.9 | attr 1.1; b(r1.5/f1.9)@!D | 1.5 | attr 2.0; b(r2.5/f2.9)@!D | 2.5 |
| K | attr .7; r.9@!D, r.8@D | 0.8 | attr 1.1; r1.5@!D, r1.4@D | 1.4 | attr 3.0; r2.5@!D, r1.7@D, r2.1@!D | **1.7** |
| L | attr .7; r.95@!D, r.9@D, r.85@!D | **0.9** | attr 1.1; r1.95@!D, r1.9@D, r1.85@!D | **1.9** | r2.95@!D, r2.9@RESET_B, r2.85@!D | **2.9** |
| M | r.95, r.9 (no `when`) | 0.95 | r1.95, r1.9 | 1.95 | r.7, r.65 | 0.7 |
| N | r.9@!D | 0.9 | r1.95@D, r1.9@RESET_B, r1.85@!D | **1.85** | r2.9 (no when), r2.8@D | 2.8 |
| O | r.9@D | 0.9 | r1.95@!D, r1.9 (no when) | 1.9 | r2.9@!D, r2.8@D | 2.8 |
| P | r.95@D, r.9@D, r.85@D | 0.95 | r1.95@!D, r1.9@!D | 1.95 | r2.9@D, r2.8@!D, r2.7@D | **2.8** |
| Q | r.9@D, r.95@!D | 0.95 | r1.9@!D, r1.95@D | 1.95 | r2.8@!D, r2.9 (no when) | 2.9 |
| R | attr .7; r.5@D | (0.5 MET, hidden) | attr 1.1; r1.0@D | **1.0** | attr 2.0; r1.5@D | **1.5** |

(B/C/D/E/F/G/H/I/J/K rows with "(x MET, hidden)" mean the computed
required was below the 0.6 period → MET → invisible under `-violators`;
absence is consistent with that value, not proof of no row. Rerun at a
lower period or with all values >0.6 removes the ambiguity — the
committed fixture does exactly that.)

## What the exploratory data supports (to be confirmed/refuted by the committed run)

- **Rise-arc vs pin-attr precedence (H1):** a `rise_constraint` arc
  beats `min_period` attr even when *smaller* (R: arc 0.5/1.0/1.5 vs
  attr 0.7/1.1/2.0 → arc values reported; dfxtp's 0.5 was MET-hidden
  but dfrtn/dlxtn show the arc value directly). Arcs alone (no attr)
  produce rows (G/I). `fall_constraint`-only arcs are inert: no row
  without attr (D/F), attr value reported with attr (F/H).
- **Both-table arc (H5):** rise table reported (E/I/J on all three
  cells).
- **Duplicate-arc ordering (H2 — hypothesis says "later arc wins"):**
  refuted as stated. Best-fit empirical rule across A–R: group arcs by
  `when` expression text; first arc per group; the **last when-group
  in library order** supplies the value; arcs with no `when` form one
  group → first arc wins (M). Unconditional duplicates → first (M).
  K's `1.7` (middle arc) over later `2.1` and L/P/Q all fit this rule
  and break first/last/min/max.
- **Pin-attr fallback (H3):** attr-only produces rows on all cells
  (C); attr is reported when only fall arcs exist (F/H).
- **Period/Slack (H6):** `Period` = SDC clock period verbatim
  (0.600000 under viol, 5.000000 under ideal **and** propagated —
  `set_propagated_clock` through `clkbuf_2`/`clkinv_2`/`clkbuf_4` did
  not move it). `Slack = Period − MinPeriod` exactly (−0.90 =
  0.60−1.50; uncertainty 0.1 did not enter either column —
  `viol`-vs-`nounc` equivalence is itself a committed discriminator).

## Committed-run checklist for census.md

For each hypothesis the committed goldens must show (values from
`min_period.reference.json`, not this file):

1. rise-arc/pin-attr precedence — cite `main` (and `arcs`) rows.
2. duplicate conditional-arc ordering — cite `main` `u_lt/GATE_N`
   (3-arc discriminator) and `u_ff/CLK` (2-arc).
3. pin-attr fallback — cite `main` `u_dfr/CLK_N` (attr reported over
   fall arcs) and `arcs`/`noattr` row absence.
4. fall-only arc behavior — cite `noattr`/`arcs` `u_dfr` row absence
   under `viol_*`.
5. both-table selection — cite `both` `u_ff/CLK` (0.900 vs 1.300 vs
   attr 0.700).
6. uncertainty behavior — `viol_unc` vs `viol_nounc` row equality.
7. propagated clock behavior — `viol_prop` `period_ns` column vs
   `viol_unc`.
