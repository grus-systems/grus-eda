# jpeg-guide-optimism-probe — Extraction + metric definitions

All metrics are computed by `emit_guide_optimism_probe.py`
(stdlib only) from the staged upstream files. This document is
the contract: every number in the census traces to a rule here.
Planning-stage verification notes are inline — the implementer
re-verifies, never assumes.

## 0. Shared conventions

- **Units**: DEF/guide coordinates are DBU (1 DBU = 1 nm,
  `UNITS DISTANCE MICRONS 1000`). Wirelengths are reported in DBU
  (integers); SPEF capacitance normalized to PF, resistance to
  KOHM (routed SPEFs declare `*R_UNIT 1 OHM` → ×0.001).
- **Canonical net name**: raw DEF/guide spelling →
  `unescape_guide_name` (gf180 `emit_congestion_probe.py`) →
  join key. SPEF names arrive unescaped (NAME_MAP values are odb
  names; guide SPEFs emit literal names matching the same
  spelling in this design — no backslash-escaped net names exist
  in jpeg, verified).
- **Percentiles**: linear interpolation, rank `q·(n−1)` over the
  sorted values — the sibling convention; ~6 lines stdlib.
- **Determinism**: no randomness, no wall-clock in metric
  outputs; `generated_at`/runtimes are the only volatile fields.

## 1. Routed DEF → per-net geometric ground truth

Input: `upstream/flow/<chain>/jpeg.drt.<chain>.def` (OpenROAD
`write_def` output for BOTH chains — the ours leg runs OpenROAD
`detailed_route` on the grus guide, so both files share the
writer's conventions exactly).

### 1.1 Section + record boundaries

Record splitting reuses `emit_drt_probe.nets_entries` (gf180,
imported): it extracts the `NETS` section, splits on
`^\s+- `, and hard-fails when the entry count ≠ the `NETS <n>`
header — the proven splitter, count-verified. Each entry string
is then parsed per §1.2–1.3. `COMPONENTS` and `GCELLGRID`
sections are separate regex passes over the same file.

- `NETS` section bounds are inside `nets_entries`
  (`^NETS <n> ;` … `^END NETS`, `re.S|re.M`).
- Each `nets_entries` entry is one net record: net name first,
  then decl content and routing statements, `;` terminating the
  last line — pin lists and statements both wrap across lines,
  so the whole entry is parsed before classifying.
- **Decl region vs statement region**: decl content (instance/
  pin groups, `+ USE`/`+ SOURCE`/etc. attributes) precedes the
  first routing statement. A line is a routing statement iff,
  after stripping an optional leading `+`, its first token is a
  statement keyword (`ROUTED`, `NEW`, `FIXED`, `COVER`, `SHAPE`,
  `FOLLOWPIN`, `STRIPE`, `VIRTUAL`, `ANTENNA`, `END`);
  decl continuation lines start with `(` and never match.
  (`TAPER` is NOT a statement keyword — it is a post-layer
  attribute inside a statement, §1.2.) Observed in both files:
  first statement `+ ROUTED`, all continuations bare `NEW`
  (no `+`).
- Pin connections in the decl region: every `( … )` group —
  `( <inst> <pin> )` and `( PIN <name> )` alike — counts as one
  `fanout_pins` (includes the driver; uniform off-by-one,
  documented — bucket edges are pre-registered on this count).
  Coordinate groups never appear in the decl region, so no
  disambiguation is needed.
- Ours DEF has no `SPECIALNETS`; ref's two special nets
  (`VGND`/`VPWR` substrate ties) sit before `NETS` and are never
  parsed. Clock-tree nets (`clk`, `clknet_*_clk`) are ordinary
  `NETS` records.

### 1.2 Routing statements

**Implementation rule**: the statement-region token walk is an
adaptation of `emit_flow_probe._parse_path_taper` — copy its
token loop verbatim (same keyword handling, `*`/last-point
semantics, point/RECT/via-token rules, non-Manhattan and
malformed-grammar `_def_fail`s) and add exactly two things:
(a) capture the layer token at each `ROUTED`/`NEW`/`FIXED`/
`COVER` keyword into `cur_layer` so wire segments attribute to
`wl_dbu_by_layer[cur_layer]` (via layer-pair identity already
lives in `via_names`); (b) count `rect_records`,
`other_statements`, `third_coord_points` as evidence. Anything
else diverging from `_parse_path_taper` breaks the §1
cross-check by construction — that is the point of the check.
Its `_def_fail` raises `drt.DefParseError` (catchable, not a
process exit) — the emitter catches it per file and records
`parse_status: error` with the message, degrade-per-source.

Statement grammar (what the token loop consumes):

```
[+ ] <keyword> <layer> [TAPER] <point>+ [ <via_name> | RECT ( dx1 dy1 dx2 dy2 ) | <modifiers> ]
```

Observed keywords: `ROUTED` (always `+`-prefixed, first
statement of a record) and `NEW` (bare, all continuations —
~330k statements/file). `TAPER` is a **per-statement attribute
token after the layer token** (`NEW <layer> TAPER ( x y ) …` —
58 occurrences in `jpeg.drt.ref.def`, 0 in ours; verified):
consume and ignore it, the following point groups carry the
geometry. `FIXED`/`COVER`/`SHAPE`/`FOLLOWPIN`/`STRIPE`/`VIRTUAL`/
`ANTENNA`/`END`/`MASK` counted in `other_statements` if ever
seen (expected 0 — any nonzero count is warning evidence, not a
parse failure).

- **Point**: `( x y )` or `( x y z )` — a third coordinate is
  ignored (always `0` in both files: 1,579 ours / 1,515 ref;
  counted as `third_coord_points` evidence). Bare `x y` tokens
  (no parens) are legal DEF — supported, not observed.
- **`*` coordinate**: repeats the last explicit value *on that
  axis* within the net record; `last_x`/`last_y` update on
  every point of every wire statement (including the anchor
  point of via/RECT statements) and reset at each net record.
- **Wire**: ≥2 points → per consecutive pair
  `|dx| + |dy|` added to `wl_dbu_by_layer[layer]` and
  `wl_dbu_total`. Segment continuity resets at each statement
  keyword (`ROUTED`/`NEW`/…) — the first point of a statement
  never joins the previous statement's last point (via
  statements contribute 0 length this way). Statements are
  independent path pieces — the metric is the literal segment
  sum (no geometric dedup; both sides use consistent
  definitions, and overlapping collinear duplicates are not
  emitted by `detailed_route` in practice). A segment with both
  `dx` and `dy` nonzero is non-Manhattan → `parse_status:
  error` (grammar surprise; sibling parsers fail loudly on it —
  never seen in either file).
