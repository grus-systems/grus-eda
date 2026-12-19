# pico-flow-ablation-probe — Chain design

Three chains, each producing a routed DEF scored later by
`analyze` on identical Tcl. Composition evidence is the
sha256 link between each stage's output and the next
stage's input — recorded in `composition_hashes`. The
ablation hinges on two *shared-artifact* joints:

- chain-guide-iso's guide input **is** chain-refval's
  `detailed_placement` output DEF (byte-identical file).
- chain-cts-iso's placement input **is** the same committed
  `picorv32.placed.def` the committed `picorv32.cts.def`
  was built on (TritonCTS, per `generate_cts_ref.sh`).

## Staged-copy naming

Each container leg reads a byte-copy staged into its own
run dir (sibling identical-basename discipline, extended
to descriptive names because three different DEFs flow
through this probe). Staged sha256 must equal source
sha256; recorded as `chains.*.input_def.{source,staged,
match}` or `routing.*.input_def`:

| leg dir | staged file | content = |
|---|---|---|
| `chain-refval/` | `picorv32.cts.def` | committed `picorv32.cts.def` |
| `route-guide-iso/` | `picorv32.legalized.def` | chain-refval `write_def` legalized DEF |
| `route-cts-iso/` | `picorv32.cts.grus.def` | `emit cts-iso` grus-eda CTS output DEF |
| `analyze/<leg>/` | `picorv32.routed.def` | that leg's routed DEF |

## chain-refval — exact re-run of sibling chain-ref

Input: committed `picorv32.cts.def` (TritonCTS post-CTS on
`picorv32.placed.def`). One openroad process,
`chain_refval.tcl`, marker-bracketed per stage. The Tcl is
the sibling's `chain_ref.tcl` **verbatim modulo run-dir and
output names** — same prelude, same flags, same order:

```tcl
# ---- read_inputs ----
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/tests/designs/picorv32/runs/flow-ablation-probe/chain-refval/picorv32.cts.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_routing_layers -signal met1-met5 -clock met3-met5
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20

# ---- detailed_placement (one; displacement census) ----
puts "DP_BEGIN"
detailed_placement
puts "DP_END"
write_def /work/.../chain-refval/picorv32.legalized.def
catch {check_placement} msg
puts "CHECK_PLACEMENT: $msg"

# ---- global_route ----
puts "GR_BEFORE"
global_route -verbose -allow_congestion \
  -guide_file /work/.../chain-refval/picorv32.refval.guide \
  -congestion_iterations 100
puts "GR_TIME [ms]"

# ---- detailed_route / check_antennas / write_def ----
detailed_route -output_drc /work/.../chain-refval/picorv32.drt.refval.drc.rpt -verbose 0
check_antennas  -report_file /work/.../chain-refval/picorv32.antenna.refval.rpt
write_def       /work/.../chain-refval/picorv32.drt.refval.def
exit
```

Decisions carried over verbatim from the sibling (see its
`chain.md`/`routing.md`): `-congestion_iterations 100` +
layer adjustments + `-signal met1-met5 -clock met3-met5`
reproduce the committed `picorv32.guide` measuring stick;
`read_sdc` before `global_route` matches every committed
routing prelude; SDC everywhere = `picorv32.cts.sdc`.

Outputs feeding downstream:

- `picorv32.legalized.def` — **the shared joint**: written
  between DP and GR; consumed byte-identically by
  chain-guide-iso's guide stage and route leg. Its sha256
  is recorded at write time (`chains.refval.
  legalized_def`) and re-verified by `emit guide-iso` and
  the `route-guide-iso` staging step.
- `picorv32.refval.guide` — GR-produced guide; census +
  drift sha256 vs committed `routing.ref.outputs.guide.
  sha256` (`9d61a228…`).
- `picorv32.drt.refval.def` + DRC/antenna reports — the
  routed artifact analyze scores; drift sha256 vs
  committed `64d76b6d…`.

Stage records (`chains.refval.stages`): `read_inputs`,
`detailed_placement` (DP markers + Placement Analysis
block + check_placement verdict + legalized stamp),
`global_route` (GR markers + guide stamp), `detailed_route`,
`check_antennas`, `write_def` — parsed from the single
`.log` by `compare`, same as the sibling's chain-ref.

