# Comparison — `emit_congestion_probe.py compare`

`compare` reads scratch captures and writes
`runs/congestion-probe/compare/comparison.json` with four blocks:
`usage_dump` + `reference_log` (parsed reference evidence),
`grid_comparison`, `aggregate_comparison`, `guide_comparison`,
`readback_comparison`. Every block carries `possible: bool` +
`blocker: str|null`; missing or unparsable evidence yields
`possible:false` — the census must say comparison was impossible
rather than imply agreement or disagreement. All parsing is
stdlib `re`/`json`; nothing here executes OpenROAD or grus-eda.

## `usage_dump` — parse `ref/gcd.ref.usage.txt`

Format (committed sky130 method): comment headers
`# origin_x_dbu N`, `# origin_y_dbu N`, `# tile_dbu N`, `# nx N`,
`# ny N`, then rows `H x y usage capacity` / `V x y usage
capacity` emitted only where `usage > 0 || capacity > 0`.

- `parse_status`: `ok` | `missing` (file absent) | `invalid`
  (headers missing/malformed, non-integer fields, unknown row
  prefix).
- `grid`: `{origin_x_dbu, origin_y_dbu, tile_dbu, nx, ny}` — all
  integers; `tile_dbu` is single-valued because the Tcl hard-errors
  on non-square tiles.
- `totals`: `capacity = Σ capacity`, `usage = Σ usage`,
  `overflow = Σ max(0, usage - capacity)` over **all** emitted
  rows (H and V together); `row_count`; `h_rows`/`v_rows`.
- `per_direction`: `{H: {capacity, usage, overflow, rows},
  V: {capacity, usage, overflow, rows}}`.
- Absent rows are zero by construction — summing emitted rows
  equals summing the full edge population.

## `reference_log` — parse `ref/openroad_route.log`

Corroborating metrics from `global_route -verbose`, each with its
own `parse_status` (`ok`/`unavailable`): `min_routing_layer`,
`max_routing_layer` (GRT layer-range lines), `layer_adjustment`
(GRT adjustment line), `grid_origin` (GRT grid-origin line, when
printed), `total_wirelength_um` (`Total wirelength: N um`),
`routed_nets` (`Routed nets: N`), `final_congestion` (the
`Total` row of the final per-layer congestion table when present,
else `unavailable`). These are secondary evidence — the usage
dump is the primary capacity/demand source. Exact log phrasing is
pinned by the container's OpenROAD build; regexes are tuned
against the real log at implement time and recorded in the
emitter.

## Ours-side evidence (read from `probe/*.json`)

`ours_congestion` (from `congestion.json`) and `ours_route` (from
`route.json`) carry the parsed stdout metrics per `harness.md`:
grid `{nx, ny, tile_w_dbu, tile_h_dbu, origin_x_dbu: null,
origin_y_dbu: null}`, totals `{total_capacity, total_demand,
total_overflow}`, `{max_edge_overflow, top_05pct_overflow,
overflow_gcells, grid_cells}`, runtimes, and for route
`{guide_nets, guide_boxes, guide_path, guide_sha256,
completed}`. `parse_status` per group mirrors the probe record.

Demand/capacity mapping note (recorded verbatim in
`comparison.json.notes`): ours `total_demand` is the OpenROAD
usage-dump `usage` column's counterpart — both are per-edge
routing demand summed over H+V edges; ours `total_capacity` is
the derated (0.3) capacity counterpart of the dump's `capacity`
column. Both sides cover **Metal2–Metal5 only**: OpenROAD via
`set_routing_layers -signal Metal2-Metal5`, grus-eda because
`GCellGrid::build` skips `routing_layers[0]` (Metal1 — gf180 has
no li1, verified in `overview.md`).

## `grid_comparison`

Per-field comparison, `possible:true` when the usage dump parsed
(`ok`) and the congestion probe produced a parsed grid line:

| field | reference | ours |
|---|---|---|
| `origin_x_dbu` | dump `origin_x_dbu` | `null` (not printed) → `unavailable` |
| `origin_y_dbu` | dump `origin_y_dbu` | `null` → `unavailable` |
| `tile_width_dbu` | dump `tile_dbu` | `tile_w_dbu` |
| `tile_height_dbu` | dump `tile_dbu` | `tile_h_dbu` |
| `nx` | dump `nx` | stdout `nx` |
| `ny` | dump `ny` | stdout `ny` |

Each field reports `{reference, ours, status}` with status
`equal` | `mismatch` | `unavailable` (one side missing) |
`impossible` (both sides missing). `grid_geometry_match` =
`true` only when every *available* field is `equal` **and** both
origins were available and equal — with ours origins
unavailable this can never be `true` in practice; record
`all_available_fields_equal` separately so a tile/nx/ny match is
still visible. `meaningfulness` note: when `nx`/`ny`/tile differ,
the per-edge populations differ and aggregate gaps conflate grid
geometry with routing demand — recorded as a note, not a blocker.

## `aggregate_comparison`

Three metrics — `capacity`, `demand` (ref `usage` vs ours
`total_demand`), `overflow` (ref derived `Σ max(0,u-c)` vs ours
`total_overflow`):

```jsonc
{"capacity": {"reference": 12345, "ours": 12000,
              "diff": -345, "diff_percent": -2.79,
              "abs_percent": 2.79, "status": "ok"},
 "demand":   {…}, "overflow": {…}}
```

