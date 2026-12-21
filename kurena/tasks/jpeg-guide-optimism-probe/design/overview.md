# jpeg-guide-optimism-probe — Overview

Measurement-only probe: the guide-accuracy probe established that
both engines' guide-stage STA estimates are systematically
optimistic (routed is worse than estimated; the grus guide less so
than OpenROAD's) — this probe decomposes *where* the bias comes
from by confronting per-net guide assumptions with per-net routed
reality on sky130 jpeg. The routed DEF is the geometric ground
truth (actual wire segments, vias, layers per net are directly
parseable); the guide files carry the per-net boxes the estimate
was built from; the guide-stage and routed SPEFs carry the exact
per-net RC each STA surface consumed. All quantities are extracted
by a stdlib-only Python emitter — **no OpenROAD, no grus-eda, no
cargo, no container**: every input is a hash-verified reuse of
prior probe artifacts.

**Measurement only: no production changes, no router or parasitic
changes, no re-running of detailed routing or STA where
hash-verified artifacts survive.**

## The measured artifacts (per chain)

Two chains, both jpeg, both routed by OpenROAD `detailed_route` +
`write_def` inside the pinned `librelane:3.0.16` container — the
chains differ in guide provenance (and upstream placement/CTS),
which is exactly the engine contrast question 6 asks about:

| chain | guide file → implied WL/vias | routed DEF → actual WL/vias/layers | guide-stage SPEF → RC | routed SPEF → RC |
|---|---|---|---|---|
| `jpeg.ours` (`guide_engine: grus`) | `chain-ours/route/jpeg.ours.guide` — `grus-eda route --guide-out` | `route-ours/jpeg.drt.ours.def` | `spef/jpeg.ours.guide.spef` — `grus-eda sta --parasitics guide --spef-out`, consumed by `read_spef` | `surfaces/jpeg/ours/routed/routed.parasitics.spef` — OpenRCX `extract_parasitics` + `write_spef` |
| `jpeg.ref` (`guide_engine: openroad`) | `chain-ref/jpeg.ref.guide` — OpenROAD `global_route -guide_file` | `chain-ref/jpeg.drt.ref.def` | `surfaces/jpeg/ref/guide/guide.parasitics.spef` — `read_guides` + `estimate_parasitics -global_routing -spef_file` | `surfaces/jpeg/ref/routed/routed.parasitics.spef` — same OpenRCX path |

Upstream paths are relative to two run roots (upstream.md): the
flow-probe worktree's `runs/flow-probe/` supplies guides + routed
DEFs; the guide-accuracy-probe worktree's
`runs/guide-accuracy-probe/` supplies all four SPEFs — the exact
parasitic files its eight STA surfaces consumed, sha256-pinned in
its committed census (`designs.jpeg.chains.<c>.surfaces.<s>.
spef_sha256`). This probe re-derives nothing upstream: a
`missing`/`mismatch` verdict blocks rather than regenerates.

## Verified starting facts (planning-stage inspection, this host)

- **All 8 artifacts survive** in sibling worktrees; the four SPEF
  sha256s were re-verified byte-for-byte against
  `guide_accuracy_probe_census.json` at planning; the four
  DEF/guide shas are recorded identically in both
  `flow_probe_census.json` and the accuracy census's
  `inputs.upstream.jpeg.files`.
- **Guide format**: per-net block `name` / `(` / `xlo ylo xhi yhi
  <layer>` / `)` — DBU rectangles, LEF layer names. A parser
  already exists: `parse_guide_file` +
  `unescape_guide_name` in
  `tests/designs/gf180mcu/emit_congestion_probe.py` (imported via
  `GF180_DIR` sys.path, the `emit_flow_probe.py` precedent).
  Guide net counts equal DEF `NETS` counts exactly (ours 47,196;
  ref 47,175).
- **Routed DEF format** (both files are OpenROAD `write_def`
  output — the ours leg routes with OpenROAD `detailed_route` on
  the grus guide): `NETS <n> ;` … `END NETS` … `END DESIGN`;
  net records `    - <name> ( inst pin )… + USE <type>` with pin
  lists that **wrap across lines**; the `;` terminator sits only
  on the record's last line. Routing statements are `+ ROUTED
  <layer> ( x y )…` for the first and bare `NEW <layer> ( x y )…`
  for continuations (no `+` prefix — a parser keyed on `+` alone
  silently drops ~92% of wirelength; verified), via records
  `NEW <lower_layer> ( x y ) <via_name>`, pin-access
  `… ( x y ) RECT ( dx1 dy1 dx2 dy2 )`. `*` in a coordinate repeats
  the last explicit value on that axis within the net record.
  ~1.5k points per file carry a third coordinate that is always
  `0` (1,579 ours / 1,515 ref; ignored, counted). Ours DEF has no
  `SPECIALNETS`; ref's two special nets are `VGND`/`VPWR`
  substrate ties only — clock-tree nets (`clk`, `clknet_*_clk`)
  live in `NETS` on both chains.
- **Guide grid**: both routed DEFs carry
  `GCELLGRID X 0 DO 147 STEP 6900` / `Y 0 DO 148 STEP 6900`
  (DBU; 1 DBU = 1 nm). Guide boxes align to it (dimensions are
  multiples of 6900; non-multiples are die-edge/pin-access boxes).
  The ours guide was built on a legalized DEF carrying the same
  grid; OpenROAD's global-route grid persisted into
  `jpeg.drt.ref.def` — same values on both chains.
- **Guide-implied wirelength model** is the documented
  `boxToGlobalRouting` rule (`docs/e4-guides.md`, implemented in
  `crates/grus-eda-core/src/sta/parasitics.rs:894-935`): each box
  maps to tile-center segments on its layer; single-cell boxes →
  zero-length via candidates; 1×N strips → N−1 wire segments of
  one tile each; 2-D multi-cell boxes → nothing. Both engines'
  guide RC models reproduce this same OpenROAD rule (e4-guides.md
  §parasitics), so one implementation scores both guide files.
  Planning-stage prototype on both guides (reproduce before
  compare — metrics.md §2 self-check):

  | chain | implied WL (DBU) | routed WL (DBU) | ratio | implied vias | routed vias |
  |---|---|---|---|---|---|
  | ours | 1,400,555,100 | 1,445,072,645 | 1.032 | 164,047 (+78,511 stubs) | 334,292 |
  | ref | 1,418,136,300 | 1,446,467,720 | 1.020 | 163,317 (+81,521 stubs) | 350,967 |

  **Total wirelength is near-parity and routed vias roughly
  double the guide-implied count — but the layer split already
  diverges**: the ours guide emits wire on met1/met2 only while
  its routed DEF spreads across met1–met5; the ref guide itself
  uses met3/met4. The optimism must live in the per-class/
  per-layer/RC decomposition — which is what this probe
  measures.
- **Clock-net classification** replicates the flow probe's
  established rule in Python: nets touching any instance whose
  cell type matches `*clkbuf*|*clkinv*|*clkinvlp*|*bufinv*`
  (sky130 clock-cell family). Verified at planning on
  `jpeg.drt.ours.def`: 629 clock nets / 628 clock cells —
  exactly `flow_probe_census.json`
  `comparison.metrics.clock_net_count.ours` / `clock_cell_
  instances.ours`.
- **SPEF formats differ by stage** (verified on all four
  staged files): guide-stage SPEFs
  (`grus sta --spef-out`, OpenROAD `estimate_parasitics
  -spef_file`) emit literal `*D_NET <name> <total_cap>` + `*CAP`/
  `*RES`, no `*NAME_MAP`, `*R_UNIT 1 KOHM`. Routed SPEFs
  (OpenRCX `write_spef`) add `*NAME_MAP` (`*D_NET *N` → mapped
  name), 4-field `*CAP` entries are coupling caps (~978k in
  ours-routed, 0 in guide SPEFs), and `*R_UNIT 1 OHM` — unit
  normalization is mandatory. `*D_NET` counts equal DEF net
  counts on all four files (47,196/47,175).
- **Committed inputs present**: `flow_probe_census.json`,
  `guide_accuracy_probe_census.json` (the sha256 oracles), the
  sky130 `__nom.tlef` (routing-layer order source, stamped like
  every sibling probe).
- `tests/designs/jpeg/runs/` is gitignored → all products land
  under `runs/guide-optimism-probe/`.

## Phase flow

`guide_optimism_probe.sh` phases — **host-only, no container
re-exec** (no phase invokes openroad/grus-eda/cargo):

1. `artifacts` (host) → `emit artifacts`: pin committed inputs;
   resolve the two upstream roots; copy + sha256-verify the 10
   upstream files; stamp the TLEF. Verdict `ok|missing|mismatch`
   gates everything.
2. `extract` (host) → `emit extract`: parse 2 routed DEFs →
   per-net geometry; 2 guides → implied wirelength/vias; 4 SPEFs
   → per-net RC. Per-source `parse_status` records; degrade per
   source, never per phase.
3. `compare`/`comparison` (host) → `emit compare`: join per-net
   records per chain, compute all question metrics →
   `compare/comparison.json` + per-net `per_net.<chain>.jsonl`.
4. `census` (host) → `emit census`: project into committed
   `guide_optimism_probe_census.json`.

`all` runs 1→4; each phase re-validates the `artifacts.json`
verdict before running (sibling `skip_unless_artifacts_ok`
discipline).

## Pre-registered questions → evidence map

| # | Question (spec) | Evidence produced |
|---|---|---|
| Q1 | Per-net routed-actual vs guide-implied wirelength ratio by net class — is routed wire systematically longer, by how much? | `chains.<c>.q1_wirelength` — per-net `wl_ratio`/`wl_delta_dbu` distributions overall and by `net_class` (clock/signal) × `fanout_bucket` × `wl_bucket` |
| Q2 | Layer divergence: routed per-layer wirelength shares vs guide-model assumptions? | `chains.<c>.q2_layers` — routed vs implied per-layer WL shares + deltas, overall and per class |
| Q3 | Via contribution: routed via counts vs guide-model assumptions? | `chains.<c>.q3_vias` — per-net via-count deltas/ratios, routed via-name histogram, implied via layer-pair histogram, totals |
| Q4 | RC comparison: per-net total C/R guide-stage SPEF vs routed SPEF? | `chains.<c>.q4_rc` — per-net `cap_ratio`/`res_ratio` distributions + stage totals, per class |
| Q5 | Clock vs signal: is optimism concentrated in the clock network? | `by_class` split of every Q1–Q4 metric + `q5_clock_signal` summary block |
| Q6 | Engine contrast: does OpenROAD's larger optimism correlate with larger divergence? | `engine_contrast` — ours-vs-ref metric deltas + `optimism_context` quoting the accuracy census's measured optimism (never recomputed) |

Net classes (pre-registered, metrics.md): `is_clock` via the
clock-cell rule; `fanout_bucket` on DEF pin-connection count
{1, 2, 3–4, 5–8, 9–16, 17–32, 33+}; `wl_bucket` on routed total
wirelength DBU {<20k, 20k–100k, 100k–500k, ≥500k}.

## Explicitly not run

- No production changes (`crates/`, `Cargo.*` untouched); no
  changes to any existing probe harness, census, golden, or
  committed file outside the spec `## Files`.
- No re-run of placement, CTS, global route, detailed route, STA,
  or SPEF extraction — all 10 upstream artifacts are consumed
  hash-verified; `missing`/`mismatch` blocks rather than
  regenerates (regeneration commands are printed as evidence,
  never executed).
- No container, no `openroad`/`sta`/`grus-eda`/`cargo` invocation
  — the analysis is pure file parsing; **no committed Tcl is
  required** (the spec's "any committed Tcl the analysis requires"
  resolves to none).
- No picorv32 leg — the spec scopes to sky130 jpeg "both chains"
  (ours/ref); picorv32 has no guide-optimism baseline.
- No union-length wire deduplication, no geometric overlap
  merging — routed wirelength is the literal segment sum
  (documented limitation; both sides use consistent definitions).
- No per-pin RC-delay attribution, no endpoint-level RC join —
  Q4 is per-net RC divergence; linking it to endpoint arrival
  error is interpretation recorded in the results shard, not a
  computed quantity (the endpoint pairing already exists in
  `guide_accuracy_probe_census.json`, quoted as context only).
- No new PDK data or large artifacts committed; census stays
  < 1 MB.

## Files

- `tests/designs/jpeg/guide_optimism_probe.sh` — committed
  phase driver (`all|artifacts|extract|compare|comparison|
  census`), host-only
- `tests/designs/jpeg/emit_guide_optimism_probe.py` —
  stdlib-only DEF/guide/SPEF extractors, joiner, distribution
  math, census emitter
- `tests/designs/jpeg/guide_optimism_probe_census.json` —
  committed compact census (written by `emit census` after a
  real run)
- `docs/results/2026-12.md` — dated verification entry in the
  established monthly-shard format
- `docs/results.md` — one index line under the dated entries
- `tests/designs/README.md` — jpeg section entry for the two new
  scripts + census, consistent with sibling entries
- `kurena/tasks/jpeg-guide-optimism-probe/design/` — these
  documents
