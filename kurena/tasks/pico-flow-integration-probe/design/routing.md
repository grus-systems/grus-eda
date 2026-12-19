# pico-flow-integration-probe — Routing design

Two container phases produce routed DEFs:

- `route-ours` — ours leg: grus-eda guide → OpenROAD
  `read_guides` + `detailed_route`.
- `chain-ref` — ref leg: OpenROAD `global_route
  -guide_file` → the *identical* `detailed_route` tail
  (the tail Tcl is textually identical in both files;
  only the prelude/guide-production differs).

Both emit the gf180 DRT marker grammar so one parser
serves both:

```
DRT-SURFACE <stage>      # before each timed stage
DRT-PROBE  <stage>       # post-stage one-line probe
DRT-FATAL  <stage> <msg> # Tcl-level catch sites
DRT-BEFORE <stage>       # ms clock
DRT-TIME   <stage> <ms>  # elapsed
```

Stages in order: `read_inputs`, `read_guides` (ours
only), `detailed_route`, `check_antennas`, `write_def`.
For chain-ref the stage list is `read_inputs`,
`detailed_placement`, `global_route`, `detailed_route`,
`check_antennas`, `write_def` — DP/GR carry
`DP_BEGIN/DP_END` and `GR_BEFORE/GR_TIME` respectively.

## route-ours (`route_ours.tcl`)

```tcl
# read_inputs
read_liberty /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lib/sky130_fd_sc_hd__tt_025C_1v80.lib
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/techlef/sky130_fd_sc_hd__nom.tlef
read_lef     /pdk/sky130A/libs.ref/sky130_fd_sc_hd/lef/sky130_fd_sc_hd.lef
read_def     /work/tests/designs/picorv32/runs/flow-integration-probe/route-ours/picorv32.cts.def
read_sdc     /work/tests/designs/picorv32/picorv32.cts.sdc
set_routing_layers -signal met1-met5 -clock met3-met5

# read_guides
read_guides  /work/.../chain-ours/route/picorv32.ours.guide

# detailed_route
detailed_route -output_drc /work/.../route-ours/picorv32.drt.ours.drc.rpt -verbose 0

# check_antennas
check_antennas -report_file /work/.../route-ours/picorv32.antenna.ours.rpt

# write_def
write_def    /work/.../route-ours/picorv32.drt.ours.def
exit
```

Prelude notes:

- **No `set_global_routing_layer_adjustment`** — those
  knobs only affect `global_route`; this leg has none.
  `set_routing_layers -signal met1-met5 -clock
  met3-met5` is the committed prelude (generate_drt_ref
  baseline+delegated), kept identical on both legs.
- The guide path points at the *chain-ours* route
  output, not a copy — recorded with its sha256 in
  `routing.ours.guide_input`.
- `read_guides` failure (guide rejected, EST-style
  warnings) is captured in the log; `detailed_route`
  still attempts — the completion matrix records which
  stage actually failed.

## chain-ref (`chain_ref.tcl`)

Prelude identical through `set_routing_layers`, then:

```tcl
set_global_routing_layer_adjustment met1 0.30
set_global_routing_layer_adjustment met2-met5 0.20
```

(see chain.md for full text). The GR stage:

```tcl
global_route -verbose -allow_congestion \
  -guide_file /work/.../chain-ref/picorv32.ref.guide \
  -congestion_iterations 100
```

- `-congestion_iterations 100` + adjustments +
  `-signal met1-met5 -clock met3-met5` reproduce the
  committed `picorv32.guide` measuring stick
  (generate_ref.sh step 5c). `-verbose -allow_congestion`
  are the spec's literal flags; `-allow_congestion`
  guarantees a guide file even under residual overflow —
  overflow is evidence, recorded from the GR log.
- GR guide census: `parse_guide_file` on
  `picorv32.ref.guide` → nets/boxes/layer histogram;
  compared descriptively against ours + the committed
  `picorv32.guide` (different input DEF — pre-CTS vs
  post-CTS — so overlap numbers are context, not a
  gate).

Then the **identical tail** — same command lines as
route-ours modulo output paths:

```tcl
detailed_route -output_drc .../picorv32.drt.ref.drc.rpt -verbose 0
check_antennas  -report_file .../picorv32.antenna.ref.rpt
write_def       .../picorv32.drt.ref.def
```

## Per-variant record (`routing.{ours,ref}`)

`emit compare` produces, per leg:

- `exit`, `runtime_s` (wall), per-stage ms from
  `DRT-TIME` markers.
- `stages[]`: completion matrix entries.
- `drc_violations`: non-blank line count of the
  `-output_drc` report (empty file = 0 — the
  generate_drt_ref convention); plus verbatim first
  lines via `bucket_excerpts`/`code_census` on the
  DRT log (`DRT-####` codes histogram).
- `antenna`: `check_antennas` report line count +
  PASS/FAIL summary lines verbatim.
- `wirelength`: `def_metrics` on the routed DEF —
  total wirelength (µm), per-layer breakdown where the
  parser provides it.
- `vias`: `via_names_meaning` + `resolve_vias` census
  on the routed DEF (per-via-name counts, cut-layer
  histogram).
- `signal_nets`: routed DEF signal-net count.
- `guide_input`: sha256 + path of the guide consumed
  (ours: chain-ours route output; ref: the GR
  `-guide_file` just written — note ref's "guide input"
  to DRT is the guide GR *just produced in the same
  process*; record it as `guide_produced` with sha256
  instead of `guide_input` — see census.md).
- `def`/`spef`? — **no SPEF in this probe**: analyze
  re-extracts; `write_spef` is not in the routing Tcl
  (matches generate_drt_ref.sh, which writes DEF +
  reports only).

## Failure shaping

- Container can't start / openroad missing →
  `container_handoff` or `artifact_acquisition` block,
  `.exit=127`-style record, downstream `skipped.txt`.
- `read_guides`/`read_def`/`global_route` Tcl error →
  `DRT-FATAL`/`catch` markers + nonzero openroad exit;
  stage marked incomplete with the verbatim error
  lines (`first_error_with_stream` on the log).
- `detailed_route` completes with DRC>0 → **not** a
  block: DRC count is the measurement (gf180 ref leg
  routed clean; a dirty ours leg is a finding, and
  `first_blocking_class` stays `none` unless a stage
  truly cannot continue). Documented in census.md.