- **Via**: every bare identifier token in path position —
  `[A-Za-z_][\w.\[\]/:]*`, after the layer token and optional
  `TAPER`, outside `()` — counts as one via (`via_count += 1`,
  `via_names[name] += 1`).
  This is the `_parse_path_taper` rule verbatim so totals
  cross-check exactly; observed form is the 1-point record
  `NEW <lower_layer> [TAPER] ( x y ) <via_name>` (verified: 0
  multi-point+via statements, 0 orphan single-point statements
  in ours DEF). The statement's layer token is the via's
  *lower* layer (the `drt/emit.rs` convention, which the
  OpenROAD-written files follow identically — verified on
  `L1M1_PR_MR`/`M1M2_PR`/`M2M3_PR` records).
- **RECT**: a `( dx1 dy1 dx2 dy2 )` 4-field group or a `RECT`
  keyword → `rect_records += 1`, excluded from wirelength and
  via counting. (2,310 ours / 2,181 ref — pin-access shapes.)

Per-net record emitted to `extract/def/<chain>.json` (and later
`compare/per_net.<chain>.jsonl`):
`{name, fanout_pins, wl_dbu_total, wl_dbu_by_layer{}, via_count,
via_names{}, rect_records, other_statements, third_coord_points,
is_clock}`.

`+`-prefixed keywords (`ROUTED`/`COVERED`/`FIXED`) may carry an
optional width integer after the layer token — consumed, not
observed in either file.

