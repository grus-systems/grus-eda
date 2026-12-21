# jpeg-cts-variance-probe — Analysis legs (the scored surface)

All four post-CTS DEFs — `{jpeg,picorv32} ×
{ours,ref}` — are scored on **one identical
analysis-only Tcl** in the pinned container: the
`jpeg-cts-probe` template verbatim through
`check_placement`, plus one added degradable stage
(`node_arrivals`). Tokens `LIB TLEF LEF DEF SDC`;
`LIB`/`TLEF`/`LEF` identical on all four legs, `DEF`
differs per leg, `SDC` differs per design
(`/work/tests/designs/<d>/<d>.sdc`). Same "identical
surface taken literally" discipline as the sibling —
stronger claim now: our sink-arrival and topology
captures must **reproduce the committed
`cts_probe_census.json` values field-for-field**
(`reference_recheck.surface_identity`), which is
the empirical proof that the surface is identical.

## Why the surface is inherited, not redesigned

The spec requires "the identical OpenROAD STA
surface used by the jpeg CTS probe (placement
parasitics, propagated clock)". The sibling
established — by measurement — that
`estimate_parasitics -placement` is
propagation-state sensitive: the clock must be
propagated **before** parasitic estimation or the
clock-tree nets are under-annotated (~0.28 ns
latency error on jpeg ref). The inherited ordering
is therefore load-bearing and copied verbatim:

```
read_inputs:  read_liberty/read_lef×2/read_def/read_sdc
              → set_propagated_clock [get_clocks core_clk]
parasitics_placement: set_wire_rc -layer met2
              → estimate_parasitics -placement
metrics:      report_clock_skew -setup/-hold
              → worst_clock_skew -setup/-hold
              → sink_arrivals.tsv sweep (per register
                clock pin: arrival_max_rise + DEF net
                name via db findInst+MTerm+ITerm getNet)
              → WNS/TNS (sta::worst_slack /
                total_negative_slack, -max/-min)
node_arrivals: node_pins.tsv (NEW — see below)
instance_census: clk_cells.tsv + DEF scalars
check_placement: CHECK_BEGIN/END block (last)
exit
```

Each stage bracketed `ANALYZE-BEFORE <stage>` /
`ANALYZE-TIME <stage>_ms <elapsed>` (shared
`RE_ANALYZE_*` parsers). `ANALYZE_STAGES` gains
`node_arrivals` between `metrics` and
`instance_census`.

## DEF staging (why copies, not in-place reads)

Identical to the sibling: each leg analyzes a
byte-copy staged inside this probe's scratch —

| Leg | Source (read-only) | Staged at |
|---|---|---|
| `jpeg/ours` | `runs/cts-variance-probe/jpeg/ours/jpeg.cts.ours.def` | `runs/cts-variance-probe/analyze/jpeg/ours/jpeg.cts.def` |
| `jpeg/ref` | `runs/cts-variance-probe/jpeg/ref/jpeg.cts.def` | `runs/cts-variance-probe/analyze/jpeg/ref/jpeg.cts.def` |
| `picorv32/ours` | `runs/cts-variance-probe/picorv32/ours/picorv32.cts.ours.def` | `runs/cts-variance-probe/analyze/picorv32/ours/picorv32.cts.def` |
| `picorv32/ref` | `runs/cts-variance-probe/picorv32/ref/picorv32.cts.def` | `runs/cts-variance-probe/analyze/picorv32/ref/picorv32.cts.def` |

Rationale (sibling precedent): the Tcl derives
output paths from the DEF's directory, so outputs
land in this probe's tree; copies give every leg
an identical DEF basename so the four generated
Tcls are identical modulo the `/work/` input-path
tokens — `tcl_identical_modulo_input_paths`
asserted at compare time (same blanking rule:
every line containing `/work/` removed, rest
diffed). `staged_def.{path,bytes,sha256,
source_path,source_sha256,matches_source}` recorded
per leg; `matches_source:false` is data, never a
silent substitution. Missing source DEF →
`skipped.txt`, other legs still run.

## The one addition: `node_arrivals` stage → `node_pins.tsv`

**Purpose (Q3 supporting evidence):** per-level
*node* arrival times — the arrival at each
clock-tree buffer's output pin — so the variance
decomposition can be cross-checked against where
spread actually accumulates level-by-level, not
only via the sink-side nested ANOVA.

**Capture spec (degradable — never blocks the
leg):**