## chain-guide-iso — grus-eda guides on the shared legalized DEF

Two parts, mirroring sibling `chain-ours`/`route-ours`:

### Host stage `guide` — `emit guide-iso`

Guarded on `chain-refval/picorv32.legalized.def` existing
(and artifacts verdict `ok`). Runs:

```
$GRUS_BIN route \
  --tlef $PDK/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef  $PDK/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
  --def  tests/designs/picorv32/runs/flow-ablation-probe/chain-refval/picorv32.legalized.def \
  --guide-out runs/flow-ablation-probe/chain-guide-iso/guide/picorv32.guiso.guide
```

- **Zero flag overrides** — `GCellGrid::build` defaults
  (met1 0.30 / met2–5 0.20) are the measuring stick,
  identical to what chain-refval's `global_route` applies
  via `set_global_routing_layer_adjustment`.
- No `--lib`: `route` is not timing-driven (verified CLI
  surface in `crates/grus-eda/src/main.rs`).
- Stage record `chain-guide-iso/guide/route.json`: argv,
  exit, wall ms, `parse_congestion_stdout` metrics, guide
  stamp, `in_def` stamp == refval legalized sha256 (the
  composition link).

### Container leg `route-guide-iso` — one openroad process

Stages a byte-copy of the *same* legalized DEF as
`route-guide-iso/picorv32.legalized.def` (sha256 must equal
chain-refval's output — recorded, hard-recorded on
mismatch), then `route_guiso.tcl`:

```tcl
# ---- read_inputs ----
read_liberty /pdk/.../sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/.../sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/.../sky130_fd_sc_hd.lef
read_def     /work/.../route-guide-iso/picorv32.legalized.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_routing_layers -signal met1-met5 -clock met3-met5

# ---- read_guides ----
read_guides  /work/.../chain-guide-iso/guide/picorv32.guiso.guide

# ---- detailed_route / check_antennas / write_def ----
detailed_route -output_drc /work/.../route-guide-iso/picorv32.drt.guiso.drc.rpt -verbose 0
check_antennas  -report_file /work/.../route-guide-iso/picorv32.antenna.guiso.rpt
write_def       /work/.../route-guide-iso/picorv32.drt.guiso.def
exit
```

- **No `set_global_routing_layer_adjustment`, no
  `global_route`** — identical to the sibling's
  `route-ours` prelude rationale: those knobs only affect
  `global_route`, which this leg does not run. The guide
  already encodes grus-eda's layer choices.
- The DRT tail is textually identical to chain-refval's
  tail modulo output paths — same marker grammar
  (`DRT-BEFORE`/`DRT-TIME`, stages `read_inputs`,
  `read_guides`, `detailed_route`, `check_antennas`,
  `write_def`).
- No DP stage here by design: the placement state is
  *shared* with chain-refval — that sharing is the
  experiment. `displacement.guide_iso` is recorded as
  `null` + reason "no detailed_placement stage; shares
  chain-refval legalized input".

Composition hash chain (guide-iso):

```
chain-refval legalized.def sha
  == emit guide-iso route --def sha      (link: dp→guide)
  == route-guide-iso staged DEF sha      (link: guide→drt)
emit guide-iso guide-out sha → route-guide-iso read_guides input
```

## chain-cts-iso — grus-eda CTS on the reference placement

### Host stage `cts` — `emit cts-iso`

Guarded on artifacts verdict `ok`. Runs the committed
`generate_cts_ours.sh picorv32` invocation verbatim —
**zero flag overrides** (sky130 `CtsConfig` defaults are
the configuration under test):

```
$GRUS_BIN cts \
  --tlef $PDK/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef \
  --lef  $PDK/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef \
  --lib  $PDK/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib \
  --def  tests/designs/picorv32/picorv32.placed.def \
  --sdc  tests/designs/picorv32/picorv32.cts.sdc \
  --def-out  runs/flow-ablation-probe/chain-cts-iso/cts/picorv32.cts.grus.def \
  --report   runs/flow-ablation-probe/chain-cts-iso/cts/picorv32.cts.grus.report.json
```