**Independent cross-check**: `emit_flow_probe.
def_metrics_sky130(def_path)` (imported, unmodified) re-parses
the same DEF with the flow probe's proven `_parse_path_taper`
tokenizer and returns design-level `{wirelength_dbu,
via_count_total, vias_per_name, nets_total, nets_routed,
def_vias}`. The extract phase records
`def_crosscheck.<chain> = {wl_match, via_match, via_names_match,
expected, actual}` — per-net sums MUST equal its totals
exactly (integer quantities: any difference is a bug, per
AGENTS.md lesson 5, not a tolerance). `nets_routed` vs
`nets_total` also evidences unrouted nets (expected: all routed
— `detailed_route` completed both chains).

Parse sanity gates (recorded, degrade-per-source): `nets_parsed`
must equal the `NETS <n>` header count (enforced inside
`nets_entries`); per-net counters (`via_count`, `rect_records`,
`other_statements`, `third_coord_points`) reconcile against the
token walk. A structural failure
(section missing, unbalanced records, non-integer coordinates
outside `*`, non-Manhattan segment) → `parse_status: error`
with line number → `def_parse` blocking class.

### 1.3 Clock classification (Q5)

Two passes over the same routed DEF (verified = flow probe's
Tcl rule, `flow_probe.sh` instance census, lines ~706-728):

1. `COMPONENTS` records `- <inst> <celltype>` → clock-cell
   instance set = celltype matching `*clkbuf*`, `*clkinv*`,
   `*clkinvlp*`, or `*bufinv*` (the sky130 clock-cell family —
   plain inverters and `inv_*` dummy loads are NOT clock cells,
   same boundary the flow probe records).
2. A `NETS` record is `is_clock` iff any decl-region pin group
   names a clock-cell instance. **Equivalence note**: the Tcl
   rule marks a net clock when ANY pin of a clock-cell instance
   touches it (no IoType filter on the marking loop — input
   pins count too); the DEF decl lists every pin connection, so
   "any pin group names a clock-cell instance" is the identical
   predicate. Planning verification on `jpeg.drt.ours.def`:
   629 clock nets / 628 clock cells = `flow_probe_census.json`
   `comparison.metrics.clock_net_count.ours` /
   `clock_cell_instances.ours` exactly; ref expected 608
   (census `…ref`). The emitter records both counts + the
   census-quoted expectation as `clock_classification_check`
   evidence — a mismatch is a warning, not a block (the DEF-side
   rule is the spec'd classifier; the Tcl count is
   cross-evidence).

### 1.4 GCELLGRID

Parse `GCELLGRID X <start> DO <n> STEP <step>` and `Y …` →
`{origin_x, origin_y, step_x, step_y, nx, ny}`. Both routed DEFs
carry `X 0 DO 147 STEP 6900` / `Y 0 DO 148 STEP 6900`
(verified). The context legalized DEFs are cross-checked; any
disagreement → warning evidence. This grid drives §2.

## 2. Guide file → guide-implied wirelength + vias

Input: `upstream/flow/<chain>/*.guide` — per-net
`name`/`(`/`xlo ylo xhi yhi <layer>`/`)` blocks, parsed by
`parse_guide_file` (gf180 `emit_congestion_probe.py`, sys.path
import — returns `(raw_name, key, boxes)`).

### 2.1 Segment emission (`boxToGlobalRouting` rule)

Per net, boxes in file order; per box `(xl, yl, xh, yh, layer)`
with grid `(tw, th)` = GCELLGRID steps (§1.4):

```
x0 = tw*(xl//tw) + tw//2 ; y0 = th*(yl//th) + th//2
x1 = tw*(xh//tw) - tw//2 ; y1 = th*(yh//th) - th//2
if x0==x1 and y0==y1:            emit zero-length seg (l,l)
while y0==y1 and x0+tw <= x1:    emit h-seg, x0 += tw
while x0==x1 and y0+th <= y1:    emit v-seg, y0 += th
```

(integer floor division — coords are non-negative; this is
`crates/grus-eda-core/src/sta/parasitics.rs:898-916` verbatim —
the two `while`s are sequential, not exclusive: the h-loop can
leave `x0 == x1`, after which the v-loop's guard is re-evaluated;
port the structure, not the intent. A box ending mid-cell drops
that cell; a box wholly inside one cell gives `x1 < x0`/`y1 <
y0` and is dropped — both faithful.)

