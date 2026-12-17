# Comparison — per-variant parsing and delegated−baseline deltas

`emit_drt_probe.py compare` reads `runs/drt-probe/{baseline,delegated}/`
captures and writes `runs/drt-probe/compare/comparison.json`. It is
the port of sky130 `generate_drt_ref.sh` step C (a stdlib Python
heredoc that cannot be imported — it is ported into
`emit_drt_probe.py` with the gf180 adaptations listed below). The
sky130 arithmetic spec is `kurena/tasks/e6-drt-ref/design/golden.md`.

## Per-variant parse (`variants.<name>`)

For `baseline` / `delegated`, from the variant dir:

| Evidence | Extraction |
|---|---|
| `openroad_drt.{command,exit,runtime_s,log}` | `cap_exit`/`runtime`/`command` reuse; log is the parse input. Missing → `ran:false` |
| `openroad.version.txt` | verbatim first lines → `openroad_version` |
| `skipped.txt` | presence → `ran:false`, `skip_reason` |
| `container_reexec.{log,exit,runtime_s}` | `reexec_block`; nonzero exit → variant `handoff_failed` |
| `*.drc.rpt` | non-blank line count → `drc_violations`; file absent/unreadable on a completed run → `output_parse` blocker |
| `*.antenna.rpt` | non-blank line count → `antenna_report_lines` |
| `openroad_drt.log` ANT verdicts | `Found (\d+) net violations` / `Found (\d+) pin violations` — **exactly one match of each required**; `antenna_violations = net + pin` |
| `gcd.drt.<variant>.def` | routed DEF — see DEF metrics below |
| `gcd.baseline.guide` | baseline only — bytes/sha256 recorded |
| markers | `DRT-TIME (\S+) (\d+)` → `*_ms` → seconds (3 decimals, `fnum`); presence map = completed phases; `DRT-BEFORE`/`DRT-TIME` positional split for `phase_warnings` (`reference.md`) |
| `DRT-SURFACE`/`DRT-PROBE` lines | verbatim records → `surface`, `antenna_probe` |
| coded log lines | `^\[(INFO\|WARNING\|ERROR) (\S+?)-` → `warning_error_census` `{level: {code: count}}` (WARNING+ERROR per code; INFO total); `phase_warnings` per marker bucket when `phase_split_status:"ok"`, else `null` + status |

DEF metrics per variant (routed DEF parse; input `gcd.ref.def`
parsed identically for `signal_nets_in_def`):

- `def_units` — `UNITS 1000` DBU → µm conversion factor from the
  DEF `UNITS` line (must equal 1000 for this DEF; a different
  value is a grammar surprise → parse failure, not a scaled guess).
- `nets_entries` — count of `- net (...)` entries inside `NETS`;
  `signal_nets_in_def` / `signal_nets_routed` count entries whose
  net carries `+ ROUTED` (input DEF has none → routed count comes
  from the variant DEF only; `unrouted_signal_nets = in_def −
  routed` recorded).
- `parse_path` — Manhattan point-chain parse over PATH records:
  `NEW`, coordinates, `LAYER`, via tokens, `RECT` (skip),
  `*`-axis repeat **across NEW breaks** (same rule as sky130:
  repeat applies within a path segment, a NEW resets it),
  non-Manhattan segments or nonzero `EXT` abort the parse
  (grammar surprise → `comparison_impossible`, not silent).
- `routed_metrics` — `total_wirelength_um` (Σ Manhattan segment
  lengths × DBU factor), `vias_per_name` (bare-identifier via
  tokens), `via_count_total`, `def_vias` (DEF `VIAS` name list).
- **Via→cut-layer map (gf180 adaptation)** — parse the pinned
  `__nom.tlef` `VIA` blocks. gf180 writes them **indented**
  (` VIA Via1_HH  DEFAULT`, ` END Via1_HH`), so the regex must be
  `^\s*VIA\s+(\S+)` … `^\s*END\s+\1` (re.M) — sky130's
  `^VIA (\S+)` matches nothing here (verified at planning time).
  First `LAYER (\S+)` inside a block = cut layer
  (`Via1`–`Via4`). `via_names_meaning` = `{via_name:
  {cut_layer, layers}}`; DEF `VIAS` entries may be `VIARULE`
  generate-rule names (`ViaN_GEN_*`) → recorded under
  `def_viarule` keys, never silently dropped.
- `vias_per_cut_layer` — **true aggregation by cut layer**
  (differs from sky130's golden, which keys by via-def name —
  see `golden.md` note; the spec asks for per-cut-layer counts
  and gf180 names differ, so this probe reports both
  `vias_per_via_name` and `vias_per_cut_layer`).

Per-variant `parse_status`: `ok` when log + markers + reports +
routed DEF all parsed; granular sub-statuses recorded
(`surface`, `probe`, `times`, `drc_report`, `antenna`,
`routed_def`, `warning_census`, `phase_warnings`). A parse
failure sets `possible:false` + `blocker` — never implies
agreement.

## `deltas` (delegated − baseline, signed)

Emitted only when both variants have `parse_status:"ok"` and a
routed DEF; otherwise `comparison.possible:false` + `blocker`
naming which variant lacks a parseable routed DEF
(`comparison_impossible` at census level):

- `drc_violations` — signed count delta
- `antenna_violations`, `antenna_net_violations`,
  `antenna_pin_violations`
- `total_wirelength_um`, `total_wirelength_pct`
  (`(delegated − baseline) / baseline × 100`; `null` when
  baseline is 0)
- `via_count_total`, `vias_per_cut_layer` (per-layer signed
  deltas; layers present on only one side count as ±full)
- `runtime_ratio` — `delegated.total_route_s /
  baseline.total_route_s` (`null` when baseline is 0/missing)
- `total_route_s` — signed seconds delta

Sky130 measuring sticks for context only (never asserted):
wirelength −1.7581 %, vias +10, runtime ratio ≈1.26 on gcd.

## Determinism and evidence discipline

- All arithmetic is deterministic: integer DBU lengths → µm at
  3 decimals; counts exact; ratios at 6 decimals.
- A grammar surprise (missing/duplicate ANT verdicts, non-M
  path, missing `UNITS`, unexpected `VIA`/`END` pairing, DEF
  NETS count ≠ parsed entries) is a **parse failure recorded as
  data** (`blocker` string), never a patched-over zero.
- `comparison.json` itself is gitignored scratch; the census
  carries only the compact projection (`census.md`).