- Input is `picorv32.placed.def` — **not** floorplan.def:
  the committed reference *placement* (global + detailed),
  the same DEF the committed TritonCTS `picorv32.cts.def`
  was built on. This is what makes the cts-iso vs refval
  delta a CTS-stage main effect.
- Stage record `chain-cts-iso/cts/cts.json`: argv, exit,
  wall ms, `parse_cts_stdout` metrics (buffers by master,
  sinks, depth, skew/latency spread), `parse_report_json`
  census merged (`tree_buffers`, `dummy_loads`,
  `def_components`, `def_signal_nets`, `clock_net_hpwl`),
  composition link `cts.in_def sha == placed.def sha`.

### Container leg `route-cts-iso` — one openroad process

Stages a byte-copy of the grus CTS DEF as
`route-cts-iso/picorv32.cts.grus.def`, then
`route_ctsiso.tcl` — the **same skeleton as
`chain_refval.tcl`** (identical prelude, adjustments,
GR flags, DRT tail; output names suffixed `ctsiso`):

```tcl
# ---- read_inputs ----
read_liberty /pdk/.../sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/.../sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/.../sky130_fd_sc_hd.lef
read_def     /work/.../route-cts-iso/picorv32.cts.grus.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_routing_layers -signal met1-met5 -clock met3-met5
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20

# ---- detailed_placement (displacement census — spec-required) ----
puts "DP_BEGIN"
detailed_placement
puts "DP_END"
write_def /work/.../route-cts-iso/picorv32.legalized.def
catch {check_placement} msg
puts "CHECK_PLACEMENT: $msg"

# ---- global_route ----
puts "GR_BEFORE"
global_route -verbose -allow_congestion \
  -guide_file /work/.../route-cts-iso/picorv32.ctsiso.guide \
  -congestion_iterations 100
puts "GR_TIME [ms]"

# ---- identical DRT tail ----
detailed_route -output_drc /work/.../route-cts-iso/picorv32.drt.ctsiso.drc.rpt -verbose 0
check_antennas  -report_file /work/.../route-cts-iso/picorv32.antenna.ctsiso.rpt
write_def       /work/.../route-cts-iso/picorv32.drt.ctsiso.def
exit
```

- **One process, DP→GR→DRT** — deliberately identical in
  structure to chain-refval so the only difference is the
  CTS-produced input DEF. Splitting DP into its own process
  would add a DEF round-trip the reference chain doesn't
  have.
- The DP displacement census on the grus-eda CTS output is
  a **spec-required deliverable** (pre-registered Q3:
  "is the legalization-free property independent of whose
  placement it consumes?") — parsed from the same
  `DP_BEGIN`/`DP_END` Placement Analysis block as
  chain-refval's, recorded under `displacement.cts_iso` and
  compared against `displacement.refval` (committed-census
  `displacement.ref` = 1,704.3 µm total / +1.0 % HPWL;
  committed-census `displacement.ours` = all zeros on the
  grus placement).
- `write_def picorv32.legalized.def` is evidence only —
  nothing downstream consumes it (unlike refval's, which
  guide-iso shares). Still written: symmetric capture, and
  it proves the post-DP state existed as a file.

Composition hash chain (cts-iso):

```
picorv32.placed.def sha == emit cts-iso --def sha   (link: placed→cts)
emit cts-iso def-out sha == route-cts-iso staged sha (link: cts→dp/gr/drt)
```

## What each delta isolates

| comparison | held fixed | varied | isolates |
|---|---|---|---|
| guide-iso − refval | legalized post-CTS DEF (refval's DP output), DRT tail, analysis | guide producer: grus `route --guide-out`+`read_guides` vs OpenROAD `global_route -guide_file` | guide generation |
| cts-iso − refval | `picorv32.placed.def` upstream, DP→GR→DRT skeleton, DRT tail, analysis | CTS producer: grus `cts` vs committed TritonCTS `picorv32.cts.def` | CTS |
| committed-ours − committed-ref (= `total`) | nothing upstream | placement + CTS + guides | everything — decomposed as total − guide − cts = residual (placement + all interactions) |

Sign convention throughout the census: **deltas are
(grus-eda-side chain) − (reference-side chain)** —
`guide_effect = chain-guide-iso − chain-refval`,
`cts_effect = chain-cts-iso − chain-refval`, matching the
committed census's `delta = ours − ref` convention.