- `implied_wl_dbu_by_layer[layer]`: h-segs contribute `tw`,
  v-segs `th`; zero-length segs contribute 0.
- `implied_wl_dbu_total` = sum.

### 2.2 Via pairing (`updateVias` rule)

Single forward pass over the net's segment list in emission
order (`parasitics.rs:918-935`): for consecutive `(s1, s2)`,
if `s1` is zero-length, `s1.l0 + 1 == s2.l0`, and `s1`'s point
equals `s2`'s init or final point → `s1.l1 = s2.l0` (via
upgrade); symmetrically a zero-length `s2` below `s1`'s layer is
raised (`s2.l0 = s1.l1`).

- `implied_via_count` = segments that are zero-length AND have
  `l0 != l1` after the pass.
- `implied_stub_selfloops` = zero-length same-layer segments
  (dead stubs — recorded, they carry R but no wirelength).
- `implied_via_pairs[layer_pair]` histogram keyed
  `{seg.l0_layer}_to_{seg.l1_layer}` in emission order —
  direction is preserved verbatim (`met1_to_li1` downward pairs
  exist in both guides, verified; do NOT normalize to
  lower→upper), global per chain.

Layer rank for `l0+1==l1`: routing-layer order parsed from the
stamped `sky130_fd_sc_hd__nom.tlef` — `LAYER <name>` statements
with `TYPE ROUTING` in file order → `{li1:0, met1:1, met2:2,
met3:3, met4:4, met5:5}` (verified in the TLEF at planning). A
guide layer name absent from the map → `parse_status: error`
for that net's record (counted, not fatal to the file).

**Exclusions (documented asymmetry)**: pin-attach vias
(`pin_node_lookup` conn→conn+1 in the RC model) are NOT counted
in `implied_via_count` — they are per-pin constants the routed
side cannot separate from physical vias either; the segment-level
count is the guide-topology quantity. Dead-island semantics do
not affect wirelength/via counts.

Planning check: `jpeg.ours.guide` implied total
1,400,555,100 DBU (47,196 nets) — implementation must reproduce
this total ±0 before compare runs (self-check recorded as
`implied_wl_selfcheck`).

## 3. SPEF → per-net RC

Inputs: `upstream/accuracy/<chain>/<guide|routed>.spef`.

### 3.1 Structure handling (verified on all four staged SPEFs)

- Unit headers `*T_UNIT`/`*C_UNIT`/`*R_UNIT` recorded verbatim;
  values normalized: cap → PF (all files PF), res → KOHM.
  Measured: both guide SPEFs declare `*R_UNIT 1 KOHM`
  (grus `sta --spef-out` and OpenROAD `estimate_parasitics
  -spef_file` alike); both routed SPEFs declare `*R_UNIT 1 OHM`
  (OpenRCX) → ×0.001. Sanity anchor: guide RES edges carry the
  sky130 via R values directly (0.0093 KOHM = 9.3 Ω mcon,
  0.0045 = via1, 0.00341 = via2/3); routed SPEF shows the same
  edges in OHM (9.3, 4.5, 3.41).
- `*NAME_MAP` exists **only in the routed SPEFs** (OpenRCX
  writer): one `*NAME_MAP` header + `*<n> <name>` entries.
  Guide SPEFs (both writers) emit literal net names — 0
  `*NAME_MAP` lines, every `*D_NET` name literal
  (47,196 ours / 47,175 ref per file, verified). `*D_NET *n`
  resolves through the map;
  unresolvable `*n` → `parse_status: error` for that net
  (counted).
- Per-net block grammar (verified):
  `*D_NET <name> <cap>` → optional `*CONN` pin section
  (`*P`/`*I` lines) → `*CAP` entries → `*RES` entries →
  `*END` → blank line → next `*D_NET`. State machine: current
  net + current section (`CAP`/`RES`/other); entries counted
  only inside their section.
- `*D_NET <name> <cap>` → `cap_pf` = header value in PF — the
  total the STA surface consumed (per e4-guides.md this includes
  pin-wire cap halves; it is the authoritative per-net total,
  NOT recomputed from `*CAP`).