- Enumerate clock-cell instances once:
  `foreach inst [$block getInsts]` filtered by
  `string match "clk*" [$inst getName]` — the
  same selection rule as `instance_census`
  (verified: zero `clk*` instances in both placed
  DEFs' COMPONENTS; both engines prefix every
  inserted cell).
- For each clk inst, emit one row per **signal**
  pin (non-special net) to `node_pins.tsv`:
  `inst \t port \t iotype \t net \t
  arrival_max_rise` where `-` marks an
  unresolvable arrival. Columns:
  - `inst` — db inst name (== `clk_cells.tsv`
    `iname`).
  - `port` — MTerm name (`A`, `X`, `Y`, …).
  - `iotype` — `[$it getMTerm] getIoType`
    (INPUT/OUTPUT) — lets Python pick OUTPUT
    rows as node arrivals without a per-master
    pin-name table.
  - `net` — DEF net name (`[$it getNet] getName`).
  - `arrival_max_rise` — the STA-side arrival.

- **STA-side arrival resolution** — the one
  non-trivial piece. The db iterm has no timing
  value; the sta pin does. Implementer verifies
  on the pinned image (record the working
  accessor in the leg record, `node_pins.
  accessor`): preferred path is a single
  `all_instances` pass building a
  name→instance array (clk insts are top-level,
  names match db `getName`), then per clk inst
  `get_pins -of $sta_inst` matched to db iterms
  by `port_name`, `get_property $p
  arrival_max_rise` inside `catch` (power pins
  and undriven/dangling dummy outputs may have
  no arrival → `-`, counted never zeroed).
  Fallback if the sta enumeration proves
  unusable: emit db-side rows with arrival `-`
  and set `node_pins.status:
  arrivals_unavailable` — the stage still
  completes, Q3's decomposition is unaffected
  (it consumes sink arrivals + topology only).
- Counters appended to the leg record:
  `node_pins.rows`, `node_pins.arrivals_resolved`,
  `node_pins.arrivals_missing`,
  `node_pins.sta_instances_matched` /
  `sta_instances_missed` (db clk count vs sta
  clk count — a large miss is a finding, not a
  silent drop).

**What it is not:** not a second sink sweep
(register clock pins are already in
`sink_arrivals.tsv`); clk* instances are never
registers so there is no overlap. Dummy-load
cells are included (their OUTPUT pins may lack
arrivals — recorded, they are not sinks anyway).

## Per-leg captures (`analyze/<design>/<engine>/`)

| File | Content |
|---|---|
| `<design>.cts.def` | staged byte-copy (hash + `matches_source`) |
| `analyze.tcl` | generated Tcl (identical modulo `/work/` tokens) |
| `openroad_analysis.{command,exit,runtime_s,log}` | process quartet |
| `analysis_scalars.tcl` | `set k v` scalars (same keys as sibling) |
| `sink_arrivals.tsv` | per-pin `arrival_max_rise` + net (~1.6k–4.4k lines) |
| `clk_cells.tsv` | per-instance `name master in_nets out_nets out_fanouts` (identical format) |
| `node_pins.tsv` | per-pin `inst port iotype net arrival` (NEW) |
| `skipped.txt` | present only when the leg's source DEF was absent |

Phase-level: `analyze/container_reexec.{log,
exit,runtime_s}`, `analyze/openroad.version.txt`.

## Leg record → `ok` criteria

`analysis.<d>.<e>.ok` = `exit_code == 0` **and**
every `ANALYZE-TIME` marker completed **and**
`analysis_scalars.tcl` parsed with at least
`wcs_setup`, `wcs_hold`, `lat_min`, `lat_max`,
`sink_pins` — zero exit alone is never success
(sibling precedent). `node_pins.tsv` absence or
zero resolved arrivals degrades to a warning +
`node_arrivals: unavailable`, never to leg
failure. Failure mapping (feeds
`first_blocking_class`, see `census.md`) is the
sibling taxonomy unchanged: `def_parse` /
`analysis_crash` / `clock_identification` /
`placement_illegal` / `output_parse`.

## What analysis does NOT do

No `extract_parasitics`, no SPEF write/read, no
second parasitic surface, no `report_cts*`, no
timing exceptions, no multi-corner, no
`set_propagated_clock` variants beyond the
single explicit call — and no wire geometry
queries (geometry is host-side DEF/LEF parsing,
`measurement.md`; `getTermBBox`-class db queries
are deliberately not used so the Tcl stays
minimal-diff vs the sibling).