- `diff = ours - reference` (signed; ours minus ref per spec).
- Capacity/demand are integers on both sides (dump ints; ours
  `{:.0}` output parsed as int). Overflow: ref is an integer sum;
  ours prints `{:.1}` — record the parsed float and compute `diff`
  as a float; the "integer gap" rule applies to capacity/demand,
  overflow's fractional part is recorded honestly, not rounded.
- `diff_percent = 100 * diff / reference`; when `reference == 0`
  → `diff_percent`/`abs_percent` are `null` and `status` is
  `undefined_zero_reference` (never divide by zero, never imply
  agreement).
- `possible:false` + `blocker` when the usage dump is
  `missing`/`invalid` or the corresponding ours metric is
  unparsable — per-metric `status:"impossible"` with the blocker
  named, other metrics still computed when their inputs exist.
- `grid_geometry_match`/`all_available_fields_equal` is echoed
  into this block as `grid_note` for interpretation.

## `guide_comparison`

Inputs: `ref/gcd.ref.guide` and `probe/gcd.ours.guide`, parsed by
the stdlib guide parser (below). `possible:false` + `blocker`
when either file is missing/unparsable or the reference guide
has zero boxes.

### Guide parser (stdlib-only)

P-GR text format emitted by both OpenROAD `-guide_file` and
grus-eda `write_guides`: repeated blocks of a net-name line, a
`(` line, box lines `xlo ylo xhi yhi layer`, and a `)` line.

- Net key: the name token with backslash escapes resolved
  (`\X` → `X`) — both writers escape `[ ] \` whitespace `; ( ) #`
  identically, so unescaped keys match across files; raw spelling
  is kept for display in worst-nets output.
- Box: four integers (DBU) + layer name kept as an opaque string
  (layer-aware comparison uses string equality — both sides emit
  LEF layer names `Metal2`–`Metal5`).
- Malformed line / truncated block / non-integer coordinate →
  `parse_status:"invalid"` with the 1-based line number; empty
  file → `ok` with zero nets (comparison then reports
  `possible:false`, `blocker:"<side> guide has no boxes"` only
  when it is the *reference* side; an empty ours guide is a valid
  measurement of zero overlap).

### Metrics (mirroring `guide.rs` test arithmetic exactly)

For each reference net `n` with boxes `R_n`, and ours boxes `O_n`
of the same normalized net name:

- A ref box `rb` is **covered (any-layer)** when ∃ `ob ∈ O_n`
  with strict interior overlap:
  `ob.xl < rb.xh && rb.xl < ob.xh && ob.yl < rb.yh && rb.yl < ob.yh`
  (integer DBU; touching edges do not count).
- A ref box `rb` is **covered (layer-aware)** when the same holds
  for some `ob` additionally requiring `ob.layer == rb.layer`.
- Per-net `share_n = covered_any(R_n) / |R_n|`; a ref net absent
  from ours gets `share 0.0` and counts as missing.

Reported:

- `ref_boxes`, `ours_boxes` (ours counts all parsed ours boxes
  including nets absent from the reference), `box_delta =
  ours - ref`, `box_delta_percent = 100*delta/ref_boxes`
  (`null`/`undefined_zero_reference` when `ref_boxes == 0`).
- `box_weighted_overlap = covered_any_total / ref_boxes` — the
  E4.1 measuring stick (≥0.70 provisional).
- `layer_aware_weighted_overlap = covered_layer_total /
  ref_boxes`.
- `per_net`: `median_share` = upper median
  (`sorted_shares[len//2]`, mirroring the Rust test — not the
  average of two middles), `min_share`, `nets_below_070` = count
  of `share < 0.70` over **all** reference nets (missing nets
  included as 0.0), `ref_nets`, `nets_with_shares`.
- `missing_nets` (in ref, absent in ours), `ours_only_nets`
  (in ours, absent in ref).
- `over`/`under` net counts: matched nets with
  `|O_n| > |R_n|` / `<`, plus missing nets counted `under`
  (delta `-|R_n|`) and ours-only nets counted `over` (delta
  `+|O_n|`) — same convention as the Rust test's `rel_deltas`.
- `worst_nets`: up to **10** reference nets sorted by `share`
  ascending (ties by net name for determinism), each
  `{name, share, ref_boxes, ours_boxes}`; ours-only nets are not
  in this list (they have no reference share) but are counted in
  `ours_only_nets`.
- `layer_histogram`: boxes per layer name for **both** guides
  (`{reference: {Metal2: n, …}, ours: {…}}`) — the spec's
  "guide layer histogram" evidence.
- E4.1/E4.2 flags recorded as `e41_weighted_ok` (≥0.70) and
  `e42_box_count_ok` (|delta_percent| ≤ 15%) — measuring-stick
  annotations only, never support claims.

## `readback_comparison`

Side-by-side of the two legs' parsed log counts (taxonomy in
`reference.md`): `{reference: {…counts}, ours: {…counts},
deltas: {grt_0234: ours-ref, est_0026: …, other_errors: …}}` plus
per-leg `exit_code`, `runtime_s`, `spef_present/bytes/sha256`,
`estimate_completed`, `parse_status`, `skip_reason`. `possible:
false` only when both legs are absent (nothing to compare); a leg
that ran with warnings is a finding, not impossibility.
`GRT-0008` lines are counted (`grt_0008_count`) but explicitly
excluded from failure reasoning; `EST-0026`/`GRT-0234` counts are
the substantive readback signal — a guide OpenROAD cannot map
back to DEF nets shows up here.