- `*CAP` entries, two shapes by field count:
  `idx <node> <cap>` (3 fields — node cap; node refs are
  `<net>:<idx>` or `<net>:<letter>` and may themselves be `*n`
  NAME_MAP refs — **not resolved**, they are only counted) and
  `idx <nameA> <nameB> <cap>` (4 fields — coupling cap; present
  ONLY in routed SPEFs: ~978k entries ours-routed vs 0 in both
  guide SPEFs, verified) → `coupling_cap_entries += 1`,
  excluded from `cap_pf` (the header total already accounts for
  them as the tool defines it).
- `*RES` entries always `idx <a> <b> <r>` (4 fields — verified
  0 three-field RES entries in all four files) →
  `res_kohm_sum += r` (normalized to KOHM),
  `res_entries += 1`. `res_kohm_sum` is a structural sum over
  RC-tree edges — a defined comparable metric, NOT a
  pin-to-pin resistance; documented in `methods`.

Per-net record: `{name, cap_pf, res_kohm_sum, cap_entries,
coupling_cap_entries, res_entries}` → `extract/spef/
<chain>.<stage>.json`.

## 4. Join + net classes

Per chain, join DEF geometry × guide implied × guide SPEF ×
routed SPEF on canonical name. `join_coverage` records each
source's net count + joined count + per-source-only counts
(expected: all four ≈ 47k; SPEF/guide/DEF name sets verified
equal at planning — residual mismatches are data).

- `net_class`: `clock` if `is_clock` else `signal`.
- `fanout_bucket` on `fanout_pins`: `1`, `2`, `3-4`, `5-8`,
  `9-16`, `17-32`, `33+`.
- `wl_bucket` on `wl_dbu_total`: `<20k`, `20k-100k`,
  `100k-500k`, `>=500k` DBU (pre-registered fixed edges).

## 5. Question metrics (all per chain, all by `net_class`)

- **Q1 wirelength**: for nets with `implied_wl_dbu_total > 0`,
  `wl_ratio = wl_dbu_total / implied_wl_dbu_total`,
  `wl_delta_dbu = wl_dbu_total - implied_wl_dbu_total`.
  Nets with implied = 0 (single-cell guides emit only
  via-candidates) → counted in `implied_zero` and excluded from
  ratio stats (delta still recorded). Distribution per scope:
  `all`, `signal`, `clock`, each `fanout_bucket`, each
  `wl_bucket`.
- **Q2 layers**: `routed_share[layer] = Σ wl_dbu_by_layer /
  wl_dbu_total`, `implied_share[layer]` likewise; per-layer
  `delta_share` + absolute `wl_dbu` totals per layer. Layers
  present on one side only record share 0 on the other.
- **Q3 vias**: `via_delta = via_count - implied_via_count`,
  `via_ratio` (implied > 0); totals per chain both sides;
  `routed_via_names` histogram (global, full map — ~dozen
  names); `implied_via_pairs` histogram (global).
- **Q4 RC**: `cap_ratio = routed.cap_pf / guide.cap_pf`,
  `res_ratio = routed.res_kohm_sum / guide.res_kohm_sum`
  (guide value > 0 guard; zeros counted); stage totals
  `Σ cap_pf`, `Σ res_kohm_sum`, entry counts — per class.
- **Q5**: every Q1–Q4 distribution is emitted inside
  `by_class: {signal, clock}` — the decomposition IS the
  clock/signal split; `q5_clock_signal` adds a compact summary
  (median `wl_ratio`, `cap_ratio`, `via_delta` per class +
  class wirelength/RC totals share).
- **Q6**: `engine_contrast` — per-metric ours-vs-ref deltas
  (median `wl_ratio`, `cap_ratio`, layer-share deltas, via
  totals) + `optimism_context` quoting
  `guide_accuracy_probe_census.json` measured optimism:
  `designs.jpeg.chains.<c>.guide_vs_routed.wns_tns_deltas.
  {lat_min,lat_max,wcs_setup,wns_setup_ns}` — quoted verbatim,
  never recomputed (same discipline as the accuracy probe's
  `guide_overlap_context`).

All distribution blocks use the sibling shape:
`{n, min, median, p90, max, mean}` for ratios/deltas plus
`abs`/`signed` variants where sign matters (`wl_delta_dbu` is
signed; ratios are non-negative by construction — a negative
ratio is impossible, recorded if seen).
